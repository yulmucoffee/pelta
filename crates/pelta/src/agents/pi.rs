//! Pi.

use crate::core::agent::Agent;

pub struct Pi;

impl Agent for Pi {
    fn name(&self) -> &'static str {
        "pi"
    }
    fn title(&self) -> &'static str {
        "Pi"
    }
    fn command(&self) -> &'static [&'static str] {
        &["pi", "-p", "{prompt}"]
    }
    fn works_alone(&self, args: &[String]) -> bool {
        args.iter()
            .any(|arg| matches!(arg.as_str(), "-p" | "--print" | "--mode"))
    }
}
