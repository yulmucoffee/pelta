//! What Pelta needs from git: which project a folder belongs to, whether anything changed, and what was done.

use super::text::Fnv;
use std::path::Path;
use std::process::{Command, Stdio};

fn git(cwd: &Path, args: &[&str]) -> Option<Vec<u8>> {
    // A repository's settings can name a program for git to start. Reading one never needs that,
    // nor anything git would have to fetch first.
    let output = Command::new("git")
        .args([
            "-c",
            "core.fsmonitor=false",
            "-c",
            "log.showSignature=false",
        ])
        .env("GIT_NO_LAZY_FETCH", "1")
        .args(args)
        .current_dir(cwd)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    output.status.success().then_some(output.stdout)
}

/// One name for a repository however it is checked out: worktrees of one repository share it.
/// Outside git, the folder itself.
pub fn project(cwd: &Path) -> String {
    git(
        cwd,
        &["rev-parse", "--path-format=absolute", "--git-common-dir"],
    )
    .and_then(|out| String::from_utf8(out).ok())
    .map(|out| out.trim().to_string())
    .filter(|out| !out.is_empty())
    .unwrap_or_else(|| cwd.to_string_lossy().into_owned())
}

/// The folder a person knows a project by: the repository, not the git data inside it.
pub fn folder(project: &str) -> String {
    let path = Path::new(project);
    if path.file_name().is_some_and(|last| last == ".git") {
        if let Some(parent) = path.parent() {
            return parent.to_string_lossy().into_owned();
        }
    }
    project.to_string()
}

fn text(cwd: &Path, args: &[&str]) -> Option<String> {
    git(cwd, args).map(|out| String::from_utf8_lossy(&out).into_owned())
}

/// Every branch and tag, one a line: `commit<TAB>tagged commit<TAB>name<TAB>what it points to<TAB>time`.
/// The same text means the same history, so it also tells whether to read that again.
pub fn refs(cwd: &Path) -> Option<String> {
    text(
        cwd,
        &[
            "for-each-ref",
            "--format=%(objectname)%09%(*objectname)%09%(refname)%09%(symref)%09%(creatordate:unix)",
            "refs/heads",
            "refs/remotes",
            "refs/tags",
        ],
    )
}

/// The commits of every branch since a time, one a line: `id<TAB>parents<TAB>tree<TAB>written
/// <TAB>committed<TAB>name<TAB>email<TAB>who it was written with<TAB>subject`.
pub fn commits(cwd: &Path, since: i64) -> Option<String> {
    text(
        cwd,
        &[
            "log",
            "--branches",
            "--remotes",
            "--max-count=20000",
            &format!("--since={since}"),
            "--format=%H%x09%P%x09%T%x09%at%x09%ct%x09%an%x09%ae%x09%(trailers:key=Co-Authored-By,valueonly,separator=%x2C)%x09%s",
        ],
    )
}

/// The full message of every merge since a time, each after a line of `\u{1}id`.
pub fn merges(cwd: &Path, since: i64) -> Option<String> {
    text(
        cwd,
        &[
            "log",
            "--branches",
            "--remotes",
            "--merges",
            &format!("--since={since}"),
            "--format=%x01%H%n%b",
        ],
    )
}

/// The files each commit since a time left behind, after a line of `\u{1}id`, in git's raw format.
pub fn changes(cwd: &Path, since: i64) -> Option<String> {
    text(
        cwd,
        &[
            "log",
            "--branches",
            "--remotes",
            &format!("--since={since}"),
            "--raw",
            "--no-abbrev",
            "--no-renames",
            "--format=%x01%H",
        ],
    )
}

/// The name and the email this computer signs commits with here.
pub fn signature(cwd: &Path) -> (String, String) {
    let of = |key| {
        text(cwd, &["config", key])
            .map(|out| out.trim().to_string())
            .unwrap_or_default()
    };
    (of("user.name"), of("user.email"))
}

pub fn origin(cwd: &Path) -> Option<String> {
    text(cwd, &["config", "remote.origin.url"])
        .map(|out| out.trim().to_string())
        .filter(|out| !out.is_empty())
}

/// The commit a folder is at, if every file in it is as that commit has it and some branch at
/// `origin` holds the commit: only then does somebody else's copy show the same code.
pub fn shared_commit(cwd: &Path) -> Result<String, &'static str> {
    let commit = text(cwd, &["rev-parse", "--verify", "HEAD^{commit}"])
        .map(|out| out.trim().to_string())
        .filter(|commit| !commit.is_empty())
        .ok_or("this folder has no commit yet")?;
    let changed = git(cwd, &["status", "--porcelain"]).ok_or("git could not read this folder")?;
    if !changed.is_empty() {
        return Err("this folder has changes that are not committed");
    }
    let held_by = git(
        cwd,
        &[
            "for-each-ref",
            "--count=1",
            "--contains",
            &commit,
            "refs/remotes/origin",
        ],
    )
    .unwrap_or_default();
    if held_by.is_empty() {
        return Err("this folder's commit is not pushed");
    }
    Ok(commit)
}

/// The top folder of the repository a folder is in.
pub fn top(cwd: &Path) -> Option<String> {
    text(cwd, &["rev-parse", "--show-toplevel"])
        .map(|out| out.trim().to_string())
        .filter(|out| !out.is_empty())
}

/// Where the repository a folder is in keeps its objects.
pub fn objects(cwd: &Path) -> Option<String> {
    text(
        cwd,
        &[
            "rev-parse",
            "--path-format=absolute",
            "--git-path",
            "objects",
        ],
    )
    .map(|out| out.trim().to_string())
    .filter(|out| !out.is_empty())
}

/// Changes whenever a commit is made or a file in the working tree changes. `None` outside git.
pub fn fingerprint(cwd: &Path) -> Option<String> {
    git(cwd, &["rev-parse", "--git-dir"])?;
    let mut hash = Fnv::new();
    hash.add(&git(cwd, &["rev-parse", "HEAD"]).unwrap_or_default());
    hash.add(&git(cwd, &["diff", "HEAD", "--no-ext-diff", "--no-textconv"]).unwrap_or_default());
    let root = git(cwd, &["rev-parse", "--show-toplevel"])
        .and_then(|out| String::from_utf8(out).ok())
        .map(|out| out.trim().to_string())?;
    let untracked = git(
        Path::new(&root),
        &["ls-files", "--others", "--exclude-standard", "-z"],
    )
    .unwrap_or_default();
    for name in untracked.split(|byte| *byte == 0).filter(|n| !n.is_empty()) {
        hash.add(name);
        let path = Path::new(&root).join(String::from_utf8_lossy(name).as_ref());
        match std::fs::metadata(&path) {
            Ok(meta) if meta.len() <= 1 << 20 => {
                hash.add(&std::fs::read(&path).unwrap_or_default())
            }
            Ok(meta) => hash.add(&meta.len().to_le_bytes()),
            Err(_) => {}
        }
    }
    Some(hash.hex())
}
