//! Players screen: one card per gamepad in player order. A card can be picked
//! up and moved to change who is player 1, 2, …; pressing a pad's HOTKEY
//! highlights its card so you can tell which physical pad is which.

use super::{Ui, View};
use crate::geom::{pt, Rect};
use crate::gfx::{FontId, Gfx, Icon};
use retrolaunch_core::nav::{Hit, Model, PadStatus, PLAYER_COLS};

/// How long a card pulses after its pad's HOTKEY was pressed.
pub const IDENTIFY_SECS: f32 = 2.5;

impl Ui {
    pub(super) fn players(&mut self, g: &mut Gfx, screen: Rect, model: &Model, v: &View) {
        let Some(pv) = model.players else { return };
        let (k, c) = (self.k, self.theme.colors.clone());
        g.fill_rrect(screen, 0.0, c.overlay);
        let rows = v.pads.len().max(1).div_ceil(PLAYER_COLS) as f32;
        let w = (1040.0 * k).min(screen.w - 40.0 * k);
        let gap = 16.0 * k;
        let card_w = (w - 48.0 * k - gap * (PLAYER_COLS as f32 - 1.0)) / PLAYER_COLS as f32;
        let card_h = 230.0 * k;
        let h = 120.0 * k + rows * card_h + (rows - 1.0) * gap + 70.0 * k;
        let panel = Rect::from_center(screen.center(), w, h.min(screen.h - 30.0 * k));
        self.card(g, panel, self.theme.metrics.radius_card * k, c.surface);
        g.text_anchored("PLAYERS", FontId::Bold, 19.0 * k, c.text_dim, pt(panel.center().x, panel.y + 34.0 * k), 0.5, 0.5);
        g.text_anchored(
            "Press HOTKEY on a controller to find out which one it is",
            FontId::Regular,
            15.0 * k,
            c.text_dim,
            pt(panel.center().x, panel.y + 62.0 * k),
            0.5,
            0.5,
        );
        if v.pads.is_empty() {
            g.text_anchored("No controllers connected", FontId::Bold, 22.0 * k, c.text, panel.center(), 0.5, 0.5);
        }
        let pulse = ((self.time * 7.0).sin() * 0.5 + 0.5).clamp(0.0, 1.0);
        for (i, p) in v.pads.iter().enumerate() {
            let (col, row) = ((i % PLAYER_COLS) as f32, (i / PLAYER_COLS) as f32);
            let mut r = Rect::new(panel.x + 24.0 * k + col * (card_w + gap), panel.y + 92.0 * k + row * (card_h + gap), card_w, card_h);
            let selected = pv.cursor == i;
            let grabbed = selected && pv.grabbed;
            let identified = v.identify == Some(p.instance);
            if grabbed {
                r = r.translate(0.0, -10.0 * k);
            }
            let base = if grabbed { c.accent } else { c.surface_alt };
            if identified {
                let halo = r.expand(8.0 * k);
                g.fill_rrect(halo, self.theme.metrics.radius_tile * k, c.accent.with_alpha_mul(0.25 + 0.5 * pulse));
            }
            self.card(g, r, self.theme.metrics.radius_tile * k, base);
            if selected {
                g.stroke_rrect(r, self.theme.metrics.radius_tile * k, 3.5 * k, c.accent);
            }
            let (fg, dim) = if grabbed { (c.accent_text, c.accent_text.with_alpha_mul(0.8)) } else { (c.text, c.text_dim) };
            // Player LEDs, Switch style: the first N lit.
            let led = 12.0 * k;
            for n in 0..4 {
                let lit = n <= i.min(3);
                let x = r.x + r.w / 2.0 - 2.0 * led * 1.5 + n as f32 * led * 1.5 + 0.5 * led * 0.5;
                let color = if lit { if grabbed { c.accent_text } else { c.accent } } else { dim.with_alpha_mul(0.35) };
                g.fill_rrect(Rect::new(x, r.y + 18.0 * k, led, led * 0.8), 3.0 * k, color);
            }
            g.text_anchored(&format!("PLAYER {}", i + 1), FontId::Bold, 18.0 * k, fg, pt(r.center().x, r.y + 56.0 * k), 0.5, 0.5);
            g.icon(Icon::Gamepad, Rect::from_center(pt(r.center().x, r.y + 112.0 * k), 64.0 * k, 64.0 * k), if identified { c.accent } else { fg });
            let name = g.ellipsize(&p.name, FontId::Bold, 15.0 * k, r.w - 20.0 * k);
            g.text_anchored(&name, FontId::Bold, 15.0 * k, fg, pt(r.center().x, r.y + 172.0 * k), 0.5, 0.5);
            let status = match p.status {
                PadStatus::Configured => "Configured",
                PadStatus::Auto => "Auto (SDL)",
                PadStatus::Unconfigured => "Not configured",
            };
            g.text_anchored(status, FontId::Regular, 13.0 * k, dim, pt(r.center().x, r.y + 198.0 * k), 0.5, 0.5);
            self.hits.push((r, Hit::Player(i)));
        }
        let hint = if pv.grabbed { "D-pad  Move      A  Drop      B  Drop" } else { "A  Pick up      X  Configure      B  Back" };
        g.text_anchored(hint, FontId::Bold, 16.0 * k, c.text_dim, pt(panel.center().x, panel.bottom() - 28.0 * k), 0.5, 0.5);
    }
}
