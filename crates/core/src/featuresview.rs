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
    /// A row that opens the submenu of this name (its features are the rows tagged with it).
    pub submenu: Option<String>,
    /// A date (`YYYY-MM-DD`), edited with the calendar.
    pub date: bool,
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

    /// Index of the "on" choice when the row is a yes/no setting (two choices named
    /// On/Off, Yes/No, true/false…), which is drawn as a switch.
    pub fn on_choice(&self) -> Option<usize> {
        let [a, b] = self.choices.as_slice() else { return None };
        let on = |c: &Choice| matches!(c.name.to_lowercase().as_str(), "on" | "yes" | "true" | "enabled" | "enable");
        let off = |c: &Choice| matches!(c.name.to_lowercase().as_str(), "off" | "no" | "false" | "disabled" | "disable");
        match (on(a) && off(b), off(a) && on(b)) {
            (true, _) => Some(0),
            (_, true) => Some(1),
            _ => None,
        }
    }

    /// `Some(state)` for a switch row; the inner `None` is "not set in this scope".
    pub fn switch(&self) -> Option<Option<bool>> {
        let on = self.on_choice()?;
        Some(self.value.as_ref().and_then(|v| self.choices.iter().position(|c| &c.value == v)).map(|p| p == on))
    }

    /// Values offered by the list of a row: "Default" first when it can be unset.
    pub fn options(&self) -> Vec<String> {
        let mut v: Vec<String> = self.nullable.then(|| self.empty.to_string()).into_iter().collect();
        v.extend(self.choices.iter().map(|c| c.name.clone()));
        v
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
    /// Open list of the values of the row under the cursor (cursor inside it).
    pub picker: Option<usize>,
    /// The date picker, open on a date row.
    pub calendar: Option<crate::calendar::Calendar>,
    /// Submenu being shown (`None`: the top page) and the cursor to return to when leaving it.
    pub sub: Option<String>,
    pub(crate) parent_cursor: usize,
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
    /// Select on a metadata page: scrape the game.
    Scrape,
}

impl FeaturesView {
    /// `current` gives the value stored for a feature key in `scope`.
    pub fn new(title: impl Into<String>, scope: Scope, features: Vec<Feature>, loc: &Locations, current: impl Fn(&str) -> Option<String>) -> Self {
        let mut rows: Vec<FeatureRow> = Vec::new();
        let mut keys = std::collections::HashSet::new();
        for f in features {
            // The same feature can be offered by several shared blocks: show it once.
            if !keys.insert(f.key.clone()) {
                continue;
            }
            if let Some(name) = f.submenu.clone().filter(|n| !rows.iter().any(|r| r.submenu.as_deref() == Some(n.as_str()))) {
                // The submenu's own row stands where its first feature would.
                let feature = Feature { key: format!("__submenu:{name}"), name: name.clone(), description: String::new(), choices: Vec::new(), preset: None, group: f.group.clone(), submenu: None, order: None };
                rows.push(FeatureRow { feature, choices: Vec::new(), value: None, empty: "", nullable: false, submenu: Some(name), date: false });
            }
            rows.push(FeatureRow { choices: loc.choices(&f), value: current(&f.key).filter(|v| !v.is_empty()), empty: "Default", nullable: true, submenu: None, date: false, feature: f });
        }
        let mut view = Self { title: title.into(), scope, rows, cursor: 0, edit: None, meta: None, picker: None, calendar: None, sub: None, parent_cursor: 0 };
        view.cursor = view.first_visible();
        view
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
        self.rows.insert(0, FeatureRow { feature, choices, value: current, empty: "Default", nullable: true, submenu: None, date: false });
        self
    }

    /// Is row `i` on the page being shown (the top page or the open submenu)?
    pub fn is_visible(&self, i: usize) -> bool {
        let Some(r) = self.rows.get(i) else { return false };
        match (&self.sub, &r.submenu, &r.feature.submenu) {
            (None, Some(_), _) | (None, None, None) => true,
            (Some(cur), None, Some(name)) => cur == name,
            _ => false,
        }
    }

    /// Indexes of the rows on the current page.
    pub fn visible_rows(&self) -> Vec<usize> {
        (0..self.rows.len()).filter(|i| self.is_visible(*i)).collect()
    }

    /// Is the cursor on the first visible row?
    pub fn at_top(&self) -> bool {
        self.visible_rows().first().is_none_or(|f| *f >= self.cursor)
    }

    /// Is the cursor on the last visible row?
    pub fn at_bottom(&self) -> bool {
        self.visible_rows().last().is_none_or(|l| *l <= self.cursor)
    }

    /// Moves the cursor to the first (`!bottom`) or last visible row.
    pub fn go_to_edge(&mut self, bottom: bool) {
        let vis = self.visible_rows();
        if let Some(i) = if bottom { vis.last() } else { vis.first() } {
            self.cursor = *i;
        }
    }

    fn first_visible(&self) -> usize {
        self.visible_rows().first().copied().unwrap_or(0)
    }

    /// The visible row `step` places from `from` (wrapping).
    fn moved(&self, from: usize, step: isize) -> usize {
        let vis = self.visible_rows();
        let Some(pos) = vis.iter().position(|i| *i == from) else { return vis.first().copied().unwrap_or(0) };
        vis[(pos as isize + step).rem_euclid(vis.len() as isize) as usize]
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
        if let (Some(state), Some(on)) = (row.switch(), row.on_choice()) {
            // A switch flips between its two values; unset goes to "on" first.
            let target = if state == Some(true) { 1 - on } else { on };
            return self.set(i, Some(row.choices[target].value.clone()));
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
        if self.picker.is_some() {
            return self.picker_press(b);
        }
        if self.calendar.is_some() {
            return self.calendar_press(b);
        }
        let vis = self.visible_rows();
        match b {
            Button::Up if !vis.is_empty() => self.cursor = self.moved(self.cursor, -1),
            Button::Down if !vis.is_empty() => self.cursor = self.moved(self.cursor, 1),
            Button::PageUp | Button::PageDown if !vis.is_empty() => {
                let pos = vis.iter().position(|i| *i == self.cursor).unwrap_or(0);
                let to = if b == Button::PageUp { pos.saturating_sub(8) } else { (pos + 8).min(vis.len() - 1) };
                self.cursor = vis[to];
            }
            Button::Left => return self.cycle(self.cursor, -1),
            Button::Right => return self.cycle(self.cursor, 1),
            Button::A => return self.activate(self.cursor),
            Button::X if self.rows.get(self.cursor).is_some_and(|r| r.nullable) => return self.set(self.cursor, None),
            Button::Start if self.meta.is_some() => return Outcome::Save,
            Button::Select if self.meta.is_some() => return Outcome::Scrape,
            Button::B if self.sub.is_some() => self.leave_submenu(),
            Button::B | Button::Start => return Outcome::Close,
            _ => {}
        }
        Outcome::Nothing
    }

    fn leave_submenu(&mut self) {
        self.sub = None;
        self.cursor = self.parent_cursor;
    }

    fn activate(&mut self, i: usize) -> Outcome {
        let Some(row) = self.rows.get(i) else { return Outcome::Nothing };
        if let Some(name) = row.submenu.clone() {
            self.parent_cursor = self.cursor;
            self.sub = Some(name);
            self.cursor = self.first_visible();
            return Outcome::Nothing;
        }
        if row.date {
            self.calendar = Some(crate::calendar::Calendar::new(row.value.as_deref()));
            return Outcome::Nothing;
        }
        if row.is_text() {
            let mut kb = Keyboard::new(false);
            kb.text = row.value.clone().unwrap_or_default();
            self.edit = Some(kb);
            return Outcome::Nothing;
        }
        if row.switch().is_some() {
            return self.cycle(i, 1);
        }
        let selected = row.value.as_ref().and_then(|v| row.choices.iter().position(|c| &c.value == v));
        self.picker = Some(selected.map_or(0, |p| p + usize::from(row.nullable)));
        Outcome::Nothing
    }

    fn calendar_press(&mut self, b: Button) -> Outcome {
        let Some(cal) = self.calendar.as_mut() else { return Outcome::Nothing };
        let out = cal.press(b);
        self.calendar_outcome(out)
    }

    fn calendar_outcome(&mut self, out: crate::calendar::Outcome) -> Outcome {
        use crate::calendar::Outcome as C;
        match out {
            C::Editing => Outcome::Nothing,
            C::Cancelled => {
                self.calendar = None;
                Outcome::Nothing
            }
            C::Picked(d) => {
                self.calendar = None;
                self.set(self.cursor, Some(d.text()))
            }
            C::Cleared => {
                self.calendar = None;
                self.set(self.cursor, None)
            }
        }
    }

    /// Mouse/touch on a cell of the calendar.
    pub fn calendar_click(&mut self, i: usize) -> Outcome {
        let Some(cal) = self.calendar.as_mut() else { return Outcome::Nothing };
        let out = cal.click(i);
        self.calendar_outcome(out)
    }

    /// Mouse/touch on the calendar's heading (zoom out) or its page arrows.
    pub fn calendar_nav(&mut self, forward: Option<bool>) {
        if let Some(cal) = self.calendar.as_mut() {
            match forward {
                Some(f) => cal.page(f),
                None => cal.zoom_out(),
            }
        }
    }

    fn picker_press(&mut self, b: Button) -> Outcome {
        let Some(row) = self.rows.get(self.cursor) else {
            self.picker = None;
            return Outcome::Nothing;
        };
        let n = row.options().len();
        let Some(cur) = self.picker.as_mut() else { return Outcome::Nothing };
        match b {
            Button::Up => *cur = (*cur + n - 1) % n,
            Button::Down => *cur = (*cur + 1) % n,
            Button::A => {
                let at = *cur;
                return self.pick(at);
            }
            Button::B | Button::Start => self.picker = None,
            _ => {}
        }
        Outcome::Nothing
    }

    /// Chooses entry `i` of the open list.
    pub fn pick(&mut self, i: usize) -> Outcome {
        self.picker = None;
        let Some(row) = self.rows.get(self.cursor) else { return Outcome::Nothing };
        let value = if row.nullable {
            i.checked_sub(1).and_then(|p| row.choices.get(p)).map(|c| c.value.clone())
        } else {
            row.choices.get(i).map(|c| c.value.clone())
        };
        self.set(self.cursor, value)
    }

    fn finish_edit(&mut self) -> Outcome {
        let text = self.edit.take().map(|k| k.text).unwrap_or_default();
        self.set(self.cursor, (!text.is_empty()).then_some(text))
    }

    /// Mouse/touch on row `i`: select it, and step it forward if it already was.
    pub fn pointer(&mut self, i: usize) -> Outcome {
        if self.edit.is_some() || self.picker.is_some() || self.calendar.is_some() || !self.is_visible(i) {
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
        assert_eq!(v.handle(Button::A), set(&first, Some("1")), "a switch flips");
        assert_eq!(v.handle(Button::Left), set(&first, Some("0")));
        assert_eq!(v.handle(Button::X), set(&first, None));
    }

    #[test]
    fn yes_no_rows_are_switches_and_the_others_open_a_list() {
        let mut v = view(Some("1"));
        assert_eq!(v.rows[0].switch(), Some(Some(true)));
        v.cursor = 1;
        assert_eq!(v.rows[1].switch(), None);
        assert_eq!(v.handle(Button::A), Outcome::Nothing);
        assert_eq!(v.picker, Some(0), "the list opens on Default");
        assert_eq!(v.handle(Button::Down), Outcome::Nothing);
        assert_eq!(v.handle(Button::A), set("shaderset", Some("none")));
        assert_eq!(v.picker, None);
        v.handle(Button::A);
        assert_eq!(v.handle(Button::B), Outcome::Nothing, "B only closes the list");
        assert_eq!(v.picker, None);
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
        assert_eq!(v.pointer(0), Outcome::Nothing);
        assert!(matches!(v.pointer(0), Outcome::Set { .. }), "a switch flips on the second click");
    }

    #[test]
    fn the_emulator_row_comes_first() {
        let choices = vec![Choice { name: "libretro/snes9x".into(), value: "libretro/snes9x".into() }];
        let mut v = view(None).with_emulator(choices, None);
        assert_eq!(v.rows[0].feature.key, EMULATOR_KEY);
        assert_eq!(v.rows[0].shown(), "Default");
        assert_eq!(v.handle(Button::Right), Outcome::Set { scope: Scope::System("snes".into()), key: EMULATOR_KEY.into(), value: Some("libretro/snes9x".into()) });
    }

    fn feature(key: &str, submenu: Option<&str>) -> Feature {
        Feature {
            key: key.into(),
            name: key.to_uppercase(),
            description: String::new(),
            choices: vec![Choice { name: "On".into(), value: "1".into() }, Choice { name: "Off".into(), value: "0".into() }],
            preset: None,
            group: "GENERAL".into(),
            submenu: submenu.map(str::to_string),
            order: None,
        }
    }

    #[test]
    fn a_feature_offered_twice_shows_once_and_submenus_group_their_rows() {
        let list = vec![feature("a", None), feature("power", None), feature("b", Some("AI")), feature("power", None), feature("c", Some("AI"))];
        let mut v = FeaturesView::new("ALL", Scope::Global, list, &Locations::default(), |_| None);
        let top: Vec<_> = v.visible_rows().iter().map(|i| v.rows[*i].feature.name.clone()).collect();
        assert_eq!(top, ["A", "POWER", "AI"], "one POWER, and the AI features behind a submenu row");
        v.cursor = v.visible_rows()[2];
        assert_eq!(v.handle(Button::A), Outcome::Nothing);
        let inside: Vec<_> = v.visible_rows().iter().map(|i| v.rows[*i].feature.name.clone()).collect();
        assert_eq!(inside, ["B", "C"]);
        assert_eq!(v.handle(Button::B), Outcome::Nothing, "B leaves the submenu");
        assert_eq!(v.sub, None);
        assert_eq!(v.cursor, 2, "back on the submenu row");
        assert_eq!(v.handle(Button::B), Outcome::Close);
    }

    #[test]
    fn a_date_row_opens_the_calendar_and_saves_what_is_picked() {
        let mut v = FeaturesView::new("G", Scope::Global, vec![feature("released", None)], &Locations::default(), |_| Some("2001-02-03".into()));
        v.rows[0].date = true;
        v.rows[0].choices.clear();
        assert_eq!(v.handle(Button::A), Outcome::Nothing);
        assert!(v.calendar.is_some());
        v.handle(Button::Right);
        v.handle(Button::Down);
        assert_eq!(v.handle(Button::Start), Outcome::Set { scope: Scope::Global, key: "released".into(), value: Some("2001-02-11".into()) });
        assert!(v.calendar.is_none());
        v.handle(Button::A);
        assert_eq!(v.handle(Button::X), Outcome::Set { scope: Scope::Global, key: "released".into(), value: None });
        v.handle(Button::A);
        assert_eq!(v.handle(Button::B), Outcome::Nothing, "B only closes the calendar");
        assert!(v.calendar.is_none());
    }
}
