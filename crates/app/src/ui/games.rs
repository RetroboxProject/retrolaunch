//! Gamelist: basic list, detailed (list + info card) and grid, inside
//! the theme's rounded cards.

use super::{lerp_to, Ui, View};
use crate::geom::{pt, Rect};
use crate::gfx::{Fit, FontId, Gfx, Icon};
use retrolaunch_core::nav::{Hit, Model};
use retrolaunch_core::{Game, System, ViewStyle};
use retrolaunch_theme::Color;

const GOLD: Color = Color::rgb(244, 190, 52);

impl Ui {
    pub(super) fn games_view(&mut self, g: &mut Gfx, r: Rect, model: &mut Model, v: &View, dt: f32) {
        let Some(view) = model.games.as_ref() else { return };
        let (sys_idx, cursor, order, sort) = (view.system, view.cursor, view.order.clone(), view.sort);
        let sys = &v.systems[sys_idx];
        let style = Model::view_style(v.config, &sys.id);
        if self.last_games_system != Some(sys_idx) {
            self.last_games_system = Some(sys_idx);
            self.list_scroll = 0.0;
            self.grid_scroll = 0.0;
        }
        let k = self.k;
        let gap = self.theme.metrics.gap * k;
        let title = format!("{}   {} / {}   ·   {}   ·   {}", sys.fullname, cursor + 1, order.len(), style.label(), sort.label());
        match style {
            ViewStyle::Basic => {
                let card = Rect::from_center(r.center(), (780.0 * k).min(r.w), r.h);
                self.list_card(g, card, sys, &order, cursor, &title, dt);
            }
            ViewStyle::Detailed => {
                let lw = (r.w * 0.46).min(640.0 * k);
                self.list_card(g, Rect::new(r.x, r.y, lw, r.h), sys, &order, cursor, &title, dt);
                if let Some(&gi) = order.get(cursor) {
                    self.detail_card(g, Rect::new(r.x + lw + gap, r.y, r.w - lw - gap, r.h), &sys.games[gi]);
                }
            }
            ViewStyle::Grid => {
                let c = self.theme.colors.clone();
                let head = Rect::new(r.x, r.y, g.text_width(&title, FontId::Bold, 15.0 * k) + 36.0 * k, 36.0 * k);
                self.card(g, head, head.h / 2.0, c.surface);
                g.text_anchored(&title, FontId::Bold, 15.0 * k, c.text, pt(head.x + 18.0 * k, head.center().y), 0.0, 0.5);
                let area = Rect::new(r.x, head.bottom() + gap * 0.6, r.w, r.h - head.h - gap * 0.6);
                self.games_grid(g, area, model, sys, &order, cursor, dt);
            }
        }
    }

    #[allow(clippy::too_many_arguments)] // draw helper: layout, data and animation inputs
    fn list_card(&mut self, g: &mut Gfx, card: Rect, sys: &System, order: &[usize], cursor: usize, title: &str, dt: f32) {
        let (k, c) = (self.k, self.theme.colors.clone());
        self.card(g, card, self.theme.metrics.radius_card * k, c.surface);
        let head_h = 46.0 * k;
        g.text_fit(title, FontId::Bold, 15.0 * k, c.text_dim, Rect::new(card.x + 20.0 * k, card.y, card.w - 40.0 * k, head_h), 0.0);
        let rows_area = Rect::new(card.x + 10.0 * k, card.y + head_h, card.w - 20.0 * k, card.h - head_h - 10.0 * k);
        let row_h = 42.0 * k;
        let visible = (rows_area.h / row_h).floor().max(1.0);
        let max_scroll = (order.len() as f32 - visible).max(0.0);
        lerp_to(&mut self.list_scroll, (cursor as f32 - (visible - 1.0) / 2.0).clamp(0.0, max_scroll), dt);
        let first = self.list_scroll.floor() as usize;
        let frac = self.list_scroll - first as f32;
        g.clip(Some(rows_area));
        for row in 0..=(visible as usize + 1) {
            let pos = first + row;
            let Some(&gi) = order.get(pos) else { break };
            let game = &sys.games[gi];
            let rect = Rect::new(rows_area.x, rows_area.y + (row as f32 - frac) * row_h, rows_area.w, row_h - 3.0 * k);
            let sel = pos == cursor;
            if sel {
                g.fill_rrect(rect, self.theme.metrics.radius_row * k, c.accent);
            }
            let fg = if sel { c.accent_text } else { c.text };
            let right_pad = if game.favorite { 44.0 * k } else { 18.0 * k };
            g.text_fit(&game.name, FontId::Regular, 19.0 * k, fg, Rect::new(rect.x + 16.0 * k, rect.y, rect.w - 16.0 * k - right_pad, rect.h), 0.0);
            if game.favorite {
                g.icon(Icon::Star, Rect::from_center(pt(rect.right() - 24.0 * k, rect.center().y), 18.0 * k, 18.0 * k), if sel { c.accent_text } else { GOLD });
            }
            self.hits.push((rect.intersect(&rows_area), Hit::Game(pos)));
        }
        g.clip(None);
    }

    fn detail_card(&mut self, g: &mut Gfx, card: Rect, game: &Game) {
        let (k, c) = (self.k, self.theme.colors.clone());
        self.card(g, card, self.theme.metrics.radius_card * k, c.surface);
        let inner = card.shrink(18.0 * k);
        let mut y = inner.y;
        if let Some(m) = &game.marquee {
            let mr = Rect::new(inner.x, y, inner.w, 56.0 * k);
            if g.image(m, mr, Fit::Contain, 0) {
                y += 64.0 * k;
            }
        }
        let img_h = ((inner.bottom() - y) * 0.5).max(90.0 * k);
        let img = Rect::new(inner.x, y, inner.w, img_h);
        g.fill_rrect(img, self.theme.metrics.radius_row * k, c.surface_alt);
        if let Some(p) = game.image.as_ref().or(game.thumbnail.as_ref()) {
            g.image(p, img.shrink(8.0 * k), Fit::Contain, 4);
        }
        y = img.bottom() + 12.0 * k;
        let name = g.ellipsize(&game.name, FontId::Bold, 22.0 * k, inner.w);
        g.text(&name, FontId::Bold, 22.0 * k, c.text, inner.x, y);
        y += g.line_height(FontId::Bold, 22.0 * k) + 6.0 * k;
        if let Some(m) = &game.meta {
            let mut chips: Vec<String> = Vec::new();
            if let Some(yr) = m.year() { chips.push(yr.to_string()) }
            if let Some(d) = &m.developer { chips.push(d.clone()) }
            if let Some(x) = &m.genre { chips.push(x.clone()) }
            if let Some(x) = &m.players { chips.push(format!("{x} pl.")) }
            if let Some(x) = m.rating { chips.push(format!("{:.0}%", x * 100.0)) }
            let mut x = inner.x;
            for chip in chips {
                let t = g.ellipsize(&chip, FontId::Regular, 13.0 * k, 220.0 * k);
                let w = g.text_width(&t, FontId::Regular, 13.0 * k) + 22.0 * k;
                if x + w > inner.right() {
                    break;
                }
                let pill = Rect::new(x, y, w, 26.0 * k);
                g.fill_rrect(pill, 13.0 * k, c.surface_alt);
                g.text_anchored(&t, FontId::Regular, 13.0 * k, c.text_dim, pill.center(), 0.5, 0.5);
                x += w + 6.0 * k;
            }
            y += 36.0 * k;
            if let Some(d) = &m.desc {
                let area = Rect::new(inner.x, y, inner.w, inner.bottom() - y);
                if area.h > 20.0 * k {
                    g.clip(Some(area));
                    let lines = (area.h / g.line_height(FontId::Regular, 15.0 * k)).floor() as usize;
                    g.text_wrapped(d, FontId::Regular, 15.0 * k, c.text, area, lines.max(1));
                    g.clip(None);
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)] // draw helper: layout, data and animation inputs
    fn games_grid(&mut self, g: &mut Gfx, area: Rect, model: &mut Model, sys: &System, order: &[usize], cursor: usize, dt: f32) {
        let (k, c) = (self.k, self.theme.colors.clone());
        let gap = self.theme.metrics.gap * k;
        let want = 190.0 * k;
        let cols = (((area.w + gap) / (want + gap)).floor() as usize).max(1);
        model.grid_cols = cols;
        let tw = (area.w - gap * (cols as f32 - 1.0)) / cols as f32;
        let label_h = 34.0 * k;
        let th = tw * 0.95 + label_h;
        let row_h = th + gap;
        let rows = order.len().div_ceil(cols);
        let visible = (area.h / row_h).max(1.0);
        let max_scroll = (rows as f32 - visible).max(0.0);
        lerp_to(&mut self.grid_scroll, ((cursor / cols) as f32 - (visible - 1.0) / 2.0).clamp(0.0, max_scroll), dt);
        let first = self.grid_scroll.floor() as usize;
        let frac = self.grid_scroll - first as f32;
        g.clip(Some(area.expand(10.0 * k)));
        let radius = self.theme.metrics.radius_card * 0.8 * k;
        let mut selected: Option<(Rect, usize)> = None;
        for row in first..(first + visible.ceil() as usize + 2).min(rows) {
            for col in 0..cols {
                let pos = row * cols + col;
                let Some(_) = order.get(pos) else { break };
                let rect = Rect::new(area.x + col as f32 * (tw + gap), area.y + (row as f32 - first as f32 - frac) * row_h + 6.0 * k, tw, th);
                self.hits.push((rect.intersect(&area), Hit::Game(pos)));
                if pos == cursor {
                    selected = Some((rect, pos));
                    continue;
                }
                self.game_tile(g, &sys.games[order[pos]], rect, radius, false, label_h);
            }
        }
        if let Some((rect, pos)) = selected {
            self.game_tile(g, &sys.games[order[pos]], rect.scale_about_center(1.07), radius * 1.07, true, label_h * 1.07);
        }
        g.clip(None);
        let _ = c;
    }

    fn game_tile(&self, g: &mut Gfx, game: &Game, rect: Rect, radius: f32, selected: bool, label_h: f32) {
        let (k, c) = (self.k, self.theme.colors.clone());
        let m = &self.theme.metrics;
        g.shadow(rect, radius, m.shadow_blur * k * if selected { 1.6 } else { 0.8 }, m.shadow_offset_y * k, c.shadow);
        g.fill_rrect(rect, radius, c.surface);
        let img = Rect::new(rect.x + 8.0 * k, rect.y + 8.0 * k, rect.w - 16.0 * k, rect.h - label_h - 10.0 * k);
        let ok = game.thumbnail.as_ref().or(game.image.as_ref()).is_some_and(|p| g.image(p, img, Fit::Contain, 6));
        if !ok {
            let col = self.theme.tile_color(&game.name);
            g.fill_rrect(img, self.theme.metrics.radius_row * k, col.with_alpha_mul(0.85));
            g.text_anchored(&game.name.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default(), FontId::Bold, img.h * 0.4, c.tile_text, img.center(), 0.5, 0.5);
        }
        g.text_fit(&game.name, FontId::Regular, 14.0 * k, c.text, Rect::new(rect.x + 10.0 * k, rect.bottom() - label_h, rect.w - 20.0 * k, label_h), 0.5);
        if game.favorite {
            g.circle(pt(rect.right() - 20.0 * k, rect.y + 20.0 * k), 13.0 * k, c.surface);
            g.icon(Icon::Star, Rect::from_center(pt(rect.right() - 20.0 * k, rect.y + 20.0 * k), 16.0 * k, 16.0 * k), GOLD);
        }
        if selected {
            g.stroke_rrect(rect.expand(3.0 * k), radius + 3.0 * k, 4.0 * k, c.accent);
        }
    }
}
