//! Bucle principal SDL2: entrada → modelo (`core::nav`) → efectos → dibujo.

use crate::gfx::Gfx;
use crate::input::{Input, Pads};
use crate::ui::{Ui, View};
use retrolaunch_core::favorites;
use retrolaunch_core::nav::{Ctx, Effect, Model, ThemeEntry};
use retrolaunch_core::platform::Platform;
use retrolaunch_core::scanner::sort_systems;
use retrolaunch_core::launch::{self, PadInfo};
use retrolaunch_core::retrobox::{self, Install};
use retrolaunch_core::systems::SystemCatalog;
use retrolaunch_core::{scan_roms, Button, Config, SortKey, System};
use std::sync::Arc;
use retrolaunch_platform::CurrentPlatform;
use retrolaunch_theme::{Theme, Themes};
use std::sync::mpsc::{channel, Receiver};
use std::time::{Duration, Instant};

const FONT_REGULAR: &[u8] = include_bytes!("../assets/fonts/NotoSans-Medium.ttf");
const FONT_BOLD: &[u8] = include_bytes!("../assets/fonts/NotoSans-Bold.ttf");

struct State {
    platform: CurrentPlatform,
    config: Config,
    config_path: std::path::PathBuf,
    favorites_path: std::path::PathBuf,
    themes: Themes,
    theme_list: Vec<ThemeEntry>,
    systems: Vec<System>,
    scan_error: Option<String>,
    scan_rx: Option<Receiver<std::io::Result<Vec<System>>>>,
    model: Model,
    toast: Option<(String, Instant)>,
    theme_dirty: bool,
    /// Active Retrobox installation (integration enabled and found).
    install: Option<Install>,
    catalog: Arc<SystemCatalog>,
    ignored: Vec<String>,
    pad_infos: Vec<PadInfo>,
    running: Option<crate::launcher::Running>,
    runtime_dir: std::path::PathBuf,
    /// Window has input focus; when lost the launcher dims to black and ignores input.
    focused: bool,
    /// Ask the loop to bring the window back to the front (a game just ended).
    raise: bool,
    /// 0 = fully visible, 1 = fully black (animated).
    dim: f32,
}

impl State {
    fn retrobox_active(&self) -> bool {
        self.install.is_some()
    }

    fn start_launch(&mut self, system: usize, game: usize) {
        if self.running.is_some() {
            self.toast("A game is already running".to_string());
            return;
        }
        let (sys, g) = (&self.systems[system], &self.systems[system].games[game]);
        let spec = if let Some(inst) = &self.install {
            let info_path = self.runtime_dir.join("game.xml");
            if let Err(e) = std::fs::write(&info_path, launch::game_info_xml(sys, g)) {
                eprintln!("could not write {}: {e}", info_path.display());
            }
            let choice = launch::resolve_choice(&self.config.emulator_overrides, &sys.id, &g.path);
            let pads = crate::launcher::with_device_paths(self.pad_infos.clone());
            Some(launch::retrobox_command(&inst.launcher(), &sys.id, &g.path, choice.as_ref(), &pads, &info_path))
        } else {
            self.config.launch_command.as_deref().and_then(|t| launch::template_command(t, &sys.id, &g.path))
        };
        let name = g.name.clone();
        match spec {
            Some(spec) => {
                let log = self.runtime_dir.join("launch.log");
                self.running = Some(crate::launcher::spawn(name, spec, log));
            }
            None => self.toast(format!("Cannot launch «{name}»: enable Retrobox or set launch_command")),
        }
    }

    fn poll_running(&mut self) {
        let Some(r) = &self.running else { return };
        let Ok(outcome) = r.rx.try_recv() else { return };
        let name = r.name.clone();
        self.running = None;
        self.raise = true;
        match outcome {
            crate::launcher::Outcome::Finished => {}
            crate::launcher::Outcome::Failed(why) => {
                let log = self.runtime_dir.join("launch.log");
                self.toast(format!("«{name}» failed ({why}); see {}", log.display()));
            }
        }
    }

    fn rescan(&mut self) {
        let (tx, rx) = channel();
        let dir = self.config.roms_dir.clone();
        let catalog = Arc::clone(&self.catalog);
        // On slow disks (NTFS/FUSE) scanning must not freeze the UI.
        std::thread::spawn(move || {
            let _ = tx.send(scan_roms(&dir, &catalog));
        });
        self.scan_rx = Some(rx);
    }

    fn poll_scan(&mut self) {
        let Some(rx) = &self.scan_rx else { return };
        let Ok(result) = rx.try_recv() else { return };
        self.scan_rx = None;
        match result {
            Ok(mut s) => {
                s.retain(|x| !x.games.is_empty() && !self.ignored.contains(&x.id));
                favorites::apply(&mut s, &favorites::load(&self.favorites_path));
                sort_systems(&mut s, SortKey::Name);
                self.systems = s;
                self.scan_error = None;
            }
            Err(e) => {
                self.systems.clear();
                self.scan_error = Some(format!("{}: {e}", self.config.roms_dir.display()));
            }
        }
        self.model.reset_after_rescan();
    }

    fn toast(&mut self, t: impl Into<String>) {
        self.toast = Some((t.into(), Instant::now()));
    }

    fn press(&mut self, b: Button) {
        let power = self.platform.power_actions();
        let active = self.retrobox_active();
        let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64);
        let mut ctx = Ctx { systems: &mut self.systems, config: &mut self.config, power: &power, retrobox_available: active, themes: &self.theme_list, seed };
        let fx = self.model.handle(b, &mut ctx);
        self.apply(fx);
    }

    fn click(&mut self, hit: retrolaunch_core::nav::Hit) {
        let power = self.platform.power_actions();
        let active = self.retrobox_active();
        let mut ctx = Ctx { systems: &mut self.systems, config: &mut self.config, power: &power, retrobox_available: active, themes: &self.theme_list, seed: 0 };
        let fx = self.model.pointer(hit, &mut ctx);
        self.apply(fx);
    }

    fn apply(&mut self, effects: Vec<Effect>) {
        for e in effects {
            match e {
                Effect::Launch { system, game } => {
                    self.start_launch(system, game);
                }
                Effect::Power(a) => {
                    if let Err(err) = self.platform.run_power(a) {
                        self.toast(format!("Power error: {err}"));
                    }
                }
                Effect::Rescan => self.rescan(),
                Effect::SaveConfig => {
                    self.theme_dirty = true;
                    let _ = self.config.save(&self.config_path);
                }
                Effect::SaveFavorites => {
                    let _ = favorites::save(&self.favorites_path, &favorites::collect(&self.systems));
                }
                Effect::Toast(t) => self.toast(t),
            }
        }
    }
}

fn load_theme(themes: &Themes, id: &str) -> (Theme, Option<String>) {
    match themes.load(id) {
        Ok(t) => (t, None),
        Err(e) => (themes.load("dark").expect("builtin theme"), Some(format!("Theme «{id}»: {e}"))),
    }
}

fn font_bytes(theme: &Theme, rel: &str, fallback: &'static [u8]) -> Vec<u8> {
    if rel.is_empty() || rel == "builtin" {
        return fallback.to_vec();
    }
    retrolaunch_theme::asset_path(theme, rel).and_then(|p| std::fs::read(p).ok()).unwrap_or_else(|| fallback.to_vec())
}

pub fn run() -> Result<(), String> {
    let platform = CurrentPlatform;
    let dirs = platform.dirs();
    let config_path = dirs.config.join("config.toml");
    let mut config = Config::load_or_create(&config_path);
    let mut fullscreen = false;
    let mut roms_from_cli = false;
    for arg in std::env::args().skip(1) {
        if arg == "--fullscreen" {
            fullscreen = true;
        } else {
            config.roms_dir = arg.into();
            roms_from_cli = true;
        }
    }
    // Retrobox integration (changes need a restart): its catalog, roms_dir and hidden systems.
    let retrobox_user = dirs.config.parent().map(|p| p.join("retrobox")).unwrap_or_default();
    let (install, catalog, ignored) = match Install::discover().filter(|_| config.retrobox_integration && platform.retrobox_available()) {
        Some(inst) => {
            let ini = retrobox::Ini::load(std::path::Path::new("/etc/retrobox"), &retrobox_user);
            if !roms_from_cli {
                if let Some(d) = ini.roms_dir() {
                    config.roms_dir = d;
                }
            }
            let layers = [inst.systems_dir(), "/etc/retrobox/systems".into(), retrobox_user.join("systems")];
            let mut cat = retrobox::load_catalog(&layers);
            if cat.is_empty() {
                cat = SystemCatalog::builtin();
            }
            (Some(inst), cat, ini.ignored_systems())
        }
        None => (None, SystemCatalog::builtin(), Vec::new()),
    };
    let runtime_dir = std::env::var_os("XDG_RUNTIME_DIR").map(std::path::PathBuf::from).unwrap_or_else(std::env::temp_dir).join("retrolaunch");
    let _ = std::fs::create_dir_all(&runtime_dir);

    let sdl = sdl2::init()?;
    let video = sdl.video()?;
    sdl2::hint::set("SDL_RENDER_SCALE_QUALITY", "1");
    sdl2::hint::set("SDL_JOYSTICK_ALLOW_BACKGROUND_EVENTS", "1");
    let mut wb = video.window("RetroLaunch", 1280, 720);
    wb.position_centered().resizable().allow_highdpi();
    if fullscreen {
        wb.fullscreen_desktop();
    }
    let window = wb.build().map_err(|e| e.to_string())?;
    let canvas = window.into_canvas().present_vsync().accelerated().build().map_err(|e| e.to_string())?;

    let themes = Themes::new(Some(dirs.config.join("themes")));
    let theme_list: Vec<ThemeEntry> = themes.list().into_iter().map(|t| ThemeEntry { id: t.id, name: t.name }).collect();
    let (theme, err) = load_theme(&themes, &config.theme);
    let mut gfx = Gfx::new(canvas, font_bytes(&theme, &theme.fonts.regular, FONT_REGULAR), font_bytes(&theme, &theme.fonts.bold, FONT_BOLD))?;
    let mut ui = Ui::new(theme);
    let mut pads = Pads::new(sdl.game_controller()?, sdl.joystick()?, Some(&dirs.config.join("gamecontrollerdb.txt")));
    let mut events = sdl.event_pump()?;

    let mut st = State {
        favorites_path: dirs.data.join("favorites.txt"),
        platform,
        config,
        config_path,
        themes,
        theme_list,
        systems: vec![],
        scan_error: None,
        scan_rx: None,
        model: Model::default(),
        toast: None,
        theme_dirty: true,
        install,
        catalog: Arc::new(catalog),
        ignored,
        pad_infos: Vec::new(),
        running: None,
        runtime_dir,
        focused: true,
        raise: false,
        dim: 0.0,
    };
    if let Some(e) = err {
        st.toast(e);
    }
    st.rescan();

    #[cfg(debug_assertions)]
    let mut script = crate::devhook::Script::from_env();
    let mut last = Instant::now();

    'main: loop {
        let mut inputs: Vec<Input> = Vec::new();
        for e in events.poll_iter() {
            pads.handle(&e, &mut inputs);
        }
        pads.repeats(&mut inputs);
        st.poll_scan();
        st.poll_running();
        st.pad_infos = pads.pad_infos();
        let loading = st.scan_rx.is_some();

        #[cfg(debug_assertions)]
        if let Some(sc) = script.as_mut() {
            match sc.tick(!loading && !st.systems.is_empty(), gfx.images_pending()) {
                Some(crate::devhook::Out::Press(b)) => inputs.push(Input::Button(b)),
                Some(crate::devhook::Out::Shot(p)) => gfx.screenshot(&p),
                Some(crate::devhook::Out::Quit) => break 'main,
                None => {}
            }
        }

        for i in inputs {
            match i {
                Input::Quit => break 'main,
                Input::ToggleFullscreen => {
                    use sdl2::video::FullscreenType;
                    let w = gfx.canvas.window_mut();
                    let next = if w.fullscreen_state() == FullscreenType::Off { FullscreenType::Desktop } else { FullscreenType::Off };
                    let _ = w.set_fullscreen(next);
                }
                Input::Resized => st.theme_dirty = true,
                Input::Focus(f) => {
                    st.focused = f;
                    if f {
                        // Drop stale presses made while another window had focus.
                        continue;
                    }
                }
                Input::Button(_) | Input::Click(_) if !st.focused => {}
                Input::Button(b) if !loading => st.press(b),
                Input::Click(p) if !loading => {
                    // SDL coordinates (points) → physical pixels (high DPI).
                    let (ww, _) = gfx.canvas.window().size();
                    let (pw, _) = gfx.size();
                    let s = pw as f32 / ww.max(1) as f32;
                    let p = crate::geom::pt(p.x * s, p.y * s);
                    if let Some(h) = ui.hits.iter().rev().find(|(r, _)| r.contains(p)).map(|(_, h)| *h) {
                        st.click(h);
                    }
                }
                _ => {}
            }
        }
        if std::mem::take(&mut st.raise) {
            gfx.canvas.window_mut().raise();
        }
        if st.toast.as_ref().is_some_and(|(_, t)| t.elapsed() > Duration::from_secs(3)) {
            st.toast = None;
        }

        if st.theme_dirty {
            st.theme_dirty = false;
            if ui.theme.id != st.config.theme {
                let (t, err) = load_theme(&st.themes, &st.config.theme);
                gfx.set_fonts(font_bytes(&t, &t.fonts.regular, FONT_REGULAR), font_bytes(&t, &t.fonts.bold, FONT_BOLD));
                ui.theme = t;
                if let Some(e) = err {
                    st.toast(e);
                }
            }
            let k = (gfx.size().1 as f32 / 720.0).clamp(0.6, 3.0);
            let c = &ui.theme.colors;
            let (bg, top, bottom, pat) = (ui.theme.background.clone(), c.bg_top, c.bg_bottom, c.pattern);
            gfx.build_background(&bg, top, bottom, pat, k, st.config.wallpaper.as_deref());
        }

        let now = Instant::now();
        let dt = (now - last).as_secs_f32().min(0.1);
        last = now;
        gfx.begin_frame();
        let power = st.platform.power_actions();
        let playing = st.running.as_ref().map(|r| format!("Playing «{}»…", r.name));
        let view = View {
            systems: &st.systems,
            config: &st.config,
            power: &power,
            retrobox: st.retrobox_active(),
            themes: &st.theme_list,
            loading,
            error: st.scan_error.as_deref(),
            toast: playing.as_deref().or_else(|| st.toast.as_ref().map(|(t, _)| t.as_str())),
            pad: pads.name.as_deref(),
        };
        ui.draw(&mut gfx, &mut st.model, &view, dt);
        let target = if st.focused { 0.0 } else { 1.0 };
        st.dim += (target - st.dim) * (1.0 - (-14.0 * dt).exp());
        if st.dim > 0.01 {
            let (w, h) = gfx.size();
            gfx.fill_rrect(crate::geom::Rect::new(0.0, 0.0, w as f32, h as f32), 0.0, retrolaunch_theme::Color::rgba(0, 0, 0, (st.dim * 255.0) as u8));
        }
        gfx.canvas.present();
    }
    Ok(())
}
