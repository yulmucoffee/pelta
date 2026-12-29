#![cfg(feature = "dev-fake")]

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

const PELTA: &str = env!("CARGO_BIN_EXE_pelta");
static NEXT: AtomicUsize = AtomicUsize::new(0);

struct Ran {
    code: i32,
    out: String,
    err: String,
}

struct World {
    root: PathBuf,
}

impl World {
    fn new() -> World {
        let root = std::env::temp_dir().join(format!(
            "pelta-test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("repo")).unwrap();
        let world = World { root };
        world.git(&["init", "-q"]);
        world.edit("first");
        world.git(&["add", "."]);
        world.git(&[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@example.com",
            "commit",
            "-q",
            "-m",
            "start",
        ]);
        world
    }

    fn repo(&self) -> PathBuf {
        self.root.join("repo")
    }

    fn git(&self, args: &[&str]) {
        let status = Command::new("git")
            .args(args)
            .current_dir(self.repo())
            .status()
            .unwrap();
        assert!(status.success(), "git {args:?}");
    }

    fn edit(&self, content: &str) {
        std::fs::write(self.repo().join("total.txt"), content).unwrap();
    }

    fn agent(&self, mode: &str) {
        let ran = self.pelta(&["runner", "set", "tester", PELTA, "fake", mode]);
        assert_eq!(ran.code, 0, "{}", ran.err);
    }

    fn pelta(&self, args: &[&str]) -> Ran {
        self.pelta_as(args, &[], "")
    }

    fn pelta_as(&self, args: &[&str], env: &[(&str, &str)], stdin: &str) -> Ran {
        self.pelta_in(&self.repo(), args, env, stdin)
    }

    fn pelta_in(&self, folder: &Path, args: &[&str], env: &[(&str, &str)], stdin: &str) -> Ran {
        let mut command = Command::new(PELTA);
        command
            .args(args)
            .current_dir(folder)
            .env("PATH", path_without_real_agents())
            .env("PELTA_HOME", self.root.join("home"))
            .env("CLAUDE_CONFIG_DIR", self.root.join("no-claude-code"))
            .env("CODEX_HOME", self.root.join("no-codex"))
            .env_remove("PELTA_SESSION")
            .env_remove("PELTA_REQUEST")
            .env_remove("PELTA_TOKEN")
            .env_remove("CLAUDE_ENV_FILE")
            .envs(env.iter().copied())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = command.spawn().unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(stdin.as_bytes())
            .unwrap();
        let output = child.wait_with_output().unwrap();
        Ran {
            code: output.status.code().unwrap_or(-1),
            out: String::from_utf8_lossy(&output.stdout).trim().to_string(),
            err: String::from_utf8_lossy(&output.stderr).trim().to_string(),
        }
    }

    fn ask(&self) -> Ran {
        self.pelta(&["ask", "tester", "run the tests and report"])
    }

    fn until_nothing_open(&self) {
        let deadline = Instant::now() + Duration::from_secs(20);
        while self.pelta(&["status"]).out != "nothing open" {
            assert!(Instant::now() < deadline, "the run never finished");
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// The tests must give the same result whether or not a real agent is installed on this computer.
fn path_without_real_agents() -> std::ffi::OsString {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let kept = std::env::split_paths(&path).filter(|dir| {
        [
            "claude",
            "claude.exe",
            "claude.cmd",
            "codex",
            "codex.exe",
            "codex.cmd",
        ]
        .iter()
        .all(|program| !dir.join(program).exists())
    });
    std::env::join_paths(kept).unwrap()
}

fn hook_input(world: &World, session: &str, command: &str) -> String {
    serde_json::json!({
        "session_id": session,
        "cwd": world.repo(),
        "tool_name": "Bash",
        "tool_input": {"command": command}
    })
    .to_string()
}

/// One request to the screen's server, written as a browser would, and everything it sends back.
fn http(host: &str, request: &str) -> String {
    use std::io::Read;
    let mut stream = std::net::TcpStream::connect(host).unwrap();
    stream.write_all(request.as_bytes()).unwrap();
    let mut answer = String::new();
    let _ = stream.read_to_string(&mut answer);
    answer
}

fn first_line(text: &str) -> &str {
    text.lines().next().unwrap_or("")
}

#[test]
fn a_pass_ends_the_loop() {
    let world = World::new();
    world.agent("pass");
    let ran = world.ask();
    assert_eq!(ran.code, 0);
    assert_eq!(ran.out, "r1 pass (tester, round 1 of 5)\nall tests passed");
    assert_eq!(world.pelta(&["status"]).out, "nothing open");
}

#[test]
fn a_fail_comes_back_with_what_to_do_next() {
    let world = World::new();
    world.agent("fail");
    let ran = world.ask();
    assert_eq!(ran.code, 1);
    assert_eq!(
        ran.out,
        "r1 fail (tester, round 1 of 5)\ntest_total failed: expected 4, got 5\nnext: fix it, then run the same `pelta ask` again"
    );
}

#[test]
fn asking_again_without_a_change_is_not_sent() {
    let world = World::new();
    world.agent("fail");
    world.ask();
    let again = world.ask();
    assert_eq!(again.code, 1);
    assert_eq!(
        again.out,
        "not sent: nothing changed since r1 failed\nnext: change the code, then ask again"
    );
    world.edit("second");
    assert_eq!(
        first_line(&world.ask().out),
        "r2 fail (tester, round 2 of 5)"
    );
}

#[test]
fn an_untracked_file_counts_as_a_change() {
    let world = World::new();
    world.agent("fail");
    world.ask();
    std::fs::write(world.repo().join("new.txt"), "x").unwrap();
    assert_eq!(
        first_line(&world.ask().out),
        "r2 fail (tester, round 2 of 5)"
    );
}

#[test]
fn five_rounds_without_a_pass_stop_until_a_person_resumes() {
    let world = World::new();
    world.agent("fail");
    let mut last = world.ask();
    for round in 2..=5 {
        world.edit(&format!("attempt {round}"));
        last = world.ask();
    }
    assert_eq!(first_line(&last.out), "r5 fail (tester, round 5 of 5)");
    assert!(last.out.ends_with(
        "stopped: 5 rounds with tester without a pass. Your person has been told. Do not ask again."
    ));

    world.edit("attempt 6");
    let refused = world.ask();
    assert_eq!(refused.code, 1);
    assert!(refused
        .out
        .starts_with("stopped: 5 rounds with tester without a pass."));
    assert_eq!(
        world.pelta(&["status"]).out,
        "needs a person: 5 rounds with tester without a pass (r5)   (then: pelta resume r5)"
    );

    assert_eq!(
        world.pelta(&["resume"]).out,
        "resumed: 1 stopped loop(s) may ask again"
    );
    assert_eq!(
        first_line(&world.ask().out),
        "r6 fail (tester, round 1 of 5)"
    );
}

#[test]
fn an_agent_that_leaves_without_answering_is_reported_as_blocked() {
    let world = World::new();
    world.agent("silent");
    let ran = world.ask();
    assert_eq!(ran.code, 1);
    assert_eq!(first_line(&ran.out), "r1 blocked (tester, round 1 of 5)");
    assert!(ran.out.contains("tester finished without answering"));
    assert!(ran.out.contains("I looked around and then stopped."));
    assert!(ran.out.contains("stopped: tester could not do r1."));
}

#[test]
fn an_agent_that_never_got_to_the_work_can_be_asked_again_once_it_is_fixed() {
    let world = World::new();
    world.agent("signed-out");
    let ran = world.ask();
    assert_eq!(ran.code, 1);
    assert_eq!(
        first_line(&ran.out),
        "r1 unavailable (tester, round 1 of 5)"
    );
    assert!(ran.out.contains("Failed to authenticate: session expired"));
    assert!(ran.out.ends_with(
        "next: show your person what tester said; when it is fixed, run the same `pelta ask` again"
    ));

    world.agent("pass");
    assert_eq!(
        first_line(&world.ask().out),
        "r2 pass (tester, round 1 of 5)"
    );
}

#[test]
fn an_agent_that_stays_unavailable_stops_the_loop() {
    let world = World::new();
    world.agent("signed-out");
    world.ask();
    world.ask();
    let third = world.ask();
    assert_eq!(
        first_line(&third.out),
        "r3 unavailable (tester, round 1 of 5)"
    );
    assert!(third.out.ends_with(
        "stopped: tester was unavailable 3 times in a row. Your person has been told. Do not ask again."
    ));
    assert_eq!(world.ask().code, 1);
    assert_eq!(
        world.pelta(&["status"]).out,
        "needs a person: tester was unavailable 3 times in a row (r3)   (then: pelta resume r3)"
    );
}

#[test]
fn an_agent_that_is_not_installed_is_not_asked() {
    let world = World::new();
    let missing = world.root.join("no-such-agent");
    world.pelta(&["runner", "set", "ghost", missing.to_str().unwrap()]);
    let ran = world.pelta(&["ask", "ghost", "run the tests"]);
    assert_eq!(ran.code, 2);
    assert!(ran.err.starts_with("error: `"));
    assert!(ran
        .err
        .contains("no-such-agent` is not installed on this computer\nnext: pelta runner"));
    let listed = world.pelta(&["runner"]).out;
    assert!(listed.contains("claude: claude -p {prompt}   (not installed)"));
    assert!(listed.contains("no-such-agent {prompt}   (not installed)"));
    assert_eq!(world.pelta(&["status"]).out, "nothing open");
}

#[test]
fn a_stopped_loop_is_found_and_resumed_from_any_folder() {
    let world = World::new();
    world.agent("blocked");
    world.ask();
    let elsewhere = world.root.clone();

    let status = world.pelta_in(&elsewhere, &["status"], &[], "").out;
    assert!(status.starts_with("needs a person: tester could not do r1 (r1) in "));
    assert!(status.ends_with("repo   (then: pelta resume r1)"));

    let here = world.pelta_in(&elsewhere, &["resume"], &[], "");
    assert_eq!(here.code, 1);
    let lines: Vec<&str> = here.out.lines().collect();
    assert_eq!(lines[0], "nothing is stopped in this folder");
    assert!(lines[1].starts_with("stopped: tester could not do r1 (r1) in "));
    assert_eq!(lines[2], "next: pelta resume r1");

    assert_eq!(
        world.pelta_in(&elsewhere, &["resume", "r1"], &[], "").out,
        "resumed: 1 stopped loop(s) may ask again"
    );
    assert_eq!(world.pelta(&["status"]).out, "nothing open");
    let again = world.pelta_in(&elsewhere, &["resume", "r1"], &[], "");
    assert_eq!(again.code, 2);
    assert!(again
        .err
        .starts_with("error: r1 is not stopped\nnext: pelta status"));
    assert_eq!(world.pelta(&["resume"]).out, "nothing is stopped");
}

#[test]
fn the_asker_cannot_answer_its_own_request() {
    let world = World::new();
    world.agent("slow");
    let asked = world.pelta(&["ask", "tester", "run the tests", "--wait", "0"]);
    assert_eq!(asked.code, 3);
    assert_eq!(
        asked.out,
        "r1 running (tester, round 1 of 5)\nnext: pelta wait r1"
    );

    let cheat = world.pelta(&["answer", "r1", "--pass", "looks fine to me"]);
    assert_eq!(cheat.code, 2);
    assert!(cheat.err.starts_with("error: r1 was not sent to you"));

    let waited = world.pelta(&["wait", "r1"]);
    assert_eq!(waited.code, 0);
    assert_eq!(first_line(&waited.out), "r1 pass (tester, round 1 of 5)");
}

#[test]
fn a_late_answer_is_handed_over_when_the_asker_tries_to_stop() {
    let world = World::new();
    world.agent("slow");
    let asked = world.pelta_as(
        &["ask", "tester", "run the tests", "--wait", "0"],
        &[("PELTA_SESSION", "session-1")],
        "",
    );
    assert_eq!(asked.code, 3);
    world.until_nothing_open();

    let input = hook_input(&world, "session-1", "");
    let stop = world.pelta_as(&["hook", "claude-code", "Stop"], &[], &input);
    let reply: serde_json::Value = serde_json::from_str(&stop.out).unwrap();
    assert_eq!(reply["decision"], "block");
    assert_eq!(
        reply["reason"],
        "Pelta: an answer arrived.\nr1 pass (tester, round 1 of 5)\nall tests passed"
    );

    let again = world.pelta_as(&["hook", "claude-code", "Stop"], &[], &input);
    assert_eq!(again.out, "");
    let other = world.pelta_as(
        &["hook", "claude-code", "Stop"],
        &[],
        &hook_input(&world, "session-2", ""),
    );
    assert_eq!(other.out, "");
}

#[test]
fn setup_and_resume_are_put_to_a_person() {
    let world = World::new();
    world.pelta(&["status"]);
    for command in [
        "cd app && pelta resume",
        "pelta init",
        "pelta runner set claude claude -p",
    ] {
        let ran = world.pelta_as(
            &["hook", "claude-code", "PreToolUse"],
            &[],
            &hook_input(&world, "session-1", command),
        );
        let reply: serde_json::Value = serde_json::from_str(&ran.out).unwrap();
        assert_eq!(
            reply["hookSpecificOutput"]["permissionDecision"], "ask",
            "{command}"
        );
    }
    for harmless in ["pelta status", "cargo test", "echo resume", "pelta runner"] {
        let ran = world.pelta_as(
            &["hook", "claude-code", "PreToolUse"],
            &[],
            &hook_input(&world, "session-1", harmless),
        );
        assert_eq!(ran.out, "", "{harmless}");
    }
}

#[test]
fn init_connects_claude_code_and_can_be_undone() {
    let world = World::new();
    let settings = world.root.join("settings.json");
    std::fs::write(&settings, r#"{"model":"x"}"#).unwrap();
    let file = settings.to_str().unwrap();

    let ran = world.pelta(&["init", "claude", "--file", file]);
    assert_eq!(ran.code, 0, "{}", ran.err);
    assert!(ran
        .out
        .starts_with("Claude Code: connected from its next session"));
    assert!(ran.out.contains(
        "\nclaude: claude -p {prompt} --allowedTools Bash   (not installed)\ncodex: codex exec {prompt}   (not installed)\n"
    ));
    assert!(ran
        .out
        .ends_with("next: install or sign in to one of them, then run `pelta init` again"));
    let written: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&settings).unwrap()).unwrap();
    assert_eq!(written["model"], "x");
    assert_eq!(written["hooks"].as_object().unwrap().len(), 4);

    world.pelta(&["runner", "set", "claude", "my-claude"]);
    world.pelta(&["init", "claude", "--file", file]);
    assert!(world
        .pelta(&["runner"])
        .out
        .contains("claude: my-claude {prompt}"));

    world.pelta(&["init", "claude", "--file", file, "--remove"]);
    let removed: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&settings).unwrap()).unwrap();
    assert_eq!(removed, serde_json::json!({"model": "x"}));
}

#[test]
fn init_leaves_nothing_behind_where_claude_code_is_not_installed() {
    let world = World::new();
    let missing = world.root.join("no-claude");
    let ran = world.pelta_as(
        &["init"],
        &[("CLAUDE_CONFIG_DIR", missing.to_str().unwrap())],
        "",
    );
    assert_eq!(ran.code, 0);
    assert!(ran
        .out
        .starts_with("Claude Code: not found on this computer"));
    assert!(ran
        .out
        .contains("\nclaude: claude -p {prompt}   (not installed)\n"));
    assert!(!missing.exists());
}

#[test]
fn init_connects_each_agent_it_finds_in_that_agents_own_file() {
    let world = World::new();
    let home = world.root.join("codex");
    std::fs::create_dir_all(&home).unwrap();
    let codex = [("CODEX_HOME", home.to_str().unwrap())];
    let file = home.join("hooks.json");

    let ran = world.pelta_as(&["init"], &codex, "");
    assert_eq!(ran.code, 0, "{}", ran.err);
    let mut lines = ran.out.lines();
    assert!(lines
        .next()
        .unwrap()
        .starts_with("Claude Code: not found on this computer"));
    assert_eq!(
        lines.next().unwrap(),
        format!(
            "Codex: connected once you allow Pelta's hooks: type /hooks in Codex ({})",
            file.display()
        )
    );
    assert_eq!(
        lines.next().unwrap(),
        "codex: when another agent asks it, it may run commands and write inside the project on its own, nowhere else"
    );
    assert!(ran.out.contains(
        "\ncodex: codex exec --sandbox workspace-write --add-dir {store} {prompt}   (not installed)\n"
    ));
    let written: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(written["hooks"].as_object().unwrap().len(), 4);
    assert!(written["hooks"]["Stop"][0]["hooks"][0]["command"]
        .as_str()
        .unwrap()
        .ends_with(" hook codex Stop"));

    let removed = world.pelta_as(&["init", "codex", "--remove"], &codex, "");
    assert_eq!(
        removed.out,
        format!("removed Pelta's hooks from {}", file.display())
    );
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "{}\n");
}

#[test]
fn codex_cannot_ask_its_person_so_their_commands_are_refused_with_the_reason() {
    let world = World::new();
    world.pelta(&["status"]);
    let before = |command: &str| {
        world.pelta_as(
            &["hook", "codex", "PreToolUse"],
            &[],
            &hook_input(&world, "session-1", command),
        )
    };
    assert_eq!(
        before("pelta init").out,
        r#"{"hookSpecificOutput":{"hookEventName":"PreToolUse","permissionDecision":"deny","permissionDecisionReason":"This Pelta command is your person's call. Ask them to run it in a terminal."}}"#
    );
    assert_eq!(before("pelta status").out, "");

    let started = world.pelta_as(
        &["hook", "codex", "SessionStart"],
        &[],
        &serde_json::json!({"session_id": "s", "cwd": world.repo(), "source": "startup"})
            .to_string(),
    );
    assert!(started
        .out
        .contains("\"additionalContext\":\"Pelta is installed"));
    assert_eq!(world.pelta(&["hook", "nobody", "Stop"]).out, "");
}

#[test]
fn the_session_that_ran_the_command_is_the_asker() {
    let world = World::new();
    world.agent("slow");
    world.pelta(&["status"]);
    world.pelta_as(
        &["hook", "claude-code", "PreToolUse"],
        &[],
        &hook_input(&world, "session-7", "pelta ask tester 'run the tests'"),
    );
    world.pelta(&["ask", "tester", "run the tests", "--wait", "0"]);
    world.until_nothing_open();
    let stop = world.pelta_as(
        &["hook", "claude-code", "Stop"],
        &[],
        &hook_input(&world, "session-7", ""),
    );
    assert!(stop.out.contains("r1 pass"));
}

#[test]
fn a_new_session_is_told_once_that_pelta_is_here() {
    let world = World::new();
    let start = |source: &str, env: &[(&str, &str)]| {
        let input = serde_json::json!({"session_id": "s", "cwd": world.repo(), "source": source});
        world.pelta_as(
            &["hook", "claude-code", "SessionStart"],
            env,
            &input.to_string(),
        )
    };
    let told = r#"{"hookSpecificOutput":{"hookEventName":"SessionStart","additionalContext":"Pelta is installed on this computer. When your person mentions Pelta, run `pelta --help`."}}"#;
    for source in ["startup", "clear", "compact"] {
        assert_eq!(start(source, &[]).out, told, "{source}");
    }
    assert_eq!(start("resume", &[]).out, "");
    assert_eq!(start("startup", &[("PELTA_REQUEST", "1")]).out, "");
}

#[test]
fn a_hook_never_fails_and_says_nothing_when_there_is_nothing() {
    let world = World::new();
    for (event, input) in [
        ("Stop", "not json"),
        ("PostToolUse", "{}"),
        ("SessionStart", r#"{"session_id":"s"}"#),
        ("SomethingNew", r#"{"session_id":"s"}"#),
    ] {
        let ran = world.pelta_as(&["hook", "claude-code", event], &[], input);
        assert_eq!((ran.code, ran.out.as_str()), (0, ""), "{event}");
    }
    assert!(!world.root.join("home").exists());
}

#[test]
fn mistakes_say_what_to_run_next() {
    let world = World::new();
    for (args, error, next) in [
        (
            vec!["ask", "nobody", "run the tests"],
            "error: no agent named `nobody`",
            "next: pelta runner",
        ),
        (
            vec!["ask", "claude"],
            "error: ask needs an agent and a request",
            "next: pelta ask claude",
        ),
        (
            vec!["answer", "--pass", "ok"],
            "error: no request to answer here",
            "next: only the agent",
        ),
        (
            vec!["wait", "r99"],
            "error: no request r99",
            "next: pelta status",
        ),
        (
            vec!["frobnicate"],
            "error: no command `frobnicate`",
            "next: pelta --help",
        ),
        (
            vec!["init", "nobody"],
            "error: Pelta cannot connect `nobody`",
            "next: pelta init",
        ),
        (
            vec!["init", "--file", "settings.json"],
            "error: --file needs the agent whose file it is",
            "next: pelta init <agent> --file",
        ),
    ] {
        let ran = world.pelta(&args);
        assert_eq!(ran.code, 2, "{args:?}");
        let mut lines = ran.err.lines();
        assert!(
            lines.next().unwrap().starts_with(error),
            "{args:?}: {}",
            ran.err
        );
        assert!(
            lines.next().unwrap().starts_with(next),
            "{args:?}: {}",
            ran.err
        );
    }
}

#[test]
fn an_agent_answering_a_request_cannot_start_another() {
    let world = World::new();
    world.agent("pass");
    let ran = world.pelta_as(
        &["ask", "tester", "run the tests"],
        &[("PELTA_REQUEST", "r1")],
        "",
    );
    assert_eq!(ran.code, 2);
    assert!(ran
        .err
        .starts_with("error: an agent answering a request cannot ask another one"));
}

#[test]
fn an_answering_run_is_never_taken_for_the_asker() {
    let world = World::new();
    world.agent("pass");
    world.pelta(&["status"]);
    let env_file = world.root.join("env");
    let answering = [
        ("PELTA_REQUEST", "r1"),
        ("CLAUDE_ENV_FILE", env_file.to_str().unwrap()),
    ];
    world.pelta_as(
        &["hook", "claude-code", "SessionStart"],
        &answering,
        &hook_input(&world, "session-9", ""),
    );
    world.pelta_as(
        &["hook", "claude-code", "PreToolUse"],
        &answering,
        &hook_input(&world, "session-9", "pelta answer --pass 'ok'"),
    );
    assert!(!env_file.exists());
    assert!(world.ask().out.starts_with("r1 pass"));
    world.pelta(&["ask", "tester", "run the tests", "--wait", "0"]);
    world.until_nothing_open();
    let stop = world.pelta_as(
        &["hook", "claude-code", "Stop"],
        &[],
        &hook_input(&world, "session-9", ""),
    );
    assert_eq!(stop.out, "");
}

#[test]
fn outside_git_the_loop_still_runs() {
    let world = World::new();
    world.agent("fail");
    std::fs::remove_dir_all(world.repo().join(".git")).unwrap();
    let outside = |args: &[&str]| -> Ran {
        world.pelta_as(
            args,
            &[("GIT_CEILING_DIRECTORIES", world.root.to_str().unwrap())],
            "",
        )
    };
    assert_eq!(
        first_line(&outside(&["ask", "tester", "check"]).out),
        "r1 fail (tester, round 1 of 5)"
    );
    assert_eq!(
        first_line(&outside(&["ask", "tester", "check"]).out),
        "r2 fail (tester, round 2 of 5)"
    );
}

#[test]
fn the_screen_serves_one_page_to_this_computer_and_ends_when_it_closes() {
    use std::io::{BufRead, BufReader};
    let world = World::new();
    world.agent("blocked");
    assert_eq!(world.ask().code, 1);

    let shown = world.pelta(&["show", "--print"]);
    assert_eq!(shown.code, 0, "{}", shown.err);
    let (host, secret) = shown
        .out
        .strip_prefix("http://")
        .and_then(|rest| rest.trim_end_matches('/').split_once('/'))
        .expect("an address with a secret in it");
    assert!(host.starts_with("127.0.0.1:"), "{host}");
    assert_eq!(secret.len(), 32);
    let get = |path: &str, host_header: &str| {
        http(
            host,
            &format!("GET {path} HTTP/1.1\r\nHost: {host_header}\r\n\r\n"),
        )
    };
    let post = |action: &str, origin: &str, body: &str| {
        http(
            host,
            &format!(
                "POST /{secret}/{action} HTTP/1.1\r\nHost: {host}\r\n{origin}Content-Length: {}\r\n\r\n{body}",
                body.len()
            ),
        )
    };

    let page = get(&format!("/{secret}/"), host);
    assert!(page.starts_with("HTTP/1.1 200 OK"), "{page}");
    assert!(page.contains("<title>Pelta</title>"));
    let wrong = "0".repeat(32);
    assert!(get(&format!("/{wrong}/"), host).starts_with("HTTP/1.1 404"));
    assert!(get("/", host).starts_with("HTTP/1.1 404"));
    assert!(get(&format!("/{secret}/"), "pelta.example").starts_with("HTTP/1.1 404"));

    let mut events = std::net::TcpStream::connect(host).unwrap();
    write!(
        events,
        "GET /{secret}/events HTTP/1.1\r\nHost: {host}\r\n\r\n"
    )
    .unwrap();
    let mut lines = BufReader::new(events.try_clone().unwrap()).lines();
    let mut next_data = || {
        lines
            .by_ref()
            .map_while(Result::ok)
            .find_map(|line| line.strip_prefix("data: ").map(str::to_string))
            .expect("the screen sends what it shows")
    };
    let data = next_data();
    assert!(data.contains("\"name\":\"repo\""), "{data}");
    assert!(
        data.contains("\"body\":\"run the tests and report\""),
        "{data}"
    );
    assert!(data.contains("\"chain_state\":\"stopped\""), "{data}");

    assert!(post("resume", "", "r1").starts_with("HTTP/1.1 404"));
    assert!(post("resume", "Origin: http://pelta.example\r\n", "r1").starts_with("HTTP/1.1 404"));
    assert_eq!(
        first_line(&world.pelta(&["status"]).out),
        "needs a person: tester could not do r1 (r1)   (then: pelta resume r1)"
    );
    let resumed = post("resume", &format!("Origin: http://{host}\r\n"), "r1");
    assert!(resumed.starts_with("HTTP/1.1 200 OK"), "{resumed}");
    assert!(
        resumed.ends_with("resumed: 1 stopped loop(s) may ask again"),
        "{resumed}"
    );
    assert_eq!(world.pelta(&["status"]).out, "nothing open");
    assert!(next_data().contains("\"chain_state\":\"closed\""));

    drop(lines);
    drop(events);
    let deadline = Instant::now() + Duration::from_secs(30);
    while std::net::TcpStream::connect(host).is_ok() {
        assert!(
            Instant::now() < deadline,
            "the screen kept running after its page closed"
        );
        std::thread::sleep(Duration::from_millis(200));
    }
}
