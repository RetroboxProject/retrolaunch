//! Per-system and per-console settings of the launcher, kept in `systems.ini`
//! and its `systems.ini.d/*.ini` drop-ins:
//!
//! ```ini
//! [snes]                      ; one system
//! view = grid                 ; basic | detailed | grid
//! emulator = libretro/snes9x  ; emulator[/core]
//! group = nintendo            ; merge into a group (ignored with Retrobox: its YAML decides)
//! ungroup = true              ; never merge this system into its group
//!
//! [snes:Super Mario World.sfc]  ; one game
//! emulator = libretro/bsnes
//!
//! [group.nintendo]            ; group display name
//! fullname = Nintendo
//!
//! [collections]               ; same values as EmulationStation's settings
//! auto = favorites, recent
//! custom = my list
//! hidden = psx, dreamcast      ; systems not shown
//! start_system = snes          ; open on this system
//! start_on_gamelist = true     ; also show_empty, single_groups, hidden_games, show_origin
//! ```
//!
//! Drop-ins are read after the main file and win key by key. Saving writes only
//! what changed to the main file.

use crate::config::ViewStyle;
use crate::ini::{IniFile, IniMap};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// Settings that belong to systems rather than to the launcher as a whole.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SystemSettings {
    /// List style per system id.
    pub views: BTreeMap<String, ViewStyle>,
    /// Emulator choices: key `system` or `system:rom.ext`, value `emulator/core`.
    pub emulators: BTreeMap<String, String>,
    /// Group of each system, when the launcher (not Retrobox) decides.
    pub groups: BTreeMap<String, String>,
    /// Systems that stay on their own even though they have a group.
    pub ungroup: BTreeSet<String>,
    /// Display names of groups.
    pub group_names: BTreeMap<String, String>,
    /// Enabled automatic collections (`None`: nothing configured here).
    pub auto_collections: Option<Vec<String>>,
    /// Enabled custom collections (`None`: nothing configured here).
    pub custom_collections: Option<Vec<String>>,
    /// Systems the user chose not to show (`[collections] hidden`).
    pub hidden: BTreeSet<String>,
    /// Yes/no options of the collections screen.
    pub flags: BTreeSet<Flag>,
    /// System to open the launcher on (`[collections] start_system`).
    pub start_system: Option<String>,
}

/// Yes/no options of EmulationStation's collections screen (all off by default).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Flag {
    /// Open straight into the game list of the start system.
    StartOnGamelist,
    /// List systems that have no games.
    ShowEmpty,
    /// Show a group even when only one of its systems exists.
    SingleGroups,
    /// Hidden systems still feed the collections.
    HiddenGames,
    /// Prefix the games of collections with their system.
    ShowOrigin,
}

impl Flag {
    pub const ALL: [Flag; 5] = [Flag::StartOnGamelist, Flag::ShowEmpty, Flag::SingleGroups, Flag::HiddenGames, Flag::ShowOrigin];

    /// Key in `[collections]`.
    pub fn key(self) -> &'static str {
        match self {
            Flag::StartOnGamelist => "start_on_gamelist",
            Flag::ShowEmpty => "show_empty",
            Flag::SingleGroups => "single_groups",
            Flag::HiddenGames => "hidden_games",
            Flag::ShowOrigin => "show_origin",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Flag::StartOnGamelist => "Start on gamelist",
            Flag::ShowEmpty => "Show empty systems",
            Flag::SingleGroups => "Show groups with only one system",
            Flag::HiddenGames => "Show games of hidden systems",
            Flag::ShowOrigin => "Show system name in collections",
        }
    }
}

const GROUP_PREFIX: &str = "group.";

impl SystemSettings {
    /// Reads the file and its drop-ins.
    pub fn load(path: &Path) -> Self {
        Self::from_map(&IniMap::load_layered(path))
    }

    pub fn from_map(map: &IniMap) -> Self {
        let mut s = Self::default();
        for section in map.sections() {
            if section == "collections" {
                s.auto_collections = map.list(section, "auto");
                s.custom_collections = map.list(section, "custom");
                s.hidden = map.list(section, "hidden").unwrap_or_default().into_iter().collect();
                s.start_system = map.get(section, "start_system").filter(|v| !v.is_empty()).map(str::to_string);
                s.flags = Flag::ALL.into_iter().filter(|f| map.flag(section, f.key()) == Some(true)).collect();
            } else if let Some(group) = section.strip_prefix(GROUP_PREFIX) {
                if let Some(name) = map.get(section, "fullname") {
                    s.group_names.insert(group.to_string(), name.to_string());
                }
            } else {
                if let Some(v) = map.get(section, "view").and_then(parse_view) {
                    s.views.insert(section.to_string(), v);
                }
                if let Some(v) = map.get(section, "emulator").filter(|v| !v.is_empty()) {
                    s.emulators.insert(section.to_string(), v.to_string());
                }
                if let Some(g) = map.get(section, "group").filter(|g| !g.is_empty()) {
                    s.groups.insert(section.to_string(), g.to_string());
                }
                if map.flag(section, "ungroup") == Some(true) {
                    s.ungroup.insert(section.to_string());
                }
            }
        }
        s
    }

    /// List style of a system, if it has its own.
    pub fn flag(&self, f: Flag) -> bool {
        self.flags.contains(&f)
    }

    pub fn toggle_flag(&mut self, f: Flag) {
        if !self.flags.remove(&f) {
            self.flags.insert(f);
        }
    }

    pub fn view(&self, system: &str) -> Option<ViewStyle> {
        self.views.get(system).copied()
    }

    /// Group a system belongs to (`retrobox_group` is what Retrobox's YAML says; with it,
    /// the launcher's own `group` key is not used). `None` when ungrouped.
    pub fn group_of(&self, system: &str, retrobox_group: Option<&str>, retrobox: bool) -> Option<String> {
        if self.ungroup.contains(system) {
            return None;
        }
        let g = if retrobox { retrobox_group.map(str::to_string) } else { self.groups.get(system).cloned() };
        g.filter(|g| !g.is_empty())
    }

    /// Display name of a group.
    pub fn group_name(&self, group: &str) -> String {
        self.group_names.get(group).cloned().unwrap_or_else(|| group.to_string())
    }

    /// Writes what differs from `loaded` into the main file, leaving the rest of it as it was.
    pub fn save_changes(&self, path: &Path, loaded: &Self) -> std::io::Result<()> {
        let mut file = IniFile::load(path);
        let before = file.clone();
        sync(&mut file, &self.views, &loaded.views, "view", |v| v.id().to_string());
        sync(&mut file, &self.emulators, &loaded.emulators, "emulator", Clone::clone);
        sync(&mut file, &self.groups, &loaded.groups, "group", Clone::clone);
        let flags = |s: &BTreeSet<String>| s.iter().map(|k| (k.clone(), "true".to_string())).collect::<BTreeMap<_, _>>();
        sync(&mut file, &flags(&self.ungroup), &flags(&loaded.ungroup), "ungroup", Clone::clone);
        for (key, new, old) in [("auto", &self.auto_collections, &loaded.auto_collections), ("custom", &self.custom_collections, &loaded.custom_collections)] {
            if new != old {
                file.apply("collections", key, new.as_ref().map(|l| l.join(", ")).as_deref());
            }
        }
        if self.hidden != loaded.hidden {
            let list = self.hidden.iter().cloned().collect::<Vec<_>>().join(", ");
            file.apply("collections", "hidden", (!list.is_empty()).then_some(list.as_str()));
        }
        for flag in Flag::ALL {
            if self.flags.contains(&flag) != loaded.flags.contains(&flag) {
                file.apply("collections", flag.key(), self.flags.contains(&flag).then_some("true"));
            }
        }
        if self.start_system != loaded.start_system {
            file.apply("collections", "start_system", self.start_system.as_deref());
        }
        if file == before {
            return Ok(());
        }
        file.save(path)
    }
}

/// One-time move of the settings that used to live in `config.toml`
/// (`[system_views]`, `[emulator_overrides]`) into `systems.ini`. Values already
/// in `systems.ini` win; the old tables are removed from the TOML file.
pub fn migrate_legacy(config_path: &Path, systems_path: &Path) -> std::io::Result<bool> {
    let Ok(text) = std::fs::read_to_string(config_path) else { return Ok(false) };
    let Ok(mut table) = text.parse::<toml::Table>() else { return Ok(false) };
    let views = table.remove("system_views");
    let emulators = table.remove("emulator_overrides");
    if views.is_none() && emulators.is_none() {
        return Ok(false);
    }
    let mut ini = IniFile::load(systems_path);
    for (value, key) in [(views, "view"), (emulators, "emulator")] {
        for (section, v) in value.as_ref().and_then(toml::Value::as_table).into_iter().flatten() {
            if let (Some(v), None) = (v.as_str(), ini.get(section, key)) {
                ini.set(section, key, v);
            }
        }
    }
    ini.save(systems_path)?;
    std::fs::write(config_path, toml::to_string_pretty(&table).map_err(std::io::Error::other)?)?;
    Ok(true)
}

fn parse_view(v: &str) -> Option<ViewStyle> {
    ViewStyle::ALL.iter().copied().find(|s| s.id() == v.to_ascii_lowercase())
}

/// Applies the differences between two maps of `section → value` as `key` lines.
fn sync<V: PartialEq>(file: &mut IniFile, new: &BTreeMap<String, V>, old: &BTreeMap<String, V>, key: &str, text: impl Fn(&V) -> String) {
    for (section, v) in new {
        if old.get(section) != Some(v) {
            file.set(section, key, &text(v));
        }
    }
    for section in old.keys().filter(|s| !new.contains_key(*s)) {
        file.remove(section, key);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "[snes]\nview = grid\nemulator = libretro/snes9x\ngroup = nintendo\n\n[nes]\ngroup = nintendo\nungroup = yes\n\n[snes:Mario.sfc]\nemulator = libretro/bsnes\n\n[group.nintendo]\nfullname = Nintendo\n\n[collections]\nauto = favorites, recent\n";

    fn parsed() -> SystemSettings {
        let mut m = IniMap::default();
        m.merge_text(SAMPLE);
        SystemSettings::from_map(&m)
    }

    #[test]
    fn collection_options_round_trip() {
        let mut m = IniMap::default();
        m.merge_text("[collections]\nshow_empty = yes\nstart_system = snes\n");
        let loaded = SystemSettings::from_map(&m);
        assert!(loaded.flag(Flag::ShowEmpty) && !loaded.flag(Flag::ShowOrigin));
        assert_eq!(loaded.start_system.as_deref(), Some("snes"));
        let mut edited = loaded.clone();
        edited.toggle_flag(Flag::ShowEmpty);
        edited.toggle_flag(Flag::ShowOrigin);
        edited.start_system = None;
        let dir = std::env::temp_dir().join(format!("rl-sysflags-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("systems.ini");
        std::fs::write(&path, "[collections]\nshow_empty = yes\nstart_system = snes\n").unwrap();
        edited.save_changes(&path, &loaded).unwrap();
        let again = SystemSettings::load(&path);
        assert!(!again.flag(Flag::ShowEmpty) && again.flag(Flag::ShowOrigin) && again.start_system.is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn reads_every_section_kind() {
        let s = parsed();
        assert_eq!(s.view("snes"), Some(ViewStyle::Grid));
        assert_eq!(s.emulators.get("snes:Mario.sfc").map(String::as_str), Some("libretro/bsnes"));
        assert_eq!(s.group_name("nintendo"), "Nintendo");
        assert_eq!(s.auto_collections, Some(vec!["favorites".into(), "recent".into()]));
        assert_eq!(s.custom_collections, None);
    }

    #[test]
    fn groups_come_from_the_ini_or_from_retrobox_never_both() {
        let s = parsed();
        assert_eq!(s.group_of("snes", Some("snes-yaml"), false).as_deref(), Some("nintendo"));
        assert_eq!(s.group_of("snes", Some("snes-yaml"), true).as_deref(), Some("snes-yaml"));
        assert_eq!(s.group_of("snes", None, true), None, "with Retrobox the ini group is ignored");
        assert_eq!(s.group_of("nes", Some("x"), true), None, "ungroup wins");
    }

    #[test]
    fn saves_only_changes_and_keeps_the_rest() {
        let dir = std::env::temp_dir().join(format!("rl-sys-{}", std::process::id()));
        let path = dir.join("systems.ini");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(&path, "; mine\n[snes]\nview = grid\n").unwrap();
        let loaded = SystemSettings::load(&path);
        let mut s = loaded.clone();
        s.views.insert("snes".into(), ViewStyle::Basic);
        s.views.insert("nes".into(), ViewStyle::Detailed);
        s.emulators.insert("nes".into(), "libretro/fceumm".into());
        s.custom_collections = Some(vec!["Best".into(), "Kids".into()]);
        s.save_changes(&path, &loaded).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.starts_with("; mine\n[snes]\nview = basic\n"), "{text}");
        let back = SystemSettings::load(&path);
        assert_eq!(back, s);
        s.views.remove("nes");
        s.save_changes(&path, &back).unwrap();
        assert_eq!(SystemSettings::load(&path).view("nes"), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn legacy_toml_tables_move_to_the_ini() {
        let dir = std::env::temp_dir().join(format!("rl-sys3-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (toml, ini) = (dir.join("config.toml"), dir.join("systems.ini"));
        std::fs::write(&toml, "theme = \"dark\"\n[system_views]\nmegadrive = \"grid\"\nsnes = \"basic\"\n[emulator_overrides]\n\"nes:a.nes\" = \"libretro/fceumm\"\n").unwrap();
        std::fs::write(&ini, "[snes]\nview = detailed\n").unwrap();
        assert!(migrate_legacy(&toml, &ini).unwrap());
        let s = SystemSettings::load(&ini);
        assert_eq!(s.view("megadrive"), Some(ViewStyle::Grid));
        assert_eq!(s.view("snes"), Some(ViewStyle::Detailed), "the ini wins");
        assert_eq!(s.emulators.get("nes:a.nes").map(String::as_str), Some("libretro/fceumm"));
        let left = std::fs::read_to_string(&toml).unwrap();
        assert!(left.contains("theme") && !left.contains("system_views") && !left.contains("emulator_overrides"));
        assert!(!migrate_legacy(&toml, &ini).unwrap(), "nothing left to move");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn unchanged_settings_do_not_touch_the_file() {
        let dir = std::env::temp_dir().join(format!("rl-sys2-{}", std::process::id()));
        let path = dir.join("systems.ini");
        let s = SystemSettings::default();
        s.save_changes(&path, &s).unwrap();
        assert!(!path.exists());
    }
}
