//! The menu that opens on a game when A is held (EmulationStation's
//! `GuiGameOptions`): a side panel of grouped entries. The layout and the rules
//! for which entries appear follow EmulationStation; entries whose feature the
//! launcher does not have yet are shown anyway and say so when chosen.

use crate::input::Button;

pub const GROUP_MEDIA: &str = "GAME MEDIA";
pub const GROUP_GAME: &str = "GAME";
pub const GROUP_COLLECTIONS: &str = "COLLECTIONS";
pub const GROUP_OPTIONS: &str = "OPTIONS";

/// What an entry does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GameAction {
    ViewManual,
    ViewMagazine,
    ViewMap,
    ViewVideo,
    ViewMedia,
    Launch,
    FindSimilar,
    DeleteGame,
    ToggleFavorite,
    /// Put the game in, or take it out of, this custom collection.
    ToggleCollection(String),
    /// Open the list of custom collections to add the game to.
    AddToCustom,
    Scrape,
    Advanced,
    EditMetadata,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub label: String,
    pub action: GameAction,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Row {
    Header(String),
    Entry(Entry),
}

/// What the menu needs to know about the game under the cursor.
#[derive(Debug, Clone, Default)]
pub struct GameFacts {
    pub name: String,
    pub has_manual: bool,
    pub has_magazine: bool,
    pub has_map: bool,
    pub has_video: bool,
    /// The game is listed in a real system or a group (not in a collection),
    /// so it can be added to collections.
    pub appendable: bool,
    pub favorite: bool,
    /// Enabled custom collections and whether the game is already in each.
    pub collections: Vec<(String, bool)>,
    /// The custom collection being browsed, if any.
    pub in_collection: Option<String>,
    /// The system has features or emulator choices to edit.
    pub has_features: bool,
}

/// The side menu: rows with group headers, a cursor over the entries and,
/// for a sub-list, the menu to go back to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameMenu {
    pub title: String,
    pub rows: Vec<Row>,
    /// Index among the entries (headers do not count).
    pub cursor: usize,
    pub parent: Option<Box<GameMenu>>,
}

/// What a button did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Nothing,
    Close,
    Do(GameAction),
}

fn entry(label: impl Into<String>, action: GameAction) -> Row {
    Row::Entry(Entry { label: label.into(), action })
}

fn header(name: &str) -> Row {
    Row::Header(name.to_string())
}

impl GameMenu {
    /// The menu of EmulationStation for these facts.
    pub fn build(f: &GameFacts) -> Self {
        let mut rows = Vec::new();
        if f.has_manual || f.has_magazine || f.has_map || f.has_video {
            rows.push(header(GROUP_MEDIA));
            if f.has_manual {
                rows.push(entry("VIEW GAME MANUAL", GameAction::ViewManual));
            }
            if f.has_magazine {
                rows.push(entry("VIEW GAME MAGAZINE", GameAction::ViewMagazine));
            }
            if f.has_map {
                rows.push(entry("VIEW GAME MAP", GameAction::ViewMap));
            }
            if f.has_video {
                rows.push(entry("VIEW FULLSCREEN VIDEO", GameAction::ViewVideo));
            }
        }
        rows.push(header(GROUP_GAME));
        rows.push(entry("LAUNCH", GameAction::Launch));
        rows.push(entry("FIND SIMILAR GAMES...", GameAction::FindSimilar));
        rows.push(entry("DELETE GAME", GameAction::DeleteGame));

        if f.appendable || f.in_collection.is_some() {
            rows.push(header(GROUP_COLLECTIONS));
        }
        if f.appendable {
            rows.push(entry(if f.favorite { "REMOVE FROM FAVORITES" } else { "ADD TO FAVORITES" }, GameAction::ToggleFavorite));
            let addable = f.collections.iter().filter(|(_, inside)| !inside).count();
            if addable > 1 {
                rows.push(entry("ADD TO CUSTOM COLLECTION...", GameAction::AddToCustom));
            }
            for (name, inside) in &f.collections {
                if !inside && addable > 1 {
                    continue;
                }
                let label = format!("{} {}", if *inside { "REMOVE FROM" } else { "ADD TO" }, name.to_uppercase());
                rows.push(entry(label, GameAction::ToggleCollection(name.clone())));
            }
        }
        if let Some(name) = &f.in_collection {
            rows.push(entry(format!("REMOVE FROM {}", name.to_uppercase()), GameAction::ToggleCollection(name.clone())));
        }
        if f.in_collection.is_none() {
            rows.push(header(GROUP_OPTIONS));
            rows.push(entry("SCRAPE", GameAction::Scrape));
            if f.has_features {
                rows.push(entry("ADVANCED GAME OPTIONS", GameAction::Advanced));
            }
            rows.push(entry("EDIT THIS GAME'S METADATA", GameAction::EditMetadata));
        }
        Self { title: f.name.clone(), rows, cursor: 0, parent: None }
    }

    /// The list opened by "ADD TO CUSTOM COLLECTION...": one entry per collection the game is not in.
    pub fn collection_list(self, collections: &[(String, bool)]) -> Self {
        let rows = collections.iter().filter(|(_, inside)| !inside).map(|(n, _)| entry(n.to_uppercase(), GameAction::ToggleCollection(n.clone()))).collect();
        Self { title: "ADD TO CUSTOM COLLECTION...".into(), rows, cursor: 0, parent: Some(Box::new(self)) }
    }

    pub fn entries(&self) -> impl Iterator<Item = &Entry> {
        self.rows.iter().filter_map(|r| match r {
            Row::Entry(e) => Some(e),
            Row::Header(_) => None,
        })
    }

    pub fn len(&self) -> usize {
        self.entries().count()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn selected(&self) -> Option<&Entry> {
        self.entries().nth(self.cursor)
    }

    /// Move the cursor to the n-th entry (pointer selection); `true` when it already was there.
    pub fn select(&mut self, n: usize) -> bool {
        let same = self.cursor == n;
        self.cursor = n.min(self.len().saturating_sub(1));
        same
    }

    pub fn handle(&mut self, b: Button) -> Outcome {
        let n = self.len();
        match b {
            Button::Up if n > 0 => self.cursor = (self.cursor + n - 1) % n,
            Button::Down if n > 0 => self.cursor = (self.cursor + 1) % n,
            Button::A => return self.selected().map_or(Outcome::Nothing, |e| Outcome::Do(e.action.clone())),
            Button::B | Button::Start => return Outcome::Close,
            _ => {}
        }
        Outcome::Nothing
    }

    /// Back to the parent list, or `None` when this is the top menu.
    pub fn back(self) -> Option<GameMenu> {
        self.parent.map(|p| *p)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn labels(m: &GameMenu) -> Vec<String> {
        m.rows
            .iter()
            .map(|r| match r {
                Row::Header(h) => format!("# {h}"),
                Row::Entry(e) => e.label.clone(),
            })
            .collect()
    }

    fn facts() -> GameFacts {
        GameFacts { name: "Sonic".into(), appendable: true, has_features: true, ..GameFacts::default() }
    }

    #[test]
    fn plain_game_gets_game_collections_and_options() {
        let m = GameMenu::build(&facts());
        assert_eq!(
            labels(&m),
            ["# GAME", "LAUNCH", "FIND SIMILAR GAMES...", "DELETE GAME", "# COLLECTIONS", "ADD TO FAVORITES", "# OPTIONS", "SCRAPE", "ADVANCED GAME OPTIONS", "EDIT THIS GAME'S METADATA"]
        );
    }

    #[test]
    fn media_group_only_lists_what_exists() {
        let m = GameMenu::build(&GameFacts { has_manual: true, has_video: true, ..facts() });
        assert_eq!(labels(&m)[..3], ["# GAME MEDIA", "VIEW GAME MANUAL", "VIEW FULLSCREEN VIDEO"]);
    }

    #[test]
    fn favorites_and_collections_follow_the_es_rules() {
        let one = GameMenu::build(&GameFacts { favorite: true, collections: vec![("Kids".into(), false)], ..facts() });
        assert!(labels(&one).windows(2).any(|w| w == ["REMOVE FROM FAVORITES", "ADD TO KIDS"]), "a single collection is offered directly");
        let many = GameMenu::build(&GameFacts { collections: vec![("A".into(), false), ("B".into(), false), ("C".into(), true)], ..facts() });
        let l = labels(&many);
        assert!(l.contains(&"ADD TO CUSTOM COLLECTION...".to_string()));
        assert!(l.contains(&"REMOVE FROM C".to_string()));
        assert!(!l.contains(&"ADD TO A".to_string()), "with several, adding goes through the sub-list");
    }

    #[test]
    fn collection_view_only_offers_removal_and_no_options() {
        let m = GameMenu::build(&GameFacts { appendable: false, in_collection: Some("Best".into()), ..facts() });
        let l = labels(&m);
        assert!(l.contains(&"REMOVE FROM BEST".to_string()));
        assert!(!l.contains(&"# OPTIONS".to_string()));
    }

    #[test]
    fn cursor_skips_headers_wraps_and_picks_actions() {
        let mut m = GameMenu::build(&facts());
        assert_eq!(m.selected().map(|e| e.label.as_str()), Some("LAUNCH"));
        assert_eq!(m.handle(Button::Up), Outcome::Nothing);
        assert_eq!(m.selected().map(|e| e.label.as_str()), Some("EDIT THIS GAME'S METADATA"));
        m.handle(Button::Down);
        assert_eq!(m.handle(Button::A), Outcome::Do(GameAction::Launch));
        assert_eq!(m.handle(Button::B), Outcome::Close);
    }

    #[test]
    fn sub_list_goes_back_to_its_parent() {
        let cols = vec![("A".to_string(), false), ("B".to_string(), false), ("C".to_string(), true)];
        let sub = GameMenu::build(&facts()).collection_list(&cols);
        assert_eq!(labels(&sub), ["A", "B"]);
        assert_eq!(sub.title, "ADD TO CUSTOM COLLECTION...");
        let back = sub.back().unwrap();
        assert_eq!(back.title, "Sonic");
        assert!(back.back().is_none());
    }
}
