//! Modal menus: centered card with rounded rows and ←/→ values.

use super::frame::GroupSpec;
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
            MenuKind::Keyboard => Svg::Keyboard,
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
        MenuAction::ToggleHelp => Svg::Info,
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
        // First opening: the panel grows from its centre while fading in, as in EmulationStation.
        let e = 1.0 - (1.0 - self.menu_t).powi(3);
        g.fx = Fx { alpha: e, ..Fx::NONE };
        self.dim(g, screen);
        g.fx = Fx { alpha: e, scale: 0.7 + 0.3 * e, pivot: screen.center(), ..Fx::NONE };
        self.menu_body(g, screen, model, v);
        g.fx = Fx::NONE;
    }

    /// One row of a menu: icon, label, and a value, switch or chevron at the right.
    pub(super) fn menu_row(&self, g: &mut Gfx, rect: Rect, row: &MenuRow) {
        let (k, c) = (self.k, &self.theme.colors);
        if row.selected {
            g.fill_rrect(rect, self.theme.metrics.radius_row * k, c.accent);
        }
        let (fg, dim): (Color, Color) = if row.selected { (c.accent_text, c.accent_text.with_alpha_mul(0.85)) } else { (c.text, c.text_dim) };
        let mut label_x = rect.x + 18.0 * k;
        if let Some(icon) = row.icon {
            g.svg(icon, Rect::from_center(pt(label_x + 12.0 * k, rect.center().y), 24.0 * k, 24.0 * k), fg);
            label_x += 40.0 * k;
        }
        let label_w = if row.value.is_some() { rect.w * 0.55 } else { rect.w - 36.0 * k } - (label_x - rect.x - 18.0 * k);
        g.text_fit(row.label, FontId::Regular, 19.0 * k, fg, Rect::new(label_x, rect.y, label_w, rect.h), 0.0);
        let cx = rect.right() - 18.0 * k;
        if let Some(on) = row.toggle {
            self.switch(g, Rect::from_center(pt(cx - 22.0 * k, rect.center().y), 46.0 * k, 24.0 * k), on, row.selected);
        } else if row.submenu && row.value.is_none() {
            g.icon(Icon::ChevronRight, Rect::from_center(pt(cx - 7.0 * k, rect.center().y), 16.0 * k, 16.0 * k), dim);
        } else if let Some(val) = row.value {
            let vw = g.text_width(val, FontId::Bold, 17.0 * k);
            g.icon(Icon::ChevronRight, Rect::from_center(pt(cx - 7.0 * k, rect.center().y), 16.0 * k, 16.0 * k), dim);
            g.text_anchored(val, FontId::Bold, 17.0 * k, fg, pt(cx - 20.0 * k, rect.center().y), 1.0, 0.5);
            g.icon(Icon::ChevronLeft, Rect::from_center(pt(cx - 20.0 * k - vw - 12.0 * k, rect.center().y), 16.0 * k, 16.0 * k), dim);
        }
    }

    fn menu_body(&mut self, g: &mut Gfx, screen: Rect, model: &Model, v: &View) {
        let Some(top) = model.menus.last() else { return };
        let env = MenuEnv { config: v.config, power: v.power, retrobox: v.retrobox, themes: v.themes, systems: v.systems, pads: v.pads, caps: v.caps };
        let items = model.menu_items(top.kind, &env);
        // Sections are groups: each heading starts a new well.
        let mut groups: Vec<MenuGroup> = Vec::new();
        for (i, it) in items.iter().enumerate() {
            if it.section.is_some() || groups.is_empty() {
                groups.push(MenuGroup { heading: it.section, rows: Vec::new() });
            }
            let row = MenuRow { icon: icon_of(&it.action), label: &it.label, value: it.value.as_deref(), toggle: it.toggle, submenu: it.submenu, selected: i == top.cursor, hit: Hit::MenuItem(i) };
            if let Some(group) = groups.last_mut() {
                group.rows.push(row);
            }
        }
        // The Start menu itself has no Back button: Start, B or a click outside close it.
        let first_level = model.menus.len() == 1 && top.kind == MenuKind::Main;
        let back = if matches!(top.kind, MenuKind::Choice(_)) { "Cancel" } else { "Back" };
        self.footer_labels = if first_level { vec![] } else { vec![(back, super::Footer::Back)] };
        self.menu_card(g, screen, &Model::menu_title(top.kind), &groups);
    }

    /// A menu: the shared card with its groups of rows. Used by the Start menu and its submenus and by
    /// the game menu alike. Set `footer_labels` first.
    pub(super) fn menu_card(&mut self, g: &mut Gfx, screen: Rect, title: &str, groups: &[MenuGroup]) {
        let k = self.k;
        let row_h = 50.0 * k;
        let specs: Vec<GroupSpec> = groups.iter().map(|gr| GroupSpec { heading: gr.heading.is_some(), body: gr.rows.len() as f32 * row_h }).collect();
        let total = self.stack_height(&specs);
        let room = if self.footer_labels.is_empty() { 0.0 } else { super::card::FOOTER_H * k };
        let avail = (screen.h * super::frame::MAX_SCREEN_FRACTION - room - self.frame_h(0.0)).max(row_h);
        let w = (640.0 * k).min(screen.w - 40.0 * k);
        let panel = self.modal_panel(g, screen, w, self.frame_h(total.min(avail)), title, "");
        let viewport = self.viewport(panel);
        // Scroll so the highlighted row (and its heading, when it is the first) stays in view.
        let mut scroll = 0.0;
        for (gi, gr) in groups.iter().enumerate() {
            if let Some(j) = gr.rows.iter().position(|r| r.selected) {
                let bottom = self.group_content_top(&specs, gi) + (j + 1) as f32 * row_h + 4.0 * k;
                scroll = (bottom - viewport.h).max(0.0).min((total - viewport.h).max(0.0));
            }
        }
        let placed = self.stack_place(viewport, &specs, scroll);
        g.clip(Some(viewport));
        for (gr, p) in groups.iter().zip(&placed) {
            if p.well.bottom() < viewport.y || p.well.y > viewport.bottom() {
                continue;
            }
            self.group_frame(g, p, gr.heading);
            for (j, row) in gr.rows.iter().enumerate() {
                let rect = Rect::new(p.well.x + 6.0 * k, p.well.y + 4.0 * k + j as f32 * row_h, p.well.w - 12.0 * k, row_h - 4.0 * k);
                if rect.bottom() < viewport.y || rect.y > viewport.bottom() {
                    continue;
                }
                let drawn = MenuRow { selected: row.selected && self.footer_focus.is_none(), ..*row };
                self.menu_row(g, rect, &drawn);
                self.hits.push((rect.intersect(&viewport), row.hit));
            }
        }
        g.clip(None);
        self.viewport_bar(g, viewport, total, scroll);
    }
}

/// A section of a menu: its heading and rows.
pub(super) struct MenuGroup<'a> {
    pub heading: Option<&'a str>,
    pub rows: Vec<MenuRow<'a>>,
}

/// What one menu row shows.
#[derive(Clone, Copy)]
pub(super) struct MenuRow<'a> {
    pub icon: Option<Svg>,
    pub label: &'a str,
    pub value: Option<&'a str>,
    pub toggle: Option<bool>,
    pub submenu: bool,
    pub selected: bool,
    pub hit: Hit,
}
