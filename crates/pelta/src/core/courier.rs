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
use super::wire::is_id_of_state;
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const REFS: &str = "refs/pelta/state/";
const FILE: &str = "state.json";
const OBJECTS: &str = "objects.";
/// How long one exchange with the other side may take.
const LIMIT: Duration = Duration::from_secs(20);
/// How long one person's state may take, when they could not all be had at once.
const LIMIT_FOR_ONE: Duration = Duration::from_secs(5);
const MOST_BYTES: u64 = 256 * 1024;

pub struct Courier {
    folder: PathBuf,
    pub remote: String,
    pub address: String,
    objects: PathBuf,
    theirs: PathBuf,
}

/// Removes what an exchange that was stopped midway left behind.
pub fn sweep(desk: &Path) {
    for entry in std::fs::read_dir(desk).into_iter().flatten().flatten() {
        if entry.file_name().to_string_lossy().starts_with(OBJECTS) {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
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
            objects: desk.join(format!("{OBJECTS}{}", std::process::id())),
            theirs: checkout.shared.join("objects"),
        })
    }

    fn git(&self, args: &[&str], input: &[u8]) -> Result<Vec<u8>, String> {
        self.git_within(LIMIT, args, input)
    }

    fn git_within(&self, limit: Duration, args: &[&str], input: &[u8]) -> Result<Vec<u8>, String> {
        std::fs::create_dir_all(&self.objects).map_err(|e| e.to_string())?;
        let theirs = std::env::join_paths([&self.theirs]).map_err(|e| e.to_string())?;
        let mut command = Command::new("git");
        git::here_only(&mut command)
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
        run(ask_nobody(&mut command), input, limit)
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

    /// A commit that holds this state, here only until it is sent.
    pub fn write(&self, state: &[u8]) -> Result<String, String> {
        let blob = self.made(&["hash-object", "-w", "--stdin"], state)?;
        let tree = self.made(
            &["mktree"],
            format!("100644 blob {blob}\t{FILE}\n").as_bytes(),
        )?;
        self.made(&["commit-tree", &tree, "-m", "pelta"], b"")
    }

    pub fn send(&self, id: &str, commit: &str) -> Result<(), String> {
        self.push(&format!("{commit}:{REFS}{id}"))
    }

    pub fn take_down(&self, id: &str) -> Result<(), String> {
        let name = format!("{REFS}{id}");
        let is_there = || {
            self.made(&["ls-remote", "--refs", &self.remote, &name], b"")
                // The other side also answers with any name that ends like this one.
                .map(|out| {
                    out.lines()
                        .any(|line| line.split('\t').nth(1) == Some(&name))
                })
        };
        if is_there()? {
            self.push(&format!(":{name}"))?;
            if is_there()? {
                return Err("it was not taken down".to_string());
            }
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
            .filter(|(id, _)| is_id_of_state(id))
            .map(|(id, commit)| (id.to_string(), commit.to_string()))
            .collect())
    }

    /// Brings the states of these people here, to be read with `open`.
    pub fn fetch<'a>(&self, ids: impl Iterator<Item = &'a String>) -> Result<(), String> {
        self.fetch_within(LIMIT, ids)
    }

    /// One whose state is too large to come in time fails alone.
    pub fn fetch_one(&self, id: &String) -> Result<(), String> {
        self.fetch_within(LIMIT_FOR_ONE, std::iter::once(id))
    }

    fn fetch_within<'a>(
        &self,
        limit: Duration,
        ids: impl Iterator<Item = &'a String>,
    ) -> Result<(), String> {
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
        self.git_within(limit, &args, b"").map(|_| ())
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
    let Some(place) = place(address) else {
        let is_a_folder = address.starts_with("file://") || !address.contains("://");
        return match is_a_folder {
            true => Readers::Some,
            false => Readers::Unknown,
        };
    };
    let Some((web, is_sure)) = place.on_the_web() else {
        return Readers::Unknown;
    };
    let mut command = Command::new("git");
    git::here_only(&mut command)
        .args(["-c", "credential.helper=", "-c", "core.askPass="])
        .args(["ls-remote", &web, "HEAD"])
        .current_dir(nowhere)
        .env("GIT_CEILING_DIRECTORIES", nowhere)
        .env("GIT_CONFIG_GLOBAL", nowhere.join("none"))
        .env("HOME", nowhere)
        .env("XDG_CONFIG_HOME", nowhere);
    match run(ask_nobody(&mut command), b"", LIMIT) {
        Ok(_) => Readers::Anyone,
        Err(why) => {
            let why = why.to_lowercase();
            // A refusal of any other kind may be meant for this computer, not for everyone.
            let turned_away = [
                "could not read username",
                "authentication failed",
                "not found",
                "returned error: 401",
            ];
            if is_sure && turned_away.iter().any(|words| why.contains(words)) {
                Readers::Some
            } else {
                Readers::Unknown
            }
        }
    }
}

#[derive(Debug, PartialEq)]
struct Place {
    /// As the address has it, and empty where it is written `host:path`.
    scheme: String,
    host: String,
    port: Option<String>,
    path: String,
}

/// `None` for a folder on this computer.
fn place(address: &str) -> Option<Place> {
    let address = address.split(['?', '#']).next()?;
    let (scheme, host, path) = match address.split_once("://") {
        Some(("file", _)) => return None,
        Some((scheme, rest)) => {
            let (host, path) = rest.split_once('/')?;
            (scheme, host, path)
        }
        None => {
            let (host, path) = address
                .split_once(':')
                .filter(|(host, _)| host.len() > 1 && !host.contains(['/', '\\']))?;
            ("", host, path)
        }
    };
    let host = host.rsplit('@').next()?;
    let (host, port) = match host.rsplit_once(':') {
        Some((host, port)) => (host, Some(port.to_string())),
        None => (host, None),
    };
    Some(Place {
        scheme: scheme.to_lowercase(),
        host: host.to_string(),
        port,
        path: path.trim_matches('/').to_string(),
    })
}

impl Place {
    /// Where to ask for it as anyone would, and whether a refusal there is about this repository.
    fn on_the_web(&self) -> Option<(String, bool)> {
        if ["http", "https"].contains(&self.scheme.as_str()) {
            let port = self
                .port
                .as_ref()
                .map_or(String::new(), |port| format!(":{port}"));
            return Some((
                format!("{}://{}{port}/{}", self.scheme, self.host, self.path),
                true,
            ));
        }
        let (host, port) = self.behind_ssh()?;
        // What answers on the web beside an ssh server of its own may be something else.
        Some((format!("https://{host}/{}", self.path), port == "22"))
    }

    /// The person may have given the host another name in their ssh settings.
    fn behind_ssh(&self) -> Option<(String, String)> {
        if self.host.starts_with('-') {
            return None;
        }
        let mut command = Command::new("ssh");
        command.args(["-G", &self.host]);
        let settings = run(&mut command, b"", LIMIT)
            .map(|out| String::from_utf8_lossy(&out).into_owned())
            .unwrap_or_default();
        let of = |name: &str| {
            settings
                .lines()
                .find_map(|line| line.strip_prefix(name))
                .map(str::to_string)
        };
        let host = of("hostname ").unwrap_or_else(|| self.host.clone());
        let port = self.port.clone().or_else(|| of("port "));
        // The same servers under the name that networks without port 22 have to use.
        let host = match host.as_str() {
            "ssh.github.com" => return Some(("github.com".to_string(), "22".to_string())),
            "altssh.gitlab.com" => return Some(("gitlab.com".to_string(), "22".to_string())),
            _ => host,
        };
        host.contains('.')
            .then(|| (host, port.unwrap_or_else(|| "22".to_string())))
    }
}

/// An address as people say it, with no sign-in that may be written in it.
pub fn shown(address: &str) -> String {
    match place(address) {
        Some(place) => {
            let port = match (place.scheme.as_str(), place.port) {
                ("http" | "https", Some(port)) => format!(":{port}"),
                _ => String::new(),
            };
            format!(
                "{}{port}/{}",
                place.host,
                place.path.trim_end_matches(".git")
            )
        }
        None => address.to_string(),
    }
}

/// The `owner/name` of a repository on GitHub, however its address is written.
pub fn on_github(address: &str) -> Option<String> {
    let (web, _) = place(address)?.on_the_web()?;
    let path = web.strip_prefix("https://github.com/")?;
    let path = path.strip_suffix(".git").unwrap_or(path);
    let is_plain = |part: &str| {
        let is_plain = |b: u8| b.is_ascii_alphanumeric() || b"-_.".contains(&b);
        !part.is_empty() && !part.starts_with('.') && part.bytes().all(is_plain)
    };
    let (owner, name) = path.split_once('/')?;
    (is_plain(owner) && is_plain(name)).then(|| path.to_string())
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

pub fn run(command: &mut Command, input: &[u8], limit: Duration) -> Result<Vec<u8>, String> {
    let program = command.get_program().to_string_lossy().into_owned();
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("{program} did not start: {e}"))?;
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
        .map(|word| {
            let Some((how, place)) = word.split_once("://") else {
                return word.to_string();
            };
            let place = place.split('?').next().unwrap_or_default();
            format!("{how}://{}", place.rsplit('@').next().unwrap_or_default())
        })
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
        assert_eq!(
            shown("https://git.laf.com:8443/shop.git?private_token=abc"),
            "git.laf.com:8443/shop"
        );
        assert_eq!(place("/srv/shop.git"), None);
        assert_eq!(place("file:///srv/shop.git"), None);
        assert_eq!(place(r"C:\srv\shop.git"), None);
    }

    #[test]
    fn a_repository_on_github_is_known_by_its_owner_and_name() {
        for address in [
            "https://kim:ghp_secret@github.com/laf/shop.git",
            "git@github.com:laf/shop.git",
            "ssh://git@ssh.github.com:443/laf/shop",
        ] {
            assert_eq!(
                on_github(address),
                Some("laf/shop".to_string()),
                "{address}"
            );
        }
        for address in [
            "https://gitlab.com/laf/shop",
            "https://github.com/laf",
            "https://github.com/laf/../user",
            "https://github.com/laf/shop/issues",
        ] {
            assert_eq!(on_github(address), None, "{address}");
        }
    }

    #[test]
    fn an_address_that_cannot_be_asked_for_is_not_taken_for_a_private_one() {
        let of = |address| readers(address, &std::env::temp_dir());
        assert_eq!(of("https://git.laf.com"), Readers::Unknown);
        assert_eq!(of("/srv/shop.git"), Readers::Some);
        assert_eq!(of("file:///srv/shop.git"), Readers::Some);
    }

    #[test]
    fn a_repository_is_asked_for_at_its_own_port() {
        let asked = place("http://kim:pw@git.laf.com:8443/shop.git")
            .unwrap()
            .on_the_web();
        assert_eq!(
            asked,
            Some(("http://git.laf.com:8443/shop.git".to_string(), true))
        );
    }

    #[test]
    fn a_host_reached_around_a_closed_port_is_asked_for_by_its_own_name() {
        for address in [
            "ssh://git@ssh.github.com:443/laf/shop.git",
            "git@ssh.github.com:laf/shop.git",
        ] {
            assert_eq!(
                place(address).unwrap().on_the_web(),
                Some(("https://github.com/laf/shop.git".to_string(), true)),
                "{address}"
            );
        }
        let odd = place("ssh://git@git.laf.example:2222/shop.git").unwrap();
        let (_, is_sure) = odd.on_the_web().unwrap();
        assert!(!is_sure);
        assert_eq!(place("-oProxyCommand=x:shop").unwrap().on_the_web(), None);
    }

    #[test]
    fn a_complaint_is_cut_to_the_line_that_matters() {
        assert_eq!(
            said("warning: x\nfatal: unable to access 'https://kim:ghp_1@github.com/laf/shop/': no route\n"),
            "fatal: unable to access 'https://github.com/laf/shop/': no route"
        );
        assert_eq!(
            said("fatal: repository 'https://git.laf.com/shop.git?private_token=abc/' not found"),
            "fatal: repository 'https://git.laf.com/shop.git not found"
        );
        assert_eq!(
            said("remote: Permission to laf/shop.git denied to kim.\nfatal: unable to access"),
            "remote: Permission to laf/shop.git denied to kim."
        );
        assert_eq!(said(""), "git gave no reason");
    }
}
