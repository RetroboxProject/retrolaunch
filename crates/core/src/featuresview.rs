//! The features page: one row per feature of a scope (all systems, a system, a
//! game) with its current value. ←/→ change it, X puts it back to the default,
//! A steps forward (or opens the on-screen keyboard for free-text features).
//! Pure state: the model feeds buttons in and the app stores what changes.

use crate::features::{Choice, Feature, Locations};
use crate::input::Button;
use crate::game_settings::Scope;
use crate::vkeyboard::{Keyboard, Outcome as KeyOutcome};

/// Key of the emulator row; the app handles it apart from the stored features.
pub const EMULATOR_KEY: &str = "__emulator";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FeatureRow {
    pub feature: Feature,
    /// Selectable values (empty: free text).
    pub choices: Vec<Choice>,
    /// Value set in this scope; `None` is "Default".
    pub value: Option<String>,
    /// What an unset row shows.
    pub empty: &'static str,
    /// Whether the row can be unset (false: a yes/no that always has a value).
    pub nullable: bool,
}

impl FeatureRow {
    /// What the row shows on its right.
    pub fn shown(&self) -> String {
        match &self.value {
            None => self.empty.to_string(),
            Some(v) => self.choices.iter().find(|c| &c.value == v).map_or_else(|| v.clone(), |c| c.name.clone()),
        }
    }

    pub fn is_text(&self) -> bool {
        self.choices.is_empty()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FeaturesView {
    pub title: String,
    pub scope: Scope,
    pub rows: Vec<FeatureRow>,
    pub cursor: usize,
    /// Free-text editor for the row under the cursor.
    pub edit: Option<Keyboard>,
    /// Set when the page edits a game's metadata: changes are held until saved.
    pub meta: Option<MetaTarget>,
}

/// What a metadata page edits and how it started.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MetaTarget {
    pub rom: std::path::PathBuf,
    /// Value of each row when the page opened.
    pub original: Vec<Option<String>>,
}

/// What a button did, for the model to act on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Nothing,
    /// Store (or, for `None`, remove) `key` in `scope`.
    Set { scope: Scope, key: String, value: Option<String> },
    Close,
    /// Start on a metadata page: save and close.
    Save,
}

impl FeaturesView {
    /// `current` gives the value stored for a feature key in `scope`.
    pub fn new(title: impl Into<String>, scope: Scope, features: Vec<Feature>, loc: &Locations, current: impl Fn(&str) -> Option<String>) -> Self {
        let rows = features
            .into_iter()
            .map(|f| FeatureRow { choices: loc.choices(&f), value: current(&f.key).filter(|v| !v.is_empty()), empty: "Default", nullable: true, feature: f })
            .collect();
        Self { title: title.into(), scope, rows, cursor: 0, edit: None, meta: None }
    }

    /// Puts the emulator/core choice first, as the top row of the page.
    pub fn with_emulator(mut self, choices: Vec<Choice>, current: Option<String>) -> Self {
        let feature = Feature {
            key: EMULATOR_KEY.to_string(),
            name: "EMULATOR".to_string(),
            description: "Emulator and core used to run it. Default follows the system's setting.".to_string(),
            choices: choices.clone(),
            preset: None,
            group: "EMULATOR".to_string(),
            submenu: None,
            order: None,
        };
        self.rows.insert(0, FeatureRow { feature, choices, value: current, empty: "Default", nullable: true });
        self
    }

    /// Rows whose value differs from when the page opened: `(key, new value)`.
    pub fn changes(&self) -> Vec<(String, Option<String>)> {
        let Some(meta) = &self.meta else { return Vec::new() };
        self.rows.iter().zip(&meta.original).filter(|(r, o)| &r.value != *o).map(|(r, _)| (r.feature.key.clone(), r.value.clone())).collect()
    }

    pub fn description(&self) -> &str {
        self.rows.get(self.cursor).map_or("", |r| r.feature.description.as_str())
    }

    /// Section heading of the row under the cursor.
    pub fn section(&self) -> String {
        self.rows.get(self.cursor).map(|r| r.feature.section()).unwrap_or_default()
    }

    fn set(&mut self, i: usize, value: Option<String>) -> Outcome {
        let Some(row) = self.rows.get_mut(i) else { return Outcome::Nothing };
        if row.value == value {
            return Outcome::Nothing;
        }
        row.value = value.clone();
        Outcome::Set { scope: self.scope.clone(), key: row.feature.key.clone(), value }
    }

    /// Moves to the next (`+1`) or previous value: Default, then each choice, wrapping.
    fn cycle(&mut self, i: usize, step: isize) -> Outcome {
        let Some(row) = self.rows.get(i) else { return Outcome::Nothing };
        if row.is_text() {
            return Outcome::Nothing;
        }
        let found = row.value.as_ref().and_then(|v| row.choices.iter().position(|c| &c.value == v));
        if !row.nullable {
            let n = row.choices.len() as isize;
            let next = (found.map_or(-1, |p| p as isize) + step).rem_euclid(n);
            return self.set(i, Some(row.choices[next as usize].value.clone()));
        }
        let n = row.choices.len() as isize + 1; // 0 = Default
        let cur = found.map_or(0, |p| p as isize + 1);
        let next = (cur + step).rem_euclid(n);
        let value = (next > 0).then(|| row.choices[next as usize - 1].value.clone());
        self.set(i, value)
    }

    pub fn handle(&mut self, b: Button) -> Outcome {
        if let Some(kb) = &mut self.edit {
            return match kb.press(b) {
                KeyOutcome::Editing => Outcome::Nothing,
                KeyOutcome::Cancelled => {
                    self.edit = None;
                    Outcome::Nothing
                }
                KeyOutcome::Done => self.finish_edit(),
            };
        }
        let n = self.rows.len();
        match b {
            Button::Up if n > 0 => self.cursor = (self.cursor + n - 1) % n,
            Button::Down if n > 0 => self.cursor = (self.cursor + 1) % n,
            Button::PageUp => self.cursor = self.cursor.saturating_sub(8),
            Button::PageDown => self.cursor = (self.cursor + 8).min(n.saturating_sub(1)),
            Button::Left => return self.cycle(self.cursor, -1),
            Button::Right => return self.cycle(self.cursor, 1),
            Button::A => return self.activate(self.cursor),
            Button::X if self.rows.get(self.cursor).is_some_and(|r| r.nullable) => return self.set(self.cursor, None),
            Button::Start if self.meta.is_some() => return Outcome::Save,
            Button::B | Button::Start => return Outcome::Close,
            _ => {}
        }
        Outcome::Nothing
    }

    fn activate(&mut self, i: usize) -> Outcome {
        let Some(row) = self.rows.get(i) else { return Outcome::Nothing };
        if row.is_text() {
            let mut kb = Keyboard::new(false);
            kb.text = row.value.clone().unwrap_or_default();
            self.edit = Some(kb);
            return Outcome::Nothing;
        }
        self.cycle(i, 1)
    }

    fn finish_edit(&mut self) -> Outcome {
        let text = self.edit.take().map(|k| k.text).unwrap_or_default();
        self.set(self.cursor, (!text.is_empty()).then_some(text))
    }

    /// Mouse/touch on row `i`: select it, and step it forward if it already was.
    pub fn pointer(&mut self, i: usize) -> Outcome {
        if self.edit.is_some() || i >= self.rows.len() {
            return Outcome::Nothing;
        }
        if self.cursor == i {
            return self.activate(i);
        }
        self.cursor = i;
        Outcome::Nothing
    }

    /// Physical keyboard text for the editor.
    pub fn type_text(&mut self, s: &str) {
        if let Some(k) = &mut self.edit {
            k.type_str(s);
        }
    }

    pub fn backspace(&mut self) {
        if let Some(k) = &mut self.edit {
            k.backspace();
        }
    }

    /// Focus/press an on-screen keyboard key (pointer input).
    pub fn key_pointer(&mut self, row: usize, col: usize) -> Outcome {
        let Some(kb) = &mut self.edit else { return Outcome::Nothing };
        kb.focus(row, col);
        match kb.activate() {
            KeyOutcome::Done => self.finish_edit(),
            KeyOutcome::Cancelled => {
                self.edit = None;
                Outcome::Nothing
            }
            KeyOutcome::Editing => Outcome::Nothing,
        }
    }

    /// Is a free-text field the one being edited? (the app then routes typed text here)
    pub fn wants_text(&self) -> bool {
        self.edit.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::FeatureCatalog;

    fn view(current: Option<&str>) -> FeaturesView {
        let mut c = FeatureCatalog::default();
        c.add_yaml("emulator_name: _global_config\nsharedFeatures: [smooth, shaderset, note]\ngroups:\n  GENERAL:\n    items:\n      - {name: SMOOTH, value: smooth, choices: [{name: 'On', value: 1}, {name: 'Off', value: 0}]}\n      - {name: SHADER SET, value: shaderset, preset: shaderset}\n      - {name: NOTE, value: note, preset: input}\n").unwrap();
        FeaturesView::new("SNES", Scope::System("snes".into()), c.global_features(), &Locations::default(), |k| (k == "smooth").then(|| current.map(str::to_string)).flatten())
    }

    fn set(key: &str, value: Option<&str>) -> Outcome {
        Outcome::Set { scope: Scope::System("snes".into()), key: key.into(), value: value.map(str::to_string) }
    }

    #[test]
    fn values_cycle_through_default_and_choices() {
        let mut v = view(None);
        let first = v.rows[0].feature.key.clone();
        assert_eq!(v.rows[0].shown(), "Default");
        assert_eq!(v.handle(Button::Right), set(&first, Some("1")));
        assert_eq!(v.rows[0].shown(), "On");
        assert_eq!(v.handle(Button::A), set(&first, Some("0")));
        assert_eq!(v.handle(Button::A), set(&first, None), "wraps back to Default");
        assert_eq!(v.handle(Button::Left), set(&first, Some("0")));
    }

    #[test]
    fn x_resets_to_default_and_only_reports_real_changes() {
        let mut v = view(Some("0"));
        let key = v.rows[0].feature.key.clone();
        assert_eq!(v.rows[0].shown(), "Off");
        assert_eq!(v.handle(Button::X), set(&key, None));
        assert_eq!(v.handle(Button::X), Outcome::Nothing, "already default");
    }

    #[test]
    fn up_and_down_wrap_and_b_closes() {
        let mut v = view(None);
        v.handle(Button::Up);
        assert_eq!(v.cursor, v.rows.len() - 1);
        v.handle(Button::Down);
        assert_eq!(v.cursor, 0);
        assert_eq!(v.handle(Button::B), Outcome::Close);
    }

    #[test]
    fn a_preset_without_installed_sets_offers_none() {
        let mut v = view(None);
        v.cursor = v.rows.iter().position(|r| r.feature.key == "shaderset").unwrap();
        assert_eq!(v.rows[v.cursor].choices.len(), 1, "only None");
        assert_eq!(v.handle(Button::Right), set("shaderset", Some("none")));
    }

    #[test]
    fn free_text_opens_the_keyboard_and_saves_on_done() {
        let mut v = view(None);
        v.cursor = v.rows.iter().position(|r| r.feature.key == "note").unwrap();
        assert!(v.handle(Button::A) == Outcome::Nothing && v.wants_text());
        v.type_text("hi");
        let kb = v.edit.as_mut().unwrap();
        kb.row = 4;
        kb.col = 4; // the OK key
        assert_eq!(v.handle(Button::A), set("note", Some("hi")));
        assert!(!v.wants_text());
    }

    #[test]
    fn pointer_selects_then_steps() {
        let mut v = view(None);
        assert_eq!(v.pointer(1), Outcome::Nothing);
        assert_eq!(v.cursor, 1);
        assert!(matches!(v.pointer(1), Outcome::Set { .. }));
    }

    #[test]
    fn the_emulator_row_comes_first() {
        let choices = vec![Choice { name: "libretro/snes9x".into(), value: "libretro/snes9x".into() }];
        let mut v = view(None).with_emulator(choices, None);
        assert_eq!(v.rows[0].feature.key, EMULATOR_KEY);
        assert_eq!(v.rows[0].shown(), "Default");
        assert_eq!(v.handle(Button::Right), Outcome::Set { scope: Scope::System("snes".into()), key: EMULATOR_KEY.into(), value: Some("libretro/snes9x".into()) });
    }
}
