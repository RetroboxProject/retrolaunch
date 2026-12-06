//! Custom lists and console groups: virtual systems whose games belong to real
//! systems. Lists follow EmulationStation's `custom-<name>.cfg` convention (one
//! ROM path per line); groups come from the `[groups]` table of the config.

use crate::scanner::{Game, System};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

/// Id prefix of a custom list, as in EmulationStation's collection files.
pub const CUSTOM_PREFIX: &str = "custom-";
/// Id prefix of a console group.
pub const GROUP_PREFIX: &str = "group-";
/// List that "Add to list" offers when the user has not created any.
pub const DEFAULT_LIST: &str = "My list";

/// The custom lists on disk: name → ROM paths, in the order they were added.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Lists {
    lists: BTreeMap<String, Vec<PathBuf>>,
}

/// Keeps a list name safe to use as a file name.
pub fn clean_name(name: &str) -> String {
    let cleaned: String = name.chars().map(|c| if c.is_alphanumeric() || matches!(c, ' ' | '-' | '_') { c } else { '_' }).collect();
    cleaned.trim().to_string()
}

fn file_name(name: &str) -> String {
    format!("{CUSTOM_PREFIX}{}.cfg", clean_name(name))
}

/// ROM paths of a list file (blank lines and `#` comments ignored).
pub fn parse_list(text: &str) -> Vec<PathBuf> {
    text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).map(PathBuf::from).collect()
}

impl Lists {
    /// Reads every `custom-<name>.cfg` in `dir`; a missing folder means no lists.
    pub fn load(dir: &Path) -> Self {
        let mut lists = BTreeMap::new();
        let Ok(rd) = std::fs::read_dir(dir) else { return Self::default() };
        for entry in rd.flatten() {
            let path = entry.path();
            let (Some(stem), Some("cfg")) = (path.file_stem().and_then(|s| s.to_str()), path.extension().and_then(|e| e.to_str())) else { continue };
            let Some(name) = stem.strip_prefix(CUSTOM_PREFIX) else { continue };
            if let Ok(text) = std::fs::read_to_string(&path) {
                lists.insert(name.to_string(), parse_list(&text));
            }
        }
        Self { lists }
    }

    /// Writes one list back (removing the file when it became empty is not done: an empty list stays).
    pub fn save(&self, dir: &Path, name: &str) -> std::io::Result<()> {
        std::fs::create_dir_all(dir)?;
        let text: String = self.lists.get(name).into_iter().flatten().map(|p| format!("{}\n", p.display())).collect();
        std::fs::write(dir.join(file_name(name)), text)
    }

    /// List names, sorted.
    pub fn names(&self) -> Vec<String> {
        self.lists.keys().cloned().collect()
    }

    /// Whether `name` holds `path`.
    pub fn contains(&self, name: &str, path: &Path) -> bool {
        self.lists.get(name).is_some_and(|l| l.iter().any(|p| p == path))
    }

    /// Adds a ROM to a list (creating it); `false` when it was already there.
    pub fn add(&mut self, name: &str, path: &Path) -> bool {
        let list = self.lists.entry(clean_name(name)).or_default();
        if list.iter().any(|p| p == path) {
            return false;
        }
        list.push(path.to_path_buf());
        true
    }

    /// Removes a ROM from a list; `false` when it was not there.
    pub fn remove(&mut self, name: &str, path: &Path) -> bool {
        let Some(list) = self.lists.get_mut(name) else { return false };
        let before = list.len();
        list.retain(|p| p != path);
        list.len() != before
    }
}

fn virtual_system(id: String, fullname: String, games: Vec<Game>) -> System {
    System { id, fullname, def: None, path: PathBuf::new(), games, collection: true }
}

/// Console groups: every system of `members` that exists, merged and sorted by name.
pub fn group_systems(real: &[System], groups: &BTreeMap<String, Vec<String>>) -> Vec<System> {
    groups
        .iter()
        .filter_map(|(name, members)| {
            let mut games: Vec<Game> = real.iter().filter(|s| !s.collection && members.contains(&s.id)).flat_map(|s| s.games.clone()).collect();
            games.sort_by_key(|g| g.name.to_lowercase());
            (!games.is_empty()).then(|| virtual_system(format!("{GROUP_PREFIX}{name}"), name.clone(), games))
        })
        .collect()
}

/// Custom lists as systems, in list order; ROMs that no longer exist are skipped.
pub fn list_systems(real: &[System], lists: &Lists) -> Vec<System> {
    let by_path: HashMap<&Path, &Game> = real.iter().filter(|s| !s.collection).flat_map(|s| &s.games).map(|g| (g.path.as_path(), g)).collect();
    lists
        .lists
        .iter()
        .filter_map(|(name, paths)| {
            let games: Vec<Game> = paths.iter().filter_map(|p| by_path.get(p.as_path()).map(|g| (*g).clone())).collect();
            (!games.is_empty()).then(|| virtual_system(format!("{CUSTOM_PREFIX}{name}"), name.clone(), games))
        })
        .collect()
}

/// The real system a game lives in (the one whose folder is the longest prefix of its path).
pub fn owner<'a>(systems: &'a [System], game: &Game) -> Option<&'a System> {
    systems
        .iter()
        .filter(|s| !s.collection && !s.path.as_os_str().is_empty() && game.path.starts_with(&s.path))
        .max_by_key(|s| s.path.as_os_str().len())
}

/// Name of the custom list a virtual system stands for.
pub fn list_name(system: &System) -> Option<&str> {
    system.id.strip_prefix(CUSTOM_PREFIX).filter(|_| system.collection)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game(path: &str) -> Game {
        let name = path.rsplit('/').next().unwrap_or(path).to_string();
        Game { name, path: PathBuf::from(path), image: None, thumbnail: None, marquee: None, favorite: false, meta: None }
    }

    fn real(id: &str, paths: &[&str]) -> System {
        System { id: id.into(), fullname: id.into(), def: None, path: PathBuf::from(format!("/roms/{id}")), games: paths.iter().map(|p| game(p)).collect(), collection: false }
    }

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("rl-coll-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn groups_merge_existing_members_only() {
        let systems = [real("snes", &["/roms/snes/b.sfc"]), real("nes", &["/roms/nes/a.nes"]), real("psx", &["/roms/psx/c.cue"])];
        let groups = BTreeMap::from([("Nintendo".to_string(), vec!["snes".to_string(), "nes".to_string(), "n64".to_string()]), ("Empty".to_string(), vec!["n64".to_string()])]);
        let out = group_systems(&systems, &groups);
        assert_eq!(out.len(), 1, "a group without games is not shown");
        assert_eq!(out[0].id, "group-Nintendo");
        assert!(out[0].collection);
        let names: Vec<_> = out[0].games.iter().map(|g| g.name.as_str()).collect();
        assert_eq!(names, ["a.nes", "b.sfc"]);
    }

    #[test]
    fn lists_round_trip_and_skip_missing_roms() {
        let dir = tmp("roundtrip");
        let mut lists = Lists::default();
        assert!(lists.add("Best", Path::new("/roms/nes/a.nes")));
        assert!(!lists.add("Best", Path::new("/roms/nes/a.nes")), "no duplicates");
        lists.add("Best", Path::new("/roms/gone.nes"));
        lists.save(&dir, "Best").unwrap();
        let loaded = Lists::load(&dir);
        assert_eq!(loaded, lists);
        assert!(dir.join("custom-Best.cfg").exists());
        let out = list_systems(&[real("nes", &["/roms/nes/a.nes"])], &loaded);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].games.len(), 1);
        assert_eq!(list_name(&out[0]), Some("Best"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn remove_and_unsafe_names() {
        let mut lists = Lists::default();
        lists.add("a/b", Path::new("/x"));
        assert_eq!(lists.names(), ["a_b"]);
        assert!(lists.contains("a_b", Path::new("/x")));
        assert!(lists.remove("a_b", Path::new("/x")));
        assert!(!lists.remove("a_b", Path::new("/x")));
    }

    #[test]
    fn owner_picks_the_real_system_folder() {
        let systems = [real("nes", &[]), real("snes", &[])];
        assert_eq!(owner(&systems, &game("/roms/snes/x.sfc")).map(|s| s.id.as_str()), Some("snes"));
        assert!(owner(&systems, &game("/elsewhere/x")).is_none());
    }

    #[test]
    fn list_files_ignore_comments() {
        assert_eq!(parse_list("# c\n/a\n\n /b \n"), [PathBuf::from("/a"), PathBuf::from("/b")]);
    }
}
