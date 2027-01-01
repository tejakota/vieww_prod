//! Dates and times, as people say them.
//!
//! "at 5", "tomorrow morning", "in 20 minutes", "every monday", "4 march":
//! read by rule, on the phone, with no model and no network. What was a date
//! is taken out of the sentence, so what is left is the thing to do.

use chrono::{Datelike, NaiveDate, Weekday};
use serde::{Deserialize, Serialize};

/// A moment on the person's own clock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Now {
    /// Days since 1970-01-01, local.
    pub day: i64,
    /// Minutes since local midnight.
    pub minute: i64,
    /// Milliseconds since the epoch: only for saying which edit came last.
    pub ms: u64,
}

impl Now {
    #[must_use]
    pub fn at(year: i32, month: u32, day: u32, hour: i64, minute: i64) -> Self {
        let day = days(NaiveDate::from_ymd_opt(year, month, day).unwrap_or_default());
        #[allow(clippy::cast_sign_loss)]
        Self { day, minute: hour * 60 + minute, ms: ((day * 1440 + hour * 60 + minute) * 60_000) as u64 }
    }

    /// The phone's clock, in the phone's time zone.
    #[must_use]
    pub fn local() -> Self {
        use chrono::Timelike;
        let now = chrono::Local::now();
        Self {
            day: days(now.date_naive()),
            minute: i64::from(now.hour() * 60 + now.minute()),
            ms: u64::try_from(now.timestamp_millis()).unwrap_or(0),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Repeat {
    #[default]
    Never,
    Daily,
    Weekly,
}

#[must_use]
pub fn days(date: NaiveDate) -> i64 {
    i64::from(date.num_days_from_ce()) - 719_163
}

#[must_use]
pub fn date(day: i64) -> NaiveDate {
    i32::try_from(day + 719_163).ok().and_then(NaiveDate::from_num_days_from_ce_opt).unwrap_or_default()
}

/// What a sentence said about time, and the sentence without it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct When {
    pub day: Option<i64>,
    /// Minutes since midnight.
    pub minute: Option<i64>,
    pub repeat: Repeat,
    pub rest: String,
}

impl When {
    #[must_use]
    pub fn said(&self) -> bool {
        self.day.is_some() || self.minute.is_some() || self.repeat != Repeat::Never
    }
}

const MONTHS: [&str; 12] = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];
const LONG: [&str; 12] = [
    "january", "february", "march", "april", "may", "june", "july", "august", "september", "october", "november", "december",
];

fn month(word: &str) -> Option<u32> {
    MONTHS
        .iter()
        .zip(LONG)
        .position(|(short, long)| word == *short || word == long || (word == "sept" && *short == "sep"))
        .and_then(|i| u32::try_from(i + 1).ok())
}

fn weekday(word: &str) -> Option<Weekday> {
    Some(match word {
        "monday" | "mon" => Weekday::Mon,
        "tuesday" | "tue" | "tues" => Weekday::Tue,
        "wednesday" | "wed" => Weekday::Wed,
        "thursday" | "thu" | "thurs" => Weekday::Thu,
        "friday" | "fri" => Weekday::Fri,
        "saturday" => Weekday::Sat,
        "sunday" => Weekday::Sun,
        _ => return None,
    })
}

/// A small number, in figures or as it is said.
fn number(word: &str) -> Option<i64> {
    const SAID: [&str; 13] = ["zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve"];
    SAID.iter()
        .position(|s| *s == word)
        .and_then(|i| i64::try_from(i).ok())
        .or(match word {
            "fifteen" => Some(15),
            "twenty" => Some(20),
            "thirty" => Some(30),
            "forty" => Some(40),
            _ => word.parse().ok(),
        })
}

fn day_of_month(word: &str) -> Option<u32> {
    let digits = ["st", "nd", "rd", "th"].iter().find_map(|s| word.strip_suffix(s)).unwrap_or(word);
    digits.parse().ok().filter(|d| (1..=31).contains(d))
}

/// `5`, `5pm`, `5:30`, `17:30pm`: minutes since midnight, and whether the
/// half of the day was said.
fn clock(word: &str, next: &str, then: &str) -> Option<(i64, bool, usize)> {
    // "six thirty", and "six thirty pm".
    if let (Some(h @ 1..=12), "fifteen" | "thirty" | "forty") = (number(word), next) {
        let more = if next == "forty" { i64::from(then == "five") * 5 } else { 0 };
        let m = number(next)? + more;
        let used = 2 + usize::from(more > 0);
        return Some(match then {
            "pm" | "p.m" => ((h % 12 + 12) * 60 + m, true, 3),
            "am" | "a.m" => (h % 12 * 60 + m, true, 3),
            _ => (h * 60 + m, false, used),
        });
    }
    let (body, half, used) = if let Some(b) = word.strip_suffix("am") {
        (b, Some(false), 1)
    } else if let Some(b) = word.strip_suffix("pm") {
        (b, Some(true), 1)
    } else {
        match next {
            "am" | "a.m" => (word, Some(false), 2),
            "pm" | "p.m" => (word, Some(true), 2),
            _ => (word, None, 1),
        }
    };
    let (h, m) = match body.split_once([':', '.']) {
        Some((h, m)) if m.len() == 2 => (h.parse::<i64>().ok()?, m.parse::<i64>().ok()?),
        Some(_) => return None,
        None => (number(body)?, 0),
    };
    if !(0..60).contains(&m) || !(0..24).contains(&h) {
        return None;
    }
    let hour = match half {
        Some(_) if h == 0 || h > 12 => return None,
        Some(true) => h % 12 + 12,
        Some(false) => h % 12,
        None => h,
    };
    Some((hour * 60 + m, half.is_some() || h > 12 || h == 0, used))
}

/// Day and month, either way round: `4 march`, `march 4th`, `4th of march`,
/// and `4/3`, which in India is the fourth of March.
fn day_and_month(words: &[String]) -> Option<(u32, u32, usize)> {
    let get = |i: usize| words.get(i).map_or("", String::as_str);
    if let (Some(d), Some(m)) = (day_of_month(get(0)), month(get(1))) {
        return Some((d, m, 2));
    }
    if let (Some(d), "of", Some(m)) = (day_of_month(get(0)), get(1), month(get(2))) {
        return Some((d, m, 3));
    }
    if let (Some(m), Some(d)) = (month(get(0)), day_of_month(get(1))) {
        return Some((d, m, 2));
    }
    let (d, m) = get(0).split_once('/')?;
    let (d, m) = (d.parse().ok()?, m.parse().ok()?);
    ((1..=31).contains(&d) && (1..=12).contains(&m)).then_some((d, m, 1))
}

/// A birthday in a sentence: `(day, month)`.
#[must_use]
pub fn birthday(text: &str) -> Option<(u32, u32)> {
    let words = lower(text);
    (0..words.len())
        .find_map(|i| day_and_month(&words[i..]))
        .filter(|(d, m, _)| NaiveDate::from_ymd_opt(2024, *m, *d).is_some())
        .map(|(d, m, _)| (d, m))
}

/// The next time the `d`th of `m` comes round, today included. A 29 February
/// is kept on the 28th in the years without one.
#[must_use]
pub fn next_yearly(d: u32, m: u32, today: i64) -> i64 {
    let year = date(today).year();
    (year..=year + 1)
        .filter_map(|y| NaiveDate::from_ymd_opt(y, m, d).or_else(|| NaiveDate::from_ymd_opt(y, m, d.saturating_sub(1))))
        .map(days)
        .find(|day| *day >= today)
        .unwrap_or(today)
}

fn lower(text: &str) -> Vec<String> {
    text.split_whitespace()
        .map(|w| w.trim_matches(|c: char| ",.!?;\"'()".contains(c)).to_lowercase())
        .collect()
}

/// Read `text` as somebody saying it at `now`.
#[must_use]
#[allow(clippy::too_many_lines)]
pub fn read(text: &str, now: Now) -> When {
    let said: Vec<&str> = text.split_whitespace().collect();
    let words = lower(text);
    let get = |i: usize| words.get(i).map_or("", String::as_str);
    let mut used = vec![false; words.len()];
    let mut out = When::default();
    // The half of the day was said ("5 pm"), or a part of it ("evening").
    let mut sure = false;
    let mut part: Option<i64> = None;
    let mut i = 0;
    while i < words.len() {
        // A preposition belongs to the date after it, and only then goes.
        let lead = usize::from(matches!(get(i), "at" | "on" | "by" | "around" | "next" | "this" | "the"));
        let at = i + lead;
        let word = get(at);
        let mut took = 0;
        if word == "today" {
            out.day = Some(now.day);
            took = 1;
        } else if word == "tonight" {
            out.day = Some(now.day);
            part = Some(20 * 60);
            took = 1;
        } else if matches!(word, "tomorrow" | "tmrw" | "tmr" | "tomo") {
            out.day = Some(now.day + 1);
            took = 1;
        } else if word == "day" && get(at + 1) == "after" && get(at + 2) == "tomorrow" {
            out.day = Some(now.day + 2);
            took = 3;
        } else if word == "daily" || (word == "every" && get(at + 1) == "day") {
            out.repeat = Repeat::Daily;
            took = if word == "daily" { 1 } else { 2 };
        } else if word == "every" && matches!(get(at + 1), "morning" | "evening" | "night" | "afternoon") {
            out.repeat = Repeat::Daily;
            took = 1;
        } else if let Some(day) = (word == "every").then(|| weekday(get(at + 1))).flatten() {
            out.repeat = Repeat::Weekly;
            out.day = Some(next_weekday(day, now.day, true));
            took = 2;
        } else if let Some(day) = weekday(word) {
            out.day = Some(next_weekday(day, now.day, false));
            took = 1;
        } else if word == "in" {
            let n = match get(at + 1) {
                "a" | "an" => Some(1),
                "half" if get(at + 2) == "an" => Some(0),
                n => number(n).filter(|n| (1..=10_000).contains(n)),
            };
            if n == Some(0) && get(at + 3) == "hour" {
                after(&mut out, now, 30);
                sure = true;
                took = 4;
            } else if let Some(n) = n {
                took = 3;
                match get(at + 2) {
                    "minute" | "minutes" | "min" | "mins" => after(&mut out, now, n),
                    "hour" | "hours" | "hr" | "hrs" => after(&mut out, now, n * 60),
                    "day" | "days" => out.day = Some(now.day + n),
                    "week" | "weeks" => out.day = Some(now.day + n * 7),
                    _ => took = 0,
                }
                sure |= took > 0 && out.minute.is_some();
            }
        } else if matches!(word, "morning" | "afternoon" | "evening" | "night" | "noon" | "midday") {
            let before = i.checked_sub(1).map_or("", get);
            // "good morning" and "the morning show" are not times.
            if out.said() || lead > 0 || matches!(before, "in" | "tomorrow") {
                part = Some(match word {
                    "morning" => 9 * 60,
                    "afternoon" => 14 * 60,
                    "evening" => 18 * 60,
                    "night" => 21 * 60,
                    _ => 12 * 60,
                });
                took = 1;
            }
        } else if let Some((d, m, n)) = day_and_month(&words[at.min(words.len())..]) {
            out.day = Some(next_yearly(d, m, now.day));
            took = n;
        } else if let (Some(by), "past" | "to", Some(h @ 1..=12)) =
            (match word { "half" => Some(30), "quarter" => Some(15), w => number(w).filter(|n| (5..=30).contains(n)) }, get(at + 1), number(get(at + 2)))
        {
            // "half past six", "quarter to six".
            let minute = h * 60 + if get(at + 1) == "past" { by } else { -by };
            let half = match get(at + 3) {
                "pm" | "p.m" => Some(12 * 60),
                "am" | "a.m" => Some(0),
                _ => None,
            };
            out.minute = Some(half.map_or(minute, |half| (minute % (12 * 60)) + half));
            sure = half.is_some();
            took = 3 + usize::from(half.is_some());
        } else if let Some((minute, half, n)) = clock(word, get(at + 1), get(at + 2)) {
            // A bare number is a time only after "at" or "by".
            let told = half && (n == 2 || word.ends_with('m') || word.contains(':'));
            if told || word.contains(':') || matches!(get(i), "at" | "by" | "around") {
                out.minute = Some(minute);
                sure = half;
                took = n;
            }
        }
        if took > 0 {
            for flag in used.iter_mut().skip(i).take(lead + took) {
                *flag = true;
            }
            // "in the evening": the words around a part of the day go too.
            if part.is_some() && i >= 1 && get(i) == "the" && get(i - 1) == "in" {
                used[i - 1] = true;
            }
            i += lead + took;
        } else {
            i += 1;
        }
    }
    if let (Some(minute), false) = (out.minute, sure) {
        out.minute = Some(settle(minute, part, out.day.unwrap_or(now.day) == now.day, now));
    } else if out.minute.is_none() {
        out.minute = part;
    }
    // A time with no day is the next time the clock says it.
    if out.day.is_none() && (out.minute.is_some() || out.repeat == Repeat::Daily) {
        let gone = out.minute.is_some_and(|m| m <= now.minute);
        out.day = Some(now.day + i64::from(gone));
    }
    out.rest = said.iter().zip(&used).filter(|(_, used)| !**used).map(|(w, _)| *w).collect::<Vec<_>>().join(" ");
    out
}

/// `n` minutes from now, across midnight if need be.
fn after(out: &mut When, now: Now, n: i64) {
    let at = now.minute + n;
    out.day = Some(now.day + at.div_euclid(1440));
    out.minute = Some(at.rem_euclid(1440));
}

/// "at 5" said with no am or pm: the part of the day if one was said, else
/// the reading that falls in waking hours and has not passed.
fn settle(minute: i64, part: Option<i64>, today: bool, now: Now) -> i64 {
    let later = minute + 12 * 60;
    if minute >= 12 * 60 {
        return minute;
    }
    match part {
        Some(p) if p >= 12 * 60 => later,
        Some(_) => minute,
        None if minute < 7 * 60 => later,
        None if today && minute <= now.minute && later > now.minute => later,
        None => minute,
    }
}

fn next_weekday(day: Weekday, today: i64, or_today: bool) -> i64 {
    let here = i64::from(date(today).weekday().num_days_from_monday());
    let ahead = (i64::from(day.num_days_from_monday()) - here).rem_euclid(7);
    today + if ahead == 0 && !or_today { 7 } else { ahead }
}

/// `5:00 pm`.
#[must_use]
pub fn say_time(minute: i64) -> String {
    let (h, m) = (minute.div_euclid(60) % 24, minute.rem_euclid(60));
    let half = if h < 12 { "am" } else { "pm" };
    let h = if h % 12 == 0 { 12 } else { h % 12 };
    if m == 0 { format!("{h} {half}") } else { format!("{h}:{m:02} {half}") }
}

/// `today`, `tomorrow`, `Friday`, `4 March`.
#[must_use]
pub fn say_day(day: i64, today: i64) -> String {
    match day - today {
        0 => "today".into(),
        1 => "tomorrow".into(),
        -1 => "yesterday".into(),
        2..=6 => date(day).format("%A").to_string(),
        _ => date(day).format("%-d %B").to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Thursday 31 December 2026, 13:30.
    const fn now() -> Now {
        Now { day: 20_818, minute: 13 * 60 + 30, ms: 0 }
    }

    #[test]
    fn the_fixture_is_the_day_it_says() {
        assert_eq!(Now::at(2026, 12, 31, 13, 30).day, now().day);
        assert_eq!(date(now().day).weekday(), Weekday::Thu);
    }

    #[test]
    fn times_as_people_say_them() {
        let d = now().day;
        for (text, day, minute, rest) in [
            ("call amma at 5", Some(d), Some(17 * 60), "call amma"),
            ("call amma at 9", Some(d), Some(21 * 60), "call amma"),
            ("call amma tomorrow at 9", Some(d + 1), Some(9 * 60), "call amma"),
            ("tomorrow 5:30 pm dentist", Some(d + 1), Some(17 * 60 + 30), "dentist"),
            ("standup at 10am", Some(d + 1), Some(10 * 60), "standup"),
            ("stretch in 20 minutes", Some(d), Some(13 * 60 + 50), "stretch"),
            ("check oven in half an hour", Some(d), Some(14 * 60), "check oven"),
            ("sleep in 11 hours", Some(d + 1), Some(30), "sleep"),
            ("gym tomorrow morning", Some(d + 1), Some(9 * 60), "gym"),
            ("dinner at 7 in the evening", Some(d), Some(19 * 60), "dinner"),
            ("movie tonight", Some(d), Some(20 * 60), "movie"),
            ("pay rent on 4 march", Some(days(NaiveDate::from_ymd_opt(2027, 3, 4).unwrap())), None, "pay rent"),
            ("submit form on friday", Some(d + 1), None, "submit form"),
            ("pick up the cake at six", Some(d), Some(18 * 60), "pick up the cake"),
            ("pick up the cake at six thirty", Some(d), Some(18 * 60 + 30), "pick up the cake"),
            ("standup tomorrow at nine forty five", Some(d + 1), Some(9 * 60 + 45), "standup"),
            ("dinner at half past seven", Some(d), Some(19 * 60 + 30), "dinner"),
            ("train at quarter to five p.m.", Some(d), Some(16 * 60 + 45), "train"),
            ("stretch in ten minutes", Some(d), Some(13 * 60 + 40), "stretch"),
            ("buy two litres of milk", None, None, "buy two litres of milk"),
            ("buy 2 litres of milk", None, None, "buy 2 litres of milk"),
            ("good morning", None, None, "good morning"),
        ] {
            let when = read(text, now());
            assert_eq!((when.day, when.minute, when.rest.as_str()), (day, minute, rest), "{text}");
        }
    }

    #[test]
    fn repeats() {
        let when = read("water plants every day at 7am", now());
        assert_eq!((when.repeat, when.day, when.minute, when.rest.as_str()), (Repeat::Daily, Some(now().day + 1), Some(420), "water plants"));
        let when = read("take out bins every thursday", now());
        assert_eq!((when.repeat, when.day), (Repeat::Weekly, Some(now().day)));
    }

    #[test]
    fn birthdays_come_round_and_leap_days_do_not_vanish() {
        assert_eq!(birthday("Amma's birthday is 4th of March"), Some((4, 3)));
        assert_eq!(birthday("it is on 31/12"), Some((31, 12)));
        assert_eq!(birthday("30 february"), None);
        assert_eq!(next_yearly(31, 12, now().day), now().day);
        assert_eq!(date(next_yearly(29, 2, now().day)), NaiveDate::from_ymd_opt(2027, 2, 28).unwrap());
    }

    #[test]
    fn a_time_is_said_the_short_way() {
        assert_eq!(say_time(0), "12 am");
        assert_eq!(say_time(12 * 60 + 5), "12:05 pm");
        assert_eq!(say_day(now().day + 2, now().day), "Saturday");
    }
}
