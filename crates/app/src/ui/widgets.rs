//! Reusable item widgets: a scrolling list and a grid of tiles. The game lists
//! and the Applications card both draw through them, so anything that is "a set
//! of named things with an optional picture" looks and behaves the same.

use super::{lerp_to, Ui};
use crate::geom::{pt, Rect};
use crate::gfx::{Fit, FontId, Gfx, Icon};
use retrolaunch_core::nav::Hit;
use retrolaunch_theme::Color;
use std::path::Path;

const GOLD: Color = Color::rgb(244, 190, 52);

/// What a list row or grid tile shows.
pub struct Item<'a> {
    pub label: &'a str,
    /// Picture (box art, app icon); a coloured initial stands in when absent.
    pub image: Option<&'a Path>,
    /// Star mark (favorites).
    pub starred: bool,
    /// Current value shown at the right of a list row (settings-style).
    pub value: Option<&'a str>,
    /// A yes/no row, drawn as a switch.
    pub toggle: Option<bool>,
    /// The row opens a page: a chevron stands in for the value.
    pub chevron: bool,
}

/// Where the items come from: `len` of them, fetched by index so callers do not
/// have to build a vector for thousands of games.
pub struct Items<'a> {
    pub len: usize,
    /// Rows start with a small picture (or initial) of the item.
    pub icons: bool,
    pub get: &'a dyn Fn(usize) -> Item<'a>,
}

/// Where the user is in a list or grid: the focused item, the caller's smoothed
/// scroll position and the frame time that animates it.
pub struct Focus<'a> {
    pub cursor: usize,
    pub scroll: &'a mut f32,
    pub dt: f32,
}

/// Wanted tile width of the grid at design scale.
pub const TILE_WANT: f32 = 190.0;

impl Ui {
    /// Columns the grid will use in a box `width` wide.
    pub(super) fn grid_columns(&self, width: f32) -> usize {
        let gap = self.theme.metrics.gap * self.k;
        (((width + gap) / (TILE_WANT * self.k + gap)).floor() as usize).max(1)
    }

    /// The well that holds a menu's options: the surface colour, one step lighter than the card.
    pub(super) fn inset(&self, g: &mut Gfx, r: Rect) {
        g.fill_rrect(r, self.theme.metrics.radius_card * 0.6 * self.k, Color { a: 255, ..self.theme.colors.surface });
    }

    /// A thin scrollbar along `track` (vertical when it is taller than wide): `offset` into `total`,
    /// `view` of which is visible, all in the same unit. Nothing is drawn when everything fits.
    pub(super) fn scrollbar(&self, g: &mut Gfx, track: Rect, total: f32, view: f32, offset: f32, color: Color) {
        if total <= view + 0.01 || view <= 0.0 {
            return;
        }
        let vertical = track.h > track.w;
        let len = if vertical { track.h } else { track.w };
        let thumb = (len * view / total).clamp(24.0 * self.k, len);
        let at = (len - thumb) * (offset / (total - view)).clamp(0.0, 1.0);
        let thick = if vertical { track.w } else { track.h };
        g.fill_rrect(track, thick / 2.0, color.with_alpha_mul(0.18));
        let bar = if vertical { Rect::new(track.x, track.y + at, track.w, thumb) } else { Rect::new(track.x + at, track.y, thumb, track.h) };
        g.fill_rrect(bar, thick / 2.0, color.with_alpha_mul(0.6));
    }

    /// Scrolling list of rows inside `area`; the cursor row is highlighted.
    /// `scroll` is the caller's smoothed first row. Rows register `hit(index)`.
    pub(super) fn item_list(&mut self, g: &mut Gfx, area: Rect, items: &Items, view: Focus, hit: impl Fn(usize) -> Hit) {
        let Focus { cursor, scroll, dt } = view;
        let (k, c) = (self.k, self.theme.colors.clone());
        let row_h = 42.0 * k;
        let visible = (area.h / row_h).floor().max(1.0);
        let max_scroll = (items.len as f32 - visible).max(0.0);
        lerp_to(scroll, (cursor as f32 - (visible - 1.0) / 2.0).clamp(0.0, max_scroll), dt);
        let first = scroll.floor() as usize;
        let frac = *scroll - first as f32;
        g.clip(Some(area));
        for row in 0..=(visible as usize + 1) {
            let pos = first + row;
            if pos >= items.len {
                break;
            }
            let item = (items.get)(pos);
            // A strip at the right stays free for the scrollbar.
            let rect = Rect::new(area.x, area.y + (row as f32 - frac) * row_h, area.w - 18.0 * k, row_h - 3.0 * k);
            let sel = pos == cursor;
            if sel {
                g.fill_rrect(rect, self.theme.metrics.radius_row * k, c.accent);
            }
            let fg = if sel { c.accent_text } else { c.text };
            let left = if items.icons { 54.0 * k } else { 16.0 * k };
            if items.icons {
                self.item_icon(g, Rect::from_center(pt(rect.x + 30.0 * k, rect.center().y), 30.0 * k, 30.0 * k), &item, 6);
            }
            let mut right_pad = if item.starred { 44.0 * k } else { 18.0 * k };
            // Right to left: the switch or chevron first, then the value text before it.
            let mut edge = rect.right() - 18.0 * k;
            if let Some(on) = item.toggle {
                self.switch(g, Rect::from_center(pt(edge - 23.0 * k, rect.center().y), 46.0 * k, 24.0 * k), on, sel);
                edge -= 60.0 * k;
                right_pad += 60.0 * k;
            }
            if item.chevron {
                let dim = if sel { c.accent_text } else { c.text_dim };
                g.icon(Icon::ChevronRight, Rect::from_center(pt(edge - 8.0 * k, rect.center().y), 18.0 * k, 18.0 * k), dim);
                right_pad += 30.0 * k;
            }
            if let Some(val) = item.value {
                let vw = g.text_width(val, FontId::Bold, 17.0 * k).min(rect.w * 0.4);
                let dim = if sel { c.accent_text } else { c.text_dim };
                g.text_fit(val, FontId::Bold, 17.0 * k, dim, Rect::new(edge - vw, rect.y, vw, rect.h), 1.0);
                right_pad += vw + 16.0 * k;
            }
            g.text_fit(item.label, FontId::Regular, 19.0 * k, fg, Rect::new(rect.x + left, rect.y, rect.w - left - right_pad, rect.h), 0.0);
            if item.starred {
                g.icon(Icon::Star, Rect::from_center(pt(rect.right() - 24.0 * k, rect.center().y), 18.0 * k, 18.0 * k), if sel { c.accent_text } else { GOLD });
            }
            self.hits.push((rect.intersect(&area), hit(pos)));
        }
        g.clip(None);
        self.scrollbar(g, Rect::new(area.right() - 9.0 * k, area.y + 2.0 * k, 4.0 * k, area.h - 4.0 * k), items.len as f32, visible, *scroll, c.text_dim);
    }

    /// Grid of tiles in `area` (`cols` from [`Ui::grid_columns`]); the cursor tile is
    /// enlarged and outlined.
    #[allow(clippy::too_many_arguments)] // draw helper: layout, data and animation inputs
    pub(super) fn item_grid(&mut self, g: &mut Gfx, area: Rect, items: &Items, cols: usize, view: Focus, hit: impl Fn(usize) -> Hit) {
        let Focus { cursor, scroll, dt } = view;
        let k = self.k;
        let gap = self.theme.metrics.gap * k;
        let tw = (area.w - gap * (cols as f32 - 1.0)) / cols as f32;
        let label_h = 34.0 * k;
        let th = tw * 0.95 + label_h;
        let row_h = th + gap;
        let rows = items.len.div_ceil(cols);
        let visible = (area.h / row_h).max(1.0);
        let max_scroll = (rows as f32 - visible).max(0.0);
        lerp_to(scroll, ((cursor / cols) as f32 - (visible - 1.0) / 2.0).clamp(0.0, max_scroll), dt);
        let first = scroll.floor() as usize;
        let frac = *scroll - first as f32;
        g.clip(Some(area.expand(10.0 * k)));
        let radius = self.theme.metrics.radius_card * 0.8 * k;
        let mut selected: Option<(Rect, usize)> = None;
        for row in first..(first + visible.ceil() as usize + 2).min(rows) {
            for col in 0..cols {
                let pos = row * cols + col;
                if pos >= items.len {
                    break;
                }
                let rect = Rect::new(area.x + col as f32 * (tw + gap), area.y + (row as f32 - first as f32 - frac) * row_h + 6.0 * k, tw, th);
                self.hits.push((rect.intersect(&area), hit(pos)));
                if pos == cursor {
                    selected = Some((rect, pos));
                    continue;
                }
                self.item_tile(g, &(items.get)(pos), rect, radius, false, label_h);
            }
        }
        if let Some((rect, pos)) = selected {
            self.item_tile(g, &(items.get)(pos), rect.scale_about_center(1.07), radius * 1.07, true, label_h * 1.07);
        }
        g.clip(None);
        let c = self.theme.colors.clone();
        self.scrollbar(g, Rect::new(area.right() + 5.0 * k, area.y, 4.0 * k, area.h), rows as f32, visible, *scroll, c.on_bg_dim);
    }

    fn item_tile(&self, g: &mut Gfx, item: &Item, rect: Rect, radius: f32, selected: bool, label_h: f32) {
        let (k, c) = (self.k, self.theme.colors.clone());
        let m = &self.theme.metrics;
        g.shadow(rect, radius, m.shadow_blur * k * if selected { 1.6 } else { 0.8 }, m.shadow_offset_y * k, c.shadow);
        g.fill_rrect(rect, radius, c.surface);
        let img = Rect::new(rect.x + 8.0 * k, rect.y + 8.0 * k, rect.w - 16.0 * k, rect.h - label_h - 10.0 * k);
        self.item_icon(g, img, item, 6);
        g.text_fit(item.label, FontId::Regular, 14.0 * k, c.text, Rect::new(rect.x + 10.0 * k, rect.bottom() - label_h, rect.w - 20.0 * k, label_h), 0.5);
        if item.starred {
            g.circle(pt(rect.right() - 20.0 * k, rect.y + 20.0 * k), 13.0 * k, c.surface);
            g.icon(Icon::Star, Rect::from_center(pt(rect.right() - 20.0 * k, rect.y + 20.0 * k), 16.0 * k, 16.0 * k), GOLD);
        }
        if selected {
            g.stroke_rrect(rect.expand(3.0 * k), radius + 3.0 * k, 4.0 * k, c.accent);
        }
    }

    /// The item's picture, or a coloured tile with its initial while there is none.
    fn item_icon(&self, g: &mut Gfx, r: Rect, item: &Item, round: u8) {
        if item.image.is_some_and(|p| g.image(p, r, Fit::Contain, round)) {
            return;
        }
        let c = &self.theme.colors;
        g.fill_rrect(r, self.theme.metrics.radius_row * self.k.min(r.w / 40.0).max(0.4), self.theme.tile_color(item.label).with_alpha_mul(0.85));
        let initial = item.label.chars().next().map(|ch| ch.to_uppercase().to_string()).unwrap_or_default();
        g.text_anchored(&initial, FontId::Bold, r.h * 0.4, c.tile_text, r.center(), 0.5, 0.5);
    }
}
