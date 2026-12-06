//! Launcher configuration, stored in a plain TOML file.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Game list view styles, as in EmulationStation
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
            ViewStyle::Basic => "List",
            ViewStyle::Detailed => "Detailed",
            ViewStyle::Grid => "Grid",
        }
    }
}

/// How the Applications card lays its apps out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AppsStyle {
    #[default]
    Grid,
    List,
}

impl AppsStyle {
    pub fn toggled(self) -> Self {
        match self {
            AppsStyle::Grid => AppsStyle::List,
            AppsStyle::List => AppsStyle::Grid,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Layout of the Applications card.
    pub apps_view: AppsStyle,
    /// Default view of the game lists.
    pub gamelist_view: ViewStyle,
    /// Per-system overrides (key = Batocera name).
    pub system_views: BTreeMap<String, ViewStyle>,
    pub roms_dir: PathBuf,
    /// Theme id (`light`, `dark` or a folder in `<config>/themes`).
    pub theme: String,
    /// Solo tiene efecto en Linux de escritorio; requiere reiniciar.
    pub retrobox_integration: bool,
    /// Optional static wallpaper.
    pub wallpaper: Option<PathBuf>,
    /// Emulator choices: key `system` or `system:rom.ext`, value `emulator/core`.
    pub emulator_overrides: BTreeMap<String, String>,
    /// Generic launch command (`%ROM%`, `%SYSTEM%`, `%BASENAME%`) used when Retrobox is not active.
    pub launch_command: Option<String>,
    /// Player order of the gamepads (stable keys, see `players`).
    pub player_order: Vec<String>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            apps_view: AppsStyle::default(),
            gamelist_view: ViewStyle::default(),
            system_views: BTreeMap::new(),
            roms_dir: PathBuf::from("/var/penguintb/juegos/roms"),
            theme: "dark".to_string(),
            retrobox_integration: true,
            wallpaper: None,
            emulator_overrides: BTreeMap::new(),
            launch_command: None,
            player_order: Vec::new(),
        }
    }
}

impl Config {
    pub fn parse(text: &str) -> Result<Self, toml::de::Error> {
        toml::from_str(text)
    }

    /// Loads the configuration; if missing, returns the defaults and
    /// writes them so the user can edit them.
    pub fn load_or_create(path: &Path) -> Self {
        match std::fs::read_to_string(path) {
            Ok(text) => Self::parse(&text).unwrap_or_else(|e| {
                eprintln!("invalid config in {}: {e}; using defaults", path.display());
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
