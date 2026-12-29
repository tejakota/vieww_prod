//! The platform bridge — the one crate allowed to talk to the operating system.
//!
//! Everything below this crate is arithmetic. `vieww-render` can lay out a tree,
//! paint it, hit test it and hand you a scene, and none of that needs a window,
//! which is why 500-odd tests run without one. But a scene nobody sees is not a
//! frame, and the things that make it one — a window, a swapchain, a vsync, a
//! finger — belong to the OS. This is where they come in, and it is deliberately
//! the only place.
//!
//! ```no_run
//! use vieww_foundation::Color;
//! use vieww_platform_winit::App;
//! use vieww_widget::prelude::*;
//!
//! # fn main() -> Result<(), Box<dyn std::error::Error>> {
//! let report = App::new()
//!     .title("hello")
//!     .run(|driver| {
//!         driver.elements().set_root(ColoredBox::new(Color::BLUE));
//!     })?;
//!
//! println!("{report}");
//! # Ok(()) }
//! ```
//!
//! # Why one crate for five platforms
//!
//! `docs/DESIGN.md` §8 says platform differences enter through a
//! `vieww-platform-*` crate rather than a `cfg` in a core crate, and it expects
//! more than one of them. This is the first, and it covers all five targets at
//! once, because `winit` already abstracts exactly the piece Phase 8's first
//! item asks for: a window, a surface, a lifecycle and raw input, on Android,
//! iOS, Linux, macOS and Windows. Writing that abstraction again per platform
//! would be the "own everything except this" rule applied to the one thing the
//! rule exempts.
//!
//! The later Phase 8 items are not like that. An IME bridge is
//! `InputConnection` on one platform and `UITextInput` on the other, with no
//! shared shape worth naming; accessibility is TalkBack and VoiceOver. Those get
//! their own crates, and this one does not grow to hold them.
//!
//! # Logical pixels stop here
//!
//! The framework measures in logical pixels; a window measures in physical ones.
//! [`Scale`] is where the two meet, and it is the only place — see its docs for
//! why that matters more than it sounds like it does.
//!
//! # What this does not do yet
//!
//! Stated so it is not mistaken for done. Everything this list used to say —
//! no keyboard events, no IME, no accessibility, no insets, no hover — is now
//! wired, and the list was wrong for long enough to be worth mentioning: a
//! "not done" note that outlives the work is more misleading than no note.
//!
//! What is genuinely still open:
//!
//! - **No frame has reached an iPhone.** The iOS paths compile, link and — for
//!   the portable half — run on a simulator in CI. `src/ios.rs` is written against
//!   UIKit and has never executed against it. Treat every iOS number as
//!   unverified until a device says otherwise.
//! - **Neither phone's screen reader has been heard.** Both are now *wired*,
//!   which is a correction: this list previously said `accesskit_winit` had no
//!   Android backend and did not wire the iOS one, and by 0.33.2 neither was
//!   true. iOS goes through `accesskit_winit`'s own unconditional iOS arm and
//!   has been in every build since; Android goes through `a11y_android`,
//!   which drives `accesskit_android` directly because that crate's `winit`
//!   shim only knows how to find a `GameActivity`'s view. **Untested on both**
//!   — nobody has switched VoiceOver or TalkBack on.
//! - **Back and forward mouse buttons are dropped** rather than translated;
//!   `PointerButton` has no shape for them.

// Crate-internal deliberately: every function in it names an `accesskit` type in
// its signature, and `app.rs` is the only caller. Published, it would make the
// AccessKit version part of this crate's contract — a caller could not handle a
// `TreeUpdate` without naming a matching `accesskit` themselves. Widening is not
// a breaking change, so this can be reopened the day something outside needs it.
pub(crate) mod a11y;
#[cfg(target_os = "android")]
mod a11y_android;
// The crate's own name, in scope under that name for tests only. `examples/
// shared/screen.rs` — the demo the AT-SPI fixture test pulls in with `#[path]`,
// exactly as every example entry point does — says `use vieww_platform_winit::
// FrameLog`, which is the right spelling for an example and an unresolvable one
// from inside this crate's own test build without this line. Test-only so the
// shipped crate gains no self-import; there is no other way to name the crate
// from a `#[path]`-included module whose text was written for examples.
#[cfg(test)]
extern crate self as vieww_platform_winit;
mod app;
#[cfg(target_os = "android")]
mod audio_android;
/// The on-device audio check the Device Farm suites run (AU-02/03/04).
#[cfg(any(target_os = "android", target_os = "ios"))]
pub mod audio_check;
#[cfg(target_os = "ios")]
mod audio_ios;
mod cadence;
pub mod clipboard;
pub mod crash;
pub mod deep_links;
// This crate's one and only renderer: CPU rasterisation via
// `vieww_paint::native::NativeRenderer`, presented through `vieww-hal`'s raw
// Vulkan swapchain — see the module's own docs. Public (unlike `raster`
// below) because an application has to be able to name
// `NativeRenderer`/`NativeSurface`.
mod input;
mod insets;
#[cfg(target_os = "ios")]
mod ios;
#[cfg(target_os = "ios")]
mod ios_accessibility;
mod keys;
mod latency;
mod lifecycle;
pub mod locale;
#[cfg(target_os = "android")]
mod soft_keyboard;
// The machine's displays: enumeration as a snapshot, and change events as a
// diff between two. Public because `App::on_monitor_change` hands its types
// to application code and a caller should not need a second route to them.
pub mod monitors;
// Split-frame execution: the Mixed recommendation's path from a planner
// opinion to pixels on a screen — crate plumbing of native.rs, visible to
// the crate's own tests: see mixed.rs for what a band split is and is not.
pub(crate) mod mixed;
// FW-20: the first real `PlatformViews` implementation — X11 child windows
// on Linux, `dlopen`'d so a Wayland-only session is refused rather than
// unrunnable. Public because the capability's whole point is that an
// application can hold the service in its own registry.
pub mod native;
pub mod os_platform_views;
#[cfg(target_os = "linux")]
pub mod platform_views;
#[cfg(target_os = "macos")]
pub mod platform_views_appkit;
#[cfg(target_os = "windows")]
pub mod platform_views_win32;
mod scale;
pub mod services;
// Real backends for `vieww_foundation::desktop`, and the CPU rasteriser the
// tray needs to turn an `IconData` into pixels. Both are behind the feature
// because the tray pulls GTK on Linux — see the manifest — and because a
// rasteriser with no tray to feed is dead code under `-D warnings`.
mod cpu_time;
#[cfg(all(
    feature = "desktop-services",
    not(any(target_os = "android", target_os = "ios"))
))]
pub mod desktop;
// Outbound drag-and-drop: the interaction crate's portable half plus this
// platform's OS starter, registered into `services::platform` (FW-19).
pub mod android_photos;
mod device_tier;
pub mod drag;
/// Per-app device-farm runs (CI-01): a Game Loop launch plays a fixed
/// scenario and narrates it in Market Watch's `__MW__` protocol.
pub mod farm;
mod frame_budget;
pub mod governor;
mod gpu_resolution;
mod gpu_route;
/// An application run inside another: what a bundle of apps is made of.
pub mod hosted;
/// Native haptics, share sheet and photo picker (UX-02).
pub mod mobile_services;
mod os_accessibility;
mod perf_hint;
pub mod power;
mod quality;
#[cfg(all(
    feature = "desktop-services",
    not(any(target_os = "android", target_os = "ios"))
))]
mod raster;
pub mod rasterizer_choice;
pub mod sensors;
mod startup;
mod stats;
pub mod storage;
mod thermal;
// The Linux tray thread's wait discipline, split out of `desktop` (which is
// behind `desktop-services`, and with it the GTK bindings) so its rule —
// block with no icon shown, poll at menu latency with one — is unit-testable
// in the default build. Dead code when that feature is off, by the same
// argument as the feature's own docs: the only caller is `desktop`'s.
#[cfg(target_os = "linux")]
#[cfg_attr(not(feature = "desktop-services"), allow(dead_code))]
mod tray_pace;
// Idle wakeups, the way `cpu_time` is idle CPU: the OS-side cost of an app
// that is presenting nothing, which is what FW-15's idle budget gates on.
mod wakeups;
mod wheel;
mod windows;

pub use app::{App, CloseRequest, Closing, Pinch, PinchPhase, PlatformError, Waker, WindowIcon};
pub use deep_links::PlatformDeepLinks;
pub use windows::PlatformWindows;

pub use cpu_time::process_cpu_time;
pub use device_tier::{
    default_quality_profile, device_class, device_facts, device_facts_status, launch_screen_cover,
    resolve_tier, DeviceFacts, DeviceTier,
};
pub use drag::OsDragStarter;
pub use governor::{
    Conditions, Governor, QualityChoice, QualityGovernor, QualityLevel, QualityReason,
};
pub use input::{PointerTranslator, TouchPhase};
pub use keys::{ime, KeyTranslator};
pub use latency::{InputLatencyLog, InputLatencyReport, UNANSWERED_AFTER};
pub use lifecycle::Lifecycle;
pub use monitors::{MonitorChange, MonitorInfo};
pub use os_accessibility::{
    from_android, from_gnome, from_ios, from_macos, from_web, from_windows, ios_text_scale,
    with_overrides, AccessibilityWatch,
};
pub use perf_hint::perf_hint_status;
pub use power::{power_reading, PowerReading};
pub use quality::{cache_budgets_for, cache_budgets_status, gpu_scale_status, QualityProfile};
pub use rasterizer_choice::rasterizer_choice;
pub use scale::{Physical, Scale};
pub use startup::{pipeline_cache_status, report as startup_report};
pub use stats::{Frame, FrameLog, FrameReport};
pub use storage::{data_dir, FileStorage};
pub use thermal::{status_name as thermal_status_name, thermal_reading, ThermalReading};
pub use wakeups::{process_wakeups, wakeups_between};
/// The activity handle `android_main` is handed, re-exported so an application
/// needs no direct dependency on `android-activity`.
///
/// Taking it from `winit` rather than depending on the crate directly is not
/// tidiness: the two must agree on the *same* version, and a second copy in the
/// tree produces a type that looks identical and cannot be passed to
/// [`App::run_android`].
#[cfg(target_os = "android")]
pub use winit::platform::android::activity::AndroidApp;
