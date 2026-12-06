//! Contracts every platform (Linux, Android…) must implement.

use std::io;
use std::path::PathBuf;

/// Launcher directories. On Linux they follow XDG; on Android the
/// native layer resolves them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppDirs {
    pub config: PathBuf,
    pub data: PathBuf,
    pub cache: PathBuf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerAction {
    Shutdown,
    Reboot,
    Suspend,
}

impl PowerAction {
    pub fn label(self) -> &'static str {
        match self {
            PowerAction::Shutdown => "Shut down",
            PowerAction::Reboot => "Restart",
            PowerAction::Suspend => "Suspend",
        }
    }
}

/// Operating-system dependent services.
pub trait Platform {
    fn dirs(&self) -> AppDirs;
    /// Power actions available on this platform.
    fn power_actions(&self) -> Vec<PowerAction>;
    fn run_power(&self, action: PowerAction) -> io::Result<()>;
    /// Is the Retrobox integration available? (desktop Linux only)
    fn retrobox_available(&self) -> bool {
        false
    }
    /// Applications the launcher can start from its Applications card.
    fn apps(&self) -> Vec<crate::apps::AppEntry> {
        Vec::new()
    }
    /// The machine's own battery, if it has one (laptops, handhelds).
    fn battery(&self) -> Option<crate::status::Battery> {
        None
    }
    /// Network, Bluetooth, audio and display services this platform offers
    /// (blocking; the app runs them on a worker thread). None by default.
    fn services(&self) -> crate::services::Services {
        crate::services::Services::default()
    }
}
