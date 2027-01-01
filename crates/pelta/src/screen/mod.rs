//! The screen a person opens: a page served to this computer only, for as long as it is open.
//!
//! `pelta show` starts a small server on its own and opens the browser at it. The server pushes
//! what git and the agents tell to the page whenever it changes, and ends by itself once the page is closed.
//!
//! The page can change settings, so the address carries a secret. Another website cannot know
//! it, and cannot reach the server under another name. The address is made once and stays the same.

mod hidden;
mod repositories;
mod settings;
mod told;
mod topics;
mod whole;
mod work;

use crate::core::desk::{self, now};
use crate::core::faces::{self, Faces};
use crate::core::open;
use crate::core::person::Tongue;
use crate::core::pulls::Pulls;
use crate::core::{agent, apart, init};
use hidden::Hidden;
use repositories::{Repositories, Sorted};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use told::Did;

pub use settings::command as settings;

const PAGE: &str = include_str!("view.html");
const PARTS: [(&str, &str); 4] = [
    (">view.css<", include_str!("view.css")),
    (">words.js<", include_str!("words.js")),
    (">lines.js<", include_str!("lines.js")),
    (">view.js<", include_str!("view.js")),
];
const LOGOS: [(&str, &str); 5] = [
    (
        "logos/claude-code.svg",
        include_str!("logos/claude-code.svg"),
    ),
    ("logos/codex.svg", include_str!("logos/codex.svg")),
    ("logos/grok.svg", include_str!("logos/grok.svg")),
    ("logos/opencode.svg", include_str!("logos/opencode.svg")),
    (
        "logos/antigravity.svg",
        include_str!("logos/antigravity.svg"),
    ),
];
const AT_ONCE: usize = 8;
const LOOK: Duration = Duration::from_millis(500);
/// Commits are not in the records, so the repositories are looked at this often too.
const REPOSITORIES_FOR: Duration = Duration::from_secs(15);
const WITHOUT_AN_ANSWER: Duration = Duration::from_secs(10 * 60);
/// How long the server outlives its last page. Long enough for a reload, and for the browser to start.
const AFTER_LAST_PAGE: Duration = Duration::from_secs(6);
const BEFORE_FIRST_PAGE: Duration = Duration::from_secs(60);
const REQUEST_LIMIT: u64 = 16 * 1024;
/// Below what systems hand out by themselves, so another program rarely stands there.
const PORTS: std::ops::Range<u16> = 20_000..32_000;
const FOR_THE_LAST_TO_END: Duration = Duration::from_secs(2);

pub fn start() -> Result<String, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut command = Command::new(exe);
    command
        .args(["serve"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    apart::on_its_own(&mut command);
    let mut child = command.spawn().map_err(|e| e.to_string())?;
    let mut address = String::new();
    if let Some(out) = child.stdout.take() {
        let _ = BufReader::new(out).read_line(&mut address);
    }
    let address = address.trim().to_string();
    if address.is_empty() {
        return Err("the screen did not start".to_string());
    }
    Ok(address)
}

/// Whoever holds the address can change settings on the page. It goes to the system's own opener,
/// not to whatever a changed `PATH` or `BROWSER` would put in its place.
pub fn open(address: &str) -> bool {
    let mut command = if cfg!(target_os = "macos") {
        Command::new("/usr/bin/open")
    } else if cfg!(windows) {
        let mut command = Command::new("cmd");
        command.args(["/C", "start", ""]);
        command
    } else {
        let Some(opener) = ["/usr/bin", "/bin", "/usr/local/bin"]
            .iter()
            .map(|folder| Path::new(folder).join("xdg-open"))
            .find(|opener| opener.is_file())
        else {
            return false;
        };
        let mut command = Command::new(opener);
        command.env_remove("BROWSER");
        command
    };
    command
        .arg(address)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

#[derive(Default, Serialize, Deserialize)]
struct Address {
    port: u16,
    secret: String,
}

impl Address {
    fn kept() -> Result<Address, String> {
        let home = desk::home().ok_or("no home folder")?;
        let file = home.join("screen.json");
        let kept: Address = desk::read(&file);
        if !kept.secret.is_empty() {
            return Ok(kept);
        }
        let any = u16::from_str_radix(&desk::random(2)?, 16).map_err(|e| e.to_string())?;
        let new = Address {
            port: PORTS.start + any % PORTS.len() as u16,
            secret: desk::random(16)?,
        };
        desk::make_folder(&home)?;
        desk::write(&file, &new)?;
        Ok(new)
    }

    /// A screen that is still open ends to make room, so the one shown is of the installed version.
    /// Its pages connect again by themselves. If another program is there, this once it is another port.
    fn listen(&self) -> std::io::Result<TcpListener> {
        let start = Instant::now();
        while start.elapsed() < FOR_THE_LAST_TO_END {
            if let Ok(listener) = TcpListener::bind((Ipv4Addr::LOCALHOST, self.port)) {
                return Ok(listener);
            }
            let _ = self.end_the_last();
            std::thread::sleep(Duration::from_millis(50));
        }
        TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
    }

    fn end_the_last(&self) -> std::io::Result<()> {
        let mut last = TcpStream::connect((Ipv4Addr::LOCALHOST, self.port))?;
        last.set_read_timeout(Some(Duration::from_millis(300)))?;
        let host = format!("127.0.0.1:{}", self.port);
        write!(
            last,
            "POST /{}/end HTTP/1.1\r\nHost: {host}\r\nOrigin: http://{host}\r\n\r\n",
            self.secret
        )?;
        last.read(&mut [0; 64]).map(drop)
    }
}

struct Server {
    host: String,
    secret: String,
    pages: AtomicUsize,
    /// Set when the person did something here: what it changed may be in neither git nor the records.
    acted: AtomicBool,
    is_in_korean: AtomicBool,
    shown: Mutex<(u64, Arc<String>)>,
    changed: Condvar,
}

pub fn serve() {
    let Ok(address) = Address::kept() else {
        return;
    };
    let Ok(listener) = address.listen() else {
        return;
    };
    let Ok(port) = listener.local_addr().map(|address| address.port()) else {
        return;
    };
    let server = Arc::new(Server {
        host: format!("127.0.0.1:{port}"),
        secret: address.secret,
        pages: AtomicUsize::new(0),
        acted: AtomicBool::new(false),
        is_in_korean: AtomicBool::new(false),
        shown: Mutex::new((0, Arc::new(String::from("{}")))),
        changed: Condvar::new(),
    });
    println!("http://{}/{}/", server.host, server.secret);
    let _ = std::io::stdout().flush();

    let watcher = Arc::clone(&server);
    std::thread::spawn(move || watch(&watcher));
    for stream in listener.incoming().flatten() {
        let server = Arc::clone(&server);
        std::thread::spawn(move || {
            let _ = answer(&server, stream);
        });
    }
}

fn watch(server: &Server) {
    let mut repositories = Repositories::default();
    repositories.learn(Pulls::known(), Faces::known());
    let mut asking = Asking::default();
    let mut sorting = None;
    let mut looked: Option<Instant> = None;
    let mut alone_since = Instant::now();
    let mut had_a_page = false;
    let mut hidden = Hidden::kept();
    loop {
        if server.pages.load(Ordering::SeqCst) > 0 {
            had_a_page = true;
            alone_since = Instant::now();
        }
        let patience = if had_a_page {
            AFTER_LAST_PAGE
        } else {
            BEFORE_FIRST_PAGE
        };
        // What the person's agent was asked is worth waiting for, also when the page was only glanced at.
        if alone_since.elapsed() > patience && sorting.is_none() {
            std::process::exit(0);
        }

        let is_old = looked.is_none_or(|at| at.elapsed() > REPOSITORIES_FOR);
        if is_old {
            repositories.look(&desk::folders(), now());
            looked = Some(Instant::now());
        }
        // Until the person chose what to look at, there is nothing on the page to ask for.
        let is_chosen = || hidden.was_asked() || repositories.shown().len() < 2;
        let is_wanted = had_a_page && is_chosen();
        let tongue = match server.is_in_korean.load(Ordering::SeqCst) {
            true => Tongue::Korean,
            false => Tongue::English,
        };
        let is_more = repositories.hear()
            | (is_wanted && asking.goes_on(&mut repositories, &hidden))
            | (is_wanted
                && asking.is_settled
                && sort(&mut sorting, &mut repositories, &hidden, tongue));
        let acted = server.acted.swap(false, Ordering::SeqCst);
        // It is changed in the terminal too.
        let before = std::mem::replace(&mut hidden, Hidden::kept());
        if is_old || is_more || acted || before != hidden {
            let text = data(&repositories, &hidden).to_string();
            if let Ok(mut shown) = server.shown.lock() {
                if *shown.1 != text {
                    *shown = (shown.0 + 1, Arc::new(text));
                    server.changed.notify_all();
                }
            }
        }
        std::thread::sleep(LOOK);
    }
}

#[derive(Default)]
struct Asking {
    under_way: Option<JoinHandle<(Pulls, Faces, bool)>>,
    not_before: Option<Instant>,
    has_heard: bool,
    /// What GitHub told of has been asked about too, or nobody answers. It is sorted once, so all of it.
    is_settled: bool,
}

impl Asking {
    fn goes_on(&mut self, repositories: &mut Repositories, hidden: &Hidden) -> bool {
        if let Some(asked) = self.under_way.take_if(|asked| asked.is_finished()) {
            let Ok((pulls, faces, was_answered)) = asked.join() else {
                return false;
            };
            self.has_heard = true;
            self.is_settled |= !was_answered;
            self.not_before = (!was_answered).then(|| Instant::now() + WITHOUT_AN_ANSWER);
            repositories.learn(pulls, faces);
            return true;
        }
        let is_time = self.not_before.is_none_or(|at| Instant::now() >= at);
        if is_time && self.under_way.is_none() {
            self.not_before = Some(Instant::now() + REPOSITORIES_FOR);
            let (mut pulls, waiting) = repositories.to_ask(hidden, now());
            self.is_settled |= self.has_heard && waiting.is_empty();
            let (mut faces, unseen) = (repositories.faces.clone(), repositories.unseen(hidden));
            let places = repositories.places(hidden);
            self.under_way = Some(std::thread::spawn(move || {
                places.chunks(AT_ONCE).for_each(open::at);
                let was_answered = pulls.ask(&waiting).is_ok();
                // How work stands is not kept back for a picture.
                if waiting.is_empty() {
                    faces.ask(&unseen);
                }
                (pulls, faces, was_answered)
            }));
        }
        false
    }
}

/// One project after the other, since each starts an agent.
fn sort(
    under_way: &mut Option<JoinHandle<Sorted>>,
    repositories: &mut Repositories,
    hidden: &Hidden,
    tongue: Tongue,
) -> bool {
    if under_way.as_ref().is_some_and(|one| !one.is_finished()) {
        return false;
    }
    let sorted = under_way.take().and_then(|one| one.join().ok());
    let is_new = sorted.is_some();
    if let Some(one) = sorted {
        repositories.sorted(one);
    }
    let next = repositories.next_to_sort(hidden, tongue);
    *under_way = next.map(|one| std::thread::spawn(move || one.sort()));
    is_new || under_way.is_some()
}

struct Request {
    method: String,
    path: String,
    host: String,
    origin: String,
    language: String,
    body: String,
}

fn read_request(stream: &TcpStream) -> Option<Request> {
    let mut reader = BufReader::new(stream.take(REQUEST_LIMIT));
    let mut first = String::new();
    reader.read_line(&mut first).ok()?;
    let mut parts = first.split_whitespace();
    let (method, path) = (parts.next()?.to_string(), parts.next()?.to_string());
    let (mut host, mut origin, mut language, mut length) = Default::default();
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).ok()? == 0 || line.trim().is_empty() {
            break;
        }
        let (name, value) = line.split_once(':')?;
        let value = value.trim();
        match name.to_ascii_lowercase().as_str() {
            "host" => host = value.to_string(),
            "origin" => origin = value.to_string(),
            "accept-language" => language = value.to_string(),
            "content-length" => length = value.parse::<usize>().ok()?,
            _ => {}
        }
    }
    let mut body = vec![0; length.min(REQUEST_LIMIT as usize)];
    reader.read_exact(&mut body).ok()?;
    Some(Request {
        method,
        path,
        host,
        origin,
        language,
        body: String::from_utf8(body).ok()?,
    })
}

fn page() -> String {
    let page = PARTS.iter().fold(PAGE.to_string(), |page, (name, part)| {
        page.replace(name, &format!(">\n{part}<"))
    });
    LOGOS.iter().fold(page, |page, (file, picture)| {
        page.replace(file, &as_an_address(picture))
    })
}

fn as_an_address(picture: &str) -> String {
    let mut address = String::from("data:image/svg+xml,");
    for byte in picture.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~/:=,;".contains(&byte) {
            address.push(byte as char);
        } else {
            address.push_str(&format!("%{byte:02X}"));
        }
    }
    address
}

fn reply(
    mut stream: &TcpStream,
    status: &str,
    kind: &str,
    body: impl AsRef<[u8]>,
) -> std::io::Result<()> {
    let body = body.as_ref();
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\nContent-Security-Policy: default-src 'none'; style-src 'unsafe-inline'; img-src 'self' data:; script-src 'unsafe-inline'; connect-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'\r\nConnection: close\r\n\r\n",
        body.len()
    )?;
    stream.write_all(body)
}

fn answer(server: &Server, stream: TcpStream) -> std::io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    let Some(request) = read_request(&stream) else {
        return reply(&stream, "400 Bad Request", "text/plain", "");
    };
    // A page on another site can make the browser call this server. It cannot learn the secret,
    // and only under this exact name would the browser hand it an answer meant for our page.
    let what = request
        .path
        .strip_prefix('/')
        .and_then(|path| path.split_once('/'))
        .filter(|(given, _)| same(given, &server.secret) && request.host == server.host)
        .map(|(_, what)| what);
    let Some(what) = what else {
        return reply(&stream, "404 Not Found", "text/plain", "");
    };
    match (request.method.as_str(), what) {
        ("GET", "") => reply(&stream, "200 OK", "text/html; charset=utf-8", page()),
        ("GET", "events") => {
            let is_in_korean = request.language.starts_with("ko");
            server.is_in_korean.store(is_in_korean, Ordering::SeqCst);
            events(server, &stream)
        }
        ("GET", what) if what.starts_with("faces/") => match faces::picture(&what[6..]) {
            Some((kind, picture)) => reply(&stream, "200 OK", kind, picture),
            None => reply(&stream, "404 Not Found", "text/plain", ""),
        },
        ("POST", action) if request.origin == format!("http://{}", server.host) => {
            if action == "end" {
                reply(&stream, "200 OK", "text/plain", "")?;
                std::process::exit(0);
            }
            let said = act(action, request.body.trim());
            server.acted.store(true, Ordering::SeqCst);
            let (status, text) = match &said {
                Ok(text) => ("200 OK", text),
                Err(text) => ("409 Conflict", text),
            };
            reply(&stream, status, "text/plain; charset=utf-8", text)
        }
        _ => reply(&stream, "404 Not Found", "text/plain", ""),
    }
}

/// Takes the same time wherever the first difference is, so timing answers tells a guesser nothing.
fn same(given: &str, secret: &str) -> bool {
    given.len() == secret.len()
        && given
            .bytes()
            .zip(secret.bytes())
            .fold(0, |differences, (a, b)| differences | (a ^ b))
            == 0
}

fn events(server: &Server, mut stream: &TcpStream) -> std::io::Result<()> {
    struct Open<'a>(&'a AtomicUsize);
    impl Drop for Open<'_> {
        fn drop(&mut self) {
            self.0.fetch_sub(1, Ordering::SeqCst);
        }
    }
    server.pages.fetch_add(1, Ordering::SeqCst);
    let _open = Open(&server.pages);

    stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n")?;
    let mut sent = 0;
    loop {
        let (count, text) = {
            let Ok(shown) = server.shown.lock() else {
                return Ok(());
            };
            // The wait is short so a closed page is noticed soon: writing to it fails.
            let Ok((shown, _)) =
                server
                    .changed
                    .wait_timeout_while(shown, Duration::from_secs(2), |shown| shown.0 == sent)
            else {
                return Ok(());
            };
            (shown.0, Arc::clone(&shown.1))
        };
        if count == sent {
            stream.write_all(b": still here\n\n")?;
        } else {
            sent = count;
            write!(stream, "data: {text}\n\n")?;
        }
        stream.flush()?;
    }
}

fn act(action: &str, body: &str) -> Result<String, String> {
    let choice = |remove| init::Choice {
        only: Some(body),
        remove,
        ..init::Choice::default()
    };
    match action {
        "connect" => init::init(choice(false)),
        "disconnect" => init::init(choice(true)),
        "hide" | "show" => {
            let keys: Vec<String> = serde_json::from_str(body).map_err(|e| e.to_string())?;
            Hidden::change(keys, action == "hide").map(|()| String::new())
        }
        _ => Err("no such action".to_string()),
    }
}

fn data(repositories: &Repositories, hidden: &Hidden) -> Value {
    let mut all = repositories.shown();
    all.sort_by_key(|repository| std::cmp::Reverse(repository.work.last));
    let listed = all.iter().map(|repository| {
        json!({
            "key": repository.key, "name": repository.name,
            "hidden": hidden.has(&repository.key), "last": repository.work.last,
        })
    });
    let shown = all.iter().filter(|repository| !hidden.has(&repository.key));
    let projects = shown.map(|repository| {
        json!({
            "key": repository.key, "name": repository.name, "folder": repository.folder.to_string_lossy(),
            "place": repository.place, "sorting": repository.is_being_sorted,
            "work": drawn(repository.work), "told": repository.told.drawn(|name| repositories.faces.of(repository.place, name)),
        })
    });
    json!({
        "version": env!("CARGO_PKG_VERSION"), "projects": projects.collect::<Vec<_>>(), "links": links(),
        "all": listed.collect::<Vec<_>>(), "asked": hidden.was_asked(),
        "face": repositories.faces.of("", ""),
    })
}

fn drawn(work: &work::Work) -> Value {
    let state = |state: work::State| match state {
        work::State::Open => "open",
        work::State::Merged => "merged",
        work::State::Direct => "direct",
        work::State::Dropped => "dropped",
        work::State::Reverted => "reverted",
    };
    json!({
        "tasks": work.tasks.iter().map(|task| json!({
            "agent": task.agent, "model": task.model, "person": task.person, "title": task.title, "name": task.name, "topic": task.topic, "from": task.from, "takes": task.takes, "whole": task.whole, "state": state(task.state),
            "working": task.is_working, "parts": task.parts, "why": task.why, "of": task.job,
            "agents": task.agents, "same": task.same, "failures": task.failures,
            "steps": task.steps.iter().map(|step| json!([step.at, match step.did {
                Did::Edit => "edit", Did::Commit => "commit", Did::Pass => "pass", Did::Fail => "fail",
            }, step.what])).collect::<Vec<_>>(),
            "pull": task.pull.as_ref().map(|pull| json!({
                "number": pull.number, "draft": pull.is_draft, "toMe": pull.is_put_to_me,
                "review": pull.waits_for_review, "title": pull.issue_title,
                "checked": pull.stands.is_checked, "conflicts": pull.stands.conflicts,
                "failed": pull.stands.failed, "failedAt": pull.stands.failed_at,
                "changes": pull.stands.wants_changes && !pull.stands.was_changed,
            })),
        })).collect::<Vec<_>>(),
        "log": work.log.iter().map(|entry| json!({
            "at": entry.at, "task": entry.task, "agent": entry.agent, "person": entry.person,
            "title": entry.title, "state": state(entry.state),
        })).collect::<Vec<_>>(),
        "releases": work.releases.iter().map(|release| json!({
            "at": release.at, "task": release.task, "name": release.name,
        })).collect::<Vec<_>>(),
        "hours": work.hours, "weeks": work.weeks, "names": work.names,
    })
}

fn links() -> Value {
    agent::all()
        .iter()
        .map(|agent| (agent.name().to_string(), json!(init::link(*agent))))
        .collect::<serde_json::Map<String, Value>>()
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_page_carries_every_part_and_logo_it_names() {
        let page = page();
        assert!(!page.contains("logos/"));
        assert!(PARTS.iter().all(|(name, _)| !page.contains(name)));
        assert_eq!(
            page.matches("url(\"data:image/svg+xml,%3Csvg").count(),
            LOGOS.len()
        );
    }
}
