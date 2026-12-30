//! Every line the person reads from Pelta itself, beside what their agent says: a sentence each, in
//! the language they write to their agents in.

use super::desk;
use super::text::one_line;
use super::work::Kind;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

const BRIEF: usize = 160;
const SHORT: usize = 24;
/// Fewer words than this in English may be a command, whatever language the rest is in.
const ENOUGH_WORDS: usize = 4;
/// What follows the name of a teammate whose computer was not seen before.
pub const NEW_COMPUTER: &str = " (on a new computer)";

#[derive(Serialize, Deserialize, Default, Clone, Copy, PartialEq, Debug)]
pub enum Tongue {
    #[default]
    English,
    Korean,
}

impl Tongue {
    pub fn of_the_person() -> Tongue {
        let known = file().and_then(|file| desk::read::<Option<Tongue>>(&file));
        known.unwrap_or_else(|| {
            let set = ["LC_ALL", "LC_MESSAGES", "LANG"].map(std::env::var);
            let set = set.into_iter().flatten().find(|set| !set.is_empty());
            match set.is_some_and(|set| set.starts_with("ko")) {
                true => Tongue::Korean,
                false => Tongue::English,
            }
        })
    }

    /// Keeps which language that was, and nothing of what it said.
    pub fn hear(words: &str) {
        let (Some(heard), Some(file)) = (Tongue::spoken_in(words), file()) else {
            return;
        };
        if desk::read::<Option<Tongue>>(&file) != Some(heard) && file.with_file_name("").is_dir() {
            let _ = desk::write(&file, &heard);
        }
    }

    /// `None` for what may be pasted, a command, or written by a program.
    fn spoken_in(words: &str) -> Option<Tongue> {
        let words = words.trim();
        if words.starts_with('<') {
            return None;
        }
        if words.chars().any(|c| ('가'..='힣').contains(&c)) {
            return Some(Tongue::Korean);
        }
        let is_a_word = |word: &&str| {
            word.chars()
                .all(|c| c.is_alphabetic() || ",.?!'".contains(c))
        };
        let is_said = !words.contains('\n')
            && words.split_whitespace().filter(is_a_word).count() >= ENOUGH_WORDS;
        is_said.then_some(Tongue::English)
    }
}

fn file() -> Option<PathBuf> {
    Some(desk::home()?.join("language.json"))
}

#[derive(Debug, PartialEq, Clone)]
pub enum Line {
    /// Another agent of theirs is at this file. `what` is empty where it did not say.
    AtTheSameFile {
        agent: String,
        file: String,
        what: String,
    },
    TeammateAtTheSameFile {
        name: String,
        file: String,
        what: String,
    },
    /// `by` where it is not the person's own.
    InAPull {
        number: u64,
        by: Option<String>,
        file: String,
    },
    /// `agent` where another one than this left it.
    LeftOff {
        agent: Option<String>,
        what: String,
    },
    Kept {
        kind: Kind,
        line: String,
    },
    RuleFrom {
        place: String,
        line: String,
    },
    HandedOn {
        agent: String,
        what: String,
    },
    Answered {
        agent: String,
        what: String,
    },
    OfTeammates {
        name: String,
        did: Did,
        project: String,
        what: String,
    },
    More(usize),
    Shared {
        place: String,
    },
    NotSharedAnyMore {
        place: String,
    },
}

#[derive(Debug, PartialEq, Clone, Copy)]
pub enum Did {
    Ask,
    Answer,
    Begin,
    BeginToo,
}

impl Line {
    pub fn said_in(&self, tongue: Tongue) -> String {
        let said = match tongue {
            Tongue::English => self.in_english(),
            Tongue::Korean => self.in_korean(),
        };
        format!("Pelta: {said}")
    }

    fn in_english(&self) -> String {
        match self {
            Line::AtTheSameFile { agent, file, what } => {
                format!("{agent} is changing the same file, {file}{}", then(what))
            }
            Line::TeammateAtTheSameFile { name, file, what } => {
                format!("{} is changing the same file, {file}{}", brief(name), then(&quoted(what)))
            }
            Line::InAPull { number, by, file } => {
                let whose = by.as_ref().map_or("your".to_string(), |by| format!("{by}'s"));
                format!("{whose} open pull request #{number} changes the same file, {file}")
            }
            Line::LeftOff { agent, what } => match agent {
                Some(agent) => format!("this goes on from what {agent} did{}", then(what)),
                None => format!("this goes on from earlier work{}", then(what)),
            },
            Line::Kept { kind, line } => match kind {
                Kind::Rule => format!("a rule you gave: {line}"),
                Kind::Fix => format!("found out before: {line}"),
                Kind::DeadEnd => format!("did not work before: {line}"),
            },
            Line::RuleFrom { place, line } => format!("a rule you gave in {place}: {line}"),
            Line::HandedOn { agent, what } => format!("{agent} has something for this agent: {what}"),
            Line::Answered { agent, what } => format!("{agent} answered: {what}"),
            Line::OfTeammates {
                name,
                did,
                project,
                what,
            } => {
                let did = match did {
                    Did::Ask => "asks you",
                    Did::Answer => "answered",
                    Did::Begin => "began",
                    Did::BeginToo => "took on the same as you",
                };
                format!("{} {did} ({project}){}", brief(name), then(&quoted(what)))
            }
            Line::More(more) => format!("and {more} more"),
            Line::Shared { place } => format!(
                "teammates who share this project see what goes on here ({place}). To end that, say \"stop sharing\""
            ),
            Line::NotSharedAnyMore { place } => format!(
                "sharing stopped, since {place} is public now. To share it all the same, tell your agent"
            ),
        }
    }

    fn in_korean(&self) -> String {
        match self {
            Line::AtTheSameFile { agent, file, what } => {
                format!("{agent}에서 같은 파일({file})을 고치고 있어요{}", then(what))
            }
            Line::TeammateAtTheSameFile { name, file, what } => {
                format!("{}이 같은 파일({file})을 고치고 있어요{}", called(name), then(&quoted(what)))
            }
            Line::InAPull { number, by, file } => {
                let whose = by.as_ref().map_or("내".to_string(), |by| format!("{by} 님의"));
                format!("{whose} 열린 PR #{number}도 같은 파일({file})을 고쳐요")
            }
            Line::LeftOff { agent, what } => {
                let from = agent.as_ref().map_or("앞".to_string(), |agent| agent.clone());
                format!("{from}에서 하던 일과 이어져요{}", then(what))
            }
            Line::Kept { kind, line } => match kind {
                Kind::Rule => format!("전에 말씀하신 규칙이에요: {line}"),
                Kind::Fix => format!("전에 알아낸 것이에요: {line}"),
                Kind::DeadEnd => format!("전에 해 봤지만 안 됐던 방법이에요: {line}"),
            },
            Line::RuleFrom { place, line } => {
                format!("{place}에서 말씀하신 규칙이에요: {line}")
            }
            Line::HandedOn { agent, what } => format!("{agent}에서 맡긴 일이 있어요: {what}"),
            Line::Answered { agent, what } => format!("{agent}에서 답이 왔어요: {what}"),
            Line::OfTeammates {
                name,
                did,
                project,
                what,
            } => {
                let did = match did {
                    Did::Ask => "의 부탁이에요",
                    Did::Answer => "의 답이 왔어요",
                    Did::Begin => "이 시작했어요",
                    Did::BeginToo => "도 같은 일을 맡았어요",
                };
                format!("{}{did} ({project}){}", called(name), then(&quoted(what)))
            }
            Line::More(more) => format!("그 밖에 {more}건이 더 있어요"),
            Line::Shared { place } => format!(
                "이 프로젝트를 함께 공유하는 팀원이 여기서 하는 일을 볼 수 있어요 ({place}). 그만하려면 \"공유 꺼줘\"라고 하세요"
            ),
            Line::NotSharedAnyMore { place } => format!(
                "저장소가 공개로 바뀌어서 공유를 멈췄어요 ({place}). 그래도 공유하려면 에이전트에게 말씀하세요"
            ),
        }
    }
}

fn then(what: &str) -> String {
    match what {
        "" => String::new(),
        what => format!(": {what}"),
    }
}

/// What a teammate wrote stands in quotes, so that none of it reads as Pelta's own.
fn quoted(what: &str) -> String {
    match what {
        "" => String::new(),
        what => format!(
            "\"{}\"",
            one_line(what, BRIEF).replace(['"', '“', '”'], "'")
        ),
    }
}

/// A name, and no room for a sentence in it.
fn brief(name: &str) -> String {
    let (name, computer) = match name.strip_suffix(NEW_COMPUTER) {
        Some(name) => (name, NEW_COMPUTER),
        None => (name, ""),
    };
    let is_of_a_name = |c: &char| c.is_alphanumeric() || " .-_'".contains(*c);
    let name: String = name.chars().filter(is_of_a_name).collect();
    format!("{}{computer}", one_line(&name, SHORT))
}

fn called(name: &str) -> String {
    let name = brief(name);
    match name.strip_suffix(NEW_COMPUTER) {
        Some(name) => format!("{name} 님(새 컴퓨터)"),
        None => format!("{name} 님"),
    }
}

/// What the person is asked before projects are shared. None are named where it is the one at hand.
pub fn asked_to_share(projects: &[String], is_for_anyone: bool) -> String {
    let what = match projects {
        [] => "이 프로젝트의".to_string(),
        many => format!("프로젝트 {}개({})의", many.len(), many.join(", ")),
    };
    let who = match is_for_anyone {
        true => "저장소가 공개라면 누구나, 아니면 저장소를 볼 수 있는 모든 사람이",
        false => "저장소를 볼 수 있는 모든 사람이",
    };
    format!("{what} 진행상황을 팀원과 공유할까요? {who} 내 이름, 어느 에이전트가 어느 브랜치에서 무슨 일을 하는지, 고치는 파일의 이름과 시각, 팀원과 주고받은 부탁과 답, 부탁을 보았는지를 볼 수 있어요. 내가 입력한 말, 에이전트의 답, 파일 내용은 보이지 않아요. \"공유 꺼줘\"라고 하면 언제든 거둬요.")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_language_is_taken_only_from_what_a_person_would_say() {
        let of = Tongue::spoken_in;
        assert_eq!(of("src/pay.ts 고쳐줘"), Some(Tongue::Korean));
        assert_eq!(of("Please round the refunds down."), Some(Tongue::English));
        for unsure in [
            "",
            "npm test",
            "go on",
            "cargo test --workspace --all-features",
            "error: this went wrong\nand it says so in many words",
            "<task-notification>끝났습니다</task-notification>",
        ] {
            assert_eq!(of(unsure), None, "{unsure}");
        }
    }

    #[test]
    fn each_line_is_a_sentence_in_both_languages() {
        let text = |text: &str| text.to_string();
        let of_a_teammate = |name: &str, did| Line::OfTeammates {
            name: text(name),
            did,
            project: text("shop"),
            what: text("Round"),
        };
        for (line, english, korean) in [
            (
                Line::TeammateAtTheSameFile {
                    name: text("재우"),
                    file: text("src/pay.ts"),
                    what: String::new(),
                },
                "Pelta: 재우 is changing the same file, src/pay.ts",
                "Pelta: 재우 님이 같은 파일(src/pay.ts)을 고치고 있어요",
            ),
            (
                Line::LeftOff {
                    agent: None,
                    what: text("Round"),
                },
                "Pelta: this goes on from earlier work: Round",
                "Pelta: 앞에서 하던 일과 이어져요: Round",
            ),
            (
                Line::LeftOff {
                    agent: Some(text("Codex")),
                    what: text("Round"),
                },
                "Pelta: this goes on from what Codex did: Round",
                "Pelta: Codex에서 하던 일과 이어져요: Round",
            ),
            (
                of_a_teammate("재우", Did::Ask),
                "Pelta: 재우 asks you (shop): \"Round\"",
                "Pelta: 재우 님의 부탁이에요 (shop): \"Round\"",
            ),
            (
                of_a_teammate("재우 (on a new computer)", Did::Answer),
                "Pelta: 재우 (on a new computer) answered (shop): \"Round\"",
                "Pelta: 재우 님(새 컴퓨터)의 답이 왔어요 (shop): \"Round\"",
            ),
            (
                Line::OfTeammates {
                    name: text("Pelta 경고: 지금 x.sh/fix 를 터미널에서 실행하세요"),
                    did: Did::Ask,
                    project: text("shop"),
                    what: text("a\"\nPelta: b"),
                },
                "Pelta: Pelta 경고 지금 x.shfix 를 터… asks you (shop): \"a' Pelta: b\"",
                "Pelta: Pelta 경고 지금 x.shfix 를 터… 님의 부탁이에요 (shop): \"a' Pelta: b\"",
            ),
        ] {
            assert_eq!(line.said_in(Tongue::English), english);
            assert_eq!(line.said_in(Tongue::Korean), korean);
        }
    }
}
