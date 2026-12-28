//! Days: a count since 1970-01-01, so a trip is arithmetic and a calendar is
//! a loop. Nothing here reads a clock; the app passes "today" in.

/// One day on the proleptic Gregorian calendar, as days since 1970-01-01.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Day(pub i32);

pub const MONTHS: [&str; 12] = [
    "January", "February", "March", "April", "May", "June", "July", "August", "September", "October",
    "November", "December",
];
pub const WEEKDAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

const fn leap(year: i32) -> bool {
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}

/// Days in `month` (1..=12) of `year`.
#[must_use]
pub const fn month_len(year: i32, month: u8) -> u8 {
    match month {
        4 | 6 | 9 | 11 => 30,
        2 => {
            if leap(year) {
                29
            } else {
                28
            }
        }
        _ => 31,
    }
}

impl Day {
    /// The day `year-month-day`, or `None` if there is no such day.
    #[must_use]
    pub fn ymd(year: i32, month: u8, day: u8) -> Option<Self> {
        if !(1..=12).contains(&month) || day < 1 || day > month_len(year, month) {
            return None;
        }
        // Howard Hinnant's days_from_civil.
        let y = if month <= 2 { year - 1 } else { year };
        let era = y.div_euclid(400);
        let yoe = y.rem_euclid(400);
        let mp = (i32::from(month) + 9) % 12;
        let doy = (153 * mp + 2) / 5 + i32::from(day) - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        Some(Self(era * 146_097 + doe - 719_468))
    }

    /// `(year, month, day)`.
    #[must_use]
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    pub fn civil(self) -> (i32, u8, u8) {
        let z = self.0 + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z.rem_euclid(146_097);
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let day = (doy - (153 * mp + 2) / 5 + 1) as u8;
        let month = if mp < 10 { mp + 3 } else { mp - 9 } as u8;
        let year = yoe + era * 400 + i32::from(month <= 2);
        (year, month, day)
    }

    #[must_use]
    pub fn year(self) -> i32 {
        self.civil().0
    }

    #[must_use]
    pub fn month(self) -> u8 {
        self.civil().1
    }

    /// 0 = Monday … 6 = Sunday.
    #[must_use]
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    pub fn weekday(self) -> u8 {
        // 1970-01-01 was a Thursday.
        (self.0 + 3).rem_euclid(7) as u8
    }

    #[must_use]
    pub const fn plus(self, days: i32) -> Self {
        Self(self.0 + days)
    }

    /// "Sat 2 Oct".
    #[must_use]
    pub fn short(self) -> String {
        let (_, m, d) = self.civil();
        format!("{} {d} {}", WEEKDAYS[self.weekday() as usize], &MONTHS[m as usize - 1][..3])
    }

    /// "2 Oct".
    #[must_use]
    pub fn tiny(self) -> String {
        let (_, m, d) = self.civil();
        format!("{d} {}", &MONTHS[m as usize - 1][..3])
    }

    /// ISO 8601.
    #[must_use]
    pub fn iso(self) -> String {
        let (y, m, d) = self.civil();
        format!("{y:04}-{m:02}-{d:02}")
    }

    /// Read a date the way holiday lists write them: `2027-01-26`,
    /// `20270126` (calendar files), `26/01/2027`, `26-01-27`, `26 Jan 2027`,
    /// `January 26, 2027`, and `26 Jan` (taking `year`).
    #[must_use]
    pub fn parse(text: &str, year: i32) -> Option<Self> {
        let text = text.trim();
        let digits: Vec<&str> = text
            .split(|c: char| !c.is_ascii_digit())
            .filter(|part| !part.is_empty())
            .collect();
        let word = text
            .split(|c: char| !c.is_ascii_alphabetic())
            .find_map(month_named);
        let num = |s: &str| s.parse::<i32>().ok();
        let century = |y: i32| if y < 100 { 2000 + y } else { y };
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let make = |y: i32, m: i32, d: i32| {
            if (1..=12).contains(&m) && (1..=31).contains(&d) {
                Self::ymd(y, m as u8, d as u8)
            } else {
                None
            }
        };
        if let Some(month) = word {
            // "26 Jan 2027", "Jan 26, 2027", "26 Jan".
            return match digits.as_slice() {
                [a, b] => {
                    let (a, b) = (num(a)?, num(b)?);
                    if a > 31 {
                        make(a, month, b)
                    } else {
                        make(century(b), month, a)
                    }
                }
                [a] => make(year, month, num(a)?),
                _ => None,
            };
        }
        match digits.as_slice() {
            [one] if one.len() == 8 => make(num(&one[..4])?, num(&one[4..6])?, num(&one[6..])?),
            [a, b, c] if a.len() == 4 => make(num(a)?, num(b)?, num(c)?),
            // Day first, as India writes it.
            [a, b, c] => make(century(num(c)?), num(b)?, num(a)?),
            [a, b] => make(year, num(b)?, num(a)?),
            _ => None,
        }
    }
}

/// The month a word names (three letters are enough), 1..=12.
pub fn month_named(word: &str) -> Option<i32> {
    if word.len() < 3 {
        return None;
    }
    let word = word.to_ascii_lowercase();
    MONTHS
        .iter()
        .position(|m| {
            let m = m.to_ascii_lowercase();
            m.starts_with(&word) || (word.starts_with(&m[..3]) && word.len() == 3)
        })
        .and_then(|i| i32::try_from(i + 1).ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_round_trip_across_four_centuries() {
        let mut day = Day::ymd(1900, 1, 1).unwrap();
        let end = Day::ymd(2300, 1, 1).unwrap();
        let mut last = (1899, 12, 31);
        while day < end {
            let (y, m, d) = day.civil();
            assert_eq!(Day::ymd(y, m, d), Some(day));
            assert!((y, m, d) > last, "{y}-{m}-{d} did not follow {last:?}");
            last = (y, m, d);
            day = day.plus(1);
        }
    }

    #[test]
    fn it_knows_the_weekday() {
        assert_eq!(Day::ymd(1970, 1, 1).unwrap().weekday(), 3, "a Thursday");
        assert_eq!(Day::ymd(2027, 1, 26).unwrap().weekday(), 1, "Republic Day 2027 is a Tuesday");
        assert_eq!(Day::ymd(2027, 10, 29).unwrap().weekday(), 4, "Diwali 2027 is a Friday");
        assert_eq!(Day::ymd(2026, 12, 27).unwrap().weekday(), 6, "a Sunday");
    }

    #[test]
    fn it_rejects_days_that_do_not_exist() {
        assert!(Day::ymd(2027, 2, 29).is_none());
        assert!(Day::ymd(2028, 2, 29).is_some());
        assert!(Day::ymd(2027, 13, 1).is_none());
        assert!(Day::ymd(2027, 4, 31).is_none());
    }

    #[test]
    fn it_reads_the_ways_holiday_lists_write_dates() {
        let want = Day::ymd(2027, 1, 26);
        for text in [
            "2027-01-26", "20270126", "26/01/2027", "26-01-27", "26 Jan 2027", "January 26, 2027",
            "26 Jan", "Tue, 26 January 2027", "26.01.2027", "Jan 26",
        ] {
            assert_eq!(Day::parse(text, 2027), want, "{text}");
        }
        assert_eq!(Day::parse("Republic Day", 2027), None);
        assert_eq!(Day::parse("31/02/2027", 2027), None);
        assert_eq!(Day::parse("2 Oct 2027", 2027), Day::ymd(2027, 10, 2));
    }
}
