//! Trips: the stops, the days at each, the legs between, and the day-by-day
//! plan that falls out of them.
//!
//! Auto planning picks the stops for the days there are; custom planning is
//! the person adding and removing them. Both are the same [`Trip`], so an
//! auto plan can be edited and a custom one can be checked the same way.

use crate::cal::Day;
use crate::places::{km_between, Vibe, HOMES, PLACES};

/// How a leg is travelled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Road,
    /// Overnight, by train or bus.
    Night,
    Air,
}

/// One journey between two points.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Leg {
    pub km: f32,
    pub hours: f32,
    pub mode: Mode,
}

impl Leg {
    /// Roads wind: 1.3 times the straight line, at 50 km/h door to door. Past
    /// seven hours of that it is a night on a train or a bus; past 700 km it
    /// is a flight, with four hours of airports around it.
    #[must_use]
    pub fn between(a: (f32, f32), b: (f32, f32)) -> Self {
        let crow = km_between(a, b);
        let road = crow * 1.3;
        let hours = road / 50.0;
        if hours <= 7.0 {
            Self { km: road, hours, mode: Mode::Road }
        } else if crow <= 700.0 {
            Self { km: road, hours: road / 45.0, mode: Mode::Night }
        } else {
            Self { km: crow, hours: 4.0 + crow / 750.0, mode: Mode::Air }
        }
    }

    /// The half-days it takes out of a trip. A night journey takes the
    /// evening it leaves on and no more.
    #[must_use]
    pub fn halves(&self) -> u32 {
        if self.mode == Mode::Night {
            1
        } else if self.hours <= 1.5 {
            0
        } else if self.hours <= 6.0 {
            1
        } else {
            2
        }
    }

    #[must_use]
    pub fn label(&self) -> String {
        let hours = hours_label(self.hours);
        match self.mode {
            Mode::Road => format!("{:.0} km by road, {hours}", self.km),
            Mode::Night => format!("{:.0} km, a night by train or bus", self.km),
            Mode::Air => format!("{:.0} km by air, {hours} door to door", self.km),
        }
    }
}

fn hours_label(hours: f32) -> String {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let minutes = (hours * 60.0).round().max(0.0) as u32;
    let minutes = (minutes + 7) / 15 * 15;
    match (minutes / 60, minutes % 60) {
        (0, m) => format!("{m} min"),
        (h, 0) => format!("{h} h"),
        (h, m) => format!("{h} h {m} min"),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stop {
    /// Index into [`PLACES`].
    pub place: usize,
    pub days: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trip {
    pub name: String,
    pub start: Day,
    pub days: u32,
    /// Index into [`HOMES`].
    pub home: usize,
    pub stops: Vec<Stop>,
    /// Made by the auto planner (and not edited since).
    pub auto: bool,
    /// Who is coming, by name.
    pub crew: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryKind {
    Travel,
    See,
    Free,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub kind: EntryKind,
    /// "morning", "afternoon" or "all day".
    pub when: &'static str,
    pub text: String,
}

/// One day of a trip.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DayPlan {
    pub day: Day,
    /// Where the day is spent, or "On the way".
    pub title: String,
    pub entries: Vec<Entry>,
    /// The stop the day belongs to, if it is spent at one.
    pub stop: Option<usize>,
}

fn at(place: usize) -> (f32, f32) {
    (PLACES[place].lat, PLACES[place].lon)
}

impl Trip {
    /// An empty trip to fill in by hand.
    #[must_use]
    pub fn new(home: usize, start: Day, days: u32) -> Self {
        Self {
            name: "My trip".to_owned(),
            start,
            days: days.max(1),
            home: home.min(HOMES.len() - 1),
            stops: Vec::new(),
            auto: false,
            crew: Vec::new(),
        }
    }

    #[must_use]
    #[allow(clippy::cast_possible_wrap)]
    pub fn end(&self) -> Day {
        self.start.plus(self.days as i32 - 1)
    }

    fn home_at(&self) -> (f32, f32) {
        (HOMES[self.home].lat, HOMES[self.home].lon)
    }

    /// Home, each stop in order, and home again.
    #[must_use]
    pub fn points(&self) -> Vec<(f32, f32)> {
        let mut points = vec![self.home_at()];
        points.extend(self.stops.iter().map(|s| at(s.place)));
        points.push(self.home_at());
        points
    }

    /// The legs between [`Trip::points`]: one more than there are stops.
    #[must_use]
    pub fn legs(&self) -> Vec<Leg> {
        if self.stops.is_empty() {
            return Vec::new();
        }
        self.points().windows(2).map(|pair| Leg::between(pair[0], pair[1])).collect()
    }

    #[must_use]
    pub fn km(&self) -> f32 {
        self.legs().iter().map(|l| l.km).sum()
    }

    /// The half-days the stops and the legs add up to.
    #[must_use]
    pub fn needed_halves(&self) -> u32 {
        self.legs().iter().map(Leg::halves).sum::<u32>() + self.stops.iter().map(|s| s.days * 2).sum::<u32>()
    }

    #[must_use]
    pub fn needed_days(&self) -> u32 {
        self.needed_halves().div_ceil(2)
    }

    /// Days over (negative) or to spare.
    #[must_use]
    #[allow(clippy::cast_possible_wrap)]
    pub fn spare_days(&self) -> i32 {
        self.days as i32 - self.needed_days() as i32
    }

    #[must_use]
    pub fn has(&self, place: usize) -> bool {
        self.stops.iter().any(|s| s.place == place)
    }

    /// Add a place for the days it deserves. `false` if it is already a stop.
    pub fn add(&mut self, place: usize) -> bool {
        if place >= PLACES.len() || self.has(place) {
            return false;
        }
        self.stops.push(Stop { place, days: PLACES[place].days });
        self.auto = false;
        true
    }

    pub fn remove(&mut self, place: usize) -> bool {
        let before = self.stops.len();
        self.stops.retain(|s| s.place != place);
        self.auto = false;
        self.stops.len() != before
    }

    /// A day more or less at a stop; never less than one.
    pub fn nudge(&mut self, place: usize, by: i32) {
        if let Some(stop) = self.stops.iter_mut().find(|s| s.place == place) {
            stop.days = stop.days.saturating_add_signed(by).clamp(1, 14);
            self.auto = false;
        }
    }

    /// Put the stops in the order that makes the shortest loop from home.
    pub fn tidy(&mut self) {
        let n = self.stops.len();
        if !(2..=7).contains(&n) {
            return;
        }
        let home = self.home_at();
        let length = |order: &[usize]| -> f32 {
            let mut km = 0.0;
            let mut last = home;
            for i in order {
                let next = at(self.stops[*i].place);
                km += km_between(last, next);
                last = next;
            }
            km + km_between(last, home)
        };
        let mut order: Vec<usize> = (0..n).collect();
        let mut best = (length(&order), order.clone());
        // Heap's algorithm: every order of up to seven stops is 5040 loops.
        let mut c = vec![0usize; n];
        let mut i = 0;
        while i < n {
            if c[i] < i {
                order.swap(if i % 2 == 0 { 0 } else { c[i] }, i);
                let km = length(&order);
                if km < best.0 - 0.01 {
                    best = (km, order.clone());
                }
                c[i] += 1;
                i = 0;
            } else {
                c[i] = 0;
                i += 1;
            }
        }
        self.stops = best.1.iter().map(|i| self.stops[*i]).collect();
        // A loop is as long backwards: start with the stop nearer home.
        if km_between(home, at(self.stops[0].place)) > km_between(home, at(self.stops[n - 1].place)) {
            self.stops.reverse();
        }
    }

    /// The trip, a day at a time.
    ///
    /// Mornings and afternoons are filled in order: the way there, each
    /// stop's sights, the hops between, the way home. Time to spare is spent
    /// at leisure at the last stop; a trip that does not fit runs past its
    /// last day, which [`Trip::spare_days`] says before anybody reads this.
    #[must_use]
    pub fn itinerary(&self) -> Vec<DayPlan> {
        if self.stops.is_empty() {
            return Vec::new();
        }
        // Every half-day of the trip, in order.
        struct Half {
            kind: EntryKind,
            text: String,
            title: String,
            stop: Option<usize>,
        }
        let legs = self.legs();
        let home = HOMES[self.home].name;
        let mut halves: Vec<Half> = Vec::new();
        // A hop too short to take half a day rides along with what follows.
        let mut carried: Option<String> = None;
        let travel = |halves: &mut Vec<Half>, carried: &mut Option<String>, leg: &Leg, to: &str, stop: Option<usize>| {
            let text = format!("To {to}: {}", leg.label());
            match leg.halves() {
                0 => *carried = Some(text),
                n => {
                    for part in 0..n {
                        let text = if part == 0 { text.clone() } else { format!("Still on the way to {to}") };
                        halves.push(Half { kind: EntryKind::Travel, text, title: "On the way".to_owned(), stop });
                    }
                }
            }
        };
        let total = self.days * 2;
        let spare = total.saturating_sub(self.needed_halves());
        for (index, stop) in self.stops.iter().enumerate() {
            let place = &PLACES[stop.place];
            travel(&mut halves, &mut carried, &legs[index], place.name, Some(index));
            let mut slots = stop.days * 2;
            if index + 1 == self.stops.len() {
                slots += spare;
            }
            let sights = place.sights;
            for slot in 0..slots as usize {
                let (kind, mut text) = match sights.get(slot) {
                    Some(sight) => (EntryKind::See, (*sight).to_owned()),
                    None => (EntryKind::Free, format!("At leisure in {}", place.name)),
                };
                // More sights than half-days: the extras double up, in order.
                if let Some(extra) = sights.get(slots as usize + slot) {
                    text = format!("{text}, then {extra}");
                }
                if let Some(hop) = carried.take() {
                    text = format!("{hop}. {text}");
                }
                halves.push(Half { kind, text, title: place.name.to_owned(), stop: Some(index) });
            }
        }
        if let Some(back) = legs.last() {
            travel(&mut halves, &mut carried, back, home, None);
            if let Some(hop) = carried.take() {
                // A hop home that takes no half-day closes the last one.
                if let Some(last) = halves.last_mut() {
                    last.text = format!("{}. {hop}", last.text);
                }
            }
        }
        let mut days: Vec<DayPlan> = Vec::new();
        for (index, pair) in halves.chunks(2).enumerate() {
            let same = pair.len() == 2 && pair[0].text == pair[1].text;
            let entries = if pair.len() == 2 && pair[0].kind == pair[1].kind && (same || pair[0].kind == EntryKind::Travel) {
                vec![Entry { kind: pair[0].kind, when: "all day", text: pair[0].text.clone() }]
            } else {
                pair.iter()
                    .zip(["morning", "afternoon"])
                    .map(|(half, when)| Entry { kind: half.kind, when, text: half.text.clone() })
                    .collect()
            };
            // The day is named for where it ends up.
            let named = pair.iter().rev().find(|h| h.kind != EntryKind::Travel).unwrap_or(&pair[0]);
            #[allow(clippy::cast_possible_truncation, clippy::cast_possible_wrap)]
            days.push(DayPlan {
                day: self.start.plus(index as i32),
                title: named.title.clone(),
                entries,
                stop: named.stop,
            });
        }
        days
    }
}

/// A number in `0..1` that depends on the seed and the index and nothing else.
fn jitter(seed: u64, index: usize) -> f32 {
    let mut z = seed
        .wrapping_add(0x9E37_79B9_7F4A_7C15)
        .wrapping_add((index as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9));
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    #[allow(clippy::cast_precision_loss)]
    let unit = (z >> 40) as f32 / (1u64 << 24) as f32;
    unit
}

fn wished(place: usize, wish: &[Vibe]) -> usize {
    PLACES[place].vibes.iter().filter(|v| wish.contains(v)).count()
}

/// Plan a trip for the days there are.
///
/// Picks the place that best suits the month, the wish list and the time —
/// a long weekend does not fly across the country — then fills what is left
/// with places a short hop away, and puts them in the order that makes the
/// shortest loop. The same seed gives the same trip; another seed (a shake of
/// the phone) gives another.
#[must_use]
#[allow(clippy::cast_precision_loss)]
pub fn auto_plan(home: usize, start: Day, days: u32, wish: &[Vibe], seed: u64) -> Trip {
    let mut trip = Trip::new(home, start, days);
    trip.auto = true;
    let days = trip.days;
    let from = trip.home_at();
    #[allow(clippy::cast_possible_wrap)]
    let month = start.plus(days as i32 / 2).month();
    let total = days * 2;

    let anchor = (0..PLACES.len())
        .filter_map(|index| {
            let place = &PLACES[index];
            if km_between(from, at(index)) < 40.0 {
                return None;
            }
            let out = Leg::between(from, at(index));
            let overhead = out.halves() * 2;
            let site_days = total.checked_sub(overhead)? / 2;
            if site_days == 0 {
                return None;
            }
            let mut score = if place.in_season(month) { 3.0 } else { -5.0 };
            if !wish.is_empty() {
                score += match wished(index, wish) {
                    0 => -4.0,
                    n => 2.5 * n as f32,
                };
            }
            score += if place.days > site_days {
                -2.0 * (place.days - site_days) as f32
            } else {
                2.0 * place.days as f32 / site_days as f32
            };
            score -= 6.0 * overhead as f32 / total as f32;
            // Nobody flies for a weekend, and three days is a stretch.
            if out.mode == Mode::Air {
                match days {
                    0..=2 => return None,
                    3 => score -= 3.0,
                    _ => {}
                }
            }
            Some((score + 2.0 * jitter(seed, index), index))
        })
        .max_by(|a, b| a.0.total_cmp(&b.0));
    let Some((_, anchor)) = anchor else {
        return trip;
    };
    let site_days = (total - Leg::between(from, at(anchor)).halves() * 2) / 2;
    trip.stops.push(Stop { place: anchor, days: PLACES[anchor].days.min(site_days).max(1) });

    // Neighbours a short hop from a stop, while they fit.
    while trip.stops.len() < 4 {
        let next = (0..PLACES.len())
            .filter(|index| !trip.has(*index) && km_between(from, at(*index)) >= 40.0 && PLACES[*index].in_season(month))
            .filter_map(|index| {
                let hop = trip
                    .stops
                    .iter()
                    .map(|s| Leg::between(at(s.place), at(index)).hours)
                    .fold(f32::INFINITY, f32::min);
                if hop > 4.5 {
                    return None;
                }
                let mut trial = trip.clone();
                trial.stops.push(Stop { place: index, days: PLACES[index].days });
                trial.tidy();
                if trial.needed_halves() > total {
                    return None;
                }
                let score = 2.0 * wished(index, wish) as f32 - 0.5 * hop + jitter(seed ^ 0xA5A5, index);
                Some((score, trial))
            })
            .max_by(|a, b| a.0.total_cmp(&b.0));
        match next {
            Some((_, trial)) => trip = trial,
            None => break,
        }
    }
    // A day still to spare goes to the stop with the most left to see.
    while trip.spare_days() >= 1 {
        let Some(stop) = trip
            .stops
            .iter_mut()
            .filter(|s| s.days <= PLACES[s.place].days)
            .max_by_key(|s| PLACES[s.place].sights.len() * 10 / s.days as usize)
        else {
            break;
        };
        stop.days += 1;
    }
    trip.auto = true;
    trip.name = match trip.stops.as_slice() {
        [one] => PLACES[one.place].name.to_owned(),
        [first, second, ..] => format!("{} + {}", PLACES[first.place].name, PLACES[second.place].name),
        [] => trip.name,
    };
    trip
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(m: u8, d: u8) -> Day {
        Day::ymd(2027, m, d).unwrap()
    }

    fn place(name: &str) -> usize {
        PLACES.iter().position(|p| p.name == name).unwrap()
    }

    #[test]
    fn every_auto_plan_fits_its_days_and_its_season() {
        for (home, city) in HOMES.iter().enumerate() {
            for (month, days) in [(1, 2), (1, 4), (3, 9), (5, 5), (8, 3), (10, 3), (12, 7), (6, 12)] {
                for seed in 0..6 {
                    let start = day(month, 9);
                    let trip = auto_plan(home, start, days, &[], seed);
                    let what = format!("{} {days}d month {month} seed {seed}: {trip:?}", city.name);
                    assert!(!trip.stops.is_empty(), "nowhere to go: {what}");
                    assert!(trip.spare_days() >= 0, "does not fit: {what}");
                    assert!(trip.stops.iter().all(|s| s.days >= 1));
                    let mid = start.plus(days as i32 / 2).month();
                    // With time to travel there is always somewhere in season.
                    if days >= 5 {
                        assert!(PLACES[trip.stops[0].place].in_season(mid), "out of season: {what}");
                    }
                    assert_eq!(trip.itinerary().len() as u32, days, "{what}");
                }
            }
        }
    }

    #[test]
    fn a_weekend_stays_on_the_road() {
        for (home, city) in HOMES.iter().enumerate() {
            for seed in 0..8 {
                let trip = auto_plan(home, day(1, 23), 2, &[], seed);
                assert_ne!(trip.legs()[0].mode, Mode::Air, "{} flew for a weekend: {trip:?}", city.name);
            }
        }
    }

    #[test]
    fn it_listens_to_the_wish_list() {
        for seed in 0..10 {
            let trip = auto_plan(0, day(1, 23), 4, &[Vibe::Beach], seed);
            assert!(
                trip.stops.iter().any(|s| PLACES[s.place].vibes.contains(&Vibe::Beach)),
                "asked for a beach, got {}",
                trip.name
            );
        }
    }

    #[test]
    fn the_same_seed_is_the_same_trip_and_another_is_another() {
        let a = auto_plan(0, day(3, 20), 9, &[], 7);
        assert_eq!(a, auto_plan(0, day(3, 20), 9, &[], 7));
        let names: std::collections::HashSet<String> =
            (0..12).map(|seed| auto_plan(0, day(3, 20), 9, &[], seed).name).collect();
        assert!(names.len() >= 3, "twelve shakes gave only {names:?}");
    }

    #[test]
    fn the_itinerary_goes_out_sees_things_and_comes_home() {
        let mut trip = Trip::new(0, day(1, 23), 5);
        assert!(trip.add(place("Coorg")));
        assert!(trip.add(place("Mysuru")));
        assert!(!trip.add(place("Mysuru")), "not twice");
        trip.tidy();
        assert_eq!(trip.stops[0].place, place("Mysuru"), "Mysuru is on the way to Coorg");
        assert_eq!(trip.needed_halves(), 9, "half a day out, a hop between, half a day back");
        assert_eq!(trip.spare_days(), 0);
        let plan = trip.itinerary();
        assert_eq!(plan.len(), 5);
        assert_eq!(plan[0].day, day(1, 23));
        assert_eq!(plan[0].entries[0].kind, EntryKind::Travel);
        assert!(plan[0].entries[0].text.starts_with("To Mysuru"), "{:?}", plan[0]);
        assert!(plan.iter().flat_map(|d| &d.entries).any(|e| e.text.contains("Mysore Palace")));
        assert!(plan.iter().flat_map(|d| &d.entries).any(|e| e.text.contains("Abbey Falls")));
        let last = plan.last().unwrap().entries.last().unwrap();
        assert!(last.text.contains("To Bengaluru"), "{last:?}");
        assert_eq!(plan[4].day, trip.end());
    }

    #[test]
    fn a_trip_that_does_not_fit_says_by_how_much() {
        let mut trip = Trip::new(0, day(1, 23), 3);
        trip.add(place("Leh"));
        assert_eq!(trip.legs()[0].mode, Mode::Air);
        assert_eq!(trip.needed_days(), 7, "five days there and a day each way");
        assert_eq!(trip.spare_days(), -4);
        trip.nudge(place("Leh"), -3);
        assert_eq!(trip.spare_days(), -1);
        trip.nudge(place("Leh"), -9);
        assert_eq!(trip.stops[0].days, 1, "never less than a day");
        assert!(trip.remove(place("Leh")));
        assert!(trip.itinerary().is_empty());
        assert_eq!(trip.km(), 0.0);
    }

    #[test]
    fn spare_time_is_spent_at_leisure_not_lost() {
        let mut trip = Trip::new(0, day(1, 23), 5);
        trip.add(place("Mysuru"));
        let plan = trip.itinerary();
        assert_eq!(plan.len(), 5);
        assert!(plan.iter().flat_map(|d| &d.entries).any(|e| e.kind == EntryKind::Free));
    }

    #[test]
    fn tidy_makes_the_loop_no_longer() {
        let mut trip = Trip::new(2, day(11, 6), 9);
        for name in ["Jaisalmer", "Agra", "Udaipur", "Jaipur", "Jodhpur"] {
            trip.add(place(name));
        }
        let before = trip.km();
        trip.tidy();
        assert!(trip.km() <= before);
        assert_eq!(trip.stops.len(), 5);
        let order: Vec<&str> = trip.stops.iter().map(|s| PLACES[s.place].name).collect();
        assert!(order[0] == "Agra" || order[4] == "Agra", "Agra is nearest Delhi: {order:?}");
    }

    #[test]
    fn legs_read_like_a_person_wrote_them() {
        let leg = Leg::between((12.972, 77.594), (12.296, 76.639));
        assert_eq!(leg.mode, Mode::Road);
        assert_eq!(leg.halves(), 1);
        assert!(leg.label().contains("by road"), "{}", leg.label());
        assert_eq!(hours_label(0.5), "30 min");
        assert_eq!(hours_label(2.0), "2 h");
        assert_eq!(hours_label(3.3), "3 h 15 min");
    }
}
