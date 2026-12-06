//! Last-played time and play count of each ROM, kept by the launcher in
//! `plays.ini` (`gamelist.xml` is never rewritten). The values use the same
//! `YYYYMMDDTHHMMSS` format as the gamelist's `lastplayed`, and take its place
//! for the "last played" collection and sort.
//!
//! ```ini
//! [plays]
//! /roms/snes/Game.sfc = 20260101T120000 3
//! ```

use crate::gamelist::GameEntry;
use crate::ini::{IniFile, IniMap};
use crate::scanner::System;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const SECTION: &str = "plays";

/// Recorded plays by ROM path: (timestamp, count).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Plays(BTreeMap<PathBuf, (String, u32)>);

fn parse(value: &str) -> Option<(String, u32)> {
    let (stamp, count) = value.split_once(' ')?;
    Some((stamp.to_string(), count.trim().parse().ok()?))
}

impl Plays {
    pub fn load(path: &Path) -> Self {
        let map = IniMap::load_layered(path);
        Self(map.section(SECTION).filter_map(|(k, v)| Some((PathBuf::from(k), parse(v)?))).collect())
    }

    /// Counts one more play of `rom` at `stamp` and writes the file.
    pub fn record(path: &Path, rom: &Path, stamp: &str) -> std::io::Result<()> {
        let mut file = IniFile::load(path);
        let key = rom.display().to_string();
        let count = file.get(SECTION, &key).and_then(|v| parse(&v)).map_or(0, |(_, c)| c);
        file.set(SECTION, &key, &format!("{stamp} {}", count + 1));
        file.save(path)
    }

    /// Puts the recorded values on the games (the newer time and the larger count win over the gamelist's).
    pub fn apply(&self, systems: &mut [System]) {
        if self.0.is_empty() {
            return;
        }
        for game in systems.iter_mut().flat_map(|s| s.games.iter_mut()) {
            let Some((stamp, count)) = self.0.get(&game.path) else { continue };
            let meta = game.meta.get_or_insert_with(GameEntry::default);
            if meta.lastplayed.as_deref().is_none_or(|old| old < stamp.as_str()) {
                meta.lastplayed = Some(stamp.clone());
            }
            meta.playcount = Some(meta.playcount.unwrap_or(0).max(*count));
        }
    }
}

/// `YYYYMMDDTHHMMSS` (UTC) for a Unix time.
pub fn stamp(unix_secs: u64) -> String {
    let (days, rem) = (unix_secs / 86_400, unix_secs % 86_400);
    // Civil-from-days (Howard Hinnant's algorithm).
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}{month:02}{day:02}T{:02}{:02}{:02}", rem / 3600, rem % 3600 / 60, rem % 60)
}

/// [`stamp`] of the current time.
pub fn now() -> String {
    stamp(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scanner::Game;

    #[test]
    fn formats_unix_times() {
        assert_eq!(stamp(0), "19700101T000000");
        assert_eq!(stamp(1_709_164_800 + 3_661), "20240229T010101"); // leap day
        assert_eq!(stamp(1_767_225_599), "20251231T235959");
    }

    #[test]
    fn records_counts_and_applies_to_games() {
        let dir = std::env::temp_dir().join(format!("rl-plays-{}", std::process::id()));
        let path = dir.join("plays.ini");
        Plays::record(&path, Path::new("/r/a.nes"), "20260101T000000").unwrap();
        Plays::record(&path, Path::new("/r/a.nes"), "20260202T000000").unwrap();
        let plays = Plays::load(&path);
        let game = |n: &str| Game { name: n.into(), path: PathBuf::from(format!("/r/{n}")), image: None, thumbnail: None, marquee: None, favorite: false, meta: None, origin: None };
        let mut systems = vec![System { id: "nes".into(), fullname: "NES".into(), def: None, path: "/r".into(), games: vec![game("a.nes"), game("b.nes")], collection: false }];
        plays.apply(&mut systems);
        let meta = systems[0].games[0].meta.as_ref().unwrap();
        assert_eq!((meta.lastplayed.as_deref(), meta.playcount), (Some("20260202T000000"), Some(2)));
        assert!(systems[0].games[1].meta.is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
