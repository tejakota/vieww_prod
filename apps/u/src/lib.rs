//! `U` — an offline decision companion.
//!
//! Four rooms and a sheet: **home**, which the app opens on through a
//! staged splash; **settings**, reached by the gear at the top right or a
//! right-to-left swipe; the **decision workspace**, the room home's own
//! action opens, where a person brings any situation and reads back the
//! assessment; **history**, the room where saved decisions live, reached
//! from home's shortcuts; and the **ask sheet**, the one question, pushed
//! by home's recent strip or its nudge. Home is the persona's room — the
//! companion at its centre — and everything on it is either who lives
//! there or a way to bring U a decision. The asking has two phases over an
//! event log: the **first sketch** is the first twelve answers, completed
//! once and never repeated, and the **daily rhythm** after it is one
//! question at a time against the day's target, rotating for variety and
//! counted by nothing but the day. Settings is the form that shapes the
//! persona: a name, a voice, a decision style, a training rhythm, and the
//! privacy posture.
//!
//! # What is real and what is painted
//!
//! Two memories, each as real as the other. The **training and settings
//! memory** is the event log: every answer, pass and setting is an
//! [`events::Event`] appended *before* it is applied, and the state at
//! startup is a fold of that log — which is why the sketch is completed
//! once ever rather than once per process. The **decision memory** is the
//! engine ([`engine`]): every situation brought, every assessment written
//! back, and every verdict on one, kept by `u-memory` in the app's private
//! directory as records the screens never rewrite behind. The persona the
//! settings form edits by hand and the persona the engine reads hints
//! from are one file, saved by the same engine that learns into it.
//!
//! # The shape of the state
//!
//! Everything the rooms share lives in [`AppState`], created once at
//! startup and cloned into whatever wants it — a signal is a handle, so a
//! clone is a reference, not a copy. Routes are *builders* rather than trees
//! for the reason `Navigator`'s own documentation gives: a stored node would
//! be frozen at the moment it was pushed. The builders upgrade a shared slot,
//! because the home route must exist before the state that contains the
//! navigator does — the one cycle in this design, broken by indirection.

use std::cell::{Cell, RefCell};
use std::fmt;
use std::rc::Rc;
use std::time::Duration;

use vieww::animation::Ticker;
use vieww::prelude::*;
use vieww::{FrameDriver, NavigatorController, ScrollController};
use vieww_animation::clock::LagSmoothing;
use vieww_foundation::SharedServices;
#[cfg(target_os = "android")]
use vieww_platform_winit::AndroidApp;
use vieww_platform_winit::App;
use vieww_text::FontStore;
use vieww_widget::{Inherited, RouteTransition};

pub mod ask;
pub mod biometrics;
pub mod controls;
pub mod engine;
pub mod events;
pub mod history;
pub mod home;
pub mod mark;
pub mod neurons;
pub mod palette;
pub mod settings;
pub mod sheet;
pub mod stage;
pub mod unlock;
pub mod workspace;

use history::HistoryScreen;
use home::HomeScreen;
use settings::SettingsScreen;
use sheet::AskSheet;
use workspace::WorkspaceScreen;

/// The phone-shaped surface the app is composed for — the reference's own
/// canvas, 420 × 920, which the [`stage`] scales onto whatever screen it is
/// given.
pub const SURFACE: Size = Size::new(420.0, 920.0);

/// The state slot every route builder upgrades. `Rc<RefCell<Option<..>>>`
/// rather than `Rc<AppState>` because the navigator — inside the state — must
/// exist before the state does, and something has to hold the seam.
pub type Shared = Rc<RefCell<Option<AppState>>>;

/// The typeface the reference screens are set in: **Inter**, in the three
/// weights the app draws with, embedded so the app carries its own face onto
/// every device it installs on.
///
/// The reference asks for weights 400 to 730; the framework's type scale
/// names Regular, Medium and Bold, and those three cover every line the
/// screens draw. Embedded rather than resolved from the system, because the
/// system's face is Roboto on a phone and DejaVu on a desktop and neither is
/// Inter — and the app is an exact clone of drawings set in Inter.
///
/// `with_application_faces` puts these ahead of both the embedded and any
/// system face for every tie, and points the generic `sans-serif` at Inter,
/// so no style in the tree has to name a family to get it. The faces are
/// ~975 KB together — three trips for a webpage, and one mmap into a process
/// that stays under 3 MB of heap on a low-RAM phone.
#[must_use]
pub fn fonts() -> FontStore {
    const REGULAR: &[u8] = include_bytes!("../assets/fonts/Inter-Regular.ttf");
    const MEDIUM: &[u8] = include_bytes!("../assets/fonts/Inter-Medium.ttf");
    const BOLD: &[u8] = include_bytes!("../assets/fonts/Inter-Bold.ttf");
    FontStore::with_application_faces(
        [REGULAR.to_vec(), MEDIUM.to_vec(), BOLD.to_vec()],
        Some("Inter"),
        None,
    )
}

/// Everything both screens share.
#[derive(Clone)]
pub struct AppState {
    /// The two-screen stack. Home is the root; settings is pushed onto it.
    pub nav: NavigatorController,
    /// The settings screen's scroll, with a life of its own so a fling
    /// survives the screen being covered and returned to.
    pub scroll: ScrollController,
    /// The workspace's scroll — a second life, so a fling in the decision
    /// workspace survives the sheet opening over it.
    pub work: ScrollController,
    /// History's scroll — a third, so each room keeps its own place.
    pub hist: ScrollController,
    /// The decision engine: memory, persona, runtime — the plan's `u-app`
    /// orchestration, held behind a `RefCell` because a decision is one
    /// synchronous call and nothing else ever borrows it mid-build.
    pub engine: Rc<RefCell<engine::Engine>>,
    /// The clock, published as a signal so the neuron field can be a pure
    /// function of time. Held here because the frame driver's registration
    /// is weak — somebody must own the clock, and the tree holds the widget,
    /// the widget holds the state, the state keeps it ticking.
    pub clock: Rc<RefCell<Clock>>,
    /// The training afterglow, decaying to zero on its own ticker.
    pub decay: Rc<RefCell<Decay>>,
    /// The append-only log every change is written to before it is applied.
    /// `Rc` so the clones a route builder takes share the one log.
    pub log: Rc<events::Log>,
    /// The UTC day the day-counter belongs to. `Rc<Cell<..>>` for the same
    /// reason: a plain field would copy, and copies would disagree.
    pub day: Rc<Cell<u64>>,
    /// Seconds since the app opened. Reading it subscribes; the clock ticker
    /// writes it every frame.
    pub time: Signal<f32>,
    /// `0..1`, set by a training session and eased back to `0` by `decay`.
    pub burst: Signal<f32>,
    /// What U should call you.
    pub name: Signal<TextEditingValue>,
    /// 0 direct · 1 warm · 2 analytical.
    pub tone: Signal<usize>,
    /// 0 fast and intuitive · 1 deliberate and thorough.
    pub style: Signal<usize>,
    /// Training sessions per day, `1..=12`.
    pub daily: Signal<f32>,
    /// A pulse when a memory lands.
    pub haptics: Signal<bool>,
    /// Dim the neuron field — the app's own reduced-motion switch.
    pub calm: Signal<bool>,
    /// How the phone is leaning: the companion leans with it. Level on a
    /// desktop, under reduced motion, and while calm animations are on.
    pub tilt: vieww_ui_kit::sense::Tilt,
    /// Require a fingerprint — or face, where that is what the phone has —
    /// to open U. Real on Android (§8's biometric lock, gated at startup by
    /// the unlock screen); on a device with no sensor the setting is kept
    /// but the gate has nothing to check, and the settings row says so.
    pub biometric: Signal<bool>,
    /// Training sessions today — the sketch's answers and the day's own, reset
    /// by the first event of a new UTC day.
    pub sessions: Signal<u32>,
    /// Answers recorded, ever — the sketch is the first `ask::ASKS.len()`
    /// of them, and this number is the only thing that decides which phase
    /// home is in.
    pub answers: Signal<u32>,
    /// Whether the sketch-complete moment has been seen. It shows once, ever;
    /// the log is what makes "ever" true.
    pub seen_sketch: Signal<bool>,
    /// The question on the card, as an index into [`ask::ASKS`].
    pub ask: Signal<usize>,
    /// The last answer U recorded, shown back until the next one replaces
    /// it. `None` until a first answer lands — nothing was noted before
    /// then, and pretending otherwise is the one lie this screen refuses.
    pub noted: Signal<Option<&'static str>>,
    /// Whether home's nudge is showing. View state, deliberately not an
    /// event: declining a question for now is not a fact about a person,
    /// and the nudge is entitled to return the next time the app opens.
    pub nudge: Signal<bool>,
    /// The situation being brought to the decision workspace.
    pub situation: Signal<TextEditingValue>,
    /// The options the person is considering, one per line.
    pub choices: Signal<TextEditingValue>,
    /// What matters most, most important first.
    pub wants: Signal<TextEditingValue>,
    /// The constraints they named.
    pub bounds: Signal<TextEditingValue>,
    /// The answer to the one question the last assessment asked.
    pub follow_up: Signal<TextEditingValue>,
    /// The last assessment, shown in the workspace.
    pub assessment: Signal<Option<Rc<u_decision::Assessment>>>,
    /// Which of the assessment's folding cards are open — one bit each,
    /// [`workspace::Fold::bit`]. The person's to change with a tap; it stays
    /// as they left it from one assessment to the next.
    pub unfolded: Signal<u8>,
    /// Why the last assess refused, when it refused.
    pub assess_error: Signal<Option<String>>,
    /// Whether the person gave their verdict on the last assessment.
    pub feedback_given: Signal<bool>,
    /// Whether the last decision has been saved — the workspace's save
    /// button flips it, and a fresh assessment resets it, so the button
    /// never claims a decision is saved that this one is not.
    pub saved: Signal<bool>,
    /// Whether the biometric check passed — the unlock screen's door.
    pub unlocked: Signal<bool>,
    /// What the unlock screen says under its action; `None` is the resting
    /// line.
    pub unlock_status: Signal<Option<String>>,
    /// The platform services, published above the root — storage, the
    /// biometric bridge, the permissions that gate it.
    pub services: SharedServices,
    /// How many decisions the memory holds — home's recent strip reads it,
    /// so the strip is honest the moment a decision lands.
    pub decisions: Signal<u32>,
    /// The moment the opening was skipped at, if it was. `INFINITY` when it
    /// plays out in full; a tap while it plays resolves it at once, and
    /// `calm` resolves it before it begins. A f32 rather than a bool so the
    /// fade that follows a skip can start from the moment of the tap.
    pub skip_at: Signal<f32>,
}

/// Hand-written: the state is handles all the way down, and "Shared(0x…)" is
/// the honest summary of it.
impl fmt::Debug for AppState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AppState").finish_non_exhaustive()
    }
}

impl AppState {
    /// Answer the question on the card: append the fact, fold it in — which
    /// counts the session, notes the choice back, and brings up the next
    /// question — then fire the field, because a choice landing is the one
    /// thing this screen celebrates.
    pub fn answer(&self, choice: bool) {
        let ask = self.ask.peek() % ask::ASKS.len();
        self.commit(events::Event::Answered {
            day: events::today(),
            ask,
            choice,
        });
        self.burst.set(1.0);
        self.pulse(vieww_foundation::mobile::HapticPattern::Medium);
    }

    /// A pulse under the finger, when the person has haptics on — the
    /// settings screen's "A pulse when a memory lands", which until
    /// 2026-12-28 was a switch connected to nothing.
    pub fn pulse(&self, pattern: vieww_foundation::mobile::HapticPattern) {
        if self.haptics.peek() {
            vieww_ui_kit::sense::buzz(pattern);
        }
    }

    /// Lean with the phone, or stop: only where idle motion is in budget
    /// and the person has not asked for calm.
    pub fn follow_tilt(&self, ambient: bool) {
        if ambient && !self.calm.peek() {
            let _ = self.tilt.listen(&*vieww_platform_winit::sensors::device());
        } else {
            self.tilt.stop();
        }
    }

    /// Pass on the question: noted nothing, counted nothing, next question.
    pub fn skip(&self) {
        let ask = self.ask.peek() % ask::ASKS.len();
        self.commit(events::Event::Skipped {
            day: events::today(),
            ask,
        });
    }

    /// Dismiss the sketch-complete moment: it will not show again.
    pub fn see_sketch(&self) {
        self.commit(events::Event::SketchSeen);
    }

    /// Dismiss home's nudge for this session. Not an event — see `nudge`.
    pub fn dismiss_nudge(&self) {
        self.nudge.set(false);
    }

    /// Append the event, then fold it in — the log first, because a state
    /// that has moved without a record of why is the one lie this app
    /// refuses.
    fn commit(&self, event: events::Event) {
        self.log.append(&event);
        self.apply(&event);
    }

    /// The fold: state as a function of one event. This runs at startup over
    /// the whole log and again on every change, which is what keeps the two
    /// paths from disagreeing. It is also the whole of the prototype's
    /// "model", and the seam where a real one goes.
    fn apply(&self, event: &events::Event) {
        use events::Event;
        match event {
            Event::Answered { day, ask, choice } => {
                self.rollover(*day);
                self.answers.update(|n| *n += 1);
                self.sessions.update(|n| *n += 1);
                let question = &ask::ASKS[*ask % ask::ASKS.len()];
                self.noted
                    .set(Some(if *choice { question.a } else { question.b }));
                self.ask.set((*ask + 1) % ask::ASKS.len());
            }
            Event::Skipped { day, ask } => {
                self.rollover(*day);
                self.noted.set(None);
                self.ask.set((*ask + 1) % ask::ASKS.len());
            }
            Event::SketchSeen => self.seen_sketch.set(true),
            Event::Named(name) => self.name.set(TextEditingValue::new(name.clone())),
            Event::Toned(voice) => self.tone.set(*voice),
            Event::Styled(style) => self.style.set(*style),
            Event::Daily(daily) => self.daily.set(*daily),
            Event::Haptics(on) => self.haptics.set(*on),
            Event::Calm(on) => self.calm.set(*on),
            Event::Biometric(on) => self.biometric.set(*on),
        }
    }

    /// A new day's first event resets the day's counter.
    fn rollover(&self, day: u64) {
        if self.day.get() != day {
            self.day.set(day);
            self.sessions.set(0);
        }
    }

    /// The settings screen's writes. Each is an event, so the form restores
    /// through the same fold the answers do.
    pub fn set_name(&self, next: TextEditingValue) {
        self.commit(events::Event::Named(next.text));
    }

    /// Choose the voice: 0 direct, 1 warm, 2 analytical.
    pub fn set_tone(&self, voice: usize) {
        self.commit(events::Event::Toned(voice));
    }

    /// Choose the decision style.
    pub fn set_style(&self, style: usize) {
        self.commit(events::Event::Styled(style));
    }

    /// Choose the training rhythm, in sessions per day.
    pub fn set_daily(&self, daily: f32) {
        self.commit(events::Event::Daily(daily));
    }

    /// Turn the landing pulse on or off.
    pub fn set_haptics(&self, on: bool) {
        self.commit(events::Event::Haptics(on));
    }

    /// Dim or brighten the neuron field.
    pub fn set_calm(&self, on: bool) {
        // Calm is also "do not lean": the sensor is let go, and taken up
        // again when calm is switched off.
        if on {
            self.tilt.stop();
        } else {
            let _ = self.tilt.listen(&*vieww_platform_winit::sensors::device());
        }
        self.commit(events::Event::Calm(on));
    }

    /// Require or drop the fingerprint gate.
    pub fn set_biometric(&self, on: bool) {
        self.commit(events::Event::Biometric(on));
    }

    /// What U calls you, or "you" until told otherwise.
    #[must_use]
    pub fn display_name(&self) -> String {
        let name = self.name.peek().text.trim().to_owned();
        if name.is_empty() {
            "you".to_owned()
        } else {
            name
        }
    }

    // ---- the decision workspace ------------------------------------------

    /// Bring the decision: read the fields, run the engine, keep the record
    /// of what the person actually typed — never a normalised replacement.
    ///
    /// The workspace's fields are deliberately not events in the training
    /// log: they are the new decision memory's own records, written by the
    /// engine, and duplicating them into the log would be two histories
    /// disagreeing about one life.
    pub fn assess(&self) {
        let input = u_decision::Input {
            situation: self.situation.peek().text.clone(),
            options: lines_of(&self.choices.peek().text),
            matters: lines_of(&self.wants.peek().text),
            constraints: lines_of(&self.bounds.peek().text),
            notes: String::new(),
        };
        let mut engine = self.engine.borrow_mut();
        match engine.decide(&input) {
            Ok(assessment) => {
                self.assessment.set(Some(Rc::new(assessment)));
                self.assess_error.set(None);
                self.decisions.update(|n| *n += 1);
                // A fresh decision is not yet saved — the save button must
                // never claim otherwise.
                self.saved.set(false);
            }
            Err(error) => {
                self.assess_error.set(Some(error.to_string()));
            }
        }
    }

    /// Fold the answer to the one question into the constraints and re-read
    /// the whole thing — §2.5's loop: one question, answered, never re-asked.
    pub fn fold_answer(&self) {
        let answer = self.follow_up.peek().text.trim().to_owned();
        if answer.is_empty() {
            return;
        }
        let mut bounds = self.bounds.peek().text.clone();
        if !bounds.is_empty() && !bounds.ends_with('\n') {
            bounds.push('\n');
        }
        bounds.push_str(&answer);
        self.bounds.set(TextEditingValue::new(bounds));
        self.follow_up.set(TextEditingValue::new(String::new()));
        self.assess();
    }

    /// Abandon the decision in flight — §5.6's "cancel work when requested
    /// or when the user leaves". Called on the way out of the workspace,
    /// whatever screen is going on next: the baseline has nothing to
    /// cancel, and a model stops between tokens.
    pub fn cancel_assessment(&self) {
        self.engine.borrow().cancel();
    }

    /// Give the verdict on the last assessment — recorded as memory,
    /// taught to nothing (§7.3: a verdict is not a preference).
    pub fn give_feedback(&self, helpful: bool) {
        let verdict = if helpful {
            u_memory::Verdict::Helpful
        } else {
            u_memory::Verdict::NotHelpful
        };
        let mut engine = self.engine.borrow_mut();
        let _ = engine.give_feedback(verdict, None);
        self.feedback_given.set(true);
    }

    /// Mark the last decision as saved — §2.6's "if the user wants to
    /// record it", the person's own keep, written beside the decision in
    /// the engine's memory rather than inferred from it. History's SAVED
    /// door is the list these marks make.
    pub fn save_decision(&self) {
        let mut engine = self.engine.borrow_mut();
        let _ = engine.save_decision();
        self.saved.set(true);
        drop(engine);
        self.pulse(vieww_foundation::mobile::HapticPattern::Medium);
    }

    /// Bring a past decision back to the workspace: the fields the person
    /// actually typed, folded back in — never a normalised replacement —
    /// and the slate cleared of the last assessment, so the room shows the
    /// decision being picked back up rather than a stranger's read.
    pub fn open_decision(&self, record: &u_memory::DecisionRecord) {
        self.situation
            .set(TextEditingValue::new(record.situation.clone()));
        self.choices
            .set(TextEditingValue::new(record.options.join("\n")));
        self.wants
            .set(TextEditingValue::new(record.matters.join("\n")));
        self.bounds
            .set(TextEditingValue::new(record.constraints.join("\n")));
        self.follow_up.set(TextEditingValue::new(String::new()));
        self.assessment.set(None);
        self.assess_error.set(None);
        self.feedback_given.set(false);
        self.saved.set(false);
    }

    /// The workspace's field writes — view state, not events, for the same
    /// reason the nudge is not: an unfinished decision is not yet a fact.
    pub fn set_situation(&self, next: TextEditingValue) {
        self.situation.set(next);
    }

    /// See [`set_situation`](Self::set_situation).
    pub fn set_choices(&self, next: TextEditingValue) {
        self.choices.set(next);
    }

    /// See [`set_situation`](Self::set_situation).
    pub fn set_wants(&self, next: TextEditingValue) {
        self.wants.set(next);
    }

    /// See [`set_situation`](Self::set_situation).
    pub fn set_bounds(&self, next: TextEditingValue) {
        self.bounds.set(next);
    }

    /// See [`set_situation`](Self::set_situation).
    pub fn set_follow_up(&self, next: TextEditingValue) {
        self.follow_up.set(next);
    }

    /// The most recent decision's own words, for home's strip — `None` on a
    /// first run, where showing nothing is more honest than a placeholder.
    #[must_use]
    pub fn latest_decision_words(&self) -> Option<String> {
        let engine = self.engine.borrow();
        engine.latest_decision().ok().flatten().map(|d| d.situation)
    }
}

/// One entry per non-empty line, trimmed — the shape the workspace's
/// multiline fields hand the engine, so "stay · move" typed as two lines is
/// two options and never one option with a newline in it.
fn lines_of(text: &str) -> Vec<String> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Publishes the wall of time the animations read, at half the display's
/// rate.
///
/// Everything the clock drives — the field, the breathing cell, the gear —
/// repaints whatever it sits on, and on a phone that paint is the app's
/// whole cost. Half rate halves it, and at the speeds these move nothing
/// reads as a step. Press feedback and route transitions do not read the
/// clock and keep the display's full rate; so does the burst decay, which
/// is the answer's own feedback and only lasts moments.
///
/// It counts the frames that are shown, not the time that passes: from the
/// first one, and by a tenth of a second at most for any. A cold start's
/// frames are its slowest, and in real time they played the opening before
/// anybody saw it. It also stands still while the system's own launch screen
/// is fading out over the app (`cover`).
#[derive(Debug)]
pub struct Clock {
    pub time: Signal<f32>,
    last: f32,
    paced: LagSmoothing,
    cover: Duration,
}

impl Clock {
    fn new(time: Signal<f32>, cover: Duration) -> Self {
        let longest = Duration::from_millis(100);
        Self {
            time,
            last: -1.0,
            paced: LagSmoothing::new(longest, longest),
            cover,
        }
    }
}

impl Ticker for Clock {
    fn tick(&mut self, now: Duration) -> bool {
        #[allow(clippy::cast_precision_loss)]
        let t = self
            .paced
            .tick(now)
            .saturating_sub(self.cover)
            .as_secs_f32();
        let stepped = (t * 30.0).floor() / 30.0;
        if stepped != self.last {
            self.last = stepped;
            self.time.set(stepped);
        }
        true
    }

    fn is_animating(&self) -> bool {
        // The field is alive; a still U would be a dead one.
        true
    }
}

/// Eases the training afterglow back to rest.
#[derive(Debug)]
pub struct Decay {
    pub burst: Signal<f32>,
    last: Option<Duration>,
}

impl Decay {
    fn new(burst: Signal<f32>) -> Self {
        Self { burst, last: None }
    }
}

impl Ticker for Decay {
    fn tick(&mut self, now: Duration) -> bool {
        let dt = self
            .last
            .map_or(1.0 / 60.0, |was| (now - was).as_secs_f32().clamp(0.0, 0.1));
        self.last = Some(now);
        let current = self.burst.peek();
        let next = (current - dt * 0.55).max(0.0);
        if next != current {
            self.burst.set(next);
        }
        next > 0.0
    }

    fn is_animating(&self) -> bool {
        self.burst.peek() > 0.0
    }
}

/// Mount the app onto a driver with the given log and engine: create the
/// state, fold the log's history into it, wire the routes, attach the
/// tickers. Returns the shared slot — for `root`, and for the screenshot
/// tool.
///
/// The engine arrives built rather than as a directory because *why* it
/// might not have been is a platform story, told where the platform can
/// hear it: a phone logs it, a desktop prints it, and a headless render
/// never had a directory to begin with.
#[must_use]
pub fn mount_with(
    driver: &mut FrameDriver,
    log: events::Log,
    engine: engine::Engine,
    services: SharedServices,
) -> Shared {
    let runtime = driver.elements().runtime().clone();

    let time = runtime.signal(0.0_f32);
    let burst = runtime.signal(0.0_f32);
    let clock = Rc::new(RefCell::new(Clock::new(
        time.clone(),
        vieww_platform_winit::launch_screen_cover(),
    )));
    let decay = Rc::new(RefCell::new(Decay::new(burst.clone())));

    let slot: Shared = Rc::new(RefCell::new(None));

    let nav = NavigatorController::new(&runtime, home_route(slot.clone()));
    let scroll = ScrollController::new(&runtime, ScrollPhysics::android());
    let work = ScrollController::new(&runtime, ScrollPhysics::android());
    let hist = ScrollController::new(&runtime, ScrollPhysics::android());

    // How many decisions the memory already holds, so home's strip is honest
    // the moment the app opens rather than the first time a decision lands.
    let decisions = runtime.signal(engine.decision_count());

    let state = AppState {
        nav,
        scroll,
        work,
        hist,
        engine: Rc::new(RefCell::new(engine)),
        clock,
        decay,
        log: Rc::new(log),
        day: Rc::new(Cell::new(0)),
        time,
        burst,
        name: runtime.signal(TextEditingValue::new("Teja")),
        tone: runtime.signal(1usize),
        style: runtime.signal(0usize),
        daily: runtime.signal(4.0_f32),
        haptics: runtime.signal(true),
        calm: runtime.signal(false),
        tilt: vieww_ui_kit::sense::Tilt::new(&runtime),
        biometric: runtime.signal(true),
        sessions: runtime.signal(0u32),
        answers: runtime.signal(0u32),
        seen_sketch: runtime.signal(false),
        ask: runtime.signal(0usize),
        noted: runtime.signal(None::<&'static str>),
        nudge: runtime.signal(true),
        situation: runtime.signal(TextEditingValue::new(String::new())),
        choices: runtime.signal(TextEditingValue::new(String::new())),
        wants: runtime.signal(TextEditingValue::new(String::new())),
        bounds: runtime.signal(TextEditingValue::new(String::new())),
        follow_up: runtime.signal(TextEditingValue::new(String::new())),
        assessment: runtime.signal(None::<Rc<u_decision::Assessment>>),
        unfolded: runtime.signal(workspace::Fold::OPEN_AT_FIRST),
        assess_error: runtime.signal(None::<String>),
        feedback_given: runtime.signal(false),
        saved: runtime.signal(false),
        decisions,
        unlocked: runtime.signal(false),
        unlock_status: runtime.signal(None::<String>),
        services: services.clone(),
        skip_at: runtime.signal(f32::INFINITY),
    };

    // The fold: whatever the log holds, the state becomes. This is the only
    // path by which anything survives a restart, and it runs through the
    // same `apply` every live change does, so the two cannot disagree.
    for event in state.log.history() {
        state.apply(event);
    }

    // The lock, when it stands: the unlock screen over home, before the
    // first frame — so home never flashes behind it. Decided after the
    // fold, because the setting is the log's, not the default's.
    if unlock::locked(&state) {
        state.nav.push(unlock::route(slot.clone()));
    }

    // A person who asked for calm does not open on a four-second staging:
    // the opening resolves before it begins, and the room simply fades in.
    if state.calm.get() {
        state.skip_at.set(0.0);
    }

    // The clock and the decay are weakly held by the driver; the state is the
    // strong owner that keeps them alive for as long as the app runs.
    driver.tickers().add(&state.clock);
    driver.tickers().add(&state.decay);
    state.nav.attach(driver.tickers());
    state.scroll.attach(driver.tickers());
    state.work.attach(driver.tickers());
    state.hist.attach(driver.tickers());
    // The companion leans with the phone, where the device's tier has room
    // for motion nobody asked for and the person has not asked for calm.
    state.tilt.attach(driver.tickers());
    state.follow_tilt(driver.quality().ambient_motion);

    *slot.borrow_mut() = Some(state);
    slot
}

/// Mount with a log that keeps nothing, an engine with nowhere to keep
/// anything, and no platform services — the screenshot tool's mount, so
/// its renders never depend on the machine drawing them.
#[must_use]
pub fn mount(driver: &mut FrameDriver) -> Shared {
    mount_with(
        driver,
        events::Log::volatile(),
        engine::Engine::scratch(),
        SharedServices::empty(),
    )
}

/// A route builder's first move: the state, or a panic that names the bug.
#[must_use]
pub fn take(shared: &Shared) -> AppState {
    shared
        .borrow()
        .as_ref()
        .expect("U's state is mounted before any route can build")
        .clone()
}

/// The root widget: the navigator, handed the current stack.
#[must_use]
pub fn root(shared: &Shared) -> WidgetNode {
    UShell {
        shared: shared.clone(),
    }
    .into()
}

/// Home — the screen the app opens on.
#[must_use]
pub fn home_route(shared: Shared) -> Route {
    Route::new(
        "home",
        Rc::new(move |_| {
            HomeScreen {
                state: take(&shared),
                shared: shared.clone(),
            }
            .into()
        }),
    )
}

/// The settings route — the studio.
///
/// It slides in from the trailing edge, because that is the edge the swipe
/// that opens it pulls from, and the swipe back pushes it out the way it
/// came: the gesture and the picture agree. It used to zoom in from 92%
/// with a fade — a transition that redraws every glyph and every card at a
/// new size on every frame, which no phone keeps at its refresh rate (on
/// the page-change bench it was late on 14 frames of 90). A slide moves one
/// finished picture by whole device pixels, and is on time on every one.
#[must_use]
pub fn settings_route(shared: Shared) -> Route {
    Route::new(
        "settings",
        Rc::new(move |_| {
            SettingsScreen {
                state: take(&shared),
            }
            .into()
        }),
    )
    .transition(RouteTransition::SlideFromEnd)
}

/// The ask sheet — the one question, rising from the bottom over a scrim.
/// Home stays on stage beneath it, which is the point: the companion is
/// still there while you answer, and the field fires behind the scrim when
/// a choice lands.
#[must_use]
pub fn ask_route(shared: Shared) -> Route {
    Route::modal(
        "ask",
        Rc::new(move |_| {
            AskSheet {
                state: take(&shared),
                shared: shared.clone(),
            }
            .into()
        }),
    )
    .transition(RouteTransition::SlideFromBottom)
}

/// The decision workspace — the room home's own action opens, pushed like
/// every phone pushes a page and popped the same way: the chevron, or a
/// swipe back along the direction it arrived from.
///
/// A push rather than a sheet, because this is not a question over the
/// room — it is the work itself: the situation, the assessment, and the
/// one next step, staying until the person is done with them.
#[must_use]
pub fn workspace_route(shared: Shared) -> Route {
    Route::new(
        "workspace",
        Rc::new(move |_| {
            WorkspaceScreen {
                state: take(&shared),
                shared: shared.clone(),
            }
            .into()
        }),
    )
    .transition(RouteTransition::SlideFromEnd)
}

/// History — the saved decisions, reached from home's shortcuts. One room,
/// two doors: `saved_only` true is the list of decisions the person marked
/// kept; false is every decision the memory holds. Both are the store's own
/// records, read at build time, so the room is honest the moment a decision
/// lands or a save is made.
#[must_use]
pub fn history_route(shared: Shared, saved_only: bool) -> Route {
    Route::new(
        if saved_only {
            "history-saved"
        } else {
            "history"
        },
        Rc::new(move |_| {
            HistoryScreen {
                state: take(&shared),
                shared: shared.clone(),
                saved_only,
            }
            .into()
        }),
    )
    .transition(RouteTransition::SlideFromEnd)
}

#[derive(Debug)]
struct UShell {
    shared: Shared,
}

#[widget]
impl UShell {
    fn build(&self, _ctx: &BuildContext) -> impl Into<WidgetNode> {
        let state = take(&self.shared);
        WidgetNode::new(
            Navigator::new(state.nav.routes())
                .leaving(state.nav.leaving())
                .surface(SURFACE)
                .key("u-navigator"),
        )
    }
}

/// The desktop entry. Android's is `android_main`, below.
///
/// ```console
/// cargo run -p u --release
/// ```
///
/// With the `model` feature (`cargo run -p u --release --features model`),
/// the engine opens on Qwen3-0.6B when verified weights are present —
/// see `docs/models.md` — and on the deterministic baseline otherwise,
/// which is also what every default build opens on. The §10 release
/// gates keep the model out of APK builds until Phase 3's physical-device
/// reports exist.
pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    let data = vieww_platform_winit::data_dir();
    // The engine's memory lives beside the log's, under a name of its own.
    // A store that cannot be opened is said and fallen back from — the
    // person still gets the app, on a memory that keeps nothing, rather
    // than a window that never comes.
    // Everything U keeps is sealed under a key made on this machine the
    // first time it runs (`sealed`). No key — a directory that cannot be
    // written — is said, and the session keeps nothing: U does not fall back
    // to writing a person's decisions in the clear.
    let key = device_key(&data);
    let engine = engine_at(data.join("u-store"), key.clone());
    // The platform services, plus U's own: the biometric bridge (the honest
    // refusal on a desktop — no sensor exists to check).
    #[cfg(target_os = "android")]
    let services = services_with(None);
    #[cfg(not(target_os = "android"))]
    let services = services_with();
    let report = App::new()
        .title("U")
        .size(SURFACE)
        .theme(palette::theme())
        .auto_rasterizer()
        .run(|driver| {
            driver.set_fonts(fonts());
            let log = match key {
                Some(key) => events::Log::at_sealed(
                    vieww_platform_winit::data_dir().join("u-events.log"),
                    key,
                ),
                None => events::Log::volatile(),
            };
            let shared = mount_with(driver, log, engine, services.clone());
            driver.set_root(Inherited::new(services, root(&shared)));
        })?;
    println!("{report}");
    Ok(())
}

/// The key U seals everything under, kept in `dir` and made there the first
/// time. `None`, said aloud, when it can be neither read nor made: the
/// session then keeps nothing rather than keeping it readable.
fn device_key(dir: &std::path::Path) -> Option<sealed::Key> {
    match sealed::Key::load_or_create(dir) {
        Ok(key) => Some(key),
        Err(error) => {
            eprintln!("U: no key to seal with ({error}); this session keeps nothing");
            None
        }
    }
}

/// The services U runs on: the platform's own, plus the biometric
/// capability and the permissions that gate it. `android` is the activity
/// handle on a phone; every other platform gets the honest refusal.
#[cfg(target_os = "android")]
#[must_use]
fn services_with(android: Option<&AndroidApp>) -> SharedServices {
    use vieww_foundation::capability::Biometrics;
    use vieww_foundation::permission::Permissions;

    let mut registry = match android {
        Some(android) => vieww_platform_winit::services::for_android(android),
        None => vieww_platform_winit::services::platform(),
    };
    let (biometric, permissions) = biometrics::entries(android);
    registry.provide::<dyn Biometrics>(biometric);
    if let Some(permissions) = permissions {
        registry.provide::<dyn Permissions>(permissions);
    }
    SharedServices::new(registry)
}

/// The desktop version: no activity handle exists to pass.
#[cfg(not(target_os = "android"))]
#[must_use]
fn services_with() -> SharedServices {
    use vieww_foundation::capability::Biometrics;
    use vieww_foundation::permission::Permissions;

    let mut registry = vieww_platform_winit::services::platform();
    let (biometric, permissions) = biometrics::entries();
    registry.provide::<dyn Biometrics>(biometric);
    if let Some(permissions) = permissions {
        registry.provide::<dyn Permissions>(permissions);
    }
    SharedServices::new(registry)
}

/// Open the engine: the deterministic baseline, or — when this build grew
/// the `model` feature — the model this machine's cohort allows, if its
/// verified weights are present. Failure to open a model is not failure
/// to open the app: the baseline answers, and the reason is said.
fn engine_at(store_dir: std::path::PathBuf, key: Option<sealed::Key>) -> engine::Engine {
    let Some(key) = key else {
        return engine::Engine::scratch();
    };
    #[cfg(feature = "model")]
    {
        if let Some(engine) = engine_with_model(&store_dir, key.clone()) {
            return engine;
        }
    }
    engine::Engine::at_sealed(&store_dir, key).unwrap_or_else(|error| {
        eprintln!(
            "U: the decision memory could not be opened ({error}); this session keeps nothing"
        );
        engine::Engine::scratch()
    })
}

/// The model this machine's own cohort allows, loaded from the directory
/// the benchmark fetches into (`U_MODELS_DIR`, or `~/.u/models`), verified
/// against its manifest before anything runs. `None` — and the baseline
/// takes over — when the weights are absent, the digest is wrong, or the
/// tokenizer will not open: every one a fact to say, not a wall to hit.
#[cfg(feature = "model")]
fn engine_with_model(store_dir: &std::path::Path, key: sealed::Key) -> Option<engine::Engine> {
    use u_ml_runtime::{cohort, Manifest, Qwen, Runtime as _, TokenizerManifest};

    let dir = std::env::var_os("U_MODELS_DIR")
        .map(std::path::PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME")
                .map(|home| std::path::Path::new(&home).join(".u").join("models"))
        })?;
    // The cohort reads this machine's own memory: the caps a phone earns
    // are the caps this decision runs under, which is §5.5's whole point.
    let caps = cohort::current().caps();
    let tokenizer = TokenizerManifest::embedded();
    for manifest in Manifest::embedded() {
        if !cohort::current()
            .quant_preference()
            .contains(&manifest.quant)
        {
            continue;
        }
        if !dir.join(&manifest.file).is_file() {
            continue;
        }
        match Qwen::load(&manifest, &tokenizer, &dir, caps) {
            Ok(qwen) => {
                eprintln!(
                    "U: {} loaded, under this machine's cohort caps",
                    qwen.name()
                );
                return engine::Engine::at_sealed_with(store_dir, key, Box::new(qwen)).ok();
            }
            Err(error) => {
                eprintln!(
                    "U: {} refused to load ({error}); the baseline answers",
                    manifest.file
                );
            }
        }
    }
    None
}

/// Called by android-activity's glue once the activity exists. Plain Rust ABI
/// rather than `extern "C"`, for the reason `examples/android.rs` gives: the
/// glue looks the symbol up by name and calls it as Rust, and `AndroidApp` is
/// not `repr(C)`.
#[cfg(all(target_os = "android", not(feature = "hosted")))]
#[no_mangle]
fn android_main(android: AndroidApp) {
    android_logger::init_once(
        android_logger::Config::default()
            .with_max_level(log::LevelFilter::Info)
            .with_tag("U"),
    );
    // The log's home is the activity's private directory. Before the activity
    // is attached there may not be one; the run keeps nothing rather than
    // refusing to start, and says so where a person can read it.
    let internal = android.internal_data_path();
    // The key everything is sealed under lives there too (`device_key`).
    let key = internal.as_deref().and_then(device_key);
    let log = match (&internal, &key) {
        (Some(dir), Some(key)) => events::Log::at_sealed(dir.join("u-events.log"), key.clone()),
        _ => {
            log::warn!("U: no data path or no key; this session keeps nothing");
            events::Log::volatile()
        }
    };
    // The engine's store lives there too, and is refused for the same
    // reasons it would be on a desktop: a schema from a newer build is
    // left untouched rather than half-read, and the app opens on a memory
    // that keeps nothing rather than not at all.
    let engine = match (&internal, key) {
        (Some(dir), Some(key)) => engine::Engine::at_sealed(dir.join("u-store"), key)
            .unwrap_or_else(|error| {
                log::warn!(
                "U: the decision memory could not be opened ({error}); this session keeps nothing"
            );
                engine::Engine::scratch()
            }),
        _ => engine::Engine::scratch(),
    };
    // The services, with the biometric bridge loaded against this very
    // activity — the shim's class loader needs the activity's own.
    let services = services_with(Some(&android));
    vieww_ui_kit::sense::set_haptics(Rc::new(
        vieww_platform_winit::mobile_services::AndroidServices::new(&android),
    ));
    let app = App::new().title("U").size(SURFACE).theme(palette::theme());
    // A Firebase Game Loop launch plays the farm's scenario, as every app in
    // this folder does: its sheet phase opens the ask sheet and closes it.
    // Any other launch lets the framework measure this phone and choose the
    // CPU or the GPU rasteriser (`App::auto_rasterizer`); a farm run keeps
    // the path its scenario names.
    let mounted: Rc<RefCell<Option<Shared>>> = Rc::new(RefCell::new(None));
    let app = match vieww_platform_winit::farm::Farm::from_launch(&android, "u") {
        Some(farm) => {
            let slot = Rc::clone(&mounted);
            farm.sheet(move |open| {
                let Some(shared) = slot.borrow().clone() else {
                    return;
                };
                let state = take(&shared);
                if open {
                    state.nav.push(ask_route(shared));
                } else {
                    state.nav.pop();
                }
            })
            .install(app)
        }
        None => app.auto_rasterizer(),
    };
    let result = app.run_android(android, move |driver| {
        driver.set_fonts(fonts());
        let shared = mount_with(driver, log, engine, services.clone());
        *mounted.borrow_mut() = Some(shared.clone());
        driver.set_root(Inherited::new(services, root(&shared)));
    });
    if let Err(error) = result {
        // A phone discards stderr; this is the only way the reason for an
        // activity that opened and vanished reaches anybody.
        log::error!("U: {error}");
    }
}

/// U opened inside a bundle (`vieww_platform_winit::hosted`). It keeps what it
/// keeps in the folder the host gives it, sealed as ever.
pub mod hosted {
    use vieww::widget::Inherited;
    use vieww_platform_winit::hosted::{Host, Hosted};

    use super::{
        ask_route, device_key, engine_at, events, fonts, mount_with, palette, root, services_with,
        take, Shared,
    };

    struct Open(Shared);

    impl Hosted for Open {
        fn back(&mut self) -> bool {
            let state = take(&self.0);
            state.nav.depth() > 1 && state.nav.pop()
        }

        fn sheet(&mut self, open: bool) {
            let state = take(&self.0);
            if open {
                state.nav.push(ask_route(self.0.clone()));
            } else {
                state.nav.pop();
            }
        }

        fn visit(&mut self, step: usize) -> Option<&'static str> {
            let state = take(&self.0);
            let shared = self.0.clone();
            let (name, route) = match step {
                0 => ("decision", super::workspace_route(shared)),
                2 => ("history", super::history_route(shared, false)),
                4 => ("settings", super::settings_route(shared)),
                6 => ("ask", ask_route(shared)),
                1 | 3 | 5 | 7 => {
                    state.nav.pop();
                    return Some("back");
                }
                _ => return None,
            };
            state.nav.push(route);
            Some(name)
        }
    }

    impl Drop for Open {
        fn drop(&mut self) {
            // The routes hold the slot and the slot holds the routes: empty
            // it, or the whole app outlives its tree.
            if let Some(state) = self.0.borrow_mut().take() {
                state.tilt.stop();
            }
        }
    }

    /// Open the app on `driver`.
    pub fn open(driver: &mut vieww::FrameDriver, host: Host) -> Box<dyn Hosted> {
        let key = device_key(&host.dir);
        let engine = engine_at(host.dir.join("u-store"), key.clone());
        let log = match key {
            Some(key) => events::Log::at_sealed(host.dir.join("u-events.log"), key),
            None => events::Log::volatile(),
        };
        #[cfg(target_os = "android")]
        let services = services_with(Some(&host.android));
        #[cfg(not(target_os = "android"))]
        let services = services_with();
        driver.set_theme(palette::theme());
        driver.set_fonts(fonts());
        let shared = mount_with(driver, log, engine, services.clone());
        driver.set_root(Inherited::new(services, root(&shared)));
        Box::new(Open(shared))
    }
}

#[cfg(test)]
mod clock_tests {
    use super::*;

    #[test]
    fn a_slow_start_does_not_use_up_the_opening() {
        let mut driver = FrameDriver::new(SURFACE);
        let time = driver.elements().runtime().signal(0.0_f32);
        let ms = Duration::from_millis;
        let mut clock = Clock::new(time.clone(), ms(200));
        clock.tick(ms(1500));
        assert_eq!(time.peek(), 0.0, "the opening starts at the first frame");
        clock.tick(ms(4000));
        clock.tick(ms(4100));
        assert_eq!(time.peek(), 0.0, "and once the launch screen has gone");
        clock.tick(ms(9000));
        assert!(
            (time.peek() - 0.1).abs() < 0.04,
            "a stall takes a tenth: {}",
            time.peek()
        );
    }
}
