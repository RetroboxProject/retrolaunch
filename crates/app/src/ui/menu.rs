//! Modal menus: centered card with rounded rows and ←/→ values.

use super::{Ui, View};
use crate::geom::{pt, Rect};
use crate::gfx::{FontId, Gfx, Icon};
use retrolaunch_core::nav::{Hit, MenuEnv, Model};
use retrolaunch_theme::Color;

impl Ui {
    pub(super) fn menu(&mut self, g: &mut Gfx, screen: Rect, model: &Model, v: &View) {
        let (k, c) = (self.k, self.theme.colors.clone());
        g.fill_rrect(screen, 0.0, c.overlay);
        let Some(top) = model.menus.last() else { return };
        let env = MenuEnv { config: v.config, power: v.power, retrobox: v.retrobox, themes: v.themes, systems: v.systems, pads: v.pads, caps: v.caps };
        let items = model.menu_items(top.kind, &env);
        let row_h = 50.0 * k;
        let w = (640.0 * k).min(screen.w - 40.0 * k);
        let head = 70.0 * k;
        let h = head + row_h * items.len() as f32 + 18.0 * k;
        let panel = Rect::from_center(screen.center(), w, h);
        self.card(g, panel, self.theme.metrics.radius_card * k, c.surface);
        g.text_anchored(&Model::menu_title(top.kind), FontId::Bold, 19.0 * k, c.text_dim, pt(panel.center().x, panel.y + 36.0 * k), 0.5, 0.5);
        for (i, it) in items.iter().enumerate() {
            let rect = Rect::new(panel.x + 14.0 * k, panel.y + head + i as f32 * row_h, panel.w - 28.0 * k, row_h - 4.0 * k);
            let sel = i == top.cursor;
            if sel {
                g.fill_rrect(rect, self.theme.metrics.radius_row * k, c.accent);
            }
            let (fg, dim): (Color, Color) = if sel { (c.accent_text, c.accent_text.with_alpha_mul(0.85)) } else { (c.text, c.text_dim) };
            let label_w = if it.value.is_some() { rect.w * 0.55 } else { rect.w - 36.0 * k };
            g.text_fit(&it.label, FontId::Regular, 19.0 * k, fg, Rect::new(rect.x + 18.0 * k, rect.y, label_w, rect.h), 0.0);
            if let Some(val) = &it.value {
                let vw = g.text_width(val, FontId::Bold, 17.0 * k);
                let cx = rect.right() - 18.0 * k;
                g.icon(Icon::ChevronRight, Rect::from_center(pt(cx - 7.0 * k, rect.center().y), 16.0 * k, 16.0 * k), dim);
                g.text_anchored(val, FontId::Bold, 17.0 * k, fg, pt(cx - 20.0 * k, rect.center().y), 1.0, 0.5);
                g.icon(Icon::ChevronLeft, Rect::from_center(pt(cx - 20.0 * k - vw - 12.0 * k, rect.center().y), 16.0 * k, 16.0 * k), dim);
            }
            self.hits.push((rect, Hit::MenuItem(i)));
        }
    }
}
