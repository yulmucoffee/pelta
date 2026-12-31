#![cfg(unix)]

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

fn http(host: &str, request: &str) -> String {
    let mut stream = TcpStream::connect(host).unwrap();
    stream.write_all(request.as_bytes()).unwrap();
    let mut answer = String::new();
    let _ = stream.read_to_string(&mut answer);
    answer
}

#[test]
fn it_serves_one_page_to_this_computer_and_ends_when_that_closes() {
    let home = std::env::temp_dir().join(format!("pelta-screen-{}", std::process::id()));
    let shop = home.join("shop");
    std::fs::create_dir_all(home.join(".claude")).unwrap();
    std::fs::create_dir_all(&shop).unwrap();
    let git = |args: &[&str]| {
        let git = Command::new("git").args(args).current_dir(&shop).status();
        assert!(git.unwrap().success());
    };
    git(&["init", "-q"]);
    git(&[
        "-c",
        "user.name=Kim",
        "-c",
        "user.email=kim@example.com",
        "commit",
        "-q",
        "--allow-empty",
        "-m",
        "Start",
    ]);
    let show = || {
        let shown = Command::new(env!("CARGO_BIN_EXE_pelta"))
            .args(["show", "--print"])
            .current_dir(&shop)
            .env("HOME", &home)
            .env_remove("PELTA_HOME")
            .env_remove("CLAUDE_CONFIG_DIR")
            .output()
            .unwrap();
        String::from_utf8(shown.stdout).unwrap()
    };
    let address = show();
    assert_eq!(address, show(), "the address stays the same");
    let (host, secret) = address
        .trim()
        .strip_prefix("http://")
        .and_then(|rest| rest.trim_end_matches('/').split_once('/'))
        .expect("an address with a secret in it");
    assert!(host.starts_with("127.0.0.1:"), "{host}");
    assert_eq!(secret.len(), 32);

    let get = |path: &str, name: &str| {
        http(
            host,
            &format!("GET {path} HTTP/1.1\r\nHost: {name}\r\n\r\n"),
        )
    };
    let page = get(&format!("/{secret}/"), host);
    assert!(page.starts_with("HTTP/1.1 200 OK"), "{page}");
    assert!(page.contains("<title>Pelta</title>"));
    let wrong = "0".repeat(32);
    for (path, name) in [
        (format!("/{wrong}/"), host),
        ("/".to_string(), host),
        (format!("/{secret}/"), "pelta.example"),
    ] {
        assert!(
            get(&path, name).starts_with("HTTP/1.1 404"),
            "{path} {name}"
        );
    }

    let connect = |origin: &str| {
        http(host, &format!("POST /{secret}/connect HTTP/1.1\r\nHost: {host}\r\n{origin}Content-Length: 6\r\n\r\nclaude"))
    };
    let settings = home.join(".claude/settings.json");
    assert!(connect("").starts_with("HTTP/1.1 404"));
    assert!(connect("Origin: http://pelta.example\r\n").starts_with("HTTP/1.1 404"));
    assert!(!settings.exists());
    assert!(connect(&format!("Origin: http://{host}\r\n")).starts_with("HTTP/1.1 200 OK"));
    assert!(settings.exists());

    let mut events = TcpStream::connect(host).unwrap();
    write!(
        events,
        "GET /{secret}/events HTTP/1.1\r\nHost: {host}\r\n\r\n"
    )
    .unwrap();
    let mut lines = BufReader::new(events).lines().map_while(Result::ok);
    let data = lines.find(|line| line.starts_with("data: ")).unwrap();
    assert!(data.contains("\"name\":\"shop\""), "{data}");

    std::fs::write(shop.join("pay.rs"), "fn pay() {}").unwrap();
    let mut hook = Command::new(env!("CARGO_BIN_EXE_pelta"))
        .args(["hook", "claude-code", "PreToolUse"])
        .env("HOME", &home)
        .env_remove("PELTA_HOME")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let change = format!(
        "{{\"session_id\":\"s1\",\"cwd\":\"{0}\",\"tool_name\":\"Write\",\"tool_input\":{{\"file_path\":\"{0}/pay.rs\"}}}}",
        shop.display()
    );
    let mut input = hook.stdin.take().unwrap();
    input.write_all(change.as_bytes()).unwrap();
    drop(input);
    assert!(hook.wait().unwrap().success());
    let data = lines.find(|line| line.starts_with("data: ")).unwrap();
    assert!(data.contains("\"title\":\"pay.rs\""), "{data}");
    assert!(data.contains("\"working\":true"), "{data}");

    assert!(data.contains("\"asked\":false"), "{data}");
    let key = data
        .split("\"key\":\"")
        .nth(1)
        .unwrap()
        .split('"')
        .next()
        .unwrap();
    let body = format!("[{key:?}]");
    let answer = http(
        host,
        &format!("POST /{secret}/hide HTTP/1.1\r\nHost: {host}\r\nOrigin: http://{host}\r\nContent-Length: {}\r\n\r\n{body}", body.len()),
    );
    assert!(answer.starts_with("HTTP/1.1 200 OK"), "{answer}");
    let data = lines.find(|line| line.starts_with("data: ")).unwrap();
    assert!(data.contains("\"projects\":[]"), "{data}");
    assert!(data.contains("\"asked\":true"), "{data}");

    drop(lines);
    let deadline = Instant::now() + Duration::from_secs(30);
    while TcpStream::connect(host).is_ok() {
        assert!(
            Instant::now() < deadline,
            "it kept running after its page closed"
        );
        std::thread::sleep(Duration::from_millis(200));
    }
    std::fs::remove_dir_all(home).unwrap();
}

/// Needs Google Chrome, so it is run by name: `cargo test --test screen -- --ignored`.
#[test]
#[ignore]
fn a_browser_draws_work_on_two_branches_that_are_still_open() {
    let home = std::env::temp_dir().join(format!("pelta-drawn-{}", std::process::id()));
    let shop = home.join("shop");
    std::fs::create_dir_all(&shop).unwrap();
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    let git = |hours_ago: u64, args: &[&str]| {
        let at = format!("{} +0000", now.as_secs() - hours_ago * 60 * 60);
        let git = Command::new("git")
            .args(["-c", "user.name=Kim", "-c", "user.email=kim@example.com"])
            .args(args)
            .current_dir(&shop)
            .env("GIT_AUTHOR_DATE", &at)
            .env("GIT_COMMITTER_DATE", &at)
            .status();
        assert!(git.unwrap().success());
    };
    git(0, &["init", "-q", "-b", "main"]);
    git(0, &["config", "user.name", "Kim"]);
    git(0, &["config", "user.email", "kim@example.com"]);
    git(20, &["commit", "-q", "--allow-empty", "-m", "Start"]);
    for branch in ["refunds", "receipts"] {
        git(9, &["checkout", "-q", "-b", branch, "main"]);
        for hours_ago in [9, 5] {
            std::fs::write(shop.join(format!("{branch}-{hours_ago}")), "").unwrap();
            git(hours_ago, &["add", "."]);
            git(hours_ago, &["commit", "-q", "-m", branch]);
        }
    }
    let drawn = || {
        let shown = Command::new(env!("CARGO_BIN_EXE_pelta"))
            .args(["show", "--print"])
            .current_dir(&shop)
            .env("HOME", &home)
            .env_remove("PELTA_HOME")
            .output()
            .unwrap();
        let address = String::from_utf8(shown.stdout).unwrap();
        let page = Command::new("google-chrome")
            .args(["--headless", "--no-sandbox", "--dump-dom", address.trim()])
            .output()
            .unwrap();
        String::from_utf8(page.stdout).unwrap()
    };
    // The page can be taken before what it shows has come.
    let page = (0..10)
        .map(|_| drawn())
        .find(|page| page.contains("class=\"row"))
        .expect("a page with a row on it");
    assert!(page.contains("id=\"gone\" hidden"), "{page}");
    std::fs::remove_dir_all(home).unwrap();
}

#[cfg(feature = "test-clock")]
#[test]
fn work_is_not_shown_as_going_on_after_its_turn_ran_out() {
    let home = std::env::temp_dir().join(format!("pelta-turn-{}", std::process::id()));
    let shop = home.join("shop");
    std::fs::create_dir_all(&shop).unwrap();
    let git = |args: &[&str]| {
        let git = Command::new("git").args(args).current_dir(&shop).status();
        assert!(git.unwrap().success());
    };
    git(&["init", "-q"]);
    git(&[
        "-c",
        "user.name=Kim",
        "-c",
        "user.email=kim@example.com",
        "commit",
        "-q",
        "--allow-empty",
        "-m",
        "Start",
    ]);
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    let now = now.as_secs();
    let pelta = |args: &[&str], now: u64| {
        let mut pelta = Command::new(env!("CARGO_BIN_EXE_pelta"));
        pelta
            .args(args)
            .current_dir(&shop)
            .env("HOME", &home)
            .env_remove("PELTA_HOME")
            .env("PELTA_TEST_NOW", now.to_string());
        pelta
    };
    // The screen is open three hours longer than the agent was heard of, and nothing else happens.
    let shown = pelta(&["show", "--print"], now + 3 * 60 * 60).output();
    let address = String::from_utf8(shown.unwrap().stdout).unwrap();
    let (host, secret) = address
        .trim()
        .strip_prefix("http://")
        .and_then(|rest| rest.trim_end_matches('/').split_once('/'))
        .expect("an address with a secret in it");
    let mut events = TcpStream::connect(host).unwrap();
    let patience = Duration::from_secs(40);
    events.set_read_timeout(Some(patience)).unwrap();
    write!(
        events,
        "GET /{secret}/events HTTP/1.1\r\nHost: {host}\r\n\r\n"
    )
    .unwrap();
    let mut lines = BufReader::new(events).lines().map_while(Result::ok);
    lines.find(|line| line.starts_with("data: ")).unwrap();

    std::fs::write(shop.join("pay.rs"), "fn pay() {}").unwrap();
    let mut hook = pelta(&["hook", "claude-code", "PreToolUse"], now)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let change = format!(
        "{{\"session_id\":\"s1\",\"cwd\":\"{0}\",\"tool_name\":\"Write\",\"tool_input\":{{\"file_path\":\"{0}/pay.rs\"}}}}",
        shop.display()
    );
    let mut input = hook.stdin.take().unwrap();
    input.write_all(change.as_bytes()).unwrap();
    drop(input);
    assert!(hook.wait().unwrap().success());
    let deadline = Instant::now() + patience;
    let is_left = lines
        .by_ref()
        .take_while(|_| Instant::now() < deadline)
        .any(|line| line.contains("\"title\":\"pay.rs\"") && line.contains("\"working\":false"));

    drop(lines);
    let deadline = Instant::now() + patience;
    while TcpStream::connect(host).is_ok() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(200));
    }
    std::fs::remove_dir_all(home).unwrap();
    assert!(is_left);
}
