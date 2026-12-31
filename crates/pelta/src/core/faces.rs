//! The pictures people have on GitHub. The page asks this server for them, so opening it tells
//! nobody anything.

use super::courier::run;
use super::desk::{self, now};
use super::issues::Hub;
use super::text::short_name;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

const DAY: i64 = 24 * 60 * 60;
const EVERY: i64 = 7 * DAY;
const EVERY_WITHOUT: i64 = DAY;
const FROM: &str = "https://avatars.githubusercontent.com/";
const MOST: usize = 20;
const AT_ONCE: usize = 5;
const MOST_BYTES: &str = "200000";
const LIMIT: Duration = Duration::from_secs(15);
const KINDS: [(&[u8], &str); 3] = [
    (b"\x89PNG\r\n", "image/png"),
    (b"\xff\xd8\xff", "image/jpeg"),
    (b"GIF8", "image/gif"),
];

/// Whose picture, and what leads to it.
#[derive(Clone, PartialEq, Debug)]
pub struct Person {
    pub place: String,
    /// Empty for the person here.
    pub name: String,
    /// One that carries the name.
    pub commit: String,
}

impl Person {
    fn key(&self) -> String {
        key(&self.place, &self.name)
    }
}

#[derive(Serialize, Deserialize, Default, Clone, PartialEq, Debug)]
#[serde(default)]
struct Known {
    asked: i64,
    has_one: bool,
}

#[derive(Serialize, Deserialize, Default, Clone, PartialEq, Debug)]
pub struct Faces(BTreeMap<String, Known>);

fn key(place: &str, name: &str) -> String {
    match name {
        "" => short_name("me"),
        name => short_name(&format!("{place}\n{name}")),
    }
}

fn folder() -> Option<PathBuf> {
    Some(desk::home()?.join("faces"))
}

fn index() -> Option<PathBuf> {
    Some(desk::home()?.join("faces.json"))
}

pub fn picture(key: &str) -> Option<(&'static str, Vec<u8>)> {
    let is_key = key.len() == 16 && key.bytes().all(|b| b.is_ascii_hexdigit());
    let bytes = std::fs::read(folder().filter(|_| is_key)?.join(key)).ok()?;
    Some((kind(&bytes)?, bytes))
}

fn kind(bytes: &[u8]) -> Option<&'static str> {
    let mut kinds = KINDS.iter();
    let known = kinds.find(|(begins, _)| bytes.starts_with(begins));
    known.map(|(_, kind)| *kind)
}

impl Faces {
    pub fn known() -> Faces {
        index().map(|file| desk::read(&file)).unwrap_or_default()
    }

    pub fn of(&self, place: &str, name: &str) -> Option<String> {
        let key = key(place, name);
        self.0.get(&key)?.has_one.then_some(key)
    }

    pub fn due(&self, mut people: Vec<Person>) -> Vec<Person> {
        people.retain(|person| {
            let known = self.0.get(&person.key());
            known.is_none_or(|known| {
                let every = if known.has_one { EVERY } else { EVERY_WITHOUT };
                !(0..every).contains(&(now() - known.asked))
            })
        });
        people.truncate(MOST);
        people
    }

    pub fn ask(&mut self, people: &[Person]) {
        for some in people.chunks(AT_ONCE) {
            let fetched: Vec<_> = std::thread::scope(|scope| {
                let fetching = some.iter().map(|person| scope.spawn(|| fetch(person)));
                let fetching: Vec<_> = fetching.collect();
                fetching.into_iter().map(|one| one.join()).collect()
            });
            for (person, fetched) in some.iter().zip(fetched) {
                let known = self.0.entry(person.key()).or_default();
                known.asked = now();
                known.has_one |= matches!(fetched, Ok(Some(())));
            }
        }
        // Without it the same is only asked again.
        let _ = index().map(|file| desk::write(&file, self));
    }
}

fn fetch(person: &Person) -> Option<()> {
    let hub = Hub {
        place: person.place.clone(),
        nowhere: desk::home()?,
    };
    let who = match person.name.as_str() {
        "" => hub.asks("GET", "user", None).ok()?,
        _ => {
            let path = hub.path(&format!("/commits/{}", person.commit));
            hub.asks("GET", &path, None).ok()?["author"].take()
        }
    };
    let address = who["avatar_url"].as_str()?;
    let is_plain = |b: u8| b.is_ascii_alphanumeric() || b"/?=&._-".contains(&b);
    if !address.strip_prefix(FROM)?.bytes().all(is_plain) {
        return None;
    }
    let with = if address.contains('?') { '&' } else { '?' };
    let mut command = Command::new("curl");
    command
        .args(["-q", "-fsS", "--proto", "=https", "--max-time", "10"])
        .args(["--max-filesize", MOST_BYTES])
        .arg(format!("{address}{with}s=64"));
    let bytes = run(&mut command, b"", LIMIT).ok()?;
    kind(&bytes)?;
    let folder = folder()?;
    desk::make_folder(&folder).ok()?;
    std::fs::write(folder.join(person.key()), bytes).ok()
}
