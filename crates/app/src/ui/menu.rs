//! Modal menus: centered card with rounded rows and ←/→ values.

use super::{Ui, View};
use crate::geom::{pt, Rect};
use crate::gfx::{FontId, Fx, Gfx, Icon};
use crate::svg::Svg;
use retrolaunch_core::nav::{ChoiceKind, FeatureTarget, Hit, MenuAction, MenuEnv, MenuKind, Model};
use retrolaunch_core::settings::Page;
use retrolaunch_core::PowerAction;
use retrolaunch_theme::Color;

/// The icon of a menu row, by what it does.
fn icon_of(action: &MenuAction) -> Option<Svg> {
    let choice = |kind: &ChoiceKind| match kind {
        ChoiceKind::Sort => Svg::ArrowUp,
        ChoiceKind::ViewStyle => Svg::List,
        ChoiceKind::Genre => Svg::Filter,
        ChoiceKind::Players => Svg::Gamepad,
        ChoiceKind::Theme => Svg::Palette,
        ChoiceKind::KeyboardLayout | ChoiceKind::KeyboardVariant => Svg::Keyboard,
    };
    let power = |a: &PowerAction| match a {
        PowerAction::Shutdown => Svg::Power,
        PowerAction::Reboot => Svg::Restart,
        PowerAction::Suspend => Svg::Moon,
    };
    Some(match action {
        MenuAction::Open(kind) => match kind {
            MenuKind::Main => Svg::List,
            MenuKind::GameOptions => Svg::List,
            MenuKind::Settings => Svg::Settings,
            MenuKind::SystemSort => Svg::ArrowUp,
            MenuKind::Power => Svg::Power,
            MenuKind::ConfirmPower(a) => power(a),
            MenuKind::AddToList => Svg::Save,
            MenuKind::Collections | MenuKind::AutoCollections => Svg::BookOpen,
            MenuKind::CustomCollections => Svg::Edit,
            MenuKind::SystemsDisplayed => Svg::Monitor,
            MenuKind::GroupedSystems => Svg::List,
            MenuKind::StartSystem => Svg::Play,
            MenuKind::Letters => Svg::Skip,
            MenuKind::FilterOther => Svg::Filter,
            MenuKind::Choice(k) => choice(k),
        },
        MenuAction::OpenSettings(page) => match page {
            Page::Network | Page::WifiList => Svg::Wifi,
            Page::Bluetooth | Page::BluetoothList => Svg::Bluetooth,
            Page::Audio => Svg::Volume,
            Page::Display => Svg::Monitor,
        },
        MenuAction::OpenScraper => Svg::Image,
        MenuAction::OpenPlayers => Svg::Gamepad,
        MenuAction::OpenFeatures(FeatureTarget::Global) => Svg::Gamepad,
        MenuAction::OpenFeatures(_) => Svg::Settings,
        MenuAction::Rescan => Svg::Refresh,
        MenuAction::Close => Svg::Close,
        MenuAction::CycleTheme => Svg::Palette,
        MenuAction::Power(a) => power(a),
        MenuAction::NewCollection => Svg::Keyboard,
        MenuAction::TypeFilter => Svg::Search,
        MenuAction::RandomGame => Svg::Shuffle,
        MenuAction::NextLetter => Svg::Skip,
        MenuAction::CycleGameSort => Svg::ArrowUp,
        MenuAction::OpenChoice(k) => choice(k),
        MenuAction::CycleViewStyle => Svg::List,
        MenuAction::CycleFilterGenre => Svg::Filter,
        MenuAction::CycleFilterPlayers => Svg::Gamepad,
        MenuAction::ToggleFilterFavorites | MenuAction::ToggleFavoritesFirst => Svg::Star,
        MenuAction::DeleteCollection | MenuAction::RemoveFromList => Svg::Delete,
        MenuAction::ResetFilters => Svg::History,
        MenuAction::ToggleInList(_)
        | MenuAction::ToggleCollection(_)
        | MenuAction::ToggleSystem(_)
        | MenuAction::ToggleGrouped(_)
        | MenuAction::SetStartSystem(_)
        | MenuAction::ToggleFlag(_)
        | MenuAction::SetSystemSort(_)
        | MenuAction::JumpTo(_)
        | MenuAction::Pick(..)
        | MenuAction::Back
        | MenuAction::Nothing => return None,
    })
}

impl Ui {
    /// A pill switch: the knob sits on the right when on.
    pub(super) fn switch(&self, g: &mut Gfx, r: Rect, on: bool, selected: bool) {
        let c = &self.theme.colors;
        // On the accent bar of the selection an off switch must still read as off: a dark, outlined
        // track with a dim knob on the left, never the bar's own colour.
        let track = match (on, selected) {
            (true, true) => c.accent_text.with_alpha_mul(0.45),
            (true, false) => c.accent,
            (false, true) => Color::rgba(0, 0, 0, 90),
            (false, false) => c.text_dim.with_alpha_mul(0.35),
        };
        g.fill_rrect(r, r.h / 2.0, track);
        if selected && !on {
            g.stroke_rrect(r, r.h / 2.0, 2.0 * self.k, c.accent_text.with_alpha_mul(0.8));
        }
        let d = r.h - 6.0 * self.k;
        let x = if on { r.right() - 3.0 * self.k - d / 2.0 } else { r.x + 3.0 * self.k + d / 2.0 };
        let knob = match (selected, on) {
            (true, true) => c.accent_text,
            (true, false) => c.accent_text.with_alpha_mul(0.6),
            _ => Color::rgb(255, 255, 255),
        };
        g.fill_rrect(Rect::from_center(pt(x, r.center().y), d, d), d / 2.0, knob);
    }

    pub(super) fn menu(&mut self, g: &mut Gfx, screen: Rect, model: &Model, v: &View) {
        let c = self.theme.colors.clone();
        // First opening: the panel grows from its centre while fading in, as in EmulationStation.
        let e = 1.0 - (1.0 - self.menu_t).powi(3);
        g.fx = Fx { alpha: e, ..Fx::NONE };
        g.fill_rrect(screen, 0.0, c.overlay);
        g.fx = Fx { alpha: e, scale: 0.7 + 0.3 * e, pivot: screen.center(), ..Fx::NONE };
        self.menu_body(g, screen, model, v);
        g.fx = Fx::NONE;
    }

    fn menu_body(&mut self, g: &mut Gfx, screen: Rect, model: &Model, v: &View) {
        let (k, c) = (self.k, self.theme.colors.clone());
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
        let avail = (screen.h - 40.0 * k - if model.menus.len() == 1 && top.kind == MenuKind::Main { 0.0 } else { super::card::FOOTER_H * k } - head - foot).max(row_h);
        let h = head + total.min(avail) + foot;
        let before: f32 = heights.iter().take(top.cursor).sum();
        let cur_h = heights.get(top.cursor).copied().unwrap_or(row_h);
        let scroll = (before + cur_h - avail).max(0.0).min((total - avail).max(0.0));
        // Centred on the screen; with a button row under it, the pair is centred.
        let first_level = model.menus.len() == 1 && top.kind == MenuKind::Main;
        let room = if first_level { 0.0 } else { super::card::FOOTER_H * k };
        let panel = Rect::from_center(Rect::new(screen.x, screen.y, screen.w, screen.h - room).center(), w, h);
        self.panel(g, panel, self.theme.metrics.radius_card * k, Color { a: 255, ..c.surface });
        let back = if matches!(top.kind, MenuKind::Choice(_)) { "Cancel" } else { "Back" };
        // The Start menu itself has no Back button: Start, B or a click outside close it.
        if !first_level {
            self.footer(g, panel, &[(back, super::Footer::Back)]);
        }
        g.text_anchored(&Model::menu_title(top.kind), FontId::Bold, 19.0 * k, c.text_dim, pt(panel.center().x, panel.y + 36.0 * k), 0.5, 0.5);
        let clip = Rect::new(panel.x, panel.y + head, panel.w, h - head - foot);
        self.inset(g, Rect::new(panel.x + 8.0 * k, clip.y - 4.0 * k, panel.w - 16.0 * k, clip.h + 8.0 * k));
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
            let sel = i == top.cursor && self.footer_focus.is_none();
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
            if let Some(on) = it.toggle {
                self.switch(g, Rect::from_center(pt(cx - 22.0 * k, rect.center().y), 46.0 * k, 24.0 * k), on, sel);
                self.hits.push((rect, Hit::MenuItem(i)));
                continue;
            }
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
        self.scrollbar(g, Rect::new(panel.right() - 11.0 * k, clip.y + 2.0 * k, 4.0 * k, clip.h - 4.0 * k), total, avail, scroll, c.text_dim);
    }
}
