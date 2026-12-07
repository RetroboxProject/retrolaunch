//! The menu opened by holding A on a game: group headings and entries in the shared menu frame.

use super::menu::{MenuGroup, MenuRow};
use super::Ui;
use crate::geom::Rect;
use crate::gfx::Gfx;
use crate::svg::Svg;
use retrolaunch_core::gamemenu::{GameAction, Row};
use retrolaunch_core::nav::{Hit, Model};

fn icon_of(a: &GameAction) -> Svg {
    match a {
        GameAction::ViewManual | GameAction::ViewMagazine => Svg::BookOpen,
        GameAction::ViewMap => Svg::Globe,
        GameAction::ViewMedia => Svg::Image,
        GameAction::ViewVideo => Svg::Play,
        GameAction::Launch => Svg::Disc,
        GameAction::FindSimilar => Svg::Search,
        GameAction::DeleteGame => Svg::Delete,
        GameAction::ToggleFavorite => Svg::Star,
        GameAction::ToggleCollection(_) | GameAction::AddToCustom => Svg::Save,
        GameAction::Scrape => Svg::Camera,
        GameAction::Advanced => Svg::Settings,
        GameAction::EditMetadata => Svg::Edit,
    }
}

impl Ui {
    /// The menu of a game (hold A on it): the same frame and rows as every other menu.
    pub(super) fn game_menu(&mut self, g: &mut Gfx, screen: Rect, model: &Model) {
        let Some(menu) = &model.game_menu else { return };
        self.dim(g, screen);
        let mut groups: Vec<MenuGroup> = Vec::new();
        let mut entry_no = 0;
        for row in &menu.rows {
            match row {
                Row::Header(name) => groups.push(MenuGroup { heading: Some(name), rows: Vec::new() }),
                Row::Entry(e) => {
                    if groups.is_empty() {
                        groups.push(MenuGroup { heading: None, rows: Vec::new() });
                    }
                    let row = MenuRow { icon: Some(icon_of(&e.action)), label: &e.label, value: None, toggle: None, submenu: false, selected: entry_no == menu.cursor, hit: Hit::GameEntry(entry_no) };
                    entry_no += 1;
                    if let Some(group) = groups.last_mut() {
                        group.rows.push(row);
                    }
                }
            }
        }
        self.menu_card(g, screen, &menu.title, &groups);
    }
}
