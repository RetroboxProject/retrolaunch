//! SDL2 input → logical `retrolaunch-core` buttons. Keyboard, gamepad
//! (SDL_GameController, with its own key repeat), wheel and mouse.

use crate::geom::{pt, Pt};
use retrolaunch_core::Button;
use sdl2::controller::{Axis, Button as CB, GameController};
use sdl2::event::Event;
use sdl2::keyboard::Keycode;
use sdl2::mouse::MouseButton;
use sdl2::{GameControllerSubsystem, JoystickSubsystem};
use retrolaunch_core::launch::PadInfo;
use std::collections::HashMap;
use std::time::{Duration, Instant};

const REPEAT_DELAY: Duration = Duration::from_millis(380);
const REPEAT_RATE: Duration = Duration::from_millis(85);
const STICK: i16 = 19000;
const TRIGGER: i16 = 16000;

#[derive(Debug, Clone, Copy)]
pub enum Input {
    Button(Button),
    /// Left click in window coordinates (SDL points, not physical pixels).
    Click(Pt),
    ToggleFullscreen,
    Resized,
    /// Window gained (`true`) or lost (`false`) keyboard focus.
    Focus(bool),
    Quit,
}

pub struct Pads {
    sub: GameControllerSubsystem,
    joy: JoystickSubsystem,
    /// Launch info of each connected controller, keyed by instance id.
    infos: Vec<(u32, PadInfo)>,
    open: HashMap<u32, GameController>,
    held: HashMap<Button, Instant>,
    stick: [Option<Button>; 2],
    trig: [bool; 2],
    pub name: Option<String>,
}

fn repeats(b: Button) -> bool {
    matches!(b, Button::Up | Button::Down | Button::Left | Button::Right | Button::PageUp | Button::PageDown)
}

impl Pads {
    pub fn new(sub: GameControllerSubsystem, joy: JoystickSubsystem, extra_mappings: Option<&std::path::Path>) -> Self {
        if let Some(p) = extra_mappings.filter(|p| p.is_file()) {
            let _ = sub.load_mappings(p);
        }
        let mut s = Self { sub, joy, infos: Vec::new(), open: HashMap::new(), held: HashMap::new(), stick: [None, None], trig: [false, false], name: None };
        for i in 0..s.sub.num_joysticks().unwrap_or(0) {
            s.add(i);
        }
        s
    }

    fn add(&mut self, index: u32) {
        if !self.sub.is_game_controller(index) {
            return;
        }
        if let Ok(c) = self.sub.open(index) {
            self.name = Some(c.name());
            let mut info = PadInfo { index, name: c.name(), ..PadInfo::default() };
            if let Ok(g) = self.joy.device_guid(index) {
                info.guid = g.string();
            }
            if let Ok(j) = self.joy.open(index) {
                info.buttons = j.num_buttons() as i32;
                info.hats = j.num_hats() as i32;
                info.axes = j.num_axes() as i32;
            }
            self.infos.push((c.instance_id(), info));
            self.open.insert(c.instance_id(), c);
        }
    }

    /// Connected controllers in connection order (player 1 first).
    pub fn pad_infos(&self) -> Vec<PadInfo> {
        self.infos.iter().map(|(_, i)| i.clone()).collect()
    }

    fn press(&mut self, b: Button, out: &mut Vec<Input>) {
        out.push(Input::Button(b));
        if repeats(b) {
            self.held.insert(b, Instant::now() + REPEAT_DELAY);
        }
    }

    fn set_axis(&mut self, slot: usize, dir: Option<Button>, out: &mut Vec<Input>) {
        if self.stick[slot] == dir {
            return;
        }
        if let Some(old) = self.stick[slot] {
            self.held.remove(&old);
        }
        if let Some(new) = dir {
            self.press(new, out);
        }
        self.stick[slot] = dir;
    }

    pub fn handle(&mut self, e: &Event, out: &mut Vec<Input>) {
        match e {
            Event::Quit { .. } => out.push(Input::Quit),
            Event::Window { win_event: sdl2::event::WindowEvent::SizeChanged(..), .. } => out.push(Input::Resized),
            Event::Window { win_event: sdl2::event::WindowEvent::FocusGained, .. } => out.push(Input::Focus(true)),
            Event::Window { win_event: sdl2::event::WindowEvent::FocusLost, .. } => {
                self.held.clear();
                out.push(Input::Focus(false));
            }
            Event::KeyDown { keycode: Some(k), .. } => {
                let b = match *k {
                    Keycode::Up => Button::Up,
                    Keycode::Down => Button::Down,
                    Keycode::Left => Button::Left,
                    Keycode::Right => Button::Right,
                    Keycode::Return | Keycode::KpEnter => Button::A,
                    Keycode::Escape | Keycode::Backspace => Button::B,
                    Keycode::X => Button::X,
                    Keycode::Y => Button::Y,
                    Keycode::F1 | Keycode::M => Button::Start,
                    Keycode::Tab | Keycode::Space => Button::Select,
                    Keycode::PageUp | Keycode::Q => Button::PageUp,
                    Keycode::PageDown | Keycode::E => Button::PageDown,
                    Keycode::Home => Button::L2,
                    Keycode::End => Button::R2,
                    Keycode::F11 => return out.push(Input::ToggleFullscreen),
                    _ => return,
                };
                out.push(Input::Button(b));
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
            Event::MouseButtonDown { mouse_btn: MouseButton::Right, .. } => out.push(Input::Button(Button::B)),
            Event::ControllerDeviceAdded { which, .. } => self.add(*which),
            Event::ControllerDeviceRemoved { which, .. } => {
                self.open.remove(&(*which as u32));
                self.infos.retain(|(id, _)| *id != *which as u32);
                self.held.clear();
                self.name = self.open.values().next().map(|c| c.name());
            }
            Event::ControllerButtonDown { button, .. } => {
                let b = match button {
                    CB::DPadUp => Button::Up,
                    CB::DPadDown => Button::Down,
                    CB::DPadLeft => Button::Left,
                    CB::DPadRight => Button::Right,
                    CB::A => Button::A,
                    CB::B => Button::B,
                    CB::X => Button::X,
                    CB::Y => Button::Y,
                    CB::Start => Button::Start,
                    CB::Back => Button::Select,
                    CB::LeftShoulder => Button::PageUp,
                    CB::RightShoulder => Button::PageDown,
                    _ => return,
                };
                self.press(b, out);
            }
            Event::ControllerButtonUp { button, .. } => {
                let b = match button {
                    CB::DPadUp => Button::Up,
                    CB::DPadDown => Button::Down,
                    CB::DPadLeft => Button::Left,
                    CB::DPadRight => Button::Right,
                    CB::LeftShoulder => Button::PageUp,
                    CB::RightShoulder => Button::PageDown,
                    _ => return,
                };
                self.held.remove(&b);
            }
            Event::ControllerAxisMotion { axis, value, .. } => match axis {
                Axis::LeftX => {
                    let d = (*value > STICK).then_some(Button::Right).or((*value < -STICK).then_some(Button::Left));
                    self.set_axis(0, d, out);
                }
                Axis::LeftY => {
                    let d = (*value > STICK).then_some(Button::Down).or((*value < -STICK).then_some(Button::Up));
                    self.set_axis(1, d, out);
                }
                Axis::TriggerLeft | Axis::TriggerRight => {
                    let i = (*axis == Axis::TriggerRight) as usize;
                    let down = *value > TRIGGER;
                    if down && !self.trig[i] {
                        out.push(Input::Button(if i == 0 { Button::L2 } else { Button::R2 }));
                    }
                    self.trig[i] = down;
                }
                _ => {}
            },
            _ => {}
        }
    }

    /// Repeticiones de d-pad/stick/hombros mantenidos.
    pub fn repeats(&mut self, out: &mut Vec<Input>) {
        let now = Instant::now();
        for (b, next) in self.held.iter_mut() {
            while now >= *next {
                out.push(Input::Button(*b));
                *next += REPEAT_RATE;
            }
        }
    }
}
