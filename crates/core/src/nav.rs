//! Modelo de navegación del launcher: una máquina de estados pura, controlada
//! solo con [`Button`]. La UI dibuja el estado y le entrega botones; no decide
//! nada. Estructura (como EmulationStation):
//!
//! * pestañas Dashboard / Gaming (L1/R1 en el nivel superior)
//! * Gaming: carrusel de sistemas → gamelist (básica, detallada o cuadrícula)
//! * dock inferior (Apps, Ajustes, Energía) al que se baja con ↓
//! * menús modales (Start = menú principal, Select = opciones) con pila

use crate::dashboard::{self, TileKind};
use crate::games::{self, GameSort};
use crate::scanner::sort_systems;
use crate::{Button, Config, PowerAction, SortKey, System, ViewStyle};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Dashboard,
    Gaming,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DockItem {
    Apps,
    Settings,
    Power,
}

impl DockItem {
    pub const ALL: [DockItem; 3] = [DockItem::Apps, DockItem::Settings, DockItem::Power];
    pub fn label(self) -> &'static str {
        match self {
            DockItem::Apps => "Aplicaciones",
            DockItem::Settings => "Ajustes",
            DockItem::Power => "Energía",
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
    Apps,
    Power,
    ConfirmPower(PowerAction),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MenuState {
    pub kind: MenuKind,
    pub cursor: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub enum MenuAction {
    Open(MenuKind),
    Back,
    Close,
    CycleViewStyle,
    CycleGameSort,
    ToggleFavoritesFirst,
    Rescan,
    CycleTheme,
    SetSystemSort(SortKey),
    ToggleRetrobox,
    Power(PowerAction),
    Nothing,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MenuItem {
    pub label: String,
    /// Valor actual para ajustes cíclicos (se muestra a la derecha).
    pub value: Option<String>,
    pub action: MenuAction,
}

impl MenuItem {
    fn new(label: impl Into<String>, action: MenuAction) -> Self {
        Self { label: label.into(), value: None, action }
    }
    fn with(label: impl Into<String>, value: impl Into<String>, action: MenuAction) -> Self {
        Self { label: label.into(), value: Some(value.into()), action }
    }
    /// ¿Se cambia también con ←/→?
    fn is_cycle(&self) -> bool {
        self.value.is_some()
    }
}

#[derive(Debug, Clone)]
pub struct GamesView {
    /// Índice del sistema en la biblioteca.
    pub system: usize,
    pub system_id: String,
    /// Posición dentro de `order`.
    pub cursor: usize,
    pub sort: GameSort,
    pub favorites_first: bool,
    pub order: Vec<usize>,
}

/// Objetivo de un clic/toque, calculado por el renderer (hit-testing).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    Tab(Tab),
    Tile(usize),
    System(usize),
    /// Posición en `GamesView::order`.
    Game(usize),
    Dock(usize),
    MenuItem(usize),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Effect {
    Launch { system: usize, game: usize },
    Power(PowerAction),
    Rescan,
    SaveConfig,
    SaveFavorites,
    Toast(String),
}

/// Tema disponible (id para la config, nombre para mostrar).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThemeEntry {
    pub id: String,
    pub name: String,
}

/// Datos de solo lectura para construir menús.
pub struct MenuEnv<'a> {
    pub config: &'a Config,
    pub power: &'a [PowerAction],
    pub retrobox: bool,
    pub themes: &'a [ThemeEntry],
}

/// Lo que el modelo necesita del exterior en cada pulsación.
pub struct Ctx<'a> {
    pub systems: &'a mut Vec<System>,
    pub config: &'a mut Config,
    pub power: &'a [PowerAction],
    pub retrobox_available: bool,
    pub themes: &'a [ThemeEntry],
    /// Semilla para "juego aleatorio" (X).
    pub seed: u64,
}

pub struct Model {
    pub tab: Tab,
    pub focus: Focus,
    pub tiles: Vec<TileKind>,
    pub tile_cursor: usize,
    pub system_cursor: usize,
    pub games: Option<GamesView>,
    pub menus: Vec<MenuState>,
    /// Columnas de la cuadrícula visible; la escribe el renderer cada frame
    /// para que ↑/↓ muevan una fila.
    pub grid_cols: usize,
    /// Columnas de la cuadrícula de sistemas; 0 = carrusel. También la escribe
    /// el renderer según el layout del tema.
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
        config.system_views.get(system_id).copied().unwrap_or(config.gamelist_view)
    }

    pub fn selected_game_index(&self) -> Option<(usize, usize)> {
        let g = self.games.as_ref()?;
        g.order.get(g.cursor).map(|&i| (g.system, i))
    }

    /// Tras reescanear la biblioteca los índices dejan de ser válidos.
    pub fn reset_after_rescan(&mut self) {
        self.games = None;
        self.system_cursor = 0;
        self.menus.clear();
    }

    // ------------------------------------------------------------ entrada

    pub fn handle(&mut self, b: Button, ctx: &mut Ctx) -> Vec<Effect> {
        let mut fx = Vec::new();
        if !self.menus.is_empty() {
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

    /// Ratón / táctil. Seleccionar un elemento ya seleccionado lo activa.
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
        };
        if activate { self.handle(Button::A, ctx) } else { vec![] }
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
            Button::A => {
                if self.tiles.get(self.tile_cursor) == Some(&TileKind::Library) {
                    self.tab = Tab::Gaming;
                }
            }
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
                    DockItem::Apps => MenuKind::Apps,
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
            Button::X => {
                view.cursor = (ctx.seed as usize) % len;
            }
            Button::Y => {
                if let Some(&g) = view.order.get(cur) {
                    let sys = &mut ctx.systems[sys_idx];
                    sys.games[g].favorite = !sys.games[g].favorite;
                    view.order = games::order(sys, view.sort, view.favorites_first);
                    view.cursor = view.order.iter().position(|&i| i == g).unwrap_or(0);
                    fx.push(Effect::SaveFavorites);
                }
            }
            Button::Select => self.menus.push(MenuState { kind: MenuKind::GameOptions, cursor: 0 }),
            _ => {}
        }
    }

    // -------------------------------------------------------------- menús

    pub fn menu_title(kind: MenuKind) -> String {
        match kind {
            MenuKind::Main => "MENÚ PRINCIPAL".into(),
            MenuKind::GameOptions => "OPCIONES".into(),
            MenuKind::Settings => "AJUSTES".into(),
            MenuKind::SystemSort => "ORDENAR SISTEMAS".into(),
            MenuKind::Apps => "APLICACIONES".into(),
            MenuKind::Power => "ENERGÍA".into(),
            MenuKind::ConfirmPower(a) => format!("¿{}?", a.label().to_uppercase()),
        }
    }

    pub fn menu_items(&self, kind: MenuKind, env: &MenuEnv) -> Vec<MenuItem> {
        use MenuAction::*;
        let (config, power, retrobox) = (env.config, env.power, env.retrobox);
        match kind {
            MenuKind::Main => vec![
                MenuItem::new("Ajustes", Open(MenuKind::Settings)),
                MenuItem::new("Aplicaciones", Open(MenuKind::Apps)),
                MenuItem::new("Actualizar listas de juegos", Rescan),
                MenuItem::new("Apagar / reiniciar", Open(MenuKind::Power)),
                MenuItem::new("Cerrar", Close),
            ],
            MenuKind::Settings => {
                let theme_name = env.themes.iter().find(|t| t.id == config.theme).map_or(config.theme.as_str(), |t| t.name.as_str());
                let mut v = vec![MenuItem::with("Tema", theme_name, CycleTheme)];
                v.push(MenuItem::with(
                    "Estilo de vista por defecto",
                    config.gamelist_view.label(),
                    CycleViewStyle,
                ));
                if retrobox {
                    v.push(MenuItem::with(
                        "Integración Retrobox (reiniciar)",
                        if config.retrobox_integration { "Sí" } else { "No" },
                        ToggleRetrobox,
                    ));
                }
                v.push(MenuItem::new("Red, Bluetooth, mandos, pantalla, audio… (pendiente)", Nothing));
                v
            }
            MenuKind::GameOptions => {
                let g = self.games.as_ref();
                vec![
                    MenuItem::with(
                        "Estilo de vista (este sistema)",
                        g.map_or(config.gamelist_view, |g| Model::view_style(config, &g.system_id)).label(),
                        CycleViewStyle,
                    ),
                    MenuItem::with("Ordenar por", g.map_or("", |g| g.sort.label()), CycleGameSort),
                    MenuItem::with(
                        "Favoritos primero",
                        if g.is_none_or(|g| g.favorites_first) { "Sí" } else { "No" },
                        ToggleFavoritesFirst,
                    ),
                    MenuItem::new("Actualizar listas de juegos", Rescan),
                ]
            }
            MenuKind::SystemSort => SortKey::ALL
                .iter()
                .map(|k| MenuItem::new(k.label(), SetSystemSort(*k)))
                .collect(),
            MenuKind::Apps => vec![MenuItem::new("(pendiente: aplicaciones .desktop / Android)", Nothing)],
            MenuKind::Power => power.iter().map(|a| MenuItem::new(a.label(), Open(MenuKind::ConfirmPower(*a)))).collect(),
            MenuKind::ConfirmPower(a) => vec![
                MenuItem::new(format!("Sí, {}", a.label().to_lowercase()), Power(a)),
                MenuItem::new("Cancelar", Back),
            ],
        }
    }

    fn handle_menu(&mut self, b: Button, ctx: &mut Ctx, fx: &mut Vec<Effect>) {
        let Some(top) = self.menus.last().copied() else { return };
        let env = MenuEnv { config: ctx.config, power: ctx.power, retrobox: ctx.retrobox_available, themes: ctx.themes };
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

    fn apply(&mut self, action: MenuAction, ctx: &mut Ctx, fx: &mut Vec<Effect>) {
        match action {
            MenuAction::Open(kind) => self.menus.push(MenuState { kind, cursor: 0 }),
            MenuAction::Back => {
                self.menus.pop();
            }
            MenuAction::Close => self.menus.clear(),
            MenuAction::Nothing => {}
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
                    ctx.config.system_views.insert(id, next);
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
        Game { name: n.into(), path: PathBuf::from(n), image: None, thumbnail: None, marquee: None, favorite: false, meta: None }
    }
    fn system(id: &str, names: &[&str]) -> System {
        System { id: id.into(), fullname: id.into(), def: crate::systems::lookup(id), path: PathBuf::new(), games: names.iter().map(|n| game(n)).collect() }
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
        fn press(&mut self, bs: &[Button]) -> Vec<Effect> {
            let mut all = vec![];
            for &b in bs {
                let mut ctx = Ctx { systems: &mut self.systems, config: &mut self.config, power: &self.power, retrobox_available: false, themes: &[], seed: 1 };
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
        assert_eq!(f.model.system_cursor, 2); // da la vuelta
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
        f.config.system_views.insert("nes".into(), ViewStyle::Grid);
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
        let fx = f.press(&[Y]);
        assert_eq!(fx, vec![Effect::SaveFavorites]);
        let g = f.model.games.as_ref().unwrap();
        assert_eq!(g.cursor, 0); // favoritos primero
        assert!(f.systems[0].games[2].favorite);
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
        // Dashboard: bajar hasta salir de los tiles → dock
        f.press(&[Down, Down, Down]);
        assert!(matches!(f.model.focus, Focus::Dock(0)));
        f.press(&[Right, Right, A]); // Energía
        assert_eq!(f.model.menus.last().unwrap().kind, MenuKind::Power);
        f.press(&[Down, A]); // Apagar → confirmación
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
    fn view_style_cycles_per_system() {
        let mut f = Fx::new();
        f.press(&[PageDown, A, Select, A]); // opciones → cambiar estilo
        assert_eq!(f.config.system_views.get("nes"), Some(&ViewStyle::Grid));
        assert_eq!(f.config.system_views.get("snes"), None);
    }

    #[test]
    fn system_sort_keeps_selection() {
        let mut f = Fx::new();
        f.press(&[PageDown, Right, Select, Down, A]); // por fabricante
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
        assert_eq!(f.model.system_cursor, 0); // sin vuelta en cuadrícula
        f.press(&[Down, Down, Down]);
        assert_eq!(f.model.system_cursor, 6);
        f.press(&[Down]);
        assert!(matches!(f.model.focus, Focus::Dock(0)));
    }

    #[test]
    fn theme_cycles_through_available() {
        let mut f = Fx::new();
        let themes = vec![ThemeEntry { id: "light".into(), name: "Claro".into() }, ThemeEntry { id: "dark".into(), name: "Oscuro".into() }];
        f.config.theme = "dark".into();
        let mut ctx = Ctx { systems: &mut f.systems, config: &mut f.config, power: &f.power, retrobox_available: false, themes: &themes, seed: 0 };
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
        let mut ctx = Ctx { systems: &mut f.systems, config: &mut f.config, power: &f.power, retrobox_available: false, themes: &[], seed: 0 };
        assert!(f.model.pointer(Hit::System(1), &mut ctx).is_empty());
        assert!(f.model.games.is_none());
        f.model.pointer(Hit::System(1), &mut ctx);
        assert!(f.model.games.is_some());
    }
}
