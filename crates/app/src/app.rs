//! Bucle principal SDL2: entrada → modelo (`core::nav`) → efectos → dibujo.

use crate::gfx::Gfx;
use crate::input::{Input, Pads};
use crate::ui::overlay::Overlay;
use crate::ui::{Ui, View};
use retrolaunch_core::inputcfg::{DeviceId, DeviceKind, InputConfigs};
use retrolaunch_core::mapper::{Detect, Mapper};
use retrolaunch_core::nav::{PadEntry, PadStatus};
use retrolaunch_core::collections;
use retrolaunch_core::msgbox::{MsgBox, MsgIcon};
use retrolaunch_core::{gamelist_edit, plays};
use retrolaunch_core::nav::{Ctx, Effect, Model, ThemeEntry};
use retrolaunch_core::platform::Platform;
use retrolaunch_core::launch::{self, PadInfo};
use retrolaunch_core::retrobox::{self, Install};
use retrolaunch_core::systems::SystemCatalog;
use retrolaunch_core::{Button, Config, System};
use std::sync::Arc;
use retrolaunch_platform::CurrentPlatform;
use retrolaunch_theme::{Theme, Themes};
use retrolaunch_core::apps::AppEntry;
use retrolaunch_core::features::{self, FeatureCatalog, Locations};
use retrolaunch_core::featuresview::{self, FeaturesView};
use retrolaunch_core::nav::FeatureTarget;
use retrolaunch_core::game_settings::{self, Scope};
use retrolaunch_core::services::windows::{self, Decision};
use retrolaunch_core::services::{Capabilities, Domain, NetState, Reply, Request, Window};
use retrolaunch_core::status::Battery;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};

/// How often the library folders are checked for changes.
/// How long a button is held to count as a long press (EmulationStation's `HOLD_TIME`).
const HOLD: Duration = Duration::from_millis(500);


/// How often the top bar re-reads the battery and the network.
const STATUS_EVERY: Duration = Duration::from_secs(10);

/// How long to wait for a window to close before giving up.
const CLOSE_WAIT: Duration = Duration::from_secs(6);

const FONT_REGULAR: &[u8] = include_bytes!("../assets/fonts/NotoSans-Medium.ttf");
const FONT_BOLD: &[u8] = include_bytes!("../assets/fonts/NotoSans-Bold.ttf");

struct State {
    platform: CurrentPlatform,
    config: Config,
    /// The configuration as last read or saved (drop-ins and runtime overrides included).
    config_loaded: Config,
    config_path: std::path::PathBuf,
    systems_path: std::path::PathBuf,
    /// Custom lists (`custom-<name>.cfg`) and where they live.
    lists: collections::Lists,
    collections_dir: std::path::PathBuf,
    retrobox_on: bool,
    themes: Themes,
    theme_list: Vec<ThemeEntry>,
    systems: Vec<System>,
    scan_error: Option<String>,
    scan_rx: Option<Receiver<std::io::Result<Vec<System>>>>,
    /// Where the user was when a refresh started, to put them back.
    scan_place: Option<retrolaunch_core::nav::Place>,
    /// A refresh the user did not ask for (files changed on disk): no loading screen.
    scan_quiet: bool,
    /// Fingerprint of the library at the last scan and the poll in flight.
    model: Model,
    notices: retrolaunch_core::notify::Notices,
    /// Mouse position in pixels (while inside the window) and whether the button is down.
    hover: Option<crate::geom::Pt>,
    /// Result of a keyboard layout change running in the background: `(layout, variant)` or why not.
    kb_rx: Option<Receiver<Result<(String, String), String>>>,
    /// A scrape in progress: its events, the notice that shows it and the game.
    scrape: Option<(Receiver<crate::scraper::Event>, std::path::PathBuf)>,
    scrape_queue: std::collections::VecDeque<std::path::PathBuf>,
    scrape_notice: Option<retrolaunch_core::notify::NoticeId>,
    /// Systems whose folder is not `<roms_dir>/<id>` (Retrobox's `path`), with that folder.
    elsewhere: Vec<(String, std::path::PathBuf)>,
    scrape_total: usize,
    scrape_done: usize,
    scrape_failed: usize,
    pressed: bool,
    theme_dirty: bool,
    /// Active Retrobox installation (integration enabled and found).
    install: Option<Install>,
    catalog: Arc<SystemCatalog>,
    ignored: Vec<String>,
    /// What the open features page is for, to rebuild it when the emulator changes.
    features_target: Option<FeatureTarget>,
    /// Games of hidden systems that still feed the collections.
    extra: Vec<retrolaunch_core::Game>,
    /// The launcher has shown its first library (the start-on setting applies once).
    started: bool,
    pad_infos: Vec<PadInfo>,
    running: Option<crate::launcher::Running>,
    /// Name of the game being started: a popup stands in until the window loses focus.
    launching: Option<String>,
    runtime_dir: std::path::PathBuf,
    /// Window has input focus; when lost the launcher dims to black and ignores input.
    focused: bool,
    /// Ask the loop to bring the window back to the front (a game just ended).
    raise: bool,
    /// 0 = fully visible, 1 = fully black (animated).
    dim: f32,
    /// Mapping popup/screen currently on top of everything.
    overlay: Option<Overlay>,
    /// `es_input.cfg` location (Retrobox's own file when integrated).
    input_cfg_path: std::path::PathBuf,
    pad_entries: Vec<PadEntry>,
    /// Mapping requested from the menu: `Some(instance)` for a joystick, `None` for the keyboard.
    want_config: Option<Option<u32>>,
    /// Player swaps requested by the Players screen, applied on the main loop.
    swaps: Vec<(usize, usize)>,
    /// Pad whose HOTKEY was pressed on the Players screen, and when.
    identify: Option<(u32, Instant)>,
    /// Settings services (network, Bluetooth, audio, display) run on one worker
    /// thread, which also detects them at startup.
    caps: Capabilities,
    caps_rx: Option<Receiver<Capabilities>>,
    req_tx: Sender<Request>,
    reply_rx: Receiver<Reply>,
    /// A Players card being pressed or dragged with the mouse or a finger.
    drag: Option<Drag>,
    /// Top-bar status, refreshed every few seconds.
    net_status: Option<NetState>,
    net_pending: bool,
    battery: Option<Battery>,
    status_at: Option<Instant>,
    /// Installed desktop applications (Applications card), in card order.
    apps: Vec<AppEntry>,
    /// Id of the app the launcher started last.
    launched_app: Option<String>,
    /// Spawned app processes, reaped when they exit.
    app_children: Vec<std::process::Child>,
    app_flow: AppFlow,
    /// A button held on the game list: (button, since when). Short or long is decided on release or after `HOLD`.
    hold: Option<(Button, Instant)>,
    /// A button whose long press already acted: its key repeats and release are ignored until it is let go.
    spent: Option<Button>,
    viewer: Option<crate::viewer::Viewer>,
    /// Feature definitions (Retrobox's `emulator_options`), shader/decoration sets and where values are stored.
    features: FeatureCatalog,
    feature_locations: Locations,
    feature_store: std::path::PathBuf,
}

/// Where an application request stands while the window list is being read.
/// What an application switch ends by starting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Target {
    App(usize),
    Game { system: usize, game: usize },
}

enum AppFlow {
    Idle,
    /// Waiting for the window list to decide between start / bring forward / ask.
    Checking(Target),
    /// The user chose to replace the open app; waiting for the list to find its window.
    Finding(Target),
    /// Close requested; polling until the window is gone, then start `target`.
    Closing { target: Target, window: Window, until: Instant, next: Instant },
}

/// Pointer drag of a Players card. It only becomes a drag after moving a few
/// pixels; released without moving it is an ordinary click.
struct Drag {
    from: usize,
    start: crate::geom::Pt,
    pos: crate::geom::Pt,
    active: bool,
}

/// Writes `es_input.cfg` atomically, keeping a one-time backup of the original.
fn save_input_cfg(path: &std::path::Path, cfgs: &InputConfigs) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let backup = path.with_extension("cfg.retrolaunch.bak");
    if path.is_file() && !backup.exists() {
        std::fs::copy(path, &backup)?;
    }
    let tmp = path.with_extension("cfg.tmp");
    std::fs::write(&tmp, cfgs.to_xml())?;
    std::fs::rename(tmp, path)
}

impl State {
    fn close_overlay(&mut self, pads: &mut Pads) {
        if let Some(Overlay::Detect(d)) = &self.overlay {
            if let DeviceId::Joystick(i) = d.device {
                pads.dismiss(i);
            }
        }
        self.overlay = None;
        pads.capture = false;
    }

    fn open_mapper(&mut self, pads: &mut Pads, target: Option<u32>) {
        let m = match target {
            Some(inst) => {
                let Some((name, guid)) = pads.info(inst) else { return };
                Mapper::new(DeviceId::Joystick(inst), DeviceKind::Joystick, &name, &guid)
            }
            None => Mapper::new(DeviceId::Keyboard, DeviceKind::Keyboard, "Keyboard", "-1"),
        };
        pads.capture = true;
        self.overlay = Some(Overlay::Mapper(m));
    }

    /// Routes a raw event to the open overlay. Escape cancels; the keyboard
    /// can never trigger or feed the detection popup.
    fn overlay_raw(&mut self, ev: retrolaunch_core::inputcfg::RawEvent, pads: &mut Pads) {
        use retrolaunch_core::inputcfg::BindKind;
        let escape = ev.kind == BindKind::Key && ev.value == 1 && ev.id == 27;
        match &mut self.overlay {
            Some(Overlay::Detect(d)) => {
                if escape {
                    self.close_overlay(pads);
                } else {
                    d.feed(&ev);
                }
            }
            Some(Overlay::Mapper(m)) => {
                if escape && m.kind == DeviceKind::Joystick {
                    self.close_overlay(pads);
                } else {
                    m.feed(&ev);
                }
            }
            None => {}
        }
    }

    /// Advances the overlay timers; finishes mapping when complete.
    fn tick_overlay(&mut self, dt: f32, pads: &mut Pads) {
        match &mut self.overlay {
            Some(Overlay::Detect(d)) => {
                if d.tick(dt) {
                    let (dev, name, guid) = (d.device, d.name.clone(), d.guid.clone());
                    self.overlay = Some(Overlay::Mapper(Mapper::new(dev, DeviceKind::Joystick, &name, &guid)));
                }
            }
            Some(Overlay::Mapper(m)) => {
                m.tick(dt);
                if m.is_confirmed() {
                    let Some(Overlay::Mapper(m)) = self.overlay.take() else { return };
                    pads.capture = false;
                    pads.set_config(m.into_config());
                    match save_input_cfg(&self.input_cfg_path, pads.configs()) {
                        Ok(()) => self.toast("Controller configuration saved"),
                        Err(e) => self.toast(format!("Could not save {}: {e}", self.input_cfg_path.display())),
                    }
                }
            }
            None => {}
        }
    }

    fn retrobox_active(&self) -> bool {
        self.install.is_some()
    }

    fn start_launch(&mut self, system: usize, game: usize) {
        if self.running.is_some() {
            self.toast("A game is already running".to_string());
            return;
        }
        let listed = &self.systems[system];
        let g = &listed.games[game];
        // Games of a group or collection launch with the system their file belongs to.
        let sys = listed.owner(g).id.to_string();
        let spec = if let Some(inst) = &self.install {
            let info_path = self.runtime_dir.join("game.xml");
            if let Err(e) = std::fs::write(&info_path, launch::game_info_xml(&sys, g)) {
                eprintln!("could not write {}: {e}", info_path.display());
            }
            let choice = launch::resolve_choice(&self.config.systems.emulators, &sys, &g.path);
            let pads = crate::launcher::with_device_paths(self.pad_infos.clone());
            Some(launch::retrobox_command(&inst.launcher(), &sys, &g.path, choice.as_ref(), &pads, &info_path))
        } else {
            self.config.launch_command.as_deref().and_then(|t| launch::template_command(t, &sys, &g.path))
        };
        let name = g.name.clone();
        match spec {
            Some(spec) => {
                let path = g.path.clone();
                let log = self.runtime_dir.join("launch.log");
                self.launching = Some(name.clone());
                self.running = Some(crate::launcher::spawn(name, path, spec, log));
            }
            None => self.toast(format!("Cannot launch «{name}»: enable Retrobox or set launch_command")),
        }
    }

    fn poll_running(&mut self) {
        let Some(r) = &self.running else { return };
        let Ok(outcome) = r.rx.try_recv() else { return };
        let (name, path) = (r.name.clone(), r.path.clone());
        self.running = None;
        self.launching = None;
        self.raise = true;
        // As EmulationStation: only a clean exit counts as a play.
        if outcome == crate::launcher::Outcome::Finished {
            self.record_play(&path);
        }
        // The game just played moves up the "last played" collection.
        self.refresh_collections();
        let message = match outcome {
            crate::launcher::Outcome::Finished => None,
            crate::launcher::Outcome::NotStarted(why) => Some(why),
            crate::launcher::Outcome::Exited(Some(code)) if launch::ERROR_CODES.contains(&code) => {
                // The launcher leaves the text of its own errors in a file.
                let text = launch::exit_message(code, || {
                    let text = std::fs::read_to_string(launch::ERROR_LOG).ok();
                    let _ = std::fs::remove_file(launch::ERROR_LOG);
                    text
                });
                Some(text)
            }
            crate::launcher::Outcome::Exited(code) => {
                eprintln!("«{name}» ended with exit code {code:?}");
                None
            }
        };
        if let Some(text) = message {
            self.model.msgbox = Some(MsgBox::notice(MsgIcon::Error, format!("AN ERROR OCCURRED:\n{text}"), "OK"));
        }
    }

    /// Stores edited metadata in the game's gamelist and on every listing of the game.
    fn save_metadata(&mut self, rom: &std::path::Path, changes: &[(String, Option<String>)]) {
        for game in self.systems.iter_mut().flat_map(|s| s.games.iter_mut()).filter(|g| g.path == rom) {
            retrolaunch_core::metaedit::apply(game, changes);
        }
        let fields = retrolaunch_core::metaedit::xml_fields(changes);
        if let Some((list, rel)) = gamelist_edit::locate(&self.config.roms_dir, &self.config.system_dirs, rom) {
            let borrowed: Vec<gamelist_edit::Field> = fields.iter().map(|(k, v)| (k.as_str(), v.clone())).collect();
            if let Err(e) = gamelist_edit::update_file(&list, &rel, &borrowed) {
                self.toast(format!("Could not write the gamelist: {e}"));
                return;
            }
        }
        self.refresh_collections();
        self.toast("Metadata saved".to_string());
    }

    /// Scrapes one game (the game menu and the metadata editor).
    fn start_scrape(&mut self, rom: &std::path::Path) {
        if self.scrape.is_some() {
            self.toast("A scrape is already running");
            return;
        }
        if !crate::scraper::available(&self.config.scraper) {
            self.toast("Scraping needs a SteamGridDB key (Scraping → Accounts) or a build with the ScreenScraper login");
            return;
        }
        self.scrape_total = 1;
        self.scrape_done = 0;
        self.scrape_failed = 0;
        self.scrape_queue.clear();
        self.scrape_notice = None;
        self.begin_scrape(rom.to_path_buf());
    }

    /// Scrapes every game the scraper page's filters select, one after the other.
    fn start_batch(&mut self) {
        if self.scrape.is_some() {
            self.model.msgbox = Some(MsgBox::new(retrolaunch_core::msgbox::MsgIcon::Question, "SCRAPING IS RUNNING. DO YOU WANT TO STOP IT?").button("YES", vec![Effect::ScrapeStop]).button("NO", Vec::new()));
            return;
        }
        if !crate::scraper::available(&self.config.scraper) {
            self.toast("Scraping needs a SteamGridDB key (Scraping → Accounts) or a build with the ScreenScraper login");
            return;
        }
        let today = retrolaunch_core::calendar::to_days(retrolaunch_core::calendar::today());
        let cfg = &self.config.scraper;
        let mut queue = std::collections::VecDeque::new();
        for sys in self.systems.iter().filter(|s| !s.collection && cfg.includes(&s.id)) {
            if retrolaunch_core::scrape::system_ids(sys).is_empty() {
                continue;
            }
            queue.extend(sys.games.iter().filter(|g| retrolaunch_core::scrape::selected(g, cfg, today)).map(|g| g.path.clone()));
        }
        if queue.is_empty() {
            self.model.msgbox = Some(MsgBox::notice(retrolaunch_core::msgbox::MsgIcon::Info, "NO GAMES FIT THAT CRITERIA.", "OK"));
            return;
        }
        self.scrape_total = queue.len();
        self.scrape_done = 0;
        self.scrape_failed = 0;
        self.scrape_notice = None;
        self.scrape_queue = queue;
        self.next_in_queue();
    }

    fn next_in_queue(&mut self) {
        match self.scrape_queue.pop_front() {
            Some(rom) => self.begin_scrape(rom),
            None => self.finish_scrape(),
        }
    }

    fn finish_scrape(&mut self) {
        if let Some(id) = self.scrape_notice.take() {
            self.notices.dismiss(id);
        }
        if self.scrape_total > 1 {
            let (ok, bad) = (self.scrape_done - self.scrape_failed, self.scrape_failed);
            self.toast(format!("Scraping finished: {ok} done, {bad} without result"));
        }
    }

    fn stop_scrape(&mut self) {
        self.scrape_queue.clear();
        self.scrape = None;
        self.finish_scrape();
    }

    /// Starts the worker for one game.
    fn begin_scrape(&mut self, rom: std::path::PathBuf) {
        use retrolaunch_core::notify::{Level, Topic};
        // The real system of the game (its folder holds the gamelist and the media).
        let found = self.systems.iter().filter(|s| !s.collection).find_map(|s| s.games.iter().find(|g| g.path == rom).map(|g| (s.path.clone(), retrolaunch_core::scrape::system_ids(s), g.name.clone())));
        let Some((system_dir, system_ids, game_name)) = found else {
            self.scrape_failed += 1;
            self.scrape_done += 1;
            self.next_in_queue();
            return;
        };
        let lang = std::env::var("LC_ALL").or_else(|_| std::env::var("LANG")).unwrap_or_default();
        let mut locale = retrolaunch_core::scrape::Locale::from_env(&lang);
        if !self.config.scraper.region.is_empty() {
            locale.region = self.config.scraper.region.clone();
        }
        let label = if self.scrape_total > 1 { format!("Scraping {}/{}: {game_name}", self.scrape_done + 1, self.scrape_total) } else { format!("Scraping {game_name}…") };
        match self.scrape_notice {
            Some(id) => {
                self.notices.update(id, Some(label), Some(self.scrape_done as f32 / self.scrape_total.max(1) as f32));
            }
            None => self.scrape_notice = Some(self.notices.push(Level::Info, Topic::Download, label, None)),
        }
        let job = crate::scraper::Job { rom: rom.clone(), system_dir, system_ids, game_name, config: self.config.scraper.clone(), locale };
        self.scrape = Some((crate::scraper::spawn(job), rom));
    }

    fn poll_scrape(&mut self) {
        use crate::scraper::Event;
        let Some((rx, rom)) = &self.scrape else { return };
        let rom = rom.clone();
        let mut done = None;
        while let Ok(ev) = rx.try_recv() {
            match ev {
                Event::Progress(t) => {
                    if let (Some(id), true) = (self.scrape_notice, self.scrape_total <= 1) {
                        self.notices.update(id, Some(t), None);
                    }
                }
                Event::Done(r) => done = Some(r),
            }
        }
        let Some(result) = done else { return };
        self.scrape = None;
        self.scrape_done += 1;
        match result {
            Ok(found) => self.apply_scrape(&rom, found),
            Err(e) => {
                self.scrape_failed += 1;
                if self.scrape_total <= 1 {
                    self.toast(format!("Scrape failed: {e}"));
                }
            }
        }
        self.next_in_queue();
    }

    /// Writes what a scrape found to the gamelist and to the games in memory.
    fn apply_scrape(&mut self, rom: &std::path::Path, found: crate::scraper::Found) {
        use retrolaunch_core::scrape::{Media, SCRAPE_DATE};
        let cfg = self.config.scraper.clone();
        let stamp = chrono::Local::now().format("%Y%m%dT%H%M%S").to_string();
        let stem = rom.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let mut writes: Vec<(String, Option<String>)> = Vec::new();
        for game in self.systems.iter_mut().flat_map(|s| s.games.iter_mut()).filter(|g| g.path == rom) {
            let meta = game.meta.get_or_insert_with(Default::default);
            writes.clear();
            for (tag, value) in &found.fields {
                // As EmulationStation: names and descriptions have their own "overwrite" switches;
                // the other fields are replaced by what was found.
                let keep = match *tag {
                    "name" => !cfg.overwrite_names && game.name != stem,
                    "desc" => !cfg.overwrite_descriptions && meta.desc.is_some(),
                    _ => false,
                };
                if keep {
                    continue;
                }
                writes.push(((*tag).to_string(), Some(value.clone())));
                match *tag {
                    "name" => {
                        game.name = value.clone();
                        meta.name = Some(value.clone());
                    }
                    "desc" => meta.desc = Some(value.clone()),
                    "genre" => meta.genre = Some(value.clone()),
                    "developer" => meta.developer = Some(value.clone()),
                    "publisher" => meta.publisher = Some(value.clone()),
                    "players" => meta.players = Some(value.clone()),
                    "releasedate" => meta.releasedate = Some(value.clone()),
                    "rating" => meta.rating = value.parse().ok(),
                    _ => {}
                }
            }
            for (kind, rel, file) in &found.media {
                writes.push((kind.tag().to_string(), Some(rel.clone())));
                match kind {
                    Media::Image => {
                        game.image = Some(file.clone());
                        meta.image = Some(rel.clone());
                    }
                    Media::Thumbnail => {
                        game.thumbnail = Some(file.clone());
                        meta.thumbnail = Some(rel.clone());
                    }
                    Media::Marquee => {
                        game.marquee = Some(file.clone());
                        meta.marquee = Some(rel.clone());
                    }
                    Media::Video => meta.video = Some(rel.clone()),
                    other => {
                        meta.extra.insert(other.tag().to_string(), rel.clone());
                    }
                }
            }
            writes.push((SCRAPE_DATE.to_string(), Some(stamp.clone())));
            meta.extra.insert(SCRAPE_DATE.to_string(), stamp.clone());
        }
        if let Some((list, rel)) = gamelist_edit::locate(&self.config.roms_dir, &self.config.system_dirs, rom) {
            let borrowed: Vec<gamelist_edit::Field> = writes.iter().map(|(k, v)| (k.as_str(), v.clone())).collect();
            if let Err(e) = gamelist_edit::update_file(&list, &rel, &borrowed) {
                self.toast(format!("Could not write the gamelist: {e}"));
                return;
            }
        }
        if self.scrape_total <= 1 {
            self.refresh_collections();
            self.toast(format!("Scraped with {}", found.providers.join(" + ")));
        } else if self.scrape_queue.is_empty() {
            self.refresh_collections();
        }
    }

    fn create_collection(&mut self, name: &str) {
        let Some(clean) = self.lists.create(name) else {
            self.toast(format!("Cannot create «{name}»: empty or already exists"));
            return;
        };
        collections::enable_custom(&mut self.config.systems, &clean);
        self.save_config();
        self.save_list(&clean);
        self.toast(format!("Created «{clean}»; add games from the game menu"));
    }

    fn delete_collection(&mut self, name: &str) {
        if let Err(e) = self.lists.delete(&self.collections_dir, name) {
            self.toast(format!("Could not delete the collection: {e}"));
        }
        self.refresh_collections();
        self.toast(format!("Deleted «{name}»"));
    }

    /// Writes a custom collection and rebuilds the collections.
    fn save_list(&mut self, name: &str) {
        if let Err(e) = self.lists.save(&self.collections_dir, name) {
            self.toast(format!("Could not save the collection: {e}"));
        }
        self.refresh_collections();
    }

    /// Rebuilds the automatic and custom collections without scanning the disk,
    /// keeping the user where they are.
    fn refresh_collections(&mut self) {
        let place = self.model.place(&self.systems);
        let opts = collections::Options { settings: &self.config.systems, retrobox: self.retrobox_on, lists: &self.lists, ignored: &self.ignored, extra: &self.extra };
        collections::derive(&mut self.systems, &opts);
        self.model.restore(place, &self.systems);
        self.model.lists = self.lists.clone();
    }

    fn rescan(&mut self) {
        self.start_scan(false);
    }

    fn start_scan(&mut self, quiet: bool) {
        if self.scan_rx.is_some() {
            return;
        }
        let (tx, rx) = channel();
        // Retrobox has one ROMs folder; otherwise each system is a folder of its own (`elsewhere`).
        let dir = self.retrobox_on.then(|| self.config.roms_dir.clone());
        let elsewhere = self.elsewhere.clone();
        let catalog = Arc::clone(&self.catalog);
        // Only folders the catalog declares (Retrobox's YAML, or the launcher's catalog.ini) are systems.
        let known_only = true;
        self.scan_place = self.model.place(&self.systems);
        self.scan_quiet = quiet;
        // On slow disks (NTFS/FUSE) scanning must not freeze the UI.
        std::thread::spawn(move || {
                let _ = tx.send(retrolaunch_core::scan_roms_with(dir.as_deref(), &catalog, &elsewhere, known_only));
        });
        self.scan_rx = Some(rx);
    }

    /// Counts a play in memory and in the game's `gamelist.xml`.
    fn record_play(&mut self, rom: &std::path::Path) {
        let stamp = plays::now();
        let Some(count) = plays::bump(&mut self.systems, rom, &stamp) else { return };
        if let Err(e) = gamelist_edit::set_played(&self.config.roms_dir, &self.config.system_dirs, rom, count, &stamp) {
            eprintln!("could not record the play: {e}");
        }
    }

    fn poll_scan(&mut self) {
        let Some(rx) = &self.scan_rx else { return };
        let Ok(result) = rx.try_recv() else { return };
        self.scan_rx = None;
        match result {
            Ok(s) => {
                self.lists = collections::Lists::load(&self.collections_dir, &self.config.roms_dir);
                self.extra = collections::hidden_games(&s, &self.config.systems);
                self.systems = collections::compose(s, &collections::Options { settings: &self.config.systems, retrobox: self.retrobox_on, lists: &self.lists, ignored: &self.ignored, extra: &self.extra });
                self.scan_error = None;
            }
            Err(e) => {
                self.systems.clear();
                self.scan_error = Some(format!("{}: {e}", self.config.roms_dir.display()));
            }
        }
        let place = self.scan_place.take();
        self.scan_quiet = false;
        self.model.restore(place, &self.systems);
        if !std::mem::replace(&mut self.started, true) {
            self.model.start_on(&self.systems, &self.config.systems);
        }
        self.model.lists = self.lists.clone();
    }

    /// Collects what the service worker has produced since the last frame.
    fn poll_services(&mut self) {
        if let Some(rx) = &self.caps_rx {
            if let Ok(c) = rx.try_recv() {
                self.caps = c;
                self.caps_rx = None;
            }
        }
        while let Ok(reply) = self.reply_rx.try_recv() {
            match &reply {
                Reply::Windows(w) => {
                    self.windows_reply(w);
                    continue;
                }
                Reply::Failed { domain: Domain::Windows, message } => {
                    self.windows_failed(message);
                    continue;
                }
                Reply::NetStatus(n) => {
                    self.net_pending = false;
                    self.net_status = n.clone();
                    continue;
                }
                // A settings answer is fresher than the last poll.
                Reply::Net(n) => self.net_status = Some(n.clone()),
                _ => {}
            }
            let fx = self.model.service_reply(reply);
            self.apply(fx);
        }
    }

    /// Writes the changes made since the last save to the main config file,
    /// leaving what comes from drop-ins in their own files.
    fn save_config(&mut self) {
        let systems = self.config.systems.save_changes(&self.systems_path, &self.config_loaded.systems);
        if let Err(e) = &systems {
            self.toast(format!("Could not save {}: {e}", self.systems_path.display()));
        }
        if self.config.save_changes(&self.config_path, &self.config_loaded).is_ok() && systems.is_ok() {
            self.config_loaded = self.config.clone();
        }
    }

    /// Emulator and core a game would run with: the user's override, else the system's default.
    fn emulator_for(&self, id: &str, def: Option<&std::sync::Arc<retrolaunch_core::systems::SystemInfo>>, rom: Option<&std::path::Path>) -> (String, String) {
        let overrides = &self.config.systems.emulators;
        let picked = match rom {
            Some(r) => launch::resolve_choice(overrides, id, r),
            None => overrides.get(id).and_then(|v| launch::Choice::parse(v)),
        };
        match picked {
            Some(c) => (c.emulator, c.core),
            None => def.and_then(|d| d.default_choice()).map(|(e, c)| (e.to_string(), c.to_string())).unwrap_or_default(),
        }
    }

    /// Builds the features page of `target` and shows it.
    fn open_features(&mut self, target: FeatureTarget) {
        // (title, scope, features, emulator row: (system, stored key, definition))
        let (title, scope, list, emulator) = match target {
            FeatureTarget::Global => ("ALL SYSTEMS".to_string(), Scope::Global, self.features.global_features(), None),
            FeatureTarget::System(i) => {
                let Some(sys) = self.systems.get(i) else { return };
                let (emu, core) = self.emulator_for(&sys.id, sys.def.as_ref(), None);
                let list = self.features.features_for(&emu, &core, &sys.id);
                (format!("{} FEATURES", sys.fullname.to_uppercase()), Scope::System(sys.id.clone()), list, sys.def.clone().map(|d| (sys.id.clone(), d)))
            }
            FeatureTarget::Game { system, game } => {
                let Some(sys) = self.systems.get(system) else { return };
                let Some(g) = sys.games.get(game) else { return };
                let owner = sys.owner(g);
                let (emu, core) = self.emulator_for(owner.id, owner.def, Some(&g.path));
                let file = g.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                let list = self.features.features_for(&emu, &core, owner.id);
                (g.name.to_uppercase(), Scope::Game { system: owner.id.to_string(), file }, list, owner.def.cloned().map(|d| (owner.id.to_string(), d)))
            }
        };
        let values = game_settings::load(&self.feature_store);
        let section = scope.section();
        let mut view = FeaturesView::new(title, scope.clone(), list, &self.feature_locations, |k| values.get(&section, k).map(str::to_string));
        if let (true, Some((_, def))) = (self.retrobox_active(), emulator) {
            let choices: Vec<retrolaunch_core::features::Choice> = launch::choices(&def).iter().map(|c| retrolaunch_core::features::Choice { name: c.encode(), value: c.encode() }).collect();
            if !choices.is_empty() {
                let current = self.config.systems.emulators.get(&emulator_key(&scope)).cloned();
                view = view.with_emulator(choices, current);
            }
        }
        // Keep the place when the page is rebuilt after an emulator change.
        if let Some(old) = self.model.features.as_ref().filter(|_| self.features_target == Some(target)) {
            view.cursor = old.cursor.min(view.rows.len().saturating_sub(1));
        }
        self.features_target = Some(target);
        self.model.features = Some(view);
    }

    /// The emulator row was changed: store it and rebuild the page (the features depend on the emulator).
    fn set_emulator(&mut self, scope: &Scope, value: Option<String>) {
        let key = emulator_key(scope);
        match value {
            Some(v) => self.config.systems.emulators.insert(key, v),
            None => self.config.systems.emulators.remove(&key),
        };
        self.save_config();
        if let Some(target) = self.features_target {
            self.open_features(target);
        }
    }

    /// Starts the application at `i` as a detached process.
    fn spawn_app(&mut self, i: usize) {
        let Some(app) = self.apps.get(i) else { return };
        let Some((program, args)) = app.argv.split_first() else { return };
        match std::process::Command::new(program).args(args).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn() {
            Ok(child) => {
                self.launched_app = Some(app.id.clone());
                self.app_children.push(child);
                self.model.apps = None;
            }
            Err(e) => {
                let name = app.name.clone();
                self.toast(format!("Cannot start «{name}»: {e}"));
            }
        }
    }

    /// Without window management the launcher can only avoid starting the same app twice.
    fn launch_app_blind(&mut self, i: usize) {
        let same = self.apps.get(i).is_some_and(|a| self.launched_app.as_deref() == Some(a.id.as_str()));
        if same && self.app_children.iter_mut().any(|c| c.try_wait().is_ok_and(|s| s.is_none())) {
            self.toast("This application is already running");
        } else {
            self.spawn_app(i);
        }
    }

    /// The user agreed: close the open application, then start `target`.
    fn replace_open_app(&mut self, target: Target) {
        if self.caps.windows && self.req_tx.send(Request::WinList).is_ok() {
            self.app_flow = AppFlow::Finding(target);
        } else {
            self.begin(target);
        }
    }

    fn request_app(&mut self, i: usize) {
        if !matches!(self.app_flow, AppFlow::Idle) || i >= self.apps.len() {
            return;
        }
        if self.caps.windows && self.req_tx.send(Request::WinList).is_ok() {
            self.app_flow = AppFlow::Checking(Target::App(i));
        } else {
            self.launch_app_blind(i);
        }
    }

    /// A game was chosen: if an application is open, ask before starting it.
    fn request_game(&mut self, system: usize, game: usize) {
        if !matches!(self.app_flow, AppFlow::Idle) {
            return;
        }
        if self.caps.windows && !self.apps.is_empty() && self.running.is_none() && self.req_tx.send(Request::WinList).is_ok() {
            self.app_flow = AppFlow::Checking(Target::Game { system, game });
        } else {
            self.start_launch(system, game);
        }
    }

    /// Ends an application switch by starting what the user asked for.
    fn begin(&mut self, target: Target) {
        match target {
            Target::App(i) => self.spawn_app(i),
            Target::Game { system, game } => {
                self.model.apps = None;
                self.start_launch(system, game);
            }
        }
    }

    fn windows_reply(&mut self, windows: &[Window]) {
        match std::mem::replace(&mut self.app_flow, AppFlow::Idle) {
            AppFlow::Checking(Target::App(i)) => match windows::decide(&self.apps, i, windows, self.launched_app.as_deref()) {
                Decision::Launch => self.spawn_app(i),
                Decision::Focus(w) => {
                    let _ = self.req_tx.send(Request::WinActivate(w));
                    self.model.apps = None;
                }
                Decision::AskReplace { running, .. } => {
                    let name = self.apps[running].name.clone();
                    self.model.ask_replace(name, i);
                }
            },
            AppFlow::Checking(Target::Game { system, game }) => match windows::running_app(&self.apps, windows, self.launched_app.as_deref()) {
                Some((running, _)) => {
                    let name = self.systems.get(system).and_then(|s| s.games.get(game)).map(|g| g.name.clone()).unwrap_or_default();
                    self.model.ask_game(self.apps[running].name.clone(), name, system, game);
                }
                None => self.begin(Target::Game { system, game }),
            },
            AppFlow::Finding(target) => match windows::running_app(&self.apps, windows, self.launched_app.as_deref()) {
                Some((_, w)) => {
                    let window = w.clone();
                    if self.req_tx.send(Request::WinClose(window.clone())).is_ok() {
                        let now = Instant::now();
                        self.app_flow = AppFlow::Closing { target, window, until: now + CLOSE_WAIT, next: now + Duration::from_millis(300) };
                    }
                }
                None => self.begin(target),
            },
            AppFlow::Closing { target, window, until, next } => {
                if !windows.contains(&window) {
                    self.begin(target);
                } else {
                    self.app_flow = AppFlow::Closing { target, window, until, next };
                }
            }
            AppFlow::Idle => {}
        }
    }

    fn windows_failed(&mut self, message: &str) {
        match std::mem::replace(&mut self.app_flow, AppFlow::Idle) {
            AppFlow::Checking(Target::App(i)) => self.launch_app_blind(i),
            AppFlow::Checking(game) => self.begin(game),
            AppFlow::Idle => {}
            _ => self.toast(format!("Could not close the application: {message}")),
        }
    }

    /// Timed work of an application switch, plus reaping finished children.
    fn poll_apps(&mut self) {
        self.app_children.retain_mut(|c| c.try_wait().is_ok_and(|s| s.is_none()));
        if let AppFlow::Closing { until, next, target, window } = &self.app_flow {
            let (target, window) = (*target, window.clone());
            let (until, next) = (*until, *next);
            let now = Instant::now();
            if now >= until {
                self.app_flow = AppFlow::Idle;
                self.toast("The application did not close");
            } else if now >= next && self.req_tx.send(Request::WinList).is_ok() {
                self.app_flow = AppFlow::Closing { target, window, until, next: now + Duration::from_millis(300) };
            }
        }
    }

    /// Refreshes the battery and connectivity shown in the top bar.
    fn refresh_status(&mut self) {
        if self.caps_rx.is_some() || self.status_at.is_some_and(|t| t.elapsed() < STATUS_EVERY) {
            return;
        }
        self.status_at = Some(Instant::now());
        self.battery = self.platform.battery();
        if self.caps.network && !self.net_pending {
            self.net_pending = self.req_tx.send(Request::NetStatus).is_ok();
        }
    }

    /// Changes the system keyboard in the background (it may ask polkit); the result comes back through `kb_rx`.
    fn set_keyboard(&mut self, layout: String, variant: String) {
        let (tx, rx) = channel();
        self.kb_rx = Some(rx);
        std::thread::spawn(move || {
            let r = crate::syskbd::set(&layout, &variant).map(|()| (layout, variant));
            let _ = tx.send(r);
        });
    }

    fn poll_keyboard(&mut self) {
        let Some(rx) = &self.kb_rx else { return };
        let Ok(result) = rx.try_recv() else { return };
        self.kb_rx = None;
        match result {
            Ok((layout, variant)) => {
                retrolaunch_core::vkeyboard::set_layout(retrolaunch_core::vkeyboard::Layout::from_xkb(&layout));
                if let Some(k) = self.model.keyboard.as_mut() {
                    k.layout = layout;
                    k.variant = variant;
                }
                self.toast("Keyboard layout saved: it applies when the session restarts");
            }
            Err(e) => self.toast(format!("Could not change the keyboard: {e}")),
        }
    }

    fn toast(&mut self, t: impl Into<String>) {
        self.notices.info(t);
    }

    fn press(&mut self, b: Button) {
        let power = self.platform.power_actions();
        let active = self.retrobox_active();
        let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64);
        let mut ctx = Ctx { systems: &mut self.systems, config: &mut self.config, power: &power, retrobox_available: active, themes: &self.theme_list, pads: &self.pad_entries, caps: self.caps, seed };
        let fx = self.model.handle(b, &mut ctx);
        self.apply(fx);
    }

    /// A button went down. On the game list A, X, Y and Select wait for the release
    /// (short press) or for `HOLD` (long press), like EmulationStation.
    fn press_or_hold(&mut self, b: Button) {
        if let Some(v) = self.viewer.as_mut() {
            if v.press(b) {
                self.viewer = None;
            }
            return;
        }
        if self.spent == Some(b) {
            return;
        }
        if self.model.wants_hold(b) {
            if self.hold.is_none_or(|(h, _)| h != b) {
                self.hold = Some((b, Instant::now()));
            }
        } else {
            self.press(b);
        }
    }

    fn release(&mut self, b: Button) {
        if self.spent == Some(b) {
            self.spent = None;
        }
        if self.hold.is_some_and(|(h, _)| h == b) {
            self.hold = None;
            self.press(b);
        }
    }

    fn poll_hold(&mut self) {
        let Some((b, since)) = self.hold else { return };
        if since.elapsed() < HOLD {
            return;
        }
        self.hold = None;
        self.spent = Some(b);
        let power = self.platform.power_actions();
        let active = self.retrobox_active();
        let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64);
        let mut ctx = Ctx { systems: &mut self.systems, config: &mut self.config, power: &power, retrobox_available: active, themes: &self.theme_list, pads: &self.pad_entries, caps: self.caps, seed };
        let fx = self.model.long_press(b, &mut ctx);
        self.apply(fx);
    }

    fn click(&mut self, hit: retrolaunch_core::nav::Hit) {
        let power = self.platform.power_actions();
        let active = self.retrobox_active();
        let mut ctx = Ctx { systems: &mut self.systems, config: &mut self.config, power: &power, retrobox_available: active, themes: &self.theme_list, pads: &self.pad_entries, caps: self.caps, seed: 0 };
        let fx = self.model.pointer(hit, &mut ctx);
        self.apply(fx);
    }

    fn apply(&mut self, effects: Vec<Effect>) {
        for e in effects {
            match e {
                Effect::OpenFeatures(target) => self.open_features(target),
                Effect::KeyboardVariants(layout) => {
                    let list = crate::syskbd::variants(&layout);
                    if !self.model.show_keyboard_variants(list) {
                        self.toast(format!("The layout '{layout}' has no variants"));
                    }
                }
                Effect::SetKeyboard { layout, variant } => self.set_keyboard(layout, variant),
                Effect::SetFeature { scope, key, value } if key == featuresview::EMULATOR_KEY => self.set_emulator(&scope, value),
                Effect::SetFeature { scope, key, value } => {
                    if let Err(e) = game_settings::store(&self.feature_store, &scope, &key, value.as_deref()) {
                        self.toast(format!("Could not save {}: {e}", self.feature_store.display()));
                    }
                }
                Effect::LaunchApp(i) => self.request_app(i),
                Effect::ReplaceApp(i) => self.replace_open_app(Target::App(i)),
                Effect::ReplaceForGame { system, game } => self.replace_open_app(Target::Game { system, game }),
                Effect::Launch { system, game } => {
                    self.request_game(system, game);
                }
                Effect::Power(a) => {
                    if let Err(err) = self.platform.run_power(a) {
                        self.toast(format!("Power error: {err}"));
                    }
                }
                Effect::Rescan => self.rescan(),
                Effect::ConfigurePad(i) => self.want_config = Some(Some(i)),
                Effect::ConfigureKeyboard => self.want_config = Some(None),
                Effect::SwapPlayers { a, b } => self.swaps.push((a, b)),
                Effect::SaveConfig => {
                    self.theme_dirty = true;
                    self.save_config();
                }
                Effect::RefreshCollections => self.refresh_collections(),
                Effect::ViewPdf(path) => match crate::viewer::Viewer::open(&path) {
                    Some(v) => self.viewer = Some(v),
                    None => self.toast("CANNOT OPEN THE DOCUMENT (NEEDS POPPLER)".to_string()),
                },
                Effect::AddToList { name, path } => {
                    let added = self.lists.add(&name, &path);
                    collections::enable_custom(&mut self.config.systems, &name);
                    self.save_config();
                    self.save_list(&name);
                    self.toast(if added { format!("Added to «{name}»") } else { format!("Already in «{name}»") });
                }
                Effect::RemoveFromList { name, path } => {
                    self.lists.remove(&name, &path);
                    self.save_list(&name);
                    self.toast(format!("Removed from «{name}»"));
                }
                Effect::CreateCollection(name) => self.create_collection(&name),
                Effect::DeleteCollection(name) => self.delete_collection(&name),
                Effect::SaveMetadata { rom, changes } => self.save_metadata(&rom, &changes),
                Effect::Scrape { rom } => self.start_scrape(&rom),
                Effect::ScrapeBatch => self.start_batch(),
                Effect::ScrapeStop => self.stop_scrape(),
                Effect::SetScraper { key, value } => {
                    self.config.scraper.set(&key, value.as_deref());
                    self.save_config();
                }
                Effect::SetFavorite { path, favorite } => {
                    if let Err(e) = gamelist_edit::set_favorite(&self.config.roms_dir, &self.config.system_dirs, &path, favorite) {
                        self.toast(format!("Could not write the gamelist: {e}"));
                    }
                }
                Effect::Toast(t) => self.toast(t),
                Effect::Service(r) => {
                    // The worker lives as long as the app; a closed channel only happens on exit.
                    let _ = self.req_tx.send(r);
                }
            }
        }
    }
}

/// SDL window coordinates (points) → physical pixels (high DPI).
fn to_pixels(gfx: &Gfx, p: crate::geom::Pt) -> crate::geom::Pt {
    let (ww, _) = gfx.canvas.window().size();
    let (pw, _) = gfx.size();
    let s = pw as f32 / ww.max(1) as f32;
    crate::geom::pt(p.x * s, p.y * s)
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
    let systems_path = dirs.config.join("systems.ini");
    let catalog_path = dirs.config.join("catalog.ini");
    if let Err(e) = retrolaunch_core::sysconfig::migrate_legacy(&config_path, &systems_path) {
        eprintln!("could not move system settings to {}: {e}", systems_path.display());
    }
    let mut config = Config::load_or_create(&config_path);
    config.scraper.screenscraper = crate::scraper::screenscraper_built_in();
    config.systems = retrolaunch_core::sysconfig::SystemSettings::load(&systems_path);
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
    // No ROMs folder given (neither an old `roms_dir` nor the command line): the launcher's own data directory.
    if config.roms_dir.as_os_str().is_empty() {
        config.roms_dir = dirs.data.join("roms");
    }
    // Retrobox integration (changes need a restart): its catalog, roms_dir and hidden systems.
    let retrobox_user = dirs.config.parent().map(|p| p.join("retrobox")).unwrap_or_default();
    let elsewhere: Vec<(String, std::path::PathBuf)>;
    let (install, catalog, ignored) = match Install::discover().filter(|_| config.retrobox_integration && platform.retrobox_available()) {
        Some(inst) => {
            let ini = retrobox::Ini::load(inst.sysconf.as_deref(), &retrobox_user);
            let folders = retrobox::Folders::resolve(&ini, &inst.root);
            if !roms_from_cli {
                config.roms_dir = folders.roms.clone();
            }
            let layers: Vec<std::path::PathBuf> = [Some(inst.systems_dir()), inst.sysconf_join("systems"), Some(retrobox_user.join("systems"))].into_iter().flatten().collect();
            let mut cat = retrobox::load_catalog(&layers);
            if cat.is_empty() {
                cat = SystemCatalog::load_or_seed(&catalog_path, None);
            }
            // Where each system's games really are: its YAML `path`, the PC-game stores' own folder…
            let mut places: Vec<(String, std::path::PathBuf)> = cat
                .systems()
                .map(|s| (s.name.clone(), folders.system_dir(&ini, s)))
                .filter(|(name, dir)| *dir != config.roms_dir.join(name))
                .collect();
            places.sort();
            config.system_dirs = places.iter().map(|(_, d)| d.clone()).collect();
            elsewhere = places;
            (Some(inst), cat, ini.ignored_systems())
        }
        // Without Retrobox the systems are those the launcher's own catalog file declares.
        None => {
            let mut cat = SystemCatalog::load_or_seed(&catalog_path, Some(&config.roms_dir));
            // A system without a `path` keeps the old convention: a folder of its name in the legacy ROMs folder.
            let bare: Vec<_> = cat.systems().filter(|s| s.path.is_none()).map(|s| (**s).clone()).collect();
            for mut info in bare {
                info.path = Some(config.roms_dir.join(&info.name).to_string_lossy().into_owned());
                cat.insert(info);
            }
            let mut places: Vec<(String, std::path::PathBuf)> = cat.systems().filter_map(|s| Some((s.name.clone(), s.folder()?))).collect();
            places.sort();
            config.system_dirs = places.iter().map(|(_, d)| d.clone()).collect();
            elsewhere = places;
            (None, cat, Vec::new())
        }
    };
    let runtime_dir = std::env::var_os("XDG_RUNTIME_DIR").map(std::path::PathBuf::from).unwrap_or_else(std::env::temp_dir).join("retrolaunch");
    let _ = std::fs::create_dir_all(&runtime_dir);

    let sdl = sdl2::init()?;
    let video = sdl.video()?;
    sdl2::hint::set("SDL_RENDER_SCALE_QUALITY", "1");
    sdl2::hint::set("SDL_JOYSTICK_ALLOW_BACKGROUND_EVENTS", "1");
    // Under Retrobox the launcher is the session's shell: Alt+F4 (the window manager's close request)
    // must not end it, and it always fills the screen as a borderless "windowed fullscreen".
    let kiosk = install.is_some();
    if kiosk {
        sdl2::hint::set("SDL_QUIT_ON_LAST_WINDOW_CLOSE", "0");
    }
    let mut wb = video.window("RetroLaunch", 1280, 720);
    // Hidden until the first frame is drawn, so no empty black window shows while it starts up.
    wb.position_centered().resizable().allow_highdpi().hidden();
    if fullscreen || kiosk {
        wb.fullscreen_desktop();
    }
    let window = wb.build().map_err(|e| e.to_string())?;
    let canvas = window.into_canvas().present_vsync().accelerated().build().map_err(|e| e.to_string())?;

    let themes = Themes::new(Some(dirs.config.join("themes")));
    let theme_list: Vec<ThemeEntry> = themes.list().into_iter().map(|t| ThemeEntry { id: t.id, name: t.name }).collect();
    let (theme, err) = load_theme(&themes, &config.theme);
    let mut gfx = Gfx::new(canvas, font_bytes(&theme, &theme.fonts.regular, FONT_REGULAR), font_bytes(&theme, &theme.fonts.bold, FONT_BOLD))?;
    let mut ui = Ui::new(theme);
    // Same file as Retrobox's EmulationStation when integrated, so both share one pad setup.
    let es_cfg = retrobox_user.join("frontend/.emulationstation/es_input.cfg");
    let input_cfg_path = if install.is_some() && es_cfg.parent().is_some_and(std::path::Path::is_dir) { es_cfg } else { dirs.config.join("es_input.cfg") };
    let input_cfgs = InputConfigs::load_layered(&input_cfg_path);
    let mut pads = Pads::new(sdl.game_controller()?, sdl.joystick()?, input_cfgs);
    pads.set_player_order(config.player_order.clone());
    let mut events = sdl.event_pump()?;

    let (req_tx, req_rx) = channel::<Request>();
    let (reply_tx, reply_rx) = channel::<Reply>();
    let (caps_tx, caps_rx) = channel::<Capabilities>();
    std::thread::spawn(move || {
        let services = std::sync::Arc::new(CurrentPlatform.services());
        if caps_tx.send(services.capabilities()).is_err() {
            return;
        }
        // One lane per service: requests of a service run in order (replies never overtake each other),
        // but a slow Wi-Fi or Bluetooth scan no longer holds up the audio and display pages.
        let mut lanes: std::collections::HashMap<retrolaunch_core::services::Domain, Sender<Request>> = std::collections::HashMap::new();
        for req in req_rx {
            let lane = lanes.entry(req.domain()).or_insert_with(|| {
                let (tx, rx) = channel::<Request>();
                let (services, reply_tx) = (services.clone(), reply_tx.clone());
                std::thread::spawn(move || {
                    for req in rx {
                        if reply_tx.send(services.execute(req)).is_err() {
                            break;
                        }
                    }
                });
                tx
            });
            if lane.send(req).is_err() {
                break;
            }
        }
    });

    let features = FeatureCatalog::load(&features::feature_layers(&config.paths, install.as_ref().map(|i| (i.root.as_path(), i.sysconf.as_deref())), &retrobox_user));
    let retrobox_data = install.is_some().then(|| dirs.data.parent().map(|p| p.join("retrobox"))).flatten();
    let feature_locations = Locations::resolve(&config.paths, retrobox_data.as_deref(), &dirs.data);
    let retrobox_es = install.is_some().then(|| retrobox_user.join("frontend/.emulationstation")).filter(|d| d.is_dir());
    // EmulationStation's own collections folder when Retrobox is in use, so the files are shared.
    let collections_dir = config.paths.collections_dir.clone().unwrap_or_else(|| retrobox_es.as_ref().map_or_else(|| dirs.data.join("collections"), |d| d.join("collections")));
    let feature_store = game_settings::path(&config.paths, &dirs.config);
    let mut st = State {
        lists: collections::Lists::load(&collections_dir, &config.roms_dir),
        collections_dir,
        retrobox_on: install.is_some(),
        platform,
        config_loaded: config.clone(),
        config,
        config_path,
        systems_path,
        themes,
        theme_list,
        systems: vec![],
        scan_error: None,
        scan_rx: None,
        scan_place: None,
        scan_quiet: false,
        model: Model::default(),
        notices: Default::default(),
        hover: None,
        kb_rx: None,
        scrape: None,
        scrape_queue: Default::default(),
        scrape_notice: None,
        elsewhere,
        scrape_total: 0,
        scrape_done: 0,
        scrape_failed: 0,
        pressed: false,
        theme_dirty: true,
        install,
        catalog: Arc::new(catalog),
        ignored,
        features_target: None,
        extra: Vec::new(),
        started: false,
        pad_infos: Vec::new(),
        running: None,
        launching: None,
        runtime_dir,
        focused: true,
        raise: false,
        dim: 0.0,
        overlay: None,
        input_cfg_path,
        pad_entries: Vec::new(),
        want_config: None,
        swaps: Vec::new(),
        identify: None,
        caps: Capabilities::default(),
        caps_rx: Some(caps_rx),
        req_tx,
        reply_rx,
        drag: None,
        net_status: None,
        net_pending: false,
        battery: None,
        status_at: None,
        apps: Vec::new(),
        launched_app: None,
        app_children: Vec::new(),
        app_flow: AppFlow::Idle,
        hold: None,
        spent: None,
        viewer: None,
        features,
        feature_locations,
        feature_store,
    };
    if st.retrobox_on {
        crate::syskbd::init(st.install.as_ref().map(|i| i.root.clone()));
        st.model.keyboard = crate::syskbd::load();
        if let Some(k) = &st.model.keyboard {
            retrolaunch_core::vkeyboard::set_layout(retrolaunch_core::vkeyboard::Layout::from_xkb(&k.layout));
        }
    }
    st.model.features_available = !st.features.is_empty();
    st.apps = st.platform.apps();
    st.model.app_names = st.apps.iter().map(|a| a.name.clone()).collect();
    if let Some(e) = err {
        st.toast(e);
    }
    // The launcher used to keep favorites and plays in its own files.
    let moved = retrolaunch_core::legacy::migrate(&dirs.data, &st.config.roms_dir);
    if moved > 0 {
        eprintln!("moved {moved} favorites and play records into the gamelists");
    }
    st.rescan();

    #[cfg(debug_assertions)]
    let mut script = crate::devhook::Script::from_env();
    let mut last = Instant::now();
    #[cfg(debug_assertions)]
    let mut detect_shown = false;

    // `RL_PERF=1` reports the frames whose drawing is slow.
    let perf_log = std::env::var_os("RL_PERF").is_some();
    let mut shown = false;
    'main: loop {
        let mut inputs: Vec<Input> = Vec::new();
        for e in events.poll_iter() {
            pads.handle(&e, &mut inputs);
        }
        pads.repeats(&mut inputs);
        #[cfg(debug_assertions)]
        if std::env::var_os("RL_DETECT").is_some() && !detect_shown {
            detect_shown = true;
            if let Some(p) = pads.summaries().first() {
                inputs.push(Input::Unconfigured(p.instance));
            }
        }
        st.poll_scan();
        st.poll_running();
        st.poll_services();
        st.refresh_status();
        st.poll_apps();
        st.poll_hold();
        pads.text_mode = st.model.settings.as_ref().is_some_and(retrolaunch_core::settings::Screen::wants_text) || st.model.features.as_ref().is_some_and(FeaturesView::wants_text);
        st.pad_infos = pads.pad_infos();
        st.pad_entries = pads
            .summaries()
            .into_iter()
            .map(|p| PadEntry {
                instance: p.instance,
                name: p.name,
                status: match p.source {
                    crate::input::Source::File => PadStatus::Configured,
                    crate::input::Source::Sdl => PadStatus::Auto,
                    crate::input::Source::None => PadStatus::Unconfigured,
                },
            })
            .collect();
        let loading = st.scan_rx.is_some() && !st.scan_quiet;

        #[cfg(debug_assertions)]
        if let Some(sc) = script.as_mut() {
            match sc.tick(!loading && !st.systems.is_empty(), gfx.images_pending()) {
                Some(crate::devhook::Out::Press(b)) => inputs.push(Input::Button(b)),
                Some(crate::devhook::Out::Release(b)) => inputs.push(Input::Release(b)),
                Some(crate::devhook::Out::Shot(p)) => gfx.screenshot(&p),
                Some(crate::devhook::Out::Click(x, y, right)) => {
                    let p = crate::geom::pt(x, y);
                    inputs.push(Input::Hover(Some(p)));
                    if right {
                        inputs.push(Input::Button(Button::B));
                    } else {
                        inputs.push(Input::Click(p));
                        inputs.push(Input::PointerUp(p));
                    }
                }
                Some(crate::devhook::Out::Quit) => break 'main,
                None => {}
            }
        }

        for i in inputs {
            if st.overlay.is_some() {
                match i {
                    Input::Raw(ev) => {
                        st.overlay_raw(ev, &mut pads);
                        continue;
                    }
                    // Mouse right click (the only Button while capturing) cancels.
                    Input::Button(_) => {
                        st.close_overlay(&mut pads);
                        continue;
                    }
                    Input::Click(_) | Input::Unconfigured(_) => continue,
                    _ => {}
                }
            }
            match i {
                Input::Raw(ev) => {
                    if st.model.players.is_some() {
                        if let Some(inst) = pads.is_hotkey(&ev) {
                            st.identify = Some((inst, Instant::now()));
                            if let Some(idx) = st.pad_entries.iter().position(|p| p.instance == inst) {
                                st.model.focus_player(idx);
                            }
                        }
                    }
                }
                Input::Unconfigured(inst) => {
                    if st.focused && st.overlay.is_none() {
                        if let Some((name, guid)) = pads.info(inst) {
                            pads.capture = true;
                            st.overlay = Some(Overlay::Detect(Detect::new(DeviceId::Joystick(inst), &name, &guid)));
                        }
                    }
                }
                Input::Text(t) if st.focused => st.model.type_text(&t),
                Input::Backspace if st.focused => st.model.backspace(),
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
                    st.hold = None;
                    st.spent = None;
                    if !f {
                        st.launching = None;
                    }
                    st.drag = None;
                    if f {
                        // Drop stale presses made while another window had focus.
                        continue;
                    }
                }
                Input::Button(_) | Input::Click(_) if !st.focused => {}
                Input::Button(b) if !loading && st.running.is_none() => st.press_or_hold(b),
                Input::Release(b) => st.release(b),
                Input::Click(p) if !loading && st.running.is_none() => {
                    let p = to_pixels(&gfx, p);
                    st.pressed = true;
                    match ui.hit_at(p) {
                        // Player cards may be dragged: decide on release whether it was a click.
                        Some(retrolaunch_core::nav::Hit::Player(i)) if st.model.players.is_some() => {
                            st.drag = Some(Drag { from: i, start: p, pos: p, active: false });
                        }
                        Some(h) => st.click(h),
                        None => {}
                    }
                }
                Input::PointerMove(p) => {
                    let p = to_pixels(&gfx, p);
                    let threshold = 10.0 * ui.k;
                    if let Some(d) = st.drag.as_mut() {
                        d.pos = p;
                        d.active |= (p.x - d.start.x).hypot(p.y - d.start.y) > threshold;
                    }
                }
                Input::Hover(p) => st.hover = p.map(|p| to_pixels(&gfx, p)),
                Input::PointerUp(p) => {
                    st.pressed = false;
                    let p = to_pixels(&gfx, p);
                    if let Some(d) = st.drag.take() {
                        if d.active {
                            let target = ui.hit_at(p);
                            if let Some(retrolaunch_core::nav::Hit::Player(to)) = target {
                                let fx = st.model.drag_players(d.from, to);
                                st.apply(fx);
                            }
                        } else {
                            st.click(retrolaunch_core::nav::Hit::Player(d.from));
                        }
                    }
                }
                _ => {}
            }
        }
        for (a, b) in std::mem::take(&mut st.swaps) {
            st.config.player_order = pads.swap_players(a, b);
            st.save_config();
        }
        if st.identify.is_some_and(|(_, t)| t.elapsed().as_secs_f32() > crate::ui::players::IDENTIFY_SECS) {
            st.identify = None;
        }
        if let Some(t) = st.want_config.take() {
            st.open_mapper(&mut pads, t);
        }
        if std::mem::take(&mut st.raise) {
            gfx.canvas.window_mut().raise();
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
        st.tick_overlay(dt, &mut pads);
        st.notices.tick(dt);
        st.poll_keyboard();
        st.poll_scrape();
        let fx = st.model.tick(dt);
        st.apply(fx);
        gfx.begin_frame();
        let power = st.platform.power_actions();
        let pad_activity = pads.activity();
        let pad_charge = pads.charge_levels();
        let link = st.net_status.as_ref().map(retrolaunch_core::status::link);
        let view = View {
            systems: &st.systems,
            config: &st.config,
            power: &power,
            retrobox: st.retrobox_active(),
            caps: st.caps,
            apps: &st.apps,
            themes: &st.theme_list,
            loading,
            launching: st.launching.as_deref(),
            error: st.scan_error.as_deref(),
            notices: st.notices.visible(),
            pad_activity: &pad_activity,
            pad_charge: &pad_charge,
            link,
            battery: st.battery,
            pads: &st.pad_entries,
            overlay: st.overlay.as_ref(),
            identify: st.identify.map(|(i, _)| i),
            hover: st.hover.map(|p| (p, st.pressed)),
            drag: st.drag.as_ref().filter(|d| d.active).map(|d| (d.from, d.pos)),
        };
        let drawn = Instant::now();
        ui.draw(&mut gfx, &mut st.model, &view, dt);
        if perf_log && drawn.elapsed().as_millis() >= 8 {
            eprintln!("perf: draw took {} ms (menus open: {})", drawn.elapsed().as_millis(), !st.model.menus.is_empty());
        }
        if let Some(v) = st.viewer.as_mut() {
            v.draw(&mut gfx, ui.k);
        }
        let target = if st.focused { 0.0 } else { 1.0 };
        st.dim += (target - st.dim) * (1.0 - (-14.0 * dt).exp());
        if st.dim > 0.01 {
            let (w, h) = gfx.size();
            gfx.fill_rrect(crate::geom::Rect::new(0.0, 0.0, w as f32, h as f32), 0.0, retrolaunch_theme::Color::rgba(0, 0, 0, (st.dim * 255.0) as u8));
        }
        gfx.canvas.present();
        if !std::mem::replace(&mut shown, true) {
            let window = gfx.canvas.window_mut();
            window.show();
            window.raise();
        }
    }
    Ok(())
}

/// Key of the emulator override of a scope in `systems.ini`.
fn emulator_key(scope: &Scope) -> String {
    match scope {
        Scope::Game { system, file } => format!("{system}:{file}"),
        Scope::System(id) => id.clone(),
        Scope::Global => String::new(),
    }
}
