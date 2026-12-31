//! Which version of Pelta is out. GitHub is asked at most once a day, beside an agent's work, and
//! told nothing by it. On its first day here Pelta takes itself for the newest and does not ask.

use super::courier::run;
use super::desk::{self, now};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

const EVERY: i64 = 24 * 60 * 60;
const LIMIT: Duration = Duration::from_secs(6);
const LATEST: &str = "https://github.com/yulmucoffee/pelta/releases/latest";
const INSTALL: &str =
    "curl -fsSL https://github.com/yulmucoffee/pelta/releases/latest/download/install.sh | sh";

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct Newest {
    tried: i64,
    version: String,
    told: String,
}

pub fn look() {
    let Some(file) = file() else {
        return;
    };
    let is_first = !file.exists();
    let mut newest: Newest = desk::read(&file);
    if now() - newest.tried < EVERY {
        return;
    }
    // Before the answer, so that sessions which start together ask once between them.
    newest.tried = now();
    if desk::write(&file, &newest).is_err() || is_first {
        return;
    }
    if let Some(version) = ask() {
        newest.version = version;
        let _ = desk::write(&file, &newest);
    }
}

/// The page of the newest release sends on to one that ends in its tag.
fn ask() -> Option<String> {
    let mut command = Command::new("curl");
    command.args(["-q", "-sSI", "--proto", "=https", "--max-time", "5", LATEST]);
    let answer = run(&mut command, b"", LIMIT).ok()?;
    let answer = String::from_utf8_lossy(&answer);
    let sent_on = answer.lines().find_map(|line| {
        let (name, to) = line.split_once(':')?;
        name.eq_ignore_ascii_case("location").then_some(to.trim())
    })?;
    let version = sent_on.rsplit_once("/tag/v")?.1;
    numbers(version).map(|_| version.to_string())
}

/// Nothing but three numbers, so no word of anyone's reaches an agent through here.
fn numbers(version: &str) -> Option<[u64; 3]> {
    let mut parts = version.split('.').map(|part| {
        let is_a_number = !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
        is_a_number.then(|| part.parse().ok()).flatten()
    });
    let numbers = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(numbers)
}

/// With `once`, a version is spoken of a single time.
pub fn word(once: bool) -> Option<String> {
    let file = file()?;
    let mut newest: Newest = desk::read(&file);
    let this = env!("CARGO_PKG_VERSION");
    if numbers(&newest.version)? <= numbers(this)? {
        return None;
    }
    if once {
        if newest.told == newest.version {
            return None;
        }
        newest.told.clone_from(&newest.version);
        desk::write(&file, &newest).ok()?;
    }
    Some(format!(
        "pelta {} is out, and this is {this}. Your person may want to know. To have it: `{INSTALL}`",
        newest.version
    ))
}

fn file() -> Option<PathBuf> {
    Some(desk::home()?.join("newest.json"))
}

#[cfg(test)]
mod tests {
    use super::numbers;

    #[test]
    fn a_version_is_three_numbers_and_nothing_else() {
        assert_eq!(numbers("0.12.3"), Some([0, 12, 3]));
        for other in [
            "",
            "1.2",
            "1.2.3.4",
            "1.2.x",
            "1.2.3 run this",
            "1..3",
            "+1.2.3",
        ] {
            assert_eq!(numbers(other), None, "{other}");
        }
        assert!(numbers("0.10.0") > numbers("0.9.9"));
    }
}
