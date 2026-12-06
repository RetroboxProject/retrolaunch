//! State machine of the Applications card (list or grid, with the "close the
//! open app?" question). Pure: the model feeds it buttons and acts on the result.

use crate::cards;
use crate::input::Button;

/// Rows jumped by L1 / R1 in the list.
const PAGE: usize = 6;

/// Pending question: another app is open, replace it?
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Replace {
    /// Name of the app that is open now.
    pub running: String,
    /// Index of the app the user asked for.
    pub target: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AppsView {
    pub cursor: usize,
    pub ask: Option<Replace>,
}

/// What a button did, for the model to act on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Nothing,
    Launch(usize),
    /// The user agreed to close the open app and start this one.
    Replace(usize),
    /// Switch between list and grid.
    ToggleStyle,
    Close,
}

impl AppsView {
    /// `n` apps shown `cols` per row (`cols == 1` for the list).
    pub fn handle(&mut self, b: Button, n: usize, cols: usize) -> Outcome {
        if let Some(r) = &self.ask {
            let target = r.target;
            return match b {
                Button::A => {
                    self.ask = None;
                    Outcome::Replace(target)
                }
                Button::B | Button::Start => {
                    self.ask = None;
                    Outcome::Nothing
                }
                _ => Outcome::Nothing,
            };
        }
        self.cursor = self.cursor.min(n.saturating_sub(1));
        if let Some(t) = cards::grid_target(self.cursor, n, cols, b) {
            self.cursor = t;
            return Outcome::Nothing;
        }
        match b {
            Button::PageUp => self.cursor = self.cursor.saturating_sub(PAGE),
            Button::PageDown => self.cursor = (self.cursor + PAGE).min(n.saturating_sub(1)),
            Button::A if n > 0 => return Outcome::Launch(self.cursor),
            Button::X | Button::Select => return Outcome::ToggleStyle,
            Button::B | Button::Start => return Outcome::Close,
            _ => {}
        }
        Outcome::Nothing
    }

    /// Asks whether to replace the open app `running` with `target`.
    pub fn ask_replace(&mut self, running: String, target: usize) {
        self.ask = Some(Replace { running, target });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list_moves_by_rows_and_pages() {
        let mut v = AppsView::default();
        assert_eq!(v.handle(Button::Down, 20, 1), Outcome::Nothing);
        assert_eq!(v.cursor, 1);
        v.handle(Button::PageDown, 20, 1);
        assert_eq!(v.cursor, 7);
        v.handle(Button::PageDown, 20, 1);
        v.handle(Button::PageDown, 20, 1);
        v.handle(Button::PageDown, 20, 1);
        assert_eq!(v.cursor, 19, "clamped to the last app");
        v.handle(Button::PageUp, 20, 1);
        assert_eq!(v.cursor, 13);
    }

    #[test]
    fn grid_moves_in_two_dimensions() {
        let mut v = AppsView::default();
        v.handle(Button::Right, 10, 4);
        v.handle(Button::Down, 10, 4);
        assert_eq!(v.cursor, 5);
        v.handle(Button::Left, 10, 4);
        v.handle(Button::Left, 10, 4);
        assert_eq!(v.cursor, 4, "no wrapping to the previous row");
    }

    #[test]
    fn a_launches_and_x_switches_style() {
        let mut v = AppsView { cursor: 2, ask: None };
        assert_eq!(v.handle(Button::A, 5, 1), Outcome::Launch(2));
        assert_eq!(v.handle(Button::X, 5, 1), Outcome::ToggleStyle);
        assert_eq!(v.handle(Button::B, 5, 1), Outcome::Close);
        assert_eq!(AppsView::default().handle(Button::A, 0, 1), Outcome::Nothing, "nothing to launch");
    }

    #[test]
    fn the_question_takes_over_the_buttons() {
        let mut v = AppsView::default();
        v.ask_replace("Firefox".into(), 3);
        assert_eq!(v.handle(Button::Down, 5, 1), Outcome::Nothing);
        assert_eq!(v.cursor, 0);
        assert_eq!(v.handle(Button::B, 5, 1), Outcome::Nothing);
        assert!(v.ask.is_none());
        v.ask_replace("Firefox".into(), 3);
        assert_eq!(v.handle(Button::A, 5, 1), Outcome::Replace(3));
        assert!(v.ask.is_none());
    }
}
