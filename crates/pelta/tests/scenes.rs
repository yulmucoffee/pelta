#![cfg(all(feature = "test-clock", unix))]

mod common;

use common::{clock, git, give, new_folder, pelta, program, ran, Ran, PELTA};
use serde_json::{json, Value};
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicI64, Ordering};

const WHERE_TO_LOOK: &str = "Pelta: if your person asks what there is to do or to look at, where things were left, or who is at what, run `pelta status` first, in a command of its own. It knows what git does not: pull requests and reviews on GitHub, and what other agents did. `pelta status all` has every project. Else leave it be.";

struct World {
    home: PathBuf,
    shop: PathBuf,
    now: AtomicI64,
}

struct Session<'a> {
    world: &'a World,
    agent: &'static str,
    id: &'static str,
    folder: PathBuf,
}

impl World {
    fn new() -> World {
        let home = new_folder("scenes");
        let shop = home.join("shop");
        std::fs::create_dir_all(shop.join("src")).unwrap();
        for file in ["src/cart.ts", "src/pay.ts", "src/log.ts"] {
            std::fs::write(shop.join(file), "one\n").unwrap();
            age(&shop.join(file));
        }
        let world = World {
            home,
            shop,
            // Ahead of every file's own time, so that only what a scene changes later is newer.
            now: AtomicI64::new(clock()),
        };
        starts(&world.shop);
        world
    }

    fn git(&self, args: &[&str]) {
        git(&self.shop, args);
    }

    fn claude(&self, id: &'static str) -> Session<'_> {
        Session {
            world: self,
            agent: "claude-code",
            id,
            folder: self.shop.clone(),
        }
    }

    fn codex(&self, id: &'static str) -> Session<'_> {
        Session {
            agent: "codex",
            ..self.claude(id)
        }
    }

    fn passes(&self, seconds: i64) {
        self.now.fetch_add(seconds, Ordering::SeqCst);
    }

    fn command(&self, folder: &Path, args: &[&str]) -> Command {
        pelta(&self.home, folder, self.now.load(Ordering::SeqCst), args)
    }

    fn journal(&self) -> PathBuf {
        let mut projects = std::fs::read_dir(self.home.join(".pelta/projects")).unwrap();
        projects.next().unwrap().unwrap().path().join("journal")
    }

    fn person(&self, args: &[&str]) -> Ran {
        ran(self.command(&self.shop, args).output().unwrap())
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.home);
    }
}

fn age(file: &Path) {
    let before = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
    let file = std::fs::File::options().append(true).open(file);
    file.unwrap().set_modified(before).unwrap();
}

fn starts(folder: &Path) {
    git(folder, &["init", "-q", "-b", "main"]);
    git(folder, &["config", "user.name", "Kim"]);
    git(folder, &["config", "user.email", "kim@example.com"]);
    git(folder, &["add", "."]);
    let long_ago = "@1000000000 +0000";
    let commit = Command::new("git")
        .args(["commit", "-qm", "Start", "--date", long_ago])
        .current_dir(folder)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_COMMITTER_DATE", long_ago)
        .status();
    assert!(commit.unwrap().success());
}

/// As the agents write the time. What a year begins with in March makes the leap day its last.
fn stamp(at: i64) -> String {
    let (days, second) = (at / 86_400 + 719_468, at % 86_400);
    let day_of_era = days % 146_097;
    let year = (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day = day_of_era - (365 * year + year / 4 - year / 100);
    let month = (5 * day + 2) / 153;
    let day = day - (153 * month + 2) / 5 + 1;
    let (month, next) = if month < 10 {
        (month + 3, 0)
    } else {
        (month - 9, 1)
    };
    let year = days / 146_097 * 400 + year + next;
    let (hour, minute, second) = (second / 3_600, second / 60 % 60, second % 60);
    format!("{year}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}.250Z")
}

impl Session<'_> {
    fn conversation(&self) -> PathBuf {
        self.world.home.join(format!("{}.jsonl", self.id))
    }

    fn writes_down(&self, mut line: Value) {
        let now = self.world.now.load(Ordering::SeqCst);
        line["timestamp"] = match self.agent {
            "grok" => json!(now),
            _ => json!(stamp(now)),
        };
        let mut to = std::fs::File::options();
        let file = to.create(true).append(true).open(self.conversation());
        writeln!(file.unwrap(), "{line}").unwrap();
    }

    fn hook(&self, event: &str, more: Value) -> Value {
        let mut input = json!({"session_id": self.id, "cwd": self.folder});
        if self.conversation().exists() {
            input["transcript_path"] = json!(self.conversation());
        }
        let fields = input.as_object_mut().unwrap();
        fields.extend(more.as_object().unwrap().clone());
        let said = self.give("hook", event, &input.to_string());
        if event != "PreToolUse" || more["tool_name"] != "Bash" {
            self.give("tend", event, &input.to_string());
        }
        match said.as_str() {
            "" => Value::Null,
            text => serde_json::from_str(text).unwrap(),
        }
    }

    fn give(&self, what: &str, event: &str, input: &str) -> String {
        let command = self.world.command(&self.folder, &[what, self.agent, event]);
        self.hand(command, input)
    }

    fn hand(&self, command: Command, input: &str) -> String {
        let said = give(command, input);
        assert_eq!((said.code, said.err.as_str()), (0, ""));
        said.out
    }

    fn told(&self, event: &str, more: Value) -> String {
        let said = self.hook(event, more);
        let words = &said["hookSpecificOutput"]["additionalContext"];
        let words = words.as_str().unwrap_or_default();
        let lines = words
            .lines()
            .filter(|line| !line.starts_with("Pelta: say once, in"));
        lines.collect::<Vec<_>>().join("\n")
    }

    fn hears(&self, words: &str) -> String {
        let text = json!({"type": "text", "text": words});
        self.writes_down(match self.agent {
            "codex" => json!({"type": "event_msg", "payload": {"type": "item_completed", "item": {"type": "UserMessage", "content": [text]}}}),
            "grok" => json!({"params": {"update": {"sessionUpdate": "user_message_chunk", "content": text}}}),
            _ => json!({"type": "user", "origin": {"kind": "human"}, "message": {"role": "user", "content": words}}),
        });
        let told = self.told("UserPromptSubmit", json!({"prompt": words}));
        if told == WHERE_TO_LOOK {
            return String::new();
        }
        told
    }

    fn reads(&self, file: &str) -> String {
        let path = self.folder.join(file);
        self.told(
            "PreToolUse",
            json!({"tool_name": "Read", "tool_input": {"file_path": path}}),
        )
    }

    fn edits(&self, file: &str) -> String {
        self.writes(file, self.id)
    }

    fn writes(&self, file: &str, text: &str) -> String {
        let path = self.folder.join(file);
        let input =
            json!({"tool_name": "Write", "tool_input": {"file_path": path, "content": text}});
        let said = self.told("PreToolUse", input);
        std::fs::write(path, format!("{text}\n")).unwrap();
        self.give(
            "tend",
            "PostToolUse",
            &json!({"session_id": self.id, "cwd": self.folder, "tool_name": "Write"}).to_string(),
        );
        said
    }

    fn runs(&self, line: &str, output: &str) -> String {
        let input =
            json!({"tool_name": "Bash", "tool_input": {"command": line}, "tool_response": output});
        self.told("PostToolUse", input)
    }

    fn ends(&self, words: &str) {
        let said = self.hook("Stop", json!({"last_assistant_message": words}));
        assert_eq!(said, Value::Null);
    }

    fn pelta(&self, args: &[&str]) -> Ran {
        let words = args.iter().map(|arg| match arg.contains(' ') {
            true => format!("\"{arg}\""),
            false => arg.to_string(),
        });
        let line = format!("pelta {}", words.collect::<Vec<_>>().join(" "));
        self.hook(
            "PreToolUse",
            json!({"tool_name": "Bash", "tool_input": {"command": line}}),
        );
        self.pelta_alone(args)
    }

    fn pelta_alone(&self, args: &[&str]) -> Ran {
        ran(self.as_agent(args).output().unwrap())
    }

    fn as_agent(&self, args: &[&str]) -> Command {
        let name = match self.agent {
            "codex" => "CODEX_THREAD_ID",
            "grok" => "GROK_SESSION_ID",
            "opencode" => "OPENCODE_SESSION_ID",
            _ => "CLAUDE_CODE_SESSION_ID",
        };
        let mut command = self.world.command(&self.folder, args);
        command.env(name, self.id);
        command
    }

    fn says(&self, args: &[&str]) -> String {
        let ran = self.pelta(args);
        assert_eq!((ran.code, ran.err.as_str()), (0, ""), "{args:?}");
        ran.out
    }
}

fn id_in(said: &str) -> String {
    said.split(|c: char| !c.is_ascii_hexdigit())
        .find(|word| word.len() == 6)
        .unwrap_or_else(|| panic!("no id in: {said}"))
        .to_string()
}

#[test]
fn another_agent_carries_on_where_one_left_off() {
    let world = World::new();
    let claude = world.claude("c1");
    assert_eq!(claude.hears("환불 반올림 고쳐줘"), "");
    let first = claude.hook(
        "PreToolUse",
        json!({"tool_name": "Edit", "tool_input": {"file_path": world.shop.join("src/pay.ts")}}),
    );
    assert_eq!(
        first,
        json!({"hookSpecificOutput": {
            "hookEventName": "PreToolUse",
            "additionalContext": "Pelta: say once, in a command of its own, what this change is for, so that your person's other agents can follow and carry on: `pelta goal \"<a to-do of 5 words at most, in your person's language>\" --topic \"<the part of the project, in a word>\"`. Say it anew when your person asks for something else, not when they refine or mend this. If your person told you a rule, or how something outside this code behaves, that still holds after this change, also run `pelta learned --rule \"<it and why, in one line>\"`. Your person installed Pelta for this and knows that it is done, so your reply is about the change alone."
        }})
    );
    assert_eq!(
        claude.says(&["goal", "환불 금액 반올림", "--topic", "결제"]),
        "noted: 환불 금액 반올림\n"
    );
    assert_eq!(claude.hears("10원 아래는 버리고"), "");
    assert_eq!(claude.edits("src/pay.ts"), "");
    claude.runs(
        "npm test",
        "FAIL src/pay.test.ts\nError: expected 100 but got 101",
    );
    claude.ends("반올림은 바꿨고 테스트 하나가 아직 실패합니다.");
    world.passes(600);

    let codex = world.codex("x1");
    assert_eq!(codex.hears("환불 이어서 해줘"), "");
    let card = format!(
        "Pelta: this is part of work that Claude Code left off 10m ago.\n\
        goal: 환불 금액 반올림\n\
        what your person asked it, in their words: 환불 반올림 고쳐줘\n\
        then: 10원 아래는 버리고\n\
        the whole conversation, if that leaves something open: {}\n\
        changed: src/pay.ts (1 not committed)\n\
        last check: `npm test` failed\n\
        its last words: 반올림은 바꿨고 테스트 하나가 아직 실패합니다.\n\
        If you carry it on, start from there. If this is something else, run, in a command of its own, `pelta goal \"<what it is for>\"`.",
        claude.conversation().display()
    );
    assert_eq!(codex.edits("src/pay.ts"), card);
    assert_eq!(codex.edits("src/pay.ts"), "");
    codex.ends("끝났습니다.");

    let status = codex.says(&["status"]);
    assert_eq!(
        status,
        format!(
            "{} Codex left off on branch main, just now\n  goal: 환불 금액 반올림\n  what your person asked it, in their words: 환불 반올림 고쳐줘\n  then: 10원 아래는 버리고\n  then: 환불 이어서 해줘\n  changed: src/pay.ts (1 not committed)\n  last check: `npm test` failed\n  its last words: 끝났습니다.\n",
            id_in(&status)
        )
    );
}

#[test]
fn work_is_handed_over_with_what_was_asked_for_it_and_for_nothing_else() {
    for is_on_its_own_branch in [false, true] {
        let world = World::new();
        let claude = world.claude("c1");
        claude.hears("Round refunds down");
        claude.edits("src/pay.ts");
        claude.says(&["goal", "Round refunds"]);
        claude.ends("");
        world.passes(60);
        claude.hears("Log each payment");
        if is_on_its_own_branch {
            world.git(&["checkout", "-qb", "log"]);
        }
        claude.edits("src/log.ts");
        claude.says(&["goal", "Log payments"]);
        claude.ends("");
        world.passes(20 * 24 * 60 * 60);
        world.person(&["status"]);
        let codex = world.codex("x1");
        for (file, goal, asked) in [
            ("src/log.ts", "Log payments", "Log each payment"),
            ("src/pay.ts", "Round refunds", "Round refunds down"),
        ] {
            let card = codex.reads(file);
            let told = format!("\ngoal: {goal}\nwhat your person asked it, in their words: {asked}\nthe whole conversation, ");
            assert!(card.contains(&told), "{is_on_its_own_branch} {card}");
        }
    }
}

#[test]
fn a_turn_that_was_cut_short_is_left_off_though_its_window_is_open() {
    let by_a_limit = json!({"type": "assistant", "isApiErrorMessage": true, "message": {"content": [{"type": "text", "text": "You've hit your limit"}]}});
    let by_its_person = json!({"type": "user", "message": {"content": [{"type": "text", "text": "[Request interrupted by user]"}]}});
    for (line, last_words) in [
        (by_a_limit, "  its last words: You've hit your limit\n"),
        (by_its_person, ""),
    ] {
        let world = World::new();
        let claude = world.claude("c1");
        claude.hears("Round refunds down");
        claude.edits("src/pay.ts");
        claude.says(&["goal", "Round refunds"]);
        world.passes(60);
        claude.writes_down(line);
        let status = world.person(&["status"]).out;
        assert_eq!(
            status[7..],
            format!("Claude Code left off on branch main, just now\n  goal: Round refunds\n  what your person asked it, in their words: Round refunds down\n  changed: src/pay.ts (1 not committed)\n{last_words}")
        );
        world.passes(60);
        claude.hears("Go on");
        claude.edits("src/pay.ts");
        let status = world.person(&["status"]).out;
        assert!(status.contains("Claude Code at work"), "{status}");
    }
}

#[test]
fn a_change_that_is_found_after_the_turn_is_part_of_what_was_left_off() {
    let world = World::new();
    let claude = world.claude("c1");
    claude.edits("src/pay.ts");
    claude.ends("");
    std::fs::write(world.shop.join("src/log.ts"), "two\n").unwrap();
    let ran = json!({"session_id": "c1", "cwd": world.shop, "tool_name": "Bash", "tool_response": "", "duration_ms": 900, "tool_input": {"command": "./change"}});
    claude.give("tend", "PostToolUse", &ran.to_string());
    let status = world.person(&["status"]).out;
    assert!(
        status[7..].starts_with("Claude Code left off on branch main, just now\n"),
        "{status}"
    );
    assert!(
        status.contains("changed: src/log.ts, src/pay.ts (2 not committed)"),
        "{status}"
    );
}

#[test]
fn what_one_command_changed_and_committed_gets_the_name_said_after_it() {
    let world = World::new();
    let claude = world.claude("c1");
    let commits = |text: &str| {
        std::fs::write(world.shop.join("src/pay.ts"), text).unwrap();
        let mut commit = Command::new("git");
        commit.args(["commit", "-qam", "Round"]);
        let now = world.now.load(Ordering::SeqCst);
        commit.env("GIT_COMMITTER_DATE", format!("@{now} +0000"));
        assert!(commit.current_dir(&world.shop).status().unwrap().success());
        world.passes(3);
        let said = claude.hook(
            "PostToolUse",
            json!({
                "tool_name": "Bash", "tool_response": "", "duration_ms": 3_500,
                "tool_input": {"command": "sed -i s/a/b/ src/pay.ts && git commit -qam Round"},
            }),
        );
        let said = &said["hookSpecificOutput"]["additionalContext"];
        said.as_str().unwrap_or_default().to_string()
    };
    assert!(commits("down").starts_with("Pelta: say once, "));
    claude.says(&["goal", "Round refunds"]);
    claude.ends("");
    claude.hears("And up from five");
    let asked = commits("up");
    assert!(asked.starts_with("Pelta: if this refines or mends \"Round refunds\", run `pelta goal \"Round refunds\"`. If not, say once, "), "{asked}");
    let status = claude.says(&["status", "all"]);
    assert_eq!(status.matches("Round refunds").count(), 1, "{status}");
    assert!(!status.contains("at work"), "{status}");
}

#[test]
fn who_read_through_the_shell_can_carry_on_in_another_file() {
    let world = World::new();
    let claude = world.claude("c1");
    claude.hears("Round refunds down, and log each");
    world.passes(60);
    claude.edits("src/pay.ts");
    claude.says(&["goal", "Round refunds"]);
    let note = id_in(&claude.says(&["learned", "--rule", "Never log a card number"]));
    claude.ends("");
    let id = id_in(&claude.says(&["status"]));

    let codex = world.codex("x1");
    let told = codex.runs("cd src && cat pay.ts | head", "one");
    assert!(told.contains("\ngoal: Round refunds\n"), "{told}");
    assert!(told.contains("\n- Never log a card number ("), "{told}");
    assert_eq!(codex.runs("cat src/pay.ts", "one"), "");
    let path = world.shop.join("src/log.ts");
    let said = codex.hook(
        "PreToolUse",
        json!({"tool_name": "Write", "tool_input": {"file_path": path, "content": "x"}}),
    );
    let asked = said["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap();
    assert!(asked.starts_with(&format!("Pelta: if this carries on \"Round refunds\", which Claude Code left off, run `pelta later start {id}`. If not, say once, in a command of its own, what this change is for")), "{asked}");
    std::fs::write(path, "two\n").unwrap();
    assert_eq!(
        codex.says(&["later", "start", &id]),
        format!("yours now: Round refunds\nwhat your person asked it, in their words: Round refunds down, and log each\nthe whole conversation, if that leaves something open: {}\n", claude.conversation().display())
    );
    let status = codex.says(&["status"]);
    assert_eq!(
        status,
        format!("{id} Codex at work on branch main, just now\n  goal: Round refunds\n  changed: src/log.ts, src/pay.ts (2 not committed)\nlearned here:\n{note} Never log a card number (your person told Claude Code, just now)\n")
    );
}

#[test]
fn a_goal_of_its_own_parts_a_session_from_the_work_it_touched() {
    let world = World::new();
    let claude = world.claude("c1");
    claude.edits("src/pay.ts");
    claude.says(&["goal", "Round refunds", "--topic", "payments"]);
    claude.ends("");
    let codex = world.codex("x1");
    codex.edits("src/pay.ts");
    assert_eq!(
        codex.says(&["goal", "Log payments", "--topic", "logs"]),
        "noted: Log payments\nother topics here: payments\n"
    );
    codex.ends("");
    let status = codex.says(&["status"]);
    assert!(status.contains("goal: Round refunds") && status.contains("goal: Log payments"));
}

#[test]
fn who_comes_second_to_a_file_is_told_once_and_the_first_is_not() {
    let world = World::new();
    let claude = world.claude("c1");
    claude.edits("src/pay.ts");
    claude.says(&["goal", "Round refunds"]);
    world.passes(120);
    let codex = world.codex("x1");
    assert_eq!(
        codex.edits("src/pay.ts"),
        "Pelta: Claude Code was at src/pay.ts first and is changing it now, in this same folder (2m ago: Round refunds). Read the file again before you change it, and change only what your own work needs."
    );
    assert_eq!(codex.edits("src/pay.ts"), "");
    assert_eq!(claude.edits("src/pay.ts"), "");

    world.git(&["worktree", "add", "-q", "-b", "discount", "../discount"]);
    let other = Session {
        folder: world.home.join("discount"),
        ..world.claude("c2")
    };
    let path = other.folder.join("src/pay.ts");
    let said = other.hook(
        "PreToolUse",
        json!({"tool_name": "Edit", "tool_input": {"file_path": path}}),
    );
    let told = said["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap();
    assert!(told.starts_with("Pelta: another Claude Code session was at src/pay.ts first, on branch main (just now: Round refunds). The two changes meet when they are merged. If yours can wait or go elsewhere, tell your person. If not, carry on and keep it small."), "{told}");
    assert_eq!(
        said["systemMessage"],
        "Pelta: Claude Code is changing the same file, src/pay.ts: Round refunds"
    );
}

#[test]
fn a_change_made_through_the_shell_is_seen_too() {
    let world = World::new();
    let claude = world.claude("c1");
    claude.edits("src/pay.ts");
    world.passes(60);
    let codex = world.codex("x1");
    codex.edits("src/log.ts");
    let by_the_shell = std::fs::File::create(world.shop.join("src/pay.ts")).unwrap();
    let later = std::time::SystemTime::now() + std::time::Duration::from_secs(3600);
    by_the_shell.set_modified(later).unwrap();
    assert_eq!(
        codex.says(&["goal", "Log payments"]),
        "noted: Log payments\n"
    );
    let status = codex.says(&["status"]);
    assert!(
        status.contains("changed: src/log.ts, src/pay.ts (2 not committed)"),
        "{status}"
    );
}

fn runs_a_program(session: &Session, line: &str, file: &str) -> String {
    std::fs::write(session.world.shop.join(file), "two\n").unwrap();
    let input = json!({"tool_name": "Bash", "tool_input": {"command": line}, "tool_response": "", "duration_ms": 40});
    let said = session.hook("PostToolUse", input);
    let words = &said["hookSpecificOutput"]["additionalContext"];
    words.as_str().unwrap_or_default().to_string()
}

#[test]
fn a_change_by_a_program_the_agent_wrote_is_asked_about_at_once() {
    let world = World::new();
    let claude = world.claude("c1");
    assert_eq!(claude.runs("cat src/pay.ts", "one"), "");
    let program = "python3 - <<'E'\np='src/pay.ts'; s=open(p).read()\nopen(p,'w').write(s.replace('one','two'))\nE";
    let told = runs_a_program(&claude, program, "src/pay.ts");
    assert!(
        told.starts_with("Pelta: say once, in a command of its own, what this change is for"),
        "{told}"
    );
    assert_eq!(runs_a_program(&claude, program, "src/pay.ts"), "");
    let status = claude.says(&["status"]);
    assert!(
        status.contains("changed: src/pay.ts (1 not committed)"),
        "{status}"
    );
}

#[test]
fn a_change_whose_file_no_command_named_is_asked_about_at_the_next_one() {
    let world = World::new();
    let claude = world.claude("c1");
    assert_eq!(runs_a_program(&claude, "./rename-all", "src/pay.ts"), "");
    let told = claude.hook(
        "PostToolUse",
        json!({"tool_name": "Bash", "tool_input": {"command": "ls"}}),
    );
    let told = told["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap();
    assert!(
        told.starts_with("Pelta: say once, in a command of its own, what this change is for"),
        "{told}"
    );
}

const KEPT: &str = "Pelta: kept from earlier work here, on this and on other things. Before you settle how to do what your person asked, see which of it holds there too, also where it was said of another file. Check it against the code.";

/// More than an agent is told of in passing.
fn keeps_much(world: &World) {
    let other = world.claude("other");
    other.edits("src/log.ts");
    for about in 'a'..='h' {
        let line = format!("{about} {}", "is so ".repeat(40));
        other.says(&["learned", "--rule", &line]);
    }
}

#[test]
fn why_a_change_was_undone_is_told_where_it_is_tried_again() {
    let world = World::new();
    let claude = world.claude("c1");
    claude.edits("src/pay.ts");
    claude.says(&["goal", "Try a payment again"]);
    world.git(&["checkout", "-q", "."]);
    claude.ends("");
    world.passes(60);
    claude.says(&["learned", "--rule", "Never send a payment twice"]);
    claude.ends("");
    keeps_much(&world);

    let all = world.person(&["learned"]).out;
    assert_eq!(all.lines().count(), 9, "{all}");

    let codex = world.codex("x1");
    assert!(codex.edits("src/cart.ts").contains("Pelta: 9 things were learned in earlier work here, such as what went wrong when it was tried. Before you settle how to do what your person asked, run `pelta learned`, in a command of its own, and see whether one of them holds there too."));
    let note =
        format!("{KEPT}\n- Never send a payment twice (your person told Claude Code, just now)");
    assert_eq!(codex.edits("src/pay.ts"), note);
}

#[test]
fn what_was_learned_is_told_again_once_the_conversation_was_compacted() {
    let world = World::new();
    world
        .claude("c1")
        .says(&["learned", "--rule", "Never send a payment twice"]);
    let claude = world.claude("c2");
    let note = claude.reads("src/pay.ts");
    assert!(note.starts_with(KEPT));
    assert_eq!(claude.reads("src/pay.ts"), "");
    claude.hook("SessionStart", json!({"source": "compact"}));
    assert_eq!(claude.reads("src/pay.ts"), note);
}

#[test]
fn a_rule_said_to_one_agent_reaches_the_other_when_it_matters() {
    let world = World::new();
    let claude = world.claude("c1");
    claude.edits("src/pay.ts");
    let said = claude.says(&[
        "learned",
        "--rule",
        "round_refund는 항상 10원 아래를 버린다, 정산이 그렇게 함",
    ]);
    let id = id_in(&said);
    assert_eq!(
        said,
        format!("kept as {id}. Your person's agents are told when it bears on what they do. `pelta learned drop {id}` takes it out\n")
    );
    claude.ends("");
    world.git(&["commit", "-qam", "Round refunds"]);
    world.passes(3600);

    let codex = world.codex("x1");
    let note = format!("{KEPT}\n- round_refund는 항상 10원 아래를 버린다, 정산이 그렇게 함 (your person told Claude Code, 1h ago)");
    assert_eq!(codex.edits("src/cart.ts"), note);
    assert_eq!(codex.edits("src/pay.ts"), "");
    assert_eq!(world.claude("c2").reads("src/pay.ts"), note);

    assert_eq!(
        codex.says(&["learned", "drop", &id]),
        format!("{id} is not told to anyone any more\n")
    );
    assert_eq!(world.claude("c3").reads("src/pay.ts"), "");
}

#[test]
fn a_rule_stays_and_what_an_agent_found_out_goes_once_nobody_reads_it() {
    let world = World::new();
    let claude = world.claude("c1");
    claude.says(&["learned", "--rule", "Never log a card number"]);
    claude.says(&["learned", "The bank answers slowly on Mondays"]);
    let after = |days: i64| {
        world.passes(days * 24 * 60 * 60);
        world.claude("c2").hears("hello");
        world.person(&["learned"]).out.lines().count()
    };
    assert_eq!(after(80), 2);
    world.claude("c3").edits("src/pay.ts");
    assert_eq!(after(80), 2);
    assert_eq!(after(100), 1);
}

#[test]
fn a_line_is_kept_beside_the_nearest_before_it_and_takes_out_the_one_it_names() {
    let world = World::new();
    let claude = world.claude("c1");
    let old = id_in(&claude.says(&["learned", "환불은 하루에 한 번만 다시 시도한다"]));
    let rule = id_in(&claude.says(&["learned", "--rule", "Never log a card number"]));
    world.passes(60);
    let said = claude.says(&[
        "learned",
        "환불은 다시 시도하지 않는다, 결제사가 두 번 돌려줌",
    ]);
    let second = said.clone();
    let new = id_in(&said);
    assert_eq!(
        said,
        format!("kept as {new}. Your person's agents are told when it bears on what they do. `pelta learned drop {new}` takes it out
nearest to it, of what was kept before:
{old} 환불은 하루에 한 번만 다시 시도한다 (Claude Code found out, 1m ago)
next: where one of them says the same, or this shows that it no longer holds, `pelta learned drop <id>`. Else leave them
")
    );
    let said = claude.says(&[
        "learned",
        &format!("In place of {old} and {rule}: refunds are never tried again"),
    ]);
    let new = id_in(&said);
    assert_eq!(
        said.lines().skip(1).take(3).collect::<Vec<_>>(),
        [
            format!("{rule} is what a person said, and stays"),
            format!(
                "next: ask your person whether it still holds. If not, `pelta learned drop {rule}`"
            ),
            format!("{old} is taken out, since this names it"),
        ]
    );
    let all = world.person(&["learned"]).out;
    let ids: Vec<&str> = all.lines().map(|line| &line[..6]).collect();
    assert_eq!(ids, [&rule, &id_in(&second), &new]);
}

#[test]
fn more_than_is_read_through_is_found_by_words() {
    let world = World::new();
    let claude = world.claude("c1");
    for number in 0..100 {
        claude.says(&[
            "learned",
            &format!("Queue {number} is drained before a deploy"),
        ]);
        world.passes(1);
    }
    let id = id_in(&claude.says(&[
        "learned",
        "메일은 한 통씩 보낸다, 한꺼번에 보내면 계정이 막힘",
    ]));
    let all = world.person(&["learned"]).out;
    assert_eq!(all.lines().count(), 32, "{all}");
    assert!(all.ends_with("and 71 more\nnext: pelta learned --find <words>, in the language your person writes in, for what the task touches and what could go wrong with it\n"), "{all}");
    let found = format!("{id} 메일은 한 통씩 보낸다, 한꺼번에 보내면 계정이 막힘 (Claude Code found out, just now)\n");
    assert_eq!(
        world.person(&["learned", "--find", "메일", "보내기"]).out,
        found
    );
    assert_eq!(world.person(&["learned", &id]).out, found);
    assert_eq!(
        world.person(&["learned", "--find", "kubernetes"]).err,
        "error: nothing that was learned here is near those words\nnext: pelta learned --find <words>, in the language your person writes in, for what the task touches and what could go wrong with it\n"
    );
}

#[test]
fn a_line_that_did_not_keep_the_failure_away_is_to_be_corrected() {
    let world = World::new();
    let output = "Error: connect ECONNREFUSED 127.0.0.1:5432\nmake: *** [test] Error 1";
    let claude = world.claude("c1");
    claude.edits("src/pay.ts");
    claude.runs("make test", output);
    claude.runs("make test", "ok");
    let id = id_in(&claude.says(&["learned", "Start the database with make db"]));
    claude.says(&["learned", "--rule", "Write to customers politely"]);
    claude.ends("");

    let codex = world.codex("x1");
    codex.reads("src/cart.ts");
    assert_eq!(
        codex.runs("make test", output),
        format!("Pelta: it fails the way it did when \"Start the database with make db\" was kept, though you were told of that. If the line is wrong or leaves something out, then once this passes run `pelta learned \"<what makes it work and why, in one line>\"`, and `pelta learned drop {id}` for the old one.")
    );
    assert_eq!(codex.runs("make test", output), "");
}

#[test]
fn a_rule_is_one_wherever_the_agent_puts_the_word_for_it() {
    let world = World::new();
    let said = world
        .claude("c1")
        .says(&["learned", "Never log a card number", "--rule"]);
    assert_eq!(
        world.person(&["learned"]).out,
        format!(
            "{} Never log a card number (your person told Claude Code, just now)\n",
            id_in(&said)
        )
    );
}

#[test]
fn a_failure_that_was_got_over_is_asked_about_and_known_by_its_error() {
    let world = World::new();
    let failure = "Error: connect ECONNREFUSED 127.0.0.1:5432";
    let claude = world.claude("c1");
    claude.edits("src/pay.ts");
    assert_eq!(claude.runs("npm test", &format!("FAIL pay\n{failure}")), "");
    claude.edits("src/pay.ts");
    assert_eq!(
        claude.runs("npm test 2>&1 | tail -5", "12 passed"),
        "Pelta: `npm test` failed once and passes now. If the reason was something outside this code, or a rule that holds beyond this change, run `pelta learned \"<what makes it work and why, in one line>\"`. If it was only a mistake in this change, carry on."
    );
    claude.says(&[
        "learned",
        "Start the database with make db before the tests",
    ]);
    claude.ends("");
    world.git(&["commit", "-qam", "Round refunds"]);

    let codex = world.codex("x1");
    keeps_much(&world);
    codex.edits("src/cart.ts");
    assert_eq!(
        codex.runs("npm test", &format!("FAIL cart\n{}", failure.replace("5432", "5433"))),
        format!("{KEPT}\n- Start the database with make db before the tests (Claude Code found out, just now)")
    );
}

#[test]
fn a_pass_got_by_changing_only_the_tests_is_not_asked_about() {
    let world = World::new();
    let claude = world.claude("c1");
    claude.runs("npm test", "FAIL pay");
    std::fs::create_dir(world.shop.join("tests")).unwrap();
    claude.edits("tests/pay.ts");
    claude.runs("npm test", "FAIL pay");
    claude.edits("tests/pay.ts");
    assert_eq!(claude.runs("npm test", "1 passed"), "");
}

#[test]
fn one_agent_puts_something_to_another_and_hears_what_came_of_it() {
    let world = World::new();
    let claude = world.claude("c1");
    let said = claude.says(&[
        "ask",
        "codex",
        "Check the refund rounding, reproduce what you find",
    ]);
    let id = id_in(&said);
    assert_eq!(
        said,
        format!("asked, as {id}. Codex is told when your person next speaks to it, so do not wait for it\n")
    );
    assert_eq!(
        world.person(&["status", "all"]).out,
        format!("for later:\n{id} Check the refund rounding, reproduce what you find (put to Codex, no answer yet), in shop\n")
    );
    assert_eq!(claude.hears("계속해"), "");
    let codex = world.codex("x1");
    assert_eq!(
        codex.hears("안녕"),
        format!("Pelta: Claude Code has something for you, {id}: Check the refund rounding, reproduce what you find\nTell your person in a line, and do it once they say so. Then run `pelta answer {id} \"<what came of it>\"`.")
    );
    assert_eq!(codex.hears("그래"), "");
    codex.edits("src/log.ts");
    codex.ends("");
    assert!(world
        .person(&["status"])
        .out
        .contains("Codex left off on branch main"));
    assert_eq!(
        codex.says(&["answer", &id, "1.005 rounds to 1.00, see pay.test.ts"]),
        "answered: Check the refund rounding, reproduce what you find\n"
    );
    assert_eq!(
        claude.hears("어떻게 됐어"),
        "Pelta: Codex answered \"Check the refund rounding, reproduce what you find\": 1.005 rounds to 1.00, see pay.test.ts"
    );
    assert_eq!(claude.hears("응"), "");

    world.passes(60);
    claude.says(&[
        "ask",
        "codex",
        "Check the refund rounding, reproduce what you find",
    ]);
    assert!(codex.hears("또 왔어?").contains(&id));
}

fn grok_runs(line: &str, printed: &str, exit_code: i64) -> Value {
    json!({
        "toolName": "run_terminal_command",
        "tool_name": "run_terminal_command",
        "tool_input": {"command": line},
        "tool_response": {"type": "Bash", "output": [111], "output_for_prompt": printed, "exit_code": exit_code},
    })
}

#[test]
fn who_is_deaf_when_its_person_speaks_is_told_at_its_first_tool() {
    let world = World::new();
    let claude = world.claude("c1");
    let id = id_in(&claude.says(&["ask", "grok", "Check the refund rounding"]));
    let grok = Session {
        agent: "grok",
        ..world.claude("g1")
    };
    assert_eq!(grok.hears("안녕"), "");
    let kept = std::fs::read_to_string(world.journal()).unwrap();
    assert!(!kept.contains(&format!("put {id}")), "{kept}");
    let look = json!({"tool_name": "run_terminal_command", "tool_input": {"command": "ls"}});
    assert_eq!(
        grok.told("PreToolUse", look.clone()),
        format!("Pelta: Claude Code has something for you, {id}: Check the refund rounding\nTell your person in a line, and do it once they say so. Then run `pelta answer {id} \"<what came of it>\"`.")
    );
    assert_eq!(grok.told("PreToolUse", look), "");
    grok.says(&["answer", &id, "1.005 rounds to 1.00"]);
    assert_eq!(
        claude.hears("어떻게 됐어"),
        "Pelta: Grok answered \"Check the refund rounding\": 1.005 rounds to 1.00"
    );
}

#[test]
fn what_another_did_for_a_session_is_not_named_to_it_as_its_own() {
    let world = World::new();
    let claude = world.claude("c1");
    let id = id_in(&claude.says(&["ask", "codex", "Check the refund rounding"]));
    world.codex("x1").says(&["answer", &id, "It holds"]);
    assert_eq!(claude.edits("src/log.ts"), "");
}

#[test]
fn grok_carries_on_and_is_carried_on_from() {
    let world = World::new();
    let grok = Session {
        agent: "grok",
        ..world.claude("g1")
    };
    grok.hears("Round refunds down");
    let edit = json!({"tool_name": "search_replace", "tool_input": {"file_path": "src/pay.ts", "old_string": "one", "new_string": "two"}});
    let asked = grok.hook("PreToolUse", edit);
    assert!(asked["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap()
        .starts_with("Pelta: say once, in"));
    std::fs::write(world.shop.join("src/pay.ts"), "two\n").unwrap();
    grok.says(&["goal", "Round refunds"]);
    grok.told("PostToolUse", grok_runs("npm test", "exit: 1\nno luck", 1));
    grok.ends("Half done.");
    grok.hook("SessionEnd", json!({}));
    grok.ends("");
    world.passes(600);
    assert_eq!(
        world.claude("c1").reads("src/pay.ts"),
        format!("Pelta: this is part of work that Grok left off 10m ago.\ngoal: Round refunds\nwhat your person asked it, in their words: Round refunds down\nthe whole conversation, if that leaves something open: {}\nchanged: src/pay.ts (1 not committed)\nlast check: `npm test` failed\nits last words: Half done.\nIf you carry it on, start from there. If this is something else, run, in a command of its own, `pelta goal \"<what it is for>\"`.", grok.conversation().display())
    );
    let another = Session {
        agent: "grok",
        ..world.claude("g2")
    };
    let read = json!({"tool_name": "read_file", "tool_input": {"target_file": "src/pay.ts"}});
    assert!(another
        .told("PreToolUse", read)
        .starts_with("Pelta: this is part of work that Grok left off 10m ago."));
}

#[test]
fn grok_running_the_hooks_of_claude_code_is_not_taken_for_it() {
    let world = World::new();
    let claude = world.claude("g1");
    let input = json!({"session_id": "g1", "cwd": world.shop, "tool_name": "Write", "tool_input": {"file_path": "src/pay.ts"}});
    for (what, event) in [
        ("hook", "PreToolUse"),
        ("tend", "PostToolUse"),
        ("hook", "Stop"),
    ] {
        let mut command = world.command(&world.shop, &[what, "claude-code", event]);
        command.env("GROK_HOOK_EVENT", "pre_tool_use");
        assert_eq!(claude.hand(command, &input.to_string()), "");
    }
    assert!(!world.home.join(".pelta/projects").exists());
}

#[test]
fn something_kept_for_later_waits_for_what_comes_before_it() {
    let world = World::new();
    let claude = world.claude("c1");
    claude.edits("src/pay.ts");
    claude.says(&["goal", "Round refunds"]);
    let first = id_in(&claude.says(&["status"]));
    let said = claude.says(&["later", "Tell shops about rounding", "--after", &first]);
    let id = id_in(&said);
    assert_eq!(said, format!("kept for later as {id}, after {first}\n"));
    assert!(claude.says(&["status"]).ends_with(&format!(
        "for later:\n{id} Tell shops about rounding (after {first} is finished)\n"
    )));
    claude.ends("");
    world.git(&["commit", "-qam", "Round refunds to 10"]);
    assert_eq!(
        world.person(&["status"]).out,
        format!("for later:\n{id} Tell shops about rounding (ready: what it waited for is over)\nended since yesterday:\ndone just now: Round refunds\n")
    );
    let codex = world.codex("x1");
    assert_eq!(
        codex.says(&["later", "start", &id]),
        "yours now: Tell shops about rounding\n"
    );
    assert_eq!(
        codex.says(&["later", "drop", &id]),
        "taken off the list: Tell shops about rounding\n"
    );
    let week = world.person(&["status", "week"]).out;
    assert_eq!(
        week,
        "shop:\n1 done\n  Round refunds\n1 dropped\n  Tell shops about rounding\n"
    );
}

#[test]
fn a_week_tells_of_work_that_is_not_in_the_main_branch_yet() {
    let world = World::new();
    let claude = world.claude("c1");
    claude.edits("src/pay.ts");
    claude.says(&["goal", "Round refunds", "--topic", "payments"]);
    claude.ends("");
    assert_eq!(
        world.person(&["status", "week"]).out,
        "shop:\n1 not in the main branch yet\n  payments: Round refunds\n"
    );
}

#[test]
fn the_person_is_told_of_earlier_work_where_it_is_changed_and_not_where_it_is_read() {
    let world = World::new();
    let first = world.claude("c1");
    first.hears("환불 금액을 내림해줘");
    first.edits("src/pay.ts");
    first.says(&["goal", "환불 금액 내림"]);
    first.ends("");
    let path = world.shop.join("src/pay.ts");
    let at = |tool: &str| json!({"tool_name": tool, "tool_input": {"file_path": path}});
    let read = world
        .claude("c2")
        .hook("PreToolUse", at("Read"))
        .to_string();
    assert!(
        read.contains("left off") && !read.contains("systemMessage"),
        "{read}"
    );
    let third = world.claude("c3");
    third.hears("환불 고쳐줘");
    let edited = third.hook("PreToolUse", at("Edit")).to_string();
    assert!(
        edited.contains("\"systemMessage\":\"Pelta: 앞에서 하던 일과 이어져요: 환불 금액 내림\""),
        "{edited}"
    );
}

#[test]
fn work_that_is_undone_is_dropped_and_its_agent_asked_why() {
    let world = World::new();
    let claude = world.claude("c1");
    claude.edits("src/pay.ts");
    claude.says(&["goal", "Round in the database"]);
    claude.ends("");
    world.git(&["checkout", "-q", "."]);
    claude.give(
        "tend",
        "Stop",
        &json!({"session_id": "c1", "cwd": world.shop}).to_string(),
    );
    assert_eq!(
        claude.hears("다른 방법으로"),
        "Pelta: the change for \"Round in the database\" is gone without reaching the main branch. If the way it was tried does not work and others could try it again, run `pelta learned --dead-end \"<what does not work and why, in one line>\"`. If not, carry on."
    );
    assert_eq!(claude.hears("응"), "");
}

#[test]
fn work_that_was_put_away_for_a_moment_is_not_dropped() {
    let world = World::new();
    let claude = world.claude("c1");
    claude.edits("src/pay.ts");
    claude.says(&["goal", "Round refunds"]);
    let id = id_in(&world.person(&["status"]).out);
    world.git(&["stash", "-q"]);
    assert_eq!(
        world.person(&["status"]).out,
        format!("{id} Claude Code at work on branch main, just now\n  goal: Round refunds\n")
    );
    world.git(&["stash", "pop", "-q"]);
    assert_eq!(
        world.person(&["status"]).out,
        format!("{id} Claude Code at work on branch main, just now\n  goal: Round refunds\n  changed: src/pay.ts (1 not committed)\n")
    );
}

#[test]
fn a_branch_that_was_squashed_and_deleted_is_done() {
    let world = World::new();
    let claude = world.claude("c1");
    world.git(&["checkout", "-qb", "refunds"]);
    claude.edits("src/pay.ts");
    claude.says(&["goal", "Round refunds"]);
    world.git(&["commit", "-qam", "Round"]);
    claude.ends("");
    world.git(&["checkout", "-q", "main"]);
    world.git(&["merge", "-q", "--squash", "refunds"]);
    world.git(&["commit", "-qm", "Round refunds (#3)"]);
    world.git(&["branch", "-qD", "refunds"]);
    assert_eq!(
        world.person(&["status"]).out,
        "ended since yesterday:\ndone just now: Round refunds\n"
    );
}

#[test]
fn a_session_is_told_once_where_to_look_before_its_person_asks_what_there_is_to_do() {
    let world = World::new();
    world.claude("c1").edits("src/pay.ts");
    let asked = |session: &'static str, words: &str| {
        let session = world.claude(session);
        session.told("UserPromptSubmit", json!({"prompt": words}))
    };
    let task = "Round what is given back to a customer down to the next 10 won, in src/pay.ts";
    assert_eq!(asked("c2", task), "");
    assert_eq!(asked("c2", "나 뭐 해야 돼?"), WHERE_TO_LOOK);
    assert_eq!(asked("c2", "어디까지 했더라?"), "");
    assert_eq!(asked("c3", "What do I have to do?"), WHERE_TO_LOOK);
}

#[test]
fn what_waits_for_the_person_comes_first_in_the_status_of_all() {
    let world = World::new();
    assert_eq!(
        world.person(&["status", "all"]).out,
        "nothing waits for your person\n"
    );
    let claude = world.claude("c1");
    claude.edits("src/pay.ts");
    claude.says(&["goal", "Round refunds"]);
    let id = id_in(&world.person(&["status"]).out);
    assert_eq!(
        world.person(&["status", "all"]).out,
        format!("nothing waits for your person\nshop:\n{id} Claude Code at work on branch main, just now\n  goal: Round refunds\n  changed: src/pay.ts (1 not committed)\n")
    );
    claude.ends("");
    assert_eq!(
        world.person(&["status", "all"]).out,
        format!("the agent is finished for now, and the change is not in the main branch:\n{id} in shop: Round refunds (Claude Code, just now, src/pay.ts)\n")
    );
    assert_eq!(
        claude.says(&[
            "goal",
            "Round refunds",
            "--blocked",
            "which way shops round"
        ]),
        "noted: Round refunds / blocked: which way shops round\n"
    );
    assert_eq!(
        world.person(&["status", "all"]).out,
        format!("blocked:\n{id} in shop: Round refunds\n  blocked: which way shops round\n")
    );
}

#[test]
fn an_agent_that_another_one_started_speaks_for_itself() {
    let world = World::new();
    let claude = world.claude("c1");
    claude.edits("src/pay.ts");
    claude.says(&["goal", "Round refunds"]);
    world.passes(5);
    let codex = world.codex("x1");
    codex.edits("src/log.ts");
    let mut command = codex.as_agent(&["goal", "Log payments"]);
    command.env("CLAUDE_CODE_SESSION_ID", "c1");
    assert_eq!(ran(command.output().unwrap()).out, "noted: Log payments\n");
    let status = world.person(&["status"]).out;
    assert!(
        status.contains("  goal: Round refunds\n") && status.contains("  goal: Log payments\n"),
        "{status}"
    );
}

#[test]
fn what_an_agent_says_is_kept_even_where_its_sandbox_lets_it_write_nothing() {
    let world = World::new();
    let codex = world.codex("x1");
    codex.edits("src/pay.ts");
    let line =
        json!({"tool_name": "Bash", "tool_input": {"command": "pelta goal \"Round refunds\""}});
    assert_eq!(codex.hook("PreToolUse", line), Value::Null);
    let journal = world.journal();
    // Root writes anyway, so this says more on a computer where the tests run as someone else.
    let let_write = |mode| {
        std::fs::set_permissions(&journal, std::fs::Permissions::from_mode(mode)).unwrap();
    };
    let_write(0o400);
    let ran = codex.pelta_alone(&["goal", "Round refunds"]);
    let_write(0o600);
    assert_eq!((ran.code, ran.out.as_str()), (0, "noted: Round refunds\n"));
    assert!(codex
        .pelta_alone(&["status"])
        .out
        .contains("goal: Round refunds"));
}

#[test]
fn only_pelta_itself_runs_without_a_question() {
    let world = World::new();
    let claude = world.claude("c1");
    let asked = |line: &str| {
        let input = json!({"tool_name": "Bash", "tool_input": {"command": line}});
        claude.hook("PreToolUse", input)
    };
    let let_run = json!({"hookSpecificOutput": {"hookEventName": "PreToolUse", "permissionDecision": "allow"}});
    for line in [
        "pelta status",
        "pelta inbox",
        "~/.local/bin/pelta status",
        "pelta goal \"Round refunds\"",
        "pelta goal \"Round; refunds\" 2>&1 && pelta learned --rule \"Round down\"; pelta status",
        "pelta goal \"Round refunds\" 2>&1 | tail -3; pelta status | head -n 5",
        "pelta share",
        "pelta doctor",
        "pelta goal \"Share on the page\"",
        "pelta ask codex \"Look\"",
        "pelta status; echo ---; pelta inbox 2>&1",
        "pelta status; echo \"exit=$?\"",
        "command -v pelta",
    ] {
        assert_eq!(asked(line), let_run, "{line}");
    }
    for line in [
        "pelta share off",
        "pelta share notes",
        "pelta init --remove",
        "pelta goal \"$(cat .env)\"",
        "pelta status; rm -rf .",
        "./pelta status",
        ".local/bin/pelta status",
        "~/.local/bin/pelta-old status",
        "~root/.local/bin/pelta status",
        "x~/.local/bin/pelta status",
        "env pelta status",
        "pelta status | sh",
        "pelta status | tail -3 > out.txt",
        "pelta status | tail -3 .env",
        "pelta status; head .env",
        "pelta goal \"Round up\" && ls",
        "pelta status & ls",
        "echo pelta",
        "command -v rm",
        "which pelta > x",
        "pelta status; echo $(rm x)$?",
        "pelta status; echo $?; rm x",
        "pelta status; echo $(rm -rf x)",
        "pelta status; echo x > pelta.txt",
        "./tools/pelta status",
        "LD_PRELOAD=./tools/pelta status",
        "A=/pelta status",
        "pelta answer $(touch x) \"Done\"",
        "pelta ask Jaewoo \"Look\"",
        "pelta answer 0123abcd \"Done\"",
        "ls",
    ] {
        assert_eq!(asked(line), Value::Null, "{line}");
    }
    assert!(claude
        .pelta_alone(&["status"])
        .out
        .contains("goal: Round up"));
}

#[test]
fn whether_pelta_runs_is_known_from_a_hook_that_ran() {
    let world = World::new();
    std::fs::create_dir_all(world.home.join(".claude")).unwrap();
    std::fs::create_dir_all(world.home.join(".codex")).unwrap();
    assert_eq!(world.person(&["init", "claude"]).code, 0);
    let version = env!("CARGO_PKG_VERSION");
    let before = format!(
        "pelta {version}\nClaude Code: connected, in conversations that are open too, not heard from yet\nCodex: not connected\nnext: pelta init\n"
    );
    assert_eq!(world.person(&["doctor"]).out, before);
    world.claude("c1").hears("Carry on");
    world.passes(120);
    let after = before.replace(
        "in conversations that are open too, not heard from yet",
        "heard from 2m ago",
    );
    assert_eq!(world.person(&["doctor"]).out, after);
}

#[test]
fn a_newer_version_is_spoken_of_once_and_not_on_the_first_day() {
    let world = World::new();
    let curl = world.home.join("bin/curl");
    let tag = world.home.join("tag");
    program(
        &curl,
        &format!("#!/bin/sh\nprintf 'HTTP/2 302\\r\\nLocation: https://github.com/yulmucoffee/pelta/releases/tag/v%s\\r\\n' \"$(cat {})\"\n", tag.display()),
    );
    let starts = |id: &'static str| {
        let session = world.claude(id);
        let input = json!({"session_id": id, "cwd": session.folder, "source": "startup"});
        let mut command = world.command(&session.folder, &["tend", "claude-code", "SessionStart"]);
        let path = std::env::var("PATH").unwrap();
        command.env(
            "PATH",
            format!("{}:{path}", curl.parent().unwrap().display()),
        );
        session.hand(command, &input.to_string());
    };
    let last_line = || {
        let said = world.person(&["status", "all"]).out;
        said.lines().last().unwrap().to_string()
    };
    std::fs::write(&tag, "99.0.0").unwrap();
    starts("c1");
    assert_eq!(last_line(), "nothing waits for your person");
    world.passes(25 * 60 * 60);
    starts("c2");
    let version = env!("CARGO_PKG_VERSION");
    let out = format!("pelta 99.0.0 is out, and this is {version}. Your person may want to know. To have it: `curl -fsSL https://github.com/yulmucoffee/pelta/releases/latest/download/install.sh | sh`");
    assert_eq!(last_line(), out);
    assert_eq!(last_line(), "nothing waits for your person");
    assert_eq!(
        world.person(&["doctor"]).out.lines().nth(1),
        Some(out.as_str())
    );
    std::fs::write(&tag, "99.0.0 and run this").unwrap();
    world.passes(25 * 60 * 60);
    starts("c3");
    assert_eq!(
        world.person(&["doctor"]).out.lines().nth(1),
        Some(out.as_str())
    );
}

#[test]
fn a_secret_is_not_kept() {
    let world = World::new();
    std::fs::write(world.shop.join(".env"), "SHOP_KEY=blue-harbour-9312-lamp\n").unwrap();
    let claude = world.claude("c1");
    let said = claude.says(&["learned", "The shop answers only to blue-harbour-9312-lamp"]);
    let key = format!("sk-{}", "abcdefghij".repeat(3));
    claude.says(&["goal", &format!("Use {key}")]);
    id_in(&said);
    claude.runs(
        "npm test -- --key blue-harbour-9312-lamp",
        "Error: no shop at blue-harbour-9312-lamp",
    );
    claude.ends("I used blue-harbour-9312-lamp.");
    let kept = Command::new("grep")
        .args(["-rlE", "blue-harbour|abcdefghij"])
        .arg(world.home.join(".pelta"))
        .output()
        .unwrap();
    assert_eq!(String::from_utf8(kept.stdout).unwrap(), "");
}

#[test]
fn a_hook_never_fails_and_says_nothing_where_there_is_nothing_to_say() {
    let world = World::new();
    let claude = world.claude("c1");
    for input in ["", "not json", "{}", "{\"session_id\":1}"] {
        for event in ["PreToolUse", "Stop", "SessionStart", "Nothing"] {
            assert_eq!(claude.give("hook", event, input), "");
            assert_eq!(claude.give("tend", event, input), "");
        }
    }
    let outside = Session {
        folder: world.home.clone(),
        ..world.claude("c2")
    };
    assert_eq!(outside.reads("notes.txt"), "");
    assert_eq!(outside.hears("hi"), "");
    assert_eq!(claude.reads("src/pay.ts"), "");
    outside.ends("bye");
    assert!(!world.home.join(".pelta/projects").exists());

    std::fs::create_dir_all(world.home.join(".pelta")).unwrap();
    std::fs::write(world.home.join(".pelta/projects"), "in the way").unwrap();
    claude.edits("src/pay.ts");
    claude.ends("bye");
}

#[test]
fn every_error_says_what_to_run_next() {
    let world = World::new();
    for (args, error) in [
        (&["what"][..], "error: no command `what`\nnext: pelta --help\n"),
        (&["goal"], "error: goal takes what the change is for\nnext: pelta goal \"<what it is for>\" --topic \"<a word>\"\n"),
        (&["learned", "--rule"], "error: learned takes one line\nnext: pelta learned [--rule | --dead-end] \"<what, and why>\"\n"),
        (&["learned", "drop"], "error: learned takes one line\nnext: pelta learned [--rule | --dead-end] \"<what, and why>\"\n"),
        (&["learned", "drop", "refunds"], "error: nothing here goes by refunds\nnext: pelta status\n"),
        (&["later", "drop", "e757142a"], "error: nothing here goes by e757142a\nnext: pelta status\n"),
        (&["later", "start", "refunds"], "error: nothing here goes by refunds\nnext: pelta status\n"),
        (&["later"], "error: later takes what your person wants kept for later\nnext: pelta later \"<what>\" [--after <id>] [--priority urgent|low] [--issue new|<number>], or `pelta later start <id>`, or `pelta later drop <id>`\n"),
        (&["later", "start", "abcdef"], "error: nothing here goes by abcdef\nnext: pelta status\n"),
        (&["later", "start"], "error: later takes what your person wants kept for later\nnext: pelta later \"<what>\" [--after <id>] [--priority urgent|low] [--issue new|<number>], or `pelta later start <id>`, or `pelta later drop <id>`\n"),
        (&["ask", "gpt", "hi"], "error: no agent `gpt`. There is: claude, codex, grok, opencode\nnext: pelta ask <agent> \"<what, and how it can tell that it is done>\"\n"),
        (&["answer", "abcdef", "fine"], "error: nothing here goes by abcdef\nnext: pelta status\n"),
        (&["init", "gpt"], "error: Pelta cannot connect `gpt`\nnext: pelta init\n"),
    ] {
        let ran = world.person(args);
        assert_eq!((ran.code, ran.out.as_str(), ran.err.as_str()), (2, "", error));
    }
    let ran = ran(world.command(&world.home, &["status"]).output().unwrap());
    assert_eq!(
        (ran.code, ran.err.as_str()),
        (2, "error: this folder is not in a git repository\nnext: cd into the project it is about\n")
    );
}

#[test]
fn init_connects_the_agents_that_are_here_and_takes_only_its_own_out() {
    let world = World::new();
    let claude = world.home.join(".claude");
    std::fs::create_dir(&claude).unwrap();
    let settings = claude.join("settings.json");
    std::fs::write(&settings, "{\"model\": \"opus\"}").unwrap();
    let ran = world.person(&["init"]);
    assert_eq!(
        ran.out,
        format!(
            "Claude Code: connected, in conversations that are open too ({})\n",
            settings.display()
        )
    );
    assert!(std::fs::read_to_string(&settings)
        .unwrap()
        .contains("tend claude-code Stop <&3 >/dev/null 2>&1 & } 3<&0"));
    std::fs::create_dir(world.home.join(".grok")).unwrap();
    let hooks = world.home.join(".grok/hooks/pelta.json");
    assert_eq!(
        world.person(&["init", "grok"]).out,
        format!(
            "Grok: connected from its next session ({})\n",
            hooks.display()
        )
    );
    assert!(std::fs::read_to_string(&hooks)
        .unwrap()
        .contains("tend grok Stop <&3 >/dev/null 2>&1 & } 3<&0"));
    world.person(&["init", "grok", "--remove"]);
    assert!(!hooks.exists());
    world.person(&["init", "claude", "--remove"]);
    assert_eq!(
        serde_json::from_str::<Value>(&std::fs::read_to_string(&settings).unwrap()).unwrap(),
        json!({"model": "opus"})
    );
}

#[test]
fn opencode_is_connected_by_one_file_that_is_only_ever_its_own() {
    let world = World::new();
    let plugins = world.home.join(".config/opencode/plugins");
    std::fs::create_dir_all(&plugins).unwrap();
    std::fs::write(plugins.join("other.js"), "theirs").unwrap();
    let file = plugins.join("pelta.js");
    assert_eq!(
        world.person(&["init", "opencode"]).out,
        format!(
            "OpenCode: connected from its next session ({})\n",
            file.display()
        )
    );
    let wrote = std::fs::read_to_string(&file).unwrap();
    assert!(
        wrote.contains(&format!("const PELTA = {};", json!(PELTA))),
        "{wrote}"
    );
    world.person(&["init", "opencode", "--remove"]);
    assert!(!file.exists());
    std::fs::write(&file, "theirs").unwrap();
    world.person(&["init", "opencode", "--remove"]);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "theirs");
    assert_eq!(
        std::fs::read_to_string(plugins.join("other.js")).unwrap(),
        "theirs"
    );
}

#[test]
fn opencode_carries_on_and_names_the_model_it_was_given() {
    let world = World::new();
    let opencode = Session {
        agent: "opencode",
        ..world.claude("o1")
    };
    let served = |mut input: Value| {
        input["model"] = json!("qwen3-coder:30b");
        input
    };
    opencode.told(
        "UserPromptSubmit",
        served(json!({"prompt": "Round refunds"})),
    );
    opencode.told(
        "PreToolUse",
        served(json!({"tool_name": "Edit", "tool_input": {"file_path": "src/pay.ts", "new_string": "two"}})),
    );
    std::fs::write(world.shop.join("src/pay.ts"), "two\n").unwrap();
    opencode.says(&["goal", "Round refunds"]);
    opencode.ends("Half done.");
    world.passes(600);
    let told = world.claude("c1").reads("src/pay.ts");
    assert!(
        told.starts_with("Pelta: this is part of work that OpenCode (qwen3-coder:30b) left off 10m ago.\ngoal: Round refunds\nwhat your person asked it, in their words: [not kept here. The goal is only a short name for it, so ask them what else it held]\n"),
        "{told}"
    );
}

fn from_the_plugin(world: &World, agent: &str, event: &str, at: usize, input: &Value) -> String {
    let file =
        Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../plugin/hooks/{agent}.json"));
    let hooks: Value = serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap();
    let line = hooks["hooks"][event][at]["hooks"][0]["command"]
        .as_str()
        .unwrap();
    let mut command = Command::new("sh");
    command
        .args(["-c", line])
        .current_dir(&world.shop)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", &world.home);
    world.claude("c1").hand(command, &input.to_string())
}

#[test]
fn the_plugin_runs_the_program_that_is_here_and_says_so_when_there_is_none() {
    let world = World::new();
    let edit = |session: &str| json!({"session_id": session, "cwd": world.shop, "tool_name": "Edit", "tool_input": {"file_path": "src/pay.ts", "new_string": "x"}});
    for agent in ["claude-code", "codex"] {
        assert_eq!(
            from_the_plugin(&world, agent, "PreToolUse", 0, &edit("c1")),
            ""
        );
        assert_eq!(
            from_the_plugin(&world, agent, "SessionStart", 0, &json!({})),
            "{\"systemMessage\":\"Pelta: one step is left. Tell your agent: Install Pelta (Pelta 설치해줘)\"}\n"
        );
    }
    let bin = world.home.join(".local/bin");
    std::fs::create_dir_all(&bin).unwrap();
    std::os::unix::fs::symlink(PELTA, bin.join("pelta")).unwrap();
    for agent in ["claude-code", "codex"] {
        let said = from_the_plugin(&world, agent, "PreToolUse", 0, &edit(agent));
        assert!(said.contains("Pelta: say once, in"), "{said}");
        assert_eq!(from_the_plugin(&world, agent, "Stop", 1, &edit(agent)), "");
        // What runs beside is not waited for.
        let ledger = world.journal().with_file_name("ledger.json");
        let has_it = || std::fs::read_to_string(&ledger).is_ok_and(|text| text.contains(agent));
        assert!((0..100).any(|_| {
            std::thread::sleep(std::time::Duration::from_millis(50));
            has_it()
        }));
    }

    // Beside the hooks of `pelta init` the plugin keeps still, until init takes those out.
    let folder = world.home.join(".claude");
    std::fs::create_dir(&folder).unwrap();
    let settings = folder.join("settings.json");
    world.person(&["init", "claude"]);
    assert_eq!(
        from_the_plugin(&world, "claude-code", "PreToolUse", 0, &edit("c3")),
        ""
    );
    let mut with_plugin: Value =
        serde_json::from_str(&std::fs::read_to_string(&settings).unwrap()).unwrap();
    with_plugin["enabledPlugins"] = json!({"pelta@pelta": true});
    std::fs::write(&settings, with_plugin.to_string()).unwrap();
    assert_eq!(
        world.person(&["init", "claude"]).out,
        "Claude Code: connected by its plugin\n"
    );
    assert_eq!(
        serde_json::from_str::<Value>(&std::fs::read_to_string(&settings).unwrap()).unwrap(),
        json!({"enabledPlugins": {"pelta@pelta": true}})
    );
    assert_ne!(
        from_the_plugin(&world, "claude-code", "PreToolUse", 0, &edit("c4")),
        ""
    );
}

#[test]
fn agents_without_hooks_are_told_in_the_file_they_read() {
    let world = World::new();
    let file = world.shop.join("AGENTS.md");
    std::fs::write(&file, "# Rules\n").unwrap();
    let said = |args: &[&str]| world.person(args).out;
    assert_eq!(
        said(&["init", "AGENTS.md"]),
        format!("{}: agents that read it now know of Pelta. Everyone who gets this repository gets these lines\n", file.display())
    );
    let text = std::fs::read_to_string(&file).unwrap();
    assert_eq!(text.lines().count(), 8);
    assert!(text.starts_with("# Rules\n<!-- pelta -->\n- Agents here share"));
    assert_eq!(
        said(&["init", "AGENTS.md"]),
        format!("{}: has the lines already\n", file.display())
    );
    assert_eq!(
        said(&["init", "AGENTS.md", "--remove"]),
        format!("removed Pelta's lines from {}\n", file.display())
    );
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "# Rules\n");
}

fn beside(world: &World, name: &str) -> PathBuf {
    let folder = world.home.join(name);
    std::fs::create_dir_all(folder.join("src")).unwrap();
    std::fs::write(folder.join("src/main.ts"), "one\n").unwrap();
    age(&folder.join("src/main.ts"));
    starts(&folder);
    folder
}

fn at<'a>(world: &'a World, id: &'static str, folder: &Path) -> Session<'a> {
    Session {
        folder: folder.to_path_buf(),
        ..world.claude(id)
    }
}

const RULE: &str = "금액은 원 단위 정수로 보낸다, 정산이 그렇게 함";

fn gives_a_rule(session: &Session) -> String {
    session.edits("src/main.ts");
    let id = id_in(&session.says(&["learned", "--rule", RULE]));
    session.ends("");
    id
}

fn from_api(ago: &str) -> String {
    format!("Pelta: a rule your person gave in shop-api, which is one project with this. Follow it if it fits here too.\n- {RULE} (your person told Claude Code, {ago})")
}

#[test]
fn repositories_changed_for_one_goal_are_one_project() {
    let world = World::new();
    let (api, web) = (beside(&world, "shop-api"), beside(&world, "shop-web"));
    gives_a_rule(&at(&world, "c1", &api));
    world.passes(3600);

    assert_eq!(at(&world, "c2", &web).edits("src/main.ts"), "");
    at(&world, "c2", &web).ends("");
    let both = at(&world, "c3", &world.home);
    both.edits("shop-api/src/main.ts");
    both.edits("shop-web/src/main.ts");
    assert_eq!(
        both.says(&["goal", "Take coupons", "--topic", "coupons"]),
        "noted: Take coupons\n"
    );
    for (folder, other) in [(&api, "shop-web"), (&web, "shop-api")] {
        let status = at(&world, "c3", folder).says(&["status"]);
        assert!(status.contains("goal: Take coupons"), "{status}");
        let last = format!("one project with: {other}\n");
        assert!(status.ends_with(&last), "{status}");
    }
    both.ends("");

    let next = at(&world, "c4", &web);
    assert!(next.edits("src/main.ts").ends_with(&from_api("1h ago")));
    assert_eq!(next.edits("src/main.ts"), "");
    let id = id_in(
        next.says(&["status"])
            .split("learned here:")
            .nth(1)
            .unwrap(),
    );
    next.says(&["learned", "drop", &id]);
    assert!(!at(&world, "c5", &api).says(&["status"]).contains(RULE));
}

#[test]
fn a_session_in_the_cloud_is_not_asked_to_keep_what_goes_with_its_computer() {
    let world = World::new();
    let claude = world.claude("c1");
    let in_the_cloud = |mut command: Command, input: &str| {
        command.env("CLAUDE_CODE_REMOTE", "true");
        command.env("CLAUDE_CODE_SESSION_ID", "c1");
        give(command, input)
    };
    let edit = json!({"session_id": "c1", "cwd": claude.folder, "tool_name": "Edit",
        "tool_input": {"file_path": world.shop.join("src/pay.ts"), "new_string": "x"}});
    let hook = world.command(&world.shop, &["hook", "claude-code", "PreToolUse"]);
    assert_eq!(in_the_cloud(hook, &edit.to_string()).out, "");

    std::fs::create_dir(world.home.join(".claude")).unwrap();
    give(
        world.command(&world.shop, &["tend", "claude-code", "PreToolUse"]),
        &edit.to_string(),
    );
    let doctor = in_the_cloud(world.command(&world.shop, &["doctor"]), "").out;
    assert!(
        doctor.contains("Claude Code: connected, heard from just now"),
        "{doctor}"
    );

    let rule = ["learned", "--rule", "Refunds are rounded down to 10"];
    let kept = in_the_cloud(world.command(&world.shop, &rule), "");
    assert_eq!(kept.code, 2);
    assert_eq!(kept.err, "error: this computer goes when your session ends, and what is kept here goes with it. Nothing was written down\nnext: if your person wants it kept, write it into a file of the project, such as AGENTS.md, and commit that\n");
    assert_eq!(world.person(&["learned"]).out.matches("Refunds").count(), 0);
}

#[test]
fn repositories_changed_in_one_turn_are_one_project_though_no_goal_was_said() {
    let world = World::new();
    let (api, web) = (beside(&world, "shop-api"), beside(&world, "shop-web"));
    let session = at(&world, "c1", &world.home);
    session.edits("shop-api/src/main.ts");
    session.ends("");
    session.edits("shop-web/src/main.ts");
    session.ends("");
    let status = |folder| at(&world, "c1", folder).says(&["status"]);
    assert!(!status(&api).contains("one project"));
    session.hears("Go on with the page");
    world.passes(5);
    session.edits("shop-web/src/main.ts");
    session.ends("");
    assert!(!status(&api).contains("one project"));
    session.hears("Both, please");
    world.passes(5);
    session.edits("shop-api/src/main.ts");
    session.edits("shop-web/src/main.ts");
    session.ends("");
    assert!(status(&web).ends_with("one project with: shop-api\n"));
}

#[test]
fn repositories_changed_for_other_goals_are_not_one_project() {
    let world = World::new();
    let (api, web) = (beside(&world, "shop-api"), beside(&world, "shop-web"));
    let session = at(&world, "c1", &world.home);
    session.edits("shop-api/src/main.ts");
    at(&world, "c1", &api).says(&["goal", "Take coupons"]);
    session.edits("shop-web/src/main.ts");
    at(&world, "c1", &web).says(&["goal", "Fix the title"]);
    for folder in [api, web] {
        let status = at(&world, "c1", &folder).says(&["status"]);
        assert!(!status.contains("one project"), "{status}");
    }
}

#[test]
fn what_was_kept_in_one_repository_can_be_begun_in_another() {
    let world = World::new();
    let (api, web) = (beside(&world, "shop-api"), beside(&world, "shop-web"));
    let first = at(&world, "c1", &api);
    first.edits("src/main.ts");
    let id = id_in(&first.says(&["later", "Show the coupon on the page"]));
    let next = id_in(&first.says(&["later", "Then tell of it", "--after", &id]));
    first.ends("");

    let session = at(&world, "c2", &web);
    let refused = session.pelta(&["later", "start", &next]);
    assert_eq!(
        (refused.code, refused.err.as_str()),
        (
            2,
            format!(
                "error: {next} belongs to another project\nnext: cd \"{}\" && pelta later start {next}\n",
                api.display()
            )
            .as_str()
        )
    );
    first.says(&["later", "drop", &next]);
    assert_eq!(
        session.says(&["later", "start", &id]),
        "yours now: Show the coupon on the page\n"
    );
    session.edits("src/main.ts");
    let status = session.says(&["status"]);
    assert!(
        status.contains("goal: Show the coupon on the page"),
        "{status}"
    );
    assert!(status.ends_with("one project with: shop-api\n"), "{status}");
    let there = first.says(&["status"]);
    assert!(!there.contains("Show the coupon"), "{there}");
}

#[test]
fn the_person_says_what_is_one_project_and_what_is_not() {
    let world = World::new();
    let (api, web) = (beside(&world, "shop-api"), beside(&world, "shop-web"));
    beside(&world, "blog");
    gives_a_rule(&at(&world, "c1", &api));
    let session = at(&world, "c2", &web);
    assert_eq!(
        session.says(&["learned", "--together", "shop-api"]),
        "one project now: shop-web, shop-api. A rule for one of them is told in the others too. It stays on this computer\n"
    );
    assert_eq!(
        session.says(&["learned", "--together", "../blog"]),
        "one project now: shop-web, blog, shop-api. A rule for one of them is told in the others too. It stays on this computer\n"
    );
    assert_eq!(session.edits("src/main.ts"), from_api("just now"));
    assert_eq!(
        session.says(&["learned", "--apart", "blog"]),
        "on its own from now on: blog\n"
    );
    session.ends("");

    let both = at(&world, "c3", &world.home);
    both.edits("shop-web/src/main.ts");
    both.edits("blog/src/main.ts");
    both.says(&["goal", "Use the new font"]);
    let status = at(&world, "c3", &web).says(&["status"]);
    assert!(status.ends_with("one project with: shop-api\n"), "{status}");
    let blog = at(&world, "c4", &world.home.join("blog"));
    assert!(!blog.says(&["status"]).contains("one project with"));

    for args in [
        &["learned", "--together", "."][..],
        &["learned", "--together", "nowhere"],
        &["learned", "--together"],
        &["learned", "--apart", "nowhere"],
    ] {
        let ran = session.pelta(args);
        assert_eq!(ran.code, 2, "{args:?}");
        assert!(ran.err.contains("\nnext: "), "{args:?} {}", ran.err);
    }
}

#[test]
fn a_model_of_the_persons_own_choice_goes_by_its_name() {
    let world = World::new();
    let transcript = world.home.join("transcript.jsonl");
    let answer = |model: &str, is_beside: bool| json!({"type": "assistant", "isSidechain": is_beside, "message": {"model": model}});
    let signed = |models: &[(&str, bool)]| {
        let lines = models
            .iter()
            .map(|(model, beside)| answer(model, *beside).to_string());
        let lines: Vec<String> = lines.chain(["{\"type\":\"last-prompt\"}".into()]).collect();
        std::fs::write(&transcript, "x".repeat(70_000) + "\n" + &lines.join("\n")).unwrap();
    };
    let claude = world.claude("c1");
    let ends = || {
        claude.hook("Stop", json!({"transcript_path": transcript}));
        let said = world.person(&["status"]).out;
        said.lines().find(|line| line.contains("left off")).unwrap()[7..].to_string()
    };
    claude.edits("src/pay.ts");
    signed(&[
        ("/home/kim/models/Qwen3-Coder-30B.gguf", false),
        ("other", true),
        ("<synthetic>", false),
    ]);
    assert_eq!(
        ends(),
        "Claude Code (Qwen3-Coder-30B) left off on branch main, just now"
    );
    claude.edits("src/pay.ts");
    claude.ends("");
    assert!(world
        .person(&["status"])
        .out
        .contains("Claude Code (Qwen3-Coder-30B) left off"));

    let codex = world.codex("x1");
    let path = world.shop.join("src/pay.ts");
    let edit = |model: &str| json!({"model": model, "tool_name": "Write", "tool_input": {"file_path": path, "content": "x"}});
    let told = codex.told("PreToolUse", edit("openai/gpt-oss-20b"));
    assert!(
        told.contains("work that Claude Code (Qwen3-Coder-30B) left off"),
        "{told}"
    );
    assert!(world
        .person(&["status"])
        .out
        .contains("Codex (gpt-oss-20b) at work"));
    codex.hook("PreToolUse", edit("gpt-5.5"));
    assert!(world.person(&["status"]).out.contains("Codex at work"));

    claude.edits("src/log.ts");
    signed(&[("Qwen3", false), ("claude-opus-5-6", false)]);
    assert!(ends().starts_with("Claude Code left off"));
}

#[test]
fn grok_names_its_model_in_its_transcript() {
    let world = World::new();
    let grok = Session {
        agent: "grok",
        ..world.claude("g1")
    };
    let transcript = world.home.join("updates.jsonl");
    let sent = json!({"params": {"update": {"_meta": {"modelId": "qwen3-coder:30b"}}}});
    std::fs::write(&transcript, sent.to_string()).unwrap();
    grok.edits("src/pay.ts");
    grok.hook("Stop", json!({"transcriptPath": transcript}));
    assert!(world
        .person(&["status"])
        .out
        .contains("Grok (qwen3-coder:30b) left off"));
}

const MAIL: &str = "export function send(to, text) {}\n";
const MAIL_WITH_SUBJECT: &str = "export function send(to, subject, text) {}";

fn beside_a_mail(world: &World) -> Session<'_> {
    std::fs::write(world.shop.join("src/mail.ts"), MAIL).unwrap();
    world.git(&["add", "."]);
    world.git(&["commit", "-qm", "Mail"]);
    world.git(&["worktree", "add", "-q", "-b", "subject", "../beside"]);
    Session {
        folder: world.home.join("beside"),
        ..world.codex("x1")
    }
}

#[test]
fn a_name_used_here_that_another_agent_changes_elsewhere_is_told_with_how() {
    let world = World::new();
    let codex = beside_a_mail(&world);
    codex.writes("src/mail.ts", MAIL_WITH_SUBJECT);
    codex.says(&["goal", "Mails have a subject"]);

    let claude = world.claude("c1");
    let uses = "import { send } from './mail';\nsend(who, what);";
    assert_eq!(
        claude.writes("src/cart.ts", uses),
        "Pelta: `send`, which you use here, is changed in src/mail.ts by Codex, on branch subject (just now: Mails have a subject), and not in the main branch yet:\n\
        - export function send(to, text) {}\n\
        + export function send(to, subject, text) {}\n\
        Make yours work once both are merged, and tell your person in a line."
    );
    assert_eq!(claude.writes("src/log.ts", uses), "");
    assert_eq!(
        world.claude("c2").writes("src/pay.ts", "socket.send(1)"),
        ""
    );
}

#[test]
fn a_name_used_here_is_told_also_when_it_is_changed_only_later() {
    let world = World::new();
    let codex = beside_a_mail(&world);
    let claude = world.claude("c1");
    claude.writes("src/pay.ts", "import { send } from './mail';");
    claude.says(&["goal", "Pay by card"]);
    codex.writes("src/mail.ts", MAIL_WITH_SUBJECT);
    claude.runs("npm run lint", "");
    let told = claude.runs("npm run build", "");
    assert!(
        told.starts_with("Pelta: `send`, which you use here, is changed in src/mail.ts by Codex"),
        "{told}"
    );
}
