//! ROM directory scan: one subfolder per system (Batocera name).

use crate::gamelist::{parse_gamelist, GameEntry};
use crate::systems::{SystemCatalog, SystemInfo};
use std::sync::Arc;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct Game {
    pub name: String,
    pub path: PathBuf,
    /// Main image (screenshot/box art) and thumbnail, if present on disk.
    pub image: Option<PathBuf>,
    pub thumbnail: Option<PathBuf>,
    pub marquee: Option<PathBuf>,
    pub favorite: bool,
    /// `gamelist.xml` metadata, if any.
    pub meta: Option<GameEntry>,
    /// The real system of a game listed in a group or collection (`None` in its own system).
    pub origin: Option<Arc<Origin>>,
}

/// The real system a game belongs to when it is listed somewhere else.
#[derive(Debug, Clone)]
pub struct Origin {
    pub id: String,
    pub def: Option<Arc<SystemInfo>>,
}

/// Identity of the system a game launches with.
#[derive(Debug, Clone, Copy)]
pub struct Owner<'a> {
    pub id: &'a str,
    pub def: Option<&'a Arc<SystemInfo>>,
}

#[derive(Debug, Clone)]
pub struct System {
    /// Folder name (Batocera identifier).
    pub id: String,
    pub fullname: String,
    pub def: Option<Arc<SystemInfo>>,
    pub path: PathBuf,
    pub games: Vec<Game>,
    /// A virtual system (custom list or console group) whose games belong to real systems.
    pub collection: bool,
}

impl System {
    /// The system `game` really belongs to: its own origin inside groups and collections.
    pub fn owner<'a>(&'a self, game: &'a Game) -> Owner<'a> {
        match &game.origin {
            Some(o) => Owner { id: &o.id, def: o.def.as_ref() },
            None => Owner { id: &self.id, def: self.def.as_ref() },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortKey {
    Name,
    Manufacturer,
    ReleaseYear,
    HardwareType,
}

impl SortKey {
    pub const ALL: [SortKey; 4] =
        [SortKey::Name, SortKey::Manufacturer, SortKey::ReleaseYear, SortKey::HardwareType];

    pub fn label(self) -> &'static str {
        match self {
            SortKey::Name => "Name",
            SortKey::Manufacturer => "Manufacturer",
            SortKey::ReleaseYear => "Year",
            SortKey::HardwareType => "Type",
        }
    }
}

/// Sorts systems EmulationStation-style; ties are always broken by name.
pub fn sort_systems(systems: &mut [System], key: SortKey) {
    systems.sort_by(|a, b| {
        let primary = match key {
            SortKey::Name => std::cmp::Ordering::Equal,
            SortKey::Manufacturer => manufacturer(a).cmp(manufacturer(b)),
            SortKey::ReleaseYear => year(a).cmp(&year(b)),
            SortKey::HardwareType => hw(a).cmp(&hw(b)),
        };
        primary.then_with(|| a.fullname.to_lowercase().cmp(&b.fullname.to_lowercase()))
    });
}

fn manufacturer(s: &System) -> &str {
    s.def.as_ref().map_or("zzz", |d| d.manufacturer.as_str())
}
fn year(s: &System) -> u16 {
    s.def.as_ref().map_or(u16::MAX, |d| d.release_year)
}
fn hw(s: &System) -> u8 {
    s.def.as_ref().map_or(u8::MAX, |d| d.hw as u8)
}

const SKIP_DIRS: &[&str] = &["images", "media", "videos", "manuals", "downloaded_images", "downloaded_media"];
const NON_ROM_EXT: &[&str] = &[
    "xml", "txt", "png", "jpg", "jpeg", "gif", "mp4", "pdf", "srm", "sav", "state", "cfg", "ini", "nfo", "db",
];

fn is_rom(path: &Path, def: Option<&SystemInfo>) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase) else {
        return false;
    };
    match def {
        Some(d) => matches!(ext.as_str(), "zip" | "7z") || d.extensions.contains(&ext),
        None => !NON_ROM_EXT.contains(&ext.as_str()),
    }
}

fn collect_files(dir: &Path, def: Option<&SystemInfo>, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for entry in rd.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        let is_dir = match entry.file_type() {
            Ok(t) if t.is_symlink() => path.is_dir(),
            Ok(t) => t.is_dir(),
            Err(_) => false,
        };
        if is_dir {
            if !SKIP_DIRS.contains(&name.to_ascii_lowercase().as_str()) {
                collect_files(&path, def, out);
            }
        } else if is_rom(&path, def) {
            out.push(path);
        }
    }
}

fn load_gamelist(dir: &Path) -> HashMap<PathBuf, GameEntry> {
    let Ok(xml) = std::fs::read_to_string(dir.join("gamelist.xml")) else {
        return HashMap::new();
    };
    match parse_gamelist(&xml) {
        Ok(entries) => entries
            .into_iter()
            .map(|e| (dir.join(e.path.trim_start_matches("./")), e))
            .collect(),
        Err(err) => {
            eprintln!("invalid gamelist.xml in {}: {err}", dir.display());
            HashMap::new()
        }
    }
}

fn resolve(base: &Path, rel: &str) -> PathBuf {
    let p = Path::new(rel);
    if p.is_absolute() { p.to_path_buf() } else { base.join(rel.trim_start_matches("./")) }
}

/// File names in `<system>/images`, read once (a per-file stat
/// is very slow on NTFS/FUSE disks).
fn list_images(system: &Path) -> HashSet<String> {
    std::fs::read_dir(system.join("images"))
        .map(|rd| rd.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect())
        .unwrap_or_default()
}

pub fn scan_system(path: &Path, catalog: &SystemCatalog) -> Option<System> {
    let id = path.file_name()?.to_string_lossy().into_owned();
    scan_system_as(path, id, catalog)
}

/// Scans the folder `path` as the system `id` (its folder name is not the id when Retrobox
/// gives the system a `path` of its own).
pub fn scan_system_as(path: &Path, id: String, catalog: &SystemCatalog) -> Option<System> {
    let def = catalog.get(&id);
    let mut files = Vec::new();
    collect_files(path, def.as_deref(), &mut files);
    let mut meta = load_gamelist(path);
    let images = list_images(path);

    let mut games: Vec<Game> = files
        .into_iter()
        .filter_map(|file| {
            let entry = meta.remove(&file);
            if entry.as_ref().is_some_and(|e| e.hidden) {
                return None;
            }
            let name = entry
                .as_ref()
                .and_then(|e| e.name.clone())
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| file.file_stem().unwrap_or_default().to_string_lossy().into_owned());
            let media = |tag: Option<&String>, suffixes: &[&str]| -> Option<PathBuf> {
                if let Some(rel) = tag.filter(|t| !t.is_empty()) {
                    return Some(resolve(path, rel));
                }
                let stem = file.file_stem()?.to_string_lossy().into_owned();
                suffixes.iter().find_map(|suf| {
                    // Batocera convention: images/<rom>-image.png, -thumb.png, -marquee.png
                    ["png", "jpg", "jpeg"].iter().find_map(|ext| {
                        let f = format!("{stem}-{suf}.{ext}");
                        images.contains(&f).then(|| path.join("images").join(f))
                    })
                })
            };
            let image = media(entry.as_ref().and_then(|e| e.image.as_ref()), &["image", "thumb"]);
            let thumbnail = media(entry.as_ref().and_then(|e| e.thumbnail.as_ref()), &["thumb", "image"]);
            let marquee = media(entry.as_ref().and_then(|e| e.marquee.as_ref()), &["marquee"]);
            let favorite = entry.as_ref().is_some_and(|e| e.favorite);
            Some(Game { name, path: file, image, thumbnail, marquee, favorite, meta: entry, origin: None })
        })
        .collect();
    games.sort_by_key(|g| g.name.to_lowercase());

    Some(System {
        fullname: def.as_ref().map_or_else(|| id.clone(), |d| d.fullname.clone()),
        id,
        def,
        path: path.to_path_buf(),
        games,
        collection: false,
    })
}

/// Scans `roms_dir`; returns the systems (even empty ones) sorted by name.
pub fn scan_roms(roms_dir: &Path, catalog: &SystemCatalog) -> std::io::Result<Vec<System>> {
    scan_roms_with(Some(roms_dir), catalog, &[], false)
}

/// Like [`scan_roms`] (`roms_dir` may be `None`), plus systems whose folder is elsewhere: `elsewhere` holds their `(id, folder)`,
/// and the folder of the same name under `roms_dir` is then not read. With `known_only` (Retrobox's
/// catalog in use) only the folders named after a system of the catalog are systems: any other
/// folder (`1G1R`, helper directories…) is not one.
pub fn scan_roms_with(roms_dir: Option<&Path>, catalog: &SystemCatalog, elsewhere: &[(String, PathBuf)], known_only: bool) -> std::io::Result<Vec<System>> {
    // Without a ROMs folder every system has its own, given by `elsewhere`.
    let listed = match roms_dir {
        Some(dir) => std::fs::read_dir(dir)?.flatten().collect(),
        None => Vec::new(),
    };
    let dirs: Vec<(String, PathBuf)> = listed
        .into_iter()
        .filter(|e| e.path().is_dir() && !e.file_name().to_string_lossy().starts_with('.'))
        .map(|e| (e.file_name().to_string_lossy().into_owned(), e.path()))
        .filter(|(name, _)| !elsewhere.iter().any(|(id, _)| id == name))
        .filter(|(name, _)| !known_only || catalog.get(name).is_some())
        .chain(elsewhere.iter().filter(|(_, d)| d.is_dir()).cloned())
        .collect();
    // Several worker threads: scanning is bound by disk latency.
    let workers = 8.min(dirs.len().max(1));
    let next = std::sync::atomic::AtomicUsize::new(0);
    let mut out: Vec<System> = std::thread::scope(|sc| {
        let handles: Vec<_> = (0..workers)
            .map(|_| {
                sc.spawn(|| {
                    let mut part = Vec::new();
                    loop {
                        let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        let Some((id, d)) = dirs.get(i) else { break };
                        part.extend(scan_system_as(d, id.clone(), catalog));
                    }
                    part
                })
            })
            .collect();
        handles.into_iter().flat_map(|h| h.join().unwrap_or_default()).collect()
    });
    sort_systems(&mut out, SortKey::Name);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("retrolaunch-test-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn known_only_leaves_out_folders_the_catalog_does_not_declare() {
        let root = tmp("known-only");
        fs::create_dir_all(root.join("nes")).unwrap();
        fs::create_dir_all(root.join("aaa")).unwrap();
        let all = scan_roms_with(Some(&root), &SystemCatalog::builtin(), &[], false).unwrap();
        assert!(all.iter().any(|s| s.id == "aaa"));
        let known = scan_roms_with(Some(&root), &SystemCatalog::builtin(), &[], true).unwrap();
        assert_eq!(known.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), ["nes"]);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn without_a_roms_folder_each_system_is_scanned_from_its_own_path() {
        let root = tmp("own-paths");
        let (a, b) = (root.join("somewhere/nes-games"), root.join("else/snes"));
        fs::create_dir_all(&a).unwrap();
        fs::create_dir_all(&b).unwrap();
        fs::write(a.join("zelda.nes"), "").unwrap();
        let places = [("nes".to_string(), a), ("snes".to_string(), b)];
        let found = scan_roms_with(None, &SystemCatalog::builtin(), &places, true).unwrap();
        assert_eq!(found.iter().map(|s| (s.id.as_str(), s.games.len())).collect::<Vec<_>>(), [("nes", 1), ("snes", 0)]);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn scans_known_and_unknown_systems() {
        let root = tmp("scan");
        fs::create_dir_all(root.join("snes/images")).unwrap();
        fs::write(root.join("snes/Zelda.sfc"), "").unwrap();
        fs::write(root.join("snes/Mario.zip"), "").unwrap();
        fs::write(root.join("snes/readme.txt"), "").unwrap();
        fs::write(root.join("snes/images/x.png"), "").unwrap();
        fs::create_dir_all(root.join("rareplatform")).unwrap();
        fs::write(root.join("rareplatform/game.bin"), "").unwrap();

        let systems = scan_roms(&root, &SystemCatalog::builtin()).unwrap();
        let snes = systems.iter().find(|s| s.id == "snes").unwrap();
        assert_eq!(snes.fullname, "Super Nintendo");
        assert_eq!(snes.games.len(), 2);
        let rare = systems.iter().find(|s| s.id == "rareplatform").unwrap();
        assert!(rare.def.is_none());
        assert_eq!(rare.games.len(), 1);
        fs::remove_dir_all(root).ok();
    }

    #[test]
    fn gamelist_overrides_names_and_hides() {
        let root = tmp("gl");
        fs::create_dir_all(root.join("nes")).unwrap();
        fs::write(root.join("nes/smb.nes"), "").unwrap();
        fs::write(root.join("nes/secret.nes"), "").unwrap();
        fs::write(
            root.join("nes/gamelist.xml"),
            r#"<gameList>
              <game><path>./smb.nes</path><name>Super Mario Bros.</name></game>
              <game><path>./secret.nes</path><hidden>true</hidden></game>
              <game><path>./missing.nes</path><name>Fantasma</name></game>
            </gameList>"#,
        )
        .unwrap();
        let s = scan_system(&root.join("nes"), &SystemCatalog::builtin()).unwrap();
        assert_eq!(s.games.len(), 1);
        assert_eq!(s.games[0].name, "Super Mario Bros.");
        fs::remove_dir_all(root).ok();
    }

    #[test]
    fn sorts_by_year() {
        let mk = |id: &str| System {
            id: id.into(),
            fullname: id.into(),
            def: SystemCatalog::builtin().get(id),
            path: PathBuf::new(),
            games: vec![],
            collection: false,
        };
        let mut v = vec![mk("psx"), mk("nes"), mk("snes")];
        sort_systems(&mut v, SortKey::ReleaseYear);
        let ids: Vec<_> = v.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, ["nes", "snes", "psx"]);
    }
}
