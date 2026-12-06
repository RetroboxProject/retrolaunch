//! Linux implementations of the settings services, built on the same tools
//! Batocera and Retrobox use: NetworkManager, BlueZ, PipeWire/PulseAudio and
//! xrandr/wlr-randr.

mod audio;
mod bluetooth;
mod display;
mod network;
mod runner;
mod windows;

use retrolaunch_core::services::Services;
use std::path::PathBuf;
use std::sync::Arc;

pub use runner::{Runner, SystemRunner};

/// Detects which services this machine offers. `cache` is where scratch files
/// (the audio test tone) go.
pub fn detect(run: Arc<dyn Runner>, cache: PathBuf) -> Services {
    Services {
        network: network::NmCli::detect(run.clone()).map(|s| Arc::new(s) as _),
        bluetooth: bluetooth::BlueZ::detect(run.clone()).map(|s| Arc::new(s) as _),
        audio: audio::Audio::detect(run.clone(), cache).map(|s| Arc::new(s) as _),
        display: display::Display::detect(run.clone()).map(|s| Arc::new(s) as _),
        windows: windows::Windows::detect(run).map(|s| Arc::new(s) as _),
    }
}

#[cfg(test)]
mod smoke {
    use super::*;
    use retrolaunch_core::services::Request;

    /// Read-only look at the real machine: `cargo test -p retrolaunch-platform -- --ignored --nocapture`.
    #[test]
    #[ignore = "reads the real system's network, Bluetooth, audio and display state"]
    fn real_system_state() {
        let s = detect(Arc::new(SystemRunner), std::env::temp_dir());
        println!("{:?}", s.capabilities());
        for r in [Request::NetRefresh, Request::NetScan, Request::BtRefresh, Request::AudioRefresh, Request::DisplayRefresh] {
            println!("{r:?}\n  -> {:#?}", s.execute(r.clone()));
        }
    }
}
