use super::agent::{self, Agent};
use super::checkout::Checkout;
use super::desk;
use super::guide;
use super::newest;
use super::share;
use super::text::ago;
use std::path::{Path, PathBuf};

#[derive(Default)]
pub struct Choice<'a> {
    pub only: Option<&'a str>,
    pub file: Option<&'a str>,
    pub remove: bool,
    /// So that an update brings back none a person took out.
    pub connected: bool,
}

pub fn init(choice: Choice) -> Result<String, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let exe = exe.to_string_lossy();
    let mut lines = Vec::new();
    for agent in chosen(choice.only)? {
        let path = match choice.file {
            Some(file) => PathBuf::from(file),
            None => {
                let (Some(path), Some(dir)) = (agent.file(), agent.folder()) else {
                    return Err(
                        "cannot find your home folder\nnext: pelta init <agent> --file <its settings file>".to_string(),
                    );
                };
                // Without its folder the agent is not on this computer, and Pelta does not leave one behind.
                if !dir.is_dir() {
                    if choice.only.is_some() {
                        lines.push(format!(
                            "{}: not found on this computer ({} is missing), so nothing was changed",
                            agent.title(),
                            dir.display()
                        ));
                    }
                    continue;
                }
                path
            }
        };
        if choice.connected && !agent.is_connected(&path) {
            continue;
        }
        if choice.file.is_none() && !choice.remove && agent.has_the_plugin() {
            agent.disconnect(&path)?;
            lines.push(format!("{}: connected by its plugin", agent.title()));
            continue;
        }
        if choice.remove {
            agent.disconnect(&path)?;
            lines.push(format!("removed Pelta's hooks from {}", path.display()));
            continue;
        }
        if choice.connected && agent.is_current(&path) {
            continue;
        }
        agent.connect(&path, &exe)?;
        lines.push(format!(
            "{}: {} ({})",
            agent.title(),
            agent.connected(),
            path.display()
        ));
    }
    if !choice.remove {
        let home = desk::home().ok_or("this computer names no home folder to keep Pelta's records in\nnext: set PELTA_HOME to a folder that can be written, then `pelta init`")?;
        desk::make_folder(&home)?;
    }
    if lines.is_empty() && !choice.connected {
        lines.push("no agent that Pelta connects is on this computer".to_string());
    }
    if !choice.remove && !choice.connected {
        let here = std::env::current_dir().ok();
        let here = here.and_then(|here| Checkout::around(&here));
        lines.extend(here.and_then(|here| share::offer(&here)));
    }
    Ok(lines.join("\n"))
}

pub fn guide(remove: bool) -> Result<String, String> {
    let here = std::env::current_dir().map_err(|e| e.to_string())?;
    let checkout = Checkout::around(&here)
        .ok_or("this folder is not in a git repository\nnext: cd into the project it is about")?;
    if remove {
        return take_out_of_all(&checkout.folder);
    }
    let file = as_it_is_kept(checkout.folder.join(guide::EVERY_AGENT));
    let is_changed = guide::put_in(&file)?;
    let file = file.display();
    Ok(match is_changed {
        true => format!("{file}: agents that read it now know of Pelta. Everyone who gets this repository gets these lines"),
        false => format!("{file}: has the lines already"),
    })
}

fn take_out_of_all(folder: &Path) -> Result<String, String> {
    let mut lines = Vec::new();
    for name in guide::read_first(folder)? {
        let file = as_it_is_kept(folder.join(name));
        if guide::take_out(&file)? {
            lines.push(format!("removed Pelta's lines from {}", file.display()));
        }
    }
    if lines.is_empty() {
        lines.push(format!("no lines of Pelta's are in {}", folder.display()));
    }
    Ok(lines.join("\n"))
}

/// One name of it may be a link to the other.
fn as_it_is_kept(file: PathBuf) -> PathBuf {
    std::fs::canonicalize(&file).unwrap_or(file)
}

fn chosen(only: Option<&str>) -> Result<Vec<&'static dyn Agent>, String> {
    match only {
        Some(name) => agent::named(name)
            .map(|one| vec![one])
            .ok_or_else(|| format!("Pelta cannot connect `{name}`\nnext: pelta init")),
        None => Ok(agent::all().to_vec()),
    }
}

pub fn link(agent: &dyn Agent) -> &'static str {
    let is_here = agent.folder().is_some_and(|dir| dir.is_dir());
    match agent.file().filter(|_| is_here) {
        Some(_) if agent.has_the_plugin() => "plugin",
        Some(file) if agent.is_connected(&file) => "connected",
        Some(_) => "not connected",
        None => "not installed",
    }
}

/// Whether Pelta runs here, for a person who asks: hooks that stand in an agent's settings and
/// never ran are not at work.
pub fn doctor() -> String {
    let mut lines = vec![format!("pelta {}", env!("CARGO_PKG_VERSION"))];
    lines.extend(newest::word(false));
    let first = lines.len();
    let mut is_one_left_out = false;
    for agent in agent::all() {
        let line = match (link(*agent), desk::heard(agent.id())) {
            ("not installed", _) => continue,
            // Nothing of an earlier connection can be left there, so whoever was heard is connected.
            ("not connected", Some(at)) if agent.is_on_a_passing_computer() => {
                format!("connected, heard from {}", ago(desk::now() - at))
            }
            ("connected", Some(at)) => format!("connected, heard from {}", ago(desk::now() - at)),
            ("connected", None) => format!("{}, not heard from yet", agent.connected()),
            (other, _) => {
                is_one_left_out = true;
                other.to_string()
            }
        };
        lines.push(format!("{}: {line}", agent.title()));
    }
    if lines.len() == first {
        lines.push("no agent that Pelta connects is on this computer".to_string());
    }
    if is_one_left_out {
        lines.push("next: pelta init".to_string());
    }
    lines.join("\n")
}
