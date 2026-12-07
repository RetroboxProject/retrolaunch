//! System selection: paged 3DS-style grid (default) or
//! carousel, depending on the theme layout.

use super::{lerp_to, Ui, View};
use crate::geom::{pt, Rect};
use crate::gfx::{FontId, Gfx};
use retrolaunch_core::nav::{Focus, Hit, Model};
use retrolaunch_core::System;
use retrolaunch_theme::{Color, SystemsLayout};

fn icon_label(s: &System) -> String {
    if s.collection { s.fullname.to_uppercase() } else { s.id.to_uppercase() }
}

fn subtitle(s: &System) -> String {
    let base = s.def.as_ref().map_or_else(|| if s.collection { "Collection".to_string() } else { s.id.clone() }, |d| format!("{} · {} · {}", d.manufacturer, d.release_year, d.hw.label()));
    format!("{base} · {} games", s.games.len())
}

impl Ui {
    pub(super) fn systems_view(&mut self, g: &mut Gfx, r: Rect, model: &mut Model, v: &View, dt: f32) {
        let k = self.k;
        let n = v.systems.len();
        if n == 0 {
            g.text_anchored("No systems with games", FontId::Bold, 26.0 * k, self.theme.colors.on_bg, r.center(), 0.5, 0.5);
            return;
        }
        let cur = &v.systems[model.system_cursor.min(n - 1)];
        // Info card of the selected system (above the grid).
        let info_h = 64.0 * k;
        let info = Rect::from_center(pt(r.center().x, r.y + info_h / 2.0), (560.0 * k).min(r.w), info_h);
        let area = Rect::new(r.x, r.y + info_h + 14.0 * k, r.w, r.h - info_h - 14.0 * k);
        match self.theme.layout.systems {
            SystemsLayout::Grid => self.systems_grid(g, area, model, v, dt),
            SystemsLayout::Carousel => self.systems_carousel(g, area, model, v, dt),
        }
        let c = self.theme.colors.clone();
        self.card(g, info, self.theme.metrics.radius_card * k, c.surface);
        g.text_anchored(&cur.fullname, FontId::Bold, 21.0 * k, c.text, pt(info.center().x, info.y + 22.0 * k), 0.5, 0.5);
        g.text_fit(&subtitle(cur), FontId::Regular, 14.0 * k, c.text_dim, Rect::new(info.x + 16.0 * k, info.y + 36.0 * k, info.w - 32.0 * k, 22.0 * k), 0.5);
        let _ = n;
    }

    fn systems_grid(&mut self, g: &mut Gfx, area: Rect, model: &mut Model, v: &View, dt: f32) {
        let k = self.k;
        let n = v.systems.len();
        let gap = self.theme.metrics.gap * k;
        let (want_cols, want_rows) = (self.theme.layout.grid_cols.max(2), self.theme.layout.grid_rows.max(1));
        let dots_h = 26.0 * k;
        let grid_area = Rect::new(area.x, area.y, area.w, area.h - dots_h);
        let min_tile = 84.0 * k;
        let cols = want_cols.min(((grid_area.w + gap) / (min_tile + gap)).floor().max(2.0) as usize);
        let tile_w = (grid_area.w - gap * (cols as f32 - 1.0)) / cols as f32;
        let rows = want_rows.min(((grid_area.h + gap) / (min_tile + gap)).floor().max(1.0) as usize);
        let tile = tile_w.min((grid_area.h - gap * (rows as f32 - 1.0)) / rows as f32).min(180.0 * k);
        let (gw, gh) = (tile * cols as f32 + gap * (cols as f32 - 1.0), tile * rows as f32 + gap * (rows as f32 - 1.0));
        let origin = pt(grid_area.center().x - gw / 2.0, grid_area.center().y - gh / 2.0);
        model.systems_cols = cols;

        let per_page = cols * rows;
        let pages = n.div_ceil(per_page);
        let page = model.system_cursor / per_page;
        lerp_to(&mut self.sys_page, page as f32, dt);
        let c = self.theme.colors.clone();
        let radius = self.theme.metrics.radius_tile * k;

        let mut selected_draw: Option<(usize, Rect)> = None;
        for p in page.saturating_sub(1)..=(page + 1).min(pages - 1) {
            let off = (p as f32 - self.sys_page) * (area.w + gap);
            for idx in p * per_page..((p + 1) * per_page).min(n) {
                let i = idx - p * per_page;
                let rect = Rect::new(origin.x + (i % cols) as f32 * (tile + gap) + off, origin.y + (i / cols) as f32 * (tile + gap), tile, tile);
                if !rect.intersects(&area.expand(30.0 * k)) {
                    continue;
                }
                if idx == model.system_cursor && model.focus == Focus::Content {
                    selected_draw = Some((idx, rect));
                    self.hits.push((rect, Hit::System(idx)));
                    continue;
                }
                self.system_tile(g, &v.systems[idx], rect, radius, false, &c.tile_text);
                self.hits.push((rect.intersect(&area), Hit::System(idx)));
            }
        }
        // The selected one is drawn last (on top, larger).
        if let Some((idx, rect)) = selected_draw {
            let big = rect.scale_about_center(1.1);
            self.system_tile(g, &v.systems[idx], big, radius * 1.1, true, &c.tile_text);
        }
        // Page indicator.
        if pages > 1 {
            let y = grid_area.bottom() + dots_h / 2.0;
            let dw = 10.0 * k;
            let total = pages as f32 * dw + (pages as f32 - 1.0) * dw;
            for p in 0..pages {
                let active = p == page;
                g.circle(pt(area.center().x - total / 2.0 + dw / 2.0 + p as f32 * 2.0 * dw, y), if active { dw * 0.55 } else { dw * 0.4 }, if active { c.on_bg } else { c.on_bg_dim.with_alpha_mul(0.6) });
            }
        }
    }

    fn system_tile(&self, g: &mut Gfx, s: &System, rect: Rect, radius: f32, selected: bool, text: &Color) {
        let color = self.theme.tile_color(s.def.as_ref().map_or(s.id.as_str(), |d| d.manufacturer.as_str()));
        let k = self.k;
        let m = &self.theme.metrics;
        let blur = if selected { m.shadow_blur * 1.8 } else { m.shadow_blur * 0.7 } * k;
        g.shadow(rect, radius, blur, m.shadow_offset_y * k * if selected { 1.6 } else { 1.0 }, self.theme.colors.shadow);
        g.fill_rrect(rect, radius, color);
        // Soft top highlight, like Cocoon icons.
        g.fill_rrect(Rect::new(rect.x + rect.w * 0.06, rect.y + rect.h * 0.05, rect.w * 0.88, rect.h * 0.42), radius * 0.8, Color::rgba(255, 255, 255, 36));
        let label = icon_label(s);
        let mut px = rect.w * 0.30;
        while px > 10.0 && g.text_width(&label, FontId::Bold, px) > rect.w * 0.82 {
            px -= 1.5;
        }
        g.text_anchored(&label, FontId::Bold, px, *text, pt(rect.center().x, rect.y + rect.h * 0.46), 0.5, 0.5);
        g.text_anchored(&s.games.len().to_string(), FontId::Regular, rect.w * 0.12, text.with_alpha_mul(0.85), pt(rect.center().x, rect.bottom() - rect.h * 0.17), 0.5, 0.5);
        if selected {
            g.stroke_rrect(rect.expand(3.0 * k), radius + 3.0 * k, 4.0 * k, self.theme.colors.on_bg);
        }
    }

    fn systems_carousel(&mut self, g: &mut Gfx, area: Rect, model: &mut Model, v: &View, dt: f32) {
        let k = self.k;
        model.systems_cols = 0;
        let n = v.systems.len();
        let target = model.system_cursor as f32;
        let half = n as f32 / 2.0;
        let mut d = target - self.carousel;
        if d > half { d -= n as f32 } else if d < -half { d += n as f32 }
        let step = d * (1.0 - (-dt * 12.0).exp());
        self.carousel = (self.carousel + if d.abs() < 0.003 { d } else { step }).rem_euclid(n as f32);

        let center = area.center();
        let ch = (area.h * 0.9).min(300.0 * k);
        let cw = ch * 1.5;
        let radius = self.theme.metrics.radius_tile * k;
        let mut order: Vec<(f32, usize)> = (0..n)
            .map(|i| {
                let mut o = i as f32 - self.carousel;
                if o > half { o -= n as f32 } else if o < -half { o += n as f32 }
                (o, i)
            })
            .filter(|(o, _)| o.abs() < 3.2)
            .collect();
        order.sort_by(|a, b| b.0.abs().total_cmp(&a.0.abs()));
        for (o, i) in order {
            let s = &v.systems[i];
            let sc = 1.0 - 0.36 * o.abs().min(1.0);
            let alpha = (1.0 - 0.3 * o.abs()).clamp(0.2, 1.0);
            let side = 0.64 * cw;
            let gap = 18.0 * k;
            let dist = o.abs().min(1.0) * (0.5 * cw + 0.5 * side + gap) + (o.abs() - 1.0).max(0.0) * (side + gap);
            let rect = Rect::from_center(pt(center.x + o.signum() * dist, center.y), cw * sc, ch * sc);
            let color = self.theme.tile_color(s.def.as_ref().map_or(s.id.as_str(), |d| d.manufacturer.as_str())).with_alpha_mul(alpha);
            g.shadow(rect, radius, self.theme.metrics.shadow_blur * k, self.theme.metrics.shadow_offset_y * k, self.theme.colors.shadow.with_alpha_mul(alpha));
            g.fill_rrect(rect, radius * sc, color);
            let label = icon_label(s);
            let mut px = rect.h * 0.34;
            while px > 10.0 && g.text_width(&label, FontId::Bold, px) > rect.w * 0.8 {
                px -= 2.0;
            }
            g.text_anchored(&label, FontId::Bold, px, self.theme.colors.tile_text.with_alpha_mul(alpha), rect.center(), 0.5, 0.5);
            if i == model.system_cursor && model.focus == Focus::Content {
                g.stroke_rrect(rect.expand(3.0 * k), radius * sc + 3.0 * k, 4.0 * k, self.theme.colors.on_bg);
            }
            self.hits.push((rect, Hit::System(i)));
        }
        let on_bg = self.theme.colors.on_bg_dim;
        let track = Rect::from_center(pt(area.center().x, area.bottom() - 2.0 * k), area.w * 0.4, 4.0 * k);
        self.scrollbar(g, track, n as f32, 1.0, self.carousel.min(n as f32 - 1.0), on_bg);
    }
}
