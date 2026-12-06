//! Windows of other applications, so a second request for an app that is
//! already open brings it forward instead of starting another copy, and a
//! request for a different app can offer to close the open one first.

use crate::apps::AppEntry;

/// A top-level window of another program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Window {
    /// Backend identifier (X11 window id, Wayland toplevel app id…).
    pub id: String,
    /// WM class (X11) or app id (Wayland).
    pub class: String,
    pub title: String,
}

/// What to do about a request to open application `wanted`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision {
    /// Nothing relevant is open: start it.
    Launch,
    /// It is already open: bring this window to the front.
    Focus(Window),
    /// A different application is open: offer to close it and open the new one.
    AskReplace { running: usize, window: Window },
}

/// The open application, if any. `launched` (the id of the app the launcher
/// started last) takes precedence when several known apps have windows.
pub fn running_app<'a>(apps: &[AppEntry], windows: &'a [Window], launched: Option<&str>) -> Option<(usize, &'a Window)> {
    let find = |i: usize| windows.iter().find(|w| apps[i].owns(&w.class)).map(|w| (i, w));
    let first = launched.and_then(|id| apps.iter().position(|a| a.id == id)).and_then(find);
    first.or_else(|| (0..apps.len()).find_map(find))
}

/// Decides what a request to open `wanted` should do given the open windows.
pub fn decide(apps: &[AppEntry], wanted: usize, windows: &[Window], launched: Option<&str>) -> Decision {
    match running_app(apps, windows, launched) {
        None => Decision::Launch,
        Some((i, w)) if i == wanted => Decision::Focus(w.clone()),
        Some((i, w)) => Decision::AskReplace { running: i, window: w.clone() },
    }
}

/// Lists, raises and closes windows (X11: `wmctrl`; wlroots compositors such as
/// labwc: `wlrctl`; Android/Switch: not applicable).
pub trait WindowService: Send + Sync {
    fn list(&self) -> super::ServiceResult<Vec<Window>>;
    /// Brings the window to the front and gives it focus.
    fn activate(&self, window: &Window) -> super::ServiceResult<()>;
    /// Asks the window to close (like its close button).
    fn close(&self, window: &Window) -> super::ServiceResult<()>;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::apps::parse_desktop;

    fn apps() -> Vec<AppEntry> {
        let mk = |id: &str, extra: &str| parse_desktop(id, &format!("[Desktop Entry]\nName={id}\nExec={id}\n{extra}"), "").unwrap();
        vec![mk("firefox", "StartupWMClass=firefox-esr\n"), mk("kodi", ""), mk("mpv", "")]
    }

    fn win(class: &str) -> Window {
        Window { id: format!("id-{class}"), class: class.into(), title: String::new() }
    }

    #[test]
    fn nothing_open_launches() {
        assert_eq!(decide(&apps(), 1, &[win("retrolaunch"), win("xterm")], None), Decision::Launch);
    }

    #[test]
    fn the_same_app_is_brought_forward() {
        let w = [win("Kodi")];
        assert_eq!(decide(&apps(), 1, &w, None), Decision::Focus(w[0].clone()));
    }

    #[test]
    fn a_different_app_asks_to_replace() {
        let w = [win("firefox-esr")];
        assert_eq!(decide(&apps(), 1, &w, None), Decision::AskReplace { running: 0, window: w[0].clone() });
    }

    #[test]
    fn the_app_the_launcher_started_wins_when_several_are_open() {
        let w = [win("firefox-esr"), win("mpv")];
        assert_eq!(running_app(&apps(), &w, Some("mpv")).map(|r| r.0), Some(2));
        assert_eq!(running_app(&apps(), &w, None).map(|r| r.0), Some(0));
    }
}
