//! BlueZ backend (`bluetoothctl`).

use super::runner::{Runner, QUICK};
use retrolaunch_core::services::bluetooth::{self, BtState};
use retrolaunch_core::services::{BluetoothService, ServiceError, ServiceResult};
use std::sync::Arc;
use std::time::Duration;

const PAIR: Duration = Duration::from_secs(35);
const CONNECT: Duration = Duration::from_secs(25);
/// Discovery time of a scan, in seconds.
const SCAN_SECS: &str = "8";

pub struct BlueZ {
    run: Arc<dyn Runner>,
}

impl BlueZ {
    /// `Some` when there is a controller.
    pub fn detect(run: Arc<dyn Runner>) -> Option<Self> {
        let out = run.ok("bluetoothctl", &["show"], QUICK).ok()?;
        bluetooth::parse_powered(&out.stdout)?;
        Some(Self { run })
    }

    fn ctl(&self, args: &[&str], timeout: Duration) -> ServiceResult<String> {
        let out = self.run.run("bluetoothctl", args, None, timeout)?;
        // bluetoothctl reports many failures on stdout ("Failed to connect: ...").
        let failed = out.stdout.lines().find(|l| l.contains("Failed to") || l.contains("not available"));
        match (out.success, failed) {
            (true, None) => Ok(out.stdout),
            (_, Some(l)) => Err(ServiceError::Failed(l.trim().to_string())),
            (false, None) => Err(ServiceError::Failed(out.reason())),
        }
    }

    fn address(a: &str) -> ServiceResult<&str> {
        if bluetooth::is_address(a) { Ok(a) } else { Err(ServiceError::Failed("invalid Bluetooth address".into())) }
    }
}

impl BluetoothService for BlueZ {
    fn state(&self) -> ServiceResult<BtState> {
        let show = self.ctl(&["show"], QUICK);
        let Some(powered) = show.ok().and_then(|s| bluetooth::parse_powered(&s)) else {
            return Ok(BtState::default());
        };
        let mut devices = Vec::new();
        for (addr, name) in bluetooth::parse_devices(&self.ctl(&["devices"], QUICK)?) {
            let info = self.ctl(&["info", &addr], QUICK).unwrap_or_default();
            devices.push(bluetooth::parse_info(&addr, &name, &info));
        }
        bluetooth::sort_devices(&mut devices);
        Ok(BtState { available: true, powered, devices })
    }

    fn set_powered(&self, on: bool) -> ServiceResult<()> {
        self.ctl(&["power", if on { "on" } else { "off" }], QUICK).map(|_| ())
    }

    fn scan(&self) -> ServiceResult<BtState> {
        self.ctl(&["--timeout", SCAN_SECS, "scan", "on"], Duration::from_secs(20))?;
        self.state()
    }

    fn pair_connect(&self, address: &str) -> ServiceResult<()> {
        let a = Self::address(address)?;
        let info = self.ctl(&["info", a], QUICK).unwrap_or_default();
        if !bluetooth::parse_info(a, "", &info).paired {
            self.ctl(&["pair", a], PAIR)?;
        }
        // Trusting lets gamepads reconnect by themselves later.
        self.ctl(&["trust", a], QUICK)?;
        self.ctl(&["connect", a], CONNECT).map(|_| ())
    }

    fn disconnect(&self, address: &str) -> ServiceResult<()> {
        self.ctl(&["disconnect", Self::address(address)?], CONNECT).map(|_| ())
    }

    fn remove(&self, address: &str) -> ServiceResult<()> {
        self.ctl(&["remove", Self::address(address)?], QUICK).map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::super::runner::fake::FakeRunner;
    use super::*;

    fn backend(r: FakeRunner) -> (BlueZ, Arc<FakeRunner>) {
        let r = Arc::new(r);
        (BlueZ { run: r.clone() }, r)
    }

    #[test]
    fn state_lists_devices_with_info() {
        let (b, _) = backend(
            FakeRunner::default()
                .with("bluetoothctl show", true, "Controller AA (public)\n\tPowered: yes\n")
                .with("bluetoothctl devices", true, "Device E4:17:D8:17:62:44 Pro Controller\n")
                .with("bluetoothctl info E4:17:D8:17:62:44", true, "\tIcon: input-gaming\n\tPaired: yes\n\tConnected: yes\n"),
        );
        let s = b.state().unwrap_or_default();
        assert!(s.available && s.powered);
        assert_eq!(s.devices.len(), 1);
        assert!(s.devices[0].connected && s.devices[0].is_gamepad());
    }

    #[test]
    fn no_adapter_is_empty_state() {
        let (b, _) = backend(FakeRunner::default().with("bluetoothctl show", true, "No default controller available\n"));
        assert!(!b.state().unwrap_or_default().available);
    }

    #[test]
    fn pairs_unpaired_device_then_trusts_and_connects() {
        let a = "E4:17:D8:17:62:44";
        let (b, r) = backend(FakeRunner::default().with("bluetoothctl info", true, "\tPaired: no\n").with("bluetoothctl pair", true, "").with("bluetoothctl trust", true, "").with("bluetoothctl connect", true, ""));
        assert!(b.pair_connect(a).is_ok());
        let calls = r.calls();
        let order: Vec<&str> = calls.iter().filter_map(|c| c.split(' ').nth(1)).collect();
        assert_eq!(order, ["info", "pair", "trust", "connect"]);
    }

    #[test]
    fn stdout_failure_is_an_error() {
        let (b, _) = backend(FakeRunner::default().with("bluetoothctl info", true, "\tPaired: yes\n").with("bluetoothctl trust", true, "").with("bluetoothctl connect", true, "Failed to connect: org.bluez.Error.Failed\n"));
        let e = b.pair_connect("E4:17:D8:17:62:44");
        assert!(matches!(e, Err(ServiceError::Failed(m)) if m.contains("Failed to connect")));
    }

    #[test]
    fn rejects_bad_address() {
        let (b, _) = backend(FakeRunner::default());
        assert!(b.remove("--help").is_err());
    }
}
