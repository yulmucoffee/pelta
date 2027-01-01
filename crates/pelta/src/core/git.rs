use std::collections::{BTreeMap, HashSet};
use std::path::Path;
use std::process::{Command, Stdio};

/// Git works on the repository it is run in, whatever the environment says. An agent that a hook of
/// git started finds another repository named there.
pub fn here_only(command: &mut Command) -> &mut Command {
    let named = [
        "GIT_DIR",
        "GIT_WORK_TREE",
        "GIT_COMMON_DIR",
        "GIT_INDEX_FILE",
        "GIT_NAMESPACE",
        "GIT_PREFIX",
    ];
    for name in named {
        command.env_remove(name);
    }
    command
}

fn git(cwd: &Path, args: &[&str]) -> Option<Vec<u8>> {
    // A repository's settings can name a program for git to start. Reading one never needs that,
    // nor anything git would have to fetch first, nor a write to the index, which runs a hook.
    // A file's name is read as it is written: git would spell one in another script as numbers.
    let output = here_only(&mut Command::new("git"))
        .args([
            "-c",
            "core.fsmonitor=false",
            "-c",
            "log.showSignature=false",
            "-c",
            "core.hooksPath=/dev/null",
            "-c",
            "core.quotePath=false",
        ])
        .env("GIT_NO_LAZY_FETCH", "1")
        .env("GIT_ALLOW_PROTOCOL", "none")
        .env("GIT_OPTIONAL_LOCKS", "0")
        .args(args)
        .current_dir(cwd)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    output.status.success().then_some(output.stdout)
}

fn text(cwd: &Path, args: &[&str]) -> Option<String> {
    git(cwd, args).map(|out| String::from_utf8_lossy(&out).into_owned())
}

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

/// Enough for a busy year, and a bound on what a huge repository can cost.
const MOST: &str = "--max-count=20000";

pub fn commits(cwd: &Path, since: i64) -> Option<String> {
    text(
        cwd,
        &[
            "log",
            "--branches",
            "--remotes",
            MOST,
            &format!("--since={since}"),
            "--format=%H%x09%P%x09%T%x09%at%x09%ct%x09%an%x09%ae%x09%(trailers:key=Co-Authored-By,valueonly,separator=%x2C)%x09%s",
        ],
    )
}

pub fn merges(cwd: &Path, since: i64) -> Option<String> {
    text(
        cwd,
        &[
            "log",
            "--branches",
            "--remotes",
            "--merges",
            MOST,
            &format!("--since={since}"),
            "--format=%x01%H%n%b",
        ],
    )
}

pub fn messages_with(cwd: &Path, since: i64, words: &str) -> Option<String> {
    text(
        cwd,
        &[
            "log",
            "--branches",
            "--remotes",
            MOST,
            &format!("--since={since}"),
            "--fixed-strings",
            &format!("--grep={words}"),
            "--format=%x01%H%n%b",
        ],
    )
}

pub fn changes(cwd: &Path, since: i64) -> Option<String> {
    text(
        cwd,
        &[
            "log",
            "--branches",
            "--remotes",
            MOST,
            &format!("--since={since}"),
            "--raw",
            "--no-abbrev",
            "--no-renames",
            "--format=%x01%H",
        ],
    )
}

pub fn signatures(cwd: &Path, since: i64) -> Option<String> {
    let since = format!("--since={since}");
    let args = ["log", "--branches", "--remotes", "--max-count=2000"];
    text(cwd, &[&args[..], &[&since, "--format=%an%x09%ae"]].concat())
}

pub fn signature(cwd: &Path) -> (String, String) {
    let of = |key| setting(cwd, key).unwrap_or_default();
    (of("user.name"), of("user.email"))
}

pub fn origin(cwd: &Path) -> Option<String> {
    setting(cwd, "remote.origin.url")
}

pub fn setting(cwd: &Path, name: &str) -> Option<String> {
    text(cwd, &["config", name])
        .map(|out| out.trim().to_string())
        .filter(|out| !out.is_empty())
}

pub fn remote(cwd: &Path) -> Option<String> {
    let names = text(cwd, &["remote"])?;
    let names: Vec<&str> = names.lines().collect();
    match names[..] {
        [only] => Some(only.to_string()),
        _ => names.contains(&"origin").then(|| "origin".to_string()),
    }
}

pub fn shared_address(cwd: &Path) -> Option<String> {
    address(cwd, &remote(cwd)?)
}

pub fn place_on_github(cwd: &Path) -> Option<String> {
    super::courier::on_github(&shared_address(cwd)?)
}

pub fn address(cwd: &Path, remote: &str) -> Option<String> {
    text(cwd, &["remote", "get-url", remote])
        .map(|out| out.trim().to_string())
        .filter(|out| !out.is_empty())
}

pub fn pushes_elsewhere(cwd: &Path, remote: &str) -> bool {
    let push = text(cwd, &["remote", "get-url", "--push", "--all", remote]);
    let fetch = address(cwd, remote);
    push.map(|out| out.trim().to_string()) != fetch
}

pub fn is_pushed(cwd: &Path, branch: &str) -> bool {
    let there =
        remote(cwd).and_then(|remote| commit_of(cwd, &format!("refs/remotes/{remote}/{branch}")));
    there.is_some() && there == commit_of(cwd, &format!("refs/heads/{branch}"))
}

#[derive(Default, Clone)]
pub struct Pending {
    pub commit: String,
    pub subject: String,
    pub committed: Vec<String>,
    pub uncommitted: Vec<String>,
    /// One of these may be anything, so it counts only where an agent made it.
    pub untracked: HashSet<String>,
}

pub fn pending(folder: &Path, branch: &str, is_checked_out: bool) -> Option<Pending> {
    let tip = match is_checked_out {
        true => "HEAD".to_string(),
        false => format!("refs/heads/{branch}"),
    };
    let commit = commit_of(folder, &tip);
    if commit.is_none() && !is_checked_out {
        return None;
    }
    let mut pending = Pending {
        commit: commit.unwrap_or_default(),
        ..Pending::default()
    };
    if let Some(main) = main_branch(folder, branch).filter(|_| !pending.commit.is_empty()) {
        let changed = |range: &str| {
            names(
                folder,
                &[
                    "diff",
                    "--name-only",
                    "-z",
                    "--no-renames",
                    "--no-ext-diff",
                    range,
                    "--",
                ],
            )
        };
        // A branch that was squashed into the main one still has its commits, but no difference.
        let own = changed(&format!("{main}...{tip}"));
        if !own.is_empty() {
            let different: HashSet<String> =
                changed(&format!("{main}..{tip}")).into_iter().collect();
            pending.committed = own
                .into_iter()
                .filter(|file| different.contains(file))
                .collect();
        }
        if !pending.committed.is_empty() {
            pending.subject = text(
                folder,
                &[
                    "log",
                    "-1",
                    "--no-merges",
                    "--format=%s",
                    &format!("{main}..{tip}"),
                ],
            )
            .unwrap_or_default()
            .trim()
            .to_string();
        }
    }
    if is_checked_out {
        let status = names(
            folder,
            &[
                "status",
                "--porcelain=v1",
                "-z",
                "--no-renames",
                "--untracked-files=all",
                "--ignore-submodules=all",
            ],
        );
        for entry in status {
            let Some((how, file)) = entry.split_at_checked(3) else {
                continue;
            };
            if how.starts_with("??") {
                pending.untracked.insert(file.to_string());
            }
            pending.uncommitted.push(file.to_string());
        }
    }
    Some(pending)
}

/// How each of these files differs from where the branch left the main one, with what is not
/// committed yet if it is checked out.
pub fn patches(
    folder: &Path,
    branch: &str,
    is_checked_out: bool,
    files: &[&str],
) -> Option<BTreeMap<String, String>> {
    if files.is_empty() {
        return None;
    }
    let tip = match is_checked_out {
        true => "HEAD".to_string(),
        false => format!("refs/heads/{branch}"),
    };
    let base = main_branch(folder, branch)
        .and_then(|main| text(folder, &["merge-base", &main, &tip]))
        .map_or_else(|| tip.clone(), |base| base.trim().to_string());
    let mut args = vec![
        "--literal-pathspecs",
        "diff",
        "-U0",
        "--no-color",
        "--no-renames",
        "--no-ext-diff",
        "--no-textconv",
        "--src-prefix=a/",
        "--dst-prefix=b/",
        &base,
    ];
    if !is_checked_out {
        args.push(&tip);
    }
    args.push("--");
    args.extend(files);
    let found = text(folder, &args)?;
    let of_each = found.split("\ndiff --git ").filter_map(|one| {
        let (head, patch) = one.split_once("\n@@")?;
        let name = head.lines().find_map(|line| {
            let was = line.strip_prefix("--- a/");
            was.or_else(|| line.strip_prefix("+++ b/"))
        })?;
        Some((name.trim_end().to_string(), format!("@@{patch}")))
    });
    Some(of_each.collect())
}

fn names(cwd: &Path, args: &[&str]) -> Vec<String> {
    text(cwd, args)
        .unwrap_or_default()
        .split('\0')
        .filter(|name| !name.is_empty())
        .map(str::to_string)
        .collect()
}

fn commit_of(cwd: &Path, name: &str) -> Option<String> {
    text(
        cwd,
        &[
            "rev-parse",
            "--verify",
            "--quiet",
            &format!("{name}^{{commit}}"),
        ],
    )
    .map(|out| out.trim().to_string())
}

fn main_branch(cwd: &Path, branch: &str) -> Option<String> {
    let shared = remote(cwd).map(|remote| {
        ["HEAD", "main", "master"].map(|name| format!("refs/remotes/{remote}/{name}"))
    });
    let here = ["main", "master"]
        .into_iter()
        .filter(|name| *name != branch)
        .map(|name| format!("refs/heads/{name}"));
    // A remote that was only named has none of these yet.
    let mut all = shared.into_iter().flatten().chain(here);
    all.find(|name| commit_of(cwd, name).is_some())
}

pub fn landed(cwd: &Path, branch: &str, since: i64, files: &[&str]) -> Option<(String, i64)> {
    let main = main_branch(cwd, branch).unwrap_or_else(|| "HEAD".to_string());
    let since = format!("--since={since}");
    let mut args = vec![
        "--literal-pathspecs",
        "log",
        "-1",
        "--format=%H %ct",
        &since,
        &main,
        "--",
    ];
    args.extend(files);
    let found = text(cwd, &args)?;
    let (commit, at) = found.trim().split_once(' ')?;
    Some((commit.to_string(), at.parse().ok()?))
}

pub fn is_put_away(cwd: &Path, since: i64, files: &[&str]) -> bool {
    let since = format!("--since={since}");
    // What is put away is a merge, of the commit it was made on and of what was staged.
    let mut args = vec!["--literal-pathspecs", "log", "-g", "-1", "--format=%H"];
    args.extend(["-m", "--first-parent", &since, "refs/stash", "--"]);
    args.extend(files);
    text(cwd, &args).is_some_and(|found| !found.is_empty())
}

pub fn is_tracked(cwd: &Path, file: &str) -> bool {
    let args = [
        "--literal-pathspecs",
        "ls-files",
        "--error-unmatch",
        "--",
        file,
    ];
    text(cwd, &args).is_some()
}

pub struct Landed {
    pub at: i64,
    pub email: String,
    pub subject: String,
}

pub fn landed_since(cwd: &Path, since: i64) -> Vec<Landed> {
    let main = main_branch(cwd, "").unwrap_or_else(|| "HEAD".to_string());
    let since = format!("--since={since}");
    let format = "--format=%ct%x09%ae%x09%s";
    let args = [
        "log",
        "--first-parent",
        "--max-count=2000",
        format,
        &since,
        &main,
        "--",
    ];
    let found = text(cwd, &args).unwrap_or_default();
    let landed = found.lines().filter_map(|line| {
        let mut parts = line.splitn(3, '\t');
        let at = parts.next()?.parse().ok()?;
        let mut next = || parts.next().map(str::to_string);
        Some(Landed {
            at,
            email: next()?,
            subject: next()?,
        })
    });
    landed.collect()
}

pub struct Made {
    pub commit: String,
    pub at: i64,
    pub files: BTreeMap<String, String>,
}

pub fn made_since(cwd: &Path, branch: &str, since: i64, files: &[&str]) -> Vec<Made> {
    const MOST: &str = "-50";
    const EACH: &str = "--format=%H %gd %gs";
    let branch = format!("refs/heads/{branch}");
    let args = ["log", "-g", MOST, "--date=unix", EACH, &branch, "--"];
    let moves = text(cwd, &args).unwrap_or_default();
    let made = moves.lines().filter_map(|line| {
        let (commit, rest) = line.split_once(' ')?;
        let (when, how) = rest.split_once("@{")?.1.split_once("} ")?;
        let at = when.parse().ok().filter(|at| *at >= since)?;
        how.starts_with("commit").then_some((commit, at))
    });
    made.filter_map(|(commit, at)| {
        let files = left_by(cwd, commit, files)?;
        Some(Made {
            commit: commit.to_string(),
            at,
            files,
        })
    })
    .collect()
}

fn left_by(cwd: &Path, commit: &str, files: &[&str]) -> Option<BTreeMap<String, String>> {
    let mut args = vec!["--literal-pathspecs", "diff-tree", "--root", "-r", "-z"];
    args.extend(["--no-commit-id", "--no-renames", commit, "--"]);
    args.extend(files);
    let changes = text(cwd, &args)?;
    let mut parts = changes.split('\0');
    let mut left = BTreeMap::new();
    while let (Some(how), Some(file)) = (parts.next(), parts.next()) {
        let blob = how.split(' ').nth(3)?;
        left.insert(file.to_string(), blob.to_string());
    }
    (!left.is_empty()).then_some(left)
}

pub fn contents(cwd: &Path, files: &[&str]) -> BTreeMap<String, String> {
    let there: Vec<&str> = files
        .iter()
        .copied()
        .filter(|file| cwd.join(file).is_file())
        .collect();
    if there.is_empty() {
        return BTreeMap::new();
    }
    let mut args = vec!["hash-object", "--"];
    args.extend(&there);
    let names = text(cwd, &args).unwrap_or_default();
    let names = names.lines().map(str::to_string);
    there
        .iter()
        .map(|file| file.to_string())
        .zip(names)
        .collect()
}

pub fn is_what_landed(cwd: &Path, branch: &str, made: &str, landed: &str, files: &[&str]) -> bool {
    let main = main_branch(cwd, branch).unwrap_or_else(|| "HEAD".to_string());
    let is_there = text(cwd, &["merge-base", "--is-ancestor", made, &main]).is_some();
    let mut args = vec!["--literal-pathspecs", "diff", "--quiet"];
    args.extend(["--no-ext-diff", "--no-textconv", made, landed, "--"]);
    args.extend(files);
    is_there || text(cwd, &args).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[cfg(unix)]
    #[test]
    fn looking_at_a_repository_runs_none_of_its_hooks() {
        use std::os::unix::fs::PermissionsExt;
        let root = std::env::temp_dir().join(format!("hooks-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let run = |args: &[&str]| {
            let done = Command::new("git")
                .args(["-c", "user.name=Ada", "-c", "user.email=ada@example.com"])
                .args(args)
                .current_dir(&root)
                .output()
                .unwrap();
            assert!(done.status.success(), "{done:?}");
        };
        run(&["init", "-q"]);
        fs::write(root.join("a.txt"), "one").unwrap();
        run(&["add", "."]);
        run(&["commit", "-qm", "First"]);

        let hook = root.join(".git/hooks/post-index-change");
        fs::create_dir_all(hook.parent().unwrap()).unwrap();
        fs::write(&hook, "#!/bin/sh\ntouch ran\n").unwrap();
        fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();
        fs::File::open(root.join("a.txt"))
            .unwrap()
            .set_modified(std::time::UNIX_EPOCH)
            .unwrap();

        assert_eq!(
            pending(&root, "", true).unwrap().uncommitted,
            Vec::<String>::new()
        );
        let ran = root.join("ran").exists();
        fs::remove_dir_all(&root).unwrap();
        assert!(!ran);
    }

    #[test]
    fn telling_whether_a_change_landed_runs_no_program_the_repository_names() {
        let root = std::env::temp_dir().join(format!("landed-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let run = |args: &[&str]| {
            let done = Command::new("git")
                .args(["-c", "user.name=Ada", "-c", "user.email=ada@example.com"])
                .args(args)
                .current_dir(&root)
                .output()
                .unwrap();
            assert!(done.status.success(), "{done:?}");
            String::from_utf8_lossy(&done.stdout).trim().to_string()
        };
        run(&["init", "-q", "-b", "main"]);
        fs::write(root.join("a.txt"), "one").unwrap();
        run(&["add", "."]);
        run(&["commit", "-qm", "First"]);
        run(&["checkout", "-qb", "side"]);
        fs::write(root.join("a.txt"), "two").unwrap();
        run(&["commit", "-qam", "Second"]);
        run(&["checkout", "-q", "main"]);
        fs::write(root.join(".gitattributes"), "*.txt diff=shown\n").unwrap();
        run(&["config", "diff.shown.textconv", "touch ran; cat"]);
        run(&["config", "diff.external", "touch ran; true"]);
        run(&["config", "diff.trustExitCode", "true"]);

        let (made, landed) = (run(&["rev-parse", "side"]), run(&["rev-parse", "main"]));
        let is_the_same = is_what_landed(&root, "side", &made, &landed, &["a.txt"]);
        let ran = root.join("ran").exists();
        fs::remove_dir_all(&root).unwrap();
        assert!(!ran && !is_the_same);
    }

    #[test]
    fn a_remote_that_was_never_pushed_to_is_not_where_the_main_branch_is() {
        let root = std::env::temp_dir().join(format!("unpushed-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let run = |args: &[&str]| {
            let done = Command::new("git")
                .args(["-c", "user.name=Ada", "-c", "user.email=ada@example.com"])
                .args(args)
                .current_dir(&root)
                .output()
                .unwrap();
            assert!(done.status.success(), "{done:?}");
        };
        run(&["init", "-q", "-b", "main"]);
        fs::write(root.join("a.txt"), "one").unwrap();
        run(&["add", "."]);
        run(&["commit", "-qm", "First"]);
        run(&[
            "remote",
            "add",
            "origin",
            "https://example.invalid/shop.git",
        ]);
        run(&["checkout", "-qb", "side"]);
        fs::write(root.join("b.txt"), "two").unwrap();
        run(&["add", "."]);
        run(&["commit", "-qm", "Second"]);

        let committed = pending(&root, "side", true).unwrap().committed;
        let landed = landed(&root, "side", 1_000_000_000, &["b.txt"]);
        fs::remove_dir_all(&root).unwrap();
        assert_eq!((committed, landed), (vec!["b.txt".to_string()], None));
    }
}
