use super::widgets::{Focus, Item, Items};
use super::{Footer, Ui, View};
use crate::geom::{pt, Rect};
use crate::gfx::{FontId, Gfx};
use retrolaunch_core::apps::AppEntry;
use retrolaunch_core::nav::{Hit, Model};
use retrolaunch_core::AppsStyle;
use retrolaunch_theme::Color;

/// An app as the shared list/grid widgets show it.
fn app_item(app: &AppEntry) -> Item<'_> {
    Item { label: &app.name, image: app.icon_path.as_deref(), starred: false, value: None, toggle: None, chevron: false }
}

impl Ui {
    /// The applications, laid out like a gamelist: a card with a title line and the shared list (or a
    /// header pill over the grid), filling the content area over the dimmed page.
    pub(super) fn apps_card(&mut self, g: &mut Gfx, screen: Rect, model: &mut Model, v: &View, dt: f32) {
        let Some(view) = model.apps.clone() else { return };
        let (k, c) = (self.k, self.theme.colors.clone());
        let m = self.theme.metrics.margin * k;
        let top = m * 0.7 + 46.0 * k + 14.0 * k;
        // The page is its own screen, like a gamelist: the dashboard does not show through (the top bar stays).
        g.clip(Some(Rect::new(0.0, top - 6.0 * k, screen.w, screen.h - top + 6.0 * k - 36.0 * k)));
        g.draw_background();
        g.clip(None);
        let area = Rect::new(m, top, screen.w - 2.0 * m, (screen.h - top - super::card::FOOTER_H * k - 24.0 * k).max(120.0 * k));
        let grid = v.config.apps_view == AppsStyle::Grid;
        let cursor = view.cursor.min(v.apps.len().saturating_sub(1));
        let title = format!("Applications   {} / {}   ·   {}", if v.apps.is_empty() { 0 } else { cursor + 1 }, v.apps.len(), if grid { "Grid" } else { "List" });
        let get = |i: usize| app_item(&v.apps[i]);
        let items = Items { len: v.apps.len(), icons: true, get: &get };
        let focus = if view.ask.is_none() { cursor } else { usize::MAX };
        let footer_on;
        if grid {
            let head = Rect::new(area.x, area.y, g.text_width(&title, FontId::Bold, 15.0 * k) + 36.0 * k, 36.0 * k);
            self.card(g, head, head.h / 2.0, c.surface);
            g.text_anchored(&title, FontId::Bold, 15.0 * k, c.text, pt(head.x + 18.0 * k, head.center().y), 0.0, 0.5);
            let body = Rect::new(area.x, head.bottom() + self.theme.metrics.gap * k * 0.6, area.w, area.bottom() - head.bottom() - self.theme.metrics.gap * k * 0.6);
            let cols = self.grid_columns(body.w);
            model.apps_cols = cols;
            let mut scroll = self.apps_grid_scroll;
            self.item_grid(g, body, &items, cols, Focus { cursor: focus, scroll: &mut scroll, dt }, Hit::App);
            self.apps_grid_scroll = scroll;
            footer_on = area;
        } else {
            model.apps_cols = 1;
            let card = Rect::from_center(area.center(), (780.0 * k).min(area.w), area.h);
            self.card(g, card, self.theme.metrics.radius_card * k, c.surface);
            let head_h = 46.0 * k;
            g.text_fit(&title, FontId::Bold, 15.0 * k, c.text_dim, Rect::new(card.x + 20.0 * k, card.y, card.w - 40.0 * k, head_h), 0.0);
            let rows = Rect::new(card.x + 10.0 * k, card.y + head_h, card.w - 20.0 * k, card.h - head_h - 10.0 * k);
            let mut scroll = self.apps_list_scroll;
            self.item_list(g, rows, &items, Focus { cursor: focus, scroll: &mut scroll, dt }, Hit::App);
            self.apps_list_scroll = scroll;
            footer_on = card;
        }
        if v.apps.is_empty() {
            g.text_anchored("No applications found", FontId::Bold, 22.0 * k, c.text_dim, area.center(), 0.5, 0.5);
        }
        let labels = std::mem::replace(&mut self.footer_labels, vec![("Back", Footer::Back)]);
        self.footer(g, footer_on, &labels);
        if let Some(ask) = &view.ask {
            let target = v.apps.get(ask.target).map_or("", |a| a.name.as_str());
            self.replace_dialog(g, screen, &ask.running, target);
        }
    }

    pub(super) fn replace_dialog(&mut self, g: &mut Gfx, screen: Rect, running: &str, target: &str) {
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
