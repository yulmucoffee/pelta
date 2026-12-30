//! OpenCode.

use crate::core::agent::Agent;

pub struct OpenCode;

impl Agent for OpenCode {
    fn name(&self) -> &'static str {
        "opencode"
    }
    fn title(&self) -> &'static str {
        "OpenCode"
    }
    fn command(&self) -> &'static [&'static str] {
        &["opencode", "run", "{prompt}"]
    }
}
