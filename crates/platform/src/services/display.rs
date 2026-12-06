//! Display backends: `wlr-randr` on wlroots Wayland compositors, `xrandr` otherwise.

use super::runner::{Runner, QUICK};
use retrolaunch_core::services::display::{self, DisplayState};
use retrolaunch_core::services::{DisplayService, ServiceError, ServiceResult};
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Wlr,
    X11,
}

pub struct Display {
    run: Arc<dyn Runner>,
    kind: Kind,
}

impl Display {
    /// `wlr-randr` when it works (it fails on compositors without the protocol),
    /// else `xrandr`.
    pub fn detect(run: Arc<dyn Runner>) -> Option<Self> {
        let kind = if run.ok("wlr-randr", &[], QUICK).is_ok() {
            Kind::Wlr
        } else if run.ok("xrandr", &["--query"], QUICK).is_ok_and(|o| !display::parse_xrandr(&o.stdout).is_empty()) {
            Kind::X11
        } else {
            return None;
        };
        Some(Self { run, kind })
    }
}

fn valid_output(name: &str) -> bool {
    !name.is_empty() && !name.starts_with('-') && name.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
}

impl DisplayService for Display {
    fn state(&self) -> ServiceResult<DisplayState> {
        let outputs = match self.kind {
            Kind::Wlr => display::parse_wlr_randr(&self.run.ok("wlr-randr", &[], QUICK)?.stdout),
            Kind::X11 => display::parse_xrandr(&self.run.ok("xrandr", &["--query"], QUICK)?.stdout),
        };
        Ok(DisplayState { outputs })
    }

    fn apply(&self, output: &str, mode: &str) -> ServiceResult<()> {
        let (w, h, hz) = display::parse_mode_id(mode).ok_or_else(|| ServiceError::Failed("invalid video mode".into()))?;
        if !valid_output(output) {
            return Err(ServiceError::Failed("invalid output name".into()));
        }
        match self.kind {
            Kind::Wlr => self.run.ok("wlr-randr", &["--output", output, "--on", "--mode", &format!("{w}x{h}@{hz:.3}Hz")], QUICK),
            Kind::X11 => self.run.ok("xrandr", &["--output", output, "--mode", &format!("{w}x{h}"), "--rate", &format!("{hz:.2}"), "--primary"], QUICK),
        }
        .map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::super::runner::fake::FakeRunner;
    use super::*;

    #[test]
    fn x11_apply_builds_the_command() {
        let r = Arc::new(FakeRunner::default().with("xrandr", true, ""));
        let d = Display { run: r.clone(), kind: Kind::X11 };
        assert!(d.apply("HDMI-A-1", "1920x1080@60.00").is_ok());
        assert_eq!(r.calls(), ["xrandr --output HDMI-A-1 --mode 1920x1080 --rate 60.00 --primary"]);
    }

    #[test]
    fn wlr_apply_builds_the_command() {
        let r = Arc::new(FakeRunner::default().with("wlr-randr", true, ""));
        let d = Display { run: r.clone(), kind: Kind::Wlr };
        assert!(d.apply("DP-1", "1280x720@59.94").is_ok());
        assert_eq!(r.calls(), ["wlr-randr --output DP-1 --on --mode 1280x720@59.940Hz"]);
    }

    #[test]
    fn rejects_bad_input() {
        let d = Display { run: Arc::new(FakeRunner::default()), kind: Kind::X11 };
        assert!(d.apply("--version", "1920x1080@60").is_err());
        assert!(d.apply("DP-1", "garbage").is_err());
    }

    #[test]
    fn detect_needs_connected_outputs() {
        let none = Arc::new(FakeRunner::default().with("xrandr", true, "Screen 0: minimum 16 x 16\n"));
        assert!(Display::detect(none).is_none());
        let ok = Arc::new(FakeRunner::default().with("xrandr", true, "HDMI-1 connected primary 1x1+0+0\n   800x600 60.00*+\n"));
        assert!(matches!(Display::detect(ok), Some(Display { kind: Kind::X11, .. })));
    }
}
