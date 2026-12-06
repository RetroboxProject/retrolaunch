//! Launcher navigation model: a pure state machine driven
//! only by [`Button`]s. The UI draws the state and feeds it buttons; it decides
//! nothing. Structure (as in EmulationStation):
//!
//! * Dashboard / Gaming tabs (L1/R1 at the top level)
//! * Gaming: systems carousel/grid → gamelist (basic, detailed or grid)
//! * bottom dock (Apps, Settings, Power) reached with ↓
//! * modal menus (Start = main menu, Select = options) on a stack

use crate::appsmenu::{self, AppsView};
use crate::featuresview::{self, FeaturesView};
use crate::game_settings::Scope;
use crate::cards;
use crate::collections;
use crate::dashboard::{self, TileKind};
use crate::gamemenu::{self, GameAction, GameFacts, GameMenu};
use crate::games::{self, GameSort};
use crate::launch;
use crate::scanner::{sort_systems, Owner};
use crate::services::{Capabilities, Reply, Request};
use crate::settings::{self, Page};
use crate::{AppsStyle, Button, Config, PowerAction, SortKey, System, ViewStyle};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Dashboard,
    Gaming,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DockItem {
    Apps,
    Controllers,
    Settings,
    Power,
}

impl DockItem {
    pub const ALL: [DockItem; 4] = [DockItem::Apps, DockItem::Controllers, DockItem::Settings, DockItem::Power];
    pub fn label(self) -> &'static str {
        match self {
            DockItem::Apps => "Applications",
            DockItem::Controllers => "Controllers",
            DockItem::Settings => "Settings",
            DockItem::Power => "Power",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    Content,
    Dock(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuKind {
    Main,
    GameOptions,
    Settings,
    SystemSort,
    Power,
    ConfirmPower(PowerAction),
    /// Pick the custom list the current game goes into.
    AddToList,
    /// EmulationStation's "game collection settings" screen.
    Collections,
    /// Show or hide each system.
    SystemsDisplayed,
    /// Show or hide each automatic collection.
    AutoCollections,
    /// Show or hide each custom collection.
    CustomCollections,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MenuState {
    pub kind: MenuKind,
    pub cursor: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub enum MenuAction {
    Open(MenuKind),
    OpenApps,
    OpenFeatures(FeatureTarget),
    /// Put the current game in (or take it out of) the n-th entry of `Model::list_choices`.
    ToggleInList(usize),
    /// Show or hide the n-th collection of the Collections menu (automatic ones first).
    ToggleCollection(usize),
    /// Show or hide a system (needs a rescan).
    ToggleSystem(String),
    /// Take the current game out of the custom list being browsed.
    RemoveFromList,
    Back,
    Close,
    CycleViewStyle,
    CycleGameSort,
    ToggleFavoritesFirst,
    /// Move the cursor to a random game.
    RandomGame,
    /// Move the cursor to the first game of the next letter.
    NextLetter,
    Rescan,
    CycleTheme,
    SetSystemSort(SortKey),
    ToggleRetrobox,
    OpenSettings(Page),
    /// Cycle the emulator/core override (per game or per whole system).
    CycleEmulator { per_game: bool },
    Power(PowerAction),
    Nothing,
}

fn on_off(b: bool) -> &'static str {
    if b {
        "On"
    } else {
        "Off"
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct MenuItem {
    pub label: String,
    /// Current value for cycling settings (shown on the right).
    pub value: Option<String>,
    pub action: MenuAction,
    /// Heading drawn above the row, opening a group of rows (`NAVIGATION`).
    pub section: Option<&'static str>,
    /// Opens a submenu (drawn with a `>` instead of `< value >`).
    pub submenu: bool,
}

impl MenuItem {
    fn new(label: impl Into<String>, action: MenuAction) -> Self {
        let submenu = matches!(action, MenuAction::Open(_));
        Self { label: label.into(), value: None, action, section: None, submenu }
    }
    fn with(label: impl Into<String>, value: impl Into<String>, action: MenuAction) -> Self {
        let submenu = matches!(action, MenuAction::Open(_));
        Self { label: label.into(), value: Some(value.into()), action, section: None, submenu }
    }
    fn under(mut self, section: &'static str) -> Self {
        self.section = Some(section);
        self
    }
    /// Is it also changed with ←/→?
    fn is_cycle(&self) -> bool {
        self.value.is_some()
    }
}

#[derive(Debug, Clone)]
pub struct GamesView {
    /// System index in the library.
    pub system: usize,
    pub system_id: String,
    /// Position inside `order`.
    pub cursor: usize,
    pub sort: GameSort,
    pub favorites_first: bool,
    pub order: Vec<usize>,
}

/// Click/touch target, computed by the renderer (hit-testing).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    Tab(Tab),
    Tile(usize),
    System(usize),
    /// Position in `GamesView::order`.
    Game(usize),
    Dock(usize),
    MenuItem(usize),
    /// Card of a player slot on the Players screen.
    Player(usize),
    /// Row of the open settings page.
    Setting(usize),
    /// Card of a settings page (Audio, Bluetooth, Network).
    Card(usize),
    /// Contextual control under the cards.
    Control(usize),
    /// "Configure keyboard" button of the Players screen.
    KeyboardConfig,
    /// Key `(row, col)` of the on-screen keyboard.
    Key(usize, usize),
    /// Row of the features page.
    Feature(usize),
    /// Application in the Applications card.
    App(usize),
    /// Answer to the "close the open app?" question.
    Answer(bool),
    /// Entry of the game menu (position among its entries).
    GameEntry(usize),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Effect {
    Launch { system: usize, game: usize },
    /// Build and show the features page for `target`; the app owns the data.
    OpenFeatures(FeatureTarget),
    /// Store (or, for `None`, remove) a feature value.
    SetFeature { scope: Scope, key: String, value: Option<String> },
    /// Start (or bring forward) the application at this index.
    LaunchApp(usize),
    /// Close the open application, then start this one.
    ReplaceApp(usize),
    Power(PowerAction),
    Rescan,
    /// Open the mapping screen of a joystick (SDL instance id).
    ConfigurePad(u32),
    ConfigureKeyboard,
    /// Swap the player slots `a` and `b` (indices in player order).
    SwapPlayers { a: usize, b: usize },
    SaveConfig,
    /// Write the favorite flag of a game to its `gamelist.xml`.
    SetFavorite { path: std::path::PathBuf, favorite: bool },
    /// The user agreed to close the open application and start this game.
    ReplaceForGame { system: usize, game: usize },
    /// Show a PDF (a game's manual or magazine) in the viewer.
    ViewPdf(std::path::PathBuf),
    /// Rebuild the collections after the user showed or hid some.
    RefreshCollections,
    /// Put a ROM in a custom list (creating it) and save the list.
    AddToList { name: String, path: std::path::PathBuf },
    /// Take a ROM out of a custom list and save it.
    RemoveFromList { name: String, path: std::path::PathBuf },
    Toast(String),
    /// Run a system service request on a worker thread; its reply goes to [`Model::service_reply`].
    Service(Request),
}

/// Position in the library that survives a refresh.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    pub system_id: String,
    pub game: Option<std::path::PathBuf>,
    pub sort: GameSort,
    pub favorites_first: bool,
}

/// Question shown when a game is launched while an application is open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameAsk {
    /// Name of the application that is open.
    pub running: String,
    /// Name of the game that was asked for.
    pub game: String,
    pub system: usize,
    pub index: usize,
}

/// What a features page is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FeatureTarget {
    /// Every system.
    Global,
    /// A system, by index in the systems list.
    System(usize),
    /// A game: system index and game index.
    Game { system: usize, game: usize },
}

/// Available theme (id for the config, display name).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThemeEntry {
    pub id: String,
    pub name: String,
}

/// How a connected joystick's bindings were obtained.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PadStatus {
    Configured,
    /// Derived from the SDL controller database; not saved.
    Auto,
    Unconfigured,
}

/// A connected joystick as shown in the Controllers menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PadEntry {
    pub instance: u32,
    pub name: String,
    pub status: PadStatus,
}

/// Read-only data used to build menus.
pub struct MenuEnv<'a> {
    pub config: &'a Config,
    pub power: &'a [PowerAction],
    pub retrobox: bool,
    pub themes: &'a [ThemeEntry],
    pub systems: &'a [System],
    pub pads: &'a [PadEntry],
    pub caps: Capabilities,
}

/// What the model needs from the outside on each press.
pub struct Ctx<'a> {
    pub systems: &'a mut Vec<System>,
    pub config: &'a mut Config,
    pub power: &'a [PowerAction],
    pub retrobox_available: bool,
    pub themes: &'a [ThemeEntry],
    pub pads: &'a [PadEntry],
    pub caps: Capabilities,
    /// Seed for "random game" (X).
    pub seed: u64,
}

/// Players screen: gamepad cards in player order, laid out in a grid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PlayersView {
    pub cursor: usize,
    /// The card under the cursor is picked up: ←/→/↑/↓ move it.
    pub grabbed: bool,
}

/// Cards per row on the Players screen.
pub const PLAYER_COLS: usize = 4;

pub struct Model {
    /// Features page, when open.
    pub features: Option<FeaturesView>,
    /// Whether any feature definitions were found (menu entries are hidden otherwise).
    pub features_available: bool,
    /// Pending "close the open application first?" question for a game.
    pub game_ask: Option<GameAsk>,
    /// The menu opened by holding A on a game.
    pub game_menu: Option<GameMenu>,
    /// The custom collections that exist (the app keeps this current).
    pub lists: collections::Lists,
    /// Applications card, when open.
    pub apps: Option<AppsView>,
    /// Names of the installed applications, in card order.
    pub app_names: Vec<String>,
    /// Visible grid columns of the Applications card (1 = list); set by the renderer.
    pub apps_cols: usize,
    pub players: Option<PlayersView>,
    /// Network / Bluetooth / audio / display page, when open.
    pub settings: Option<settings::Screen>,
    pub tab: Tab,
    pub focus: Focus,
    pub tiles: Vec<TileKind>,
    pub tile_cursor: usize,
    pub system_cursor: usize,
    pub games: Option<GamesView>,
    pub menus: Vec<MenuState>,
    /// Visible grid columns; written by the renderer every frame
    /// so ↑/↓ move one row.
    pub grid_cols: usize,
    /// Systems grid columns; 0 = carousel. Also written by
    /// the renderer according to the theme layout.
    pub systems_cols: usize,
}

impl Default for Model {
    fn default() -> Self {
        Self {
            tab: Tab::Dashboard,
            focus: Focus::Content,
            tiles: dashboard::default_tiles(),
            tile_cursor: 0,
            system_cursor: 0,
            games: None,
            menus: vec![],
            features: None,
            features_available: false,
            game_ask: None,
            game_menu: None,
            lists: collections::Lists::default(),
            apps: None,
            app_names: Vec::new(),
            apps_cols: 1,
            players: None,
            settings: None,
            grid_cols: 1,
            systems_cols: 0,
        }
    }
}

fn wrap(i: usize, delta: isize, len: usize) -> usize {
    (i as isize + delta).rem_euclid(len as isize) as usize
}

impl Model {
    pub fn view_style(config: &Config, system_id: &str) -> ViewStyle {
        config.systems.view(system_id).unwrap_or(config.gamelist_view)
    }

    pub fn selected_game_index(&self) -> Option<(usize, usize)> {
        let g = self.games.as_ref()?;
        g.order.get(g.cursor).map(|&i| (g.system, i))
    }

    /// Where the user is in the library, so a refresh can put them back.
    pub fn place(&self, systems: &[System]) -> Option<Place> {
        let v = self.games.as_ref()?;
        let sys = systems.get(v.system)?;
        let game = v.order.get(v.cursor).and_then(|&i| sys.games.get(i)).map(|g| g.path.clone());
        Some(Place { system_id: sys.id.clone(), game, sort: v.sort, favorites_first: v.favorites_first })
    }

    /// Nothing is open on top of the lists (no menu, settings, players, apps or features page).
    pub fn is_idle(&self) -> bool {
        self.menus.is_empty() && self.settings.is_none() && self.players.is_none() && self.apps.is_none() && self.features.is_none()
    }

    /// After a refresh: back to the same system and game when they still exist
    /// (the systems list cursor follows the system), else as after a rescan.
    pub fn restore(&mut self, place: Option<Place>, systems: &[System]) {
        let selected = self.systems_id_at(systems);
        self.reset_after_rescan();
        if let Some(id) = selected.or_else(|| place.as_ref().map(|p| p.system_id.clone())) {
            if let Some(i) = systems.iter().position(|s| s.id == id) {
                self.system_cursor = i;
            }
        }
        let Some(p) = place else { return };
        let Some(system) = systems.iter().position(|s| s.id == p.system_id) else { return };
        let order = games::order(&systems[system], p.sort, p.favorites_first);
        let cursor = p.game.and_then(|path| order.iter().position(|&i| systems[system].games[i].path == path)).unwrap_or(0);
        self.games = Some(GamesView { system, system_id: p.system_id, cursor, sort: p.sort, favorites_first: p.favorites_first, order });
    }

    fn systems_id_at(&self, systems: &[System]) -> Option<String> {
        systems.get(self.system_cursor).map(|s| s.id.clone())
    }

    /// After rescanning the library the indices are no longer valid.
    pub fn reset_after_rescan(&mut self) {
        self.games = None;
        self.system_cursor = 0;
        self.menus.clear();
    }

    // ------------------------------------------------------------ entrada

    pub fn handle(&mut self, b: Button, ctx: &mut Ctx) -> Vec<Effect> {
        let mut fx = Vec::new();
        if let Some(ask) = self.game_ask.take() {
            match b {
                Button::A => fx.push(Effect::ReplaceForGame { system: ask.system, game: ask.index }),
                Button::B => {}
                _ => self.game_ask = Some(ask),
            }
            return fx;
        }
        if self.game_menu.is_some() {
            self.handle_game_menu(b, ctx, &mut fx);
            return fx;
        }
        if self.features.is_some() {
            self.handle_features(b, &mut fx);
        } else if self.settings.is_some() {
            self.handle_settings(b, &mut fx);
        } else if self.players.is_some() {
            self.handle_players(b, ctx, &mut fx);
        } else if self.apps.is_some() {
            self.handle_apps(b, ctx, &mut fx);
        } else if !self.menus.is_empty() {
            self.handle_menu(b, ctx, &mut fx);
        } else if b == Button::Start {
            self.menus.push(MenuState { kind: MenuKind::Main, cursor: 0 });
        } else if let Focus::Dock(i) = self.focus {
            self.handle_dock(b, i);
        } else if self.tab == Tab::Dashboard {
            self.handle_dashboard(b);
        } else if self.games.is_some() {
            self.handle_games(b, ctx, &mut fx);
        } else {
            self.handle_systems(b, ctx);
        }
        fx
    }

    /// Mouse / touch. Selecting an already selected item activates it.
    pub fn pointer(&mut self, hit: Hit, ctx: &mut Ctx) -> Vec<Effect> {
        let activate = match hit {
            Hit::Tab(t) => {
                if self.menus.is_empty() && self.games.is_none() {
                    self.tab = t;
                    self.focus = Focus::Content;
                }
                return vec![];
            }
            Hit::Tile(i) => {
                let same = self.tile_cursor == i && self.focus == Focus::Content;
                self.tile_cursor = i;
                self.focus = Focus::Content;
                same
            }
            Hit::System(i) => {
                let same = self.system_cursor == i && self.focus == Focus::Content;
                self.system_cursor = i;
                self.focus = Focus::Content;
                same
            }
            Hit::Game(p) => {
                let Some(g) = self.games.as_mut() else { return vec![] };
                let same = g.cursor == p;
                g.cursor = p;
                same
            }
            Hit::Dock(i) => {
                self.focus = Focus::Dock(i);
                true
            }
            Hit::MenuItem(i) => {
                if let Some(m) = self.menus.last_mut() {
                    m.cursor = i;
                }
                true
            }
            Hit::Player(i) => {
                if let Some(v) = self.players.as_mut() {
                    v.cursor = i;
                }
                true
            }
            Hit::Feature(i) => {
                let out = self.features.as_mut().map(|v| v.pointer(i)).unwrap_or(featuresview::Outcome::Nothing);
                let mut fx = Vec::new();
                self.features_outcome(out, &mut fx);
                return fx;
            }
            Hit::App(i) => {
                let Some(v) = self.apps.as_mut().filter(|v| v.ask.is_none()) else { return vec![] };
                let same = v.cursor == i;
                v.cursor = i;
                same
            }
            Hit::GameEntry(i) => {
                let Some(menu) = self.game_menu.as_mut() else { return vec![] };
                if !menu.select(i) {
                    return vec![];
                }
                return self.handle(Button::A, ctx);
            }
            Hit::Answer(yes) => {
                if self.apps.as_ref().is_none_or(|v| v.ask.is_none()) && self.game_ask.is_none() {
                    return vec![];
                }
                return self.handle(if yes { Button::A } else { Button::B }, ctx);
            }
            Hit::Setting(i) => {
                let fx = self.settings.as_mut().map(|s| s.pointer(i)).unwrap_or_default();
                return self.settings_effects(fx);
            }
            Hit::Card(i) => {
                let fx = self.settings.as_mut().map(|s| s.card_pointer(i)).unwrap_or_default();
                return self.settings_effects(fx);
            }
            Hit::Control(i) => {
                let fx = self.settings.as_mut().map(|s| s.control_pointer(i)).unwrap_or_default();
                return self.settings_effects(fx);
            }
            Hit::KeyboardConfig => {
                self.players = None;
                return vec![Effect::ConfigureKeyboard];
            }
            Hit::Key(row, col) if self.features.is_some() => {
                let out = self.features.as_mut().map(|v| v.key_pointer(row, col)).unwrap_or(featuresview::Outcome::Nothing);
                let mut fx = Vec::new();
                self.features_outcome(out, &mut fx);
                return fx;
            }
            Hit::Key(row, col) => {
                let fx = self.settings.as_mut().map(|s| s.keyboard_pointer(row, col)).unwrap_or_default();
                return self.settings_effects(fx);
            }
        };
        if activate { self.handle(Button::A, ctx) } else { vec![] }
    }

    // ------------------------------------------------------------ settings

    fn handle_settings(&mut self, b: Button, fx: &mut Vec<Effect>) {
        let out = self.settings.as_mut().map(|s| s.handle(b)).unwrap_or_default();
        fx.extend(self.settings_effects(out));
    }

    /// Converts the settings screen's effects, closing it when its last page is left.
    fn settings_effects(&mut self, out: Vec<settings::Effect>) -> Vec<Effect> {
        if self.settings.as_ref().is_some_and(settings::Screen::is_closed) {
            self.settings = None;
        }
        out.into_iter()
            .map(|e| match e {
                settings::Effect::Request(r) => Effect::Service(r),
                settings::Effect::Toast(t) => Effect::Toast(t),
            })
            .collect()
    }

    /// Feeds a finished service request back into the open settings page.
    pub fn service_reply(&mut self, r: Reply) -> Vec<Effect> {
        let out = self.settings.as_mut().map(|s| s.reply(r)).unwrap_or_default();
        self.settings_effects(out)
    }

    /// Advances time-based state (the display trial countdown).
    pub fn tick(&mut self, dt: f32) -> Vec<Effect> {
        let out = self.settings.as_mut().map(|s| s.tick(dt)).unwrap_or_default();
        self.settings_effects(out)
    }

    /// Typed text (physical keyboard) for the on-screen keyboard.
    pub fn type_text(&mut self, text: &str) {
        if let Some(v) = self.features.as_mut() {
            v.type_text(text);
        }
        if let Some(s) = self.settings.as_mut() {
            s.type_text(text);
        }
    }

    pub fn backspace(&mut self) {
        if let Some(v) = self.features.as_mut() {
            v.backspace();
        }
        if let Some(s) = self.settings.as_mut() {
            s.backspace();
        }
    }

    // ------------------------------------------------------------- players

    fn handle_players(&mut self, b: Button, ctx: &mut Ctx, fx: &mut Vec<Effect>) {
        let n = ctx.pads.len();
        let Some(v) = self.players.as_mut() else { return };
        v.cursor = v.cursor.min(n.saturating_sub(1));
        let c = v.cursor;
        if let Some(t) = cards::grid_target(c, n, PLAYER_COLS, b) {
            if v.grabbed {
                fx.push(Effect::SwapPlayers { a: c, b: t });
            }
            v.cursor = t;
            return;
        }
        match b {
            // A remaps the pad under the cursor (or drops a picked-up card).
            Button::A if v.grabbed => v.grabbed = false,
            Button::A => {
                if let Some(p) = ctx.pads.get(c) {
                    fx.push(Effect::ConfigurePad(p.instance));
                    self.players = None;
                }
            }
            // Y picks a card up to reorder the players.
            Button::Y if n > 0 => v.grabbed ^= true,
            Button::X => {
                fx.push(Effect::ConfigureKeyboard);
                self.players = None;
            }
            Button::B if v.grabbed => v.grabbed = false,
            Button::B | Button::Start => self.players = None,
            _ => {}
        }
    }

    fn handle_features(&mut self, b: Button, fx: &mut Vec<Effect>) {
        let out = self.features.as_mut().map(|v| v.handle(b)).unwrap_or(featuresview::Outcome::Nothing);
        self.features_outcome(out, fx);
    }

    fn features_outcome(&mut self, out: featuresview::Outcome, fx: &mut Vec<Effect>) {
        match out {
            featuresview::Outcome::Nothing => {}
            featuresview::Outcome::Set { scope, key, value } => fx.push(Effect::SetFeature { scope, key, value }),
            featuresview::Outcome::Close => self.features = None,
        }
    }

    fn handle_apps(&mut self, b: Button, ctx: &mut Ctx, fx: &mut Vec<Effect>) {
        let (n, cols) = (self.app_names.len(), if ctx.config.apps_view == AppsStyle::Grid { self.apps_cols } else { 1 });
        let Some(v) = self.apps.as_mut() else { return };
        match v.handle(b, n, cols) {
            appsmenu::Outcome::Nothing => {}
            appsmenu::Outcome::Launch(i) => fx.push(Effect::LaunchApp(i)),
            appsmenu::Outcome::Replace(i) => {
                self.apps = None;
                fx.push(Effect::ReplaceApp(i));
            }
            appsmenu::Outcome::ToggleStyle => {
                ctx.config.apps_view = ctx.config.apps_view.toggled();
                fx.push(Effect::SaveConfig);
            }
            appsmenu::Outcome::Close => self.apps = None,
        }
    }

    /// The app launcher found another app open: ask whether to close it.
    pub fn ask_replace(&mut self, running: String, target: usize) {
        if let Some(v) = self.apps.as_mut() {
            v.ask_replace(running, target);
        }
    }

    /// Another application is open: ask whether to close it before starting a game.
    pub fn ask_game(&mut self, running: String, game: String, system: usize, index: usize) {
        self.game_ask = Some(GameAsk { running, game, system, index });
    }

    /// A card was dragged with the mouse or a finger onto another one.
    pub fn drag_players(&mut self, from: usize, to: usize) -> Vec<Effect> {
        match self.players.as_mut() {
            Some(v) if from != to => {
                v.cursor = to;
                vec![Effect::SwapPlayers { a: from, b: to }]
            }
            _ => Vec::new(),
        }
    }

    /// Moves the Players cursor onto card `i` (used to identify a pad).
    pub fn focus_player(&mut self, i: usize) {
        if let Some(v) = self.players.as_mut() {
            if !v.grabbed {
                v.cursor = i;
            }
        }
    }

    // ---------------------------------------------------------- dashboard

    fn handle_dashboard(&mut self, b: Button) {
        let sizes: Vec<_> = self.tiles.iter().map(|t| t.size()).collect();
        let cells = dashboard::layout(&sizes);
        match b {
            Button::Up | Button::Down | Button::Left | Button::Right => {
                match dashboard::navigate(&cells, self.tile_cursor, b) {
                    Some(i) => self.tile_cursor = i,
                    None if b == Button::Down => self.focus = Focus::Dock(0),
                    None => {}
                }
            }
            Button::PageUp | Button::PageDown => self.tab = Tab::Gaming,
            Button::A if self.tiles.get(self.tile_cursor) == Some(&TileKind::Library) => self.tab = Tab::Gaming,
            _ => {}
        }
    }

    // --------------------------------------------------------------- dock

    fn handle_dock(&mut self, b: Button, i: usize) {
        let n = DockItem::ALL.len();
        match b {
            Button::Left => self.focus = Focus::Dock(i.saturating_sub(1)),
            Button::Right => self.focus = Focus::Dock((i + 1).min(n - 1)),
            Button::Up | Button::B => self.focus = Focus::Content,
            Button::A => {
                let kind = match DockItem::ALL[i] {
                    DockItem::Apps => {
                        self.apps = Some(AppsView::default());
                        return;
                    }
                    // Controllers go straight to the player cards.
                    DockItem::Controllers => {
                        self.players = Some(PlayersView::default());
                        return;
                    }
                    DockItem::Settings => MenuKind::Settings,
                    DockItem::Power => MenuKind::Power,
                };
                self.menus.push(MenuState { kind, cursor: 0 });
            }
            _ => {}
        }
    }

    // ------------------------------------------------------------ sistemas

    fn handle_systems(&mut self, b: Button, ctx: &mut Ctx) {
        let n = ctx.systems.len();
        if n == 0 {
            if matches!(b, Button::PageUp | Button::PageDown | Button::B) {
                self.tab = Tab::Dashboard;
            }
            return;
        }
        let cols = self.systems_cols;
        let cur = self.system_cursor;
        match b {
            Button::Left if cols > 0 => self.system_cursor = cur.saturating_sub(1),
            Button::Right if cols > 0 => self.system_cursor = (cur + 1).min(n - 1),
            Button::Up if cols > 0 => self.system_cursor = cur.checked_sub(cols).unwrap_or(cur),
            Button::Down if cols > 0 => {
                if cur + cols < n {
                    self.system_cursor = cur + cols;
                } else if cur / cols == (n - 1) / cols {
                    self.focus = Focus::Dock(0);
                } else {
                    self.system_cursor = n - 1;
                }
            }
            Button::Left => self.system_cursor = wrap(cur, -1, n),
            Button::Right => self.system_cursor = wrap(cur, 1, n),
            Button::PageUp | Button::PageDown | Button::B => self.tab = Tab::Dashboard,
            Button::Down => self.focus = Focus::Dock(0),
            Button::Select => self.menus.push(MenuState { kind: MenuKind::SystemSort, cursor: 0 }),
            Button::A => self.enter_system(self.system_cursor, ctx),
            Button::X => {
                self.system_cursor = (ctx.seed as usize) % n;
            }
            _ => {}
        }
    }

    fn enter_system(&mut self, idx: usize, ctx: &Ctx) {
        let Some(sys) = ctx.systems.get(idx) else { return };
        let (sort, fav) = self.games.as_ref().map_or((GameSort::Name, true), |g| (g.sort, g.favorites_first));
        self.system_cursor = idx;
        self.games = Some(GamesView {
            system: idx,
            system_id: sys.id.clone(),
            cursor: 0,
            sort,
            favorites_first: fav,
            order: games::order(sys, sort, fav),
        });
    }

    // ------------------------------------------------------------- juegos

    fn handle_games(&mut self, b: Button, ctx: &mut Ctx, fx: &mut Vec<Effect>) {
        let n_sys = ctx.systems.len();
        let Some(view) = self.games.as_mut() else { return };
        let sys_idx = view.system;
        let style = Self::view_style(ctx.config, &ctx.systems[sys_idx].id);
        let grid = style == ViewStyle::Grid;
        let cols = self.grid_cols.max(1) as isize;
        let len = view.order.len();
        let cur = view.cursor;

        let clamp = |v: isize| v.clamp(0, len as isize - 1) as usize;
        match b {
            Button::Up | Button::Down => {
                let d = if b == Button::Down { 1 } else { -1 };
                view.cursor = if grid { clamp(cur as isize + d * cols) } else { wrap(cur, d, len) };
            }
            Button::Left | Button::Right => {
                let d = if b == Button::Right { 1 } else { -1 };
                if grid {
                    view.cursor = clamp(cur as isize + d);
                } else {
                    let next = wrap(sys_idx, d, n_sys);
                    self.enter_system(next, ctx);
                }
            }
            Button::PageUp | Button::PageDown => {
                let d = if b == Button::PageDown { 1 } else { -1 };
                if grid {
                    let next = wrap(sys_idx, d, n_sys);
                    self.enter_system(next, ctx);
                } else {
                    view.cursor = clamp(cur as isize + d * 10);
                }
            }
            Button::L2 | Button::R2 if view.sort == GameSort::Name => {
                view.cursor = games::letter_jump(&ctx.systems[sys_idx], &view.order, cur, b == Button::R2);
            }
            Button::A => {
                if let Some(&g) = view.order.get(cur) {
                    fx.push(Effect::Launch { system: sys_idx, game: g });
                }
            }
            Button::B => {
                self.games = None;
            }
            Button::Select => self.menus.push(MenuState { kind: MenuKind::GameOptions, cursor: 0 }),
            _ => {}
        }
    }

    // ---------------------------------------------- hold and game menu

    /// Whether `b` is one of the buttons EmulationStation tells apart by how long
    /// they are held (A, X, Y, Select), and the game list is what is showing.
    pub fn wants_hold(&self, b: Button) -> bool {
        matches!(b, Button::A | Button::X | Button::Y | Button::Select)
            && self.games.is_some()
            && self.menus.is_empty()
            && self.game_menu.is_none()
            && self.features.is_none()
            && self.settings.is_none()
            && self.players.is_none()
            && self.apps.is_none()
            && self.game_ask.is_none()
    }

    /// `b` was held long enough on the game list: A opens the game menu, X toggles the
    /// favorite and Y jumps to a random game, as in EmulationStation.
    pub fn long_press(&mut self, b: Button, ctx: &mut Ctx) -> Vec<Effect> {
        let mut fx = Vec::new();
        if !self.wants_hold(b) {
            return fx;
        }
        match b {
            Button::A => self.open_game_menu(ctx),
            Button::X => self.toggle_favorite(ctx, &mut fx),
            Button::Y => {
                if let Some(v) = self.games.as_mut().filter(|v| !v.order.is_empty()) {
                    v.cursor = (ctx.seed as usize) % v.order.len();
                }
            }
            _ => {}
        }
        fx
    }

    /// Flips the favorite flag of the highlighted game (and of its copies elsewhere).
    fn toggle_favorite(&mut self, ctx: &mut Ctx, fx: &mut Vec<Effect>) {
        let Some(view) = self.games.as_mut() else { return };
        let sys_idx = view.system;
        let Some(&g) = view.order.get(view.cursor) else { return };
        let sys = &mut ctx.systems[sys_idx];
        sys.games[g].favorite = !sys.games[g].favorite;
        let (path, fav) = (sys.games[g].path.clone(), sys.games[g].favorite);
        // The same ROM also appears in groups and collections.
        for other in ctx.systems.iter_mut().enumerate().filter(|(i, _)| *i != sys_idx).flat_map(|(_, s)| s.games.iter_mut()) {
            if other.path == path {
                other.favorite = fav;
            }
        }
        let sys = &ctx.systems[sys_idx];
        view.order = games::order(sys, view.sort, view.favorites_first);
        view.cursor = view.order.iter().position(|&i| i == g).unwrap_or(0);
        fx.push(Effect::SetFavorite { path, favorite: fav });
    }

    /// Existing file of a media tag of the game (`manual`, `magazine`, `map`), resolved like EmulationStation does.
    fn media_file(game: &crate::scanner::Game, tag: &str) -> Option<std::path::PathBuf> {
        let value = game.meta.as_ref()?.extra.get(tag)?;
        let path = match value.strip_prefix("./") {
            Some(rest) => game.path.parent()?.join(rest),
            None => std::path::PathBuf::from(value),
        };
        path.is_file().then_some(path)
    }

    /// Enabled custom collections and whether the highlighted game is in each.
    fn collection_states(&self, config: &Config, path: &std::path::Path) -> Vec<(String, bool)> {
        self.lists.names().into_iter().filter(|n| collections::custom_enabled(&config.systems, n)).map(|n| {
            let inside = self.lists.contains(&n, path);
            (n, inside)
        }).collect()
    }

    fn open_game_menu(&mut self, ctx: &mut Ctx) {
        let Some(view) = self.games.as_ref() else { return };
        let Some(sys) = ctx.systems.get(view.system) else { return };
        let Some(game) = view.order.get(view.cursor).and_then(|&i| sys.games.get(i)) else { return };
        let pdf = crate::manual::tools_available();
        let facts = GameFacts {
            name: game.name.clone(),
            has_manual: pdf && Self::media_file(game, "manual").is_some(),
            has_magazine: pdf && Self::media_file(game, "magazine").is_some(),
            has_map: Self::media_file(game, "map").is_some(),
            has_video: game.meta.as_ref().and_then(|m| m.video.as_ref()).is_some_and(|v| game.path.parent().is_some_and(|d| d.join(v.trim_start_matches("./")).is_file())),
            appendable: !collections::is_derived(sys),
            favorite: game.favorite,
            collections: self.collection_states(ctx.config, &game.path),
            in_collection: collections::list_name(sys).map(str::to_string),
            has_features: self.features_available,
        };
        self.game_menu = Some(GameMenu::build(&facts));
    }

    fn handle_game_menu(&mut self, b: Button, ctx: &mut Ctx, fx: &mut Vec<Effect>) {
        let Some(menu) = self.game_menu.as_mut() else { return };
        match menu.handle(b) {
            gamemenu::Outcome::Nothing => {}
            gamemenu::Outcome::Close => {
                let menu = self.game_menu.take();
                self.game_menu = menu.and_then(GameMenu::back);
            }
            gamemenu::Outcome::Do(a) => self.game_action(a, ctx, fx),
        }
    }

    fn game_action(&mut self, action: GameAction, ctx: &mut Ctx, fx: &mut Vec<Effect>) {
        let Some(view) = self.games.as_ref() else { return };
        let (system, cursor) = (view.system, view.cursor);
        let Some(&index) = view.order.get(cursor) else { return };
        let Some(game) = ctx.systems.get(system).and_then(|s| s.games.get(index)) else { return };
        let path = game.path.clone();
        match action {
            GameAction::AddToCustom => {
                let states = self.collection_states(ctx.config, &path);
                self.game_menu = self.game_menu.take().map(|m| m.collection_list(&states));
            }
            GameAction::ViewManual | GameAction::ViewMagazine | GameAction::ViewMap => {
                let tag = match action {
                    GameAction::ViewManual => "manual",
                    GameAction::ViewMagazine => "magazine",
                    _ => "map",
                };
                self.game_menu = None;
                match Self::media_file(game, tag) {
                    Some(p) if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf")) => fx.push(Effect::ViewPdf(p)),
                    _ => fx.push(Effect::Toast("NOT AVAILABLE YET".into())),
                }
            }
            GameAction::Launch => {
                self.game_menu = None;
                fx.push(Effect::Launch { system, game: index });
            }
            GameAction::ToggleFavorite => {
                self.game_menu = None;
                self.toggle_favorite(ctx, fx);
            }
            GameAction::ToggleCollection(name) => {
                self.game_menu = None;
                fx.push(if self.lists.contains(&name, &path) { Effect::RemoveFromList { name, path } } else { Effect::AddToList { name, path } });
            }
            GameAction::Advanced => {
                self.game_menu = None;
                fx.push(Effect::OpenFeatures(FeatureTarget::Game { system, game: index }));
            }
            GameAction::FindSimilar | GameAction::DeleteGame | GameAction::Scrape | GameAction::EditMetadata | GameAction::ViewVideo | GameAction::ViewMedia => {
                fx.push(Effect::Toast("NOT AVAILABLE YET".into()));
            }
        }
    }

    // -------------------------------------------------------------- menus

    pub fn menu_title(kind: MenuKind) -> String {
        match kind {
            MenuKind::Main => "MAIN MENU".into(),
            MenuKind::GameOptions => "OPTIONS".into(),
            MenuKind::Settings => "SETTINGS".into(),
            MenuKind::SystemSort => "SORT SYSTEMS".into(),
            MenuKind::Power => "POWER".into(),
            MenuKind::ConfirmPower(a) => format!("{}?", a.label().to_uppercase()),
            MenuKind::AddToList => "ADD TO COLLECTION".into(),
            MenuKind::Collections => "GAME COLLECTION SETTINGS".into(),
            MenuKind::SystemsDisplayed => "SYSTEMS DISPLAYED".into(),
            MenuKind::AutoCollections => "AUTOMATIC GAME COLLECTIONS".into(),
            MenuKind::CustomCollections => "CUSTOM GAME COLLECTIONS".into(),
        }
    }

    pub fn menu_items(&self, kind: MenuKind, env: &MenuEnv) -> Vec<MenuItem> {
        use MenuAction::*;
        let (config, power, retrobox) = (env.config, env.power, env.retrobox);
        match kind {
            MenuKind::Main => {
                let mut v = vec![MenuItem::new("Settings", Open(MenuKind::Settings)), MenuItem::new("Applications", OpenApps)];
                if self.features_available {
                    v.push(MenuItem::new("Features (all systems)", OpenFeatures(FeatureTarget::Global)));
                }
                v.push(MenuItem::new("Collections and game lists", Open(MenuKind::Collections)));
                v.extend([MenuItem::new("Shut down / restart", Open(MenuKind::Power)), MenuItem::new("Close", Close)]);
                v
            }
            MenuKind::Settings => {
                let theme_name = env.themes.iter().find(|t| t.id == config.theme).map_or(config.theme.as_str(), |t| t.name.as_str());
                let mut v = vec![MenuItem::with("Theme", theme_name, CycleTheme)];
                v.push(MenuItem::with(
                    "Default view style",
                    config.gamelist_view.label(),
                    CycleViewStyle,
                ));
                if retrobox {
                    v.push(MenuItem::with(
                        "Retrobox integration (restart)",
                        if config.retrobox_integration { "Yes" } else { "No" },
                        ToggleRetrobox,
                    ));
                }
                for (page, label) in [(Page::Network, "Network"), (Page::Bluetooth, "Bluetooth"), (Page::Audio, "Audio"), (Page::Display, "Display")] {
                    if page.available(env.caps) {
                        v.push(MenuItem::new(label, OpenSettings(page)));
                    }
                }
                v
            }
            MenuKind::GameOptions => {
                let g = self.games.as_ref();
                let mut v = vec![
                    MenuItem::new("Select random game", RandomGame).under("NAVIGATION"),
                    MenuItem::new("Jump to next letter", NextLetter),
                    MenuItem::with("Sort games by", g.map_or("", |g| g.sort.label()), CycleGameSort),
                    MenuItem::with(
                        "Favorites first",
                        if g.is_none_or(|g| g.favorites_first) { "Yes" } else { "No" },
                        ToggleFavoritesFirst,
                    ),
                    MenuItem::with(
                        "Gamelist view style",
                        g.map_or(config.gamelist_view, |g| Model::view_style(config, &g.system_id)).label(),
                        CycleViewStyle,
                    )
                    .under("VIEW OPTIONS"),
                ];
                if let Some((sys, rom)) = env.retrobox.then(|| self.current_rom(env.systems)).flatten() {
                    if sys.def.is_some_and(|d| !d.emulators.is_empty()) {
                        let show = |k: String| {
                            env.config.systems.emulators.get(&k).cloned().unwrap_or_else(|| "Default".into())
                        };
                        v.push(MenuItem::with("Emulator (this system)", show(sys.id.to_string()), CycleEmulator { per_game: false }));
                        v.push(MenuItem::with(
                            "Emulator (this game)",
                            show(launch::game_key(sys.id, rom)),
                            CycleEmulator { per_game: true },
                        ));
                    }
                }
                if let Some(listed) = self.games.as_ref().and_then(|v| env.systems.get(v.system)) {
                    if collections::list_name(listed).is_some() {
                        v.push(MenuItem::new("Remove from this collection", RemoveFromList));
                    } else {
                        v.push(MenuItem::new("Add to collection...", Open(MenuKind::AddToList)));
                    }
                }
                if let (true, Some(view)) = (self.features_available, g) {
                    if let Some(&game) = view.order.get(view.cursor) {
                        if env.systems.get(view.system).is_some_and(|s| !s.collection) {
                            v.push(MenuItem::new("Features (this system)", OpenFeatures(FeatureTarget::System(view.system))));
                        }
                        v.push(MenuItem::new("Features (this game)", OpenFeatures(FeatureTarget::Game { system: view.system, game })));
                    }
                }
                if let Some(first) = v.get_mut(3) {
                    first.section = Some("OPTIONS");
                }
                v
            }
            MenuKind::SystemSort => SortKey::ALL
                .iter()
                .map(|k| MenuItem::new(k.label(), SetSystemSort(*k)))
                .collect(),
            MenuKind::AddToList => {
                let rom = self.current_rom(env.systems).map(|(_, r)| r);
                self.list_choices()
                    .into_iter()
                    .enumerate()
                    .map(|(i, n)| {
                        let inside = rom.is_some_and(|r| self.lists.contains(&n, r));
                        MenuItem::with(n, if inside { "Yes" } else { "No" }, ToggleInList(i))
                    })
                    .collect()
            }
            MenuKind::Collections => vec![
                MenuItem::new("Automatic game collections", Open(MenuKind::AutoCollections)).under("COLLECTIONS"),
                MenuItem::new("Custom game collections", Open(MenuKind::CustomCollections)),
                MenuItem::new("Systems displayed", Open(MenuKind::SystemsDisplayed)).under("SYSTEMS"),
                MenuItem::new("Sort systems", Open(MenuKind::SystemSort)),
                MenuItem::new("Refresh game lists", Rescan).under("GAME LISTS"),
            ],
            MenuKind::SystemsDisplayed => {
                let mut ids: Vec<(String, String)> = env.systems.iter().filter(|s| !s.collection).map(|s| (s.id.clone(), s.fullname.clone())).collect();
                let missing: Vec<_> = config.systems.hidden.iter().filter(|h| !ids.iter().any(|(i, _)| i == *h)).map(|h| (h.clone(), h.clone())).collect();
                ids.extend(missing);
                ids.sort_by_key(|(_, name)| name.to_lowercase());
                ids.into_iter().map(|(id, name)| MenuItem::with(name, on_off(!config.systems.hidden.contains(&id)), ToggleSystem(id))).collect()
            }
            MenuKind::AutoCollections => collections::Auto::ALL
                .into_iter()
                .enumerate()
                .map(|(i, a)| MenuItem::with(a.label(), on_off(collections::auto_enabled(&config.systems, a)), ToggleCollection(i)))
                .collect(),
            MenuKind::CustomCollections => {
                let offset = collections::Auto::ALL.len();
                let names = self.lists.names();
                if names.is_empty() {
                    vec![MenuItem::new("No custom collections yet", Nothing)]
                } else {
                    names.into_iter().enumerate().map(|(i, n)| MenuItem::with(n.clone(), on_off(collections::custom_enabled(&config.systems, &n)), ToggleCollection(offset + i))).collect()
                }
            }
            MenuKind::Power => power.iter().map(|a| MenuItem::new(a.label(), Open(MenuKind::ConfirmPower(*a)))).collect(),
            MenuKind::ConfirmPower(a) => vec![
                MenuItem::new(format!("Yes, {}", a.label().to_lowercase()), Power(a)),
                MenuItem::new("Cancel", Back),
            ],
        }
    }

    fn handle_menu(&mut self, b: Button, ctx: &mut Ctx, fx: &mut Vec<Effect>) {
        let Some(top) = self.menus.last().copied() else { return };
        let env = MenuEnv { config: ctx.config, power: ctx.power, retrobox: ctx.retrobox_available, themes: ctx.themes, systems: ctx.systems, pads: ctx.pads, caps: ctx.caps };
        let items = self.menu_items(top.kind, &env);
        let n = items.len().max(1);
        match b {
            Button::Up => self.menus.last_mut().unwrap().cursor = wrap(top.cursor, -1, n),
            Button::Down => self.menus.last_mut().unwrap().cursor = wrap(top.cursor, 1, n),
            Button::B => {
                self.menus.pop();
            }
            Button::Start => self.menus.clear(),
            Button::Left | Button::Right | Button::A => {
                let Some(item) = items.get(top.cursor) else { return };
                if b != Button::A && !item.is_cycle() {
                    return;
                }
                self.apply(item.action.clone(), ctx, fx);
            }
            _ => {}
        }
    }

    /// System and ROM path under the cursor in the game list.
    /// System a game launches with (not the group or collection it is listed in) and its file.
    fn current_rom<'s>(&self, systems: &'s [System]) -> Option<(Owner<'s>, &'s std::path::Path)> {
        let v = self.games.as_ref()?;
        let sys = systems.get(v.system)?;
        let game = sys.games.get(*v.order.get(v.cursor)?)?;
        Some((sys.owner(game), game.path.as_path()))
    }

    /// Lists a game can be added to: the existing ones plus the default list.
    pub fn list_choices(&self) -> Vec<String> {
        let mut names = self.lists.names();
        if !names.iter().any(|n| n == collections::DEFAULT_LIST) {
            names.push(collections::DEFAULT_LIST.to_string());
        }
        names.sort();
        names
    }

    fn apply(&mut self, action: MenuAction, ctx: &mut Ctx, fx: &mut Vec<Effect>) {
        match action {
            MenuAction::Open(kind) => self.menus.push(MenuState { kind, cursor: 0 }),
            MenuAction::OpenFeatures(target) => {
                self.menus.clear();
                fx.push(Effect::OpenFeatures(target));
            }
            MenuAction::OpenApps => {
                self.menus.clear();
                self.apps = Some(AppsView::default());
            }
            MenuAction::ToggleInList(i) => {
                let name = self.list_choices().get(i).cloned();
                let path = self.current_rom(ctx.systems).map(|(_, p)| p.to_path_buf());
                self.menus.clear();
                if let (Some(name), Some(path)) = (name, path) {
                    fx.push(if self.lists.contains(&name, &path) { Effect::RemoveFromList { name, path } } else { Effect::AddToList { name, path } });
                }
            }
            MenuAction::ToggleCollection(i) => {
                let autos = collections::Auto::ALL;
                if let Some(a) = autos.get(i) {
                    collections::toggle_auto(&mut ctx.config.systems, *a);
                } else if let Some(name) = self.lists.names().get(i - autos.len()) {
                    collections::toggle_custom(&mut ctx.config.systems, &self.lists.names(), name);
                }
                fx.extend([Effect::SaveConfig, Effect::RefreshCollections]);
            }
            MenuAction::ToggleSystem(id) => {
                if !ctx.config.systems.hidden.remove(&id) {
                    ctx.config.systems.hidden.insert(id);
                }
                fx.extend([Effect::SaveConfig, Effect::Rescan]);
            }
            MenuAction::RemoveFromList => {
                let found = self.games.as_ref().and_then(|v| {
                    let sys = ctx.systems.get(v.system)?;
                    Some((collections::list_name(sys)?.to_string(), sys.games.get(*v.order.get(v.cursor)?)?.path.clone()))
                });
                self.menus.clear();
                if let Some((name, path)) = found {
                    fx.push(Effect::RemoveFromList { name, path });
                }
            }
            MenuAction::Back => {
                self.menus.pop();
            }
            MenuAction::Close => self.menus.clear(),
            MenuAction::Nothing => {}
            MenuAction::RandomGame => {
                self.menus.clear();
                if let Some(v) = self.games.as_mut().filter(|v| !v.order.is_empty()) {
                    v.cursor = (ctx.seed as usize) % v.order.len();
                }
            }
            MenuAction::NextLetter => {
                self.menus.clear();
                if let Some(v) = self.games.as_mut() {
                    if let Some(sys) = ctx.systems.get(v.system) {
                        v.cursor = games::letter_jump(sys, &v.order, v.cursor, true);
                    }
                }
            }
            MenuAction::Rescan => {
                self.menus.clear();
                fx.push(Effect::Rescan);
            }
            MenuAction::CycleTheme => {
                if !ctx.themes.is_empty() {
                    let i = ctx.themes.iter().position(|t| t.id == ctx.config.theme).unwrap_or(0);
                    ctx.config.theme = ctx.themes[(i + 1) % ctx.themes.len()].id.clone();
                    fx.push(Effect::SaveConfig);
                }
            }
            MenuAction::ToggleRetrobox => {
                ctx.config.retrobox_integration ^= true;
                fx.push(Effect::SaveConfig);
            }
            MenuAction::CycleViewStyle => {
                if let Some(v) = &self.games {
                    let id = ctx.systems[v.system].id.clone();
                    let next = Self::view_style(ctx.config, &id).next();
                    ctx.config.systems.views.insert(id, next);
                } else {
                    ctx.config.gamelist_view = ctx.config.gamelist_view.next();
                }
                fx.push(Effect::SaveConfig);
            }
            MenuAction::CycleGameSort | MenuAction::ToggleFavoritesFirst => {
                if let Some(v) = self.games.as_mut() {
                    if action == MenuAction::CycleGameSort {
                        v.sort = v.sort.next();
                    } else {
                        v.favorites_first ^= true;
                    }
                    let keep = v.order.get(v.cursor).copied();
                    v.order = games::order(&ctx.systems[v.system], v.sort, v.favorites_first);
                    v.cursor = keep.and_then(|g| v.order.iter().position(|&i| i == g)).unwrap_or(0);
                }
            }
            MenuAction::SetSystemSort(k) => {
                let id = ctx.systems.get(self.system_cursor).map(|s| s.id.clone());
                sort_systems(ctx.systems, k);
                if let Some(id) = id {
                    self.system_cursor = ctx.systems.iter().position(|s| s.id == id).unwrap_or(0);
                }
                self.menus.clear();
            }
            MenuAction::CycleEmulator { per_game } => {
                let Some((sys, rom)) = self.current_rom(ctx.systems) else { return };
                let Some(def) = sys.def.cloned() else { return };
                let key = if per_game { launch::game_key(sys.id, rom) } else { sys.id.to_string() };
                let next = launch::next_choice(ctx.config.systems.emulators.get(&key).map(String::as_str), &launch::choices(&def));
                match next {
                    Some(c) => ctx.config.systems.emulators.insert(key, c.encode()),
                    None => ctx.config.systems.emulators.remove(&key),
                };
                fx.push(Effect::SaveConfig);
            }
            MenuAction::OpenSettings(page) => {
                let (screen, out) = settings::Screen::open(page);
                self.settings = Some(screen);
                fx.extend(self.settings_effects(out));
            }
            MenuAction::Power(a) => {
                self.menus.clear();
                fx.push(Effect::Power(a));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scanner::Game;
    use std::path::PathBuf;

    fn game(n: &str) -> Game {
        Game { name: n.into(), path: PathBuf::from(n), image: None, thumbnail: None, marquee: None, favorite: false, meta: None, origin: None }
    }
    fn system(id: &str, names: &[&str]) -> System {
        System { id: id.into(), fullname: id.into(), def: crate::systems::SystemCatalog::builtin().get(id), path: PathBuf::new(), games: names.iter().map(|n| game(n)).collect(), collection: false }
    }

    struct Fx {
        systems: Vec<System>,
        config: Config,
        power: Vec<PowerAction>,
        model: Model,
    }
    impl Fx {
        fn new() -> Self {
            Fx {
                systems: vec![system("nes", &["Aa", "Ab", "Ba"]), system("snes", &["Zelda", "Mario"]), system("psx", &["Crash"])],
                config: Config::default(),
                power: vec![PowerAction::Suspend, PowerAction::Shutdown],
                model: Model::default(),
            }
        }
        fn long(&mut self, b: Button) -> Vec<Effect> {
            let mut ctx = Ctx { systems: &mut self.systems, config: &mut self.config, power: &self.power, retrobox_available: false, themes: &[], pads: &[], caps: Capabilities::default(), seed: 1 };
            self.model.long_press(b, &mut ctx)
        }
        fn press(&mut self, bs: &[Button]) -> Vec<Effect> {
            let mut all = vec![];
            for &b in bs {
                let mut ctx = Ctx { systems: &mut self.systems, config: &mut self.config, power: &self.power, retrobox_available: false, themes: &[], pads: &[], caps: Capabilities::default(), seed: 1 };
                all.extend(self.model.handle(b, &mut ctx));
            }
            all
        }
    }
    use Button::*;

    #[test]
    fn tabs_and_carousel_wrap() {
        let mut f = Fx::new();
        f.press(&[PageDown]);
        assert_eq!(f.model.tab, Tab::Gaming);
        f.press(&[Left]);
        assert_eq!(f.model.system_cursor, 2); // wraps around
        f.press(&[Right]);
        assert_eq!(f.model.system_cursor, 0);
        f.press(&[B]);
        assert_eq!(f.model.tab, Tab::Dashboard);
    }

    #[test]
    fn enter_system_launch_and_back() {
        let mut f = Fx::new();
        f.press(&[PageDown, Right, A]); // snes
        let g = f.model.games.as_ref().unwrap();
        assert_eq!(g.system, 1);
        assert_eq!(g.order, vec![1, 0]); // Mario, Zelda
        let fx = f.press(&[A]);
        assert_eq!(fx, vec![Effect::Launch { system: 1, game: 1 }]);
        f.press(&[B]);
        assert!(f.model.games.is_none());
        assert_eq!(f.model.system_cursor, 1);
    }

    #[test]
    fn left_right_switch_system_in_list_view() {
        let mut f = Fx::new();
        f.press(&[PageDown, A]);
        f.press(&[Right]);
        assert_eq!(f.model.games.as_ref().unwrap().system, 1);
        f.press(&[Left, Left]);
        assert_eq!(f.model.games.as_ref().unwrap().system, 2);
    }

    #[test]
    fn grid_moves_by_columns_and_clamps() {
        let mut f = Fx::new();
        f.config.systems.views.insert("nes".into(), ViewStyle::Grid);
        f.model.grid_cols = 2;
        f.press(&[PageDown, A, Down]);
        assert_eq!(f.model.games.as_ref().unwrap().cursor, 2);
        f.press(&[Down, Right]);
        assert_eq!(f.model.games.as_ref().unwrap().cursor, 2);
        f.press(&[Left]);
        assert_eq!(f.model.games.as_ref().unwrap().cursor, 1);
    }

    #[test]
    fn favorite_toggle_reorders_and_follows_game() {
        let mut f = Fx::new();
        f.press(&[PageDown, A, Down, Down]); // "Ba"
        let fx = f.long(X);
        assert!(matches!(fx.as_slice(), [Effect::SetFavorite { favorite: true, .. }]));
        let g = f.model.games.as_ref().unwrap();
        assert_eq!(g.cursor, 0); // favoritos primero
        assert!(f.systems[0].games[2].favorite);
    }

    #[test]
    fn options_menu_adds_the_game_to_a_list() {
        let mut f = Fx::new();
        f.press(&[PageDown, A, Down, Select, Down, Down, Down, Down, Down, A]);
        assert_eq!(f.model.menus.last().map(|m| m.kind), Some(MenuKind::AddToList));
        let fx = f.press(&[A]);
        assert_eq!(fx, vec![Effect::AddToList { name: collections::DEFAULT_LIST.into(), path: PathBuf::from("Ab") }]);
        assert!(f.model.menus.is_empty());
    }

    #[test]
    fn a_list_offers_removal_instead_of_adding() {
        let mut f = Fx::new();
        let mut list = system("custom-Best", &["Aa"]);
        list.collection = true;
        list.def = None;
        f.systems.push(list);
        f.model.system_cursor = 3;
        f.press(&[PageDown, A]);
        // A list offers removal instead of adding.
        let items = f.model.menu_items(
            MenuKind::GameOptions,
            &MenuEnv { config: &f.config, power: &[], retrobox: false, themes: &[], systems: &f.systems, pads: &[], caps: Capabilities::default() },
        );
        assert!(items.iter().any(|i| i.action == MenuAction::RemoveFromList));
        assert!(!items.iter().any(|i| matches!(i.action, MenuAction::Open(MenuKind::AddToList))));
    }

    #[test]
    fn favorite_in_a_list_marks_the_real_game_too() {
        let mut f = Fx::new();
        let mut list = system("custom-Best", &["Aa"]);
        list.collection = true;
        f.systems.push(list);
        f.model.system_cursor = 3;
        f.press(&[PageDown, A]);
        f.long(X);
        assert!(f.systems[3].games[0].favorite);
        assert!(f.systems[0].games[0].favorite, "the original game follows");
    }

    #[test]
    fn restore_returns_to_the_same_game_after_a_refresh() {
        let mut f = Fx::new();
        f.press(&[PageDown, A, Down, Down]);
        let place = f.model.place(&f.systems);
        // A new system appears before the current one and a game is added.
        f.systems.insert(0, system("32x", &["Doom"]));
        f.systems[1].games.insert(0, game("Aaa"));
        f.model.restore(place, &f.systems);
        let v = f.model.games.as_ref().unwrap();
        assert_eq!(v.system, 1);
        assert_eq!(f.systems[1].games[v.order[v.cursor]].name, "Ba");
    }

    #[test]
    fn game_question_needs_a_yes_and_blocks_other_buttons() {
        let mut f = Fx::new();
        f.model.ask_game("Kodi".into(), "Aa".into(), 0, 1);
        assert!(f.press(&[Down, Start]).is_empty());
        assert!(f.model.game_ask.is_some(), "other buttons do not dismiss it");
        assert!(f.press(&[B]).is_empty() && f.model.game_ask.is_none());
        f.model.ask_game("Kodi".into(), "Aa".into(), 0, 1);
        assert_eq!(f.press(&[A]), vec![Effect::ReplaceForGame { system: 0, game: 1 }]);
        assert!(f.model.game_ask.is_none());
    }

    #[test]
    fn holding_a_opens_the_game_menu_and_a_chooses() {
        let mut f = Fx::new();
        f.press(&[PageDown, A]);
        assert!(f.model.wants_hold(A) && f.model.wants_hold(X) && !f.model.wants_hold(B));
        assert!(f.long(A).is_empty());
        let menu = f.model.game_menu.as_ref().expect("menu is open");
        assert_eq!(menu.selected().map(|e| e.label.as_str()), Some("LAUNCH"));
        assert!(!f.model.wants_hold(A), "no holds while the menu is open");
        assert_eq!(f.press(&[A]), vec![Effect::Launch { system: 0, game: 0 }]);
        assert!(f.model.game_menu.is_none());
    }

    #[test]
    fn game_menu_toggles_favorite_and_closes_with_b() {
        let mut f = Fx::new();
        f.press(&[PageDown, A]);
        f.long(A);
        let fav = f.model.game_menu.as_ref().unwrap().entries().position(|e| e.action == GameAction::ToggleFavorite).unwrap();
        f.press(&vec![Down; fav]);
        assert!(matches!(f.press(&[A]).as_slice(), [Effect::SetFavorite { favorite: true, .. }]));
        assert!(f.systems[0].games.iter().any(|g| g.favorite));
        f.long(A);
        assert!(f.press(&[B]).is_empty() && f.model.game_menu.is_none());
    }

    #[test]
    fn x_and_y_held_follow_emulationstation() {
        let mut f = Fx::new();
        f.press(&[PageDown, A]);
        assert!(f.press(&[X, Y]).is_empty(), "short X and Y do nothing here yet");
        f.long(Y);
        assert_eq!(f.model.games.as_ref().unwrap().cursor, 1, "seed 1 → second game");
    }

    #[test]
    fn letter_jump_with_l2_r2() {
        let mut f = Fx::new();
        f.press(&[PageDown, A, R2]);
        assert_eq!(f.model.games.as_ref().unwrap().cursor, 2);
        f.press(&[L2]);
        assert_eq!(f.model.games.as_ref().unwrap().cursor, 0);
    }

    #[test]
    fn dock_and_power_confirmation() {
        let mut f = Fx::new();
        // Dashboard: go down past the tiles → dock
        f.press(&[Down, Down, Down]);
        assert!(matches!(f.model.focus, Focus::Dock(0)));
        f.press(&[Right, Right, Right, A]); // Power
        assert_eq!(f.model.menus.last().unwrap().kind, MenuKind::Power);
        f.press(&[Down, A]); // Shut down → confirmation
        assert!(matches!(f.model.menus.last().unwrap().kind, MenuKind::ConfirmPower(PowerAction::Shutdown)));
        f.press(&[Down, A]); // Cancelar
        assert!(matches!(f.model.menus.last().unwrap().kind, MenuKind::Power));
        f.press(&[A, A]);
        assert_eq!(f.model.menus.len(), 0);
    }

    #[test]
    fn power_effect_requires_confirmation_step() {
        let mut f = Fx::new();
        f.press(&[Start, Down, Down, Down, A]); // Apagar / reiniciar
        assert_eq!(f.model.menus.last().unwrap().kind, MenuKind::Power);
        let fx1 = f.press(&[A]);
        assert!(fx1.is_empty());
        let fx2 = f.press(&[A]);
        assert_eq!(fx2, vec![Effect::Power(PowerAction::Suspend)]);
    }

    #[test]
    fn options_menu_jumps_to_a_random_game() {
        let mut f = Fx::new();
        f.press(&[PageDown, A, Select, A]); // Select random game (seed 1)
        assert!(f.model.menus.is_empty());
        assert_eq!(f.model.games.as_ref().unwrap().cursor, 1);
    }

    #[test]
    fn hiding_a_system_saves_and_rescans() {
        let mut f = Fx::new();
        f.press(&[Start, Down, Down, A, Down, Down, A]); // Collections and game lists → Systems displayed
        assert_eq!(f.model.menus.last().map(|m| m.kind), Some(MenuKind::SystemsDisplayed));
        let fx = f.press(&[A]);
        assert_eq!(fx, vec![Effect::SaveConfig, Effect::Rescan]);
        assert_eq!(f.config.systems.hidden.len(), 1);
        f.press(&[A]);
        assert!(f.config.systems.hidden.is_empty());
    }

    #[test]
    fn view_style_cycles_per_system() {
        let mut f = Fx::new();
        f.press(&[PageDown, A, Select, Down, Down, Down, Down, A]); // options → gamelist view style
        assert_eq!(f.config.systems.views.get("nes"), Some(&ViewStyle::Grid));
        assert_eq!(f.config.systems.views.get("snes"), None);
    }

    #[test]
    fn system_sort_keeps_selection() {
        let mut f = Fx::new();
        f.press(&[PageDown, Right, Select, Down, A]); // by manufacturer
        assert_eq!(f.systems[f.model.system_cursor].id, "snes");
    }

    #[test]
    fn systems_grid_navigation() {
        let mut f = Fx::new();
        f.systems.extend((0..4).map(|i| system("gb", &[&format!("g{i}")])));
        f.model.systems_cols = 3; // 7 sistemas: filas 3+3+1
        f.press(&[PageDown, Right, Right, Right]);
        assert_eq!(f.model.system_cursor, 3);
        f.press(&[Down]);
        assert_eq!(f.model.system_cursor, 6);
        f.press(&[Up, Up]);
        assert_eq!(f.model.system_cursor, 0);
        f.press(&[Left]);
        assert_eq!(f.model.system_cursor, 0); // no wrap-around in grid
        f.press(&[Down, Down, Down]);
        assert_eq!(f.model.system_cursor, 6);
        f.press(&[Down]);
        assert!(matches!(f.model.focus, Focus::Dock(0)));
    }

    #[test]
    fn theme_cycles_through_available() {
        let mut f = Fx::new();
        let themes = vec![ThemeEntry { id: "light".into(), name: "Light".into() }, ThemeEntry { id: "dark".into(), name: "Dark".into() }];
        f.config.theme = "dark".into();
        let mut ctx = Ctx { systems: &mut f.systems, config: &mut f.config, power: &f.power, retrobox_available: false, themes: &themes, pads: &[], caps: Capabilities::default(), seed: 0 };
        f.model.handle(Button::Start, &mut ctx);
        f.model.handle(Button::A, &mut ctx); // Ajustes
        let fx = f.model.handle(Button::A, &mut ctx); // Tema
        assert_eq!(fx, vec![Effect::SaveConfig]);
        assert_eq!(ctx.config.theme, "light");
    }

    #[test]
    fn mouse_select_then_activate() {
        let mut f = Fx::new();
        f.press(&[PageDown]);
        let mut ctx = Ctx { systems: &mut f.systems, config: &mut f.config, power: &f.power, retrobox_available: false, themes: &[], pads: &[], caps: Capabilities::default(), seed: 0 };
        assert!(f.model.pointer(Hit::System(1), &mut ctx).is_empty());
        assert!(f.model.games.is_none());
        f.model.pointer(Hit::System(1), &mut ctx);
        assert!(f.model.games.is_some());
    }

    #[test]
    fn dock_apps_opens_the_card_and_a_launches_the_selected_app() {
        let mut f = Fx::new();
        f.model.app_names = vec!["Kodi".into(), "Mpv".into()];
        f.model.focus = Focus::Dock(0);
        f.press(&[A]);
        assert!(f.model.apps.is_some() && f.model.menus.is_empty());
        f.press(&[Down]); // list or grid, both have a next app
        f.model.apps_cols = 1;
        f.press(&[Down]);
        assert_eq!(f.press(&[A]), vec![Effect::LaunchApp(1)]);
        assert_eq!(f.press(&[X]), vec![Effect::SaveConfig]);
        assert_eq!(f.config.apps_view, AppsStyle::List);
        f.press(&[B]);
        assert!(f.model.apps.is_none());
    }

    #[test]
    fn replacing_an_open_app_needs_a_yes() {
        let mut f = Fx::new();
        f.model.app_names = vec!["Kodi".into(), "Mpv".into()];
        f.model.apps = Some(AppsView::default());
        f.model.ask_replace("Kodi".into(), 1);
        assert!(f.press(&[Down, B]).is_empty(), "No keeps both as they are");
        assert!(f.model.apps.as_ref().is_some_and(|v| v.ask.is_none()));
        f.model.ask_replace("Kodi".into(), 1);
        assert_eq!(f.press(&[A]), vec![Effect::ReplaceApp(1)]);
        assert!(f.model.apps.is_none());
    }
}

#[cfg(test)]
mod players_tests {
    use super::*;

    fn pads(n: u32) -> Vec<PadEntry> {
        (0..n).map(|i| PadEntry { instance: i, name: format!("Pad {i}"), status: PadStatus::Configured }).collect()
    }

    fn run(model: &mut Model, n: u32, buttons: &[Button]) -> Vec<Effect> {
        let (mut systems, mut config, p) = (Vec::new(), Config::default(), pads(n));
        let mut all = Vec::new();
        for b in buttons {
            let mut ctx = Ctx { systems: &mut systems, config: &mut config, power: &[], retrobox_available: false, themes: &[], pads: &p, caps: Capabilities::default(), seed: 0 };
            all.extend(model.handle(*b, &mut ctx));
        }
        all
    }

    fn open() -> Model {
        Model { players: Some(PlayersView::default()), ..Model::default() }
    }

    #[test]
    fn cursor_moves_in_a_grid_without_wrapping() {
        let mut m = open();
        run(&mut m, 6, &[Button::Right, Button::Right, Button::Right, Button::Right]);
        assert_eq!(m.players.unwrap().cursor, 3); // end of the first row
        run(&mut m, 6, &[Button::Down]);
        assert_eq!(m.players.unwrap().cursor, 3); // no card below slot 3
        run(&mut m, 6, &[Button::Left, Button::Left, Button::Left, Button::Down]);
        assert_eq!(m.players.unwrap().cursor, 4);
    }

    #[test]
    fn y_picks_up_and_neighbours_swap() {
        let mut m = open();
        let fx = run(&mut m, 3, &[Button::Y, Button::Right, Button::Right]);
        assert_eq!(fx, [Effect::SwapPlayers { a: 0, b: 1 }, Effect::SwapPlayers { a: 1, b: 2 }]);
        assert_eq!(m.players.unwrap().cursor, 2);
        run(&mut m, 3, &[Button::B]);
        assert!(!m.players.unwrap().grabbed, "B drops before closing");
        run(&mut m, 3, &[Button::B]);
        assert!(m.players.is_none());
    }

    #[test]
    fn a_remaps_the_selected_pad_or_drops_a_grabbed_one() {
        let mut m = open();
        let fx = run(&mut m, 3, &[Button::Right, Button::A]);
        assert_eq!(fx, [Effect::ConfigurePad(1)]);
        assert!(m.players.is_none());
        let mut m = open();
        let fx = run(&mut m, 3, &[Button::Y, Button::A]);
        assert!(fx.is_empty());
        assert!(!m.players.unwrap().grabbed);
    }

    #[test]
    fn x_configures_the_keyboard_even_without_pads() {
        let mut m = open();
        let fx = run(&mut m, 0, &[Button::X]);
        assert_eq!(fx, [Effect::ConfigureKeyboard]);
        assert!(m.players.is_none());
    }

    #[test]
    fn dragging_a_card_swaps_it_with_the_target() {
        let mut m = open();
        assert_eq!(m.drag_players(0, 2), [Effect::SwapPlayers { a: 0, b: 2 }]);
        assert_eq!(m.players.unwrap().cursor, 2);
        assert!(m.drag_players(1, 1).is_empty());
    }

    #[test]
    fn dock_controllers_opens_the_player_cards() {
        let mut m = Model { focus: Focus::Dock(1), ..Model::default() };
        run(&mut m, 2, &[Button::A]);
        assert!(m.players.is_some());
        assert!(m.menus.is_empty());
    }
}
