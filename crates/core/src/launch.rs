//! Building the command that launches a game. Pure: no process is spawned here.

use crate::scanner::Game;
use crate::systems::SystemInfo;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Maximum number of players `retrobox-launch` accepts.
pub const MAX_PLAYERS: usize = 8;

/// A command ready to be spawned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchSpec {
    pub program: PathBuf,
    pub args: Vec<String>,
}

/// Controller data forwarded to the emulator layer, as EmulationStation does.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PadInfo {
    /// SDL joystick index.
    pub index: u32,
    pub guid: String,
    pub name: String,
    /// `/dev/input/eventN`, when known.
    pub devicepath: Option<String>,
    pub buttons: i32,
    pub hats: i32,
    pub axes: i32,
}

/// Emulator + core explicitly chosen by the user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    pub emulator: String,
    pub core: String,
}

impl Choice {
    /// Parses `emulator/core` (the core part may be empty).
    pub fn parse(s: &str) -> Option<Self> {
        let (e, c) = s.split_once('/').unwrap_or((s, ""));
        (!e.is_empty()).then(|| Self { emulator: e.to_string(), core: c.to_string() })
    }

    pub fn encode(&self) -> String {
        format!("{}/{}", self.emulator, self.core)
    }
}

/// Exit codes the Retrobox launcher uses to report its own errors; any other
/// non-zero code is just the emulator's and only gets logged (EmulationStation's rule).
pub const ERROR_CODES: std::ops::RangeInclusive<i32> = 200..=300;

/// File where the launcher leaves the text of a free-form error (codes 250 and 299).
pub const ERROR_LOG: &str = "/tmp/launch_error.log";

/// Text for an error exit code, as EmulationStation words it. `detail` supplies the
/// launcher's own message for the codes that carry one.
pub fn exit_message(code: i32, detail: impl FnOnce() -> Option<String>) -> String {
    match code {
        200 => "THE EMULATOR EXITED UNEXPECTEDLY".to_string(),
        201 => "BAD COMMAND LINE ARGUMENTS".to_string(),
        202 => "INVALID CONFIGURATION".to_string(),
        203 => "UNKNOWN EMULATOR".to_string(),
        204 => "EMULATOR IS MISSING".to_string(),
        205 => "CORE IS MISSING".to_string(),
        250 | 299 => detail().filter(|d| !d.trim().is_empty()).unwrap_or_else(|| format!("UNKNOWN ERROR : {code}")),
        _ => format!("UNKNOWN ERROR : {code}"),
    }
}

/// Key under which a per-game override is stored.
pub fn game_key(system_id: &str, rom: &Path) -> String {
    format!("{system_id}:{}", rom.file_name().map(|f| f.to_string_lossy()).unwrap_or_default())
}

/// Per-game override first, then per-system; `None` means "let the launcher decide".
pub fn resolve_choice(overrides: &BTreeMap<String, String>, system_id: &str, rom: &Path) -> Option<Choice> {
    overrides
        .get(&game_key(system_id, rom))
        .or_else(|| overrides.get(system_id))
        .and_then(|v| Choice::parse(v))
}

/// `retrobox-launch` invocation for a game.
pub fn retrobox_command(
    launcher: &Path,
    system_id: &str,
    rom: &Path,
    choice: Option<&Choice>,
    pads: &[PadInfo],
    gameinfo: &Path,
) -> LaunchSpec {
    let mut args = vec!["-system".to_string(), system_id.to_string(), "-rom".into(), rom.display().to_string()];
    if let Some(c) = choice {
        args.extend(["-emulator".to_string(), c.emulator.clone()]);
        if !c.core.is_empty() {
            args.extend(["-core".to_string(), c.core.clone()]);
        }
    }
    for (i, p) in pads.iter().take(MAX_PLAYERS).enumerate() {
        let n = i + 1;
        args.extend([
            format!("-p{n}index"),
            p.index.to_string(),
            format!("-p{n}guid"),
            p.guid.clone(),
            format!("-p{n}name"),
            p.name.clone(),
        ]);
        if let Some(path) = &p.devicepath {
            args.extend([format!("-p{n}devicepath"), path.clone()]);
        }
        args.extend([
            format!("-p{n}nbbuttons"),
            p.buttons.to_string(),
            format!("-p{n}nbhats"),
            p.hats.to_string(),
            format!("-p{n}nbaxes"),
            p.axes.to_string(),
        ]);
    }
    args.extend(["-gameinfoxml".to_string(), gameinfo.display().to_string()]);
    LaunchSpec { program: launcher.to_path_buf(), args }
}

/// Generic launcher: `%ROM%`, `%SYSTEM%`, `%BASENAME%` placeholders, split like
/// a shell would (double/single quotes only), without invoking a shell.
pub fn template_command(template: &str, system_id: &str, rom: &Path) -> Option<LaunchSpec> {
    let base = rom.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let mut words = split_words(template).into_iter().map(|w| {
        w.replace("%ROM%", &rom.display().to_string()).replace("%SYSTEM%", system_id).replace("%BASENAME%", &base)
    });
    let program = PathBuf::from(words.next()?);
    Some(LaunchSpec { program, args: words.collect() })
}

fn split_words(s: &str) -> Vec<String> {
    let (mut out, mut cur, mut quote, mut has) = (Vec::new(), String::new(), None::<char>, false);
    for ch in s.chars() {
        match (quote, ch) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), c) => cur.push(c),
            (None, '"' | '\'') => {
                quote = Some(ch);
                has = true;
            }
            (None, c) if c.is_whitespace() => {
                if has || !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                    has = false;
                }
            }
            (None, c) => cur.push(c),
        }
    }
    if has || !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// ES-style game info XML (`<gameList><game><tag>…`) read by Retrobox.
pub fn game_info_xml(system: &str, game: &Game) -> String {
    let mut fields: Vec<(&str, String)> = vec![
        ("path", game.path.display().to_string()),
        ("name", game.name.clone()),
        ("system", system.to_string()),
    ];
    if let Some(m) = &game.meta {
        if let Some(v) = &m.desc {
            fields.push(("desc", v.clone()));
        }
    }
    let body: String = fields.iter().map(|(k, v)| format!("    <{k}>{}</{k}>\n", esc(v))).collect();
    format!("<?xml version=\"1.0\"?>\n<gameList>\n  <game>\n{body}  </game>\n</gameList>\n")
}

/// Next value when cycling `default → choices[0] → … → default`.
pub fn next_choice(current: Option<&str>, choices: &[Choice]) -> Option<Choice> {
    let pos = current.and_then(|c| choices.iter().position(|x| x.encode() == c));
    match pos {
        None => choices.first().cloned(),
        Some(i) => choices.get(i + 1).cloned(),
    }
}

/// Lists `emulator/core` options for a system, default first.
pub fn choices(info: &SystemInfo) -> Vec<Choice> {
    let mut v: Vec<Choice> = info
        .emulators
        .iter()
        .flat_map(|e| {
            let mk = |c: &str| Choice { emulator: e.name.clone(), core: c.to_string() };
            if e.cores.is_empty() { vec![mk("")] } else { e.cores.iter().map(|c| mk(&c.name)).collect() }
        })
        .collect();
    if let Some((e, c)) = info.default_choice() {
        if let Some(pos) = v.iter().position(|x| x.emulator == e && x.core == c) {
            let d = v.remove(pos);
            v.insert(0, d);
        }
    }
    v
}

/// One entry of `/proc/bus/input/devices`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct InputDevice {
    pub name: String,
    pub event: Option<String>,
    pub vendor: u16,
    pub product: u16,
}

/// Parses `/proc/bus/input/devices`.
pub fn parse_proc_inputs(text: &str) -> Vec<InputDevice> {
    text.split("\n\n")
        .filter_map(|block| {
            let mut dev = InputDevice::default();
            for line in block.lines() {
                if let Some(rest) = line.strip_prefix("I: ") {
                    let hex = |key: &str| {
                        rest.split_whitespace()
                            .find_map(|t| t.strip_prefix(key))
                            .and_then(|v| u16::from_str_radix(v, 16).ok())
                            .unwrap_or(0)
                    };
                    dev.vendor = hex("Vendor=");
                    dev.product = hex("Product=");
                } else if let Some(n) = line.strip_prefix("N: Name=") {
                    dev.name = n.trim_matches('"').to_string();
                } else if let Some(h) = line.strip_prefix("H: Handlers=") {
                    for tok in h.split_whitespace() {
                        if tok.starts_with("event") {
                            dev.event = Some(format!("/dev/input/{tok}"));
                        }
                    }
                }
            }
            (!dev.name.is_empty()).then_some(dev)
        })
        .collect()
}

/// Vendor and product ids encoded in an SDL joystick GUID string.
pub fn guid_vendor_product(guid: &str) -> Option<(u16, u16)> {
    let byte = |i: usize| guid.get(i * 2..i * 2 + 2).and_then(|h| u8::from_str_radix(h, 16).ok());
    let le = |i: usize| Some(u16::from(byte(i)?) | u16::from(byte(i + 1)?) << 8);
    let (v, p) = (le(4)?, le(8)?);
    (v != 0 || p != 0).then_some((v, p))
}

pub fn is_sensor(name: &str) -> bool {
    ["IMU", "Motion", "Touchpad", "Accelerometer"].iter().any(|k| name.contains(k))
}

/// `/dev/input/eventN` of a pad: by vendor/product from its SDL GUID, else by
/// name (exact or as a suffix of SDL's longer name). Sensor nodes are skipped.
pub fn event_path_for(devices: &[InputDevice], name: &str, guid: &str) -> Option<String> {
    let usable = || devices.iter().filter(|d| d.event.is_some() && !is_sensor(&d.name));
    let by_id = guid_vendor_product(guid)
        .and_then(|(v, p)| usable().find(|d| d.vendor == v && d.product == p));
    by_id
        .or_else(|| usable().find(|d| d.name == name || name.ends_with(&d.name)))
        .and_then(|d| d.event.clone())
}

#[cfg(test)]
mod tests {
    #[test]
    fn exit_codes_read_like_emulationstation() {
        use super::*;
        assert_eq!(exit_message(204, || None), "EMULATOR IS MISSING");
        assert_eq!(exit_message(299, || Some("disk full".into())), "disk full");
        assert_eq!(exit_message(250, || Some("  ".into())), "UNKNOWN ERROR : 250");
        assert_eq!(exit_message(231, || None), "UNKNOWN ERROR : 231");
        assert!(ERROR_CODES.contains(&200) && ERROR_CODES.contains(&300) && !ERROR_CODES.contains(&1));
    }

    use super::*;

    #[test]
    fn retrobox_args_include_choice_pads_and_gameinfo() {
        let pad = PadInfo {
            index: 0,
            guid: "g".into(),
            name: "Pad".into(),
            devicepath: Some("/dev/input/event5".into()),
            buttons: 17,
            hats: 1,
            axes: 6,
        };
        let c = Choice::parse("ares/snes").unwrap();
        let spec = retrobox_command(Path::new("/x/launch"), "snes", Path::new("/r/a b.sfc"), Some(&c), &[pad], Path::new("/tmp/g.xml"));
        let a = &spec.args;
        assert_eq!(&a[..4], ["-system", "snes", "-rom", "/r/a b.sfc"]);
        assert!(a.windows(2).any(|w| w == ["-emulator", "ares"]));
        assert!(a.windows(2).any(|w| w == ["-core", "snes"]));
        assert!(a.windows(2).any(|w| w == ["-p1devicepath", "/dev/input/event5"]));
        assert!(a.windows(2).any(|w| w == ["-p1nbaxes", "6"]));
        assert_eq!(&a[a.len() - 2..], ["-gameinfoxml", "/tmp/g.xml"]);
    }

    #[test]
    fn choice_cycle_wraps_to_default() {
        let cs = vec![Choice::parse("a/x").unwrap(), Choice::parse("b/y").unwrap()];
        assert_eq!(next_choice(None, &cs), Some(cs[0].clone()));
        assert_eq!(next_choice(Some("a/x"), &cs), Some(cs[1].clone()));
        assert_eq!(next_choice(Some("b/y"), &cs), None);
        assert_eq!(next_choice(None, &[]), None);
    }

    #[test]
    fn no_choice_means_no_emulator_flags() {
        let spec = retrobox_command(Path::new("l"), "nes", Path::new("/r/a.nes"), None, &[], Path::new("/dev/null"));
        assert!(!spec.args.iter().any(|a| a == "-emulator"));
    }

    #[test]
    fn game_override_beats_system_override() {
        let mut o = BTreeMap::new();
        o.insert("snes".to_string(), "libretro/snes9x".to_string());
        o.insert("snes:Z.sfc".to_string(), "ares/snes".to_string());
        assert_eq!(resolve_choice(&o, "snes", Path::new("/r/Z.sfc")).unwrap().emulator, "ares");
        assert_eq!(resolve_choice(&o, "snes", Path::new("/r/Y.sfc")).unwrap().emulator, "libretro");
        assert!(resolve_choice(&o, "nes", Path::new("/r/Y.nes")).is_none());
    }

    #[test]
    fn template_expands_and_respects_quotes() {
        let s = template_command("emu --fs \"%ROM%\" -s %SYSTEM% %BASENAME%", "gb", Path::new("/r/My Game.gb")).unwrap();
        assert_eq!(s.program, Path::new("emu"));
        assert_eq!(s.args, ["--fs", "/r/My Game.gb", "-s", "gb", "My Game"]);
        assert!(template_command("  ", "gb", Path::new("/r/a")).is_none());
    }

    #[test]
    fn proc_inputs_map_joystick_to_event() {
        let txt = "I: Bus=0005 Vendor=057e Product=2009 Version=8001\nN: Name=\"Pro Controller\"\nH: Handlers=event21 \n\nI: Bus=0005 Vendor=057e Product=2009 Version=8001\nN: Name=\"Pro Controller (IMU)\"\nH: Handlers=event22 \n\nI: Bus=0011 Vendor=0001 Product=0001\nN: Name=\"Keyboard\"\nH: Handlers=sysrq kbd event3\n";
        let d = parse_proc_inputs(txt);
        assert_eq!(guid_vendor_product("030000007e0500000920000000000000"), Some((0x057e, 0x2009)));
        assert_eq!(event_path_for(&d, "Nintendo Switch Pro Controller", "030000007e0500000920000000000000").as_deref(), Some("/dev/input/event21"));
        assert_eq!(event_path_for(&d, "Nintendo Switch Pro Controller", "").as_deref(), Some("/dev/input/event21"));
        assert!(event_path_for(&d, "Nope", "").is_none());
    }

    #[test]
    fn game_info_is_escaped() {
        let g = Game { name: "A & B".into(), path: "/r/a.nes".into(), image: None, thumbnail: None, marquee: None, favorite: false, meta: None, origin: None };
        let s = crate::scanner::System { id: "nes".into(), fullname: "NES".into(), def: None, path: PathBuf::new(), games: vec![], collection: false };
        let x = game_info_xml(&s.id, &g);
        assert!(x.contains("<name>A &amp; B</name>"));
        assert!(roxmltree::Document::parse(&x).is_ok());
    }
}
