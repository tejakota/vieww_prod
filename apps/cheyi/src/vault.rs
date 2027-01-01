//! What cheyi knows, sealed on the phone.
//!
//! One file, `cheyi.sealed`, encrypted under a key made on this phone
//! (`apps/sealed`: AES-256-GCM) before it touches the disk. Vents are not in
//! here: there is no type for one, so there is nowhere to put one.

use std::path::{Path, PathBuf};

use sealed::Key;
use serde::{Deserialize, Serialize};

use crate::when::{self, Now, Repeat};

const FILE: &str = "cheyi.sealed";
const SEALED_AS: &str = "cheyi/vault/1";
/// How many sendings the ledger keeps one by one; the total is kept for ever.
const LEDGER: usize = 100;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Todo {
    pub what: String,
    pub day: i64,
    /// Minutes since midnight, if it has a time.
    #[serde(default)]
    pub minute: Option<i64>,
    #[serde(default)]
    pub repeat: Repeat,
    /// The day it was last finished.
    #[serde(default)]
    pub done: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Person {
    pub name: String,
    /// Day and month.
    #[serde(default)]
    pub birthday: Option<(u32, u32)>,
    #[serde(default)]
    pub phone: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Body {
    Todo(Todo),
    Person(Person),
    Note(String),
    /// Forgotten. Kept with nothing in it, so another phone forgets it too.
    Gone,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Record {
    pub id: String,
    /// When it last changed: of two copies the later one is kept.
    pub updated: u64,
    pub body: Body,
}

/// Choices, and the person's own keys to their own services. Never synced.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub left_handed: bool,
    /// Whose hand it is.
    pub build: crate::flesh::Build,
    /// Which of [`crate::flesh::TONES`]; the middle one until chosen.
    pub tone: Option<u8>,
    pub no_henna: bool,
    /// Hear with the phone's usual speech service, which may use a server,
    /// where there is none on the phone.
    pub usual_ears: bool,
    /// The hand that floats over other apps.
    pub floating: bool,
    /// Reminders say what they are about on the lock screen.
    pub words_on_lock: bool,
    pub qdrant_url: String,
    pub qdrant_key: String,
    /// Asking a language model, for what the phone cannot answer.
    pub ask_on: bool,
    pub ask_url: String,
    pub ask_key: String,
    pub ask_model: String,
}

impl Settings {
    /// How the hand looks.
    #[must_use]
    pub fn skin(&self) -> crate::flesh::Skin {
        use crate::flesh::{Build, Skin, TONES};
        let tone = TONES[usize::from(self.tone.unwrap_or(2)).min(TONES.len() - 1)];
        Skin { build: self.build, tone, henna: self.build == Build::Woman && !self.no_henna }
    }
}

/// One thing that left the phone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sent {
    pub at: u64,
    pub to: String,
    pub what: String,
    pub bytes: usize,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    records: Vec<Record>,
    settings: Settings,
    ledger: Vec<Sent>,
    total: u64,
}

pub struct Vault {
    kept: Kept,
    key: Key,
    dir: Option<PathBuf>,
}

impl std::fmt::Debug for Vault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Vault").field("records", &self.kept.records.len()).finish_non_exhaustive()
    }
}

impl Default for Vault {
    /// A vault kept nowhere: tests and pictures.
    fn default() -> Self {
        Self { kept: Kept::default(), key: Key::generate(), dir: None }
    }
}

impl Vault {
    /// The vault in `dir`, empty if there is none. One that will not open is
    /// moved aside, never written over.
    #[must_use]
    pub fn open(dir: &Path) -> Self {
        let Ok(key) = Key::load_or_create(dir) else { return Self::default() };
        let path = dir.join(FILE);
        let kept = match sealed::read(&key, &path, SEALED_AS).ok().and_then(|b| serde_json::from_slice(&b).ok()) {
            Some(kept) => kept,
            None => {
                if path.exists() {
                    let _ = std::fs::rename(&path, dir.join(format!("{FILE}.unopened-{}", Now::local().ms)));
                }
                Kept::default()
            }
        };
        Self { kept, key, dir: Some(dir.to_owned()) }
    }

    fn save(&self) {
        if let (Some(dir), Ok(plain)) = (&self.dir, serde_json::to_vec(&self.kept)) {
            let _ = sealed::write(&self.key, &dir.join(FILE), SEALED_AS, &plain);
        }
    }

    #[must_use]
    pub const fn key(&self) -> &Key {
        &self.key
    }

    /// Take over the key another phone wrote down. What is here is kept,
    /// sealed again under it.
    ///
    /// # Errors
    /// A sentence, if the code is not one or the disk refused.
    pub fn adopt(&mut self, code: &str) -> Result<(), String> {
        let key = Key::from_recovery_code(code).map_err(|e| e.to_string())?;
        if let Some(dir) = &self.dir {
            let next = dir.join("sealed.key.next");
            std::fs::write(&next, decode(&key)).map_err(|e| e.to_string())?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&next, std::fs::Permissions::from_mode(0o600)).map_err(|e| e.to_string())?;
            }
            std::fs::rename(&next, dir.join(sealed::KEY_FILE)).map_err(|e| e.to_string())?;
        }
        self.key = key;
        self.save();
        Ok(())
    }

    #[must_use]
    pub fn records(&self) -> &[Record] {
        &self.kept.records
    }

    #[must_use]
    pub const fn settings(&self) -> &Settings {
        &self.kept.settings
    }

    pub fn set(&mut self, change: impl FnOnce(&mut Settings)) {
        change(&mut self.kept.settings);
        self.save();
    }

    /// Add something; its id.
    pub fn add(&mut self, body: Body, now: Now) -> String {
        let id = Key::generate().owner();
        self.kept.records.push(Record { id: id.clone(), updated: now.ms, body });
        self.save();
        id
    }

    pub fn change(&mut self, id: &str, now: Now, change: impl FnOnce(&mut Body)) {
        if let Some(record) = self.kept.records.iter_mut().find(|r| r.id == id) {
            change(&mut record.body);
            // Never backwards, whatever the clock did.
            record.updated = now.ms.max(record.updated + 1);
            self.save();
        }
    }

    pub fn forget(&mut self, id: &str, now: Now) {
        self.change(id, now, |body| *body = Body::Gone);
    }

    /// Everything gone from this phone: file, key and all.
    pub fn erase(&mut self) {
        if let Some(dir) = &self.dir {
            let _ = std::fs::remove_file(dir.join(FILE));
            let _ = std::fs::remove_file(dir.join(sealed::KEY_FILE));
            self.key = Key::load_or_create(dir).unwrap_or_else(|_| Key::generate());
        } else {
            self.key = Key::generate();
        }
        self.kept = Kept::default();
    }

    /// Take in what another copy has, the later of each two winning. How many
    /// records changed here.
    pub fn merge(&mut self, theirs: Vec<Record>) -> usize {
        let mut changed = 0;
        for record in theirs {
            match self.kept.records.iter_mut().find(|r| r.id == record.id) {
                Some(mine) if mine.updated >= record.updated => continue,
                Some(mine) => *mine = record,
                None => self.kept.records.push(record),
            }
            changed += 1;
        }
        self.save();
        changed
    }

    #[must_use]
    pub fn ledger(&self) -> &[Sent] {
        &self.kept.ledger
    }

    /// Every byte that has ever left, however long the list.
    #[must_use]
    pub const fn total_sent(&self) -> u64 {
        self.kept.total
    }

    pub fn note_sent(&mut self, sent: Vec<Sent>) {
        for one in sent {
            self.kept.total += one.bytes as u64;
            self.kept.ledger.push(one);
        }
        let over = self.kept.ledger.len().saturating_sub(LEDGER);
        self.kept.ledger.drain(..over);
        self.save();
    }

    // ---- looking ---------------------------------------------------------

    fn todos(&self) -> impl Iterator<Item = (&str, &Todo)> {
        self.kept.records.iter().filter_map(|r| match &r.body {
            Body::Todo(t) => Some((r.id.as_str(), t)),
            _ => None,
        })
    }

    pub fn people(&self) -> impl Iterator<Item = (&str, &Person)> {
        self.kept.records.iter().filter_map(|r| match &r.body {
            Body::Person(p) => Some((r.id.as_str(), p)),
            _ => None,
        })
    }

    pub fn notes(&self) -> impl Iterator<Item = (&str, &str)> {
        self.kept.records.iter().filter_map(|r| match &r.body {
            Body::Note(n) => Some((r.id.as_str(), n.as_str())),
            _ => None,
        })
    }

    #[must_use]
    pub fn todo(&self, id: &str) -> Option<&Todo> {
        self.todos().find(|(i, _)| *i == id).map(|(_, t)| t)
    }

    /// Still to do on `day`, soonest first; on today, what is late as well.
    #[must_use]
    pub fn open_on(&self, day: i64, today: i64) -> Vec<(String, Todo)> {
        let mut found: Vec<_> = self
            .todos()
            .filter(|(_, t)| t.repeat != Repeat::Never || t.done.is_none())
            .filter(|(_, t)| t.day == day || (day == today && t.day < today))
            .map(|(id, t)| (id.to_owned(), t.clone()))
            .collect();
        found.sort_by_key(|(id, t)| (t.minute.is_none(), t.day, t.minute, id.clone()));
        found
    }

    /// How many were finished on `day`.
    #[must_use]
    pub fn done_on(&self, day: i64) -> usize {
        self.todos().filter(|(_, t)| t.done == Some(day)).count()
    }

    /// Finish it. One that repeats comes back on its next day.
    pub fn finish(&mut self, id: &str, now: Now) {
        self.change(id, now, |body| {
            if let Body::Todo(t) = body {
                t.done = Some(now.day);
                let step = match t.repeat {
                    Repeat::Never => return,
                    Repeat::Daily => 1,
                    Repeat::Weekly => 7,
                };
                while t.day <= now.day {
                    t.day += step;
                }
            }
        });
    }

    /// Everyone with a birthday, the next one first: `(id, person, days away)`.
    #[must_use]
    pub fn birthdays(&self, today: i64) -> Vec<(String, Person, i64)> {
        let mut found: Vec<_> = self
            .people()
            .filter_map(|(id, p)| {
                let (d, m) = p.birthday?;
                Some((id.to_owned(), p.clone(), when::next_yearly(d, m, today) - today))
            })
            .collect();
        found.sort_by(|a, b| (a.2, &a.1.name).cmp(&(b.2, &b.1.name)));
        found
    }

    #[must_use]
    pub fn person_named(&self, name: &str) -> Option<(String, Person)> {
        let name = name.trim().to_lowercase();
        self.people().find(|(_, p)| p.name.to_lowercase() == name).map(|(id, p)| (id.to_owned(), p.clone()))
    }
}

fn decode(key: &Key) -> Vec<u8> {
    use base64::Engine;
    base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(key.recovery_code()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn todo(what: &str, day: i64) -> Body {
        Body::Todo(Todo { what: what.into(), day, minute: None, repeat: Repeat::Never, done: None })
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("cheyi-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn what_is_kept_is_unreadable_on_disk_and_there_next_time() {
        let dir = scratch("disk");
        let now = Now::at(2026, 12, 31, 9, 0);
        let mut vault = Vault::open(&dir);
        vault.add(todo("call the oncologist", now.day), now);
        vault.set(|s| s.ask_key = "sk-very-secret".into());
        let raw = std::fs::read(dir.join(FILE)).unwrap();
        let raw = String::from_utf8_lossy(&raw);
        assert!(!raw.contains("oncologist") && !raw.contains("secret"));
        let again = Vault::open(&dir);
        assert_eq!(again.open_on(now.day, now.day)[0].1.what, "call the oncologist");
    }

    #[test]
    fn a_vault_that_will_not_open_is_set_aside_not_overwritten() {
        let dir = scratch("aside");
        let now = Now::at(2026, 12, 31, 9, 0);
        Vault::open(&dir).add(todo("x", now.day), now);
        std::fs::remove_file(dir.join(sealed::KEY_FILE)).unwrap();
        assert!(Vault::open(&dir).records().is_empty());
        let names: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        assert!(names.iter().any(|n| n.contains("unopened")), "{names:?}");
    }

    #[test]
    fn another_phones_key_reseals_what_is_here() {
        let dir = scratch("adopt");
        let now = Now::at(2026, 12, 31, 9, 0);
        let mut vault = Vault::open(&dir);
        vault.add(todo("mine", now.day), now);
        let other = Key::generate();
        vault.adopt(&other.recovery_code()).unwrap();
        assert!(vault.adopt("not a code").is_err());
        let again = Vault::open(&dir);
        assert_eq!(again.key(), &other);
        assert_eq!(again.records().len(), 1);
    }

    #[test]
    fn finishing_what_repeats_brings_it_back_tomorrow() {
        let now = Now::at(2026, 12, 31, 9, 0);
        let mut vault = Vault::default();
        let id = vault.add(
            Body::Todo(Todo { what: "water plants".into(), day: now.day - 3, minute: None, repeat: Repeat::Daily, done: None }),
            now,
        );
        assert_eq!(vault.open_on(now.day, now.day).len(), 1, "late is still today's");
        vault.finish(&id, now);
        assert!(vault.open_on(now.day, now.day).is_empty());
        assert_eq!(vault.done_on(now.day), 1);
        assert_eq!(vault.open_on(now.day + 1, now.day).len(), 1);
    }

    #[test]
    fn the_later_copy_wins_and_forgetting_leaves_nothing() {
        let now = Now::at(2026, 12, 31, 9, 0);
        let mut vault = Vault::default();
        let id = vault.add(todo("secret plan", now.day), now);
        let old = vault.records().to_vec();
        vault.forget(&id, now);
        assert_eq!(vault.merge(old), 0, "an old copy does not bring it back");
        assert!(!serde_json::to_string(vault.records()).unwrap().contains("secret plan"));
    }
}
