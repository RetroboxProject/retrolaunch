//! Modal menus: centered card with rounded rows and ←/→ values.

use super::{Ui, View};
use crate::geom::{pt, Rect};
use crate::gfx::{FontId, Gfx, Icon};
use crate::svg::Svg;
use retrolaunch_core::nav::{ChoiceKind, Hit, MenuAction, MenuEnv, MenuKind, Model};
use retrolaunch_core::PowerAction;
use retrolaunch_theme::Color;

/// The icon of a menu row, by what it does.
fn icon_of(action: &MenuAction) -> Option<Svg> {
    Some(match action {
        MenuAction::Open(kind) => match kind {
            MenuKind::Settings => Svg::Settings,
            MenuKind::Collections | MenuKind::AutoCollections | MenuKind::CustomCollections => Svg::BookOpen,
            MenuKind::Power => Svg::Power,
            MenuKind::SystemSort => Svg::ArrowUp,
            MenuKind::AddToList => Svg::Save,
            MenuKind::Letters => Svg::Skip,
            MenuKind::SystemsDisplayed | MenuKind::GroupedSystems | MenuKind::StartSystem => Svg::Gamepad,
            _ => Svg::Info,
        },
        MenuAction::OpenSettings(_) => Svg::Settings,
        MenuAction::OpenApps => Svg::System,
        MenuAction::OpenFeatures(_) => Svg::Gamepad,
        MenuAction::Rescan => Svg::Refresh,
        MenuAction::Close => Svg::Close,
        MenuAction::CycleTheme => Svg::Sun,
        MenuAction::Power(PowerAction::Shutdown) => Svg::Power,
        MenuAction::Power(PowerAction::Reboot) => Svg::Restart,
        MenuAction::Power(PowerAction::Suspend) => Svg::Moon,
        MenuAction::NewCollection | MenuAction::TypeFilter => Svg::Keyboard,
        MenuAction::RandomGame | MenuAction::NextLetter => Svg::Skip,
        MenuAction::CycleGameSort | MenuAction::OpenChoice(ChoiceKind::Sort) => Svg::ArrowUp,
        MenuAction::OpenChoice(_) => Svg::Info,
        MenuAction::ToggleFavoritesFirst => Svg::Trophy,
        MenuAction::DeleteCollection | MenuAction::RemoveFromList => Svg::Delete,
        MenuAction::ResetFilters => Svg::History,
        _ => return None,
    })
}

impl Ui {
    pub(super) fn menu(&mut self, g: &mut Gfx, screen: Rect, model: &Model, v: &View) {
        let (k, c) = (self.k, self.theme.colors.clone());
        g.fill_rrect(screen, 0.0, c.overlay);
        let Some(top) = model.menus.last() else { return };
        let env = MenuEnv { config: v.config, power: v.power, retrobox: v.retrobox, themes: v.themes, systems: v.systems, pads: v.pads, caps: v.caps };
        let items = model.menu_items(top.kind, &env);
        let row_h = 50.0 * k;
        let sec_h = 34.0 * k;
        let w = (640.0 * k).min(screen.w - 40.0 * k);
        let head = 70.0 * k;
        let foot = 18.0 * k;
        // Height of each row, headings included, and the scroll that keeps the cursor in view.
        let heights: Vec<f32> = items.iter().map(|it| row_h + if it.section.is_some() { sec_h } else { 0.0 }).collect();
        let total: f32 = heights.iter().sum();
        let avail = (screen.h - 40.0 * k - head - foot).max(row_h);
        let h = head + total.min(avail) + foot;
        let before: f32 = heights.iter().take(top.cursor).sum();
        let cur_h = heights.get(top.cursor).copied().unwrap_or(row_h);
        let scroll = (before + cur_h - avail).max(0.0).min((total - avail).max(0.0));
        let panel = Rect::from_center(screen.center(), w, h);
        self.card(g, panel, self.theme.metrics.radius_card * k, c.surface);
        g.text_anchored(&Model::menu_title(top.kind), FontId::Bold, 19.0 * k, c.text_dim, pt(panel.center().x, panel.y + 36.0 * k), 0.5, 0.5);
        let clip = Rect::new(panel.x, panel.y + head, panel.w, h - head - foot);
        let mut y = panel.y + head - scroll;
        for (i, it) in items.iter().enumerate() {
            let mut rect_y = y;
            y += heights[i];
            if let Some(sec) = it.section {
                if rect_y + sec_h > clip.y && rect_y < clip.bottom() {
                    g.text_anchored(sec, FontId::Bold, 14.0 * k, c.text_dim, pt(panel.x + 32.0 * k, rect_y + sec_h * 0.6), 0.0, 0.5);
                }
                rect_y += sec_h;
            }
            if rect_y < clip.y - 1.0 || rect_y + row_h > clip.bottom() + 1.0 {
                continue;
            }
            let rect = Rect::new(panel.x + 14.0 * k, rect_y, panel.w - 28.0 * k, row_h - 4.0 * k);
            let sel = i == top.cursor;
            if sel {
                g.fill_rrect(rect, self.theme.metrics.radius_row * k, c.accent);
            }
            let (fg, dim): (Color, Color) = if sel { (c.accent_text, c.accent_text.with_alpha_mul(0.85)) } else { (c.text, c.text_dim) };
            let mut label_x = rect.x + 18.0 * k;
            if let Some(icon) = icon_of(&it.action) {
                g.svg(icon, Rect::from_center(pt(label_x + 12.0 * k, rect.center().y), 24.0 * k, 24.0 * k), fg);
                label_x += 40.0 * k;
            }
            let label_w = if it.value.is_some() { rect.w * 0.55 } else { rect.w - 36.0 * k } - (label_x - rect.x - 18.0 * k);
            g.text_fit(&it.label, FontId::Regular, 19.0 * k, fg, Rect::new(label_x, rect.y, label_w, rect.h), 0.0);
            let cx = rect.right() - 18.0 * k;
            if it.submenu && it.value.is_none() {
                g.icon(Icon::ChevronRight, Rect::from_center(pt(cx - 7.0 * k, rect.center().y), 16.0 * k, 16.0 * k), dim);
            } else if let Some(val) = &it.value {
                let vw = g.text_width(val, FontId::Bold, 17.0 * k);
                g.icon(Icon::ChevronRight, Rect::from_center(pt(cx - 7.0 * k, rect.center().y), 16.0 * k, 16.0 * k), dim);
                g.text_anchored(val, FontId::Bold, 17.0 * k, fg, pt(cx - 20.0 * k, rect.center().y), 1.0, 0.5);
                g.icon(Icon::ChevronLeft, Rect::from_center(pt(cx - 20.0 * k - vw - 12.0 * k, rect.center().y), 16.0 * k, 16.0 * k), dim);
            }
            self.hits.push((rect, Hit::MenuItem(i)));
        }
    }
}
