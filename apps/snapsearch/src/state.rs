//! One state object, one place — the prototype's rule that all screen state
//! lives in a single object, one field per future `Signal`.
//!
//! `AppState` is `Clone` because every field is `Rc`-backed, so handlers,
//! the frame clock and widget `build`s can all hold one.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use vieww::element::{ScrollController, ScrollTimeline, TimelinePlayer};
use vieww::gestures::ScrollPhysics;
use vieww::prelude::*;

use vieww::foundation::mobile::{PhotoLibrary, PhotoPicker, PHOTOS};
use vieww::foundation::permission::{PermissionState, Permissions};
use vieww::foundation::Storage;

use crate::embed::{Embedder, EmbeddingIndex};
use crate::library::{self, Loader, Origin};
use crate::photo::{self, Photo};
use crate::widgets::SpaceLayout;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchMode {
    Text,
    Photo,
}

/// How the library's content is presented.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LibraryView {
    /// The masonry grid — recency-shaped, one tile per photo.
    Grid,
    /// The Space map — similarity-shaped, photos placed by their
    /// embeddings through a force layout, matches ringed in viridis.
    Space,
}

/// Where the Space layout stands.
pub enum SpaceStatus {
    /// Laid out: the photos it placed, parallel to its positions.
    Ready { layout: Rc<SpaceLayout>, photos: Rc<Vec<Photo>> },
    /// Being computed on a worker (or waiting for the library to finish
    /// loading) — the screen shows a skeleton, not a frozen frame.
    Computing,
}

/// What a layout was computed from: the index's version and how many photos
/// it placed. Equal keys mean an identical layout, so the cache can answer
/// without recomputing.
type LayoutKey = (u64, usize);

#[derive(Default)]
struct LayoutCache {
    ready: Option<(LayoutKey, Rc<SpaceLayout>, Rc<Vec<Photo>>)>,
    /// The key being computed and the photos the job was started with, so
    /// its result pairs with exactly the photos it placed.
    in_flight: Option<(LayoutKey, Rc<Vec<Photo>>)>,
}

/// A photo and how well it matched, `0.0..=1.0`.
pub type Match = (Photo, f32);

#[derive(Clone)]
pub struct AppState {
    pub photos: Signal<Rc<Vec<Photo>>>,
    /// `None` until a search has run. `Some(empty)` is a real, different
    /// state — "we looked, and nothing was close enough" — and the screen
    /// says so rather than showing the whole library back.
    pub results: Signal<Option<Rc<Vec<Match>>>>,
    pub mode: Signal<SearchMode>,
    pub text_query: Signal<String>,
    pub ref_photo: Signal<Option<Photo>>,
    pub sheet_open: Signal<bool>,
    pub searching: Signal<bool>,
    pub progress: Signal<f32>,
    pub toast: Signal<Option<String>>,
    /// A shared, slow clock driving the masonry's ambient drift and
    /// live-replace. One signal, and each tile derives its own phase from
    /// its index — the prototype's per-tile `animation-delay` trick.
    pub tick: Signal<u64>,

    /// Grid or Space — how the library is being looked at. The Space view
    /// is the embedding space made visible; see `widgets::space_map`.
    pub view: Signal<LibraryView>,

    /// The encoder behind search, and the index of the library it built.
    ///
    /// Both are plain `Rc`s rather than `Signal`s: nothing rebuilds when
    /// they change because they do not change — the index is built once at
    /// startup and read on every search.
    pub embedder: Arc<dyn Embedder>,

    /// The vector index. Grows as photos arrive, so it is behind a
    /// `RefCell` rather than being built once and frozen.
    pub index: Rc<RefCell<EmbeddingIndex>>,

    /// Where this run's photos came from, so the header can say.
    pub origin: Signal<Origin>,

    /// The background reader/decoder/embedder.
    pub loader: Rc<RefCell<Loader>>,

    /// How many photos are still on their way in: what keeps the frames
    /// coming while they arrive.
    pub loading: Signal<usize>,
    /// Of those, how many no earlier launch has read. Drives the indexing
    /// line: a library read before is not being indexed, it is being shown.
    pub indexing: Signal<usize>,

    /// The photo open full-screen, if any.
    pub detail: Signal<Option<Photo>>,
    /// The open photo is on its way out.
    pub detail_closing: Signal<bool>,

    /// The full-resolution decode of [`Self::detail`], once a worker has
    /// finished it. `None` means "still showing the thumbnail".
    pub detail_full: Signal<Option<crate::photo::Image_>>,

    /// Where background work goes. Held here as well as in the loader
    /// because opening a photo starts a one-off decode.
    pub spawner: Arc<dyn vieww::foundation::task::Spawn>,

    full_rx: Rc<std::sync::mpsc::Receiver<(String, crate::photo::Image_)>>,
    full_tx: std::sync::mpsc::Sender<(String, crate::photo::Image_)>,

    /// Persistent key/value store, when the platform provides one.
    /// `None` on a platform without it — the app then re-embeds every
    /// launch rather than failing.
    pub storage: Option<Rc<dyn Storage>>,

    /// Where the library is scrolled to.
    ///
    /// Lives here rather than on the screen so the frame clock can read it
    /// without going through the widget tree — [`Self::sync_scroll`] needs
    /// it every frame.
    pub scroll: ScrollController,

    /// 0→1 across the first [`HEADER_RANGE`] pixels of scroll, driving the
    /// collapsing header.
    ///
    /// `ScrollTimeline` is **pull-based** — it is never pushed to. Something
    /// has to call `update(offset)`, and that is `sync_scroll`.
    pub header: Rc<ScrollTimeline>,

    /// One reveal value per result slot, staggered 0→1 when a search lands.
    ///
    /// A fixed pool rather than one per photo: the timeline is built once at
    /// start-up, and a timeline holds its `Signal`s by value, so the set it
    /// animates cannot change afterwards.
    pub reveal: Rc<Vec<Signal<f32>>>,

    /// Filled in by `app::build_root`, which is the only place with the
    /// `&mut Tickers` that `Timeline::attach` needs. Every `TimelinePlayer`
    /// method takes `&self`, so from here on it can be driven from a
    /// handler like any other captured value.
    pub reveal_player: Rc<RefCell<Option<TimelinePlayer>>>,

    search_started: Rc<Cell<Option<Instant>>>,
    toast_shown_at: Rc<Cell<u64>>,

    /// The Space layout and the job that is making the next one.
    layout: Rc<RefCell<LayoutCache>>,
    layout_rx: Rc<std::sync::mpsc::Receiver<(LayoutKey, SpaceLayout)>>,
    layout_tx: std::sync::mpsc::Sender<(LayoutKey, SpaceLayout)>,
    /// The sample pictures' vectors, arriving from a worker one at a time:
    /// which fall-back they belong to, the photo's id, the vector.
    samples_rx: Rc<std::sync::mpsc::Receiver<(u64, String, Vec<f32>)>>,
    samples_tx: std::sync::mpsc::Sender<(u64, String, Vec<f32>)>,
    /// Which fall-back to samples is current, and how many of its vectors
    /// are still to come.
    samples_epoch: Rc<Cell<u64>>,
    samples_pending: Rc<Cell<usize>>,
    /// Where the library was scrolled to when last looked at, and when it
    /// last moved.
    scrolled_from: Rc<Cell<f32>>,
    scrolled_at: Rc<Cell<Option<Instant>>>,
    /// True while a layout job is out. Read by the screen so it keeps asking
    /// for frames until the result can be collected.
    pub layout_pending: Signal<bool>,
    /// Bumped when a layout lands, so the Space view rebuilds.
    pub layout_epoch: Signal<u64>,

    /// `(skipped by the scan limit, files that failed to load)`.
    pub load_issues: Signal<(usize, usize)>,

    /// The query's embedding, computed on a worker. `search_id` ties a
    /// result to the search that asked for it, so a stale one is ignored.
    search_rx: Rc<std::sync::mpsc::Receiver<(u64, Vec<Vec<f32>>)>>,
    search_tx: std::sync::mpsc::Sender<(u64, Vec<Vec<f32>>)>,
    search_id: Rc<Cell<u64>>,
    search_queries: Rc<RefCell<Option<Vec<Vec<f32>>>>>,

    /// How far the search sheet has been dragged down (logical px).
    pub sheet_drag: Signal<f32>,

    /// How far the library is scrolled and how tall its viewport is,
    /// quantised to bands so the grid rebuilds once per band, not per frame.
    pub scroll_band: Signal<i64>,

    /// What stands between the app and the person's own photos right now.
    pub access: Signal<Access>,
    /// The phone's library is readable and has not been listed yet: listed a
    /// few frames after the first, by [`Self::list_when_due`].
    listing_due: Rc<Cell<u8>>,
    phone: Rc<RefCell<Phone>>,
    /// Every photo already queued or shown, so a refresh adds only new ones.
    known: Rc<RefCell<std::collections::HashSet<std::path::PathBuf>>>,
}

/// Where the app stands with the person's photo library.
///
/// Each state is a different thing to say on screen, which is why this is
/// not a `bool`: "allow access" to somebody who already refused for good
/// opens a dialog that never appears.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    /// Nothing to ask: the library is loaded, or this platform has none to
    /// offer and the pictures on screen are all there is.
    Ready,
    /// The library can be asked for. Explain, then ask.
    Ask,
    /// Refused for good; only the system Settings can change it.
    Blocked,
    /// No permission here — the person hands photos over through the system
    /// picker (iOS).
    Add,
}

/// The phone's side of photo access: whichever of these the platform has.
///
/// All optional, so a desktop run and the tests simply leave them out.
#[derive(Default)]
pub struct Phone {
    /// The permission dialog (Android).
    pub permissions: Option<Rc<dyn Permissions>>,
    /// The whole library, once permitted (Android).
    pub library: Option<Arc<dyn PhotoLibrary>>,
    /// The system photo picker (iOS).
    pub picker: Option<Rc<dyn PhotoPicker>>,
    /// Opens this app's page in the system Settings.
    pub open_settings: Option<Rc<dyn Fn()>>,
    /// Where photos handed over through the picker are kept.
    pub imports: Option<std::path::PathBuf>,
}

/// The most photos one trip to the picker may bring back.
pub const PICK_LIMIT: usize = 100;

/// How often, in clock ticks, the device library is looked at again for
/// photos taken since (about every half minute).
const REFRESH_TICKS: u64 = 220;

/// How far the library scrolls before the header is fully collapsed.
pub const HEADER_RANGE: f32 = 150.0;

/// How long between one result tile appearing and the next.
pub const REVEAL_STAGGER_MS: u64 = 45;

/// The shortest a search takes on screen, so results never arrive as a one-frame flash.
const SEARCH_MIN_SECS: f32 = 0.25;


/// How many ticks a toast stays up.
const TOAST_TICKS: u64 = 12;

/// The most results to show.
const MAX_RESULTS: usize = 12;

/// How close to the best match a result must score to be shown, when the
/// encoder understands meaning. Measured on the bundled model: a described
/// picture scores about 0.30 and unrelated ones 0.15–0.22.
const SEMANTIC_KEEP: f32 = 0.86;

impl AppState {
    pub fn new(
        runtime: &Runtime,
        embedder: Arc<dyn Embedder>,
        spawner: Arc<dyn vieww::foundation::task::Spawn>,
        loader: Loader,
        storage: Option<Rc<dyn Storage>>,
    ) -> Self {
        let (full_tx, full_rx) = std::sync::mpsc::channel();
        let (layout_tx, layout_rx) = std::sync::mpsc::channel();
        let (samples_tx, samples_rx) = std::sync::mpsc::channel();
        let (search_tx, search_rx) = std::sync::mpsc::channel();
        // Opens on nothing. Either a scan fills it with real photos, or
        // `fall_back_to_samples` puts the generated set in — and the header
        // says which.
        let photos: Rc<Vec<Photo>> = Rc::new(Vec::new());
        let index = Rc::new(RefCell::new(EmbeddingIndex::new()));

        // Android physics on every platform for now: the difference from
        // iOS's is subtle, and the framework's iOS rendering is still
        // unverified, so matching it would be tuning against nothing.
        let scroll = ScrollController::new(runtime, ScrollPhysics::android());

        let reveal = Rc::new(
            (0..MAX_RESULTS)
                .map(|_| runtime.signal(1.0f32))
                .collect::<Vec<_>>(),
        );

        Self {
            origin: runtime.signal(Origin::Samples),
            loader: Rc::new(RefCell::new(loader)),
            loading: runtime.signal(0),
            indexing: runtime.signal(0),
            detail: runtime.signal(None),
            detail_closing: runtime.signal(false),
            detail_full: runtime.signal(None),
            spawner,
            full_rx: Rc::new(full_rx),
            full_tx,
            storage,
            scroll,
            header: Rc::new(ScrollTimeline::new(runtime, 0.0, HEADER_RANGE)),
            reveal,
            reveal_player: Rc::new(RefCell::new(None)),
            photos: runtime.signal(photos),
            results: runtime.signal(None),
            mode: runtime.signal(SearchMode::Text),
            text_query: runtime.signal(String::new()),
            ref_photo: runtime.signal(None),
            sheet_open: runtime.signal(false),
            searching: runtime.signal(false),
            progress: runtime.signal(0.0),
            toast: runtime.signal(None),
            tick: runtime.signal(0u64),
            view: runtime.signal(LibraryView::Grid),
            embedder,
            index,
            search_started: Rc::new(Cell::new(None)),
            toast_shown_at: Rc::new(Cell::new(0)),
            layout: Rc::new(RefCell::new(LayoutCache::default())),
            layout_rx: Rc::new(layout_rx),
            layout_tx,
            samples_rx: Rc::new(samples_rx),
            samples_tx,
            samples_epoch: Rc::new(Cell::new(0)),
            samples_pending: Rc::new(Cell::new(0)),
            scrolled_from: Rc::new(Cell::new(0.0)),
            scrolled_at: Rc::new(Cell::new(None)),
            layout_pending: runtime.signal(false),
            layout_epoch: runtime.signal(0),
            load_issues: runtime.signal((0, 0)),
            search_rx: Rc::new(search_rx),
            search_tx,
            search_id: Rc::new(Cell::new(0)),
            search_queries: Rc::new(RefCell::new(None)),
            sheet_drag: runtime.signal(0.0),
            scroll_band: runtime.signal(0),
            access: runtime.signal(Access::Ready),
            listing_due: Rc::new(Cell::new(0)),
            phone: Rc::new(RefCell::new(Phone::default())),
            known: Rc::new(RefCell::new(std::collections::HashSet::new())),
        }
    }

    /// Point the app at a directory and start reading it in.
    pub fn scan_directory(&self, dir: &std::path::Path) {
        let (paths, skipped) = library::scan(dir, library::SCAN_LIMIT);
        if paths.is_empty() {
            self.fall_back_to_samples();
            return;
        }
        self.begin_library(dir.to_path_buf(), paths, skipped);
    }

    /// Replace whatever is on screen with a real library and start reading
    /// it in. `origin` is how the header names it.
    fn begin_library(&self, origin: std::path::PathBuf, paths: Vec<std::path::PathBuf>, skipped: usize) {
        self.origin.set(Origin::Directory(origin));
        self.photos.set(Rc::new(Vec::new()));
        self.index.borrow_mut().clear();
        self.results.set(None);
        *self.known.borrow_mut() = paths.iter().cloned().collect();

        let mut loader = self.loader.borrow_mut();
        loader.skipped = skipped;
        loader.failures.clear();
        loader.enqueue(paths);
        self.loading.set(loader.outstanding());
        self.indexing.set(loader.indexing());
        self.load_issues.set((loader.skipped, 0));
    }

    // -------------------------------------------------- the phone's photos

    /// Hand over the platform's photo services and work out where things
    /// stand. Never shows a dialog: asking is [`Self::request_photos`], and
    /// only happens when the person taps the button that says so.
    pub fn connect_phone(&self, phone: Phone) {
        let imports = phone.imports.clone();
        let has_picker = phone.picker.is_some();
        let state = match (&phone.permissions, &phone.library) {
            (Some(permissions), Some(_)) => Some(permissions.state(PHOTOS)),
            _ => None,
        };
        *self.phone.borrow_mut() = phone;
        match state {
            // Not now. Listing asks the system for up to two thousand
            // photos, on this thread, and at start-up this thread has not put
            // a frame on screen yet: two Pixels measured 4.3 to 5.3 s from
            // launch to the first picture here, against 0.2 to 0.45 s for
            // the five apps that ask for nothing first (2026-12-26). The
            // sample pictures are up first; the person's own replace them.
            Some(PermissionState::Granted) => {
                self.access.set(Access::Ready);
                self.listing_due.set(3);
            }
            Some(PermissionState::Undetermined | PermissionState::Denied) => self.access.set(Access::Ask),
            Some(PermissionState::Blocked) => self.access.set(Access::Blocked),
            // Policy forbids it: nothing to offer, and no button that
            // leads nowhere.
            Some(PermissionState::Restricted) => self.access.set(Access::Ready),
            None if has_picker => {
                self.access.set(Access::Add);
                if let Some(dir) = imports {
                    let (paths, skipped) = library::scan(&dir, library::SCAN_LIMIT);
                    if !paths.is_empty() {
                        self.begin_library("Photos".into(), paths, skipped);
                    }
                }
            }
            None => {}
        }
    }

    /// Whether the phone's library is still waiting to be listed.
    pub fn listing_is_due(&self) -> bool {
        self.listing_due.get() > 0
    }

    /// Called once a frame: lists the phone's library on the third frame
    /// after start-up found it readable. `true` when this call listed it.
    pub fn list_when_due(&self) -> bool {
        match self.listing_due.get() {
            0 => false,
            1 => {
                self.listing_due.set(0);
                self.load_device_library();
                true
            }
            n => {
                self.listing_due.set(n - 1);
                false
            }
        }
    }

    /// The button on the access card: ask, open Settings, or open the
    /// picker — whichever [`Access`] calls for.
    pub fn request_photos(&self) {
        match self.access.peek() {
            Access::Ready => {}
            Access::Ask => {
                let permissions = self.phone.borrow().permissions.clone();
                if let Some(permissions) = permissions {
                    let me = self.clone();
                    permissions.request(PHOTOS, Rc::new(move |answer| me.photos_answered(answer)));
                }
            }
            Access::Blocked => {
                let open = self.phone.borrow().open_settings.clone();
                if let Some(open) = open {
                    open();
                }
            }
            Access::Add => {
                let picker = self.phone.borrow().picker.clone();
                if let Some(picker) = picker {
                    let me = self.clone();
                    picker.pick_photos(
                        PICK_LIMIT,
                        Box::new(move |picked| me.photos_picked(picked.unwrap_or_default())),
                    );
                }
            }
        }
    }

    fn photos_answered(&self, answer: PermissionState) {
        match answer {
            PermissionState::Granted => self.load_device_library(),
            PermissionState::Blocked => {
                self.access.set(Access::Blocked);
                self.show_toast("Photo access is off — turn it on in Settings");
            }
            PermissionState::Restricted => self.access.set(Access::Ready),
            PermissionState::Undetermined | PermissionState::Denied => {
                self.access.set(Access::Ask);
                self.show_toast("No photos read. You can allow it any time.");
            }
        }
    }

    /// Read the device's library in — every photo, newest first.
    fn load_device_library(&self) {
        let Some(device) = self.phone.borrow().library.clone() else {
            return;
        };
        self.access.set(Access::Ready);
        match device.list(library::SCAN_LIMIT) {
            Ok(found) if !found.is_empty() => {
                let paths: Vec<std::path::PathBuf> = found
                    .iter()
                    .map(|p| library::content_path(&p.uri, &p.name, p.modified_secs, p.bytes))
                    .collect();
                // The thumbnails of photos deleted or edited since go: what
                // is kept is what is on the phone.
                if let Some(thumbs) = self.loader.borrow().thumbs() {
                    thumbs.keep_only(paths.iter().map(std::path::PathBuf::as_path));
                }
                self.begin_library("Your photos".into(), paths, 0);
            }
            Ok(_) => self.show_toast("No photos on this phone yet"),
            Err(error) => self.show_toast(format!("Could not read your photos: {error}")),
        }
    }

    /// Look at the device library again and queue what is new — a photo
    /// taken a minute ago should be findable without restarting the app.
    fn refresh_device_library(&self) {
        let Some(device) = self.phone.borrow().library.clone() else {
            return;
        };
        if self.origin.peek() == Origin::Samples {
            // Nothing was there last time; now there might be.
            if device.list(1).is_ok_and(|found| !found.is_empty()) {
                self.load_device_library();
            }
            return;
        }
        let Ok(found) = device.list(library::SCAN_LIMIT) else {
            return;
        };
        let listed: Vec<std::path::PathBuf> = found
            .iter()
            .map(|p| library::content_path(&p.uri, &p.name, p.modified_secs, p.bytes))
            .collect();
        // A photo deleted since, or edited (which lists it under a new
        // path), leaves the wall and the index. Only when the whole library
        // was listed: past the limit, not listed is not the same as gone.
        if found.len() < library::SCAN_LIMIT {
            let still: std::collections::HashSet<&std::path::PathBuf> = listed.iter().collect();
            let gone: Vec<std::path::PathBuf> =
                self.known.borrow().iter().filter(|path| !still.contains(path)).cloned().collect();
            if !gone.is_empty() {
                self.forget(&gone);
            }
        }
        let fresh: Vec<std::path::PathBuf> = {
            let mut known = self.known.borrow_mut();
            listed.into_iter().filter(|path| known.insert(path.clone())).collect()
        };
        if !fresh.is_empty() {
            let mut loader = self.loader.borrow_mut();
            loader.enqueue(fresh);
            self.loading.set(loader.outstanding());
            self.indexing.set(loader.indexing());
        }
    }

    /// Take photos that have left the library off the wall and out of the
    /// index, and their thumbnails off the disk.
    fn forget(&self, gone: &[std::path::PathBuf]) {
        let gone: std::collections::HashSet<&std::path::PathBuf> = gone.iter().collect();
        self.known.borrow_mut().retain(|path| !gone.contains(path));
        let left = |photo: &Photo| photo.source.path().is_some_and(|path| gone.contains(path));
        let photos = self.photos.peek();
        if !photos.iter().any(left) {
            return;
        }
        {
            let mut index = self.index.borrow_mut();
            for photo in photos.iter().filter(|photo| left(photo)) {
                index.remove(&photo.id);
            }
        }
        self.photos.set(Rc::new(photos.iter().filter(|photo| !left(photo)).cloned().collect()));
        // A search still on screen does not go on showing what is gone.
        if let Some(results) = self.results.peek() {
            if results.iter().any(|(photo, _)| left(photo)) {
                self.results.set(Some(Rc::new(results.iter().filter(|(photo, _)| !left(photo)).cloned().collect())));
            }
        }
        if let Some(thumbs) = self.loader.borrow().thumbs() {
            thumbs.keep_only(self.known.borrow().iter().map(std::path::PathBuf::as_path));
        }
    }

    /// Photos handed over through the system picker: keep them in the app's
    /// own folder, so they are still there next launch, and read them in.
    fn photos_picked(&self, picked: Vec<vieww::foundation::mobile::PickedPhoto>) {
        if picked.is_empty() {
            return;
        }
        let Some(dir) = self.phone.borrow().imports.clone() else {
            return;
        };
        if std::fs::create_dir_all(&dir).is_err() {
            self.show_toast("Could not keep those photos");
            return;
        }
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_millis());
        let mut paths = Vec::new();
        for (i, photo) in picked.into_iter().enumerate() {
            // The picker reports names like `IMG_0042`; the bytes say what
            // they are.
            let ext = if photo.bytes.starts_with(&[0x89, b'P', b'N', b'G']) { "png" } else { "jpg" };
            let stem: String = std::path::Path::new(&photo.name)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("photo")
                .chars()
                .map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
                .collect();
            let path = dir.join(format!("{stamp}-{i:03}-{stem}.{ext}"));
            if std::fs::write(&path, &photo.bytes).is_ok() {
                paths.push(path);
            }
        }
        self.import(paths);
    }

    /// Called from the slow clock: notice a permission granted from the
    /// system Settings, and photos taken since the last look.
    fn watch_photos(&self) {
        match self.access.peek() {
            Access::Ask | Access::Blocked => {
                let permissions = self.phone.borrow().permissions.clone();
                if permissions.is_some_and(|p| p.state(PHOTOS) == PermissionState::Granted) {
                    self.load_device_library();
                }
            }
            Access::Ready => {
                if self.tick.peek().is_multiple_of(REFRESH_TICKS) && self.loader.borrow().is_idle() {
                    self.refresh_device_library();
                }
            }
            Access::Add => {}
        }
    }

    /// Nothing to read — show the generated set, and be clear about it.
    ///
    /// The pictures are on screen at once. What a search needs — a vector for
    /// each — is another matter when the encoder is the real model: forty-eight
    /// images through CLIP, on this thread, before the app had drawn anything,
    /// was 4.3 to 5.3 s of blank screen on a Pixel 9 and 42 to 46 s on a
    /// Galaxy A06 (2026-12-26). So with a model the vectors are made on a
    /// worker and arrive through [`Self::pump_loader`], in the pictures' own
    /// order; a search begun before the last one waits for it. The local
    /// encoder is a few microseconds a picture and is run here, as before.
    pub fn fall_back_to_samples(&self) {
        let samples = photo::sample_library(48);
        let epoch = self.samples_epoch.get() + 1;
        self.samples_epoch.set(epoch);
        if self.embedder.is_semantic() {
            self.index.replace(EmbeddingIndex::new());
            self.samples_pending.set(samples.len());
            let work: Vec<_> = samples.iter().map(|photo| (photo.id.clone(), photo.image.clone())).collect();
            let (embedder, tx) = (self.embedder.clone(), self.samples_tx.clone());
            self.spawner.spawn(Box::new(move || {
                for (id, image) in work {
                    if tx.send((epoch, id, embedder.embed_image(&image))).is_err() {
                        return;
                    }
                }
            }));
        } else {
            self.samples_pending.set(0);
            self.index.replace(EmbeddingIndex::build(self.embedder.as_ref(), &samples));
        }
        self.photos.set(samples);
        self.origin.set(Origin::Samples);
        self.loading.set(0);
    }

    /// Take in the sample vectors a worker has finished.
    fn poll_samples(&self) {
        while let Ok((epoch, id, vector)) = self.samples_rx.try_recv() {
            // A library that replaced the samples, or a newer fall-back, has
            // no use for them.
            if epoch != self.samples_epoch.get() || self.origin.peek() != Origin::Samples {
                continue;
            }
            self.index.borrow_mut().insert(id, vector);
            self.samples_pending.set(self.samples_pending.get().saturating_sub(1));
        }
    }

    /// Whether every picture on screen can be searched yet.
    pub fn samples_are_ready(&self) -> bool {
        self.samples_pending.get() == 0 || self.origin.peek() != Origin::Samples
    }

    /// Files dropped on the window join the library.
    pub fn import(&self, paths: Vec<std::path::PathBuf>) {
        let paths: Vec<_> = paths.into_iter().filter(|p| p.is_file()).collect();
        if paths.is_empty() {
            return;
        }
        // A drop onto the sample set replaces it: mixing generated tiles
        // with real photos would make the header's "these are samples"
        // note a lie.
        if self.origin.peek() == Origin::Samples {
            self.photos.set(Rc::new(Vec::new()));
            self.index.borrow_mut().clear();
            self.origin.set(Origin::Directory(
                paths[0].parent().map(Into::into).unwrap_or_default(),
            ));
        }
        self.show_toast(format!(
            "Adding {} photo{}",
            paths.len(),
            if paths.len() == 1 { "" } else { "s" }
        ));
        self.known.borrow_mut().extend(paths.iter().cloned());
        let mut loader = self.loader.borrow_mut();
        loader.enqueue(paths);
        self.loading.set(loader.outstanding());
        self.indexing.set(loader.indexing());
    }

    /// Take whatever the workers have finished and put it on screen.
    ///
    /// Called once a frame. Keeps the grid filling in while the rest of the
    /// library is still being read.
    pub fn pump_loader(&self) {
        self.poll_samples();
        self.pump_detail();
        self.poll_layout();
        self.poll_search();
        let ready = self.loader.borrow_mut().pump();
        {
            let loader = self.loader.borrow();
            let issues = (loader.skipped, loader.failures.len());
            if self.load_issues.peek() != issues {
                self.load_issues.set(issues);
            }
        }
        let indexing = self.loader.borrow().indexing();
        if self.indexing.peek() != indexing {
            self.indexing.set(indexing);
        }
        if ready.is_empty() {
            let outstanding = self.loader.borrow().outstanding();
            if self.loading.peek() != outstanding {
                self.loading.set(outstanding);
            }
            return;
        }

        let mut photos = (*self.photos.peek()).clone();
        {
            let mut index = self.index.borrow_mut();
            for loaded in ready {
                let was_cached = loaded.cached;
                let (photo, vector, key) = loaded.into_photo();

                // Write back what the worker had to compute, so the next
                // launch starts from the cache instead of the model.
                if !was_cached {
                    if let (Some(storage), Some(path)) =
                        (self.storage.as_ref(), photo.source.path())
                    {
                        let cache_key = library::cache_key(path, self.embedder.name());
                        let _ = storage.set(&cache_key, &library::encode_vector(&vector));
                    }
                }

                index.insert(key, vector);
                photos.push(photo);
            }
        }

        self.photos.set(Rc::new(photos));
        self.loading.set(self.loader.borrow().outstanding());
    }

    /// Open a photo full screen, and start decoding it properly.
    pub fn open_detail(&self, photo: Photo) {
        self.detail_closing.set(false);
        self.detail_full.set(None);

        // Only a real file has a full resolution to go and get; a generated
        // sample is already at its own size.
        if let Some(path) = photo.source.path().cloned() {
            let id = photo.id.clone();
            let tx = self.full_tx.clone();
            self.spawner.spawn(Box::new(move || {
                if let Ok(bytes) = library::read_source(&path) {
                    // Bounded rather than truly full: a 48-megapixel photo
                    // decoded at native size is ~190MB of RGBA, and nothing
                    // on a phone screen can show it. 2048 is past what any
                    // display here resolves.
                    if let Ok((image, _)) = vieww_asset::decode_sized(&bytes, 2048, 2048) {
                        let _ = tx.send((id, image));
                    }
                }
            }));
        }

        self.detail.set(Some(photo));
    }

    /// Slide the open photo away; [`Self::close_detail`] follows when it has
    /// left the screen.
    pub fn dismiss_detail(&self) {
        self.detail_closing.set(true);
    }

    pub fn close_detail(&self) {
        self.detail_closing.set(false);
        self.detail.set(None);
        self.detail_full.set(None);
    }

    /// Search the library for photos like this one — from the detail view,
    /// so any photo can be the query.
    pub fn find_similar(&self, photo: Photo) {
        self.close_detail();
        self.mode.set(SearchMode::Photo);
        self.ref_photo.set(Some(photo));
        self.run_search();
    }

    /// Take a finished full-resolution decode, if it belongs to what is
    /// still on screen.
    ///
    /// The identity check is the point: opening one photo, closing it and
    /// opening another leaves the first decode in flight, and dropping it on
    /// arrival is what stops the wrong picture appearing a second later.
    fn pump_detail(&self) {
        while let Ok((id, image)) = self.full_rx.try_recv() {
            if self.detail.peek().is_some_and(|photo| photo.id == id) {
                self.detail_full.set(Some(image));
            }
        }
    }

    pub fn open_sheet(&self) {
        self.sheet_drag.set(0.0);
        self.sheet_open.set(true);
    }

    pub fn close_sheet(&self) {
        self.sheet_open.set(false);
    }

    pub fn set_mode(&self, mode: SearchMode) {
        self.mode.set(mode);
    }

    pub fn can_search(&self) -> bool {
        match self.mode.peek() {
            SearchMode::Text => !self.text_query.peek().trim().is_empty(),
            SearchMode::Photo => self.ref_photo.peek().is_some(),
        }
    }

    /// Begin a search. The progress bar is advanced by `advance_clock`,
    /// and the results land when it reaches 1.0.
    pub fn run_search(&self) {
        if !self.can_search() {
            return;
        }
        self.close_sheet();
        self.searching.set(true);
        self.progress.set(0.0);
        self.search_started.set(Some(Instant::now()));

        // Embed the query on a worker: with CLIP this is real work, and the
        // progress bar follows it rather than a timer.
        let id = self.search_id.get() + 1;
        self.search_id.set(id);
        *self.search_queries.borrow_mut() = None;
        let embedder = self.embedder.clone();
        let tx = self.search_tx.clone();
        let job: Box<dyn FnOnce() + Send> = match self.mode.peek() {
            SearchMode::Text => {
                let text = self.text_query.peek();
                Box::new(move || {
                    let _ = tx.send((id, embedder.embed_query(&text)));
                })
            }
            SearchMode::Photo => {
                let image = self.ref_photo.peek().map(|p| p.image);
                Box::new(move || {
                    let queries = image
                        .map(|img| vec![embedder.embed_image(&img)])
                        .unwrap_or_default();
                    let _ = tx.send((id, queries));
                })
            }
        };
        self.spawner.spawn(job);
    }

    fn poll_search(&self) {
        while let Ok((id, queries)) = self.search_rx.try_recv() {
            if id == self.search_id.get() {
                *self.search_queries.borrow_mut() = Some(queries);
            }
        }
    }

    /// Rank the library against already-encoded queries.
    fn rank(&self, queries: &[Vec<f32>]) -> Vec<Match> {
        let library = self.photos.peek();
        // One more than is shown, because in a search by photo the photo
        // itself comes back first — a perfect score for a result nobody
        // needs — and is dropped.
        let reference = match self.mode.peek() {
            SearchMode::Photo => self.ref_photo.peek().map(|p| p.id),
            SearchMode::Text => None,
        };
        let mut hits =
            self.index
                .borrow()
                .search_any(queries, MAX_RESULTS + 1, self.embedder.min_similarity());
        hits.retain(|(i, _)| library.get(*i).is_some_and(|p| Some(&p.id) != reference.as_ref()));
        hits.truncate(MAX_RESULTS);
        // In a semantic space an absolute floor only removes the hopeless;
        // what separates "the three photos of the dog" from nine also-rans
        // is distance from the best match. Keep what is close to it.
        if self.embedder.is_semantic() {
            if let Some(best) = hits.first().map(|(_, score)| *score) {
                hits.retain(|(_, score)| *score >= best * SEMANTIC_KEEP);
            }
        }
        hits.into_iter()
            .filter_map(|(i, score)| library.get(i).map(|photo| (photo.clone(), score)))
            .collect()
    }

    pub fn clear_search(&self) {
        self.results.set(None);
    }

    /// The system Back button, one step at a time: the photo on screen, then
    /// the search sheet, then the search itself. `false` on the plain
    /// library, where Back leaves the app.
    pub fn back(&self) -> bool {
        if self.detail.peek().is_some() {
            self.dismiss_detail();
        } else if self.sheet_open.peek() {
            self.close_sheet();
        } else if self.results.peek().is_some() {
            self.clear_search();
        } else {
            return false;
        }
        true
    }

    /// The phone was shaken: clear the search, the way a shake undoes typing.
    /// `false` when there was no search to clear, so nothing is announced.
    pub fn shaken(&self) -> bool {
        if self.results.peek().is_none() || self.detail.peek().is_some() {
            return false;
        }
        self.clear_search();
        self.show_toast("Search cleared");
        true
    }

    /// Switch the library between the grid and the Space map.
    pub fn set_view(&self, view: LibraryView) {
        self.view.set(view);
    }

    pub fn show_toast(&self, message: impl Into<String>) {
        self.toast.set(Some(message.into()));
        self.toast_shown_at.set(self.tick.peek());
    }

    /// Encode the query and rank the library against it.
    ///
    /// Pure apart from reading the signals, and public so tests can check
    /// retrieval without driving the UI.
    pub fn matches_for_query(&self) -> Vec<Match> {
        let queries = match self.mode.peek() {
            SearchMode::Text => self.embedder.embed_query(&self.text_query.peek()),
            SearchMode::Photo => match self.ref_photo.peek() {
                Some(reference) => vec![self.embedder.embed_image(&reference.image)],
                None => return Vec::new(),
            },
        };
        self.rank(&queries)
    }

    fn finish_search(&self) {
        let queries = self.search_queries.borrow_mut().take();
        let matches = match queries {
            Some(queries) => self.rank(&queries),
            None => self.matches_for_query(),
        };
        let count = matches.len();
        self.results.set(Some(Rc::new(matches)));
        self.searching.set(false);
        // Felt as well as seen: found, or nothing close.
        {
            use vieww::foundation::mobile::HapticPattern;
            vieww_ui_kit::sense::buzz(if count > 0 {
                HapticPattern::Success
            } else {
                HapticPattern::Warning
            });
        }

        // Replay the staggered entrance. Every `Action` carries its own
        // `from`, so this always runs 0→1 — the current value is ignored and
        // there is nothing to reset by hand.
        if let Some(player) = self.reveal_player.borrow().as_ref() {
            player.play();
        }

        let subject = match self.mode.peek() {
            SearchMode::Text => format!("\"{}\"", self.text_query.peek().trim()),
            SearchMode::Photo => "that photo".to_string(),
        };
        self.show_toast(if count == 0 {
            format!("Nothing close to {subject}")
        } else {
            format!("{count} matches for {subject}")
        });
    }

    /// Push the live scroll offset into the header timeline.
    ///
    /// Every frame and deliberately un-throttled, unlike [`Self::advance_clock`]:
    /// a header that collapses in 140ms steps reads as stuttering, and this
    /// is one clamped division.
    /// The scroll viewport's height, or a default before it has been laid out.
    pub fn viewport(&self) -> f32 {
        let v = self.scroll.viewport();
        if v > 1.0 { v } else { DEFAULT_VIEWPORT }
    }

    pub fn sync_scroll(&self) {
        let offset = self.scroll.offset();
        if (offset - self.scrolled_from.get()).abs() > 0.01 {
            self.scrolled_from.set(offset);
            self.scrolled_at.set(Some(Instant::now()));
        }
        self.header.update(self.scroll.offset());
        let band = band_of(self.scroll.offset(), self.viewport());
        if self.scroll_band.peek() != band {
            self.scroll_band.set(band);
        }
    }

    /// Whether the library moved in the last quarter of a second.
    pub fn is_scrolling(&self) -> bool {
        self.scrolled_at.get().is_some_and(|at| at.elapsed() < Duration::from_millis(250))
    }

    /// The progress the search card shows *now*: the same curve
    /// [`Self::advance_clock`] records, evaluated at this instant, so the
    /// bar moves every frame rather than every 140 ms clock step (SS-04).
    /// Never behind what was recorded. Reads only; recording stays with the
    /// clock.
    pub fn live_progress(&self) -> f32 {
        let recorded = self.progress.peek();
        match self.search_started.get() {
            Some(started) if self.searching.peek() => {
                let done = self.search_queries.borrow().is_some() && self.samples_are_ready();
                search_progress(started.elapsed().as_secs_f32(), done).max(recorded)
            }
            _ => recorded,
        }
    }

    /// Called every frame from the app's `before_frame` hook, throttled by
    /// the caller. Advances the ambient clock, expires the toast, and
    /// drives the search's progress against real elapsed time.
    pub fn advance_clock(&self) {
        self.tick.update(|t| *t = t.wrapping_add(1));
        self.watch_photos();

        if self.toast.peek().is_some()
            && self.tick.peek().saturating_sub(self.toast_shown_at.get()) > TOAST_TICKS
        {
            self.toast.set(None);
        }

        if self.searching.peek() {
            if let Some(started) = self.search_started.get() {
                self.poll_search();
                self.poll_samples();
                let elapsed = started.elapsed().as_secs_f32();
                let done = self.search_queries.borrow().is_some() && self.samples_are_ready();
                let next = search_progress(elapsed, done);
                // Never backwards.
                if next > self.progress.peek() {
                    self.progress.set(next);
                }
                if done && elapsed >= SEARCH_MIN_SECS {
                    self.progress.set(1.0);
                    self.search_started.set(None);
                    self.finish_search();
                }
            }
        }
    }

    // ---------------------------------------------------------- Space layout

    /// The Space layout for the library as it is now.
    ///
    /// Cached on `(index version, photos placed)`: asking again with nothing
    /// changed is a lookup. A change starts one job on the worker pool and
    /// answers [`SpaceStatus::Computing`] until it lands — the O(n²) neighbour
    /// search and 400 force ticks never run on the frame thread. While the
    /// library is still loading it waits rather than recomputing a map that
    /// is about to change.
    pub fn space_layout(&self) -> SpaceStatus {
        let photos = self.photos.peek();
        let key: LayoutKey = {
            let index = self.index.borrow();
            (index.version(), photos.len().min(index.len()))
        };
        let placed = key.1;

        {
            let cache = self.layout.borrow();
            if let Some((ready_key, layout, placed_photos)) = &cache.ready {
                if *ready_key == key {
                    return SpaceStatus::Ready {
                        layout: layout.clone(),
                        photos: placed_photos.clone(),
                    };
                }
            }
            if cache.in_flight.as_ref().is_some_and(|(k, _)| *k == key) {
                return SpaceStatus::Computing;
            }
        }
        if placed == 0 || !self.loader.borrow().is_idle() {
            return SpaceStatus::Computing;
        }

        let placed_photos: Rc<Vec<Photo>> = Rc::new(photos.iter().take(placed).cloned().collect());
        let images: Vec<crate::photo::Image_> =
            placed_photos.iter().map(|p| p.image.clone()).collect();
        let vectors: Vec<Vec<f32>> = {
            let index = self.index.borrow();
            (0..placed).filter_map(|i| index.vector(i).map(<[f32]>::to_vec)).collect()
        };
        self.layout.borrow_mut().in_flight = Some((key, placed_photos));
        self.layout_pending.set(true);
        let tx = self.layout_tx.clone();
        self.spawner.spawn(Box::new(move || {
            let layout = SpaceLayout::compute(&images, &vectors);
            let _ = tx.send((key, layout));
        }));
        SpaceStatus::Computing
    }

    /// Collect a finished layout, if a worker has one.
    fn poll_layout(&self) {
        let mut landed = false;
        while let Ok((key, layout)) = self.layout_rx.try_recv() {
            let mut cache = self.layout.borrow_mut();
            let current = cache.in_flight.as_ref().is_some_and(|(k, _)| *k == key);
            if current {
                let (_, photos) = cache.in_flight.take().expect("checked above");
                cache.ready = Some((key, Rc::new(layout), photos));
            }
            // A result for a key nobody is waiting on is dropped; the next
            // `space_layout` starts the job that is wanted.
            landed = true;
        }
        if landed {
            self.layout_pending.set(self.layout.borrow().in_flight.is_some());
            self.layout_epoch.update(|e| *e += 1);
        }
    }
}

/// The search never reports "done" before the work is: the bar creeps toward
/// 90% while the query is being encoded, and only completes once it has been.
///
/// `done` is whether the encoded query has arrived. Even then the bar takes
/// [`SEARCH_MIN_SECS`] so the result swap is not a one-frame flash.
fn search_progress(elapsed: f32, done: bool) -> f32 {
    if done {
        (elapsed / SEARCH_MIN_SECS).clamp(0.0, 1.0)
    } else {
        // Asymptotic: always moving, never claiming completion.
        0.9 * (1.0 - (-elapsed / 0.8).exp())
    }
}

/// Scroll position as a band index: one band per half viewport.
///
/// The grid renders what is inside the viewport plus a viewport either side;
/// quantising to half a viewport means it is rebuilt a handful of times over
/// a long scroll, not every frame, and the rendered window always still
/// covers the screen between rebuilds.
pub fn band_of(offset: f32, viewport: f32) -> i64 {
    (offset.max(0.0) / band_step(viewport)).floor() as i64
}

fn band_step(viewport: f32) -> f32 {
    (viewport * 0.5).max(100.0)
}

/// The viewport assumed before the scroll view has reported its size.
pub const DEFAULT_VIEWPORT: f32 = 900.0;

/// The vertical range of the grid to build for `band`: the viewport itself
/// at any offset inside the band, plus one viewport of overscan each side.
///
/// Anything the user can see between two rebuilds is inside this range —
/// the property that makes virtualising invisible.
pub fn window_for(band: i64, viewport: f32) -> (f32, f32) {
    let viewport = if viewport > 1.0 { viewport } else { DEFAULT_VIEWPORT };
    let step = band_step(viewport);
    let lo = band as f32 * step;
    (lo - viewport, lo + step + viewport * 2.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::embed::local::LocalEmbedder;

    fn state() -> (Runtime, AppState) {
        let runtime = Runtime::new();
        let embedder: Arc<dyn Embedder> = Arc::new(LocalEmbedder::new());
        let spawner: Arc<dyn vieww::foundation::task::Spawn> =
            Arc::new(vieww::foundation::task::Threads);
        let loader = Loader::new(spawner.clone(), embedder.clone(), Arc::new(|_: &str| None));
        let state = AppState::new(&runtime, embedder, spawner, loader, None);
        // The tests are about retrieval, so they run against the generated
        // set — deterministic, and present without touching the filesystem.
        state.fall_back_to_samples();
        (runtime, state)
    }

    #[test]
    fn back_steps_out_of_the_photo_the_sheet_and_the_search_in_that_order() {
        let (_rt, state) = state();
        assert!(!state.back(), "on the library, Back leaves the app");

        state.text_query.set("sunset".to_string());
        state.results.set(Some(Rc::new(state.matches_for_query())));
        state.open_sheet();
        let photo = state.photos.peek()[0].clone();
        state.detail.set(Some(photo));

        assert!(state.back());
        assert!(state.detail_closing.peek(), "the photo goes first");
        state.close_detail(); // what the screen does once it has slid away
        assert!(state.sheet_open.peek());
        assert!(state.back());
        assert!(!state.sheet_open.peek(), "then the sheet");
        assert!(state.results.peek().is_some());
        assert!(state.back());
        assert!(state.results.peek().is_none(), "then the search");
        assert!(!state.back());
    }

    #[test]
    fn a_shake_clears_a_search_and_does_nothing_without_one() {
        let (_rt, state) = state();
        assert!(!state.shaken(), "nothing to clear");
        assert!(state.toast.peek().is_none(), "and nothing announced");

        state.text_query.set("the ocean".to_string());
        state.results.set(Some(Rc::new(state.matches_for_query())));
        assert!(state.shaken());
        assert!(state.results.peek().is_none());
        assert_eq!(state.toast.peek().as_deref(), Some("Search cleared"));
    }

    #[test]
    fn every_photo_in_the_library_gets_indexed() {
        let (_rt, state) = state();
        assert_eq!(state.index.borrow().len(), state.photos.peek().len());
    }

    #[test]
    fn an_empty_directory_falls_back_to_samples_rather_than_an_empty_grid() {
        let (_rt, state) = state();
        let dir = std::env::temp_dir().join("snapsearch-empty-test");
        std::fs::create_dir_all(&dir).unwrap();

        state.scan_directory(&dir);

        assert_eq!(state.origin.peek(), Origin::Samples);
        assert!(!state.photos.peek().is_empty(), "something must be on screen");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The real end-to-end check: pixels in, vector out, cosine ranked —
    /// and the encoder never sees the label it is being judged on.
    #[test]
    fn a_text_query_retrieves_photos_of_that_subject() {
        let (_rt, state) = state();
        for (query, expected) in [
            ("sunset", "sunset"),
            ("the ocean", "ocean"),
            ("a walk in the forest", "forest"),
            ("flowers", "flowers"),
        ] {
            state.text_query.set(query.to_string());
            let matches = state.matches_for_query();
            assert!(!matches.is_empty(), "{query:?} found nothing");
            assert_eq!(
                matches[0].0.label, expected,
                "{query:?} ranked {:?} first, not {expected:?}",
                matches[0].0.label
            );
        }
    }

    #[test]
    fn a_query_that_names_nothing_returns_nothing_rather_than_arbitrary_photos() {
        let (_rt, state) = state();
        state.text_query.set("qwertyuiop".to_string());
        assert!(state.matches_for_query().is_empty());
    }

    #[test]
    fn photo_as_reference_finds_other_photos_that_look_like_it() {
        let (_rt, state) = state();
        let library = state.photos.peek();
        let reference = library
            .iter()
            .find(|p| p.label == "ocean")
            .expect("an ocean photo")
            .clone();

        state.mode.set(SearchMode::Photo);
        state.ref_photo.set(Some(reference));
        let matches = state.matches_for_query();

        assert!(!matches.is_empty());
        assert_eq!(matches[0].0.label, "ocean", "a photo should match its own kind first");
    }

    /// The failure this test exists for: averaging a warm vector with a
    /// cold one produced magenta, and the grid came back full of flowers.
    #[test]
    fn a_two_subject_query_returns_both_subjects_and_not_their_average() {
        let (_rt, state) = state();
        state.text_query.set("sunset over water".to_string());
        let labels: Vec<String> = state
            .matches_for_query()
            .iter()
            .map(|(p, _)| p.label.clone())
            .collect();

        assert!(labels.contains(&"sunset".to_string()), "got {labels:?}");
        assert!(labels.contains(&"ocean".to_string()), "got {labels:?}");
        assert!(
            !labels.iter().any(|l| l == "flowers"),
            "magenta is the average of the two, not a match for either: {labels:?}"
        );
    }

    #[test]
    fn unrelated_photos_are_left_out_rather_than_padding_the_grid() {
        let (_rt, state) = state();
        state.text_query.set("sunset over water".to_string());
        let labels: Vec<String> = state
            .matches_for_query()
            .iter()
            .map(|(p, _)| p.label.clone())
            .collect();
        for unrelated in ["city at night", "desert", "forest"] {
            assert!(
                !labels.contains(&unrelated.to_string()),
                "{unrelated:?} is not a sunset or water: {labels:?}"
            );
        }
    }

    #[test]
    fn the_header_collapses_across_its_declared_range_and_then_stops() {
        let (_rt, state) = state();
        assert_eq!(state.header.peek(), 0.0, "starts expanded");

        state.header.update(HEADER_RANGE / 2.0);
        assert!((state.header.peek() - 0.5).abs() < 1e-4);

        // Clamped: scrolling further must not keep shrinking the header.
        state.header.update(HEADER_RANGE * 10.0);
        assert_eq!(state.header.peek(), 1.0);
    }

    #[test]
    fn there_is_one_reveal_slot_per_result_the_grid_can_show() {
        let (_rt, state) = state();
        assert_eq!(
            state.reveal.len(),
            MAX_RESULTS,
            "a result with no reveal slot would never fade in"
        );
    }


    #[test]
    fn results_come_back_best_first() {
        let (_rt, state) = state();
        state.text_query.set("sunset".to_string());
        let scores: Vec<f32> = state.matches_for_query().iter().map(|(_, s)| *s).collect();
        assert!(
            scores.windows(2).all(|w| w[0] >= w[1]),
            "not sorted: {scores:?}"
        );
    }

    // ---- SS-01..05 ------------------------------------------------------

    fn spin_until(state: &AppState, mut done: impl FnMut() -> bool) {
        for _ in 0..2000 {
            state.pump_loader();
            if done() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!("timed out");
    }

    #[test]
    fn the_space_layout_is_computed_once_and_then_served_from_the_cache() {
        let (_rt, state) = state();
        // First ask starts a job; it never blocks the caller.
        assert!(matches!(state.space_layout(), SpaceStatus::Computing));
        spin_until(&state, || state.layout_pending.peek() == false);
        let first = match state.space_layout() {
            SpaceStatus::Ready { layout, photos } => {
                assert_eq!(layout.positions.len(), photos.len());
                layout
            }
            SpaceStatus::Computing => panic!("should be ready"),
        };
        let before = crate::widgets::space_map::LAYOUTS_COMPUTED
            .load(std::sync::atomic::Ordering::Relaxed);
        for _ in 0..50 {
            match state.space_layout() {
                SpaceStatus::Ready { layout, .. } => assert!(Rc::ptr_eq(&layout, &first)),
                SpaceStatus::Computing => panic!("cache miss"),
            }
        }
        let after = crate::widgets::space_map::LAYOUTS_COMPUTED
            .load(std::sync::atomic::Ordering::Relaxed);
        assert_eq!(before, after, "50 rebuilds recomputed nothing");
    }

    #[test]
    fn a_changed_index_invalidates_the_layout_and_a_new_one_is_computed() {
        let (_rt, state) = state();
        let _ = state.space_layout();
        spin_until(&state, || !state.layout_pending.peek());
        let version = state.index.borrow().version();
        let photo = state.photos.peek()[0].clone();
        let vector = state.index.borrow().vector(0).unwrap().to_vec();
        state.index.borrow_mut().insert(photo.id.clone(), vector);
        assert_ne!(state.index.borrow().version(), version);
        let mut photos = (*state.photos.peek()).clone();
        photos.push(photo);
        state.photos.set(Rc::new(photos));
        assert!(matches!(state.space_layout(), SpaceStatus::Computing));
        spin_until(&state, || !state.layout_pending.peek());
        match state.space_layout() {
            SpaceStatus::Ready { photos, .. } => assert_eq!(photos.len(), 49),
            SpaceStatus::Computing => panic!("expected the new layout"),
        }
    }

    #[test]
    fn a_search_completes_when_its_work_does_and_progress_never_goes_backwards() {
        let (_rt, state) = state();
        state.mode.set(SearchMode::Text);
        state.text_query.set("sunset".into());
        state.run_search();
        assert!(state.searching.peek());
        let mut last = 0.0;
        for _ in 0..2000 {
            state.advance_clock();
            let p = state.progress.peek();
            assert!(p >= last, "progress went backwards: {last} -> {p}");
            last = p;
            if !state.searching.peek() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(!state.searching.peek(), "the search finished");
        assert!(state.results.peek().is_some());
    }

    #[test]
    fn search_progress_creeps_while_working_and_only_completes_when_done() {
        assert!(search_progress(0.0, false) < 0.01);
        assert!(search_progress(60.0, false) < 0.9 + f32::EPSILON, "never claims completion");
        assert!(search_progress(0.1, true) < 1.0);
        assert_eq!(search_progress(SEARCH_MIN_SECS, true), 1.0);
    }

    #[test]
    fn the_grid_window_always_covers_what_is_on_screen_between_rebuilds() {
        for viewport in [600.0f32, 844.0, 1200.0] {
            let step = band_step(viewport);
            for offset in (0..20_000).step_by(37) {
                let offset = offset as f32;
                let (top, bottom) = window_for(band_of(offset, viewport), viewport);
                assert!(top <= offset, "overscan above at {offset}");
                assert!(bottom >= offset + viewport, "overscan below at {offset} ({bottom})");
            }
            // And the window is a bounded multiple of the viewport.
            let (top, bottom) = window_for(10, viewport);
            assert!(bottom - top <= viewport * 3.0 + step + 1.0);
        }
    }

    #[test]
    fn the_band_changes_a_few_times_per_screen_not_every_frame() {
        let viewport = 800.0;
        let mut changes = 0;
        let mut last = band_of(0.0, viewport);
        for offset in 0..4000 {
            let b = band_of(offset as f32, viewport);
            if b != last {
                changes += 1;
                last = b;
            }
        }
        assert!(changes <= 10, "{changes} rebuilds over 5 viewports of scrolling");
    }
}
