//! Metro-style dashboard model: variable-size tiles on a grid
//! that grows to the right, with focus navigable by gamepad.

use crate::input::Button;
use std::collections::HashSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TileKind {
    DigitalClock,
    AnalogClock,
    Library,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TileSize {
    Small,  // 1x1
    Wide,   // 2x1
    Medium, // 2x2
    Large,  // 4x2
}

impl TileSize {
    pub fn cells(self) -> (usize, usize) {
        match self {
            TileSize::Small => (1, 1),
            TileSize::Wide => (2, 1),
            TileSize::Medium => (2, 2),
            TileSize::Large => (4, 2),
        }
    }
}

impl TileKind {
    pub fn size(self) -> TileSize {
        match self {
            TileKind::DigitalClock | TileKind::Library => TileSize::Wide,
            TileKind::AnalogClock => TileSize::Medium,
        }
    }
}

pub const ROWS: usize = 2;

/// Initial layout (to be configurable from a file in the future).
pub fn default_tiles() -> Vec<TileKind> {
    vec![TileKind::DigitalClock, TileKind::AnalogClock, TileKind::Library]
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cell {
    pub col: usize,
    pub row: usize,
    pub w: usize,
    pub h: usize,
}

/// Places tiles in the first free position, scanning column by column.
pub fn layout(sizes: &[TileSize]) -> Vec<Cell> {
    let mut used: HashSet<(usize, usize)> = HashSet::new();
    let mut out = Vec::new();
    for s in sizes {
        let (w, h) = s.cells();
        let mut col = 0;
        'search: loop {
            for row in 0..=ROWS.saturating_sub(h) {
                if (0..w).all(|dx| (0..h).all(|dy| !used.contains(&(col + dx, row + dy)))) {
                    for dx in 0..w {
                        for dy in 0..h {
                            used.insert((col + dx, row + dy));
                        }
                    }
                    out.push(Cell { col, row, w, h });
                    break 'search;
                }
            }
            col += 1;
        }
    }
    out
}

/// Spatial focus navigation: the nearest tile in the requested direction.
pub fn navigate(cells: &[Cell], cur: usize, dir: Button) -> Option<usize> {
    let c = cells.get(cur)?;
    let center = |c: &Cell| (c.col as f32 + c.w as f32 / 2.0, c.row as f32 + c.h as f32 / 2.0);
    let (cx, cy) = center(c);
    cells
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != cur)
        .filter_map(|(i, o)| {
            let (ox, oy) = center(o);
            let (dx, dy) = (ox - cx, oy - cy);
            let (main, cross) = match dir {
                Button::Right => (dx, dy.abs()),
                Button::Left => (-dx, dy.abs()),
                Button::Down => (dy, dx.abs()),
                Button::Up => (-dy, dx.abs()),
                _ => return None,
            };
            (main > 0.0).then_some((i, main + 2.0 * cross))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packs_without_overlap() {
        let p = layout(&[TileSize::Wide, TileSize::Wide, TileSize::Medium, TileSize::Small]);
        assert_eq!((p[0].col, p[0].row), (0, 0));
        assert_eq!((p[1].col, p[1].row), (0, 1));
        assert_eq!((p[2].col, p[2].row), (2, 0));
        assert_eq!((p[3].col, p[3].row), (4, 0));
    }

    #[test]
    fn focus_moves_spatially() {
        let cells = layout(&[TileSize::Wide, TileSize::Wide, TileSize::Medium]);
        assert_eq!(navigate(&cells, 0, Button::Down), Some(1));
        assert_eq!(navigate(&cells, 1, Button::Up), Some(0));
        assert_eq!(navigate(&cells, 0, Button::Right), Some(2));
        assert_eq!(navigate(&cells, 2, Button::Left), Some(0));
        assert_eq!(navigate(&cells, 0, Button::Up), None);
        assert_eq!(navigate(&cells, 1, Button::Down), None);
    }
}
