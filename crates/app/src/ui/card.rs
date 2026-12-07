//! The focusable card shared by the Players, Audio, Bluetooth and Network
//! modals, plus the modal frame and the carousel layout they all use.

use super::Ui;
use retrolaunch_core::nav::{Footer, Hit};
use crate::geom::{pt, Rect};
use crate::gfx::{FontId, Gfx, Icon};
use retrolaunch_core::cards::window_start;
use retrolaunch_core::settings::{CardIcon, Tone};
use retrolaunch_theme::Color;

/// Card height and width at design scale.
/// Height reserved under a modal for its buttons.
pub(super) const FOOTER_H: f32 = 64.0;
pub const CARD_H: f32 = 256.0;
pub const CARD_W: f32 = 200.0;
pub const CARD_GAP: f32 = 16.0;

/// What sits on top of a card.
pub enum Top<'a> {
    None,
    /// Status pill (`Connected`).
    Badge(&'a str, Tone),
    /// Switch-style player LEDs: the first `n` lit.
    Leds(usize),
}

pub struct CardSpec<'a> {
    /// Small caps title (`OUTPUT`, `PLAYER 1`); may be empty.
    pub label: &'a str,
    pub icon: Icon,
    pub name: &'a str,
    /// Large value under the name (`41%`).
    pub value: Option<&'a str>,
    pub lines: &'a [String],
    pub top: Top<'a>,
    pub focused: bool,
    /// Focus ring drawn faintly (focus is elsewhere on the page).
    pub soft: bool,
    /// Picked up for reordering: filled with the accent and lifted.
    pub grabbed: bool,
    /// Muted look (disconnected, muted…).
    pub dim: bool,
    /// 0..=1 pulsing halo (identify a pad).
    pub halo: f32,
}

impl<'a> CardSpec<'a> {
    pub fn new(icon: Icon, name: &'a str) -> Self {
        Self { label: "", icon, name, value: None, lines: &[], top: Top::None, focused: false, soft: false, grabbed: false, dim: false, halo: 0.0 }
    }
}

pub fn icon_for(i: CardIcon) -> Icon {
    match i {
        CardIcon::Speaker => Icon::Speaker,
        CardIcon::Mic => Icon::Mic,
        CardIcon::Wifi => Icon::Wifi,
        CardIcon::Ethernet => Icon::Ethernet,
        CardIcon::Gamepad => Icon::Gamepad,
        CardIcon::Headset => Icon::Headset,
        CardIcon::Keyboard => Icon::Keyboard,
        CardIcon::Bluetooth => Icon::Bluetooth,
        CardIcon::Device => Icon::Device,
    }
}

impl Ui {
    pub(super) fn tone_color(&self, t: Tone) -> Color {
        let c = &self.theme.colors;
        match t {
            Tone::Good => c.accent,
            Tone::Neutral => c.text_dim,
            Tone::Info => c.tile_palette.get(4).copied().unwrap_or(c.accent),
        }
    }

    /// Draws one card into `r`.
    pub(super) fn draw_card(&mut self, g: &mut Gfx, r: Rect, s: &CardSpec) {
        let (k, c) = (self.k, self.theme.colors.clone());
        let radius = self.theme.metrics.radius_tile * k;
        if s.halo > 0.0 {
            g.fill_rrect(r.expand(8.0 * k), radius + 8.0 * k, c.accent.with_alpha_mul(0.25 + 0.5 * s.halo));
        }
        let base = if s.grabbed { c.accent } else { c.surface_alt };
        self.card(g, r, radius, base);
        if s.focused {
            g.stroke_rrect(r, radius, 3.5 * k, if s.soft { c.accent.with_alpha_mul(0.45) } else { c.accent });
        }
        let (mut fg, mut dim) = if s.grabbed { (c.accent_text, c.accent_text.with_alpha_mul(0.8)) } else { (c.text, c.text_dim) };
        if s.dim {
            fg = fg.with_alpha_mul(0.62);
            dim = dim.with_alpha_mul(0.8);
        }
        let cx = r.center().x;
        match &s.top {
            Top::None => {}
            Top::Leds(n) => {
                let led = 12.0 * k;
                for i in 0..4 {
                    let x = cx - 2.0 * led * 1.5 + i as f32 * led * 1.5 + 0.5 * led * 0.5;
                    let color = if i <= (*n).min(3) { if s.grabbed { c.accent_text } else { c.accent } } else { dim.with_alpha_mul(0.35) };
                    g.fill_rrect(Rect::new(x, r.y + 18.0 * k, led, led * 0.8), 3.0 * k, color);
                }
            }
            Top::Badge(text, tone) => {
                let tc = self.tone_color(*tone);
                let w = g.text_width(text, FontId::Bold, 13.0 * k) + 22.0 * k;
                let pill = Rect::from_center(pt(cx, r.y + 26.0 * k), w.min(r.w - 16.0 * k), 22.0 * k);
                if *tone == Tone::Neutral {
                    g.fill_rrect(pill, pill.h / 2.0, tc.with_alpha_mul(0.2));
                    g.text_anchored(text, FontId::Bold, 13.0 * k, tc, pill.center(), 0.5, 0.5);
                } else {
                    g.fill_rrect(pill, pill.h / 2.0, tc);
                    g.text_anchored(text, FontId::Bold, 13.0 * k, c.accent_text, pill.center(), 0.5, 0.5);
                }
            }
        }
        if !s.label.is_empty() {
            g.text_anchored(s.label, FontId::Bold, 18.0 * k, fg, pt(cx, r.y + 60.0 * k), 0.5, 0.5);
        }
        g.icon(s.icon, Rect::from_center(pt(cx, r.y + 114.0 * k), 62.0 * k, 62.0 * k), if s.halo > 0.0 { c.accent } else { fg });
        let name = g.ellipsize(s.name, FontId::Bold, 15.0 * k, r.w - 20.0 * k);
        g.text_anchored(&name, FontId::Bold, 15.0 * k, fg, pt(cx, r.y + 166.0 * k), 0.5, 0.5);
        let mut y = r.y + 192.0 * k;
        if let Some(v) = s.value {
            g.text_anchored(v, FontId::Bold, 28.0 * k, fg, pt(cx, r.y + 200.0 * k), 0.5, 0.5);
            y = r.y + 228.0 * k;
        }
        for line in s.lines.iter().take(2) {
            let t = g.ellipsize(line, FontId::Regular, 13.0 * k, r.w - 16.0 * k);
            g.text_anchored(&t, FontId::Regular, 13.0 * k, dim, pt(cx, y), 0.5, 0.5);
            y += 18.0 * k;
        }
    }

    /// Opaque modal panel with a centered title and optional subtitle. Returns
    /// the panel rectangle; the caller fills it.
    /// Buttons under a modal panel, centred: Back/Cancel and, when it applies, Save/Accept.
    pub(super) fn footer(&mut self, g: &mut Gfx, panel: Rect, buttons: &[(&str, Footer)]) {
        let (k, c) = (self.k, self.theme.colors.clone());
        let (bw, gap) = (170.0 * k, 14.0 * k);
        let n = buttons.len() as f32;
        // The buttons belong to the card: it grows to hold them.
        let radius = self.theme.metrics.radius_card * k;
        let body = Color { a: 255, ..c.surface };
        // A square strip over the panel's rounded bottom corners, then the extension below it.
        g.fill_rrect(Rect::new(panel.x, panel.bottom() - radius, panel.w, radius), 0.0, body);
        let ext = Rect::new(panel.x, panel.bottom() - radius, panel.w, radius + FOOTER_H * k - 4.0 * k);
        g.fill_rrect(ext, radius, body);
        // The panel itself already takes clicks; this takes the strip under it (drawn after the rows, so it must not cover them).
        self.hits.push((Rect::new(panel.x, panel.bottom(), panel.w, FOOTER_H * k - 4.0 * k), Hit::Panel));
        let mut x = panel.center().x - (n * bw + (n - 1.0) * gap) / 2.0;
        for (i, (label, which)) in buttons.iter().enumerate() {
            let r = Rect::new(x, panel.bottom() + 12.0 * k, bw, 40.0 * k);
            x += bw + gap;
            // All buttons look alike: the accent is only for what has the focus, never a default.
            let focused = self.footer_focus == Some(i);
            g.fill_rrect(r, r.h / 2.0, if focused { c.accent } else { c.text_dim.with_alpha_mul(0.18) });
            g.text_fit(label, FontId::Bold, 17.0 * k, if focused { c.accent_text } else { c.text }, r.shrink_xy(10.0 * k, 0.0), 0.5);
            self.hits.push((r, Hit::Footer(*which)));
        }
    }

    /// A short list of values to pick from, over the page: A chooses, B cancels.
    pub(super) fn pick_list(&mut self, g: &mut Gfx, screen: Rect, title: &str, options: &[String], cursor: usize) {
        let (k, c) = (self.k, self.theme.colors.clone());
        g.fill_rrect(screen, 0.0, c.overlay);
        let row_h = 46.0 * k;
        let visible = ((screen.h - 180.0 * k) / row_h).floor().max(3.0) as usize;
        let shown = options.len().min(visible);
        let first = cursor.saturating_sub(shown - 1).min(options.len() - shown);
        let h = 70.0 * k + shown as f32 * row_h + 16.0 * k;
        let area = Rect::new(screen.x, screen.y, screen.w, screen.h - FOOTER_H * k);
        let panel = Rect::from_center(area.center(), (560.0 * k).min(screen.w - 40.0 * k), h);
        self.panel(g, panel, self.theme.metrics.radius_card * k, Color { a: 255, ..c.surface });
        g.text_anchored(title, FontId::Bold, 19.0 * k, c.text_dim, pt(panel.center().x, panel.y + 34.0 * k), 0.5, 0.5);
        self.inset(g, Rect::new(panel.x + 8.0 * k, panel.y + 62.0 * k, panel.w - 16.0 * k, shown as f32 * row_h + 4.0 * k));
        for (n, i) in (first..first + shown).enumerate() {
            let r = Rect::new(panel.x + 14.0 * k, panel.y + 66.0 * k + n as f32 * row_h, panel.w - 28.0 * k, row_h - 4.0 * k);
            if i == cursor {
                g.fill_rrect(r, self.theme.metrics.radius_row * k, c.accent);
            }
            g.text_fit(&options[i], FontId::Regular, 19.0 * k, if i == cursor { c.accent_text } else { c.text }, r.shrink_xy(18.0 * k, 0.0), 0.0);
            self.hits.push((r, Hit::FeaturePick(i)));
        }
        self.scrollbar(g, Rect::new(panel.right() - 10.0 * k, panel.y + 66.0 * k, 4.0 * k, shown as f32 * row_h - 4.0 * k), options.len() as f32, shown as f32, first as f32, c.text_dim);
        self.footer(g, panel, &[("Cancel", Footer::Back)]);
    }

    pub(super) fn modal_panel(&mut self, g: &mut Gfx, screen: Rect, w: f32, h: f32, title: &str, subtitle: &str) -> Rect {
        let (k, c) = (self.k, self.theme.colors.clone());
        g.fill_rrect(screen, 0.0, c.overlay);
        // Room under the panel for its buttons.
        let room = FOOTER_H * k;
        let area = Rect::new(screen.x, screen.y, screen.w, screen.h - room);
        let panel = Rect::from_center(area.center(), w.min(screen.w - 40.0 * k), h.min(area.h - 30.0 * k));
        self.panel(g, panel, self.theme.metrics.radius_card * k, Color { a: 255, ..c.surface });
        let labels = std::mem::replace(&mut self.footer_labels, vec![("Back", Footer::Back)]);
        self.footer(g, panel, &labels);
        g.text_anchored(title, FontId::Bold, 19.0 * k, c.text_dim, pt(panel.center().x, panel.y + 34.0 * k), 0.5, 0.5);
        if !subtitle.is_empty() {
            g.text_anchored(subtitle, FontId::Regular, 15.0 * k, c.text_dim, pt(panel.center().x, panel.y + 62.0 * k), 0.5, 0.5);
        }
        panel
    }

    /// Rectangles for `n` cards in one horizontal row inside `area`, centered when
    /// they all fit and scrolled to keep `cursor` visible otherwise (with edge
    /// chevrons when more cards lie off to either side). Returns `(index, rect)`.
    pub(super) fn card_row(&mut self, g: &mut Gfx, area: Rect, n: usize, cursor: usize) -> Vec<(usize, Rect)> {
        let (k, c) = (self.k, self.theme.colors.clone());
        let (cw, gap) = (CARD_W * k, CARD_GAP * k);
        let visible = (((area.w + gap) / (cw + gap)).floor() as usize).clamp(1, n.max(1));
        let first = window_start(cursor, n, visible);
        let shown = visible.min(n - first.min(n));
        let total = shown as f32 * cw + shown.saturating_sub(1) as f32 * gap;
        let x0 = area.center().x - total / 2.0;
        let y = area.y + (area.h - CARD_H * k).max(0.0) / 2.0;
        if first > 0 {
            g.icon(Icon::ChevronLeft, Rect::from_center(pt(area.x + 10.0 * k, area.center().y), 22.0 * k, 22.0 * k), c.text_dim);
        }
        if first + shown < n {
            g.icon(Icon::ChevronRight, Rect::from_center(pt(area.right() - 10.0 * k, area.center().y), 22.0 * k, 22.0 * k), c.text_dim);
        }
        let track = Rect::from_center(pt(area.center().x, y + CARD_H * k + 12.0 * k), (area.w * 0.4).min(260.0 * k), 4.0 * k);
        self.scrollbar(g, track, n as f32, shown as f32, first as f32, c.text_dim);
        (0..shown).map(|j| (first + j, Rect::new(x0 + j as f32 * (cw + gap), y, cw, CARD_H * k))).collect()
    }
}
