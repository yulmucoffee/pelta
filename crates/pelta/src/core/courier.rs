//! Carries each person's state through the repository they already share.
//!
//! Everyone has one ref of their own under `refs/pelta/state/`, so nobody waits for, overwrites or
//! merges with another. It is neither a branch nor a tag: it starts no checks, no rule for
//! branches holds it, and an ordinary clone or fetch does not bring it. It always points at a
//! single commit without a parent, so the repository does not grow with it.
//!
//! The person's own clone gets nothing: git writes to a folder of Pelta's and only reads theirs.

use super::checkout::Checkout;
use super::git;
use super::text::one_line;
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const REFS: &str = "refs/pelta/state/";
const FILE: &str = "state.json";
/// How long one exchange with the other side may take.
const LIMIT: Duration = Duration::from_secs(20);
const MOST_PEOPLE: usize = 50;
const MOST_BYTES: u64 = 256 * 1024;

pub struct Courier {
    folder: PathBuf,
    remote: String,
    pub address: String,
    objects: PathBuf,
    theirs: PathBuf,
}

impl Drop for Courier {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.objects);
    }
}

impl Courier {
    /// `None` when the repository is shared with nobody: it has no remote.
    pub fn new(checkout: &Checkout, desk: &Path) -> Option<Courier> {
        let remote = git::remote(&checkout.folder)?;
        let address = git::address(&checkout.folder, &remote)?;
        Some(Courier {
            folder: checkout.folder.clone(),
            remote,
            address,
            objects: desk.join(format!("objects.{}", std::process::id())),
            theirs: checkout.shared.join("objects"),
        })
    }

    fn git(&self, args: &[&str], input: &[u8]) -> Result<Vec<u8>, String> {
        std::fs::create_dir_all(&self.objects).map_err(|e| e.to_string())?;
        let theirs = std::env::join_paths([&self.theirs]).map_err(|e| e.to_string())?;
        let mut command = Command::new("git");
        command
            // Neither the repository's hooks nor git's own housekeeping has a part in this.
            .args(["-c", "core.hooksPath=/dev/null", "-c", "gc.auto=0"])
            .args(["-c", "maintenance.auto=false", "-c", "core.fsmonitor=false"])
            .args(["-c", "fetch.writeCommitGraph=false"])
            .args(args)
            .current_dir(&self.folder)
            .env("GIT_OBJECT_DIRECTORY", &self.objects)
            .env("GIT_ALTERNATE_OBJECT_DIRECTORIES", theirs)
            .env("GIT_NO_LAZY_FETCH", "1")
            .envs(["AUTHOR", "COMMITTER"].map(|who| (format!("GIT_{who}_NAME"), "pelta")))
            .envs(
                ["AUTHOR", "COMMITTER"].map(|who| (format!("GIT_{who}_EMAIL"), "pelta@localhost")),
            );
        if !self.has_its_own_ssh() {
            command.env(
                "GIT_SSH_COMMAND",
                "ssh -o BatchMode=yes -o ConnectTimeout=10",
            );
        }
        run(ask_nobody(&mut command), input, LIMIT)
    }

    fn has_its_own_ssh(&self) -> bool {
        ["GIT_SSH_COMMAND", "GIT_SSH"]
            .iter()
            .any(|name| std::env::var_os(name).is_some())
            || git::setting(&self.folder, "core.sshCommand").is_some()
    }

    fn made(&self, args: &[&str], input: &[u8]) -> Result<String, String> {
        self.git(args, input)
            .map(|out| String::from_utf8_lossy(&out).trim().to_string())
    }

    fn push(&self, change: &str) -> Result<(), String> {
        self.git(
            &[
                "push",
                "--quiet",
                "--force",
                "--no-verify",
                "--no-signed",
                "--no-follow-tags",
                "--recurse-submodules=no",
                &self.remote,
                change,
            ],
            b"",
        )
        .map(|_| ())
    }

    pub fn send(&self, id: &str, state: &[u8]) -> Result<(), String> {
        let blob = self.made(&["hash-object", "-w", "--stdin"], state)?;
        let tree = self.made(
            &["mktree"],
            format!("100644 blob {blob}\t{FILE}\n").as_bytes(),
        )?;
        let commit = self.made(&["commit-tree", &tree, "-m", "pelta"], b"")?;
        self.push(&format!("{commit}:{REFS}{id}"))
    }

    pub fn take_down(&self, id: &str) -> Result<(), String> {
        if self.list()?.contains_key(id) {
            self.push(&format!(":{REFS}{id}"))?;
        }
        Ok(())
    }

    /// Everyone's id, and the commit their state is at.
    pub fn list(&self) -> Result<BTreeMap<String, String>, String> {
        let out = self.made(
            &["ls-remote", "--refs", &self.remote, &format!("{REFS}*")],
            b"",
        )?;
        Ok(out
            .lines()
            .filter_map(|line| line.split_once('\t'))
            .filter_map(|(commit, name)| Some((name.strip_prefix(REFS)?, commit)))
            .filter(|(id, _)| id.bytes().all(|b| b.is_ascii_hexdigit()))
            .take(MOST_PEOPLE)
            .map(|(id, commit)| (id.to_string(), commit.to_string()))
            .collect())
    }

    /// Brings the states of these people here, to be read with `open`.
    pub fn fetch<'a>(&self, ids: impl Iterator<Item = &'a String>) -> Result<(), String> {
        let names: Vec<String> = ids.map(|id| format!("{REFS}{id}")).collect();
        let mut args = vec![
            "fetch",
            "--quiet",
            "--no-tags",
            "--no-write-fetch-head",
            "--no-recurse-submodules",
            "--no-filter",
            "--no-prune",
            "--refmap=",
            &self.remote,
        ];
        args.extend(names.iter().map(String::as_str));
        self.git(&args, b"").map(|_| ())
    }

    pub fn open(&self, commit: &str) -> Option<Vec<u8>> {
        let name = format!("{commit}:{FILE}");
        let size = self.made(&["cat-file", "-s", &name], b"").ok()?;
        (size.parse::<u64>().ok()? <= MOST_BYTES)
            .then(|| self.git(&["cat-file", "blob", &name], b"").ok())
            .flatten()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Readers {
    Anyone,
    Some,
    Unknown,
}

/// Whether someone who is not signed in can read the repository at this address: found by asking
/// for it without the person's sign-in. `nowhere` is a folder with no settings of theirs in it.
pub fn readers(address: &str, nowhere: &Path) -> Readers {
    let Some((host, path)) = place(address) else {
        return Readers::Some;
    };
    let Some(host) = real_host(&host) else {
        return Readers::Unknown;
    };
    let mut command = Command::new("git");
    command
        .args(["-c", "credential.helper=", "-c", "core.askPass="])
        .args(["ls-remote", &format!("https://{host}/{path}"), "HEAD"])
        .current_dir(nowhere)
        .env("GIT_CEILING_DIRECTORIES", nowhere)
        .env("GIT_CONFIG_GLOBAL", nowhere.join("none"))
        .env("HOME", nowhere)
        .env("XDG_CONFIG_HOME", nowhere);
    match run(ask_nobody(&mut command), b"", LIMIT) {
        Ok(_) => Readers::Anyone,
        Err(why) => {
            let why = why.to_lowercase();
            let turned_away = [
                "could not read username",
                "authentication failed",
                "not found",
                "returned error: 401",
                "returned error: 403",
            ];
            if turned_away.iter().any(|words| why.contains(words)) {
                Readers::Some
            } else {
                Readers::Unknown
            }
        }
    }
}

/// The host and path of an address, or `None` for a folder on this computer.
fn place(address: &str) -> Option<(String, String)> {
    let (host, path) = match address.split_once("://") {
        Some(("file", _)) => return None,
        Some((_, rest)) => rest.split_once('/')?,
        None => address
            .split_once(':')
            .filter(|(host, _)| host.len() > 1 && !host.contains(['/', '\\']))?,
    };
    let host = host.rsplit('@').next()?.split(':').next()?;
    Some((host.to_string(), path.trim_matches('/').to_string()))
}

/// A name without a dot in it is one the person gave the host in their ssh settings.
fn real_host(host: &str) -> Option<String> {
    if host.contains('.') {
        return Some(host.to_string());
    }
    if host.starts_with('-') {
        return None;
    }
    let mut command = Command::new("ssh");
    command.args(["-G", host]);
    let settings = run(&mut command, b"", LIMIT).ok()?;
    String::from_utf8(settings)
        .ok()?
        .lines()
        .find_map(|line| line.strip_prefix("hostname "))
        .filter(|name| name.contains('.'))
        .map(str::to_string)
}

/// An address as people say it, with no sign-in that may be written in it.
pub fn shown(address: &str) -> String {
    match place(address) {
        Some((host, path)) => format!("{host}/{}", path.trim_end_matches(".git")),
        None => address.to_string(),
    }
}

/// There is no person to answer here, so git and what it starts must not wait for one.
fn ask_nobody(command: &mut Command) -> &mut Command {
    command
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GCM_INTERACTIVE", "never")
        .env("LC_ALL", "C")
        .env_remove("GIT_ASKPASS")
        .env_remove("SSH_ASKPASS")
}

fn run(command: &mut Command, input: &[u8], limit: Duration) -> Result<Vec<u8>, String> {
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("git did not start: {e}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(input);
    }
    let out = child.stdout.take().map(read_aside);
    let err = child.stderr.take().map(read_aside);
    let start = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            break status;
        }
        if start.elapsed() > limit {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!("no answer within {} seconds", limit.as_secs()));
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    let read = |of: Option<std::thread::JoinHandle<Vec<u8>>>| {
        of.and_then(|of| of.join().ok()).unwrap_or_default()
    };
    if status.success() {
        return Ok(read(out));
    }
    Err(said(&String::from_utf8_lossy(&read(err))))
}

fn read_aside(mut from: impl Read + Send + 'static) -> std::thread::JoinHandle<Vec<u8>> {
    std::thread::spawn(move || {
        let mut all = Vec::new();
        let _ = from.read_to_end(&mut all);
        all
    })
}

/// The line of git's complaint that says the most, without a sign-in an address in it may carry.
fn said(complaint: &str) -> String {
    let lines = || {
        complaint
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
    };
    let line = lines()
        .find(|line| line.contains("rejected]") || line.starts_with("remote: ") && line.len() > 12)
        .or_else(|| lines().find(|line| line.starts_with("fatal: ")))
        .or_else(|| lines().next())
        .unwrap_or("git gave no reason");
    let line: Vec<String> = line
        .split_whitespace()
        .map(
            |word| match (word.split_once("://"), word.rsplit_once('@')) {
                (Some((how, _)), Some((_, rest))) => format!("{how}://{rest}"),
                _ => word.to_string(),
            },
        )
        .collect();
    one_line(&line.join(" "), 200)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_is_said_the_same_however_it_is_written_and_without_a_sign_in() {
        for address in [
            "https://github.com/laf/shop.git",
            "https://kim:ghp_secret@github.com/laf/shop",
            "git@github.com:laf/shop.git",
            "ssh://git@github.com:22/laf/shop.git",
        ] {
            assert_eq!(shown(address), "github.com/laf/shop", "{address}");
        }
        assert_eq!(place("/srv/shop.git"), None);
        assert_eq!(place("file:///srv/shop.git"), None);
        assert_eq!(place(r"C:\srv\shop.git"), None);
    }

    #[test]
    fn a_complaint_is_cut_to_the_line_that_matters() {
        assert_eq!(
            said("warning: x\nfatal: unable to access 'https://kim:ghp_1@github.com/laf/shop/': no route\n"),
            "fatal: unable to access 'https://github.com/laf/shop/': no route"
        );
        assert_eq!(
            said("remote: Permission to laf/shop.git denied to kim.\nfatal: unable to access"),
            "remote: Permission to laf/shop.git denied to kim."
        );
        assert_eq!(said(""), "git gave no reason");
    }
}
