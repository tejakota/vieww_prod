//! Shared app wiring between the desktop/iOS entry point (`main.rs`) and the
//! Android entry point (`lib.rs`'s `android_main`) — both just call
//! [`configure`] then [`build_root`], so there is exactly one copy of "how
//! SnapSearch starts up".

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use std::sync::Arc;

use vieww::animation::SpringPreset;
use vieww::element::TimelineBuilder;
use vieww::foundation::Storage;
use vieww::prelude::*;
use vieww::render::FrameDriver;
use vieww_platform_winit::App;

use crate::screens::LibraryScreen;
use crate::library::Loader;
use crate::state::{AppState, REVEAL_STAGGER_MS};
use crate::theme::build_theme;

pub type SharedState = Rc<RefCell<Option<AppState>>>;

thread_local! {
    /// The shake subscription: dropping it would stop the sensor.
    static SHAKE: RefCell<Option<vieww::foundation::capability::SensorSubscription>> =
        const { RefCell::new(None) };
}

thread_local! {
    static PHONE: RefCell<Option<crate::state::Phone>> = const { RefCell::new(None) };
}

/// Hand over the platform's photo services before the app starts. The entry
/// point knows the platform; [`build_root`] does not.
pub fn set_phone(phone: crate::state::Phone) {
    PHONE.with(|slot| *slot.borrow_mut() = Some(phone));
}

/// Where this app keeps its own files: the activity's private directory on
/// Android, the platform data directory elsewhere.
#[must_use]
pub fn data_dir() -> Option<std::path::PathBuf> {
    #[cfg(not(target_os = "android"))]
    {
        Some(vieww_platform_winit::storage::data_dir().join("snapsearch"))
    }
    #[cfg(target_os = "android")]
    {
        crate::workers::android_data_dir().map(std::path::Path::to_path_buf)
    }
}

/// The vector cache: an append-only log, so a camera roll's worth of new
/// vectors costs a camera roll's worth of short appends (see `cache.rs`).
fn platform_storage() -> Option<Rc<dyn Storage>> {
    data_dir().map(|dir| Rc::new(crate::cache::VectorLog::open(&dir)) as Rc<dyn Storage>)
}

fn read_cache(storage: Option<&dyn Storage>) -> std::collections::HashMap<String, String> {
    let mut out = std::collections::HashMap::new();
    let Some(storage) = storage else {
        return out;
    };
    let Ok(keys) = storage.keys() else {
        return out;
    };
    for key in keys {
        if let Ok(Some(value)) = storage.get(&key) {
            out.insert(key, value);
        }
    }
    out
}

/// How often the ambient clock advances — throttled well under frame rate,
/// since it exists to drive slow drift/live-replace motion and a progress
/// bar, not to redraw at 60fps for no visual gain.
const CLOCK_INTERVAL: Duration = Duration::from_millis(140);

/// One frame of the app's own work, before it is drawn.
pub(crate) fn frame(driver: &mut FrameDriver, state: &AppState, last: &mut Instant) {
    // Files dropped on the window. The platform layer gathers them;
    // taking them is what clears the delivery.
    let dropped = driver.take_dropped_files();
    if !dropped.is_empty() {
        state.import(dropped.paths().to_vec());
    }

    // The phone's own library, listed once the first pictures are up. The
    // short animation only exists to make those frames happen: a still
    // screen asks for none.
    if state.listing_is_due() {
        LISTING.with(|slot| {
            let mut slot = slot.borrow_mut();
            if slot.is_none() {
                let run = driver.animation(vieww::animation::Tween::new(0.0_f32, 1.0), Duration::from_millis(400));
                run.repeat(true, Duration::ZERO);
                *slot = Some(run);
            }
        });
        if state.list_when_due() {
            LISTING.with(|slot| *slot.borrow_mut() = None);
        }
    }

    // Photos finished by the workers, a few per frame.
    state.pump_loader();
    // Every frame: the collapsing header is a division, and a
    // header that moves in 140ms steps reads as stutter.
    state.sync_scroll();
    // While the wall is moving under a thumb, and for a moment after, its
    // tiles do not also wander: see `ambient::hold`.
    crate::widgets::ambient::hold(state.is_scrolling());

    // Throttled: the ambient drift and the progress bar.
    if last.elapsed() >= CLOCK_INTERVAL {
        *last = Instant::now();
        state.advance_clock();
    }
}

thread_local! {
    /// Keeps frames coming until the phone's library has been listed.
    static LISTING: RefCell<Option<vieww::element::Animation<f32>>> = const { RefCell::new(None) };
}

/// Stop what would outlive the screen: the shake sensor.
pub(crate) fn stop() {
    LISTING.with(|slot| *slot.borrow_mut() = None);
    SHAKE.with(|slot| *slot.borrow_mut() = None);
}

/// Sets the window chrome and wires the `before_frame` clock. Returns the
/// configured `App` plus the slot `build_root` will fill in once the tree
/// exists — `before_frame` is registered on the builder *before* `run`, so
/// it cannot close over state that only exists once `run`'s build closure
/// has executed; the slot is how the two sides meet.
pub fn configure(app: App) -> (App, SharedState) {
    let slot: SharedState = Rc::new(RefCell::new(None));
    let last_tick = Rc::new(RefCell::new(Instant::now()));
    let slot_for_frame = slot.clone();
    let slot_for_back = slot.clone();

    let app = app
        .title("SnapSearch")
        .background(Color::rgb(0x12, 0x10, 0x20))
        .on_back(move |_driver| slot_for_back.borrow().as_ref().is_some_and(AppState::back))
        .before_frame(move |driver| {
            let Some(state) = slot_for_frame.borrow().clone() else {
                return;
            };

            frame(driver, &state, &mut last_tick.borrow_mut());
        });

    (app, slot)
}

/// [`build_root`] as a person launches the app: under its splash.
pub fn launch(driver: &mut FrameDriver, slot: &SharedState) {
    let splash = crate::splash::splash()
        .after(vieww_platform_winit::launch_screen_cover())
        .around(driver.elements().runtime());
    driver.set_around(Some(splash));
    build_root(driver, slot);
}

/// Builds the initial widget tree. Called once, from inside `App::run`/
/// `App::run_android`'s build closure.
pub fn build_root(driver: &mut FrameDriver, slot: &SharedState) {
    let runtime = driver.elements().runtime().clone();
    let embedder = crate::embed::default_embedder();

    // Persistence, when the platform has any. Its whole job is the embedding
    // cache: re-embedding a thousand photos through CLIP on every launch is
    // a minute of work the app has already done once.
    let storage: Option<Rc<dyn Storage>> = platform_storage();

    // The workers read the cache but must not hold the store — `Storage` is
    // a UI-thread service and is not `Send`. So the whole cache is read out
    // once here into a plain map, and the workers get a lookup closure over
    // that snapshot. Writes go back through the UI thread in `pump_loader`.
    let snapshot = read_cache(storage.as_deref());
    let lookup: crate::library::CacheLookup = Arc::new(move |key: &str| {
        snapshot.get(key).and_then(|raw| crate::library::decode_vector(raw))
    });

    // A bounded pool sized by the device's tier: a thread per task was
    // 2000 threads (and 2000 decode buffers) on a 2 GB phone.
    let facts = vieww_platform_winit::device_facts();
    let spawner: Arc<dyn vieww::foundation::task::Spawn> =
        crate::workers::spawner_for(facts.tier, facts.cores.unwrap_or(4));
    let loader = Loader::new(spawner.clone(), embedder.clone(), lookup);
    // Thumbnails kept beside the vectors: a photo read once is not read
    // again (`cache::Thumbs`).
    let loader = match data_dir() {
        Some(dir) => loader.with_thumbs(Arc::new(crate::cache::Thumbs::open(&dir))),
        None => loader,
    };

    let state = AppState::new(&runtime, embedder, spawner, loader, storage);

    // Real photos if there are any, the generated set if not — and the
    // header says which.
    match crate::library::photo_dir() {
        Some(dir) => state.scan_directory(&dir),
        None => state.fall_back_to_samples(),
    }
    // On a phone the library is behind a permission or a picker: start on
    // the sample pictures, and let `connect_phone` replace them the moment
    // the person's own photos can be read.
    if let Some(phone) = PHONE.with(|slot| slot.borrow_mut().take()) {
        state.connect_phone(phone);
    }
    // The sample tiles turn over to generated stand-ins; build those now,
    // not inside a build, where the published quality profile lets the grid
    // move at all (SS-03) — the same profile the grid itself reads.
    if driver.quality().ambient_motion {
        crate::widgets::masonry::prewarm_alternates();
    }

    // Without this a fling stops dead the instant the finger leaves.
    state.scroll.attach(driver.tickers());

    // The staggered entrance for search results.
    //
    // Built here because `Timeline::attach` needs `&mut Tickers`, which only
    // set-up code has — and `attach` rather than `play` because the whole
    // point is to fire it later, from a search completing. The returned
    // `TimelinePlayer` takes `&self` on every method, so it travels into a
    // handler like any other captured value.
    //
    // `fold`, not a `for` loop: the stagger builder consumes and returns
    // `self`, so a `for` evaluates to `()` and does not compile.
    let reveal = state.reveal.clone();
    let timeline = TimelineBuilder::new()
        .stagger(Duration::from_millis(REVEAL_STAGGER_MS), move |stagger| {
            reveal.iter().fold(stagger, |builder, signal| {
                // Spatial, and allowed to overshoot: these tiles travel.
                builder.action_with(signal, 0.0, 1.0, SpringPreset::Expressive)
            })
        })
        .build();
    *state.reveal_player.borrow_mut() = Some(timeline.attach(driver.tickers()));

    // Shake the phone to clear a search. Kept for the life of the app; the
    // sensor itself stops whenever the app is in the background.
    let shaken = state.clone();
    let shake = vieww_ui_kit::sense::ShakeDetector::listen(
        &*vieww_platform_winit::sensors::device(),
        move || {
            shaken.shaken();
        },
    );
    SHAKE.with(|slot| *slot.borrow_mut() = shake);

    *slot.borrow_mut() = Some(state.clone());

    let theme = build_theme(TargetPlatform::current());
    driver.set_root(Theme::new(theme).child(LibraryScreen { state }));
}
