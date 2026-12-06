//! Development hook (debug builds only): exercises the UI without a gamepad.
//! `RL_SCRIPT="PageDown,Right,A,shot=/path/a.png,quit"` presses logical buttons and
//! captures ONLY the app window.

use retrolaunch_core::Button;
use std::time::{Duration, Instant};

pub enum Step {
    Press(Button),
    Release(Button),
    Shot(String),
    /// Mouse click (`true`: right button) at window coordinates.
    Click(f32, f32, bool),
    /// Pause for this many seconds (slow service calls).
    Wait(f32),
    Quit,
}

pub struct Script {
    steps: Vec<Step>,
    next_at: Instant,
}

fn parse_button(s: &str) -> Option<Button> {
    use Button::*;
    [Up, Down, Left, Right, A, B, X, Y, Start, Select, PageUp, PageDown, L2, R2]
        .into_iter()
        .find(|b| b.name().eq_ignore_ascii_case(s) || format!("{b:?}").eq_ignore_ascii_case(s))
}

pub enum Out {
    Press(Button),
    Release(Button),
    Shot(String),
    Click(f32, f32, bool),
    Quit,
}

impl Script {
    pub fn from_env() -> Option<Self> {
        let raw = std::env::var("RL_SCRIPT").ok()?;
        // `A` taps a button, `hold=A` holds it long enough for a long press.
        let steps = raw
            .split(',')
            .flat_map(|t| {
                let t = t.trim();
                if let Some(w) = t.strip_prefix("wait=") {
                    w.parse().ok().map(Step::Wait).into_iter().collect::<Vec<_>>()
                } else if let Some(p) = t.strip_prefix("shot=") {
                    vec![Step::Shot(p.to_string())]
                } else if let Some((x, y, right)) = t.strip_prefix("click=").map(|c| (c, false)).or_else(|| t.strip_prefix("rclick=").map(|c| (c, true))).and_then(|(c, r)| {
                    let (x, y) = c.split_once(':')?;
                    Some((x.parse().ok()?, y.parse().ok()?, r))
                }) {
                    vec![Step::Click(x, y, right)]
                } else if t == "quit" {
                    vec![Step::Quit]
                } else if let Some(b) = t.strip_prefix("hold=").and_then(parse_button) {
                    vec![Step::Press(b), Step::Wait(0.7), Step::Release(b)]
                } else {
                    parse_button(t).map(|b| vec![Step::Press(b), Step::Release(b)]).unwrap_or_default()
                }
            })
            .collect();
        Some(Self { steps, next_at: Instant::now() + Duration::from_secs(2) })
    }

    pub fn tick(&mut self, ready: bool, busy: bool) -> Option<Out> {
        if !ready || busy || Instant::now() < self.next_at || self.steps.is_empty() {
            return None;
        }
        match self.steps.remove(0) {
            Step::Press(b) => {
                self.next_at = Instant::now() + Duration::from_millis(60);
                Some(Out::Press(b))
            }
            Step::Release(b) => {
                self.next_at = Instant::now() + Duration::from_millis(300);
                Some(Out::Release(b))
            }
            Step::Wait(secs) => {
                self.next_at = Instant::now() + Duration::from_secs_f32(secs);
                None
            }
            Step::Click(x, y, right) => {
                self.next_at = Instant::now() + Duration::from_millis(400);
                Some(Out::Click(x, y, right))
            }
            Step::Shot(p) => {
                self.next_at = Instant::now() + Duration::from_millis(400);
                Some(Out::Shot(p))
            }
            Step::Quit => Some(Out::Quit),
        }
    }
}
