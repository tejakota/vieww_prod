//! What is kept between launches: one small text file in the app's private
//! folder. Nothing else is written anywhere, and nothing is sent.
//!
//! A line a newer version wrote and this one does not know is skipped, so an
//! old app opening a new file loses only what it could not have shown.

use std::path::Path;

use crate::cal::Day;
use crate::leave::{Almanac, Friend, Weekend};
use crate::map::{Detail, REGIONS};
use crate::places::HOMES;
use crate::plan::Trip;
use crate::share;

/// Everything the person has told the app.
#[derive(Debug, Clone, PartialEq)]
pub struct Saved {
    /// Index into [`HOMES`].
    pub home: usize,
    pub me: Almanac,
    pub trips: Vec<Trip>,
    pub friends: Vec<Friend>,
    /// Regions downloaded, or asked for: `(region, detail)`.
    pub packs: Vec<(usize, Detail)>,
    /// Where detail tiles come from: a `…/{z}/{x}/{y}.png` address.
    pub tile_url: Option<String>,
}

impl Saved {
    /// A first launch: India's 2027 holidays, eighteen leaves, Bengaluru.
    #[must_use]
    pub fn fresh() -> Self {
        Self {
            home: 0,
            me: Almanac::india_2027("me", 18),
            trips: Vec::new(),
            friends: Vec::new(),
            packs: Vec::new(),
            tile_url: None,
        }
    }

    #[must_use]
    pub fn to_text(&self) -> String {
        let mut out = String::from("travelnn 1\n");
        let weekend = Weekend::ALL.iter().position(|w| *w == self.me.weekend).unwrap_or(0);
        out.push_str(&format!("name {}\nhome {}\nweekend {weekend}\nallowance {}\n", self.me.name, self.home, self.me.allowance));
        for (day, name) in &self.me.holidays {
            out.push_str(&format!("holiday {} {}\n", day.0, name.replace('\n', " ")));
        }
        for day in &self.me.leaves {
            out.push_str(&format!("leave {}\n", day.0));
        }
        for trip in &self.trips {
            out.push_str(&format!("trip {} {}\n", u8::from(trip.auto), share::trip_code(trip)));
        }
        for friend in &self.friends {
            out.push_str(&format!("friend {}\n", share::free_code(friend)));
        }
        for (region, detail) in &self.packs {
            let detail = Detail::ALL.iter().position(|d| d == detail).unwrap_or(0);
            out.push_str(&format!("pack {detail} {}\n", REGIONS[*region].name));
        }
        if let Some(url) = &self.tile_url {
            out.push_str(&format!("tiles {url}\n"));
        }
        out
    }

    /// Read a saved file. Anything that is not one reads as a first launch
    /// with what could be understood.
    #[must_use]
    pub fn from_text(text: &str) -> Self {
        let mut saved = Self::fresh();
        if !text.starts_with("travelnn ") {
            return saved;
        }
        // The file is the whole truth: the holidays it lists, not the defaults.
        saved.me.holidays.clear();
        for line in text.lines().skip(1) {
            let (key, rest) = line.split_once(' ').unwrap_or((line, ""));
            match key {
                "name" => saved.me.name = rest.to_owned(),
                "home" => saved.home = rest.parse().ok().filter(|h| *h < HOMES.len()).unwrap_or(0),
                "weekend" => {
                    saved.me.weekend = rest.parse::<usize>().ok().and_then(|i| Weekend::ALL.get(i).copied()).unwrap_or(Weekend::SatSun);
                }
                "allowance" => saved.me.allowance = rest.parse().unwrap_or(18).min(365),
                "holiday" => {
                    if let Some((day, name)) = rest.split_once(' ') {
                        if let Ok(day) = day.parse() {
                            saved.me.holidays.insert(Day(day), name.to_owned());
                        }
                    }
                }
                "leave" => {
                    if let Ok(day) = rest.parse() {
                        saved.me.leaves.insert(Day(day));
                    }
                }
                "trip" => {
                    if let Some((auto, code)) = rest.split_once(' ') {
                        if let Ok(mut trip) = share::read_trip(code) {
                            trip.auto = auto == "1";
                            saved.trips.push(trip);
                        }
                    }
                }
                "friend" => {
                    if let Ok(friend) = share::read_free(rest) {
                        saved.friends.push(friend);
                    }
                }
                "pack" => {
                    if let Some((detail, name)) = rest.split_once(' ') {
                        let detail = detail.parse::<usize>().ok().and_then(|i| Detail::ALL.get(i).copied());
                        let region = REGIONS.iter().position(|r| r.name == name);
                        if let (Some(detail), Some(region)) = (detail, region) {
                            saved.packs.push((region, detail));
                        }
                    }
                }
                "tiles" => saved.tile_url = Some(rest.to_owned()).filter(|u| u.contains("{z}")),
                _ => {}
            }
        }
        saved
    }

    /// Read what is kept in `dir`, or a first launch.
    #[must_use]
    pub fn open(dir: &Path) -> Self {
        std::fs::read_to_string(dir.join("travelnn.txt")).map_or_else(|_| Self::fresh(), |text| Self::from_text(&text))
    }

    /// Keep it in `dir`.
    ///
    /// # Errors
    /// Whatever the file system says.
    pub fn save(&self, dir: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(dir)?;
        // Beside and renamed: a crash mid-write leaves the old file whole.
        let partial = dir.join("travelnn.part");
        std::fs::write(&partial, self.to_text())?;
        std::fs::rename(partial, dir.join("travelnn.txt"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plan::auto_plan;

    fn full() -> Saved {
        let mut saved = Saved::fresh();
        saved.home = 3;
        saved.me.name = "Teja K".to_owned();
        saved.me.weekend = Weekend::AltSat;
        saved.me.allowance = 21;
        saved.me.holidays.insert(Day::ymd(2027, 4, 7).unwrap(), "Ugadi".to_owned());
        saved.me.toggle_leave(Day::ymd(2027, 1, 25).unwrap());
        saved.trips.push(auto_plan(3, Day::ymd(2027, 3, 20).unwrap(), 9, &[], 1));
        let mut by_hand = Trip::new(3, Day::ymd(2027, 10, 29).unwrap(), 3);
        by_hand.add(5);
        by_hand.crew = vec!["Asha".to_owned()];
        saved.trips.push(by_hand);
        saved.friends.push(Friend::of(&Almanac::india_2027("Asha", 6), 2027));
        saved.packs.push((7, Detail::Streets));
        saved.tile_url = Some("http://tiles.example/{z}/{x}/{y}.png".to_owned());
        saved
    }

    #[test]
    fn everything_comes_back() {
        let saved = full();
        let back = Saved::from_text(&saved.to_text());
        // A trip's name loses its punctuation in a code; the rest is exact.
        assert_eq!(back.trips.len(), 2);
        assert_eq!(back.trips[0].stops, saved.trips[0].stops);
        assert!(back.trips[0].auto && !back.trips[1].auto);
        assert_eq!(back.trips[1], saved.trips[1]);
        let strip = |mut s: Saved| {
            s.trips.clear();
            s
        };
        assert_eq!(strip(back), strip(saved));
    }

    #[test]
    fn it_survives_the_disk() {
        let dir = std::env::temp_dir().join(format!("travelnn-store-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(Saved::open(&dir), Saved::fresh(), "nothing kept is a first launch");
        let saved = full();
        saved.save(&dir).unwrap();
        assert_eq!(Saved::open(&dir).me, saved.me);
        assert!(!dir.join("travelnn.part").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_from_the_future_or_from_nowhere_does_not_break_it() {
        assert_eq!(Saved::from_text("not ours"), Saved::fresh());
        assert_eq!(Saved::from_text(""), Saved::fresh());
        let odd = "travelnn 9\nhome 999\nweekend 7\nallowance lots\nholiday x y\nleave soon\ntrip 1 nonsense\n\
                   friend nonsense\npack 9 Atlantis\ntiles ftp://nope\nhologram on\n";
        let saved = Saved::from_text(odd);
        assert_eq!(saved.home, 0);
        assert_eq!(saved.me.weekend, Weekend::SatSun);
        assert_eq!(saved.me.allowance, 18);
        assert!(saved.trips.is_empty() && saved.friends.is_empty() && saved.packs.is_empty());
        assert_eq!(saved.tile_url, None);
    }
}
