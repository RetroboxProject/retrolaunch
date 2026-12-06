//! Favoritos propios del launcher en un archivo de texto (una ruta por línea).
//! No se reescribe `gamelist.xml`: es de EmulationStation/Batocera y un
//! serializador parcial podría perder datos.

use crate::scanner::System;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

pub fn parse(text: &str) -> BTreeSet<PathBuf> {
    text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).map(PathBuf::from).collect()
}

pub fn load(path: &Path) -> BTreeSet<PathBuf> {
    std::fs::read_to_string(path).map(|t| parse(&t)).unwrap_or_default()
}

pub fn save(path: &Path, favs: &BTreeSet<PathBuf>) -> std::io::Result<()> {
    if let Some(p) = path.parent() {
        std::fs::create_dir_all(p)?;
    }
    let text: String = favs.iter().map(|p| format!("{}\n", p.display())).collect();
    std::fs::write(path, text)
}

/// Marca como favoritos los juegos listados (se suman a los del gamelist).
pub fn apply(systems: &mut [System], favs: &BTreeSet<PathBuf>) {
    for g in systems.iter_mut().flat_map(|s| s.games.iter_mut()) {
        if favs.contains(&g.path) {
            g.favorite = true;
        }
    }
}

/// Favoritos actuales de toda la biblioteca.
pub fn collect(systems: &[System]) -> BTreeSet<PathBuf> {
    systems.iter().flat_map(|s| &s.games).filter(|g| g.favorite).map(|g| g.path.clone()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_ignores_comments_and_blanks() {
        let f = parse("# x\n/a/b.zip\n\n  /c.nes \n");
        assert_eq!(f.len(), 2);
        assert!(f.contains(Path::new("/c.nes")));
    }
}
