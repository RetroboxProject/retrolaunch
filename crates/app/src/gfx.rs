//! SDL2 graphics backend: antialiased rounded shapes (tiny-skia, cached
//! as 9-slice textures and tinted with color-mod), text (fontdue + glyph
//! cache), vector icons, images loaded on threads and the theme background.
//! Everything in physical pixels; views scale with `k` (height / 720).

use crate::geom::{pt, Pt, Rect};
use retrolaunch_theme::{Background, BackgroundKind, Color};
use sdl2::pixels::{Color as SColor, PixelFormatEnum};
use sdl2::rect::{FRect, Rect as SRect};
use sdl2::render::{BlendMode, Canvas, Texture, TextureCreator};
use sdl2::video::{Window, WindowContext};
use std::collections::{HashMap, VecDeque};
use std::hash::{BuildHasherDefault, Hasher};

/// Cheap hasher for the small integer-like keys of the glyph and icon caches (SipHash is wasted on them).
#[derive(Default)]
struct FastHasher(u64);

impl Hasher for FastHasher {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        for b in bytes {
            self.0 = (self.0.rotate_left(5) ^ u64::from(*b)).wrapping_mul(0x517c_c1b7_2722_0a95);
        }
    }
    fn write_u32(&mut self, i: u32) {
        self.0 = (self.0.rotate_left(5) ^ u64::from(i)).wrapping_mul(0x517c_c1b7_2722_0a95);
    }
    fn write_u8(&mut self, i: u8) {
        self.write_u32(u32::from(i));
    }
    fn write_i32(&mut self, i: i32) {
        self.write_u32(i as u32);
    }
    fn write_usize(&mut self, i: usize) {
        self.write_u32(i as u32);
    }
}

type FastMap<K, V> = HashMap<K, V, BuildHasherDefault<FastHasher>>;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use tiny_skia as sk;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum FontId {
    Regular,
    Bold,
}

#[allow(dead_code)] // Play will be used by the launch button
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Icon {
    Apps,
    Gear,
    Power,
    Star,
    Play,
    ChevronLeft,
    ChevronRight,
    Gamepad,
    Dashboard,
    Speaker,
    Mic,
    Wifi,
    Ethernet,
    Headset,
    Keyboard,
    Bluetooth,
    Device,
}

#[allow(dead_code)] // Cover: for full-bleed backgrounds/box art
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fit {
    Contain,
    Cover,
}

struct Glyph {
    tex: Option<Texture<'static>>,
    w: f32,
    h: f32,
    xmin: f32,
    ymin: f32,
    advance: f32,
}

struct RoundTex {
    tex: Texture<'static>,
    r: i32,
}

enum ImgState {
    Loading,
    Failed,
    Ready { tex: Texture<'static>, w: f32, h: f32, last_used: u64 },
}

type ImgKey = (PathBuf, u8);
struct Decoded {
    key: ImgKey,
    rgba: Option<(u32, u32, Vec<u8>)>,
}

pub struct Gfx {
    pub canvas: Canvas<Window>,
    /// Transform of everything drawn until it is reset.
    pub fx: Fx,
    tc: &'static TextureCreator<WindowContext>,
    fonts: [fontdue::Font; 2],
    glyphs: FastMap<(FontId, u32, char), Glyph>,
    fills: HashMap<i32, RoundTex>,
    strokes: HashMap<(i32, i32), RoundTex>,
    shadows: HashMap<(i32, i32, i32, i32), Texture<'static>>,
    icons: FastMap<(Icon, i32), Texture<'static>>,
    svgs: FastMap<(crate::svg::Svg, i32), Texture<'static>>,
    images: HashMap<ImgKey, ImgState>,
    queue: VecDeque<ImgKey>,
    in_flight: usize,
    tx: Sender<Decoded>,
    rx: Receiver<Decoded>,
    frame: u64,
    background: Option<Texture<'static>>,
    /// The raw page picture last drawn by [`Gfx::pixels`], with its key.
    pixels_tex: Option<(u64, Texture<'static>)>,
}

fn sdl_color(c: Color) -> SColor {
    SColor::RGBA(c.r, c.g, c.b, c.a)
}

/// Appends an arc of circle `(cx, cy, r)` from `a0` to `a1` degrees (0° = east, clockwise on screen).
fn arc(pb: &mut sk::PathBuilder, cx: f32, cy: f32, r: f32, a0: f32, a1: f32) {
    let n = 24;
    for i in 0..=n {
        let a = (a0 + (a1 - a0) * i as f32 / n as f32).to_radians();
        let (x, y) = (cx + r * a.cos(), cy + r * a.sin());
        if i == 0 { pb.move_to(x, y) } else { pb.line_to(x, y) }
    }
}

fn rrect_path(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<sk::Path> {
    let r = r.min(w / 2.0).min(h / 2.0).max(0.0);
    let k = 0.552_284_8 * r;
    let mut pb = sk::PathBuilder::new();
    pb.move_to(x + r, y);
    pb.line_to(x + w - r, y);
    pb.cubic_to(x + w - r + k, y, x + w, y + r - k, x + w, y + r);
    pb.line_to(x + w, y + h - r);
    pb.cubic_to(x + w, y + h - r + k, x + w - r + k, y + h, x + w - r, y + h);
    pb.line_to(x + r, y + h);
    pb.cubic_to(x + r - k, y + h, x, y + h - r + k, x, y + h - r);
    pb.line_to(x, y + r);
    pb.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
    pb.close();
    pb.finish()
}

fn white_paint<'a>() -> sk::Paint<'a> {
    let mut p = sk::Paint::default();
    p.set_color_rgba8(255, 255, 255, 255);
    p.anti_alias = true;
    p
}

/// Converts a pixmap's coverage (alpha) into white RGBA with that alpha.
fn white_from_alpha(pm: &sk::Pixmap) -> Vec<u8> {
    pm.data().chunks_exact(4).flat_map(|p| [255, 255, 255, p[3]]).collect()
}

fn box_blur_alpha(buf: &mut [u8], w: usize, h: usize, radius: usize) {
    if radius == 0 {
        return;
    }
    let mut tmp = vec![0u8; buf.len()];
    for _ in 0..3 {
        // horizontal
        for y in 0..h {
            let row = &buf[y * w..(y + 1) * w];
            let mut sum: u32 = 0;
            let win = 2 * radius + 1;
            for &v in &row[..=radius.min(w - 1)] {
                sum += v as u32;
            }
            for x in 0..w {
                tmp[y * w + x] = (sum / win as u32) as u8;
                let add = x + radius + 1;
                if add < w {
                    sum += row[add] as u32;
                }
                if x >= radius {
                    sum -= row[x - radius] as u32;
                }
            }
        }
        // vertical
        for x in 0..w {
            let mut sum: u32 = 0;
            let win = 2 * radius + 1;
            for i in 0..=radius.min(h - 1) {
                sum += tmp[i * w + x] as u32;
            }
            for y in 0..h {
                buf[y * w + x] = (sum / win as u32) as u8;
                let add = y + radius + 1;
                if add < h {
                    sum += tmp[add * w + x] as u32;
                }
                if y >= radius {
                    sum -= tmp[(y - radius) * w + x] as u32;
                }
            }
        }
    }
}

/// A transform applied to everything drawn while it is set: fade, scale about a
/// pivot and a shift. Used for the menus' pop-in and for page transitions.
#[derive(Clone, Copy, Debug)]
pub struct Fx {
    pub alpha: f32,
    pub scale: f32,
    pub pivot: Pt,
    pub dx: f32,
    pub dy: f32,
}

impl Fx {
    pub const NONE: Fx = Fx { alpha: 1.0, scale: 1.0, pivot: Pt { x: 0.0, y: 0.0 }, dx: 0.0, dy: 0.0 };

    fn xy(&self, x: f32, y: f32) -> (f32, f32) {
        (self.pivot.x + (x - self.pivot.x) * self.scale + self.dx, self.pivot.y + (y - self.pivot.y) * self.scale + self.dy)
    }
    fn rect(&self, r: Rect) -> Rect {
        let (x, y) = self.xy(r.x, r.y);
        Rect::new(x, y, r.w * self.scale, r.h * self.scale)
    }
    fn color(&self, c: Color) -> Color {
        Color { a: (f32::from(c.a) * self.alpha.clamp(0.0, 1.0)).round() as u8, ..c }
    }
}

impl Gfx {
    pub fn new(canvas: Canvas<Window>, regular: Vec<u8>, bold: Vec<u8>) -> Result<Self, String> {
        // The texture creator lives for the whole program: it is leaked to get 'static textures.
        let tc: &'static TextureCreator<WindowContext> = Box::leak(Box::new(canvas.texture_creator()));
        let load = |d: Vec<u8>| fontdue::Font::from_bytes(d, fontdue::FontSettings::default()).map_err(|e| e.to_string());
        let (tx, rx) = channel();
        Ok(Self {
            canvas,
            tc,
            fonts: [load(regular)?, load(bold)?],
            glyphs: FastMap::default(),
            fills: HashMap::new(),
            strokes: HashMap::new(),
            shadows: HashMap::new(),
            icons: FastMap::default(),
            svgs: FastMap::default(),
            fx: Fx::NONE,
            images: HashMap::new(),
            queue: VecDeque::new(),
            in_flight: 0,
            tx,
            rx,
            frame: 0,
            background: None,
            pixels_tex: None,
        })
    }

    pub fn set_fonts(&mut self, regular: Vec<u8>, bold: Vec<u8>) {
        let load = |d: Vec<u8>| fontdue::Font::from_bytes(d, fontdue::FontSettings::default()).ok();
        if let (Some(r), Some(b)) = (load(regular), load(bold)) {
            self.fonts = [r, b];
            self.clear_glyphs();
        }
    }

    fn clear_glyphs(&mut self) {
        for (_, g) in self.glyphs.drain() {
            if let Some(t) = g.tex {
                drop(t);
            }
        }
    }

    pub fn size(&self) -> (u32, u32) {
        self.canvas.output_size().unwrap_or((1280, 720))
    }

    pub fn begin_frame(&mut self) {
        self.frame += 1;
        self.pump_images();
        self.canvas.set_clip_rect(None);
    }

    // ---------------------------------------------------------------- formas

    fn texture_from_rgba(&self, w: u32, h: u32, rgba: &[u8]) -> Option<Texture<'static>> {
        let mut t = self.tc.create_texture_static(PixelFormatEnum::RGBA32, w, h).ok()?;
        t.update(None, rgba, (w * 4) as usize).ok()?;
        t.set_blend_mode(BlendMode::BLEND);
        Some(t)
    }

    fn round_fill_tex(&mut self, r: i32) -> &RoundTex {
        if !self.fills.contains_key(&r) {
            let side = (2 * r + 2).max(2) as u32;
            let mut pm = sk::Pixmap::new(side, side).unwrap();
            if let Some(path) = rrect_path(0.0, 0.0, side as f32, side as f32, r as f32) {
                pm.fill_path(&path, &white_paint(), sk::FillRule::Winding, sk::Transform::identity(), None);
            }
            let tex = self.texture_from_rgba(side, side, &white_from_alpha(&pm)).expect("texture");
            self.fills.insert(r, RoundTex { tex, r });
        }
        &self.fills[&r]
    }

    fn round_stroke_tex(&mut self, r: i32, width: i32) -> &RoundTex {
        let key = (r, width);
        if !self.strokes.contains_key(&key) {
            let side = (2 * r + 2).max(2) as u32;
            let mut pm = sk::Pixmap::new(side, side).unwrap();
            let hw = width as f32 / 2.0;
            if let Some(path) = rrect_path(hw, hw, side as f32 - width as f32, side as f32 - width as f32, (r as f32 - hw).max(0.0)) {
                let stroke = sk::Stroke { width: width as f32, ..Default::default() };
                pm.stroke_path(&path, &white_paint(), &stroke, sk::Transform::identity(), None);
            }
            let tex = self.texture_from_rgba(side, side, &white_from_alpha(&pm)).expect("texture");
            self.strokes.insert(key, RoundTex { tex, r });
        }
        &self.strokes[&key]
    }

    fn copy9(canvas: &mut Canvas<Window>, rt: &mut RoundTex, d: Rect, color: Color, center: bool) {
        let side = rt.tex.query().width as i32;
        let r = rt.r;
        let rr = (r as f32).min(d.w / 2.0).min(d.h / 2.0);
        rt.tex.set_color_mod(color.r, color.g, color.b);
        rt.tex.set_alpha_mod(color.a);
        let xs = [0, r, side - r, side];
        let ys = [0, r, side - r, side];
        let dx = [d.x, d.x + rr, d.right() - rr, d.right()];
        let dy = [d.y, d.y + rr, d.bottom() - rr, d.bottom()];
        for j in 0..3 {
            for i in 0..3 {
                if i == 1 && j == 1 && !center {
                    continue;
                }
                let (sw, sh) = (xs[i + 1] - xs[i], ys[j + 1] - ys[j]);
                let (dw, dh) = (dx[i + 1] - dx[i], dy[j + 1] - dy[j]);
                if sw <= 0 || sh <= 0 || dw <= 0.0 || dh <= 0.0 {
                    continue;
                }
                let _ = canvas.copy_f(&rt.tex, SRect::new(xs[i], ys[j], sw as u32, sh as u32), FRect::new(dx[i], dy[j], dw, dh));
            }
        }
    }

    pub fn fill_rrect(&mut self, rect: Rect, radius: f32, color: Color) {
        let (rect, radius, color) = (self.fx.rect(rect), radius * self.fx.scale, self.fx.color(color));
        if rect.w <= 0.0 || rect.h <= 0.0 || color.a == 0 {
            return;
        }
        let r = radius.min(rect.w / 2.0).min(rect.h / 2.0).round().max(0.0) as i32;
        if r == 0 {
            self.canvas.set_blend_mode(BlendMode::BLEND);
            self.canvas.set_draw_color(sdl_color(color));
            let _ = self.canvas.fill_frect(FRect::new(rect.x, rect.y, rect.w, rect.h));
            return;
        }
        self.round_fill_tex(r);
        let rt = self.fills.get_mut(&r).unwrap();
        Self::copy9(&mut self.canvas, rt, rect, color, true);
    }

    pub fn stroke_rrect(&mut self, rect: Rect, radius: f32, width: f32, color: Color) {
        let (rect, radius, width, color) = (self.fx.rect(rect), radius * self.fx.scale, width * self.fx.scale, self.fx.color(color));
        if rect.w <= 0.0 || rect.h <= 0.0 || color.a == 0 {
            return;
        }
        let r = radius.min(rect.w / 2.0).min(rect.h / 2.0).round().max(1.0) as i32;
        let wpx = width.round().max(1.0) as i32;
        self.round_stroke_tex(r, wpx);
        let rt = self.strokes.get_mut(&(r, wpx)).unwrap();
        Self::copy9(&mut self.canvas, rt, rect, color, false);
    }

    pub fn circle(&mut self, c: Pt, radius: f32, color: Color) {
        self.fill_rrect(Rect::from_center(c, radius * 2.0, radius * 2.0), radius, color);
    }

    /// Thick line with round caps (like a row of circles).
    pub fn line(&mut self, a: Pt, b: Pt, width: f32, color: Color) {
        let len = ((b.x - a.x).powi(2) + (b.y - a.y).powi(2)).sqrt();
        let step = (width / 3.0).max(0.8);
        let n = (len / step).ceil().max(1.0) as i32;
        for i in 0..=n {
            let t = i as f32 / n as f32;
            self.circle(pt(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t), width / 2.0, color);
        }
    }

    /// Sombra suave (rrect desenfocado) bajo `rect`.
    pub fn shadow(&mut self, rect: Rect, radius: f32, blur: f32, dy: f32, color: Color) {
        // The cached blur is made at the nominal (unscaled) size and stretched, so a scale
        // animation never blurs a new texture.
        let sc = self.fx.scale;
        let nominal = rect;
        let (rect, dy, color) = (self.fx.rect(rect), dy * sc, self.fx.color(color));
        if color.a == 0 || rect.w < 2.0 || rect.h < 2.0 {
            return;
        }
        let b = blur.round().max(1.0) as i32;
        // Sizes are rounded to steps of 16 px and the blurred texture stretched to fit.
        let q = |v: f32| ((v / 16.0).round() as i32 * 16).max(16);
        let (qw, qh) = (q(nominal.w), q(nominal.h));
        let (sx, sy) = (rect.w / qw as f32, rect.h / qh as f32);
        let key = (qw, qh, radius.round() as i32, b);
        let pad = b * 2;
        if !self.shadows.contains_key(&key) {
            let (w, h) = ((key.0 + 2 * pad) as u32, (key.1 + 2 * pad) as u32);
            let mut pm = sk::Pixmap::new(w, h).unwrap();
            if let Some(path) = rrect_path(pad as f32, pad as f32, key.0 as f32, key.1 as f32, radius) {
                pm.fill_path(&path, &white_paint(), sk::FillRule::Winding, sk::Transform::identity(), None);
            }
            let mut alpha: Vec<u8> = pm.data().chunks_exact(4).map(|p| p[3]).collect();
            box_blur_alpha(&mut alpha, w as usize, h as usize, (b as usize / 2).max(1));
            let rgba: Vec<u8> = alpha.iter().flat_map(|a| [255, 255, 255, *a]).collect();
            if let Some(t) = self.texture_from_rgba(w, h, &rgba) {
                if self.shadows.len() > 200 {
                    for (_, t) in self.shadows.drain() {
                        drop(t);
                    }
                }
                self.shadows.insert(key, t);
            }
        }
        if let Some(t) = self.shadows.get_mut(&key) {
            t.set_color_mod(color.r, color.g, color.b);
            t.set_alpha_mod(color.a);
            let _ = self.canvas.copy_f(t, None, FRect::new(rect.x - pad as f32 * sx, rect.y + dy - pad as f32 * sy, (key.0 + 2 * pad) as f32 * sx, (key.1 + 2 * pad) as f32 * sy));
        }
    }

    pub fn clip(&mut self, r: Option<Rect>) {
        let r = r.map(|r| self.fx.rect(r));
        self.canvas.set_clip_rect(r.map(|r| SRect::new(r.x.floor() as i32, r.y.floor() as i32, r.w.ceil().max(1.0) as u32, r.h.ceil().max(1.0) as u32)));
    }

    // ----------------------------------------------------------------- text

    fn glyph(&mut self, font: FontId, px: u32, c: char) -> &Glyph {
        let key = (font, px, c);
        if !self.glyphs.contains_key(&key) {
            let f = &self.fonts[font as usize];
            let (m, bitmap) = f.rasterize(c, px as f32);
            let tex = if m.width > 0 && m.height > 0 {
                let rgba: Vec<u8> = bitmap.iter().flat_map(|a| [255, 255, 255, *a]).collect();
                self.texture_from_rgba(m.width as u32, m.height as u32, &rgba)
            } else {
                None
            };
            self.glyphs.insert(key, Glyph { tex, w: m.width as f32, h: m.height as f32, xmin: m.xmin as f32, ymin: m.ymin as f32, advance: m.advance_width });
        }
        &self.glyphs[&key]
    }

    pub fn text_width(&mut self, s: &str, font: FontId, px: f32) -> f32 {
        let p = px.round().max(1.0) as u32;
        let mut w = 0.0;
        let mut prev: Option<char> = None;
        for c in s.chars() {
            if let Some(pc) = prev {
                w += self.fonts[font as usize].horizontal_kern(pc, c, p as f32).unwrap_or(0.0);
            }
            w += self.glyph(font, p, c).advance;
            prev = Some(c);
        }
        w
    }

    pub fn line_height(&self, font: FontId, px: f32) -> f32 {
        self.fonts[font as usize].horizontal_line_metrics(px).map_or(px * 1.25, |m| m.new_line_size)
    }

    /// Draws a line with its top-left corner at `(x, y)`; returns the width.
    pub fn text(&mut self, s: &str, font: FontId, px: f32, color: Color, x: f32, y: f32) -> f32 {
        // Glyphs are rasterised once at the nominal size and scaled on the GPU, so a scale
        // animation never makes new glyph textures.
        let scale = self.fx.scale;
        let ((x, y), color) = (self.fx.xy(x, y), self.fx.color(color));
        let p = px.round().max(1.0) as u32;
        let ascent = self.fonts[font as usize].horizontal_line_metrics(p as f32).map_or(p as f32 * 0.95, |m| m.ascent);
        let base = y + ascent * scale;
        let mut pen = x;
        let mut prev: Option<char> = None;
        for c in s.chars() {
            if let Some(pc) = prev {
                pen += self.fonts[font as usize].horizontal_kern(pc, c, p as f32).unwrap_or(0.0) * scale;
            }
            self.glyph(font, p, c);
            let Some(g) = self.glyphs.get_mut(&(font, p, c)) else { continue };
            let (gw, gh, xmin, ymin, adv) = (g.w * scale, g.h * scale, g.xmin * scale, g.ymin * scale, g.advance * scale);
            if let Some(t) = g.tex.as_mut() {
                t.set_color_mod(color.r, color.g, color.b);
                t.set_alpha_mod(color.a);
                let _ = self.canvas.copy_f(t, None, FRect::new((pen + xmin).round(), (base - gh - ymin).round(), gw, gh));
            }
            pen += adv;
            prev = Some(c);
        }
        (pen - x) / scale
    }

    /// Anchored text: `ax`/`ay` in 0..1 (0 = left/top, .5 = center, 1 = right/bottom).
    #[allow(clippy::too_many_arguments)] // text, style and anchor are all independent drawing inputs
    pub fn text_anchored(&mut self, s: &str, font: FontId, px: f32, color: Color, at: Pt, ax: f32, ay: f32) -> Rect {
        let w = self.text_width(s, font, px);
        let h = self.line_height(font, px);
        let (x, y) = (at.x - w * ax, at.y - h * ay);
        self.text(s, font, px, color, x, y);
        Rect::new(x, y, w, h)
    }

    pub fn ellipsize(&mut self, s: &str, font: FontId, px: f32, max_w: f32) -> String {
        if self.text_width(s, font, px) <= max_w {
            return s.to_string();
        }
        // Longest prefix that fits with the ellipsis (widths only grow with the length).
        let chars: Vec<char> = s.chars().collect();
        let cut = |n: usize| chars[..n].iter().collect::<String>().trim_end().to_string() + "…";
        let (mut lo, mut hi) = (0, chars.len());
        while lo < hi {
            let mid = (lo + hi).div_ceil(2);
            if self.text_width(&cut(mid), font, px) <= max_w {
                lo = mid;
            } else {
                hi = mid - 1;
            }
        }
        cut(lo)
    }

    pub fn text_fit(&mut self, s: &str, font: FontId, px: f32, color: Color, rect: Rect, ax: f32) -> f32 {
        let full = self.text_width(s, font, px);
        let (t, w) = if full <= rect.w {
            (std::borrow::Cow::Borrowed(s), full)
        } else {
            let t = self.ellipsize(s, font, px, rect.w);
            let w = self.text_width(&t, font, px);
            (std::borrow::Cow::Owned(t), w)
        };
        let h = self.line_height(font, px);
        self.text(&t, font, px, color, rect.x + (rect.w - w) * ax, rect.y + (rect.h - h) / 2.0);
        w
    }

    /// Paragraph with word wrapping; returns the height used.
    pub fn text_wrapped(&mut self, s: &str, font: FontId, px: f32, color: Color, rect: Rect, max_lines: usize) -> f32 {
        let lh = self.line_height(font, px);
        let mut y = rect.y;
        let mut lines = 0;
        for para in s.split('\n') {
            let mut line = String::new();
            for word in para.split_whitespace() {
                let cand = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
                if self.text_width(&cand, font, px) > rect.w && !line.is_empty() {
                    self.text(&line, font, px, color, rect.x, y);
                    y += lh;
                    lines += 1;
                    if lines >= max_lines || y + lh > rect.bottom() + 0.5 {
                        return y - rect.y;
                    }
                    line = word.to_string();
                } else {
                    line = cand;
                }
            }
            if !line.is_empty() {
                self.text(&line, font, px, color, rect.x, y);
            }
            y += lh;
            lines += 1;
            if lines >= max_lines || y + lh > rect.bottom() + 0.5 {
                break;
            }
        }
        y - rect.y
    }

    // ---------------------------------------------------------------- iconos

    fn icon_path(icon: Icon, s: f32) -> (Vec<(sk::Path, bool)>, Option<f32>) {
        // Devuelve rutas (path, fill=true / stroke=false) en un lienzo s×s.
        let mut out = Vec::new();
        let u = s / 24.0;
        match icon {
            Icon::Apps => {
                for (cx, cy) in [(4.0, 4.0), (14.0, 4.0), (4.0, 14.0), (14.0, 14.0)] {
                    if let Some(p) = rrect_path(cx * u, cy * u, 6.0 * u, 6.0 * u, 2.0 * u) {
                        out.push((p, true));
                    }
                }
            }
            Icon::Gear => {
                let c = s / 2.0;
                let mut pb = sk::PathBuilder::new();
                pb.push_circle(c, c, 7.0 * u);
                if let Some(p) = pb.finish() {
                    out.push((p, true));
                }
                for i in 0..8 {
                    let a = i as f32 * std::f32::consts::FRAC_PI_4;
                    let (sn, cs) = a.sin_cos();
                    let mut pb = sk::PathBuilder::new();
                    let (w, r0, r1) = (2.2 * u, 6.0 * u, 10.5 * u);
                    let p = |r: f32, d: f32| (c + cs * r - sn * d, c + sn * r + cs * d);
                    let pts = [p(r0, -w), p(r1, -w), p(r1, w), p(r0, w)];
                    pb.move_to(pts[0].0, pts[0].1);
                    for q in &pts[1..] {
                        pb.line_to(q.0, q.1);
                    }
                    pb.close();
                    if let Some(p) = pb.finish() {
                        out.push((p, true));
                    }
                }
                // central hole: resolved by erasing with alpha (EvenOdd in the same path)
                let mut pb = sk::PathBuilder::new();
                pb.push_circle(c, c, 3.2 * u);
                if let Some(p) = pb.finish() {
                    out.push((p, false));
                }
            }
            Icon::Power => {
                let c = s / 2.0;
                let mut pb = sk::PathBuilder::new();
                // ~300° arc: approximated with segments
                let r = 8.0 * u;
                let n = 40;
                for i in 0..=n {
                    let a = (-60.0f32 + 300.0 * i as f32 / n as f32).to_radians() - std::f32::consts::FRAC_PI_2;
                    let (x, y) = (c + r * a.cos(), c + 1.0 * u + r * a.sin());
                    if i == 0 { pb.move_to(x, y) } else { pb.line_to(x, y) }
                }
                if let Some(p) = pb.finish() {
                    out.push((p, false));
                }
                let mut pb = sk::PathBuilder::new();
                pb.move_to(c, 3.0 * u);
                pb.line_to(c, 12.0 * u);
                if let Some(p) = pb.finish() {
                    out.push((p, false));
                }
                return (out, Some(2.6 * u));
            }
            Icon::Star => {
                let c = s / 2.0;
                let mut pb = sk::PathBuilder::new();
                for i in 0..10 {
                    let r = if i % 2 == 0 { 11.0 * u } else { 4.6 * u };
                    let a = i as f32 * std::f32::consts::PI / 5.0 - std::f32::consts::FRAC_PI_2;
                    let (x, y) = (c + r * a.cos(), c + 0.8 * u + r * a.sin());
                    if i == 0 { pb.move_to(x, y) } else { pb.line_to(x, y) }
                }
                pb.close();
                if let Some(p) = pb.finish() {
                    out.push((p, true));
                }
            }
            Icon::Play => {
                let mut pb = sk::PathBuilder::new();
                pb.move_to(7.0 * u, 4.0 * u);
                pb.line_to(20.0 * u, 12.0 * u);
                pb.line_to(7.0 * u, 20.0 * u);
                pb.close();
                if let Some(p) = pb.finish() {
                    out.push((p, true));
                }
            }
            Icon::ChevronLeft | Icon::ChevronRight => {
                let mut pb = sk::PathBuilder::new();
                let (a, b) = if icon == Icon::ChevronLeft { (15.0, 9.0) } else { (9.0, 15.0) };
                pb.move_to(a * u, 5.0 * u);
                pb.line_to(b * u, 12.0 * u);
                pb.line_to(a * u, 19.0 * u);
                if let Some(p) = pb.finish() {
                    out.push((p, false));
                }
                return (out, Some(3.0 * u));
            }
            Icon::Gamepad => {
                if let Some(p) = rrect_path(2.0 * u, 6.0 * u, 20.0 * u, 12.0 * u, 6.0 * u) {
                    out.push((p, true));
                }
                for (x, y, w, h) in [(6.0, 10.5, 5.0, 1.8), (7.6, 8.9, 1.8, 5.0)] {
                    if let Some(p) = rrect_path(x * u, y * u, w * u, h * u, 0.6 * u) {
                        out.push((p, false));
                    }
                }
                let mut pb = sk::PathBuilder::new();
                pb.push_circle(16.0 * u, 10.0 * u, 1.3 * u);
                pb.push_circle(18.5 * u, 13.0 * u, 1.3 * u);
                if let Some(p) = pb.finish() {
                    out.push((p, false));
                }
            }
            Icon::Speaker => {
                let mut pb = sk::PathBuilder::new();
                for (i, (x, y)) in [(3.0, 9.0), (7.0, 9.0), (12.0, 4.5), (12.0, 19.5), (7.0, 15.0), (3.0, 15.0)].into_iter().enumerate() {
                    if i == 0 { pb.move_to(x * u, y * u) } else { pb.line_to(x * u, y * u) }
                }
                pb.close();
                if let Some(p) = pb.finish() {
                    out.push((p, true));
                }
                for r in [4.5, 8.0] {
                    let mut pb = sk::PathBuilder::new();
                    arc(&mut pb, 12.0 * u, 12.0 * u, r * u, -50.0, 50.0);
                    if let Some(p) = pb.finish() {
                        out.push((p, false));
                    }
                }
                return (out, Some(1.9 * u));
            }
            Icon::Mic => {
                if let Some(p) = rrect_path(8.5 * u, 2.5 * u, 7.0 * u, 12.0 * u, 3.5 * u) {
                    out.push((p, true));
                }
                let mut pb = sk::PathBuilder::new();
                arc(&mut pb, 12.0 * u, 11.0 * u, 6.5 * u, 0.0, 180.0);
                if let Some(p) = pb.finish() {
                    out.push((p, false));
                }
                let mut pb = sk::PathBuilder::new();
                pb.move_to(12.0 * u, 17.5 * u);
                pb.line_to(12.0 * u, 21.0 * u);
                pb.move_to(8.5 * u, 21.0 * u);
                pb.line_to(15.5 * u, 21.0 * u);
                if let Some(p) = pb.finish() {
                    out.push((p, false));
                }
                return (out, Some(1.9 * u));
            }
            Icon::Wifi => {
                for r in [5.0, 9.0, 13.0] {
                    let mut pb = sk::PathBuilder::new();
                    arc(&mut pb, 12.0 * u, 19.5 * u, r * u, -135.0, -45.0);
                    if let Some(p) = pb.finish() {
                        out.push((p, false));
                    }
                }
                let mut pb = sk::PathBuilder::new();
                pb.push_circle(12.0 * u, 19.0 * u, 1.7 * u);
                if let Some(p) = pb.finish() {
                    out.push((p, true));
                }
                return (out, Some(2.0 * u));
            }
            Icon::Ethernet => {
                if let Some(p) = rrect_path(3.5 * u, 5.0 * u, 17.0 * u, 11.0 * u, 2.0 * u) {
                    out.push((p, false));
                }
                let mut pb = sk::PathBuilder::new();
                for x in [8.0, 12.0, 16.0] {
                    pb.move_to(x * u, 9.0 * u);
                    pb.line_to(x * u, 12.5 * u);
                }
                pb.move_to(12.0 * u, 16.0 * u);
                pb.line_to(12.0 * u, 20.0 * u);
                pb.move_to(8.0 * u, 20.0 * u);
                pb.line_to(16.0 * u, 20.0 * u);
                if let Some(p) = pb.finish() {
                    out.push((p, false));
                }
                return (out, Some(1.9 * u));
            }
            Icon::Headset => {
                let mut pb = sk::PathBuilder::new();
                arc(&mut pb, 12.0 * u, 13.0 * u, 8.0 * u, 180.0, 360.0);
                if let Some(p) = pb.finish() {
                    out.push((p, false));
                }
                for x in [3.0, 17.0] {
                    if let Some(p) = rrect_path(x * u, 12.5 * u, 4.0 * u, 7.5 * u, 1.8 * u) {
                        out.push((p, true));
                    }
                }
                return (out, Some(2.0 * u));
            }
            Icon::Keyboard => {
                if let Some(p) = rrect_path(2.0 * u, 6.0 * u, 20.0 * u, 12.0 * u, 2.5 * u) {
                    out.push((p, false));
                }
                for (x, y, w) in [(5.0, 9.0, 2.0), (9.0, 9.0, 2.0), (13.0, 9.0, 2.0), (17.0, 9.0, 2.0), (5.0, 12.5, 2.0), (17.0, 12.5, 2.0), (8.5, 12.5, 7.0)] {
                    if let Some(p) = rrect_path(x * u, y * u, w * u, 2.0 * u, 0.6 * u) {
                        out.push((p, true));
                    }
                }
                return (out, Some(1.8 * u));
            }
            Icon::Bluetooth => {
                let mut pb = sk::PathBuilder::new();
                for (i, (x, y)) in [(7.0, 7.5), (17.0, 16.5), (12.0, 21.0), (12.0, 3.0), (17.0, 7.5), (7.0, 16.5)].into_iter().enumerate() {
                    if i == 0 { pb.move_to(x * u, y * u) } else { pb.line_to(x * u, y * u) }
                }
                if let Some(p) = pb.finish() {
                    out.push((p, false));
                }
                return (out, Some(2.0 * u));
            }
            Icon::Device => {
                if let Some(p) = rrect_path(6.0 * u, 2.5 * u, 12.0 * u, 19.0 * u, 3.0 * u) {
                    out.push((p, false));
                }
                let mut pb = sk::PathBuilder::new();
                pb.push_circle(12.0 * u, 17.5 * u, 1.3 * u);
                if let Some(p) = pb.finish() {
                    out.push((p, true));
                }
                return (out, Some(1.9 * u));
            }
            Icon::Dashboard => {
                for (x, y, w, h) in [(3.0, 3.0, 11.0, 8.0), (16.0, 3.0, 5.0, 8.0), (3.0, 13.0, 5.0, 8.0), (10.0, 13.0, 11.0, 8.0)] {
                    if let Some(p) = rrect_path(x * u, y * u, w * u, h * u, 2.2 * u) {
                        out.push((p, true));
                    }
                }
            }
        }
        (out, None)
    }

    fn ensure_icon(&mut self, icon: Icon, px: i32) {
        if !self.icons.contains_key(&(icon, px)) {
            let s = px.max(4) as u32;
            let mut pm = sk::Pixmap::new(s, s).unwrap();
            let (paths, stroke_w) = Self::icon_path(icon, s as f32);
            let u = s as f32 / 24.0;
            for (path, fill) in &paths {
                if *fill {
                    pm.fill_path(path, &white_paint(), sk::FillRule::Winding, sk::Transform::identity(), None);
                } else if icon == Icon::Gear || icon == Icon::Gamepad {
                    // "holes": erased from the icon with a Clear-mode brush
                    let mut p = white_paint();
                    p.blend_mode = sk::BlendMode::Clear;
                    pm.fill_path(path, &p, sk::FillRule::Winding, sk::Transform::identity(), None);
                } else {
                    let stroke = sk::Stroke { width: stroke_w.unwrap_or(2.0 * u), line_cap: sk::LineCap::Round, line_join: sk::LineJoin::Round, ..Default::default() };
                    pm.stroke_path(path, &white_paint(), &stroke, sk::Transform::identity(), None);
                }
            }
            if let Some(t) = self.texture_from_rgba(s, s, &white_from_alpha(&pm)) {
                self.icons.insert((icon, px), t);
            }
        }
    }

    pub fn icon(&mut self, icon: Icon, rect: Rect, color: Color) {
        // Every controller icon is the one of the Controllers menu entry.
        if icon == Icon::Gamepad {
            self.svg(crate::svg::Svg::Gamepad, rect, color);
            return;
        }
        // Rasterised at the nominal size (see `text`), drawn at the scaled one.
        let px = rect.w.min(rect.h).round() as i32;
        let (rect, color) = (self.fx.rect(rect), self.fx.color(color));
        let side = rect.w.min(rect.h);
        let r = Rect::from_center(rect.center(), side, side);
        self.ensure_icon(icon, px);
        if let Some(t) = self.icons.get_mut(&(icon, px)) {
            t.set_color_mod(color.r, color.g, color.b);
            t.set_alpha_mod(color.a);
            let _ = self.canvas.copy_f(t, None, FRect::new(r.x, r.y, r.w, r.h));
        }
    }

    /// Draws a vector icon tinted `color` into the largest square of `rect`.
    pub fn svg(&mut self, icon: crate::svg::Svg, rect: Rect, color: Color) {
        let px = rect.w.min(rect.h).round() as i32;
        let (rect, color) = (self.fx.rect(rect), self.fx.color(color));
        let side = rect.w.min(rect.h);
        let r = Rect::from_center(rect.center(), side, side);
        if !self.svgs.contains_key(&(icon, px)) {
            let side = px.max(4) as u32;
            if let Some(t) = icon.render(side).and_then(|rgba| self.texture_from_rgba(side, side, &rgba)) {
                self.svgs.insert((icon, px), t);
            }
        }
        if let Some(t) = self.svgs.get_mut(&(icon, px)) {
            t.set_color_mod(color.r, color.g, color.b);
            t.set_alpha_mod(color.a);
            let _ = self.canvas.copy_f(t, None, FRect::new(r.x, r.y, r.w, r.h));
        }
    }

    // ------------------------------------------------------------- images

    /// Draws the image if already loaded (requests it in the background otherwise).
    /// `round` = % of the short side used to round the corners (0 = none).
    pub fn image(&mut self, path: &Path, rect: Rect, fit: Fit, round: u8) -> bool {
        let (rect, alpha) = (self.fx.rect(rect), (255.0 * self.fx.alpha.clamp(0.0, 1.0)).round() as u8);
        let key: ImgKey = (path.to_path_buf(), round);
        match self.images.get_mut(&key) {
            None => {
                self.images.insert(key.clone(), ImgState::Loading);
                self.queue.push_back(key);
                self.start_loads();
                false
            }
            Some(ImgState::Ready { tex, w, h, last_used }) => {
                *last_used = self.frame;
                let (iw, ih) = (*w, *h);
                let (src, dst) = match fit {
                    Fit::Contain => {
                        let k = (rect.w / iw).min(rect.h / ih);
                        (None, Rect::from_center(rect.center(), iw * k, ih * k))
                    }
                    Fit::Cover => {
                        let k = (rect.w / iw).max(rect.h / ih);
                        let (vw, vh) = (rect.w / k, rect.h / k);
                        (Some(SRect::new(((iw - vw) / 2.0) as i32, ((ih - vh) / 2.0) as i32, vw as u32, vh as u32)), rect)
                    }
                };
                tex.set_color_mod(255, 255, 255);
                tex.set_alpha_mod(alpha);
                let _ = self.canvas.copy_f(tex, src, FRect::new(dst.x, dst.y, dst.w, dst.h));
                true
            }
            Some(_) => false,
        }
    }

    fn start_loads(&mut self) {
        while self.in_flight < 6 {
            let Some(key) = self.queue.pop_front() else { break };
            self.in_flight += 1;
            let tx = self.tx.clone();
            std::thread::spawn(move || {
                let rgba = open_image(&key.0).map(|mut img| {
                    let (w, h) = img.dimensions();
                    let max = 640.0 / w.max(h) as f32;
                    if max < 1.0 {
                        img = image::imageops::resize(&img, (w as f32 * max).max(1.0) as u32, (h as f32 * max).max(1.0) as u32, image::imageops::FilterType::Triangle);
                    }
                    let (w, h) = img.dimensions();
                    let mut data = img.into_raw();
                    if key.1 > 0 {
                        round_corners(&mut data, w, h, (w.min(h) as f32 * key.1 as f32 / 100.0).max(1.0));
                    }
                    (w, h, data)
                });
                let _ = tx.send(Decoded { key, rgba });
            });
        }
    }

    fn pump_images(&mut self) {
        let mut budget = 4;
        while budget > 0 {
            let Ok(d) = self.rx.try_recv() else { break };
            budget -= 1;
            self.in_flight = self.in_flight.saturating_sub(1);
            let state = match d.rgba.and_then(|(w, h, data)| self.texture_from_rgba(w, h, &data).map(|t| (t, w, h))) {
                Some((tex, w, h)) => ImgState::Ready { tex, w: w as f32, h: h as f32, last_used: self.frame },
                None => ImgState::Failed,
            };
            self.images.insert(d.key, state);
        }
        self.start_loads();
        // Simple LRU eviction.
        if self.images.len() > 320 {
            let mut used: Vec<(u64, ImgKey)> = self.images.iter().filter_map(|(k, v)| if let ImgState::Ready { last_used, .. } = v { Some((*last_used, k.clone())) } else { None }).collect();
            used.sort_by_key(|u| u.0);
            for (_, k) in used.into_iter().take(80) {
                if let Some(ImgState::Ready { tex, .. }) = self.images.remove(&k) {
                    drop(tex);
                }
            }
        }
    }

    /// Draws a picture given as BGRA bytes (`ARGB8888` on little endian) into `rect`.
    /// `key` names the picture: the texture is rebuilt only when it changes.
    pub fn pixels(&mut self, key: u64, w: u32, h: u32, bgra: &[u8], rect: Rect) {
        if self.pixels_tex.as_ref().is_none_or(|(k, _)| *k != key) {
            let tex = self.tc.create_texture_static(PixelFormatEnum::ARGB8888, w, h).ok().and_then(|mut t| t.update(None, bgra, (w * 4) as usize).ok().map(|()| t));
            self.pixels_tex = tex.map(|t| (key, t));
        }
        if let Some((_, t)) = &self.pixels_tex {
            let _ = self.canvas.copy_f(t, None, FRect::new(rect.x, rect.y, rect.w, rect.h));
        }
    }

    pub fn images_pending(&self) -> bool {
        self.in_flight > 0 || !self.queue.is_empty()
    }

    // ----------------------------------------------------------------- fondo

    /// (Re)builds the theme background when theme or size change.
    pub fn build_background(&mut self, bg: &Background, top: Color, bottom: Color, pattern: Color, k: f32, wallpaper: Option<&Path>) {
        let (w, h) = self.size();
        let mut pm = sk::Pixmap::new(w.max(1), h.max(1)).unwrap();
        let c = |c: Color| sk::Color::from_rgba8(c.r, c.g, c.b, c.a);
        let shader = sk::LinearGradient::new(
            sk::Point::from_xy(0.0, 0.0),
            sk::Point::from_xy(0.0, h as f32),
            vec![sk::GradientStop::new(0.0, c(top)), sk::GradientStop::new(1.0, c(bottom))],
            sk::SpreadMode::Pad,
            sk::Transform::identity(),
        )
        .unwrap_or(sk::Shader::SolidColor(c(top)));
        let paint = sk::Paint { shader, ..sk::Paint::default() };
        if let Some(r) = sk::Rect::from_xywh(0.0, 0.0, w as f32, h as f32) {
            pm.fill_rect(r, &paint, sk::Transform::identity(), None);
        }
        let wallpaper_img = wallpaper.and_then(|p| image::open(p).ok()).map(|i| i.to_rgba8());
        let mut p2 = white_paint();
        p2.set_color_rgba8(pattern.r, pattern.g, pattern.b, pattern.a);
        if bg.kind == BackgroundKind::Pattern {
            // Slanted parallelograms on an offset checkerboard (like Cocoon).
            let cell = (bg.pattern_size * k).max(24.0);
            let (cw, ch) = (cell * 1.35, cell * 0.8);
            let skew = bg.pattern_skew * ch;
            let gap = cell * 0.12;
            let mut row = 0;
            let mut y = -ch * 0.3;
            while y < h as f32 {
                let off = if row % 2 == 0 { 0.0 } else { cw * 0.5 };
                let mut x = -cw + off;
                while x < w as f32 + cw {
                    let (x0, y0, x1, y1) = (x + gap, y + gap, x + cw - gap, y + ch - gap);
                    let mut pb = sk::PathBuilder::new();
                    pb.move_to(x0 + skew, y0);
                    pb.line_to(x1 + skew, y0);
                    pb.line_to(x1, y1);
                    pb.line_to(x0, y1);
                    pb.close();
                    if let Some(path) = pb.finish() {
                        pm.fill_path(&path, &p2, sk::FillRule::Winding, sk::Transform::identity(), None);
                    }
                    x += cw;
                }
                y += ch;
                row += 1;
            }
        }
        let mut data: Vec<u8> = pm.data().to_vec(); // opaco: premultiplicado == directo
        if let Some(img) = wallpaper_img {
            // Manual cover with bilinear resampling via image.
            let (iw, ih) = img.dimensions();
            let k2 = (w as f32 / iw as f32).max(h as f32 / ih as f32);
            let (nw, nh) = ((iw as f32 * k2).ceil() as u32, (ih as f32 * k2).ceil() as u32);
            let scaled = image::imageops::resize(&img, nw.max(w), nh.max(h), image::imageops::FilterType::Triangle);
            let (ox, oy) = ((scaled.width() - w) / 2, (scaled.height() - h) / 2);
            for y in 0..h {
                for x in 0..w {
                    let p = scaled.get_pixel(x + ox, y + oy).0;
                    let i = ((y * w + x) * 4) as usize;
                    data[i..i + 4].copy_from_slice(&[p[0], p[1], p[2], 255]);
                }
            }
        }
        if let Some(old) = self.background.take() {
            drop(old);
        }
        self.background = self.tc.create_texture_static(PixelFormatEnum::RGBA32, w, h).ok().map(|mut t| {
            let _ = t.update(None, &data, (w * 4) as usize);
            t
        });
    }

    pub fn draw_background(&mut self) {
        if let Some(t) = &self.background {
            let _ = self.canvas.copy(t, None, None);
        }
    }

    pub fn screenshot(&mut self, path: &str) {
        let (w, h) = self.size();
        if let Ok(px) = self.canvas.read_pixels(None, PixelFormatEnum::RGBA32) {
            if let Some(img) = image::RgbaImage::from_raw(w, h, px) {
                let _ = img.save(path);
            }
        }
    }
}

/// Applies antialiased rounded corners to the alpha channel of an RGBA image.
fn round_corners(data: &mut [u8], w: u32, h: u32, r: f32) {
    let rr = r.ceil() as u32;
    for y in 0..h.min(rr) {
        for x in 0..w.min(rr) {
            let d = ((r - x as f32 - 0.5).powi(2) + (r - y as f32 - 0.5).powi(2)).sqrt();
            let a = (r - d + 0.5).clamp(0.0, 1.0);
            if a >= 1.0 {
                continue;
            }
            // All four corners by symmetry.
            for (tx, ty) in [(x, y), (w - 1 - x, y), (x, h - 1 - y), (w - 1 - x, h - 1 - y)] {
                let i = ((ty * w + tx) * 4 + 3) as usize;
                data[i] = (data[i] as f32 * a) as u8;
            }
        }
    }
}

/// Decodes an image file; SVG (app icons mostly) is rasterized at 256 px on its long side.
fn open_image(path: &Path) -> Option<image::RgbaImage> {
    if path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("svg")) {
        let svg = nsvg::parse_file(path, nsvg::Units::Pixel, 96.0).ok()?;
        let side = svg.width().max(svg.height()).max(1.0);
        let (w, h, raw) = svg.rasterize_to_raw_rgba(256.0 / side).ok()?;
        return image::RgbaImage::from_raw(w, h, raw);
    }
    image::open(path).ok().map(|i| i.to_rgba8())
}
