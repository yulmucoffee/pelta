//! What is recorded about work in a project, how it is shared, and what is told of it. Nothing in
//! here names an agent program: what differs from one to the next is behind `agent::Agent` and
//! lives in `agents/`.

pub mod agent;
pub mod apart;
pub mod checkout;
pub mod courier;
pub mod git;
pub mod hook;
pub mod inbox;
pub mod init;
pub mod mine;
pub mod notes;
pub mod overlap;
pub mod records;
pub mod secrets;
pub mod shell;
pub mod state;
pub mod status;
pub mod sync;
pub mod text;

/// What a command prints, and the code it ends with.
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

/// An error, and the one thing to do about it.
pub fn cannot(what: &str, next: &str) -> Outcome {
    Outcome {
        text: format!("error: {what}\nnext: {next}"),
        code: 2,
    }
}
