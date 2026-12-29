//! vavlt for Android.
//!
//! Rust end to end: `android-activity` hosts a **vieww** tree, `vavlt-app`
//! draws every screen, `vavlt-engine` does the encoding and proves its own
//! results. The one Java file in the repo is the picker shim SPEC §6 shows is
//! unavoidable, and it is compiled and dexed by `build.rs` — there is no Gradle
//! project, no Kotlin, and no AGP anywhere in this build.
//!
//! # What this crate is now
//!
//! A `Platform` impl and an `android_main`. That is all. It used to be 663
//! lines of state plus eleven `.slint` files; the state moved to
//! `vavlt_app::VavltState` — where the desktop and iOS builds read the same
//! signals — and the screens moved to `vavlt_app`'s own `screens` module. What
//! is left here is the two things only Android can answer: where its private
//! storage is, and how to reach the system photo picker.
//!
//! The generated manifest still has **zero `<uses-permission>` entries**. No
//! `INTERNET`, no media permissions. Files arrive only as content URIs from the
//! out-of-process photo picker, and the descriptor is opened after the
//! Transform grant, not before — so the tier and estimate screens genuinely run
//! on metadata alone.

// Both are JNI, so both are Android-only. On a laptop this crate builds to an
// empty cdylib, which is the honest answer: an Android host with no Android
// under it has nothing to offer. The *interface* it mounts is checked from a
// laptop by `vavlt-app`'s own suite, which is where it belongs.
#[cfg(target_os = "android")]
mod jni_bridge;
#[cfg(target_os = "android")]
mod picker;

#[cfg(target_os = "android")]
use std::path::PathBuf;
#[cfg(target_os = "android")]
use std::rc::Rc;
#[cfg(target_os = "android")]
use std::sync::mpsc::Sender;
#[cfg(target_os = "android")]
use std::sync::Arc;
#[cfg(target_os = "android")]

#[cfg(target_os = "android")]
use vavlt_app::{Message, Platform, Pump, Scrolls, VavltApp, VavltState};
#[cfg(target_os = "android")]
use vavlt_engine::Source;
#[cfg(target_os = "android")]
use vieww::foundation::task::FrameWaker;
#[cfg(target_os = "android")]
use vieww::prelude::*;

#[cfg(target_os = "android")]
use jni_bridge::Picker;
#[cfg(target_os = "android")]
use picker::PickerSource;

/// The Android host.
#[cfg(target_os = "android")]
struct Android {
    picker: Option<Arc<Picker>>,
    data_dir: PathBuf,
    /// The system haptic (UX-02): `performHapticFeedback` on the activity.
    native: vieww_platform_winit::mobile_services::AndroidServices,
    photos: Arc<vieww_platform_winit::android_photos::AndroidPhotoLibrary>,
}

#[cfg(target_os = "android")]
impl Platform for Android {
    fn data_dir(&self) -> PathBuf {
        self.data_dir.clone()
    }

    fn haptic(&self) {
        use vieww::foundation::mobile::{HapticPattern, Haptics as _};
        let _ = self.native.play(HapticPattern::Selection);
    }

    /// Into the phone's photo library, in an album called vavlt. Adding a
    /// picture of one's own needs no permission.
    fn give_back(&self) -> vavlt_app::GiveBack {
        use vieww::foundation::mobile::PhotoLibrary as _;
        let photos = self.photos.clone();
        Arc::new(move |name, bytes| {
            photos
                .save_image("vavlt", name, vavlt_app::mime_of(bytes), bytes)
                .map_err(|e| e.to_string())
        })
    }

    fn source(&self) -> Arc<dyn Source> {
        match &self.picker {
            Some(picker) => Arc::new(PickerSource::new(picker.clone())),
            // The shim failed to load. Every read fails with that message
            // rather than the app pretending it can open things.
            None => Arc::new(picker::Unavailable),
        }
    }

    fn pick(&self, max: usize, reply: Sender<Message>, waker: Arc<dyn FrameWaker>) {
        let Some(picker) = self.picker.clone() else {
            let _ = reply.send(Message::PickFailed(
                "The photo picker is unavailable on this device.".into(),
            ));
            waker.wake();
            return;
        };

        // Off the UI thread, parking on the shim's state rather than blocking a
        // frame. `PickState` is *polled* because `android-activity` does not
        // surface `onActivityResult` at all — which is the whole reason the
        // Java shim exists (SPEC §6).
        std::thread::spawn(move || {
            let message = match picker::await_selection(&picker, max) {
                Ok(items) => Message::Picked(items),
                Err(error) => Message::PickFailed(format!("{error:#}")),
            };
            if reply.send(message).is_ok() {
                waker.wake();
            }
        });
    }

    fn spawn(&self, work: Box<dyn FnOnce() + Send + 'static>) {
        std::thread::spawn(work);
    }
}

#[cfg(all(target_os = "android", not(feature = "hosted")))]
#[unsafe(no_mangle)]
fn android_main(android: vieww_platform_winit::AndroidApp) {
    use vieww_platform_winit::App;

    android_logger::init_once(
        android_logger::Config::default().with_max_level(log::LevelFilter::Info),
    );

    let data_dir = android
        .internal_data_path()
        .unwrap_or_else(|| PathBuf::from("/data/local/tmp"));
    if let Err(error) = std::fs::create_dir_all(&data_dir) {
        log::error!("could not create {}: {error:#}", data_dir.display());
    }

    let picker = match Picker::new(&android) {
        Ok(picker) => Some(Arc::new(picker)),
        Err(error) => {
            // The app is still usable — it just cannot be handed anything,
            // which is exactly what it should say rather than crashing.
            log::error!("picker shim unavailable: {error:#}");
            None
        }
    };

    let native = vieww_platform_winit::mobile_services::AndroidServices::new(&android);
    let photos = Arc::new(vieww_platform_winit::android_photos::AndroidPhotoLibrary::new(&android));
    let pump = Pump::new();
    let app = App::new().title("vavlt").on_frame({
        // The pump is what turns a codec worker's results into signal writes.
        // Without it every message sits in its channel for ever and the run
        // screen never moves.
        let mut hook = pump.hook();
        move |_log| hook()
    });
    // A Firebase Game Loop launch plays the per-app scenario (CI-01); the
    // sheet phase opens the Plan screen and goes back.
    let farm_state: Rc<std::cell::RefCell<Option<Rc<VavltState>>>> =
        Rc::new(std::cell::RefCell::new(None));
    let app = match vieww_platform_winit::farm::Farm::from_launch(&android, "vavlt") {
        Some(farm) => {
            let slot = Rc::clone(&farm_state);
            farm.sheet(move |open| {
                if let Some(state) = slot.borrow().as_ref() {
                    if open {
                        state.go(vavlt_app::model::Screen::Plan);
                    } else {
                        state.back();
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
    // The system Back button: a screen back, the first tab, then out.
    let app = app.on_back({
        let slot = Rc::clone(&farm_state);
        move |_driver| slot.borrow().as_ref().is_some_and(|state| state.system_back())
    });
    let waker = Arc::new(app.waker());

    let result = app.run_android(android, move |driver: &mut FrameDriver| {
        let runtime = driver.elements().runtime().clone();

        let platform = Rc::new(Android { picker, data_dir, native: native.clone(), photos: photos.clone() });
        let state = VavltState::new(&runtime, platform, waker.clone());
        pump.install(&state);
        *farm_state.borrow_mut() = Some(state.clone());

        let scrolls = Rc::new(Scrolls::new(&runtime));
        scrolls.attach(driver.tickers());

        // Short, skippable by tap, and only on a cold start (VA-01).
        if vavlt_app::splash_wanted() {
            let splash = driver
                .animation(Tween::new(0.0_f32, 1.0_f32), vavlt_app::SPLASH_DURATION)
                .curve(Curve::EASE_IN_OUT)
                .forgive_stalls(vavlt_app::SPLASH_LONGEST_STEP);
            // From when the system's own launch screen has cleared.
            splash.forward(vieww_platform_winit::launch_screen_cover());
            splash.attach(driver.tickers());
            driver.set_root(VavltApp::new_with_splash(state, scrolls, splash));
        } else {
            driver.set_root(VavltApp::new(state, scrolls));
        }
    });

    if let Err(error) = result {
        log::error!("vavlt failed: {error}");
    }
}

/// vavlt opened inside a bundle (`vieww_platform_winit::hosted`).
#[cfg(target_os = "android")]
pub mod hosted {
    use super::{Android, Arc, Picker, Rc};
    use vieww_platform_winit::hosted::{Host, Hosted};

    /// Open the app on `driver`.
    pub fn open(driver: &mut vieww::FrameDriver, host: Host) -> Box<dyn Hosted> {
        let android = &host.android;
        let picker = Picker::new(android)
            .map_err(|error| log::error!("picker shim unavailable: {error:#}"))
            .ok()
            .map(Arc::new);
        let platform = Rc::new(Android {
            picker,
            data_dir: host.dir,
            native: vieww_platform_winit::mobile_services::AndroidServices::new(android),
            photos: Arc::new(vieww_platform_winit::android_photos::AndroidPhotoLibrary::new(android)),
        });
        vavlt_app::hosted::open(driver, platform, host.waker)
    }
}
