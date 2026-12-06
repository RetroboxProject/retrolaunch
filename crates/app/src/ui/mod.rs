//! Launcher views, parameterized by the theme. They draw the state of
//! `core::nav::Model` and register click areas; they do not decide navigation.

mod apps;
mod card;
mod chrome;
mod features;
mod gamemenu;
mod games;
mod dialog;
mod menu;
pub mod overlay;
pub mod players;
mod settings;
mod systems;
mod widgets;

use crate::geom::{pt, Rect};
use crate::gfx::{FontId, Gfx};
use retrolaunch_core::dashboard::{self, TileKind};
use retrolaunch_core::nav::{Focus, Hit, Model, Tab, ThemeEntry};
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
    pub toast: Option<&'a str>,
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
}

pub struct Ui {
    pub theme: Theme,
    pub hits: Vec<(Rect, Hit)>,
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
}

pub(crate) fn lerp_to(cur: &mut f32, target: f32, dt: f32) {
    let k = 1.0 - (-dt * 14.0).exp();
    *cur += (target - *cur) * k;
    if (*cur - target).abs() < 0.002 {
        *cur = target;
    }
}

impl Ui {
    pub fn new(theme: Theme) -> Self {
        Self { theme, hits: vec![], k: 1.0, carousel: 0.0, list_scroll: 0.0, grid_scroll: 0.0, tile_scroll: 0.0, sys_page: 0.0, last_games_system: None, time: 0.0, pad_glow: Vec::new(), apps_list_scroll: 0.0, apps_grid_scroll: 0.0, features_scroll: 0.0 }
    }

    pub(crate) fn card(&self, g: &mut Gfx, r: Rect, radius: f32, color: Color) {
        let m = &self.theme.metrics;
        g.shadow(r, radius, m.shadow_blur * self.k, m.shadow_offset_y * self.k, self.theme.colors.shadow);
        g.fill_rrect(r, radius, color);
    }

    pub fn draw(&mut self, g: &mut Gfx, model: &mut Model, v: &View, dt: f32) {
        let (w, h) = g.size();
        self.k = (h as f32 / 720.0).clamp(0.6, 3.0);
        let k = self.k;
        self.hits.clear();
        self.time += dt;
        g.draw_background();

        let screen = Rect::new(0.0, 0.0, w as f32, h as f32);
        let m = self.theme.metrics.margin * k;
        let bar_h = 46.0 * k;
        let top = Rect::new(m, m * 0.7, screen.w - 2.0 * m, bar_h);
        let help_bar = Rect::new(m, screen.h - m * 0.5 - 24.0 * k, screen.w - 2.0 * m, 24.0 * k);
        // The same large dock sits low on every screen, just above the help
        // strip (the focused item's name appears above it).
        let avail_top = top.bottom() + 14.0 * k;
        let dock_center = pt(screen.center().x, help_bar.y - 4.0 * k - 34.0 * k);
        let dock_area = Rect::from_center(dock_center, 10.0, 10.0);
        let content = Rect::new(m, avail_top, screen.w - 2.0 * m, dock_center.y - 34.0 * k - 34.0 * k - avail_top);

        if v.loading {
            g.text_anchored("Scanning ROMs…", FontId::Bold, 28.0 * k, self.theme.colors.on_bg, content.center(), 0.5, 0.5);
        } else if let Some(e) = v.error {
            g.text_anchored("Could not read the ROMs directory", FontId::Bold, 24.0 * k, self.theme.colors.on_bg, pt(content.center().x, content.center().y - 20.0 * k), 0.5, 0.5);
            g.text_anchored(e, FontId::Regular, 16.0 * k, self.theme.colors.on_bg_dim, pt(content.center().x, content.center().y + 16.0 * k), 0.5, 0.5);
        } else {
            g.clip(Some(content.expand(8.0 * k)));
            match (model.tab, model.games.is_some()) {
                (Tab::Dashboard, _) => self.dashboard(g, content, model, v, dt),
                (Tab::Gaming, false) => self.systems_view(g, content, model, v, dt),
                (Tab::Gaming, true) => self.games_view(g, content, model, v, dt),
            }
            g.clip(None);
        }
        self.top_bar(g, top, model, v, dt);
        self.dock(g, dock_area, model);
        if !model.menus.is_empty() && model.settings.is_none() {
            self.menu(g, screen, model, v);
        }
        if model.players.is_some() {
            self.players(g, screen, model, v);
        }
        if model.features.is_some() {
            self.features_page(g, screen, model, v, dt);
        }
        if model.apps.is_some() {
            self.apps_card(g, screen, model, v, dt);
        }
        if model.game_menu.is_some() {
            self.game_menu(g, screen, model);
        }
        if let Some(p) = &model.prompt {
            self.keyboard_dialog(g, screen, p.title(), &p.keyboard);
        }
        if let Some(name) = v.launching {
            self.launch_dialog(g, screen, name);
        }
        if let Some(b) = &model.msgbox {
            self.msgbox(g, screen, b);
        }
        if let Some(a) = &model.game_ask {
            self.replace_dialog(g, screen, &a.running, &a.game);
        }
        if let Some(s) = &model.settings {
            self.settings_screen(g, screen, s);
        }
        self.help_bar(g, help_bar, model, v);
        if let Some(o) = v.overlay {
            self.overlay(g, screen, o);
        }
        if let Some(t) = v.toast {
            let tw = g.text_width(t, FontId::Regular, 17.0 * k).min(screen.w * 0.8);
            let r = Rect::from_center(pt(screen.center().x, help_bar.y - 34.0 * k), tw + 44.0 * k, 40.0 * k);
            g.fill_rrect(r, 20.0 * k, Color::rgba(20, 24, 28, 235));
            g.text_fit(t, FontId::Regular, 17.0 * k, Color::rgb(255, 255, 255), r.shrink_xy(22.0 * k, 0.0), 0.5);
        }
    }

    // ------------------------------------------------------------ dashboard

    fn dashboard(&mut self, g: &mut Gfx, r: Rect, model: &Model, v: &View, dt: f32) {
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
        let library = || v.systems.iter().filter(|s| !retrolaunch_core::collections::is_derived(s));
        let total: usize = library().map(|s| s.games.len()).sum();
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
                TileKind::Library => (pal[3 % pal.len()], "Library"),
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
                TileKind::Library => {
                    g.text_anchored(&format!("{total} games"), FontId::Bold, 36.0 * k, tc, pt(inner.x, inner.center().y), 0.0, 0.5);
                    g.text_anchored(&format!("in {} systems", library().count()), FontId::Regular, 15.0 * k, tc, pt(inner.x, inner.bottom()), 0.0, 1.0);
                }
            }
            if focused {
                g.stroke_rrect(rect.expand(3.0 * k), radius + 3.0 * k, 4.0 * k, self.theme.colors.accent);
            }
            self.hits.push((rect.intersect(&r), Hit::Tile(i)));
        }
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

