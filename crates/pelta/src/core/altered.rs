//! Names that unfinished work elsewhere defines in another way than the main branch does. Code that
//! uses one the old way merges without a conflict and then does not work.

use super::checkout::Checkout;
use super::desk::{self, Desk};
use super::git;
use super::ledger::{is_a_test, Ledger};
use super::open::Open;
use super::say::{self, Word};
use super::scrub::Secrets;
use super::text::seen;
use super::work::{code_names, Work};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

const MOST: usize = 100;
const MOST_WORK: usize = 10;
const LINE: usize = 160;
const NEW_LINES: usize = 3;
const SHORTEST: usize = 4;

const BEFORE_IT: &[&str] = &[
    "pub",
    "pub(crate)",
    "pub(super)",
    "export",
    "default",
    "async",
    "unsafe",
    "abstract",
    "public",
    "private",
    "protected",
    "static",
    "final",
    "readonly",
];
const DEFINES: &[&str] = &[
    "fn",
    "func",
    "function",
    "def",
    "class",
    "struct",
    "enum",
    "trait",
    "interface",
    "type",
    "const",
    "let",
    "var",
];
/// Inside a function these name what nobody else can use.
const MAY_BE_LOCAL: &[&str] = &["const", "let", "var"];
const OWN: &[&str] = &["self.", "this."];
/// What these open holds members, one to a line, that are used by their names elsewhere.
const HOLDS_MEMBERS: &[&str] = &["struct", "interface", "type", "class", "union"];
/// A member stands one step in. Deeper is a local with its type, or part of a value.
const ONE_STEP: usize = 4;
const IMPORTS: &[&str] = &["from ", "import ", "use "];

#[derive(Serialize, Deserialize, Default, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Altered {
    pub name: String,
    pub file: String,
    pub was: String,
    pub now: Vec<String>,
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct OfWork {
    at: i64,
    altered: Vec<Altered>,
    /// Of what others alter, what the lines it added use.
    uses: BTreeSet<String>,
}

type Known = BTreeMap<String, OfWork>;

/// Asks git only about work with news, and that of the session at hand: its files may have changed
/// since it said so.
pub fn look(desk: &Desk, ledger: &Ledger, session: &str) {
    let mut known: Known = desk::read(&kept(desk));
    let under_way = ledger.work.iter().rev().filter(|work| work.is_under_way());
    let mut found = Known::new();
    let mut added = Vec::new();
    for work in under_way.take(MOST_WORK) {
        let of_work = match known.remove(&work.id) {
            Some(before) if before.at == work.at && work.session != session => before,
            _ => {
                let patches = patches_of(work).unwrap_or_default();
                added.push((&work.id, added_in(&patches)));
                OfWork {
                    at: work.at,
                    altered: altered_in(work, &patches),
                    uses: BTreeSet::new(),
                }
            }
        };
        found.insert(work.id.clone(), of_work);
    }
    let pulls = Open::of(desk).pulls;
    let of_pulls = pulls.iter().flat_map(|pull| &pull.altered);
    let all: Vec<Altered> = found
        .values()
        .flat_map(|of| &of.altered)
        .chain(of_pulls)
        .cloned()
        .collect();
    for (id, text) in added {
        let used = all.iter().filter(|one| one.is_used_in(&text));
        if let Some(of_work) = found.get_mut(id) {
            of_work.uses = used.map(Altered::key).collect();
        }
    }
    let _ = desk::write(&kept(desk), &found);
}

fn patches_of(work: &Work) -> Option<BTreeMap<String, String>> {
    let is_here = Checkout::around(&work.folder)?.branch() == work.branch;
    let files: Vec<&str> = work.files.keys().map(String::as_str).collect();
    git::patches(&work.folder, &work.branch, is_here, &files)
}

fn added_in(patches: &BTreeMap<String, String>) -> String {
    let lines = patches.values().flat_map(|patch| patch.lines());
    let added: Vec<&str> = lines.filter_map(|line| line.strip_prefix('+')).collect();
    added.join("\n")
}

fn altered_in(work: &Work, patches: &BTreeMap<String, String>) -> Vec<Altered> {
    let mut all: Vec<Altered> = patches
        .iter()
        .flat_map(|(file, patch)| in_patch(file, patch))
        .collect();
    all.truncate(MOST);
    let secrets = Secrets::of(&work.folder);
    for line in all
        .iter_mut()
        .flat_map(|one| std::iter::once(&mut one.was).chain(&mut one.now))
    {
        *line = secrets.hide(line);
    }
    all
}

pub fn in_patch(file: &str, patch: &str) -> Vec<Altered> {
    if is_a_test(file) {
        return Vec::new();
    }
    let added = |line: &str| line.strip_prefix('+').map(|line| bare(line).to_string());
    let all_new: Vec<String> = patch.lines().filter_map(added).collect();
    let mut found: Vec<Altered> = Vec::new();
    for hunk in patch.split("\n@@") {
        let new: Vec<&str> = hunk
            .lines()
            .filter_map(|line| line.strip_prefix('+'))
            .collect();
        let is_in_a_type = hunk.lines().next().is_some_and(opens_a_type);
        let defined_in =
            |line| defined_in(line).or_else(|| member_in(line).filter(|_| is_in_a_type));
        for was in hunk.lines().filter_map(|line| line.strip_prefix('-')) {
            let Some(name) = defined_in(was) else {
                continue;
            };
            let is_known = found.iter().any(|one| one.name == name);
            if is_known || all_new.iter().any(|line| line == bare(was)) {
                continue;
            }
            let mut now: Vec<&str> = new
                .iter()
                .copied()
                .filter(|line| defined_in(line).is_some())
                .collect();
            now.sort_by_key(|line| defined_in(line) != Some(name));
            if defined_in(now.first().unwrap_or(&"")) == Some(name) {
                now.truncate(1);
            }
            now.truncate(NEW_LINES);
            let short = |line: &str| seen(line.trim(), LINE);
            found.push(Altered {
                name: name.to_string(),
                file: file.to_string(),
                was: short(was),
                now: now.into_iter().map(short).collect(),
            });
        }
    }
    found
}

pub fn words(
    desk: &Desk,
    ledger: &Ledger,
    checkout: &Checkout,
    session: &str,
    text: &str,
    now: i64,
) -> Vec<Word> {
    let branch = checkout.branch();
    let is_elsewhere = |work: &&Work| {
        let is_here = work.folder == checkout.folder && work.branch == branch;
        work.is_under_way() && work.session != session && !is_here
    };
    let known: Known = desk::read(&kept(desk));
    let mine = ledger.work_of(session).and_then(|work| known.get(&work.id));
    let is_used = |one: &Altered| {
        let is_in_mine = mine.is_some_and(|mine| mine.uses.contains(&one.key()));
        (is_in_mine || one.is_used_in(text)) && one.is_old_in(&checkout.folder)
    };
    let mut words = Vec::new();
    for work in ledger.work.iter().filter(is_elsewhere) {
        let altered = known.get(&work.id).into_iter().flat_map(|of| &of.altered);
        let used = altered.filter(|one| is_used(one));
        words.extend(used.map(|one| say::altered(work, one, now)));
    }
    let is_own = |of: &str| {
        let mut work = ledger.work.iter().filter(|work| work.is_under_way());
        !of.is_empty() && (of == branch || work.any(|work| work.branch == of))
    };
    for pull in &Open::of(desk).pulls {
        let used = pull.altered.iter().find(|one| is_used(one));
        if let Some(one) = used.filter(|_| pull.is_of_the_project && !is_own(&pull.branch)) {
            words.push(say::altered_in_a_pull(pull, one));
        }
    }
    words
}

fn kept(desk: &Desk) -> PathBuf {
    desk.at.join("altered.json")
}

impl Altered {
    fn key(&self) -> String {
        format!("{} {}", self.file, self.name)
    }

    /// A name of one everyday word counts only beside that of its file, as in `mail.send` or, for
    /// a field, `sum(i.amount for i in invoices)`.
    fn is_used_in(&self, text: &str) -> bool {
        if !text.contains(&self.name) {
            return false;
        }
        if code_names(&self.name).contains(&self.name) {
            return is_a_word_in(&self.name, text);
        }
        let stem = Path::new(&self.file).file_stem().unwrap_or_default();
        let stem = stem.to_string_lossy();
        let of_its_file = [".", "::"].map(|link| format!("{stem}{link}{}", self.name));
        let is_member = member_of(&self.was) == Some(&self.name);
        let is_field = is_member || OWN.iter().any(|own| self.was.starts_with(own));
        let field = format!(".{}", self.name);
        let is_read = |line: &str| {
            let mut after = line.split(&field).skip(1);
            after.any(|rest| !rest.starts_with(is_part_of_a_word))
                || (is_member
                    && line
                        .split([',', '{', '('])
                        .any(|part| member_of(part) == Some(&self.name)))
        };
        text.lines().any(|line| {
            let is_beside = || {
                let line = line.to_lowercase();
                is_a_word_in(&stem, &line) || is_a_word_in(&format!("{stem}s"), &line)
            };
            let is_import = IMPORTS
                .iter()
                .any(|start| line.trim_start().starts_with(start));
            of_its_file.iter().any(|name| is_a_word_in(name, line))
                || (is_import && is_a_word_in(&stem, line) && is_a_word_in(&self.name, line))
                || (is_field && is_read(line) && is_beside())
        })
    }

    /// Where the change is there already, the agent sees it.
    fn is_old_in(&self, folder: &Path) -> bool {
        let text = std::fs::read_to_string(folder.join(&self.file)).unwrap_or_default();
        let name = Some(self.name.as_str());
        text.lines()
            .any(|line| defined_in(line) == name || member_of(line) == name)
            && !self
                .now
                .iter()
                .any(|now| text.lines().any(|line| line.trim() == now))
    }
}

fn is_a_word_in(word: &str, text: &str) -> bool {
    text.match_indices(word).any(|(at, _)| {
        !text[..at].ends_with(is_part_of_a_word)
            && !text[at + word.len()..].starts_with(is_part_of_a_word)
    })
}

fn is_part_of_a_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn bare(line: &str) -> &str {
    let mut line = line.trim();
    while let Some((first, rest)) = line.split_once(char::is_whitespace) {
        if !BEFORE_IT.contains(&first) {
            break;
        }
        line = rest.trim_start();
    }
    line
}

fn defined_in(line: &str) -> Option<&str> {
    let is_inside = line.starts_with(char::is_whitespace);
    let line = bare(line);
    let is_part = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let end_of_name = |text: &str| text.find(|c| !is_part(c)).unwrap_or(text.len());
    let own = OWN.iter().find_map(|own| line.strip_prefix(own));
    let name = match own {
        Some(field) => {
            let (name, value) = field.split_at(end_of_name(field));
            let value = value.trim_start();
            let is_set = value.starts_with(':') || value.starts_with('=');
            (is_set && !value.starts_with("==")).then_some(name)?
        }
        None => {
            let (keyword, rest) = line.split_once(char::is_whitespace)?;
            let is_local = is_inside && MAY_BE_LOCAL.contains(&keyword);
            let rest = rest.trim_start();
            (DEFINES.contains(&keyword) && !is_local).then_some(&rest[..end_of_name(rest)])?
        }
    };
    (name.len() >= SHORTEST).then_some(name)
}

/// The line git puts after a hunk's place: the last one before it that begins at the left edge.
fn opens_a_type(head: &str) -> bool {
    let opened = head.rsplit_once("@@ ").map_or("", |(_, opened)| opened);
    let keyword = bare(opened).split_whitespace().next();
    keyword.is_some_and(|keyword| HOLDS_MEMBERS.contains(&keyword))
}

fn member_in(line: &str) -> Option<&str> {
    let steps = line.len() - line.trim_start().len();
    (1..=ONE_STEP).contains(&steps).then(|| member_of(line))?
}

/// `amount: u64,` and `amount?: number;` name a member wherever they stand.
fn member_of(line: &str) -> Option<&str> {
    let line = bare(line);
    let is_part = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let (name, rest) = line.split_at(line.find(|c| !is_part(c))?);
    let kind = rest.strip_prefix('?').unwrap_or(rest).strip_prefix(':')?;
    let is_one = !kind.starts_with(':') && !kind.trim().is_empty();
    (is_one && name.len() >= SHORTEST).then_some(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_defined_in_another_way_is_found_with_what_it_is_now() {
        let found = |patch: &str| -> Vec<String> {
            let all = in_patch("shop/mail.py", patch);
            let one = |one: Altered| format!("{}: {} > {}", one.name, one.was, one.now.join(" | "));
            all.into_iter().map(one).collect()
        };
        assert_eq!(
            found("@@ -4 +4 @@\n-def send(to, text):\n+def send(to, subject, text):"),
            ["send: def send(to, text): > def send(to, subject, text):"]
        );
        assert_eq!(
            found("@@ -4 +4 @@\n-        self.amount = amount\n+        self.amount_cents = amount_cents"),
            ["amount: self.amount = amount > self.amount_cents = amount_cents"]
        );
        assert_eq!(
            found("@@ -4 +4 @@ pub struct Invoice {\n-    pub amount: u64,\n+    pub amount_cents: u64,"),
            ["amount: pub amount: u64, > pub amount_cents: u64,"]
        );
        assert_eq!(
            found("@@ -4 +4 @@ export interface Invoice {\n-  readonly amount?: number;\n+  readonly amount?: Money;"),
            ["amount: readonly amount?: number; > readonly amount?: Money;"]
        );
        // A value with a name, and a local with its type.
        for same in [
            "@@ -4 +4 @@ fn total(cart: &Cart) -> Invoice {\n-    amount: 10,\n+    amount_cents: 10,",
            "@@ -4 +4 @@ class Invoice:\n-        total: int = 0\n+        total_cents: int = 0",
        ] {
            assert_eq!(found(same), Vec::<String>::new(), "{same}");
        }
        // Moved, made public, a local, and a call.
        for same in [
            "@@ -1 +0,0 @@\n-fn total(cart: &Cart) {\n@@ -8 +9 @@\n+    fn total(cart: &Cart) {",
            "@@ -1 +1 @@\n-fn total(cart: &Cart) {\n+pub fn total(cart: &Cart) {",
            "@@ -1 +1 @@\n-  const total = 1;\n+  const total = 2;",
            "@@ -1 +1 @@\n-    send(to, text)\n+    send(to, subject, text)",
        ] {
            assert_eq!(found(same), Vec::<String>::new(), "{same}");
        }
    }

    #[test]
    fn an_everyday_word_is_that_name_only_beside_its_file() {
        let of = |name: &str| Altered {
            name: name.to_string(),
            file: "shop/mail.py".to_string(),
            ..Altered::default()
        };
        assert!(of("send").is_used_in("mail.send(to, text)"));
        assert!(of("send").is_used_in("from shop.mail import send"));
        assert!(!of("send").is_used_in("socket.send(mail)"));
        assert!(!of("send").is_used_in("mail.send_all(to)"));
        let field = Altered {
            was: "self.amount = amount".to_string(),
            file: "shop/invoice.py".to_string(),
            ..of("amount")
        };
        assert!(field.is_used_in("sum(i.amount for i in invoices)"));
        assert!(!field.is_used_in("sum(i.amount for i in payments)"));
        let member = Altered {
            was: "pub amount: u64,".to_string(),
            file: "shop/invoice.rs".to_string(),
            ..of("amount")
        };
        assert!(member.is_used_in("let due = invoice.amount;"));
        assert!(member.is_used_in("Invoice { amount: 10, paid: false }"));
        assert!(!member.is_used_in("Payment { amount: 10 }"));
        assert!(of("find_user").is_used_in("u = find_user(1)"));
        assert!(!of("find_user").is_used_in("find_users()"));
    }
}
