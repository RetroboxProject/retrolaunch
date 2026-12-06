use super::widgets::{Focus, Item, Items};
use super::{Ui, View};
use crate::geom::Rect;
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
    pub(super) fn apps_card(&mut self, g: &mut Gfx, screen: Rect, model: &mut Model, v: &View, dt: f32) {
        let Some(view) = model.apps.clone() else { return };
        let (k, c) = (self.k, self.theme.colors.clone());
        let panel = self.modal_panel(g, screen, 940.0 * k, 560.0 * k, "APPLICATIONS", &format!("{} apps", v.apps.len()));
        let area = Rect::new(panel.x + 28.0 * k, panel.y + 84.0 * k, panel.w - 56.0 * k, panel.h - 84.0 * k - 24.0 * k);
        if v.apps.is_empty() {
            g.text_anchored("No applications found", FontId::Bold, 22.0 * k, c.text_dim, area.center(), 0.5, 0.5);
        }
        let get = |i: usize| app_item(&v.apps[i]);
        let items = Items { len: v.apps.len(), icons: true, get: &get };
        let cursor = view.cursor.min(v.apps.len().saturating_sub(1));
        let focus = if view.ask.is_none() { cursor } else { usize::MAX };
        if v.config.apps_view == AppsStyle::Grid {
            let cols = self.grid_columns(area.w);
            model.apps_cols = cols;
            let mut scroll = self.apps_grid_scroll;
            self.item_grid(g, area, &items, cols, Focus { cursor: focus, scroll: &mut scroll, dt }, Hit::App);
            self.apps_grid_scroll = scroll;
        } else {
            model.apps_cols = 1;
            let mut scroll = self.apps_list_scroll;
            self.item_list(g, area, &items, Focus { cursor: focus, scroll: &mut scroll, dt }, Hit::App);
            self.apps_list_scroll = scroll;
        }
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
