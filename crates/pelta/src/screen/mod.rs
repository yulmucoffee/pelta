//! The screen a person opens: a page served to this computer only, for as long as it is open.
//!
//! `pelta show` starts a small server on its own and opens the browser at it. The server pushes
//! the store to the page whenever it changes, and ends by itself once the page is closed.
//!
//! The page can change settings, so the address carries a secret made for this run. Another
//! website cannot know it, and cannot reach the server under another name.

mod repositories;
mod work;

use crate::core::store::{self, now};
use crate::core::{agent, ask, git, init, person, run};
use repositories::{Repositories, Repository};
use rusqlite::Connection;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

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
const WEEK: i64 = 7 * 24 * 60 * 60;
const FOLDERS: usize = 64;
const LOOK: Duration = Duration::from_millis(500);
/// Commits are not in the store, so the repositories are looked at this often too.
const REPOSITORIES_FOR: Duration = Duration::from_secs(15);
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
    let once = person::pass(db, &["serve"], "").ok_or("the screen did not start")?;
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
    pages: AtomicUsize,
    /// Set when the person did something here: what it changed may be outside the store.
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
    let Ok(secret) = store::random(16) else {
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
    let Ok(db) = store::open() else {
        std::process::exit(1);
    };
    let mut seen_version = -1;
    let mut agents: Option<(Instant, Value)> = None;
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

        let version: i64 = db
            .query_row("PRAGMA data_version", [], |row| row.get(0))
            .unwrap_or(0);
        let is_old = found
            .as_ref()
            .is_none_or(|(at, _)| at.elapsed() > REPOSITORIES_FOR);
        if is_old {
            let looked = repositories.look(&folders(&db), now());
            found = Some((Instant::now(), looked));
        }
        // The agents' programs are slow to answer, so the page is drawn once before they are asked.
        let asks_agents = seen_version != -1
            && agents
                .as_ref()
                .is_none_or(|(at, _)| at.elapsed() > AGENTS_FOR);
        if asks_agents {
            agents = Some((Instant::now(), agents_now(&db)));
        }
        let acted = server.acted.swap(false, Ordering::SeqCst);
        if version != seen_version || is_old || asks_agents || acted {
            seen_version = version;
            let agents = agents.as_ref().map(|(_, agents)| agents.clone());
            let repositories = found
                .as_ref()
                .map(|(_, repositories)| repositories.as_slice());
            let text = data(
                &db,
                agents.unwrap_or_default(),
                repositories.unwrap_or_default(),
            )
            .to_string();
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

/// The folders agents ran in, latest first.
fn folders(db: &Connection) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for query in [
        "SELECT cwd FROM sessions ORDER BY seen DESC LIMIT ?1",
        "SELECT cwd FROM requests ORDER BY id DESC LIMIT ?1",
    ] {
        if let Ok(mut statement) = db.prepare(query) {
            if let Ok(rows) = statement.query_map([FOLDERS as i64], |row| row.get::<_, String>(0)) {
                found.extend(rows.flatten().map(PathBuf::from));
            }
        }
    }
    let mut seen = std::collections::HashSet::new();
    found.retain(|folder| folder.is_dir() && seen.insert(folder.clone()));
    found
}

/// What the store knows about a project: what its agents asked each other, and who is in it now.
#[derive(Default)]
struct Project {
    requests: Vec<Value>,
    sessions: Vec<Value>,
}

fn data(db: &Connection, agents: Value, repositories: &[Repository]) -> Value {
    let since = now() - WEEK;
    let mut projects: BTreeMap<String, Project> = BTreeMap::new();
    let harness = harnesses(db);

    if let Ok(mut statement) = db.prepare(
        "SELECT c.project, c.asker, c.agent, c.state, c.why, c.id, r.id, r.round, r.state, r.body, r.answer, r.created, r.answered, r.note \
         FROM requests r JOIN chains c ON c.id = r.chain \
         WHERE r.created >= ?1 OR c.state = 'stopped' ORDER BY r.id",
    ) {
        let mut rows = statement.query([since]).ok();
        while let Some(Ok(Some(row))) = rows.as_mut().map(|rows| rows.next()) {
            let text = |at: usize| row.get::<_, Option<String>>(at).ok().flatten();
            let number = |at: usize| row.get::<_, Option<i64>>(at).ok().flatten();
            let asker = harness.get(&text(1).unwrap_or_default()).cloned();
            projects
                .entry(text(0).unwrap_or_default())
                .or_default()
                .requests
                .push(json!({
                    "id": number(6), "round": number(7), "state": text(8), "body": text(9),
                    "answer": text(10), "note": text(13), "asked": number(11), "answered": number(12),
                    "chain": number(5), "chain_state": text(3), "why": text(4),
                    "asker": asker, "agent": text(2),
                }));
        }
    }

    if let Ok(mut statement) = db.prepare(
        "SELECT agent, cwd, state, seen FROM sessions WHERE seen >= ?1 ORDER BY seen DESC LIMIT ?2",
    ) {
        let rows = statement.query_map((since, FOLDERS as i64), |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, i64>(3)?,
            ))
        });
        let mut named: BTreeMap<String, String> = BTreeMap::new();
        for (agent, cwd, state, seen) in rows.into_iter().flatten().flatten() {
            let project = named
                .entry(cwd.clone())
                .or_insert_with(|| git::project(Path::new(&cwd)))
                .clone();
            projects
                .entry(project)
                .or_default()
                .sessions
                .push(json!({"agent": agent, "state": state, "seen": seen}));
        }
    }

    let mut shown: Vec<Value> = repositories
        .iter()
        .map(|repository| {
            let known = projects
                .remove(&*repository.project.to_string_lossy())
                .unwrap_or_default();
            json!({
                "name": repository.name, "folder": repository.folder.to_string_lossy(),
                "work": drawn(&repository.work), "requests": known.requests, "sessions": known.sessions,
            })
        })
        .collect();
    // Outside a repository there is only what agents asked each other to show.
    shown.extend(
        projects
            .into_iter()
            .filter(|(_, project)| !project.requests.is_empty())
            .map(|(id, project)| {
                json!({
                    "name": name(&id), "folder": git::folder(&id),
                    "work": Value::Null, "requests": project.requests, "sessions": project.sessions,
                })
            }),
    );
    json!({
        "version": env!("CARGO_PKG_VERSION"), "projects": shown, "agents": agents, "links": links(),
    })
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
    fn the_page_carries_every_part_and_logo_it_names() {
        let page = page();
        assert!(!page.contains("logos/"));
        assert!(PARTS.iter().all(|(name, _)| !page.contains(name)));
        assert_eq!(page.matches("url(\"data:image/svg+xml,%3Csvg").count(), 3);
    }
}
