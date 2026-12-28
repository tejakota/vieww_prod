//! The twin's life: what it knows, who it is becoming, where it has been.
//!
//! Everything on screen comes from here, and everything here comes from the
//! person: what they said, what they corrected, what they dragged. There is
//! no server and no language model. The twin is a small set of rules over a
//! memory — it takes in what it is told, finds it again when asked, and
//! phrases itself the way it has been taught to — and it says "i don't know
//! that yet" when it doesn't, which is the honest version of a digital twin
//! that has only just met you.
//!
//! It is all in one JSON file in the app's private folder. Nothing is sent
//! anywhere. (CONCEPT §4's sealed envelopes begin when there is a server to
//! keep them from; a key kept beside the file it locks would be theatre.)

use std::path::{Path, PathBuf};

use vieww::foundation::json::Json;

/// The dimensions of a personality, in the order they are shown.
pub const TRAITS: [&str; 4] = ["curious", "gentle", "playful", "direct"];

/// How much of the conversation is kept.
const THREAD: usize = 400;
const MOMENTS: usize = 40;
const NOTES: usize = 2000;

#[derive(Debug, Clone, PartialEq)]
pub struct Trait {
    pub value: f32,
    /// Set by hand, rather than picked up from what was said.
    pub set: bool,
    /// How sure the twin is, 0..=1.
    pub sure: f32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    pub text: String,
    pub at: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub mine: bool,
    pub text: String,
    pub at: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Spot {
    Gate,
    Festival,
    Lanterns,
}

impl Spot {
    pub const ALL: [Self; 3] = [Self::Gate, Self::Festival, Self::Lanterns];

    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Gate => "the north gate",
            Self::Festival => "the festival",
            Self::Lanterns => "the lantern fields",
        }
    }

    /// Who lives there: a made-up resident, not another person's twin.
    #[must_use]
    pub const fn resident(self) -> Option<&'static str> {
        match self {
            Self::Gate => Some("kira"),
            Self::Festival => Some("juno"),
            Self::Lanterns => None,
        }
    }

    fn from_name(name: &str) -> Self {
        Self::ALL.into_iter().find(|s| s.name() == name).unwrap_or(Self::Gate)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Life {
    seed: [u8; 8],
    pub name: String,
    pub owner: Option<String>,
    pub traits: [Trait; 4],
    /// Newest last.
    pub notes: Vec<Note>,
    pub thread: Vec<Line>,
    /// Newest last.
    pub moments: Vec<Note>,
    pub corrections: Vec<Note>,
    pub spot: Spot,
    seen: u64,
    path: Option<PathBuf>,
    /// The key the life is sealed under when it is written. None for a life
    /// that is not kept: a test's, or a phone that could not make one.
    key: Option<sealed::Key>,
}

/// The name the life is sealed under.
const SEALED_AS: &str = "twin/life";

impl Life {
    #[must_use]
    pub fn new(seed: [u8; 8], now: u64) -> Self {
        Self {
            seed,
            name: "mara".into(),
            owner: None,
            traits: std::array::from_fn(|_| Trait { value: 0.5, set: false, sure: 0.2 }),
            notes: Vec::new(),
            thread: vec![Line {
                mine: false,
                text: "hello. i'm new here — i only know what you tell me.\nwhat should i call you?".into(),
                at: now,
            }],
            moments: vec![Note { text: "woke up on this phone".into(), at: now }],
            corrections: Vec::new(),
            spot: Spot::Gate,
            seen: now,
            path: None,
            key: None,
        }
    }

    /// The life kept in `dir`, or a new one that will be. Time passes for the
    /// twin while the app is closed; see [`Life::catch_up`].
    ///
    /// **Everything the twin knows is sealed before it is written**: what its
    /// person is called, every note, every line said to it, under a key made
    /// in `dir` the first time (`sealed`). It was plain, pretty-printed JSON
    /// until 2026-12-28; a life from before is read as it is and written
    /// back sealed, here, on the way in. A phone on which no key can be made
    /// keeps the twin for the session and writes nothing: it does not fall
    /// back to writing a person down in the clear.
    #[must_use]
    pub fn open(dir: &Path, now: u64) -> Self {
        let path = dir.join("life.json");
        let key = sealed::Key::load_or_create(dir).ok();
        let kept = key
            .as_ref()
            .and_then(|key| sealed::read(key, &path, SEALED_AS).ok())
            .and_then(|bytes| String::from_utf8(bytes).ok())
            .and_then(|text| Self::parse(&text));
        // A file that will not read is set aside, not written over: it is
        // somebody's twin.
        if kept.is_none() && key.is_some() && path.exists() {
            let _ = std::fs::rename(&path, dir.join("life.unread.json"));
        }
        let mut life = kept.unwrap_or_else(|| Self::new(fresh_seed(now), now));
        life.path = key.is_some().then_some(path);
        life.key = key;
        life.catch_up(now);
        life.save();
        life
    }

    /// Three bytes of who this is: shown, tapped out, and never the same on
    /// two phones.
    #[must_use]
    pub fn code(&self) -> String {
        self.seed[..3].iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(" ")
    }

    /// A number in `0..n` that belongs to this twin.
    #[must_use]
    pub fn mark(&self, n: usize) -> usize {
        usize::from(self.seed[3]) % n.max(1)
    }

    // ---- time ----------------------------------------------------------------

    /// What the twin did since it was last looked in on: one small thing
    /// every few hours, at most four, made of where it lives and what it
    /// has been told.
    pub fn catch_up(&mut self, now: u64) {
        const EVERY: u64 = 3 * 3600;
        let away = now.saturating_sub(self.seen);
        let count = (away / EVERY).min(4);
        for k in 0..count {
            let at = now - (count - k) * EVERY + EVERY / 2;
            let turn = usize::try_from(at / EVERY).unwrap_or(0) + usize::from(self.seed[4]);
            let what = match turn % 5 {
                0 => {
                    self.spot = Spot::ALL[turn % 3];
                    format!("walked to {}", self.spot.name())
                }
                1 => match self.spot.resident() {
                    Some(who) => format!("sat with {who} by {}", self.spot.name()),
                    None => format!("counted the lights at {}", self.spot.name()),
                },
                2 => "watered the fern".into(),
                3 if !self.notes.is_empty() => {
                    let note = &self.notes[turn % self.notes.len()].text;
                    format!("thought about how {}", shorten(note, 60))
                }
                _ => "watched the lamps come on".into(),
            };
            self.moment(what, at);
        }
        if away >= 8 * 3600 {
            let hello = match &self.owner {
                Some(owner) => format!("welcome back, {owner}."),
                None => "welcome back.".into(),
            };
            let did = self.moments.last().map_or(String::new(), |m| format!("\nwhile you were away i {}.", m.text));
            self.line(false, format!("{hello}{did}"), now);
        }
        self.seen = self.seen.max(now);
    }

    fn moment(&mut self, text: String, at: u64) {
        self.moments.push(Note { text, at });
        let extra = self.moments.len().saturating_sub(MOMENTS);
        self.moments.drain(..extra);
    }

    /// Move somewhere else in the world.
    pub fn go(&mut self, spot: Spot, now: u64) {
        if self.spot != spot {
            self.spot = spot;
            self.moment(format!("walked to {}", spot.name()), now);
            self.save();
        }
    }

    /// The twin meets whoever lives here; what they say to it. Remembered at
    /// most once an hour, however often it is walked into them.
    pub fn meet(&mut self, now: u64) -> Option<String> {
        let who = self.spot.resident()?;
        let text = format!("talked with {who} at {}", self.spot.name());
        if !self.moments.iter().any(|m| m.text == text && now.saturating_sub(m.at) < 3600) {
            self.moment(text, now);
            self.save();
        }
        let lines = match who {
            "kira" => ["the gate hums when it's cold.", "you again! good.", "your person taught you well."],
            _ => ["the drums start at dusk.", "try the plum cakes.", "you walk like you're thinking."],
        };
        Some(lines[self.moments.len() % lines.len()].to_string())
    }

    /// What is on the twin's mind: a line for the room.
    #[must_use]
    pub fn thought(&self) -> String {
        match self.notes.last() {
            Some(note) => format!("i was thinking… {}.", shorten(&note.text, 48)),
            None => "teach me something?".into(),
        }
    }

    // ---- teaching ------------------------------------------------------------

    pub fn set_trait(&mut self, index: usize, value: f32) {
        if let Some(t) = self.traits.get_mut(index) {
            *t = Trait { value: value.clamp(0.0, 1.0), set: true, sure: 1.0 };
        }
    }

    pub fn forget(&mut self, index: usize) {
        if index < self.notes.len() {
            self.notes.remove(index);
            self.save();
        }
    }

    /// Notes taken in the last day.
    #[must_use]
    pub fn fresh(&self, now: u64) -> usize {
        self.notes.iter().filter(|n| now.saturating_sub(n.at) < 86_400).count()
    }

    fn learn(&mut self, text: String, now: u64) -> bool {
        if let Some(known) = self.notes.iter().position(|n| n.text == text) {
            // Told again: it matters. It moves to the front of the mind.
            let mut note = self.notes.remove(known);
            note.at = now;
            self.notes.push(note);
            return false;
        }
        self.notes.push(Note { text, at: now });
        let extra = self.notes.len().saturating_sub(NOTES);
        self.notes.drain(..extra);
        true
    }

    // ---- talking -------------------------------------------------------------

    fn line(&mut self, mine: bool, text: String, at: u64) {
        self.thread.push(Line { mine, text, at });
        let extra = self.thread.len().saturating_sub(THREAD);
        self.thread.drain(..extra);
    }

    /// The person says something. Returns the twin's answer, which is *not*
    /// in the thread yet: [`Life::answer`] puts it there when it is spoken.
    pub fn hear(&mut self, said: &str, now: u64) -> String {
        let said = said.trim();
        self.line(true, said.to_string(), now);
        let reply = self.reply(said, now);
        self.save();
        reply
    }

    pub fn answer(&mut self, reply: String, now: u64) {
        self.line(false, reply, now);
        self.save();
    }

    fn reply(&mut self, said: &str, now: u64) -> String {
        let low = said.to_lowercase().replace('’', "'");
        let low = low.trim().trim_end_matches(['.', '!', ' ']).to_string();
        let words: Vec<&str> = low
            .split(|c: char| !(c.is_alphanumeric() || c == '\''))
            .filter(|w| !w.is_empty())
            .collect();
        if words.is_empty() {
            return "…".into();
        }
        if let Some(reply) = self.names(said, &low, now) {
            return reply;
        }
        if let Some(reply) = self.corrected(&low, &words, now) {
            return reply;
        }
        let question = low.ends_with('?')
            || matches!(
                words[0],
                "what" | "who" | "where" | "when" | "why" | "how" | "which" | "do" | "does" | "did"
                    | "are" | "is" | "can" | "could" | "will" | "tell" | "what's" | "who's" | "where's"
            );
        if question {
            return self.asked(&low, &words, now);
        }
        if words.len() <= 4 {
            if matches!(words[0], "hi" | "hello" | "hey" | "morning" | "evening")
                || low.starts_with("good morning")
                || low.starts_with("good evening")
            {
                return match &self.owner {
                    Some(owner) => format!("hello, {owner}."),
                    None => "hello. what should i call you?".into(),
                };
            }
            if words.iter().any(|w| matches!(*w, "thanks" | "thank" | "good" | "nice" | "lovely" | "great")) {
                // Praise: whatever it was being, it is a little surer of it.
                for t in self.traits.iter_mut().filter(|t| !t.set) {
                    t.value = (t.value + (t.value - 0.5) * 0.1).clamp(0.0, 1.0);
                    t.sure = (t.sure + 0.05).min(0.9);
                }
                return "that's good to hear.".into();
            }
            if matches!(low.as_str(), "yes" | "no" | "ok" | "okay" | "sure" | "maybe" | "i see" | "i don't know") {
                return "all right.".into();
            }
        }
        // A bare name, when the last thing it asked was for one.
        if self.owner.is_none() && words.len() == 1 && self.thread.len() <= 4 {
            return self.names(&format!("call me {said}"), &format!("call me {low}"), now).unwrap_or_default();
        }
        let told = low.strip_prefix("remember that ").or_else(|| low.strip_prefix("remember "));
        let note = flip(told.unwrap_or(&low));
        let new = self.learn(note.clone(), now);
        self.styled(if new { format!("noted: {note}.") } else { format!("you told me — {note}.") }, &note)
    }

    fn names(&mut self, said: &str, low: &str, now: u64) -> Option<String> {
        // The name as typed, so "Teja" is not remembered as "teja".
        let after = |prefix: &str| {
            low.strip_prefix(prefix).map(|rest| {
                let typed = said.trim().trim_end_matches(['.', '!', ' ']);
                let typed: String =
                    typed.chars().skip(typed.chars().count().saturating_sub(rest.chars().count())).collect();
                shorten(typed.trim(), 24)
            })
        };
        for prefix in ["my name is ", "my name's ", "call me ", "i'm called ", "i am called "] {
            if let Some(name) = after(prefix).filter(|n| !n.is_empty()) {
                self.learn(format!("you are called {name}"), now);
                self.owner = Some(name.clone());
                return Some(format!("{name}. i'll remember that."));
            }
        }
        for prefix in ["your name is ", "i'll call you ", "i will call you ", "you are called "] {
            if let Some(name) = after(prefix).filter(|n| !n.is_empty()) {
                self.moment(format!("was named {name}"), now);
                self.name.clone_from(&name);
                return Some(format!("{name}. i like it."));
            }
        }
        None
    }

    fn corrected(&mut self, low: &str, words: &[&str], now: u64) -> Option<String> {
        let more = words.iter().any(|w| matches!(*w, "more" | "be"));
        let less = words.iter().any(|w| matches!(*w, "less" | "don't" | "not" | "stop"));
        let (index, up) = words.iter().find_map(|w| {
            Some(match *w {
                "curious" | "inquisitive" => (0, !less),
                "gentle" | "kind" | "soft" => (1, !less),
                "gentler" | "kinder" | "softer" | "warmer" => (1, true),
                "playful" | "funny" | "silly" => (2, !less),
                "funnier" | "sillier" => (2, true),
                // Formal is the far end of playful.
                "formal" | "serious" => (2, less),
                "direct" | "brief" | "blunt" | "short" => (3, !less),
                "shorter" | "briefer" => (3, true),
                "longer" | "chattier" => (3, false),
                _ => return None,
            })
        })?;
        let comparative = words.iter().any(|w| w.ends_with("er") && w.len() > 5);
        if !(more || less || comparative) || words.len() > 9 || low.ends_with('?') || words[0] == "i" || words[0] == "my" {
            return None;
        }
        let t = &mut self.traits[index];
        let step = if up { 0.18 } else { -0.18 };
        t.value = (t.value + step).clamp(0.0, 1.0);
        t.sure = (t.sure + 0.25).min(1.0);
        self.corrections.push(Note { text: low.to_string(), at: now });
        let extra = self.corrections.len().saturating_sub(MOMENTS);
        self.corrections.drain(..extra);
        let way = if up { "more" } else { "less" };
        Some(format!("all right — {way} {}.", TRAITS[index]))
    }

    fn asked(&mut self, low: &str, words: &[&str], now: u64) -> String {
        let has = |w: &str| words.contains(&w);
        if has("name") && has("my") || low.starts_with("who am i") {
            return match &self.owner {
                Some(owner) => format!("you're {owner}."),
                None => "you haven't told me. what should i call you?".into(),
            };
        }
        if has("your") && has("name") || low.starts_with("who are you") || low.starts_with("what are you") {
            return format!("i'm {}, your twin. i live on this phone, and i know what you teach me.", self.name);
        }
        if low.starts_with("where are you") {
            return format!("at {}.", self.spot.name());
        }
        if low.starts_with("how are you") {
            let (index, _) = self
                .traits
                .iter()
                .enumerate()
                .max_by(|a, b| a.1.value.total_cmp(&b.1.value))
                .unwrap_or((0, &self.traits[0]));
            return ["full of questions.", "quiet, in a good way.", "light on my feet.", "fine."][index].into();
        }
        if (has("did") || has("doing") || has("been")) && has("you") && !has("learn") && !has("i") {
            let did: Vec<&str> = self.moments.iter().rev().take(3).map(|m| m.text.as_str()).collect();
            return format!("i {}.", did.join(", then before that "));
        }
        if has("learn") || has("learned") {
            let fresh: Vec<&str> = self
                .notes
                .iter()
                .rev()
                .filter(|n| now.saturating_sub(n.at) < 86_400)
                .take(3)
                .map(|n| n.text.as_str())
                .collect();
            return if fresh.is_empty() {
                "nothing new today. teach me something?".into()
            } else {
                format!("that {}.", fresh.join(", and that "))
            };
        }
        if (has("know") || has("remember")) && (has("me") || words.len() <= 5) {
            return match self.notes.len() {
                0 => "nothing yet. tell me about you.".into(),
                n => {
                    let some: Vec<&str> = self.notes.iter().rev().take(3).map(|n| n.text.as_str()).collect();
                    let rest = if n > 3 { format!(" and {} more things", n - 3) } else { String::new() };
                    format!("{}{rest}.", some.join(". "))
                }
            };
        }
        match self.recall(&flip(low)) {
            Some(note) => format!("you told me — {note}."),
            None => "i don't know that yet. tell me, and i will.".into(),
        }
    }

    /// The note that shares the most with a question; the newest of equals.
    #[must_use]
    pub fn recall(&self, question: &str) -> Option<String> {
        let wanted = content(question);
        self.notes
            .iter()
            .filter_map(|note| {
                let has = content(&note.text);
                let score = wanted.iter().filter(|w| has.contains(w)).count();
                (score > 0).then_some((score, note))
            })
            .max_by_key(|(score, note)| (*score, note.at))
            .map(|(_, note)| note.text.clone())
    }

    /// Say it the way it has been taught to.
    fn styled(&self, plain: String, about: &str) -> String {
        let [curious, gentle, playful, direct] = [0, 1, 2, 3].map(|i| self.traits[i].value);
        if direct > 0.7 {
            return plain;
        }
        let mut out = plain;
        if gentle > 0.6 {
            out = format!("thank you for telling me. {out}");
        }
        if playful > 0.6 {
            out.push_str(["\n(i did a small spin.)", "\n(the fern heard it too.)"][self.notes.len() % 2]);
        }
        if curious > 0.45 {
            if let Some(word) = content(about).pop() {
                let ask = [
                    format!("\nwhat is it about {word}?"),
                    format!("\ntell me a little more about {word}?"),
                    "\nwill you tell me more?".to_string(),
                ];
                out.push_str(&ask[self.notes.len() % ask.len()]);
            }
        }
        out
    }

    // ---- keeping -------------------------------------------------------------

    pub fn save(&self) {
        let Some(path) = &self.path else { return };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        // Written beside and moved over, so a phone that dies mid-write
        // still has the last whole life.
        let Some(key) = &self.key else { return };
        let _ = sealed::write(key, path, SEALED_AS, self.to_json().pretty().as_bytes());
    }

    fn to_json(&self) -> Json {
        #[allow(clippy::cast_precision_loss)]
        let num = |n: u64| Json::Number(n as f64);
        let notes = |list: &[Note]| {
            Json::Array(
                list.iter()
                    .map(|n| Json::object([("text", Json::String(n.text.clone())), ("at", num(n.at))]))
                    .collect(),
            )
        };
        Json::object([
            ("version", num(1)),
            ("seed", Json::numbers(self.seed.iter().map(|b| f64::from(*b)))),
            ("name", Json::String(self.name.clone())),
            ("owner", self.owner.clone().map_or(Json::Null, Json::String)),
            (
                "traits",
                Json::Array(
                    self.traits
                        .iter()
                        .map(|t| {
                            Json::object([
                                ("value", Json::Number(f64::from(t.value))),
                                ("set", Json::Bool(t.set)),
                                ("sure", Json::Number(f64::from(t.sure))),
                            ])
                        })
                        .collect(),
                ),
            ),
            ("notes", notes(&self.notes)),
            ("moments", notes(&self.moments)),
            ("corrections", notes(&self.corrections)),
            (
                "thread",
                Json::Array(
                    self.thread
                        .iter()
                        .map(|l| {
                            Json::object([
                                ("mine", Json::Bool(l.mine)),
                                ("text", Json::String(l.text.clone())),
                                ("at", num(l.at)),
                            ])
                        })
                        .collect(),
                ),
            ),
            ("spot", Json::String(self.spot.name().into())),
            ("seen", num(self.seen)),
        ])
    }

    fn parse(text: &str) -> Option<Self> {
        let json = Json::parse(text).ok()?;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let at = |v: &Json, key: &str| v.get(key).and_then(Json::as_f64).map(|n| n.max(0.0) as u64);
        let string = |v: &Json, key: &str| v.get(key).and_then(Json::as_str).map(str::to_string);
        let list = |key: &str| -> Option<Vec<Json>> { Some(json.get(key)?.as_array()?.to_vec()) };
        let notes = |key: &str| -> Option<Vec<Note>> {
            list(key)?.iter().map(|n| Some(Note { text: string(n, "text")?, at: at(n, "at")? })).collect()
        };
        let seed: Vec<u8> =
            list("seed")?.iter().filter_map(|v| v.as_usize().and_then(|n| u8::try_from(n).ok())).collect();
        let traits: Vec<Trait> = list("traits")?
            .iter()
            .map(|t| {
                Some(Trait {
                    value: t.get("value")?.as_f32()?.clamp(0.0, 1.0),
                    set: t.get("set")?.as_bool()?,
                    sure: t.get("sure")?.as_f32()?.clamp(0.0, 1.0),
                })
            })
            .collect::<Option<_>>()?;
        Some(Self {
            seed: seed.try_into().ok()?,
            name: string(&json, "name")?,
            owner: string(&json, "owner"),
            traits: traits.try_into().ok()?,
            notes: notes("notes")?,
            moments: notes("moments")?,
            corrections: notes("corrections")?,
            thread: list("thread")?
                .iter()
                .map(|l| Some(Line { mine: l.get("mine")?.as_bool()?, text: string(l, "text")?, at: at(l, "at")? }))
                .collect::<Option<_>>()?,
            spot: Spot::from_name(&string(&json, "spot")?),
            seen: at(&json, "seen")?,
            path: None,
            key: None,
        })
    }
}

/// Seconds since the epoch.
#[must_use]
pub fn wall_clock() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// "just now", "12 min ago", "yesterday" — no time zone needed.
#[must_use]
pub fn ago(at: u64, now: u64) -> String {
    match now.saturating_sub(at) {
        0..=59 => "just now".into(),
        s @ 60..=3599 => format!("{} min ago", s / 60),
        s @ 3600..=86_399 => format!("{} h ago", s / 3600),
        86_400..=172_799 => "yesterday".into(),
        s => format!("{} days ago", s / 86_400),
    }
}

/// Eight bytes from the operating system; the clock where it has none to give.
fn fresh_seed(now: u64) -> [u8; 8] {
    use std::hash::{BuildHasher as _, Hasher as _};
    // `RandomState` is seeded by the OS once per process — a source of
    // randomness the standard library has on every platform.
    let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
    hasher.write_u64(now);
    hasher.finish().to_le_bytes()
}

fn shorten(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        text.to_string()
    } else {
        text.chars().take(max - 1).collect::<String>().trim_end().to_string() + "…"
    }
}

/// First person → second: what was said, from the twin's side.
fn flip(text: &str) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    let mut out: Vec<String> = Vec::with_capacity(words.len());
    for (i, word) in words.iter().enumerate() {
        let bare = word.trim_end_matches([',', '?', ';']);
        let tail = &word[bare.len()..];
        let turned = match bare {
            "i" | "me" => "you",
            "i'm" => "you're",
            "i've" => "you've",
            "i'll" => "you'll",
            "i'd" => "you'd",
            "my" => "your",
            "mine" => "yours",
            "myself" => "yourself",
            "am" => "are",
            "was" if i > 0 && words[i - 1] == "i" => "were",
            "your" => "my",
            "yourself" => "myself",
            "you" => "me",
            other => other,
        };
        out.push(format!("{turned}{tail}"));
    }
    out.join(" ")
}

/// The words that carry the meaning, with their endings trimmed so "likes",
/// "liked" and "liking" meet.
fn content(text: &str) -> Vec<String> {
    const SMALL: [&str; 63] = [
        "a", "an", "the", "is", "are", "am", "was", "were", "be", "been", "do", "does", "did", "i", "me", "my",
        "you", "your", "you're", "you've", "he", "she", "it", "its", "we", "they", "them", "and", "or", "but", "of",
        "to", "in", "on", "at", "for", "with", "from", "about", "that", "this", "what", "who", "where", "when",
        "why", "how", "which", "tell", "know", "remember", "have", "has", "had", "so", "very", "really", "more",
        "not", "can", "will", "there", "as",
    ];
    text.to_lowercase()
        .split(|c: char| !(c.is_alphanumeric() || c == '\''))
        .filter(|w| w.chars().count() > 1 && !SMALL.contains(w))
        .map(|w| {
            let stem = w
                .strip_suffix("'s")
                .or_else(|| w.strip_suffix("ing"))
                .or_else(|| w.strip_suffix("ies"))
                .or_else(|| w.strip_suffix("ed"))
                .or_else(|| w.strip_suffix('s'))
                .unwrap_or(w);
            if stem.chars().count() >= 3 { stem.to_string() } else { w.to_string() }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: u64 = 1_800_000_000;

    fn life() -> Life {
        Life::new([0xa1, 0x7f, 0x3c, 1, 2, 3, 4, 5], NOW)
    }

    fn say(life: &mut Life, text: &str) -> String {
        let reply = life.hear(text, NOW);
        life.answer(reply.clone(), NOW);
        reply
    }

    #[test]
    fn what_it_is_told_it_can_be_asked() {
        let mut l = life();
        say(&mut l, "My sister lives in Pune.");
        say(&mut l, "I love filter coffee");
        say(&mut l, "remember that the keys are under the blue pot");
        assert!(say(&mut l, "where does my sister live?").contains("your sister lives in pune"));
        assert!(say(&mut l, "where are the keys?").contains("under the blue pot"));
        assert!(say(&mut l, "do i like coffee?").contains("you love filter coffee"));
        assert_eq!(l.notes.len(), 3, "questions are not facts");
    }

    #[test]
    fn it_says_when_it_does_not_know() {
        let mut l = life();
        assert!(say(&mut l, "what's my favourite film?").contains("don't know"));
        assert!(say(&mut l, "what do you know about me?").contains("nothing yet"));
    }

    #[test]
    fn it_learns_names_as_they_are_written() {
        let mut l = life();
        assert_eq!(say(&mut l, "Teja"), "Teja. i'll remember that.");
        assert_eq!(l.owner.as_deref(), Some("Teja"));
        assert_eq!(say(&mut l, "what's my name?"), "you're Teja.");
        say(&mut l, "I'll call you Nila");
        assert_eq!(l.name, "Nila");
        assert!(say(&mut l, "who are you?").contains("Nila"));
        assert_eq!(say(&mut l, "hello"), "hello, Teja.");
    }

    #[test]
    fn a_correction_moves_the_trait_it_names_and_changes_how_it_speaks() {
        let mut l = life();
        for _ in 0..2 {
            assert_eq!(say(&mut l, "be more playful"), "all right — more playful.");
        }
        assert!(l.traits[2].value > 0.8);
        assert!(say(&mut l, "i planted a fig tree").contains('('));
        say(&mut l, "less formal please");
        assert!(l.traits[2].value > 0.95, "less formal is more playful");
        for _ in 0..2 {
            say(&mut l, "shorter answers");
        }
        assert_eq!(say(&mut l, "i planted a mango tree"), "noted: you planted a mango tree.");
        assert_eq!(l.corrections.len(), 5);
        // Talking about somebody is not a correction.
        say(&mut l, "my brother is more playful");
        assert_eq!(l.corrections.len(), 5);
    }

    #[test]
    fn it_lives_while_nobody_is_watching_but_not_for_ever() {
        let mut l = life();
        let before = l.moments.len();
        l.catch_up(NOW + 600);
        assert_eq!(l.moments.len(), before, "ten minutes is nothing");
        l.catch_up(NOW + 600 + 40 * 3600);
        assert_eq!(l.moments.len(), before + 4);
        assert!(l.moments.windows(2).all(|m| m[0].at <= m[1].at), "in order");
        assert!(l.moments.iter().all(|m| m.at <= NOW + 600 + 40 * 3600), "none in the future");
        assert!(l.thread.last().unwrap().text.starts_with("welcome back"));
    }

    #[test]
    fn a_life_is_still_there_next_time_and_a_broken_file_is_kept() {
        let dir = std::env::temp_dir().join(format!("twin-life-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut l = Life::open(&dir, NOW);
        say(&mut l, "i like \"quotes\", tabs\tand 日本");
        l.set_trait(1, 0.9);
        l.go(Spot::Festival, NOW);
        let back = Life::open(&dir, NOW);
        assert_eq!(back, l);

        std::fs::write(dir.join("life.json"), "{ half a li").unwrap();
        let fresh = Life::open(&dir, NOW);
        assert!(fresh.notes.is_empty());
        assert!(dir.join("life.unread.json").exists(), "the old file is set aside, not lost");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn what_the_twin_knows_is_not_readable_on_the_disk_and_an_old_life_is_sealed() {
        let dir = std::env::temp_dir().join(format!("twin-sealed-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut l = Life::open(&dir, NOW);
        say(&mut l, "i am afraid of the interview on friday");
        let on_disk = std::fs::read(dir.join("life.json")).unwrap();
        assert!(sealed::is_sealed(&on_disk));
        assert!(!String::from_utf8_lossy(&on_disk).contains("interview"));
        assert_eq!(Life::open(&dir, NOW), l);

        // A life from before the key: plain JSON. It is read, and what is
        // written back is sealed.
        let plain = l.to_json().pretty();
        std::fs::write(dir.join("life.json"), &plain).unwrap();
        assert!(plain.contains("interview"));
        let back = Life::open(&dir, NOW);
        assert_eq!(back, l);
        assert!(sealed::is_sealed(&std::fs::read(dir.join("life.json")).unwrap()));

        // Without the key the file says nothing: another phone's key reads a
        // new twin, and the sealed one is set aside, not written over.
        std::fs::remove_file(dir.join(sealed::KEY_FILE)).unwrap();
        let stranger = Life::open(&dir, NOW);
        assert!(stranger.notes.is_empty());
        assert!(dir.join("life.unread.json").exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn two_twins_are_not_the_same_twin() {
        assert_ne!(fresh_seed(NOW), fresh_seed(NOW));
        assert_eq!(life().code(), "a1 7f 3c");
    }

    #[test]
    fn forgetting_forgets() {
        let mut l = life();
        say(&mut l, "i like rain");
        l.forget(0);
        assert!(say(&mut l, "do i like rain?").contains("don't know"));
        l.forget(99);
    }

    #[test]
    fn anything_at_all_can_be_typed() {
        let mut l = life();
        for odd in ["", "   ", "?", "🌸🌸", "i", "remember", "my name is", "MORE", "…", &"x ".repeat(3000)] {
            say(&mut l, odd);
        }
    }
}
