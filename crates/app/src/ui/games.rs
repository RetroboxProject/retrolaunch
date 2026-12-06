//! Gamelist: basic list, detailed (list + info card) and grid, inside
//! the theme's rounded cards.

use super::widgets::{Focus, Item, Items};
use super::{Ui, View};
use crate::geom::{pt, Rect};
use crate::gfx::{Fit, FontId, Gfx};
use retrolaunch_core::nav::{Hit, Model};
use retrolaunch_core::sysconfig::Flag;
use retrolaunch_core::{Game, System, ViewStyle};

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
        let filtered = if view.filter.is_active() { "   ·   Filtered" } else { "" };
        let title = format!("{}   {} / {}   ·   {}   ·   {}{filtered}", sys.fullname, cursor + 1, order.len(), style.label(), sort.label());
        let origin = sys.collection && v.config.systems.flag(Flag::ShowOrigin);
        match style {
            ViewStyle::Basic => {
                let card = Rect::from_center(r.center(), (780.0 * k).min(r.w), r.h);
                self.list_card(g, card, sys, &order, cursor, &title, origin, dt);
            }
            ViewStyle::Detailed => {
                let lw = (r.w * 0.46).min(640.0 * k);
                self.list_card(g, Rect::new(r.x, r.y, lw, r.h), sys, &order, cursor, &title, origin, dt);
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
                self.games_grid(g, area, model, sys, &order, cursor, origin, dt);
            }
        }
    }

    #[allow(clippy::too_many_arguments)] // draw helper: layout, data and animation inputs
    fn list_card(&mut self, g: &mut Gfx, card: Rect, sys: &System, order: &[usize], cursor: usize, title: &str, origin: bool, dt: f32) {
        let (k, c) = (self.k, self.theme.colors.clone());
        self.card(g, card, self.theme.metrics.radius_card * k, c.surface);
        let head_h = 46.0 * k;
        g.text_fit(title, FontId::Bold, 15.0 * k, c.text_dim, Rect::new(card.x + 20.0 * k, card.y, card.w - 40.0 * k, head_h), 0.0);
        let rows_area = Rect::new(card.x + 10.0 * k, card.y + head_h, card.w - 20.0 * k, card.h - head_h - 10.0 * k);
        let get = |pos: usize| game_item(&sys.games[order[pos]], origin);
        let items = Items { len: order.len(), icons: false, get: &get };
        let mut scroll = self.list_scroll;
        self.item_list(g, rows_area, &items, Focus { cursor, scroll: &mut scroll, dt }, Hit::Game);
        self.list_scroll = scroll;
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
    fn games_grid(&mut self, g: &mut Gfx, area: Rect, model: &mut Model, sys: &System, order: &[usize], cursor: usize, origin: bool, dt: f32) {
        let cols = self.grid_columns(area.w);
        model.grid_cols = cols;
        let get = |pos: usize| game_item(&sys.games[order[pos]], origin);
        let items = Items { len: order.len(), icons: false, get: &get };
        let mut scroll = self.grid_scroll;
        self.item_grid(g, area, &items, cols, Focus { cursor, scroll: &mut scroll, dt }, Hit::Game);
        self.grid_scroll = scroll;
    }
}

/// A game as the shared list/grid widgets show it.
fn game_item(game: &Game, origin: bool) -> Item<'_> {
    // In a collection, the system the game belongs to.
    let value = origin.then(|| game.origin.as_ref().map(|o| o.def.as_ref().map_or(o.id.as_str(), |d| d.name.as_str()))).flatten();
    Item { label: &game.name, image: game.thumbnail.as_ref().or(game.image.as_ref()).map(std::path::PathBuf::as_path), starred: game.favorite, value, toggle: None, chevron: false }
}
