//! Editing a game's metadata (EmulationStation's "edit this game's metadata"):
//! the fields become rows of the features page, the changes are held until the
//! user saves, and saving writes them to the system's `gamelist.xml`.

use crate::features::{Choice, Feature};
use crate::featuresview::{FeatureRow, FeaturesView, MetaTarget};
use crate::game_settings::Scope;
use crate::gamelist::GameEntry;
use crate::scanner::Game;

#[derive(Clone, Copy)]
enum Kind {
    Text,
    Bool,
    Rating,
    Date,
}

/// Editable fields in the order EmulationStation lists them: (tag, label, kind, description).
const FIELDS: [(&str, &str, Kind, &str); 14] = [
    ("name", "NAME", Kind::Text, "This game's name"),
    ("sortname", "SORT NAME", Kind::Text, "Name used to sort the game"),
    ("desc", "DESCRIPTION", Kind::Text, "This game's description"),
    ("genre", "GENRE", Kind::Text, "Genre, as shown by the genre filter"),
    ("developer", "DEVELOPER", Kind::Text, "This game's developer"),
    ("publisher", "PUBLISHER", Kind::Text, "This game's publisher"),
    ("releasedate", "RELEASE DATE", Kind::Date, "Release date as YYYY-MM-DD"),
    ("rating", "RATING", Kind::Rating, "Rating in half stars"),
    ("players", "PLAYERS", Kind::Text, "Number of players (1, 2, 1-4...)"),
    ("region", "REGION", Kind::Text, "Regions the game belongs to"),
    ("lang", "LANGUAGES", Kind::Text, "Languages of the game"),
    ("favorite", "FAVORITE", Kind::Bool, "Whether the game is a favorite"),
    ("hidden", "HIDDEN", Kind::Bool, "Hidden games are left out of the lists"),
    ("kidgame", "KID GAME", Kind::Bool, "Suitable for children"),
];

/// `YYYYMMDDTHHMMSS` → `YYYY-MM-DD`.
fn date_shown(stamp: &str) -> Option<String> {
    let d = stamp.get(..8).filter(|d| d.chars().all(|c| c.is_ascii_digit()) && *d != "00000000")?;
    Some(format!("{}-{}-{}", &d[..4], &d[4..6], &d[6..]))
}

/// `YYYY-MM-DD` → `YYYYMMDDT000000`; `None` when it is not a date.
pub fn date_stored(text: &str) -> Option<String> {
    let mut parts = text.trim().split('-');
    let (y, m, d) = (parts.next()?, parts.next()?, parts.next()?);
    let ok = parts.next().is_none() && y.len() == 4 && (1..=2).contains(&m.len()) && (1..=2).contains(&d.len());
    let (m, d) = (m.parse::<u32>().ok()?, d.parse::<u32>().ok()?);
    (ok && y.chars().all(|c| c.is_ascii_digit()) && (1..=12).contains(&m) && (1..=31).contains(&d)).then(|| format!("{y}{m:02}{d:02}T000000"))
}

fn current(game: &Game, tag: &str) -> Option<String> {
    let meta = game.meta.as_ref();
    let extra = |k: &str| meta.and_then(|m| m.extra.get(k).cloned());
    match tag {
        "name" => Some(game.name.clone()),
        "desc" => meta.and_then(|m| m.desc.clone()),
        "genre" => meta.and_then(|m| m.genre.clone()),
        "developer" => meta.and_then(|m| m.developer.clone()),
        "publisher" => meta.and_then(|m| m.publisher.clone()),
        "players" => meta.and_then(|m| m.players.clone()),
        "releasedate" => meta.and_then(|m| m.releasedate.as_deref().and_then(date_shown)),
        "rating" => meta.and_then(|m| m.rating).filter(|r| *r > 0.0).map(|r| format!("{r:.1}")),
        "favorite" => Some(game.favorite.to_string()),
        "hidden" => meta.map(|m| m.hidden.to_string()),
        other => extra(other),
    }
    .filter(|v| !v.is_empty())
}

fn choices(kind: Kind) -> Vec<Choice> {
    match kind {
        Kind::Text | Kind::Date => Vec::new(),
        Kind::Bool => vec![Choice { name: "Yes".into(), value: "true".into() }, Choice { name: "No".into(), value: "false".into() }],
        Kind::Rating => (1..=10).map(|n| Choice { name: format!("{} ★", f64::from(n) / 2.0), value: format!("{:.1}", f64::from(n) / 10.0) }).collect(),
    }
}

/// The page for `game`.
pub fn editor(game: &Game) -> FeaturesView {
    let rows: Vec<FeatureRow> = FIELDS
        .iter()
        .map(|(tag, label, kind, description)| {
            let feature = Feature {
                key: (*tag).to_string(),
                name: (*label).to_string(),
                description: (*description).to_string(),
                choices: Vec::new(),
                preset: None,
                group: "METADATA".to_string(),
                submenu: None,
                order: None,
            };
            let nullable = !matches!(kind, Kind::Bool);
            let value = current(game, tag).or_else(|| (!nullable).then(|| "false".to_string()));
            FeatureRow { feature, choices: choices(*kind), value, empty: "—", nullable, submenu: None, date: matches!(kind, Kind::Date) }
        })
        .collect();
    let original = rows.iter().map(|r| r.value.clone()).collect();
    let mut view = FeaturesView { title: game.name.to_uppercase(), scope: Scope::Global, rows, cursor: 0, edit: None, meta: None, picker: None, calendar: None, sub: None, parent_cursor: 0 };
    view.meta = Some(MetaTarget { rom: game.path.clone(), original });
    view
}

/// The gamelist element of each edited field, as `gamelist_edit` writes them (`None` removes it).
pub fn xml_fields(changes: &[(String, Option<String>)]) -> Vec<(String, Option<String>)> {
    changes
        .iter()
        .filter_map(|(key, value)| match key.as_str() {
            "releasedate" => match value {
                Some(v) => date_stored(v).map(|d| (key.clone(), Some(d))),
                None => Some((key.clone(), None)),
            },
            // As EmulationStation: false flags are not written.
            "favorite" | "hidden" | "kidgame" => Some((key.clone(), value.clone().filter(|v| v == "true"))),
            _ => Some((key.clone(), value.clone())),
        })
        .collect()
}

/// Puts the saved values on a game held in memory.
pub fn apply(game: &mut Game, changes: &[(String, Option<String>)]) {
    for (key, value) in xml_fields(changes) {
        let meta = game.meta.get_or_insert_with(GameEntry::default);
        let text = value.clone();
        match key.as_str() {
            "name" => {
                if let Some(n) = text.clone() {
                    game.name = n;
                }
                meta.name = text;
            }
            "desc" => meta.desc = text,
            "genre" => meta.genre = text,
            "developer" => meta.developer = text,
            "publisher" => meta.publisher = text,
            "players" => meta.players = text,
            "releasedate" => meta.releasedate = text,
            "rating" => meta.rating = text.and_then(|t| t.parse().ok()),
            "favorite" => game.favorite = text.is_some(),
            "hidden" => meta.hidden = text.is_some(),
            other => match text {
                Some(t) => {
                    meta.extra.insert(other.to_string(), t);
                }
                None => {
                    meta.extra.remove(other);
                }
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::featuresview::Outcome;
    use crate::input::Button;
    use std::path::PathBuf;

    fn game() -> Game {
        let meta = GameEntry { desc: Some("old".into()), rating: Some(0.6), releasedate: Some("19950303T000000".into()), ..GameEntry::default() };
        Game { name: "Mario".into(), path: PathBuf::from("/r/snes/mario.sfc"), image: None, thumbnail: None, marquee: None, favorite: false, meta: Some(meta), origin: None }
    }

    #[test]
    fn rows_show_the_current_values() {
        let v = editor(&game());
        let shown = |k: &str| v.rows.iter().find(|r| r.feature.key == k).map(FeatureRow::shown);
        assert_eq!(shown("name").as_deref(), Some("Mario"));
        assert_eq!(shown("releasedate").as_deref(), Some("1995-03-03"));
        assert_eq!(shown("rating").as_deref(), Some("3 ★"));
        assert_eq!(shown("genre").as_deref(), Some("—"));
        assert_eq!(shown("favorite").as_deref(), Some("No"));
        assert!(v.changes().is_empty());
    }

    #[test]
    fn changes_are_held_until_saved() {
        let mut v = editor(&game());
        v.cursor = v.rows.iter().position(|r| r.feature.key == "favorite").unwrap();
        v.handle(Button::Right); // Yes
        assert_eq!(v.changes(), vec![("favorite".to_string(), Some("true".to_string()))]);
        assert_eq!(v.handle(Button::Start), Outcome::Save);
        assert_eq!(v.handle(Button::Select), Outcome::Scrape);
        v.handle(Button::Right); // No again
        assert!(v.changes().is_empty(), "back to the original value");
    }

    #[test]
    fn dates_convert_both_ways_and_reject_nonsense() {
        assert_eq!(date_stored("1995-3-3").as_deref(), Some("19950303T000000"));
        assert_eq!(date_stored("1995-13-01"), None);
        assert_eq!(date_stored("soon"), None);
        assert_eq!(date_shown("19950303T000000").as_deref(), Some("1995-03-03"));
    }

    #[test]
    fn applying_updates_the_game_and_skips_false_flags_in_the_file() {
        let mut g = game();
        let changes = vec![
            ("name".to_string(), Some("Super Mario".to_string())),
            ("favorite".to_string(), Some("true".to_string())),
            ("hidden".to_string(), Some("false".to_string())),
            ("region".to_string(), Some("eu".to_string())),
            ("desc".to_string(), None),
        ];
        apply(&mut g, &changes);
        assert_eq!(g.name, "Super Mario");
        assert!(g.favorite);
        let m = g.meta.as_ref().unwrap();
        assert!(!m.hidden && m.desc.is_none());
        assert_eq!(m.extra.get("region").map(String::as_str), Some("eu"));
        let fields = xml_fields(&changes);
        assert!(fields.contains(&("hidden".to_string(), None)), "false flags are removed from the file");
    }
}
