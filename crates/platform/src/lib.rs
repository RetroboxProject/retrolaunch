//! Implementaciones por plataforma de los traits de `retrolaunch-core::platform`.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::LinuxPlatform as CurrentPlatform;

// Android: pendiente (rutas vía JNI/android-activity, intents de ajustes).
#[cfg(not(target_os = "linux"))]
compile_error!("plataforma aún no soportada en el prototipo");
