//! Controller mapping flows modelled on EmulationStation's `GuiDetectDevice`
//! (hold a button to start configuring an unknown device) and
//! `GuiInputConfig` (press each input in turn; hold to skip it).
//!
//! Pure state machines driven by [`RawEvent`]s and elapsed time.

use crate::inputcfg::{input_label, keyboard_inputs, Binding, DeviceId, DeviceKind, InputConfig, RawEvent, INPUTS};
use std::collections::BTreeMap;

/// Seconds a button must be held (to start configuring / to skip an input).
pub const HOLD_SECS: f32 = 1.0;

fn released(held: &Binding, ev: &RawEvent) -> bool {
    ev.kind == held.kind && ev.id == held.id && Binding::capture(ev).is_none_or(|b| b != *held)
}

/// "Hold a button on your device to configure it" popup state.
#[derive(Debug, Clone)]
pub struct Detect {
    pub device: DeviceId,
    pub name: String,
    pub guid: String,
    held: Option<(Binding, f32)>,
}

impl Detect {
    pub fn new(device: DeviceId, name: &str, guid: &str) -> Self {
        Self { device, name: name.into(), guid: guid.into(), held: None }
    }

    /// Only events of the detected device matter; the keyboard never does.
    pub fn feed(&mut self, ev: &RawEvent) {
        if ev.device != self.device {
            return;
        }
        match self.held {
            Some((b, _)) if released(&b, ev) => self.held = None,
            None => self.held = Binding::capture(ev).map(|b| (b, 0.0)),
            _ => {}
        }
    }

    /// Advances the hold timer; `true` once held long enough.
    pub fn tick(&mut self, dt: f32) -> bool {
        match self.held.as_mut() {
            Some((_, t)) => {
                *t += dt;
                *t >= HOLD_SECS
            }
            None => false,
        }
    }

    /// Hold progress in 0..=1 for the progress bar.
    pub fn progress(&self) -> f32 {
        self.held.map_or(0.0, |(_, t)| (t / HOLD_SECS).min(1.0))
    }
}

/// Sequential input configuration of one device.
#[derive(Debug, Clone)]
pub struct Mapper {
    pub device: DeviceId,
    pub kind: DeviceKind,
    pub name: String,
    pub guid: String,
    inputs: Vec<(&'static str, &'static str)>,
    pub bindings: BTreeMap<String, Binding>,
    /// Index of the input being asked for; `inputs.len()` when finished.
    pub cursor: usize,
    /// Feedback line (duplicate, skipped…).
    pub message: Option<String>,
    held: Option<(Binding, f32)>,
    /// A skip happened while holding: ignore everything until release.
    waiting_release: Option<Binding>,
    /// The user confirmed the finished mapping (ES: press the SOUTH button).
    confirmed: bool,
}

impl Mapper {
    pub fn new(device: DeviceId, kind: DeviceKind, name: &str, guid: &str) -> Self {
        let inputs = match kind {
            DeviceKind::Joystick => INPUTS.to_vec(),
            DeviceKind::Keyboard => keyboard_inputs(),
        };
        Self {
            device,
            kind,
            name: name.into(),
            guid: guid.into(),
            inputs,
            bindings: BTreeMap::new(),
            cursor: 0,
            message: None,
            held: None,
            waiting_release: None,
            confirmed: false,
        }
    }

    /// `(name, label)` of every input of this flow.
    pub fn inputs(&self) -> &[(&'static str, &'static str)] {
        &self.inputs
    }

    /// Input currently asked for, `None` when finished.
    pub fn prompt(&self) -> Option<(&'static str, &'static str)> {
        self.inputs.get(self.cursor).copied()
    }

    pub fn is_finished(&self) -> bool {
        self.cursor >= self.inputs.len()
    }

    fn advance(&mut self) {
        self.cursor += 1;
    }

    /// Skips the current input without mapping it.
    pub fn skip(&mut self) {
        if !self.is_finished() {
            self.advance();
        }
    }

    /// Goes back one input, discarding its mapping.
    pub fn back(&mut self) {
        if self.cursor > 0 {
            self.cursor -= 1;
            if let Some((n, _)) = self.inputs.get(self.cursor) {
                self.bindings.remove(*n);
            }
            self.message = None;
        }
    }

    /// Has the user confirmed after the last input?
    pub fn is_confirmed(&self) -> bool {
        self.confirmed
    }

    pub fn feed(&mut self, ev: &RawEvent) {
        if ev.device != self.device {
            return;
        }
        if self.is_finished() {
            // Confirmation: press the SOUTH input (any input if it was skipped).
            let south = self.bindings.get("b");
            if let Some(b) = Binding::capture(ev) {
                self.confirmed = south.is_none_or(|s| *s == b);
            }
            return;
        }
        if let Some(b) = self.waiting_release {
            if released(&b, ev) {
                self.waiting_release = None;
            }
            return;
        }
        match self.held {
            Some((b, _)) if released(&b, ev) => {
                self.held = None;
                self.assign(b);
            }
            Some(_) => {}
            None => {
                if let Some(b) = Binding::capture(ev) {
                    self.held = Some((b, 0.0));
                }
            }
        }
    }

    fn assign(&mut self, b: Binding) {
        if let Some((name, _)) = self.bindings.iter().find(|(_, o)| **o == b) {
            self.message = Some(format!("ALREADY USED FOR {}", input_label(name)));
            return;
        }
        if let Some((name, _)) = self.prompt() {
            self.bindings.insert(name.to_string(), b);
            self.message = None;
            self.advance();
        }
    }

    /// Advances the hold timer; holding long enough skips the current input.
    pub fn tick(&mut self, dt: f32) {
        let Some((b, t)) = self.held.as_mut().map(|(b, t)| {
            *t += dt;
            (*b, *t)
        }) else {
            return;
        };
        if t >= HOLD_SECS {
            self.held = None;
            self.waiting_release = Some(b);
            self.message = Some("SKIPPED".into());
            self.advance();
        }
    }

    /// Skip-hold progress in 0..=1.
    pub fn hold_progress(&self) -> f32 {
        self.held.map_or(0.0, |(_, t)| (t / HOLD_SECS).min(1.0))
    }

    /// The resulting configuration.
    pub fn into_config(self) -> InputConfig {
        InputConfig { kind: self.kind, device_name: self.name, guid: self.guid, bindings: self.bindings }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inputcfg::BindKind;

    const D: DeviceId = DeviceId::Joystick(3);

    fn btn(id: i64, v: i32) -> RawEvent {
        RawEvent { device: D, kind: BindKind::Button, id, value: v }
    }

    fn press(m: &mut Mapper, id: i64) {
        m.feed(&btn(id, 1));
        m.feed(&btn(id, 0));
    }

    #[test]
    fn detect_needs_a_hold_and_ignores_other_devices() {
        let mut d = Detect::new(D, "Pad", "g");
        d.feed(&RawEvent { device: DeviceId::Keyboard, kind: BindKind::Key, id: 13, value: 1 });
        assert!(!d.tick(2.0), "keyboard must never start detection");
        d.feed(&btn(1, 1));
        assert!(!d.tick(0.5));
        assert!((d.progress() - 0.5).abs() < 1e-6);
        d.feed(&btn(1, 0));
        assert_eq!(d.progress(), 0.0, "release resets the hold");
        d.feed(&btn(1, 1));
        assert!(d.tick(1.1));
    }

    #[test]
    fn mapper_assigns_on_release_in_order() {
        let mut m = Mapper::new(D, DeviceKind::Joystick, "Pad", "g");
        press(&mut m, 5);
        press(&mut m, 6);
        assert_eq!(m.bindings["b"].id, 5);
        assert_eq!(m.bindings["a"].id, 6);
        assert_eq!(m.prompt().unwrap().0, "x");
    }

    #[test]
    fn mapper_rejects_duplicates() {
        let mut m = Mapper::new(D, DeviceKind::Joystick, "Pad", "g");
        press(&mut m, 5);
        press(&mut m, 5);
        assert_eq!(m.cursor, 1);
        assert_eq!(m.message.as_deref(), Some("ALREADY USED FOR SOUTH"));
    }

    #[test]
    fn holding_skips_and_waits_for_release() {
        let mut m = Mapper::new(D, DeviceKind::Joystick, "Pad", "g");
        m.feed(&btn(2, 1));
        m.tick(1.2);
        assert_eq!(m.cursor, 1);
        assert!(!m.bindings.contains_key("b"));
        m.feed(&btn(2, 0)); // release: still no assignment
        assert_eq!(m.cursor, 1);
        press(&mut m, 7);
        assert_eq!(m.bindings["a"].id, 7);
    }

    #[test]
    fn ignores_other_devices_and_finishes() {
        let mut m = Mapper::new(D, DeviceKind::Keyboard, "Keyboard", "-1");
        m.feed(&RawEvent { device: DeviceId::Joystick(9), kind: BindKind::Button, id: 1, value: 1 });
        assert_eq!(m.cursor, 0);
        let n = m.inputs().len();
        for i in 0..n {
            press(&mut m, i as i64 + 10);
        }
        assert!(m.is_finished());
        assert!(!m.is_confirmed());
        m.feed(&btn(99, 1));
        assert!(!m.is_confirmed(), "only the SOUTH input confirms");
        m.feed(&btn(10, 1));
        assert!(m.is_confirmed());
        assert_eq!(m.into_config().bindings.len(), n);
    }

    #[test]
    fn back_discards_previous_mapping() {
        let mut m = Mapper::new(D, DeviceKind::Joystick, "Pad", "g");
        press(&mut m, 5);
        m.back();
        assert_eq!(m.cursor, 0);
        assert!(m.bindings.is_empty());
    }
}
