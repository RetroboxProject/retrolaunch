//! Settings pages for network, Bluetooth, audio and display: a pure state
//! machine like the rest of the navigation model. It never touches the OS; it
//! asks for [`Request`]s and receives [`Reply`]s (see [`crate::services`]).
//!
//! Layout follows Batocera EmulationStation's menus: a page of rows with
//! ←/→ to change a value, A to activate, X to forget/remove, Select to refresh.

use crate::services::audio::Direction;
use crate::services::{bluetooth::BtDevice, display, Capabilities, Domain, Reply, Request};
use crate::services::{AudioState, BtState, DisplayState, NetState, WifiNetwork};
use crate::vkeyboard::{Keyboard, Outcome};
use crate::Button;

/// User-visible strings, gathered in one place for translation.
pub mod text {
    pub const NETWORK: &str = "NETWORK";
    pub const WIFI_NETWORKS: &str = "WI-FI NETWORKS";
    pub const BLUETOOTH: &str = "BLUETOOTH";
    pub const AUDIO: &str = "AUDIO";
    pub const DISPLAY: &str = "DISPLAY";
    pub const STATUS: &str = "Status";
    pub const CONNECTED: &str = "Connected";
    pub const ONLINE: &str = "Connected (online)";
    pub const NOT_CONNECTED: &str = "Not connected";
    pub const IP_ADDRESS: &str = "IP address";
    pub const HOSTNAME: &str = "Hostname";
    pub const WIFI: &str = "Wi-Fi";
    pub const WIFI_NETWORKS_ROW: &str = "Wi-Fi networks";
    pub const NO_WIFI_FOUND: &str = "No Wi-Fi networks found";
    pub const REFRESH: &str = "Refresh";
    pub const BLUETOOTH_ROW: &str = "Bluetooth";
    pub const SCAN_DEVICES: &str = "Scan for devices";
    pub const NO_DEVICES: &str = "No Bluetooth devices";
    pub const NO_ADAPTER: &str = "No Bluetooth adapter found";
    pub const OUTPUT: &str = "Output device";
    pub const VOLUME: &str = "Volume";
    pub const MUTE: &str = "Mute";
    pub const INPUT: &str = "Input device";
    pub const INPUT_VOLUME: &str = "Input volume";
    pub const TEST_SOUND: &str = "Test sound";
    pub const NONE: &str = "None";
    pub const SCREEN: &str = "Screen";
    pub const RESOLUTION: &str = "Resolution";
    pub const APPLY: &str = "Apply";
    pub const ON: &str = "On";
    pub const OFF: &str = "Off";
    pub const LOADING: &str = "Loading…";
    pub const SCANNING_WIFI: &str = "Scanning Wi-Fi networks…";
    pub const SCANNING_BT: &str = "Scanning for devices…";
    pub const CONNECTING: &str = "Connecting…";
    pub const WORKING: &str = "Please wait…";
    pub const ALREADY_CONNECTED: &str = "Already connected";
    pub const ENTER_PASSWORD: &str = "Password for";
    pub const FORGET_QUESTION: &str = "Forget this network?";
    pub const REMOVE_QUESTION: &str = "Remove this device?";
    pub const KEEP_RESOLUTION: &str = "Keep this display setting?";
    pub const SAME_MODE: &str = "That screen already uses this resolution";
}

/// Seconds the user has to confirm a new video mode before it reverts.
pub const TRIAL_SECS: f32 = 15.0;
const VOLUME_STEP: u8 = 5;
const VOLUME_MAX: u8 = 100;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Network,
    WifiList,
    Bluetooth,
    Audio,
    Display,
}

impl Page {
    pub fn title(self) -> &'static str {
        match self {
            Page::Network => text::NETWORK,
            Page::WifiList => text::WIFI_NETWORKS,
            Page::Bluetooth => text::BLUETOOTH,
            Page::Audio => text::AUDIO,
            Page::Display => text::DISPLAY,
        }
    }

    /// Is this page's service present?
    pub fn available(self, caps: Capabilities) -> bool {
        match self {
            Page::Network | Page::WifiList => caps.network,
            Page::Bluetooth => caps.bluetooth,
            Page::Audio => caps.audio,
            Page::Display => caps.display,
        }
    }
}

/// How the UI should draw a row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RowKind {
    /// Read-only line.
    Info,
    /// Activates something.
    Action,
    Toggle(bool),
    Slider(u8),
    /// Value that ←/→ cycles.
    Choice,
    Wifi { signal: u8, secure: bool, active: bool, saved: bool },
    Device { connected: bool, paired: bool, gamepad: bool },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub label: String,
    pub value: Option<String>,
    pub kind: RowKind,
}

impl Row {
    fn new(label: impl Into<String>, value: Option<String>, kind: RowKind) -> Self {
        Self { label: label.into(), value, kind }
    }
}

/// What a row does.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Act {
    Nothing,
    ToggleWifi,
    OpenWifiList,
    Wifi(usize),
    ScanWifi,
    TogglePower,
    ScanBt,
    Device(usize),
    CycleSink,
    SinkVolume,
    SinkMute,
    CycleSource,
    SourceVolume,
    SourceMute,
    TestSound,
    CycleOutput,
    CycleResolution,
    ApplyMode,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyPurpose {
    WifiPassword { ssid: String },
}

/// Modal on top of a page.
#[derive(Debug, Clone, PartialEq)]
pub enum Dialog {
    Keyboard { purpose: KeyPurpose, keyboard: Keyboard },
    /// A = yes, B = no.
    Confirm { question: String, subject: String, on_yes: Request },
    /// New video mode on trial: reverts by itself unless confirmed.
    Trial { output: String, previous: String, remaining: f32 },
}

/// What the screen asks of the app.
#[derive(Debug, Clone, PartialEq)]
pub enum Effect {
    Request(Request),
    Toast(String),
}

#[derive(Debug, Clone)]
pub struct Screen {
    /// Page stack with each page's cursor.
    pages: Vec<(Page, usize)>,
    pub net: Option<NetState>,
    pub wifi: Option<Vec<WifiNetwork>>,
    pub bt: Option<BtState>,
    pub audio: Option<AudioState>,
    pub display: Option<DisplayState>,
    pub dialog: Option<Dialog>,
    /// Requests in flight, and what to tell the user while they run.
    pending: u32,
    busy: Option<&'static str>,
    /// SSID being connected, to report the outcome.
    connecting: Option<String>,
    /// Rescan Wi-Fi when the next network reply arrives (after connect/forget).
    rescan: bool,
    /// Selected screen / resolution on the display page (indices into the
    /// output list and its resolutions).
    pick: (usize, usize),
    /// Output and previous mode of an apply in flight.
    trial: Option<(String, String)>,
}

impl Screen {
    /// Opens on `page` and returns the requests that load its data.
    pub fn open(page: Page) -> (Self, Vec<Effect>) {
        let mut s = Screen {
            pages: Vec::new(),
            net: None,
            wifi: None,
            bt: None,
            audio: None,
            display: None,
            dialog: None,
            pending: 0,
            busy: None,
            connecting: None,
            rescan: false,
            pick: (0, 0),
            trial: None,
        };
        let fx = s.push_page(page);
        (s, fx)
    }

    fn push_page(&mut self, page: Page) -> Vec<Effect> {
        self.pages.push((page, 0));
        match page {
            Page::Network => vec![self.request(Request::NetRefresh, text::LOADING)],
            Page::WifiList => vec![self.request(Request::NetScan, text::SCANNING_WIFI)],
            Page::Bluetooth => vec![self.request(Request::BtRefresh, text::LOADING)],
            Page::Audio => vec![self.request(Request::AudioRefresh, text::LOADING)],
            Page::Display => vec![self.request(Request::DisplayRefresh, text::LOADING)],
        }
    }

    fn request(&mut self, r: Request, busy: &'static str) -> Effect {
        self.pending += 1;
        self.busy = Some(busy);
        Effect::Request(r)
    }

    pub fn page(&self) -> Option<Page> {
        self.pages.last().map(|p| p.0)
    }

    pub fn is_closed(&self) -> bool {
        self.pages.is_empty()
    }

    pub fn title(&self) -> &'static str {
        self.page().map_or("", Page::title)
    }

    pub fn cursor(&self) -> usize {
        self.pages.last().map_or(0, |p| p.1)
    }

    /// Does the open dialog take typed text (so the keyboard must not drive navigation)?
    pub fn wants_text(&self) -> bool {
        matches!(self.dialog, Some(Dialog::Keyboard { .. }))
    }

    /// Message while a request runs.
    pub fn busy(&self) -> Option<&'static str> {
        if self.pending > 0 { self.busy } else { None }
    }

    fn set_cursor(&mut self, c: usize) {
        if let Some(p) = self.pages.last_mut() {
            p.1 = c;
        }
    }

    // ------------------------------------------------------------- rows

    fn output_and_modes(&self) -> Option<(&display::Output, Vec<display::Mode>)> {
        let d = self.display.as_ref()?;
        let o = d.outputs.get(self.pick.0.min(d.outputs.len().saturating_sub(1)))?;
        Some((o, display::resolutions(o)))
    }

    fn entries(&self) -> Vec<(Row, Act)> {
        use text::*;
        let onoff = |b: bool| (if b { ON } else { OFF }).to_string();
        let mut v: Vec<(Row, Act)> = Vec::new();
        match self.page() {
            None => {}
            Some(Page::Network) => {
                let Some(n) = &self.net else { return v };
                let status = match (&n.ssid, n.wired) {
                    (Some(s), _) => format!("{s}{}", if n.online { "" } else { " (no internet)" }),
                    (None, true) => (if n.online { ONLINE } else { CONNECTED }).to_string(),
                    (None, false) => NOT_CONNECTED.to_string(),
                };
                v.push((Row::new(STATUS, Some(status), RowKind::Info), Act::Nothing));
                v.push((Row::new(IP_ADDRESS, Some(n.ip.clone().unwrap_or_else(|| "-".into())), RowKind::Info), Act::Nothing));
                v.push((Row::new(HOSTNAME, Some(n.hostname.clone()), RowKind::Info), Act::Nothing));
                if n.wifi_available {
                    v.push((Row::new(WIFI, Some(onoff(n.wifi_enabled)), RowKind::Toggle(n.wifi_enabled)), Act::ToggleWifi));
                    if n.wifi_enabled {
                        v.push((Row::new(WIFI_NETWORKS_ROW, None, RowKind::Action), Act::OpenWifiList));
                    }
                }
            }
            Some(Page::WifiList) => {
                for (i, w) in self.wifi.iter().flatten().enumerate() {
                    let value = w.active.then(|| CONNECTED.to_string());
                    v.push((Row::new(&w.ssid, value, RowKind::Wifi { signal: w.signal, secure: w.secure, active: w.active, saved: w.saved }), Act::Wifi(i)));
                }
                if self.wifi.as_ref().is_some_and(Vec::is_empty) {
                    v.push((Row::new(NO_WIFI_FOUND, None, RowKind::Info), Act::Nothing));
                }
                v.push((Row::new(REFRESH, None, RowKind::Action), Act::ScanWifi));
            }
            Some(Page::Bluetooth) => {
                let Some(b) = &self.bt else { return v };
                if !b.available {
                    v.push((Row::new(NO_ADAPTER, None, RowKind::Info), Act::Nothing));
                    return v;
                }
                v.push((Row::new(BLUETOOTH_ROW, Some(onoff(b.powered)), RowKind::Toggle(b.powered)), Act::TogglePower));
                if b.powered {
                    v.push((Row::new(SCAN_DEVICES, None, RowKind::Action), Act::ScanBt));
                    for (i, d) in b.devices.iter().enumerate() {
                        v.push((Row::new(&d.name, device_value(d), RowKind::Device { connected: d.connected, paired: d.paired, gamepad: d.is_gamepad() }), Act::Device(i)));
                    }
                    if b.devices.is_empty() {
                        v.push((Row::new(NO_DEVICES, None, RowKind::Info), Act::Nothing));
                    }
                }
            }
            Some(Page::Audio) => {
                let Some(a) = &self.audio else { return v };
                let sink = a.default_sink();
                v.push((Row::new(OUTPUT, Some(sink.map_or(NONE.to_string(), |d| d.name.clone())), RowKind::Choice), Act::CycleSink));
                if let Some(d) = sink {
                    v.push((Row::new(VOLUME, Some(format!("{}%", d.volume)), RowKind::Slider(d.volume)), Act::SinkVolume));
                    v.push((Row::new(MUTE, Some(onoff(d.muted)), RowKind::Toggle(d.muted)), Act::SinkMute));
                }
                v.push((Row::new(TEST_SOUND, None, RowKind::Action), Act::TestSound));
                let src = a.default_source();
                v.push((Row::new(INPUT, Some(src.map_or(NONE.to_string(), |d| d.name.clone())), RowKind::Choice), Act::CycleSource));
                if let Some(d) = src {
                    v.push((Row::new(INPUT_VOLUME, Some(format!("{}%", d.volume)), RowKind::Slider(d.volume)), Act::SourceVolume));
                    v.push((Row::new(MUTE, Some(onoff(d.muted)), RowKind::Toggle(d.muted)), Act::SourceMute));
                }
            }
            Some(Page::Display) => {
                if let Some((o, modes)) = self.output_and_modes() {
                    let multi = self.display.as_ref().is_some_and(|d| d.outputs.len() > 1);
                    v.push((Row::new(SCREEN, Some(o.name.clone()), if multi { RowKind::Choice } else { RowKind::Info }), Act::CycleOutput));
                    let m = modes.get(self.pick.1.min(modes.len().saturating_sub(1)));
                    v.push((Row::new(RESOLUTION, m.map(|m| m.label()), RowKind::Choice), Act::CycleResolution));
                    v.push((Row::new(APPLY, None, RowKind::Action), Act::ApplyMode));
                }
            }
        }
        v
    }

    /// Rows of the current page.
    pub fn rows(&self) -> Vec<Row> {
        self.entries().into_iter().map(|(r, _)| r).collect()
    }

    // ------------------------------------------------------------ input

    /// Handles a button press; returns requests/toasts for the app.
    pub fn handle(&mut self, b: Button) -> Vec<Effect> {
        if self.dialog.is_some() {
            return self.handle_dialog(b);
        }
        let n = self.rows().len().max(1);
        let c = self.cursor().min(n - 1);
        match b {
            Button::Up => self.step_cursor(-1),
            Button::Down => self.step_cursor(1),
            Button::B | Button::Start => {
                self.pages.pop();
            }
            Button::Select => return self.refresh(),
            Button::X => return self.secondary(c),
            Button::A => return self.act(c, 0),
            Button::Left => return self.act(c, -1),
            Button::Right => return self.act(c, 1),
            _ => {}
        }
        Vec::new()
    }

    /// Moves the cursor to the next row that does something, wrapping around.
    fn step_cursor(&mut self, dir: isize) {
        let rows = self.rows();
        let n = rows.len();
        let start = self.cursor().min(n.saturating_sub(1));
        for off in 1..=n {
            let i = (start as isize + dir * off as isize).rem_euclid(n as isize) as usize;
            if rows[i].kind != RowKind::Info {
                self.set_cursor(i);
                return;
            }
        }
    }

    /// Keeps the cursor on a row that does something (after data changes).
    fn settle_cursor(&mut self) {
        let rows = self.rows();
        let c = self.cursor().min(rows.len().saturating_sub(1));
        let i = if rows.get(c).is_some_and(|r| r.kind != RowKind::Info) { c } else { rows.iter().position(|r| r.kind != RowKind::Info).unwrap_or(c) };
        self.set_cursor(i);
    }

    /// Mouse/touch: select row `i`; clicking the selected row activates it.
    pub fn pointer(&mut self, i: usize) -> Vec<Effect> {
        if self.dialog.is_some() || i >= self.rows().len() {
            return Vec::new();
        }
        self.set_cursor(i);
        self.act(i, 0)
    }

    /// Physical keyboard text while a keyboard dialog is open.
    pub fn type_text(&mut self, s: &str) {
        if let Some(Dialog::Keyboard { keyboard, .. }) = &mut self.dialog {
            keyboard.type_str(s);
        }
    }

    pub fn backspace(&mut self) {
        if let Some(Dialog::Keyboard { keyboard, .. }) = &mut self.dialog {
            keyboard.backspace();
        }
    }

    /// Focus/activate a key of the on-screen keyboard (pointer input).
    pub fn keyboard_pointer(&mut self, row: usize, col: usize) -> Vec<Effect> {
        let outcome = match &mut self.dialog {
            Some(Dialog::Keyboard { keyboard, .. }) => {
                keyboard.focus(row, col);
                keyboard.activate()
            }
            _ => return Vec::new(),
        };
        self.keyboard_outcome(outcome)
    }

    fn handle_dialog(&mut self, b: Button) -> Vec<Effect> {
        let outcome = match &mut self.dialog {
            Some(Dialog::Keyboard { keyboard, .. }) => Some(keyboard.press(b)),
            _ => None,
        };
        if let Some(o) = outcome {
            return self.keyboard_outcome(o);
        }
        match self.dialog.take() {
            Some(Dialog::Confirm { question, subject, on_yes }) => match b {
                Button::A => {
                    let busy = text::WORKING;
                    self.rescan = matches!(on_yes, Request::NetForget(_));
                    vec![self.request(on_yes, busy)]
                }
                Button::B | Button::Start => Vec::new(),
                _ => {
                    self.dialog = Some(Dialog::Confirm { question, subject, on_yes });
                    Vec::new()
                }
            },
            Some(Dialog::Trial { output, previous, remaining }) => match b {
                Button::A => Vec::new(),
                Button::B => vec![self.request(Request::DisplayApply { output, mode: previous }, text::WORKING)],
                _ => {
                    self.dialog = Some(Dialog::Trial { output, previous, remaining });
                    Vec::new()
                }
            },
            other => {
                self.dialog = other;
                Vec::new()
            }
        }
    }

    fn keyboard_outcome(&mut self, o: Outcome) -> Vec<Effect> {
        match o {
            Outcome::Editing => Vec::new(),
            Outcome::Cancelled => {
                self.dialog = None;
                Vec::new()
            }
            Outcome::Done => match self.dialog.take() {
                Some(Dialog::Keyboard { purpose: KeyPurpose::WifiPassword { ssid }, keyboard }) => {
                    if keyboard.text.is_empty() {
                        return Vec::new();
                    }
                    self.connect(ssid, Some(keyboard.text))
                }
                other => {
                    self.dialog = other;
                    Vec::new()
                }
            },
        }
    }

    fn connect(&mut self, ssid: String, password: Option<String>) -> Vec<Effect> {
        self.connecting = Some(ssid.clone());
        self.rescan = true;
        vec![self.request(Request::NetConnect { ssid, password }, text::CONNECTING)]
    }

    /// Select: reload the current page's data.
    fn refresh(&mut self) -> Vec<Effect> {
        match self.page() {
            Some(Page::WifiList) => vec![self.request(Request::NetScan, text::SCANNING_WIFI)],
            Some(Page::Bluetooth) if self.bt.as_ref().is_some_and(|b| b.powered) => vec![self.request(Request::BtScan, text::SCANNING_BT)],
            _ => Vec::new(),
        }
    }

    /// X: forget a saved network / remove a paired device (asks first).
    fn secondary(&mut self, c: usize) -> Vec<Effect> {
        let Some((_, act)) = self.entries().into_iter().nth(c) else { return Vec::new() };
        match act {
            Act::Wifi(i) => {
                if let Some(w) = self.wifi.as_ref().and_then(|l| l.get(i)).filter(|w| w.saved) {
                    self.dialog = Some(Dialog::Confirm { question: text::FORGET_QUESTION.into(), subject: w.ssid.clone(), on_yes: Request::NetForget(w.ssid.clone()) });
                }
            }
            Act::Device(i) => {
                if let Some(d) = self.bt.as_ref().and_then(|b| b.devices.get(i)).filter(|d| d.paired) {
                    self.dialog = Some(Dialog::Confirm { question: text::REMOVE_QUESTION.into(), subject: d.name.clone(), on_yes: Request::BtRemove(d.address.clone()) });
                }
            }
            _ => {}
        }
        Vec::new()
    }

    /// `dir`: 0 = A (activate), -1/+1 = ←/→.
    fn act(&mut self, c: usize, dir: i32) -> Vec<Effect> {
        let Some((_, act)) = self.entries().into_iter().nth(c) else { return Vec::new() };
        let step = if dir == 0 { 1 } else { dir };
        match act {
            Act::Nothing => Vec::new(),
            Act::ToggleWifi => {
                let on = !self.net.as_ref().is_some_and(|n| n.wifi_enabled);
                vec![self.request(Request::NetSetWifi(on), text::WORKING)]
            }
            Act::OpenWifiList if dir == 0 => self.push_page(Page::WifiList),
            Act::OpenWifiList => Vec::new(),
            Act::ScanWifi if dir == 0 => vec![self.request(Request::NetScan, text::SCANNING_WIFI)],
            Act::ScanWifi => Vec::new(),
            Act::Wifi(i) if dir == 0 => self.pick_wifi(i),
            Act::Wifi(_) => Vec::new(),
            Act::TogglePower => {
                let on = !self.bt.as_ref().is_some_and(|b| b.powered);
                vec![self.request(Request::BtSetPower(on), text::WORKING)]
            }
            Act::ScanBt if dir == 0 => vec![self.request(Request::BtScan, text::SCANNING_BT)],
            Act::ScanBt => Vec::new(),
            Act::Device(i) if dir == 0 => self.pick_device(i),
            Act::Device(_) => Vec::new(),
            Act::CycleSink => self.cycle_audio(Direction::Output, step),
            Act::CycleSource => self.cycle_audio(Direction::Input, step),
            Act::SinkVolume => self.volume(Direction::Output, dir),
            Act::SourceVolume => self.volume(Direction::Input, dir),
            Act::SinkMute => self.mute(Direction::Output),
            Act::SourceMute => self.mute(Direction::Input),
            Act::TestSound if dir == 0 => vec![self.request(Request::AudioTest, text::WORKING)],
            Act::TestSound => Vec::new(),
            Act::CycleOutput => {
                let n = self.display.as_ref().map_or(0, |d| d.outputs.len());
                if n > 1 {
                    self.pick = ((self.pick.0 as i32 + step).rem_euclid(n as i32) as usize, 0);
                    self.pick.1 = self.current_resolution_index();
                }
                Vec::new()
            }
            Act::CycleResolution => {
                let n = self.output_and_modes().map_or(0, |(_, m)| m.len());
                if n > 0 {
                    self.pick.1 = (self.pick.1 as i32 + step).rem_euclid(n as i32) as usize;
                }
                Vec::new()
            }
            Act::ApplyMode if dir == 0 => self.apply_mode(),
            Act::ApplyMode => Vec::new(),
        }
    }

    fn pick_wifi(&mut self, i: usize) -> Vec<Effect> {
        let Some(w) = self.wifi.as_ref().and_then(|l| l.get(i)).cloned() else { return Vec::new() };
        if w.active {
            return vec![Effect::Toast(text::ALREADY_CONNECTED.into())];
        }
        if w.secure && !w.saved {
            self.dialog = Some(Dialog::Keyboard { purpose: KeyPurpose::WifiPassword { ssid: w.ssid }, keyboard: Keyboard::new(true) });
            return Vec::new();
        }
        self.connect(w.ssid, None)
    }

    fn pick_device(&mut self, i: usize) -> Vec<Effect> {
        let Some(d) = self.bt.as_ref().and_then(|b| b.devices.get(i)).cloned() else { return Vec::new() };
        let r = if d.connected { Request::BtDisconnect(d.address) } else { Request::BtConnect(d.address) };
        let busy = if d.connected { text::WORKING } else { text::CONNECTING };
        vec![self.request(r, busy)]
    }

    fn cycle_audio(&mut self, dir: Direction, step: i32) -> Vec<Effect> {
        let Some(a) = &self.audio else { return Vec::new() };
        let list = if dir == Direction::Output { &a.sinks } else { &a.sources };
        if list.len() < 2 {
            return Vec::new();
        }
        let cur = list.iter().position(|d| d.default).unwrap_or(0) as i32;
        let next = &list[(cur + step).rem_euclid(list.len() as i32) as usize];
        let r = Request::AudioSetDefault { dir, id: next.id.clone() };
        vec![self.request(r, text::WORKING)]
    }

    fn default_device(&self, dir: Direction) -> Option<&crate::services::AudioDevice> {
        let a = self.audio.as_ref()?;
        if dir == Direction::Output { a.default_sink() } else { a.default_source() }
    }

    fn volume(&mut self, dir: Direction, step: i32) -> Vec<Effect> {
        if step == 0 {
            return Vec::new();
        }
        let Some(d) = self.default_device(dir) else { return Vec::new() };
        let percent = (i32::from(d.volume) + step * i32::from(VOLUME_STEP)).clamp(0, i32::from(VOLUME_MAX)) as u8;
        let r = Request::AudioSetVolume { dir, id: d.id.clone(), percent };
        // Optimistic update so held ←/→ feels immediate; the reply corrects it.
        if let Some(a) = &mut self.audio {
            let list = if dir == Direction::Output { &mut a.sinks } else { &mut a.sources };
            if let Some(dev) = list.iter_mut().find(|x| x.default) {
                dev.volume = percent;
            }
        }
        vec![self.request(r, text::WORKING)]
    }

    fn mute(&mut self, dir: Direction) -> Vec<Effect> {
        let Some(d) = self.default_device(dir) else { return Vec::new() };
        let r = Request::AudioToggleMute { dir, id: d.id.clone() };
        vec![self.request(r, text::WORKING)]
    }

    fn current_resolution_index(&self) -> usize {
        self.output_and_modes().and_then(|(_, m)| m.iter().position(|x| x.current)).unwrap_or(0)
    }

    fn apply_mode(&mut self) -> Vec<Effect> {
        let Some((o, modes)) = self.output_and_modes() else { return Vec::new() };
        let Some(target) = modes.get(self.pick.1.min(modes.len().saturating_sub(1))) else { return Vec::new() };
        let previous = o.current().map(display::Mode::id);
        if o.primary && target.current {
            return vec![Effect::Toast(text::SAME_MODE.into())];
        }
        let (output, mode) = (o.name.clone(), target.id());
        // Without a known current mode there is nothing to revert to; fall back to the target.
        self.trial = Some((output.clone(), previous.unwrap_or_else(|| mode.clone())));
        vec![self.request(Request::DisplayApply { output, mode }, text::WORKING)]
    }

    // ----------------------------------------------------------- replies

    /// Feeds a service reply into the page data.
    pub fn reply(&mut self, r: Reply) -> Vec<Effect> {
        self.pending = self.pending.saturating_sub(1);
        let mut fx = Vec::new();
        match r {
            Reply::Net(s) => {
                if let Some(ssid) = self.connecting.take() {
                    let msg = if s.ssid.as_deref() == Some(ssid.as_str()) { format!("{}: {ssid}", text::CONNECTED) } else { format!("Could not connect to {ssid}") };
                    fx.push(Effect::Toast(msg));
                }
                self.net = Some(s);
                if std::mem::take(&mut self.rescan) && self.page() == Some(Page::WifiList) {
                    fx.push(self.request(Request::NetScan, text::SCANNING_WIFI));
                }
            }
            Reply::Wifi(l) => self.wifi = Some(l),
            Reply::Bt(s) => self.bt = Some(s),
            Reply::Audio(s) => self.audio = Some(s),
            Reply::Display(s) => {
                let first = self.display.is_none();
                self.display = Some(s);
                if first || self.trial.is_some() {
                    self.pick.0 = self.display.as_ref().and_then(|d| d.outputs.iter().position(|o| o.primary)).unwrap_or(0);
                    self.pick.1 = self.current_resolution_index();
                }
                if let Some((output, previous)) = self.trial.take() {
                    self.dialog = Some(Dialog::Trial { output, previous, remaining: TRIAL_SECS });
                }
            }
            Reply::Failed { domain, message } => {
                self.connecting = None;
                self.rescan = false;
                if domain == Domain::Display {
                    self.trial = None;
                }
                fx.push(Effect::Toast(message));
            }
        }
        self.settle_cursor();
        fx
    }

    /// Advances timers (the video-mode trial).
    pub fn tick(&mut self, dt: f32) -> Vec<Effect> {
        let expired = match &mut self.dialog {
            Some(Dialog::Trial { remaining, .. }) => {
                *remaining -= dt;
                *remaining <= 0.0
            }
            _ => false,
        };
        if !expired {
            return Vec::new();
        }
        match self.dialog.take() {
            Some(Dialog::Trial { output, previous, .. }) => vec![self.request(Request::DisplayApply { output, mode: previous }, text::WORKING)],
            other => {
                self.dialog = other;
                Vec::new()
            }
        }
    }
}

fn device_value(d: &BtDevice) -> Option<String> {
    Some(
        match (d.connected, d.paired) {
            (true, _) => "Connected",
            (false, true) => "Paired",
            (false, false) => "",
        }
        .to_string(),
    )
    .filter(|s| !s.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::audio::AudioDevice;
    use crate::services::display::{Mode, Output};

    fn net(ssid: Option<&str>) -> NetState {
        NetState { wifi_available: true, wifi_enabled: true, ssid: ssid.map(String::from), ip: Some("10.0.0.2".into()), hostname: "pc".into(), online: true, wired: false }
    }

    fn wifi(ssid: &str, secure: bool, saved: bool, active: bool) -> WifiNetwork {
        WifiNetwork { ssid: ssid.into(), signal: 80, secure, active, saved }
    }

    fn requests(fx: &[Effect]) -> Vec<&Request> {
        fx.iter().filter_map(|e| if let Effect::Request(r) = e { Some(r) } else { None }).collect()
    }

    fn open(page: Page) -> Screen {
        let (s, fx) = Screen::open(page);
        assert_eq!(requests(&fx).len(), 1);
        s
    }

    #[test]
    fn opening_asks_for_data_and_shows_busy() {
        let (s, fx) = Screen::open(Page::Network);
        assert_eq!(requests(&fx), [&Request::NetRefresh]);
        assert_eq!(s.busy(), Some(text::LOADING));
    }

    #[test]
    fn network_page_rows_and_wifi_toggle() {
        let mut s = open(Page::Network);
        s.reply(Reply::Net(net(Some("Home"))));
        assert_eq!(s.busy(), None);
        let rows = s.rows();
        assert_eq!(rows[0].value.as_deref(), Some("Home"));
        assert_eq!(rows[1].value.as_deref(), Some("10.0.0.2"));
        // The cursor starts on the first row that does something: the Wi-Fi toggle.
        let fx = s.handle(Button::Left);
        assert_eq!(requests(&fx), [&Request::NetSetWifi(false)]);
    }

    #[test]
    fn wifi_row_hidden_when_disabled() {
        let mut s = open(Page::Network);
        let mut n = net(None);
        n.wifi_enabled = false;
        s.reply(Reply::Net(n));
        assert!(!s.rows().iter().any(|r| r.label == text::WIFI_NETWORKS_ROW));
    }

    #[test]
    fn opens_wifi_list_and_scans() {
        let mut s = open(Page::Network);
        s.reply(Reply::Net(net(None)));
        s.handle(Button::Down);
        let fx = s.handle(Button::A);
        assert_eq!(requests(&fx), [&Request::NetScan]);
        assert_eq!(s.page(), Some(Page::WifiList));
        // Back returns to the network page.
        s.handle(Button::B);
        assert_eq!(s.page(), Some(Page::Network));
        s.handle(Button::B);
        assert!(s.is_closed());
    }

    #[test]
    fn secure_unsaved_network_asks_for_password() {
        let mut s = open(Page::WifiList);
        s.reply(Reply::Wifi(vec![wifi("Cafe", true, false, false)]));
        assert!(s.handle(Button::A).is_empty());
        assert!(matches!(s.dialog, Some(Dialog::Keyboard { .. })));
        s.type_text("hunter2");
        let fx = s.handle(Button::Start);
        assert_eq!(requests(&fx), [&Request::NetConnect { ssid: "Cafe".into(), password: Some("hunter2".into()) }]);
        assert!(s.dialog.is_none());
    }

    #[test]
    fn empty_password_does_not_connect() {
        let mut s = open(Page::WifiList);
        s.reply(Reply::Wifi(vec![wifi("Cafe", true, false, false)]));
        s.handle(Button::A);
        assert!(s.handle(Button::Start).is_empty());
    }

    #[test]
    fn saved_or_open_network_connects_directly() {
        let mut s = open(Page::WifiList);
        s.reply(Reply::Wifi(vec![wifi("Home", true, true, false), wifi("Open", false, false, false)]));
        let fx = s.handle(Button::A);
        assert_eq!(requests(&fx), [&Request::NetConnect { ssid: "Home".into(), password: None }]);
        s.handle(Button::Down);
        let fx = s.handle(Button::A);
        assert_eq!(requests(&fx), [&Request::NetConnect { ssid: "Open".into(), password: None }]);
    }

    #[test]
    fn active_network_only_toasts() {
        let mut s = open(Page::WifiList);
        s.reply(Reply::Wifi(vec![wifi("Home", true, true, true)]));
        let fx = s.handle(Button::A);
        assert_eq!(fx, [Effect::Toast(text::ALREADY_CONNECTED.into())]);
    }

    #[test]
    fn connect_outcome_is_reported_and_list_rescanned() {
        let mut s = open(Page::WifiList);
        s.reply(Reply::Wifi(vec![wifi("Home", true, true, false)]));
        s.handle(Button::A);
        let fx = s.reply(Reply::Net(net(Some("Home"))));
        assert!(fx.iter().any(|e| matches!(e, Effect::Toast(t) if t.contains("Home"))));
        assert_eq!(requests(&fx), [&Request::NetScan]);
    }

    #[test]
    fn failed_connect_toasts_the_reason() {
        let mut s = open(Page::WifiList);
        s.reply(Reply::Wifi(vec![wifi("Home", true, true, false)]));
        s.handle(Button::A);
        let fx = s.reply(Reply::Failed { domain: Domain::Network, message: "wrong password".into() });
        assert_eq!(fx, [Effect::Toast("wrong password".into())]);
        assert_eq!(s.busy(), None);
    }

    #[test]
    fn forget_asks_for_confirmation() {
        let mut s = open(Page::WifiList);
        s.reply(Reply::Wifi(vec![wifi("Home", true, true, false)]));
        assert!(s.handle(Button::X).is_empty());
        assert!(matches!(s.dialog, Some(Dialog::Confirm { .. })));
        // B declines.
        s.handle(Button::B);
        assert!(s.dialog.is_none());
        s.handle(Button::X);
        let fx = s.handle(Button::A);
        assert_eq!(requests(&fx), [&Request::NetForget("Home".into())]);
    }

    #[test]
    fn forget_ignores_unsaved_networks() {
        let mut s = open(Page::WifiList);
        s.reply(Reply::Wifi(vec![wifi("Cafe", true, false, false)]));
        s.handle(Button::X);
        assert!(s.dialog.is_none());
    }

    fn dev(name: &str, paired: bool, connected: bool) -> BtDevice {
        BtDevice { address: "AA:BB:CC:DD:EE:FF".into(), name: name.into(), paired, connected, icon: "input-gaming".into() }
    }

    #[test]
    fn bluetooth_toggle_scan_and_device_actions() {
        let mut s = open(Page::Bluetooth);
        s.reply(Reply::Bt(BtState { available: true, powered: true, devices: vec![dev("Pad", true, false), dev("Buds", true, true)] }));
        // Row 0: toggle; row 1: scan; rows 2..: devices.
        let fx = s.handle(Button::Right);
        assert_eq!(requests(&fx), [&Request::BtSetPower(false)]);
        s.handle(Button::Down);
        assert_eq!(requests(&s.handle(Button::A)), [&Request::BtScan]);
        s.handle(Button::Down);
        assert_eq!(requests(&s.handle(Button::A)), [&Request::BtConnect("AA:BB:CC:DD:EE:FF".into())]);
        s.handle(Button::Down);
        assert_eq!(requests(&s.handle(Button::A)), [&Request::BtDisconnect("AA:BB:CC:DD:EE:FF".into())]);
        s.handle(Button::X);
        assert!(matches!(s.dialog, Some(Dialog::Confirm { on_yes: Request::BtRemove(_), .. })));
    }

    #[test]
    fn bluetooth_without_adapter_or_power() {
        let mut s = open(Page::Bluetooth);
        s.reply(Reply::Bt(BtState::default()));
        assert_eq!(s.rows()[0].label, text::NO_ADAPTER);
        s.reply(Reply::Bt(BtState { available: true, powered: false, devices: vec![] }));
        assert_eq!(s.rows().len(), 1);
        assert!(s.handle(Button::Select).is_empty());
    }

    fn audio_state() -> AudioState {
        let d = |id: &str, name: &str, vol, def| AudioDevice { id: id.into(), name: name.into(), volume: vol, muted: false, default: def };
        AudioState { sinks: vec![d("1", "Analog", 35, false), d("2", "HDMI", 40, true)], sources: vec![d("9", "Mic", 20, true)] }
    }

    #[test]
    fn audio_volume_steps_and_clamps() {
        let mut s = open(Page::Audio);
        s.reply(Reply::Audio(audio_state()));
        s.handle(Button::Down); // volume
        let fx = s.handle(Button::Right);
        assert_eq!(requests(&fx), [&Request::AudioSetVolume { dir: Direction::Output, id: "2".into(), percent: 45 }]);
        // Optimistic update.
        assert_eq!(s.rows()[1].kind, RowKind::Slider(45));
        for _ in 0..30 {
            s.handle(Button::Right);
        }
        assert_eq!(s.rows()[1].kind, RowKind::Slider(100));
        for _ in 0..30 {
            s.handle(Button::Left);
        }
        assert_eq!(s.rows()[1].kind, RowKind::Slider(0));
    }

    #[test]
    fn audio_cycles_output_and_tests_sound() {
        let mut s = open(Page::Audio);
        s.reply(Reply::Audio(audio_state()));
        let fx = s.handle(Button::A);
        assert_eq!(requests(&fx), [&Request::AudioSetDefault { dir: Direction::Output, id: "1".into() }]);
        // Rows: output, volume, mute, test.
        for _ in 0..3 {
            s.handle(Button::Down);
        }
        assert_eq!(requests(&s.handle(Button::A)), [&Request::AudioTest]);
    }

    #[test]
    fn audio_mute_toggle() {
        let mut s = open(Page::Audio);
        s.reply(Reply::Audio(audio_state()));
        s.handle(Button::Down);
        s.handle(Button::Down);
        let fx = s.handle(Button::A);
        assert_eq!(requests(&fx), [&Request::AudioToggleMute { dir: Direction::Output, id: "2".into() }]);
    }

    fn display_state() -> DisplayState {
        let m = |w, h, cur| Mode { width: w, height: h, refresh: 60.0, current: cur, preferred: false };
        DisplayState {
            outputs: vec![
                Output { name: "HDMI-1".into(), primary: true, modes: vec![m(1920, 1080, true), m(1280, 720, false)] },
                Output { name: "DP-1".into(), primary: false, modes: vec![m(2560, 1440, true)] },
            ],
        }
    }

    #[test]
    fn display_picks_current_and_applies_with_trial() {
        let mut s = open(Page::Display);
        s.reply(Reply::Display(display_state()));
        let rows = s.rows();
        assert_eq!(rows[0].value.as_deref(), Some("HDMI-1"));
        assert_eq!(rows[1].value.as_deref(), Some("1920x1080 (60 Hz)"));
        s.handle(Button::Down);
        s.handle(Button::Right); // 1280x720
        s.handle(Button::Down);
        let fx = s.handle(Button::A);
        assert_eq!(requests(&fx), [&Request::DisplayApply { output: "HDMI-1".into(), mode: "1280x720@60.00".into() }]);
        // The reply starts the trial; no answer reverts after the timeout.
        s.reply(Reply::Display(display_state()));
        assert!(matches!(s.dialog, Some(Dialog::Trial { .. })));
        assert!(s.tick(TRIAL_SECS - 1.0).is_empty());
        let fx = s.tick(2.0);
        assert_eq!(requests(&fx), [&Request::DisplayApply { output: "HDMI-1".into(), mode: "1920x1080@60.00".into() }]);
        assert!(s.dialog.is_none());
    }

    #[test]
    fn trial_keep_and_revert() {
        let mut s = open(Page::Display);
        s.reply(Reply::Display(display_state()));
        s.handle(Button::Down);
        s.handle(Button::Right);
        s.handle(Button::Down);
        s.handle(Button::A);
        s.reply(Reply::Display(display_state()));
        // A keeps: no further request, dialog gone.
        assert!(s.handle(Button::A).is_empty());
        assert!(s.dialog.is_none());
        // Again (the fake state still reports the old mode), but B reverts.
        s.handle(Button::Up);
        s.handle(Button::Right);
        s.handle(Button::Down);
        s.handle(Button::A);
        s.reply(Reply::Display(display_state()));
        let fx = s.handle(Button::B);
        assert_eq!(requests(&fx).len(), 1);
    }

    #[test]
    fn applying_the_same_mode_is_a_noop() {
        let mut s = open(Page::Display);
        s.reply(Reply::Display(display_state()));
        s.handle(Button::Down);
        s.handle(Button::Down);
        let fx = s.handle(Button::A);
        assert_eq!(fx, [Effect::Toast(text::SAME_MODE.into())]);
    }

    #[test]
    fn switching_screen_resets_resolution_to_its_current_mode() {
        let mut s = open(Page::Display);
        s.reply(Reply::Display(display_state()));
        s.handle(Button::Right);
        assert_eq!(s.rows()[0].value.as_deref(), Some("DP-1"));
        assert_eq!(s.rows()[1].value.as_deref(), Some("2560x1440 (60 Hz)"));
    }

    #[test]
    fn failed_apply_does_not_start_trial() {
        let mut s = open(Page::Display);
        s.reply(Reply::Display(display_state()));
        s.handle(Button::Down);
        s.handle(Button::Right);
        s.handle(Button::Down);
        s.handle(Button::A);
        s.reply(Reply::Failed { domain: Domain::Display, message: "nope".into() });
        s.reply(Reply::Display(display_state()));
        assert!(s.dialog.is_none());
    }

    #[test]
    fn pointer_selects_then_activates() {
        let mut s = open(Page::Audio);
        s.reply(Reply::Audio(audio_state()));
        let fx = s.pointer(3);
        assert_eq!(requests(&fx), [&Request::AudioTest]);
        assert_eq!(s.cursor(), 3);
    }

    #[test]
    fn cursor_skips_read_only_rows() {
        let mut s = open(Page::Network);
        s.reply(Reply::Net(net(Some("Home"))));
        // Rows: status, ip, hostname (read-only), Wi-Fi toggle, networks.
        assert_eq!(s.cursor(), 3);
        s.handle(Button::Up);
        assert_eq!(s.cursor(), 4, "wraps past the read-only rows");
        s.handle(Button::Down);
        assert_eq!(s.cursor(), 3);
    }

    #[test]
    fn page_availability() {
        let caps = Capabilities { network: true, ..Capabilities::default() };
        assert!(Page::WifiList.available(caps));
        assert!(!Page::Audio.available(caps));
    }
}
