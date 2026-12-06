//! Ordering and jumping within a game list (gamelist view logic).

use crate::scanner::System;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GameSort {
    #[default]
    Name,
    Rating,
    Year,
    PlayCount,
    LastPlayed,
}

impl GameSort {
    pub const ALL: [GameSort; 5] = [GameSort::Name, GameSort::Rating, GameSort::Year, GameSort::PlayCount, GameSort::LastPlayed];
    pub fn label(self) -> &'static str {
        match self {
            GameSort::Name => "Name",
            GameSort::Rating => "Rating",
            GameSort::Year => "Year",
            GameSort::PlayCount => "Play count",
            GameSort::LastPlayed => "Last played",
        }
    }
    pub fn next(self) -> Self {
        let i = Self::ALL.iter().position(|s| *s == self).unwrap_or(0);
        Self::ALL[(i + 1) % Self::ALL.len()]
    }
}

/// What the game list is narrowed to (EmulationStation's gamelist filters).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Filter {
    /// Case-insensitive part of the name.
    pub text: String,
    pub favorites_only: bool,
    pub genre: Option<String>,
    pub players: Option<String>,
}

impl Filter {
    pub fn is_active(&self) -> bool {
        *self != Self::default()
    }

    pub fn accepts(&self, g: &crate::scanner::Game) -> bool {
        let meta = g.meta.as_ref();
        (self.text.is_empty() || g.name.to_lowercase().contains(&self.text.to_lowercase()))
            && (!self.favorites_only || g.favorite)
            && self.genre.as_ref().is_none_or(|w| meta.and_then(|m| m.genre.as_ref()) == Some(w))
            && self.players.as_ref().is_none_or(|w| meta.and_then(|m| m.players.as_ref()) == Some(w))
    }
}

/// Distinct values of a metadata field in a system, sorted (the choices of a filter).
pub fn values(sys: &System, field: impl Fn(&crate::gamelist::GameEntry) -> Option<&String>) -> Vec<String> {
    let set: std::collections::BTreeSet<&String> = sys.games.iter().filter_map(|g| g.meta.as_ref().and_then(&field)).filter(|v| !v.is_empty()).collect();
    set.into_iter().cloned().collect()
}

/// The next of `choices` after `current` (`None` first, then each value, then back to `None`).
pub fn next_choice(current: &Option<String>, choices: &[String]) -> Option<String> {
    match current {
        None => choices.first().cloned(),
        Some(c) => choices.iter().position(|v| v == c).and_then(|p| choices.get(p + 1)).cloned(),
    }
}

/// Indices of `sys.games` in display order. Favorites (when asked) stay first either way.
pub fn order(sys: &System, sort: GameSort, favorites_first: bool, descending: bool, filter: &Filter) -> Vec<usize> {
    let mut rows: Vec<(bool, i64, String, usize)> = (0..sys.games.len())
        .filter(|&i| filter.accepts(&sys.games[i]))
        .map(|i| {
            let g = &sys.games[i];
            let m = g.meta.as_ref();
            let k: i64 = match sort {
                GameSort::Name => 0,
                GameSort::Rating => -((m.and_then(|m| m.rating).unwrap_or(0.0) * 1000.0) as i64),
                GameSort::Year => m.and_then(|m| m.year()).map_or(i64::MAX, i64::from),
                GameSort::PlayCount => -m.and_then(|m| m.playcount).map_or(0, i64::from),
                // `YYYYMMDDTHHMMSS` read as one number: newer is larger.
                GameSort::LastPlayed => -m.and_then(|m| m.lastplayed.as_deref()).and_then(|t| t.replace('T', "").parse::<i64>().ok()).unwrap_or(0),
            };
            (!(favorites_first && g.favorite), k, g.name.to_lowercase(), i)
        })
        .collect();
    rows.sort_by(|a, b| {
        let rest = (a.1, &a.2).cmp(&(b.1, &b.2));
        a.0.cmp(&b.0).then(if descending { rest.reverse() } else { rest })
    });
    rows.into_iter().map(|r| r.3).collect()
}

pub fn initial(name: &str) -> char {
    match name.chars().next().map(|c| c.to_ascii_uppercase()) {
        Some(c) if c.is_ascii_alphabetic() => c,
        _ => '#',
    }
}

/// Jumps to the first entry of the next/previous letter (L2/R2 in ES).
/// Only meaningful when sorted by name.
pub fn letter_jump(sys: &System, order: &[usize], cursor: usize, forward: bool) -> usize {
    if order.is_empty() {
        return 0;
    }
    let cur = initial(&sys.games[order[cursor]].name);
    if forward {
        (cursor + 1..order.len()).find(|&p| initial(&sys.games[order[p]].name) != cur).unwrap_or(cursor)
    } else {
        // start of the current letter; if already there, start of the previous one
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
                .map(|n| Game { name: n.to_string(), path: PathBuf::from(n), image: None, thumbnail: None, marquee: None, favorite: false, meta: None, origin: None })
                .collect(),
            collection: false,
        }
    }

    #[test]
    fn favorites_first_then_name() {
        let mut s = sys(&["b", "a", "c"]);
        s.games[2].favorite = true;
        assert_eq!(order(&s, GameSort::Name, true, false, &Filter::default()), vec![2, 1, 0]);
        assert_eq!(order(&s, GameSort::Name, false, false, &Filter::default()), vec![1, 0, 2]);
    }

    #[test]
    fn letter_jumps() {
        let s = sys(&["Aa", "Ab", "Ba", "Bb", "Ca"]);
        let o = order(&s, GameSort::Name, false, false, &Filter::default());
        assert_eq!(letter_jump(&s, &o, 0, true), 2);
        assert_eq!(letter_jump(&s, &o, 3, false), 2);
        assert_eq!(letter_jump(&s, &o, 2, false), 0);
        assert_eq!(letter_jump(&s, &o, 4, true), 4);
    }

    #[test]
    fn descending_reverses_but_keeps_favorites_first() {
        let mut s = sys(&["b", "a", "c"]);
        assert_eq!(order(&s, GameSort::Name, false, true, &Filter::default()), vec![2, 0, 1]);
        s.games[1].favorite = true; // "a"
        assert_eq!(order(&s, GameSort::Name, true, true, &Filter::default()), vec![1, 2, 0]);
    }

    #[test]
    fn filters_narrow_the_list() {
        let mut s = sys(&["Alpha", "Beta", "alphabet"]);
        s.games[1].favorite = true;
        let f = Filter { text: "ALPHA".into(), ..Filter::default() };
        assert_eq!(order(&s, GameSort::Name, false, false, &f), vec![0, 2]);
        let f = Filter { favorites_only: true, ..Filter::default() };
        assert_eq!(order(&s, GameSort::Name, false, false, &f), vec![1]);
        assert!(f.is_active() && !Filter::default().is_active());
        let choices = vec!["a".to_string(), "b".to_string()];
        assert_eq!(next_choice(&None, &choices), Some("a".into()));
        assert_eq!(next_choice(&Some("b".into()), &choices), None);
    }
}
