//! Features page: the options of a system or game (shader set, decoration set,
//! scaling…) as a list with each current value, through the shared list widget.

use super::widgets::{Focus, Item, Items};
use super::{Ui, View};
use crate::geom::{pt, Rect};
use crate::gfx::{FontId, Gfx};
use retrolaunch_core::nav::{Footer, Hit, Model};

impl Ui {
    pub(super) fn features_page(&mut self, g: &mut Gfx, screen: Rect, model: &Model, _v: &View, dt: f32) {
        let Some(view) = &model.features else { return };
        // A value list or the calendar replaces the page instead of lying over it.
        if let Some(row) = view.rows.get(view.cursor) {
            if let Some(cal) = &view.calendar {
                self.calendar_dialog(g, screen, &row.feature.name, cal);
                return;
            }
            if let Some(cur) = view.picker {
                self.pick_list(g, screen, &row.feature.name, &row.options(), cur);
                return;
            }
        }
        let (k, c) = (self.k, self.theme.colors.clone());
        let scraper = model.scraper.as_ref();
        self.footer_labels = if scraper.is_some() {
            vec![("Back", Footer::Back), ("Scrape now", Footer::Accept)]
        } else if view.meta.is_some() { vec![("Cancel", Footer::Back), ("Scrap", Footer::Scrape), ("Save", Footer::Accept)] } else { vec![("Back", Footer::Back)] };
        let panel = if scraper.is_some() {
            self.modal_panel(g, screen, 860.0 * k, 580.0 * k, "", "")
        } else {
            self.modal_panel(g, screen, 860.0 * k, 580.0 * k, &view.title, "")
        };
        if let Some(menu) = scraper {
            // Tabs like EmulationStation's scraper page: L1/R1 or a click change them.
            let (tw, th, gap) = (170.0 * k, 38.0 * k, 10.0 * k);
            let n = retrolaunch_core::scrapermenu::TABS.len() as f32;
            let mut x = panel.center().x - (n * tw + (n - 1.0) * gap) / 2.0;
            for (i, name) in retrolaunch_core::scrapermenu::TABS.iter().enumerate() {
                let r = Rect::new(x, panel.y + 18.0 * k, tw, th);
                x += tw + gap;
                let on = i == menu.tab;
                g.fill_rrect(r, r.h / 2.0, if on { c.accent } else { c.text_dim.with_alpha_mul(0.14) });
                g.text_fit(name, FontId::Bold, 16.0 * k, if on { c.accent_text } else { c.text }, r.shrink_xy(8.0 * k, 0.0), 0.5);
                self.hits.push((r, Hit::ScraperTab(i)));
            }
        }
        let area = Rect::new(panel.x + 26.0 * k, panel.y + 84.0 * k, panel.w - 52.0 * k, panel.h - 84.0 * k - 78.0 * k);
        // The section's name, as the Start menu titles its sections.
        g.text_anchored(&view.sub.as_deref().unwrap_or(&view.section()).to_uppercase(), FontId::Bold, 14.0 * k, c.text_dim, pt(area.x - 6.0 * k, panel.y + 66.0 * k), 0.0, 0.5);
        self.inset(g, Rect::new(area.x - 14.0 * k, area.y - 6.0 * k, area.w + 28.0 * k, area.h + 12.0 * k));
        let vis = view.visible_rows();
        if vis.is_empty() {
            g.text_anchored("No features for this emulator", FontId::Bold, 22.0 * k, c.text_dim, area.center(), 0.5, 0.5);
        }
        // Passwords and keys are not shown in clear.
        let shown: Vec<String> = view
            .rows
            .iter()
            .map(|r| if r.is_text() && r.value.is_some() && (r.feature.key.ends_with("password") || r.feature.key.ends_with("_key")) { "•".repeat(8) } else { r.shown() })
            .collect();
        // A switch row shows its state as the switch; unset, it shows "Default" beside a switch that is off.
        let get = |p: usize| {
            let i = vis[p];
            let row = &view.rows[i];
            let sw = row.switch();
            let value = if matches!(sw, Some(Some(_))) || row.submenu.is_some() { None } else { Some(shown[i].as_str()) };
            Item { label: &row.feature.name, image: None, starred: false, value, toggle: sw.map(|s| s.unwrap_or(false)), chevron: row.submenu.is_some() }
        };
        let items = Items { len: vis.len(), icons: false, get: &get };
        let cursor = if view.edit.is_some() || self.footer_focus.is_some() { usize::MAX } else { vis.iter().position(|i| *i == view.cursor).unwrap_or(0) };
        let mut scroll = self.features_scroll;
        let rows_of = vis.clone();
        self.item_list(g, area, &items, Focus { cursor, scroll: &mut scroll, dt }, |p| Hit::Feature(rows_of[p]));
        self.features_scroll = scroll;
        // What the highlighted feature does, under the list.
        let desc = Rect::new(panel.x + 30.0 * k, panel.bottom() - 70.0 * k, panel.w - 60.0 * k, 54.0 * k);
        g.text_wrapped(view.description(), FontId::Regular, 15.0 * k, c.text_dim, desc, 2);
        if let Some(kb) = &view.edit {
            self.keyboard_dialog(g, screen, &view.rows[view.cursor].feature.name, kb);
        }
    }
}
