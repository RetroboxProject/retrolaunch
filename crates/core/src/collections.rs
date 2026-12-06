//! Game collections and system groups, modelled on EmulationStation's:
//!
//! * **Automatic collections** (`all`, `recent`, `favorites`, `2players`,
//!   `4players`, `neverplayed`, `arcade`), enabled with `[collections] auto` in `systems.ini`
//!   (the same names EmulationStation keeps in `CollectionSystemsAuto`).
//! * **Custom collections**: `custom-<name>.cfg` files, one ROM path per line,
//!   the format EmulationStation reads and writes (`%ROMPATH%/…` and `~/…` are
//!   understood too). Enabled with `[collections] custom`
//!   (`CollectionSystemsCustom`); a collection created here is enabled at once.
//! * **Groups**: systems that share a `group` are shown as one system; a
//!   system can opt out with `ungroup`. With Retrobox the group comes from the
//!   system's YAML, otherwise from `systems.ini`.
//!
//! All of them are virtual systems (`System::collection`) whose games keep the
//! real system in [`Game::origin`] so they launch correctly.

use crate::scanner::{Game, Origin, System};
use crate::sysconfig::{Flag, SystemSettings};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Id prefix of a custom collection, as in EmulationStation's collection files.
pub const CUSTOM_PREFIX: &str = "custom-";
/// Id prefix of an automatic collection.
pub const AUTO_PREFIX: &str = "auto-";
/// Id prefix of a system group.
pub const GROUP_PREFIX: &str = "group-";
/// Collection that "Add to collection" offers when the user has not created any.
pub const DEFAULT_LIST: &str = "My list";
/// Size of the "last played" collection, as in EmulationStation.
pub const LAST_PLAYED_MAX: usize = 25;

/// An automatic collection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Auto {
    All,
    Favorites,
    LastPlayed,
    NeverPlayed,
    TwoPlayers,
    FourPlayers,
    /// Games of arcade systems.
    Arcade,
    /// Vertical arcade games (by genre).
    Vertical,
    Lightgun,
    Wheel,
    Trackball,
    Spinner,
    /// Games with a RetroAchievements id.
    Cheevos,
}

impl Auto {
    pub const ALL: [Auto; 13] = [
        Auto::All,
        Auto::LastPlayed,
        Auto::Favorites,
        Auto::TwoPlayers,
        Auto::FourPlayers,
        Auto::NeverPlayed,
        Auto::Arcade,
        Auto::Vertical,
        Auto::Lightgun,
        Auto::Wheel,
        Auto::Trackball,
        Auto::Spinner,
        Auto::Cheevos,
    ];
    /// Enabled when `[collections] auto` is not set.
    pub const DEFAULT: [Auto; 2] = [Auto::Favorites, Auto::LastPlayed];

    /// Name in the settings (EmulationStation's).
    pub fn id(self) -> &'static str {
        match self {
            Auto::All => "all",
            Auto::Favorites => "favorites",
            Auto::LastPlayed => "recent",
            Auto::NeverPlayed => "neverplayed",
            Auto::TwoPlayers => "2players",
            Auto::FourPlayers => "4players",
            Auto::Arcade => "arcade",
            Auto::Vertical => "vertical",
            Auto::Lightgun => "lightgun",
            Auto::Wheel => "wheel",
            Auto::Trackball => "trackball",
            Auto::Spinner => "spinner",
            Auto::Cheevos => "retroachievements",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Auto::All => "All games",
            Auto::Favorites => "Favorites",
            Auto::LastPlayed => "Last played",
            Auto::NeverPlayed => "Never played",
            Auto::TwoPlayers => "2 players",
            Auto::FourPlayers => "4 players",
            Auto::Arcade => "Arcade",
            Auto::Vertical => "Vertical arcade",
            Auto::Lightgun => "Lightgun games",
            Auto::Wheel => "Wheel games",
            Auto::Trackball => "Trackball games",
            Auto::Spinner => "Spinner games",
            Auto::Cheevos => "RetroAchievements",
        }
    }

    pub fn from_id(id: &str) -> Option<Auto> {
        // `lastplayed` is this launcher's older spelling of EmulationStation's `recent`.
        let id = if id == "lastplayed" { "recent" } else { id };
        Auto::ALL.into_iter().find(|a| a.id() == id)
    }

    fn accepts(self, g: &Game) -> bool {
        let meta = g.meta.as_ref();
        let played = meta.is_some_and(|m| m.lastplayed.is_some() || m.playcount.unwrap_or(0) > 0);
        match self {
            Auto::All => true,
            Auto::Favorites => g.favorite,
            Auto::LastPlayed => played,
            Auto::NeverPlayed => !played,
            Auto::TwoPlayers => meta.and_then(|m| m.players.as_deref()).is_some_and(|p| supports_players(p, 2)),
            Auto::FourPlayers => meta.and_then(|m| m.players.as_deref()).is_some_and(|p| supports_players(p, 4)),
            Auto::Vertical => genre_has(g, "vertical"),
            Auto::Lightgun => genre_has(g, "lightgun") || genre_has(g, "light gun"),
            Auto::Wheel => genre_has(g, "wheel"),
            Auto::Trackball => genre_has(g, "trackball"),
            Auto::Spinner => genre_has(g, "spinner"),
            Auto::Cheevos => meta.and_then(|m| m.extra.get("cheevosId")).and_then(|v| v.trim().parse::<u64>().ok()).is_some_and(|id| id > 0),
            Auto::Arcade => g.origin.as_ref().and_then(|o| o.def.as_ref()).is_some_and(|d| d.hw == crate::systems::HardwareType::Arcade),
        }
    }
}

/// Whether a gamelist `players` value (`2`, `1-4`) includes `n` players.
fn supports_players(value: &str, n: u32) -> bool {
    let mut parts = value.split('-').map(|p| p.trim().parse::<u32>());
    match (parts.next(), parts.next()) {
        (Some(Ok(a)), None) => a == n,
        (Some(Ok(a)), Some(Ok(b))) => (a..=b).contains(&n),
        _ => false,
    }
}

/// The custom collections on disk: name → ROM paths, in the order they were added.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Lists {
    lists: BTreeMap<String, Vec<PathBuf>>,
}

/// Keeps a collection name safe to use as a file name.
pub fn clean_name(name: &str) -> String {
    let cleaned: String = name.chars().map(|c| if c.is_alphanumeric() || matches!(c, ' ' | '-' | '_') { c } else { '_' }).collect();
    cleaned.trim().to_string()
}

fn file_name(name: &str) -> String {
    format!("{CUSTOM_PREFIX}{}.cfg", clean_name(name))
}

/// ROM paths of a collection file: blank lines and `#` comments are ignored,
/// `%ROMPATH%/` stands for the ROMs folder and `~/` for the home folder.
pub fn parse_list(text: &str, roms_dir: &Path, home: Option<&Path>) -> Vec<PathBuf> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|l| match (l.strip_prefix("%ROMPATH%/"), l.strip_prefix("~/"), home) {
            (Some(rest), _, _) => roms_dir.join(rest),
            (_, Some(rest), Some(h)) => h.join(rest),
            _ => PathBuf::from(l),
        })
        .collect()
}

impl Lists {
    /// Reads every `custom-<name>.cfg` in `dir`; a missing folder means no collections.
    pub fn load(dir: &Path, roms_dir: &Path) -> Self {
        let home = std::env::var_os("HOME").map(PathBuf::from);
        let mut lists = BTreeMap::new();
        let Ok(rd) = std::fs::read_dir(dir) else { return Self::default() };
        for entry in rd.flatten() {
            let path = entry.path();
            let (Some(stem), Some("cfg")) = (path.file_stem().and_then(|s| s.to_str()), path.extension().and_then(|e| e.to_str())) else { continue };
            let Some(name) = stem.strip_prefix(CUSTOM_PREFIX) else { continue };
            if let Ok(text) = std::fs::read_to_string(&path) {
                lists.insert(name.to_string(), parse_list(&text, roms_dir, home.as_deref()));
            }
        }
        Self { lists }
    }

    /// Writes one collection back, one absolute path per line.
    pub fn save(&self, dir: &Path, name: &str) -> std::io::Result<()> {
        std::fs::create_dir_all(dir)?;
        let text: String = self.lists.get(name).into_iter().flatten().map(|p| format!("{}\n", p.display())).collect();
        std::fs::write(dir.join(file_name(name)), text)
    }

    /// Creates an empty collection; `false` when the name is empty or taken.
    pub fn create(&mut self, name: &str) -> Option<String> {
        let name = clean_name(name);
        if name.trim().is_empty() || self.lists.contains_key(&name) {
            return None;
        }
        self.lists.insert(name.clone(), Vec::new());
        Some(name)
    }

    /// Deletes a collection and its file.
    pub fn delete(&mut self, dir: &Path, name: &str) -> std::io::Result<()> {
        self.lists.remove(name);
        match std::fs::remove_file(dir.join(file_name(name))) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }

    /// Collection names, sorted.
    pub fn names(&self) -> Vec<String> {
        self.lists.keys().cloned().collect()
    }

    pub fn contains(&self, name: &str, path: &Path) -> bool {
        self.lists.get(name).is_some_and(|l| l.iter().any(|p| p == path))
    }

    /// Adds a ROM to a collection (creating it); `false` when it was already there.
    pub fn add(&mut self, name: &str, path: &Path) -> bool {
        let list = self.lists.entry(clean_name(name)).or_default();
        if list.iter().any(|p| p == path) {
            return false;
        }
        list.push(path.to_path_buf());
        true
    }

    /// Removes a ROM from a collection; `false` when it was not there.
    pub fn remove(&mut self, name: &str, path: &Path) -> bool {
        let Some(list) = self.lists.get_mut(name) else { return false };
        let before = list.len();
        list.retain(|p| p != path);
        list.len() != before
    }
}

/// Whether the custom collection `name` is shown (all of them until the setting exists).
pub fn custom_enabled(settings: &SystemSettings, name: &str) -> bool {
    settings.custom_collections.as_ref().is_none_or(|l| l.iter().any(|n| n == name))
}

/// Whether an automatic collection is shown.
pub fn auto_enabled(settings: &SystemSettings, auto: Auto) -> bool {
    match &settings.auto_collections {
        Some(ids) => ids.iter().filter_map(|i| Auto::from_id(i)).any(|a| a == auto),
        None => Auto::DEFAULT.contains(&auto),
    }
}

fn flip(list: &mut Vec<String>, id: &str) {
    match list.iter().position(|i| i == id) {
        Some(p) => {
            list.remove(p);
        }
        None => list.push(id.to_string()),
    }
}

/// Shows or hides an automatic collection.
pub fn toggle_auto(settings: &mut SystemSettings, auto: Auto) {
    let mut ids: Vec<String> = Auto::ALL.into_iter().filter(|a| auto_enabled(settings, *a)).map(|a| a.id().to_string()).collect();
    flip(&mut ids, auto.id());
    settings.auto_collections = Some(ids);
}

/// Shows or hides a custom collection (`known`: every collection that exists).
pub fn toggle_custom(settings: &mut SystemSettings, known: &[String], name: &str) {
    let mut names: Vec<String> = known.iter().filter(|n| custom_enabled(settings, n)).cloned().collect();
    flip(&mut names, name);
    settings.custom_collections = Some(names);
}

/// Makes sure a collection is shown (a new one is, as in EmulationStation).
pub fn enable_custom(settings: &mut SystemSettings, name: &str) {
    if let Some(list) = settings.custom_collections.as_mut() {
        if !list.iter().any(|n| n == name) {
            list.push(name.to_string());
        }
    }
}

/// What decides which virtual systems exist.
pub struct Options<'a> {
    pub settings: &'a SystemSettings,
    /// Retrobox integration on: groups come from its YAML.
    pub retrobox: bool,
    pub lists: &'a Lists,
    /// Systems hidden by Retrobox's `ignore_systems`.
    pub ignored: &'a [String],
    /// Games of hidden systems that still feed the collections.
    pub extra: &'a [Game],
}

impl Options<'_> {
    /// Enabled automatic collections.
    pub fn auto(&self) -> Vec<Auto> {
        match &self.settings.auto_collections {
            Some(ids) => ids.iter().filter_map(|i| Auto::from_id(i)).collect(),
            None => Auto::DEFAULT.to_vec(),
        }
    }

    /// Whether the custom collection `name` is shown.
    pub fn custom_enabled(&self, name: &str) -> bool {
        custom_enabled(self.settings, name)
    }
}

fn virtual_system(id: String, fullname: String, games: Vec<Game>) -> System {
    System { id, fullname, def: None, path: PathBuf::new(), games, collection: true }
}

/// A copy of `game` that remembers the system it is listed under.
fn with_origin(game: &Game, system: &System) -> Game {
    let mut g = game.clone();
    if g.origin.is_none() {
        g.origin = Some(Arc::new(Origin { id: system.id.clone(), def: system.def.clone() }));
    }
    g
}

/// Whether a system is a collection (automatic or custom) rather than a group or a real system.
pub fn is_derived(system: &System) -> bool {
    system.collection && (system.id.starts_with(CUSTOM_PREFIX) || system.id.starts_with(AUTO_PREFIX))
}

/// Games of the hidden systems when they still feed the collections ("show games of hidden systems").
pub fn hidden_games(real: &[System], settings: &SystemSettings) -> Vec<Game> {
    if !settings.flag(Flag::HiddenGames) {
        return Vec::new();
    }
    real.iter().filter(|s| settings.hidden.contains(&s.id)).flat_map(|s| s.games.iter().map(move |g| with_origin(g, s))).collect()
}

/// Everything shown from a scan: real systems merged into their groups, then the enabled collections.
pub fn compose(mut real: Vec<System>, o: &Options) -> Vec<System> {
    real.retain(|s| (!s.games.is_empty() || o.settings.flag(Flag::ShowEmpty)) && !o.ignored.contains(&s.id) && !o.settings.hidden.contains(&s.id));
    let mut groups: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (i, s) in real.iter().enumerate() {
        if let Some(g) = o.settings.group_of(&s.id, s.def.as_ref().and_then(|d| d.group.as_deref()), o.retrobox) {
            groups.entry(g).or_default().push(i);
        }
    }
    let mut merged = Vec::new();
    let mut taken = HashSet::new();
    for (group, members) in groups.into_iter().filter(|(_, m)| m.len() > 1 || o.settings.flag(Flag::SingleGroups)) {
        let mut games: Vec<Game> = members.iter().flat_map(|&i| { let sys = &real[i]; sys.games.iter().map(move |g| with_origin(g, sys)) }).collect();
        games.sort_by_key(|g| g.name.to_lowercase());
        let fullname = match o.settings.group_names.get(&group) {
            Some(n) => n.clone(),
            None => members.iter().map(|&i| &real[i]).find(|s| s.id == group).map_or(group.clone(), |s| s.fullname.clone()),
        };
        taken.extend(members);
        merged.push(virtual_system(format!("{GROUP_PREFIX}{group}"), fullname, games));
    }
    let mut out: Vec<System> = real.into_iter().enumerate().filter(|(i, _)| !taken.contains(i)).map(|(_, s)| s).collect();
    out.extend(merged);
    derive(&mut out, o);
    crate::scanner::sort_systems(&mut out, crate::scanner::SortKey::Name);
    out
}

/// Rebuilds the automatic and custom collections inside `systems` (and drops the old ones).
pub fn derive(systems: &mut Vec<System>, o: &Options) {
    systems.retain(|s| !is_derived(s));
    let mut seen = HashSet::new();
    let mut games: Vec<Game> = systems.iter().flat_map(|s| s.games.iter().map(move |g| with_origin(g, s))).filter(|g| seen.insert(g.path.clone())).collect();
    games.extend(o.extra.iter().filter(|g| seen.insert(g.path.clone())).cloned());
    for auto in o.auto() {
        let mut picked: Vec<Game> = games.iter().filter(|g| auto.accepts(g)).cloned().collect();
        if auto == Auto::LastPlayed {
            picked.sort_by(|a, b| stamp(b).cmp(stamp(a)));
            picked.truncate(LAST_PLAYED_MAX);
        }
        if !picked.is_empty() {
            systems.push(virtual_system(format!("{AUTO_PREFIX}{}", auto.id()), auto.label().to_string(), picked));
        }
    }
    let by_path: HashMap<&Path, &Game> = games.iter().map(|g| (g.path.as_path(), g)).collect();
    for (name, paths) in &o.lists.lists {
        if !o.custom_enabled(name) {
            continue;
        }
        let picked: Vec<Game> = paths.iter().filter_map(|p| by_path.get(p.as_path()).map(|g| (*g).clone())).collect();
        // A custom collection is shown even when empty, so a new one can be filled.
        systems.push(virtual_system(format!("{CUSTOM_PREFIX}{name}"), name.clone(), picked));
    }
    crate::scanner::sort_systems(systems, crate::scanner::SortKey::Name);
}

/// Whether the gamelist genre of the game mentions `word`.
fn genre_has(g: &Game, word: &str) -> bool {
    g.meta.as_ref().and_then(|m| m.genre.as_deref()).is_some_and(|x| x.to_lowercase().contains(word))
}

fn stamp(g: &Game) -> &str {
    g.meta.as_ref().and_then(|m| m.lastplayed.as_deref()).unwrap_or("")
}

/// Name of the custom collection a virtual system stands for.
pub fn list_name(system: &System) -> Option<&str> {
    system.id.strip_prefix(CUSTOM_PREFIX).filter(|_| system.collection)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gamelist::GameEntry;

    fn game(path: &str) -> Game {
        let name = path.rsplit('/').next().unwrap_or(path).to_string();
        Game { name, path: PathBuf::from(path), image: None, thumbnail: None, marquee: None, favorite: false, meta: None, origin: None }
    }

    fn real(id: &str, paths: &[&str]) -> System {
        System { id: id.into(), fullname: id.into(), def: None, path: PathBuf::from(format!("/roms/{id}")), games: paths.iter().map(|p| game(p)).collect(), collection: false }
    }

    fn opts<'a>(settings: &'a SystemSettings, lists: &'a Lists, ignored: &'a [String]) -> Options<'a> {
        Options { settings, retrobox: false, lists, ignored, extra: &[] }
    }

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("rl-coll-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    fn ids(v: &[System]) -> Vec<&str> {
        v.iter().map(|s| s.id.as_str()).collect()
    }

    #[test]
    fn groups_merge_their_members_and_hide_them() {
        let mut s = SystemSettings::default();
        s.groups.insert("snes".into(), "nintendo".into());
        s.groups.insert("nes".into(), "nintendo".into());
        s.groups.insert("psx".into(), "sony".into());
        s.group_names.insert("nintendo".into(), "Nintendo".into());
        let out = compose(vec![real("snes", &["/roms/snes/b.sfc"]), real("nes", &["/roms/nes/a.nes"]), real("psx", &["/roms/psx/c.cue"])], &opts(&s, &Lists::default(), &[]));
        assert_eq!(ids(&out), ["group-nintendo", "psx"], "a group of one system is not a group");
        let group = &out[0];
        assert_eq!(group.fullname, "Nintendo");
        let names: Vec<_> = group.games.iter().map(|g| g.name.as_str()).collect();
        assert_eq!(names, ["a.nes", "b.sfc"]);
        assert_eq!(group.owner(&group.games[0]).id, "nes", "games launch with their own system");
    }

    #[test]
    fn retrobox_groups_come_from_the_yaml_and_ungroup_opts_out() {
        use crate::systems::{HardwareType, SystemInfo};
        let info = |name: &str, group: &str| {
            Arc::new(SystemInfo { name: name.into(), fullname: name.into(), manufacturer: String::new(), release_year: 0, hw: HardwareType::Console, extensions: vec![], emulators: vec![], group: Some(group.into()), path: None, platform: vec![] })
        };
        let mk = |id: &str, p: &str| System { def: Some(info(id, "snes")), ..real(id, &[p]) };
        let systems = || vec![mk("snes", "/roms/snes/a.sfc"), mk("sgb", "/roms/sgb/b.gb"), mk("satellaview", "/roms/satellaview/c.bs")];
        let mut s = SystemSettings::default();
        s.groups.insert("snes".into(), "ignored-in-retrobox".into());
        let lists = Lists::default();
        let o = Options { settings: &s, retrobox: true, lists: &lists, ignored: &[], extra: &[] };
        let out = compose(systems(), &o);
        assert_eq!(ids(&out), ["group-snes"]);
        assert_eq!(out[0].fullname, "snes", "the member named like the group lends its name");
        s.ungroup.insert("sgb".into());
        let o = Options { settings: &s, retrobox: true, lists: &lists, ignored: &[], extra: &[] };
        assert_eq!(ids(&compose(systems(), &o)), ["sgb", "group-snes"]);
    }

    #[test]
    fn automatic_collections_follow_the_settings() {
        let mut systems = vec![real("nes", &["/roms/nes/a.nes", "/roms/nes/b.nes", "/roms/nes/c.nes"])];
        systems[0].games[0].favorite = true;
        let meta = |played: Option<&str>, players: &str| Some(GameEntry { lastplayed: played.map(str::to_string), players: Some(players.into()), ..GameEntry::default() });
        systems[0].games[1].meta = meta(Some("20260101T000000"), "1-4");
        systems[0].games[2].meta = meta(Some("20260301T000000"), "1");
        let mut s = SystemSettings { auto_collections: Some(vec!["all".into(), "recent".into(), "neverplayed".into(), "4players".into(), "bogus".into()]), ..SystemSettings::default() };
        let lists = Lists::default();
        let out = compose(systems.clone(), &opts(&s, &lists, &[]));
        assert_eq!(ids(&out), ["auto-4players", "auto-all", "auto-recent", "nes", "auto-neverplayed"]);
        let last = out.iter().find(|x| x.id == "auto-recent").unwrap();
        assert_eq!(last.games.iter().map(|g| g.name.as_str()).collect::<Vec<_>>(), ["c.nes", "b.nes"], "newest first");
        assert_eq!(out.iter().find(|x| x.id == "auto-neverplayed").unwrap().games.len(), 1);
        s.auto_collections = None;
        assert_eq!(ids(&compose(systems, &opts(&s, &lists, &[]))), ["auto-favorites", "auto-recent", "nes"]);
    }

    #[test]
    fn custom_collections_round_trip_in_the_es_format() {
        let dir = tmp("roundtrip");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("custom-Best.cfg"), "# mine\n%ROMPATH%/nes/a.nes\n/roms/nes/gone.nes\n\n").unwrap();
        std::fs::write(dir.join("custom-Other.cfg"), "/roms/nes/b.nes\n").unwrap();
        std::fs::write(dir.join("notes.txt"), "ignored").unwrap();
        let mut lists = Lists::load(&dir, Path::new("/roms"));
        assert_eq!(lists.names(), ["Best", "Other"]);
        assert!(lists.contains("Best", Path::new("/roms/nes/a.nes")), "%ROMPATH% is expanded");
        assert!(lists.add("Best", Path::new("/roms/nes/b.nes")));
        assert!(!lists.add("Best", Path::new("/roms/nes/b.nes")), "no duplicates");
        lists.save(&dir, "Best").unwrap();
        assert_eq!(std::fs::read_to_string(dir.join("custom-Best.cfg")).unwrap(), "/roms/nes/a.nes\n/roms/nes/gone.nes\n/roms/nes/b.nes\n");
        let s = SystemSettings { auto_collections: Some(vec![]), custom_collections: Some(vec!["Best".into()]), ..SystemSettings::default() };
        let out = compose(vec![real("nes", &["/roms/nes/a.nes", "/roms/nes/b.nes"])], &opts(&s, &lists, &[]));
        assert_eq!(ids(&out), ["custom-Best", "nes"], "only enabled collections show; missing ROMs are skipped");
        assert_eq!(out[0].games.len(), 2);
        assert_eq!(list_name(&out[0]), Some("Best"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn hidden_games_can_still_feed_collections() {
        let mut s = SystemSettings::default();
        s.hidden.insert("psx".into());
        s.auto_collections = Some(vec!["all".into()]);
        s.flags.insert(Flag::HiddenGames);
        let scan = vec![real("nes", &["/roms/nes/a.nes"]), real("psx", &["/roms/psx/b.cue"])];
        let extra = hidden_games(&scan, &s);
        let lists = Lists::default();
        let o = Options { settings: &s, retrobox: false, lists: &lists, ignored: &[], extra: &extra };
        let out = compose(scan, &o);
        assert!(out.iter().all(|x| x.id != "psx"));
        assert_eq!(out.iter().find(|x| x.id == "auto-all").map(|x| x.games.len()), Some(2));
    }

    #[test]
    fn new_collections_are_created_empty_and_deleted() {
        let dir = std::env::temp_dir().join(format!("rl-newlist-{}", std::process::id()));
        let mut lists = Lists::default();
        assert_eq!(lists.create("  "), None);
        assert_eq!(lists.create("My/List").as_deref(), Some("My_List"));
        assert_eq!(lists.create("My_List"), None, "taken");
        lists.save(&dir, "My_List").unwrap();
        assert!(dir.join("custom-My_List.cfg").exists());
        lists.delete(&dir, "My_List").unwrap();
        assert!(lists.names().is_empty() && !dir.join("custom-My_List.cfg").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn genre_and_cheevos_collections() {
        let meta = |genre: &str, cheevos: Option<&str>| {
            let mut m = GameEntry { genre: Some(genre.into()), ..GameEntry::default() };
            if let Some(c) = cheevos {
                m.extra.insert("cheevosId".into(), c.into());
            }
            Some(m)
        };
        let mut a = real("nes", &["/roms/nes/gun.nes", "/roms/nes/car.nes", "/roms/nes/plain.nes"]);
        a.games[0].meta = meta("Shooter / Lightgun", None);
        a.games[1].meta = meta("Racing (Wheel)", Some("1234"));
        a.games[2].meta = meta("Platform", Some("0"));
        let s = SystemSettings { auto_collections: Some(vec!["lightgun".into(), "wheel".into(), "retroachievements".into(), "spinner".into()]), ..SystemSettings::default() };
        let out = compose(vec![a], &opts(&s, &Lists::default(), &[]));
        let count = |id: &str| out.iter().find(|x| x.id == id).map(|x| x.games.len());
        assert_eq!((count("auto-lightgun"), count("auto-wheel"), count("auto-retroachievements"), count("auto-spinner")), (Some(1), Some(1), Some(1), None));
    }

    #[test]
    fn hidden_systems_are_left_out() {
        let mut s = SystemSettings::default();
        s.hidden.insert("psx".into());
        let out = compose(vec![real("nes", &["/roms/nes/a.nes"]), real("psx", &["/roms/psx/b.cue"])], &opts(&s, &Lists::default(), &[]));
        assert!(out.iter().all(|x| x.id != "psx") && out.iter().any(|x| x.id == "nes"));
    }

    #[test]
    fn ignored_systems_do_not_feed_groups_or_collections() {
        let s = SystemSettings { auto_collections: Some(vec!["all".into()]), ..SystemSettings::default() };
        let ignored = ["psx".to_string()];
        let out = compose(vec![real("nes", &["/roms/nes/a.nes"]), real("psx", &["/roms/psx/b.cue"])], &opts(&s, &Lists::default(), &ignored));
        assert_eq!(ids(&out), ["auto-all", "nes"]);
        assert_eq!(out[0].games.len(), 1);
    }

    #[test]
    fn toggling_collections_writes_explicit_lists() {
        let mut s = SystemSettings::default();
        assert!(auto_enabled(&s, Auto::Favorites) && !auto_enabled(&s, Auto::All));
        toggle_auto(&mut s, Auto::All);
        toggle_auto(&mut s, Auto::Favorites);
        assert_eq!(s.auto_collections, Some(vec!["all".to_string(), "recent".to_string()]));
        let known = ["a".to_string(), "b".to_string()];
        toggle_custom(&mut s, &known, "a");
        assert_eq!(s.custom_collections, Some(vec!["b".to_string()]));
        enable_custom(&mut s, "c");
        assert_eq!(s.custom_collections, Some(vec!["b".to_string(), "c".to_string()]));
    }

    #[test]
    fn remove_and_unsafe_names() {
        let mut lists = Lists::default();
        lists.add("a/b", Path::new("/x"));
        assert_eq!(lists.names(), ["a_b"]);
        assert!(lists.remove("a_b", Path::new("/x")));
        assert!(!lists.remove("a_b", Path::new("/x")));
    }

    #[test]
    fn list_files_expand_home_and_skip_comments() {
        let v = parse_list("# c\n~/r/a.nes\n/b\n", Path::new("/roms"), Some(Path::new("/home/me")));
        assert_eq!(v, [PathBuf::from("/home/me/r/a.nes"), PathBuf::from("/b")]);
    }

    #[test]
    fn player_ranges() {
        assert!(supports_players("1-4", 2) && supports_players("2", 2) && !supports_players("1", 2) && !supports_players("x", 2));
    }
}
