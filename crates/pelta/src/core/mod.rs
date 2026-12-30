//! Requests and answers, the store, and the rules that stop a loop. Nothing in here names an agent
//! program: what differs from one to the next is behind `agent::Agent` and lives in `agents/`.

pub mod agent;
pub mod ask;
pub mod git;
pub mod hook;
pub mod init;
pub mod person;
pub mod run;
pub mod shell;
pub mod store;
pub mod text;
pub mod tree;
