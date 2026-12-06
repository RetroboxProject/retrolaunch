//! Network model and `nmcli` (NetworkManager) terse-output parsers.

/// A Wi-Fi network seen in a scan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WifiNetwork {
    pub ssid: String,
    /// Signal strength, 0..=100.
    pub signal: u8,
    /// Needs a password.
    pub secure: bool,
    /// Currently connected.
    pub active: bool,
    /// Has a saved NetworkManager profile.
    pub saved: bool,
}

/// A wired interface with a cable plugged in.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Ethernet {
    pub device: String,
    /// The interface is allowed to connect (the user's on/off switch).
    pub enabled: bool,
    pub ip: Option<String>,
    /// Link speed in Mb/s, when known.
    pub speed_mbps: Option<u32>,
}

/// Overall connectivity state shown on the network page.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NetState {
    pub wifi_available: bool,
    pub wifi_enabled: bool,
    /// Connected Wi-Fi network, if any.
    pub ssid: Option<String>,
    pub wifi_ip: Option<String>,
    /// `Some` only while a cable is physically connected: without one there is
    /// nothing to show or switch.
    pub ethernet: Option<Ethernet>,
    pub hostname: String,
    /// Internet reachable (NetworkManager connectivity `full`).
    pub online: bool,
}

/// Splits one line of `nmcli -t` output on unescaped `:` (`\:` and `\\` are escapes).
pub fn split_terse(line: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                if let (Some(n), Some(cur)) = (chars.next(), out.last_mut()) {
                    cur.push(n);
                }
            }
            ':' => out.push(String::new()),
            _ => {
                if let Some(cur) = out.last_mut() {
                    cur.push(c);
                }
            }
        }
    }
    out
}

/// Parses `nmcli -t -f IN-USE,SSID,SIGNAL,SECURITY device wifi list`.
/// Hidden networks (empty SSID) are dropped, duplicates keep the strongest signal,
/// and the result is ordered connected first, then by signal.
pub fn parse_wifi_list(text: &str, saved: &[String]) -> Vec<WifiNetwork> {
    let mut nets: Vec<WifiNetwork> = Vec::new();
    for line in text.lines() {
        let f = split_terse(line);
        let [in_use, ssid, signal, security] = match f.as_slice() {
            [a, b, c, d, ..] => [a, b, c, d],
            _ => continue,
        };
        if ssid.trim().is_empty() {
            continue;
        }
        let active = in_use.trim() == "*";
        let signal = signal.trim().parse::<u8>().unwrap_or(0).min(100);
        let secure = !security.trim().is_empty() && security.trim() != "--";
        let is_saved = saved.iter().any(|s| s == ssid);
        match nets.iter_mut().find(|n| n.ssid == *ssid) {
            Some(n) => {
                n.signal = n.signal.max(signal);
                n.active |= active;
            }
            None => nets.push(WifiNetwork { ssid: ssid.clone(), signal, secure, active, saved: is_saved }),
        }
    }
    nets.sort_by(|a, b| b.active.cmp(&a.active).then(b.signal.cmp(&a.signal)).then_with(|| a.ssid.cmp(&b.ssid)));
    nets
}

/// Names of saved Wi-Fi profiles from `nmcli -t -f NAME,TYPE connection show`.
pub fn parse_saved_wifi(text: &str) -> Vec<String> {
    text.lines()
        .filter_map(|l| {
            let f = split_terse(l);
            (f.get(1).map(String::as_str) == Some("802-11-wireless")).then(|| f[0].clone())
        })
        .collect()
}

/// A line of `nmcli -t -f DEVICE,TYPE,STATE,CONNECTION device status`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Device {
    pub name: String,
    pub kind: String,
    pub state: String,
    pub connection: String,
}

pub fn parse_devices(text: &str) -> Vec<Device> {
    text.lines()
        .filter_map(|l| {
            let f = split_terse(l);
            (f.len() >= 4).then(|| Device { name: f[0].clone(), kind: f[1].clone(), state: f[2].clone(), connection: f[3].clone() })
        })
        .collect()
}

impl Device {
    /// Fully connected (not `connecting`, nor `connected (externally)`, which is how
    /// loopback and virtual bridges show up).
    pub fn is_up(&self) -> bool {
        self.state == "connected"
    }
}

/// What `nmcli -t -f WIRED-PROPERTIES.CARRIER,CAPABILITIES.SPEED,IP4.ADDRESS device show DEV` says.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DeviceShow {
    /// Cable detected (`None` for devices without carrier information, like Wi-Fi).
    pub carrier: Option<bool>,
    pub speed_mbps: Option<u32>,
    pub ip: Option<String>,
}

pub fn parse_device_show(text: &str) -> DeviceShow {
    let mut out = DeviceShow::default();
    for line in text.lines() {
        let f = split_terse(line);
        let (Some(key), Some(val)) = (f.first(), f.get(1)) else { continue };
        if key == "WIRED-PROPERTIES.CARRIER" {
            out.carrier = Some(val == "on");
        } else if key == "CAPABILITIES.SPEED" {
            out.speed_mbps = val.split_whitespace().next().and_then(|n| n.parse().ok());
        } else if key.starts_with("IP4.ADDRESS") && out.ip.is_none() {
            out.ip = val.split('/').next().map(str::to_string).filter(|i| !i.is_empty());
        }
    }
    out
}

/// Builds a [`NetState`] from the pieces the backend collects. `wifi` and
/// `wired` describe the first Wi-Fi and Ethernet devices, if any.
pub fn build_state(devices: &[Device], wifi_enabled: bool, wifi: &DeviceShow, wired: &DeviceShow, hostname: String, connectivity: &str) -> NetState {
    let wifi_dev = devices.iter().find(|d| d.kind == "wifi");
    let ethernet = devices.iter().find(|d| d.kind == "ethernet").filter(|_| wired.carrier == Some(true)).map(|d| Ethernet {
        device: d.name.clone(),
        enabled: d.state.starts_with("connected") || d.state == "connecting" || d.state.starts_with("connecting"),
        ip: wired.ip.clone(),
        speed_mbps: wired.speed_mbps,
    });
    NetState {
        wifi_available: wifi_dev.is_some(),
        wifi_enabled,
        ssid: wifi_dev.filter(|d| d.is_up()).map(|d| d.connection.clone()),
        wifi_ip: wifi.ip.clone(),
        ethernet,
        hostname,
        online: connectivity.trim() == "full",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terse_split_handles_escapes() {
        assert_eq!(split_terse(r"a:b\:c:d\\e:"), vec!["a", "b:c", r"d\e", ""]);
    }

    #[test]
    fn wifi_list_dedupes_sorts_and_flags() {
        let text = " :Home_legacy:100:WPA2\n*:Home:90:WPA2 WPA3\n :Cafe:70:\n :Home:60:WPA2\n ::65:WPA2\n :Far:20:WPA1\n";
        let saved = vec!["Home".to_string()];
        let n = parse_wifi_list(text, &saved);
        let names: Vec<_> = n.iter().map(|x| x.ssid.as_str()).collect();
        assert_eq!(names, ["Home", "Home_legacy", "Cafe", "Far"]);
        assert!(n[0].active && n[0].saved && n[0].secure);
        assert_eq!(n[0].signal, 90);
        assert!(!n[2].secure);
        assert!(!n[1].saved);
    }

    #[test]
    fn saved_profiles_only_wifi() {
        let t = "Home:802-11-wireless\nlo:loopback\nVPN\\:x:802-11-wireless\n";
        assert_eq!(parse_saved_wifi(t), ["Home", "VPN:x"]);
    }

    #[test]
    fn device_show_parsing() {
        let s = parse_device_show("WIRED-PROPERTIES.CARRIER:on\nCAPABILITIES.SPEED:1000 Mb/s\nIP4.ADDRESS[1]:192.168.1.5/24\nIP4.ADDRESS[2]:10.0.0.1/8\n");
        assert_eq!(s, DeviceShow { carrier: Some(true), speed_mbps: Some(1000), ip: Some("192.168.1.5".into()) });
        let s = parse_device_show("WIRED-PROPERTIES.CARRIER:off\nCAPABILITIES.SPEED:unknown\n");
        assert_eq!((s.carrier, s.speed_mbps, s.ip), (Some(false), None, None));
        assert_eq!(parse_device_show("IP4.ADDRESS[1]:10.0.0.2/24").carrier, None);
    }

    #[test]
    fn state_from_devices() {
        let d = parse_devices("wlp3s0:wifi:connected:Home\nlo:loopback:connected (externally):lo\neno1:ethernet:unavailable:\n");
        let wifi = DeviceShow { ip: Some("192.168.1.12".into()), ..DeviceShow::default() };
        let cable_off = DeviceShow { carrier: Some(false), ..DeviceShow::default() };
        let s = build_state(&d, true, &wifi, &cable_off, "pc".into(), "full\n");
        assert_eq!(s.ssid.as_deref(), Some("Home"));
        assert_eq!(s.wifi_ip.as_deref(), Some("192.168.1.12"));
        assert!(s.online && s.wifi_available);
        assert_eq!(s.ethernet, None, "no cable: nothing to show");
    }

    #[test]
    fn ethernet_appears_only_with_a_cable() {
        let wired = DeviceShow { carrier: Some(true), speed_mbps: Some(1000), ip: Some("10.0.0.5".into()) };
        let up = parse_devices("eno1:ethernet:connected:Wired\n");
        let s = build_state(&up, false, &DeviceShow::default(), &wired, "pc".into(), "full");
        let e = s.ethernet.expect("cable present");
        assert!(e.enabled);
        assert_eq!((e.ip.as_deref(), e.speed_mbps, e.device.as_str()), (Some("10.0.0.5"), Some(1000), "eno1"));
        assert!(!s.wifi_available);
        // Cable plugged but switched off by the user.
        let off = parse_devices("eno1:ethernet:disconnected:\n");
        let e = build_state(&off, false, &DeviceShow::default(), &wired, "pc".into(), "none").ethernet.expect("cable present");
        assert!(!e.enabled);
        // Interface missing altogether.
        assert_eq!(build_state(&[], false, &DeviceShow::default(), &wired, "pc".into(), "none").ethernet, None);
    }
}
