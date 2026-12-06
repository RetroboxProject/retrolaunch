//! NetworkManager backend (`nmcli`).

use super::runner::{Runner, QUICK};
use retrolaunch_core::services::net::{self, NetState, WifiNetwork};
use retrolaunch_core::services::{NetworkService, ServiceError, ServiceResult};
use std::sync::Arc;
use std::time::Duration;

const SCAN: Duration = Duration::from_secs(25);
const CONNECT: Duration = Duration::from_secs(45);

pub struct NmCli {
    run: Arc<dyn Runner>,
}

impl NmCli {
    /// `Some` when NetworkManager answers.
    pub fn detect(run: Arc<dyn Runner>) -> Option<Self> {
        run.ok("nmcli", &["-t", "-f", "RUNNING", "general"], QUICK).ok().filter(|o| o.stdout.trim() == "running")?;
        Some(Self { run })
    }

    fn query(&self, args: &[&str]) -> ServiceResult<String> {
        Ok(self.run.ok("nmcli", args, QUICK)?.stdout)
    }
}

/// An SSID is passed as a positional argument, so refuse anything an option parser could take.
fn check_ssid(ssid: &str) -> ServiceResult<()> {
    if ssid.is_empty() || ssid.starts_with('-') {
        return Err(ServiceError::Failed("unsupported network name".into()));
    }
    Ok(())
}

impl NetworkService for NmCli {
    fn state(&self) -> ServiceResult<NetState> {
        let devices = net::parse_devices(&self.query(&["-t", "-f", "DEVICE,TYPE,STATE,CONNECTION", "device", "status"])?);
        let wifi_enabled = self.query(&["radio", "wifi"]).map(|s| s.trim() == "enabled").unwrap_or(false);
        let active = devices.iter().find(|d| d.is_up() && (d.kind == "wifi" || d.kind == "ethernet"));
        let ip = active.and_then(|d| self.query(&["-g", "IP4.ADDRESS", "device", "show", &d.name]).ok()).and_then(|s| s.lines().next().map(str::to_string));
        let hostname = self.query(&["general", "hostname"]).map(|s| s.trim().to_string()).unwrap_or_default();
        let connectivity = self.query(&["networking", "connectivity"]).unwrap_or_default();
        Ok(net::build_state(&devices, wifi_enabled, ip, hostname, &connectivity))
    }

    fn scan(&self) -> ServiceResult<Vec<WifiNetwork>> {
        let saved = net::parse_saved_wifi(&self.query(&["-t", "-f", "NAME,TYPE", "connection", "show"])?);
        let list = self.run.ok("nmcli", &["-t", "-f", "IN-USE,SSID,SIGNAL,SECURITY", "device", "wifi", "list", "--rescan", "yes"], SCAN)?;
        Ok(net::parse_wifi_list(&list.stdout, &saved))
    }

    fn set_wifi_enabled(&self, on: bool) -> ServiceResult<()> {
        self.run.ok("nmcli", &["radio", "wifi", if on { "on" } else { "off" }], QUICK).map(|_| ())
    }

    fn connect(&self, ssid: &str, password: Option<&str>) -> ServiceResult<()> {
        check_ssid(ssid)?;
        let out = match password {
            // The password goes through stdin, never through the process list.
            Some(pw) => self.run.run("nmcli", &["--ask", "device", "wifi", "connect", ssid], Some(&format!("{pw}\n")), CONNECT)?,
            None => {
                let saved = net::parse_saved_wifi(&self.query(&["-t", "-f", "NAME,TYPE", "connection", "show"])?);
                if saved.iter().any(|s| s == ssid) {
                    self.run.run("nmcli", &["connection", "up", "id", ssid], None, CONNECT)?
                } else {
                    self.run.run("nmcli", &["device", "wifi", "connect", ssid], None, CONNECT)?
                }
            }
        };
        if out.success { Ok(()) } else { Err(ServiceError::Failed(out.reason())) }
    }

    fn forget(&self, ssid: &str) -> ServiceResult<()> {
        check_ssid(ssid)?;
        self.run.ok("nmcli", &["connection", "delete", "id", ssid], QUICK).map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::super::runner::fake::FakeRunner;
    use super::*;

    fn backend(r: FakeRunner) -> (NmCli, Arc<FakeRunner>) {
        let r = Arc::new(r);
        (NmCli { run: r.clone() }, r)
    }

    #[test]
    fn state_reads_everything() {
        let (n, _) = backend(
            FakeRunner::default()
                .with("nmcli -t -f DEVICE,TYPE,STATE,CONNECTION", true, "wlp3s0:wifi:connected:Home\nlo:loopback:connected (externally):lo\n")
                .with("nmcli radio wifi", true, "enabled\n")
                .with("nmcli -g IP4.ADDRESS device show wlp3s0", true, "192.168.1.12/24\n")
                .with("nmcli general hostname", true, "pc\n")
                .with("nmcli networking connectivity", true, "full\n"),
        );
        let s = n.state().unwrap_or_default();
        assert_eq!((s.ssid.as_deref(), s.ip.as_deref(), s.online), (Some("Home"), Some("192.168.1.12"), true));
    }

    #[test]
    fn password_goes_through_stdin() {
        let (n, r) = backend(FakeRunner::default().with("nmcli --ask", true, ""));
        assert!(n.connect("Home", Some("s3cret")).is_ok());
        assert!(r.calls().iter().all(|c| !c.contains("s3cret")));
        assert_eq!(r.stdins.lock().map(|v| v.clone()).unwrap_or_default(), ["s3cret\n"]);
    }

    #[test]
    fn saved_network_is_brought_up_without_password() {
        let (n, r) = backend(FakeRunner::default().with("nmcli -t -f NAME,TYPE", true, "Home:802-11-wireless\n").with("nmcli connection up", true, ""));
        assert!(n.connect("Home", None).is_ok());
        assert!(r.calls().iter().any(|c| c == "nmcli connection up id Home"));
    }

    #[test]
    fn rejects_option_like_ssid() {
        let (n, _) = backend(FakeRunner::default());
        assert!(n.connect("--help", None).is_err());
        assert!(n.forget("-x").is_err());
    }
}
