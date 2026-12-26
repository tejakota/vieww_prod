//! Sample data and every rule that connects one section to another.

use crate::Tone;

#[derive(Clone, Debug, PartialEq)]
pub struct Client {
    pub name: &'static str,
    pub age: u8,
    pub city: &'static str,
    pub payer: &'static str,
    pub auth: f32,
    pub used: f32,
    /// Consents: clinical photos, family sharing, voice notes.
    pub consent: [bool; 3],
    pub contact: &'static str,
    pub tasks: Vec<&'static str>,
    pub meds: Vec<(&'static str, &'static str, Med)>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Med {
    Due,
    Given,
    Missed,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Staff {
    pub name: &'static str,
    pub role: &'static str,
    /// Certificate and days until it expires (negative means expired).
    pub certs: Vec<(&'static str, i32)>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Status {
    Scheduled,
    InProgress,
    Completed,
    Missed,
}

impl Status {
    pub const fn label(self) -> (&'static str, Tone) {
        match self {
            Self::Scheduled => ("Scheduled", Tone::Plain),
            Self::InProgress => ("In progress", Tone::Info),
            Self::Completed => ("Completed", Tone::Good),
            Self::Missed => ("Missed", Tone::Bad),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Visit {
    pub client: usize,
    pub staff: usize,
    pub time: &'static str,
    pub hours: f32,
    pub status: Status,
    pub check_in: Option<String>,
    pub check_out: Option<String>,
    pub done: Vec<bool>,
    pub note: Option<String>,
    pub synced: bool,
    pub reminded: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Photo {
    pub client: usize,
    pub label: &'static str,
    pub tags: &'static str,
    pub tint: (u8, u8, u8),
    pub shared: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub at: String,
    pub who: String,
    pub what: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Issue {
    pub key: String,
    pub urgent: bool,
    pub text: String,
    pub draft: String,
    pub page: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Model {
    pub clients: Vec<Client>,
    pub referrals: Vec<Client>,
    pub staff: Vec<Staff>,
    pub visits: Vec<Visit>,
    pub photos: Vec<Photo>,
    pub audit: Vec<Entry>,
    pub online: bool,
    pub clock: u32,
    pub sel: usize,
    pub msg: Option<(Tone, String)>,
    pub approved: Vec<String>,
    pub filter: usize,
    pub dictating: Option<usize>,
    pub takes: u32,
    pub book: (usize, usize, usize),
    pub extra_tasks: usize,
}

pub const SLOTS: [&str; 3] = ["16:00", "17:30", "19:00"];
pub const FILTERS: [(&str, &str); 5] = [
    ("All photos", ""),
    ("Heel", "heel"),
    ("Healing well", "healing"),
    ("Bandage", "bandage"),
    ("Documents", "document"),
];
pub const SUGGESTED: [&str; 3] = [
    "Check fluid intake",
    "Evening phone call to family",
    "Review fall risks in bathroom",
];
pub const CONSENTS: [&str; 3] = [
    "Clinical photos may be taken",
    "Updates may be shared with family",
    "Visits may be voice recorded for notes",
];
const NOTES: [&str; 2] = [
    "Client was alert and comfortable on arrival. Completed the care plan tasks and prepared a meal. No falls or new concerns reported. Skin looks intact and mood was good.",
    "Arrived on time. Client ate well and took medication with a reminder. Light housekeeping done. Client mentioned mild knee pain when standing, to be monitored on the next visit.",
];

fn visit(client: usize, staff: usize, time: &'static str, hours: f32, status: Status) -> Visit {
    let done = matches!(status, Status::Completed);
    Visit {
        client,
        staff,
        time,
        hours,
        status,
        check_in: done.then(|| time.to_owned()),
        check_out: done.then(|| "13:02".to_owned()),
        done: vec![done; 4],
        note: None,
        synced: true,
        reminded: false,
    }
}

impl Model {
    #[must_use]
    pub fn seed() -> Self {
        let clients = vec![
            Client {
                name: "Eleanor Whitfield",
                age: 82,
                city: "Mesa",
                payer: "AHCCCS long-term care",
                auth: 40.0,
                used: 35.5,
                consent: [true, true, true],
                contact: "Tom Whitfield (son)",
                tasks: vec![
                    "Assist with bathing",
                    "Prepare lunch",
                    "Check left heel dressing",
                    "Short walk with walker",
                ],
                meds: vec![
                    ("08:00", "Blood pressure tablet", Med::Given),
                    ("12:00", "Vitamin D", Med::Due),
                ],
            },
            Client {
                name: "Raymond Begay",
                age: 76,
                city: "Tuba City",
                payer: "AHCCCS",
                auth: 60.0,
                used: 22.0,
                consent: [true, false, true],
                contact: "Lena Begay (daughter)",
                tasks: vec![
                    "Meal preparation",
                    "Light housekeeping",
                    "Blood sugar reading",
                ],
                meds: vec![
                    ("09:00", "Diabetes tablet", Med::Given),
                    ("18:00", "Evening insulin", Med::Due),
                ],
            },
            Client {
                name: "Gloria Estrada",
                age: 69,
                city: "Tucson",
                payer: "Private pay",
                auth: 30.0,
                used: 12.0,
                consent: [true, true, false],
                contact: "Marco Estrada (husband)",
                tasks: vec!["Physiotherapy exercises", "Grocery run"],
                meds: vec![("13:00", "Pain relief", Med::Due)],
            },
            Client {
                name: "Harold Lindqvist",
                age: 88,
                city: "Sun City",
                payer: "Medicare Advantage",
                auth: 20.0,
                used: 19.0,
                consent: [false, true, true],
                contact: "Ingrid Hale (daughter)",
                tasks: vec!["Morning hygiene", "Breakfast", "Medication reminder"],
                meds: vec![("08:00", "Heart tablet", Med::Missed)],
            },
        ];
        let referrals = vec![
            Client {
                name: "Walter Okonjo",
                age: 79,
                city: "Chandler",
                payer: "AHCCCS",
                auth: 40.0,
                used: 0.0,
                consent: [true, false, true],
                contact: "Ada Okonjo (wife)",
                tasks: vec!["Welcome visit and home safety check"],
                meds: vec![],
            },
            Client {
                name: "Marjorie Castellano",
                age: 84,
                city: "Scottsdale",
                payer: "Private pay",
                auth: 25.0,
                used: 0.0,
                consent: [true, true, true],
                contact: "Paul Castellano (son)",
                tasks: vec!["Welcome visit and home safety check"],
                meds: vec![],
            },
        ];
        let staff = vec![
            Staff {
                name: "Maria Soto",
                role: "Caregiver",
                certs: vec![
                    ("CPR", 200),
                    ("TB test", 12),
                    ("Fingerprint clearance", 400),
                ],
            },
            Staff {
                name: "James Okafor",
                role: "Registered nurse",
                certs: vec![("Nursing licence", 300), ("CPR", -5)],
            },
            Staff {
                name: "Priya Nair",
                role: "Caregiver",
                certs: vec![
                    ("CPR", 150),
                    ("TB test", 220),
                    ("Fingerprint clearance", 90),
                ],
            },
        ];
        let mut visits = vec![
            visit(3, 2, "08:00", 1.0, Status::Missed),
            visit(0, 0, "09:00", 2.0, Status::Completed),
            visit(1, 2, "10:30", 3.0, Status::Completed),
            visit(2, 0, "13:00", 1.5, Status::Scheduled),
            visit(3, 2, "15:00", 1.0, Status::Scheduled),
        ];
        visits[1].check_out = Some("11:01".to_owned());
        visits[1].note = Some("Mrs Whitfield was in good spirits. Assisted with bathing and lunch. Left heel dressing changed, wound looks smaller than last week with no redness.".to_owned());
        let photos = vec![
            Photo {
                client: 0,
                label: "Left heel wound, day 3",
                tags: "heel wound dressing",
                tint: (0x9B, 0x4A, 0x3F),
                shared: false,
            },
            Photo {
                client: 0,
                label: "Left heel wound, day 10",
                tags: "heel wound healing",
                tint: (0x9A, 0x6B, 0x2E),
                shared: true,
            },
            Photo {
                client: 1,
                label: "Right forearm skin tear",
                tags: "arm skin tear bandage",
                tint: (0x8A, 0x3F, 0x66),
                shared: false,
            },
            Photo {
                client: 2,
                label: "Medication list on fridge",
                tags: "medication list document",
                tint: (0x2F, 0x6C, 0x8F),
                shared: false,
            },
        ];
        let audit = vec![
            Entry {
                at: "11:05".into(),
                who: "Maria Soto".into(),
                what: "Saved visit note for Eleanor Whitfield".into(),
            },
            Entry {
                at: "11:01".into(),
                who: "Maria Soto".into(),
                what: "Checked out of visit with Eleanor Whitfield, location captured".into(),
            },
            Entry {
                at: "08:30".into(),
                who: "System".into(),
                what: "Marked 08:00 visit with Harold Lindqvist as missed".into(),
            },
        ];
        Self {
            clients,
            referrals,
            staff,
            visits,
            photos,
            audit,
            online: true,
            clock: 13 * 60 + 5,
            sel: 0,
            msg: None,
            approved: Vec::new(),
            filter: 0,
            dictating: None,
            takes: 0,
            book: (0, 0, 0),
            extra_tasks: 0,
        }
    }

    pub fn now(&self) -> String {
        format!("{:02}:{:02}", self.clock / 60 % 24, self.clock % 60)
    }

    pub fn log(&mut self, who: &str, what: String) {
        self.clock += 3;
        let at = self.now();
        self.audit.insert(
            0,
            Entry {
                at,
                who: who.to_owned(),
                what,
            },
        );
    }

    pub fn say(&mut self, tone: Tone, text: String) {
        self.msg = Some((tone, text));
    }

    pub fn waiting(&self) -> usize {
        self.visits.iter().filter(|v| !v.synced).count()
    }

    pub fn expired(&self, staff: usize) -> Vec<&'static str> {
        self.staff[staff]
            .certs
            .iter()
            .filter(|c| c.1 < 0)
            .map(|c| c.0)
            .collect()
    }

    /// Billing readiness: verified check-in and check-out, a note, and synced.
    pub fn claim(v: &Visit) -> (bool, bool, bool) {
        (
            v.check_in.is_some() && v.check_out.is_some(),
            v.note.is_some(),
            v.synced,
        )
    }

    pub fn sample_note(&self) -> &'static str {
        NOTES[self.takes as usize % 2]
    }

    /// Everything that needs someone's attention, with a drafted message.
    pub fn issues(&self) -> Vec<Issue> {
        let mut out = Vec::new();
        for (i, v) in self.visits.iter().enumerate() {
            let (c, s) = (&self.clients[v.client], &self.staff[v.staff]);
            if v.status == Status::Completed && v.note.is_none() {
                out.push(Issue { key: format!("note-{i}"), urgent: false, page: 4,
                    text: format!("The {} visit with {} has no note, so it cannot be billed.", v.time, c.name),
                    draft: format!("To: {}\nYour {} visit with {} is missing its note. Please record it today so the visit can be billed.", s.name, v.time, c.name) });
            }
            if v.status == Status::Missed {
                out.push(Issue { key: format!("missed-{i}"), urgent: true, page: 2,
                    text: format!("The {} visit with {} was missed.", v.time, c.name),
                    draft: format!("To: {}\nWe are sorry that today's {} visit did not take place. We can offer a replacement visit tomorrow morning. Please reply to confirm.", c.contact, v.time) });
            }
        }
        for s in &self.staff {
            for (cert, days) in &s.certs {
                if *days < 30 {
                    let text = if *days < 0 {
                        format!(
                            "{}'s {cert} expired {} days ago. New visits are blocked.",
                            s.name, -days
                        )
                    } else {
                        format!("{}'s {cert} expires in {days} days.", s.name)
                    };
                    out.push(Issue { key: format!("cert-{}-{cert}", s.name), urgent: *days < 0, page: 9, text,
                        draft: format!("To: {}\nPlease upload your renewed {cert} certificate so we can keep you on the schedule.", s.name) });
                }
            }
        }
        for c in &self.clients {
            if c.used / c.auth >= 0.85 {
                out.push(Issue { key: format!("hours-{}", c.name), urgent: c.used > c.auth, page: 8,
                    text: format!("{} has used {} of {} authorised hours this month.", c.name, c.used, c.auth),
                    draft: format!("To: {} case manager\nRequest to review authorised hours for {}. {} of {} hours have been used this month and care needs are unchanged. Visit records are attached.", c.payer, c.name, c.used, c.auth) });
            }
        }
        out
    }

    // ----- actions -----
    pub fn toggle_online(&mut self) {
        self.online = !self.online;
        if self.online {
            let n = self.waiting();
            for v in &mut self.visits {
                v.synced = true;
            }
            self.log("System", format!("Back online. Synced {n} changes"));
            self.say(Tone::Good, format!("Back online. {n} changes synced."));
        } else {
            self.log("System", "Device went offline".to_owned());
            self.say(
                Tone::Info,
                "You are offline. Everything still works and changes will sync later.".to_owned(),
            );
        }
    }

    pub fn register(&mut self, i: usize) {
        if i >= self.referrals.len() {
            return;
        }
        let c = self.referrals.remove(i);
        self.log(
            "Owner",
            format!("Registered {} and recorded consents", c.name),
        );
        self.say(
            Tone::Good,
            format!("{} is registered and can now be scheduled.", c.name),
        );
        self.clients.push(c);
    }

    pub fn check_in(&mut self, i: usize) {
        let now = self.now();
        let online = self.online;
        let v = &mut self.visits[i];
        v.status = Status::InProgress;
        v.check_in = Some(now);
        v.synced = online;
        let (who, name) = (self.staff[v.staff].name, self.clients[v.client].name);
        self.log(
            who,
            format!("Checked in to visit with {name}, location captured"),
        );
    }

    pub fn check_out(&mut self, i: usize) {
        let now = self.now();
        let online = self.online;
        let v = &mut self.visits[i];
        v.status = Status::Completed;
        v.check_out = Some(now);
        v.synced = online;
        let (hours, staff, client) = (v.hours, v.staff, v.client);
        self.clients[client].used += hours;
        let name = self.clients[client].name;
        self.log(
            self.staff[staff].name,
            format!("Checked out of visit with {name}. {hours} hours added to authorised hours"),
        );
        self.say(Tone::Good, format!("Visit completed. {hours} hours counted against {name}'s authorisation. Add a note to make it billable."));
    }

    pub fn dictate(&mut self, i: usize) {
        let c = &self.clients[self.visits[i].client];
        if !c.consent[2] {
            let name = c.name;
            self.say(Tone::Bad, format!("{name} has not agreed to voice recording. Record consent in Client records first."));
            return;
        }
        self.takes += 1;
        self.dictating = Some(i);
    }

    pub fn save_note(&mut self) {
        let Some(i) = self.dictating.take() else {
            return;
        };
        let text = self.sample_note().to_owned();
        let online = self.online;
        let v = &mut self.visits[i];
        v.note = Some(text);
        v.synced = v.synced && online;
        let (who, name) = (self.staff[v.staff].name, self.clients[v.client].name);
        self.log(who, format!("Saved visit note for {name}"));
        self.say(
            Tone::Good,
            "Note saved to the client record. The visit can now be billed.".to_owned(),
        );
    }

    pub fn book(&mut self) {
        let (c, s, slot) = self.book;
        let expired = self.expired(s);
        let (staff, client) = (self.staff[s].name, self.clients[c].name);
        if !expired.is_empty() {
            self.say(Tone::Bad, format!("{staff} cannot be booked because their {} has expired. Renew it in Workforce compliance or choose someone else.", expired.join(" and ")));
            return;
        }
        self.visits
            .push(visit(c, s, SLOTS[slot], 2.0, Status::Scheduled));
        self.log(
            "Owner",
            format!("Booked {staff} with {client} at {}", SLOTS[slot]),
        );
        let over = self.clients[c].used + 2.0 > self.clients[c].auth;
        if over {
            self.say(
                Tone::Info,
                format!(
                    "Visit booked, but it takes {client} over their authorised hours. See Billing."
                ),
            );
        } else {
            self.say(Tone::Good, "Visit booked.".to_owned());
        }
    }

    pub fn share(&mut self, i: usize) {
        let p = &mut self.photos[i];
        p.shared = !p.shared;
        let (shared, label, name) = (p.shared, p.label, self.clients[p.client].name);
        self.log(
            "Owner",
            format!(
                "{} photo \"{label}\" with the family of {name}",
                if shared { "Shared" } else { "Stopped sharing" }
            ),
        );
    }

    pub fn set_consent(&mut self, which: usize, on: bool) {
        let c = &mut self.clients[self.sel];
        c.consent[which] = on;
        let name = c.name;
        self.log(
            "Owner",
            format!(
                "{} consent for {name}: {}",
                if on { "Recorded" } else { "Withdrew" },
                CONSENTS[which]
            ),
        );
    }

    pub fn renew(&mut self, s: usize, c: usize) {
        self.staff[s].certs[c].1 = 365;
        let (name, cert) = (self.staff[s].name, self.staff[s].certs[c].0);
        self.log("Owner", format!("Recorded renewed {cert} for {name}"));
    }

    pub fn approve(&mut self, key: &str, text: &str) {
        self.approved.push(key.to_owned());
        self.log("Owner", format!("Approved assistant draft: {text}"));
    }
}

/// A short stand-in for a signature, so the audit log reads like the real one.
pub fn stamp(e: &Entry) -> String {
    let mut h: u32 = 2_166_136_261;
    for b in e.at.bytes().chain(e.who.bytes()).chain(e.what.bytes()) {
        h = (h ^ u32::from(b)).wrapping_mul(16_777_619);
    }
    format!("{h:08x}")
}
