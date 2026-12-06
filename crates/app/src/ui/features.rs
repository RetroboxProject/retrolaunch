//! Features page: the options of a system or game (shader set, decoration set,
//! scaling…) as a list with each current value, through the shared list widget.

use super::widgets::{Focus, Item, Items};
use super::{Ui, View};
use crate::geom::Rect;
use crate::gfx::{FontId, Gfx};
use retrolaunch_core::nav::{Hit, Model};

impl Ui {
    pub(super) fn features_page(&mut self, g: &mut Gfx, screen: Rect, model: &Model, _v: &View, dt: f32) {
        let Some(view) = &model.features else { return };
        let (k, c) = (self.k, self.theme.colors.clone());
        let panel = self.modal_panel(g, screen, 860.0 * k, 580.0 * k, &view.title, &view.section());
        let area = Rect::new(panel.x + 26.0 * k, panel.y + 84.0 * k, panel.w - 52.0 * k, panel.h - 84.0 * k - 78.0 * k);
        if view.rows.is_empty() {
            g.text_anchored("No features for this emulator", FontId::Bold, 22.0 * k, c.text_dim, area.center(), 0.5, 0.5);
        }
        let shown: Vec<String> = view.rows.iter().map(|r| r.shown()).collect();
        let get = |i: usize| Item { label: &view.rows[i].feature.name, image: None, starred: false, value: Some(&shown[i]) };
        let items = Items { len: view.rows.len(), icons: false, get: &get };
        let cursor = if view.edit.is_some() { usize::MAX } else { view.cursor };
        let mut scroll = self.features_scroll;
        self.item_list(g, area, &items, Focus { cursor, scroll: &mut scroll, dt }, Hit::Feature);
        self.features_scroll = scroll;
        // What the highlighted feature does, under the list.
        let desc = Rect::new(panel.x + 30.0 * k, panel.bottom() - 70.0 * k, panel.w - 60.0 * k, 54.0 * k);
        g.text_wrapped(view.description(), FontId::Regular, 15.0 * k, c.text_dim, desc, 2);
        if let Some(kb) = &view.edit {
            self.keyboard_dialog(g, screen, &view.rows[view.cursor].feature.name, kb);
        }
    }
}
