//! Navigation helpers shared by every screen made of focusable cards
//! (Players, Audio, Bluetooth, Network): grid/row movement and the window of
//! cards visible in a horizontal carousel. Pure, so it is testable without graphics.

use crate::Button;

/// Where the cursor goes when `b` is pressed on a grid of `len` cards laid out
/// `cols` per row. `None` at an edge (no wrapping) or for non-directional buttons.
/// A single row is a grid with `cols >= len`.
pub fn grid_target(cursor: usize, len: usize, cols: usize, b: Button) -> Option<usize> {
    let cols = cols.max(1);
    match b {
        Button::Left if !cursor.is_multiple_of(cols) => Some(cursor - 1),
        Button::Right if cursor + 1 < len && !(cursor + 1).is_multiple_of(cols) => Some(cursor + 1),
        Button::Up if cursor >= cols => Some(cursor - cols),
        Button::Down if cursor + cols < len => Some(cursor + cols),
        _ => None,
    }
}

/// First visible card of a carousel showing `visible` of `len` cards, keeping
/// `cursor` in view and as centered as the ends allow.
pub fn window_start(cursor: usize, len: usize, visible: usize) -> usize {
    if len <= visible {
        return 0;
    }
    cursor.saturating_sub(visible / 2).min(len - visible)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_moves_without_wrapping() {
        // 6 cards, 4 per row: rows are 0..=3 and 4..=5.
        assert_eq!(grid_target(3, 6, 4, Button::Right), None);
        assert_eq!(grid_target(3, 6, 4, Button::Down), None);
        assert_eq!(grid_target(0, 6, 4, Button::Down), Some(4));
        assert_eq!(grid_target(4, 6, 4, Button::Up), Some(0));
        assert_eq!(grid_target(0, 6, 4, Button::Left), None);
        assert_eq!(grid_target(5, 6, 4, Button::Right), None);
        assert_eq!(grid_target(1, 6, 4, Button::A), None);
    }

    #[test]
    fn single_row_ignores_vertical() {
        assert_eq!(grid_target(1, 3, 3, Button::Right), Some(2));
        assert_eq!(grid_target(1, 3, 3, Button::Down), None);
        assert_eq!(grid_target(0, 0, 3, Button::Right), None);
    }

    #[test]
    fn carousel_window_follows_the_cursor() {
        assert_eq!(window_start(0, 2, 3), 0);
        assert_eq!(window_start(0, 10, 3), 0);
        assert_eq!(window_start(5, 10, 3), 4);
        assert_eq!(window_start(9, 10, 3), 7);
    }
}
