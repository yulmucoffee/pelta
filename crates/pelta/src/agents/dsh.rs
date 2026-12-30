//! DeepSeek Harness.

use crate::core::agent::Agent;

pub struct Dsh;

impl Agent for Dsh {
    fn name(&self) -> &'static str {
        "dsh"
    }
    fn title(&self) -> &'static str {
        "DeepSeek Harness"
    }
    fn command(&self) -> &'static [&'static str] {
        &["dsh", "--profile", "headless", "{prompt}"]
    }
    /// Its profile for work nobody watches, named with `--profile` or alone.
    fn works_alone(&self, args: &[String]) -> bool {
        args.iter().any(|arg| arg == "headless")
    }
}
