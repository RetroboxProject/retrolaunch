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

/// Overall connectivity state shown on the network page.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NetState {
    pub wifi_available: bool,
    pub wifi_enabled: bool,
    /// Connected Wi-Fi network, if any.
    pub ssid: Option<String>,
    pub ip: Option<String>,
    pub hostname: String,
    /// Internet reachable (NetworkManager connectivity `full`).
    pub online: bool,
    /// A wired connection is up.
    pub wired: bool,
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

/// Builds a [`NetState`] from the pieces the backend collects.
pub fn build_state(devices: &[Device], wifi_enabled: bool, ip: Option<String>, hostname: String, connectivity: &str) -> NetState {
    let wifi = devices.iter().find(|d| d.kind == "wifi");
    NetState {
        wifi_available: wifi.is_some(),
        wifi_enabled,
        ssid: wifi.filter(|d| d.is_up()).map(|d| d.connection.clone()),
        ip: ip.map(|i| i.split('/').next().unwrap_or(&i).to_string()).filter(|i| !i.is_empty()),
        hostname,
        online: connectivity.trim() == "full",
        wired: devices.iter().any(|d| d.kind == "ethernet" && d.is_up()),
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
    fn state_from_devices() {
        let d = parse_devices("wlp3s0:wifi:connected:Home\nlo:loopback:connected (externally):lo\neno1:ethernet:unavailable:\n");
        let s = build_state(&d, true, Some("192.168.1.12/24".into()), "pc".into(), "full\n");
        assert_eq!(s.ssid.as_deref(), Some("Home"));
        assert_eq!(s.ip.as_deref(), Some("192.168.1.12"));
        assert!(s.online && s.wifi_available && !s.wired);
    }

    #[test]
    fn no_wifi_device() {
        let d = parse_devices("eno1:ethernet:connected:Wired\n");
        let s = build_state(&d, false, None, "pc".into(), "none");
        assert!(!s.wifi_available && s.wired && !s.online && s.ssid.is_none());
    }
}
