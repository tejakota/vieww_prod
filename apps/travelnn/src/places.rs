//! Where to go: a hand-kept list of Indian destinations, on the phone.
//!
//! Each has what the planner needs and nothing it has to fetch: where it is,
//! how long it deserves, when it is at its best, and what there is to do.

/// What a place is like. A wish list is a set of these.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Vibe {
    Hills,
    Beach,
    Heritage,
    Wild,
    Spirit,
    Desert,
    Water,
    City,
}

impl Vibe {
    pub const ALL: [Self; 8] = [
        Self::Hills, Self::Beach, Self::Heritage, Self::Wild, Self::Spirit, Self::Desert, Self::Water, Self::City,
    ];

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Hills => "hills",
            Self::Beach => "beach",
            Self::Heritage => "heritage",
            Self::Wild => "wildlife",
            Self::Spirit => "spiritual",
            Self::Desert => "desert",
            Self::Water => "lakes",
            Self::City => "city",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    pub name: &'static str,
    pub state: &'static str,
    pub lat: f32,
    pub lon: f32,
    /// The days it deserves.
    pub days: u32,
    /// Its season, first month to last (wrapping the new year).
    pub season: (u8, u8),
    pub vibes: &'static [Vibe],
    pub sights: &'static [&'static str],
}

impl Place {
    /// Whether `month` (1..=12) is in season.
    #[must_use]
    pub const fn in_season(&self, month: u8) -> bool {
        let (from, to) = self.season;
        if from <= to {
            month >= from && month <= to
        } else {
            month >= from || month <= to
        }
    }
}

/// A city trips start from.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Home {
    pub name: &'static str,
    pub lat: f32,
    pub lon: f32,
}

pub const HOMES: [Home; 10] = [
    Home { name: "Bengaluru", lat: 12.972, lon: 77.594 },
    Home { name: "Mumbai", lat: 19.076, lon: 72.878 },
    Home { name: "Delhi", lat: 28.614, lon: 77.209 },
    Home { name: "Hyderabad", lat: 17.385, lon: 78.487 },
    Home { name: "Chennai", lat: 13.083, lon: 80.270 },
    Home { name: "Kolkata", lat: 22.573, lon: 88.364 },
    Home { name: "Pune", lat: 18.520, lon: 73.857 },
    Home { name: "Ahmedabad", lat: 23.023, lon: 72.571 },
    Home { name: "Kochi", lat: 9.931, lon: 76.267 },
    Home { name: "Jaipur", lat: 26.912, lon: 75.787 },
];

use Vibe::{Beach, City, Desert, Heritage, Hills, Spirit, Water, Wild};

macro_rules! place {
    ($name:literal, $state:literal, $lat:literal, $lon:literal, $days:literal, $from:literal..$to:literal,
     [$($vibe:ident),+], [$($sight:literal),+ $(,)?]) => {
        Place {
            name: $name, state: $state, lat: $lat, lon: $lon, days: $days, season: ($from, $to),
            vibes: &[$($vibe),+], sights: &[$($sight),+],
        }
    };
}

pub const PLACES: [Place; 49] = [
    place!("Munnar", "Kerala", 10.089, 77.060, 2, 9..5, [Hills],
        ["Eravikulam National Park", "Mattupetty Dam", "Top Station viewpoint", "Tea Museum", "Kolukkumalai sunrise"]),
    place!("Alleppey", "Kerala", 9.498, 76.339, 2, 9..3, [Water, Beach],
        ["Houseboat on the backwaters", "Kuttanad canal villages", "Marari Beach", "Alappuzha lighthouse"]),
    place!("Kochi", "Kerala", 9.931, 76.267, 1, 10..3, [City, Heritage],
        ["Fort Kochi walk", "Chinese fishing nets at dusk", "Mattancherry Palace", "Jew Town spice market"]),
    place!("Wayanad", "Kerala", 11.685, 76.132, 2, 9..5, [Hills, Wild],
        ["Edakkal Caves", "Chembra Peak trek", "Banasura Sagar Dam", "Tholpetty safari"]),
    place!("Coorg", "Karnataka", 12.424, 75.738, 2, 9..5, [Hills],
        ["Abbey Falls", "Raja's Seat sunset", "Dubare elephant camp", "Coffee estate walk", "Mandalpatti"]),
    place!("Hampi", "Karnataka", 15.335, 76.460, 2, 10..2, [Heritage],
        ["Virupaksha Temple", "Vittala Temple and the stone chariot", "Matanga Hill sunrise", "Coracle on the Tungabhadra", "Royal Enclosure"]),
    place!("Mysuru", "Karnataka", 12.296, 76.639, 1, 9..3, [Heritage, City],
        ["Mysore Palace", "Chamundi Hill", "Devaraja Market", "Brindavan Gardens"]),
    place!("Gokarna", "Karnataka", 14.550, 74.318, 2, 10..3, [Beach, Spirit],
        ["Om Beach", "Kudle Beach sunset", "Half Moon and Paradise beach trek", "Mahabaleshwar Temple"]),
    place!("Chikkamagaluru", "Karnataka", 13.316, 75.772, 2, 9..4, [Hills],
        ["Mullayanagiri peak", "Baba Budangiri", "Hebbe Falls", "Coffee estate stay"]),
    place!("Ooty", "Tamil Nadu", 11.406, 76.693, 2, 10..6, [Hills],
        ["Nilgiri mountain railway", "Botanical Garden", "Doddabetta peak", "Pykara lake"]),
    place!("Kodaikanal", "Tamil Nadu", 10.238, 77.489, 2, 10..6, [Hills, Water],
        ["Coaker's Walk", "Kodai Lake", "Pillar Rocks", "Poombarai village"]),
    place!("Puducherry", "Puducherry", 11.941, 79.808, 2, 10..3, [Beach, Heritage],
        ["White Town walk", "Promenade Beach", "Auroville and Matrimandir", "Paradise Beach"]),
    place!("Madurai", "Tamil Nadu", 9.925, 78.120, 1, 10..3, [Spirit, Heritage],
        ["Meenakshi Amman Temple", "Thirumalai Nayakkar Palace", "Evening food walk"]),
    place!("Rameswaram", "Tamil Nadu", 9.288, 79.313, 1, 10..3, [Spirit, Beach],
        ["Ramanathaswamy Temple", "Dhanushkodi", "Pamban Bridge"]),
    place!("Goa", "Goa", 15.491, 73.828, 3, 11..2, [Beach, Heritage],
        ["Palolem Beach", "Old Goa churches", "Fontainhas Latin quarter", "Anjuna and Vagator", "Dudhsagar Falls"]),
    place!("Mahabaleshwar", "Maharashtra", 17.924, 73.658, 2, 10..5, [Hills],
        ["Arthur's Seat", "Venna Lake", "Pratapgad Fort", "Mapro strawberry farms"]),
    place!("Ajanta & Ellora", "Maharashtra", 19.876, 75.343, 2, 10..3, [Heritage],
        ["Ellora Caves and Kailasa temple", "Ajanta Caves", "Bibi Ka Maqbara", "Daulatabad Fort"]),
    place!("Udaipur", "Rajasthan", 24.585, 73.712, 2, 10..3, [Heritage, Water],
        ["City Palace", "Lake Pichola boat at sunset", "Sajjangarh Monsoon Palace", "Bagore Ki Haveli"]),
    place!("Jaipur", "Rajasthan", 26.912, 75.787, 2, 10..3, [Heritage, City],
        ["Amber Fort", "Hawa Mahal", "City Palace", "Jantar Mantar", "Nahargarh sunset"]),
    place!("Jaisalmer", "Rajasthan", 26.915, 70.908, 2, 11..2, [Desert, Heritage],
        ["Jaisalmer Fort", "Sam sand dunes camp", "Patwon Ki Haveli", "Gadisar Lake"]),
    place!("Jodhpur", "Rajasthan", 26.238, 73.024, 1, 10..3, [Heritage],
        ["Mehrangarh Fort", "Jaswant Thada", "Clock tower market"]),
    place!("Agra", "Uttar Pradesh", 27.176, 78.008, 1, 10..3, [Heritage],
        ["Taj Mahal at sunrise", "Agra Fort", "Fatehpur Sikri"]),
    place!("Varanasi", "Uttar Pradesh", 25.317, 82.973, 2, 10..3, [Spirit, Heritage],
        ["Ganga aarti at Dashashwamedh", "Dawn boat on the ghats", "Sarnath", "Kashi Vishwanath"]),
    place!("Rishikesh", "Uttarakhand", 30.087, 78.268, 2, 9..6, [Spirit, Hills],
        ["Triveni Ghat aarti", "Rafting on the Ganga", "Lakshman Jhula", "Beatles Ashram"]),
    place!("Mussoorie", "Uttarakhand", 30.459, 78.066, 2, 3..11, [Hills],
        ["Mall Road and Camel's Back", "Kempty Falls", "Landour walk", "Lal Tibba"]),
    place!("Nainital", "Uttarakhand", 29.380, 79.463, 2, 3..11, [Hills, Water],
        ["Naini Lake boat", "Snow View point", "Tiffin Top", "Bhimtal"]),
    place!("Shimla", "Himachal Pradesh", 31.105, 77.173, 2, 3..11, [Hills],
        ["Mall Road and the Ridge", "Kalka-Shimla toy train", "Kufri", "Jakhoo Temple"]),
    place!("Manali", "Himachal Pradesh", 32.243, 77.189, 3, 3..11, [Hills],
        ["Solang Valley", "Hadimba Temple", "Old Manali", "Atal Tunnel to Sissu", "Jogini Falls"]),
    place!("Dharamshala", "Himachal Pradesh", 32.219, 76.323, 2, 3..11, [Hills, Spirit],
        ["Tsuglagkhang complex", "Triund trek", "Bhagsu Falls", "Norbulingka Institute"]),
    place!("Amritsar", "Punjab", 31.634, 74.872, 1, 10..3, [Spirit, Heritage],
        ["Golden Temple", "Wagah border ceremony", "Jallianwala Bagh"]),
    place!("Leh", "Ladakh", 34.153, 77.577, 5, 5..9, [Hills, Desert],
        ["Acclimatise in Leh market", "Thiksey and Hemis monasteries", "Khardung La to Nubra Valley", "Hunder dunes", "Pangong Tso", "Shanti Stupa"]),
    place!("Srinagar", "Jammu & Kashmir", 34.084, 74.797, 3, 4..10, [Water, Hills],
        ["Shikara on Dal Lake", "Mughal gardens", "Gulmarg gondola", "Pahalgam day trip"]),
    place!("Darjeeling", "West Bengal", 27.041, 88.266, 2, 10..5, [Hills],
        ["Tiger Hill sunrise", "Toy train to Ghum", "Tea estate tour", "Batasia Loop"]),
    place!("Gangtok", "Sikkim", 27.339, 88.607, 3, 10..5, [Hills, Spirit],
        ["Tsomgo Lake", "Rumtek Monastery", "MG Marg", "Nathu La", "Tashi viewpoint"]),
    place!("Shillong", "Meghalaya", 25.578, 91.893, 3, 10..5, [Hills, Water],
        ["Cherrapunji waterfalls", "Double-decker living root bridge", "Dawki river", "Laitlum canyons", "Mawlynnong"]),
    place!("Kaziranga", "Assam", 26.578, 93.171, 2, 11..4, [Wild],
        ["Jeep safari in the central range", "Dawn elephant safari", "Orchid park"]),
    place!("Puri & Konark", "Odisha", 19.813, 85.831, 2, 10..3, [Spirit, Beach, Heritage],
        ["Jagannath Temple", "Konark Sun Temple", "Chilika Lake dolphins", "Puri beach"]),
    place!("Andaman", "Andaman & Nicobar", 11.624, 92.726, 4, 10..5, [Beach, Water],
        ["Cellular Jail", "Radhanagar Beach", "Scuba at Havelock", "Neil Island", "Elephant Beach"]),
    place!("Rann of Kutch", "Gujarat", 23.242, 69.667, 2, 11..2, [Desert],
        ["White Rann at sunset", "Kala Dungar", "Bhuj craft villages", "Mandvi beach"]),
    place!("Gir", "Gujarat", 21.124, 70.824, 2, 11..3, [Wild],
        ["Lion safari", "Devalia park", "Somnath Temple"]),
    place!("Ranthambore", "Rajasthan", 26.017, 76.503, 2, 10..4, [Wild, Heritage],
        ["Morning tiger safari", "Ranthambore Fort", "Evening safari"]),
    place!("Khajuraho", "Madhya Pradesh", 24.832, 79.920, 1, 10..3, [Heritage],
        ["Western group of temples", "Light and sound show", "Raneh Falls"]),
    place!("Hyderabad", "Telangana", 17.385, 78.487, 2, 10..3, [City, Heritage],
        ["Charminar and Laad Bazaar", "Golconda Fort", "Chowmahalla Palace", "Biryani trail"]),
    place!("Araku Valley", "Andhra Pradesh", 18.327, 82.878, 2, 10..3, [Hills],
        ["Borra Caves", "Vistadome train from Vizag", "Coffee museum", "Katiki Falls"]),
    place!("Tirupati", "Andhra Pradesh", 13.629, 79.419, 1, 9..3, [Spirit],
        ["Tirumala Venkateswara Temple", "Sri Kalahasti", "Talakona Falls"]),
    place!("Sundarbans", "West Bengal", 22.165, 88.800, 2, 10..3, [Wild, Water],
        ["Boat safari through the mangroves", "Sajnekhali watchtower", "Dobanki canopy walk", "Village walk at Pakhiralay"]),
    place!("Shantiniketan", "West Bengal", 23.680, 87.680, 1, 10..3, [Heritage],
        ["Visva-Bharati campus", "Sonajhuri haat", "Kopai riverside"]),
    place!("Srisailam", "Andhra Pradesh", 16.074, 78.868, 2, 10..3, [Spirit, Wild],
        ["Mallikarjuna Temple", "Srisailam dam", "Nallamala tiger reserve safari", "Akka Mahadevi caves by boat"]),
    place!("Mumbai", "Maharashtra", 19.076, 72.878, 2, 11..3, [City, Heritage],
        ["Gateway of India and Colaba", "Elephanta Caves", "Marine Drive at dusk", "Bandra street food"]),
];

/// Great-circle distance, in kilometres.
#[must_use]
pub fn km_between(a: (f32, f32), b: (f32, f32)) -> f32 {
    let (lat1, lat2) = (a.0.to_radians(), b.0.to_radians());
    let (dlat, dlon) = (lat2 - lat1, (b.1 - a.1).to_radians());
    let h = (dlat / 2.0).sin().powi(2) + lat1.cos() * lat2.cos() * (dlon / 2.0).sin().powi(2);
    6371.0 * 2.0 * h.sqrt().min(1.0).asin()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_place_is_in_india_and_has_something_to_do() {
        for p in PLACES {
            assert!((6.0..37.5).contains(&p.lat) && (68.0..97.5).contains(&p.lon), "{}", p.name);
            assert!((1..=5).contains(&p.days));
            assert!(p.sights.len() >= 3, "{}", p.name);
            assert!((1..=12).contains(&p.season.0) && (1..=12).contains(&p.season.1));
        }
        let mut names: Vec<&str> = PLACES.iter().map(|p| p.name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), PLACES.len(), "no place twice");
    }

    #[test]
    fn seasons_wrap_the_new_year() {
        let goa = PLACES.iter().find(|p| p.name == "Goa").unwrap();
        assert!(goa.in_season(12) && goa.in_season(1) && !goa.in_season(6));
        let leh = PLACES.iter().find(|p| p.name == "Leh").unwrap();
        assert!(leh.in_season(7) && !leh.in_season(1));
    }

    #[test]
    fn distances_are_about_right() {
        let blr = (HOMES[0].lat, HOMES[0].lon);
        let del = (HOMES[2].lat, HOMES[2].lon);
        let km = km_between(blr, del);
        assert!((1700.0..1800.0).contains(&km), "Bengaluru to Delhi is about 1740 km, not {km}");
        assert!(km_between(blr, blr) < 0.01);
    }
}
