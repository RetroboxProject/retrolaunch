//! Orden y salto dentro de una lista de juegos (lógica de la vista gamelist).

use crate::scanner::System;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GameSort {
    #[default]
    Name,
    Rating,
    Year,
    PlayCount,
}

impl GameSort {
    pub const ALL: [GameSort; 4] = [GameSort::Name, GameSort::Rating, GameSort::Year, GameSort::PlayCount];
    pub fn label(self) -> &'static str {
        match self {
            GameSort::Name => "Nombre",
            GameSort::Rating => "Valoración",
            GameSort::Year => "Año",
            GameSort::PlayCount => "Veces jugado",
        }
    }
    pub fn next(self) -> Self {
        let i = Self::ALL.iter().position(|s| *s == self).unwrap_or(0);
        Self::ALL[(i + 1) % Self::ALL.len()]
    }
}

/// Índices de `sys.games` en el orden de visualización.
pub fn order(sys: &System, sort: GameSort, favorites_first: bool) -> Vec<usize> {
    let mut idx: Vec<usize> = (0..sys.games.len()).collect();
    idx.sort_by_cached_key(|&i| {
        let g = &sys.games[i];
        let m = g.meta.as_ref();
        let k: i64 = match sort {
            GameSort::Name => 0,
            GameSort::Rating => -((m.and_then(|m| m.rating).unwrap_or(0.0) * 1000.0) as i64),
            GameSort::Year => m.and_then(|m| m.year()).map_or(i64::MAX, i64::from),
            GameSort::PlayCount => -m.and_then(|m| m.playcount).map_or(0, i64::from),
        };
        (!(favorites_first && g.favorite), k, g.name.to_lowercase())
    });
    idx
}

fn initial(name: &str) -> char {
    match name.chars().next().map(|c| c.to_ascii_uppercase()) {
        Some(c) if c.is_ascii_alphabetic() => c,
        _ => '#',
    }
}

/// Salta a la primera entrada de la letra siguiente/anterior (L2/R2 en ES).
/// Solo tiene sentido con orden por nombre.
pub fn letter_jump(sys: &System, order: &[usize], cursor: usize, forward: bool) -> usize {
    if order.is_empty() {
        return 0;
    }
    let cur = initial(&sys.games[order[cursor]].name);
    if forward {
        (cursor + 1..order.len()).find(|&p| initial(&sys.games[order[p]].name) != cur).unwrap_or(cursor)
    } else {
        // inicio de la letra actual; si ya estamos en él, inicio de la anterior
        let start = |p: usize| {
            let l = initial(&sys.games[order[p]].name);
            (0..=p).rev().take_while(|&q| initial(&sys.games[order[q]].name) == l).last().unwrap_or(p)
        };
        let s = start(cursor);
        if s < cursor { s } else if s > 0 { start(s - 1) } else { 0 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scanner::Game;
    use std::path::PathBuf;

    fn sys(names: &[&str]) -> System {
        System {
            id: "x".into(),
            fullname: "X".into(),
            def: None,
            path: PathBuf::new(),
            games: names
                .iter()
                .map(|n| Game { name: n.to_string(), path: PathBuf::from(n), image: None, thumbnail: None, marquee: None, favorite: false, meta: None })
                .collect(),
        }
    }

    #[test]
    fn favorites_first_then_name() {
        let mut s = sys(&["b", "a", "c"]);
        s.games[2].favorite = true;
        assert_eq!(order(&s, GameSort::Name, true), vec![2, 1, 0]);
        assert_eq!(order(&s, GameSort::Name, false), vec![1, 0, 2]);
    }

    #[test]
    fn letter_jumps() {
        let s = sys(&["Aa", "Ab", "Ba", "Bb", "Ca"]);
        let o = order(&s, GameSort::Name, false);
        assert_eq!(letter_jump(&s, &o, 0, true), 2);
        assert_eq!(letter_jump(&s, &o, 3, false), 2);
        assert_eq!(letter_jump(&s, &o, 2, false), 0);
        assert_eq!(letter_jump(&s, &o, 4, true), 4);
    }
}
