//! Working with teammates through a repository nobody trusts.
//!
//! Each person publishes records there. Every record is signed by its author, numbered so that an
//! older copy cannot take the place of a newer one, and sealed so that only the team reads it.
//! What one person writes to another is sealed again, for those two alone.

// Reached from the team commands, which arrive with the change that carries records to the repository.
#![allow(dead_code)]

pub mod keys;
pub mod record;
