//! What is recorded about work in a project, and what is told of it, when and to whom. Nothing in
//! here names an agent program: what differs from one to the next is behind `agent::Agent` and
//! lives in `agents/`.
//!
//! An agent waits for `hook` alone, which reads two files and adds a line to one. `tend` runs
//! beside it, asks git what became of the work, and writes down what the next hook goes by.

pub mod agent;
pub mod altered;
pub mod apart;
pub mod check;
pub mod checkout;
pub mod commands;
pub mod conversation;
pub mod courier;
pub mod desk;
pub mod faces;
pub mod git;
pub mod guide;
pub mod hook;
pub mod init;
pub mod issues;
pub mod joined;
pub mod journal;
pub mod ledger;
pub mod near;
pub mod nearby;
pub mod newest;
pub mod notes;
pub mod open;
pub mod person;
pub mod pulls;
pub mod say;
pub mod scrub;
pub mod settle;
pub mod share;
pub mod shell;
pub mod team;
pub mod tend;
pub mod text;
pub mod together;
pub mod wait;
pub mod wire;
pub mod work;

pub struct Outcome {
    pub text: String,
    pub code: u8,
}

pub fn done(text: impl Into<String>) -> Outcome {
    Outcome {
        text: text.into(),
        code: 0,
    }
}

pub fn cannot(what: &str, next: &str) -> Outcome {
    Outcome {
        text: format!("error: {what}\nnext: {next}"),
        code: 2,
    }
}

/// Like `cannot`, for an error that may say itself what to run next.
pub fn failed(error: &str, next: &str) -> Outcome {
    match error.split_once("\nnext: ") {
        Some((what, next)) => cannot(what, next),
        None => cannot(error, next),
    }
}
