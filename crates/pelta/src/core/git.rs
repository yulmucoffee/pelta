//! What Pelta needs from git: which project a folder belongs to, and whether anything changed.

use super::text::Fnv;
use std::path::Path;
use std::process::{Command, Stdio};

fn git(cwd: &Path, args: &[&str]) -> Option<Vec<u8>> {
    // A repository's settings can name a program for git to start. Reading one never needs that.
    let output = Command::new("git")
        .args(["-c", "core.fsmonitor=false"])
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

/// Commits on any branch since a time, newest first, as `time<TAB>short hash<TAB>subject` lines.
pub fn log(cwd: &Path, since: i64) -> String {
    git(
        cwd,
        &[
            "log",
            "--all",
            "--max-count=200",
            &format!("--since={since}"),
            "--format=%ct%x09%h%x09%s",
        ],
    )
    .map(|out| String::from_utf8_lossy(&out).into_owned())
    .unwrap_or_default()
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
