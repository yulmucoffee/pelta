//! GitHub, for a team that keeps its repository there. Pelta asks through `gh`, GitHub's own
//! program, which the person signed in themselves, and takes from an answer its status and the
//! few fields named here. None of its words reach an agent.

use super::hub::{gather, Address};
use crate::core::run;
use serde_json::Value;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const HOST: &str = "github.com";
/// The repository a first invite makes in its owner's account.
pub const REPOSITORY: &str = "pelta-team";
const SAYS: &str = "Pelta keeps a team's sealed records here. Nothing in it is code.";
const PATIENCE: Duration = Duration::from_secs(30);
const LIMIT: usize = 1 << 20;

pub struct GitHub {
    gh: PathBuf,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Trouble {
    NotSignedIn,
    /// GitHub answered, and the answer was no.
    Refused,
    NoAnswer,
}

/// How a first invite found the repository it keeps the team in.
#[derive(Debug, PartialEq, Eq)]
pub enum Kept {
    Made,
    WasThere,
    ForAnyoneToRead,
    GivenAway,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Repository {
    pub owner: String,
    pub name: String,
}

impl std::fmt::Display for Repository {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}/{}", self.owner, self.name)
    }
}

impl Repository {
    pub fn of(address: &Address) -> Option<Repository> {
        let (owner, name) = address.on(HOST)?;
        (is_an_account(owner) && is_a_part(name)).then(|| Repository {
            owner: owner.to_string(),
            name: name.to_string(),
        })
    }

    /// Its https address. The ssh one is tried when git is not signed in to this one.
    pub fn address(&self) -> String {
        #[cfg(feature = "dev-fake")]
        if let Ok(stands_in) = std::env::var("PELTA_TEST_GITHUB") {
            return format!("file://{stands_in}/{self}.git");
        }
        format!("https://{HOST}/{self}.git")
    }
}

/// True for what GitHub lets an account be called.
pub fn is_an_account(name: &str) -> bool {
    (1..=39).contains(&name.len())
        && !name.starts_with('-')
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

fn is_a_part(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with(['.', '-'])
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
}

impl GitHub {
    /// `None` where `gh` is not installed.
    pub fn here() -> Option<GitHub> {
        // A build for tests never reaches the real GitHub: it asks only a stand-in it is given.
        #[cfg(feature = "dev-fake")]
        let folders = std::env::var_os("PELTA_TEST_GH")?;
        #[cfg(not(feature = "dev-fake"))]
        let folders = std::env::var_os("PATH")?;
        among(&folders).map(|gh| GitHub { gh })
    }

    /// The account `gh` is signed in to.
    pub fn me(&self) -> Result<String, Trouble> {
        match self.ask("GET", "user", &[])? {
            (200, body) => account(&body["login"]).ok_or(Trouble::NoAnswer),
            _ => Err(Trouble::Refused),
        }
    }

    /// Whether this is a person's account there.
    pub fn knows(&self, account: &str) -> Result<bool, Trouble> {
        match self.ask("GET", &format!("users/{account}"), &[])? {
            (200, body) => Ok(body["type"] == "User"),
            (404, _) => Ok(false),
            _ => Err(Trouble::Refused),
        }
    }

    /// Makes the repository if it is not there, and says how it was found.
    pub fn keeps(&self, repository: &Repository) -> Result<Kept, Trouble> {
        match self.ask("GET", &format!("repos/{repository}"), &[])? {
            // A repository given away answers under its old name, as its new owner's.
            (200, body) if !is(&body["full_name"], &repository.to_string()) => Ok(Kept::GivenAway),
            (200, body) if body["private"] == true => Ok(Kept::WasThere),
            (200, _) => Ok(Kept::ForAnyoneToRead),
            (404, _) => {
                let made = self.ask(
                    "POST",
                    "user/repos",
                    &[
                        &format!("name={}", repository.name),
                        "private=true",
                        "has_issues=false",
                        "has_wiki=false",
                        "has_projects=false",
                        &format!("description={SAYS}"),
                    ],
                )?;
                match made {
                    (201, body) if body["private"] == true => Ok(Kept::Made),
                    _ => Err(Trouble::Refused),
                }
            }
            _ => Err(Trouble::Refused),
        }
    }

    /// Lets an account read and write the repository. `Ok(false)` when it already could.
    pub fn shares(&self, repository: &Repository, account: &str) -> Result<bool, Trouble> {
        let asked = self.ask(
            "PUT",
            &format!("repos/{repository}/collaborators/{account}"),
            &["permission=push"],
        )?;
        match asked.0 {
            201 => Ok(true),
            204 => Ok(false),
            _ => Err(Trouble::Refused),
        }
    }

    /// Says yes to an invitation to this repository, if one waits for the signed-in account.
    pub fn accepts(&self, repository: &Repository) -> bool {
        let Ok((200, Value::Array(waiting))) =
            self.ask("GET", "user/repository_invitations?per_page=100", &[])
        else {
            return false;
        };
        let wanted = repository.to_string();
        waiting
            .iter()
            .filter(|invitation| is(&invitation["repository"]["full_name"], &wanted))
            .filter_map(|invitation| invitation["id"].as_u64())
            .any(|id| {
                matches!(
                    self.ask("PATCH", &format!("user/repository_invitations/{id}"), &[]),
                    Ok((204, _))
                )
            })
    }

    /// Whether this person's account may see the repository.
    pub fn shows(&self, repository: &Repository) -> bool {
        matches!(
            self.ask("GET", &format!("repos/{repository}"), &[]),
            Ok((200, _))
        )
    }

    /// One question to GitHub. Every field is one Pelta wrote: `gh` reads a file for a value
    /// that starts with `@`.
    fn ask(&self, method: &str, path: &str, fields: &[&str]) -> Result<(u16, Value), Trouble> {
        /// How `gh` ends when nobody is signed in.
        const NEEDS_SIGN_IN: i32 = 4;
        let mut child = Command::new(&self.gh)
            .args(["api", "--hostname", HOST, "--include", "--method", method])
            .arg(path)
            .args(fields.iter().flat_map(|field| ["-F", field]))
            .env("GH_PROMPT_DISABLED", "1")
            .env("GH_NO_UPDATE_NOTIFIER", "1")
            .env("NO_COLOR", "1")
            .env_remove("GH_HOST")
            .env_remove("GH_DEBUG")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| Trouble::NoAnswer)?;
        let out = gather(child.stdout.take(), LIMIT);
        let started = Instant::now();
        // A program `gh` left behind can hold its output open long after `gh` itself has ended.
        let ended = loop {
            match child.try_wait() {
                Ok(Some(ended)) if out.is_finished() => break ended,
                Ok(_) if started.elapsed() < PATIENCE => {
                    std::thread::sleep(Duration::from_millis(10))
                }
                _ => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(Trouble::NoAnswer);
                }
            }
        };
        let out = out.join().unwrap_or_default();
        match answer(&String::from_utf8_lossy(&out)) {
            Some((401, _)) => Err(Trouble::NotSignedIn),
            Some(answer) => Ok(answer),
            None if ended.code() == Some(NEEDS_SIGN_IN) => Err(Trouble::NotSignedIn),
            None => Err(Trouble::NoAnswer),
        }
    }
}

/// `gh` in the folders a `PATH` names in full. A folder named by its place among others could
/// be the project's own, so those are passed over.
fn among(folders: &std::ffi::OsStr) -> Option<PathBuf> {
    let named_in_full =
        std::env::join_paths(std::env::split_paths(folders).filter(|folder| folder.is_absolute()))
            .ok()?;
    run::found("gh", &named_in_full)
}

/// The status and the body of what `gh api --include` printed.
fn answer(printed: &str) -> Option<(u16, Value)> {
    let printed = printed.replace("\r\n", "\n");
    let (head, body) = printed.split_once("\n\n").unwrap_or((&printed, ""));
    let status = head
        .lines()
        .next()?
        .strip_prefix("HTTP/")?
        .split(' ')
        .nth(1)?
        .parse()
        .ok()?;
    Some((status, serde_json::from_str(body).unwrap_or(Value::Null)))
}

fn is(value: &Value, name: &str) -> bool {
    value
        .as_str()
        .is_some_and(|value| value.eq_ignore_ascii_case(name))
}

fn account(value: &Value) -> Option<String> {
    value
        .as_str()
        .filter(|name| is_an_account(name))
        .map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_is_its_status_and_its_fields() {
        let (status, body) =
            answer("HTTP/2.0 200 OK\r\nEtag: x\r\n\r\n{\"login\": \"Yuna-K\"}").unwrap();
        assert_eq!(status, 200);
        assert_eq!(account(&body["login"]).as_deref(), Some("Yuna-K"));
        assert_eq!(
            answer("HTTP/1.1 204 No Content\n\n"),
            Some((204, Value::Null))
        );
        assert_eq!(
            answer("HTTP/2.0 404 Not Found\n\n{\"message\": \"Not Found\"}")
                .map(|(status, _)| status),
            Some(404)
        );
        assert_eq!(
            answer("To get started with GitHub CLI, please run: gh auth login"),
            None
        );
        assert_eq!(answer(""), None);
    }

    #[cfg(unix)]
    #[test]
    fn gh_is_taken_only_from_a_folder_named_in_full() {
        let folder = std::env::temp_dir().join(format!("pelta-gh-test-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("gh"), "").unwrap();
        let up_to_the_root: PathBuf = std::env::current_dir()
            .unwrap()
            .components()
            .skip(1)
            .map(|_| "..")
            .collect();
        let by_its_place = up_to_the_root.join(folder.strip_prefix("/").unwrap());
        assert!(by_its_place.join("gh").is_file());
        let listed = |folders: &[&PathBuf]| std::env::join_paths(folders).unwrap();
        assert_eq!(among(&listed(&[&by_its_place, &PathBuf::new()])), None);
        assert_eq!(
            among(&listed(&[&by_its_place, &folder])),
            Some(folder.join("gh"))
        );
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn only_what_github_calls_an_account_is_one() {
        for name in ["yuna", "Yuna-K", "a", "x1-2", &"a".repeat(39)] {
            assert!(is_an_account(name), "{name}");
        }
        for name in [
            "",
            "-yuna",
            "yuna/x",
            "yuna k",
            "yuna.k",
            "@yuna",
            "../x",
            &"a".repeat(40),
        ] {
            assert!(!is_an_account(name), "{name}");
        }
        assert_eq!(account(&Value::from("a b")), None);
    }

    #[test]
    fn a_repository_on_github_is_read_from_either_address() {
        for written in [
            "https://github.com/Yuna-K/pelta-team.git",
            "https://github.com/Yuna-K/pelta-team",
            "git@github.com:Yuna-K/pelta-team.git",
            "ssh://git@github.com/Yuna-K/pelta-team.git",
        ] {
            let repository = Repository::of(&Address::read(written).unwrap()).unwrap();
            assert_eq!(repository.to_string(), "Yuna-K/pelta-team", "{written}");
        }
        for written in [
            "https://gitlab.com/yuna/pelta-team.git",
            "https://github.com/yuna/group/pelta-team.git",
            "https://github.com.example.org/yuna/pelta-team.git",
        ] {
            assert_eq!(
                Repository::of(&Address::read(written).unwrap()),
                None,
                "{written}"
            );
        }
    }
}
