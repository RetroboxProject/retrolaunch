//! Configuración propia del launcher, en un archivo TOML de texto.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Estilos de vista de la lista de juegos, como en EmulationStation
/// (`basic` / `detailed` / `grid`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ViewStyle {
    Basic,
    #[default]
    Detailed,
    Grid,
}

impl ViewStyle {
    pub const ALL: [ViewStyle; 3] = [ViewStyle::Basic, ViewStyle::Detailed, ViewStyle::Grid];
    pub fn next(self) -> Self {
        match self {
            ViewStyle::Basic => ViewStyle::Detailed,
            ViewStyle::Detailed => ViewStyle::Grid,
            ViewStyle::Grid => ViewStyle::Basic,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            ViewStyle::Basic => "Lista",
            ViewStyle::Detailed => "Detallada",
            ViewStyle::Grid => "Cuadrícula",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Vista por defecto de las listas de juegos.
    pub gamelist_view: ViewStyle,
    /// Sobreescrituras por sistema (clave = nombre Batocera).
    pub system_views: BTreeMap<String, ViewStyle>,
    pub roms_dir: PathBuf,
    /// Id del tema (`light`, `dark` o una carpeta de `<config>/themes`).
    pub theme: String,
    /// Solo tiene efecto en Linux de escritorio; requiere reiniciar.
    pub retrobox_integration: bool,
    /// Fondo estático opcional.
    pub wallpaper: Option<PathBuf>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            gamelist_view: ViewStyle::default(),
            system_views: BTreeMap::new(),
            roms_dir: PathBuf::from("/var/penguintb/juegos/roms"),
            theme: "dark".to_string(),
            retrobox_integration: false,
            wallpaper: None,
        }
    }
}

impl Config {
    pub fn parse(text: &str) -> Result<Self, toml::de::Error> {
        toml::from_str(text)
    }

    /// Carga la configuración; si no existe, devuelve la de por defecto y la
    /// escribe para que el usuario pueda editarla.
    pub fn load_or_create(path: &Path) -> Self {
        match std::fs::read_to_string(path) {
            Ok(text) => Self::parse(&text).unwrap_or_else(|e| {
                eprintln!("config inválida en {}: {e}; usando valores por defecto", path.display());
                Self::default()
            }),
            Err(_) => {
                let cfg = Self::default();
                let _ = cfg.save(path);
                cfg
            }
        }
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let text = toml::to_string_pretty(self).map_err(std::io::Error::other)?;
        std::fs::write(path, text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_config_uses_defaults() {
        let c = Config::parse("theme = \"light\"").unwrap();
        assert_eq!(c.theme, "light");
        assert_eq!(c.roms_dir, Config::default().roms_dir);
    }

    #[test]
    fn roundtrip() {
        let c = Config { retrobox_integration: true, ..Config::default() };
        let text = toml::to_string_pretty(&c).unwrap();
        assert_eq!(Config::parse(&text).unwrap(), c);
    }
}
