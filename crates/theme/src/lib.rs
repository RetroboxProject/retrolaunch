//! Motor de temas de RetroLaunch. Puro (sin gráficos): lee `theme.toml`,
//! resuelve herencia (`extends`) y referencias de color (`$nombre`) y entrega
//! un [`Theme`] tipado que el backend de render consume. Las vistas están en
//! código; el tema las parametriza (colores, radios, métricas, fondo, layout).
//!
//! Dos temas vienen incluidos (`light`, `dark`, estilo Cocoon: formas
//! redondeadas, píldoras, cuadrícula tipo 3DS). Los de usuario viven en
//! `<config>/themes/<id>/theme.toml` y pueden heredar de cualquiera.

mod color;
mod model;

pub use color::Color;
pub use model::*;

use std::path::{Path, PathBuf};

const LIGHT: &str = include_str!("../builtin/light.toml");
const DARK: &str = include_str!("../builtin/dark.toml");

#[derive(Debug)]
pub enum ThemeError {
    Parse(String),
    UnknownParent(String),
    InheritanceCycle(String),
    BadColor(String),
}

impl std::fmt::Display for ThemeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ThemeError::Parse(e) => write!(f, "tema inválido: {e}"),
            ThemeError::UnknownParent(p) => write!(f, "tema padre desconocido: {p}"),
            ThemeError::InheritanceCycle(p) => write!(f, "herencia circular en el tema: {p}"),
            ThemeError::BadColor(c) => write!(f, "color inválido: {c}"),
        }
    }
}
impl std::error::Error for ThemeError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThemeInfo {
    pub id: String,
    pub name: String,
    pub builtin: bool,
}

/// Catálogo de temas: los incluidos más los de un directorio de usuario.
pub struct Themes {
    user_dir: Option<PathBuf>,
}

fn builtin(id: &str) -> Option<&'static str> {
    match id {
        "light" => Some(LIGHT),
        "dark" => Some(DARK),
        _ => None,
    }
}

fn merge(base: &mut toml::Value, over: toml::Value) {
    match (base, over) {
        (toml::Value::Table(b), toml::Value::Table(o)) => {
            for (k, v) in o {
                match b.get_mut(&k) {
                    Some(bv) => merge(bv, v),
                    None => {
                        b.insert(k, v);
                    }
                }
            }
        }
        (b, o) => *b = o,
    }
}

impl Themes {
    pub fn new(user_dir: Option<PathBuf>) -> Self {
        Self { user_dir }
    }

    fn source(&self, id: &str) -> Option<(String, Option<PathBuf>)> {
        if let Some(dir) = &self.user_dir {
            let d = dir.join(id);
            if let Ok(text) = std::fs::read_to_string(d.join("theme.toml")) {
                return Some((text, Some(d)));
            }
        }
        builtin(id).map(|t| (t.to_string(), None))
    }

    /// Temas disponibles, incluidos primero y luego los de usuario (orden alfabético).
    pub fn list(&self) -> Vec<ThemeInfo> {
        let mut out: Vec<ThemeInfo> = ["light", "dark"]
            .iter()
            .filter_map(|id| self.load(id).ok().map(|t| ThemeInfo { id: id.to_string(), name: t.meta.name.clone(), builtin: true }))
            .collect();
        if let Some(dir) = &self.user_dir {
            let mut ids: Vec<String> = std::fs::read_dir(dir)
                .into_iter()
                .flatten()
                .flatten()
                .filter(|e| e.path().join("theme.toml").is_file())
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .filter(|id| !out.iter().any(|t| &t.id == id))
                .collect();
            ids.sort();
            for id in ids {
                if let Ok(t) = self.load(&id) {
                    out.push(ThemeInfo { id, name: t.meta.name.clone(), builtin: false });
                }
            }
        }
        out
    }

    /// Carga un tema resolviendo su cadena de herencia.
    pub fn load(&self, id: &str) -> Result<Theme, ThemeError> {
        let mut chain: Vec<String> = Vec::new();
        let mut cur = id.to_string();
        let mut layers: Vec<(toml::Value, Option<PathBuf>)> = Vec::new();
        loop {
            if chain.contains(&cur) {
                return Err(ThemeError::InheritanceCycle(cur));
            }
            chain.push(cur.clone());
            let (text, dir) = self.source(&cur).ok_or_else(|| ThemeError::UnknownParent(cur.clone()))?;
            let value: toml::Value = toml::from_str(&text).map_err(|e| ThemeError::Parse(format!("{cur}: {e}")))?;
            let parent = value.get("meta").and_then(|m| m.get("extends")).and_then(|e| e.as_str()).filter(|s| !s.is_empty()).map(str::to_string);
            layers.push((value, dir));
            match parent {
                Some(p) => cur = p,
                None => break,
            }
        }
        // Del más base al más específico.
        let asset_dir = layers.first().and_then(|(_, d)| d.clone());
        let mut merged = layers.pop().map(|l| l.0).expect("al menos una capa");
        while let Some((over, _)) = layers.pop() {
            merge(&mut merged, over);
        }
        let mut theme: Theme = merged.try_into().map_err(|e: toml::de::Error| ThemeError::Parse(format!("{id}: {e}")))?;
        theme.id = id.to_string();
        theme.dir = asset_dir;
        theme.resolve()?;
        Ok(theme)
    }
}

/// Ruta de un recurso del tema (imagen, fuente) relativa a su carpeta.
pub fn asset_path(theme: &Theme, rel: &str) -> Option<PathBuf> {
    let p = Path::new(rel);
    if p.is_absolute() {
        return Some(p.to_path_buf());
    }
    theme.dir.as_ref().map(|d| d.join(rel))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmpdir(n: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("rl-theme-{n}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn builtins_load() {
        let t = Themes::new(None);
        let light = t.load("light").unwrap();
        let dark = t.load("dark").unwrap();
        assert!(!light.meta.dark && dark.meta.dark);
        assert_ne!(light.colors.on_bg, dark.colors.on_bg);
        assert_eq!(t.list().len(), 2);
    }

    #[test]
    fn user_theme_inherits_and_overrides() {
        let dir = tmpdir("inherit");
        std::fs::create_dir_all(dir.join("mine")).unwrap();
        std::fs::write(
            dir.join("mine/theme.toml"),
            "[meta]\nname = \"Mío\"\nextends = \"dark\"\n[colors]\naccent = \"#ff0000\"\nsurface = \"$accent\"\n[metrics]\nradius_card = 4\n",
        )
        .unwrap();
        let t = Themes::new(Some(dir.clone())).load("mine").unwrap();
        let dark = Themes::new(None).load("dark").unwrap();
        assert_eq!(t.meta.name, "Mío");
        assert_eq!(t.colors.accent, Color::rgb(255, 0, 0));
        assert_eq!(t.colors.surface, Color::rgb(255, 0, 0)); // referencia $accent
        assert_eq!(t.colors.text, dark.colors.text); // heredado
        assert_eq!(t.metrics.radius_card, 4.0);
        assert_eq!(t.metrics.radius_tile, dark.metrics.radius_tile);
        assert!(Themes::new(Some(dir)).list().iter().any(|i| i.id == "mine" && !i.builtin));
    }

    #[test]
    fn detects_cycles_and_unknown_parents() {
        let dir = tmpdir("cycle");
        for (n, p) in [("a", "b"), ("b", "a"), ("c", "nope")] {
            std::fs::create_dir_all(dir.join(n)).unwrap();
            std::fs::write(dir.join(n).join("theme.toml"), format!("[meta]\nname=\"{n}\"\nextends=\"{p}\"\n")).unwrap();
        }
        let t = Themes::new(Some(dir));
        assert!(matches!(t.load("a"), Err(ThemeError::InheritanceCycle(_))));
        assert!(matches!(t.load("c"), Err(ThemeError::UnknownParent(_))));
    }

    #[test]
    fn rejects_bad_colors_and_refs() {
        let dir = tmpdir("bad");
        std::fs::create_dir_all(dir.join("x")).unwrap();
        std::fs::write(dir.join("x/theme.toml"), "[meta]\nname=\"x\"\nextends=\"dark\"\n[colors]\ntext = \"rojo\"\n").unwrap();
        assert!(matches!(Themes::new(Some(dir.clone())).load("x"), Err(ThemeError::BadColor(_))));
        std::fs::write(dir.join("x/theme.toml"), "[meta]\nname=\"x\"\nextends=\"dark\"\n[colors]\ntext = \"$nada\"\n").unwrap();
        assert!(matches!(Themes::new(Some(dir)).load("x"), Err(ThemeError::BadColor(_))));
    }
}
