//! Reading and writing the per-scope feature values (`global.shaderset`,
//! `snes.integerscale`, `snes["Game.sfc"].bezel`…) in the file the emulator
//! launcher reads them from: Retrobox's `es_settings.cfg`, which is either
//! plain `key=value` lines or EmulationStation's XML (`<string name= value=/>`).
//!
//! Only the lines of the keys being changed are touched; every other line
//! (including ones this launcher knows nothing about) is kept byte for byte and
//! is never interpreted or displayed.

use std::path::Path;

/// Where a value applies.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Scope {
    Global,
    System(String),
    /// One game, by the system and the ROM's file name.
    Game { system: String, file: String },
}

impl Scope {
    /// Full settings key of `feature` in this scope, as EmulationStation writes it.
    pub fn key(&self, feature: &str) -> String {
        match self {
            Scope::Global => format!("global.{feature}"),
            Scope::System(s) => format!("{s}.{feature}"),
            // Same sanitising as EmulationStation's `getConfigurationName`.
            Scope::Game { system, file } => format!("{system}[\"{}\"].{feature}", file.replace(['=', '#'], "")),
        }
    }
}

/// An in-memory settings file.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SettingsFile {
    lines: Vec<String>,
    xml: bool,
}

fn unescape(s: &str) -> String {
    s.replace("&quot;", "\"").replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&")
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// `name="…" value="…"` attributes of a `<string>` line.
fn xml_attrs(line: &str) -> Option<(String, String)> {
    let attr = |name: &str| {
        let start = line.find(&format!("{name}=\""))? + name.len() + 2;
        let end = line[start..].find('"')? + start;
        Some(unescape(&line[start..end]))
    };
    line.trim_start().starts_with("<string").then_some(())?;
    Some((attr("name")?, attr("value")?))
}

impl SettingsFile {
    pub fn parse(text: &str) -> Self {
        let xml = text.lines().map(str::trim).find(|l| !l.is_empty()).is_some_and(|l| l.starts_with('<'));
        Self { lines: text.lines().map(str::to_string).collect(), xml }
    }

    /// Reads `path`; a missing file is an empty one (written on the first change).
    pub fn load(path: &Path) -> Self {
        // The file may be latin1 (Batocera's `UnixSettings`): read bytes, keep every one.
        std::fs::read(path).map(|b| Self::parse(&b.iter().map(|&c| char::from(c)).collect::<String>())).unwrap_or_default()
    }

    fn position(&self, name: &str) -> Option<usize> {
        self.lines.iter().position(|l| {
            if self.xml {
                xml_attrs(l).is_some_and(|(n, _)| n == name)
            } else {
                l.split_once('=').is_some_and(|(k, _)| k.trim() == name)
            }
        })
    }

    pub fn get(&self, name: &str) -> Option<String> {
        let line = &self.lines[self.position(name)?];
        if self.xml { xml_attrs(line).map(|(_, v)| v) } else { line.split_once('=').map(|(_, v)| v.trim().to_string()) }
    }

    pub fn set(&mut self, name: &str, value: &str) {
        let line = if self.xml { format!("\t<string name=\"{}\" value=\"{}\" />", escape(name), escape(value)) } else { format!("{name}={value}") };
        match self.position(name) {
            Some(i) => self.lines[i] = line,
            None if self.xml => {
                let end = self.lines.iter().rposition(|l| l.trim() == "</config>").unwrap_or(self.lines.len());
                self.lines.insert(end, line);
            }
            None => self.lines.push(line),
        }
    }

    pub fn remove(&mut self, name: &str) {
        if let Some(i) = self.position(name) {
            self.lines.remove(i);
        }
    }

    /// Sets `value`, or removes the key for `None` ("Default").
    pub fn apply(&mut self, name: &str, value: Option<&str>) {
        match value {
            Some(v) => self.set(name, v),
            None => self.remove(name),
        }
    }

    pub fn to_text(&self) -> String {
        let mut t = self.lines.join("\n");
        t.push('\n');
        t
    }

    /// Writes the file atomically (same latin1 round trip as [`SettingsFile::load`]).
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let bytes: Vec<u8> = self.to_text().chars().map(|c| u8::try_from(u32::from(c)).unwrap_or(b'?')).collect();
        let tmp = path.with_extension("cfg.tmp");
        std::fs::write(&tmp, bytes)?;
        std::fs::rename(tmp, path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_follow_emulationstation() {
        assert_eq!(Scope::Global.key("shaderset"), "global.shaderset");
        assert_eq!(Scope::System("snes".into()).key("bezel"), "snes.bezel");
        let g = Scope::Game { system: "snes".into(), file: "Mario=1 #2.sfc".into() };
        assert_eq!(g.key("smooth"), "snes[\"Mario1 2.sfc\"].smooth");
    }

    #[test]
    fn plain_files_keep_every_other_line() {
        let mut f = SettingsFile::parse("# comment\nglobal.language=es_ES\nsnes.bezel=none\nsecret.thing=hush\n");
        assert_eq!(f.get("snes.bezel").as_deref(), Some("none"));
        f.set("snes.bezel", "default");
        f.set("snes.shaderset", "retro");
        f.remove("global.language");
        assert_eq!(f.to_text(), "# comment\nsnes.bezel=default\nsecret.thing=hush\nsnes.shaderset=retro\n");
    }

    #[test]
    fn xml_files_are_edited_in_place() {
        let xml = "<?xml version=\"1.0\"?>\n<config>\n\t<string name=\"snes.bezel\" value=\"none\" />\n\t<bool name=\"Other\" value=\"true\" />\n</config>\n";
        let mut f = SettingsFile::parse(xml);
        assert_eq!(f.get("snes.bezel").as_deref(), Some("none"));
        f.set("snes.bezel", "a&b");
        f.set("global.shaderset", "retro");
        assert_eq!(f.get("snes.bezel").as_deref(), Some("a&b"));
        let t = f.to_text();
        assert!(t.contains("<bool name=\"Other\" value=\"true\" />"));
        assert!(t.find("global.shaderset").unwrap() < t.find("</config>").unwrap());
    }

    #[test]
    fn default_removes_the_key() {
        let mut f = SettingsFile::parse("a.b=1\n");
        f.apply("a.b", None);
        assert_eq!(f.get("a.b"), None);
    }

    #[test]
    fn saves_and_reloads_without_losing_latin1_bytes() {
        let dir = std::env::temp_dir().join(format!("rl-set-{}", std::process::id()));
        let path = dir.join("es_settings.cfg");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(&path, b"name=Jos\xe9\n").unwrap();
        let mut f = SettingsFile::load(&path);
        f.set("x.y", "1");
        f.save(&path).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(bytes, b"name=Jos\xe9\nx.y=1\n");
    }
}
