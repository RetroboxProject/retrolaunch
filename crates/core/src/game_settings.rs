//! Per-scope feature values (`shaderset`, `bezel`, `integerscale`…) stored in
//! `game_settings.ini` and its `game_settings.ini.d/*.ini` drop-ins:
//!
//! ```ini
//! [global]
//! shaderset = crt
//!
//! [snes]
//! bezel = none
//!
//! [snes:Super Mario World.sfc]
//! smooth = 1
//! ```
//!
//! Reads see the merged result; writes go to the main file only.

use crate::ini::{IniFile, IniMap};
use std::path::{Path, PathBuf};

/// Where a value applies.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Scope {
    Global,
    System(String),
    /// One game, by the system and the ROM's file name.
    Game { system: String, file: String },
}

impl Scope {
    /// Section of this scope in the file.
    pub fn section(&self) -> String {
        match self {
            Scope::Global => "global".to_string(),
            Scope::System(s) => s.clone(),
            Scope::Game { system, file } => format!("{system}:{file}"),
        }
    }
}

/// File holding the values: `[paths] settings_file`, else `game_settings.ini` in the config directory.
pub fn path(paths: &crate::Paths, own_config: &Path) -> PathBuf {
    paths.settings_file.clone().unwrap_or_else(|| own_config.join("game_settings.ini"))
}

/// Merged values (file plus drop-ins).
pub fn load(path: &Path) -> IniMap {
    IniMap::load_layered(path)
}

/// Stores `value` for `key` in `scope` (`None` removes it, going back to the default).
pub fn store(path: &Path, scope: &Scope, key: &str, value: Option<&str>) -> std::io::Result<()> {
    let mut file = IniFile::load(path);
    file.apply(&scope.section(), key, value);
    file.save(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sections_name_the_scope() {
        assert_eq!(Scope::Global.section(), "global");
        assert_eq!(Scope::System("snes".into()).section(), "snes");
        assert_eq!(Scope::Game { system: "snes".into(), file: "Mario [USA].sfc".into() }.section(), "snes:Mario [USA].sfc");
    }

    #[test]
    fn store_and_read_back_with_dropin_override() {
        let dir = std::env::temp_dir().join(format!("rl-gs-{}", std::process::id()));
        let p = dir.join("game_settings.ini");
        let game = Scope::Game { system: "nes".into(), file: "a.nes".into() };
        store(&p, &Scope::Global, "shaderset", Some("crt")).unwrap();
        store(&p, &game, "bezel", Some("none")).unwrap();
        std::fs::create_dir_all(dir.join("game_settings.ini.d")).unwrap();
        std::fs::write(dir.join("game_settings.ini.d/50.ini"), "[global]\nshaderset = lcd\n").unwrap();
        let m = load(&p);
        assert_eq!(m.get("global", "shaderset"), Some("lcd"), "drop-ins win");
        assert_eq!(m.get("nes:a.nes", "bezel"), Some("none"));
        store(&p, &game, "bezel", None).unwrap();
        assert_eq!(load(&p).get("nes:a.nes", "bezel"), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn default_path_is_in_the_config_dir() {
        let none = crate::Paths::default();
        assert_eq!(path(&none, Path::new("/cfg")), PathBuf::from("/cfg/game_settings.ini"));
        let own = crate::Paths { settings_file: Some("/x.ini".into()), ..crate::Paths::default() };
        assert_eq!(path(&own, Path::new("/cfg")), PathBuf::from("/x.ini"));
    }
}
