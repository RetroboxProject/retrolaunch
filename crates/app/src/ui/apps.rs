//! Applications card over the dashboard: every installed app with its icon, as
//! a grid or a list. A question dialog appears when another app is already open.

use super::{Ui, View};
use crate::geom::{pt, Rect};
use crate::gfx::{Fit, FontId, Gfx};
use retrolaunch_core::apps::AppEntry;
use retrolaunch_core::nav::{Hit, Model};
use retrolaunch_core::AppsStyle;
use retrolaunch_theme::Color;

const TILE_W: f32 = 150.0;
const TILE_H: f32 = 140.0;
const ROW_H: f32 = 52.0;
const GAP: f32 = 14.0;

impl Ui {
    pub(super) fn apps_card(&mut self, g: &mut Gfx, screen: Rect, model: &mut Model, v: &View) {
        let Some(view) = model.apps.clone() else { return };
        let (k, c) = (self.k, self.theme.colors.clone());
        let grid = v.config.apps_view == AppsStyle::Grid;
        let panel = self.modal_panel(g, screen, 940.0 * k, 560.0 * k, "APPLICATIONS", &format!("{} apps", v.apps.len()));
        let area = Rect::new(panel.x + 28.0 * k, panel.y + 84.0 * k, panel.w - 56.0 * k, panel.h - 84.0 * k - 28.0 * k);
        if v.apps.is_empty() {
            g.text_anchored("No applications found", FontId::Bold, 22.0 * k, c.text_dim, area.center(), 0.5, 0.5);
        }
        let cols = if grid { (((area.w + GAP * k) / ((TILE_W + GAP) * k)).floor() as usize).max(1) } else { 1 };
        model.apps_cols = cols;
        let (cell_h, shown_rows) = if grid { (TILE_H * k, (((area.h + GAP * k) / ((TILE_H + GAP) * k)).floor() as usize).max(1)) } else { (ROW_H * k, ((area.h / (ROW_H * k)).floor() as usize).max(1)) };
        let step = if grid { cell_h + GAP * k } else { cell_h };
        let cursor_row = view.cursor / cols;
        // Scroll only when the cursor leaves the visible rows.
        let mut first_row = self.apps_scroll.min(cursor_row);
        if cursor_row >= first_row + shown_rows {
            first_row = cursor_row + 1 - shown_rows;
        }
        self.apps_scroll = first_row;
        let total_rows = v.apps.len().div_ceil(cols);
        g.clip(Some(area.expand(6.0 * k)));
        for (i, app) in v.apps.iter().enumerate() {
            let row = i / cols;
            if row < first_row || row >= first_row + shown_rows {
                continue;
            }
            let y = area.y + (row - first_row) as f32 * step;
            let focused = view.cursor == i && view.ask.is_none();
            let r = if grid {
                let used = cols as f32 * TILE_W * k + (cols as f32 - 1.0) * GAP * k;
                let x0 = area.center().x - used / 2.0;
                Rect::new(x0 + (i % cols) as f32 * (TILE_W + GAP) * k, y, TILE_W * k, TILE_H * k)
            } else {
                Rect::new(area.x, y, area.w, cell_h - 4.0 * k)
            };
            if grid { self.app_tile(g, r, app, focused) } else { self.app_row(g, r, app, focused) }
            self.hits.push((r, Hit::App(i)));
        }
        g.clip(None);
        if total_rows > shown_rows {
            let track = Rect::new(panel.right() - 14.0 * k, area.y, 3.0 * k, area.h);
            let h = track.h * shown_rows as f32 / total_rows as f32;
            g.fill_rrect(Rect::new(track.x, track.y + (track.h - h) * first_row as f32 / (total_rows - shown_rows) as f32, track.w, h), 1.5 * k, c.text_dim.with_alpha_mul(0.5));
        }
        if let Some(ask) = &view.ask {
            let target = v.apps.get(ask.target).map_or("", |a| a.name.as_str());
            self.replace_dialog(g, screen, &ask.running, target);
        }
    }

    fn app_tile(&mut self, g: &mut Gfx, r: Rect, app: &AppEntry, focused: bool) {
        let (k, c) = (self.k, self.theme.colors.clone());
        let radius = self.theme.metrics.radius_tile * k;
        self.card(g, r, radius, c.surface_alt);
        if focused {
            g.stroke_rrect(r, radius, 3.5 * k, c.accent);
        }
        self.app_icon(g, Rect::from_center(pt(r.center().x, r.y + 52.0 * k), 64.0 * k, 64.0 * k), app);
        let name = g.ellipsize(&app.name, FontId::Bold, 15.0 * k, r.w - 16.0 * k);
        g.text_anchored(&name, FontId::Bold, 15.0 * k, c.text, pt(r.center().x, r.y + 110.0 * k), 0.5, 0.5);
    }

    fn app_row(&mut self, g: &mut Gfx, r: Rect, app: &AppEntry, focused: bool) {
        let (k, c) = (self.k, self.theme.colors.clone());
        if focused {
            g.fill_rrect(r, self.theme.metrics.radius_row * k, c.accent);
        }
        let fg = if focused { c.accent_text } else { c.text };
        self.app_icon(g, Rect::from_center(pt(r.x + 30.0 * k, r.center().y), 34.0 * k, 34.0 * k), app);
        let name = g.ellipsize(&app.name, FontId::Regular, 19.0 * k, r.w - 80.0 * k);
        g.text_anchored(&name, FontId::Regular, 19.0 * k, fg, pt(r.x + 62.0 * k, r.center().y), 0.0, 0.5);
    }

    /// The app's icon file, or a colored tile with its initial.
    fn app_icon(&mut self, g: &mut Gfx, r: Rect, app: &AppEntry) {
        if app.icon_path.as_ref().is_some_and(|p| g.image(p, r, Fit::Contain, 0)) {
            return;
        }
        if app.icon_path.is_some() && g.images_pending() {
            return; // still loading: leave the slot empty instead of flashing the fallback
        }
        let pal = &self.theme.colors.tile_palette;
        let hash = app.id.bytes().fold(7usize, |h, b| h.wrapping_mul(31).wrapping_add(b as usize));
        let color: Color = pal[hash % pal.len()];
        g.fill_rrect(r, r.w * 0.22, color);
        let initial = app.name.chars().next().map(|ch| ch.to_uppercase().to_string()).unwrap_or_default();
        g.text_anchored(&initial, FontId::Bold, r.h * 0.5, self.theme.colors.tile_text, r.center(), 0.5, 0.5);
    }

    fn replace_dialog(&mut self, g: &mut Gfx, screen: Rect, running: &str, target: &str) {
        let (k, c) = (self.k, self.theme.colors.clone());
        g.fill_rrect(screen, 0.0, Color::rgba(0, 0, 0, 120));
        let panel = Rect::from_center(screen.center(), (560.0 * k).min(screen.w - 40.0 * k), 200.0 * k);
        self.card(g, panel, self.theme.metrics.radius_card * k, Color { a: 255, ..c.surface });
        g.text_fit(&format!("Close {running}?"), FontId::Bold, 22.0 * k, c.text, Rect::new(panel.x + 24.0 * k, panel.y + 26.0 * k, panel.w - 48.0 * k, 36.0 * k), 0.5);
        g.text_fit(&format!("to open {target}"), FontId::Regular, 17.0 * k, c.text_dim, Rect::new(panel.x + 24.0 * k, panel.y + 66.0 * k, panel.w - 48.0 * k, 30.0 * k), 0.5);
        for (i, (label, yes)) in [("Close and open", true), ("Cancel", false)].into_iter().enumerate() {
            let w = 190.0 * k;
            let btn = Rect::new(panel.center().x - w - 8.0 * k + i as f32 * (w + 16.0 * k), panel.bottom() - 70.0 * k, w, 44.0 * k);
            g.fill_rrect(btn, btn.h / 2.0, if yes { c.accent } else { c.text_dim.with_alpha_mul(0.18) });
            g.text_anchored(label, FontId::Bold, 17.0 * k, if yes { c.accent_text } else { c.text }, btn.center(), 0.5, 0.5);
            self.hits.push((btn, Hit::Answer(yes)));
        }
    }
}
