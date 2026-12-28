//! The iOS entry point — a frame on an iPhone.
//!
//! ```console
//! # simulator: no signing, no device, boots and installs in seconds
//! ci/mobile/ios-app.sh --sim
//!
//! # a real iPhone, plugged in and trusted. Needs a signing identity.
//! VIEWW_IOS_IDENTITY="Apple Development: you@example.com (XXXXXXXXXX)" \
//! VIEWW_IOS_PROFILE=~/Library/MobileDevice/Provisioning\ Profiles/xxx.mobileprovision \
//!   ci/mobile/ios-app.sh --device
//! ```
//!
//! # Why this is a plain binary and Android's is a cdylib
//!
//! iOS *does* call `main`. `UIApplicationMain` is started from inside it by
//! winit, so the entry point is an ordinary Rust binary and there is no
//! equivalent of `App::run_android` — [`App::run`] is already correct here.
//! Android is the odd one out: its activity loads a shared library and calls
//! `android_main` inside it, so that target has to be a `cdylib`.
//!
//! What iOS needs instead is a **bundle**: a directory with an `Info.plist`
//! beside the executable, signed for the device it is going to. `ci/mobile/ios-app.sh`
//! builds one; the interesting parts of it are commented there rather than
//! here.
//!
//! # It runs on the desktop too, deliberately
//!
//! Nothing in this file is `cfg`-gated, so `cargo clippy --all-targets` on any
//! machine type-checks it and `cargo run --example ios` opens an ordinary
//! window. An entry point that only compiles on the platform nobody is sitting
//! at is one that rots between releases.
//!
//! ```console
//! # the demo screen, on whatever you are sitting at
//! cargo run -p vieww-platform-winit --example ios --release
//! ```
//!
//! That is currently the **only** way to look at the control gallery in
//! `shared/screen.rs` without a phone, which makes it worth more than its iOS
//! name suggests.

use vieww_foundation::{Size, TargetPlatform};
use vieww_platform_winit::App;

/// A phone-shaped window, for the desktop run.
///
/// Tall rather than square: `App`'s default 800x600 is shorter than the demo
/// column, on the one screen anybody can actually check it against.
///
/// **This is a request and not a size.** Asking for 880 on a 1080p display with
/// a panel and a title bar produced a 701-tall surface — the suite's
/// `view_metrics_reached_the_tree` line is where that showed up, and it is worth
/// reading rather than skimming for exactly this reason. So nothing in the tree
/// may depend on getting the height it asked for; see the frame graph's
/// `Flexible` in `shared/screen.rs`, which is what makes that true. On a real
/// device the OS decides the window and this is ignored entirely.
const PREVIEW: Size = Size {
    width: 420.0,
    height: 880.0,
};

#[path = "shared/screen.rs"]
mod screen;

#[path = "shared/device_tests.rs"]
mod device_tests;

use device_tests::DeviceSuite;

fn main() {
    // On iOS this never returns: winit hands control to `UIApplicationMain`,
    // which owns the process until the system tears it down. On a desktop it
    // returns when the window closes, and the report is worth printing.
    //
    // Identical to the Android entry point, deliberately: the same demo, the
    // same per-frame hooks, the same frame graph, the same device suite. What
    // differs between the two platforms is below this line and nothing above
    // it — Android needs the activity handle, iOS needs a bundle, and neither
    // needs a different tree. The suite reporting the same check names on both
    // is what makes the two runs comparable at all.
    // The suite reports the CPU raster by kind of command
    // (`raster_by_kind`); set before the renderer exists, which reads it.
    std::env::set_var("VIEWW_RASTER_PROFILE", "1");
    let perf = screen::PerfLink::new();
    let stress = screen::StressLink::new();
    let suite = DeviceSuite::new();

    // **Firebase Test Lab's Game Loop collects `Documents/GameLoopResults/`.**
    // It launches the app through the `firebase-game-loop` URL scheme
    // (registered by `ci/mobile/ios-app.sh`) and uploads every file in that
    // directory when the loop ends
    // (<https://firebase.google.com/docs/test-lab/ios/run-game-loop-test>).
    // The suite runs by itself at launch, so it needs no scenario to read; the
    // report is simply also written there, on every run — outside Test Lab
    // the file is one more copy in the app's own sandbox and nothing reads it.
    // Without the `firebase-game-loop-complete://` signal (winit owns the app
    // delegate, and opening URLs from here is not wired) each loop ends at Test
    // Lab's five-minute timeout rather than early: slower, not wrong.
    #[cfg(target_os = "ios")]
    suite.when_reported(|report| {
        let Some(home) = std::env::var_os("HOME") else {
            return;
        };
        let dir = std::path::Path::new(&home)
            .join("Documents")
            .join("GameLoopResults");
        let written = std::fs::create_dir_all(&dir)
            .and_then(|()| std::fs::write(dir.join("vieww-suite.txt"), report));
        if let Err(error) = written {
            eprintln!("vieww: writing GameLoopResults failed: {error}");
        }
    });

    // **`VIEWW_GPU=1` takes the planned GPU path**, as `debug.vieww.gpu=1`
    // does on Android. iOS has no system properties a script can set, but a
    // launcher can pass environment variables
    // (`xcrun devicectl device process launch --environment-variables`), which
    // is how `ci/mobile/device-farm/run-ios.sh` runs the suite on both paths.
    let prefer_gpu = std::env::var("VIEWW_GPU").is_ok_and(|v| v == "1");
    // The platform services, as the Android example builds them: storage,
    // links, sound, and the audio session (interruptions, route changes,
    // lock-screen controls; AU-03/04), which this registers with
    // AVAudioSession at startup.
    let _services = vieww_platform_winit::services::platform();
    // The audio check (AU-03/04): `VIEWW_AUDIO=1` plays a tone and checks
    // the session on this phone; `run-ios.sh`'s audio pass reads its
    // `__VIEWW_AUDIO__` lines.
    // This example also builds on the desktop (and is linted for Android),
    // where the check does not exist, hence the cfg.
    #[cfg(target_os = "ios")]
    if std::env::var("VIEWW_AUDIO").is_ok_and(|v| v == "1") {
        vieww_platform_winit::audio_check::spawn();
    }
    let app = App::new();
    // Said either way: left alone, a phone measures both.
    let app = if prefer_gpu {
        app.prefer_gpu()
    } else {
        app.prefer_cpu()
    };
    // `VIEWW_GPU=auto` measures both rasterizers on this iPhone and keeps the
    // faster (`App::auto_rasterizer`); `VIEWW_RENDERER_RECALIBRATE=1` beside
    // it forgets an earlier answer first.
    let app = if std::env::var("VIEWW_GPU").is_ok_and(|v| v == "auto") {
        app.auto_rasterizer()
    } else {
        app
    };
    let result = app
        .title("vieww")
        .size(PREVIEW)
        .on_frame(perf.hook())
        .on_frame(stress.hook())
        .on_frame(suite.hook())
        // Reports where the button and the field ended up, so the
        // device script taps what is on screen rather than a constant
        // that only suited one phone. `after_frame`, not `on_frame`:
        // geometry does not exist until the frame has been laid out.
        .after_frame(suite.tap_targets())
        // Reports the field's value whenever it moves, so the XCUITest IME
        // leg (FW-11c) can assert what a CJK keyboard committed through
        // `UITextInput` — either here, from the unified log, or straight off
        // the accessibility tree the test already reads. Cheap when nothing
        // is typing: one signal read and a compare per frame.
        .after_frame(suite.ime_probe())
        // Raises the drawer and asks whether the screen behind it left the
        // semantics tree. **Installed here as well as on Android, and it is the
        // one hook in the suite that costs nothing to run anywhere**: it reads
        // vieww's own `SemanticsTree` and writes a signal, with no bridge, no
        // pasteboard and no platform call in it. The others are Android-only
        // because they need something the platform provides; this one is not.
        //
        // Which also means the `BlockSemantics` claim is checkable on a desktop
        // — this example is the desktop preview — rather than only on a phone.
        .before_frame(suite.modal_semantics())
        .run(|driver| {
            // `FrameDriver::set_root`, *not* `driver.elements().set_root` — see
            // the Android example for why the difference is load-bearing.
            let demo = screen::Demo::new(driver);
            perf.attach(&demo);
            stress.attach(&demo);
            let probe = suite.probe(demo.taps());
            suite.watch_drawer(demo.drawer());
            suite.watch_field(demo.field());
            // `VIEWW_SCREEN=stress` (the runner's launch environment) for the
            // heavy screen the Android phones run too.
            driver.set_root(if screen::wants_stress() {
                demo.stress_screen(TargetPlatform::IOS, probe)
            } else {
                demo.screen("A frame, on an iPhone.", TargetPlatform::IOS, probe)
            });
        });

    match result {
        Ok(report) => println!("{report}"),
        Err(error) => eprintln!("vieww failed: {error}"),
    }
}
