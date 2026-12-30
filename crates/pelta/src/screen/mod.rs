//! The screen a person opens: a page served to this computer only, for as long as it is open.
//!
//! `pelta show` starts a small server on its own and opens the browser at it. The server pushes
//! what is recorded to the page whenever it changes, and ends by itself once the page is closed.
//!
//! The page can change settings, so the address carries a secret made for this run. Another
//! website cannot know it, and cannot reach the server under another name.

mod repositories;
mod work;

use crate::core::checkout::Checkout;
use crate::core::mine::{self, Reader};
use crate::core::records::{self, now, Records};
use crate::core::{agent, apart, inbox, init, sync};
use repositories::{Repositories, Repository};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant, SystemTime};

const PAGE: &str = include_str!("view.html");
/// The page is one file: it names each part where it belongs, and gets the part in that place.
const PARTS: [(&str, &str); 4] = [
    (">view.css<", include_str!("view.css")),
    (">words.js<", include_str!("words.js")),
    (">lines.js<", include_str!("lines.js")),
    (">view.js<", include_str!("view.js")),
];
const LOGOS: [(&str, &str); 3] = [
    (
        "logos/claude-code.svg",
        include_str!("logos/claude-code.svg"),
    ),
    ("logos/codex.svg", include_str!("logos/codex.svg")),
    (
        "logos/antigravity.svg",
        include_str!("logos/antigravity.svg"),
    ),
];
const LOOK: Duration = Duration::from_millis(500);
/// Commits are not in the records, so the repositories are looked at this often too.
const REPOSITORIES_FOR: Duration = Duration::from_secs(15);
/// How long the server outlives its last page. Long enough for a reload, and for the browser to start.
const AFTER_LAST_PAGE: Duration = Duration::from_secs(6);
const BEFORE_FIRST_PAGE: Duration = Duration::from_secs(60);
const REQUEST_LIMIT: u64 = 16 * 1024;

/// The address comes back through a pipe, so Pelta never writes it down. The browser that opens it
/// is given it, as any page's address is.
pub fn start() -> Result<String, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut command = Command::new(exe);
    command
        .arg("serve")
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

struct Server {
    host: String,
    secret: String,
    pages: AtomicUsize,
    /// Set when the person did something here: what it changed may be outside the records.
    acted: AtomicBool,
    /// What the page shows, and a count that goes up each time it changes.
    shown: Mutex<(u64, Arc<String>)>,
    changed: Condvar,
}

/// The detached half of `pelta show`. Prints the page's address, then serves until the page is gone.
pub fn serve() {
    let Ok(listener) = TcpListener::bind(("127.0.0.1", 0)) else {
        return;
    };
    let Ok(port) = listener.local_addr().map(|address| address.port()) else {
        return;
    };
    let Ok(secret) = records::random(16) else {
        return;
    };
    let server = Arc::new(Server {
        host: format!("127.0.0.1:{port}"),
        secret,
        pages: AtomicUsize::new(0),
        acted: AtomicBool::new(false),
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
    let mut seen_version = None;
    let mut repositories = Repositories::default();
    let mut found: Option<(Instant, Vec<Repository>)> = None;
    let mut alone_since = Instant::now();
    let mut had_a_page = false;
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
        if alone_since.elapsed() > patience {
            std::process::exit(0);
        }

        let version = Some(changed_at());
        let is_old = found
            .as_ref()
            .is_none_or(|(at, _)| at.elapsed() > REPOSITORIES_FOR);
        if is_old {
            let looked = repositories.look(&records::folders(), now());
            found = Some((Instant::now(), looked));
            for records in Records::all() {
                let project = records.project();
                if project.is_shared() && now() - project.synced >= sync::EVERY {
                    sync::start(&records);
                }
            }
        }
        let acted = server.acted.swap(false, Ordering::SeqCst);
        if version != seen_version || is_old || acted {
            seen_version = version;
            let repositories = found
                .as_ref()
                .map(|(_, repositories)| repositories.as_slice());
            let text = data(repositories.unwrap_or_default()).to_string();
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

/// When each project's records last changed.
fn changed_at() -> Vec<Option<SystemTime>> {
    Records::all()
        .iter()
        .flat_map(|records| ["project.json", "others.json"].map(|file| records.at.join(file)))
        .map(|file| file.metadata().and_then(|meta| meta.modified()).ok())
        .collect()
}

struct Request {
    method: String,
    path: String,
    host: String,
    origin: String,
    body: String,
}

fn read_request(stream: &TcpStream) -> Option<Request> {
    let mut reader = BufReader::new(stream.take(REQUEST_LIMIT));
    let mut first = String::new();
    reader.read_line(&mut first).ok()?;
    let mut parts = first.split_whitespace();
    let (method, path) = (parts.next()?.to_string(), parts.next()?.to_string());
    let (mut host, mut origin, mut length) = (String::new(), String::new(), 0usize);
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
            "content-length" => length = value.parse().ok()?,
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

fn reply(mut stream: &TcpStream, status: &str, kind: &str, body: &str) -> std::io::Result<()> {
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\nContent-Security-Policy: default-src 'none'; style-src 'unsafe-inline'; img-src data:; script-src 'unsafe-inline'; connect-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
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
        ("GET", "") => reply(&stream, "200 OK", "text/html; charset=utf-8", &page()),
        ("GET", "events") => events(server, &stream),
        ("POST", action) if request.origin == format!("http://{}", server.host) => {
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

/// While this runs, the page counts as open.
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

/// What a person can do from the page. Each one is also a command, and changes the same values.
fn act(action: &str, body: &str) -> Result<String, String> {
    let choice = |remove| init::Choice {
        only: Some(body),
        remove,
        ..init::Choice::default()
    };
    match action {
        "connect" => init::init(choice(false)),
        "disconnect" => init::init(choice(true)),
        _ => Err("no such action".to_string()),
    }
}

fn data(repositories: &[Repository]) -> Value {
    let projects: Vec<Value> = repositories
        .iter()
        .map(|repository| {
            let mut shown = json!({
                "name": repository.name, "folder": repository.folder.to_string_lossy(),
                "work": drawn(&repository.work),
            });
            let records =
                Checkout::around(&repository.folder).and_then(|checkout| Records::of(&checkout));
            if let (Some(shown), Some(records)) = (shown.as_object_mut(), records) {
                shown.extend(going_on(&records));
            }
            shown
        })
        .collect();
    json!({"version": env!("CARGO_PKG_VERSION"), "projects": projects, "links": links()})
}

/// What this person and the others are doing in a project, and what they ask of each other.
fn going_on(records: &Records) -> serde_json::Map<String, Value> {
    let (project, others) = (records.project(), records.others());
    let mine: Vec<Value> = mine::work(&project, Reader::Me, now())
        .into_iter()
        .map(|(id, work)| {
            let mut shown = json!(work);
            shown["asked"] = json!(project.sessions.get(&id).map(|session| &session.asked));
            shown
        })
        .collect();
    let team: Vec<Value> = others
        .people
        .iter()
        .filter(|(_, person)| !person.state.name.is_empty())
        .map(|(id, person)| json!({"id": id, "name": person.state.name, "work": person.state.work}))
        .collect();
    serde_json::Map::from_iter([
        ("shared".to_string(), json!(project.is_shared())),
        ("read".to_string(), json!(others.read)),
        ("trouble".to_string(), json!(others.trouble)),
        ("mine".to_string(), json!(mine)),
        ("team".to_string(), json!(team)),
        ("inbox".to_string(), inbox::data(&project, &others)),
    ])
}

fn drawn(work: &work::Work) -> Value {
    let state = |state: work::State| match state {
        work::State::Open => "open",
        work::State::Merged => "merged",
        work::State::Direct => "direct",
    };
    json!({
        "lines": work.lines.iter().map(|line| json!({
            "agent": line.agent, "title": line.title, "state": state(line.state),
            "parts": line.parts, "from": line.from, "tasks": line.tasks,
        })).collect::<Vec<_>>(),
        "log": work.log.iter().map(|entry| json!({
            "at": entry.at, "line": entry.line, "agent": entry.agent,
            "title": entry.title, "state": state(entry.state),
        })).collect::<Vec<_>>(),
        "releases": work.releases.iter().map(|release| json!({
            "at": release.at, "line": release.line, "name": release.name,
        })).collect::<Vec<_>>(),
        "hours": work.hours, "weeks": work.weeks,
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
        assert_eq!(page.matches("url(\"data:image/svg+xml,%3Csvg").count(), 3);
    }
}
