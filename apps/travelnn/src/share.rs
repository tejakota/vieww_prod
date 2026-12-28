//! Sharing without a server: a trip, or a year's free days, as a line of
//! text one phone shows and another reads — pasted into any chat, or shown
//! as a QR code. Nothing is uploaded, because there is nowhere to upload to.
//!
//! A free-days code carries which days are free and how many leaves are
//! left. It does not carry why a day is free, so a friend learns "the 26th
//! works" and not "that is my medical leave".

use crate::cal::Day;
use crate::leave::Friend;
use crate::places::{HOMES, PLACES};
use crate::plan::{Stop, Trip};

/// Why a code was not taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodeError {
    /// Not one of ours.
    NotACode,
    /// Ours, but damaged on the way (a character lost in a copy).
    Damaged,
    /// Ours and whole, from a newer app than this one.
    TooNew,
}

impl CodeError {
    #[must_use]
    pub const fn says(self) -> &'static str {
        match self {
            Self::NotACode => "that is not a travelnn code",
            Self::Damaged => "that code lost a character on the way; copy it again",
            Self::TooNew => "that code is from a newer travelnn; update to read it",
        }
    }
}

/// FNV-1a, folded to four base-36 characters: enough to catch a slip of the
/// thumb, and not a signature.
fn check(text: &str) -> String {
    let mut hash: u32 = 0x811C_9DC5;
    for byte in text.bytes() {
        hash ^= u32::from(byte);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    let mut n = hash % 36u32.pow(4);
    let mut out = [b'0'; 4];
    for slot in out.iter_mut().rev() {
        *slot = char::from_digit(n % 36, 36).map_or(b'0', |c| c as u8);
        n /= 36;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// A name that survives a chat app: letters and digits, the rest as dashes.
fn safe(name: &str) -> String {
    let name: String = name
        .trim()
        .chars()
        .take(32)
        .map(|c| if c.is_alphanumeric() { c } else { '-' })
        .collect();
    if name.is_empty() { "-".to_owned() } else { name }
}

fn unsafe_name(name: &str) -> String {
    name.replace('-', " ").split_whitespace().collect::<Vec<_>>().join(" ")
}

fn sealed(body: String) -> String {
    let sum = check(&body);
    format!("{body}.{sum}")
}

/// The body of a code of `kind`, with its checksum checked.
fn opened<'a>(code: &'a str, kind: &str) -> Result<Vec<&'a str>, CodeError> {
    let code = code.trim();
    let (body, sum) = code.rsplit_once('.').ok_or(CodeError::NotACode)?;
    let mut parts = body.split('.');
    let tag = parts.next().unwrap_or("");
    if !tag.starts_with(kind) {
        return Err(CodeError::NotACode);
    }
    if check(body) != sum {
        return Err(CodeError::Damaged);
    }
    if tag[kind.len()..] != *"1" {
        return Err(CodeError::TooNew);
    }
    Ok(parts.collect())
}

/// A trip as a code: `TNT1.name.start.days.home.place-days_place-days.crew.sum`.
#[must_use]
pub fn trip_code(trip: &Trip) -> String {
    let stops: Vec<String> = trip.stops.iter().map(|s| format!("{}-{}", s.place, s.days)).collect();
    let crew: Vec<String> = trip.crew.iter().map(|c| safe(c)).collect();
    sealed(format!(
        "TNT1.{}.{}.{}.{}.{}.{}",
        safe(&trip.name),
        trip.start.0,
        trip.days,
        trip.home,
        if stops.is_empty() { "_".to_owned() } else { stops.join("_") },
        if crew.is_empty() { "_".to_owned() } else { crew.join("_") },
    ))
}

/// Read a trip code.
///
/// # Errors
/// [`CodeError`] says whether it was not a code, damaged, or too new.
pub fn read_trip(code: &str) -> Result<Trip, CodeError> {
    let parts = opened(code, "TNT")?;
    let [name, start, days, home, stops, crew] = parts.as_slice() else {
        return Err(CodeError::Damaged);
    };
    let number = |s: &str| s.parse::<u32>().map_err(|_| CodeError::Damaged);
    let home = number(home)? as usize;
    let days = number(days)?;
    if home >= HOMES.len() || !(1..=60).contains(&days) {
        return Err(CodeError::Damaged);
    }
    let mut trip = Trip::new(home, Day(start.parse().map_err(|_| CodeError::Damaged)?), days);
    trip.name = unsafe_name(name);
    for stop in stops.split('_').filter(|s| !s.is_empty()) {
        let (place, days) = stop.split_once('-').ok_or(CodeError::Damaged)?;
        let (place, days) = (number(place)? as usize, number(days)?);
        if place >= PLACES.len() || !(1..=14).contains(&days) {
            return Err(CodeError::Damaged);
        }
        trip.stops.push(Stop { place, days });
    }
    trip.crew = crew.split('_').filter(|c| !c.is_empty()).map(unsafe_name).collect();
    Ok(trip)
}

/// A year's free days as a code: `TNF1.name.year.left.hex.sum`.
#[must_use]
pub fn free_code(friend: &Friend) -> String {
    let mut hex = String::with_capacity(friend.free.len() / 4 + 1);
    for nibble in friend.free.chunks(4) {
        let value = nibble.iter().enumerate().fold(0u32, |acc, (i, bit)| acc | (u32::from(*bit) << (3 - i)));
        hex.push(char::from_digit(value, 16).unwrap_or('0'));
    }
    sealed(format!("TNF1.{}.{}.{}.{hex}", safe(&friend.name), friend.year, friend.left))
}

/// Read a free-days code.
///
/// # Errors
/// [`CodeError`] says whether it was not a code, damaged, or too new.
pub fn read_free(code: &str) -> Result<Friend, CodeError> {
    let parts = opened(code, "TNF")?;
    let [name, year, left, hex] = parts.as_slice() else {
        return Err(CodeError::Damaged);
    };
    let year: i32 = year.parse().map_err(|_| CodeError::Damaged)?;
    let left: u32 = left.parse().map_err(|_| CodeError::Damaged)?;
    let days = crate::leave::year_days(year).count();
    let mut free = Vec::with_capacity(days);
    for c in hex.chars() {
        let value = c.to_digit(16).ok_or(CodeError::Damaged)?;
        free.extend((0..4).map(|i| value >> (3 - i) & 1 == 1));
    }
    if free.len() < days || free.len() >= days + 4 {
        return Err(CodeError::Damaged);
    }
    free.truncate(days);
    Ok(Friend { name: unsafe_name(name), year, free, left })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::leave::Almanac;
    use crate::plan::auto_plan;

    #[test]
    fn a_trip_survives_its_code() {
        let mut trip = auto_plan(0, Day::ymd(2027, 3, 20).unwrap(), 9, &[], 3);
        trip.crew = vec!["Asha".to_owned(), "Ravi K".to_owned()];
        let code = trip_code(&trip);
        assert!(!code.contains(' '), "one word, so a chat app does not break it: {code}");
        let back = read_trip(&format!("  {code}\n")).unwrap();
        assert_eq!(back.stops, trip.stops);
        assert_eq!((back.start, back.days, back.home), (trip.start, trip.days, trip.home));
        assert_eq!(back.crew, trip.crew);
        assert!(!back.auto, "a trip that arrived is somebody's, not the planner's");
    }

    #[test]
    fn an_empty_trip_survives_too() {
        let trip = Trip::new(4, Day::ymd(2027, 1, 23).unwrap(), 4);
        assert_eq!(read_trip(&trip_code(&trip)).unwrap(), trip);
    }

    #[test]
    fn a_damaged_code_is_refused_and_says_why() {
        let code = trip_code(&auto_plan(0, Day::ymd(2027, 3, 20).unwrap(), 9, &[], 3));
        let mut bytes = code.clone().into_bytes();
        let at = code.find('.').unwrap() + 2;
        bytes[at] = if bytes[at] == b'x' { b'y' } else { b'x' };
        assert_eq!(read_trip(&String::from_utf8(bytes).unwrap()), Err(CodeError::Damaged));
        assert_eq!(read_trip("hello there"), Err(CodeError::NotACode));
        assert_eq!(read_trip(""), Err(CodeError::NotACode));
        assert_eq!(read_free(&code), Err(CodeError::NotACode), "a trip is not a calendar");
        let newer = sealed("TNT2.x.1.1.0._._".to_owned());
        assert_eq!(read_trip(&newer), Err(CodeError::TooNew));
        // Whole and well-formed, but naming a place this app does not have.
        assert_eq!(read_trip(&sealed("TNT1.x.1.3.0.999-2._".to_owned())), Err(CodeError::Damaged));
    }

    #[test]
    fn free_days_survive_and_say_nothing_else() {
        let mut me = Almanac::india_2027("Teja K", 18);
        me.toggle_leave(Day::ymd(2027, 1, 25).unwrap());
        let friend = Friend::of(&me, 2027);
        let code = free_code(&friend);
        assert_eq!(read_free(&code).unwrap(), friend);
        assert!(code.len() < 130, "short enough to paste: {} characters", code.len());
        for name in me.holidays.values() {
            assert!(!code.contains(name.as_str()), "the code names no holiday");
        }
        // A leap year is a day longer.
        let leap = Friend { name: "x".into(), year: 2028, free: vec![true; 366], left: 0 };
        assert_eq!(read_free(&free_code(&leap)).unwrap(), leap);
    }
}
