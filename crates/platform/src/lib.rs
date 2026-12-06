//! Per-platform implementations of the traits in `retrolaunch-core::platform`.

#[cfg(target_os = "linux")]
mod apps;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub mod services;
#[cfg(target_os = "linux")]
pub use linux::LinuxPlatform as CurrentPlatform;

// Android: pending (paths via JNI/android-activity, settings intents).
#[cfg(not(target_os = "linux"))]
compile_error!("platform not yet supported in the prototype");
