//! On-screen keyboard, navigable with a gamepad (for Wi-Fi passwords and the
//! like). Pure state: the UI draws [`Keyboard::rows`] and feeds buttons or
//! typed text.

use crate::Button;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Char(char),
    Shift,
    Symbols,
    Space,
    Backspace,
    Done,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layer {
    Lower,
    Upper,
    Symbols,
}

/// What a button press did beyond editing the text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Editing,
    /// The user confirmed the text.
    Done,
    /// The user backed out.
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Keyboard {
    pub text: String,
    /// Show dots instead of the text (passwords).
    pub masked: bool,
    /// Showing the password in clear (toggle with Select when masked).
    pub revealed: bool,
    pub layer: Layer,
    pub row: usize,
    pub col: usize,
}

/// Letter arrangement of the on-screen keyboard (the system's layout, when known).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layout {
    Qwerty,
    Spanish,
    Qwertz,
    Azerty,
}

impl Layout {
    /// The arrangement closest to an XKB layout code (`us`, `es`, `de`, `fr`…).
    pub fn from_xkb(code: &str) -> Layout {
        match code {
            "es" | "latam" | "pt" | "br" => Layout::Spanish,
            "de" | "ch" | "at" | "cz" | "sk" | "hu" | "pl" | "hr" | "si" | "rs" => Layout::Qwertz,
            "fr" | "be" => Layout::Azerty,
            _ => Layout::Qwerty,
        }
    }

    fn lower(self) -> [&'static str; 4] {
        match self {
            Layout::Qwerty => ["1234567890", "qwertyuiop", "asdfghjkl'", "zxcvbnm,.-"],
            Layout::Spanish => ["1234567890", "qwertyuiop", "asdfghjklñ", "zxcvbnm,.-"],
            Layout::Qwertz => ["1234567890", "qwertzuiop", "asdfghjklö", "yxcvbnm,.-"],
            Layout::Azerty => ["1234567890", "azertyuiop", "qsdfghjklm", "wxcvbn,.-'"],
        }
    }
}

static LAYOUT: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// Sets the arrangement every new keyboard starts with.
pub fn set_layout(layout: Layout) {
    LAYOUT.store(layout as u8, std::sync::atomic::Ordering::Relaxed);
}

fn layout() -> Layout {
    match LAYOUT.load(std::sync::atomic::Ordering::Relaxed) {
        1 => Layout::Spanish,
        2 => Layout::Qwertz,
        3 => Layout::Azerty,
        _ => Layout::Qwerty,
    }
}

fn upper_of(row: &str) -> String {
    row.chars()
        .map(|c| match c {
            ',' => ';',
            '.' => ':',
            '-' => '_',
            '\'' => '"',
            c => c.to_uppercase().next().unwrap_or(c),
        })
        .collect()
}
const SYMBOLS: [&str; 4] = ["!@#$%^&*()", "[]{}<>/\\|~`", "+=-_;:'\".,", "?¿¡€£¥§°·"];

impl Keyboard {
    pub fn new(masked: bool) -> Self {
        Self { text: String::new(), masked, revealed: false, layer: Layer::Lower, row: 1, col: 0 }
    }

    /// The key grid of the current layer (four character rows, then the action row).
    pub fn rows(&self) -> Vec<Vec<Key>> {
        let chars: Vec<String> = match self.layer {
            Layer::Lower => layout().lower().iter().map(|r| r.to_string()).collect(),
            Layer::Upper => layout().lower().iter().enumerate().map(|(i, r)| if i == 0 { r.to_string() } else { upper_of(r) }).collect(),
            Layer::Symbols => SYMBOLS.iter().map(|r| r.to_string()).collect(),
        };
        let mut rows: Vec<Vec<Key>> = chars.iter().map(|r| r.chars().take(10).map(Key::Char).collect()).collect();
        rows.push(vec![Key::Shift, Key::Symbols, Key::Space, Key::Backspace, Key::Done]);
        rows
    }

    /// Text as it should be displayed.
    pub fn shown(&self) -> String {
        if self.masked && !self.revealed { "•".repeat(self.text.chars().count()) } else { self.text.clone() }
    }

    pub fn current(&self) -> Key {
        let rows = self.rows();
        rows.get(self.row).and_then(|r| r.get(self.col)).copied().unwrap_or(Key::Done)
    }

    /// Appends typed text (physical keyboard), dropping control characters.
    pub fn type_str(&mut self, s: &str) {
        self.text.extend(s.chars().filter(|c| !c.is_control()));
    }

    pub fn backspace(&mut self) {
        self.text.pop();
    }

    /// Moves the cursor to `(row, col)` if it exists (pointer input).
    pub fn focus(&mut self, row: usize, col: usize) {
        let rows = self.rows();
        if rows.get(row).is_some_and(|r| col < r.len()) {
            self.row = row;
            self.col = col;
        }
    }

    /// Presses the key under the cursor.
    pub fn activate(&mut self) -> Outcome {
        match self.current() {
            Key::Char(c) => {
                self.text.push(c);
                // A shifted layer applies to one character, like a phone keyboard.
                if self.layer == Layer::Upper {
                    self.layer = Layer::Lower;
                }
            }
            Key::Space => self.text.push(' '),
            Key::Backspace => self.backspace(),
            Key::Shift => self.layer = if self.layer == Layer::Upper { Layer::Lower } else { Layer::Upper },
            Key::Symbols => self.layer = if self.layer == Layer::Symbols { Layer::Lower } else { Layer::Symbols },
            Key::Done => return Outcome::Done,
        }
        Outcome::Editing
    }

    pub fn press(&mut self, b: Button) -> Outcome {
        let rows = self.rows();
        let last = rows.len() - 1;
        match b {
            Button::Left => self.col = (self.col + rows[self.row].len() - 1) % rows[self.row].len(),
            Button::Right => self.col = (self.col + 1) % rows[self.row].len(),
            Button::Up | Button::Down => {
                let to = if b == Button::Up { (self.row + last) % (last + 1) } else { (self.row + 1) % (last + 1) };
                // Keep the horizontal position proportional across rows of different length.
                self.col = (self.col * rows[to].len() + rows[to].len() / 2) / rows[self.row].len();
                self.col = self.col.min(rows[to].len() - 1);
                self.row = to;
            }
            Button::A => return self.activate(),
            Button::X => self.backspace(),
            Button::Y => self.text.push(' '),
            Button::Select => {
                if self.masked {
                    self.revealed ^= true;
                } else {
                    self.layer = if self.layer == Layer::Upper { Layer::Lower } else { Layer::Upper };
                }
            }
            Button::PageUp | Button::PageDown => self.layer = if self.layer == Layer::Symbols { Layer::Lower } else { Layer::Symbols },
            Button::Start => return Outcome::Done,
            Button::B => return Outcome::Cancelled,
            _ => {}
        }
        Outcome::Editing
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn type_keys(kb: &mut Keyboard, seq: &[Button]) {
        for b in seq {
            kb.press(*b);
        }
    }

    #[test]
    fn types_and_deletes() {
        let mut kb = Keyboard::new(false);
        // Starts on 'q'.
        assert_eq!(kb.current(), Key::Char('q'));
        type_keys(&mut kb, &[Button::A, Button::Right, Button::A]);
        assert_eq!(kb.text, "qw");
        kb.press(Button::X);
        assert_eq!(kb.text, "q");
    }

    #[test]
    fn shift_applies_to_one_char() {
        let mut kb = Keyboard::new(false);
        kb.focus(4, 0); // Shift
        assert_eq!(kb.current(), Key::Shift);
        kb.activate();
        kb.focus(1, 0);
        kb.activate();
        kb.activate();
        assert_eq!(kb.text, "Qq");
    }

    #[test]
    fn navigation_wraps_and_maps_columns() {
        let mut kb = Keyboard::new(false);
        kb.press(Button::Left);
        assert_eq!(kb.col, 9);
        // From the right edge of a 10-wide row down to the 5-key action row.
        kb.focus(3, 9);
        kb.press(Button::Down);
        assert_eq!((kb.row, kb.col), (4, 4));
        assert_eq!(kb.current(), Key::Done);
        assert_eq!(kb.press(Button::A), Outcome::Done);
        // Wraps from the top row to the action row.
        kb.focus(0, 0);
        kb.press(Button::Up);
        assert_eq!(kb.row, 4);
    }

    #[test]
    fn masked_text_and_reveal() {
        let mut kb = Keyboard::new(true);
        kb.type_str("abc");
        assert_eq!(kb.shown(), "•••");
        kb.press(Button::Select);
        assert_eq!(kb.shown(), "abc");
    }

    #[test]
    fn back_cancels_and_start_confirms() {
        let mut kb = Keyboard::new(false);
        assert_eq!(kb.press(Button::B), Outcome::Cancelled);
        assert_eq!(kb.press(Button::Start), Outcome::Done);
    }

    #[test]
    fn typed_text_drops_control_chars() {
        let mut kb = Keyboard::new(false);
        kb.type_str("a\nb\t");
        assert_eq!(kb.text, "ab");
    }

    #[test]
    fn symbols_layer_toggles() {
        let mut kb = Keyboard::new(false);
        kb.focus(4, 1);
        kb.activate();
        assert_eq!(kb.layer, Layer::Symbols);
        kb.focus(0, 0);
        kb.activate();
        assert_eq!(kb.text, "!");
        assert_eq!(kb.layer, Layer::Symbols);
    }

    #[test]
    fn layouts_follow_the_xkb_code() {
        assert_eq!(Layout::from_xkb("es"), Layout::Spanish);
        assert_eq!(Layout::from_xkb("de"), Layout::Qwertz);
        assert_eq!(Layout::from_xkb("fr"), Layout::Azerty);
        assert_eq!(Layout::from_xkb("us"), Layout::Qwerty);
        // Rows are checked straight from the tables: the active layout is process-wide state.
        assert!(Layout::Azerty.lower()[1].starts_with('a'));
        assert_eq!(upper_of(Layout::Spanish.lower()[2]).chars().last(), Some('Ñ'));
    }
}
