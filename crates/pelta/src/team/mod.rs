//! Working with teammates through a repository nobody trusts.
//!
//! Each person publishes records there. Every record is signed by its author, numbered so that an
//! older copy cannot take the place of a newer one, and sealed so that only the team reads it.
//! What one person writes to another is sealed again, for those two alone.

// What passes between two teammates is read and written by the change that lets them ask each other.
#![allow(dead_code)]

pub mod hub;
pub mod invite;
pub mod keys;
pub mod local;
pub mod people;
pub mod record;
pub mod roster;
pub mod state;
pub mod sync;

use serde_json::{Map, Value};

/// A JSON object with exactly these fields, so that nothing rides along unread.
fn object<'a>(value: &'a Value, fields: &[&str]) -> Option<&'a Map<String, Value>> {
    let object = value.as_object()?;
    (object.len() == fields.len() && fields.iter().all(|field| object.contains_key(*field)))
        .then_some(object)
}

fn bytes<const N: usize>(value: &Value) -> Option<[u8; N]> {
    keys::unhex_exact(value.as_str()?)
}

fn number(bytes: &[u8]) -> Option<u64> {
    Some(u64::from_be_bytes(bytes.try_into().ok()?))
}
