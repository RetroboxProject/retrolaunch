use retrolaunch_core::platform::{AppDirs, Platform, PowerAction};
use crate::services::SystemRunner;
use retrolaunch_core::services::Services;
use std::io;
use std::sync::Arc;
use std::path::PathBuf;
use std::process::Command;

const APP: &str = "retrolaunch";

pub struct LinuxPlatform;

/// Resolves XDG paths. `env` is injected so it can be tested.
pub fn xdg_dirs(env: impl Fn(&str) -> Option<String>) -> AppDirs {
    let home = env("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/tmp"));
    let pick = |var: &str, fallback: &str| {
        env(var)
            .filter(|v| v.starts_with('/')) // the XDG spec requires absolute paths
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(fallback))
            .join(APP)
    };
    AppDirs {
        config: pick("XDG_CONFIG_HOME", ".config"),
        data: pick("XDG_DATA_HOME", ".local/share"),
        cache: pick("XDG_CACHE_HOME", ".cache"),
    }
}

impl Platform for LinuxPlatform {
    fn dirs(&self) -> AppDirs {
        xdg_dirs(|k| std::env::var(k).ok())
    }

    fn power_actions(&self) -> Vec<PowerAction> {
        vec![PowerAction::Suspend, PowerAction::Reboot, PowerAction::Shutdown]
    }

    fn run_power(&self, action: PowerAction) -> io::Result<()> {
        let verb = match action {
            PowerAction::Shutdown => "poweroff",
            PowerAction::Reboot => "reboot",
            PowerAction::Suspend => "suspend",
        };
        Command::new("systemctl").arg(verb).spawn().map(|_| ())
    }

    fn retrobox_available(&self) -> bool {
        retrolaunch_core::retrobox::Install::discover().is_some()
    }

    fn services(&self) -> Services {
        crate::services::detect(Arc::new(SystemRunner), self.dirs().cache)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn env(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let m: HashMap<String, String> = pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        move |k| m.get(k).cloned()
    }

    #[test]
    fn falls_back_to_home() {
        let d = xdg_dirs(env(&[("HOME", "/home/u")]));
        assert_eq!(d.config, PathBuf::from("/home/u/.config/retrolaunch"));
        assert_eq!(d.data, PathBuf::from("/home/u/.local/share/retrolaunch"));
        assert_eq!(d.cache, PathBuf::from("/home/u/.cache/retrolaunch"));
    }

    #[test]
    fn honours_xdg_and_ignores_relative() {
        let d = xdg_dirs(env(&[("HOME", "/h"), ("XDG_CONFIG_HOME", "/x/cfg"), ("XDG_DATA_HOME", "rel")]));
        assert_eq!(d.config, PathBuf::from("/x/cfg/retrolaunch"));
        assert_eq!(d.data, PathBuf::from("/h/.local/share/retrolaunch"));
    }
}
