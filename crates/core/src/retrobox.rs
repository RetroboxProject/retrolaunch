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
}

impl Install {
    /// Returns the installation if `root` looks like one.
    pub fn at(root: &Path) -> Option<Self> {
        root.join("bin/retrobox-launch").is_file().then(|| Self { root: root.to_path_buf() })
    }

    /// Looks in `RETROBOX_ROOT`, then the usual locations.
    pub fn discover() -> Option<Self> {
        if let Some(root) = std::env::var_os("RETROBOX_ROOT").map(PathBuf::from) {
            if let Some(found) = Self::at(&root) {
                return Some(found);
            }
        }
        ["/opt/retrobox", "/usr/lib/retrobox", "/usr"].iter().find_map(|p| Self::at(Path::new(p)))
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
    pub fn load(system_dir: &Path, user_dir: &Path) -> Self {
        let mut ini = Self::default();
        for dir in [system_dir, user_dir] {
            ini.merge_file(&dir.join("retrobox.ini"));
            let mut dropins: Vec<PathBuf> = std::fs::read_dir(dir.join("retrobox.ini.d"))
                .map(|rd| rd.flatten().map(|e| e.path()).collect())
                .unwrap_or_default();
            dropins.sort();
            for f in dropins.iter().filter(|p| p.extension().is_some_and(|e| e == "ini")) {
                ini.merge_file(f);
            }
        }
        ini
    }

    pub fn get(&self, section: &str, key: &str) -> Option<&str> {
        self.values.get(&(section.to_string(), key.to_string())).map(String::as_str).filter(|v| !v.is_empty())
    }

    /// `[paths] roms_dir`, if set.
    pub fn roms_dir(&self) -> Option<PathBuf> {
        self.get("paths", "roms_dir").map(PathBuf::from)
    }

    /// `[core] ignore_systems`, comma separated.
    pub fn ignored_systems(&self) -> Vec<String> {
        self.get("core", "ignore_systems")
            .map(|v| v.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect())
            .unwrap_or_default()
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
