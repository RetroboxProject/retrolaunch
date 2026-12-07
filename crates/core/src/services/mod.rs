//! System services behind the Settings screens: network, Bluetooth, audio and
//! display. Each is a trait the platform implements (NetworkManager, BlueZ,
//! PipeWire… on Linux; system-settings intents on Android; nothing on Switch),
//! so the UI and the settings state machine never touch the OS.
//!
//! Backends are blocking; the app runs [`Services::execute`] on a worker thread
//! and feeds the [`Reply`] back to the model.

pub mod audio;
pub mod bluetooth;
pub mod display;
pub mod net;
pub mod windows;

use std::sync::Arc;

pub use audio::{AudioDevice, AudioState};
pub use bluetooth::{BtDevice, BtState};
pub use display::{DisplayState, Mode, Output};
pub use net::{NetState, WifiNetwork};
pub use windows::{Window, WindowService};

/// Why a service call failed.
#[derive(Debug, thiserror::Error, Clone, PartialEq, Eq)]
pub enum ServiceError {
    /// The needed tool or daemon is not available on this system.
    #[error("{0} is not available")]
    Unavailable(String),
    /// The tool ran and reported a failure.
    #[error("{0}")]
    Failed(String),
}

pub type ServiceResult<T> = Result<T, ServiceError>;

/// Network configuration (Wi-Fi and connection status).
pub trait NetworkService: Send + Sync {
    fn state(&self) -> ServiceResult<NetState>;
    /// Rescans and lists Wi-Fi networks.
    fn scan(&self) -> ServiceResult<Vec<WifiNetwork>>;
    fn set_wifi_enabled(&self, on: bool) -> ServiceResult<()>;
    /// Lets the wired interface connect (or disconnects it).
    fn set_ethernet_enabled(&self, on: bool) -> ServiceResult<()>;
    /// Connects to `ssid`, using the saved profile when `password` is `None`.
    fn connect(&self, ssid: &str, password: Option<&str>) -> ServiceResult<()>;
    /// Deletes the saved profile for `ssid`.
    fn forget(&self, ssid: &str) -> ServiceResult<()>;
}

/// Bluetooth adapter and devices.
pub trait BluetoothService: Send + Sync {
    fn state(&self) -> ServiceResult<BtState>;
    fn set_powered(&self, on: bool) -> ServiceResult<()>;
    /// Discovers nearby devices for a few seconds, then returns the full list.
    fn scan(&self) -> ServiceResult<BtState>;
    /// Pairs (if needed), trusts and connects.
    fn pair_connect(&self, address: &str) -> ServiceResult<()>;
    fn disconnect(&self, address: &str) -> ServiceResult<()>;
    /// Unpairs and forgets the device.
    fn remove(&self, address: &str) -> ServiceResult<()>;
}

/// Audio inputs, outputs and volume.
pub trait AudioService: Send + Sync {
    fn state(&self) -> ServiceResult<AudioState>;
    fn set_default(&self, dir: audio::Direction, id: &str) -> ServiceResult<()>;
    fn set_volume(&self, dir: audio::Direction, id: &str, percent: u8) -> ServiceResult<()>;
    fn toggle_mute(&self, dir: audio::Direction, id: &str) -> ServiceResult<()>;
    /// Plays a short tone through the default output.
    fn play_test(&self) -> ServiceResult<()>;
}

/// Screen selection and resolution.
pub trait DisplayService: Send + Sync {
    fn state(&self) -> ServiceResult<DisplayState>;
    /// Makes `output` the main screen at `mode` (see [`Mode::id`]).
    fn apply(&self, output: &str, mode: &str) -> ServiceResult<()>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Domain {
    Network,
    Bluetooth,
    Audio,
    Display,
    Windows,
}

/// What the settings screens can ask the platform to do.
#[derive(Debug, Clone, PartialEq)]
pub enum Request {
    NetRefresh,
    /// Like `NetRefresh`, for the top bar: only the app sees the reply.
    NetStatus,
    NetScan,
    NetSetWifi(bool),
    NetSetEthernet(bool),
    NetConnect { ssid: String, password: Option<String> },
    NetForget(String),
    BtRefresh,
    BtScan,
    BtSetPower(bool),
    BtConnect(String),
    BtDisconnect(String),
    BtRemove(String),
    AudioRefresh,
    AudioSetDefault { dir: audio::Direction, id: String },
    AudioSetVolume { dir: audio::Direction, id: String, percent: u8 },
    AudioToggleMute { dir: audio::Direction, id: String },
    AudioTest,
    DisplayRefresh,
    DisplayApply { output: String, mode: String },
    /// Lists the windows of other applications.
    WinList,
    WinActivate(Window),
    WinClose(Window),
}

impl Request {
    pub fn domain(&self) -> Domain {
        use Request::*;
        match self {
            NetRefresh | NetStatus | NetScan | NetSetWifi(_) | NetSetEthernet(_) | NetConnect { .. } | NetForget(_) => Domain::Network,
            BtRefresh | BtScan | BtSetPower(_) | BtConnect(_) | BtDisconnect(_) | BtRemove(_) => Domain::Bluetooth,
            AudioRefresh | AudioSetDefault { .. } | AudioSetVolume { .. } | AudioToggleMute { .. } | AudioTest => Domain::Audio,
            DisplayRefresh | DisplayApply { .. } => Domain::Display,
            WinList | WinActivate(_) | WinClose(_) => Domain::Windows,
        }
    }
}

/// Result of a [`Request`].
#[derive(Debug, Clone, PartialEq)]
pub enum Reply {
    Net(NetState),
    /// Answer to `NetStatus` (`None` when it could not be read).
    NetStatus(Option<NetState>),
    Wifi(Vec<WifiNetwork>),
    Bt(BtState),
    Audio(AudioState),
    Display(DisplayState),
    /// Open windows, after a `WinList` (or an activate/close).
    Windows(Vec<Window>),
    Failed { domain: Domain, message: String },
}

/// Which services this platform provides. Missing ones hide their settings entries.
#[derive(Clone, Default)]
pub struct Services {
    pub network: Option<Arc<dyn NetworkService>>,
    pub bluetooth: Option<Arc<dyn BluetoothService>>,
    pub audio: Option<Arc<dyn AudioService>>,
    pub display: Option<Arc<dyn DisplayService>>,
    pub windows: Option<Arc<dyn WindowService>>,
}

/// Which services exist; copied into the model so menus can hide entries.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Capabilities {
    pub network: bool,
    pub bluetooth: bool,
    pub audio: bool,
    pub display: bool,
    pub windows: bool,
}

impl Capabilities {
    pub fn any(self) -> bool {
        self.network || self.bluetooth || self.audio || self.display
    }
}

impl Services {
    pub fn capabilities(&self) -> Capabilities {
        Capabilities { network: self.network.is_some(), bluetooth: self.bluetooth.is_some(), audio: self.audio.is_some(), display: self.display.is_some(), windows: self.windows.is_some() }
    }

    /// Runs a request (blocking) and reads the resulting state back.
    pub fn execute(&self, req: Request) -> Reply {
        let domain = req.domain();
        self.run(req).unwrap_or_else(|e| Reply::Failed { domain, message: e.to_string() })
    }

    fn run(&self, req: Request) -> ServiceResult<Reply> {
        fn need<T: ?Sized>(s: &Option<Arc<T>>, what: &str) -> ServiceResult<Arc<T>> {
            s.clone().ok_or_else(|| ServiceError::Unavailable(what.to_string()))
        }
        use Request::*;
        Ok(match req {
            NetRefresh | NetStatus | NetScan | NetSetWifi(_) | NetSetEthernet(_) | NetConnect { .. } | NetForget(_) => {
                let n = need(&self.network, "network settings")?;
                match req {
                    NetStatus => return Ok(Reply::NetStatus(n.state().ok())),
                    NetScan => return Ok(Reply::Wifi(n.scan()?)),
                    NetSetWifi(on) => n.set_wifi_enabled(on)?,
                    NetSetEthernet(on) => n.set_ethernet_enabled(on)?,
                    NetConnect { ssid, password } => n.connect(&ssid, password.as_deref())?,
                    NetForget(ssid) => n.forget(&ssid)?,
                    _ => {}
                }
                Reply::Net(n.state()?)
            }
            BtRefresh | BtScan | BtSetPower(_) | BtConnect(_) | BtDisconnect(_) | BtRemove(_) => {
                let b = need(&self.bluetooth, "Bluetooth")?;
                match req {
                    BtScan => return Ok(Reply::Bt(b.scan()?)),
                    BtSetPower(on) => b.set_powered(on)?,
                    BtConnect(a) => b.pair_connect(&a)?,
                    BtDisconnect(a) => b.disconnect(&a)?,
                    BtRemove(a) => b.remove(&a)?,
                    _ => {}
                }
                Reply::Bt(b.state()?)
            }
            AudioRefresh | AudioSetDefault { .. } | AudioSetVolume { .. } | AudioToggleMute { .. } | AudioTest => {
                let a = need(&self.audio, "audio settings")?;
                match req {
                    AudioSetDefault { dir, id } => a.set_default(dir, &id)?,
                    AudioSetVolume { dir, id, percent } => a.set_volume(dir, &id, percent)?,
                    AudioToggleMute { dir, id } => a.toggle_mute(dir, &id)?,
                    AudioTest => a.play_test()?,
                    _ => {}
                }
                Reply::Audio(a.state()?)
            }
            WinList | WinActivate(_) | WinClose(_) => {
                let w = need(&self.windows, "window management")?;
                match req {
                    WinActivate(win) => w.activate(&win)?,
                    WinClose(win) => w.close(&win)?,
                    _ => {}
                }
                Reply::Windows(w.list()?)
            }
            DisplayRefresh | DisplayApply { .. } => {
                let d = need(&self.display, "display settings")?;
                if let DisplayApply { output, mode } = req {
                    d.apply(&output, &mode)?;
                }
                Reply::Display(d.state()?)
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    #[derive(Default)]
    struct FakeNet {
        calls: Mutex<Vec<String>>,
        fail: bool,
    }

    impl NetworkService for FakeNet {
        fn state(&self) -> ServiceResult<NetState> {
            Ok(NetState { wifi_available: true, wifi_enabled: true, ..NetState::default() })
        }
        fn scan(&self) -> ServiceResult<Vec<WifiNetwork>> {
            Ok(vec![])
        }
        fn set_wifi_enabled(&self, on: bool) -> ServiceResult<()> {
            self.calls.lock().unwrap().push(format!("wifi {on}"));
            Ok(())
        }
        fn set_ethernet_enabled(&self, _: bool) -> ServiceResult<()> {
            Ok(())
        }
        fn connect(&self, ssid: &str, password: Option<&str>) -> ServiceResult<()> {
            self.calls.lock().unwrap().push(format!("connect {ssid} {}", password.is_some()));
            if self.fail { Err(ServiceError::Failed("bad password".into())) } else { Ok(()) }
        }
        fn forget(&self, _: &str) -> ServiceResult<()> {
            Ok(())
        }
    }

    #[test]
    fn execute_runs_action_then_reads_state() {
        let net = Arc::new(FakeNet::default());
        let s = Services { network: Some(net.clone()), ..Services::default() };
        let r = s.execute(Request::NetSetWifi(false));
        assert!(matches!(r, Reply::Net(_)));
        assert_eq!(net.calls.lock().unwrap().as_slice(), ["wifi false"]);
    }

    #[test]
    fn failure_becomes_reply() {
        let s = Services { network: Some(Arc::new(FakeNet { fail: true, ..FakeNet::default() })), ..Services::default() };
        let r = s.execute(Request::NetConnect { ssid: "x".into(), password: Some("p".into()) });
        assert_eq!(r, Reply::Failed { domain: Domain::Network, message: "bad password".into() });
    }

    #[test]
    fn missing_service_is_unavailable() {
        let r = Services::default().execute(Request::BtRefresh);
        assert!(matches!(r, Reply::Failed { domain: Domain::Bluetooth, .. }));
        assert!(!Services::default().capabilities().any());
    }
}
