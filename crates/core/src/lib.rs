//! Núcleo de dominio de RetroLaunch. Sin dependencias de UI ni de plataforma:
//! todo lo específico del SO entra a través de los traits de [`platform`].
//!
//! La interacción es la de un launcher de consola (estilo EmulationStation):
//! el SO/UI traduce teclado, mando y ratón a [`input::Button`] y el modelo
//! de [`nav`] decide qué pasa. Así toda la navegación se prueba sin gráficos.

pub mod config;
pub mod dashboard;
pub mod favorites;
pub mod games;
pub mod gamelist;
pub mod input;
pub mod nav;
pub mod platform;
pub mod scanner;
pub mod systems;

pub use config::{Config, ViewStyle};
pub use gamelist::GameEntry;
pub use input::Button;
pub use platform::{AppDirs, PowerAction};
pub use nav::ThemeEntry;
pub use scanner::{scan_roms, Game, SortKey, System};
