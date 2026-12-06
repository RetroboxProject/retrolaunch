//! SDL2 input → logical `retrolaunch-core` buttons. Keyboard, joysticks
//! (raw SDL joystick API driven by `es_input.cfg`, like EmulationStation, with
//! its own key repeat), wheel and mouse.

use crate::geom::{pt, Pt};
use retrolaunch_core::input::Button;
use retrolaunch_core::inputcfg::{self, BindKind, DeviceId, InputConfig, InputConfigs, RawEvent, Translator};
use retrolaunch_core::launch::{is_sensor, PadInfo};
use retrolaunch_core::status::ChargeLevel;
use retrolaunch_core::players::{self, Connected};
use sdl2::event::Event;
use sdl2::keyboard::Keycode;
use sdl2::mouse::MouseButton;
use sdl2::{GameControllerSubsystem, JoystickSubsystem};
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

const REPEAT_DELAY: Duration = Duration::from_millis(380);
const REPEAT_RATE: Duration = Duration::from_millis(85);

#[derive(Debug, Clone)]
pub enum Input {
    Button(Button),
    /// A button was let go (used to tell short presses from long ones).
    Release(Button),
    /// Left click in window coordinates (SDL points, not physical pixels).
    Click(Pt),
    ToggleFullscreen,
    Resized,
    /// Window gained (`true`) or lost (`false`) keyboard focus.
    Focus(bool),
    /// Raw device event, used by the mapping screens.
    Raw(RawEvent),
    /// A button was pressed on a joystick (SDL instance id) that has no
    /// configuration. Never produced by the keyboard.
    Unconfigured(u32),
    /// Pointer (mouse or finger) moved with the primary button held.
    PointerMove(Pt),
    /// Primary button released.
    PointerUp(Pt),
    /// The mouse moved with no button held (`None`: it left the window).
    Hover(Option<Pt>),
    /// Text typed on the physical keyboard (only while a text field is open).
    Text(String),
    /// Backspace pressed while a text field is open.
    Backspace,
    Quit,
}

/// Where a joystick's bindings come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// An entry of `es_input.cfg`.
    File,
    /// Derived from the SDL game controller database.
    Sdl,
    None,
}

struct Pad {
    _joy: sdl2::joystick::Joystick,
    info: PadInfo,
    cfg: Option<InputConfig>,
    source: Source,
    /// Raw inputs currently held (for the activity indicator).
    held: HashSet<(BindKind, i64)>,
    /// Axis values at open time: analog triggers rest at an extreme (±32767)
    /// and must read as neutral there, as in EmulationStation.
    rest: Vec<i16>,
}

/// What the settings menu needs to know about a connected joystick.
#[derive(Debug, Clone)]
pub struct PadSummary {
    pub instance: u32,
    pub name: String,
    pub source: Source,
}

pub struct Pads {
    sub: GameControllerSubsystem,
    joy: JoystickSubsystem,
    pads: Vec<(u32, Pad)>,
    configs: InputConfigs,
    translator: Translator,
    keymap: HashMap<i64, Button>,
    held: HashMap<Button, Instant>,
    dismissed: HashSet<u32>,
    /// Saved player order (stable pad keys).
    saved_order: Vec<String>,
    /// While `true` (a mapping screen is open) devices only emit raw events.
    pub capture: bool,
    /// While `true` (a text field is open) the keyboard types text instead of driving navigation.
    pub text_mode: bool,
}

fn repeats(b: Button) -> bool {
    matches!(b, Button::Up | Button::Down | Button::Left | Button::Right | Button::PageUp | Button::PageDown)
}

fn default_keys() -> Vec<(i64, Button)> {
    [
        (Keycode::Up, Button::Up),
        (Keycode::Down, Button::Down),
        (Keycode::Left, Button::Left),
        (Keycode::Right, Button::Right),
        (Keycode::Return, Button::A),
        (Keycode::KpEnter, Button::A),
        (Keycode::Escape, Button::B),
        (Keycode::Backspace, Button::B),
        (Keycode::X, Button::X),
        (Keycode::Y, Button::Y),
        (Keycode::F1, Button::Start),
        (Keycode::M, Button::Start),
        (Keycode::Tab, Button::Select),
        (Keycode::Space, Button::Select),
        (Keycode::PageUp, Button::PageUp),
        (Keycode::Q, Button::PageUp),
        (Keycode::PageDown, Button::PageDown),
        (Keycode::E, Button::PageDown),
        (Keycode::Home, Button::L2),
        (Keycode::End, Button::R2),
    ]
    .into_iter()
    .map(|(k, b)| (i64::from(k.into_i32()), b))
    .collect()
}

impl Pads {
    pub fn new(sub: GameControllerSubsystem, joy: JoystickSubsystem, configs: InputConfigs) -> Self {
        let keymap = inputcfg::keyboard_map(&default_keys(), configs.keyboard());
        let mut s = Self {
            sub,
            joy,
            pads: Vec::new(),
            configs,
            translator: Translator::default(),
            keymap,
            held: HashMap::new(),
            dismissed: HashSet::new(),
            saved_order: Vec::new(),
            capture: false,
            text_mode: false,
        };
        for i in 0..s.joy.num_joysticks().unwrap_or(0) {
            s.add(i);
        }
        s
    }

    /// Resolves a joystick's bindings: `es_input.cfg`, else the SDL database.
    fn resolve(&self, name: &str, guid: &str, raw_guid: sdl2::joystick::Guid) -> (Option<InputConfig>, Source) {
        if let Some(c) = self.configs.find_joystick(guid) {
            return (Some(c.clone()), Source::File);
        }
        if let Ok(mapping) = self.sub.mapping_for_guid(raw_guid) {
            if let Some(c) = inputcfg::from_sdl_mapping(name, guid, &mapping) {
                return (Some(c), Source::Sdl);
            }
        }
        (None, Source::None)
    }

    fn add(&mut self, index: u32) {
        let Ok(joy) = self.joy.open(index) else { return };
        // SDL also announces devices present at startup with JoyDeviceAdded.
        if self.pads.iter().any(|(i, _)| *i == joy.instance_id()) {
            return;
        }
        let Ok(raw_guid) = self.joy.device_guid(index) else { return };
        let guid = raw_guid.string();
        let name = joy.name();
        // Motion sensors (e.g. the IMU of a Switch pad) and button-less nodes are not gamepads.
        if is_sensor(&name) || (joy.num_buttons() == 0 && joy.num_hats() == 0) {
            return;
        }
        let (cfg, source) = self.resolve(&name, &guid, raw_guid);
        let info = PadInfo {
            index,
            guid,
            name: name.clone(),
            devicepath: None,
            buttons: joy.num_buttons() as i32,
            hats: joy.num_hats() as i32,
            axes: joy.num_axes() as i32,
        };
        self.pads.push((joy.instance_id(), Pad { rest: (0..joy.num_axes()).map(|a| joy.axis(a).unwrap_or(0)).collect(), _joy: joy, info, cfg, source, held: HashSet::new() }));
        self.resort();
    }

    fn connected_sorted(&self) -> Vec<Connected> {
        let mut c: Vec<Connected> = self.pads.iter().map(|(i, p)| Connected { instance: *i, guid: p.info.guid.clone() }).collect();
        c.sort_by_key(|c| c.instance);
        c
    }

    /// Puts the pads in player order.
    fn resort(&mut self) {
        let ord = players::order(&self.connected_sorted(), &self.saved_order);
        self.pads.sort_by_key(|(i, _)| ord.iter().position(|o| o == i));
    }

    pub fn set_player_order(&mut self, saved: Vec<String>) {
        self.saved_order = saved;
        self.resort();
    }

    /// Swaps two players; returns the new order to persist.
    pub fn swap_players(&mut self, a: usize, b: usize) -> Vec<String> {
        if a < self.pads.len() && b < self.pads.len() {
            self.pads.swap(a, b);
        }
        let current: Vec<u32> = self.pads.iter().map(|(i, _)| *i).collect();
        self.saved_order = players::saved_after(&self.connected_sorted(), &current, &self.saved_order);
        self.saved_order.clone()
    }

    /// `(anything held, HOTKEY held)` for each pad in player order.
    pub fn activity(&self) -> Vec<(bool, bool)> {
        self.pads
            .iter()
            .map(|(_, p)| {
                let hotkey = p.cfg.as_ref().and_then(|c| c.bindings.get("hotkey")).is_some_and(|b| {
                    p.held.contains(&(b.kind, b.id)) && (b.kind != BindKind::Hat || self.hat_has(p, b))
                });
                (!p.held.is_empty(), hotkey)
            })
            .collect()
    }

    /// Battery of each pad in player order, as SDL reports it.
    pub fn charge_levels(&self) -> Vec<ChargeLevel> {
        use sdl2::joystick::PowerLevel;
        self.pads
            .iter()
            .map(|(_, p)| match p._joy.power_level() {
                Ok(PowerLevel::Empty) => ChargeLevel::Empty,
                Ok(PowerLevel::Low) => ChargeLevel::Low,
                Ok(PowerLevel::Medium) => ChargeLevel::Medium,
                Ok(PowerLevel::Full) => ChargeLevel::Full,
                Ok(PowerLevel::Wired) => ChargeLevel::Wired,
                Ok(PowerLevel::Unknown) | Err(_) => ChargeLevel::Unknown,
            })
            .collect()
    }

    fn hat_has(&self, p: &Pad, b: &inputcfg::Binding) -> bool {
        p._joy.hat(b.id as u32).is_ok_and(|h| b.active(i32::from(h.to_raw())))
    }

    /// Is `ev` a press of this pad's HOTKEY (SELECT when it has none)?
    pub fn is_hotkey(&self, ev: &RawEvent) -> Option<u32> {
        let DeviceId::Joystick(inst) = ev.device else { return None };
        let (_, pad) = self.pads.iter().find(|(i, _)| *i == inst)?;
        let cfg = pad.cfg.as_ref()?;
        let b = cfg.bindings.get("hotkey").or_else(|| cfg.bindings.get("select"))?;
        (b.kind == ev.kind && b.id == ev.id && b.active(ev.value)).then_some(inst)
    }

    /// Launch info of each connected joystick (player 1 first).
    pub fn pad_infos(&self) -> Vec<PadInfo> {
        self.pads.iter().map(|(_, p)| p.info.clone()).collect()
    }

    pub fn summaries(&self) -> Vec<PadSummary> {
        self.pads
            .iter()
            .map(|(i, p)| PadSummary { instance: *i, name: p.info.name.clone(), source: p.source })
            .collect()
    }

    pub fn info(&self, instance: u32) -> Option<(String, String)> {
        self.pads.iter().find(|(i, _)| *i == instance).map(|(_, p)| (p.info.name.clone(), p.info.guid.clone()))
    }

    pub fn configs(&self) -> &InputConfigs {
        &self.configs
    }

    /// Stores a freshly mapped device and applies it right away.
    pub fn set_config(&mut self, cfg: InputConfig) {
        self.configs.upsert(cfg);
        self.reload();
    }

    /// Re-resolves every device and the keyboard map after configs changed.
    pub fn reload(&mut self) {
        self.keymap = inputcfg::keyboard_map(&default_keys(), self.configs.keyboard());
        self.translator.reset_all();
        self.held.clear();
        let guids: Vec<(u32, u32)> = self.pads.iter().map(|(i, p)| (*i, p.info.index)).collect();
        for (inst, index) in guids {
            let Ok(raw_guid) = self.joy.device_guid(index) else { continue };
            let name = self.pads.iter().find(|(i, _)| *i == inst).map(|(_, p)| p.info.name.clone()).unwrap_or_default();
            let (cfg, source) = self.resolve(&name, &raw_guid.string(), raw_guid);
            if let Some((_, p)) = self.pads.iter_mut().find(|(i, _)| *i == inst) {
                p.cfg = cfg;
                p.source = source;
            }
        }
    }

    /// Don't offer the detection popup again for this device in this session.
    pub fn dismiss(&mut self, instance: u32) {
        self.dismissed.insert(instance);
    }

    fn press(&mut self, b: Button, out: &mut Vec<Input>) {
        out.push(Input::Button(b));
        if repeats(b) {
            self.held.insert(b, Instant::now() + REPEAT_DELAY);
        }
    }

    fn joy_event(&mut self, ev: RawEvent, out: &mut Vec<Input>) {
        out.push(Input::Raw(ev));
        let DeviceId::Joystick(inst) = ev.device else { return };
        if let Some((_, pad)) = self.pads.iter_mut().find(|(i, _)| *i == inst) {
            let down = match ev.kind {
                BindKind::Axis => ev.value.abs() > inputcfg::AXIS_ACTIVE,
                _ => ev.value != 0,
            };
            if down {
                pad.held.insert((ev.kind, ev.id));
            } else {
                pad.held.remove(&(ev.kind, ev.id));
            }
        }
        let Some((_, pad)) = self.pads.iter().find(|(i, _)| *i == inst) else { return };
        let Some(cfg) = pad.cfg.clone() else {
            if !self.dismissed.contains(&inst) && inputcfg::Binding::capture(&ev).is_some() {
                out.push(Input::Unconfigured(inst));
            }
            return;
        };
        if self.capture {
            return;
        }
        for (name, pressed) in self.translator.feed(&cfg, ev) {
            let Some(b) = inputcfg::nav_button(&name) else { continue };
            if pressed {
                self.press(b, out);
            } else {
                self.held.remove(&b);
                out.push(Input::Release(b));
            }
        }
    }

    pub fn handle(&mut self, e: &Event, out: &mut Vec<Input>) {
        let joy = |which: u32, kind: BindKind, id: i64, value: i32| RawEvent { device: DeviceId::Joystick(which), kind, id, value };
        match e {
            Event::Quit { .. } => out.push(Input::Quit),
            Event::Window { win_event: sdl2::event::WindowEvent::SizeChanged(..), .. } => out.push(Input::Resized),
            Event::Window { win_event: sdl2::event::WindowEvent::FocusGained, .. } => out.push(Input::Focus(true)),
            Event::Window { win_event: sdl2::event::WindowEvent::FocusLost, .. } => {
                self.held.clear();
                self.translator.reset_all();
                for (_, p) in &mut self.pads {
                    p.held.clear();
                }
                out.push(Input::Focus(false));
            }
            Event::KeyDown { keycode: Some(k), repeat, .. } => {
                let id = i64::from(k.into_i32());
                if !*repeat {
                    out.push(Input::Raw(RawEvent { device: DeviceId::Keyboard, kind: BindKind::Key, id, value: 1 }));
                }
                if *k == Keycode::F11 {
                    return out.push(Input::ToggleFullscreen);
                }
                if self.text_mode {
                    // Printable keys arrive as text; only navigation stays mapped.
                    match *k {
                        Keycode::Up => out.push(Input::Button(Button::Up)),
                        Keycode::Down => out.push(Input::Button(Button::Down)),
                        Keycode::Left => out.push(Input::Button(Button::Left)),
                        Keycode::Right => out.push(Input::Button(Button::Right)),
                        Keycode::Return | Keycode::KpEnter if !*repeat => out.push(Input::Button(Button::Start)),
                        Keycode::Escape if !*repeat => out.push(Input::Button(Button::B)),
                        Keycode::Backspace => out.push(Input::Backspace),
                        _ => {}
                    }
                } else if let (false, Some(b)) = (self.capture, self.keymap.get(&id)) {
                    // Only directions repeat while held; A, Start… act once per press.
                    if !*repeat || repeats(*b) {
                        out.push(Input::Button(*b));
                    }
                }
            }
            Event::TextInput { text, .. } if self.text_mode => out.push(Input::Text(text.clone())),
            Event::KeyUp { keycode: Some(k), .. } => {
                let id = i64::from(k.into_i32());
                out.push(Input::Raw(RawEvent { device: DeviceId::Keyboard, kind: BindKind::Key, id, value: 0 }));
                if let (false, false, Some(b)) = (self.capture, self.text_mode, self.keymap.get(&id)) {
                    out.push(Input::Release(*b));
                }
            }
            Event::MouseWheel { x, y, .. } => {
                if y.abs() >= x.abs() {
                    if *y > 0 { out.push(Input::Button(Button::Up)) } else if *y < 0 { out.push(Input::Button(Button::Down)) }
                } else if *x > 0 {
                    out.push(Input::Button(Button::Left))
                } else if *x < 0 {
                    out.push(Input::Button(Button::Right))
                }
            }
            Event::MouseButtonDown { mouse_btn: MouseButton::Left, x, y, .. } => out.push(Input::Click(pt(*x as f32, *y as f32))),
            Event::MouseButtonUp { mouse_btn: MouseButton::Left, x, y, .. } => out.push(Input::PointerUp(pt(*x as f32, *y as f32))),
            Event::MouseMotion { mousestate, x, y, .. } if mousestate.left() => {
                out.push(Input::Hover(Some(pt(*x as f32, *y as f32))));
                out.push(Input::PointerMove(pt(*x as f32, *y as f32)));
            }
            Event::MouseMotion { x, y, .. } => out.push(Input::Hover(Some(pt(*x as f32, *y as f32)))),
            Event::Window { win_event: sdl2::event::WindowEvent::Leave, .. } => out.push(Input::Hover(None)),
            Event::MouseButtonDown { mouse_btn: MouseButton::Right, .. } => out.push(Input::Button(Button::B)),
            Event::JoyDeviceAdded { which, .. } => self.add(*which),
            Event::JoyDeviceRemoved { which, .. } => {
                self.pads.retain(|(i, _)| i != which);
                self.resort();
                self.translator.reset(DeviceId::Joystick(*which));
                self.held.clear();
            }
            Event::JoyButtonDown { which, button_idx, .. } => self.joy_event(joy(*which, BindKind::Button, *button_idx as i64, 1), out),
            Event::JoyButtonUp { which, button_idx, .. } => self.joy_event(joy(*which, BindKind::Button, *button_idx as i64, 0), out),
            Event::JoyHatMotion { which, hat_idx, state, .. } => {
                self.joy_event(joy(*which, BindKind::Hat, *hat_idx as i64, state.to_raw() as i32), out)
            }
            Event::JoyAxisMotion { which, axis_idx, value, .. } => {
                let rest = self
                    .pads
                    .iter()
                    .find(|(i, _)| i == which)
                    .and_then(|(_, p)| p.rest.get(*axis_idx as usize).copied())
                    .unwrap_or(0);
                let at_rest_extreme = i32::from(rest).abs() > inputcfg::AXIS_ACTIVE && i32::from(*value).signum() == i32::from(rest).signum();
                let v = if at_rest_extreme { 0 } else { i32::from(*value) };
                self.joy_event(joy(*which, BindKind::Axis, i64::from(*axis_idx), v), out)
            }
            _ => {}
        }
    }

    /// Repeats of held d-pad/stick/shoulder inputs.
    pub fn repeats(&mut self, out: &mut Vec<Input>) {
        if self.capture {
            self.held.clear();
            return;
        }
        let now = Instant::now();
        for (b, next) in self.held.iter_mut() {
            while now >= *next {
                out.push(Input::Button(*b));
                *next += REPEAT_RATE;
            }
        }
    }
}
