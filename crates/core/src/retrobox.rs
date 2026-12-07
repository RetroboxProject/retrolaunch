//! Retrobox integration (Linux desktop): installation discovery, layered
//! `retrobox.ini` and the YAML system catalog.
//!
//! Everything here is pure parsing plus explicit-path filesystem helpers so it
//! can be unit tested without a Retrobox installation.

use crate::systems::{CoreInfo, EmulatorInfo, HardwareType, SystemCatalog, SystemInfo};
use serde_yaml_ng::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// A located Retrobox installation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Install {
    /// Installation root (contains `bin/retrobox-launch` and `share/systems`).
    pub root: PathBuf,
    /// Retrobox's system configuration folder (what it calls `RETROBOX_SYSCONFDIR`), as Retrobox
    /// itself reports it; `None` when it could not be found out.
    pub sysconf: Option<PathBuf>,
}

impl Install {
    /// Returns the installation if `root` looks like one.
    pub fn at(root: &Path) -> Option<Self> {
        root.join("bin/retrobox-launch").is_file().then(|| Self { root: root.to_path_buf(), sysconf: None })
    }

    /// Finds Retrobox without assuming where it is installed: the root Retrobox exports
    /// (`RETROBOX_ROOTDIR`, or `RETROBOX_ROOT`), else where the `retrobox` program on `PATH` really is.
    pub fn discover() -> Option<Self> {
        let from_env = ["RETROBOX_ROOTDIR", "RETROBOX_ROOT"].into_iter().filter_map(std::env::var_os).map(PathBuf::from).find_map(|r| Self::at(&r));
        let found = from_env.or_else(|| {
            let path = std::env::var_os("PATH")?;
            std::env::split_paths(&path).find_map(|dir| {
                ["retrobox", "retrobox-launch"].iter().find_map(|name| {
                    let real = std::fs::canonicalize(dir.join(name)).ok()?;
                    Self::at(real.parent()?.parent()?)
                })
            })
        })?;
        let sysconf = std::env::var_os("RETROBOX_SYSCONFDIR").map(PathBuf::from).filter(|p| !p.as_os_str().is_empty()).or_else(|| found.exported("RETROBOX_SYSCONFDIR"));
        Some(Self { sysconf, ..found })
    }

    /// One of the `RETROBOX_*` directories Retrobox resolves, asked of its own `retrobox.paths`
    /// module (the same one its shell tools use).
    fn exported(&self, name: &str) -> Option<PathBuf> {
        let out = std::process::Command::new("python3").args(["-m", "retrobox.paths"]).env("PYTHONPATH", self.root.join("lib")).output().ok()?;
        String::from_utf8_lossy(&out.stdout).lines().find_map(|l| l.strip_prefix(name)?.strip_prefix('=').map(|v| PathBuf::from(v.trim())))
    }

    /// `<sysconf>/<name>`, when the system configuration folder is known.
    pub fn sysconf_join(&self, name: &str) -> Option<PathBuf> {
        self.sysconf.as_ref().map(|d| d.join(name))
    }

    pub fn launcher(&self) -> PathBuf {
        self.root.join("bin/retrobox-launch")
    }

    pub fn systems_dir(&self) -> PathBuf {
        self.root.join("share/systems")
    }
}

/// Settings read from the layered `retrobox.ini`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Ini {
    values: BTreeMap<(String, String), String>,
}

impl Ini {
    /// Parses `[section]` / `key = value` text, merging over `self` key by key.
    pub fn merge_text(&mut self, text: &str) {
        let mut section = String::new();
        for raw in text.lines() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
                continue;
            }
            if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
                section = name.trim().to_ascii_lowercase();
            } else if let Some((k, v)) = line.split_once('=') {
                self.values.insert((section.clone(), k.trim().to_string()), v.trim().to_string());
            }
        }
    }

    /// Merges a file if readable; missing files are ignored.
    pub fn merge_file(&mut self, path: &Path) {
        if let Ok(text) = std::fs::read_to_string(path) {
            self.merge_text(&text);
        }
    }

    /// Loads Retrobox's layers: system file, its `.d` drop-ins, then the user's.
    pub fn load(system_dir: Option<&Path>, user_dir: &Path) -> Self {
        let mut ini = Self::default();
        for dir in system_dir.into_iter().chain([user_dir]) {
            ini.merge_file(&dir.join("retrobox.ini"));
            for f in crate::layers::dropins(&dir.join("retrobox.ini"), "ini") {
                ini.merge_file(&f);
            }
        }
        ini
    }

    pub fn get(&self, section: &str, key: &str) -> Option<&str> {
        self.values.get(&(section.to_string(), key.to_string())).map(String::as_str).filter(|v| !v.is_empty())
    }

    /// `[paths] roms_dir`, if set (quotes, comments, `~` and `$VARS` cleaned as Retrobox does).
    pub fn roms_dir(&self) -> Option<PathBuf> {
        self.path_value("roms_dir")
    }

    /// A `[paths]` entry, cleaned like Retrobox's `_clean_path_value`.
    pub fn path_value(&self, key: &str) -> Option<PathBuf> {
        let cleaned = clean_path_value(self.get("paths", key)?);
        (!cleaned.is_empty()).then(|| PathBuf::from(cleaned))
    }

    /// `[core] <system>_sync` of the PC-games stores.
    fn sync_mode(&self, system: &str) -> &str {
        self.get("core", &format!("{system}_sync")).unwrap_or("none")
    }

    /// `[core] ignore_systems`, comma separated.
    pub fn ignored_systems(&self) -> Vec<String> {
        self.get("core", "ignore_systems")
            .map(|v| v.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect())
            .unwrap_or_default()
    }
}

/// Quotes around the whole value and a trailing ` # comment` / ` ; comment` are dropped;
/// `~` and `$VARS` are expanded.
pub fn clean_path_value(raw: &str) -> String {
    let mut value = raw.trim();
    if let Some(q) = value.chars().next().filter(|c| *c == '\'' || *c == '"') {
        if let Some(end) = value[1..].find(q) {
            value = &value[1..=end];
        }
    } else if let Some(i) = value.find(" #").or_else(|| value.find(" ;")) {
        value = value[..i].trim_end();
    }
    expand_vars(value)
}

fn expand_vars(text: &str) -> String {
    let home = std::env::var("HOME").unwrap_or_default();
    let mut s = match text.strip_prefix('~') {
        Some(rest) if rest.is_empty() || rest.starts_with('/') => format!("{home}{rest}"),
        _ => text.to_string(),
    };
    // $VAR and ${VAR}
    let mut out = String::new();
    while let Some(i) = s.find('$') {
        out.push_str(&s[..i]);
        let rest = &s[i + 1..];
        let (name, tail) = if let Some(r) = rest.strip_prefix('{') {
            r.split_once('}').unwrap_or((r, ""))
        } else {
            let end = rest.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).unwrap_or(rest.len());
            (&rest[..end], &rest[end..])
        };
        match std::env::var(name) {
            Ok(v) if !name.is_empty() => out.push_str(&v),
            _ => {
                out.push('$');
                out.push_str(name);
            }
        }
        s = tail.to_string();
    }
    out.push_str(&s);
    out
}

/// The folders Retrobox names (`{data}`, `{roms}`…), as `retrobox.paths` resolves them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Folders {
    pub data: PathBuf,
    pub roms: PathBuf,
    pub screenshots: PathBuf,
    pub recordings: PathBuf,
    pub share: PathBuf,
    pub root: PathBuf,
}

impl Folders {
    /// From `retrobox.ini` and the environment (`RETROBOX_DATADIR`, `XDG_DATA_HOME`…), with Retrobox's defaults.
    pub fn resolve(ini: &Ini, root: &Path) -> Self {
        let env = |k: &str| std::env::var(k).ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
        let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
        let data = env("RETROBOX_DATADIR").map(PathBuf::from).or_else(|| ini.path_value("data_dir")).unwrap_or_else(|| {
            let base = env("XDG_DATA_HOME").filter(|v| v.starts_with('/')).map_or_else(|| home.join(".local/share"), PathBuf::from);
            base.join("retrobox")
        });
        // With a configured roms_dir that is not a folder Retrobox falls back to its own.
        let roms = ini.roms_dir().filter(|p| p.is_dir()).unwrap_or_else(|| data.join("roms"));
        Self {
            screenshots: env("SCREENSHOTS_DIR").map(PathBuf::from).unwrap_or_else(|| data.join("screenshots")),
            recordings: env("RECORDINGS_DIR").map(PathBuf::from).unwrap_or_else(|| data.join("recordings")),
            share: root.join("share"),
            root: root.to_path_buf(),
            roms,
            data,
        }
    }

    /// Expands the placeholders of a system's `path`; what stays relative is taken from the data folder.
    pub fn expand(&self, text: &str) -> Option<PathBuf> {
        let mut out = text.to_string();
        for (name, dir) in [("data", &self.data), ("roms", &self.roms), ("screenshots", &self.screenshots), ("recordings", &self.recordings), ("share", &self.share), ("root", &self.root)] {
            out = out.replace(&format!("{{{name}}}"), &dir.to_string_lossy());
        }
        if out.contains('{') && out.contains('}') {
            return None;
        }
        let path = PathBuf::from(expand_vars(&out));
        Some(if path.is_absolute() { path } else { self.data.join(path) })
    }

    /// The folder Retrobox's EmulationStation reads the games of `system` from: the stores' own
    /// folder when synced on the base directory, the YAML `path` if it has one, else `<roms>/<system>`.
    pub fn system_dir(&self, ini: &Ini, system: &SystemInfo) -> PathBuf {
        if matches!(system.name.as_str(), "steam" | "lutris" | "heroic") {
            return if ini.sync_mode(&system.name).eq_ignore_ascii_case("on-base-dir") { self.data.join("roms").join(&system.name) } else { self.roms.join(&system.name) };
        }
        system.path.as_deref().and_then(|p| self.expand(p)).unwrap_or_else(|| self.roms.join(&system.name))
    }
}

fn hardware(v: Option<&str>) -> HardwareType {
    match v {
        Some("arcade") => HardwareType::Arcade,
        Some("portable") => HardwareType::Handheld,
        Some("console") => HardwareType::Console,
        _ => HardwareType::Computer,
    }
}

fn scalar_string(v: Option<&Value>) -> Option<String> {
    match v? {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

/// Parses one Retrobox system YAML file (`<name>: {…}` mappings).
pub fn parse_systems_yaml(text: &str) -> Result<Vec<SystemInfo>, serde_yaml_ng::Error> {
    let root: Value = serde_yaml_ng::from_str(text)?;
    let Some(map) = root.as_mapping() else { return Ok(Vec::new()) };
    let mut out = Vec::new();
    for (key, body) in map {
        let (Some(name), Some(body)) = (key.as_str(), body.as_mapping()) else { continue };
        let get = |k: &str| body.get(k);
        let extensions = get("extension")
            .and_then(Value::as_sequence)
            .map(|seq| {
                seq.iter()
                    .filter_map(Value::as_str)
                    .map(|e| e.trim_start_matches('.').to_ascii_lowercase())
                    .collect()
            })
            .unwrap_or_default();
        let mut emulators = Vec::new();
        if let Some(emus) = get("emulators").and_then(Value::as_mapping) {
            for (ename, ebody) in emus {
                let Some(ename) = ename.as_str() else { continue };
                let mut cores = Vec::new();
                if let Some(cs) = ebody.get("cores").and_then(Value::as_mapping) {
                    for (cname, cbody) in cs {
                        let Some(cname) = cname.as_str() else { continue };
                        let default = cbody.get("default").and_then(Value::as_bool).unwrap_or(false);
                        cores.push(CoreInfo { name: cname.to_string(), default });
                    }
                }
                let default = cores.iter().any(|c| c.default);
                emulators.push(EmulatorInfo { name: ename.to_string(), default, cores });
            }
        }
        out.push(SystemInfo {
            name: name.to_string(),
            fullname: scalar_string(get("fullname")).unwrap_or_else(|| name.to_string()),
            manufacturer: scalar_string(get("manufacturer")).unwrap_or_default(),
            release_year: scalar_string(get("release")).and_then(|r| r.parse().ok()).unwrap_or(0),
            hw: hardware(scalar_string(get("hardware")).as_deref()),
            extensions,
            emulators,
            group: scalar_string(get("group")).filter(|g| !g.is_empty()),
            path: scalar_string(get("path")).filter(|p| !p.is_empty()),
            platform: get("platform").and_then(Value::as_sequence).map(|s| s.iter().filter_map(Value::as_str).map(str::to_string).collect()).unwrap_or_default(),
        });
    }
    Ok(out)
}

fn yaml_files(dir: &Path, out: &mut BTreeMap<PathBuf, PathBuf>, base: &Path) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            yaml_files(&p, out, base);
        } else if p.extension().is_some_and(|x| x == "yaml") {
            if let Ok(rel) = p.strip_prefix(base) {
                out.insert(rel.to_path_buf(), p);
            }
        }
    }
}

/// Loads the catalog from the layered `systems/` trees: a file in a later layer
/// replaces the one with the same relative path in an earlier layer.
pub fn load_catalog(layers: &[PathBuf]) -> SystemCatalog {
    let mut files: BTreeMap<PathBuf, PathBuf> = BTreeMap::new();
    for layer in layers {
        yaml_files(layer, &mut files, layer);
    }
    let mut catalog = SystemCatalog::default();
    for path in files.values() {
        let Ok(text) = std::fs::read_to_string(path) else { continue };
        match parse_systems_yaml(&text) {
            Ok(infos) => infos.into_iter().for_each(|i| catalog.insert(i)),
            Err(e) => eprintln!("invalid system YAML {}: {e}", path.display()),
        }
    }
    catalog
}

#[cfg(test)]
mod tests {
    use super::*;

    const SNES: &str = "snes:\n  fullname: Super Nintendo Entertainment System\n  manufacturer: Nintendo\n  release: 1990\n  hardware: console\n  extension:\n  - .SMC\n  - .zip\n  emulators:\n    libretro:\n      cores:\n        snes9x: {}\n        bsnes: {}\n    ares:\n      cores:\n        snes:\n          default: true\n";

    #[test]
    fn parses_system_yaml() {
        let s = parse_systems_yaml(SNES).unwrap().remove(0);
        assert_eq!(s.name, "snes");
        assert_eq!(s.release_year, 1990);
        assert_eq!(s.hw, HardwareType::Console);
        assert_eq!(s.extensions, ["smc", "zip"]);
        assert_eq!(s.emulators.len(), 2);
        assert_eq!(s.emulators[0].name, "libretro");
        assert_eq!(s.default_choice(), Some(("ares", "snes")));
    }

    #[test]
    fn default_choice_falls_back_to_first() {
        let s = parse_systems_yaml("x:\n  emulators:\n    a:\n      cores:\n        c1: {}\n").unwrap().remove(0);
        assert_eq!(s.default_choice(), Some(("a", "c1")));
        assert_eq!(s.hw, HardwareType::Computer);
    }

    #[test]
    fn ini_layers_override_key_by_key() {
        let mut ini = Ini::default();
        ini.merge_text("[paths]\nroms_dir = /a\n[core]\nignore_systems = gba, psp\n");
        ini.merge_text("# c\n[paths]\nroms_dir = /b\n");
        assert_eq!(ini.roms_dir(), Some(PathBuf::from("/b")));
        assert_eq!(ini.ignored_systems(), ["gba", "psp"]);
        assert!(Ini::default().roms_dir().is_none());
    }

    #[test]
    fn path_values_are_cleaned() {
        assert_eq!(clean_path_value("\"/x y\"  # c"), "/x y");
        assert_eq!(clean_path_value("/x  # my roms"), "/x");
        assert_eq!(clean_path_value("/x#nocomment"), "/x#nocomment");
        std::env::set_var("RL_TEST_DIR", "/mnt/games");
        assert_eq!(clean_path_value("$RL_TEST_DIR/roms"), "/mnt/games/roms");
        assert_eq!(clean_path_value("${RL_TEST_DIR}/roms"), "/mnt/games/roms");
    }

    #[test]
    fn each_system_folder_follows_retrobox() {
        let ini = {
            let mut i = Ini::default();
            i.merge_text("[core]\nsteam_sync = on-base-dir\n");
            i
        };
        let f = Folders { data: "/d".into(), roms: "/r".into(), screenshots: "/d/screenshots".into(), recordings: "/d/recordings".into(), share: "/opt/share".into(), root: "/opt".into() };
        let sys = |name: &str, path: Option<&str>| SystemInfo { name: name.into(), fullname: name.into(), manufacturer: String::new(), release_year: 0, hw: HardwareType::Console, extensions: vec![], emulators: vec![], group: None, path: path.map(str::to_string), platform: vec![] };
        assert_eq!(f.system_dir(&ini, &sys("snes", None)), PathBuf::from("/r/snes"));
        assert_eq!(f.system_dir(&ini, &sys("pc", Some("{data}/pc-games"))), PathBuf::from("/d/pc-games"));
        assert_eq!(f.system_dir(&ini, &sys("x", Some("rel/x"))), PathBuf::from("/d/rel/x"));
        assert_eq!(f.system_dir(&ini, &sys("steam", None)), PathBuf::from("/d/roms/steam"));
        assert_eq!(f.system_dir(&ini, &sys("lutris", None)), PathBuf::from("/r/lutris"));
        assert_eq!(f.system_dir(&ini, &sys("bad", Some("{nope}/x"))), PathBuf::from("/r/bad"));
    }

    #[test]
    fn later_layer_replaces_same_relative_file() {
        let root = std::env::temp_dir().join(format!("rl-retrobox-{}", std::process::id()));
        let (a, b) = (root.join("a"), root.join("b"));
        std::fs::create_dir_all(a.join("nintendo")).unwrap();
        std::fs::create_dir_all(b.join("nintendo")).unwrap();
        std::fs::write(a.join("nintendo/snes.yaml"), SNES).unwrap();
        std::fs::write(b.join("nintendo/snes.yaml"), "snes:\n  fullname: Mine\n").unwrap();
        let cat = load_catalog(&[a, b]);
        assert_eq!(cat.get("snes").unwrap().fullname, "Mine");
        std::fs::remove_dir_all(root).ok();
    }
}
