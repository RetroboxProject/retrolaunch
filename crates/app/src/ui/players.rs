//! Players screen: one card per gamepad in player order. A card can be picked
//! up (Y) or dragged with the mouse/finger and dropped on another one to change
//! who is player 1, 2, …; pressing a pad's HOTKEY highlights its card so you can
//! tell which physical pad is which. A remaps the pad; X configures the keyboard.

use super::card::{CardSpec, Top, CARD_GAP, CARD_H, CARD_W};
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
        let cols = PLAYER_COLS.min(v.pads.len().max(1));
        let rows = v.pads.len().max(1).div_ceil(PLAYER_COLS);
        let (gap, cw, ch) = (CARD_GAP * k, CARD_W * k, CARD_H * k);
        let w = cols as f32 * cw + (cols as f32 - 1.0) * gap + 64.0 * k;
        let h = 100.0 * k + rows as f32 * ch + (rows as f32 - 1.0) * gap + 118.0 * k;
        let panel = self.modal_panel(g, screen, w.max(560.0 * k), h, "PLAYERS", "Press HOTKEY on a controller to find out which one it is");
        if v.pads.is_empty() {
            g.text_anchored("No controllers connected", FontId::Bold, 22.0 * k, c.text, pt(panel.center().x, panel.y + 100.0 * k + ch / 2.0), 0.5, 0.5);
        }
        let origin_x = panel.center().x - (cols as f32 * cw + (cols as f32 - 1.0) * gap) / 2.0;
        let pulse = ((self.time * 7.0).sin() * 0.5 + 0.5).clamp(0.0, 1.0);
        let slot = |i: usize| Rect::new(origin_x + (i % PLAYER_COLS) as f32 * (cw + gap), panel.y + 92.0 * k + (i / PLAYER_COLS) as f32 * (ch + gap), cw, ch);
        // Card being dragged, drawn last so it floats above the others.
        let mut floating = None;
        for (i, p) in v.pads.iter().enumerate() {
            let mut r = slot(i);
            self.hits.push((r, Hit::Player(i)));
            let selected = pv.cursor == i;
            let dragged = v.drag.filter(|(from, _)| *from == i);
            let grabbed = (selected && pv.grabbed) || dragged.is_some();
            let status = match p.status {
                PadStatus::Configured => "Configured",
                PadStatus::Auto => "Auto (SDL)",
                PadStatus::Unconfigured => "Not configured",
            };
            let label = format!("PLAYER {}", i + 1);
            let lines = [status.to_string()];
            let over = v.drag.is_some_and(|(from, at)| from != i && r.contains(at));
            let mut spec = CardSpec::new(Icon::Gamepad, &p.name);
            spec.label = &label;
            spec.lines = &lines;
            spec.top = Top::Leds(i);
            spec.focused = selected || over;
            spec.grabbed = grabbed;
            spec.halo = if v.identify == Some(p.instance) { pulse } else if over { 1.0 } else { 0.0 };
            if let Some((_, at)) = dragged {
                // Leave an empty slot behind and let the card follow the pointer.
                g.stroke_rrect(r, self.theme.metrics.radius_tile * k, 2.5 * k, c.text_dim.with_alpha_mul(0.4));
                r = Rect::from_center(at, cw, ch);
                floating = Some((r, i));
                continue;
            }
            if pv.grabbed && selected {
                r = r.translate(0.0, -10.0 * k);
            }
            self.draw_card(g, r, &spec);
        }
        if let Some((r, i)) = floating {
            if let Some(p) = v.pads.get(i) {
                let label = format!("PLAYER {}", i + 1);
                let lines = [String::new()];
                let mut spec = CardSpec::new(Icon::Gamepad, &p.name);
                spec.label = &label;
                spec.lines = &lines[..0];
                spec.top = Top::Leds(i);
                spec.grabbed = true;
                spec.focused = true;
                self.draw_card(g, r.translate(0.0, -8.0 * k), &spec);
            }
        }
        // Keyboard setup lives under the cards, apart from the pads.
        let label = "X   Configure keyboard";
        let bw = g.text_width(label, FontId::Bold, 16.0 * k) + 70.0 * k;
        let btn = Rect::from_center(pt(panel.center().x, panel.bottom() - 70.0 * k), bw, 40.0 * k);
        g.fill_rrect(btn, btn.h / 2.0, c.text_dim.with_alpha_mul(0.16));
        g.icon(Icon::Keyboard, Rect::from_center(pt(btn.x + 26.0 * k, btn.center().y), 22.0 * k, 22.0 * k), c.text);
        g.text_anchored(label, FontId::Bold, 16.0 * k, c.text, pt(btn.x + 46.0 * k, btn.center().y), 0.0, 0.5);
        self.hits.push((btn, Hit::KeyboardConfig));
        let hint = if pv.grabbed { "D-pad  Move      A  Drop      B  Drop" } else { "A  Remap      Y  Move      B  Back" };
        self.modal_hint(g, panel, hint);
    }
}
