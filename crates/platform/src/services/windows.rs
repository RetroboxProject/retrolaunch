//! Window listing for lightweight desktops with no panel of their own: `wmctrl`
//! on X11 window managers (Openbox…) and `wlrctl` on wlroots compositors (labwc…).

use super::runner::{Runner, QUICK};
use retrolaunch_core::services::windows::Window;
use retrolaunch_core::services::{ServiceError, ServiceResult, WindowService};
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// `wmctrl -lx`: `0x04000003  0 instance.Class  host  Title`.
    Wmctrl,
    /// `wlrctl toplevel list`: `app_id: Title`.
    Wlrctl,
}

pub struct Windows {
    run: Arc<dyn Runner>,
    kind: Kind,
}

impl Windows {
    /// `wlrctl` when the compositor supports it (it fails elsewhere), else `wmctrl`.
    pub fn detect(run: Arc<dyn Runner>) -> Option<Self> {
        let kind = if run.ok("wlrctl", &["toplevel", "list"], QUICK).is_ok() {
            Kind::Wlrctl
        } else if run.ok("wmctrl", &["-m"], QUICK).is_ok() {
            Kind::Wmctrl
        } else {
            return None;
        };
        Some(Self { run, kind })
    }
}

/// Parses `wmctrl -lx`, skipping the desktop itself (workspace `-1`).
pub fn parse_wmctrl(out: &str) -> Vec<Window> {
    out.lines()
        .filter_map(|line| {
            let mut f = line.split_whitespace();
            let (id, desktop, class) = (f.next()?, f.next()?, f.next()?);
            if desktop == "-1" || !id.starts_with("0x") {
                return None;
            }
            let _host = f.next()?;
            // `instance.Class`: the part after the first dot is the class.
            let class = class.split_once('.').map_or(class, |(_, c)| c);
            Some(Window { id: id.to_string(), class: class.to_string(), title: f.collect::<Vec<_>>().join(" ") })
        })
        .collect()
}

/// Parses `wlrctl toplevel list`.
pub fn parse_wlrctl(out: &str) -> Vec<Window> {
    out.lines()
        .filter_map(|line| {
            let (app, title) = line.split_once(": ")?;
            let app = app.trim();
            (!app.is_empty()).then(|| Window { id: app.to_string(), class: app.to_string(), title: title.trim().to_string() })
        })
        .collect()
}

/// A window id goes onto a command line: only what the backends produce.
fn valid(id: &str) -> bool {
    !id.is_empty() && !id.starts_with('-') && id.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
}

impl Windows {
    fn act(&self, w: &Window, verb: &str) -> ServiceResult<()> {
        if !valid(&w.id) {
            return Err(ServiceError::Failed("invalid window".into()));
        }
        match self.kind {
            Kind::Wmctrl => {
                let flag = if verb == "focus" { "-ia" } else { "-ic" };
                self.run.ok("wmctrl", &[flag, &w.id], QUICK).map(|_| ())
            }
            Kind::Wlrctl => {
                let target = format!("app_id:{}", w.id);
                self.run.ok("wlrctl", &["toplevel", verb, &target], QUICK).map(|_| ())
            }
        }
    }
}

impl WindowService for Windows {
    fn list(&self) -> ServiceResult<Vec<Window>> {
        Ok(match self.kind {
            Kind::Wmctrl => parse_wmctrl(&self.run.ok("wmctrl", &["-lx"], QUICK)?.stdout),
            Kind::Wlrctl => parse_wlrctl(&self.run.ok("wlrctl", &["toplevel", "list"], QUICK)?.stdout),
        })
    }

    fn activate(&self, window: &Window) -> ServiceResult<()> {
        self.act(window, "focus")
    }

    fn close(&self, window: &Window) -> ServiceResult<()> {
        self.act(window, "close")
    }
}

#[cfg(test)]
mod tests {
    use super::super::runner::fake::FakeRunner;
    use super::*;

    const WMCTRL: &str = "0x01c00003 -1 N/A.N/A host Desktop\n0x04200007  0 Navigator.firefox-esr host Mozilla Firefox\n0x04400010  1 kodi.Kodi host Kodi\n";

    #[test]
    fn wmctrl_lists_windows_by_class_without_the_desktop() {
        let w = parse_wmctrl(WMCTRL);
        assert_eq!(w.len(), 2);
        assert_eq!((w[0].id.as_str(), w[0].class.as_str(), w[0].title.as_str()), ("0x04200007", "firefox-esr", "Mozilla Firefox"));
        assert_eq!(w[1].class, "Kodi");
    }

    #[test]
    fn wlrctl_lists_app_ids() {
        let w = parse_wlrctl("firefox: Mozilla Firefox\nkodi: Kodi: Home\nbroken line\n");
        assert_eq!(w.iter().map(|x| x.class.as_str()).collect::<Vec<_>>(), ["firefox", "kodi"]);
        assert_eq!(w[1].title, "Kodi: Home");
    }

    #[test]
    fn detect_prefers_wlrctl_then_wmctrl() {
        let both = Arc::new(FakeRunner::default().with("wlrctl", true, "").with("wmctrl", true, ""));
        assert_eq!(Windows::detect(both).map(|w| w.kind), Some(Kind::Wlrctl));
        let x11 = Arc::new(FakeRunner::default().with("wmctrl", true, ""));
        assert_eq!(Windows::detect(x11).map(|w| w.kind), Some(Kind::Wmctrl));
        assert!(Windows::detect(Arc::new(FakeRunner::default())).is_none());
    }

    #[test]
    fn activate_and_close_use_the_right_command() {
        let run = Arc::new(FakeRunner::default().with("wmctrl", true, ""));
        let w = Windows { run: run.clone(), kind: Kind::Wmctrl };
        let win = Window { id: "0x04200007".into(), class: "x".into(), title: String::new() };
        w.activate(&win).unwrap();
        w.close(&win).unwrap();
        assert_eq!(run.calls(), ["wmctrl -ia 0x04200007", "wmctrl -ic 0x04200007"]);
        let run = Arc::new(FakeRunner::default().with("wlrctl", true, ""));
        let w = Windows { run: run.clone(), kind: Kind::Wlrctl };
        w.activate(&Window { id: "kodi".into(), class: "kodi".into(), title: String::new() }).unwrap();
        assert_eq!(run.calls(), ["wlrctl toplevel focus app_id:kodi"]);
    }

    #[test]
    fn hostile_ids_are_rejected() {
        let w = Windows { run: Arc::new(FakeRunner::default()), kind: Kind::Wmctrl };
        let bad = Window { id: "-x; rm".into(), class: String::new(), title: String::new() };
        assert!(w.close(&bad).is_err());
    }
}
