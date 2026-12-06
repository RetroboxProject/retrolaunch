//! Input configuration compatible with EmulationStation's `es_input.cfg`:
//! parsing/writing, raw-event → logical-button translation and auto-config
//! from SDL game controller mappings.

use crate::input::Button;
use std::collections::{BTreeMap, HashMap, HashSet};

/// Axis magnitude (SDL range ±32767) above which an axis counts as pressed or
/// can be captured while mapping: the dead zone EmulationStation uses.
pub const AXIS_ACTIVE: i32 = 23000;
/// Same threshold when capturing an axis in the mapper.
pub const AXIS_CAPTURE: i32 = AXIS_ACTIVE;

/// Physical source of an event.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DeviceId {
    Keyboard,
    /// SDL joystick instance id.
    Joystick(u32),
}

/// Kind of physical input, named as the `type` attribute in `es_input.cfg`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum BindKind {
    Button,
    Axis,
    Hat,
    Key,
}

impl BindKind {
    fn attr(self) -> &'static str {
        match self {
            BindKind::Button => "button",
            BindKind::Axis => "axis",
            BindKind::Hat => "hat",
            BindKind::Key => "key",
        }
    }

    fn from_attr(s: &str) -> Option<Self> {
        Some(match s {
            "button" => BindKind::Button,
            "axis" => BindKind::Axis,
            "hat" => BindKind::Hat,
            "key" => BindKind::Key,
            _ => return None,
        })
    }
}

/// A raw event from a device. Button/key: 0 or 1; hat: SDL hat mask
/// (1 up, 2 right, 4 down, 8 left); axis: raw SDL value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RawEvent {
    pub device: DeviceId,
    pub kind: BindKind,
    pub id: i64,
    pub value: i32,
}

/// One mapped input, as stored in `es_input.cfg`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Binding {
    pub kind: BindKind,
    pub id: i64,
    /// Button/key: 1. Hat: direction mask. Axis: ±1 (direction).
    pub value: i32,
}

impl Binding {
    /// Turns a raw event into a binding if it is a deliberate activation.
    pub fn capture(ev: &RawEvent) -> Option<Self> {
        let value = match ev.kind {
            BindKind::Button | BindKind::Key => (ev.value != 0).then_some(1)?,
            BindKind::Hat => (ev.value != 0 && ev.value.count_ones() == 1).then_some(ev.value)?,
            BindKind::Axis => (ev.value.abs() >= AXIS_CAPTURE).then(|| ev.value.signum())?,
        };
        Some(Self { kind: ev.kind, id: ev.id, value })
    }

    /// Is the binding held, given the current raw value of its input?
    pub fn active(&self, raw: i32) -> bool {
        match self.kind {
            BindKind::Button | BindKind::Key => raw != 0,
            BindKind::Hat => raw & self.value != 0,
            BindKind::Axis => raw * self.value.signum() > AXIS_ACTIVE,
        }
    }

    /// Human-readable label, e.g. `HAT 0 UP`, `AXIS 2+`, `BUTTON 4`.
    pub fn label(&self) -> String {
        match self.kind {
            BindKind::Button => format!("BUTTON {}", self.id),
            BindKind::Axis => format!("AXIS {}{}", self.id, if self.value < 0 { "-" } else { "+" }),
            BindKind::Hat => {
                let dir = match self.value {
                    1 => "UP",
                    2 => "RIGHT",
                    4 => "DOWN",
                    8 => "LEFT",
                    _ => "?",
                };
                format!("HAT {} {dir}", self.id)
            }
            BindKind::Key => format!("KEY {}", self.id),
        }
    }
}

/// Inputs configurable in EmulationStation, in its on-screen mapping order
/// (taken from the Retrobox EmulationStation binary): `(name, label)`.
pub const INPUTS: &[(&str, &str)] = &[
    ("b", "SOUTH"),
    ("a", "EAST"),
    ("x", "NORTH"),
    ("y", "WEST"),
    ("start", "START"),
    ("select", "SELECT"),
    ("up", "D-PAD UP"),
    ("down", "D-PAD DOWN"),
    ("left", "D-PAD LEFT"),
    ("right", "D-PAD RIGHT"),
    ("pageup", "LEFT SHOULDER"),
    ("pagedown", "RIGHT SHOULDER"),
    ("joystick1up", "LEFT ANALOG UP"),
    ("joystick1left", "LEFT ANALOG LEFT"),
    ("joystick2up", "RIGHT ANALOG UP"),
    ("joystick2left", "RIGHT ANALOG LEFT"),
    ("l2", "LEFT TRIGGER"),
    ("r2", "RIGHT TRIGGER"),
    ("l3", "LEFT STICK PRESS"),
    ("r3", "RIGHT STICK PRESS"),
    ("hotkey", "HOTKEY"),
];

/// Inputs offered when configuring the keyboard (no analogs, no stick presses).
pub fn keyboard_inputs() -> Vec<(&'static str, &'static str)> {
    INPUTS
        .iter()
        .copied()
        .filter(|(n, _)| !matches!(*n, "l3" | "r3") && !n.starts_with("joystick"))
        .collect()
}

/// Display label of an input name.
pub fn input_label(name: &str) -> &str {
    INPUTS.iter().find(|(n, _)| *n == name).map_or(name, |(_, l)| l)
}

/// Navigation button a named input stands for (analog sticks navigate too).
pub fn nav_button(name: &str) -> Option<Button> {
    Some(match name {
        "up" | "joystick1up" => Button::Up,
        "down" | "joystick1down" => Button::Down,
        "left" | "joystick1left" => Button::Left,
        "right" | "joystick1right" => Button::Right,
        "a" => Button::A,
        "b" => Button::B,
        "x" => Button::X,
        "y" => Button::Y,
        "start" => Button::Start,
        "select" => Button::Select,
        "pageup" => Button::PageUp,
        "pagedown" => Button::PageDown,
        "l2" => Button::L2,
        "r2" => Button::R2,
        _ => return None,
    })
}

/// Kind of device an `inputConfig` belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceKind {
    Joystick,
    Keyboard,
}

/// All bindings of one device (an `<inputConfig>` element).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InputConfig {
    pub kind: DeviceKind,
    pub device_name: String,
    /// SDL GUID string; `-1` for the keyboard.
    pub guid: String,
    pub bindings: BTreeMap<String, Binding>,
}

impl InputConfig {
    pub fn keyboard() -> Self {
        Self { kind: DeviceKind::Keyboard, device_name: "Keyboard".into(), guid: "-1".into(), bindings: BTreeMap::new() }
    }

    pub fn joystick(name: &str, guid: &str) -> Self {
        Self { kind: DeviceKind::Joystick, device_name: name.into(), guid: guid.into(), bindings: BTreeMap::new() }
    }

    /// Bindings plus the derived opposite directions of each stick axis
    /// (EmulationStation stores only up/left).
    pub fn effective(&self) -> Vec<(String, Binding)> {
        let mut v: Vec<(String, Binding)> = self.bindings.iter().map(|(n, b)| (n.clone(), *b)).collect();
        for (n, o) in [
            ("joystick1up", "joystick1down"),
            ("joystick1left", "joystick1right"),
            ("joystick2up", "joystick2down"),
            ("joystick2left", "joystick2right"),
        ] {
            if let Some(b) = self.bindings.get(n).filter(|b| b.kind == BindKind::Axis) {
                if !self.bindings.contains_key(o) {
                    v.push((o.to_string(), Binding { value: -b.value, ..*b }));
                }
            }
        }
        v
    }
}

/// Error reading `es_input.cfg`.
#[derive(Debug, thiserror::Error)]
pub enum InputCfgError {
    #[error("invalid XML: {0}")]
    Xml(#[from] roxmltree::Error),
}

/// The whole `es_input.cfg` file.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InputConfigs {
    pub configs: Vec<InputConfig>,
    /// Read-only configs from `es_input.cfg.d/*.cfg`: they win over `configs`
    /// when looking a device up and are never written back.
    pub dropins: Vec<InputConfig>,
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn same_device(a: &InputConfig, b: &InputConfig) -> bool {
    a.kind == b.kind && a.guid.eq_ignore_ascii_case(&b.guid)
}

impl InputConfigs {
    pub fn parse(xml: &str) -> Result<Self, InputCfgError> {
        let doc = roxmltree::Document::parse(xml)?;
        let mut configs = Vec::new();
        for node in doc.descendants().filter(|n| n.has_tag_name("inputConfig")) {
            let kind = match node.attribute("type") {
                Some("keyboard") => DeviceKind::Keyboard,
                Some("joystick") => DeviceKind::Joystick,
                _ => continue,
            };
            let mut bindings = BTreeMap::new();
            for inp in node.children().filter(|n| n.has_tag_name("input")) {
                let (Some(name), Some(k)) = (inp.attribute("name"), inp.attribute("type").and_then(BindKind::from_attr)) else {
                    continue;
                };
                let id = inp.attribute("id").and_then(|v| v.parse().ok()).unwrap_or(0);
                let value = inp.attribute("value").and_then(|v| v.parse().ok()).unwrap_or(1);
                bindings.insert(name.to_string(), Binding { kind: k, id, value });
            }
            configs.push(InputConfig {
                kind,
                device_name: node.attribute("deviceName").unwrap_or_default().to_string(),
                guid: node.attribute("deviceGUID").unwrap_or_default().to_string(),
                bindings,
            });
        }
        Ok(Self { configs, dropins: Vec::new() })
    }

    /// Loads `path` and its drop-ins `path.d/*.cfg` (a missing or invalid file is skipped).
    pub fn load_layered(path: &std::path::Path) -> Self {
        let read = |p: &std::path::Path| {
            let xml = std::fs::read_to_string(p).ok()?;
            Self::parse(&xml).map_err(|e| eprintln!("invalid {}: {e}", p.display())).ok()
        };
        let mut all = read(path).unwrap_or_default();
        for f in crate::layers::dropins(path, "cfg") {
            if let Some(extra) = read(&f) {
                all.dropins.retain(|d| !extra.configs.iter().any(|c| same_device(d, c)));
                all.dropins.extend(extra.configs);
            }
        }
        all
    }

    /// Serializes in EmulationStation's layout (tabs, inputs sorted by name).
    pub fn to_xml(&self) -> String {
        let mut out = String::from("<?xml version=\"1.0\"?>\n<inputList>\n");
        for c in &self.configs {
            let t = if c.kind == DeviceKind::Keyboard { "keyboard" } else { "joystick" };
            out.push_str(&format!(
                "\t<inputConfig type=\"{t}\" deviceName=\"{}\" deviceGUID=\"{}\">\n",
                esc(&c.device_name),
                esc(&c.guid)
            ));
            for (name, b) in &c.bindings {
                out.push_str(&format!(
                    "\t\t<input name=\"{}\" type=\"{}\" id=\"{}\" value=\"{}\" />\n",
                    esc(name),
                    b.kind.attr(),
                    b.id,
                    b.value
                ));
            }
            out.push_str("\t</inputConfig>\n");
        }
        out.push_str("</inputList>\n");
        out
    }

    /// Joystick config for a device: exact GUID first, then same vendor/product.
    pub fn find_joystick(&self, guid: &str) -> Option<&InputConfig> {
        let joys = || self.dropins.iter().chain(&self.configs).filter(|c| c.kind == DeviceKind::Joystick);
        joys().find(|c| c.guid.eq_ignore_ascii_case(guid)).or_else(|| {
            let vp = crate::launch::guid_vendor_product(guid)?;
            joys().find(|c| crate::launch::guid_vendor_product(&c.guid) == Some(vp))
        })
    }

    pub fn keyboard(&self) -> Option<&InputConfig> {
        self.dropins.iter().chain(&self.configs).find(|c| c.kind == DeviceKind::Keyboard)
    }

    /// Inserts or replaces the config of the same device (same GUID / keyboard).
    /// A drop-in for the same device is dropped for this session so the new
    /// mapping takes effect; delete the drop-in file to keep it that way.
    pub fn upsert(&mut self, cfg: InputConfig) {
        self.dropins.retain(|d| !same_device(d, &cfg));
        match self.configs.iter_mut().find(|c| c.kind == cfg.kind && c.guid.eq_ignore_ascii_case(&cfg.guid)) {
            Some(slot) => *slot = cfg,
            None => self.configs.push(cfg),
        }
    }
}

/// Builds a joystick config from an SDL game controller mapping string
/// (`guid,name,a:b0,b:b1,dpup:h0.1,leftx:a0,...`), using ES naming
/// (ES `a` = east button, `b` = south button).
pub fn from_sdl_mapping(name: &str, guid: &str, mapping: &str) -> Option<InputConfig> {
    let mut cfg = InputConfig::joystick(name, guid);
    for tok in mapping.split(',').skip(2) {
        let Some((key, val)) = tok.split_once(':') else { continue };
        let target = match key {
            "a" => "b",
            "b" => "a",
            "x" => "y",
            "y" => "x",
            "back" => "select",
            "start" => "start",
            "guide" => "hotkey",
            "leftshoulder" => "pageup",
            "rightshoulder" => "pagedown",
            "leftstick" => "l3",
            "rightstick" => "r3",
            "dpup" => "up",
            "dpdown" => "down",
            "dpleft" => "left",
            "dpright" => "right",
            "leftx" => "joystick1left",
            "lefty" => "joystick1up",
            "rightx" => "joystick2left",
            "righty" => "joystick2up",
            "lefttrigger" => "l2",
            "righttrigger" => "r2",
            _ => continue,
        };
        let analog_stick = target.starts_with("joystick");
        let raw = val.trim_start_matches(['+', '-']).trim_end_matches('~');
        let sign = if val.starts_with('-') { -1 } else { 1 };
        let binding = if let Some(n) = raw.strip_prefix('b') {
            Binding { kind: BindKind::Button, id: n.parse().ok()?, value: 1 }
        } else if let Some(n) = raw.strip_prefix('a') {
            let value = if analog_stick { -1 } else { sign };
            Binding { kind: BindKind::Axis, id: n.parse().ok()?, value }
        } else if let Some(h) = raw.strip_prefix('h') {
            let (id, mask) = h.split_once('.')?;
            Binding { kind: BindKind::Hat, id: id.parse().ok()?, value: mask.parse().ok()? }
        } else {
            continue;
        };
        cfg.bindings.insert(target.to_string(), binding);
    }
    (!cfg.bindings.is_empty()).then_some(cfg)
}

/// Turns raw device events into press/release of named inputs.
#[derive(Debug, Default)]
pub struct Translator {
    raw: HashMap<(DeviceId, BindKind, i64), i32>,
    active: HashMap<DeviceId, HashSet<String>>,
}

impl Translator {
    /// Feeds an event; returns `(input name, pressed)` changes under `cfg`.
    pub fn feed(&mut self, cfg: &InputConfig, ev: RawEvent) -> Vec<(String, bool)> {
        self.raw.insert((ev.device, ev.kind, ev.id), ev.value);
        let set = self.active.entry(ev.device).or_default();
        let mut changes = Vec::new();
        for (name, b) in cfg.effective() {
            if b.kind != ev.kind || b.id != ev.id {
                continue;
            }
            let now = b.active(ev.value);
            if now && set.insert(name.clone()) {
                changes.push((name, true));
            } else if !now && set.remove(&name) {
                changes.push((name, false));
            }
        }
        changes
    }

    /// Forgets all state of a device (disconnected or focus lost).
    pub fn reset(&mut self, device: DeviceId) {
        self.raw.retain(|(d, _, _), _| *d != device);
        self.active.remove(&device);
    }

    /// Forgets everything.
    pub fn reset_all(&mut self) {
        self.raw.clear();
        self.active.clear();
    }
}

/// Applies a keyboard config over default key bindings: each input present in
/// the config replaces the defaults of its logical button.
pub fn keyboard_map(defaults: &[(i64, Button)], cfg: Option<&InputConfig>) -> HashMap<i64, Button> {
    let mut map: HashMap<i64, Button> = defaults.iter().copied().collect();
    let Some(cfg) = cfg else { return map };
    for (name, b) in &cfg.bindings {
        let Some(btn) = nav_button(name).filter(|_| b.kind == BindKind::Key) else { continue };
        map.retain(|_, v| *v != btn);
    }
    for (name, b) in &cfg.bindings {
        if let (Some(btn), BindKind::Key) = (nav_button(name), b.kind) {
            map.insert(b.id, btn);
        }
    }
    map
}

#[cfg(test)]
mod tests {
    use super::*;

    const PRO: &str = r#"<?xml version="1.0"?>
<inputList>
	<inputConfig type="joystick" deviceName="Pro Controller" deviceGUID="0500d71f7e0500000920000001800000">
		<input name="a" type="button" id="1" value="1" />
		<input name="b" type="button" id="0" value="1" />
		<input name="up" type="hat" id="0" value="1" />
		<input name="joystick1left" type="axis" id="0" value="-1" />
		<input name="l2" type="axis" id="2" value="1" />
	</inputConfig>
	<inputConfig type="keyboard" deviceName="Keyboard" deviceGUID="-1">
		<input name="start" type="key" id="32" value="1" />
		<input name="a" type="key" id="13" value="1" />
	</inputConfig>
</inputList>"#;

    fn ev(kind: BindKind, id: i64, value: i32) -> RawEvent {
        RawEvent { device: DeviceId::Joystick(1), kind, id, value }
    }

    #[test]
    fn parse_and_roundtrip() {
        let c = InputConfigs::parse(PRO).unwrap();
        assert_eq!(c.configs.len(), 2);
        assert_eq!(c.configs[0].bindings["up"], Binding { kind: BindKind::Hat, id: 0, value: 1 });
        assert_eq!(InputConfigs::parse(&c.to_xml()).unwrap(), c);
    }

    #[test]
    fn find_by_guid_then_vendor_product() {
        let c = InputConfigs::parse(PRO).unwrap();
        assert!(c.find_joystick("0500d71f7e0500000920000001800000").is_some());
        // different bus/crc/version, same vendor 057e product 2009
        assert!(c.find_joystick("0300aaaa7e0500000920000000000000").is_some());
        assert!(c.find_joystick("0300aaaa111100002222000000000000").is_none());
    }

    #[test]
    fn translator_handles_button_hat_and_axis() {
        let c = InputConfigs::parse(PRO).unwrap();
        let cfg = &c.configs[0];
        let mut t = Translator::default();
        assert_eq!(t.feed(cfg, ev(BindKind::Button, 1, 1)), [("a".to_string(), true)]);
        assert_eq!(t.feed(cfg, ev(BindKind::Button, 1, 0)), [("a".to_string(), false)]);
        assert_eq!(t.feed(cfg, ev(BindKind::Hat, 0, 1)), [("up".to_string(), true)]);
        // diagonal keeps "up" held, no duplicate press
        assert!(t.feed(cfg, ev(BindKind::Hat, 0, 3)).is_empty());
        assert_eq!(t.feed(cfg, ev(BindKind::Hat, 0, 0)), [("up".to_string(), false)]);
        // stick: left stored, right derived
        assert_eq!(t.feed(cfg, ev(BindKind::Axis, 0, -30000)), [("joystick1left".to_string(), true)]);
        assert_eq!(t.feed(cfg, ev(BindKind::Axis, 0, 30000)).len(), 2); // left released, right pressed
        assert!(t.feed(cfg, ev(BindKind::Axis, 0, 5000)).iter().all(|(_, p)| !p));
        // trigger below threshold ignored
        assert!(t.feed(cfg, ev(BindKind::Axis, 2, 8000)).is_empty());
        assert_eq!(t.feed(cfg, ev(BindKind::Axis, 2, 30000)), [("l2".to_string(), true)]);
    }

    #[test]
    fn capture_rejects_noise_and_diagonals() {
        assert!(Binding::capture(&ev(BindKind::Axis, 0, 9000)).is_none());
        assert_eq!(Binding::capture(&ev(BindKind::Axis, 3, -30000)).unwrap().value, -1);
        assert!(Binding::capture(&ev(BindKind::Hat, 0, 3)).is_none());
        assert!(Binding::capture(&ev(BindKind::Button, 4, 0)).is_none());
        assert_eq!(Binding::capture(&ev(BindKind::Hat, 0, 8)).unwrap().label(), "HAT 0 LEFT");
    }

    #[test]
    fn sdl_mapping_uses_es_layout() {
        let m = "03000000,Pad,a:b0,b:b1,x:b3,y:b2,back:b9,start:b10,leftshoulder:b5,dpup:h0.1,leftx:a0,lefty:a1,lefttrigger:a2,platform:Linux,";
        let c = from_sdl_mapping("Pad", "03000000", m).unwrap();
        assert_eq!(c.bindings["b"].id, 0); // SDL south → ES b
        assert_eq!(c.bindings["a"].id, 1); // SDL east → ES a
        assert_eq!(c.bindings["x"].id, 2); // SDL north → ES x
        assert_eq!(c.bindings["up"], Binding { kind: BindKind::Hat, id: 0, value: 1 });
        assert_eq!(c.bindings["joystick1left"].value, -1);
        assert_eq!(c.bindings["l2"], Binding { kind: BindKind::Axis, id: 2, value: 1 });
        assert!(from_sdl_mapping("x", "g", "g,x,platform:Linux,").is_none());
    }

    #[test]
    fn keyboard_config_overrides_only_its_buttons() {
        let c = InputConfigs::parse(PRO).unwrap();
        let defaults = [(13, Button::A), (32, Button::Select), (113, Button::PageUp), (1, Button::Start)];
        let m = keyboard_map(&defaults, c.keyboard());
        assert_eq!(m[&32], Button::Start); // space is now Start
        assert_eq!(m[&113], Button::PageUp); // untouched default kept
        assert!(!m.values().any(|b| *b == Button::Select));
        assert_eq!(keyboard_map(&defaults, None).len(), 4);
    }

    #[test]
    fn upsert_replaces_same_device() {
        let mut c = InputConfigs::parse(PRO).unwrap();
        let mut n = InputConfig::joystick("Pro Controller", "0500D71F7E0500000920000001800000");
        n.bindings.insert("a".into(), Binding { kind: BindKind::Button, id: 9, value: 1 });
        c.upsert(n);
        assert_eq!(c.configs.len(), 2);
        assert_eq!(c.configs[0].bindings.len(), 1);
    }

    #[test]
    fn input_drop_ins_win_and_are_never_written() {
        let dir = std::env::temp_dir().join(format!("rl-inp-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("es_input.cfg");
        std::fs::create_dir_all(crate::layers::dropin_dir(&path)).unwrap();
        let pad = |b: &str| format!("<inputList><inputConfig type=\"joystick\" deviceName=\"P\" deviceGUID=\"abc\"><input name=\"a\" type=\"button\" id=\"{b}\" value=\"1\"/></inputConfig></inputList>");
        std::fs::write(&path, pad("0")).unwrap();
        std::fs::write(crate::layers::dropin_dir(&path).join("10-pad.cfg"), pad("7")).unwrap();
        let mut all = InputConfigs::load_layered(&path);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(all.find_joystick("abc").and_then(|c| c.bindings.get("a")).map(|b| b.id), Some(7));
        assert!(!all.to_xml().contains("id=\"7\""), "drop-ins are not serialized");
        let mut mine = InputConfig::joystick("P", "abc");
        mine.bindings.insert("a".into(), Binding { kind: BindKind::Button, id: 3, value: 1 });
        all.upsert(mine);
        assert_eq!(all.find_joystick("abc").and_then(|c| c.bindings.get("a")).map(|b| b.id), Some(3), "a remap replaces the drop-in for the session");
    }
}
