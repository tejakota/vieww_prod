//! The shared entry-point logic.
//!
//! Both the desktop binary (`src/main.rs`) and the Android entry point
//! (`android_main`, below) call [`boot_with`] — the only thing that differs
//! between the two hosts is where the [`SharedServices`] come from.
//!
//! `android_main` lives here rather than in `main.rs` because cargo-apk
//! builds the crate's `cdylib` target (the library), and the `#[no_mangle]`
//! entry symbol must be exported from that library. A binary's `main` fn is
//! never visible to the Android runtime.

#[cfg(target_os = "android")]
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::photos::Library;
use crate::screens::landing::{landing_route, Landing};
use crate::state::AppState;

use vieww_asset::{AssetBundle, AssetError};
use vieww_element::NavigatorController;
use vieww_foundation::task::{FrameWaker, Spawn, Threads};
use vieww_foundation::SharedServices;
use vieww_render::FrameDriver;
use vieww_widget::prelude::*;

/// How long a freshly-rendered tile keeps its accent ring.
///
/// Long enough to be noticed on a screen the user is looking back at, short
/// enough not to become part of the tile's normal appearance.
const FRESH_HOLD: Duration = Duration::from_millis(2200);

/// The per-frame pump.
///
/// This is the only place the render worker's results enter the tree, and it is
/// deliberately the whole of the app's frame-loop involvement — everything else
/// is signals and the rebuilds they cause.
pub struct Pump {
    state: AppState,
    /// When the post-render glow is due to be dropped, if it is showing.
    settle_at: Option<Instant>,
    /// The tilt already spent on the compare divider.
    leaned: f32,
}

impl Pump {
    pub fn new(state: AppState) -> Self {
        Self {
            state,
            settle_at: None,
            leaned: 0.0,
        }
    }

    /// The system Back button. See [`AppState::back`].
    #[must_use]
    pub fn back(&self) -> bool {
        self.state.back()
    }

    pub fn tick(&mut self) {
        self.state.poll_save();
        self.state.poll_own();
        self.state.watch_access();
        self.state.expire_toast();
        if self.state.poll_render() {
            self.settle_at = Some(Instant::now() + FRESH_HOLD);
            vieww_ui_kit::sense::buzz(vieww_foundation::mobile::HapticPattern::Success);
        }
        let lean = self.state.tilt.peek().0;
        self.state.lean_divider(lean - self.leaned);
        self.leaned = lean;
        if matches!(self.settle_at, Some(at) if Instant::now() >= at) {
            self.settle_at = None;
            self.state.settle_grid();
        }
    }
}

/// Wire the tree up with platform-default services (desktop).
pub fn boot(driver: &mut FrameDriver, waker: Arc<dyn FrameWaker>) -> AppState {
    let services = SharedServices::new(vieww_platform_winit::services::platform());
    boot_with(driver, waker, services)
}

thread_local! {
    static PHONE: std::cell::RefCell<Option<crate::state::Phone>> =
        const { std::cell::RefCell::new(None) };
}

/// Hand over the platform's photo services before the app boots: the entry
/// point knows the platform, [`boot_with`] does not.
pub fn set_phone(phone: crate::state::Phone) {
    PHONE.with(|slot| *slot.borrow_mut() = Some(phone));
}

/// Wire the tree up with caller-supplied services (Android, tests).
///
/// The only thing that differs between hosts is where the services come from;
/// everything past this point is the same tree.
pub fn boot_with(
    driver: &mut FrameDriver,
    waker: Arc<dyn FrameWaker>,
    services: SharedServices,
) -> AppState {
    let runtime = driver.elements().runtime().clone();

    // The platform's bundle first — the APK's assets on Android — and the
    // copies built into the app where it has none. iOS and a desktop build
    // answer with "a directory beside the executable", and nothing puts the
    // sample photos there: without the built-in copies every tile on the
    // first screen is an empty grey box.
    let bundle: Rc<dyn AssetBundle> = Rc::new(WithBuiltIn(services.get::<dyn AssetBundle>()));
    let library = Rc::new(Library::new(bundle));

    // A placeholder home route, replaced immediately: `NavigatorController::new`
    // needs *a* route to be constructed, and the real one needs the controller
    // to exist so its buttons can push. This is the standard two-step from the
    // framework's own `screens.rs` example.
    let nav = NavigatorController::new(
        &runtime,
        Route::new("bootstrap", Rc::new(|_| SizedBox::shrink().into())),
    );

    // `Threads` is one thread per task. vieww owns no executor — `Spawn` is
    // `Box<dyn FnOnce() + Send>` — so an app that already ran tokio would pass
    // its own here and nothing else would change.
    let spawner: Rc<dyn Spawn> = Rc::new(Threads);

    // Baselines and decoded sources are ~11.5 MB a photo: keep fewer on a
    // smaller device (UP-01).
    library.set_cache_budget(Library::budget_for_tier(
        vieww_platform_winit::device_facts().tier,
    ));

    let state = AppState::new(runtime, library, nav.clone(), spawner, Arc::clone(&waker));
    if let Some(share) = services.get::<dyn vieww_foundation::mobile::Share>() {
        state.set_share(share);
    }
    // The person's own photos, by whichever route this platform has.
    if let Some(phone) = PHONE.with(|slot| slot.borrow_mut().take()) {
        state.connect_phone(phone);
    }

    let landing = Landing {
        state: state.clone(),
    };
    nav.replace(landing_route(landing.clone()));

    // Three attaches, three different things that stop working without them.
    nav.attach(driver.tickers());
    state.grid_scroll.attach(driver.tickers());
    state.picker_scroll.attach(driver.tickers());
    // The accelerometer only where idle motion is in the device's budget.
    state.tilt.attach(driver.tickers());
    if driver.quality().ambient_motion {
        state
            .tilt
            .listen(&*vieww_platform_winit::sensors::device());
    }

    driver.set_root(landing);
    state
}

#[cfg(target_os = "android")]
pub(crate) fn android_photos(android: &vieww_platform_winit::AndroidApp) {
    // The permission dialog, and the photo library behind it: where the
    // person's own photos come from and where results are saved.
    {
        use vieww_platform_winit::android_photos::{AndroidPermissions, AndroidPhotoLibrary};
        let permissions = Rc::new(AndroidPermissions::new(android));
        let settings = Rc::clone(&permissions);
        set_phone(crate::state::Phone {
            permissions: Some(permissions),
            library: Some(Arc::new(AndroidPhotoLibrary::new(android))),
            picker: None,
            open_settings: Some(Rc::new(move || {
                let _ = settings.open_settings();
            })),
        });
    }
}

// ── Android entry point ─────────────────────────────────────────────────────
//
// cargo-apk builds the crate's `cdylib` target and looks for an `android_main`
// symbol in it; this fn is that symbol. It mirrors the desktop `main` in
// `src/main.rs`, the only difference being that the services come from the
// Android host rather than the platform defaults.

#[cfg(all(target_os = "android", not(feature = "hosted")))]
#[no_mangle]
fn android_main(android: vieww_platform_winit::AndroidApp) {
    // cwd is `/` on Android: exports go in the app's own data directory.
    if let Some(dir) = android.internal_data_path() {
        crate::export::set_export_dir(dir.join("exports"));
    }
    vieww_ui_kit::sense::set_haptics(Rc::new(
        vieww_platform_winit::mobile_services::AndroidServices::new(&android),
    ));
    let pump: Rc<RefCell<Option<Pump>>> = Rc::new(RefCell::new(None));
    let hook_pump = Rc::clone(&pump);
    let back_pump = Rc::clone(&pump);

    let app = vieww_platform_winit::App::new()
        .title("upxcale")
        .background(crate::theme::scheme().surface)
        .on_back(move |_driver| back_pump.borrow().as_ref().is_some_and(Pump::back))
        .before_frame(move |_driver| {
            if let Some(pump) = hook_pump.borrow_mut().as_mut() {
                pump.tick();
            }
        });
    let waker: Arc<dyn FrameWaker> = Arc::new(app.waker());

    // A Firebase Game Loop launch plays the per-app scenario (CI-01); the
    // sheet phase opens the photo picker and dismisses it.
    let farm_state: Rc<RefCell<Option<AppState>>> = Rc::new(RefCell::new(None));
    let farm = vieww_platform_winit::farm::Farm::from_launch(&android, "upxcale");
    // A farm run measures the app; the splash would be in its first frames.
    let measured = farm.is_some();
    let app = match farm {
        Some(farm) => {
            let slot = Rc::clone(&farm_state);
            farm.sheet(move |open| {
                if let Some(state) = slot.borrow().as_ref() {
                    if open {
                        state
                            .nav
                            .push(crate::screens::landing::picker_route(state.clone()));
                    } else {
                        state.clear_picks();
                        state.nav.pop();
                    }
                }
            })
            .install(app)
        }
        // Not a farm run: let the framework measure this phone and choose
        // the CPU or the GPU rasteriser (`App::auto_rasterizer`). Nothing
        // asked for the GPU before, so every phone drew on the CPU; on a
        // Galaxy A06 that was 15 frames a second where the GPU path held 40
        // (soma at rest, 2026-12-26). A farm run keeps the path its scenario
        // names.
        None => app.auto_rasterizer(),
    };

    // Android's registry knows where the APK's assets live, which is the whole
    // reason this does not just call `boot`.
    let services = SharedServices::new(vieww_platform_winit::services::for_android(&android));

    android_photos(&android);

    if let Err(error) = app.run_android(android, move |driver| {
        if !measured {
            let splash = crate::splash::splash()
                .after(vieww_platform_winit::launch_screen_cover())
                .around(driver.elements().runtime());
            driver.set_around(Some(splash));
        }
        let state = boot_with(driver, waker, services);
        *farm_state.borrow_mut() = Some(state.clone());
        *pump.borrow_mut() = Some(Pump::new(state));
    }) {
        eprintln!("upxcale: {error}");
    }
}

/// The platform's asset bundle, and behind it the sample photos built into
/// the app (384 KB).
struct WithBuiltIn(Option<Rc<dyn AssetBundle>>);

/// One of the sample photos, by its bundle path.
fn built_in(path: &str) -> Option<&'static [u8]> {
    Some(match path {
            "photos/aurora-night.png" => include_bytes!("../assets/photos/aurora-night.png"),
            "photos/city-dusk.png" => include_bytes!("../assets/photos/city-dusk.png"),
            "photos/dune-field.png" => include_bytes!("../assets/photos/dune-field.png"),
            "photos/high-peak.png" => include_bytes!("../assets/photos/high-peak.png"),
            "photos/morning-fog.png" => include_bytes!("../assets/photos/morning-fog.png"),
            "photos/mountain-ridge.png" => include_bytes!("../assets/photos/mountain-ridge.png"),
            "photos/north-coast.png" => include_bytes!("../assets/photos/north-coast.png"),
            "photos/pine-forest.png" => include_bytes!("../assets/photos/pine-forest.png"),
            "photos/red-canyon.png" => include_bytes!("../assets/photos/red-canyon.png"),
            "photos/slow-river.png" => include_bytes!("../assets/photos/slow-river.png"),
            "photos/still-lake.png" => include_bytes!("../assets/photos/still-lake.png"),
            "photos/summer-meadow.png" => include_bytes!("../assets/photos/summer-meadow.png"),
        _ => return None,
    })
}

impl AssetBundle for WithBuiltIn {
    fn open(&self, path: &str) -> Result<Vec<u8>, AssetError> {
        match self.0.as_ref().map(|platform| platform.open(path)) {
            Some(Ok(bytes)) => Ok(bytes),
            other => match built_in(path) {
                Some(bytes) => Ok(bytes.to_vec()),
                None => other.unwrap_or_else(|| Err(AssetError::NotFound(path.to_string()))),
            },
        }
    }

    fn contains(&self, path: &str) -> bool {
        built_in(path).is_some() || self.0.as_ref().is_some_and(|platform| platform.contains(path))
    }
}

#[cfg(test)]
mod built_in_tests {
    use super::*;

    /// Every sample photo opens with no platform bundle at all, which is
    /// what iOS and a desktop build have.
    #[test]
    fn every_sample_photo_is_in_the_app() {
        let bundle = WithBuiltIn(None);
        for photo in crate::photos::CATALOGUE.iter() {
            let bytes = bundle.open(&photo.asset_path()).unwrap_or_else(|e| panic!("{}: {e:?}", photo.slug));
            assert!(vieww_asset::decode(&bytes).is_ok(), "{} does not decode", photo.slug);
        }
        assert!(bundle.open("photos/none.png").is_err());
    }
}
