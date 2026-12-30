//! travelnn — trips planned from the leave you actually have.
//!
//! Other planners ask where and when. This one starts from the calendar: the
//! holidays, the weekend, the leaves left. It finds where a leave or two
//! turns a weekend into a week ([`leave::windows`]), plans a trip for those
//! days ([`plan::auto_plan`]) or lets the person build one, and shows it on
//! a map that works with no network at all ([`map`]).
//!
//! # Private by construction
//!
//! There is no account and no server. Everything the person tells the app is
//! one text file in its own folder ([`store`]). Friends and family plan
//! together by passing codes ([`share`]) that say which days are free and
//! not why. The only network use is fetching map detail tiles ([`tiles`]),
//! and only once the person points the app at a tile server.
//!
//! # How it moves
//!
//! `vieww_ui_kit::flow` and `sense`, as every app here: the five tabs are
//! pages swiped between; Trip, Offline and Import slide in and are swiped
//! back; lists arrive as a wave; controls sink and tick. The map follows the
//! finger, zooms about a pinch and glides when let go. The home scene leans
//! with the phone, and a shake reshuffles the auto plan. Reduced motion and
//! the low tier hold all of it still, and a still screen asks for no frames.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use vieww::element::{Runtime, ScrollController, Signal};
use vieww::foundation::{Color, FontWeight, Offset, Size, TextStyle};
use vieww::network::HttpClient;
use vieww::prelude::*;
use vieww::{ScrollPhysics, Ticker};
use vieww_ui_kit::sense::Tilt;

pub mod account;
pub mod cal;
pub mod dom;
pub mod files;
mod icons;
pub mod leave;
pub mod map;
mod mapview;
pub mod places;
pub mod plan;
mod screens;
pub mod share;
pub mod splash;
pub mod store;
pub mod tiles;

use cal::Day;
use leave::{Friend, Person, Window};
use map::{Detail, View, REGIONS};
use places::{Vibe, PLACES};
use plan::Trip;
pub use screens::{is_wide, Screen, TABS};
use store::Saved;
use tiles::{Download, Progress, TileStore};

/// The logical size the screens are drawn for (a 390×844 phone).
pub const SURFACE: Size = Size { width: 390.0, height: 844.0 };

// ---- tokens: paper, ink and a late sun ---------------------------------------

/// Chart paper.
pub const PAPER: Color = Color::rgb(0xF7, 0xF1, 0xE5);
pub const CARD: Color = Color::rgb(0xFF, 0xFD, 0xF8);
pub const EDGE: Color = Color::rgb(0xE2, 0xD7, 0xC2);
/// Navy ink: 12.6:1 on [`PAPER`].
pub const INK: Color = Color::rgb(0x1B, 0x2A, 0x41);
pub const MUTED: Color = Color::rgb(0x56, 0x63, 0x72);
/// Terracotta: every action.
pub const CORAL: Color = Color::rgb(0xB8, 0x3A, 0x22);
/// Sea teal: holidays, routes, "free".
pub const TEAL: Color = Color::rgb(0x0B, 0x6E, 0x6E);
/// The sun: decoration only, never text.
pub const SUN: Color = Color::rgb(0xE9, 0xA2, 0x3B);
pub const SEA: Color = Color::rgb(0xD3, 0xE8, 0xE6);
pub const LAND: Color = Color::rgb(0xF3, 0xE6, 0xC8);

/// Where what the person tells the app is kept, in words.
#[cfg(target_arch = "wasm32")]
pub const HERE: &str = "in this browser";
#[cfg(not(target_arch = "wasm32"))]
pub const HERE: &str = "on this phone";

/// Ambient motion, decided once from the tier and the accessibility setting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Motion {
    Ambient,
    /// A held frame: low tier, or reduced motion asked for.
    Still,
}

impl Motion {
    #[must_use]
    pub const fn gate(low_tier: bool, reduce_motion: bool) -> Self {
        if low_tier || reduce_motion {
            Self::Still
        } else {
            Self::Ambient
        }
    }
}

/// travelnn's skin for the shared kit.
#[must_use]
pub fn skin() -> vieww_ui_kit::Skin {
    vieww_ui_kit::Skin {
        accent_tint: Color::rgb(0xF8, 0xE2, 0xD8),
        danger: (Color::rgb(0xFB, 0xE9, 0xE6), Color::rgb(0x9C, 0x1F, 0x1F), Color::rgb(0xE9, 0xB8, 0xB0)),
        radius: 14.0,
        chip_radius: 20.0,
        badge_radius: 8.0,
        card_pad: (16.0, 14.0),
        press_dim: 0.15,
        toast_fill: INK,
        toast_ink: PAPER,
        ..vieww_ui_kit::Skin::base(PAPER, CARD, EDGE, CORAL, INK, MUTED)
    }
}

#[must_use]
pub fn style(size: f32, weight: FontWeight, color: Color, spacing: f32) -> TextStyle {
    TextStyle::new(size).weight(weight).color(color).letter_spacing(spacing)
}

/// The Geist faces, bundled.
#[must_use]
pub fn fonts() -> vieww::text::FontStore {
    const REGULAR: &[u8] = include_bytes!("../assets/fonts/vw-Geist-Regular.ttf");
    const MEDIUM: &[u8] = include_bytes!("../assets/fonts/vw-Geist-Medium.ttf");
    const BOLD: &[u8] = include_bytes!("../assets/fonts/vw-Geist-Bold.ttf");
    vieww::text::FontStore::with_application_faces(
        [REGULAR.to_vec(), MEDIUM.to_vec(), BOLD.to_vec()],
        Some("Geist"),
        Some("Geist"),
    )
}

#[must_use]
pub fn theme() -> ThemeData {
    ThemeData::light()
}

// ---- the map's motion ----------------------------------------------------------

/// The map between gestures: a glide to somewhere (fit the trip, show India)
/// or the coast after a fling. Asleep unless one of them is under way.
struct Glide {
    view: Signal<View>,
    target: Option<View>,
    /// Pixels a second, after a fling.
    velocity: Offset,
    last: Option<Duration>,
}

impl std::fmt::Debug for Glide {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Glide").field("target", &self.target).finish_non_exhaustive()
    }
}

impl Glide {
    /// Below this a fling has stopped, in pixels a second.
    const REST: f32 = 12.0;

    fn moving(&self) -> bool {
        self.target.is_some() || self.velocity.dx.hypot(self.velocity.dy) >= Self::REST
    }
}

impl Ticker for Glide {
    fn tick(&mut self, now: Duration) -> bool {
        let dt = self.last.map_or(0.016, |last| now.saturating_sub(last).as_secs_f32()).clamp(0.0, 0.05);
        self.last = Some(now);
        if let Some(target) = self.target {
            // Most of the way each frame: quick off the mark, soft landing.
            let step = self.view.peek().toward(&target, 1.0 - 0.000_02_f32.powf(dt));
            if step.close_to(&target) {
                self.view.set(target);
                self.target = None;
            } else {
                self.view.set(step);
            }
            return true;
        }
        if self.moving() {
            let mut view = self.view.peek();
            view.pan(Offset::new(self.velocity.dx * dt, self.velocity.dy * dt));
            self.view.set(view);
            let drag = 0.02_f32.powf(dt);
            self.velocity = Offset::new(self.velocity.dx * drag, self.velocity.dy * drag);
            return true;
        }
        self.last = None;
        false
    }

    fn is_animating(&self) -> bool {
        self.moving()
    }

    /// Reduced motion: arrive at once, and do not coast.
    fn settle(&mut self, _now: Duration) -> bool {
        let moved = self.moving();
        if let Some(target) = self.target.take() {
            self.view.set(target);
        }
        self.velocity = Offset::new(0.0, 0.0);
        self.last = None;
        moved
    }
}

// ---- downloads -------------------------------------------------------------------

/// The regions on their way to the phone.
struct Jobs {
    client: Option<Rc<dyn HttpClient>>,
    store: Option<Rc<TileStore>>,
    active: Vec<((usize, Detail), Download)>,
    last: Vec<((usize, Detail), Progress)>,
    /// Tiles fetched as the map is looked at.
    live: Download,
    /// Tiles that would not come, so they are not asked for every frame.
    refused: std::collections::HashSet<map::TileId>,
    rev: Signal<u64>,
}

impl std::fmt::Debug for Jobs {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Jobs").field("active", &self.active.len()).finish_non_exhaustive()
    }
}

impl Ticker for Jobs {
    fn tick(&mut self, _now: Duration) -> bool {
        let Some(store) = self.store.clone() else {
            return false;
        };
        let mut changed = store.land();
        let Some(client) = self.client.clone() else {
            if changed {
                self.rev.update(|r| *r += 1);
            }
            return changed;
        };
        for (_, download) in &mut self.active {
            changed |= download.step(&*client, &store);
        }
        if !self.live.finished() {
            changed |= self.live.step(&*client, &store);
            self.refused.extend(self.live.take_failed());
        }
        let (done, going): (Vec<_>, Vec<_>) = std::mem::take(&mut self.active).into_iter().partition(|(_, d)| d.finished());
        self.active = going;
        for (key, download) in done {
            self.last.retain(|(k, _)| *k != key);
            self.last.push((key, download.progress));
            store.refresh();
            changed = true;
        }
        if changed {
            self.rev.update(|r| *r += 1);
        }
        changed
    }

    fn is_animating(&self) -> bool {
        !self.active.is_empty() || !self.live.finished() || self.store.as_ref().is_some_and(|s| s.is_decoding())
    }

    /// A download is work, not decoration: reduced motion does not stop it.
    fn settle(&mut self, now: Duration) -> bool {
        self.tick(now)
    }
}

/// How a region stands.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PackState {
    NotAsked,
    Coming(Progress),
    /// Finished; how it went, when this launch saw it finish.
    Kept(Option<Progress>),
}

// ---- state -----------------------------------------------------------------------

/// What the screens read and the gestures change.
pub struct App {
    pub today: Day,
    pub motion: Motion,
    saved: RefCell<Saved>,
    /// Bumped whenever [`Saved`] changes; screens that show it read this.
    rev: Signal<u64>,
    saver: Option<Saver>,

    pub screen: Signal<Screen>,
    tab: Cell<usize>,
    closing: Signal<bool>,
    scrolls: Vec<ScrollController>,
    pub(crate) strips: [ScrollController; 6],

    /// The month the calendar shows.
    pub month: Signal<(i32, u8)>,
    /// Leaves the finder may spend on one window.
    pub budget: Signal<u32>,
    /// Plan for the crew's free days as well as the person's.
    pub together: Signal<bool>,
    /// The wish list, a bit for each of [`Vibe::ALL`].
    pub wish: Signal<u8>,
    /// What a shake changes.
    pub seed: Signal<u64>,
    /// The window picked on the Plan tab.
    pub picked: Signal<usize>,
    /// The trip the Trip screen shows.
    pub open_trip: Signal<usize>,
    /// The level of detail the Offline screen is listing: an index into
    /// [`Detail::ALL`].
    pub detail: Signal<usize>,

    pub view: Signal<View>,
    /// The box the map was last laid out in.
    pub(crate) map_box: Cell<Size>,
    /// Where the map's corner is on the screen, once a touch has shown it.
    pub(crate) map_corner: Cell<Option<Offset>>,
    /// The pinch in progress: how far apart the fingers were at the last
    /// move, and how far they had travelled. Kept here because the map is
    /// built again at every move, and what a widget holds goes with it.
    pub(crate) pinch: Cell<(f32, Offset)>,
    /// Until the person moves the map it frames itself: on the trip it is
    /// showing, or on India, for whatever box it is given.
    pub(crate) auto_fit: Cell<bool>,
    /// The view the map last drew.
    pub(crate) shown: Cell<View>,
    /// Laid out for a laptop: a rail, a column and the map beside it.
    pub(crate) wide: Cell<bool>,
    /// Drawn by the browser (`dom`): its elements, its scrolling, its text
    /// fields; the map is another instance of the app on a canvas behind.
    pub(crate) dom: Cell<bool>,
    /// The browser window, for the DOM front end, which has no layout pass
    /// to ask.
    pub window: Signal<Size>,
    /// The width a page's content has, where the browser lays out.
    pub(crate) content: Cell<f32>,
    /// Counts navigations, so an entrance can be played again.
    nav: Cell<u32>,
    /// How much of the map's left side something opaque covers.
    pub(crate) map_inset: Cell<f32>,
    /// The instance that draws the map, when this one does not.
    peer: RefCell<Option<Rc<App>>>,
    /// Told when a place is picked on the map.
    on_spot: RefCell<Option<SpotHook>>,
    /// Told when what was typed has been taken or dropped.
    on_paste_cleared: RefCell<Option<Rc<dyn Fn()>>>,
    /// A real base map is showing under the canvas (OpenStreetMap tiles, in
    /// a browser), so the built-in sketch is not drawn.
    pub(crate) tiles_on: Cell<bool>,
    /// Told the view each time the map is drawn, so a base map can follow.
    on_view: RefCell<Option<ViewHook>>,
    /// The account, where the app has a server to sign in to.
    account: RefCell<Option<Rc<account::Account>>>,
    /// Runs the account's work alongside the frames.
    spawner: Option<Spawner>,
    /// What is typed on the sign-in screen.
    pub username: Signal<TextEditingValue>,
    pub password: Signal<TextEditingValue>,
    /// The person chose to look round without an account, where there is no
    /// server to have one on.
    pub preview: Signal<bool>,
    /// The way in is showing "create account" rather than "sign in".
    pub joining: Signal<bool>,
    /// The password a second time, for a new account.
    pub again: Signal<TextEditingValue>,
    /// Which question the Plan tab is asking: 0 is when, 1 is where.
    pub step: Signal<usize>,
    /// The moods to choose from are out.
    pub moods: Signal<bool>,
    /// The box to paste a holiday list into is out.
    pub pasting: Signal<bool>,
    /// What was read from a file, not used until the person says so.
    pub found: Signal<Option<Found>>,
    /// Asks the person for a file; what they choose comes to
    /// [`App::take_file`]. `None` where there is no way to ask.
    pick: Option<Rc<dyn Fn()>>,
    /// No server answered: the sign-in screen offers the preview.
    pub unreachable: Signal<bool>,
    glide: Rc<RefCell<Glide>>,
    /// The place picked on the map.
    pub spot: Signal<Option<usize>>,

    /// What is being typed or pasted.
    pub paste: Signal<TextEditingValue>,
    /// The last thing the app has to say back.
    pub note: Signal<Option<String>>,
    pub tilt: Tilt,
    jobs: Rc<RefCell<Jobs>>,
    /// Puts text on the system clipboard, where there is one.
    copier: Option<Copier>,
}

impl std::fmt::Debug for App {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("App").field("screen", &self.screen.peek()).finish_non_exhaustive()
    }
}

impl App {
    /// Look at what is kept — inside a build, this is also what rebuilds the
    /// screen when it changes.
    pub fn saved<R>(&self, look: impl FnOnce(&Saved) -> R) -> R {
        let _ = self.rev.get();
        look(&self.saved.borrow())
    }

    /// The same, from a handler: no subscription.
    pub fn peek<R>(&self, look: impl FnOnce(&Saved) -> R) -> R {
        look(&self.saved.borrow())
    }

    /// Change what is kept, redraw what shows it, and write it down.
    pub fn change<R>(&self, change: impl FnOnce(&mut Saved) -> R) -> R {
        let out = change(&mut self.saved.borrow_mut());
        self.rev.update(|r| *r += 1);
        if let Some(save) = &self.saver {
            if let Err(error) = save(&self.saved.borrow()) {
                self.note.set(Some(format!("could not save: {error}")));
            }
        }
        // And to the account, sealed.
        if let Some(account) = self.account() {
            self.spawn(account.push());
        }
        out
    }

    pub(crate) fn scroll(&self, screen: Screen) -> &ScrollController {
        &self.scrolls[screen.index()]
    }

    /// The tab showing, or under the pushed screen.
    #[must_use]
    pub fn tab(&self) -> usize {
        self.tab.get()
    }

    pub(crate) fn set_tab(&self, index: usize) {
        self.tab.set(index);
    }

    pub(crate) fn is_closing(&self) -> bool {
        self.closing.get()
    }

    /// Show `screen`.
    pub fn go(&self, screen: Screen) {
        self.closing.set(false);
        self.note.set(None);
        if self.screen.peek() != screen {
            // What was being typed belonged to the screen it was typed on.
            self.clear_paste();
            self.nav.set(self.nav.get().wrapping_add(1));
        }
        if let Some(index) = TABS.iter().position(|t| *t == screen) {
            self.tab.set(index);
        }
        self.screen.set(screen);
    }

    fn clear_paste(&self) {
        self.paste.set(TextEditingValue::new(""));
        self.password.set(TextEditingValue::new(""));
        self.again.set(TextEditingValue::new(""));
        let hook = self.on_paste_cleared.borrow().clone();
        if let Some(hook) = hook {
            hook();
        }
    }

    /// How many times the screen has changed.
    pub(crate) fn nav(&self) -> u32 {
        self.nav.get()
    }

    /// The pushed screen has left: the tab under it is the screen again.
    pub(crate) fn dismissed(&self) {
        self.go(TABS[self.tab.get()]);
    }

    /// Go back one step: a pushed screen slides away, another tab returns to
    /// Home. `false` at Home, where Back leaves the app.
    pub fn back(&self) -> bool {
        let current = self.screen.peek();
        if !current.is_tab() {
            if self.dom.get() {
                // The browser's page has nothing sliding for a swipe to
                // finish: the screen is simply gone.
                self.dismissed();
            } else {
                self.closing.set(true);
            }
            true
        } else if current != Screen::Home {
            self.go(Screen::Home);
            true
        } else {
            false
        }
    }

    // ---- leave and windows ----

    /// Mark or unmark a leave on the calendar.
    pub fn toggle_leave(&self, day: Day) {
        use vieww::foundation::mobile::HapticPattern;
        let changed = self.change(|s| s.me.toggle_leave(day));
        if changed {
            vieww_ui_kit::sense::buzz(HapticPattern::Light);
            self.note.set(None);
        } else {
            let why = self.peek(|s| {
                if s.me.is_off(day) { "that day is already off" } else { "no leaves left to spend this year" }
            });
            self.note.set(Some(why.to_owned()));
        }
    }

    /// The best windows from today through the next fourteen months that no
    /// kept trip has taken, for the person — and for everybody in the crew
    /// when planning together.
    #[must_use]
    pub fn windows(&self) -> Vec<Window> {
        let (budget, together) = (self.budget.get(), self.together.get());
        self.saved(|s| {
            let mut people: Vec<&dyn Person> = vec![&s.me];
            if together {
                people.extend(s.friends.iter().map(|f| f as &dyn Person));
            }
            let mut found = leave::windows(&people, self.today, self.today.plus(425), budget, 3);
            // Days a kept trip already has are not a break still to plan.
            found.retain(|w| !s.trips.iter().any(|t| t.start <= w.end && w.start <= t.end()));
            found
        })
    }

    #[must_use]
    pub fn wishes(&self) -> Vec<Vibe> {
        let bits = self.wish.get();
        Vibe::ALL.iter().enumerate().filter(|(i, _)| bits >> i & 1 == 1).map(|(_, v)| *v).collect()
    }

    pub fn toggle_wish(&self, vibe: Vibe) {
        if let Some(index) = Vibe::ALL.iter().position(|v| *v == vibe) {
            self.wish.update(|bits| *bits ^= 1 << index);
            self.show_draft();
        }
    }

    /// The auto plan for a window, as wished and as last shaken.
    #[must_use]
    pub fn draft(&self, window: &Window) -> Trip {
        let (wish, seed, together) = (self.wishes(), self.seed.get(), self.together.get());
        self.saved(|s| {
            let mut trip = plan::auto_plan(s.home, window.start, window.days(), &wish, seed);
            if together {
                trip.crew = s.friends.iter().map(|f| f.name.clone()).collect();
            }
            trip
        })
    }

    /// Another plan for the same days: the button, and a shake of the phone.
    pub fn shuffle(&self) {
        use vieww::foundation::mobile::HapticPattern;
        vieww_ui_kit::sense::buzz(HapticPattern::Medium);
        self.seed.update(|s| *s = s.wrapping_add(1));
        self.show_draft();
    }

    /// Keep a trip and take the leaves its window costs. Where it landed in
    /// the list, which is kept in date order.
    pub fn keep(&self, trip: Trip, window: Option<&Window>) -> usize {
        let index = self.change(|s| {
            if let Some(window) = window {
                s.me.book(window);
            }
            s.trips.push(trip.clone());
            s.trips.sort_by_key(|t| t.start);
            s.trips.iter().position(|t| *t == trip).unwrap_or(0)
        });
        self.note.set(None);
        self.step.set(0);
        index
    }

    /// Open the trip at `index`, with the map framed on it.
    pub fn open(&self, index: usize) {
        self.open_trip.set(index);
        if let Some(trip) = self.peek(|s| s.trips.get(index).cloned()) {
            self.frame(Some(&trip));
        }
        self.go(Screen::Trip);
    }

    /// Change the open trip.
    pub fn edit_trip(&self, edit: impl FnOnce(&mut Trip)) {
        let index = self.open_trip.peek();
        self.change(|s| {
            if let Some(trip) = s.trips.get_mut(index) {
                edit(trip);
            }
        });
    }

    pub fn delete_trip(&self) {
        let index = self.open_trip.peek();
        self.change(|s| {
            if index < s.trips.len() {
                s.trips.remove(index);
            }
        });
        self.back();
    }

    // ---- codes ----

    /// Put a code on the clipboard, and say whether that worked.
    pub fn copy(&self, text: &str) {
        let said = match &self.copier {
            Some(copy) if copy(text) => "copied: paste it into any chat",
            _ => "could not reach the clipboard here; press and hold the code to select it",
        };
        self.note.set(Some(said.to_owned()));
    }

    /// The person's own free-days code for `year`.
    #[must_use]
    pub fn my_code(&self, year: i32) -> String {
        self.saved(|s| share::free_code(&Friend::of(&s.me, year)))
    }

    /// The other way in: sign in, or a new account.
    pub fn show_joining(&self, joining: bool) {
        if let Some(account) = self.account() {
            account.said.set(None);
        }
        self.clear_paste();
        self.joining.set(joining);
    }

    /// Another of the breaks: the next, or the one before.
    pub fn flick(&self, by: isize) {
        let many = self.windows().len();
        if many > 0 {
            let now = self.picked.peek().min(many - 1);
            self.picked.set(now.saturating_add_signed(by).min(many - 1));
            self.note.set(None);
            self.show_draft();
        }
    }

    /// More leaves to spend, or fewer.
    pub fn spend(&self, by: i32) {
        self.budget.update(|b| *b = b.saturating_add_signed(by).min(10));
        self.picked.set(0);
        self.show_draft();
    }

    /// Whether [`App::pick_file`] can ask for a file.
    #[must_use]
    pub fn can_pick(&self) -> bool {
        self.pick.is_some()
    }

    pub fn pick_file(&self) {
        match &self.pick {
            Some(pick) => pick(),
            None => self.go(Screen::Import),
        }
    }

    /// A file the person chose. It is read here and shown; nothing in the
    /// calendar changes until they say so.
    pub fn take_file(&self, name: &str, bytes: &[u8]) {
        self.found.set(None);
        self.go(Screen::Import);
        let year = self.today.plus(60).year();
        match files::rows(bytes).map(|rows| (files::holidays(&rows, year), rows)) {
            Ok((holidays, rows)) => {
                // A calendar file says it in its own way.
                let holidays = if holidays.is_empty() && bytes.starts_with(b"BEGIN:VCALENDAR") {
                    let mut own = leave::Almanac::india_2027("", 0);
                    own.holidays.clear();
                    own.import(&String::from_utf8_lossy(bytes), year);
                    own.holidays.into_iter().collect()
                } else {
                    holidays
                };
                if holidays.is_empty() {
                    let _ = rows;
                    self.note.set(Some("no holidays in that file: I look for a date with a name beside it".to_owned()));
                } else {
                    let file = if name.chars().count() > 40 { format!("{}…", name.chars().take(38).collect::<String>()) } else { name.to_owned() };
                    self.found.set(Some(Found { file, holidays, all: false }));
                }
            }
            Err(why) => self.note.set(Some(why.says().to_owned())),
        }
    }

    /// Not this one, of those found.
    pub fn drop_found(&self, day: Day) {
        self.found.update(|f| {
            if let Some(found) = f {
                found.holidays.retain(|(d, _)| *d != day);
            }
            if f.as_ref().is_some_and(|f| f.holidays.is_empty()) {
                *f = None;
            }
        });
    }

    /// Put what was found in the calendar: in place of what is there for
    /// that time, or as well.
    pub fn use_found(&self, instead: bool) {
        let Some(found) = self.found.peek() else { return };
        self.found.set(None);
        let (Some((first, _)), Some((last, _))) = (found.holidays.first(), found.holidays.last()) else { return };
        // A list for one year speaks for all of it; one that runs from April
        // to March, for the time between its ends.
        let (from, to) = if first.year() == last.year() { (Day::ymd(first.year(), 1, 1).unwrap_or(*first), Day::ymd(first.year(), 12, 31).unwrap_or(*last)) } else { (*first, *last) };
        self.change(|s| {
            if instead {
                s.me.holidays.retain(|day, _| *day < from || *day > to);
            }
            s.me.holidays.extend(found.holidays.iter().cloned());
        });
        self.picked.set(0);
        self.step.set(0);
        self.go(Screen::Plan);
        self.show_draft();
        self.note.set(Some(format!("{} holidays from {}", found.holidays.len(), found.file)));
    }

    /// Take whatever was pasted: a friend's free days, a trip, or a holiday
    /// list. Says what it made of it.
    pub fn take_paste(&self) {
        let text = self.paste.peek().text;
        let text = text.trim();
        if text.is_empty() {
            self.note.set(Some("paste a code or a holiday list first".to_owned()));
            return;
        }
        let year = self.today.plus(60).year();
        let said = if text.starts_with("TNF") {
            match share::read_free(text) {
                Ok(friend) => {
                    let name = friend.name.clone();
                    self.change(|s| {
                        s.friends.retain(|f| f.name != friend.name);
                        s.friends.push(friend);
                    });
                    format!("{name} is in your crew")
                }
                Err(error) => error.says().to_owned(),
            }
        } else if text.starts_with("TNT") {
            match share::read_trip(text) {
                Ok(trip) => {
                    let name = trip.name.clone();
                    self.keep(trip, None);
                    format!("added the trip “{name}”")
                }
                Err(error) => error.says().to_owned(),
            }
        } else {
            match self.change(|s| s.me.import(text, year)) {
                0 => "found no holidays in that: one a line, a date and a name".to_owned(),
                1 => "added 1 holiday".to_owned(),
                n => format!("added {n} holidays"),
            }
        };
        if !said.starts_with("found no") && !said.contains("code") {
            self.clear_paste();
        }
        self.note.set(Some(said));
    }

    // ---- the map ----

    /// The box the map was last laid out in.
    #[must_use]
    pub fn map_size(&self) -> Size {
        self.map_box.get()
    }

    /// The view the map is showing.
    #[must_use]
    pub fn map_view(&self) -> View {
        if self.auto_fit.get() { self.shown.get() } else { self.view.peek() }
    }

    /// The person (or a glide) takes the map over from where it stands.
    fn take_over(&self) {
        if self.auto_fit.replace(false) {
            self.view.set(self.shown.get());
        }
    }

    /// Frame the map on the plan the Plan tab is showing.
    pub fn show_draft(&self) {
        let windows = self.windows();
        if let Some(window) = windows.get(self.picked.peek().min(windows.len().saturating_sub(1))) {
            let trip = self.draft(window);
            self.frame(Some(&trip));
        }
    }

    /// The finger moved the map.
    pub fn pan(&self, delta: Offset) {
        self.take_over();
        let mut glide = self.glide.borrow_mut();
        glide.target = None;
        glide.velocity = Offset::new(0.0, 0.0);
        drop(glide);
        self.view.update(|v| v.pan(delta));
    }

    /// The finger let go at `velocity`: the map coasts.
    pub fn fling(&self, velocity: Offset) {
        self.take_over();
        if self.motion == Motion::Ambient {
            self.glide.borrow_mut().velocity = velocity;
            // A frame has to happen for the coast to start.
            self.view.update(|_| {});
        }
    }

    /// A pinch, or the wheel: zoom about `focal` (in the map's own box).
    pub fn zoom(&self, focal: Offset, factor: f32) {
        self.take_over();
        self.glide.borrow_mut().target = None;
        let size = self.map_box.get();
        self.view.update(|v| v.zoom_about(focal, factor, size));
    }

    /// Travel to `view`.
    pub fn glide_to(&self, view: View) {
        self.take_over();
        if self.motion == Motion::Still {
            self.view.set(view);
            return;
        }
        let mut glide = self.glide.borrow_mut();
        glide.velocity = Offset::new(0.0, 0.0);
        glide.target = Some(view);
        drop(glide);
        self.view.update(|_| {});
    }

    /// The view that shows `trip` (or all of India) in a map of `size`, in
    /// the part of it nothing covers.
    pub(crate) fn fit_view(&self, trip: Option<&Trip>, size: Size, pad: f32) -> View {
        let inset = self.map_inset.get().min(size.width - 160.0).max(0.0);
        let room = Size::new(size.width - inset, size.height);
        let mut view = match trip {
            Some(trip) if !trip.stops.is_empty() => View::fit(&trip.points(), room, pad),
            _ => View::india(room),
        };
        // Centred in the room, which starts `inset` in from the left.
        view.pan(Offset::new(inset / 2.0, 0.0));
        view
    }

    /// Frame the open trip (or all of India) on the map.
    pub fn frame(&self, trip: Option<&Trip>) {
        let peer = self.peer.borrow().clone();
        if let Some(peer) = peer {
            return peer.frame(trip);
        }
        self.glide_to(self.fit_view(trip, self.map_box.get(), 72.0));
    }

    /// What a farm run's sheet phase shows: the map, travelling from a town
    /// out to all of India, which redraws every shape and name on it each
    /// frame; then Home again.
    #[doc(hidden)]
    pub fn show_for_measuring(&self, map: bool) {
        if map {
            self.go(Screen::Map);
            self.auto_fit.set(false);
            self.view.set(View::at((10.09, 77.06), 9.0));
            self.frame(None);
        } else {
            self.go(Screen::Home);
        }
    }

    /// Call `hook` with the view each time the map is drawn.
    pub fn watch_view(&self, hook: impl Fn(View, Size) + 'static) {
        *self.on_view.borrow_mut() = Some(Rc::new(hook));
    }

    pub(crate) fn drew(&self, view: View, size: Size) {
        let hook = self.on_view.borrow().clone();
        if let Some(hook) = hook {
            hook(view, size);
        }
    }

    /// A real base map has (or has not) loaded under the canvas: the
    /// built-in sketch steps aside for it, and comes back without it.
    pub fn base_map_loaded(&self, loaded: bool) {
        if self.tiles_on.replace(loaded) != loaded {
            self.view.update(|_| {});
        }
    }

    /// A place was picked on the map (or the pick was dropped).
    pub fn pick_place(&self, place: Option<usize>) {
        self.spot.set(place);
        let hook = self.on_spot.borrow().clone();
        if let Some(hook) = hook {
            hook(place);
        }
    }

    /// Something opaque now covers `inset` pixels of the map's left side.
    pub(crate) fn cover_map(&self, inset: f32) {
        let peer = self.peer.borrow().clone();
        if let Some(peer) = peer {
            if (peer.map_inset.get() - inset).abs() > 0.5 {
                peer.map_inset.set(inset);
                // A map still framing itself reframes for the room it has.
                peer.view.update(|_| {});
            }
        }
    }

    /// Make the map's instance show what this one holds.
    pub(crate) fn mirror(&self) {
        let peer = self.peer.borrow().clone();
        let Some(map) = peer else {
            return;
        };
        *map.saved.borrow_mut() = self.saved.borrow().clone();
        map.rev.update(|r| *r += 1);
        macro_rules! follow {
            ($($field:ident),+) => {$(
                if map.$field.peek() != self.$field.peek() {
                    map.$field.set(self.$field.peek());
                }
            )+};
        }
        follow!(screen, budget, together, wish, seed, picked, open_trip, spot);
    }

    /// Join the instance the browser draws (`ui`) to the one that draws the
    /// map: the map shows what the pages hold, and a place picked on the map
    /// is picked on the pages.
    pub fn pair(ui: &Rc<Self>, map: &Rc<Self>) {
        ui.dom.set(true);
        *ui.peer.borrow_mut() = Some(map.clone());
        let pages = Rc::downgrade(ui);
        *map.on_spot.borrow_mut() = Some(Rc::new(move |place| {
            if let Some(pages) = pages.upgrade() {
                pages.spot.set(place);
            }
        }));
        ui.mirror();
    }

    /// Have the browser draw this instance's pages ([`dom`]), in a window
    /// of `window`.
    pub fn draw_with_browser(&self, window: Size) {
        self.dom.set(true);
        self.window.set(window);
    }

    // ---- the account ----

    #[must_use]
    pub fn account(&self) -> Option<Rc<account::Account>> {
        self.account.borrow().clone()
    }

    fn spawn(&self, work: impl std::future::Future<Output = ()> + 'static) {
        if let Some(spawn) = &self.spawner {
            spawn(Box::pin(work));
        }
    }

    /// What stands between the person and the app: `Some` while there is an
    /// account to sign in to and they have not (and have not chosen to look
    /// round without one).
    #[must_use]
    pub fn gate(&self) -> Option<account::Status> {
        let account = self.account()?;
        let status = account.status.get();
        (status != account::Status::SignedIn && !self.preview.get()).then_some(status)
    }

    /// Sign in (or, with `new`, make the account) with what was typed.
    pub fn sign_in(&self, new: bool) {
        let Some(account) = self.account() else { return };
        let (username, password) = (self.username.peek().text, self.password.peek().text);
        if new && password != self.again.peek().text {
            // Both are typed again: neither can be seen to be corrected.
            self.clear_paste();
            account.said.set(Some("the two passwords are not the same: type them again".to_owned()));
            return;
        }
        self.again.set(TextEditingValue::new(""));
        // The password is held no longer than it takes to make keys from it.
        self.password.set(TextEditingValue::new(""));
        self.clear_paste();
        if new {
            self.spawn(account.sign_up(username, password));
        } else {
            self.spawn(account.sign_in(username, password));
        }
    }

    /// Sign out, and take what was the person's off this device.
    pub fn sign_out(self: &Rc<Self>) {
        let Some(account) = self.account() else { return };
        let app = self.clone();
        self.spawn(async move {
            if account.sign_out().await {
                app.replace(Saved::fresh());
                app.found.set(None);
                app.step.set(0);
                app.go(Screen::Home);
            } else {
                // Where what went wrong is said.
                app.go(Screen::Crew);
            }
        });
    }

    /// Replace everything the app holds, without sending it anywhere: it
    /// came from the vault, or the person signed out.
    pub(crate) fn replace(&self, saved: Saved) {
        *self.saved.borrow_mut() = saved;
        self.rev.update(|r| *r += 1);
        if let Some(save) = &self.saver {
            let _ = save(&self.saved.borrow());
        }
    }

    /// Read the account's mail and groups again.
    pub fn refresh(&self) {
        if let Some(account) = self.account() {
            self.spawn(account.refresh());
        }
    }

    /// Start a group named by what was typed.
    pub fn create_group(&self) {
        let Some(account) = self.account() else { return };
        let name = self.paste.peek().text;
        self.clear_paste();
        self.spawn(account.create_group(name));
    }

    /// Add the username that was typed to `group`.
    pub fn add_member(&self, group: &str) {
        let Some(account) = self.account() else { return };
        let username = self.paste.peek().text;
        self.clear_paste();
        self.spawn(account.add_member(group.to_owned(), username));
    }

    /// Take `username` out of `group`; their own name leaves it.
    pub fn remove_member(&self, group: &str, username: &str) {
        if let Some(account) = self.account() {
            self.spawn(account.remove_member(group.to_owned(), username.to_owned()));
        }
    }

    /// Put the open trip to `group`.
    pub fn share_trip(&self, group: &str) {
        let trip = self.peek(|s| s.trips.get(self.open_trip.peek()).cloned());
        if let (Some(account), Some(trip)) = (self.account(), trip) {
            self.spawn(account.share_trip(group.to_owned(), trip));
        }
    }

    /// Plan with a group: its members' free days join the person's own.
    pub fn plan_with(&self, group: &account::GroupView) {
        let friends = group.free.clone();
        self.change(|s| s.friends = friends);
        self.together.set(true);
        self.picked.set(0);
        self.go(Screen::Plan);
        self.show_draft();
    }

    /// The trips that are over, newest first, with where each is in the list.
    #[must_use]
    pub fn history(&self) -> Vec<(usize, Trip)> {
        let mut past: Vec<(usize, Trip)> = self.saved(|s| s.trips.iter().cloned().enumerate().filter(|(_, t)| t.end() < self.today).collect());
        past.reverse();
        past
    }

    /// The text being typed into the field called `name`.
    #[must_use]
    pub fn text(&self, name: &str) -> &Signal<TextEditingValue> {
        match name {
            "username" => &self.username,
            "password" => &self.password,
            "again" => &self.again,
            _ => &self.paste,
        }
    }

    /// Call `hook` whenever what was typed is taken or dropped.
    pub fn on_paste_cleared(&self, hook: impl Fn() + 'static) {
        *self.on_paste_cleared.borrow_mut() = Some(Rc::new(hook));
    }

    /// The place nearest a tap on the map, if one is under the finger.
    #[must_use]
    pub fn place_at(&self, point: Offset) -> Option<usize> {
        let (view, size) = (self.map_view(), self.map_box.get());
        (0..PLACES.len())
            .map(|i| {
                let at = view.to_screen((PLACES[i].lat, PLACES[i].lon), size);
                ((at.dx - point.dx).hypot(at.dy - point.dy), i)
            })
            .filter(|(far, _)| *far <= 26.0)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, i)| i)
    }

    // ---- offline regions ----

    #[must_use]
    pub fn pack_state(&self, region: usize, detail: Detail) -> PackState {
        let _ = self.jobs.borrow().rev.get();
        let jobs = self.jobs.borrow();
        if let Some((_, download)) = jobs.active.iter().find(|(key, _)| *key == (region, detail)) {
            return PackState::Coming(download.progress);
        }
        let seen = jobs.last.iter().find(|(key, _)| *key == (region, detail)).map(|(_, p)| *p);
        drop(jobs);
        if self.saved(|s| s.packs.contains(&(region, detail))) {
            PackState::Kept(seen)
        } else {
            PackState::NotAsked
        }
    }

    /// Fetch a region. `false`, with a note saying why, when it cannot start.
    pub fn download(&self, region: usize, detail: Detail) -> bool {
        // OpenStreetMap's own servers are for looking at the map, and do
        // not allow a region to be downloaded: that needs a server that does.
        let Some(url) = self.peek(|s| s.tile_url.clone()).filter(|u| !u.contains("tile.openstreetmap.org")) else {
            self.note.set(Some("set a tile server that allows downloads first: OpenStreetMap's own does not".to_owned()));
            return false;
        };
        let mut jobs = self.jobs.borrow_mut();
        if jobs.client.is_none() || jobs.store.is_none() {
            self.note.set(Some("downloads are not available here".to_owned()));
            return false;
        }
        if !jobs.active.iter().any(|(key, _)| *key == (region, detail)) {
            jobs.active.push(((region, detail), Download::new(&url, map::pack_tiles(&REGIONS[region], detail))));
        }
        drop(jobs);
        self.change(|s| {
            if !s.packs.contains(&(region, detail)) {
                s.packs.push((region, detail));
            }
        });
        true
    }

    /// Forget a region. Its tiles stay until the system clears the cache;
    /// other regions may share them.
    pub fn forget(&self, region: usize, detail: Detail) {
        self.jobs.borrow_mut().active.retain(|(key, _)| *key != (region, detail));
        self.change(|s| s.packs.retain(|p| *p != (region, detail)));
    }

    /// Point the app at a tile server (`…/{z}/{x}/{y}.png`), or at none.
    pub fn set_tile_url(&self, url: &str) {
        let url = url.trim();
        let said = if url.is_empty() {
            self.change(|s| s.tile_url = None);
            "tile server cleared: the built-in map is all that is used"
        } else if !(url.contains("{z}") && url.contains("{x}") && url.contains("{y}")) {
            "an address needs {z}, {x} and {y} in it"
        } else if !(url.starts_with("https://") || url.starts_with("http://")) {
            "an address starts with https:// or http://"
        } else {
            self.change(|s| s.tile_url = Some(url.to_owned()));
            "tile server set"
        };
        self.note.set(Some(said.to_owned()));
    }

    /// Where map tiles come from as the map is looked at: the server the
    /// person set, or OpenStreetMap. `None` where this build cannot fetch.
    #[must_use]
    pub fn live_tiles(&self) -> Option<String> {
        let jobs = self.jobs.borrow();
        (jobs.client.is_some() && jobs.store.is_some()).then(|| self.peek(|s| s.tile_url.clone()).unwrap_or_else(|| OSM_TILES.to_owned()))
    }

    /// The map is showing these tiles: fetch the ones not on the phone.
    /// Reading this also follows the tiles as they land.
    pub(crate) fn want_tiles(&self, tiles: Vec<map::TileId>) {
        let Some(template) = self.live_tiles() else { return };
        let _ = self.jobs.borrow().rev.get();
        let mut jobs = self.jobs.borrow_mut();
        let jobs = &mut *jobs;
        let Some(store) = jobs.store.clone() else { return };
        if jobs.live.template() != template {
            jobs.live = Download::new(&template, Vec::new());
            jobs.live.at_once = 2;
            jobs.refused.clear();
        }
        let refused = &jobs.refused;
        jobs.live.want(tiles.into_iter().filter(|t| !store.has(*t) && !refused.contains(t)));
    }

    /// The tiles kept here. Reading this follows them as they are decoded.
    pub(crate) fn tile_store(&self) -> Option<Rc<TileStore>> {
        let _ = self.jobs.borrow().rev.get();
        self.jobs.borrow().store.clone()
    }
}

/// Where the phone and desktop builds sign in: the same server as the
/// website, so an account is the same one on both.
pub const SERVER: &str = "https://travelnn.pages.dev";

/// OpenStreetMap's tiles: the map, where no other server is set.
pub const OSM_TILES: &str = "https://tile.openstreetmap.org/{z}/{x}/{y}.png";

/// Keeps the session between launches, or forgets it.
pub type SessionKeeper = Rc<dyn Fn(Option<&account::Kept>)>;

/// The holidays read from a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub file: String,
    pub holidays: Vec<(Day, String)>,
    /// All of them are showing, not the first few.
    pub all: bool,
}

/// Told the map's view when it is drawn.
type ViewHook = Rc<dyn Fn(View, Size)>;

/// Told which place was picked on the map, or that none is.
type SpotHook = Rc<dyn Fn(Option<usize>)>;

/// Runs a piece of the account's work.
pub type Spawner = Rc<dyn Fn(account::Pending<()>)>;

/// Keeps a [`Saved`]: a file on a phone, the browser's storage on the web.
pub type Saver = Rc<dyn Fn(&Saved) -> Result<(), String>>;

/// Puts text on the clipboard; `true` if it did.
pub type Copier = Rc<dyn Fn(&str) -> bool>;

/// What the app is built around: where it keeps things and how it reaches
/// a tile server. Both are `None` in tests and pictures.
#[derive(Default)]
pub struct Host {
    /// Where detail tiles are kept.
    pub dir: Option<PathBuf>,
    /// Writes what the person has told the app somewhere that lasts.
    pub save: Option<Saver>,
    pub client: Option<Rc<dyn HttpClient>>,
    /// Reads, decodes and writes map tiles beside the frames. Without it
    /// that happens in place, as tests and pictures want.
    pub workers: Option<std::sync::Arc<dyn vieww::foundation::task::Spawn>>,
    /// Puts text on the clipboard; `true` if it did.
    pub copy: Option<Copier>,
    /// Asks for a file, where there is a way to.
    pub pick: Option<Rc<dyn Fn()>>,
    /// The server, where there is one: with it the app has accounts.
    pub remote: Option<Rc<dyn account::Remote>>,
    /// Runs the account's work. Needed with `remote`.
    pub spawn: Option<Spawner>,
    /// Remembers (or forgets) the session on this device.
    pub keep: Option<SessionKeeper>,
    /// Argon2's cost for new accounts; the default unless a test says less.
    pub cost: Option<travelnn_crypto::account::Cost>,
}

/// Runs the account's work between frames: on a phone a ticker turns it,
/// in a test the test does.
pub struct Pump {
    pool: RefCell<futures::executor::LocalPool>,
    spawner: futures::executor::LocalSpawner,
    /// Pieces of work begun and not yet finished.
    active: Rc<Cell<usize>>,
}

impl std::fmt::Debug for Pump {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Pump").field("active", &self.active.get()).finish()
    }
}

impl Pump {
    #[must_use]
    pub fn new() -> Rc<Self> {
        let pool = futures::executor::LocalPool::new();
        Rc::new(Self { spawner: pool.spawner(), pool: RefCell::new(pool), active: Rc::new(Cell::new(0)) })
    }

    /// Something that hands work to this pump.
    #[must_use]
    pub fn spawner(self: &Rc<Self>) -> Spawner {
        let pump = self.clone();
        Rc::new(move |work| {
            use futures::task::LocalSpawnExt;
            let active = pump.active.clone();
            active.set(active.get() + 1);
            let _ = pump.spawner.spawn_local(async move {
                work.await;
                active.set(active.get().saturating_sub(1));
            });
        })
    }

    /// Do everything that can be done without waiting. `true` if work is
    /// still waiting on an answer.
    pub fn run(&self) -> bool {
        // Work that hands in more work does so through the spawner, not
        // through here: a pump already turning is left to finish.
        if let Ok(mut pool) = self.pool.try_borrow_mut() {
            pool.run_until_stalled();
        }
        self.active.get() > 0
    }
}

/// The server over vieww's own transport: `https://` (TLS by the
/// framework's `tls` feature, checked against the public web's certificate
/// authorities or the ones in [`SocketRemote::trust`]), or `http://` for a
/// server on a trusted network.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug)]
pub struct SocketRemote {
    /// `https://host`, without the `/v1`.
    pub base: String,
    /// Whose certificates the server may show.
    pub trust: vieww::network::tcp::Trust,
}

#[cfg(not(target_arch = "wasm32"))]
impl SocketRemote {
    /// A server with a certificate the public web vouches for.
    #[must_use]
    pub fn new(base: &str) -> Self {
        Self { base: base.to_owned(), trust: vieww::network::tcp::Trust::web() }
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl account::Remote for SocketRemote {
    fn send(&self, call: account::Call) -> account::Pending<account::Reply> {
        use vieww::network::{HttpRequest, Method, Url};
        let (sender, receiver) = futures::channel::oneshot::channel();
        let url = format!("{}/v1{}", self.base.trim_end_matches('/'), call.path);
        let trust = self.trust.clone();
        std::thread::spawn(move || {
            let unreachable = account::Reply { status: 0, body: String::new() };
            let reply = Url::parse(&url).map_or(unreachable.clone(), |url| {
                let method = match call.method {
                    "POST" => Method::Post,
                    "PUT" => Method::Put,
                    "DELETE" => Method::Delete,
                    _ => Method::Get,
                };
                let mut request = HttpRequest::post(url, call.body.into_bytes()).method(method).header("Content-Type", "application/json");
                if let Some(token) = call.token {
                    request = request.header("Authorization", format!("Bearer {token}"));
                }
                vieww::network::tcp::fetch_trusting(&request, Duration::from_secs(20), 0, &trust)
                    .map_or(unreachable, |response| account::Reply { status: response.status, body: String::from_utf8_lossy(&response.body).into_owned() })
            });
            let _ = sender.send(reply);
        });
        Box::pin(async move { receiver.await.unwrap_or(account::Reply { status: 0, body: String::new() }) })
    }
}

/// The state for a person who has `saved`, on the day `today`.
pub fn build(rt: &Runtime, motion: Motion, today: Day, saved: Saved, host: Host) -> Rc<App> {
    let view = rt.signal(View::india(Size::new(SURFACE.width, 520.0)));
    let (year, month, _) = today.civil();
    let store = host.dir.as_ref().map(|dir| {
        let dir = dir.join("tiles");
        Rc::new(match host.workers.clone() {
            Some(workers) => TileStore::with_workers(dir, workers),
            None => TileStore::new(dir),
        })
    });
    let jobs_rev = rt.signal(0u64);
    let (remote, keep, cost) = (host.remote.clone(), host.keep.clone(), host.cost.unwrap_or_default());
    let app = Rc::new(App {
        today,
        motion,
        saved: RefCell::new(saved),
        rev: rt.signal(0u64),
        saver: host.save,
        screen: rt.signal(Screen::Home),
        tab: Cell::new(0),
        closing: rt.signal(false),
        scrolls: Screen::ALL.iter().map(|_| ScrollController::new(rt, ScrollPhysics::ios())).collect(),
        strips: std::array::from_fn(|_| ScrollController::horizontal(rt, ScrollPhysics::ios())),
        month: rt.signal((year, month)),
        budget: rt.signal(2),
        together: rt.signal(false),
        wish: rt.signal(0),
        seed: rt.signal(0),
        picked: rt.signal(0),
        open_trip: rt.signal(0),
        detail: rt.signal(1),
        glide: Rc::new(RefCell::new(Glide { view: view.clone(), target: None, velocity: Offset::new(0.0, 0.0), last: None })),
        view,
        map_box: Cell::new(Size::new(SURFACE.width, 520.0)),
        map_corner: Cell::new(None),
        pinch: Cell::new((1.0, Offset::new(0.0, 0.0))),
        auto_fit: Cell::new(true),
        shown: Cell::new(View::india(Size::new(SURFACE.width, 520.0))),
        wide: Cell::new(false),
        dom: Cell::new(false),
        window: rt.signal(SURFACE),
        content: Cell::new(SURFACE.width - 32.0),
        nav: Cell::new(0),
        map_inset: Cell::new(0.0),
        peer: RefCell::new(None),
        on_spot: RefCell::new(None),
        on_paste_cleared: RefCell::new(None),
        tiles_on: Cell::new(false),
        on_view: RefCell::new(None),
        account: RefCell::new(None),
        spawner: host.spawn,
        username: rt.signal(TextEditingValue::new("")),
        password: rt.signal(TextEditingValue::new("")),
        preview: rt.signal(false),
        joining: rt.signal(false),
        again: rt.signal(TextEditingValue::new("")),
        step: rt.signal(0),
        moods: rt.signal(false),
        pasting: rt.signal(false),
        found: rt.signal(None),
        pick: host.pick,
        unreachable: rt.signal(false),
        spot: rt.signal(None),
        paste: rt.signal(TextEditingValue::new("")),
        note: rt.signal(None),
        tilt: Tilt::new(rt),
        jobs: Rc::new(RefCell::new(Jobs {
            client: host.client,
            store,
            active: Vec::new(),
            last: Vec::new(),
            live: {
                // Two at a time: what OpenStreetMap's servers ask of an app.
                let mut live = Download::new("", Vec::new());
                live.at_once = 2;
                live
            },
            refused: std::collections::HashSet::new(),
            rev: jobs_rev,
        })),
        copier: host.copy,
    });
    if let Some(remote) = remote {
        let (for_snapshot, for_load, for_free) = (Rc::downgrade(&app), Rc::downgrade(&app), Rc::downgrade(&app));
        let hooks = account::Hooks {
            snapshot: Box::new(move || for_snapshot.upgrade().map_or_else(String::new, |app| app.saved.borrow().to_text())),
            load: Box::new(move |text| {
                if let Some(app) = for_load.upgrade() {
                    app.replace(Saved::from_text(text));
                }
            }),
            keep: Box::new(move |kept| {
                if let Some(keep) = &keep {
                    keep(kept);
                }
            }),
            my_free: Box::new(move || {
                for_free.upgrade().map_or_else(String::new, |app| {
                    let year = app.today.plus(30).year();
                    share::free_code(&leave::Friend::of(&app.saved.borrow().me, year))
                })
            }),
        };
        *app.account.borrow_mut() = Some(account::Account::new(rt, remote, hooks, cost));
    }
    app
}

/// The root widget: the shell inside the theme.
#[must_use]
pub fn root(app: &Rc<App>) -> WidgetNode {
    Theme::new(theme()).child(screens::shell(app)).into()
}

/// Put a built state on screen.
pub fn attach(driver: &mut vieww::FrameDriver, app: Rc<App>) -> Rc<App> {
    driver.tickers().add(&app.glide);
    driver.tickers().add(&app.jobs);
    for scroll in app.scrolls.iter().chain(&app.strips) {
        scroll.attach(driver.tickers());
    }
    if app.motion == Motion::Ambient {
        app.tilt.attach(driver.tickers());
    }
    driver.set_fonts(fonts());
    driver.set_root(root(&app));
    app
}

/// Put only the map on screen: the canvas behind the browser's pages.
pub fn attach_map(driver: &mut vieww::FrameDriver, app: &Rc<App>) {
    // The map is the whole of this surface, so its corner is known at once.
    app.map_corner.set(Some(Offset::new(0.0, 0.0)));
    driver.tickers().add(&app.glide);
    driver.set_fonts(fonts());
    driver.set_root(Theme::new(theme()).child(WidgetNode::new(mapview::MapView { app: app.clone() })));
}

/// Mount a first-launch app on a driver, as of `today`: tests and pictures.
pub fn mount(driver: &mut vieww::FrameDriver, motion: Motion, today: Day) -> Rc<App> {
    let app = build(driver.elements().runtime(), motion, today, Saved::fresh(), Host::default());
    attach(driver, app)
}

/// Today, by the device's clock and the offset India keeps (UTC+5:30).
#[must_use]
pub fn today() -> Day {
    // The browser's clock: `SystemTime` does not exist in a wasm module.
    #[cfg(target_arch = "wasm32")]
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let seconds = (js_sys::Date::now() / 1000.0).max(0.0) as u64;
    #[cfg(not(target_arch = "wasm32"))]
    let seconds = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    Day(i32::try_from((seconds + 19_800) / 86_400).unwrap_or(0))
}

#[cfg(not(target_arch = "wasm32"))]
type Slot = Rc<RefCell<Option<(Rc<App>, Option<vieww::foundation::capability::SensorSubscription>)>>>;

#[cfg(not(target_arch = "wasm32"))]
fn configure(app: vieww_platform_winit::App) -> (vieww_platform_winit::App, Slot) {
    let slot: Slot = Rc::new(RefCell::new(None));
    let for_back = Rc::clone(&slot);
    let app = app
        .title("travelnn")
        .background(PAPER)
        .theme(theme())
        .on_back(move |_| for_back.borrow().as_ref().is_some_and(|(app, _)| app.back()));
    (app, slot)
}

#[cfg(target_os = "android")]
static ANDROID_DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

#[cfg(not(target_arch = "wasm32"))]
fn data_dir() -> PathBuf {
    #[cfg(target_os = "android")]
    if let Some(dir) = ANDROID_DIR.get() {
        return dir.clone();
    }
    vieww_platform_winit::storage::data_dir().join("travelnn")
}

/// The pump, as something the frame loop turns.
#[cfg(not(target_arch = "wasm32"))]
struct PumpTicker(Rc<Pump>);

#[cfg(not(target_arch = "wasm32"))]
impl Ticker for PumpTicker {
    fn tick(&mut self, _now: Duration) -> bool {
        self.0.run()
    }
    fn is_animating(&self) -> bool {
        self.0.active.get() > 0
    }
    fn settle(&mut self, now: Duration) -> bool {
        self.tick(now)
    }
}

/// The system clipboard. Android's needs the activity, which `android_main`
/// keeps for it.
#[cfg(not(target_arch = "wasm32"))]
fn clipboard() -> Option<Copier> {
    use vieww::foundation::Clipboard;
    use vieww_platform_winit::clipboard::PlatformClipboard;
    #[cfg(target_os = "android")]
    let board = PlatformClipboard::new(ANDROID_APP.get()?);
    #[cfg(not(target_os = "android"))]
    let board = PlatformClipboard::default();
    Some(Rc::new(move |text: &str| board.write_text(text).is_ok()))
}

#[cfg(target_os = "android")]
static ANDROID_APP: std::sync::OnceLock<vieww_platform_winit::AndroidApp> = std::sync::OnceLock::new();

/// Mount on the device as it is: ambient motion only where the tier allows
/// it, and the sensors only then.
#[cfg(not(target_arch = "wasm32"))]
fn start(driver: &mut vieww::FrameDriver, slot: &Slot) {
    let motion = Motion::gate(!driver.quality().ambient_motion, false);
    let runtime = driver.elements().runtime().clone();
    let dir = data_dir();
    let host = Host {
        client: Some(Rc::new(vieww::network::tcp::TcpClient::default())),
        // Two: a row of tiles is read as it comes on screen, and the frames
        // keep the fast cores.
        workers: Some(std::sync::Arc::new(vieww::foundation::task::Pool::with_threads(2))),
        save: Some({
            let dir = dir.clone();
            Rc::new(move |saved: &Saved| saved.save(&dir).map_err(|e| e.to_string()))
        }),
        dir: Some(dir.clone()),
        copy: clipboard(),
        ..Host::default()
    };
    // The account's server: [`SERVER`], or TRAVELNN_SERVER=https://host (or
    // http://host:port on a trusted network), or none with
    // TRAVELNN_SERVER=off.
    let server = Some(std::env::var("TRAVELNN_SERVER").unwrap_or_else(|_| SERVER.to_owned())).filter(|s| s.starts_with("https://") || s.starts_with("http://"));
    let pump = Pump::new();
    let session = dir.join("session.json");
    let host = match &server {
        Some(base) => Host {
            remote: Some(Rc::new(SocketRemote {
                base: base.clone(),
                // TRAVELNN_CA=ca.pem: a server whose certificate comes from
                // a private authority (a company's, or one made for testing).
                trust: std::env::var("TRAVELNN_CA")
                    .ok()
                    .and_then(|path| std::fs::read(path).ok())
                    .and_then(|pem| vieww::network::tcp::Trust::with_pem(&pem).ok())
                    .unwrap_or_default(),
            })),
            spawn: Some(pump.spawner()),
            keep: Some({
                let session = session.clone();
                Rc::new(move |kept: Option<&account::Kept>| {
                    let _ = match kept.and_then(|k| serde_json::to_string(k).ok()) {
                        Some(text) => std::fs::write(&session, text),
                        None => std::fs::remove_file(&session),
                    };
                })
            }),
            ..host
        },
        None => host,
    };
    let asking = host.remote.clone();
    let app = attach(driver, build(&runtime, motion, today(), Saved::open(&dir), host));
    if server.is_some() {
        let turning = Rc::new(RefCell::new(PumpTicker(pump)));
        driver.tickers().add(&turning);
        // Kept for the life of the app: the driver holds it weakly.
        std::mem::forget(turning);
        let kept = std::fs::read_to_string(&session).ok().and_then(|text| serde_json::from_str::<account::Kept>(&text).ok());
        match (kept, app.account()) {
            (Some(kept), Some(account)) => app.spawn(account.resume(kept)),
            // Nobody signed in: is there a server to sign in to? Without one
            // the way in offers a look round instead of a dead end.
            _ => {
                let (asked, remote) = (app.clone(), asking);
                app.spawn(async move {
                    if let Some(remote) = remote {
                        let health = remote.send(account::Call { method: "GET", path: "/health".to_owned(), token: None, body: String::new() }).await;
                        asked.unreachable.set(health.status != 200);
                    }
                });
            }
        }
    }
    let mut shake = None;
    if motion == Motion::Ambient {
        let sensors = vieww_platform_winit::sensors::device();
        app.tilt.listen(&*sensors);
        let shaken = Rc::downgrade(&app);
        shake = vieww_ui_kit::sense::ShakeDetector::listen(&*sensors, move || {
            if let Some(app) = shaken.upgrade() {
                // A shake means "another one" only where a plan is showing.
                if app.screen.peek() == Screen::Plan {
                    app.shuffle();
                }
            }
        });
    }
    *slot.borrow_mut() = Some((app, shake));
}

/// [`start`] as a person launches it: under the splash.
#[cfg(not(target_arch = "wasm32"))]
fn launch(driver: &mut vieww::FrameDriver, slot: &Slot) {
    let splash = splash::splash()
        .after(vieww_platform_winit::launch_screen_cover())
        .around(driver.elements().runtime());
    driver.set_around(Some(splash));
    start(driver, slot);
}

#[cfg(not(target_arch = "wasm32"))]
pub fn run() {
    #[cfg(target_os = "ios")]
    vieww_ui_kit::sense::set_haptics(Rc::new(vieww_platform_winit::mobile_services::IosServices));
    let (app, slot) = configure(vieww_platform_winit::App::new().size(SURFACE));
    match app.run(move |driver| launch(driver, &slot)) {
        Ok(report) => println!("{report}"),
        Err(error) => eprintln!("travelnn failed to start: {error}"),
    }
}

/// Android calls this, not `main`: the activity loads the library.
#[cfg(all(target_os = "android", not(feature = "hosted")))]
#[no_mangle]
fn android_main(android: vieww_platform_winit::AndroidApp) {
    if let Some(dir) = android.internal_data_path() {
        let _ = ANDROID_DIR.set(dir);
    }
    let _ = ANDROID_APP.set(android.clone());
    vieww_ui_kit::sense::set_haptics(Rc::new(vieww_platform_winit::mobile_services::AndroidServices::new(&android)));
    android_logger::init_once(android_logger::Config::default().with_max_level(log::LevelFilter::Info));
    let (app, slot) = configure(vieww_platform_winit::App::new());
    // A Firebase Game Loop launch measures the app (CI-01) and ends itself.
    // Its scroll phase is Home; its sheet phase is the map, travelling.
    let farm = vieww_platform_winit::farm::Farm::from_launch(&android, "travelnn");
    let measured = farm.is_some();
    let app = match farm {
        Some(farm) => {
            let slot = slot.clone();
            farm.sheet(move |open| {
                if let Some((app, _)) = slot.borrow().as_ref() {
                    app.show_for_measuring(open);
                }
            })
            .install(app)
        }
        // The framework chooses the rasteriser: a phone's default.
        None => app,
    };
    let result = app.run_android(android, move |driver| {
        if measured {
            // No splash in the numbers, and no sign-in in the way.
            start(driver, &slot);
            if let Some((app, _)) = slot.borrow().as_ref() {
                app.preview.set(true);
            }
        } else {
            launch(driver, &slot);
        }
    });
    if let Err(error) = result {
        log::error!("travelnn failed to start: {error}");
    }
}

/// travelnn opened inside a bundle (`vieww_platform_winit::hosted`).
#[cfg(not(target_arch = "wasm32"))]
pub mod hosted {
    use vieww_platform_winit::hosted::{Host, Hosted};

    use super::{start, theme, Screen, Slot};

    struct Open(Slot);

    impl Hosted for Open {
        fn back(&mut self) -> bool {
            self.0.borrow().as_ref().is_some_and(|(app, _)| app.back())
        }

        /// The farm's sheet is the map: the heaviest screen here, and the one
        /// a trip is looked at on.
        fn sheet(&mut self, open: bool) {
            if let Some((app, _)) = self.0.borrow().as_ref() {
                app.go(if open { Screen::Map } else { Screen::Home });
            }
        }

        fn visit(&mut self, step: usize) -> Option<&'static str> {
            const WALK: [(&str, Option<Screen>); 11] = [
                ("leaves", Some(Screen::Leaves)),
                ("plan", Some(Screen::Plan)),
                ("map", Some(Screen::Map)),
                ("crew", Some(Screen::Crew)),
                ("home", Some(Screen::Home)),
                ("offline", Some(Screen::Offline)),
                ("back", None),
                ("import", Some(Screen::Import)),
                ("back", None),
                ("history", Some(Screen::History)),
                ("back", None),
            ];
            let (name, to) = *WALK.get(step)?;
            if let Some((app, _)) = self.0.borrow().as_ref() {
                match to {
                    Some(screen) => app.go(screen),
                    None => {
                        app.back();
                    }
                }
            }
            Some(name)
        }
    }

    impl Drop for Open {
        fn drop(&mut self) {
            // The shake detector's subscription goes with the slot.
            if let Some((app, _)) = self.0.borrow_mut().take() {
                app.tilt.stop();
            }
        }
    }

    /// Open the app on `driver`.
    pub fn open(driver: &mut vieww::FrameDriver, host: Host) -> Box<dyn Hosted> {
        #[cfg(target_os = "android")]
        {
            let _ = super::ANDROID_DIR.set(host.dir.clone());
            let _ = super::ANDROID_APP.set(host.android.clone());
        }
        driver.set_theme(theme());
        let slot = Slot::default();
        start(driver, &slot);
        if host.unattended {
            // "Look round without an account", as a person can press it.
            if let Some((app, _)) = slot.borrow().as_ref() {
                app.preview.set(true);
            }
        }
        Box::new(Open(slot))
    }
}

#[cfg(test)]
mod contrast_tests {
    use super::*;

    /// WCAG 2.1 contrast ratio (SC 1.4.3).
    fn ratio(a: Color, b: Color) -> f32 {
        fn lin(v: u8) -> f32 {
            let c = f32::from(v) / 255.0;
            if c <= 0.039_28 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
        }
        fn lum(c: Color) -> f32 {
            0.2126 * lin(c.r) + 0.7152 * lin(c.g) + 0.0722 * lin(c.b)
        }
        let (x, y) = (lum(a), lum(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    #[test]
    fn text_tokens_meet_aa_on_every_ground() {
        for (what, fg) in [("INK", INK), ("MUTED", MUTED), ("CORAL", CORAL), ("TEAL", TEAL)] {
            for (on, bg) in [("PAPER", PAPER), ("CARD", CARD), ("LAND", LAND), ("accent tint", skin().accent_tint)] {
                let r = ratio(fg, bg);
                assert!(r >= 4.5, "{what} on {on}: {r:.2}:1");
            }
        }
        assert!(ratio(PAPER, INK) >= 7.0, "toasts");
    }
}

/// The server through the browser's `fetch`.
#[cfg(target_arch = "wasm32")]
struct FetchRemote {
    /// Where the API is: `/v1` on this site, unless the page says otherwise.
    base: String,
}

#[cfg(target_arch = "wasm32")]
impl account::Remote for FetchRemote {
    fn send(&self, call: account::Call) -> account::Pending<account::Reply> {
        use wasm_bindgen::{JsCast, JsValue};
        use wasm_bindgen_futures::JsFuture;
        let url = format!("{}{}", self.base, call.path);
        Box::pin(async move {
            let unreachable = account::Reply { status: 0, body: String::new() };
            let asked = async {
                let options = web_sys::RequestInit::new();
                options.set_method(call.method);
                let headers = web_sys::Headers::new()?;
                headers.set("Content-Type", "application/json")?;
                if let Some(token) = &call.token {
                    headers.set("Authorization", &format!("Bearer {token}"))?;
                }
                options.set_headers(&headers);
                if !call.body.is_empty() {
                    options.set_body(&JsValue::from_str(&call.body));
                }
                let request = web_sys::Request::new_with_str_and_init(&url, &options)?;
                let window = web_sys::window().ok_or(JsValue::NULL)?;
                let response: web_sys::Response = JsFuture::from(window.fetch_with_request(&request)).await?.dyn_into()?;
                let body = JsFuture::from(response.text()?).await?.as_string().unwrap_or_default();
                Ok::<_, JsValue>(account::Reply { status: response.status(), body })
            };
            asked.await.unwrap_or(unreachable)
        })
    }
}

/// The browser's entry point: the browser-native build.
///
/// Two mounts on one page (`web/index.html`):
///
/// * `<canvas id="map">`, the size of the window and behind everything, is
///   vieww's own rasteriser drawing **only the map** — the one part of the
///   app that is pixels. It repaints when the map moves and at no other time.
/// * `<div id="app">` is the pages, as real elements ([`dom`]): the browser
///   lays them out, scrolls them, draws their text and takes the typing.
///
/// The two are instances of the same [`App`], paired ([`App::pair`]): the map
/// shows what the pages hold, and a place tapped on the map is picked on the
/// pages. What the person tells the app is kept in the browser's own storage
/// for this site, and nowhere else.
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen(start)]
pub fn start() -> Result<(), wasm_bindgen::JsValue> {
    use vieww_platform_web::{WebApp, WebSurface};
    use wasm_bindgen::closure::Closure;
    use wasm_bindgen::{JsCast, JsValue};

    const KEY: &str = "travelnn";
    const SESSION: &str = "travelnn.session";
    fn storage() -> Option<web_sys::Storage> {
        web_sys::window()?.local_storage().ok().flatten()
    }
    fn window_size() -> Size {
        let read = |v: Result<JsValue, JsValue>| v.ok().and_then(|v| v.as_f64()).unwrap_or(0.0);
        #[allow(clippy::cast_possible_truncation)]
        web_sys::window().map_or(SURFACE, |w| Size::new(read(w.inner_width()) as f32, read(w.inner_height()) as f32))
    }
    let failed = |error: &dyn std::fmt::Display| JsValue::from_str(&error.to_string());
    let window = web_sys::window().ok_or_else(|| JsValue::from_str("no window"))?;
    let document = window.document().ok_or_else(|| JsValue::from_str("no document"))?;
    let saved = storage()
        .and_then(|s| s.get_item(KEY).ok().flatten())
        .map_or_else(Saved::fresh, |text| Saved::from_text(&text));

    // The map, on its canvas.
    let map: Rc<RefCell<Option<Rc<App>>>> = Rc::new(RefCell::new(None));
    let (slot, for_map) = (map.clone(), saved.clone());
    WebApp::new(WebSurface::by_id("map").map_err(|e| failed(&e))?)
        // See-through: where a real base map has loaded under the canvas it
        // shows; where it has not, the chart paints its own sea and land.
        .background(Color::rgba(0, 0, 0, 0))
        .fill_window(true)
        // While the map moves, whatever resolution keeps the frame rate; a
        // moment after it stops, sharp again. A map is shapes and a few
        // names, so one and a half device pixels a point is sharp enough
        // and little more than half the work of two.
        .adaptive_resolution(true)
        .max_scale(1.5)
        .mount_with(move |driver| {
            let runtime = driver.elements().runtime().clone();
            let motion = Motion::gate(!driver.quality().ambient_motion, false);
            let app = build(&runtime, motion, today(), for_map.clone(), Host::default());
            attach_map(driver, &app);
            *slot.borrow_mut() = Some(app);
        })
        .map(std::mem::forget)
        .map_err(|e| failed(&e))?;
    let map = map.borrow().clone().ok_or_else(|| JsValue::from_str("the map did not mount"))?;

    // The base map: OpenStreetMap's tiles as the browser's own images, under
    // the canvas, following the view. The address can be changed by the page
    // (`window.TRAVELNN_TILES`); an empty one keeps the built-in sketch.
    let template = js_sys::Reflect::get(&window, &JsValue::from_str("TRAVELNN_TILES"))
        .ok()
        .and_then(|v| v.as_string())
        .unwrap_or_else(|| "https://tile.openstreetmap.org/{z}/{x}/{y}.png".to_owned());
    if let (false, Some(layer)) = (template.is_empty(), document.get_element_by_id("tiles")) {
        let shown: Rc<RefCell<std::collections::HashMap<map::TileId, web_sys::HtmlElement>>> = Rc::default();
        let (for_view, holder, pages) = (shown.clone(), layer.clone(), document.clone());
        map.watch_view(move |view, size| {
            // The whole zoom nearest the view's, and how far the view is from it.
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let z = (view.zoom.round() as u8).clamp(3, 18);
            let scale = 2f64.powf(f64::from(view.zoom) - f64::from(z));
            let side = 256.0 * scale;
            let world = 256.0 * f64::from(1u32 << z);
            let (cx, cy) = (view.center.0 * world, view.center.1 * world);
            let mut shown = for_view.borrow_mut();
            let wanted = map::visible_tiles(&view, size, z);
            shown.retain(|tile, element| {
                let keep = wanted.contains(tile);
                if !keep {
                    element.remove();
                }
                keep
            });
            for tile in wanted {
                let element = shown.entry(tile).or_insert_with(|| {
                    let image: web_sys::HtmlElement = pages.create_element("img").ok().and_then(|e| e.dyn_into().ok()).unwrap_or_else(|| unreachable!());
                    let _ = image.set_attribute("alt", "");
                    let _ = image.set_attribute("draggable", "false");
                    let _ = image.set_attribute("src", &tile.url(&template));
                    let _ = holder.append_child(&image);
                    image
                });
                let x = (f64::from(tile.x) * 256.0 - cx) * scale + f64::from(size.width) / 2.0;
                let y = (f64::from(tile.y) * 256.0 - cy) * scale + f64::from(size.height) / 2.0;
                // A hair over, so neighbours never show a seam between them.
                let _ = element.style().set_property("transform", &format!("translate({x:.2}px,{y:.2}px)"));
                let _ = element.style().set_property("width", &format!("{:.2}px", side + 0.6));
                let _ = element.style().set_property("height", &format!("{:.2}px", side + 0.6));
            }
        });
        // The first tile to arrive is what says there is a base map; one
        // that fails is hidden, and the sketch stays where none arrive.
        let loaded = map.clone();
        let on_load = Closure::<dyn FnMut(web_sys::Event)>::new(move |event: web_sys::Event| {
            if let Some(image) = event.target().and_then(|t| t.dyn_into::<web_sys::HtmlElement>().ok()) {
                let _ = image.style().set_property("opacity", "1");
            }
            loaded.base_map_loaded(true);
            if let Some(credit) = web_sys::window().and_then(|w| w.document()).and_then(|d| d.get_element_by_id("credit")) {
                let _ = credit.set_attribute("class", "on");
            }
        });
        layer.add_event_listener_with_callback_and_bool("load", on_load.as_ref().unchecked_ref(), true)?;
        on_load.forget();
        let on_error = Closure::<dyn FnMut(web_sys::Event)>::new(move |event: web_sys::Event| {
            if let Some(image) = event.target().and_then(|t| t.dyn_into::<web_sys::HtmlElement>().ok()) {
                let _ = image.style().set_property("display", "none");
            }
        });
        layer.add_event_listener_with_callback_and_bool("error", on_error.as_ref().unchecked_ref(), true)?;
        on_error.forget();
    }

    // The pages, as elements.
    let runtime = Runtime::new();
    // The API is `/v1` on this site, unless the page names another
    // (`window.TRAVELNN_API = "https://api.example/v1"`).
    let api = js_sys::Reflect::get(&window, &JsValue::from_str("TRAVELNN_API")).ok().and_then(|v| v.as_string()).unwrap_or_else(|| "/v1".to_owned());
    let remote: Rc<dyn account::Remote> = Rc::new(FetchRemote { base: api.trim_end_matches('/').to_owned() });
    let host = Host {
        // The browser fetches and decodes its own tiles.
        workers: None,
        dir: None,
        client: None,
        save: Some(Rc::new(|saved: &Saved| {
            storage()
                .ok_or_else(|| "this browser gives the page no storage".to_owned())?
                .set_item(KEY, &saved.to_text())
                .map_err(|_| "the browser's storage is full or switched off".to_owned())
        })),
        copy: Some(Rc::new(|text: &str| {
            web_sys::window().is_some_and(|w| {
                let _ = w.navigator().clipboard().write_text(text);
                true
            })
        })),
        // The page's own file field, which only a tap may open.
        pick: Some(Rc::new(|| {
            if let Some(field) = web_sys::window().and_then(|w| w.document()).and_then(|d| d.get_element_by_id("file")).and_then(|e| e.dyn_into::<web_sys::HtmlElement>().ok()) {
                field.click();
            }
        })),
        remote: Some(remote.clone()),
        spawn: Some(Rc::new(wasm_bindgen_futures::spawn_local)),
        // The session, so a reload does not ask for the password again.
        keep: Some(Rc::new(|kept: Option<&account::Kept>| {
            if let Some(storage) = storage() {
                let _ = match kept.and_then(|k| serde_json::to_string(k).ok()) {
                    Some(text) => storage.set_item(SESSION, &text),
                    None => storage.remove_item(SESSION),
                };
            }
        })),
        cost: None,
    };
    let ui = build(&runtime, Motion::Still, today(), saved, host);
    ui.draw_with_browser(window_size());
    App::pair(&ui, &map);

    // Carry on from a kept session; and find out whether there is a server
    // at all, so that where there is none the page can say so.
    if let Some(account) = ui.account() {
        let kept = storage().and_then(|s| s.get_item(SESSION).ok().flatten()).and_then(|text| serde_json::from_str::<account::Kept>(&text).ok());
        let asked = ui.clone();
        wasm_bindgen_futures::spawn_local(async move {
            let health = remote.send(account::Call { method: "GET", path: "/health".to_owned(), token: None, body: String::new() }).await;
            if health.status != 200 {
                asked.unreachable.set(true);
            } else if let Some(kept) = kept {
                account.resume(kept).await;
            }
        });
    }

    // The window changed shape: the pages are laid out for the new one.
    let resized = ui.clone();
    let on_resize = Closure::<dyn FnMut()>::new(move || resized.window.set(window_size()));
    window.add_event_listener_with_callback("resize", on_resize.as_ref().unchecked_ref())?;
    on_resize.forget();

    // A file chosen: read into memory, and no further than this page.
    if let Some(field) = document.get_element_by_id("file").and_then(|e| e.dyn_into::<web_sys::HtmlInputElement>().ok()) {
        let (reader, chooser) = (ui.clone(), field.clone());
        let on_file = Closure::<dyn FnMut()>::new(move || {
            let Some(file) = chooser.files().and_then(|f| f.get(0)) else { return };
            let reader = reader.clone();
            // Emptied, so that the same file can be chosen again.
            let (name, chooser) = (file.name(), chooser.clone());
            wasm_bindgen_futures::spawn_local(async move {
                #[allow(clippy::cast_precision_loss)]
                let bytes = if file.size() > files::MOST as f64 {
                    vec![0; files::MOST + 1]
                } else {
                    wasm_bindgen_futures::JsFuture::from(file.array_buffer()).await.map(|b| js_sys::Uint8Array::new(&b).to_vec()).unwrap_or_default()
                };
                chooser.set_value("");
                reader.take_file(&name, &bytes);
            });
        });
        field.add_event_listener_with_callback("change", on_file.as_ref().unchecked_ref())?;
        on_file.forget();
    }

    // Typing goes into the browser's own fields; what is in them is what the
    // app reads when a button is pressed.
    let typed = ui.clone();
    let on_input = Closure::<dyn FnMut(web_sys::Event)>::new(move |event: web_sys::Event| {
        let Some(target) = event.target() else {
            return;
        };
        let value = if let Some(area) = target.dyn_ref::<web_sys::HtmlTextAreaElement>() {
            area.value()
        } else if let Some(input) = target.dyn_ref::<web_sys::HtmlInputElement>() {
            input.value()
        } else {
            return;
        };
        let name = target.dyn_ref::<web_sys::Element>().and_then(|e| e.get_attribute("data-field")).unwrap_or_default();
        typed.text(&name).set(TextEditingValue::new(&value));
    });
    document.add_event_listener_with_callback("input", on_input.as_ref().unchecked_ref())?;
    on_input.forget();
    // And when the app has taken it, the field is emptied.
    let fields = document.clone();
    let holds = ui.clone();
    ui.on_paste_cleared(move || {
        let Ok(found) = fields.query_selector_all("[data-field]") else {
            return;
        };
        for index in 0..found.length() {
            let Some(node) = found.item(index) else {
                continue;
            };
            // What the app holds is what the field shows: a username stays.
            let name = node.dyn_ref::<web_sys::Element>().and_then(|e| e.get_attribute("data-field")).unwrap_or_default();
            let value = holds.text(&name).peek().text;
            if let Some(area) = node.dyn_ref::<web_sys::HtmlTextAreaElement>() {
                area.set_value(&value);
            } else if let Some(input) = node.dyn_ref::<web_sys::HtmlInputElement>() {
                input.set_value(&value);
            }
        }
    });

    vieww_platform_web_dom::DomApp::mount_in("app", runtime, dom::root(&ui))
        .map(std::mem::forget)
        .map_err(|e| failed(&e))?;
    // Leaked on purpose: the page is the app's whole life.
    std::mem::forget((ui, map));
    Ok(())
}
