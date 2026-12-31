//! cheyi: a private assistant that is a hand. చేయి is Telugu for "hand", and
//! for "do it".
//!
//! It is a voice assistant with one screen. Touch the hand and talk; it
//! answers aloud and with a gesture.
//!
//! # The three ideas
//!
//! * **The day is on one hand.** A raised finger is a thing to do; say "done
//!   with two" and it folds. ([`hand`])
//! * **It is there when somebody lets it out.** It listens, comforts and
//!   keeps nothing; shake the phone, or say "let it go", and the hand opens.
//!   ([`comfort`])
//! * **It says what it sent.** Everything is worked out on the phone
//!   ([`brain`]) and sealed on it ([`vault`]). The one module that can use
//!   the network ([`cloud`]) is off until switched on, and every byte it
//!   sends is on a list the person can read. Speech is turned into words, and
//!   words into speech, on the phone or not at all.
//!
//! # How it moves
//!
//! On `vieww_ui_kit`'s `flow` and `sense`, as every app here: springs that
//! keep a finger's speed, sheets that are thrown away, haptics, the
//! accelerometer; reduced motion honoured; no frames at rest.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use vieww::element::{Runtime, ScrollController, Signal};
use vieww::foundation::mobile::HapticPattern;
use vieww::foundation::task::{NoWaker, Task, Threads};
use vieww::foundation::{Color, Size};
use vieww::prelude::*;
use vieww::{ScrollPhysics, Ticker};
use vieww_ui_kit::sense::{buzz, Tilt};

pub mod brain;
pub mod cloud;
pub mod comfort;
pub mod flesh;
pub mod hand;
pub mod phone;
#[doc(hidden)]
pub mod pretend;
mod screens;
pub mod splash;
pub mod vault;
pub mod when;

use brain::{Offer, Reply};
use hand::{Gesture, Hand, Pose};
use phone::{Alarm, Phone};
use vault::{Body, Todo, Vault};
use when::{Now, Repeat};

/// The size it is drawn for first; it is laid out for whatever it gets.
pub const SURFACE: Size = Size { width: 390.0, height: 844.0 };

// ---- colours: light purple, and deep violet to write on it with ---------------

pub const GROUND: Color = Color::rgb(0xDD, 0xD0, 0xFB);
/// What lies on the ground: cards, sheets, places to type.
pub const PANEL: Color = Color::rgb(0xF5, 0xF0, 0xFF);
pub const EDGE: Color = Color::rgb(0xBF, 0xAB, 0xF0);
/// What is to be pressed, and what matters.
pub const VIOLET: Color = Color::rgb(0x5B, 0x2F, 0xC2);
/// Written on [`VIOLET`] and [`ALTA`].
pub const WHITE: Color = Color::WHITE;
pub const ALTA: Color = Color::rgb(0xC4, 0x1B, 0x48);
/// What was heard, and what is late.
pub const ROSE: Color = Color::rgb(0x9C, 0x17, 0x57);
pub const INK: Color = Color::rgb(0x28, 0x14, 0x52);
pub const MUTED: Color = Color::rgb(0x57, 0x47, 0x80);

/// Whether things move on their own: not on a low tier, nor where less motion
/// was asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Motion {
    Ambient,
    Still,
}

pub(crate) fn count(n: usize, of: &str) -> String {
    format!("{n} {of}{}", if n == 1 { "" } else { "s" })
}

// ---- state --------------------------------------------------------------------

/// What can lie over the home screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Over {
    Settings,
    /// One thing to do, by id.
    Item(String),
    /// Everything there is today, where there is no room for it.
    All,
    /// The wishes for somebody, by id.
    Wish(String),
    /// A question about to be sent, as it would be sent.
    Ask(cloud::Masked),
}

/// What is typed into settings, until it is kept.
#[derive(Debug, Clone)]
pub(crate) struct Fields {
    pub qdrant_url: Signal<TextEditingValue>,
    pub qdrant_key: Signal<TextEditingValue>,
    pub ask_url: Signal<TextEditingValue>,
    pub ask_key: Signal<TextEditingValue>,
    pub ask_model: Signal<TextEditingValue>,
    pub code: Signal<TextEditingValue>,
}

/// Whose turn it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ear {
    Quiet,
    Listening,
    Speaking,
}

/// Something being waited for: asked again until it says it is over.
type Job = Box<dyn FnMut(&Rc<App>) -> bool>;

pub struct App {
    vault: RefCell<Vault>,
    /// Bumped when the vault changes: what shows it reads this.
    rev: Signal<u64>,
    /// Where a conversation has got to.
    pub ear: Signal<Ear>,
    pub over: Signal<Option<Over>>,
    closing: Signal<bool>,
    /// The last answer, until the next.
    pub says: Signal<Option<Reply>>,
    pub draft: Signal<TextEditingValue>,
    /// What was just heard, shown while it is being answered.
    pub heard: Signal<String>,
    /// Somebody letting it out. Here, and nowhere else.
    talk: RefCell<Option<comfort::Talk>>,
    pub venting: Signal<bool>,
    /// Whether this phone can turn speech into words by itself.
    pub voice: Cell<bool>,
    /// It has a service that can hear with a server's help: the person has to
    /// say yes to it.
    pub outside: Cell<bool>,
    /// Words on their way out of the hand.
    flown: Signal<Vec<String>>,
    flight: Signal<f32>,
    flying: Rc<RefCell<Flight>>,
    hand: Rc<RefCell<Hand>>,
    /// A word to go with a gesture that needs no answer: Hi, Bye.
    pub cheer: Signal<Option<&'static str>>,
    /// Bumped by every one, so an old one does not end a new one.
    cheers: Cell<u32>,
    /// Waving goodbye, and gone when that is done.
    pub leaving: Signal<bool>,
    #[doc(hidden)]
    pub pose: Signal<Pose>,
    pub studio: Rc<RefCell<hand::Studio>>,
    /// The one in settings.
    preview: Rc<RefCell<hand::Studio>>,
    /// The row being pulled sideways, and how far.
    pull: Signal<(String, f32)>,
    /// Which wish is showing.
    wish: Signal<usize>,
    /// The copy or a question is on its way.
    busy: Signal<bool>,
    /// The last word from the cloud, for settings.
    news: Signal<String>,
    erasing: Signal<bool>,
    showing_code: Signal<bool>,
    /// The part of the settings about where the copy is kept, unfolded.
    pub backup: Signal<bool>,
    pub(crate) fields: Fields,
    scrolls: [ScrollController; 5],
    pub tilt: Tilt,
    /// What keeps the hand from trembling.
    pub steady: Rc<RefCell<hand::Steady>>,
    /// The hand in every skin tone, small, to choose from.
    small: RefCell<Vec<(Small, vieww::foundation::Image)>>,
    /// Those still to be drawn, and a look again when some have been.
    small_next: RefCell<Vec<Small>>,
    small_seen: Signal<u32>,
    /// Turned by hand, where there is no sensor to do it: a recording.
    #[doc(hidden)]
    pub sway: Signal<(f32, f32)>,
    jobs: Rc<RefCell<Vec<Job>>>,
    waiting: RefCell<Option<Rc<RefCell<Waiting>>>>,
    live: bool,
    phone: Rc<dyn Phone>,
    wire: Arc<dyn cloud::Wire>,
    clock: Rc<dyn Fn() -> Now>,
    pub motion: Motion,
    }

impl std::fmt::Debug for App {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("App").field("ear", &self.ear.peek()).finish_non_exhaustive()
    }
}

/// A small hand to choose: what it does, whose it is, which one, how large.
type Small = (Gesture, flesh::Skin, bool, usize);

impl App {
    /// The picture of `small`, or `None` until its turn has come: a few are
    /// drawn at a time, so a screen full of them does not hold up the slide
    /// it arrives on.
    pub(crate) fn small_hand(&self, small: Small) -> Option<vieww::foundation::Image> {
        let _ = self.small_seen.get();
        if let Some((_, image)) = self.small.borrow().iter().find(|(had, _)| *had == small) {
            return Some(image.clone());
        }
        if !self.live {
            let image = hand::picture(Pose::of(small.0), small.3, small.2, &small.1);
            self.small.borrow_mut().push((small, image.clone()));
            return Some(image);
        }
        let mut next = self.small_next.borrow_mut();
        let idle = next.is_empty();
        if !next.contains(&small) {
            next.push(small);
        }
        drop(next);
        if idle {
            let mut drawing: Option<Task<Vec<(Small, vieww::foundation::Image)>, ()>> = None;
            self.jobs.borrow_mut().push(Box::new(move |app: &Rc<App>| {
                if let Some(task) = &mut drawing {
                    task.poll();
                    if task.is_pending() {
                        return false;
                    }
                    let mut kept = app.small.borrow_mut();
                    // As many as two hands in every tone and gesture take.
                    if kept.len() > 120 {
                        kept.clear();
                    }
                    kept.extend(task.value().ready().cloned().unwrap_or_default());
                    drop(kept);
                    drawing = None;
                    app.small_seen.update(|n| *n += 1);
                    if app.small_next.borrow().is_empty() {
                        return true;
                    }
                }
                let these: Vec<Small> = {
                    let mut next = app.small_next.borrow_mut();
                    let n = next.len().min(8);
                    next.drain(..n).collect()
                };
                drawing = Some(Task::spawn(&Threads, Arc::new(NoWaker), move || {
                    Ok(these.into_iter().map(|s| (s, hand::picture(Pose::of(s.0), s.3, s.2, &s.1))).collect())
                }));
                false
            }));
        }
        None
    }

    /// Shown from the settings: they slide away and the hand does it.
    pub(crate) fn try_out(&self, gesture: Gesture, name: &'static str) {
        buzz(HapticPattern::Selection);
        self.close();
        if self.venting.peek() || self.ear.peek() != Ear::Quiet {
            return;
        }
        self.says.set(None);
        self.heard.set(String::new());
        self.hand.borrow_mut().show(gesture);
        self.cheer(name, 20);
    }

    /// Look at what is kept; in a build, this is also what rebuilds it.
    pub fn vault<R>(&self, look: impl FnOnce(&Vault) -> R) -> R {
        let _ = self.rev.get();
        look(&self.vault.borrow())
    }

    /// Change what is kept, and everything that follows from it.
    pub fn change<R>(&self, change: impl FnOnce(&mut Vault, Now) -> R) -> R {
        let out = change(&mut self.vault.borrow_mut(), self.now());
        self.rev.update(|r| *r += 1);
        self.phone.ask("remind", &phone::alarms_json(&self.alarms()));
        self.rest();
        out
    }

    #[must_use]
    pub fn now(&self) -> Now {
        (self.clock)()
    }

    /// What today's raised fingers stand for, in the order they go up.
    #[must_use]
    pub fn today(&self) -> Vec<(String, Todo)> {
        let today = self.now().day;
        self.vault(|v| v.open_on(today, today))
    }

    /// Put the hand where it goes when nothing is being said.
    fn rest(&self) {
        let pose = if self.ear.peek() == Ear::Listening || self.venting.peek() {
            // Held out: go on, I have you.
            Pose::of(Gesture::Open)
        } else {
            let today = self.now().day;
            let vault = self.vault.borrow();
            match (vault.open_on(today, today).len(), vault.done_on(today)) {
                // Nothing on: an open hand. All done: a fist to bump.
                (0, 0) => Pose::of(Gesture::Open),
                (n, _) => Pose::of(Gesture::Count(n.min(5))),
            }
        };
        self.hand.borrow_mut().rest(pose);
    }

    /// Say `reply`: with the hand, on the screen and aloud.
    pub fn answer(&self, reply: Reply) {
        self.hand.borrow_mut().show(reply.gesture);
        let aloud = format!("{} {}", reply.title, reply.body).replace(" · ", ", ").replace(['“', '”'], "");
        self.says.set(Some(reply));
        if self.phone.ask("say", aloud.trim()).as_deref() != Some("ok") {
            return;
        }
        self.ear.set(Ear::Speaking);
        self.wait_for(|app| {
            if app.ear.peek() != Ear::Speaking {
                return true;
            }
            if app.phone.ask("saying", "").as_deref() == Some("yes") {
                return false;
            }
            app.ear.set(Ear::Quiet);
            // Somebody letting it out should not have to ask to go on.
            if app.venting.peek() {
                app.listen();
            }
            true
        });
    }

    /// It was told `text`.
    pub fn say(&self, text: &str) {
        let text = text.trim();
        if text.is_empty() {
            return;
        }
        buzz(HapticPattern::Light);
        self.draft.set(TextEditingValue::new(""));
        self.heard.set(text.to_owned());
        let venting = self.venting.peek();
        let theirs = if venting { !comfort::is_errand(text) } else { comfort::begins(text) || brain::in_danger(text) };
        if !theirs {
            let reply = self.change(|vault, now| brain::hear(vault, text, now));
            let bye = reply.gesture == Gesture::Bye;
            self.answer(reply);
            if bye {
                self.leave_after(22);
            }
            return;
        }
        self.venting.set(true);
        let turn = self.talk.borrow_mut().get_or_insert_with(comfort::Talk::default).hear(text);
        match turn {
            comfort::Turn::Stay(reply) => {
                self.rest();
                self.answer(reply);
            }
            comfort::Turn::Over(reply) => {
                self.over_with_it();
                self.answer(reply);
            }
            comfort::Turn::LetGo(reply) => self.let_go(reply),
        }
    }

    /// The talk is over, and so is everything that was in it.
    fn over_with_it(&self) -> Vec<String> {
        self.venting.set(false);
        self.heard.set(String::new());
        self.rest();
        self.talk.borrow_mut().take().map(|t| t.words).unwrap_or_default()
    }

    /// Open the hand: the words fly out and are nowhere.
    fn let_go(&self, reply: Reply) {
        let words = self.over_with_it();
        buzz(HapticPattern::Heavy);
        // The last of them: what was being held when it opened.
        let from = words.len().saturating_sub(36);
        self.flown.set(words[from..].to_vec());
        self.flying.borrow_mut().start();
        self.answer(reply);
    }

    /// The phone was shaken: shaken off, if there is something to shake off.
    pub fn shaken(&self) {
        if self.over.peek().is_some() {
            return;
        }
        if self.venting.peek() {
            self.say("let it go");
        } else if self.ear.peek() == Ear::Quiet {
            // Shaken in the fist, as that game is.
            self.say("rock paper scissors");
        }
    }

    // ---- hello, goodbye, and playing ------------------------------------------

    /// Say `word` on the screen for `tenths` of a second, and nothing aloud.
    fn cheer(&self, word: &'static str, tenths: u32) {
        let mine = self.cheers.get().wrapping_add(1);
        self.cheers.set(mine);
        self.cheer.set(Some(word));
        let left = Cell::new(tenths);
        self.wait_for(move |app| {
            if app.cheers.get() != mine {
                return true;
            }
            left.set(left.get().saturating_sub(1));
            if left.get() == 0 {
                app.cheer.set(None);
            }
            left.get() == 0
        });
    }

    /// Opened, or come back to: it waves. `wait` is for the splash to go.
    pub fn greet(&self, wait: Duration) {
        self.leaving.set(false);
        if self.over.peek().is_some() || self.venting.peek() || self.ear.peek() != Ear::Quiet {
            return;
        }
        self.hand.borrow_mut().wave_after(wait);
        self.cheer("Hi!", u32::try_from(wait.as_millis() / 100).unwrap_or(0) + 16);
    }

    /// On the way out: it waves, and then the app goes.
    fn leave_after(&self, tenths: u32) {
        self.leaving.set(true);
        let left = Cell::new(tenths);
        self.wait_for(move |app| {
            left.set(left.get().saturating_sub(1));
            // Touched again meanwhile: staying after all.
            if app.leaving.peek() && left.get() == 0 {
                app.leaving.set(false);
                app.clear();
                app.phone.ask("leave", "");
            }
            left.get() == 0 || !app.leaving.peek()
        });
    }

    /// A gesture made at the hand, and its own back.
    pub fn play(&self, gesture: Gesture) {
        if self.over.peek().is_some() || self.ear.peek() != Ear::Quiet {
            return;
        }
        self.leaving.set(false);
        // To somebody who is upset it gives a hand to hold, and no jokes.
        let upset = self.venting.peek();
        let gesture = if upset { Gesture::Hold } else { gesture };
        let word = match gesture {
            Gesture::HighFive => "High five!",
            Gesture::Bump => "Bump!",
            Gesture::Hold => "I've got you.",
            _ if gesture != Gesture::Wave => hand::KEYS.iter().find(|k| k.1 == gesture).map_or("Hi!", |k| k.2),
            _ => "Hi!",
        };
        buzz(if gesture == Gesture::Hold { HapticPattern::Medium } else { HapticPattern::Heavy });
        self.hand.borrow_mut().show(gesture);
        if !upset {
            self.says.set(None);
            self.heard.set(String::new());
            self.cheer(word, 16);
        }
    }

    /// Touch the hand: talk to it, or stop it talking and talk to it.
    pub fn touched(&self) {
        self.leaving.set(false);
        self.cheer.set(None);
        match self.ear.peek() {
            Ear::Listening => {
                self.phone.ask("hush", "");
            }
            Ear::Speaking => {
                self.phone.ask("quiet", "");
                self.ear.set(Ear::Quiet);
                self.listen();
            }
            Ear::Quiet if self.voice.get() => self.listen(),
            // Nothing to hear with: a wave, and the place to type is below.
            Ear::Quiet => {
                buzz(HapticPattern::Light);
                self.hand.borrow_mut().wave();
            }
        }
    }

    /// Back to the start: nothing said, nothing heard.
    fn clear(&self) {
        self.phone.ask("quiet", "");
        self.phone.ask("cancel", "");
        self.ear.set(Ear::Quiet);
        self.hand.borrow_mut().hush();
        self.over_with_it();
        self.says.set(None);
    }

    pub fn open(&self, over: Over) {
        self.closing.set(false);
        self.erasing.set(false);
        self.showing_code.set(false);
        self.backup.set(false);
        self.wish.set(0);
        if over == Over::Settings {
            self.scrolls[3].jump_to(0.0);
        }
        self.over.set(Some(over));
    }

    /// Send what is on top away; it slides, and then [`App::closed`].
    pub fn close(&self) {
        if self.over.peek().is_some() {
            self.closing.set(true);
        }
    }

    pub(crate) fn closed(&self) {
        if self.over.peek() == Some(Over::Settings) {
            self.keep_fields();
            if self.live {
                // The welcome is of this hand from the next time on.
                let settings = self.vault.borrow().settings().clone();
                std::thread::spawn(move || splash::keep(&dir(), &settings));
            }
        }
        self.over.set(None);
        self.closing.set(false);
    }

    /// Back: what is on top, then what is being said, then out.
    pub fn back(&self) -> bool {
        if self.over.peek().is_some() {
            self.close();
        } else if self.says.peek().is_some() || self.venting.peek() {
            self.clear();
        } else if self.leaving.peek() {
            // Twice is in a hurry.
            self.leaving.set(false);
            return false;
        } else {
            self.hand.borrow_mut().show(Gesture::Bye);
            self.cheer("Bye!", 14);
            self.leave_after(12);
        }
        true
    }

    // ---- the day -------------------------------------------------------------

    pub fn finish(&self, id: &str) {
        let what = self.vault.borrow().todo(id).map(|t| t.what.clone());
        let Some(what) = what else { return };
        buzz(HapticPattern::Success);
        self.change(|v, now| v.finish(id, now));
        self.heard.set(String::new());
        // Done by touch: the finger folding is the answer, and nothing is
        // said aloud.
        self.says.set(Some(if self.today().is_empty() {
            Reply::new(Gesture::Fist, "All done. Bump?", format!("{what} was the last one."))
        } else {
            Reply::new(Gesture::Like, "Done.", what)
        }));
    }

    pub fn tomorrow(&self, id: &str) {
        buzz(HapticPattern::Light);
        self.change(|v, now| {
            v.change(id, now, |body| {
                if let Body::Todo(t) = body {
                    t.day = now.day + 1;
                }
            });
        });
    }

    // ---- what a reply offers ---------------------------------------------------

    pub fn take(&self, offer: &Offer) {
        match offer {
            Offer::Wish(id) => self.open(Over::Wish(id.clone())),
            Offer::Dial(number) => {
                if self.phone.ask("dial", number).is_none() {
                    self.says.set(Some(Reply::new(Gesture::Call, number.clone(), "Dial it from your phone.")));
                }
            }
            Offer::AskFurther(question) => {
                let names: Vec<String> = self.vault.borrow().people().map(|(_, p)| p.name.clone()).collect();
                self.open(Over::Ask(cloud::mask(question, &names)));
            }
            Offer::UsualEars => {
                self.says.set(None);
                self.usual_ears(true);
                self.listen();
            }
        }
    }

    /// Hand the words to the person's own messaging app. They press send.
    pub(crate) fn send_wish(&self, words: &str) {
        self.close();
        match self.phone.ask("share", words) {
            Some(_) => self.says.set(Some(Reply::new(Gesture::Love, "Over to you.", "Pick who it goes to, and press send."))),
            None => self.says.set(Some(Reply::new(Gesture::Love, "Copy this one:", words.to_owned()))),
        }
    }

    // ---- jobs --------------------------------------------------------------------

    fn wait_for(&self, job: impl FnMut(&Rc<App>) -> bool + 'static) {
        self.jobs.borrow_mut().push(Box::new(job));
        // A frame has to happen for the first look to.
        self.rev.update(|r| *r += 1);
    }

    /// Find out how this phone can hear, and tell it how it may.
    fn ears(&self) {
        let usual = self.vault.borrow().settings().usual_ears;
        let can = self.phone.ask("voice", if usual { "usual" } else { "" });
        let can = can.unwrap_or_default();
        self.voice.set(can.starts_with("yes"));
        self.outside.set(can.ends_with("outside"));
    }

    /// Whether the phone's usual speech service may be used, which may send
    /// the sound of a voice to whoever makes it. Off until they say so.
    pub fn usual_ears(&self, on: bool) {
        self.change(|v, _| v.set(|s| s.usual_ears = on));
        self.ears();
        self.rev.update(|r| *r += 1);
    }

    /// Listen until they stop, then answer.
    pub fn listen(&self) {
        match self.phone.ask("listen", "").as_deref() {
            Some("ok") => {
                buzz(HapticPattern::Medium);
                self.heard.set(String::new());
                self.ear.set(Ear::Listening);
                self.hand.borrow_mut().hush();
                self.rest();
                self.steady.borrow().hear(Some(0.0));
                self.wait_for(|app| {
                    if app.ear.peek() != Ear::Listening {
                        app.steady.borrow().hear(None);
                        return true;
                    }
                    // state|loudness 0..10|words so far
                    let told = app.phone.ask("heard", "").unwrap_or_default();
                    let mut told = told.splitn(3, '|');
                    let state = told.next().unwrap_or("");
                    let loud: f32 = told.next().and_then(|l| l.parse().ok()).unwrap_or(0.0);
                    let words = told.next().unwrap_or("").trim().to_owned();
                    if state == "wait" {
                        // The hand holds still to listen; the light behind it hears.
                        app.steady.borrow().hear(Some(loud / 10.0));
                        if app.heard.peek() != words {
                            app.heard.set(words);
                        }
                        return false;
                    }
                    app.ear.set(Ear::Quiet);
                    app.steady.borrow().hear(None);
                    app.rest();
                    if let (true, Some(why)) = (words.is_empty(), state.strip_prefix("fail:")) {
                        app.heard.set(String::new());
                        if !app.venting.peek() {
                            let usual = app.vault.borrow().settings().usual_ears;
                            app.says.set(Some(deaf(why, app.outside.get() && !usual)));
                        }
                        return true;
                    }
                    if words.is_empty() {
                        app.heard.set(String::new());
                        // Quiet is an answer too, when somebody is upset: what
                        // was said last stays, and the numbers with it.
                        if !app.venting.peek() {
                            app.says.set(Some(Reply::new(Gesture::Open, "I didn't catch that.", "Touch my hand and try again.")));
                        }
                    } else {
                        app.say(&words);
                    }
                    true
                });
            }
            // The system is asking whether it may hear; touch again after.
            Some("asked") => self.says.set(Some(Reply::new(Gesture::Open, "May I listen?", "Allow the microphone, then touch my hand. What I hear is turned into words on this phone."))),
            _ => {}
        }
    }

    /// Bring in birthdays and numbers from the phone's contacts.
    pub(crate) fn contacts(&self) {
        if self.phone.ask("contacts", "ask").is_none() {
            self.news.set("Contacts are on the phone. Here, tell me: “Amma's birthday is 4 March”.".into());
            return;
        }
        self.busy.set(true);
        self.wait_for(|app| {
            let found = app.phone.ask("contacts", "").unwrap_or_default();
            if found == "wait" {
                return false;
            }
            app.busy.set(false);
            app.news.set(match serde_json::from_str::<Vec<vault::Person>>(&found) {
                Ok(people) => match app.change(|v, now| take_in(v, people, now)) {
                    1 => "One more person known. Read here, kept here.".into(),
                    n => format!("{n} more people known. Read here, kept here."),
                },
                Err(_) => "No contacts, then. That's fine: tell me people one by one.".into(),
            });
            true
        });
    }

    /// Run `work` off the screen's thread, and `then` with what it came to.
    fn away<T: Clone + Send + 'static>(&self, work: impl FnOnce() -> T + Send + 'static, then: impl FnOnce(&Rc<App>, Option<T>) + 'static) {
        self.busy.set(true);
        let mut task: Task<T, ()> = Task::spawn(&Threads, Arc::new(NoWaker), move || Ok(work()));
        let mut then = Some(then);
        self.wait_for(move |app| {
            task.poll();
            if task.is_pending() {
                return false;
            }
            app.busy.set(false);
            if let Some(then) = then.take() {
                then(app, task.value().ready().cloned());
            }
            true
        });
    }

    fn keep_fields(&self) {
        let f = &self.fields;
        let text = |s: &Signal<TextEditingValue>| s.peek().text.trim().to_owned();
        let mut next = self.vault.borrow().settings().clone();
        next.qdrant_url = text(&f.qdrant_url);
        next.qdrant_key = text(&f.qdrant_key);
        next.ask_url = text(&f.ask_url);
        next.ask_key = text(&f.ask_key);
        next.ask_model = text(&f.ask_model);
        if next != *self.vault.borrow().settings() {
            self.vault.borrow_mut().set(|s| *s = next);
        }
    }

    /// Bring the sealed copy in Qdrant and this phone level.
    pub fn sync(&self) {
        if self.busy.peek() {
            return;
        }
        self.keep_fields();
        let (settings, key, mine) = {
            let v = self.vault.borrow();
            (v.settings().clone(), v.key().clone(), v.records().to_vec())
        };
        let (wire, at) = (self.wire.clone(), self.now().ms);
        self.news.set("Sealing and sending…".into());
        self.away(
            move || cloud::sync(&*wire, &settings.qdrant_url, &settings.qdrant_key, &key, &mine, at),
            |app, done| {
                let (result, sent) = done.unwrap_or_else(|| (Err("That stopped half way. Try again.".into()), Vec::new()));
                let news = app.change(|v, _| {
                    v.note_sent(sent);
                    match result {
                        Ok(theirs) => match v.merge(theirs) {
                            0 => "Backed up. Everything there is sealed.".into(),
                            n => format!("Backed up, and {} came from your other phone.", count(n, "change")),
                        },
                        Err(why) => why,
                    }
                });
                app.news.set(news);
            },
        );
    }

    /// Send the question that is on screen, as it is on screen.
    pub fn ask_further(&self) {
        let Some(Over::Ask(question)) = self.over.peek() else { return };
        if self.busy.peek() {
            return;
        }
        self.close();
        self.says.set(Some(Reply::new(Gesture::Point, "Asking…", "")));
        let s = self.vault.borrow().settings().clone();
        let (wire, at) = (self.wire.clone(), self.now().ms);
        self.away(
            move || cloud::ask(&*wire, &s.ask_url, &s.ask_key, &s.ask_model, &question, at),
            |app, done| {
                let (result, sent) = done.unwrap_or_else(|| (Err("That stopped half way.".into()), Vec::new()));
                app.change(|v, _| v.note_sent(sent));
                app.answer(match result {
                    Ok(answer) => Reply::new(Gesture::Super, "It says:", answer),
                    Err(why) => Reply::new(Gesture::Dislike, "No answer.", why),
                });
            },
        );
    }

    /// Take over another phone's key, then fetch what it kept.
    pub(crate) fn adopt(&self) {
        let code = self.fields.code.peek().text;
        let result = self.vault.borrow_mut().adopt(&code);
        self.fields.code.set(TextEditingValue::new(""));
        match result {
            Ok(()) if !self.fields.qdrant_url.peek().text.trim().is_empty() => self.sync(),
            Ok(()) => self.news.set("Code accepted. Fill in the cluster above, then turn on backup.".into()),
            Err(why) => self.news.set(why),
        }
    }

    pub(crate) fn erase(&self) {
        self.vault.borrow_mut().erase();
        self.fields.read(&self.vault.borrow());
        self.phone.ask("float", "off");
        self.change(|_, _| ());
        self.news.set(String::new());
        self.close();
        self.clear();
        self.says.set(Some(Reply::new(Gesture::Open, "All gone.", "This phone knows nothing. A backup, if you made one, is still there and still locked.")));
    }

    pub(crate) fn float(&self) {
        let on = !self.vault.borrow().settings().floating;
        let answer = self.phone.ask("float", if on { "on" } else { "off" });
        match answer.as_deref() {
            Some("ok") => self.change(|v, _| v.set(|s| s.floating = on)),
            Some("asked") => self.news.set("Allow “display over other apps”, then switch this on again.".into()),
            _ => self.news.set("The floating hand needs the Android app.".into()),
        }
    }

    // ---- reminders -----------------------------------------------------------------

    /// Every notification to come: each thing with a time, a morning count
    /// for the week ahead, and birthdays.
    #[must_use]
    pub fn alarms(&self) -> Vec<Alarm> {
        const MORNING: i64 = 8 * 60 + 30;
        let now = self.now();
        let vault = self.vault.borrow();
        let words = vault.settings().words_on_lock;
        let mut out: Vec<(i64, String)> = Vec::new();
        for (_, t) in vault.records().iter().filter_map(|r| match &r.body {
            Body::Todo(t) if t.done.is_none() || t.repeat != Repeat::Never => Some((&r.id, t)),
            _ => None,
        }) {
            let Some(minute) = t.minute else { continue };
            let (step, times) = match t.repeat {
                Repeat::Never => (0, 1),
                Repeat::Daily => (1, 14),
                Repeat::Weekly => (7, 4),
            };
            out.extend((0..times).map(|n| ((t.day + n * step) * 1440 + minute, t.what.clone())));
        }
        for day in now.day..now.day + 7 {
            let n = vault.open_on(day, now.day).len();
            if n > 0 {
                out.push((day * 1440 + MORNING, format!("{} today.", count(n, "thing"))));
            }
        }
        out.extend(vault.birthdays(now.day).into_iter().take(20).map(|(_, p, away)| ((now.day + away) * 1440 + 9 * 60, format!("It's {}'s birthday.", p.name))));
        out.retain(|(at, _)| *at > now.day * 1440 + now.minute);
        out.sort();
        // Android keeps at most five hundred for an app; this is plenty.
        out.truncate(100);
        out.into_iter()
            .zip(1..)
            .filter_map(|((at, title), id)| Some(Alarm { id, at: epoch_ms(at)?, title: if words { title } else { String::new() } }))
            .collect()
    }
}

/// Minutes on the person's clock, as milliseconds since the epoch.
fn epoch_ms(wall: i64) -> Option<i64> {
    let minute = u32::try_from(wall.rem_euclid(1440)).ok()?;
    let at = when::date(wall.div_euclid(1440)).and_hms_opt(minute / 60, minute % 60, 0)?;
    // In the hour a clock skips there is no such time: the hour after it.
    let local = at.and_local_timezone(chrono::Local);
    local.earliest().or_else(|| (at + chrono::TimeDelta::hours(1)).and_local_timezone(chrono::Local).earliest()).map(|t| t.timestamp_millis())
}

/// People from the phone's contacts; how many were not known before. What
/// somebody told cheyi themselves is never written over.
fn take_in(vault: &mut Vault, people: Vec<vault::Person>, now: Now) -> usize {
    let mut new = 0;
    for person in people.into_iter().filter(|p| !p.name.trim().is_empty()) {
        match vault.person_named(&person.name) {
            Some((id, known)) => {
                let better = vault::Person {
                    birthday: known.birthday.or(person.birthday),
                    phone: known.phone.clone().or(person.phone),
                    name: known.name.clone(),
                };
                if better != known {
                    vault.change(&id, now, |body| *body = Body::Person(better));
                }
            }
            None => {
                vault.add(Body::Person(person), now);
                new += 1;
            }
        }
    }
    new
}

impl Fields {
    fn new(rt: &Runtime) -> Self {
        let blank = || rt.signal(TextEditingValue::new(""));
        Self { qdrant_url: blank(), qdrant_key: blank(), ask_url: blank(), ask_key: blank(), ask_model: blank(), code: blank() }
    }

    fn read(&self, vault: &Vault) {
        let s = vault.settings();
        for (field, text) in [
            (&self.qdrant_url, &s.qdrant_url),
            (&self.qdrant_key, &s.qdrant_key),
            (&self.ask_url, &s.ask_url),
            (&self.ask_key, &s.ask_key),
            (&self.ask_model, &s.ask_model),
        ] {
            field.set(TextEditingValue::new(text.clone()));
        }
    }
}

// ---- tickers -------------------------------------------------------------------

/// The words leaving the hand: a clock from 0 to 1, once.
#[derive(Debug)]
struct Flight {
    t: Signal<f32>,
    words: Signal<Vec<String>>,
    began: Option<Duration>,
    on: bool,
}

impl Flight {
    const LASTS: Duration = Duration::from_millis(1400);

    fn start(&mut self) {
        self.on = true;
        self.began = None;
    }

    fn land(&mut self) -> bool {
        let was = self.on;
        self.on = false;
        self.began = None;
        if was {
            self.t.set(0.0);
            self.words.set(Vec::new());
        }
        was
    }
}

impl Ticker for Flight {
    fn tick(&mut self, now: Duration) -> bool {
        if !self.on {
            return false;
        }
        let began = *self.began.get_or_insert(now);
        let t = now.saturating_sub(began).as_secs_f32() / Self::LASTS.as_secs_f32();
        if t >= 1.0 {
            return self.land();
        }
        self.t.set(t);
        true
    }
    fn is_animating(&self) -> bool {
        self.on
    }
    /// Less motion: the words are simply not there any more.
    fn settle(&mut self, _: Duration) -> bool {
        self.land()
    }
}

/// Looks at the jobs ten times a second while there are any.
struct Waiting {
    app: std::rc::Weak<App>,
    jobs: Rc<RefCell<Vec<Job>>>,
    next: Cell<Duration>,
}

impl Ticker for Waiting {
    fn tick(&mut self, now: Duration) -> bool {
        if self.jobs.borrow().is_empty() || now < self.next.get() {
            return false;
        }
        self.next.set(now + Duration::from_millis(100));
        let Some(app) = self.app.upgrade() else { return false };
        // Taken out while they run: a job may start another.
        let mut jobs = std::mem::take(&mut *self.jobs.borrow_mut());
        let before = jobs.len();
        jobs.retain_mut(|job| !job(&app));
        let ended = jobs.len() != before;
        let mut all = self.jobs.borrow_mut();
        jobs.append(&mut all);
        *all = jobs;
        ended
    }
    fn is_animating(&self) -> bool {
        !self.jobs.borrow().is_empty()
    }
    fn next_deadline(&self, _: Duration) -> Option<Duration> {
        Some(self.next.get())
    }
    fn settle(&mut self, now: Duration) -> bool {
        self.tick(now)
    }
}

/// Why it could not hear, and what to do about it.
///
/// `outside`: whether its usual service could, and has not been allowed to.
fn deaf(why: &str, outside: bool) -> Reply {
    let or = |body: String| if outside { format!("{body} Or use its usual speech service now: that may send your voice to the company that makes it.") } else { body };
    let offer = |reply: Reply| if outside { reply.offer(Offer::UsualEars) } else { reply };
    if let Some(percent) = why.strip_prefix("fetching ") {
        let far = if percent == "0" { String::new() } else { format!(" It is {percent}% there.") };
        return offer(Reply::new(Gesture::Point, "Getting my English.", or(format!("Your phone is downloading English speech, once, so I can hear you offline.{far} It may wait for Wi-Fi."))));
    }
    match why {
        "language" => offer(Reply::new(Gesture::Point, "No English here.", or("Your phone's own speech recognition has no English I can use.".into()))),
        "allowed" => Reply::new(Gesture::Open, "I may not listen.", "Allow the microphone for Cheyi in your phone's settings, then touch my hand."),
        "busy" => Reply::new(Gesture::Open, "One moment.", "Something else is using the microphone. Try again."),
        "network" => Reply::new(Gesture::Open, "No connection.", "Your phone's speech service needs the internet, and there is none now."),
        _ => Reply::new(Gesture::Open, "I couldn't listen.", format!("Your phone's speech service stopped (code {why}). Try again.")),
    }
}

// ---- building ------------------------------------------------------------------

/// Everything the app is given rather than finds.
pub struct World {
    pub vault: Vault,
    pub phone: Rc<dyn Phone>,
    pub wire: Arc<dyn cloud::Wire>,
    pub clock: Rc<dyn Fn() -> Now>,
    /// Shown to somebody as it goes, so the hand is drawn aside and arrives
    /// when it is ready. `false` draws it on the spot: tests and pictures.
    pub live: bool,
}

impl std::fmt::Debug for World {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("World").field("vault", &self.vault).finish_non_exhaustive()
    }
}

#[must_use]
pub fn build(rt: &Runtime, motion: Motion, world: World) -> Rc<App> {
    let pose = rt.signal(Pose::of(Gesture::Open));
    let (flight, flown) = (rt.signal(0.0), rt.signal(Vec::new()));
    let fields = Fields::new(rt);
    fields.read(&world.vault);
    let tilt = Tilt::new(rt);
    let app = Rc::new(App {
        vault: RefCell::new(world.vault),
        rev: rt.signal(0),
        ear: rt.signal(Ear::Quiet),
        voice: Cell::new(false),
        outside: Cell::new(false),
        over: rt.signal(None),
        closing: rt.signal(false),
        says: rt.signal(None),
        draft: rt.signal(TextEditingValue::new("")),
        heard: rt.signal(String::new()),
        talk: RefCell::new(None),
        venting: rt.signal(false),
        flying: Rc::new(RefCell::new(Flight { t: flight.clone(), words: flown.clone(), began: None, on: false })),
        flown,
        flight,
        studio: hand::Studio::new(rt.signal(0), world.live),
        preview: hand::Studio::new(rt.signal(0), world.live),
        hand: Hand::new(pose.clone()),
        pose,
        pull: rt.signal((String::new(), 0.0)),
        wish: rt.signal(0),
        busy: rt.signal(false),
        news: rt.signal(String::new()),
        erasing: rt.signal(false),
        showing_code: rt.signal(false),
        backup: rt.signal(false),
        fields,
        scrolls: std::array::from_fn(|_| ScrollController::new(rt, ScrollPhysics::ios())),
        cheer: rt.signal(None),
        cheers: Cell::new(0),
        leaving: rt.signal(false),
        steady: hand::Steady::new(tilt.clone(), rt.signal((0.0, 0.0)), rt.signal(0.0), rt.signal((0.0, 0.0))),
        small: RefCell::default(),
        small_next: RefCell::default(),
        small_seen: rt.signal(0),
        tilt,
        sway: rt.signal((0.0, 0.0)),
        jobs: Rc::default(),
        waiting: RefCell::new(None),
        live: world.live,
        phone: world.phone,
        wire: world.wire,
        clock: world.clock,
        motion,
    });
    *app.waiting.borrow_mut() =
        Some(Rc::new(RefCell::new(Waiting { app: Rc::downgrade(&app), jobs: app.jobs.clone(), next: Cell::new(Duration::ZERO) })));
    app.ears();
    app.rest();
    app
}

#[must_use]
pub fn fonts() -> vieww::text::FontStore {
    vieww::text::FontStore::with_application_faces(
        [
            include_bytes!("../assets/fonts/Hind_400Regular.ttf").to_vec(),
            include_bytes!("../assets/fonts/Hind_500Medium.ttf").to_vec(),
            include_bytes!("../assets/fonts/Baloo2_700Bold.ttf").to_vec(),
        ],
        Some("Hind"),
        None,
    )
}

/// Put a built app on screen.
pub fn attach(driver: &mut vieww::FrameDriver, app: &Rc<App>) {
    driver.tickers().add(&app.hand);
    driver.tickers().add(&app.steady);
    driver.tickers().add(&app.studio);
    driver.tickers().add(&app.preview);
    driver.tickers().add(&app.flying);
    if let Some(waiting) = &*app.waiting.borrow() {
        driver.tickers().add(waiting);
    }
    for scroll in &app.scrolls {
        scroll.attach(driver.tickers());
    }
    if app.motion == Motion::Ambient {
        app.tilt.attach(driver.tickers());
    }
    driver.set_fonts(fonts());
    driver.set_root(Theme::new(ThemeData::light()).child(screens::shell(app)));
}

// ---- running ---------------------------------------------------------------------

type Slot = Rc<RefCell<Option<Rc<App>>>>;

/// The app's private folder.
#[cfg(target_os = "android")]
static ANDROID_DIR: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();

fn dir() -> std::path::PathBuf {
    #[cfg(target_os = "android")]
    if let Some(dir) = ANDROID_DIR.get() {
        return dir.clone();
    }
    vieww_platform_winit::storage::data_dir().join("cheyi")
}

fn configure(app: vieww_platform_winit::App) -> (vieww_platform_winit::App, Slot) {
    let slot = Slot::default();
    let (for_back, for_frame) = (slot.clone(), slot.clone());
    let app = app
        .title("Cheyi")
        .background(GROUND)
        .theme(ThemeData::light())
        .before_frame(move |_| {
            // Opened by the assistant gesture, the floating hand or the
            // tile: go straight to being told something.
            let app = for_frame.borrow().clone();
            if let Some(app) = app {
                match app.phone.ask("summoned", "").as_deref() {
                    Some("yes") => {
                        app.over.set(None);
                        app.clear();
                        app.touched();
                    }
                    Some("back") => app.greet(Duration::from_millis(250)),
                    _ => {}
                }
            }
        })
        .on_back(move |_| for_back.borrow().as_ref().is_some_and(|app| app.back()));
    (app, slot)
}

fn launch(driver: &mut vieww::FrameDriver, slot: &Slot, phone: Rc<dyn Phone>) {
    let vault = Vault::open(&dir());
    // Both hands, the one that is wanted first; and the welcome's pictures of
    // it, for the next time.
    let mine = vault.settings().skin().build;
    let settings = vault.settings().clone();
    std::thread::spawn(move || {
        flesh::prepare(mine);
        splash::keep(&dir(), &settings);
        flesh::prepare(if mine == flesh::Build::Man { flesh::Build::Woman } else { flesh::Build::Man });
    });
    let cover = vieww_platform_winit::launch_screen_cover();
    let welcome = splash::around(driver.elements().runtime(), &dir(), vault.settings(), cover);
    driver.set_around(Some(welcome));
    let motion = if driver.quality().ambient_motion { Motion::Ambient } else { Motion::Still };
    let world = World { vault, phone, wire: Arc::new(cloud::Direct), clock: Rc::new(Now::local), live: true };
    let app = build(driver.elements().runtime(), motion, world);
    attach(driver, &app);
    let sensors = vieww_platform_winit::sensors::device();
    if motion == Motion::Ambient {
        app.tilt.listen(&*sensors);
    }
    // Shaking it off is a gesture and not an ornament: it works on every tier.
    let weak = Rc::downgrade(&app);
    let shakes = vieww_ui_kit::sense::ShakeDetector::listen(&*sensors, move || {
        if let Some(app) = weak.upgrade() {
            app.shaken();
        }
    });
    // For as long as the process runs.
    std::mem::forget(shakes);
    // Reminders again, and the floating hand: an update or a restart may
    // have dropped them.
    app.change(|_, _| ());
    if app.vault.borrow().settings().floating {
        app.phone.ask("float", "on");
    }
    // Set up once by the person; from then on opening the app is enough.
    let s = app.vault.borrow().settings().clone();
    if !s.qdrant_url.is_empty() && !s.qdrant_key.is_empty() {
        app.sync();
    }
    app.greet(cover + splash::DURATION.mul_f32(0.9));
    *slot.borrow_mut() = Some(app);
}

pub fn run() {
    let (app, slot) = configure(vieww_platform_winit::App::new().size(SURFACE));
    match app.run(move |driver| launch(driver, &slot, Rc::new(phone::NoPhone))) {
        Ok(report) => println!("{report}"),
        Err(error) => eprintln!("cheyi failed to start: {error}"),
    }
}

/// Android calls this, not `main`: the activity loads the library.
#[cfg(all(target_os = "android", not(feature = "hosted")))]
#[no_mangle]
fn android_main(android: vieww_platform_winit::AndroidApp) {
    if let Some(dir) = android.internal_data_path() {
        let _ = ANDROID_DIR.set(dir);
    }
    vieww_ui_kit::sense::set_haptics(Rc::new(vieww_platform_winit::mobile_services::AndroidServices::new(&android)));
    let phone: Rc<dyn Phone> = match phone::Android::new(&android) {
        Some(phone) => Rc::new(phone),
        None => Rc::new(phone::NoPhone),
    };
    let (app, slot) = configure(vieww_platform_winit::App::new());
    if let Err(error) = app.run_android(android, move |driver| launch(driver, &slot, phone.clone())) {
        eprintln!("cheyi failed to start: {error}");
    }
}
