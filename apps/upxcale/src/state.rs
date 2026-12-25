//! Everything the screens read and write.
//!
//! The prototype's `app.js` kept this in a plain object and re-rendered the
//! whole document on every change. Here each field is a [`Signal`], and reading
//! one during `build` *is* the subscription — so writing `picked` rebuilds the
//! picker's grid and its confirm button and nothing else. That is the entire
//! difference between the two, and it is why the masonry does not re-decode
//! twelve photographs when a checkbox moves.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use vieww_element::{NavigatorController, Runtime, ScrollController, Signal};
use vieww_foundation::mobile::{LibraryPhoto, PhotoLibrary, PhotoPicker, PickedPhoto, PHOTOS};
use vieww_foundation::permission::{PermissionState, Permissions};
use vieww_foundation::task::{FrameWaker, Spawn};
use vieww_gestures::ScrollPhysics;

use crate::photos::{self, Library, Photo};
use crate::render::{Progress, RenderJob, Source, Work, STAGES_PER_PHOTO};

/// One cell of the landing masonry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GridItem {
    pub id: &'static str,
    /// Whether this cell shows the upscaled result or the source.
    pub upscaled: bool,
    /// Set for a beat after a render finishes, so the tile can glow and then
    /// stop. Transient by design — it is view state, not a fact about the
    /// photograph.
    pub fresh: bool,
}

impl GridItem {
    #[must_use]
    pub fn photo(&self) -> Option<&'static Photo> {
        photos::by_id(self.id)
    }
}

/// What the progress overlay displays.
#[derive(Debug, Clone, PartialEq)]
pub struct RenderState {
    /// Stages finished, out of `stages_total`.
    pub stages_done: usize,
    pub stages_total: usize,
    /// Photographs finished.
    pub photos_done: usize,
    pub photos_total: usize,
    /// The line under the title.
    pub status: String,
}

impl RenderState {
    #[must_use]
    pub fn idle() -> Self {
        Self {
            stages_done: 0,
            stages_total: 0,
            photos_done: 0,
            photos_total: 0,
            status: String::new(),
        }
    }

    /// 0..=1, for the determinate bar. Zero stages means zero progress rather
    /// than a division by zero.
    #[must_use]
    pub fn fraction(&self) -> f32 {
        if self.stages_total == 0 {
            0.0
        } else {
            (self.stages_done as f32 / self.stages_total as f32).clamp(0.0, 1.0)
        }
    }

    #[must_use]
    pub fn percent(&self) -> u32 {
        (self.fraction() * 100.0).round() as u32
    }

    #[must_use]
    pub fn is_complete(&self) -> bool {
        self.stages_total > 0 && self.photos_done >= self.photos_total
    }
}

/// The route names this app pushes. Strings are what
/// [`NavigatorController`] deals in; naming them once stops a typo from
/// becoming a route that never pops.
pub mod routes {
    pub const LANDING: &str = "landing";
    pub const PICKER: &str = "picker";
    pub const PROGRESS: &str = "progress";
    pub const COMPARE: &str = "compare";
}

/// The application's state, shared by every screen.
///
/// Cloning this is cheap and shares — `Signal` is a handle, `Rc` is a handle,
/// and `NavigatorController` is a handle. Screens take one by value.
#[derive(Clone)]
pub struct AppState {
    pub runtime: Runtime,
    pub library: Rc<Library>,
    pub nav: NavigatorController,

    /// What the landing masonry shows.
    pub grid: Signal<Vec<GridItem>>,
    /// Ids ticked inside the picker. Separate from `grid` on purpose: the
    /// prototype conflated them and had to reset the grid's selection every
    /// time the picker was dismissed.
    pub picked: Signal<Vec<String>>,
    /// What the progress overlay shows.
    pub progress: Signal<RenderState>,
    /// The photo the compare sheet is showing, if it is up.
    pub comparing: Signal<Option<String>>,
    /// Where the compare sheet's divider sits, 0..=1.
    pub divider: Signal<f32>,
    /// How the phone is leaning. On the compare sheet, leaning it slides the
    /// divider (UX-03); level where there is no accelerometer.
    pub tilt: vieww_ui_kit::sense::Tilt,

    /// The masonry's scroll position, and the picker grid's. Two controllers
    /// rather than one: they scroll independently, and sharing would mean
    /// opening the picker jumps it to wherever the grid happened to be.
    ///
    /// Both must be handed to `Tickers` before a fling will decelerate —
    /// `main.rs` does that.
    pub grid_scroll: ScrollController,
    pub picker_scroll: ScrollController,

    /// The line the toast shows, if any: save progress, success and error.
    pub toast: Signal<Option<String>>,
    /// The save in flight, if any.
    save: Rc<RefCell<Option<std::sync::mpsc::Receiver<crate::export::SaveOutcome>>>>,
    expire_toast_at: Rc<std::cell::Cell<Option<std::time::Instant>>>,
    /// The batch in flight, if any.
    job: Rc<RefCell<Option<RenderJob>>>,
    /// How the render reaches a thread. Held so a screen can start one.
    spawner: Rc<dyn Spawn>,
    waker: Arc<dyn FrameWaker>,
    /// The platform share sheet, when the host has one (UX-02): a saved
    /// photo is offered to it, which on iOS is where "Save Image" to the
    /// photo library lives.
    share: Rc<RefCell<Option<Rc<dyn vieww_foundation::mobile::Share>>>>,

    /// What stands between the app and the person's own photos.
    pub access: Signal<Access>,
    /// The person's photos on offer in the picker, newest first.
    pub own: Signal<Vec<&'static Photo>>,
    /// Whether the library has more to show than `own` holds.
    pub more: Signal<bool>,
    phone: Rc<RefCell<Phone>>,
    /// Library photos small enough to enlarge, not yet shown.
    waiting: Rc<RefCell<std::collections::VecDeque<LibraryPhoto>>>,
    /// How to fetch each of the person's photos at full size.
    loaders: Rc<RefCell<std::collections::HashMap<&'static str, Loader>>>,
    previews: Rc<(std::sync::mpsc::Sender<Preview>, std::sync::mpsc::Receiver<Preview>)>,
    picked_count: Rc<std::cell::Cell<usize>>,
    watched_at: Rc<std::cell::Cell<Option<std::time::Instant>>>,
}

/// Where the app stands with the person's photo library — see the same type
/// in SnapSearch; each state is a different thing to say.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    /// Nothing to ask: the library is on offer, or there is none here.
    Ready,
    /// The library can be asked for.
    Ask,
    /// Refused for good; only the system Settings can change it.
    Blocked,
    /// Photos are handed over through the system picker (iOS).
    Add,
}

/// The phone's photo services — whichever the platform has.
#[derive(Default)]
pub struct Phone {
    pub permissions: Option<Rc<dyn Permissions>>,
    pub library: Option<Arc<dyn PhotoLibrary>>,
    pub picker: Option<Rc<dyn PhotoPicker>>,
    pub open_settings: Option<Rc<dyn Fn()>>,
}

/// Fetches one photo's encoded bytes. Called on a worker.
type Loader = Arc<dyn Fn() -> Result<Vec<u8>, String> + Send + Sync>;

/// A photo's preview, decoded on a worker and on its way to the picker.
struct Preview {
    key: String,
    name: String,
    /// The source's real pixel size.
    size: (u32, u32),
    thumb: Result<vieww_foundation::Image, String>,
    loader: Loader,
}

/// How many of the person's photos one "show more" adds to the picker.
pub const OWN_PAGE: usize = 12;

/// How far back in the library to look for photos small enough to enlarge.
const LIBRARY_DEPTH: usize = 600;

/// The most photos one trip to the system picker brings back.
pub const PICK_LIMIT: usize = 12;

/// The longest side of a picker preview.
const PREVIEW_SIDE: u32 = 320;

impl std::fmt::Debug for AppState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AppState")
            .field("depth", &self.nav.depth())
            .field("rendering", &self.job.borrow().is_some())
            .finish()
    }
}

impl AppState {
    /// Build the state and seed the landing grid.
    ///
    /// The seed is the whole catalogue, un-upscaled. That is the first-run
    /// behaviour the app wants: open to a full screen of photographs with the
    /// Render button waiting at the bottom, rather than to an empty screen
    /// behind a picker the user did not ask for.
    pub fn new(
        runtime: Runtime,
        library: Rc<Library>,
        nav: NavigatorController,
        spawner: Rc<dyn Spawn>,
        waker: Arc<dyn FrameWaker>,
    ) -> Self {
        let seed: Vec<GridItem> = photos::CATALOGUE
            .iter()
            .map(|photo| GridItem {
                id: photo.id,
                upscaled: false,
                fresh: false,
            })
            .collect();

        // `ScrollPhysics::ios()` matches the theme's Apple metrics: the
        // rubber-band at the edges and the deceleration rate are part of how a
        // list feels native, and mixing an Android curve with Apple corners is
        // the kind of detail that reads as wrong without being nameable.
        let grid_scroll = ScrollController::new(&runtime, ScrollPhysics::ios());
        let picker_scroll = ScrollController::new(&runtime, ScrollPhysics::ios());

        Self {
            grid: runtime.signal(seed),
            picked: runtime.signal(Vec::new()),
            progress: runtime.signal(RenderState::idle()),
            comparing: runtime.signal(None),
            divider: runtime.signal(0.5),
            tilt: vieww_ui_kit::sense::Tilt::new(&runtime),
            toast: runtime.signal(None),
            access: runtime.signal(Access::Ready),
            own: runtime.signal(Vec::new()),
            more: runtime.signal(false),
            save: Rc::new(RefCell::new(None)),
            expire_toast_at: Rc::new(std::cell::Cell::new(None)),
            job: Rc::new(RefCell::new(None)),
            grid_scroll,
            picker_scroll,
            runtime,
            library,
            nav,
            spawner,
            waker,
            share: Rc::new(RefCell::new(None)),
            phone: Rc::new(RefCell::new(Phone::default())),
            waiting: Rc::new(RefCell::new(std::collections::VecDeque::new())),
            loaders: Rc::new(RefCell::new(std::collections::HashMap::new())),
            previews: Rc::new(std::sync::mpsc::channel()),
            picked_count: Rc::new(std::cell::Cell::new(0)),
            watched_at: Rc::new(std::cell::Cell::new(None)),
        }
    }

    // ── the person's own photos ─────────────────────────────────────────────

    /// Hand over the platform's photo services and work out where things
    /// stand. Shows no dialog: that waits for the button.
    pub fn connect_phone(&self, phone: Phone) {
        let has_picker = phone.picker.is_some();
        let state = match (&phone.permissions, &phone.library) {
            (Some(permissions), Some(_)) => Some(permissions.state(PHOTOS)),
            _ => None,
        };
        *self.phone.borrow_mut() = phone;
        match state {
            Some(PermissionState::Granted) => self.open_library(),
            Some(PermissionState::Undetermined | PermissionState::Denied) => self.access.set(Access::Ask),
            Some(PermissionState::Blocked) => self.access.set(Access::Blocked),
            Some(PermissionState::Restricted) => self.access.set(Access::Ready),
            None if has_picker => self.access.set(Access::Add),
            None => {}
        }
    }

    /// The picker's "your photos" button, whatever it currently says.
    pub fn request_photos(&self) {
        match self.access.peek() {
            Access::Ready => self.show_more(),
            Access::Ask => {
                let permissions = self.phone.borrow().permissions.clone();
                if let Some(permissions) = permissions {
                    let me = self.clone();
                    permissions.request(
                        PHOTOS,
                        Rc::new(move |answer| match answer {
                            PermissionState::Granted => me.open_library(),
                            PermissionState::Blocked => me.access.set(Access::Blocked),
                            PermissionState::Restricted => me.access.set(Access::Ready),
                            PermissionState::Undetermined | PermissionState::Denied => {
                                me.say("No photos read. You can allow it any time.");
                            }
                        }),
                    );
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

    /// What the picker's button says right now, if it should be there.
    #[must_use]
    pub fn photos_prompt(&self) -> Option<&'static str> {
        match self.access.get() {
            Access::Ask => Some("Use your own photos"),
            Access::Blocked => Some("Turn on photo access in Settings"),
            Access::Add => Some("Choose from your photos"),
            Access::Ready if self.more.get() => Some("Show more of your photos"),
            Access::Ready => None,
        }
    }

    /// Notice a permission granted from the system Settings. Cheap enough
    /// for the frame hook, and only does anything while access is refused.
    pub fn watch_access(&self) {
        if matches!(self.access.peek(), Access::Ask | Access::Blocked) {
            // Once a second is plenty for "they came back from Settings".
            let now = std::time::Instant::now();
            if self.watched_at.get().is_some_and(|at| now.duration_since(at).as_millis() < 1000) {
                return;
            }
            self.watched_at.set(Some(now));
            let permissions = self.phone.borrow().permissions.clone();
            if permissions.is_some_and(|p| p.state(PHOTOS) == PermissionState::Granted) {
                self.open_library();
            }
        }
    }

    /// List the library, keep what is small enough to enlarge, and show the
    /// first page.
    fn open_library(&self) {
        self.access.set(Access::Ready);
        let Some(device) = self.phone.borrow().library.clone() else {
            return;
        };
        match device.list(LIBRARY_DEPTH) {
            Ok(found) => {
                // A size the library does not know (0x0) is let through and
                // measured when the photo is opened.
                *self.waiting.borrow_mut() = found
                    .into_iter()
                    .filter(|p| p.width == 0 || photos::factor_for(p.width, p.height).is_some())
                    .collect();
                if self.waiting.borrow().is_empty() {
                    self.say("No photos here are small enough to enlarge");
                }
                self.show_more();
            }
            Err(error) => self.say(&format!("Could not read your photos: {error}")),
        }
    }

    /// Bring the next page of the person's photos into the picker.
    fn show_more(&self) {
        let Some(device) = self.phone.borrow().library.clone() else {
            return;
        };
        let page: Vec<LibraryPhoto> = {
            let mut waiting = self.waiting.borrow_mut();
            let n = waiting.len().min(OWN_PAGE);
            waiting.drain(..n).collect()
        };
        self.more.set(!self.waiting.borrow().is_empty());
        if page.is_empty() {
            return;
        }
        let sender = self.previews.0.clone();
        let waker = Arc::clone(&self.waker);
        // Reading and decoding a dozen photos is seconds of work: on the
        // worker, one preview at a time, each appearing as it is ready.
        self.spawner.spawn(Box::new(move || {
            for photo in page {
                let device = Arc::clone(&device);
                let uri = photo.uri.clone();
                let loader: Loader = Arc::new(move || device.read(&uri).map_err(|e| e.to_string()));
                let preview = preview_of(photo.uri, photo.name, &loader);
                if sender.send(preview).is_err() {
                    return;
                }
                waker.wake();
            }
        }));
    }

    /// Photos handed over through the system picker.
    fn photos_picked(&self, picked: Vec<PickedPhoto>) {
        if picked.is_empty() {
            return;
        }
        let sender = self.previews.0.clone();
        let waker = Arc::clone(&self.waker);
        let first = self.picked_count.get();
        self.picked_count.set(first + picked.len());
        self.spawner.spawn(Box::new(move || {
            for (i, photo) in picked.into_iter().enumerate() {
                let bytes = Arc::new(photo.bytes);
                let loader: Loader = Arc::new(move || Ok(bytes.as_ref().clone()));
                let preview = preview_of(format!("picked-{}", first + i), photo.name, &loader);
                if sender.send(preview).is_err() {
                    return;
                }
                waker.wake();
            }
        }));
    }

    /// Take the previews the worker has finished and put them in the picker.
    /// Per-frame; returns whether anything changed.
    pub fn poll_own(&self) -> bool {
        let mut added = false;
        while let Ok(preview) = self.previews.1.try_recv() {
            let Preview { key, name, size, thumb, loader } = preview;
            let thumb = match thumb {
                Ok(thumb) => thumb,
                Err(error) => {
                    eprintln!("upxcale: {name}: {error}");
                    continue;
                }
            };
            if photos::factor_for(size.0, size.1).is_none() {
                // Only reachable for a photo whose size the library did not
                // know, or one from the system picker.
                self.say(&format!("{name} {}", photos::TOO_LARGE));
                continue;
            }
            // The header's size is as stored; the preview is as taken. A
            // portrait shot stored on its side gets its real shape.
            let turned = (thumb.width() < thumb.height()) != (size.0 < size.1);
            let (w, h) = if turned { (size.1, size.0) } else { size };
            let photo = photos::register_user(&key, &name, w, h);
            if !self.library.has_source(photo) {
                self.library.adopt_source(photo, thumb);
            }
            self.loaders.borrow_mut().insert(photo.id, loader);
            self.own.update(|own| {
                if !own.iter().any(|p| p.id == photo.id) {
                    own.push(photo);
                }
            });
            added = true;
        }
        added
    }

    fn say(&self, message: &str) {
        self.toast.set(Some(message.to_owned()));
        let waker = Arc::clone(&self.waker);
        self.expire_toast_at
            .set(Some(std::time::Instant::now() + TOAST_HOLD));
        self.spawner.spawn(Box::new(move || {
            std::thread::sleep(TOAST_HOLD);
            waker.wake();
        }));
    }

    /// Offer every saved photo to this share sheet (UX-02).
    pub fn set_share(&self, share: Rc<dyn vieww_foundation::mobile::Share>) {
        *self.share.borrow_mut() = Some(share);
    }

    // ── picker ──────────────────────────────────────────────────────────────

    /// Tick or untick one photograph in the picker.
    pub fn toggle_pick(&self, id: &str) {
        vieww_ui_kit::sense::buzz(vieww_foundation::mobile::HapticPattern::Selection);
        self.picked.update(|picked| {
            if let Some(at) = picked.iter().position(|p| p == id) {
                picked.remove(at);
            } else {
                picked.push(id.to_string());
            }
        });
    }

    #[must_use]
    pub fn is_picked(&self, id: &str) -> bool {
        self.picked.with(|picked| picked.iter().any(|p| p == id))
    }

    #[must_use]
    pub fn pick_count(&self) -> usize {
        self.picked.with(Vec::len)
    }

    pub fn clear_picks(&self) {
        self.picked.set(Vec::new());
    }

    // ── the render ──────────────────────────────────────────────────────────

    /// Start upscaling everything currently ticked.
    ///
    /// Returns `false` if nothing was ticked or no source could be decoded, in
    /// which case no route is pushed and the picker stays up — a button that
    /// silently does nothing is worse than one that stays put.
    pub fn start_render(&self) -> bool {
        let chosen: Vec<&'static Photo> = self
            .picked
            .with(|picked| picked.iter().filter_map(|id| photos::by_id(id)).collect());
        if chosen.is_empty() {
            return false;
        }

        // Decode on this thread — it is fast, it is cached, and it keeps the
        // worker's inputs to plain pixels.
        let mut work = Vec::with_capacity(chosen.len());
        for photo in &chosen {
            // One of the person's own: what is held is a small preview. The
            // worker fetches and decodes the real thing.
            if let Some(loader) = self.loaders.borrow().get(photo.id).cloned() {
                work.push(Work {
                    id: photo.id.to_string(),
                    factor: photo.factor,
                    source: Source::Load(Box::new(move || {
                        let bytes = loader()?;
                        vieww_asset::decode(&bytes).map(|(image, _)| image).map_err(|e| e.to_string())
                    })),
                });
                continue;
            }
            match self.library.source(photo) {
                Ok(pixels) => work.push(Work {
                    id: photo.id.to_string(),
                    factor: photo.factor,
                    source: Source::Pixels(pixels),
                }),
                // One unreadable file should not sink the batch. It is dropped
                // from the work list and simply never appears in the result.
                Err(error) => eprintln!("upxcale: {}: {error}", photo.asset_path()),
            }
        }
        if work.is_empty() {
            return false;
        }

        let total = work.len();
        self.progress.set(RenderState {
            stages_done: 0,
            stages_total: total * STAGES_PER_PHOTO as usize,
            photos_done: 0,
            photos_total: total,
            status: first_status(&chosen),
        });

        let job = RenderJob::start(self.spawner.as_ref(), Arc::clone(&self.waker), work);
        *self.job.borrow_mut() = Some(job);
        true
    }

    /// Drain the worker and fold what it sent into the signals.
    ///
    /// Called once per frame from `main.rs`'s `before_frame` hook. Returns true
    /// when the batch finished on this call, which is the moment the progress
    /// route is popped and the grid is swapped.
    pub fn poll_render(&self) -> bool {
        let messages = match self.job.borrow().as_ref() {
            Some(job) => job.drain(),
            None => return false,
        };
        if messages.is_empty() {
            return false;
        }

        let mut state = self.progress.peek();
        let mut finished_ids: Vec<&'static str> = Vec::new();

        for message in messages {
            match message {
                Progress::Stage { index, stage } => {
                    // Recompute rather than increment: a dropped or duplicated
                    // message then cannot leave the bar permanently off.
                    let done = index * STAGES_PER_PHOTO as usize + stage as usize;
                    state.stages_done = state.stages_done.max(done);
                }
                Progress::Done {
                    id,
                    image,
                    baseline,
                    source,
                } => {
                    if let Some(photo) = photos::by_id(&id) {
                        // The full-size "before", replacing the preview.
                        if let Some(source) = source {
                            self.library.adopt_source(photo, source);
                        }
                        self.library.adopt_with_baseline(photo, image, baseline);
                        finished_ids.push(photo.id);
                        state.photos_done += 1;
                        state.status = next_status(state.photos_done, state.photos_total);
                    }
                }
                Progress::Failed { id, error } => {
                    eprintln!("upxcale: {id}: {error}");
                    // Said on screen too: a photo that silently drops out
                    // of a batch looks like the app lost it.
                    let title = photos::by_id(&id).map_or("A photo", |p| p.title);
                    self.say(&format!("{title} {error}"));
                    state.photos_done += 1;
                    // Its stages will never be reported; count them done so
                    // the bar still reaches the end.
                    state.stages_total = state.stages_total.saturating_sub(STAGES_PER_PHOTO as usize);
                }
            }
        }

        self.progress.set(state.clone());

        if state.is_complete() {
            self.finish_render(&finished_ids);
            true
        } else {
            false
        }
    }

    /// Swap the grid for the freshly-rendered set and drop the job.
    fn finish_render(&self, _just_finished: &[&'static str]) {
        let rendered: Vec<GridItem> = self
            .picked
            .peek()
            .iter()
            .filter_map(|id| photos::by_id(id))
            .filter(|photo| self.library.is_upscaled(photo))
            .map(|photo| GridItem {
                id: photo.id,
                upscaled: true,
                fresh: true,
            })
            .collect();

        if !rendered.is_empty() {
            self.grid.set(rendered);
        }
        self.clear_picks();
        *self.job.borrow_mut() = None;

        // The progress route is the top of the stack here; drop it so the grid
        // is what the user lands back on.
        if self.nav.current_name().as_deref() == Some(routes::PROGRESS) {
            self.nav.pop();
        }
    }

    /// Clear the transient post-render glow.
    ///
    /// Called from the frame hook a beat after the render lands. Kept separate
    /// from [`finish_render`](Self::finish_render) because "the render is done"
    /// and "the highlight has been seen" are different moments, and conflating
    /// them is how the glow ends up either permanent or invisible.
    pub fn settle_grid(&self) {
        let any_fresh = self.grid.with(|grid| grid.iter().any(|item| item.fresh));
        if any_fresh {
            self.grid.update(|grid| {
                for item in grid.iter_mut() {
                    item.fresh = false;
                }
            });
        }
    }

    #[must_use]
    pub fn is_rendering(&self) -> bool {
        self.job.borrow().is_some()
    }

    // ── compare ─────────────────────────────────────────────────────────────

    /// Open the compare sheet on one photograph.
    pub fn open_compare(&self, id: &'static str) {
        self.comparing.set(Some(id.to_string()));
        self.divider.set(0.5);
    }

    #[must_use]
    pub fn comparing_photo(&self) -> Option<&'static Photo> {
        self.comparing
            .with(|id| id.as_deref().and_then(photos::by_id))
    }

    /// The system Back button: close the sheet or dialog on top. `false` on
    /// the grid, where Back leaves the app. A render in progress is not
    /// something to back out of, so Back is swallowed until it finishes.
    pub fn back(&self) -> bool {
        self.is_rendering() || self.nav.pop()
    }

    /// Lean the phone and the divider slides: `lean` is how far the tilt has
    /// moved since the last frame, in its `-1..=1`. Only while comparing.
    pub fn lean_divider(&self, lean: f32) {
        if lean.abs() > 1e-3 && self.comparing.with(Option::is_some) {
            self.set_divider(self.divider.peek() + lean * 0.4);
        }
    }

    /// Move the compare divider. Clamped, because a drag can leave the stage.
    pub fn set_divider(&self, fraction: f32) {
        self.divider.set(fraction.clamp(0.0, 1.0));
    }

    /// Write the photograph being compared to disk as a PNG.
    ///
    /// # This is not "Save to Photos"
    ///
    /// The button says "Save to Photos" because that is what it would say on a
    /// phone, and on a phone it would hand the pixels to the system photo
    /// library. vieww has no such service: `docs/PRODUCTION-GAPS.md` lists
    /// camera, geolocation, push and biometrics as each needing their own
    /// per-platform FFI, and the photo library is the same shape of gap.
    ///
    /// So this writes a file into [`export_dir`] and returns where it went.
    /// That is a real save — the pixels are on disk and openable — and it is
    /// deliberately not dressed up as the platform integration it is standing
    /// in for. When vieww grows a `PhotoLibrary` service, this function is the
    /// one that changes.
    pub fn save_current(&self) -> bool {
        if self.save.borrow().is_some() {
            return false;
        }
        let Some(photo) = self.comparing_photo() else {
            return false;
        };
        let Some(image) = self.library.result(photo) else {
            return false;
        };
        let slug = photo.slug;
        let factor = photo.factor;
        // A photograph is saved as a photograph (JPEG); the shipped pictures
        // keep their lossless PNG.
        let as_photo = photo.is_user();
        let gallery = self.phone.borrow().library.clone();
        let (sender, receiver) = std::sync::mpsc::channel();
        let waker = Arc::clone(&self.waker);
        // The encode and the write are tens to hundreds of ms on a phone:
        // off the frame thread, with the toast saying so meanwhile.
        self.spawner.spawn(Box::new(move || {
            let outcome = crate::export::save(&image, slug, factor, as_photo, gallery.as_deref());
            let _ = sender.send(outcome);
            waker.wake();
        }));
        *self.save.borrow_mut() = Some(receiver);
        self.toast.set(Some("Saving…".to_owned()));
        true
    }

    /// Fold a finished save into the toast, and schedule the toast's removal.
    /// Called from the same per-frame hook as [`poll_render`](Self::poll_render).
    pub fn poll_save(&self) {
        let outcome = match self.save.borrow().as_ref() {
            Some(receiver) => receiver.try_recv().ok(),
            None => return,
        };
        let Some(outcome) = outcome else {
            return;
        };
        *self.save.borrow_mut() = None;
        {
            use vieww_foundation::mobile::HapticPattern;
            vieww_ui_kit::sense::buzz(match &outcome {
                crate::export::SaveOutcome::Saved(_) | crate::export::SaveOutcome::Gallery(_) => {
                    HapticPattern::Success
                }
                crate::export::SaveOutcome::Failed(_) => HapticPattern::Error,
            });
        }
        if let crate::export::SaveOutcome::Failed(error) = &outcome {
            eprintln!("upxcale: save failed: {error}");
        }
        // The share sheet, where there is one: on iOS it carries "Save
        // Image" to the photo library. A sheet that cannot take a file
        // (Android without a FileProvider) leaves the toast's "Saved to …".
        if let (crate::export::SaveOutcome::Saved(path), Some(share)) =
            (&outcome, self.share.borrow().clone())
        {
            if let Ok(bytes) = std::fs::read(path) {
                let name = path
                    .file_name()
                    .map_or_else(|| "upxcale.png".to_owned(), |n| n.to_string_lossy().into_owned());
                let item = vieww_foundation::mobile::ShareItem {
                    text: String::new(),
                    url: None,
                    file: Some((name, bytes)),
                };
                if let Err(error) = share.share(item) {
                    eprintln!("upxcale: share sheet: {error}");
                }
            }
        }
        self.toast
            .set(Some(crate::export::outcome_message(&outcome)));
        // A frame must happen when the toast expires, and nothing else will
        // ask for one: a sleeping worker wakes the loop.
        let waker = Arc::clone(&self.waker);
        self.expire_toast_at
            .set(Some(std::time::Instant::now() + TOAST_HOLD));
        self.spawner.spawn(Box::new(move || {
            std::thread::sleep(TOAST_HOLD);
            waker.wake();
        }));
    }

    /// Clear the toast once its hold has passed. Per-frame.
    pub fn expire_toast(&self) {
        if let Some(at) = self.expire_toast_at.get() {
            if std::time::Instant::now() >= at {
                self.expire_toast_at.set(None);
                self.toast.set(None);
            }
        }
    }
}

/// How long a finished save's toast stays up.
const TOAST_HOLD: std::time::Duration = std::time::Duration::from_secs(3);

fn first_status(chosen: &[&Photo]) -> String {
    match chosen {
        [one] => format!("Reconstructing {}", one.title.to_lowercase()),
        many => format!("Reconstructing {} photos", many.len()),
    }
}

fn next_status(done: usize, total: usize) -> String {
    if done >= total {
        "Finishing up".to_string()
    } else {
        format!("Photo {} of {total}", done + 1)
    }
}

/// Read one photo and make its picker preview. Runs on a worker.
fn preview_of(key: String, name: String, loader: &Loader) -> Preview {
    let decoded = loader().and_then(|bytes| {
        // The header says how large the photo really is without decoding
        // it; the preview itself is decoded small.
        let size = image::ImageReader::new(std::io::Cursor::new(&bytes))
            .with_guessed_format()
            .ok()
            .and_then(|reader| reader.into_dimensions().ok())
            .unwrap_or((0, 0));
        vieww_asset::decode_sized(&bytes, PREVIEW_SIDE, PREVIEW_SIDE)
            .map(|(thumb, _)| (size, thumb))
            .map_err(|e| e.to_string())
    });
    match decoded {
        Ok((size, thumb)) => Preview { key, name, size, thumb: Ok(thumb), loader: Arc::clone(loader) },
        Err(error) => Preview { key, name, size: (0, 0), thumb: Err(error), loader: Arc::clone(loader) },
    }
}
