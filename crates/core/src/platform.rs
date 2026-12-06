//! Contratos que cada plataforma (Linux, Android…) debe implementar.

use std::io;
use std::path::PathBuf;

/// Directorios propios del launcher. En Linux siguen XDG; en Android los
/// resuelve la capa nativa.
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
            PowerAction::Shutdown => "Apagar",
            PowerAction::Reboot => "Reiniciar",
            PowerAction::Suspend => "Suspender",
        }
    }
}

/// Servicios dependientes del sistema operativo.
pub trait Platform {
    fn dirs(&self) -> AppDirs;
    /// Acciones de energía disponibles en esta plataforma.
    fn power_actions(&self) -> Vec<PowerAction>;
    fn run_power(&self, action: PowerAction) -> io::Result<()>;
    /// ¿Está disponible la integración con Retrobox? (solo Linux de escritorio)
    fn retrobox_available(&self) -> bool {
        false
    }
}
