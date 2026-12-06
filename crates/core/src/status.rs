//! What the top bar shows about the machine: battery and connectivity.
//! Pure types and parsers; reading the OS is the platform's job.

use crate::services::net::NetState;

/// A battery as the top bar shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Battery {
    /// Charge, 0–100.
    pub percent: u8,
    pub charging: bool,
}

impl Battery {
    /// Low enough to warn about (and not being charged).
    pub fn is_low(self) -> bool {
        self.percent <= 15 && !self.charging
    }
}

/// One entry of the OS power-supply list (Linux: `/sys/class/power_supply/*`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SupplyEntry {
    /// `Battery`, `Mains`, `USB`…
    pub kind: String,
    /// `System` or `Device` (a peripheral such as a gamepad or mouse).
    pub scope: String,
    pub capacity: Option<u8>,
    pub status: String,
}

/// The machine's own battery: the first non-peripheral battery that reports a charge.
pub fn system_battery(entries: &[SupplyEntry]) -> Option<Battery> {
    entries.iter().find(|e| e.kind == "Battery" && e.scope != "Device").and_then(|e| {
        let status = e.status.to_ascii_lowercase();
        Some(Battery { percent: e.capacity?.min(100), charging: status == "charging" || status == "full" })
    })
}

/// Charge of a gamepad as SDL reports it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ChargeLevel {
    #[default]
    Unknown,
    Empty,
    Low,
    Medium,
    Full,
    /// Plugged in: no battery to show.
    Wired,
}

impl ChargeLevel {
    /// Fill fraction to draw, or `None` when there is nothing to show.
    pub fn fraction(self) -> Option<f32> {
        match self {
            ChargeLevel::Unknown | ChargeLevel::Wired => None,
            ChargeLevel::Empty => Some(0.08),
            ChargeLevel::Low => Some(0.3),
            ChargeLevel::Medium => Some(0.65),
            ChargeLevel::Full => Some(1.0),
        }
    }

    pub fn is_low(self) -> bool {
        matches!(self, ChargeLevel::Empty | ChargeLevel::Low)
    }
}

/// How the machine is connected, for the top-bar icon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Link {
    Ethernet,
    Wifi,
    /// Connected to a network without internet.
    NoInternet,
    /// Nothing connected.
    Offline,
}

/// Picks the icon state: a live cable wins over Wi-Fi.
pub fn link(n: &NetState) -> Link {
    let wired = n.ethernet.as_ref().is_some_and(|e| e.enabled && e.ip.is_some());
    let wifi = n.ssid.is_some();
    match (wired, wifi, n.online) {
        (false, false, _) => Link::Offline,
        (_, _, false) => Link::NoInternet,
        (true, _, true) => Link::Ethernet,
        (false, true, true) => Link::Wifi,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::net::Ethernet;

    fn entry(kind: &str, scope: &str, cap: Option<u8>, status: &str) -> SupplyEntry {
        SupplyEntry { kind: kind.into(), scope: scope.into(), capacity: cap, status: status.into() }
    }

    #[test]
    fn picks_the_system_battery_and_skips_peripherals() {
        let list = [
            entry("Mains", "", None, ""),
            entry("Battery", "Device", Some(40), "Discharging"),
            entry("Battery", "", Some(82), "Not charging"),
        ];
        assert_eq!(system_battery(&list), Some(Battery { percent: 82, charging: false }));
    }

    #[test]
    fn no_battery_means_a_desktop() {
        assert_eq!(system_battery(&[entry("Mains", "", None, "")]), None);
        assert_eq!(system_battery(&[entry("Battery", "", None, "Unknown")]), None, "no charge reported");
    }

    #[test]
    fn charging_and_low_flags() {
        let b = system_battery(&[entry("Battery", "System", Some(10), "Charging")]).unwrap();
        assert!(b.charging && !b.is_low());
        let b = system_battery(&[entry("Battery", "System", Some(10), "Discharging")]).unwrap();
        assert!(b.is_low());
    }

    #[test]
    fn wired_pads_show_no_battery() {
        assert_eq!(ChargeLevel::Wired.fraction(), None);
        assert_eq!(ChargeLevel::Full.fraction(), Some(1.0));
        assert!(ChargeLevel::Low.is_low() && !ChargeLevel::Medium.is_low());
    }

    #[test]
    fn link_prefers_a_live_cable() {
        let eth = Ethernet { device: "eno1".into(), enabled: true, ip: Some("10.0.0.2".into()), speed_mbps: None };
        let mut n = NetState { ssid: Some("Home".into()), online: true, ..NetState::default() };
        assert_eq!(link(&n), Link::Wifi);
        n.ethernet = Some(eth);
        assert_eq!(link(&n), Link::Ethernet);
        n.online = false;
        assert_eq!(link(&n), Link::NoInternet);
        assert_eq!(link(&NetState::default()), Link::Offline);
    }
}
