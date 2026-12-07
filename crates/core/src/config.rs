//! Launcher configuration, stored in a plain TOML file.

use crate::layers;
use serde::{Deserialize, Serialize};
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
    /// Name used in `systems.ini`.
    pub fn id(self) -> &'static str {
        match self {
            ViewStyle::Basic => "basic",
            ViewStyle::Detailed => "detailed",
            ViewStyle::Grid => "grid",
        }
    }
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

/// Locations of the optional extras, edited in the config file (`[paths]`),
/// never in the GUI. Anything left out falls back to Retrobox's folders when
/// the integration is on, else to the launcher's own data directory.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Paths {
    /// Where per-system and per-game feature values are stored (default: `game_settings.ini` in the config directory).
    pub settings_file: Option<PathBuf>,
    /// Shader sets: `<dir>/configs/<set>/rendering-defaults.yml`.
    pub shaders_dir: Option<PathBuf>,
    /// Decoration (bezel) sets: every sub-folder of these is a set; the first folder wins a repeated name.
    pub decorations_dirs: Vec<PathBuf>,
    /// Folder of the custom collections (`custom-<name>.cfg`). Default: EmulationStation's own
    /// `collections` folder with Retrobox, else `collections` in the data directory.
    pub collections_dir: Option<PathBuf>,
    /// Extra folders of feature YAML files, read after the defaults (a file of the same name replaces).
    pub features_dirs: Vec<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Shaders, decorations and feature storage locations (`[paths]`).
    pub paths: Paths,
    /// Per-system settings, read from `systems.ini` (not part of `config.toml`).
    #[serde(skip)]
    pub systems: crate::sysconfig::SystemSettings,
    /// Layout of the Applications card.
    pub apps_view: AppsStyle,
    /// Default view of the game lists.
    pub gamelist_view: ViewStyle,
    /// A line of help under each menu entry (one switch for the whole program).
    pub menu_help: bool,
    /// Legacy single ROMs folder: no longer written (each system's folder is its `path` in
    /// `catalog.ini`); it only seeds those paths. Empty by default (the app then uses `roms` in the launcher's data
    /// directory); Retrobox's own ROMs folder is set here at start-up.
    #[serde(skip_serializing)]
    pub roms_dir: PathBuf,
    /// Theme id (`light`, `dark` or a folder in `<config>/themes`).
    pub theme: String,
    /// Solo tiene efecto en Linux de escritorio; requiere reiniciar.
    pub retrobox_integration: bool,
    /// Optional static wallpaper.
    pub wallpaper: Option<PathBuf>,
    /// Generic launch command (`%ROM%`, `%SYSTEM%`, `%BASENAME%`) used when Retrobox is not active.
    pub launch_command: Option<String>,
    /// Player order of the gamepads (stable keys, see `players`).
    pub player_order: Vec<String>,
    /// Scraper accounts and which media to fetch (`[scraper]`).
    pub scraper: crate::scrape::ScraperConfig,
    /// Folders of systems that do not live under `roms_dir` (Retrobox's `path`): not stored.
    #[serde(skip)]
    pub system_dirs: Vec<PathBuf>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            paths: Paths::default(),
            systems: crate::sysconfig::SystemSettings::default(),
            apps_view: AppsStyle::default(),
            gamelist_view: ViewStyle::default(),
            menu_help: true,
            roms_dir: PathBuf::new(),
            theme: "dark".to_string(),
            retrobox_integration: true,
            wallpaper: None,
            launch_command: None,
            player_order: Vec::new(),
            scraper: crate::scrape::ScraperConfig::default(),
            system_dirs: Vec::new(),
        }
    }
}

/// How the file groups the options: `[global]` for what concerns the launcher as a whole, and one
/// section per kind of option. (`[paths]` and `[scraper]` are sections of [`Config`] itself.)
const SECTIONS: &[(&str, &[&str])] = &[
    ("global", &["retrobox_integration", "launch_command"]),
    ("appearance", &["theme", "wallpaper", "menu_help"]),
    ("views", &["apps_view", "gamelist_view"]),
    ("controllers", &["player_order"]),
];

/// Moves the options of the grouping sections up to the top level of `table`, where [`Config`]
/// reads them (keys written at the top level, as older files had them, are accepted too).
fn flatten(mut table: toml::Table) -> toml::Table {
    for (section, _) in SECTIONS {
        if let Some(toml::Value::Table(group)) = table.remove(*section) {
            for (k, v) in group {
                table.insert(k, v);
            }
        }
    }
    table
}

/// The reverse: every top-level option goes under the section it belongs to (an unknown one under
/// `[global]`); the sections of [`Config`] itself stay as they are.
fn nest(table: toml::Table) -> toml::Table {
    let mut out = toml::Table::new();
    for (k, v) in table {
        if matches!(v, toml::Value::Table(_)) {
            out.insert(k, v);
            continue;
        }
        let section = SECTIONS.iter().find(|(_, keys)| keys.contains(&k.as_str())).map_or("global", |(name, _)| *name);
        if let toml::Value::Table(group) = out.entry(section).or_insert_with(|| toml::Value::Table(toml::Table::new())) {
            group.insert(k, v);
        }
    }
    out
}

impl Config {
    pub fn parse(text: &str) -> Result<Self, toml::de::Error> {
        flatten(text.parse::<toml::Table>()?).try_into()
    }

    /// Loads the configuration: `path` plus its drop-ins in `path.d/*.toml`
    /// (see [`crate::layers`]). If `path` is missing, the defaults are
    /// returned and written so the user can edit them.
    pub fn load_or_create(path: &Path) -> Self {
        let base = match std::fs::read_to_string(path) {
            Ok(text) => text.parse::<toml::Table>().map(flatten).unwrap_or_else(|e| {
                eprintln!("invalid config in {}: {e}; using defaults", path.display());
                toml::Table::new()
            }),
            Err(_) => {
                let _ = Self::default().save(path);
                toml::Table::new()
            }
        };
        Self::from_layers(base, &layers::dropins(path, "toml"))
    }

    /// `base` with each drop-in merged over it, in order; unreadable ones are skipped.
    fn from_layers(mut merged: toml::Table, dropins: &[std::path::PathBuf]) -> Self {
        for f in dropins {
            match std::fs::read_to_string(f).map_err(|e| e.to_string()).and_then(|t| t.parse::<toml::Table>().map_err(|e| e.to_string())) {
                Ok(t) => layers::merge_tables(&mut merged, flatten(t)),
                Err(e) => eprintln!("invalid config drop-in {}: {e}", f.display()),
            }
        }
        toml::Value::Table(merged).try_into().unwrap_or_else(|e| {
            eprintln!("invalid configuration: {e}; using defaults");
            Self::default()
        })
    }

    /// Saves to `path` only what differs from `loaded` (the configuration as it
    /// was read, drop-ins included), so drop-in values are not copied into the
    /// main file. Comments in the file are not preserved.
    pub fn save_changes(&self, path: &Path, loaded: &Config) -> std::io::Result<()> {
        let as_table = |c: &Config| toml::Table::try_from(c).map_err(std::io::Error::other);
        let mut file = std::fs::read_to_string(path).ok().and_then(|t| t.parse::<toml::Table>().ok()).map(flatten).unwrap_or_default();
        layers::apply_changes(&mut file, &as_table(loaded)?, &as_table(self)?);
        let file = nest(file);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, toml::to_string_pretty(&file).map_err(std::io::Error::other)?)
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let table = toml::Table::try_from(self).map_err(std::io::Error::other)?;
        let text = toml::to_string_pretty(&nest(table)).map_err(std::io::Error::other)?;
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
    fn options_are_grouped_in_sections() {
        let dir = std::env::temp_dir().join(format!("rl-cfg-global-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("config.toml");
        // An older flat file still reads, and is written back in sections.
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(&path, "theme = \"light\"\n[scraper]\nrecent_days = 3\n").unwrap();
        let loaded = Config::load_or_create(&path);
        assert_eq!((loaded.theme.as_str(), loaded.scraper.recent_days), ("light", 3));
        let changed = Config { menu_help: false, ..loaded.clone() };
        changed.save_changes(&path, &loaded).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        let table = text.parse::<toml::Table>().unwrap();
        let appearance = table.get("appearance").and_then(toml::Value::as_table).expect("[appearance]");
        assert_eq!(appearance.get("theme").and_then(toml::Value::as_str), Some("light"));
        assert_eq!(appearance.get("menu_help").and_then(toml::Value::as_bool), Some(false));
        assert!(table.get("theme").is_none() && table.get("scraper").is_some(), "{text}");
        assert_eq!(Config::load_or_create(&path), changed);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn roundtrip() {
        let c = Config { retrobox_integration: true, ..Config::default() };
        let text = toml::to_string_pretty(&c).unwrap();
        assert_eq!(Config::parse(&text).unwrap(), c);
    }

    #[test]
    fn drop_ins_extend_the_config_and_are_not_saved_back() {
        let dir = std::env::temp_dir().join(format!("rl-cfg-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("config.toml");
        std::fs::create_dir_all(crate::layers::dropin_dir(&path)).unwrap();
        std::fs::write(&path, "theme = \"light\"\n").unwrap();
        std::fs::write(crate::layers::dropin_dir(&path).join("10-view.toml"), "gamelist_view = \"grid\"\n").unwrap();
        std::fs::write(crate::layers::dropin_dir(&path).join("20-bad.toml"), "this is not toml").unwrap();
        let loaded = Config::load_or_create(&path);
        assert_eq!((loaded.theme.as_str(), loaded.gamelist_view), ("light", ViewStyle::Grid));
        let mut changed = loaded.clone();
        changed.theme = "dark".into();
        changed.save_changes(&path, &loaded).unwrap();
        let saved = std::fs::read_to_string(&path).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(saved.contains("theme = \"dark\""));
        assert!(!saved.contains("gamelist_view"), "drop-in values stay in their file: {saved}");
    }
}
