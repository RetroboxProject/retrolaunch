//! One-time move of the launcher's old favorites (`favorites.txt`) and play
//! records (`plays.ini`) into the systems' `gamelist.xml`, where they live now.
//! The old files are renamed to `*.migrated` afterwards, so it runs once.

use crate::gamelist_edit;
use crate::ini::IniMap;
use std::path::Path;

fn retire(path: &Path) -> std::io::Result<()> {
    std::fs::rename(path, path.with_extension(format!("{}.migrated", path.extension().and_then(|e| e.to_str()).unwrap_or("old"))))
}

/// Moves the old files in `data_dir` into the gamelists under `roms_dir`. Returns how many entries moved.
pub fn migrate(data_dir: &Path, roms_dir: &Path) -> usize {
    let mut moved = 0;
    let favorites = data_dir.join("favorites.txt");
    if let Ok(text) = std::fs::read_to_string(&favorites) {
        for line in text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
            if gamelist_edit::set_favorite(roms_dir, &[], Path::new(line), true).is_ok() {
                moved += 1;
            }
        }
        let _ = retire(&favorites);
    }
    let plays = data_dir.join("plays.ini");
    if plays.is_file() {
        let map = IniMap::load_layered(&plays);
        for (rom, value) in map.section("plays") {
            let Some((stamp, count)) = value.split_once(' ') else { continue };
            let Ok(count) = count.trim().parse::<u32>() else { continue };
            if gamelist_edit::set_played(roms_dir, &[], Path::new(rom), count, stamp).is_ok() {
                moved += 1;
            }
        }
        let _ = retire(&plays);
    }
    moved
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moves_favorites_and_plays_once() {
        let base = std::env::temp_dir().join(format!("rl-legacy-{}", std::process::id()));
        let (data, roms) = (base.join("data"), base.join("roms"));
        std::fs::create_dir_all(&data).unwrap();
        std::fs::create_dir_all(roms.join("snes")).unwrap();
        let rom = roms.join("snes/Game.sfc");
        std::fs::write(data.join("favorites.txt"), format!("# x\n{}\n", rom.display())).unwrap();
        std::fs::write(data.join("plays.ini"), format!("[plays]\n{} = 20260101T000000 3\n", rom.display())).unwrap();
        assert_eq!(migrate(&data, &roms), 2);
        let xml = std::fs::read_to_string(roms.join("snes/gamelist.xml")).unwrap();
        for want in ["<favorite>true</favorite>", "<playcount>3</playcount>", "<lastplayed>20260101T000000</lastplayed>", "<path>./Game.sfc</path>"] {
            assert!(xml.contains(want), "{want} missing in {xml}");
        }
        assert!(data.join("favorites.txt.migrated").exists() && !data.join("plays.ini").exists());
        assert_eq!(migrate(&data, &roms), 0, "nothing left to move");
        let _ = std::fs::remove_dir_all(&base);
    }
}
