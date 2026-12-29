//! The screen a person opens: a page served to this computer only, for as long as it is open.
//!
//! `pelta show` starts a small server on its own and opens the browser at it. The server pushes
//! the store to the page whenever it changes, and ends by itself once the page is closed.
//!
//! The page can change settings, so the address carries a secret made for this run. Another
//! website cannot know it, and cannot reach the server under another name.

use crate::core::store::{self, now};
use crate::core::{agent, ask, git, init, person, run};
use rusqlite::Connection;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

const PAGE: &str = include_str!("view.html");
/// The page names each logo by its file, and gets the file itself in that place.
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
const WEEK: i64 = 7 * 24 * 60 * 60;
/// Each folder costs one git call, so a store that has seen many folders stays quick to draw.
const FOLDERS: usize = 24;
const LOOK: Duration = Duration::from_millis(500);
/// Commits are not in the store, so the page is redrawn this often even when the store is quiet.
const LOOKS_PER_REDRAW: u32 = 10;
/// How long the server outlives its last page. Long enough for a reload, and for the browser to start.
const AFTER_LAST_PAGE: Duration = Duration::from_secs(6);
const BEFORE_FIRST_PAGE: Duration = Duration::from_secs(60);
/// Asking each agent's program whether its owner is signed in starts that program, so not on every redraw.
const AGENTS_FOR: Duration = Duration::from_secs(60);
const REQUEST_LIMIT: u64 = 16 * 1024;

/// The address comes back through a pipe, so Pelta never writes it down. The browser that opens it
/// is given it, as any page's address is. `serve` is a person's call, and the pass lets this one start.
pub fn start(db: &Connection) -> Result<String, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let once = person::pass(db, &["serve"]).ok_or("the screen did not start")?;
    let mut command = Command::new(exe);
    command
        .args(["serve", person::PASS_FLAG, &once])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    run::on_its_own(&mut command);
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
    /// When a page was last opened before this run, so the page can start from there.
    last_shown: Option<i64>,
    pages: AtomicUsize,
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
    let Ok(secret) = store::random(16) else {
        return;
    };
    let server = Arc::new(Server {
        host: format!("127.0.0.1:{port}"),
        secret,
        last_shown: shown_at()
            .and_then(|at| std::fs::read_to_string(at).ok())
            .and_then(|at| at.trim().parse().ok()),
        pages: AtomicUsize::new(0),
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

fn shown_at() -> Option<std::path::PathBuf> {
    store::home().map(|home| home.join("shown"))
}

fn watch(server: &Server) {
    let Ok(db) = store::open() else {
        std::process::exit(1);
    };
    let mut seen_version = -1;
    let mut looks = 0;
    let mut agents: Option<(Instant, Value)> = None;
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

        let version: i64 = db
            .query_row("PRAGMA data_version", [], |row| row.get(0))
            .unwrap_or(0);
        if version != seen_version || looks % LOOKS_PER_REDRAW == 0 {
            seen_version = version;
            if agents
                .as_ref()
                .is_none_or(|(at, _)| at.elapsed() > AGENTS_FOR)
            {
                agents = Some((Instant::now(), agents_now(&db)));
            }
            let agents = agents
                .as_ref()
                .map(|(_, agents)| agents.clone())
                .unwrap_or_default();
            let text = data(&db, agents, server.last_shown).to_string();
            if let Ok(mut shown) = server.shown.lock() {
                if *shown.1 != text {
                    *shown = (shown.0 + 1, Arc::new(text));
                    server.changed.notify_all();
                }
            }
        }
        looks += 1;
        std::thread::sleep(LOOK);
    }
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
    LOGOS
        .iter()
        .fold(PAGE.to_string(), |page, (file, picture)| {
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
    if let Some(at) = shown_at() {
        let _ = std::fs::write(at, now().to_string());
    }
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
    let db = store::open()?;
    match action {
        "resume" => {
            let id = ask::parse_id(body).ok_or("not a request id")?;
            let outcome = ask::resume(&db, Path::new("."), Some(id));
            if outcome.code == 0 {
                Ok(outcome.text)
            } else {
                Err(outcome.text)
            }
        }
        "connect" => init::init(&db, Some(body), None, false),
        "disconnect" => init::init(&db, Some(body), None, true),
        _ => Err("no such action".to_string()),
    }
}

fn agents_now(db: &Connection) -> Value {
    let agents: Vec<Value> = run::agents(db, true)
        .iter()
        .map(|agent| {
            let changed = run::is_customised(db, &agent.name);
            json!({"name": agent.name, "command": changed.then_some(&agent.command), "trouble": agent.trouble})
        })
        .collect();
    json!(agents)
}

#[derive(Default)]
struct Project {
    folder: Option<String>,
    lanes: Vec<(String, String)>,
    requests: Vec<Value>,
    sessions: Vec<Value>,
}

impl Project {
    /// One line per agent and side: the same agent asking and answering are two sessions.
    fn lane(&mut self, side: &str, agent: &str) -> usize {
        let key = (side.to_string(), agent.to_string());
        match self.lanes.iter().position(|lane| *lane == key) {
            Some(at) => at,
            None => {
                self.lanes.push(key);
                self.lanes.len() - 1
            }
        }
    }

    fn remember(&mut self, folder: &str) {
        if self.folder.is_none() && Path::new(folder).is_dir() {
            self.folder = Some(folder.to_string());
        }
    }
}

fn data(db: &Connection, agents: Value, last_shown: Option<i64>) -> Value {
    let since = now() - WEEK;
    let mut projects: BTreeMap<String, Project> = BTreeMap::new();
    let harness = harnesses(db);

    if let Ok(mut statement) = db.prepare(
        "SELECT c.project, c.asker, c.agent, c.state, c.why, c.id, r.id, r.round, r.state, r.body, r.answer, r.created, r.answered, r.cwd, r.note \
         FROM requests r JOIN chains c ON c.id = r.chain \
         WHERE r.created >= ?1 OR c.state = 'stopped' ORDER BY r.id",
    ) {
        let mut rows = statement.query([since]).ok();
        while let Some(Ok(Some(row))) = rows.as_mut().map(|rows| rows.next()) {
            let text = |at: usize| row.get::<_, Option<String>>(at).ok().flatten();
            let number = |at: usize| row.get::<_, Option<i64>>(at).ok().flatten();
            let project = projects.entry(text(0).unwrap_or_default()).or_default();
            let asker = text(1).unwrap_or_default();
            let asker = harness.get(&asker).map(String::as_str).unwrap_or("agent");
            let from = project.lane("asks", asker);
            let to = project.lane("answers", &text(2).unwrap_or_default());
            project.remember(&text(13).unwrap_or_default());
            project.requests.push(json!({
                "id": number(6), "round": number(7), "state": text(8), "body": text(9),
                "answer": text(10), "note": text(14), "asked": number(11), "answered": number(12),
                "chain": number(5), "chain_state": text(3), "why": text(4),
                "from": from, "to": to,
            }));
        }
    }

    if let Ok(mut statement) = db.prepare(
        "SELECT agent, cwd, state, seen FROM sessions WHERE seen >= ?1 ORDER BY seen DESC LIMIT ?2",
    ) {
        let mut folders: BTreeMap<String, String> = BTreeMap::new();
        let mut rows = statement.query((since, FOLDERS as i64)).ok();
        while let Some(Ok(Some(row))) = rows.as_mut().map(|rows| rows.next()) {
            let (Ok(agent), Ok(cwd), Ok(state), Ok(seen)) = (
                row.get::<_, String>(0),
                row.get::<_, String>(1),
                row.get::<_, String>(2),
                row.get::<_, i64>(3),
            ) else {
                continue;
            };
            if !Path::new(&cwd).is_dir() {
                continue;
            }
            let name = folders
                .entry(cwd.clone())
                .or_insert_with(|| git::project(Path::new(&cwd)))
                .clone();
            let project = projects.entry(name).or_default();
            let lane = project.lane("asks", &agent);
            project.remember(&cwd);
            project
                .sessions
                .push(json!({"lane": lane, "state": state, "seen": seen}));
        }
    }

    let projects: Vec<Value> = projects
        .into_iter()
        .take(FOLDERS)
        .map(|(id, project)| {
            let commits = project
                .folder
                .as_deref()
                .map(|folder| commits(Path::new(folder), since))
                .unwrap_or_default();
            let lanes: Vec<Value> = project
                .lanes
                .iter()
                .map(|(side, agent)| json!({"side": side, "agent": agent}))
                .collect();
            json!({
                "name": name(&id), "folder": git::folder(&id), "lanes": lanes,
                "requests": project.requests, "sessions": project.sessions, "commits": commits,
            })
        })
        .collect();
    json!({
        "version": env!("CARGO_PKG_VERSION"), "projects": projects, "agents": agents,
        "links": links(), "last_shown": last_shown,
    })
}

/// Read each time, unlike the agents' sign-in state: a press of Connect has to show at once.
fn links() -> Value {
    agent::all()
        .iter()
        .filter_map(|agent| Some((agent.name().to_string(), json!(init::link(agent.hooks()?)))))
        .collect::<serde_json::Map<String, Value>>()
        .into()
}

fn harnesses(db: &Connection) -> BTreeMap<String, String> {
    let mut found = BTreeMap::new();
    if let Ok(mut statement) = db.prepare("SELECT id, agent FROM sessions") {
        if let Ok(rows) = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?))) {
            found.extend(rows.flatten());
        }
    }
    found
}

fn commits(folder: &Path, since: i64) -> Vec<Value> {
    git::log(folder, since)
        .lines()
        .filter_map(|line| {
            let mut parts = line.splitn(3, '\t');
            Some(json!({
                "at": parts.next()?.parse::<i64>().ok()?,
                "hash": parts.next()?,
                "subject": parts.next()?,
            }))
        })
        .collect()
}

/// People know a project by the name of its folder.
fn name(project: &str) -> String {
    let folder = git::folder(project);
    Path::new(&folder)
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or(folder)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_project_is_named_after_its_folder() {
        assert_eq!(name("/home/me/shop/.git"), "shop");
        assert_eq!(name("/home/me/notes"), "notes");
    }

    #[test]
    fn the_page_carries_every_logo_it_names() {
        let page = page();
        assert!(!page.contains("logos/"));
        assert_eq!(page.matches("url(\"data:image/svg+xml,%3Csvg").count(), 3);
    }
}
