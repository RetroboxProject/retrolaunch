//! Launcher views, parameterized by the theme. They draw the state of
//! `core::nav::Model` and register click areas; they do not decide navigation.

mod apps;
mod calendar;
mod card;
mod chrome;
mod features;
mod frame;
mod gamemenu;
mod games;
mod dialog;
mod menu;
mod notices;
pub mod overlay;
pub mod players;
mod settings;
mod systems;
mod widgets;

use crate::geom::{pt, Rect};
use crate::gfx::{FontId, Fx, Gfx};
use retrolaunch_core::dashboard::{self, TileKind};
use retrolaunch_core::nav::{Focus, Footer, Hit, Model, Tab, ThemeEntry};
use retrolaunch_core::{Config, PowerAction, System};
use retrolaunch_theme::{Color, Theme};

/// Read-only data needed for drawing.
pub struct View<'a> {
    pub systems: &'a [System],
    pub config: &'a Config,
    pub power: &'a [PowerAction],
    pub retrobox: bool,
    pub caps: retrolaunch_core::services::Capabilities,
    pub apps: &'a [retrolaunch_core::apps::AppEntry],
    pub themes: &'a [ThemeEntry],
    pub pads: &'a [retrolaunch_core::nav::PadEntry],
    pub overlay: Option<&'a overlay::Overlay>,
    /// Instance id of the pad whose HOTKEY was just pressed.
    pub identify: Option<u32>,
    pub loading: bool,
    /// Game being started: a popup shows until the window loses focus.
    pub launching: Option<&'a str>,
    pub error: Option<&'a str>,
    pub notices: &'a [retrolaunch_core::notify::Notice],
    /// Per pad in player order: `(anything held, HOTKEY held)`.
    pub pad_activity: &'a [(bool, bool)],
    /// Per pad in player order: battery level.
    pub pad_charge: &'a [retrolaunch_core::status::ChargeLevel],
    /// Connectivity, once the network service has answered (`None` without one).
    pub link: Option<retrolaunch_core::status::Link>,
    /// The machine's battery, when it has one.
    pub battery: Option<retrolaunch_core::status::Battery>,
    /// Players card being dragged: `(index, pointer position in pixels)`.
    pub drag: Option<(usize, crate::geom::Pt)>,
    /// Mouse position and whether its button is down.
    pub hover: Option<(crate::geom::Pt, bool)>,
}

pub struct Ui {
    pub theme: Theme,
    pub hits: Vec<(Rect, Hit)>,
    /// Index in `hits` where the open modal's own targets start: what lies under a modal can't be hit.
    modal_from: Option<usize>,
    /// The modal button the pad/keyboard focus is on (copied from the model each frame).
    footer_focus: Option<usize>,
    /// Help lines under the menus are on (copied from the config each frame).
    help_on: bool,
    /// Height kept under the groups for a help line on the page being drawn (0: none).
    help_space: f32,
    /// Whether a click outside the open modal closes it (menus, game menu, features, applications, players).
    backdrop_closes: bool,
    /// Design scale: window height / 720.
    pub k: f32,
    carousel: f32,
    list_scroll: f32,
    grid_scroll: f32,
    tile_scroll: f32,
    sys_page: f32,
    last_games_system: Option<usize>,
    /// Seconds since start, for animations.
    pub(crate) time: f32,
    /// Smoothed activity glow per pad: `(held, hotkey)` in 0..1.
    pad_glow: Vec<(f32, f32)>,
    /// Smoothed first row of the Applications card (list and grid).
    apps_list_scroll: f32,
    apps_grid_scroll: f32,
    features_scroll: f32,
    /// 0..=1 progress of the menus' pop-in, restarted whenever the first menu opens.
    menu_t: f32,
    /// Tab on screen, the one slid away from during a tab change and that change's progress.
    shown_tab: Tab,
    tab_from: Option<Tab>,
    tab_t: f32,
    /// Whether a gamelist was showing, and the fade-in progress after it changed.
    shown_games: bool,
    fade_t: f32,
    /// The gamelist seen last frame, kept to animate it away when it closes.
    last_games: Option<retrolaunch_core::nav::GamesView>,
    leaving: Option<retrolaunch_core::nav::GamesView>,
    /// Buttons the next modal panel draws under itself (default: Back).
    footer_labels: Vec<(&'static str, Footer)>,
}

pub(crate) fn lerp_to(cur: &mut f32, target: f32, dt: f32) {
    let k = 1.0 - (-dt * 14.0).exp();
    *cur += (target - *cur) * k;
    if (*cur - target).abs() < 0.002 {
        *cur = target;
    }
}

/// What is on top of the page: only this one is drawn and takes clicks.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Layer {
    None,
    Menu,
    Players,
    Features,
    Apps,
    GameMenu,
    Settings,
    Prompt,
    GameAsk,
    MsgBox,
    Launch,
    Overlay,
}

impl Ui {
    pub fn new(theme: Theme) -> Self {
        Self { theme, hits: vec![], modal_from: None, footer_focus: None, help_on: true, help_space: 0.0, backdrop_closes: false, k: 1.0, carousel: 0.0, list_scroll: 0.0, grid_scroll: 0.0, tile_scroll: 0.0, sys_page: 0.0, last_games_system: None, time: 0.0, pad_glow: Vec::new(), apps_list_scroll: 0.0, apps_grid_scroll: 0.0, features_scroll: 0.0, menu_t: 0.0, shown_tab: Tab::Dashboard, tab_from: None, tab_t: 1.0, shown_games: false, fade_t: 1.0, last_games: None, leaving: None, footer_labels: vec![("Back", Footer::Back)] }
    }

    pub(crate) fn card(&self, g: &mut Gfx, r: Rect, radius: f32, color: Color) {
        let m = &self.theme.metrics;
        g.shadow(r, radius, m.shadow_blur * self.k, m.shadow_offset_y * self.k, self.theme.colors.shadow);
        g.fill_rrect(r, radius, color);
    }

    /// A modal's main card: it also takes the clicks that land on it, so only clicks outside dismiss.
    pub(crate) fn panel(&mut self, g: &mut Gfx, r: Rect, radius: f32, color: Color) {
        self.card(g, r, radius, color);
        self.hits.push((r, Hit::Panel));
    }

    pub fn draw(&mut self, g: &mut Gfx, model: &mut Model, v: &View, dt: f32) {
        let (w, h) = g.size();
        self.k = (h as f32 / 720.0).clamp(0.6, 3.0);
        let k = self.k;
        self.hits.clear();
        self.footer_focus = model.footer_focus;
        self.help_on = v.config.menu_help;
        self.help_space = 0.0;
        self.time += dt;
        g.draw_background();

        let screen = Rect::new(0.0, 0.0, w as f32, h as f32);
        let m = self.theme.metrics.margin * k;
        let bar_h = 46.0 * k;
        let top = Rect::new(m, m * 0.7, screen.w - 2.0 * m, bar_h);
        let help_bar = Rect::new(m, screen.h - m * 0.5 - 24.0 * k, screen.w - 2.0 * m, 24.0 * k);
        // The dock sits low on the dashboard, just above the help strip (the focused item's name appears above it).
        let avail_top = top.bottom() + 14.0 * k;
        let dock_center = pt(screen.center().x, help_bar.y - 4.0 * k - 28.0 * k);
        let dock_area = Rect::from_center(dock_center, 10.0, 10.0);
        // The dashboard keeps room for the dock; Gaming uses the whole height.
        let content_bottom = if model.tab == Tab::Dashboard { dock_center.y - 28.0 * k - 30.0 * k } else { help_bar.y - 10.0 * k };
        let content = Rect::new(m, avail_top, screen.w - 2.0 * m, content_bottom - avail_top);

        // Animation clocks.
        if model.tab != self.shown_tab {
            self.tab_from = Some(self.shown_tab);
            self.tab_t = 0.0;
            self.shown_tab = model.tab;
        }
        if self.tab_from.is_some() {
            self.tab_t += dt / 0.28;
            if self.tab_t >= 1.0 {
                self.tab_from = None;
            }
        }
        if model.games.is_some() != self.shown_games {
            self.shown_games = model.games.is_some();
            self.fade_t = if self.tab_from.is_some() { 1.0 } else { 0.0 };
            self.leaving = if model.games.is_none() { self.last_games.take() } else { None };
        }
        self.fade_t = (self.fade_t + dt / 0.3).min(1.0);
        if self.fade_t >= 1.0 {
            self.leaving = None;
        }
        // The list view is copied only when it changed (the copy holds every game of the list).
        let changed = match (&model.games, &self.last_games) {
            (Some(a), Some(b)) => (a.system, a.cursor, a.order.len(), a.descending, a.favorites_first) != (b.system, b.cursor, b.order.len(), b.descending, b.favorites_first),
            (None, None) => false,
            _ => true,
        };
        if changed {
            self.last_games = model.games.clone();
        }
        // The opening animation runs once per menu session, not again when a page opened from it closes.
        let menu_open = !model.menus.is_empty();
        self.menu_t = if menu_open { (self.menu_t + dt / 0.18).min(1.0) } else { 0.0 };

        if v.loading {
            g.text_anchored("Scanning ROMs…", FontId::Bold, 28.0 * k, self.theme.colors.on_bg, content.center(), 0.5, 0.5);
        } else if let Some(e) = v.error {
            g.text_anchored("Could not read the ROMs directory", FontId::Bold, 24.0 * k, self.theme.colors.on_bg, pt(content.center().x, content.center().y - 20.0 * k), 0.5, 0.5);
            g.text_anchored(e, FontId::Regular, 16.0 * k, self.theme.colors.on_bg_dim, pt(content.center().x, content.center().y + 16.0 * k), 0.5, 0.5);
        } else {
            g.clip(Some(content.expand(8.0 * k)));
            if let Some(from) = self.tab_from {
                // Dashboard ↔ systems: the old page slides out as the new one slides in.
                let e = ease_out(self.tab_t);
                let (dir, dist) = (if model.tab == Tab::Gaming { 1.0 } else { -1.0 }, content.w * 0.5);
                let seen = self.hits.len();
                g.fx = Fx { dx: -dir * e * dist, alpha: 1.0 - e, ..Fx::NONE };
                self.tab_content(g, from, content, model, v, dt);
                self.hits.truncate(seen);
                g.fx = Fx { dx: dir * (1.0 - e) * dist, alpha: e, ..Fx::NONE };
                self.tab_content(g, model.tab, content, model, v, dt);
            } else {
                // Systems ↔ gamelist: everything slides down when a list opens and up when it closes.
                if model.tab == Tab::Gaming && self.fade_t < 1.0 {
                    let e = ease_out(self.fade_t);
                    let entering = model.games.is_some();
                    let (dir, dist) = (if entering { -1.0 } else { 1.0 }, content.h * 0.6);
                    let seen = self.hits.len();
                    g.fx = Fx { dy: dir * e * dist, alpha: 1.0 - e, ..Fx::NONE };
                    if entering {
                        self.systems_view(g, content, model, v, dt);
                    } else if let Some(old) = self.leaving.take() {
                        let saved = model.games.replace(old);
                        self.games_view(g, content, model, v, dt);
                        self.leaving = std::mem::replace(&mut model.games, saved);
                    }
                    self.hits.truncate(seen);
                    g.fx = Fx { dy: -dir * (1.0 - e) * dist, alpha: e, ..Fx::NONE };
                } else {
                    g.fx = Fx::NONE;
                }
                self.tab_content(g, model.tab, content, model, v, dt);
            }
            g.fx = Fx::NONE;
            g.clip(None);
        }
        self.top_bar(g, top, model, v, dt);
        // With the Start menu open the dock is drawn above its dimming, on any tab, so it can be focused.
        // The dock only exists on the dashboard.
        if model.tab == Tab::Dashboard {
            self.dock(g, dock_area, model);
        }
        let modal = !model.menus.is_empty()
            || model.players.is_some()
            || model.features.is_some()
            || model.apps.is_some()
            || model.game_menu.is_some()
            || model.prompt.is_some()
            || model.msgbox.is_some()
            || model.settings.is_some()
            || model.game_ask.is_some();
        self.modal_from = modal.then_some(self.hits.len());
        self.backdrop_closes = modal
            && v.overlay.is_none()
            && v.launching.is_none()
            && model.prompt.is_none()
            && model.features.as_ref().is_none_or(|f| f.edit.is_none());
        // One layer at a time: a submenu or sub-screen hides whatever opened it and only the topmost is
        // drawn (and hit-tested); the one below comes back when it closes.
        let top = if v.overlay.is_some() {
            Layer::Overlay
        } else if v.launching.is_some() {
            Layer::Launch
        } else if model.msgbox.is_some() {
            Layer::MsgBox
        } else if model.game_ask.is_some() {
            Layer::GameAsk
        } else if model.prompt.is_some() {
            Layer::Prompt
        } else if model.settings.is_some() {
            Layer::Settings
        } else if model.game_menu.is_some() {
            Layer::GameMenu
        } else if model.apps.is_some() {
            Layer::Apps
        } else if model.features.is_some() {
            Layer::Features
        } else if model.players.is_some() {
            Layer::Players
        } else if !model.menus.is_empty() {
            Layer::Menu
        } else {
            Layer::None
        };
        match top {
            Layer::Menu => self.menu(g, screen, model, v),
            Layer::Players => self.players(g, screen, model, v),
            Layer::Features => self.features_page(g, screen, model, v, dt),
            Layer::Apps => self.apps_card(g, screen, model, v, dt),
            Layer::GameMenu => self.game_menu(g, screen, model),
            Layer::Prompt => {
                if let Some(p) = &model.prompt {
                    self.keyboard_dialog(g, screen, p.title(), &p.keyboard);
                }
            }
            Layer::Launch => {
                if let Some(name) = v.launching {
                    self.launch_dialog(g, screen, name);
                }
            }
            Layer::MsgBox => {
                if let Some(b) = &model.msgbox {
                    self.msgbox(g, screen, b);
                }
            }
            Layer::GameAsk => {
                if let Some(a) = &model.game_ask {
                    self.replace_dialog(g, screen, &a.running, &a.game);
                }
            }
            Layer::Settings => {
                if let Some(s) = &model.settings {
                    self.settings_screen(g, screen, s);
                }
            }
            Layer::Overlay | Layer::None => {}
        }
        // The button hints along the bottom edge are the help the "Help texts" setting switches.
        if self.help_on {
            self.help_bar(g, help_bar, model, v);
        }
        if let Some(o) = v.overlay {
            self.overlay(g, screen, o);
        }
        self.pointer_feedback(g, v.hover);
        self.notices(g, screen, help_bar, v.notices);
    }

    /// The target under `p` (the open modal's, when there is one).
    pub fn hit_at(&self, p: crate::geom::Pt) -> Option<Hit> {
        match self.hit_rect_at(p) {
            Some((_, h)) => Some(h),
            None => self.backdrop_closes.then_some(Hit::Dismiss),
        }
    }

    fn hit_rect_at(&self, p: crate::geom::Pt) -> Option<(Rect, Hit)> {
        let from = self.modal_from.unwrap_or(0).min(self.hits.len());
        self.hits[from..].iter().rev().find(|(r, _)| r.contains(p)).copied()
    }

    /// A soft highlight over whatever the mouse is on, stronger while the button is down.
    fn pointer_feedback(&mut self, g: &mut Gfx, hover: Option<(crate::geom::Pt, bool)>) {
        let Some((p, down)) = hover else { return };
        let Some((r, hit)) = self.hit_rect_at(p) else { return };
        // The body of a menu or dialog is not a target.
        if hit == Hit::Panel {
            return;
        }
        // Single keys of the on-screen keyboard and the like are small; huge areas are not targets worth lighting.
        let (w, h) = g.size();
        if r.w * r.h > 0.35 * (w * h) as f32 {
            return;
        }
        // The highlight follows the shape of what it covers.
        let (m, k) = (&self.theme.metrics, self.k);
        let radius = match hit {
            Hit::Card(_) | Hit::Player(_) | Hit::Tile(_) | Hit::System(_) => m.radius_tile * k,
            Hit::Game(_) | Hit::App(_) if r.h > 100.0 * k => m.radius_card * 0.8 * k,
            Hit::Footer(_) | Hit::Tab(_) | Hit::ScraperTab(_) | Hit::Dock(_) | Hit::KeyboardConfig | Hit::Answer(_) | Hit::MsgButton(_) => r.h / 2.0,
            _ => m.radius_row * k,
        };
        let accent = self.theme.colors.accent;
        g.fill_rrect(r, radius, accent.with_alpha_mul(if down { 0.45 } else { 0.22 }));
    }

    /// The page of `tab` in the content area.
    fn tab_content(&mut self, g: &mut Gfx, tab: Tab, content: Rect, model: &mut Model, v: &View, dt: f32) {
        match (tab, model.games.is_some()) {
            (Tab::Dashboard, _) => self.dashboard(g, content, model, dt),
            (Tab::Gaming, false) => self.systems_view(g, content, model, v, dt),
            (Tab::Gaming, true) => self.games_view(g, content, model, v, dt),
        }
    }

    // ------------------------------------------------------------ dashboard

    fn dashboard(&mut self, g: &mut Gfx, r: Rect, model: &Model, dt: f32) {
        use dashboard::TileSize;
        let k = self.k;
        let sizes: Vec<TileSize> = model.tiles.iter().map(|t| t.size()).collect();
        let cells = dashboard::layout(&sizes);
        let gap = self.theme.metrics.gap * k;
        let cell = ((r.h - gap * (dashboard::ROWS as f32 - 1.0)) / dashboard::ROWS as f32).max(60.0);
        let pos = |c: &dashboard::Cell| {
            Rect::new(r.x + c.col as f32 * (cell + gap), r.y + c.row as f32 * (cell + gap), c.w as f32 * cell + (c.w as f32 - 1.0) * gap, c.h as f32 * cell + (c.h as f32 - 1.0) * gap)
        };
        if let Some(c) = cells.get(model.tile_cursor) {
            let rect = pos(c).translate(self.tile_scroll, 0.0);
            let mut target = self.tile_scroll;
            if rect.right() > r.right() {
                target -= rect.right() - r.right();
            }
            if rect.x < r.x {
                target += r.x - rect.x;
            }
            lerp_to(&mut self.tile_scroll, target.min(0.0), dt);
        }
        let pal = self.theme.colors.tile_palette.clone();
        for (i, (kind, c)) in model.tiles.iter().zip(&cells).enumerate() {
            let rect = pos(c).translate(self.tile_scroll, 0.0);
            if !rect.intersects(&r.expand(20.0 * k)) {
                continue;
            }
            let focused = model.focus == Focus::Content && model.tile_cursor == i;
            let (color, title) = match kind {
                TileKind::DigitalClock => (pal[4 % pal.len()], "Clock"),
                TileKind::AnalogClock => (pal[5 % pal.len()], "Analog clock"),
            };
            let rect = if focused { rect.scale_about_center(1.03) } else { rect };
            let radius = self.theme.metrics.radius_tile * k;
            self.card(g, rect, radius, color);
            let tc = self.theme.colors.tile_text;
            let inner = rect.shrink(16.0 * k);
            g.text(title, FontId::Regular, 14.0 * k, tc.with_alpha_mul(0.85), inner.x, inner.y);
            let now = chrono::Local::now();
            match kind {
                TileKind::DigitalClock => {
                    g.text_anchored(&now.format("%H:%M:%S").to_string(), FontId::Bold, 44.0 * k, tc, pt(inner.x, inner.center().y), 0.0, 0.5);
                    g.text_anchored(&english_date(&now), FontId::Regular, 15.0 * k, tc, pt(inner.x, inner.bottom()), 0.0, 1.0);
                }
                TileKind::AnalogClock => self.analog_clock(g, Rect::new(inner.x, inner.y + 20.0 * k, inner.w, inner.h - 20.0 * k), now, tc),
            }
            if focused {
                g.stroke_rrect(rect.expand(3.0 * k), radius + 3.0 * k, 4.0 * k, self.theme.colors.accent);
            }
            self.hits.push((rect.intersect(&r), Hit::Tile(i)));
        }
        let total = cells.iter().map(|c| pos(c).right() - r.x).fold(0.0, f32::max);
        let on_bg = self.theme.colors.on_bg_dim;
        self.scrollbar(g, Rect::new(r.x, r.bottom() + 6.0 * k, r.w, 4.0 * k), total, r.w, -self.tile_scroll, on_bg);
    }

    fn analog_clock(&self, g: &mut Gfx, rect: Rect, now: chrono::DateTime<chrono::Local>, col: Color) {
        use chrono::Timelike;
        let c = rect.center();
        let r = rect.w.min(rect.h) / 2.0 - 6.0 * self.k;
        for i in 0..12 {
            let a = i as f32 / 12.0 * std::f32::consts::TAU;
            let d = pt(a.sin(), -a.cos());
            let len = if i % 3 == 0 { 0.82 } else { 0.9 };
            g.line(pt(c.x + d.x * r * len, c.y + d.y * r * len), pt(c.x + d.x * r, c.y + d.y * r), 2.5 * self.k, col.with_alpha_mul(0.9));
        }
        let s = now.second() as f32 + now.nanosecond() as f32 / 1e9;
        let m = now.minute() as f32 + s / 60.0;
        let h = (now.hour() % 12) as f32 + m / 60.0;
        for (frac, len, w) in [(h / 12.0, 0.5, 5.0), (m / 60.0, 0.75, 4.0), (s / 60.0, 0.85, 1.6)] {
            let a = frac * std::f32::consts::TAU;
            g.line(c, pt(c.x + a.sin() * r * len, c.y - a.cos() * r * len), w * self.k, col);
        }
        g.circle(c, 4.5 * self.k, col);
    }
}

fn english_date(now: &chrono::DateTime<chrono::Local>) -> String {
    now.format("%A, %B %-d").to_string()
}


/// Decelerating curve for the transitions.
fn ease_out(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}
