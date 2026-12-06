//! Bluetooth model and `bluetoothctl` (BlueZ) output parsers.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceKind {
    Gamepad,
    Headset,
    Speaker,
    Keyboard,
    Pointer,
    Other,
}

/// A Bluetooth device known to the adapter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BtDevice {
    /// MAC address, e.g. `E4:17:D8:17:62:44`.
    pub address: String,
    pub name: String,
    pub paired: bool,
    pub connected: bool,
    /// BlueZ `Icon` hint, e.g. `input-gaming`, `audio-headset`.
    pub icon: String,
    /// Battery level in percent, when the device reports it.
    pub battery: Option<u8>,
}

impl BtDevice {
    pub fn is_gamepad(&self) -> bool {
        self.icon == "input-gaming"
    }

    /// Coarse device kind from BlueZ's icon hint.
    pub fn kind(&self) -> DeviceKind {
        match self.icon.as_str() {
            "input-gaming" => DeviceKind::Gamepad,
            "audio-headset" | "audio-headphones" => DeviceKind::Headset,
            "audio-card" | "audio-speakers" => DeviceKind::Speaker,
            "input-keyboard" => DeviceKind::Keyboard,
            "input-mouse" | "input-tablet" => DeviceKind::Pointer,
            _ => DeviceKind::Other,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BtState {
    /// There is a Bluetooth adapter.
    pub available: bool,
    pub powered: bool,
    pub devices: Vec<BtDevice>,
}

/// True for a syntactically valid MAC address (also guards what we pass to `bluetoothctl`).
pub fn is_address(s: &str) -> bool {
    let parts: Vec<&str> = s.split(':').collect();
    parts.len() == 6 && parts.iter().all(|p| p.len() == 2 && p.chars().all(|c| c.is_ascii_hexdigit()))
}

/// Parses `bluetoothctl devices` lines (`Device AA:BB:.. Name`) into `(address, name)`.
pub fn parse_devices(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter_map(|l| {
            let rest = l.trim().strip_prefix("Device ")?;
            let (addr, name) = rest.split_once(' ').unwrap_or((rest, ""));
            is_address(addr).then(|| (addr.to_string(), name.trim().to_string()))
        })
        .collect()
}

fn field<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    text.lines().find_map(|l| l.trim().strip_prefix(key)?.strip_prefix(':').map(str::trim))
}

/// Completes a device from the output of `bluetoothctl info ADDRESS`.
pub fn parse_info(address: &str, fallback_name: &str, info: &str) -> BtDevice {
    let yes = |k: &str| field(info, k) == Some("yes");
    BtDevice {
        address: address.to_string(),
        name: field(info, "Alias").or_else(|| field(info, "Name")).unwrap_or(fallback_name).to_string(),
        paired: yes("Paired"),
        connected: yes("Connected"),
        icon: field(info, "Icon").unwrap_or_default().to_string(),
        battery: field(info, "Battery Percentage").and_then(parse_battery),
    }
}

/// `0x5a (90)` → 90.
fn parse_battery(v: &str) -> Option<u8> {
    let inner = v.split_once('(')?.1.split_once(')')?.0;
    inner.trim().parse::<u8>().ok().filter(|p| *p <= 100)
}

/// `Powered:` of `bluetoothctl show`; `None` when there is no adapter.
pub fn parse_powered(show: &str) -> Option<bool> {
    field(show, "Powered").map(|v| v == "yes")
}

/// Orders devices for display: connected, then paired, then by name.
pub fn sort_devices(devs: &mut [BtDevice]) {
    devs.sort_by(|a, b| b.connected.cmp(&a.connected).then(b.paired.cmp(&a.paired)).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn address_validation() {
        assert!(is_address("E4:17:D8:17:62:44"));
        assert!(!is_address("E4:17:D8:17:62"));
        assert!(!is_address("--help"));
        assert!(!is_address("E4:17:D8:17:62:4G"));
    }

    #[test]
    fn parses_device_list() {
        let t = "Device E4:17:D8:17:62:44 Pro Controller\nDevice 88:0E:85:19:3A:E4 soundcore Q20i\nnoise line\nDevice nope x\n";
        let d = parse_devices(t);
        assert_eq!(d, vec![("E4:17:D8:17:62:44".into(), "Pro Controller".into()), ("88:0E:85:19:3A:E4".into(), "soundcore Q20i".into())]);
    }

    #[test]
    fn parses_info() {
        let info = "Device E4:17:D8:17:62:44 (public)\n\tName: Pro Controller\n\tAlias: Mi mando\n\tIcon: input-gaming\n\tPaired: yes\n\tConnected: no\n";
        let d = parse_info("E4:17:D8:17:62:44", "x", info);
        assert_eq!(d.name, "Mi mando");
        assert!(d.paired && !d.connected && d.is_gamepad());
    }

    #[test]
    fn parses_battery_and_kind() {
        let info = "\tIcon: audio-headset\n\tPaired: yes\n\tConnected: yes\n\tBattery Percentage: 0x5a (90)\n";
        let d = parse_info("AA:BB:CC:DD:EE:FF", "x", info);
        assert_eq!(d.battery, Some(90));
        assert_eq!(d.kind(), DeviceKind::Headset);
        assert_eq!(parse_info("AA:BB:CC:DD:EE:FF", "x", "\tBattery Percentage: junk\n").battery, None);
        assert_eq!(parse_info("AA:BB:CC:DD:EE:FF", "x", "").kind(), DeviceKind::Other);
    }

    #[test]
    fn powered_and_no_adapter() {
        assert_eq!(parse_powered("Controller AA (public)\n\tPowered: yes\n"), Some(true));
        assert_eq!(parse_powered("Controller AA\n\tPowered: no\n"), Some(false));
        assert_eq!(parse_powered("No default controller available\n"), None);
    }

    #[test]
    fn sort_order() {
        let mk = |n: &str, p, c| BtDevice { address: "00:00:00:00:00:00".into(), name: n.into(), paired: p, connected: c, icon: String::new(), battery: None };
        let mut v = vec![mk("b", false, false), mk("a", true, false), mk("z", true, true)];
        sort_devices(&mut v);
        assert_eq!(v.iter().map(|d| d.name.as_str()).collect::<Vec<_>>(), ["z", "a", "b"]);
    }
}
