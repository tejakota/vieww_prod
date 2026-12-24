//! The vieww shell.
//!
//! ```text
//!   splash: the W draws itself, grows, softens, and settles behind the app
//!   ┌───────────────────────────────────────────────────────────────┐
//!   │ wright      HN Daily Digest  ● ● ━ ○     Sessions Engine ⚙ ?  │  top bar
//!   │                                                               │
//!   │  [Home] [session] [session] [new]   <- a row of full pages;   │  stage
//!   │           two fingers sideways moves along it; pinch / O      │
//!   │           zooms out to all of them; Space peeks at the agents │
//!   │                                                               │
//!   │ ▌wright  HN Daily Digest  ● Running · Fetcher working   Dark ⚙│  status bar
//!   └───────────────────────────────────────────────────────────────┘
//! ```
//!
//! Files: `theme` (colours), `logo` (the mark), `kit` (building blocks),
//! `session` (one project's state and its worker bridge), `shell` (the
//! frame: bars, stage, overview, overlays), `thread` (a session's page),
//! `home` (Home and new-session pages), `engine` (the live agents),
//! `settings`, `capture` (microphone), `picker` (file dialog), `store`
//! (what the window remembers).
//!
//! Headless: `wright ui <project> --snapshot <dir>` renders the screens to
//! PNG through the same widget tree; `wright ui --icon <png>` renders the
//! app icon the installers ship.

// The modules are `pub` for one consumer: `examples/wright_film`, which
// mounts this shell on its own FrameDriver and drives it with a
// frame-indexed script — the pattern `viewwstudio` set for the launch
// film's studio act. Within the app they are used through `ui::…` all
// the same; the visibility is a door, not a second API.
pub mod capture;
pub mod deck;
pub mod edit;
pub mod engine;
pub mod home;
pub mod kit;
pub mod logo;
pub mod picker;
pub mod session;
pub mod settings;
pub mod shell;
pub mod store;
pub mod theme;
pub mod thread;

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use vieww::foundation::task::FrameWaker;
use vieww::foundation::{KeyEvent, LogicalKey, NamedKey, ScrollEvent, TargetPlatform};
use vieww::prelude::*;
use vieww::render::FrameDriver;

use session::{Composer, Session, Voice, WakeHandle};
use theme::{Mode, Pal};

thread_local! {
    static APP_WAKER: RefCell<Option<vieww_platform_winit::Waker>> = const { RefCell::new(None) };
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EngineView {
    Hidden,
    /// While Space is held.
    Peek,
    Open,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Toast {
    pub text: String,
    /// A closed session that Undo brings back.
    pub undo: Option<PathBuf>,
    pub until: Instant,
}

/// Results that come back from worker threads (transcripts, file picks),
/// addressed to a composer by id.
#[derive(Default)]
struct Inbox {
    voice: Mutex<Vec<(u64, Result<String, String>)>>,
    picked: Mutex<Vec<Picked>>,
}

/// A file-dialog answer for composer `.0`.
type Picked = (u64, Result<Vec<PathBuf>, String>);

#[derive(Debug, Clone, Copy, Default)]
struct Swipe {
    /// When the last sideways wheel event arrived.
    last: Option<Instant>,
    /// Ignore sideways scrolling until then (a trackpad keeps sending
    /// momentum after the fingers lift; one swipe must move one page).
    lock_until: Option<Instant>,
    /// The fingers' speed, px/s, smoothed: the page carries it on release.
    vel: f32,
}

/// The full opening, played on the first launch only.
pub const SPLASH_FIRST_MS: u64 = 3200;
/// Every launch after that: the W draws and the app is there.
pub const SPLASH_REPEAT_MS: u64 = 700;

/// The opening's length for a launch (WR-01: ≤ 800 ms after the first).
pub const fn splash_ms(first_launch: bool) -> u64 {
    if first_launch {
        SPLASH_FIRST_MS
    } else {
        SPLASH_REPEAT_MS
    }
}

struct Inner {
    started: Instant,
    /// How long the opening plays before it hands over (ms): the full
    /// splash on first launch, a short one after — see [`splash_ms`].
    splash_ms: Cell<u64>,
    last_pump: Cell<Option<Instant>>,
    flinging: Cell<bool>,
    swipe: Cell<Swipe>,
    next_id: Cell<u64>,
    recording: RefCell<Option<(u64, capture::Recording)>>,
    inbox: Arc<Inbox>,
    live: Arc<AtomicBool>,
    /// Page widgets, rebuilt only when the list of sessions changes, so a
    /// swipe moves the same widgets instead of making new ones every frame.
    pages: RefCell<(Vec<PathBuf>, Vec<WidgetNode>)>,
    /// The focused object last frame (to notice focus moving).
    last_focus: Cell<Option<vieww::RenderId>>,
    /// A pinch in progress: how far the fingers have moved in total, when
    /// they last moved, and whether it has already done its one thing.
    pinch: Cell<(f32, Option<Instant>, bool)>,
    /// When the kill switch was last read from disk.
    stop_polled: Cell<Instant>,
    /// This machine's settings, read at most every couple of seconds (the
    /// editors read them every frame they are open).
    config: RefCell<Option<(Instant, wright_runtime::config::Config)>>,
}

/// Everything the shell reads. Signals: reading one in a build subscribes
/// that region; writing one rebuilds exactly the readers.
#[derive(Clone)]
pub struct Ui {
    pub rt: vieww::element::Runtime,
    pub mode: Signal<Mode>,
    pub accent: Signal<Color>,
    pub sessions: Signal<Vec<Session>>,
    pub saved: Signal<Vec<PathBuf>>,
    /// 0 = Home, 1..=n = sessions, n + 1 = a new session.
    pub page: Signal<usize>,
    /// Sideways finger offset while swiping, in pixels.
    pub drag: Signal<f32>,
    pub dragging: Signal<bool>,
    /// The speed a swipe was let go at, px/s, and a count of releases: the
    /// page row's spring takes the speed once per release.
    pub swipe_kick: Signal<(u64, f32)>,
    pub overview: Signal<bool>,
    pub engine: Signal<EngineView>,
    /// The session card is picked up (held still, then dragged): it lifts
    /// and follows the hand as it turns over to the engine and back.
    pub lifted: Signal<bool>,
    /// How far the lifted card has been dragged, px (either way turns it).
    pub flip_drag: Signal<f32>,
    pub selected: Signal<Option<String>>,
    pub settings: Signal<bool>,
    pub help: Signal<bool>,
    pub toast: Signal<Option<Toast>>,
    /// The crash report from last time, until it is opened or dismissed.
    pub crashed: Signal<Option<PathBuf>>,
    /// Seconds since start, ticked only while something is live.
    pub clock: Signal<f32>,
    pub splash: Signal<bool>,
    pub mic_level: Signal<f32>,
    /// The placeholder of the text field that has keyboard focus, if any.
    /// A vieww field draws its caret unless told not to, and does not know
    /// whether it is focused; the shell does, so it tells each field.
    pub typing: Signal<Option<String>>,
    /// The kill switch, as last read (it is a file other processes —
    /// `wright stop`, the background service — can pull too): its reason.
    pub stopped: Signal<Option<String>>,
    pub home: Composer,
    pub fresh: Composer,
    pub form: settings::Form,
    pub home_scroll: kit::ScrollState,
    pub engine_scroll: kit::ScrollState,
    /// The Engine view's side panel (inspector or editor) scrolls on its own.
    pub panel_scroll: kit::ScrollState,
    /// The Help sheet's list of gestures and shortcuts.
    pub help_scroll: kit::ScrollState,
    /// The Engine view's edit mode: cards can be changed, added, removed.
    pub editing_plan: Signal<bool>,
    /// The library menu is open.
    pub library_open: Signal<bool>,
    /// The agent editor's text fields, and which agent they hold.
    pub name_field: Signal<TextEditingValue>,
    pub goal_field: Signal<TextEditingValue>,
    pub fields_for: Signal<Option<String>>,
    pub size: Rc<Cell<Size>>,
    /// The quality governor: how much motion and effect this computer is
    /// asked to draw (`vieww_platform_winit::governor`). The window installs
    /// it; headless (tests, snapshots) it governs nothing.
    pub quality: vieww_platform_winit::QualityGovernor,
    /// Who decides: the governor, or a level pinned in Settings.
    pub quality_choice: Signal<vieww_platform_winit::QualityChoice>,
    /// The governor's one-line state, refreshed when it changes, so the
    /// Appearance page can say what is in force and why.
    pub quality_now: Signal<String>,
    inner: Rc<Inner>,
}

impl std::fmt::Debug for Ui {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Ui")
    }
}

impl Ui {
    /// Pick the opening's length: full on the first launch, short after.
    pub fn choose_splash(&self, first_launch: bool) {
        self.inner.splash_ms.set(splash_ms(first_launch));
    }

    /// How long the opening plays, in ms.
    pub fn splash_len(&self) -> u64 {
        self.inner.splash_ms.get()
    }

    pub fn new(
        rt: &vieww::element::Runtime,
        project: Option<PathBuf>,
        live: Arc<AtomicBool>,
    ) -> Ui {
        // Headless: a governor over the full profile that nothing feeds.
        Ui::with_quality(
            rt,
            project,
            live,
            vieww_platform_winit::QualityGovernor::over(vieww::foundation::QualityProfile::HIGH),
        )
    }

    /// As [`new`](Self::new), with the governor the window installed.
    pub fn with_quality(
        rt: &vieww::element::Runtime,
        project: Option<PathBuf>,
        live: Arc<AtomicBool>,
        quality: vieww_platform_winit::QualityGovernor,
    ) -> Ui {
        let (mode, accent) = theme::load();
        let mut open = store::read_list("ui-open");
        let mut saved = store::read_list("ui-saved");
        let mut page = 0;
        if let Some(p) = project {
            if let Some(i) = open.iter().position(|o| o == &p) {
                page = i + 1;
            } else {
                open.insert(0, p.clone());
                page = 1;
            }
            saved.retain(|s| s != &p);
        }
        saved.retain(|s| !open.contains(s));
        let next_id = Cell::new(10);
        let id = || {
            let v = next_id.get();
            next_id.set(v + 1);
            v
        };
        let sessions: Vec<Session> = open
            .iter()
            .map(|p| Session::open(rt, p.clone(), id()))
            .collect();
        let ui = Ui {
            rt: rt.clone(),
            mode: rt.signal(mode),
            accent: rt.signal(accent),
            sessions: rt.signal(sessions),
            saved: rt.signal(saved),
            page: rt.signal(page),
            drag: rt.signal(0.0),
            dragging: rt.signal(false),
            lifted: rt.signal(false),
            flip_drag: rt.signal(0.0),
            swipe_kick: rt.signal((0, 0.0)),
            overview: rt.signal(false),
            engine: rt.signal(EngineView::Hidden),
            selected: rt.signal(None),
            settings: rt.signal(false),
            help: rt.signal(false),
            toast: rt.signal(None),
            crashed: rt.signal(wright_runtime::crash::unseen(&wright_runtime::crash::dir())),
            clock: rt.signal(0.0),
            splash: rt.signal(true),
            mic_level: rt.signal(0.0),
            typing: rt.signal(None),
            stopped: rt.signal(wright_runtime::killswitch::current().map(|s| s.reason)),
            home: Composer::new(rt, 1),
            fresh: Composer::new(rt, 2),
            form: settings::Form::new(rt),
            home_scroll: kit::ScrollState::new(rt),
            engine_scroll: kit::ScrollState::new(rt),
            panel_scroll: kit::ScrollState::new(rt),
            help_scroll: kit::ScrollState::new(rt),
            editing_plan: rt.signal(false),
            library_open: rt.signal(false),
            name_field: rt.signal(TextEditingValue::new("")),
            goal_field: rt.signal(TextEditingValue::new("")),
            fields_for: rt.signal(None),
            size: Rc::new(Cell::new(Size::new(1280.0, 800.0))),
            quality_choice: rt.signal(quality.choice()),
            quality_now: rt.signal(quality_sentence(&quality)),
            quality,
            inner: Rc::new(Inner {
                started: Instant::now(),
                splash_ms: Cell::new(SPLASH_FIRST_MS),
                last_pump: Cell::new(None),
                flinging: Cell::new(false),
                swipe: Cell::new(Swipe::default()),
                next_id,
                recording: RefCell::new(None),
                inbox: Arc::new(Inbox::default()),
                live,
                pages: RefCell::new((Vec::new(), Vec::new())),
                last_focus: Cell::new(None),
                pinch: Cell::new((0.0, None, false)),
                stop_polled: Cell::new(Instant::now()),
                config: RefCell::new(None),
            }),
        };
        ui.persist();
        // Headless (snapshots, tests): a pasteboard only this process sees.
        // The window replaces it with the system one right after.
        kit::init_copy(rt, Rc::new(vieww::foundation::MemoryClipboard::new()));
        ui
    }

    /// Whether the focused text field is the one with this placeholder.
    pub fn is_typing_in(&self, placeholder: &str) -> bool {
        self.typing.get().as_deref() == Some(placeholder)
    }

    /// This machine's settings (re-read when older than two seconds, or
    /// after [`forget_config`](Self::forget_config)).
    pub fn machine_config(&self) -> wright_runtime::config::Config {
        let mut c = self.inner.config.borrow_mut();
        match c.as_ref() {
            Some((at, cfg)) if at.elapsed() < Duration::from_secs(2) => cfg.clone(),
            _ => {
                let cfg = wright_runtime::config::Config::load()
                    .unwrap_or_else(|_| wright_runtime::config::Config::builtin());
                *c = Some((Instant::now(), cfg.clone()));
                cfg
            }
        }
    }

    /// Settings changed on disk: read them again next time.
    pub fn forget_config(&self) {
        *self.inner.config.borrow_mut() = None;
    }

    pub fn pal(&self) -> Pal {
        theme::palette(self.mode.get(), self.accent.get())
    }

    fn new_id(&self) -> u64 {
        let v = self.inner.next_id.get();
        self.inner.next_id.set(v + 1);
        v
    }

    pub fn page_count(&self) -> usize {
        self.sessions.get().len() + 2
    }

    pub fn current_session(&self) -> Option<Session> {
        let page = self.page.get();
        let sessions = self.sessions.get();
        if page >= 1 && page <= sessions.len() {
            Some(sessions[page - 1].clone())
        } else {
            None
        }
    }

    /// The composer on the page in view (where dropped files go).
    pub fn current_composer(&self) -> Composer {
        let page = self.page.get();
        match self.current_session() {
            Some(s) => s.composer,
            None if page == 0 => self.home.clone(),
            None => self.fresh.clone(),
        }
    }

    fn composer_by_id(&self, id: u64) -> Option<Composer> {
        if self.home.id == id {
            return Some(self.home.clone());
        }
        if self.fresh.id == id {
            return Some(self.fresh.clone());
        }
        self.sessions
            .get()
            .into_iter()
            .map(|s| s.composer)
            .find(|c| c.id == id)
    }

    /// The page widgets, one per page, rebuilt only when sessions change.
    pub fn pages(&self) -> Vec<WidgetNode> {
        let sessions = self.sessions.get();
        let key: Vec<PathBuf> = sessions.iter().map(|s| (*s.project).clone()).collect();
        let mut cache = self.inner.pages.borrow_mut();
        if cache.0 != key || cache.1.is_empty() {
            let mut nodes = vec![home::home(self)];
            nodes.extend(sessions.iter().map(|s| thread::page(self, s)));
            nodes.push(home::fresh(self));
            *cache = (key, nodes);
        }
        cache.1.clone()
    }

    // ── navigation ───────────────────────────────────────────────

    pub fn go(&self, page: usize) {
        let page = page.min(self.page_count() - 1);
        self.drag.set(0.0);
        self.dragging.set(false);
        self.selected.set(None);
        if page != self.page.get() {
            self.page.set(page);
        }
    }

    pub fn set_engine(&self, v: EngineView) {
        if v != EngineView::Hidden && self.overview.get() {
            self.overview.set(false);
        }
        if v == EngineView::Hidden {
            self.selected.set(None);
            self.editing_plan.set(false);
        }
        self.engine.set(v);
    }

    /// The card was held still and is picked up. Not in the overview (a
    /// grid of cards, not one) or under an open sheet.
    pub fn pick_up_card(&self) {
        if self.overview.get() || self.settings.get() || self.help.get() || self.splash.get() {
            return;
        }
        self.flip_drag.set(0.0);
        self.lifted.set(true);
    }

    /// The picked-up card moved `dx` px.
    pub fn drag_card(&self, dx: f32) {
        if self.lifted.get() {
            self.flip_drag.set(self.flip_drag.get() + dx);
        }
    }

    /// The card is put down: over to the other side if it was turned past
    /// half way or flung, back where it was otherwise.
    pub fn put_down_card(&self, velocity_x: f32) {
        if !self.lifted.get() {
            return;
        }
        let width = self.size.get().width;
        let side = if self.engine.get() == EngineView::Hidden {
            0.0
        } else {
            1.0
        };
        let turned = shell::flip_progress(side, self.flip_drag.get(), width, true);
        let moved = (turned - side).abs();
        let flung = velocity_x.abs() >= shell::FLIP_FLING
            && (self.flip_drag.get() == 0.0
                || velocity_x.signum() == self.flip_drag.get().signum());
        self.lifted.set(false);
        self.flip_drag.set(0.0);
        if moved > 0.5 || (flung && moved > 0.05) {
            self.set_engine(if side < 0.5 {
                EngineView::Open
            } else {
                EngineView::Hidden
            });
        }
    }

    pub fn set_overview(&self, on: bool) {
        if on {
            self.engine.set(EngineView::Hidden);
        }
        self.overview.set(on);
    }

    /// Pin how much motion and effect the window draws, or hand the choice
    /// back to the governor. Remembered between launches.
    pub fn set_quality(&self, choice: vieww_platform_winit::QualityChoice) {
        self.quality.choose(choice);
        store::set_quality_choice(choice);
        self.quality_choice.set(choice);
        self.quality_now.set(quality_sentence(&self.quality));
    }

    pub fn set_look(&self, mode: Mode, accent: Color) {
        if mode != self.mode.get() {
            self.mode.set(mode);
        }
        if accent != self.accent.get() {
            self.accent.set(accent);
        }
        theme::save(mode, accent);
    }

    pub fn open_settings(&self) {
        self.form.reload(
            self.current_session()
                .map(|s| (*s.project).clone())
                .as_deref(),
        );
        self.form.message.set(String::new());
        self.settings.set(true);
    }

    /// The kill switch: nothing runs, sends or fetches anywhere on this
    /// machine until it is released.
    pub fn stop_everything(&self, reason: &str) {
        match wright_runtime::killswitch::engage(reason, "window") {
            Ok(s) => {
                self.stopped.set(Some(s.reason));
                self.say(
                    "Stopped everything. Nothing runs until you start again.",
                    None,
                );
            }
            Err(e) => self.say(format!("Could not stop: {e}"), None),
        }
    }

    pub fn start_again(&self) {
        match wright_runtime::killswitch::release() {
            Ok(_) => {
                self.stopped.set(None);
                self.say("Started again. Schedules fire as before.", None);
            }
            Err(e) => self.say(format!("Could not start: {e}"), None),
        }
    }

    /// Settings, on the page that lists Wright's agents and tools.
    pub fn open_agents_and_tools(&self) {
        self.help.set(false);
        self.open_settings();
        self.form.tab.set(settings::Tab::AgentsTools);
        self.form.scroll.offset.set(0.0);
    }

    /// The crash notice was answered: it is not shown again for that crash.
    pub fn dismiss_crash(&self) {
        wright_runtime::crash::mark_seen(&wright_runtime::crash::dir());
        self.crashed.set(None);
    }

    fn say(&self, text: impl Into<String>, undo: Option<PathBuf>) {
        self.toast.set(Some(Toast {
            text: text.into(),
            undo,
            until: Instant::now() + Duration::from_secs(6),
        }));
    }

    // ── sessions ─────────────────────────────────────────────────

    fn persist(&self) {
        let open: Vec<PathBuf> = self
            .sessions
            .get()
            .iter()
            .map(|s| (*s.project).clone())
            .collect();
        store::write_list("ui-open", &open);
        store::write_list("ui-saved", &self.saved.get());
    }

    /// Home's or the new-session page's composer: make a folder, open a
    /// session on it, and send the description.
    pub fn start_session_from(&self, c: &Composer) {
        let text = c.prompt.get().text;
        if text.trim().is_empty() && c.files.get().is_empty() {
            return;
        }
        let dir = match store::new_project_dir(&text) {
            Ok(d) => d,
            Err(e) => return self.say(e, None),
        };
        let Some(message) = c.take_message(Some(&dir)) else {
            return;
        };
        let s = Session::open(&self.rt, dir, self.new_id());
        self.sessions.update(|v| v.push(s.clone()));
        self.persist();
        self.go(self.sessions.get().len());
        s.say(message);
    }

    /// Close session `i` (0-based) into Saved. Nothing stops: its history,
    /// schedules and folder stay exactly as they were.
    pub fn close_session(&self, i: usize) {
        let sessions = self.sessions.get();
        let Some(s) = sessions.get(i) else { return };
        let path = (*s.project).clone();
        let title = s.title();
        self.sessions.update(|v| {
            v.remove(i);
        });
        self.saved.update(|v| {
            v.retain(|p| p != &path);
            v.insert(0, path.clone());
        });
        let page = self.page.get();
        if page > i + 1 || page > self.sessions.get().len() {
            self.page.set(
                page.saturating_sub(1)
                    .max(if self.sessions.get().is_empty() { 0 } else { 1 }),
            );
        }
        self.persist();
        self.say(format!("{title} closed into Saved"), Some(path));
    }

    /// Bring a saved session back, at the end of the row.
    pub fn reopen(&self, path: &Path) {
        self.toast.set(None);
        let sessions = self.sessions.get();
        if let Some(i) = sessions.iter().position(|s| *s.project == path) {
            return self.go(i + 1);
        }
        self.saved.update(|v| v.retain(|p| p != path));
        if !path.is_dir() {
            self.persist();
            return self.say(format!("{} no longer exists", path.display()), None);
        }
        self.sessions
            .update(|v| v.push(Session::open(&self.rt, path.to_path_buf(), self.new_id())));
        self.persist();
        self.overview.set(false);
        self.go(self.sessions.get().len());
    }

    pub fn reopen_last(&self) {
        if let Some(p) = self.saved.get().first().cloned() {
            self.reopen(&p);
        }
    }

    // ── swiping ──────────────────────────────────────────────────

    /// Two fingers on a trackpad (or a sideways wheel): follow the fingers,
    /// then settle on a page.
    pub fn on_wheel(&self, e: ScrollEvent) {
        if self.overview.get()
            || self.settings.get()
            || self.help.get()
            || self.engine.get() != EngineView::Hidden
        {
            return;
        }
        let (dx, dy) = (e.delta.dx, e.delta.dy);
        if dx.abs() <= dy.abs() * 1.2 {
            return;
        }
        let now = Instant::now();
        let mut sw = self.inner.swipe.get();
        if let Some(until) = sw.lock_until {
            if now < until {
                sw.lock_until = Some(now + Duration::from_millis(220));
                self.inner.swipe.set(sw);
                return;
            }
        }
        let w = self.size.get().width.max(1.0);
        let (page, last) = (self.page.get(), self.page_count() - 1);
        let mut d = self.drag.get() + dx;
        if (page == 0 && d > 0.0) || (page == last && d < 0.0) {
            d = d.signum() * d.abs().min(200.0) * 0.5;
        }
        self.drag.set(d.clamp(-0.6 * w, 0.6 * w));
        if !self.dragging.get() {
            self.dragging.set(true);
        }
        if let Some(prev) = sw.last {
            let dt = now.duration_since(prev).as_secs_f32().max(1.0 / 240.0);
            sw.vel = 0.6 * sw.vel + 0.4 * (dx / dt).clamp(-8000.0, 8000.0);
        }
        sw.last = Some(now);
        self.inner.swipe.set(sw);
        if d.abs() > 0.3 * w {
            self.commit_swipe();
        }
    }

    /// A trackpad pinch: fingers together shows every session (the
    /// overview), apart again goes back to the one you were on. One pinch
    /// does one thing; a pause or lifting the fingers starts the next.
    pub fn on_pinch(&self, p: vieww_platform_winit::Pinch) -> bool {
        use vieww_platform_winit::PinchPhase;
        /// How far the fingers move before it counts: a deliberate pinch,
        /// not a palm resting on the pad.
        const ENOUGH: f32 = 0.12;
        if self.settings.get() || self.help.get() || self.splash.get() {
            return false;
        }
        let now = Instant::now();
        let (mut total, last, mut done) = self.inner.pinch.get();
        if p.phase == PinchPhase::Started
            || last.is_none_or(|t| now.duration_since(t) > Duration::from_millis(350))
        {
            (total, done) = (0.0, false);
        }
        total += p.delta;
        let mut changed = false;
        if !done {
            if total <= -ENOUGH && !self.overview.get() {
                self.set_overview(true);
                (done, changed) = (true, true);
            } else if total >= ENOUGH && self.overview.get() {
                self.set_overview(false);
                (done, changed) = (true, true);
            }
        }
        self.inner.pinch.set(if p.phase == PinchPhase::Ended {
            (0.0, None, false)
        } else {
            (total, Some(now), done)
        });
        changed
    }

    fn commit_swipe(&self) {
        let w = self.size.get().width.max(1.0);
        let (d, page) = (self.drag.get(), self.page.get());
        let target = if d < -0.12 * w {
            page + 1
        } else if d > 0.12 * w && page > 0 {
            page - 1
        } else {
            page
        };
        let mut sw = self.inner.swipe.get();
        // The page keeps the swipe's speed as it settles.
        let (seq, _) = self.swipe_kick.get();
        self.swipe_kick.set((seq + 1, sw.vel));
        sw.vel = 0.0;
        sw.last = None;
        if target != page {
            sw.lock_until = Some(Instant::now() + Duration::from_millis(380));
        }
        self.inner.swipe.set(sw);
        self.go(target);
    }

    // ── voice and files ──────────────────────────────────────────

    pub fn start_voice(&self, c: &Composer) {
        if self.inner.recording.borrow().is_some() {
            return;
        }
        match capture::Recording::start() {
            Ok(r) => {
                *self.inner.recording.borrow_mut() = Some((c.id, r));
                c.voice.set(Voice::Listening);
            }
            Err(e) => c
                .voice
                .set(Voice::Failed(format!("The mic didn't start: {e}"))),
        }
    }

    pub fn stop_voice(&self, c: &Composer) {
        let Some((id, rec)) = self.inner.recording.borrow_mut().take() else {
            return;
        };
        c.voice.set(Voice::Transcribing);
        self.mic_level.set(0.0);
        let speech = rec.finish();
        let inbox = Arc::clone(&self.inner.inbox);
        let wake = WakeHandle::current();
        std::thread::spawn(move || {
            let r = if speech.len() < (wright_runtime::voice::RATE / 4) as usize {
                Err(
                    "That was too short to hear anything — hold the mic a little longer."
                        .to_string(),
                )
            } else {
                wright_runtime::config::Config::load().and_then(|cfg| {
                    wright_runtime::voice::transcribe(&cfg, &wright_runtime::voice::wav(&speech))
                })
            };
            inbox
                .voice
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .push((id, r));
            wake.wake();
        });
    }

    pub fn pick(&self, c: &Composer, folder: bool) {
        c.menu.set(false);
        let (id, inbox, wake) = (c.id, Arc::clone(&self.inner.inbox), WakeHandle::current());
        std::thread::spawn(move || {
            let r = picker::pick(folder);
            inbox
                .picked
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .push((id, r));
            wake.wake();
        });
    }

    // ── every frame ──────────────────────────────────────────────

    /// Before each frame: drain workers into signals, settle a swipe whose
    /// fingers lifted, tick the clock while anything is live.
    pub fn pump(&self, driver: &mut FrameDriver) {
        let now = Instant::now();
        let dt = self
            .inner
            .last_pump
            .replace(Some(now))
            .map_or(0.016, |t| now.duration_since(t).as_secs_f32().min(0.05));
        if kit::step_flings(dt) {
            self.inner.flinging.set(true);
        } else {
            self.inner.flinging.set(false);
        }
        // What the governor settled on, for the Appearance page. Compared
        // first: a signal written every frame would rebuild its readers
        // every frame.
        let quality = quality_sentence(&self.quality);
        if quality != self.quality_now.peek() {
            self.quality_now.set(quality);
        }
        for s in self.sessions.get() {
            s.pump();
        }
        self.form.pump();
        let voice = std::mem::take(
            &mut *self
                .inner
                .inbox
                .voice
                .lock()
                .unwrap_or_else(|p| p.into_inner()),
        );
        for (id, r) in voice {
            if let Some(c) = self.composer_by_id(id) {
                match r {
                    Ok(text) if !text.is_empty() => {
                        c.insert_text(&text);
                        c.voice.set(Voice::Idle);
                        // Voice-first (the memo's item 6): on Home — and
                        // on the new-session page — speech alone STARTS
                        // the session. The person spoke their project;
                        // the interview begins from their words, and
                        // the Confirm Gate still guards everything that
                        // runs. Nothing else changes: typing still needs
                        // the send button, because a keyboard is a
                        // decision already made.
                        if id == self.home.id || id == self.fresh.id {
                            self.start_session_from(&c);
                        }
                    }
                    Ok(_) => c.voice.set(Voice::Failed(
                        "No words came through — try again a little closer to the mic.".into(),
                    )),
                    Err(e) => c.voice.set(Voice::Failed(e)),
                }
            }
        }
        let picked = std::mem::take(
            &mut *self
                .inner
                .inbox
                .picked
                .lock()
                .unwrap_or_else(|p| p.into_inner()),
        );
        for (id, r) in picked {
            match (self.composer_by_id(id), r) {
                (Some(c), Ok(paths)) => c.attach(&paths),
                (_, Err(e)) => self.say(e, None),
                _ => {}
            }
        }
        let dropped = driver.take_dropped_files();
        if !dropped.is_empty() {
            self.current_composer().attach(dropped.paths());
        }
        if driver.focused().is_none() {
            driver.focus_next(true);
        }
        let focused = driver.focused();
        if focused != self.inner.last_focus.get() {
            self.inner.last_focus.set(focused);
            // Only text fields have a caret; their placeholder is their label.
            let typing = focused.and_then(|id| {
                let tree = driver.semantics();
                tree.node(id)
                    .filter(|n| n.role == vieww::Role::TextField)
                    .map(|n| n.label.clone().unwrap_or_default())
            });
            if typing != self.typing.get() {
                self.typing.set(typing);
            }
        }

        let now = Instant::now();
        // The kill switch can be pulled from anywhere (a terminal, the
        // service): look at it about once a second.
        if now.duration_since(self.inner.stop_polled.get()) > Duration::from_millis(900) {
            self.inner.stop_polled.set(now);
            let s = wright_runtime::killswitch::current().map(|s| s.reason);
            if s != self.stopped.get() {
                self.stopped.set(s);
            }
        }
        if self.dragging.get() {
            if let Some(last) = self.inner.swipe.get().last {
                if now.duration_since(last) > Duration::from_millis(150) {
                    self.commit_swipe();
                }
            }
        }
        if self.splash.get()
            && self.inner.started.elapsed()
                > Duration::from_millis(self.inner.splash_ms.get() + 100)
        {
            self.splash.set(false);
        }
        if let Some(t) = self.toast.get() {
            if now > t.until {
                self.toast.set(None);
            }
        }
        if let Some((_, rec)) = self.inner.recording.borrow().as_ref() {
            self.mic_level.set(rec.level());
        }
        let busy = self.sessions.get().iter().any(|s| {
            s.running.get()
                || s.exporting.get().is_some()
                || s.pending.get().is_some()
                || s.status().1 == session::Tone::Live
        });
        let live = busy
            || self.inner.flinging.get()
            || self.splash.get()
            || self.dragging.get()
            || self.engine.get() != EngineView::Hidden
            || self.inner.recording.borrow().is_some()
            || self.toast.get().is_some();
        self.inner.live.store(live, Ordering::Relaxed);
        if live {
            self.clock.set(self.inner.started.elapsed().as_secs_f32());
        }
    }

    // ── keys ─────────────────────────────────────────────────────

    /// Shortcuts. A text field takes typing first; only keys it did not
    /// want arrive here.
    pub fn handle_key(&self, e: &KeyEvent) -> bool {
        // Any key skips the opening (WR-01), and is not also acted on.
        if self.splash.get() && e.is_down() {
            self.splash.set(false);
            return true;
        }
        let space = matches!(&e.key, LogicalKey::Named(NamedKey::Space))
            || matches!(&e.key, LogicalKey::Character(c) if c == " ");
        if !e.is_down() {
            if space && self.engine.get() == EngineView::Peek {
                self.set_engine(EngineView::Hidden);
                return true;
            }
            return false;
        }
        let shortcut = e.modifiers.is_shortcut(TargetPlatform::current());
        if space {
            if !e.repeat && self.engine.get() == EngineView::Hidden && !self.settings.get() {
                self.set_engine(EngineView::Peek);
            }
            return true;
        }
        // Keyboard paging for whatever page is showing (WR-01): the open
        // session's transcript, else Home.
        if !shortcut && !self.settings.get() && !self.help.get() {
            let target = || {
                self.current_session()
                    .map_or_else(|| self.home_scroll.clone(), |s| s.scroll.clone())
            };
            match &e.key {
                LogicalKey::Named(NamedKey::PageDown) => {
                    target().page(1.0);
                    return true;
                }
                LogicalKey::Named(NamedKey::PageUp) => {
                    target().page(-1.0);
                    return true;
                }
                _ => {}
            }
        }
        match &e.key {
            LogicalKey::Named(NamedKey::Escape) => {
                if self.help.get() {
                    self.help.set(false);
                } else if self.settings.get() {
                    self.settings.set(false);
                } else if self.current_session().is_some_and(|s| s.receipt_open.get()) {
                    // The receipt's evidence reads best without the rest
                    // of the window behind it; Esc puts the window back.
                    if let Some(s) = self.current_session() {
                        s.receipt_open.set(false);
                    }
                } else if self.selected.get().is_some() {
                    self.selected.set(None);
                } else if self.engine.get() != EngineView::Hidden {
                    self.set_engine(EngineView::Hidden);
                } else if self.overview.get() {
                    self.set_overview(false);
                } else if self
                    .current_session()
                    .is_some_and(|s| s.pending.get().is_some())
                {
                    // A reply on its way is the deepest thing open on the
                    // page; backing out of it is stopping it. The composer's
                    // stop button is the mouse path, this is the keyboard's.
                    if let Some(s) = self.current_session() {
                        s.stop_reply();
                    }
                } else {
                    return false;
                }
                true
            }
            LogicalKey::Named(NamedKey::ArrowRight) if e.modifiers.is_empty() => {
                self.go(self.page.get() + 1);
                true
            }
            LogicalKey::Named(NamedKey::ArrowLeft) if e.modifiers.is_empty() => {
                self.go(self.page.get().saturating_sub(1));
                true
            }
            LogicalKey::Named(NamedKey::Enter) if self.overview.get() => {
                self.set_overview(false);
                true
            }
            LogicalKey::Character(c) => {
                let c = c.to_lowercase();
                match (shortcut, e.modifiers.shift(), c.as_str()) {
                    (true, _, ",") => self.open_settings(),
                    (true, true, "t") => self.reopen_last(),
                    (true, false, "w") => {
                        if let Some(i) = self
                            .page
                            .get()
                            .checked_sub(1)
                            .filter(|i| *i < self.sessions.get().len())
                        {
                            self.close_session(i);
                        }
                    }
                    (false, _, "e") => self.set_engine(match self.engine.get() {
                        EngineView::Open => EngineView::Hidden,
                        _ => EngineView::Open,
                    }),
                    (false, _, "o") => self.set_overview(!self.overview.get()),
                    (false, _, "?") => self.help.set(!self.help.get()),
                    _ => return false,
                }
                true
            }
            _ => false,
        }
    }
}

// ── entry points ─────────────────────────────────────────────────

pub fn main(args: &[String]) -> i32 {
    let mut project: Option<PathBuf> = None;
    let mut snapshot: Option<PathBuf> = None;
    let mut icon: Option<PathBuf> = None;
    let mut icon_size = 1024u32;
    let mut padded = false;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--snapshot" => {
                snapshot = args.get(i + 1).map(PathBuf::from);
                i += 2;
            }
            "--icon" => {
                icon = args.get(i + 1).map(PathBuf::from);
                i += 2;
            }
            "--size" => {
                icon_size = args.get(i + 1).and_then(|s| s.parse().ok()).unwrap_or(1024);
                i += 2;
            }
            "--padded" => {
                padded = true;
                i += 1;
            }
            other => {
                let dir = crate::cmd::project_dir(Some(other));
                project = Some(dir.canonicalize().unwrap_or(dir));
                i += 1;
            }
        }
    }
    let done = |r: Result<String, String>| match r {
        Ok(msg) => {
            println!("{msg}");
            0
        }
        Err(e) => {
            eprintln!("error: {e}");
            1
        }
    };
    if let Some(path) = icon {
        return done(
            shell::render_icon(&path, icon_size, padded)
                .map(|_| format!("wrote {}", path.display())),
        );
    }
    match snapshot {
        Some(dir) => done(
            shell::snapshots(project.as_deref(), &dir)
                .map(|n| format!("wrote {n} screens to {}", dir.display())),
        ),
        None => window(project),
    }
}

/// A double-clicked app on Windows starts with a console window of its
/// own; let it go (a console shared with a terminal is kept, so
/// `wright ui` from a shell still prints).
#[cfg(target_os = "windows")]
fn release_private_console() {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetConsoleProcessList(list: *mut u32, count: u32) -> u32;
        fn FreeConsole() -> i32;
    }
    let mut ids = [0u32; 4];
    // SAFETY: plain Win32 calls with a valid buffer of the stated length.
    unsafe {
        if GetConsoleProcessList(ids.as_mut_ptr(), ids.len() as u32) <= 1 {
            FreeConsole();
        }
    }
}

fn window(project: Option<PathBuf>) -> i32 {
    #[cfg(target_os = "windows")]
    release_private_console();
    // The brand's place at the top of the window is the title bar itself —
    // the strip that carries the minimise and close buttons: its text is the
    // name, and the icon rendered below is the mark, drawn beside it on the
    // platforms that put a picture there (Windows and X11, in the bar;
    // macOS, the Dock). The shell's own top bar, one strip down, starts with
    // the page title — it does not repeat the brand.
    // Quality follows the frames this computer draws, the power it is on and
    // what the person chose in Settings (`vieww_platform_winit::governor`).
    let quality = vieww_platform_winit::QualityGovernor::new();
    if std::env::var_os("VIEWW_QUALITY").is_none() {
        quality.choose(store::quality_choice());
    }
    let app = vieww_platform_winit::App::new()
        .title("wright")
        .size(Size::new(1280.0, 800.0))
        // The smallest window every screen and sheet is checked at
        // (`ui::tests::everything_fits_from_the_smallest_window_up`).
        .min_size(MIN_WINDOW)
        .govern_quality(&quality);
    let app = match shell::window_icon() {
        Some(icon) => app.icon(icon),
        None => app,
    };
    let waker = app.waker();
    APP_WAKER.with_borrow_mut(|w| *w = Some(waker.clone()));
    let live = Arc::new(AtomicBool::new(true));
    {
        // The frame clock for live things (spinners, marching edges, the
        // mic meter): ~30 wakes a second, and none while nothing is live.
        let live = Arc::clone(&live);
        std::thread::spawn(move || loop {
            std::thread::sleep(Duration::from_millis(33));
            if live.load(Ordering::Relaxed) {
                waker.wake();
            }
        });
    }
    // The platform's services above the root: the system pasteboard is
    // what makes cut, copy and paste work in every text field (and the
    // Copy buttons). Without this the fields had nowhere to send Ctrl+C.
    let registry = vieww_platform_winit::services::platform();
    let clipboard: Option<Rc<dyn vieww::foundation::Clipboard>> =
        registry.get::<dyn vieww::foundation::Clipboard>();
    let services = vieww::foundation::SharedServices::new(registry);
    let ui: Rc<RefCell<Option<Ui>>> = Rc::new(RefCell::new(None));
    let for_hook = Rc::clone(&ui);
    let for_pinch = Rc::clone(&ui);
    let result = app
        .on_pinch(move |p| for_pinch.borrow().as_ref().is_some_and(|u| u.on_pinch(p)))
        .before_frame(move |driver| {
            if let Some(u) = for_hook.borrow().as_ref() {
                u.pump(driver);
            }
        })
        .run(move |driver| {
            shell::register(driver);
            let u = Ui::with_quality(driver.elements().runtime(), project, live, quality);
            u.choose_splash(store::first_launch());
            if let Some(c) = clipboard.clone() {
                kit::init_copy(driver.elements().runtime(), c);
            }
            *ui.borrow_mut() = Some(u.clone());
            driver.set_root(Inherited::new(services.clone(), shell::root(&u)));
        });
    match result {
        Ok(_) => 0,
        Err(e) => {
            eprintln!("error: could not open a window ({e}). Use the CLI (`wright help`), or `wright ui --snapshot <dir>` for pictures.");
            1
        }
    }
}

/// The smallest window Wright lays out for: half of a 1920-wide screen. Every
/// screen and sheet fits from here up, and the window cannot be dragged
/// smaller.
pub const MIN_WINDOW: Size = Size::new(960.0, 600.0);

/// What the governor is doing, as a sentence for the Appearance page.
fn quality_sentence(quality: &vieww_platform_winit::QualityGovernor) -> String {
    use vieww_platform_winit::{QualityLevel, QualityReason};
    let level = match quality.level() {
        QualityLevel::Full => "Everything is on",
        QualityLevel::Lean => "Soft shadows and fades are off",
        QualityLevel::Still => "Soft shadows, fades and sliding pages are off",
    };
    let why = match quality.reason() {
        QualityReason::Unconstrained => "this computer is drawing on time",
        QualityReason::Chosen => "you chose this",
        QualityReason::LateFrames => {
            "this computer was drawing late, and it will try again when there is room"
        }
        QualityReason::SavingPower => "this computer is saving power",
        QualityReason::Hot => "this computer is running hot",
    };
    let mut sentence = format!("{level}: {why}.");
    let automatic = quality.choice() == vieww_platform_winit::QualityChoice::Automatic;
    if automatic && quality.conditions().on_battery {
        sentence += " On battery, idle motion is paused.";
    }
    sentence
}

#[cfg(test)]
mod tests;
