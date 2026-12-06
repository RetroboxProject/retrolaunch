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
        let show = |kind: &str| {
            devices
                .iter()
                .find(|d| d.kind == kind)
                .and_then(|d| self.query(&["-t", "-f", "WIRED-PROPERTIES.CARRIER,CAPABILITIES.SPEED,IP4.ADDRESS", "device", "show", &d.name]).ok())
                .map(|t| net::parse_device_show(&t))
                .unwrap_or_default()
        };
        let (wifi, wired) = (show("wifi"), show("ethernet"));
        let hostname = self.query(&["general", "hostname"]).map(|s| s.trim().to_string()).unwrap_or_default();
        let connectivity = self.query(&["networking", "connectivity"]).unwrap_or_default();
        Ok(net::build_state(&devices, wifi_enabled, &wifi, &wired, hostname, &connectivity))
    }

    fn scan(&self) -> ServiceResult<Vec<WifiNetwork>> {
        let saved = net::parse_saved_wifi(&self.query(&["-t", "-f", "NAME,TYPE", "connection", "show"])?);
        let list = self.run.ok("nmcli", &["-t", "-f", "IN-USE,SSID,SIGNAL,SECURITY", "device", "wifi", "list", "--rescan", "yes"], SCAN)?;
        Ok(net::parse_wifi_list(&list.stdout, &saved))
    }

    fn set_wifi_enabled(&self, on: bool) -> ServiceResult<()> {
        self.run.ok("nmcli", &["radio", "wifi", if on { "on" } else { "off" }], QUICK).map(|_| ())
    }

    fn set_ethernet_enabled(&self, on: bool) -> ServiceResult<()> {
        let devices = net::parse_devices(&self.query(&["-t", "-f", "DEVICE,TYPE,STATE,CONNECTION", "device", "status"])?);
        let dev = devices.iter().find(|d| d.kind == "ethernet").ok_or_else(|| ServiceError::Failed("no wired interface".into()))?;
        check_ssid(&dev.name)?;
        let verb = if on { "connect" } else { "disconnect" };
        self.run.run("nmcli", &["device", verb, &dev.name], None, CONNECT)?.success_or_reason()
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
                .with("nmcli -t -f WIRED-PROPERTIES.CARRIER,CAPABILITIES.SPEED,IP4.ADDRESS device show wlp3s0", true, "IP4.ADDRESS[1]:192.168.1.12/24\n")
                .with("nmcli general hostname", true, "pc\n")
                .with("nmcli networking connectivity", true, "full\n"),
        );
        let s = n.state().unwrap_or_default();
        assert_eq!((s.ssid.as_deref(), s.wifi_ip.as_deref(), s.online), (Some("Home"), Some("192.168.1.12"), true));
        assert_eq!(s.ethernet, None);
    }

    #[test]
    fn ethernet_with_a_cable_is_reported_and_switchable() {
        let (n, r) = backend(
            FakeRunner::default()
                .with("nmcli -t -f DEVICE,TYPE,STATE,CONNECTION", true, "eno1:ethernet:connected:Wired\n")
                .with("nmcli radio wifi", true, "disabled\n")
                .with("nmcli -t -f WIRED-PROPERTIES.CARRIER", true, "WIRED-PROPERTIES.CARRIER:on\nCAPABILITIES.SPEED:100 Mb/s\nIP4.ADDRESS[1]:10.0.0.7/24\n")
                .with("nmcli general hostname", true, "pc\n")
                .with("nmcli networking connectivity", true, "full\n")
                .with("nmcli device", true, ""),
        );
        let e = n.state().unwrap_or_default().ethernet.expect("cable present");
        assert_eq!((e.ip.as_deref(), e.speed_mbps, e.enabled), (Some("10.0.0.7"), Some(100), true));
        assert!(n.set_ethernet_enabled(false).is_ok());
        assert!(n.set_ethernet_enabled(true).is_ok());
        let calls = r.calls();
        assert!(calls.iter().any(|c| c == "nmcli device disconnect eno1"));
        assert!(calls.iter().any(|c| c == "nmcli device connect eno1"));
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
