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
}
