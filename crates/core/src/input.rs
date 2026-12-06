//! Botones lógicos, con los nombres de EmulationStation (`es_input.cfg`).
//! Cada backend (teclado, mando, táctil, ratón) los produce a su manera.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Button {
    Up,
    Down,
    Left,
    Right,
    A,
    B,
    X,
    Y,
    Start,
    Select,
    /// L1
    PageUp,
    /// R1
    PageDown,
    L2,
    R2,
}

impl Button {
    pub fn name(self) -> &'static str {
        match self {
            Button::Up => "up",
            Button::Down => "down",
            Button::Left => "left",
            Button::Right => "right",
            Button::A => "a",
            Button::B => "b",
            Button::X => "x",
            Button::Y => "y",
            Button::Start => "start",
            Button::Select => "select",
            Button::PageUp => "pageup",
            Button::PageDown => "pagedown",
            Button::L2 => "l2",
            Button::R2 => "r2",
        }
    }
}
