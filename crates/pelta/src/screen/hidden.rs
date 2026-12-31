use crate::core::desk;
use std::collections::BTreeSet;

const FILE: &str = "hidden.json";

/// The projects that are kept off the page. There is none of it until the person chose once.
#[derive(Default, PartialEq)]
pub struct Hidden(Option<BTreeSet<String>>);

impl Hidden {
    pub fn kept() -> Hidden {
        Hidden(desk::home().and_then(|home| desk::read(&home.join(FILE))))
    }

    pub fn was_asked(&self) -> bool {
        self.0.is_some()
    }

    pub fn has(&self, key: &str) -> bool {
        self.0.as_ref().is_some_and(|hidden| hidden.contains(key))
    }

    pub fn change(keys: Vec<String>, is_hidden: bool) -> Result<(), String> {
        let home = desk::home().ok_or("no home folder")?;
        let mut hidden = Hidden::kept().0.unwrap_or_default();
        match is_hidden {
            true => hidden.extend(keys),
            false => hidden.retain(|key| !keys.contains(key)),
        }
        desk::make_folder(&home)?;
        desk::write(&home.join(FILE), &hidden)
    }
}
