//! Spawns the game process and reports its end back to the UI loop.

use retrolaunch_core::launch::{self, LaunchSpec, PadInfo};
use std::process::{Command, Stdio};
use std::sync::mpsc::{channel, Receiver};

/// A running game.
pub struct Running {
    pub name: String,
    pub rx: Receiver<Outcome>,
}

/// How the launched process ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Finished,
    Failed(String),
}

/// Adds the `/dev/input/eventN` path of each pad, read from `/proc/bus/input/devices`.
pub fn with_device_paths(mut pads: Vec<PadInfo>) -> Vec<PadInfo> {
    if let Ok(text) = std::fs::read_to_string("/proc/bus/input/devices") {
        let devices = launch::parse_proc_inputs(&text);
        for p in &mut pads {
            p.devicepath = launch::event_path_for(&devices, &p.name, &p.guid);
        }
    }
    pads
}

/// Spawns `spec` on its own thread and waits for it.
pub fn spawn(name: String, spec: LaunchSpec, log: std::path::PathBuf) -> Running {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let stderr = std::fs::File::create(&log).map(Stdio::from).unwrap_or_else(|_| Stdio::null());
        let outcome = match Command::new(&spec.program).args(&spec.args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(stderr).status() {
            Ok(st) if st.success() => Outcome::Finished,
            Ok(st) => {
                let code = st.code().map_or_else(|| "signal".to_string(), |c| c.to_string());
                Outcome::Failed(last_error(&log).unwrap_or_else(|| format!("exit code {code}")))
            }
            Err(e) => Outcome::Failed(format!("{}: {e}", spec.program.display())),
        };
        let _ = tx.send(outcome);
    });
    Running { name, rx }
}

/// Last `[ERR ]` line Retrobox wrote, without its timestamp prefix.
fn last_error(log: &std::path::Path) -> Option<String> {
    let text = std::fs::read_to_string(log).ok()?;
    let line = text.lines().rev().find(|l| l.starts_with("[ERR"))?;
    line.split_once("] ").map(|(_, rest)| rest.splitn(2, ' ').nth(1).unwrap_or(rest).to_string())
}
