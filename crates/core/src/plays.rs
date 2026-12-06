//! Play bookkeeping: `YYYYMMDDTHHMMSS` timestamps (the format of the
//! gamelist's `lastplayed`) and the in-memory update done when a game starts.
//! The values are persisted in the system's `gamelist.xml` by
//! [`crate::gamelist_edit`], like EmulationStation does.

use crate::gamelist::GameEntry;
use crate::scanner::System;
use std::path::Path;

/// Counts one more play of `rom` at `stamp` on every listing of it (system,
/// groups, collections). Returns the new count and the stamp.
pub fn bump(systems: &mut [System], rom: &Path, stamp: &str) -> Option<u32> {
    let mut count = None;
    for game in systems.iter_mut().flat_map(|s| s.games.iter_mut()).filter(|g| g.path == rom) {
        let meta = game.meta.get_or_insert_with(GameEntry::default);
        let n = meta.playcount.unwrap_or(0) + 1;
        meta.playcount = Some(n);
        meta.lastplayed = Some(stamp.to_string());
        count = Some(count.map_or(n, |c: u32| c.max(n)));
    }
    count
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
    use std::path::PathBuf;

    #[test]
    fn formats_unix_times() {
        assert_eq!(stamp(0), "19700101T000000");
        assert_eq!(stamp(1_709_164_800 + 3_661), "20240229T010101"); // leap day
        assert_eq!(stamp(1_767_225_599), "20251231T235959");
    }

    #[test]
    fn bump_counts_on_every_listing() {
        let game = |n: &str| Game { name: n.into(), path: PathBuf::from(format!("/r/{n}")), image: None, thumbnail: None, marquee: None, favorite: false, meta: None, origin: None };
        let sys = |id: &str, g: Vec<Game>| System { id: id.into(), fullname: id.into(), def: None, path: "/r".into(), games: g, collection: false };
        let mut systems = vec![sys("nes", vec![game("a.nes"), game("b.nes")]), sys("auto-all", vec![game("a.nes")])];
        assert_eq!(bump(&mut systems, Path::new("/r/a.nes"), "20260101T000000"), Some(1));
        assert_eq!(bump(&mut systems, Path::new("/r/a.nes"), "20260202T000000"), Some(2));
        for g in [&systems[0].games[0], &systems[1].games[0]] {
            let meta = g.meta.as_ref().unwrap();
            assert_eq!((meta.lastplayed.as_deref(), meta.playcount), (Some("20260202T000000"), Some(2)));
        }
        assert!(systems[0].games[1].meta.is_none());
        assert_eq!(bump(&mut systems, Path::new("/r/zzz"), "x"), None);
    }
}
