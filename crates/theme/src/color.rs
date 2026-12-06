use serde::{Deserialize, Deserializer};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Color {
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }
    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }
    pub fn with_alpha_mul(self, k: f32) -> Self {
        Self { a: (self.a as f32 * k.clamp(0.0, 1.0)) as u8, ..self }
    }
    /// `#rgb`, `#rrggbb` o `#rrggbbaa`.
    pub fn parse(s: &str) -> Option<Self> {
        let h = s.trim().strip_prefix('#')?;
        let v = |i: usize| u8::from_str_radix(h.get(i..i + 2)?, 16).ok();
        match h.len() {
            3 => {
                let d = |i: usize| u8::from_str_radix(&h[i..i + 1], 16).ok().map(|x| x * 17);
                Some(Self::rgb(d(0)?, d(1)?, d(2)?))
            }
            6 => Some(Self::rgb(v(0)?, v(2)?, v(4)?)),
            8 => Some(Self::rgba(v(0)?, v(2)?, v(4)?, v(6)?)),
            _ => None,
        }
    }
}

/// Un color en el TOML es texto: puede ser literal o una referencia `$nombre`.
/// Se guarda sin resolver y `Theme::resolve` lo convierte.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ColorSpec(pub String);

impl<'de> Deserialize<'de> for ColorSpec {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        String::deserialize(d).map(ColorSpec)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_forms() {
        assert_eq!(Color::parse("#fff"), Some(Color::rgb(255, 255, 255)));
        assert_eq!(Color::parse("#102030"), Some(Color::rgb(16, 32, 48)));
        assert_eq!(Color::parse("#10203040"), Some(Color::rgba(16, 32, 48, 64)));
        assert_eq!(Color::parse("10203"), None);
        assert_eq!(Color::parse("#zzzzzz"), None);
    }
}
