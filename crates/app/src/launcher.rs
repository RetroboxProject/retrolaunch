//! Spawns the game process and reports its end back to the UI loop.

use retrolaunch_core::launch::{self, LaunchSpec, PadInfo};
use std::process::{Command, Stdio};
use std::sync::mpsc::{channel, Receiver};

/// A running game.
pub struct Running {
    pub name: String,
    /// The ROM, to count the play when the game ends well.
    pub path: std::path::PathBuf,
    pub rx: Receiver<Outcome>,
}

/// How the launched process ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// Exit code 0.
    Finished,
    /// A non-zero exit code (`None`: killed by a signal).
    Exited(Option<i32>),
    /// The process could not be started.
    NotStarted(String),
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
pub fn spawn(name: String, path: std::path::PathBuf, spec: LaunchSpec, log: std::path::PathBuf) -> Running {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let stderr = std::fs::File::create(&log).map(Stdio::from).unwrap_or_else(|_| Stdio::null());
        let outcome = match Command::new(&spec.program).args(&spec.args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(stderr).status() {
            Ok(st) if st.success() => Outcome::Finished,
            Ok(st) => Outcome::Exited(st.code()),
            Err(e) => Outcome::NotStarted(format!("{}: {e}", spec.program.display())),
        };
        let _ = tx.send(outcome);
    });
    Running { name, path, rx }
}
