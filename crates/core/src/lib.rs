//! RetroLaunch domain core. No UI or platform dependencies:
//! everything OS-specific comes in through the [`platform`] traits.
//!
//! Interaction is that of a console launcher (EmulationStation style):
//! the OS/UI translates keyboard, gamepad and mouse to [`input::Button`] and the
//! [`nav`] model decides what happens. All navigation is testable without graphics.

pub mod apps;
pub mod appsmenu;
pub mod cards;
pub mod collections;
pub mod config;
pub mod dashboard;
pub mod features;
pub mod featuresview;
pub mod gamemenu;
pub mod games;
pub mod gamelist;
pub mod gamelist_edit;
pub mod legacy;
pub mod calendar;
pub mod keyboard;
pub mod metaedit;
pub mod notify;
pub mod msgbox;
pub mod input;
pub mod inputcfg;
pub mod launch;
pub mod layers;
pub mod manual;
pub mod mapper;
pub mod nav;
pub mod platform;
pub mod plays;
pub mod players;
pub mod retrobox;
pub mod scanner;
pub mod scrape;
pub mod scrapermenu;
pub mod services;
pub mod game_settings;
pub mod ini;
pub mod settings;
pub mod status;
pub mod sysconfig;
pub mod systems;
pub mod vkeyboard;

pub use config::{AppsStyle, Config, Paths, ViewStyle};
pub use gamelist::GameEntry;
pub use input::Button;
pub use platform::{AppDirs, PowerAction};
pub use nav::ThemeEntry;
pub use scanner::{scan_roms, scan_roms_with, Game, SortKey, System};
