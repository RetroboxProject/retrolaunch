//! Typed theme structure. Everything has a default so a user theme
//! can be minimal (ideally inheriting from another with `extends`).

use crate::color::{Color, ColorSpec};
use crate::ThemeError;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Meta {
    pub name: String,
    pub author: String,
    pub license: String,
    pub extends: String,
    /// Dark theme (affects automatic choices, not the colors).
    pub dark: bool,
}

/// Colors as written in the TOML (possibly with `$ref`).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
struct RawColors {
    bg_top: ColorSpec,
    bg_bottom: ColorSpec,
    pattern: ColorSpec,
    surface: ColorSpec,
    surface_alt: ColorSpec,
    text: ColorSpec,
    text_dim: ColorSpec,
    on_bg: ColorSpec,
    on_bg_dim: ColorSpec,
    accent: ColorSpec,
    accent_text: ColorSpec,
    overlay: ColorSpec,
    shadow: ColorSpec,
    tile_text: ColorSpec,
    tile_palette: Vec<ColorSpec>,
    #[serde(flatten)]
    extra: BTreeMap<String, ColorSpec>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Colors {
    pub bg_top: Color,
    pub bg_bottom: Color,
    /// Color of the background pattern shapes.
    pub pattern: Color,
    /// Pills, cards and panels.
    pub surface: Color,
    pub surface_alt: Color,
    pub text: Color,
    pub text_dim: Color,
    /// Text drawn directly on the background (outside pills/cards).
    pub on_bg: Color,
    pub on_bg_dim: Color,
    pub accent: Color,
    pub accent_text: Color,
    /// Veil that darkens the background under menus.
    pub overlay: Color,
    pub shadow: Color,
    /// Texto sobre iconos de color.
    pub tile_text: Color,
    /// System icon colors (one is picked per manufacturer).
    pub tile_palette: std::sync::Arc<[Color]>,
    /// Gamepad activity indicator while a button is held (default: `accent`).
    pub pad_active: Color,
    /// Gamepad activity indicator while HOTKEY is held (default: amber).
    pub pad_hotkey: Color,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct Metrics {
    pub radius_card: f32,
    pub radius_tile: f32,
    pub radius_row: f32,
    pub gap: f32,
    pub shadow_blur: f32,
    pub shadow_offset_y: f32,
    /// Outer screen margin.
    pub margin: f32,
}

impl Default for Metrics {
    fn default() -> Self {
        Self { radius_card: 22.0, radius_tile: 24.0, radius_row: 14.0, gap: 14.0, shadow_blur: 16.0, shadow_offset_y: 5.0, margin: 24.0 }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SystemsLayout {
    #[default]
    Grid,
    Carousel,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct Layout {
    pub systems: SystemsLayout,
    /// Columns/rows per page of the systems grid (3DS style).
    pub grid_cols: usize,
    pub grid_rows: usize,
}

impl Default for Layout {
    fn default() -> Self {
        Self { systems: SystemsLayout::Grid, grid_cols: 6, grid_rows: 3 }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Fonts {
    /// `builtin` or a path (relative to the theme) to a .ttf/.otf.
    pub regular: String,
    pub bold: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BackgroundKind {
    Solid,
    Gradient,
    /// Gradient + slanted parallelograms (like Cocoon).
    #[default]
    Pattern,
    /// Static theme image (or the user's wallpaper).
    Image,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct Background {
    pub kind: BackgroundKind,
    /// Image (relative to the theme) for `kind = "image"`.
    pub image: String,
    /// Size of the pattern parallelograms in design units.
    pub pattern_size: f32,
    /// Horizontal skew (0 = rectangles).
    pub pattern_skew: f32,
}

impl Default for Background {
    fn default() -> Self {
        Self { kind: BackgroundKind::Pattern, image: String::new(), pattern_size: 120.0, pattern_skew: 0.45 }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(from = "RawTheme")]
pub struct Theme {
    pub id: String,
    pub dir: Option<PathBuf>,
    pub meta: Meta,
    pub colors: Colors,
    pub metrics: Metrics,
    pub layout: Layout,
    pub fonts: Fonts,
    pub background: Background,
    raw_colors: RawColors,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct RawTheme {
    meta: Meta,
    colors: RawColors,
    metrics: Metrics,
    layout: Layout,
    fonts: Fonts,
    background: Background,
}

impl From<RawTheme> for Theme {
    fn from(r: RawTheme) -> Self {
        Theme {
            id: String::new(),
            dir: None,
            meta: r.meta,
            colors: Colors::default(),
            metrics: r.metrics,
            layout: r.layout,
            fonts: r.fonts,
            background: r.background,
            raw_colors: r.colors,
        }
    }
}

impl Theme {
    /// Converts the textual colors (literals or `$ref`) to [`Color`].
    pub(crate) fn resolve(&mut self) -> Result<(), ThemeError> {
        let raw = &self.raw_colors;
        let mut named: BTreeMap<&str, &str> = BTreeMap::new();
        for (k, v) in [
            ("bg_top", &raw.bg_top), ("bg_bottom", &raw.bg_bottom), ("pattern", &raw.pattern), ("surface", &raw.surface),
            ("surface_alt", &raw.surface_alt), ("text", &raw.text), ("text_dim", &raw.text_dim), ("on_bg", &raw.on_bg), ("on_bg_dim", &raw.on_bg_dim), ("accent", &raw.accent),
            ("accent_text", &raw.accent_text), ("overlay", &raw.overlay), ("shadow", &raw.shadow), ("tile_text", &raw.tile_text),
        ] {
            named.insert(k, v.0.as_str());
        }
        for (k, v) in &raw.extra {
            named.insert(k.as_str(), v.0.as_str());
        }
        let resolve = |spec: &str| -> Result<Color, ThemeError> {
            let mut cur = spec;
            for _ in 0..8 {
                match cur.strip_prefix('$') {
                    Some(name) => cur = named.get(name).copied().ok_or_else(|| ThemeError::BadColor(spec.to_string()))?,
                    None => return Color::parse(cur).ok_or_else(|| ThemeError::BadColor(spec.to_string())),
                }
            }
            Err(ThemeError::BadColor(spec.to_string()))
        };
        self.colors = Colors {
            bg_top: resolve(&raw.bg_top.0)?,
            bg_bottom: resolve(&raw.bg_bottom.0)?,
            pattern: resolve(&raw.pattern.0)?,
            surface: resolve(&raw.surface.0)?,
            surface_alt: resolve(&raw.surface_alt.0)?,
            text: resolve(&raw.text.0)?,
            text_dim: resolve(&raw.text_dim.0)?,
            on_bg: resolve(&raw.on_bg.0)?,
            on_bg_dim: resolve(&raw.on_bg_dim.0)?,
            accent: resolve(&raw.accent.0)?,
            accent_text: resolve(&raw.accent_text.0)?,
            overlay: resolve(&raw.overlay.0)?,
            shadow: resolve(&raw.shadow.0)?,
            tile_text: resolve(&raw.tile_text.0)?,
            tile_palette: raw.tile_palette.iter().map(|c| resolve(&c.0)).collect::<Result<Vec<_>, _>>()?.into(),
            pad_active: match raw.extra.get("pad_active") {
                Some(c) => resolve(&c.0)?,
                None => resolve(&raw.accent.0)?,
            },
            pad_hotkey: match raw.extra.get("pad_hotkey") {
                Some(c) => resolve(&c.0)?,
                None => Color::parse("#f5a623").unwrap_or_default(),
            },
        };
        if self.colors.tile_palette.is_empty() {
            self.colors.tile_palette = vec![self.colors.accent].into();
        }
        Ok(())
    }

    /// Stable icon color for a key (e.g. the manufacturer).
    pub fn tile_color(&self, key: &str) -> Color {
        let h = key.bytes().fold(7u32, |a, b| a.wrapping_mul(31).wrapping_add(b as u32));
        self.colors.tile_palette[h as usize % self.colors.tile_palette.len()]
    }
}
