//! The frame every menu and page shares: a card with its title (and buttons under it), and inside it
//! a stack of groups, each a shaded well with an optional heading above it. A group is a submenu in
//! itself, titled or not: the cards of a page, its controls and its lists are all groups.

use super::card::FOOTER_H;
use super::Ui;
use crate::geom::{pt, Rect};
use crate::gfx::{FontId, Gfx};
use retrolaunch_core::nav::{Footer, Hit};
use retrolaunch_theme::Color;

/// Title and subtitle space above the groups.
/// The tallest a menu may be (card and buttons together), as a fraction of the screen's height: taller content scrolls.
pub(super) const MAX_SCREEN_FRACTION: f32 = 0.85;
const HEAD_H: f32 = 78.0;
/// Room kept under the groups for a help line (feature pages only).
pub(super) const HELP_H: f32 = 48.0;
/// Strip at the right of the groups where the scrollbar runs.
const GUTTER: f32 = 18.0;
const HEADING_H: f32 = 30.0;
const WELL_PAD: f32 = 4.0;
const GAP: f32 = 10.0;

/// One group of a stack, measured: has a heading, and its content is `body` tall.
#[derive(Clone, Copy)]
pub(super) struct GroupSpec {
    pub heading: bool,
    pub body: f32,
}

/// Where a group landed.
pub(super) struct Placed {
    pub heading: Option<Rect>,
    pub well: Rect,
}

impl Ui {
    /// The menu card's own colour: a step darker than the wells it holds (which use the surface colour).
    pub(super) fn card_fill(&self) -> Color {
        let c = &self.theme.colors;
        let black = Color { r: 0, g: 0, b: 0, a: 255 };
        Color { a: 255, ..c.surface }.lerp(black, if self.theme.meta.dark { 0.16 } else { 0.07 })
    }

    /// Dims the page under a modal.
    pub(super) fn dim(&self, g: &mut Gfx, screen: Rect) {
        g.fill_rrect(screen, 0.0, self.theme.colors.overlay);
    }

    /// Height of a card whose groups need `stack` pixels (see [`Ui::stack_height`]).
    pub(super) fn frame_h(&self, stack: f32) -> f32 {
        HEAD_H * self.k + stack + 14.0 * self.k + self.help_space
    }

    /// The card: centred (with its buttons under it, from `footer_labels`; none: no buttons), the title
    /// at the top and the optional subtitle. The caller dims the page first and fills the groups.
    pub(super) fn modal_panel(&mut self, g: &mut Gfx, screen: Rect, w: f32, h: f32, title: &str, subtitle: &str) -> Rect {
        let (k, c) = (self.k, self.theme.colors.clone());
        let labels = std::mem::replace(&mut self.footer_labels, vec![("Back", Footer::Back)]);
        let room = if labels.is_empty() { 0.0 } else { FOOTER_H * k };
        let area = Rect::new(screen.x, screen.y, screen.w, screen.h - room);
        let panel = Rect::from_center(area.center(), w.min(screen.w - 40.0 * k), h.min(screen.h * MAX_SCREEN_FRACTION - room));
        self.panel(g, panel, self.theme.metrics.radius_card * k, self.card_fill());
        if !labels.is_empty() {
            self.footer(g, panel, &labels);
        }
        g.text_anchored(title, FontId::Bold, 19.0 * k, c.text_dim, pt(panel.center().x, panel.y + 34.0 * k), 0.5, 0.5);
        if !subtitle.is_empty() {
            g.text_anchored(subtitle, FontId::Regular, 15.0 * k, c.text_dim, pt(panel.center().x, panel.y + 62.0 * k), 0.5, 0.5);
        }
        panel
    }

    /// Where the groups go inside a card.
    pub(super) fn viewport(&self, panel: Rect) -> Rect {
        let k = self.k;
        Rect::new(panel.x + 12.0 * k, panel.y + HEAD_H * k, panel.w - 24.0 * k, (panel.h - HEAD_H * k - 14.0 * k - self.help_space).max(0.0))
    }

    /// Scrollbar of the groups: in the strip at the right of the viewport.
    pub(super) fn viewport_bar(&self, g: &mut Gfx, viewport: Rect, total: f32, offset: f32) {
        let k = self.k;
        self.scrollbar(g, Rect::new(viewport.right() - 10.0 * k, viewport.y + 2.0 * k, 4.0 * k, viewport.h - 4.0 * k), total, viewport.h, offset, self.theme.colors.text_dim);
    }

    fn group_h(&self, g: &GroupSpec) -> f32 {
        let k = self.k;
        (if g.heading { HEADING_H * k } else { 0.0 }) + g.body + 2.0 * WELL_PAD * k
    }

    /// Total height of a stack of groups.
    pub(super) fn stack_height(&self, groups: &[GroupSpec]) -> f32 {
        let gaps = groups.len().saturating_sub(1) as f32 * GAP * self.k;
        groups.iter().map(|g| self.group_h(g)).sum::<f32>() + gaps
    }

    /// Distance from the top of the stack to the top of group `i`'s content (its first row).
    pub(super) fn group_content_top(&self, groups: &[GroupSpec], i: usize) -> f32 {
        let k = self.k;
        let before: f32 = groups.iter().take(i).map(|g| self.group_h(g) + GAP * k).sum();
        before + if groups[i].heading { HEADING_H * k } else { 0.0 } + WELL_PAD * k
    }

    /// Lays the groups out inside `viewport`, scrolled by `scroll`.
    pub(super) fn stack_place(&self, viewport: Rect, groups: &[GroupSpec], scroll: f32) -> Vec<Placed> {
        let k = self.k;
        let w = viewport.w - GUTTER * k;
        let mut y = viewport.y - scroll;
        groups
            .iter()
            .map(|spec| {
                let heading = spec.heading.then(|| Rect::new(viewport.x, y, w, HEADING_H * k));
                let top = y + if spec.heading { HEADING_H * k } else { 0.0 };
                let well = Rect::new(viewport.x, top, w, spec.body + 2.0 * WELL_PAD * k);
                y = well.bottom() + GAP * k;
                Placed { heading, well }
            })
            .collect()
    }

    /// Draws a group's heading (as the Start menu titles its sections) and its well.
    pub(super) fn group_frame(&self, g: &mut Gfx, placed: &Placed, heading: Option<&str>) {
        let (k, c) = (self.k, &self.theme.colors);
        if let (Some(r), Some(text)) = (placed.heading, heading) {
            g.text_anchored(text, FontId::Bold, 14.0 * k, c.text_dim, pt(r.x + 8.0 * k, r.y + r.h * 0.62), 0.0, 0.5);
        }
        self.inset(g, placed.well);
    }

    /// A page of one group filling the card (feature lists, settings lists, value lists): draws its
    /// heading and well and returns the well. The scrollbar belongs in the strip beside it, see
    /// [`Ui::viewport_bar`].
    pub(super) fn single_group(&mut self, g: &mut Gfx, panel: Rect, heading: Option<&str>) -> Rect {
        let k = self.k;
        let viewport = self.viewport(panel);
        let head = if heading.is_some() { HEADING_H * k } else { 0.0 };
        let well = Rect::new(viewport.x, viewport.y + head, viewport.w - GUTTER * k, (viewport.h - head).max(0.0));
        let placed = Placed { heading: heading.map(|_| Rect::new(viewport.x, viewport.y, well.w, head)), well };
        self.group_frame(g, &placed, heading);
        well
    }

    /// The help line under the groups (feature pages; nothing when help is switched off).
    pub(super) fn help_line(&self, g: &mut Gfx, panel: Rect, text: &str) {
        if self.help_space <= 0.0 {
            return;
        }
        let k = self.k;
        let viewport = self.viewport(panel);
        let area = Rect::new(panel.x + 26.0 * k, viewport.bottom() + 4.0 * k, panel.w - 52.0 * k, self.help_space - 6.0 * k);
        g.text_wrapped(text, FontId::Regular, 15.0 * k, self.theme.colors.text_dim, area, 2);
    }

    /// Room to keep for a help line: set by the pages that have one, before they open their card.
    pub(super) fn reserve_help(&mut self, on: bool) {
        self.help_space = if on && self.help_on { HELP_H * self.k } else { 0.0 };
    }

    /// A short list of values to pick from, over the page: A chooses, B cancels.
    pub(super) fn pick_list(&mut self, g: &mut Gfx, screen: Rect, title: &str, options: &[String], cursor: usize) {
        let (k, c) = (self.k, self.theme.colors.clone());
        self.dim(g, screen);
        let row_h = 46.0 * k;
        let visible = ((screen.h * MAX_SCREEN_FRACTION - 160.0 * k) / row_h).floor().max(3.0) as usize;
        let shown = options.len().min(visible);
        let first = cursor.saturating_sub(shown - 1).min(options.len() - shown);
        self.footer_labels = vec![("Cancel", Footer::Back)];
        self.help_space = 0.0;
        let h = self.frame_h(self.stack_height(&[GroupSpec { heading: false, body: shown as f32 * row_h }]));
        let panel = self.modal_panel(g, screen, 560.0 * k, h, title, "");
        let well = self.single_group(g, panel, None);
        for (n, i) in (first..first + shown).enumerate() {
            let r = Rect::new(well.x + 6.0 * k, well.y + WELL_PAD * k + n as f32 * row_h, well.w - 12.0 * k, row_h - 4.0 * k);
            if i == cursor {
                g.fill_rrect(r, self.theme.metrics.radius_row * k, c.accent);
            }
            g.text_fit(&options[i], FontId::Regular, 19.0 * k, if i == cursor { c.accent_text } else { c.text }, r.shrink_xy(18.0 * k, 0.0), 0.0);
            self.hits.push((r, Hit::FeaturePick(i)));
        }
        let viewport = self.viewport(panel);
        self.viewport_bar(g, viewport, options.len() as f32 * row_h, first as f32 * row_h);
    }
}
