//! Settings pages for network, Bluetooth, audio and display: a pure state
//! machine like the rest of the navigation model. It never touches the OS; it
//! asks for [`Request`]s and receives [`Reply`]s (see [`crate::services`]).
//!
//! Layout follows Batocera EmulationStation's menus: a page of rows with
//! ←/→ to change a value, A to activate, X to forget/remove, Select to refresh.

use crate::services::audio::Direction;
use crate::services::{bluetooth::BtDevice, display, Capabilities, Domain, Reply, Request};
use crate::services::{AudioState, BtState, DisplayState, NetState, WifiNetwork};
use crate::cards;
use crate::vkeyboard::{Keyboard, Outcome};
use crate::Button;

/// User-visible strings, gathered in one place for translation.
pub mod text {
    pub const NETWORK: &str = "NETWORK";
    pub const WIFI_NETWORKS: &str = "WI-FI NETWORKS";
    pub const BLUETOOTH: &str = "BLUETOOTH";
    pub const AVAILABLE_DEVICES: &str = "AVAILABLE DEVICES";
    pub const NO_NEW_DEVICES: &str = "No new devices found";
    pub const AVAILABLE: &str = "AVAILABLE";
    pub const DEVICE_LIST: &str = "Device list";
    pub const ETHERNET: &str = "Ethernet";
    pub const ENABLED: &str = "Enabled";
    pub const DISABLED: &str = "Disabled";
    pub const NO_NETWORK: &str = "No network";
    pub const WIFI_OFF: &str = "Wi-Fi is off";
    pub const CONNECTING_BADGE: &str = "Connecting";
    pub const AVAILABLE_WIFI: &str = "Available Wi-Fi";
    pub const NETWORK_LIST: &str = "Network list ›";
    pub const AVAILABLE_DEVICES_CARD: &str = "Available devices";
    pub const DEVICES_LIST_HINT: &str = "Device list ›";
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
    pub const NO_INTERNET: &str = "No internet";
    pub const WIRED: &str = "Wired";
    pub const DISCONNECTED: &str = "Disconnected";
    pub const CHOOSE_NETWORK: &str = "Choose a network";
    pub const BT_OFF: &str = "Bluetooth is off";
    pub const OUTPUT_LABEL: &str = "OUTPUT";
    pub const INPUT_LABEL: &str = "INPUT";
    pub const DEVICE: &str = "Device";
    pub const MUTED: &str = "Muted";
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
    /// New devices found by a scan.
    BluetoothList,
    Audio,
    Display,
}

impl Page {
    pub fn title(self) -> &'static str {
        match self {
            Page::Network => text::NETWORK,
            Page::WifiList => text::WIFI_NETWORKS,
            Page::Bluetooth => text::BLUETOOTH,
            Page::BluetoothList => text::AVAILABLE_DEVICES,
            Page::Audio => text::AUDIO,
            Page::Display => text::DISPLAY,
        }
    }

    /// Is this page's service present?
    pub fn available(self, caps: Capabilities) -> bool {
        match self {
            Page::Network | Page::WifiList => caps.network,
            Page::Bluetooth | Page::BluetoothList => caps.bluetooth,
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

/// What a row, card or control does.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Act {
    Nothing,
    ToggleWifi,
    ToggleEthernet,
    OpenWifiList,
    OpenBtList,
    Wifi(usize),
    ScanWifi,
    TogglePower,
    ScanBt,
    Device(usize),
    CycleDevice(Direction),
    Volume(Direction),
    Mute(Direction),
    TestSound,
    CycleOutput,
    CycleResolution,
    ApplyMode,
}

/// Emphasis of a card's badge.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Good,
    Neutral,
    Info,
}

/// Large glyph of a card; the UI maps it to an icon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CardIcon {
    Speaker,
    Mic,
    Wifi,
    Ethernet,
    Gamepad,
    Headset,
    Keyboard,
    Bluetooth,
    Device,
}

/// A focusable card (same widget as the Players cards).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card {
    /// Small caps title above the icon (`OUTPUT`); may be empty.
    pub label: String,
    pub icon: CardIcon,
    pub name: String,
    /// Large value under the name (`41%`).
    pub value: Option<String>,
    /// Secondary text lines.
    pub lines: Vec<String>,
    pub badge: Option<(String, Tone)>,
    /// Draw muted (disconnected, muted…).
    pub dim: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ControlKind {
    /// `< value >`
    Choice,
    /// Percentage bar.
    Slider(u8),
    /// On/off switch.
    Toggle(bool),
}

/// A contextual control below the cards, bound to the focused card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Control {
    pub label: String,
    pub value: String,
    pub kind: ControlKind,
}

/// A page made of a row of cards and optional controls (max two focus levels).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardPage {
    pub subtitle: String,
    pub cards: Vec<Card>,
    pub controls: Vec<Control>,
    pub cursor: usize,
    /// `Some(i)` while focus is on control `i` instead of the cards.
    pub control: Option<usize>,
    /// Shown instead of cards when there are none.
    pub empty: Option<String>,
}

/// What the UI draws for the current page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Body {
    Rows(Vec<Row>),
    Cards(CardPage),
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
    /// Focus on a card page's controls row (`Some(i)`) instead of its cards.
    ctrl: Option<usize>,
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
            ctrl: None,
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
            Page::BluetoothList => vec![self.request(Request::BtScan, text::SCANNING_BT)],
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

    /// Button prompts for the global footer, so pages carry no help text of their own.
    pub fn hints(&self) -> Vec<(&'static str, &'static str)> {
        match &self.dialog {
            Some(Dialog::Keyboard { keyboard, .. }) => {
                return vec![("A", "Type"), ("X", "Delete"), ("Y", "Space"), ("Select", if keyboard.masked { "Show" } else { "Shift" }), ("Start", "OK"), ("B", "Cancel")];
            }
            Some(Dialog::Confirm { .. }) => return vec![("A", "Yes"), ("B", "No")],
            Some(Dialog::Trial { .. }) => return vec![("A", "Keep"), ("B", "Revert")],
            None => {}
        }
        let mut h: Vec<(&'static str, &'static str)> = Vec::new();
        match self.page() {
            Some(Page::Network) => {
                h.push(("A", "Select"));
                if self.net.as_ref().is_some_and(|n| n.wifi_available) {
                    h.push(("Y", "Wi-Fi on/off"));
                }
            }
            Some(Page::WifiList) => h.extend([("A", "Connect"), ("X", "Forget"), ("Select", "Refresh")]),
            Some(Page::Bluetooth) => h.extend([("A", "Connect"), ("X", "Scan"), ("Y", "On/off"), ("Select", "Forget")]),
            Some(Page::BluetoothList) => h.extend([("A", "Pair"), ("Select", "Refresh")]),
            Some(Page::Audio) => h.extend([("A", "Select"), ("X", "Mute"), ("Y", "Test sound")]),
            Some(Page::Display) => h.extend([("< >", "Change"), ("A", "Apply")]),
            None => {}
        }
        h.push(("B", "Back"));
        h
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

    /// Rows of a list page (Wi-Fi networks, Display); card pages have none.
    fn entries(&self) -> Vec<(Row, Act)> {
        use text::*;
        let mut v: Vec<(Row, Act)> = Vec::new();
        match self.page() {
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
            Some(Page::BluetoothList) => {
                for (i, d) in self.bt.iter().flat_map(|b| b.devices.iter().enumerate()).filter(|(_, d)| !d.paired) {
                    let kind = device_card(d).lines.first().cloned();
                    v.push((Row::new(&d.name, kind, RowKind::Device { connected: d.connected, paired: d.paired, gamepad: d.is_gamepad() }), Act::Device(i)));
                }
                if self.bt.as_ref().is_some_and(|b| b.devices.iter().all(|d| d.paired)) {
                    v.push((Row::new(NO_NEW_DEVICES, None, RowKind::Info), Act::Nothing));
                }
                v.push((Row::new(REFRESH, None, RowKind::Action), Act::ScanBt));
            }
            Some(Page::Display) => {
                if let Some((o, modes)) = self.output_and_modes() {
                    let multi = self.display.as_ref().is_some_and(|d| d.outputs.len() > 1);
                    v.push((Row::new(SCREEN, Some(o.name.clone()), if multi { RowKind::Choice } else { RowKind::Info }), Act::CycleOutput));
                    let m = modes.get(self.pick.1.min(modes.len().saturating_sub(1)));
                    v.push((Row::new(RESOLUTION, m.map(|m| m.label()), RowKind::Choice), Act::CycleResolution));
                }
            }
            _ => {}
        }
        v
    }

    fn is_card_page(&self) -> bool {
        matches!(self.page(), Some(Page::Network | Page::Bluetooth | Page::Audio))
    }

    /// What the UI should draw for the current page.
    pub fn body(&self) -> Body {
        if self.is_card_page() { Body::Cards(self.card_layout().0) } else { Body::Rows(self.rows()) }
    }

    /// Card page with the action behind each card and control.
    fn card_layout(&self) -> (CardPage, Vec<Act>, Vec<Act>) {
        use text::*;
        let mut page = CardPage { subtitle: String::new(), cards: vec![], controls: vec![], cursor: self.cursor(), control: self.ctrl, empty: None };
        let (mut card_acts, mut ctrl_acts) = (Vec::new(), Vec::new());
        let loading = |data_missing: bool| data_missing.then(|| LOADING.to_string());
        match self.page() {
            Some(Page::Network) => match &self.net {
                None => page.empty = loading(true),
                Some(n) => {
                    let host = (!n.hostname.is_empty()).then(|| n.hostname.clone());
                    let detail = |ip: &Option<String>, extra: Option<String>| -> Vec<String> {
                        let line = [ip.clone(), extra].into_iter().flatten().collect::<Vec<_>>().join(" · ");
                        if line.is_empty() { vec![] } else { vec![line] }
                    };
                    // Ethernet first, and only while a cable is plugged in.
                    if let Some(e) = &n.ethernet {
                        let speed = e.speed_mbps.map(|m| if m >= 1000 { format!("{} Gbps", m / 1000) } else { format!("{m} Mbps") });
                        let (state, tone) = match (e.enabled, e.ip.is_some()) {
                            (true, true) if n.online => (CONNECTED, Tone::Good),
                            (true, true) => (NO_INTERNET, Tone::Neutral),
                            (true, false) => (CONNECTING_BADGE, Tone::Info),
                            (false, _) => (DISABLED, Tone::Neutral),
                        };
                        page.cards.push(Card { label: ETHERNET.to_uppercase(), icon: CardIcon::Ethernet, name: WIRED.into(), value: None, lines: detail(&e.ip, speed.or_else(|| host.clone())), badge: Some((state.into(), tone)), dim: !e.enabled });
                        card_acts.push(Act::Nothing);
                        page.controls.push(Control { label: ETHERNET.into(), value: (if e.enabled { ENABLED } else { DISABLED }).into(), kind: ControlKind::Toggle(e.enabled) });
                        ctrl_acts.push(Act::ToggleEthernet);
                    }
                    if n.wifi_available {
                        let usable = n.wifi_enabled;
                        let (name, state, tone) = match (&n.ssid, usable) {
                            (Some(ssid), _) => (ssid.clone(), if n.online { CONNECTED } else { NO_INTERNET }, if n.online { Tone::Good } else { Tone::Neutral }),
                            (None, true) => (NOT_CONNECTED.to_string(), DISCONNECTED, Tone::Neutral),
                            (None, false) => (WIFI_OFF.to_string(), OFF, Tone::Neutral),
                        };
                        page.cards.push(Card { label: WIFI.to_uppercase(), icon: CardIcon::Wifi, name, value: None, lines: detail(&n.wifi_ip, host.clone()), badge: Some((state.into(), tone)), dim: n.ssid.is_none() });
                        card_acts.push(if usable { Act::OpenWifiList } else { Act::Nothing });
                        page.controls.push(Control { label: WIFI.into(), value: (if n.wifi_enabled { ON } else { OFF }).into(), kind: ControlKind::Toggle(n.wifi_enabled) });
                        ctrl_acts.push(Act::ToggleWifi);
                    }
                    if page.cards.is_empty() {
                        page.cards.push(Card { label: STATUS.to_uppercase(), icon: CardIcon::Wifi, name: NO_NETWORK.into(), value: None, lines: detail(&None, host), badge: Some((DISCONNECTED.into(), Tone::Neutral)), dim: true });
                        card_acts.push(Act::Nothing);
                    }
                }
            },
            Some(Page::Bluetooth) => match &self.bt {
                None => page.empty = loading(true),
                Some(b) if !b.available => page.empty = Some(NO_ADAPTER.into()),
                Some(b) => {
                    if self.busy() == Some(SCANNING_BT) {
                        page.subtitle = SCANNING_BT.into();
                    }
                    if b.powered {
                        // Known devices first, then the entry to the list of new ones.
                        for (i, d) in b.devices.iter().enumerate().filter(|(_, d)| d.paired || d.connected) {
                            page.cards.push(device_card(d));
                            card_acts.push(Act::Device(i));
                        }
                        let new = b.devices.iter().filter(|d| !d.paired && !d.connected).count();
                        let badge = (new > 0).then(|| (format!("{new} new"), Tone::Info));
                        page.cards.push(Card { label: AVAILABLE.into(), icon: CardIcon::Bluetooth, name: AVAILABLE_DEVICES_CARD.into(), value: None, lines: vec![DEVICES_LIST_HINT.into()], badge, dim: false });
                        card_acts.push(Act::OpenBtList);
                    } else {
                        page.empty = Some(BT_OFF.into());
                    }
                    page.controls.push(Control { label: BLUETOOTH_ROW.into(), value: (if b.powered { ON } else { OFF }).into(), kind: ControlKind::Toggle(b.powered) });
                    ctrl_acts.push(Act::TogglePower);
                }
            },
            Some(Page::Audio) => {
                match &self.audio {
                    None => page.empty = loading(true),
                    Some(a) => {
                        for (dir, label, icon) in [(Direction::Output, OUTPUT_LABEL, CardIcon::Speaker), (Direction::Input, INPUT_LABEL, CardIcon::Mic)] {
                            let dev = if dir == Direction::Output { a.default_sink() } else { a.default_source() };
                            let (name, value, dim) = match dev {
                                Some(d) => (d.name.clone(), Some(if d.muted { MUTED.to_string() } else { format!("{}%", d.volume) }), d.muted),
                                None => (NONE.to_string(), None, true),
                            };
                            page.cards.push(Card { label: label.into(), icon, name, value, lines: vec![], badge: None, dim });
                            // Selecting the card toggles the mute of that device.
                            card_acts.push(Act::Mute(dir));
                        }
                        let dir = if self.cursor() == 0 { Direction::Output } else { Direction::Input };
                        if let Some(d) = if dir == Direction::Output { a.default_sink() } else { a.default_source() } {
                            page.controls.push(Control { label: DEVICE.into(), value: d.name.clone(), kind: ControlKind::Choice });
                            ctrl_acts.push(Act::CycleDevice(dir));
                            page.controls.push(Control { label: VOLUME.into(), value: format!("{}%", d.volume), kind: ControlKind::Slider(d.volume) });
                            ctrl_acts.push(Act::Volume(dir));
                        }
                    }
                }
            }
            _ => {}
        }
        page.cursor = page.cursor.min(page.cards.len().saturating_sub(1));
        // With no cards (Bluetooth off) the toggle below is all there is: focus it.
        page.control = self.ctrl.filter(|i| *i < page.controls.len()).or_else(|| (page.cards.is_empty() && !page.controls.is_empty()).then_some(0));
        (page, card_acts, ctrl_acts)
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
        if self.is_card_page() {
            return self.handle_cards(b);
        }
        let n = self.rows().len().max(1);
        let c = self.cursor().min(n - 1);
        match b {
            Button::Up => self.step_cursor(-1),
            Button::Down => self.step_cursor(1),
            // Start on the display page is the modal's Apply button.
            Button::Start if self.page() == Some(Page::Display) => return self.run_act(Act::ApplyMode, 0),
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

    /// Buttons on a card page: ←/→ between cards (or adjust the focused control),
    /// ↓/↑ between the cards and their controls, A activate, X/Y/Select page shortcuts.
    fn handle_cards(&mut self, b: Button) -> Vec<Effect> {
        let (page, card_acts, ctrl_acts) = self.card_layout();
        let (n, nk) = (page.cards.len(), page.controls.len());
        match b {
            Button::Left | Button::Right => {
                let dir = if b == Button::Left { -1 } else { 1 };
                match page.control {
                    Some(i) => return self.run_act(ctrl_acts.get(i).cloned().unwrap_or(Act::Nothing), dir),
                    None => {
                        if let Some(t) = cards::grid_target(page.cursor, n, n.max(1), b) {
                            self.set_cursor(t);
                        }
                    }
                }
            }
            Button::Down => match page.control {
                None if nk > 0 && n > 0 => self.ctrl = Some(0),
                Some(i) if i + 1 < nk => self.ctrl = Some(i + 1),
                _ => {}
            },
            Button::Up => self.ctrl = match page.control {
                Some(0) | None => None,
                Some(i) => Some(i - 1),
            },
            Button::A => {
                let act = match page.control {
                    Some(i) => ctrl_acts.get(i),
                    None => card_acts.get(page.cursor),
                };
                return self.run_act(act.cloned().unwrap_or(Act::Nothing), 0);
            }
            Button::B | Button::Start => {
                self.ctrl = None;
                self.pages.pop();
            }
            Button::X | Button::Y | Button::Select => return self.card_shortcut(b, page.cursor, &card_acts),
            _ => {}
        }
        Vec::new()
    }

    /// X / Y / Select on a card page (see the hint line of each page).
    fn card_shortcut(&mut self, b: Button, cursor: usize, card_acts: &[Act]) -> Vec<Effect> {
        match (self.page(), b) {
            (Some(Page::Audio), Button::X) => self.run_act(Act::Mute(self.audio_dir(cursor)), 0),
            (Some(Page::Audio), Button::Y) => self.run_act(Act::TestSound, 0),
            (Some(Page::Bluetooth), Button::X) => self.run_act(Act::ScanBt, 0),
            (Some(Page::Bluetooth), Button::Y) => self.run_act(Act::TogglePower, 0),
            (Some(Page::Bluetooth), Button::Select) => {
                if let Some(Act::Device(i)) = card_acts.get(cursor) {
                    self.ask_remove(*i);
                }
                Vec::new()
            }
            (Some(Page::Network), Button::Y) if self.net.as_ref().is_some_and(|n| n.wifi_available) => self.run_act(Act::ToggleWifi, 0),
            _ => Vec::new(),
        }
    }

    /// Audio cards: 0 is the output, 1 the input.
    fn audio_dir(&self, card: usize) -> Direction {
        if card == 0 { Direction::Output } else { Direction::Input }
    }

    fn ask_remove(&mut self, i: usize) {
        if let Some(d) = self.bt.as_ref().and_then(|b| b.devices.get(i)).filter(|d| d.paired) {
            self.dialog = Some(Dialog::Confirm { question: text::REMOVE_QUESTION.into(), subject: d.name.clone(), on_yes: Request::BtRemove(d.address.clone()) });
        }
    }

    /// Mouse/touch on a card: focus it and activate.
    pub fn card_pointer(&mut self, i: usize) -> Vec<Effect> {
        let (page, card_acts, _) = self.card_layout();
        if self.dialog.is_some() || i >= page.cards.len() {
            return Vec::new();
        }
        self.ctrl = None;
        self.set_cursor(i);
        self.run_act(card_acts.get(i).cloned().unwrap_or(Act::Nothing), 0)
    }

    /// Mouse/touch on a control: focus it (a choice also steps forward).
    pub fn control_pointer(&mut self, i: usize) -> Vec<Effect> {
        let (page, _, ctrl_acts) = self.card_layout();
        if self.dialog.is_some() || i >= page.controls.len() {
            return Vec::new();
        }
        self.ctrl = Some(i);
        match page.controls[i].kind {
            ControlKind::Choice | ControlKind::Toggle(_) => self.run_act(ctrl_acts[i].clone(), 0),
            ControlKind::Slider(_) => Vec::new(),
        }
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

    /// Is the cursor on the first thing that can be focused (so ↑ goes on to the modal's buttons)?
    pub fn at_top(&self) -> bool {
        if self.is_card_page() {
            self.ctrl.is_none()
        } else {
            let rows = self.rows();
            !rows.iter().take(self.cursor()).any(|r| r.kind != RowKind::Info)
        }
    }

    /// Is the cursor on the last thing that can be focused (so ↓ goes on to the modal's buttons)?
    pub fn at_bottom(&self) -> bool {
        if self.is_card_page() {
            let (page, _, _) = self.card_layout();
            page.controls.is_empty() || page.control.is_some_and(|c| c + 1 >= page.controls.len())
        } else {
            let rows = self.rows();
            !rows.iter().skip(self.cursor() + 1).any(|r| r.kind != RowKind::Info)
        }
    }

    /// Moves the cursor to the first (`!bottom`) or last thing that can be focused.
    pub fn go_to_edge(&mut self, bottom: bool) {
        if self.is_card_page() {
            let (page, _, _) = self.card_layout();
            self.ctrl = if bottom && !page.controls.is_empty() { Some(page.controls.len() - 1) } else { None };
        } else {
            let rows = self.rows();
            let focusable = |r: &&Row| r.kind != RowKind::Info;
            let at = if bottom { rows.iter().rposition(|r| focusable(&r)) } else { rows.iter().position(|r| focusable(&r)) };
            if let Some(i) = at {
                self.set_cursor(i);
            }
        }
    }

    /// Keeps the cursor on a row that does something (after data changes).
    fn settle_cursor(&mut self) {
        // Card pages keep their own cursor: data refreshes (mute, volume…) never move it.
        if self.is_card_page() {
            return;
        }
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
        if let Act::Wifi(i) = act {
            if let Some(w) = self.wifi.as_ref().and_then(|l| l.get(i)).filter(|w| w.saved) {
                self.dialog = Some(Dialog::Confirm { question: text::FORGET_QUESTION.into(), subject: w.ssid.clone(), on_yes: Request::NetForget(w.ssid.clone()) });
            }
        }
        Vec::new()
    }

    /// Row `c` of a list page. `dir`: 0 = A (activate), -1/+1 = ←/→.
    fn act(&mut self, c: usize, dir: i32) -> Vec<Effect> {
        let Some((_, act)) = self.entries().into_iter().nth(c) else { return Vec::new() };
        self.run_act(act, dir)
    }

    fn run_act(&mut self, act: Act, dir: i32) -> Vec<Effect> {
        let step = if dir == 0 { 1 } else { dir };
        match act {
            Act::Nothing => Vec::new(),
            Act::ToggleWifi => {
                let on = !self.net.as_ref().is_some_and(|n| n.wifi_enabled);
                vec![self.request(Request::NetSetWifi(on), text::WORKING)]
            }
            Act::ToggleEthernet => {
                let on = !self.net.as_ref().and_then(|n| n.ethernet.as_ref()).is_some_and(|e| e.enabled);
                vec![self.request(Request::NetSetEthernet(on), text::WORKING)]
            }
            Act::OpenBtList if dir == 0 => self.push_page(Page::BluetoothList),
            Act::OpenBtList => Vec::new(),
            Act::OpenWifiList if dir == 0 => self.push_page(Page::WifiList),
            Act::OpenWifiList => Vec::new(),
            Act::ScanWifi if dir == 0 => vec![self.request(Request::NetScan, text::SCANNING_WIFI)],
            Act::ScanWifi => Vec::new(),
            Act::Wifi(i) if dir == 0 => self.pick_wifi(i),
            Act::Wifi(_) => Vec::new(),
            Act::TogglePower => {
                if !self.bt.as_ref().is_some_and(|b| b.available) {
                    return Vec::new();
                }
                let on = !self.bt.as_ref().is_some_and(|b| b.powered);
                vec![self.request(Request::BtSetPower(on), text::WORKING)]
            }
            Act::ScanBt if self.bt.as_ref().is_some_and(|b| b.powered) => vec![self.request(Request::BtScan, text::SCANNING_BT)],
            Act::ScanBt => Vec::new(),
            Act::Device(i) if dir == 0 => self.pick_device(i),
            Act::Device(_) => Vec::new(),
            Act::CycleDevice(d) => self.cycle_audio(d, step),
            Act::Volume(d) => self.volume(d, dir),
            Act::Mute(d) => self.mute(d),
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
        if matches!(r, Reply::NetStatus(_) | Reply::Windows(_) | Reply::Failed { domain: Domain::Windows, .. }) {
            return Vec::new(); // the top bar's or the app menu's, not a settings answer
        }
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
            Reply::NetStatus(_) | Reply::Windows(_) => {}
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

fn device_card(d: &BtDevice) -> Card {
    use crate::services::bluetooth::DeviceKind;
    let (icon, kind) = match d.kind() {
        DeviceKind::Gamepad => (CardIcon::Gamepad, "Gamepad"),
        DeviceKind::Headset => (CardIcon::Headset, "Headset"),
        DeviceKind::Speaker => (CardIcon::Speaker, "Speaker"),
        DeviceKind::Keyboard => (CardIcon::Keyboard, "Keyboard"),
        DeviceKind::Pointer => (CardIcon::Bluetooth, "Pointer"),
        DeviceKind::Other => (CardIcon::Device, "Device"),
    };
    let badge = match (d.connected, d.paired) {
        (true, _) => ("Connected", Tone::Good),
        (false, true) => ("Paired", Tone::Neutral),
        (false, false) => ("New", Tone::Info),
    };
    let mut lines = vec![kind.to_string()];
    if let Some(p) = d.battery {
        lines.push(format!("Battery {p}%"));
    }
    Card { label: String::new(), icon, name: d.name.clone(), value: None, lines, badge: Some((badge.0.into(), badge.1)), dim: !d.connected }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::audio::AudioDevice;
    use crate::services::display::{Mode, Output};

    fn net(ssid: Option<&str>) -> NetState {
        NetState { wifi_available: true, wifi_enabled: true, ssid: ssid.map(String::from), wifi_ip: Some("10.0.0.2".into()), ethernet: None, hostname: "pc".into(), online: true }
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
        BtDevice { address: "AA:BB:CC:DD:EE:FF".into(), name: name.into(), paired, connected, icon: "input-gaming".into(), battery: Some(80) }
    }



    fn audio_state() -> AudioState {
        let d = |id: &str, name: &str, vol, def| AudioDevice { id: id.into(), name: name.into(), volume: vol, muted: false, default: def };
        AudioState { sinks: vec![d("1", "Analog", 35, false), d("2", "HDMI", 40, true)], sources: vec![d("9", "Mic", 20, true)] }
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
        let fx = s.handle(Button::Start); // Apply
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
        s.handle(Button::Start);
        s.reply(Reply::Display(display_state()));
        // A keeps: no further request, dialog gone.
        assert!(s.handle(Button::A).is_empty());
        assert!(s.dialog.is_none());
        // Again (the fake state still reports the old mode), but B reverts.
        s.handle(Button::Right);
        s.handle(Button::Start);
        s.reply(Reply::Display(display_state()));
        let fx = s.handle(Button::B);
        assert_eq!(requests(&fx).len(), 1);
    }

    #[test]
    fn applying_the_same_mode_is_a_noop() {
        let mut s = open(Page::Display);
        s.reply(Reply::Display(display_state()));
        let fx = s.handle(Button::Start);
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
    fn pointer_selects_then_activates_a_row() {
        let mut s = open(Page::WifiList);
        s.reply(Reply::Wifi(vec![wifi("A", false, false, false), wifi("B", false, false, false)]));
        let fx = s.pointer(1);
        assert_eq!(requests(&fx), [&Request::NetConnect { ssid: "B".into(), password: None }]);
        assert_eq!(s.cursor(), 1);
    }

    #[test]
    fn network_card_shows_status_and_metadata() {
        let mut s = open(Page::Network);
        s.reply(Reply::Net(net(Some("Home"))));
        let Body::Cards(p) = s.body() else { panic!("network is a card page") };
        assert_eq!(p.cards.len(), 1, "one card per interface");
        assert_eq!(p.cards[0].name, "Home");
        assert_eq!(p.cards[0].lines, ["10.0.0.2 · pc"]);
        assert_eq!(p.cards[0].badge, Some((text::CONNECTED.to_string(), Tone::Good)));
        assert_eq!(p.controls.len(), 1);
        assert_eq!(p.controls[0].kind, ControlKind::Toggle(true));
    }

    #[test]
    fn network_y_toggles_wifi_and_a_opens_the_list() {
        let mut s = open(Page::Network);
        s.reply(Reply::Net(net(Some("Home"))));
        assert_eq!(requests(&s.handle(Button::Y)), [&Request::NetSetWifi(false)]);
        let fx = s.handle(Button::A);
        assert_eq!(requests(&fx), [&Request::NetScan]);
        assert_eq!(s.page(), Some(Page::WifiList));
        s.handle(Button::B);
        assert_eq!(s.page(), Some(Page::Network));
        s.handle(Button::B);
        assert!(s.is_closed());
    }

    #[test]
    fn network_without_wifi_or_with_wifi_off_has_a_single_card() {
        let mut s = open(Page::Network);
        let mut n = net(None);
        n.wifi_enabled = false;
        s.reply(Reply::Net(n));
        let Body::Cards(p) = s.body() else { panic!() };
        assert_eq!(p.cards.len(), 1);
        assert_eq!(p.cards[0].name, text::WIFI_OFF);
        assert!(s.handle(Button::A).is_empty(), "nothing to open while Wi-Fi is off");
        let mut wired = NetState { ethernet: Some(crate::services::net::Ethernet { device: "eno1".into(), enabled: true, ip: Some("10.0.0.3".into()), speed_mbps: Some(1000) }), wifi_available: false, ..NetState::default() };
        wired.hostname = "pc".into();
        s.reply(Reply::Net(wired));
        assert!(s.handle(Button::Y).is_empty(), "no Wi-Fi to toggle");
        let Body::Cards(p) = s.body() else { panic!() };
        assert_eq!(p.cards[0].icon, CardIcon::Ethernet);
    }

    #[test]
    fn bluetooth_cards_and_shortcuts() {
        let mut s = open(Page::Bluetooth);
        s.reply(Reply::Bt(BtState { available: true, powered: true, devices: vec![dev("Pad", true, false), dev("Buds", true, true)] }));
        let Body::Cards(p) = s.body() else { panic!() };
        assert_eq!(p.cards.len(), 3, "two known devices and the Available card");
        assert_eq!(p.cards[0].badge, Some(("Paired".to_string(), Tone::Neutral)));
        assert_eq!(p.cards[1].badge, Some(("Connected".to_string(), Tone::Good)));
        assert_eq!(p.cards[0].lines, ["Gamepad", "Battery 80%"]);
        assert_eq!(requests(&s.handle(Button::A)), [&Request::BtConnect("AA:BB:CC:DD:EE:FF".into())]);
        s.handle(Button::Right);
        assert_eq!(requests(&s.handle(Button::A)), [&Request::BtDisconnect("AA:BB:CC:DD:EE:FF".into())]);
        assert_eq!(requests(&s.handle(Button::X)), [&Request::BtScan]);
        assert_eq!(requests(&s.handle(Button::Y)), [&Request::BtSetPower(false)]);
        s.handle(Button::Select);
        assert!(matches!(s.dialog, Some(Dialog::Confirm { on_yes: Request::BtRemove(_), .. })));
    }

    #[test]
    fn unpaired_devices_are_new_and_cannot_be_removed() {
        let mut s = open(Page::Bluetooth);
        s.reply(Reply::Bt(BtState { available: true, powered: true, devices: vec![dev("Fresh", false, false)] }));
        let Body::Cards(p) = s.body() else { panic!() };
        assert_eq!(p.cards[0].badge.as_ref().map(|b| b.1), Some(Tone::Info));
        s.handle(Button::Select);
        assert!(s.dialog.is_none());
    }

    #[test]
    fn bluetooth_off_or_missing_shows_a_message_not_cards() {
        let mut s = open(Page::Bluetooth);
        s.reply(Reply::Bt(BtState::default()));
        let Body::Cards(p) = s.body() else { panic!() };
        assert!(p.cards.is_empty());
        assert_eq!(p.empty.as_deref(), Some(text::NO_ADAPTER));
        assert!(s.handle(Button::Y).is_empty(), "nothing to power without an adapter");
        s.reply(Reply::Bt(BtState { available: true, powered: false, devices: vec![dev("Pad", true, false)] }));
        let Body::Cards(p) = s.body() else { panic!() };
        assert!(p.cards.is_empty());
        assert_eq!(p.empty.as_deref(), Some(text::BT_OFF));
        assert_eq!(requests(&s.handle(Button::Y)), [&Request::BtSetPower(true)]);
        assert!(s.handle(Button::X).is_empty(), "no scan while off");
    }

    #[test]
    fn ethernet_card_comes_first_with_its_own_toggle() {
        use crate::services::net::Ethernet;
        let mut s = open(Page::Network);
        let mut n = net(Some("Home"));
        n.ethernet = Some(Ethernet { device: "eno1".into(), enabled: true, ip: Some("10.0.0.3".into()), speed_mbps: Some(1000) });
        s.reply(Reply::Net(n));
        let Body::Cards(p) = s.body() else { panic!() };
        assert_eq!(p.cards[0].icon, CardIcon::Ethernet);
        assert_eq!(p.cards[0].lines, ["10.0.0.3 · 1 Gbps"]);
        assert_eq!(p.controls.len(), 2);
        assert_eq!(p.controls[0].label, text::ETHERNET);
        s.handle(Button::Down);
        assert_eq!(requests(&s.handle(Button::A)), [&Request::NetSetEthernet(false)]);
        s.handle(Button::Down);
        assert_eq!(requests(&s.handle(Button::A)), [&Request::NetSetWifi(false)]);
    }

    #[test]
    fn without_a_cable_there_is_no_ethernet_card_or_toggle() {
        let mut s = open(Page::Network);
        s.reply(Reply::Net(net(Some("Home"))));
        let Body::Cards(p) = s.body() else { panic!() };
        assert!(p.cards.iter().all(|c| c.icon != CardIcon::Ethernet));
        assert_eq!(p.controls.len(), 1);
        assert_eq!(p.cursor, 0, "focus starts on the first card");
    }

    #[test]
    fn the_available_card_opens_the_device_list_of_new_devices() {
        let mut s = open(Page::Bluetooth);
        s.reply(Reply::Bt(BtState { available: true, powered: true, devices: vec![dev("Pad", true, false), dev("Fresh", false, false)] }));
        s.handle(Button::Right);
        let fx = s.handle(Button::A);
        assert_eq!(s.page(), Some(Page::BluetoothList));
        assert_eq!(requests(&fx), [&Request::BtScan]);
        let Body::Rows(rows) = s.body() else { panic!() };
        assert!(rows.iter().any(|r| r.label == "Fresh"));
        assert!(rows.iter().all(|r| r.label != "Pad"));
    }

    #[test]
    fn bluetooth_toggle_is_reachable_with_no_cards() {
        let mut s = open(Page::Bluetooth);
        s.reply(Reply::Bt(BtState { available: true, powered: false, devices: vec![] }));
        let Body::Cards(p) = s.body() else { panic!() };
        assert_eq!(p.control, Some(0));
        assert_eq!(requests(&s.handle(Button::A)), [&Request::BtSetPower(true)]);
    }

    #[test]
    fn footer_hints_follow_the_page_and_dialog() {
        let mut s = open(Page::Audio);
        assert!(s.hints().contains(&("X", "Mute")));
        assert_eq!(s.hints().last(), Some(&("B", "Back")));
        s.dialog = Some(Dialog::Confirm { question: String::new(), subject: String::new(), on_yes: Request::BtRemove(String::new()) });
        assert_eq!(s.hints(), [("A", "Yes"), ("B", "No")]);
    }

    #[test]
    fn bluetooth_scanning_shows_in_the_subtitle() {
        let mut s = open(Page::Bluetooth);
        s.reply(Reply::Bt(BtState { available: true, powered: true, devices: vec![] }));
        s.handle(Button::X);
        let Body::Cards(p) = s.body() else { panic!() };
        assert_eq!(p.subtitle, text::SCANNING_BT);
    }

    #[test]
    fn audio_has_output_and_input_cards_with_values() {
        let mut s = open(Page::Audio);
        s.reply(Reply::Audio(audio_state()));
        let Body::Cards(p) = s.body() else { panic!() };
        assert_eq!(p.cards.len(), 2);
        assert_eq!((p.cards[0].label.as_str(), p.cards[0].name.as_str(), p.cards[0].value.as_deref()), ("OUTPUT", "HDMI", Some("40%")));
        assert_eq!((p.cards[1].label.as_str(), p.cards[1].value.as_deref()), ("INPUT", Some("20%")));
    }

    #[test]
    fn audio_x_mutes_the_focused_channel_and_y_tests() {
        let mut s = open(Page::Audio);
        s.reply(Reply::Audio(audio_state()));
        assert_eq!(requests(&s.handle(Button::X)), [&Request::AudioToggleMute { dir: Direction::Output, id: "2".into() }]);
        s.handle(Button::Right);
        assert_eq!(requests(&s.handle(Button::X)), [&Request::AudioToggleMute { dir: Direction::Input, id: "9".into() }]);
        assert_eq!(requests(&s.handle(Button::Y)), [&Request::AudioTest]);
    }

    #[test]
    fn audio_controls_follow_the_focused_card() {
        let mut s = open(Page::Audio);
        s.reply(Reply::Audio(audio_state()));
        // Down enters the controls: Device, then Volume.
        s.handle(Button::Down);
        let fx = s.handle(Button::Right);
        assert_eq!(requests(&fx), [&Request::AudioSetDefault { dir: Direction::Output, id: "1".into() }]);
        s.handle(Button::Down);
        let fx = s.handle(Button::Right);
        assert_eq!(requests(&fx), [&Request::AudioSetVolume { dir: Direction::Output, id: "2".into(), percent: 45 }]);
        let Body::Cards(p) = s.body() else { panic!() };
        assert_eq!(p.control, Some(1));
        assert_eq!(p.cards[0].value.as_deref(), Some("45%"));
        // Up twice returns to the cards; ←/→ then switch card, and the controls follow it.
        s.handle(Button::Up);
        s.handle(Button::Up);
        s.handle(Button::Right);
        s.handle(Button::Down);
        let fx = s.handle(Button::Left);
        assert!(fx.is_empty(), "the input has a single device to choose from");
        s.handle(Button::Down);
        let fx = s.handle(Button::Left);
        assert_eq!(requests(&fx), [&Request::AudioSetVolume { dir: Direction::Input, id: "9".into(), percent: 15 }]);
    }

    #[test]
    fn audio_volume_clamps() {
        let mut s = open(Page::Audio);
        s.reply(Reply::Audio(audio_state()));
        s.handle(Button::Down);
        s.handle(Button::Down);
        for _ in 0..30 {
            s.handle(Button::Right);
        }
        let Body::Cards(p) = s.body() else { panic!() };
        assert_eq!(p.cards[0].value.as_deref(), Some("100%"));
        for _ in 0..30 {
            s.handle(Button::Left);
        }
        let Body::Cards(p) = s.body() else { panic!() };
        assert_eq!(p.cards[0].value.as_deref(), Some("0%"));
    }

    #[test]
    fn a_refresh_after_muting_keeps_the_focused_card() {
        let mut s = open(Page::Audio);
        s.reply(Reply::Audio(audio_state()));
        s.handle(Button::Right);
        assert_eq!(s.cursor(), 1);
        let mut muted = audio_state();
        muted.sinks[1].muted = true;
        s.reply(Reply::Audio(muted));
        assert_eq!(s.cursor(), 1, "the reply to a mute leaves the cursor on its card");
    }

    #[test]
    fn audio_muted_card_shows_muted() {
        let mut s = open(Page::Audio);
        let mut a = audio_state();
        a.sinks[1].muted = true;
        s.reply(Reply::Audio(a));
        let Body::Cards(p) = s.body() else { panic!() };
        assert_eq!(p.cards[0].value.as_deref(), Some(text::MUTED));
        assert!(p.cards[0].dim);
    }

    #[test]
    fn card_pointer_focuses_and_activates() {
        let mut s = open(Page::Bluetooth);
        s.reply(Reply::Bt(BtState { available: true, powered: true, devices: vec![dev("Pad", true, false), dev("Buds", true, true)] }));
        let fx = s.card_pointer(1);
        assert_eq!(requests(&fx), [&Request::BtDisconnect("AA:BB:CC:DD:EE:FF".into())]);
        assert!(s.card_pointer(9).is_empty());
        let mut a = open(Page::Audio);
        a.reply(Reply::Audio(audio_state()));
        let fx = a.card_pointer(1);
        assert_eq!(requests(&fx).len(), 1, "a click on an audio card toggles its mute");
        assert!(matches!(requests(&fx)[0], Request::AudioToggleMute { dir: Direction::Input, .. }));
    }

    #[test]
    fn page_availability() {
        let caps = Capabilities { network: true, ..Capabilities::default() };
        assert!(Page::WifiList.available(caps));
        assert!(!Page::Audio.available(caps));
    }
}
