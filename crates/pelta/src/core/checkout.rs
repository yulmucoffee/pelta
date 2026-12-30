//! Which checkout of which repository a file is in, read from the files git keeps. A hook runs on
//! every change an agent makes, so this starts no program.

use std::path::{Path, PathBuf};

#[derive(Clone)]
pub struct Checkout {
    pub folder: PathBuf,
    /// The git data of this checkout alone.
    own: PathBuf,
    /// The git data every worktree of the repository shares, which names the repository here.
    pub shared: PathBuf,
}

impl Checkout {
    /// The checkout around a file or folder, which need not exist yet.
    pub fn around(path: &Path) -> Option<Checkout> {
        let path = real(path);
        let folder = path.ancestors().find(|at| at.join(".git").exists())?;
        let git = folder.join(".git");
        let own = if git.is_dir() {
            git
        } else {
            let text = std::fs::read_to_string(&git).ok()?;
            real(&folder.join(text.strip_prefix("gitdir:")?.trim()))
        };
        let shared = match std::fs::read_to_string(own.join("commondir")) {
            Ok(shared) => real(&own.join(shared.trim())),
            Err(_) => own.clone(),
        };
        Some(Checkout {
            folder: folder.to_path_buf(),
            own,
            shared,
        })
    }

    /// Empty when no branch is checked out.
    pub fn branch(&self) -> String {
        std::fs::read_to_string(self.own.join("HEAD"))
            .ok()
            .and_then(|head| Some(head.strip_prefix("ref: refs/heads/")?.trim().to_string()))
            .unwrap_or_default()
    }

    /// A file by the name git has for it.
    pub fn name_of(&self, file: &Path) -> Option<String> {
        let file = real(file);
        let name = file.strip_prefix(&self.folder).ok()?.to_str()?;
        Some(name.replace('\\', "/")).filter(|name| !name.is_empty())
    }
}

/// The path without links in it. Of a file that is not there yet, the folders that are.
fn real(path: &Path) -> PathBuf {
    for at in path.ancestors() {
        if let Ok(found) = at.canonicalize() {
            let rest = path.strip_prefix(at).unwrap_or(Path::new(""));
            let found = as_programs_write_it(found);
            return if rest.as_os_str().is_empty() {
                found
            } else {
                found.join(rest)
            };
        }
    }
    path.to_path_buf()
}

/// Windows answers with a form of the path that many programs do not take.
fn as_programs_write_it(path: PathBuf) -> PathBuf {
    match path.to_str().and_then(|path| path.strip_prefix(r"\\?\")) {
        Some(plain) if cfg!(windows) && !plain.starts_with("UNC") => PathBuf::from(plain),
        _ => path,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_worktree_is_a_checkout_of_the_same_repository() {
        let root = std::env::temp_dir().join(format!("checkout-{}", std::process::id()));
        let git = root.join("shop/.git/worktrees/wip");
        std::fs::create_dir_all(&git).unwrap();
        std::fs::create_dir_all(root.join("wip/src")).unwrap();
        std::fs::write(root.join("shop/.git/HEAD"), "ref: refs/heads/main\n").unwrap();
        std::fs::write(git.join("HEAD"), "ref: refs/heads/fix/door\n").unwrap();
        std::fs::write(git.join("commondir"), "../..\n").unwrap();
        std::fs::write(
            root.join("wip/.git"),
            format!("gitdir: {}\n", git.display()),
        )
        .unwrap();

        let shop = Checkout::around(&root.join("shop")).unwrap();
        let wip = Checkout::around(&root.join("wip/src/new/door.rs")).unwrap();
        assert_eq!(wip.shared, shop.shared);
        assert_ne!(wip.folder, shop.folder);
        assert_eq!(
            [shop.branch(), wip.branch()],
            ["main".to_string(), "fix/door".to_string()]
        );
        assert_eq!(
            wip.name_of(&root.join("wip/src/new/door.rs")).unwrap(),
            "src/new/door.rs"
        );
        assert_eq!(wip.name_of(&root.join("shop/a")), None);
        std::fs::remove_dir_all(root).unwrap();
    }
}
