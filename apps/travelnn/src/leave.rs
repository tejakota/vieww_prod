//! The leave almanac: which days are free, which cost a leave, and where a
//! leave or two turns a weekend into a week (the bridge finder).
//!
//! This is the planner's starting point. Other trip apps ask "where and
//! when?"; this one starts from the days a person actually has.

use std::collections::{BTreeMap, BTreeSet};

use crate::cal::Day;

/// Which weekdays are off without spending anything.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Weekend {
    /// Saturday and Sunday.
    SatSun,
    /// Sunday, and the second and fourth Saturday (banks, many offices).
    AltSat,
    /// Sunday only.
    Sun,
}

impl Weekend {
    pub const ALL: [Self; 3] = [Self::SatSun, Self::AltSat, Self::Sun];

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::SatSun => "Sat + Sun",
            Self::AltSat => "Sun + 2nd/4th Sat",
            Self::Sun => "Sun only",
        }
    }

    #[must_use]
    pub fn is_off(self, day: Day) -> bool {
        match (self, day.weekday()) {
            (_, 6) | (Self::SatSun, 5) => true,
            (Self::AltSat, 5) => matches!((day.civil().2 - 1) / 7, 1 | 3),
            _ => false,
        }
    }
}

/// What a day is, to somebody planning around it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DayKind {
    Work,
    Weekend,
    Holiday,
    /// A leave the person has marked.
    Leave,
}

impl DayKind {
    #[must_use]
    pub const fn is_off(self) -> bool {
        !matches!(self, Self::Work)
    }
}

/// One person's year: their holidays, their weekend, and the leaves they
/// have and have marked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Almanac {
    pub name: String,
    pub weekend: Weekend,
    pub holidays: BTreeMap<Day, String>,
    /// Leave days marked on the calendar.
    pub leaves: BTreeSet<Day>,
    /// Leaves granted for the year.
    pub allowance: u32,
}

/// The central government's gazetted holidays for 2027 (DoPT circular).
/// The four that follow the moon can move a day; the list is editable.
pub const INDIA_2027: [(u8, u8, &str); 17] = [
    (1, 26, "Republic Day"),
    (3, 10, "Eid-ul-Fitr"),
    (3, 23, "Holi"),
    (3, 26, "Good Friday"),
    (4, 15, "Ram Navami"),
    (4, 19, "Mahavir Jayanti"),
    (5, 17, "Eid-ul-Zuha"),
    (5, 20, "Buddha Purnima"),
    (6, 16, "Muharram"),
    (8, 15, "Independence Day"),
    (8, 25, "Janmashtami"),
    (10, 2, "Gandhi Jayanti"),
    (10, 9, "Dussehra"),
    (10, 29, "Diwali"),
    (11, 14, "Guru Nanak Jayanti"),
    (12, 25, "Christmas"),
    // Eid-e-Milad shares 15 August with Independence Day in the circular.
    (8, 15, "Independence Day"),
];

impl Almanac {
    #[must_use]
    pub fn new(name: &str, allowance: u32) -> Self {
        Self {
            name: name.to_owned(),
            weekend: Weekend::SatSun,
            holidays: BTreeMap::new(),
            leaves: BTreeSet::new(),
            allowance,
        }
    }

    /// A year with India's 2027 gazetted holidays in it.
    #[must_use]
    pub fn india_2027(name: &str, allowance: u32) -> Self {
        let mut almanac = Self::new(name, allowance);
        for (month, day, what) in INDIA_2027 {
            if let Some(day) = Day::ymd(2027, month, day) {
                almanac.holidays.insert(day, what.to_owned());
            }
        }
        almanac
    }

    #[must_use]
    pub fn kind(&self, day: Day) -> DayKind {
        if self.holidays.contains_key(&day) {
            DayKind::Holiday
        } else if self.weekend.is_off(day) {
            DayKind::Weekend
        } else if self.leaves.contains(&day) {
            DayKind::Leave
        } else {
            DayKind::Work
        }
    }

    #[must_use]
    pub fn is_off(&self, day: Day) -> bool {
        self.kind(day).is_off()
    }

    /// Leaves marked in `year` that actually cost one (not on a day that is
    /// off anyway).
    #[must_use]
    pub fn used(&self, year: i32) -> u32 {
        let spent = self
            .leaves
            .iter()
            .filter(|d| d.year() == year && !self.holidays.contains_key(d) && !self.weekend.is_off(**d))
            .count();
        u32::try_from(spent).unwrap_or(u32::MAX)
    }

    #[must_use]
    pub fn left(&self, year: i32) -> u32 {
        self.allowance.saturating_sub(self.used(year))
    }

    /// Mark or unmark a leave. Days already off are left alone; a leave that
    /// is not there to spend is refused. `true` if the calendar changed.
    pub fn toggle_leave(&mut self, day: Day) -> bool {
        if self.leaves.remove(&day) {
            return true;
        }
        if self.is_off(day) || self.left(day.year()) == 0 {
            return false;
        }
        self.leaves.insert(day)
    }

    /// Mark every working day of a window as leave, as far as the allowance
    /// goes. The number marked.
    pub fn book(&mut self, window: &Window) -> u32 {
        let mut marked = 0;
        for day in &window.spend {
            if !self.is_off(*day) && self.left(day.year()) > 0 && self.leaves.insert(*day) {
                marked += 1;
            }
        }
        marked
    }

    /// Read a holiday list: one holiday a line, the date and the name in
    /// either order, separated by commas, tabs or just spaces; or a calendar
    /// (`.ics`) file. Lines that are not a holiday are skipped. The number
    /// added.
    pub fn import(&mut self, text: &str, year: i32) -> usize {
        let before = self.holidays.len();
        if text.contains("BEGIN:VEVENT") {
            let (mut day, mut name) = (None, None);
            for line in text.lines() {
                let line = line.trim();
                if line.starts_with("DTSTART") {
                    day = line.rsplit(':').next().and_then(|v| Day::parse(v.get(..8).unwrap_or(v), year));
                } else if let Some(summary) = line.strip_prefix("SUMMARY") {
                    name = summary.split_once(':').map(|(_, s)| s.trim().to_owned());
                } else if line.starts_with("END:VEVENT") {
                    if let (Some(day), Some(name)) = (day.take(), name.take()) {
                        self.holidays.insert(day, name);
                    }
                }
            }
            return self.holidays.len() - before;
        }
        for line in text.lines() {
            if let Some((day, name)) = holiday_line(line, year) {
                self.holidays.insert(day, name);
            }
        }
        self.holidays.len() - before
    }

    /// The year's free days as 366 bits and nothing else: what a friend's
    /// phone needs to find a common window, without saying why a day is free.
    #[must_use]
    pub fn free_bits(&self, year: i32) -> Vec<bool> {
        year_days(year).map(|day| self.is_off(day)).collect()
    }
}

/// Every day of `year`.
pub fn year_days(year: i32) -> impl Iterator<Item = Day> {
    let first = Day::ymd(year, 1, 1).map_or(0, |d| d.0);
    let next = Day::ymd(year + 1, 1, 1).map_or(first + 365, |d| d.0);
    (first..next).map(Day)
}

/// A date and a name out of one line of a list.
fn holiday_line(line: &str, year: i32) -> Option<(Day, String)> {
    let line = line.trim().trim_matches('|').trim();
    if line.is_empty() {
        return None;
    }
    let fields: Vec<&str> = line.split([',', '\t', ';', '|']).map(str::trim).filter(|f| !f.is_empty()).collect();
    // A field that is a date, and the longest other field with letters in it.
    if fields.len() > 1 {
        let at = fields.iter().position(|f| Day::parse(f, year).is_some())?;
        let day = Day::parse(fields[at], year)?;
        let name = fields
            .iter()
            .enumerate()
            .filter(|(i, f)| *i != at && f.chars().any(char::is_alphabetic) && !is_weekday(f))
            .max_by_key(|(_, f)| f.len())
            .map(|(_, f)| (*f).to_owned())?;
        return Some((day, name));
    }
    date_in(line, year).filter(|(_, name)| !name.is_empty())
}

/// The date somewhere in a line, and the rest of the line without it:
/// "26 Jan 2027 Republic Day" or "Republic Day - 26 Jan". The date is the run
/// of words around the digits.
pub(crate) fn date_in(line: &str, year: i32) -> Option<(Day, String)> {
    let words: Vec<&str> = line.split_whitespace().collect();
    for start in 0..words.len() {
        for end in (start + 1..=words.len().min(start + 4)).rev() {
            let piece = words[start..end].join(" ");
            let dateish = |w: &&str| {
                let bare = w.trim_matches(|c: char| !c.is_alphanumeric());
                bare.chars().any(|c| c.is_ascii_digit())
                    || crate::cal::month_named(bare).is_some()
                    || is_weekday(bare)
            };
            if !piece.chars().any(|c| c.is_ascii_digit()) || !words[start..end].iter().all(dateish) {
                continue;
            }
            if let Some(day) = Day::parse(&piece, year) {
                let name: Vec<&str> = words[..start].iter().chain(&words[end..]).copied().filter(|w| w.chars().any(char::is_alphabetic) || matches!(*w, "/" | "&")).collect();
                let name = without_weekdays(&name).trim_matches(|c: char| !c.is_alphanumeric() && c != ')').to_owned();
                return Some((day, name));
            }
        }
    }
    None
}

/// The words without a weekday that only says when the date is; Good Friday
/// and Easter Monday keep theirs.
pub(crate) fn without_weekdays(words: &[&str]) -> String {
    let named = |before: Option<&&str>| before.is_some_and(|w| ["good", "easter", "holy", "palm", "maundy", "whit"].contains(&w.to_ascii_lowercase().as_str()));
    let kept: Vec<&str> = words.iter().enumerate().filter(|(i, w)| !(w.len() > 2 && is_weekday(w)) || named(i.checked_sub(1).and_then(|i| words.get(i)))).map(|(_, w)| *w).collect();
    kept.join(" ")
}

pub(crate) fn is_weekday(word: &str) -> bool {
    let word = word.trim_matches(|c: char| !c.is_alphabetic()).to_ascii_lowercase();
    ["monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday"]
        .iter()
        .any(|d| word.len() >= 3 && d.starts_with(&word))
}

/// Somebody a window has to suit: the person, or a friend whose free days
/// arrived as a code.
pub trait Person {
    fn is_off(&self, day: Day) -> bool;
    /// Leaves they can still spend in `year`.
    fn left(&self, year: i32) -> u32;
    /// The holidays between two days, where they are known.
    fn holidays_between(&self, _start: Day, _end: Day) -> Vec<(Day, String)> {
        Vec::new()
    }
}

impl Person for Almanac {
    fn is_off(&self, day: Day) -> bool {
        Almanac::is_off(self, day)
    }
    fn left(&self, year: i32) -> u32 {
        Almanac::left(self, year)
    }
    fn holidays_between(&self, start: Day, end: Day) -> Vec<(Day, String)> {
        self.holidays.range(start..=end).map(|(day, name)| (*day, name.clone())).collect()
    }
}

/// A friend, as much as their code says: which days of one year they are
/// free, and how many leaves they could still take. Not why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Friend {
    pub name: String,
    pub year: i32,
    pub free: Vec<bool>,
    pub left: u32,
}

impl Friend {
    /// What `almanac` would send.
    #[must_use]
    pub fn of(almanac: &Almanac, year: i32) -> Self {
        Self { name: almanac.name.clone(), year, free: almanac.free_bits(year), left: almanac.left(year) }
    }
}

impl Person for Friend {
    fn is_off(&self, day: Day) -> bool {
        if day.year() != self.year {
            // Outside the year they shared, only a weekend is a safe guess.
            return Weekend::SatSun.is_off(day);
        }
        let first = Day::ymd(self.year, 1, 1).map_or(0, |d| d.0);
        usize::try_from(day.0 - first).ok().and_then(|i| self.free.get(i).copied()).unwrap_or(false)
    }
    fn left(&self, _year: i32) -> u32 {
        self.left
    }
}

/// A run of days off, and what it costs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Window {
    pub start: Day,
    pub end: Day,
    /// The working days inside it: the leaves to take. For a group, anybody's.
    pub spend: Vec<Day>,
    /// The most leaves any one person spends.
    pub cost: u32,
    /// The holidays it leans on, and when each is.
    pub holidays: Vec<(Day, String)>,
}

impl Window {
    #[must_use]
    #[allow(clippy::cast_sign_loss)]
    pub fn days(&self) -> u32 {
        (self.end.0 - self.start.0 + 1) as u32
    }

    /// What the window is worth: its days, less a day and a half for every
    /// leave it costs. A leave that buys fewer than two days is a poor one.
    #[must_use]
    #[allow(clippy::cast_precision_loss)]
    pub fn gain(&self) -> f32 {
        self.days() as f32 - 1.5 * self.cost as f32
    }

    #[must_use]
    pub fn label(&self) -> String {
        format!("{} → {}", self.start.short(), self.end.short())
    }

    #[must_use]
    pub fn overlaps(&self, other: &Self) -> bool {
        self.start <= other.end && other.start <= self.end
    }
}

/// The bridge finder, for one person or a group.
///
/// Every stretch between `from` and `to` that starts and ends on days that
/// are free anyway, in which nobody spends more than `budget` leaves (and
/// nobody more than they have left), at least `min_days` long, and that
/// cannot be made longer for free. Best first ([`Window::gain`]), then
/// cheapest, then soonest; windows that overlap a better one are dropped, so
/// the list is a set of choices rather than variations.
#[must_use]
pub fn windows(people: &[&dyn Person], from: Day, to: Day, budget: u32, min_days: u32) -> Vec<Window> {
    if people.is_empty() || to < from {
        return Vec::new();
    }
    let all_off = |day: Day| people.iter().all(|p| p.is_off(day));
    let mut found: Vec<Window> = Vec::new();
    let mut start = from;
    while start <= to {
        // A window starts on a day that is free anyway (leave only bridges),
        // and one that could start a day earlier for free is not maximal.
        if !all_off(start) || (start > from && all_off(start.plus(-1))) {
            start = start.plus(1);
            continue;
        }
        for allowed in 0..=budget {
            let mut spent = vec![0u32; people.len()];
            // The days somebody takes leave, and who.
            let mut log: Vec<(Day, Vec<usize>)> = Vec::new();
            let mut end = start;
            let mut day = start;
            while day <= to {
                let working: Vec<usize> =
                    (0..people.len()).filter(|i| !people[*i].is_off(day)).collect();
                if !working.is_empty() {
                    let fits = working
                        .iter()
                        .all(|i| spent[*i] < allowed && spent[*i] < people[*i].left(day.year()));
                    if !fits {
                        break;
                    }
                    for i in &working {
                        spent[*i] += 1;
                    }
                    log.push((day, working));
                }
                end = day;
                day = day.plus(1);
            }
            // A leave on the last day buys only that day: give it back, so
            // the window ends on a day that is free anyway.
            while log.last().is_some_and(|(day, _)| *day == end) {
                if let Some((_, who)) = log.pop() {
                    for i in who {
                        spent[i] -= 1;
                    }
                }
                end = end.plus(-1);
            }
            let cost = spent.iter().copied().max().unwrap_or(0);
            // Each budget is tried exactly: a smaller cost was found already.
            if cost != allowed {
                continue;
            }
            let window = Window {
                start,
                end,
                holidays: holidays_in(people, start, end),
                spend: log.into_iter().map(|(day, _)| day).collect(),
                cost,
            };
            if window.days() >= min_days && !found.iter().any(|w| w.start == window.start && w.end == window.end) {
                found.push(window);
            }
        }
        start = start.plus(1);
    }
    found.sort_by(|a, b| {
        b.gain()
            .total_cmp(&a.gain())
            .then(a.cost.cmp(&b.cost))
            .then(a.start.cmp(&b.start))
    });
    let mut picked: Vec<Window> = Vec::new();
    for window in found {
        if !picked.iter().any(|p| p.overlaps(&window)) {
            picked.push(window);
        }
    }
    picked
}

fn holidays_in(people: &[&dyn Person], start: Day, end: Day) -> Vec<(Day, String)> {
    let mut all: Vec<(Day, String)> = people.iter().flat_map(|p| p.holidays_between(start, end)).collect();
    all.sort();
    all.dedup();
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(m: u8, day: u8) -> Day {
        Day::ymd(2027, m, day).unwrap()
    }

    fn year() -> (Day, Day) {
        (d(1, 1), d(12, 31))
    }

    #[test]
    fn the_2027_list_has_sixteen_days_and_the_right_weekdays() {
        let a = Almanac::india_2027("me", 18);
        assert_eq!(a.holidays.len(), 16, "two share 15 August");
        assert_eq!(a.kind(d(1, 26)), DayKind::Holiday);
        assert_eq!(d(1, 26).weekday(), 1);
        assert_eq!(d(10, 29).weekday(), 4, "Diwali on a Friday: a free long weekend");
        assert_eq!(a.kind(d(1, 2)), DayKind::Weekend);
        assert_eq!(a.kind(d(1, 4)), DayKind::Work);
    }

    #[test]
    fn one_leave_on_the_monday_before_republic_day_makes_four_days() {
        let a = Almanac::india_2027("me", 18);
        let found = windows(&[&a], d(1, 1), d(2, 28), 1, 3);
        let best = &found[0];
        assert_eq!((best.start, best.end), (d(1, 23), d(1, 26)), "{best:?}");
        assert_eq!(best.spend, vec![d(1, 25)]);
        assert_eq!(best.cost, 1);
        assert_eq!(best.holidays, vec![(d(1, 26), "Republic Day".to_owned())]);
    }

    #[test]
    fn free_long_weekends_cost_nothing() {
        let a = Almanac::india_2027("me", 18);
        let free = windows(&[&a], year().0, year().1, 0, 3);
        let starts: Vec<Day> = free.iter().map(|w| w.start).collect();
        // Good Friday, Mahavir Jayanti (Mon), Eid-ul-Zuha (Mon), Diwali (Fri).
        for want in [d(3, 26), d(4, 17), d(5, 15), d(10, 29)] {
            assert!(starts.contains(&want), "no free window from {want:?}: {starts:?}");
        }
        assert!(free.iter().all(|w| w.cost == 0 && w.spend.is_empty() && w.days() >= 3));
    }

    #[test]
    fn windows_never_overlap_and_come_best_first() {
        let a = Almanac::india_2027("me", 18);
        let found = windows(&[&a], year().0, year().1, 3, 4);
        assert!(found.len() >= 6, "a year has more than {} bridges", found.len());
        for (i, w) in found.iter().enumerate() {
            assert!(w.cost <= 3);
            assert_eq!(w.spend.len() as u32, w.cost, "one person: every spent day is theirs");
            assert!(w.spend.iter().all(|day| !a.is_off(*day)));
            for other in &found[i + 1..] {
                assert!(!w.overlaps(other), "{w:?} overlaps {other:?}");
                assert!(w.gain() >= other.gain());
            }
        }
        // March 2027: Holi (Tue 23) and Good Friday (26) — three leaves, nine days.
        let march = found.iter().find(|w| w.start == d(3, 20)).expect("the Holi week");
        assert_eq!((march.end, march.cost, march.days()), (d(3, 28), 3, 9));
    }

    #[test]
    fn it_never_spends_leave_that_is_not_there() {
        let mut a = Almanac::india_2027("me", 1);
        let found = windows(&[&a], year().0, year().1, 3, 3);
        assert!(found.iter().all(|w| w.cost <= 1));
        assert!(a.toggle_leave(d(1, 25)));
        assert_eq!(a.left(2027), 0);
        assert!(!a.toggle_leave(d(1, 27)), "nothing left to spend");
        assert!(!a.toggle_leave(d(1, 26)), "a holiday costs nothing and takes nothing");
        assert!(windows(&[&a], year().0, year().1, 3, 3).iter().all(|w| w.cost == 0));
        assert!(a.toggle_leave(d(1, 25)), "and it can be given back");
        assert_eq!(a.left(2027), 1);
    }

    #[test]
    fn booking_a_window_marks_its_leaves() {
        let mut a = Almanac::india_2027("me", 18);
        let found = windows(&[&a], d(3, 1), d(3, 31), 3, 5);
        assert_eq!(a.book(&found[0]), 3);
        assert_eq!(a.used(2027), 3);
        assert_eq!(a.kind(d(3, 22)), DayKind::Leave);
        // Booked days are off now, so the same stretch is free.
        let again = windows(&[&a], d(3, 1), d(3, 31), 0, 5);
        assert_eq!((again[0].start, again[0].end), (d(3, 20), d(3, 28)));
    }

    #[test]
    fn a_group_window_is_one_everybody_can_take() {
        let me = Almanac::india_2027("me", 18);
        let mut asha = Almanac::india_2027("asha", 2);
        asha.weekend = Weekend::Sun;
        let found = windows(&[&me, &asha], year().0, year().1, 2, 3);
        assert!(!found.is_empty());
        for w in &found {
            // Asha works Saturdays: every Saturday inside is a leave of hers.
            let hers = (w.start.0..=w.end.0).map(Day).filter(|day| !asha.is_off(*day)).count();
            assert!(hers <= 2, "{w:?} costs asha {hers}");
            assert!(w.cost <= 2);
        }
        // Alone, three leaves buy the Holi week; with Asha's two it is out of reach.
        assert!(!found.iter().any(|w| w.days() >= 9));
    }

    #[test]
    fn a_friend_is_their_free_days_and_plans_the_same() {
        let mut asha = Almanac::india_2027("asha", 6);
        asha.toggle_leave(d(1, 25));
        let friend = Friend::of(&asha, 2027);
        assert_eq!(friend.left, 5);
        for day in year_days(2027) {
            assert_eq!(Person::is_off(&friend, day), asha.is_off(day));
        }
        let me = Almanac::india_2027("me", 18);
        let together = windows(&[&me, &friend], d(1, 1), d(2, 28), 1, 3);
        // Asha already took the Monday; it costs me one and her nothing.
        assert_eq!((together[0].start, together[0].end, together[0].cost), (d(1, 23), d(1, 26), 1));
    }

    #[test]
    fn alternate_saturdays() {
        let w = Weekend::AltSat;
        assert!(!w.is_off(d(1, 2)), "first Saturday");
        assert!(w.is_off(d(1, 9)), "second");
        assert!(!w.is_off(d(1, 16)));
        assert!(w.is_off(d(1, 23)), "fourth");
        assert!(!w.is_off(d(1, 30)), "fifth");
        assert!(w.is_off(d(1, 3)), "Sunday");
    }

    #[test]
    fn it_imports_lists_in_the_shapes_companies_send_them() {
        let mut a = Almanac::new("me", 12);
        let added = a.import(
            "Date,Day,Holiday\n\
             14/01/2027,Thursday,Makar Sankranti\n\
             2027-05-01\tMay Day\n\
             Ugadi - 7 April 2027\n\
             | 15 Aug 2027 | Sunday | Independence Day |\n\
             1 Nov Kannada Rajyotsava\n\
             just a note with no date\n",
            2027,
        );
        assert_eq!(added, 5, "{:?}", a.holidays);
        assert_eq!(a.holidays[&d(1, 14)], "Makar Sankranti");
        assert_eq!(a.holidays[&d(5, 1)], "May Day");
        assert_eq!(a.holidays[&d(4, 7)], "Ugadi");
        assert_eq!(a.holidays[&d(8, 15)], "Independence Day");
        assert_eq!(a.holidays[&d(11, 1)], "Kannada Rajyotsava");
    }

    #[test]
    fn it_imports_a_calendar_file() {
        let mut a = Almanac::new("me", 12);
        let ics = "BEGIN:VCALENDAR\nBEGIN:VEVENT\nDTSTART;VALUE=DATE:20270126\nSUMMARY:Republic Day\nEND:VEVENT\n\
                   BEGIN:VEVENT\nSUMMARY:Diwali\nDTSTART:20271029T000000Z\nEND:VEVENT\nEND:VCALENDAR";
        assert_eq!(a.import(ics, 2027), 2);
        assert_eq!(a.holidays[&d(10, 29)], "Diwali");
    }

    #[test]
    fn free_bits_say_when_and_not_why() {
        let a = Almanac::india_2027("me", 18);
        let bits = a.free_bits(2027);
        assert_eq!(bits.len(), 365);
        assert!(bits[25], "26 January");
        assert!(!bits[3], "Monday 4 January");
    }
}
