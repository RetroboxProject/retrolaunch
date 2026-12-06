//! Desktop applications: parsing freedesktop `.desktop` entries, expanding their
//! `Exec` line and sorting them for the Applications card. Finding the files and
//! icons on disk is the platform's job; this module only works on text.

use std::path::PathBuf;

/// An application the launcher can start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppEntry {
    /// File stem of the `.desktop` file (`org.mozilla.firefox`).
    pub id: String,
    pub name: String,
    /// Program and arguments, field codes already removed.
    pub argv: Vec<String>,
    /// Icon name or absolute path, as written in the file.
    pub icon: Option<String>,
    /// `StartupWMClass`: what the app's window reports as its class / app id.
    pub wm_class: Option<String>,
    /// Resolved icon file (filled in by the platform).
    pub icon_path: Option<PathBuf>,
}

impl AppEntry {
    /// Names under which this app's windows may appear, most specific first:
    /// the declared `StartupWMClass`, the desktop id, then the program name.
    pub fn window_names(&self) -> Vec<String> {
        let program = self.argv.first().and_then(|p| p.rsplit('/').next()).map(str::to_string);
        self.wm_class.iter().cloned().chain([self.id.clone()]).chain(program).collect()
    }

    /// Does a window with this class / app id belong to the app?
    pub fn owns(&self, class: &str) -> bool {
        !class.is_empty() && self.window_names().iter().any(|n| n.eq_ignore_ascii_case(class))
    }
}

/// Parses one `.desktop` file. `lang` is the locale (`es_ES.UTF-8`) used to pick
/// a translated `Name`. Returns `None` for entries that must not be listed
/// (hidden, not an application, terminal-only, no command).
pub fn parse_desktop(id: &str, text: &str, lang: &str) -> Option<AppEntry> {
    let mut in_entry = false;
    let (mut name, mut localized, mut exec, mut icon, mut class) = (None, None, None, None, None);
    let (mut kind, mut hidden, mut terminal) = (None, false, false);
    let keys = locale_keys(lang);
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            in_entry = line == "[Desktop Entry]";
            continue;
        }
        let Some((k, v)) = line.split_once('=').filter(|_| in_entry) else { continue };
        let (k, v) = (k.trim(), v.trim());
        match k {
            "Name" => name = Some(v.to_string()),
            "Exec" => exec = Some(v.to_string()),
            "Icon" => icon = Some(v.to_string()),
            "StartupWMClass" => class = Some(v.to_string()),
            "Type" => kind = Some(v.to_string()),
            "NoDisplay" | "Hidden" => hidden |= v == "true",
            "Terminal" => terminal = v == "true",
            _ => {
                if let Some(loc) = k.strip_prefix("Name[").and_then(|r| r.strip_suffix(']')) {
                    // The most specific locale (earliest in `keys`) wins.
                    let rank = keys.iter().position(|x| x == loc);
                    if rank.is_some() && (localized.as_ref().is_none_or(|(r, _)| rank < Some(*r))) {
                        localized = rank.map(|r| (r, v.to_string()));
                    }
                }
            }
        }
    }
    if hidden || terminal || kind.as_deref().is_some_and(|t| t != "Application") {
        return None;
    }
    let argv = split_exec(&exec?, name.as_deref().unwrap_or(id), icon.as_deref());
    if argv.is_empty() {
        return None;
    }
    let name = localized.map(|(_, n)| n).or(name).filter(|n| !n.is_empty())?;
    Some(AppEntry { id: id.to_string(), name, argv, icon: icon.filter(|i| !i.is_empty()), wm_class: class.filter(|c| !c.is_empty()), icon_path: None })
}

/// `es_ES.UTF-8` → `es_ES`, `es`.
fn locale_keys(lang: &str) -> Vec<String> {
    let base = lang.split(['.', '@']).next().unwrap_or("");
    let mut v = Vec::new();
    if !base.is_empty() {
        v.push(base.to_string());
        if let Some((l, _)) = base.split_once('_') {
            v.push(l.to_string());
        }
    }
    v
}

/// Splits an `Exec` value like a shell would (quotes, backslashes) and drops
/// the field codes that stand for files or URLs, which the launcher never has.
pub fn split_exec(exec: &str, name: &str, icon: Option<&str>) -> Vec<String> {
    let mut args: Vec<String> = Vec::new();
    let (mut cur, mut quoted, mut any) = (String::new(), false, false);
    let mut chars = exec.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '"' => {
                quoted = !quoted;
                any = true;
            }
            '\\' if quoted => {
                if let Some(n) = chars.next() {
                    cur.push(n);
                }
            }
            c if c.is_whitespace() && !quoted => {
                if any || !cur.is_empty() {
                    args.push(std::mem::take(&mut cur));
                    any = false;
                }
            }
            c => cur.push(c),
        }
    }
    if any || !cur.is_empty() {
        args.push(cur);
    }
    let mut out = Vec::new();
    for a in args {
        match a.as_str() {
            "%f" | "%F" | "%u" | "%U" | "%d" | "%D" | "%n" | "%N" | "%v" | "%m" | "%k" => {}
            "%i" => {
                if let Some(i) = icon {
                    out.extend(["--icon".to_string(), i.to_string()]);
                }
            }
            "%c" => out.push(name.to_string()),
            _ => out.push(a.replace("%%", "%")),
        }
    }
    out
}

/// Sorts alphabetically (case-insensitive) and keeps one entry per id.
pub fn sort_apps(apps: &mut Vec<AppEntry>) {
    apps.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()).then_with(|| a.id.cmp(&b.id)));
    apps.dedup_by(|a, b| a.id == b.id);
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIREFOX: &str = "[Desktop Entry]\nType=Application\nName=Firefox\nName[es]=Navegador Firefox\nName[es_ES]=Firefox (España)\nExec=/usr/bin/firefox %u\nIcon=firefox\nStartupWMClass=firefox-esr\nCategories=Network;\n\n[Desktop Action new-window]\nName=New Window\nExec=firefox --new-window\n";

    #[test]
    fn parses_the_main_group_only() {
        let a = parse_desktop("firefox", FIREFOX, "C").unwrap();
        assert_eq!(a.name, "Firefox");
        assert_eq!(a.argv, ["/usr/bin/firefox"]);
        assert_eq!(a.icon.as_deref(), Some("firefox"));
        assert_eq!(a.wm_class.as_deref(), Some("firefox-esr"));
    }

    #[test]
    fn picks_the_most_specific_translation() {
        assert_eq!(parse_desktop("f", FIREFOX, "es_ES.UTF-8").unwrap().name, "Firefox (España)");
        assert_eq!(parse_desktop("f", FIREFOX, "es_MX.UTF-8").unwrap().name, "Navegador Firefox");
        assert_eq!(parse_desktop("f", FIREFOX, "").unwrap().name, "Firefox");
    }

    #[test]
    fn hides_what_should_not_be_listed() {
        let base = "[Desktop Entry]\nName=X\nExec=x\n";
        assert!(parse_desktop("x", base, "").is_some());
        for extra in ["NoDisplay=true", "Hidden=true", "Terminal=true", "Type=Link"] {
            assert!(parse_desktop("x", &format!("{base}{extra}\n"), "").is_none(), "{extra}");
        }
        assert!(parse_desktop("x", "[Desktop Entry]\nName=X\n", "").is_none(), "no Exec");
    }

    #[test]
    fn exec_drops_field_codes_and_honours_quotes() {
        assert_eq!(split_exec("env FOO=1 app --flag %U", "n", None), ["env", "FOO=1", "app", "--flag"]);
        assert_eq!(split_exec(r#""/opt/My App/run" --title "a b" 100%%"#, "n", None), ["/opt/My App/run", "--title", "a b", "100%"]);
        assert_eq!(split_exec("app %i %c", "Name", Some("ico")), ["app", "--icon", "ico", "Name"]);
        assert_eq!(split_exec(r#"sh -c "echo \"hi\"""#, "n", None), ["sh", "-c", "echo \"hi\""]);
    }

    #[test]
    fn windows_are_matched_by_class_id_or_program_case_insensitively() {
        let a = parse_desktop("org.gnome.Calc", "[Desktop Entry]\nName=Calc\nExec=/usr/bin/gnome-calculator\nStartupWMClass=Gnome-calculator\n", "").unwrap();
        assert!(a.owns("gnome-calculator"));
        assert!(a.owns("org.gnome.calc"));
        assert!(!a.owns("firefox"));
        assert!(!a.owns(""));
    }

    #[test]
    fn sorting_is_case_insensitive_and_unique() {
        let mk = |id: &str, n: &str| AppEntry { id: id.into(), name: n.into(), argv: vec!["x".into()], icon: None, wm_class: None, icon_path: None };
        let mut v = vec![mk("b", "banana"), mk("a", "Apple"), mk("a", "Apple")];
        sort_apps(&mut v);
        assert_eq!(v.iter().map(|a| a.id.as_str()).collect::<Vec<_>>(), ["a", "b"]);
    }
}
