//! Layered configuration files: every config file `NAME` may be extended by
//! drop-in files in `NAME.d/`, read in file-name order after it (so
//! `config.toml.d/10-paths.toml` overrides `config.toml`). Same convention as
//! Retrobox's `retrobox.ini.d`, used by every file the launcher reads.

use std::path::{Path, PathBuf};

/// The drop-in directory of `base` (`config.toml` → `config.toml.d`).
pub fn dropin_dir(base: &Path) -> PathBuf {
    let mut name = base.file_name().map(std::ffi::OsString::from).unwrap_or_default();
    name.push(".d");
    base.with_file_name(name)
}

/// Drop-in files of `base` with extension `ext`, sorted by file name.
/// Hidden files and other extensions are ignored; a missing directory is empty.
pub fn dropins(base: &Path, ext: &str) -> Vec<PathBuf> {
    let Ok(rd) = std::fs::read_dir(dropin_dir(base)) else { return Vec::new() };
    let mut files: Vec<PathBuf> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file() && p.extension().is_some_and(|e| e == ext))
        .filter(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| !n.starts_with('.')))
        .collect();
    files.sort();
    files
}

/// Recursively merges `over` into `base`: tables merge key by key, anything
/// else replaces.
pub fn merge_tables(base: &mut toml::Table, over: toml::Table) {
    for (k, v) in over {
        match (base.get_mut(&k), v) {
            (Some(toml::Value::Table(b)), toml::Value::Table(o)) => merge_tables(b, o),
            (_, v) => {
                base.insert(k, v);
            }
        }
    }
}

/// Applies to `file` only what changed between `old` and `new` (two views of
/// the *merged* config), so values that come from drop-ins are never copied
/// into the base file when the launcher saves.
pub fn apply_changes(file: &mut toml::Table, old: &toml::Table, new: &toml::Table) {
    for (k, nv) in new {
        match (old.get(k), nv) {
            (Some(toml::Value::Table(o)), toml::Value::Table(n)) => {
                let mut sub = match file.remove(k) {
                    Some(toml::Value::Table(t)) => t,
                    _ => toml::Table::new(),
                };
                apply_changes(&mut sub, o, n);
                if !sub.is_empty() {
                    file.insert(k.clone(), toml::Value::Table(sub));
                }
            }
            (Some(ov), nv) if ov == nv => {}
            (_, nv) => {
                file.insert(k.clone(), nv.clone());
            }
        }
    }
    for k in old.keys().filter(|k| !new.contains_key(*k)) {
        file.remove(k);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tbl(s: &str) -> toml::Table {
        s.parse().unwrap_or_default()
    }

    #[test]
    fn dropin_dir_appends_d() {
        assert_eq!(dropin_dir(Path::new("/c/config.toml")), PathBuf::from("/c/config.toml.d"));
        assert_eq!(dropin_dir(Path::new("es_input.cfg")), PathBuf::from("es_input.cfg.d"));
    }

    #[test]
    fn dropins_are_sorted_filtered_and_optional() {
        let d = std::env::temp_dir().join(format!("rl-layers-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let base = d.join("config.toml");
        assert!(dropins(&base, "toml").is_empty(), "no directory");
        std::fs::create_dir_all(dropin_dir(&base)).unwrap();
        for f in ["20-b.toml", "10-a.toml", ".hidden.toml", "notes.txt"] {
            std::fs::write(dropin_dir(&base).join(f), "").unwrap();
        }
        let names: Vec<String> = dropins(&base, "toml").iter().filter_map(|p| p.file_name()?.to_str().map(String::from)).collect();
        let _ = std::fs::remove_dir_all(&d);
        assert_eq!(names, ["10-a.toml", "20-b.toml"]);
    }

    #[test]
    fn tables_merge_deeply() {
        let mut a = tbl("x = 1\n[t]\na = 1\nb = 2\n");
        merge_tables(&mut a, tbl("x = 2\n[t]\nb = 3\nc = 4\n"));
        assert_eq!(a, tbl("x = 2\n[t]\na = 1\nb = 3\nc = 4\n"));
    }

    #[test]
    fn saving_writes_only_what_changed() {
        let old = tbl("theme = \"dark\"\n[paths]\nshaders = \"/from/dropin\"\nroms = \"/r\"\n");
        let new = tbl("theme = \"light\"\n[paths]\nshaders = \"/from/dropin\"\nroms = \"/r\"\n");
        let mut file = tbl("roms_comment = 1\n[paths]\nroms = \"/r\"\n");
        apply_changes(&mut file, &old, &new);
        assert_eq!(file, tbl("roms_comment = 1\ntheme = \"light\"\n[paths]\nroms = \"/r\"\n"));
        // A key removed from the merged view is removed from the file.
        let mut file = tbl("a = 1\nb = 2\n");
        apply_changes(&mut file, &tbl("a = 1\nb = 2\n"), &tbl("a = 1\n"));
        assert_eq!(file, tbl("a = 1\n"));
    }
}
