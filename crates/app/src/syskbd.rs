//! Runs Retrobox's `retrobox-system-settings keyboard …` (the system's keyboard
//! layout). The session reads the layout when it starts, so a change applies
//! after a restart of the session.

use retrolaunch_core::keyboard::{self, Layouts};
use std::path::PathBuf;
use std::process::Command;

const PROGRAM: &str = "retrobox-system-settings";

/// The program, in `PATH`, `~/.local/bin` or `/usr/bin`.
fn program() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/bin"));
    let path = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect::<Vec<_>>()).unwrap_or_default();
    path.into_iter().chain(home).chain([PathBuf::from("/usr/bin")]).map(|d| d.join(PROGRAM)).find(|p| p.is_file())
}

fn run(args: &[&str]) -> Result<String, String> {
    let program = program().ok_or_else(|| format!("{PROGRAM} is not installed"))?;
    let out = Command::new(program).args(args).output().map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    if out.status.success() {
        Ok(text)
    } else {
        let why = String::from_utf8_lossy(&out.stderr);
        Err(why.lines().last().or_else(|| text.lines().last()).unwrap_or("failed").to_string())
    }
}

/// The layouts and the one in use, when the program is there.
pub fn load() -> Option<Layouts> {
    let layouts = keyboard::parse_pairs(&run(&["keyboard", "list-layouts"]).ok()?);
    let (layout, variant) = keyboard::parse_current(&run(&["keyboard", "get"]).ok()?);
    (!layouts.is_empty()).then_some(Layouts { layouts, layout, variant })
}

pub fn variants(layout: &str) -> Vec<(String, String)> {
    run(&["keyboard", "list-variants", layout]).map(|t| keyboard::parse_pairs(&t)).unwrap_or_default()
}

pub fn set(layout: &str, variant: &str) -> Result<(), String> {
    let mut args = vec!["keyboard", "set", layout];
    if !variant.is_empty() {
        args.push(variant);
    }
    run(&args).map(|_| ())
}
