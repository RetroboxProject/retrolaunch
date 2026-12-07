//! INI files of the launcher: `[section]` headers and `key = value` lines, `#`
//! and `;` comments. Two views of the same format:
//!
//! * [`IniFile`] is an editable file. Only the lines being changed are touched;
//!   comments, order and unknown keys survive a save.
//! * [`IniMap`] is the merged read-only result of a file and its `NAME.d/*.ini`
//!   drop-ins (see [`crate::layers`]), later files winning key by key.
//!
//! Section names are case sensitive because they can hold file names
//! (`[snes:Game [USA].sfc]`: only the outer brackets count).

use std::collections::BTreeMap;
use std::path::Path;

enum Line<'a> {
    Section(&'a str),
    Pair(&'a str, &'a str),
    Other,
}

fn classify(raw: &str) -> Line<'_> {
    let line = raw.trim();
    if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
        return Line::Other;
    }
    if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
        return Line::Section(name.trim());
    }
    match line.split_once('=') {
        Some((k, v)) => Line::Pair(k.trim(), v.trim()),
        None => Line::Other,
    }
}

/// An editable INI file.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct IniFile {
    lines: Vec<String>,
}

impl IniFile {
    pub fn parse(text: &str) -> Self {
        Self { lines: text.lines().map(str::to_string).collect() }
    }

    /// Reads `path`; a missing file is an empty one (created on the first change).
    pub fn load(path: &Path) -> Self {
        std::fs::read_to_string(path).map(|t| Self::parse(&t)).unwrap_or_default()
    }

    /// Line range of `section` (header excluded), if it exists.
    fn span(&self, section: &str) -> Option<std::ops::Range<usize>> {
        let start = self.lines.iter().position(|l| matches!(classify(l), Line::Section(s) if s == section))? + 1;
        let end = self.lines[start..].iter().position(|l| matches!(classify(l), Line::Section(_))).map_or(self.lines.len(), |n| start + n);
        Some(start..end)
    }

    fn key_line(&self, section: &str, key: &str) -> Option<usize> {
        self.span(section)?.find(|&i| matches!(classify(&self.lines[i]), Line::Pair(k, _) if k == key))
    }

    pub fn get(&self, section: &str, key: &str) -> Option<String> {
        match classify(&self.lines[self.key_line(section, key)?]) {
            Line::Pair(_, v) => Some(v.to_string()),
            _ => None,
        }
    }

    pub fn set(&mut self, section: &str, key: &str, value: &str) {
        let line = format!("{key} = {value}");
        if let Some(i) = self.key_line(section, key) {
            self.lines[i] = line;
        } else if let Some(span) = self.span(section) {
            // After the last meaningful line of the section, before trailing blanks.
            let at = (span.start..span.end).rev().find(|&i| !self.lines[i].trim().is_empty()).map_or(span.start, |i| i + 1);
            self.lines.insert(at, line);
        } else {
            if self.lines.last().is_some_and(|l| !l.trim().is_empty()) {
                self.lines.push(String::new());
            }
            self.lines.push(format!("[{section}]"));
            self.lines.push(line);
        }
    }

    /// Removes a key; a section left without keys or comments goes with it.
    pub fn remove(&mut self, section: &str, key: &str) {
        let Some(i) = self.key_line(section, key) else { return };
        self.lines.remove(i);
        let Some(span) = self.span(section) else { return };
        if self.lines[span.clone()].iter().all(|l| l.trim().is_empty()) {
            self.lines.drain(span.start - 1..span.end);
            while self.lines.last().is_some_and(|l| l.trim().is_empty()) {
                self.lines.pop();
            }
        }
    }

    /// Sets `value`, or removes the key for `None` ("Default").
    pub fn apply(&mut self, section: &str, key: &str, value: Option<&str>) {
        match value {
            Some(v) => self.set(section, key, v),
            None => self.remove(section, key),
        }
    }

    pub fn to_text(&self) -> String {
        if self.lines.is_empty() {
            return String::new();
        }
        let mut t = self.lines.join("\n");
        t.push('\n');
        t
    }

    /// Writes the file atomically, creating its folder.
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("ini.tmp");
        std::fs::write(&tmp, self.to_text())?;
        std::fs::rename(tmp, path)
    }
}

/// Merged values of an INI file and its drop-ins.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct IniMap {
    values: BTreeMap<(String, String), String>,
}

impl IniMap {
    /// Merges `text` over what is already there, key by key.
    /// A map read from text.
    pub fn from_text(text: &str) -> Self {
        let mut map = Self::default();
        map.merge_text(text);
        map
    }

    pub fn merge_text(&mut self, text: &str) {
        let mut section = String::new();
        for raw in text.lines() {
            match classify(raw) {
                Line::Section(s) => section = s.to_string(),
                Line::Pair(k, v) => {
                    self.values.insert((section.clone(), k.to_string()), v.to_string());
                }
                Line::Other => {}
            }
        }
    }

    /// `path` then `<path>.d/*.ini` in name order; missing files are ignored.
    pub fn load_layered(path: &Path) -> Self {
        let mut map = Self::default();
        if let Ok(text) = std::fs::read_to_string(path) {
            map.merge_text(&text);
        }
        for f in crate::layers::dropins(path, "ini") {
            if let Ok(text) = std::fs::read_to_string(f) {
                map.merge_text(&text);
            }
        }
        map
    }

    pub fn get(&self, section: &str, key: &str) -> Option<&str> {
        self.values.get(&(section.to_string(), key.to_string())).map(String::as_str)
    }

    /// Keys and values of one section.
    pub fn section<'a>(&'a self, section: &'a str) -> impl Iterator<Item = (&'a str, &'a str)> + 'a {
        self.values.iter().filter(move |((s, _), _)| s == section).map(|((_, k), v)| (k.as_str(), v.as_str()))
    }

    /// Names of every section that has at least one key.
    pub fn sections(&self) -> Vec<&str> {
        let mut names: Vec<&str> = self.values.keys().map(|(s, _)| s.as_str()).collect();
        names.dedup();
        names
    }

    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }

    /// A comma separated list value, trimmed, empty items dropped.
    pub fn list(&self, section: &str, key: &str) -> Option<Vec<String>> {
        self.get(section, key).map(|v| v.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect())
    }

    /// A boolean value (`true/false`, `yes/no`, `1/0`, `on/off`).
    pub fn flag(&self, section: &str, key: &str) -> Option<bool> {
        match self.get(section, key)?.to_ascii_lowercase().as_str() {
            "true" | "yes" | "1" | "on" => Some(true),
            "false" | "no" | "0" | "off" => Some(false),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edits_only_the_touched_lines() {
        let mut f = IniFile::parse("# top\n[global]\nlanguage = es\n\n[snes]\nbezel = none\n# keep\n");
        assert_eq!(f.get("snes", "bezel").as_deref(), Some("none"));
        f.set("snes", "bezel", "retro");
        f.set("snes", "smooth", "1");
        f.set("global", "shaderset", "crt");
        assert_eq!(f.to_text(), "# top\n[global]\nlanguage = es\nshaderset = crt\n\n[snes]\nbezel = retro\n# keep\nsmooth = 1\n");
    }

    #[test]
    fn new_sections_are_appended_and_empty_ones_dropped() {
        let mut f = IniFile::parse("[a]\nx = 1\n");
        f.set("snes:Game [USA].sfc", "bezel", "b");
        assert_eq!(f.to_text(), "[a]\nx = 1\n\n[snes:Game [USA].sfc]\nbezel = b\n");
        assert_eq!(f.get("snes:Game [USA].sfc", "bezel").as_deref(), Some("b"));
        f.apply("snes:Game [USA].sfc", "bezel", None);
        assert_eq!(f.to_text(), "[a]\nx = 1\n");
    }

    #[test]
    fn same_key_in_two_sections_stays_apart() {
        let mut f = IniFile::parse("[a]\nk = 1\n[b]\nk = 2\n");
        f.set("b", "k", "3");
        assert_eq!(f.get("a", "k").as_deref(), Some("1"));
        assert_eq!(f.get("b", "k").as_deref(), Some("3"));
    }

    #[test]
    fn missing_file_is_empty_and_saves_atomically() {
        let dir = std::env::temp_dir().join(format!("rl-ini-{}", std::process::id()));
        let path = dir.join("x.ini");
        let mut f = IniFile::load(&path);
        assert_eq!(f.to_text(), "");
        f.set("s", "k", "v");
        f.save(&path).unwrap();
        assert_eq!(IniFile::load(&path).get("s", "k").as_deref(), Some("v"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn dropins_override_key_by_key() {
        let dir = std::env::temp_dir().join(format!("rl-inimap-{}", std::process::id()));
        let path = dir.join("systems.ini");
        std::fs::create_dir_all(dir.join("systems.ini.d")).unwrap();
        std::fs::write(&path, "[snes]\nview = grid\ngroup = nintendo\n").unwrap();
        std::fs::write(dir.join("systems.ini.d/10.ini"), "[snes]\nview = basic\n").unwrap();
        let m = IniMap::load_layered(&path);
        assert_eq!(m.get("snes", "view"), Some("basic"));
        assert_eq!(m.get("snes", "group"), Some("nintendo"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn typed_helpers() {
        let mut m = IniMap::default();
        m.merge_text("[c]\nauto = all, favorites ,\nflag = Yes\n");
        assert_eq!(m.list("c", "auto"), Some(vec!["all".into(), "favorites".into()]));
        assert_eq!(m.flag("c", "flag"), Some(true));
        assert_eq!(m.flag("c", "nope"), None);
        assert_eq!(m.sections(), ["c"]);
    }
}
