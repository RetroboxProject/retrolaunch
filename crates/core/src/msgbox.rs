//! A message box with buttons, like EmulationStation's `GuiMsgBox`: an icon, a
//! text and up to three buttons, each running some effects when chosen.
//! Pure state; the UI draws it and the model feeds buttons in.

use crate::input::Button;

/// The picture beside the text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MsgIcon {
    Info,
    Question,
    Error,
}

/// One button and what choosing it does.
#[derive(Debug, Clone, PartialEq)]
pub struct MsgButton<E> {
    pub label: String,
    pub then: Vec<E>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MsgBox<E> {
    pub icon: MsgIcon,
    pub text: String,
    pub buttons: Vec<MsgButton<E>>,
    pub cursor: usize,
}

/// What a button press did.
#[derive(Debug, Clone, PartialEq)]
pub enum Outcome<E> {
    Nothing,
    /// The box is done; run these.
    Close(Vec<E>),
}

impl<E: Clone> MsgBox<E> {
    pub fn new(icon: MsgIcon, text: impl Into<String>) -> Self {
        Self { icon, text: text.into(), buttons: Vec::new(), cursor: 0 }
    }

    /// Adds a button; the first one starts focused.
    #[must_use]
    pub fn button(mut self, label: impl Into<String>, then: Vec<E>) -> Self {
        self.buttons.push(MsgButton { label: label.into(), then });
        self
    }

    /// A box with a single OK button.
    pub fn notice(icon: MsgIcon, text: impl Into<String>, ok: &str) -> Self {
        Self::new(icon, text).button(ok, Vec::new())
    }

    pub fn handle(&mut self, b: Button) -> Outcome<E> {
        let n = self.buttons.len().max(1);
        match b {
            Button::Left => self.cursor = (self.cursor + n - 1) % n,
            Button::Right => self.cursor = (self.cursor + 1) % n,
            Button::A => return Outcome::Close(self.buttons.get(self.cursor).map(|b| b.then.clone()).unwrap_or_default()),
            // Backing out never runs anything.
            Button::B => return Outcome::Close(Vec::new()),
            _ => {}
        }
        Outcome::Nothing
    }

    /// Pointer on button `i`: select and choose it.
    pub fn click(&mut self, i: usize) -> Outcome<E> {
        self.cursor = i.min(self.buttons.len().saturating_sub(1));
        self.handle(Button::A)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask() -> MsgBox<u8> {
        MsgBox::new(MsgIcon::Question, "Delete?").button("YES", vec![1]).button("NO", vec![])
    }

    #[test]
    fn a_runs_the_focused_button() {
        let mut m = ask();
        assert_eq!(m.handle(Button::A), Outcome::Close(vec![1]));
        m.handle(Button::Right);
        assert_eq!(m.handle(Button::A), Outcome::Close(vec![]));
    }

    #[test]
    fn left_right_wrap_and_b_runs_nothing() {
        let mut m = ask();
        m.handle(Button::Left);
        assert_eq!(m.cursor, 1);
        m.handle(Button::Right);
        assert_eq!(m.cursor, 0);
        assert_eq!(m.handle(Button::B), Outcome::Close(vec![]));
    }

    #[test]
    fn a_click_chooses_that_button() {
        let mut m = ask();
        assert_eq!(m.click(0), Outcome::Close(vec![1]));
        assert_eq!(MsgBox::<u8>::notice(MsgIcon::Info, "x", "OK").handle(Button::A), Outcome::Close(vec![]));
    }
}
