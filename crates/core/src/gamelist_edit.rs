//! Updates `gamelist.xml` the way EmulationStation does when a favorite, a play
//! count or a last-played time changes, but in place: only the touched
//! elements of the one `<game>` are rewritten, so everything else in the file
//! (other games, folders, attributes, unknown tags, comments, layout) stays
//! byte for byte as it was. A game that is not in the file yet is appended.
//!
//! Values equal to EmulationStation's defaults are removed instead of written
//! (`favorite` false, `playcount` 0), as it does.

use std::ops::Range;
use std::path::Path;

/// One metadata field to set (`Some`) or remove (`None`).
pub type Field<'a> = (&'a str, Option<String>);

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// Path of a game inside a gamelist: `./relative/to/the/system/folder`.
pub fn relative_path(system_dir: &Path, rom: &Path) -> Option<String> {
    let rel = rom.strip_prefix(system_dir).ok()?;
    Some(format!("./{}", rel.to_string_lossy()))
}

/// `gamelist.xml` of the system folder that holds `rom` (the first folder under
/// `roms_dir`) and the game's path inside it.
pub fn locate(roms_dir: &Path, extra: &[std::path::PathBuf], rom: &Path) -> Option<(std::path::PathBuf, String)> {
    // A system whose folder lives elsewhere (Retrobox's `path`, PC-game stores).
    if let Some(system) = extra.iter().find(|d| rom.starts_with(d)) {
        return Some((system.join("gamelist.xml"), relative_path(system, rom)?));
    }
    let rel = rom.strip_prefix(roms_dir).ok()?;
    let system = roms_dir.join(rel.components().next()?);
    let inner = relative_path(&system, rom)?;
    Some((system.join("gamelist.xml"), inner))
}

/// Stores the favorite flag of `rom`: written as `true`, removed when false.
pub fn set_favorite(roms_dir: &Path, extra: &[std::path::PathBuf], rom: &Path, favorite: bool) -> std::io::Result<()> {
    let Some((list, rel)) = locate(roms_dir, extra, rom) else { return Ok(()) };
    update_file(&list, &rel, &[("favorite", favorite.then(|| "true".to_string()))])
}

/// Stores the play count and last-played time of `rom`.
pub fn set_played(roms_dir: &Path, extra: &[std::path::PathBuf], rom: &Path, count: u32, stamp: &str) -> std::io::Result<()> {
    let Some((list, rel)) = locate(roms_dir, extra, rom) else { return Ok(()) };
    update_file(&list, &rel, &[("playcount", Some(count.to_string())), ("lastplayed", Some(stamp.to_string()))])
}

fn same_path(a: &str, b: &str) -> bool {
    a.trim_start_matches("./") == b.trim_start_matches("./")
}

/// `xml` with `fields` applied to the game at `rel`. `Ok(None)` when nothing would change.
pub fn update_game(xml: &str, rel: &str, fields: &[Field]) -> Result<Option<String>, roxmltree::Error> {
    let doc = roxmltree::Document::parse(xml)?;
    let root = doc.root_element();
    let game = root.children().filter(|n| n.has_tag_name("game")).find(|n| n.children().any(|c| c.has_tag_name("path") && c.text().is_some_and(|t| same_path(t.trim(), rel))));
    let mut edits: Vec<(Range<usize>, String)> = Vec::new();
    match game {
        Some(game) => {
            let close = game.range().end - "</game>".len();
            // Where new elements go: before the whitespace that precedes `</game>`.
            let insert_at = xml[..close].trim_end().len().max(game.range().start);
            let mut added = String::new();
            for (tag, value) in fields {
                let existing = game.children().find(|c| c.has_tag_name(*tag));
                match (existing, value) {
                    (Some(e), Some(v)) => {
                        if e.text().map(str::trim) != Some(v.as_str()) {
                            edits.push((e.range(), format!("<{tag}>{}</{tag}>", escape(v))));
                        }
                    }
                    (Some(e), None) => {
                        // Take the element's own line with it.
                        let r = e.range();
                        let start = xml[..r.start].trim_end_matches([' ', '\t']).len();
                        let start = if xml[..start].ends_with('\n') { start - 1 } else { start };
                        edits.push((start..r.end, String::new()));
                    }
                    (None, Some(v)) => added.push_str(&format!("\n\t\t<{tag}>{}</{tag}>", escape(v))),
                    (None, None) => {}
                }
            }
            if !added.is_empty() {
                edits.push((insert_at..insert_at, added));
            }
        }
        None => {
            if fields.iter().all(|(_, v)| v.is_none()) {
                return Ok(None);
            }
            let body: String = fields.iter().filter_map(|(t, v)| v.as_ref().map(|v| format!("\t\t<{t}>{}</{t}>\n", escape(v)))).collect();
            let entry = format!("\t<game>\n\t\t<path>{}</path>\n{body}\t</game>\n", escape(rel));
            let at = root.range().end - "</gameList>".len();
            edits.push((at..at, entry));
        }
    }
    if edits.is_empty() {
        return Ok(None);
    }
    edits.sort_by_key(|(r, _)| std::cmp::Reverse(r.start));
    let mut out = xml.to_string();
    for (range, text) in edits {
        out.replace_range(range, &text);
    }
    Ok(Some(out))
}

/// Applies `fields` to the game at `rel` in `gamelist`, creating the file if needed. Atomic.
pub fn update_file(gamelist: &Path, rel: &str, fields: &[Field]) -> std::io::Result<()> {
    let current = std::fs::read_to_string(gamelist).ok();
    let base = current.clone().unwrap_or_else(|| "<?xml version=\"1.0\"?>\n<gameList>\n</gameList>\n".to_string());
    let updated = update_game(&base, rel, fields).map_err(std::io::Error::other)?;
    let Some(text) = updated else { return Ok(()) };
    let tmp = gamelist.with_extension("xml.tmp");
    std::fs::write(&tmp, text)?;
    std::fs::rename(tmp, gamelist)
}

#[cfg(test)]
mod tests {
    use super::*;

    const XML: &str = "<?xml version=\"1.0\"?>\n<gameList>\n\t<game id=\"1\" source=\"x\">\n\t\t<path>./a.nes</path>\n\t\t<name>A &amp; B</name>\n\t\t<favorite>true</favorite>\n\t\t<custom>keep</custom>\n\t</game>\n\t<folder>\n\t\t<path>./sub</path>\n\t</folder>\n\t<game>\n\t\t<path>./b.nes</path>\n\t</game>\n</gameList>\n";

    fn f(tag: &'static str, v: Option<&str>) -> Field<'static> {
        (tag, v.map(str::to_string))
    }

    #[test]
    fn changes_only_the_touched_elements() {
        let out = update_game(XML, "./a.nes", &[f("favorite", None), f("playcount", Some("3")), f("lastplayed", Some("20260101T000000"))]).unwrap().unwrap();
        assert!(!out.contains("<favorite>"));
        assert!(out.contains("<playcount>3</playcount>") && out.contains("<lastplayed>20260101T000000</lastplayed>"));
        // Everything else is untouched, attributes and unknown tags included.
        for kept in ["<game id=\"1\" source=\"x\">", "<name>A &amp; B</name>", "<custom>keep</custom>", "<folder>", "<path>./b.nes</path>"] {
            assert!(out.contains(kept), "{kept} lost in {out}");
        }
        assert!(roxmltree::Document::parse(&out).is_ok());
    }

    #[test]
    fn replaces_in_place_and_is_a_no_op_when_equal() {
        let out = update_game(XML, "./a.nes", &[f("favorite", Some("false"))]).unwrap().unwrap();
        assert!(out.contains("<favorite>false</favorite>") && !out.contains("<favorite>true"));
        assert_eq!(update_game(XML, "a.nes", &[f("favorite", Some("true"))]).unwrap(), None, "same value, ./ optional");
        assert_eq!(update_game(XML, "./a.nes", &[f("rating", None)]).unwrap(), None);
    }

    #[test]
    fn unknown_games_are_appended_and_empty_values_skipped() {
        let out = update_game(XML, "./new & old.nes", &[f("favorite", Some("true")), f("playcount", None)]).unwrap().unwrap();
        let doc = roxmltree::Document::parse(&out).unwrap();
        let games: Vec<_> = doc.root_element().children().filter(|n| n.has_tag_name("game")).collect();
        assert_eq!(games.len(), 3);
        let last = games[2];
        assert_eq!(last.children().find(|c| c.has_tag_name("path")).and_then(|c| c.text()), Some("./new & old.nes"));
        assert!(!out.contains("playcount"));
        assert_eq!(update_game(XML, "./zzz.nes", &[f("favorite", None)]).unwrap(), None, "nothing to remove from a missing game");
    }

    #[test]
    fn locates_the_system_gamelist() {
        let (list, rel) = locate(Path::new("/roms"), &[], Path::new("/roms/snes/sub/x.sfc")).unwrap();
        let other = std::path::PathBuf::from("/games/steam");
        let (list2, rel2) = locate(Path::new("/roms"), &[other], Path::new("/games/steam/a/b.desktop")).unwrap();
        assert_eq!((list2, rel2.as_str()), (std::path::PathBuf::from("/games/steam/gamelist.xml"), "./a/b.desktop"));
        assert_eq!((list, rel.as_str()), (Path::new("/roms/snes/gamelist.xml").to_path_buf(), "./sub/x.sfc"));
        assert!(locate(Path::new("/roms"), &[], Path::new("/elsewhere/x.sfc")).is_none());
    }

    #[test]
    fn creates_the_file_and_computes_relative_paths() {
        let dir = std::env::temp_dir().join(format!("rl-gle-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let rel = relative_path(&dir, &dir.join("sub/x.sfc")).unwrap();
        assert_eq!(rel, "./sub/x.sfc");
        let list = dir.join("gamelist.xml");
        update_file(&list, &rel, &[f("favorite", Some("true"))]).unwrap();
        update_file(&list, &rel, &[f("playcount", Some("1"))]).unwrap();
        let text = std::fs::read_to_string(&list).unwrap();
        assert_eq!(text.matches("<game>").count(), 1);
        assert!(text.contains("<favorite>true</favorite>") && text.contains("<playcount>1</playcount>"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
