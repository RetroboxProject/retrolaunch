//! Players screen: one card per gamepad in player order. A card can be picked
//! up (Y) or dragged with the mouse/finger and dropped on another one to change
//! who is player 1, 2, …; pressing a pad's HOTKEY highlights its card so you can
//! tell which physical pad is which. A remaps the pad; the row under the cards configures the keyboard.

use super::card::{CardSpec, Top, CARD_GAP, CARD_H, CARD_W};
use super::frame::GroupSpec;
use super::menu::MenuRow;
use crate::svg::Svg;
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
        self.dim(g, screen);
        // The cards are a group of their own; the keyboard setup is a standard list row in another.
        let row_h = 50.0 * k;
        let specs = [
            GroupSpec { heading: false, body: rows as f32 * ch + (rows as f32 - 1.0) * gap + 24.0 * k },
            GroupSpec { heading: false, body: row_h },
        ];
        let h = self.frame_h(self.stack_height(&specs));
        let panel = self.modal_panel(g, screen, w.max(560.0 * k), h, "CONTROLLERS", "Press HOTKEY on a controller to find out which one it is");
        let placed = self.stack_place(self.viewport(panel), &specs, 0.0);
        for p in &placed {
            self.group_frame(g, p, None);
        }
        let well = placed[0].well;
        let kb = placed[1].well;
        let row = MenuRow { icon: Some(Svg::Keyboard), label: "Configure keyboard", value: None, toggle: None, submenu: false, selected: pv.on_keyboard && self.footer_focus.is_none(), hit: Hit::KeyboardConfig };
        self.menu_row(g, Rect::new(kb.x + 6.0 * k, kb.y + 4.0 * k, kb.w - 12.0 * k, row_h - 4.0 * k), &row);
        if v.pads.is_empty() {
            g.text_anchored("No controllers connected", FontId::Bold, 22.0 * k, c.text, pt(well.center().x, well.y + 16.0 * k + ch / 2.0), 0.5, 0.5);
        }
        let origin_x = well.center().x - (cols as f32 * cw + (cols as f32 - 1.0) * gap) / 2.0;
        let pulse = ((self.time * 7.0).sin() * 0.5 + 0.5).clamp(0.0, 1.0);
        let slot = |i: usize| Rect::new(origin_x + (i % PLAYER_COLS) as f32 * (cw + gap), well.y + 16.0 * k + (i / PLAYER_COLS) as f32 * (ch + gap), cw, ch);
        // Card being dragged, drawn last so it floats above the others.
        let mut floating = None;
        for (i, p) in v.pads.iter().enumerate() {
            let mut r = slot(i);
            self.hits.push((r, Hit::Player(i)));
            let selected = pv.cursor == i && !pv.on_keyboard && self.footer_focus.is_none();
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
    }
}
