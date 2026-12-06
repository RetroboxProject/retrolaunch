//! Finds the installed desktop applications and their icons (XDG data dirs).

use retrolaunch_core::apps::{parse_desktop, sort_apps, AppEntry};
use std::path::{Path, PathBuf};

/// The XDG data directories, user first: `$XDG_DATA_HOME`, then `$XDG_DATA_DIRS`.
pub fn data_dirs(env: impl Fn(&str) -> Option<String>) -> Vec<PathBuf> {
    let home = env("HOME").unwrap_or_default();
    let abs = |s: String| s.starts_with('/').then(|| PathBuf::from(s));
    let mut v: Vec<PathBuf> = Vec::new();
    v.extend(env("XDG_DATA_HOME").and_then(abs).or_else(|| (!home.is_empty()).then(|| PathBuf::from(&home).join(".local/share"))));
    let system = env("XDG_DATA_DIRS").filter(|s| !s.is_empty()).unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    v.extend(system.split(':').map(str::to_string).filter_map(abs));
    v
}

/// Lists the applications under `dirs/applications`, an id seen first (user
/// directory) hiding the same id in later ones, with icon files resolved.
pub fn discover(dirs: &[PathBuf], lang: &str) -> Vec<AppEntry> {
    let mut seen = std::collections::HashSet::new();
    let mut apps = Vec::new();
    for dir in dirs {
        let Ok(rd) = std::fs::read_dir(dir.join("applications")) else { continue };
        for e in rd.flatten() {
            let path = e.path();
            let Some(id) = path.file_name().and_then(|n| n.to_str()).and_then(|n| n.strip_suffix(".desktop")) else { continue };
            if !seen.insert(id.to_string()) {
                continue;
            }
            if let Some(mut app) = std::fs::read_to_string(&path).ok().and_then(|t| parse_desktop(id, &t, lang)) {
                app.icon_path = app.icon.as_deref().and_then(|i| resolve_icon(dirs, i));
                apps.push(app);
            }
        }
    }
    sort_apps(&mut apps);
    apps
}

/// Sizes tried, largest first: the card draws icons big. SVG is not supported yet.
const SIZES: [&str; 6] = ["256x256", "128x128", "96x96", "64x64", "48x48", "512x512"];

/// Finds a raster icon file for an `Icon=` value (absolute path or theme name).
pub fn resolve_icon(dirs: &[PathBuf], icon: &str) -> Option<PathBuf> {
    let is_raster = |p: &Path| p.extension().and_then(|e| e.to_str()).is_some_and(|e| matches!(e, "png" | "jpg" | "jpeg"));
    if icon.starts_with('/') {
        let p = PathBuf::from(icon);
        return (p.is_file() && is_raster(&p)).then_some(p);
    }
    if icon.is_empty() || icon.contains('/') {
        return None;
    }
    let name = format!("{icon}.png");
    let name = &name;
    dirs.iter()
        .flat_map(|d| SIZES.iter().map(move |s| d.join("icons/hicolor").join(s).join("apps").join(name)).chain([d.join("pixmaps").join(name)]))
        .find(|p| p.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("rl-apps-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn data_dirs_follow_the_xdg_spec() {
        let env = |k: &str| match k {
            "HOME" => Some("/home/u".to_string()),
            "XDG_DATA_DIRS" => Some("/opt/share:relative:/usr/share".to_string()),
            _ => None,
        };
        assert_eq!(data_dirs(env), [PathBuf::from("/home/u/.local/share"), "/opt/share".into(), "/usr/share".into()]);
    }

    #[test]
    fn discovers_sorts_and_lets_the_user_dir_win() {
        let (user, sys) = (tmp("user"), tmp("sys"));
        for d in [&user, &sys] {
            std::fs::create_dir_all(d.join("applications")).unwrap();
        }
        let w = |d: &Path, f: &str, body: &str| std::fs::write(d.join("applications").join(f), body).unwrap();
        w(&sys, "kodi.desktop", "[Desktop Entry]\nName=Kodi (system)\nExec=kodi\nIcon=kodi\n");
        w(&user, "kodi.desktop", "[Desktop Entry]\nName=Kodi\nExec=kodi\n");
        w(&sys, "a.desktop", "[Desktop Entry]\nName=Alpha\nExec=a\n");
        w(&sys, "hidden.desktop", "[Desktop Entry]\nName=H\nExec=h\nNoDisplay=true\n");
        w(&sys, "notes.txt", "x");
        let apps = discover(&[user.clone(), sys.clone()], "");
        let _ = std::fs::remove_dir_all(&user);
        let _ = std::fs::remove_dir_all(&sys);
        assert_eq!(apps.iter().map(|a| a.name.as_str()).collect::<Vec<_>>(), ["Alpha", "Kodi"]);
    }

    #[test]
    fn resolves_theme_icons_but_not_svg() {
        let d = tmp("icons");
        let dir = d.join("icons/hicolor/128x128/apps");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("kodi.png"), b"png").unwrap();
        std::fs::write(dir.join("vector.svg"), b"svg").unwrap();
        let dirs = [d.clone()];
        let found = resolve_icon(&dirs, "kodi");
        let svg = resolve_icon(&dirs, "vector");
        let abs = resolve_icon(&dirs, dir.join("vector.svg").to_str().unwrap_or(""));
        let _ = std::fs::remove_dir_all(&d);
        assert_eq!(found.as_deref().and_then(|p| p.file_name()).and_then(|n| n.to_str()), Some("kodi.png"));
        assert!(svg.is_none() && abs.is_none());
    }
}
