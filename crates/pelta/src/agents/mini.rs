//! mini-SWE-agent.

use crate::core::agent::Agent;

pub struct Mini;

impl Agent for Mini {
    fn name(&self) -> &'static str {
        "mini"
    }
    fn title(&self) -> &'static str {
        "mini-SWE-agent"
    }
    fn command(&self) -> &'static [&'static str] {
        &["mini", "-t", "{prompt}", "-y", "--exit-immediately"]
    }
    fn works_alone(&self, args: &[String]) -> bool {
        args.iter().any(|arg| arg == "-t" || arg == "--task")
    }
    fn asks_less_with(&self, command: &[&str]) -> Option<&'static str> {
        command
            .iter()
            .any(|word| matches!(*word, "-y" | "--yolo"))
            .then_some("With `-y` it runs every command it thinks of without asking you.")
    }
}
