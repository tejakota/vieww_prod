//! `three-app` — the 3 app: a social feed where every post is a real 3D
//! model you can walk all the way round.
//!
//! Screens ([`screens`]): the feed (each post spins on its own; drag
//! sideways to turn it, double-tap to like), the full-screen viewer
//! (Blender-style orbit, pinch zoom, two-finger pan, double-tap home, the
//! front "moment" playing when seen from the front), comments, explore and
//! search, profiles, activity, and the create flow — the guided capture,
//! building the model, caption and share.
//!
//! State lives in [`state::Ui`]; the capture runs on a worker thread
//! ([`capture`]). `three-app <store> --snapshot <dir>` renders every screen
//! to PNG with no window.

#[cfg(target_os = "ios")]
pub mod arkit;
pub mod capture;
pub mod device;
pub mod kit;
pub mod screens;
pub mod shell;
pub mod state;

/// Android calls this, not `main`: the activity loads the `cdylib` and the
/// app runs in its window, with its store in the app's private files.
#[cfg(target_os = "android")]
#[no_mangle]
fn android_main(android: vieww_platform_winit::AndroidApp) {
    if let Err(e) = shell::android(android) {
        eprintln!("3: {e}");
    }
}
