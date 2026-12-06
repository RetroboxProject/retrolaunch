//! A date picker you can drive with a gamepad. It has four zoom levels so a date
//! far from today is quick to reach: decade → year → month → day. `A` zooms in
//! (and, on a day, picks it), `Y` zooms out, the shoulders jump a month, a year,
//! ten years or a century depending on the level. Pure state, drawn by the UI.

use crate::input::Button;

pub const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
pub const MONTHS_SHORT: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
/// Weekday headings, Monday first.
pub const WEEKDAYS: [&str; 7] = ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Day,
    Month,
    Year,
    Decade,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Date {
    pub year: i32,
    pub month: u32,
    pub day: u32,
}

/// What a button did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Editing,
    /// A date was chosen.
    Picked(Date),
    /// The date was cleared.
    Cleared,
    Cancelled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Calendar {
    pub date: Date,
    pub mode: Mode,
    today: Date,
}

pub fn is_leap(y: i32) -> bool {
    (y % 4 == 0 && y % 100 != 0) || y % 400 == 0
}

pub fn days_in_month(y: i32, m: u32) -> u32 {
    match m {
        2 if is_leap(y) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// Days since 1970-01-01 (proleptic Gregorian).
pub fn to_days(d: Date) -> i64 {
    let y = i64::from(d.year) - i64::from(d.month <= 2);
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (i64::from(d.month) + 9) % 12;
    let doy = (153 * mp + 2) / 5 + i64::from(d.day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn from_days(z: i64) -> Date {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let year = (yoe + era * 400 + i64::from(month <= 2)) as i32;
    Date { year, month, day }
}

/// Day of the week, 0 = Monday.
pub fn weekday(d: Date) -> usize {
    (to_days(d) + 3).rem_euclid(7) as usize
}

/// Today's date (UTC).
pub fn today() -> Date {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    from_days((secs / 86_400) as i64)
}

impl Date {
    fn with_month(self, months: i32) -> Date {
        let total = self.year * 12 + self.month as i32 - 1 + months;
        let (year, month) = (total.div_euclid(12), total.rem_euclid(12) as u32 + 1);
        Date { year, month, day: self.day.min(days_in_month(year, month)) }
    }

    fn with_year(self, years: i32) -> Date {
        let year = (self.year + years).clamp(1, 9999);
        Date { year, month: self.month, day: self.day.min(days_in_month(year, self.month)) }
    }

    fn plus_days(self, n: i64) -> Date {
        from_days(to_days(self) + n)
    }

    /// `YYYY-MM-DD`
    pub fn text(self) -> String {
        format!("{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }
}

impl Calendar {
    /// Starts on `current` (`YYYY-MM-DD`) or, when it is not a date, on today, zoomed to the day.
    pub fn new(current: Option<&str>) -> Self {
        let today = today();
        let parsed = current.and_then(|t| {
            let mut p = t.trim().split('-').map(|n| n.parse::<u32>().ok());
            let (y, m, d) = (p.next()??, p.next()??, p.next()??);
            ((1..=12).contains(&m) && d >= 1 && d <= days_in_month(y as i32, m)).then_some(Date { year: y as i32, month: m, day: d })
        });
        Self { date: parsed.unwrap_or(today), mode: Mode::Day, today }
    }

    pub fn today(&self) -> Date {
        self.today
    }

    /// Heading of the level on screen.
    pub fn title(&self) -> String {
        match self.mode {
            Mode::Day => format!("{} {}", MONTHS[self.date.month as usize - 1], self.date.year),
            Mode::Month => self.date.year.to_string(),
            Mode::Year => {
                let d = self.date.year.div_euclid(10) * 10;
                format!("{d} – {}", d + 9)
            }
            Mode::Decade => {
                let c = self.date.year.div_euclid(100) * 100;
                format!("{c} – {}", c + 99)
            }
        }
    }

    /// Cells of the grid in reading order, with their label and the date they stand for.
    /// Day cells include the days of the neighbouring months that fill the weeks.
    pub fn cells(&self) -> Vec<(String, Date)> {
        let d = self.date;
        match self.mode {
            Mode::Day => {
                let first = Date { day: 1, ..d };
                let start = to_days(first) - weekday(first) as i64;
                (0..42).map(|i| from_days(start + i)).map(|c| (c.day.to_string(), c)).collect()
            }
            Mode::Month => (1..=12).map(|m| (MONTHS_SHORT[m as usize - 1].to_string(), Date { month: m, day: d.day.min(days_in_month(d.year, m)), ..d })).collect(),
            Mode::Year => {
                let base = d.year.div_euclid(10) * 10 - 1;
                (0..12).map(|i| (base + i, d.with_year(base + i - d.year))).map(|(y, c)| (y.to_string(), c)).collect()
            }
            Mode::Decade => {
                let base = d.year.div_euclid(100) * 100 - 10;
                (0..12).map(|i| (base + i * 10, d.with_year(base + i * 10 - d.year))).map(|(y, c)| (format!("{y}s"), c)).collect()
            }
        }
    }

    /// Position of the cursor in [`Calendar::cells`].
    pub fn cursor(&self) -> usize {
        let d = self.date;
        match self.mode {
            Mode::Day => (weekday(Date { day: 1, ..d }) + d.day as usize - 1).min(41),
            Mode::Month => d.month as usize - 1,
            Mode::Year => (d.year - (d.year.div_euclid(10) * 10 - 1)) as usize,
            Mode::Decade => ((d.year - (d.year.div_euclid(100) * 100 - 10)) / 10) as usize,
        }
    }

    /// Mouse/touch on cell `i`: move there, and zoom in or pick if it was already the cursor.
    pub fn click(&mut self, i: usize) -> Outcome {
        let Some((_, date)) = self.cells().get(i).cloned() else { return Outcome::Editing };
        if i == self.cursor() {
            return self.zoom_in();
        }
        self.date = date;
        Outcome::Editing
    }

    fn zoom_in(&mut self) -> Outcome {
        self.mode = match self.mode {
            Mode::Day => return Outcome::Picked(self.date),
            Mode::Month => Mode::Day,
            Mode::Year => Mode::Month,
            Mode::Decade => Mode::Year,
        };
        Outcome::Editing
    }

    pub fn zoom_out(&mut self) {
        self.mode = match self.mode {
            Mode::Day => Mode::Month,
            Mode::Month => Mode::Year,
            Mode::Year | Mode::Decade => Mode::Decade,
        };
    }

    /// Jumps by a page: a month, a year, ten years or a century.
    pub fn page(&mut self, forward: bool) {
        let s = if forward { 1 } else { -1 };
        self.date = match self.mode {
            Mode::Day => self.date.with_month(s),
            Mode::Month => self.date.with_year(s),
            Mode::Year => self.date.with_year(10 * s),
            Mode::Decade => self.date.with_year(100 * s),
        };
    }

    fn step(&mut self, dx: i32, dy: i32) {
        let n = dx + dy * if self.mode == Mode::Day { 7 } else { 4 };
        self.date = match self.mode {
            Mode::Day => self.date.plus_days(i64::from(n)),
            Mode::Month => self.date.with_month(n),
            Mode::Year => self.date.with_year(n),
            Mode::Decade => self.date.with_year(10 * n),
        };
    }

    pub fn press(&mut self, b: Button) -> Outcome {
        match b {
            Button::Left => self.step(-1, 0),
            Button::Right => self.step(1, 0),
            Button::Up => self.step(0, -1),
            Button::Down => self.step(0, 1),
            Button::PageUp | Button::L2 => self.page(false),
            Button::PageDown | Button::R2 => self.page(true),
            Button::A => return self.zoom_in(),
            Button::Y => self.zoom_out(),
            // Back to today.
            Button::Select => {
                self.date = self.today;
                self.mode = Mode::Day;
            }
            Button::X => return Outcome::Cleared,
            Button::Start => return Outcome::Picked(self.date),
            Button::B => return Outcome::Cancelled,
        }
        Outcome::Editing
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(text: &str) -> Calendar {
        Calendar::new(Some(text))
    }

    #[test]
    fn day_arithmetic_crosses_months_and_leap_days() {
        assert_eq!(weekday(Date { year: 1970, month: 1, day: 1 }), 3, "a Thursday");
        assert_eq!(weekday(Date { year: 2000, month: 2, day: 29 }), 1);
        let mut c = at("1999-12-31");
        c.press(Button::Right);
        assert_eq!(c.date.text(), "2000-01-01");
        let mut c = at("2024-03-01");
        c.press(Button::Left);
        assert_eq!(c.date.text(), "2024-02-29");
        c.press(Button::Down);
        assert_eq!(c.date.text(), "2024-03-07");
    }

    #[test]
    fn pages_keep_the_day_inside_the_month() {
        let mut c = at("2024-01-31");
        c.page(true);
        assert_eq!(c.date.text(), "2024-02-29");
        let mut c = at("2024-02-29");
        c.mode = Mode::Month;
        c.page(true);
        assert_eq!(c.date.text(), "2025-02-28");
    }

    #[test]
    fn zooming_out_to_a_decade_and_back_picks_a_far_date() {
        let mut c = at("2024-06-15");
        c.press(Button::Y);
        c.press(Button::Y);
        c.press(Button::Y);
        assert_eq!(c.mode, Mode::Decade);
        c.press(Button::Left);
        c.press(Button::Left);
        assert_eq!(c.date.year, 2004);
        assert_eq!(c.press(Button::A), Outcome::Editing);
        assert_eq!(c.mode, Mode::Year);
        c.press(Button::Right);
        c.press(Button::A);
        assert_eq!((c.mode, c.date.year), (Mode::Month, 2005));
        c.press(Button::Down);
        c.press(Button::A);
        assert_eq!(c.mode, Mode::Day);
        assert_eq!(c.press(Button::A), Outcome::Picked(Date { year: 2005, month: 10, day: 15 }));
    }

    #[test]
    fn grids_hold_the_cursor_and_clicks_move_then_zoom() {
        let mut c = at("2024-03-01");
        let cells = c.cells();
        assert_eq!(cells.len(), 42);
        assert_eq!(cells[c.cursor()].1, c.date);
        c.mode = Mode::Year;
        assert_eq!(c.cells()[c.cursor()].0, "2024");
        assert_eq!(c.click(c.cursor() + 1), Outcome::Editing);
        assert_eq!(c.date.year, 2025);
        c.click(c.cursor());
        assert_eq!(c.mode, Mode::Month);
    }

    #[test]
    fn an_unparsable_date_starts_on_today_and_x_clears() {
        let mut c = Calendar::new(Some("garbage"));
        assert_eq!(c.date, c.today());
        assert_eq!(c.press(Button::X), Outcome::Cleared);
        assert_eq!(c.press(Button::B), Outcome::Cancelled);
    }
}
