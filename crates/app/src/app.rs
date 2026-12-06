//! Bucle principal SDL2: entrada → modelo (`core::nav`) → efectos → dibujo.

use crate::gfx::Gfx;
use crate::input::{Input, Pads};
use crate::ui::{Ui, View};
use retrolaunch_core::favorites;
use retrolaunch_core::nav::{Ctx, Effect, Model, ThemeEntry};
use retrolaunch_core::platform::Platform;
use retrolaunch_core::scanner::sort_systems;
use retrolaunch_core::{scan_roms, Button, Config, SortKey, System};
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
}

impl State {
    fn rescan(&mut self) {
        let (tx, rx) = channel();
        let dir = self.config.roms_dir.clone();
        // En discos lentos (NTFS/FUSE) el escaneo no debe congelar la UI.
        std::thread::spawn(move || {
            let _ = tx.send(scan_roms(&dir));
        });
        self.scan_rx = Some(rx);
    }

    fn poll_scan(&mut self) {
        let Some(rx) = &self.scan_rx else { return };
        let Ok(result) = rx.try_recv() else { return };
        self.scan_rx = None;
        match result {
            Ok(mut s) => {
                s.retain(|x| !x.games.is_empty());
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
        let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64);
        let mut ctx = Ctx { systems: &mut self.systems, config: &mut self.config, power: &power, retrobox_available: self.platform.retrobox_available(), themes: &self.theme_list, seed };
        let fx = self.model.handle(b, &mut ctx);
        self.apply(fx);
    }

    fn click(&mut self, hit: retrolaunch_core::nav::Hit) {
        let power = self.platform.power_actions();
        let mut ctx = Ctx { systems: &mut self.systems, config: &mut self.config, power: &power, retrobox_available: self.platform.retrobox_available(), themes: &self.theme_list, seed: 0 };
        let fx = self.model.pointer(hit, &mut ctx);
        self.apply(fx);
    }

    fn apply(&mut self, effects: Vec<Effect>) {
        for e in effects {
            match e {
                Effect::Launch { system, game } => {
                    let name = self.systems[system].games[game].name.clone();
                    // TODO: pipeline de lanzamiento (emulatorlauncher, variables %…% de mandos).
                    self.toast(format!("Lanzar «{name}» ({}) — aún no implementado", self.systems[system].id));
                }
                Effect::Power(a) => {
                    if let Err(err) = self.platform.run_power(a) {
                        self.toast(format!("Error de energía: {err}"));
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
        Err(e) => (themes.load("dark").expect("tema incluido"), Some(format!("Tema «{id}»: {e}"))),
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
    for arg in std::env::args().skip(1) {
        if arg == "--fullscreen" {
            fullscreen = true;
        } else {
            config.roms_dir = arg.into();
        }
    }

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
    let mut pads = Pads::new(sdl.game_controller()?, Some(&dirs.config.join("gamecontrollerdb.txt")));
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
                Input::Button(b) if !loading => st.press(b),
                Input::Click(p) if !loading => {
                    // Coordenadas SDL (puntos) → píxeles físicos (alta densidad).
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
        let view = View {
            systems: &st.systems,
            config: &st.config,
            power: &power,
            retrobox: st.platform.retrobox_available(),
            themes: &st.theme_list,
            loading,
            error: st.scan_error.as_deref(),
            toast: st.toast.as_ref().map(|(t, _)| t.as_str()),
            pad: pads.name.as_deref(),
        };
        ui.draw(&mut gfx, &mut st.model, &view, dt);
        gfx.canvas.present();
    }
    Ok(())
}
