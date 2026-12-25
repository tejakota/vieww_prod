//! A real `ControlFlow::Wait` loop, in a real window, asserted on.
//!
//! ```console
//! cargo test -p vieww-platform-winit --test wait_loop -- --nocapture
//! ```
//!
//! # Why this file exists
//!
//! `docs/PRODUCTION-GAPS.md` §6 argues that this is the highest-leverage
//! testing work in the repository, and the evidence it gives is hard to argue
//! with: **one real window found three bugs that 1,066 tests could not reach.**
//! Every one of them lived in the seam between winit's event delivery and this
//! crate's frame scheduling — a seam that has no representation in a harness,
//! because a harness *is* the thing being replaced.
//!
//! Three claims in this crate are, as of this file, comments rather than tests:
//!
//! * `windows.rs`: "An idle vieww application sleeps in `ControlFlow::Wait` and
//!   costs no CPU."
//! * `app.rs`, at the `set_control_flow` decision: that `Poll` is entered only
//!   while something is drawing, and the loop returns to `Wait` after.
//! * `stats.rs`, on `worst_interval`: that idle time is excluded, because
//!   counting it made an untouched 216-second session report a worst frame of
//!   1979.50ms.
//!
//! All three are about what the loop does when *nothing happens*, which is
//! precisely what no unit test can stage. `window_to_gesture.rs`, the closest
//! existing test, says so in its own header: it drives the whole bridge "with no
//! window, because everything that needed one has already been separated out".
//! What is left over is what is here.
//!
//! # It needs a display, and says so rather than lying
//!
//! There is no display in most CI containers and none in the sandbox this was
//! written in. Every scenario below gates on **both**
//! [`vieww_hardware::Capability::Display`] and
//! [`vieww_hardware::Capability::Gpu`], and returns early with a printed reason.
//!
//! Both, because a display alone is not enough and that is not obvious: under
//! Xvfb the window opens and the event loop runs, and then `App::run` returns
//! `Gpu(NoAdapter)` — there is a screen but nothing that can draw to it. The
//! adapter probe asks the same question the renderer's own Vulkan device
//! creation does — a working `VK_KHR_surface`/`VK_KHR_swapchain`-capable
//! physical device — so the gate and the renderer cannot disagree about what
//! counts as a GPU.
//!
//! **A test that always skips is indistinguishable from a test that passes**,
//! which is the failure mode that made these three claims comments for as long
//! as they were. The counter-measure is not in this file: set
//! `VIEWW_REQUIRE_HARDWARE=display` and a missing display becomes a panic
//! instead of a skip. A machine that is *supposed* to have a display — a
//! developer's laptop, a CI job with Xvfb — should set it, and then this file
//! cannot quietly stop testing anything.
//!
//! ```console
//! VIEWW_REQUIRE_HARDWARE=display,gpu cargo test -p vieww-platform-winit --test wait_loop
//! ```
//!
//! # Why this is not a `#[test]`
//!
//! It cannot be. Rust's test harness runs every `#[test]` on a spawned thread,
//! and winit refuses to build an event loop off the main thread on Linux:
//!
//! ```text
//! Initializing the event loop outside of the main thread is a significant
//! cross-platform compatibility hazard.
//! ```
//!
//! That refusal is correct — on macOS it is not a hazard but a hard platform
//! rule — and it is the structural reason this file did not exist before. A
//! `#[test]` **cannot** open a window, so any test that wanted one had to
//! settle for a harness, which is exactly how the three claims above came to be
//! comments. `harness = false` in `Cargo.toml` is what buys the main thread
//! back; the escape hatches winit offers instead (`EventLoopBuilderExtX11::
//! any_thread`) were deliberately not used, because a test that runs the loop
//! somewhere the shipped code never runs it is testing a different program.
//!
//! # And why each scenario is its own process
//!
//! One `EventLoop` per process is all several platforms allow, and `App::run`
//! consumes the app and returns only when the last window closes. Running the
//! three scenarios in sequence in one process would therefore test the second
//! and third under a condition — a loop already built and torn down — that no
//! application is ever in.
//!
//! So the binary re-executes *itself*, once per scenario, with the scenario's
//! name as its argument. Each child gets a clean process, a real main thread and
//! one event loop; the parent runs them in order and reports. The cost is three
//! process spawns and the benefit is that each scenario sees the same world a
//! real application sees on startup.
//!
//! # Every scenario judges itself from inside `on_frame`, and exits
//!
//! Not the shape anyone would choose first, and the reason is a finding rather
//! than a preference. Three attempts failed in three different ways, each of
//! which is a fact about the framework worth writing down:
//!
//! 1. **Closing from `after_frame` cannot work for an idle tree.** That hook
//!    runs after a *presented* frame, and an unchanging tree damages nothing, so
//!    the woken frame is built and never presented. Correct damage tracking, and
//!    it makes the hook unreachable for exactly the tree these scenarios need.
//! 2. **`on_frame` does run** — the wake produces a frame and the hook sees it.
//! 3. **`Windows::close(WindowKey::PRIMARY)` from inside a frame does not end an
//!    idle loop.** `service_requests` is called from `about_to_wait`, so the
//!    close is queued and serviced on the *next* turn — and an idle loop has no
//!    next turn. A second `Waker::wake` afterwards did not produce one either.
//!    This is left as a finding rather than worked around silently; see
//!    `NEXT.md`.
//!
//! What is left is to assert inside `on_frame`, where
//! [`FrameLog::report`](vieww_platform_winit::FrameLog::report) gives the same
//! statistics `App::run` would have returned, and to exit the process on
//! success. A failing assertion panics and the child's non-zero status is what
//! the parent reports. `App::run` therefore never returns in a passing scenario,
//! which is exactly what item 3 above says would happen anyway.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::Duration;

use vieww_foundation::task::FrameWaker;
use vieww_foundation::Color;
use vieww_platform_winit::App;
use vieww_render::{WindowKey, Windows};
use vieww_widget::prelude::*;

/// How long an idle test sits still before deciding the loop is asleep.
///
/// Long enough that a `Poll` loop at any plausible refresh rate would have
/// produced dozens of frames — at 60Hz this is about 36 — and short enough that
/// a person runs the suite anyway. The assertions below are all of the form
/// "many fewer than a spinning loop would have made", never an exact count,
/// because the exact count is a property of the compositor.
const IDLE: Duration = Duration::from_millis(600);

/// The ceiling for a whole test, after which it fails rather than hangs.
///
/// A wait-loop bug's most likely symptom is *not waking up*, and a test whose
/// failure mode is an un-killed process wedges CI instead of reporting. Every
/// test below arms this before it opens a window.
const DEADLINE: Duration = Duration::from_secs(20);

/// A tree that never changes and never animates.
///
/// The point of every test here is what the loop does when the application is
/// giving it nothing to do, so the application has to genuinely give it nothing
/// — no signal, no animation, no timer. A `ColoredBox` is the smallest thing
/// that still produces a real scene with real pixels.
#[derive(Debug)]
struct Still;

impl Widget for Still {
    fn debug_name(&self) -> &'static str {
        "Still"
    }

    fn kind(&self) -> WidgetKind<'_> {
        WidgetKind::Composed
    }

    fn build(&self, _ctx: &BuildContext) -> WidgetNode {
        ColoredBox::new(Color::BLUE).into()
    }
}

vieww_widget::widget_node_from!(Still);

/// Fail the whole process if a test outlives [`DEADLINE`].
///
/// A watchdog thread rather than a timeout inside the loop, because the bug it
/// guards against is the loop not running: anything scheduled *by* the loop is
/// unreachable in exactly the case worth catching. `std::process::abort` rather
/// than `panic!` for the same reason — a panic on a watchdog thread does not
/// stop an event loop blocked in the compositor.
/// Print progress when `VIEWW_WAIT_LOOP_TRACE` is set.
///
/// A scenario that hangs here hangs *inside a real event loop on a real
/// compositor*, where a debugger is awkward and a stack trace says only that
/// the process is blocked in the platform. The trace is the cheapest tool that
/// works, and it is left in because the next person to touch this file will
/// need it for the same reason this one did.
/// Pure-blue pixels on the X display, via ImageMagick's `import`; `None`
/// when the tool is missing (the scenario then says it did not look).
fn blue_pixels_on_screen() -> Option<usize> {
    let out = std::process::Command::new("import")
        .args(["-window", "root", "-depth", "8", "rgb:-"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    Some(
        out.stdout
            .as_chunks::<3>()
            .0
            .iter()
            .filter(|p| p[0] < 8 && p[1] < 8 && p[2] > 247)
            .count(),
    )
}

fn trace(what: &str) {
    if std::env::var_os("VIEWW_WAIT_LOOP_TRACE").is_some() {
        eprintln!("wait_loop trace: {what}");
    }
}

fn arm_deadline(what: &'static str) {
    std::thread::spawn(move || {
        std::thread::sleep(DEADLINE);
        eprintln!("wait_loop: {what} did not finish within {DEADLINE:?}; aborting");
        std::process::abort();
    });
}

/// Nanoseconds this process has spent on a CPU, if the platform will say.
///
/// **The frame count is not the measurement, and finding that out cost a
/// mutation test.** The claim in `windows.rs` is that an idle application
/// "costs no CPU" — and a loop wrongly left in `ControlFlow::Poll` with nothing
/// to draw still produces no frames. It spins in `about_to_wait`, decides there
/// is nothing to do, and goes round again, for ever, at 100% of a core. Counting
/// frames sees that as a perfectly quiet application. Forcing the loop into
/// `Poll` and watching the frame-count assertion pass is what proved the
/// assertion was decorative.
///
/// `/proc/self/schedstat`'s first field is time on the CPU in **nanoseconds**,
/// which needs no clock-tick conversion and no `libc` dependency for a crate
/// that is a test. Linux only, and the fallback is `None` rather than a guess —
/// on a platform that will not answer, the scenario says so and asserts what it
/// still can, which is honest in a way that a fabricated zero would not be.
fn cpu_nanos() -> Option<u64> {
    let raw = std::fs::read_to_string("/proc/self/schedstat").ok()?;
    raw.split_whitespace().next()?.parse().ok()
}

/// Assert, and end the process if the scenario is satisfied.
///
/// `std::process::exit` rather than returning, because there is no way back out
/// of `App::run` for an idle loop — see the module docs. A scenario that
/// reaches here has already made its assertions, so exiting zero is the honest
/// report; a scenario that fails panics on the way and never arrives.
fn pass(what: &str) -> ! {
    trace(&format!("pass: {what}"));
    std::process::exit(0)
}

/// An idle application stops producing frames.
///
/// The `windows.rs` claim, made checkable: after the first frames have settled
/// the loop reaches `ControlFlow::Wait` and nothing further is drawn, however
/// long it is left alone.
///
/// Asserted as a *bound* rather than an equality. The startup sequence is
/// allowed several frames — the surface is configured, the window is mapped, a
/// compositor may deliver a resize or a scale change — and pinning an exact
/// count would make this a record of one compositor's behaviour. What
/// distinguishes sleeping from spinning is orders of magnitude, not one frame: a
/// `Poll` loop over [`IDLE`] at 60Hz draws about 36 frames and at 120Hz about
/// 72, so a ceiling of 10 separates the two cases with room to spare and no
/// tuning.
fn an_idle_application_stops_drawing_rather_than_spinning() {
    vieww_hardware::skip_without!(display, gpu);
    arm_deadline("an_idle_application_stops_drawing_rather_than_spinning");

    let app = App::new().title("vieww wait-loop: idle");

    // The wake is what ends the idle period, and it has to arrive from off the
    // UI thread because that is the only place anything can arrive from while
    // the loop is asleep. It is also, conveniently, the mechanism the next
    // scenario is about.
    let waker = app.waker();
    let elapsed = Arc::new(AtomicU32::new(0));
    std::thread::spawn({
        let elapsed = Arc::clone(&elapsed);
        move || {
            std::thread::sleep(IDLE);
            elapsed.store(1, Ordering::SeqCst);
            trace("waking");
            waker.wake();
        }
    });

    let frames = Rc::new(Cell::new(0u32));
    let at_idle_start = Rc::new(Cell::new(0u32));
    let cpu_at_idle_start = Rc::new(Cell::new(None::<u64>));

    let result = app
        .on_frame({
            let frames = Rc::clone(&frames);
            let at_idle_start = Rc::clone(&at_idle_start);
            let cpu_at_idle_start = Rc::clone(&cpu_at_idle_start);
            let elapsed = Arc::clone(&elapsed);
            move |_log| {
                frames.set(frames.get() + 1);
                trace(&format!("frame {}", frames.get()));

                if elapsed.load(Ordering::SeqCst) == 0 {
                    // Still inside the idle window. Each frame here is one the
                    // loop should not have drawn, and the CPU reading taken with
                    // it is the baseline — both are overwritten every time, so
                    // what survives is the state the loop settled into.
                    at_idle_start.set(frames.get());
                    cpu_at_idle_start.set(cpu_nanos());
                    return;
                }

                // The wake landed. One frame is subtracted because the wake
                // itself drew that one, and it is this scenario's doing rather
                // than the loop spinning.
                let drawn = frames
                    .get()
                    .saturating_sub(at_idle_start.get())
                    .saturating_sub(1);
                assert!(
                    drawn <= 10,
                    "{drawn} frames across {IDLE:?} of an unchanging tree — the \
                     loop is drawing while nothing has changed."
                );

                // **This is the assertion that bites.** A `Poll` loop with
                // nothing to draw is invisible to the frame count and obvious
                // here: it spends the whole idle period on a CPU. A sleeping
                // loop spends approximately none of it, so a tenth of the
                // period is a threshold with two orders of magnitude of room
                // rather than a tuned constant.
                match (cpu_at_idle_start.get(), cpu_nanos()) {
                    (Some(before), Some(now)) => {
                        let spent = Duration::from_nanos(now.saturating_sub(before));
                        let ceiling = IDLE / 10;
                        trace(&format!("cpu during idle: {spent:?} (ceiling {ceiling:?})"));
                        assert!(
                            spent < ceiling,
                            "{spent:?} of CPU across {IDLE:?} of an idle \
                             application — the loop is spinning rather than \
                             sleeping. `windows.rs` claims an idle window costs \
                             no CPU; this is what that claim means."
                        );
                    }
                    _ => trace("no /proc/self/schedstat; the CPU claim is unchecked here"),
                }
                pass("idle");
            }
        })
        .run(|driver| driver.set_root(Still));

    // Only reachable if the loop ended without the wake ever landing, which
    // means the application exited on its own — there is nothing to assert
    // about sleeping, so say that rather than passing quietly.
    panic!("the loop ended before the idle period was over: {result:?}");
}

/// Waking a sleeping loop produces a frame.
///
/// The idle scenario cannot distinguish "correctly asleep" from "wedged and
/// unable to wake", and a framework that fails the second way fails silently and
/// completely: the screen simply stops responding. This is the test that tells
/// them apart.
///
/// [`App::waker`] is the mechanism precisely because it arrives from **off** the
/// UI thread. Its whole reason for existing, per its own docs, is that work
/// finishing on a worker thread must cause a frame rather than sitting in its
/// channel "until the user touches it" — so a wake that crosses the thread
/// boundary is the case worth proving, not a redraw asked for from inside a hook
/// the loop was already running.
///
/// # The waking contract, updated for the poll
///
/// A wake that **carries a delivery** — `wake()` was called, which is what a
/// task's completion and a finished font scan both do — costs exactly one
/// frame, never a frame rate: the frame is where `poll_states` collects the
/// value, so the loop cannot ask the tree whether the delivery was its own
/// without running it. A wake that carries nothing (this crate no longer
/// sends one, but the loop must not assume that) draws no frame at all when
/// the window is clean — `vieww_render::wake_owes_frame` is that decision,
/// and its harness tests pin the clean-tree skip, the due deadline and the
/// pending rebuild. This scenario pins the delivered half on a real loop:
/// the frame after the wake must exist, and the loop must settle afterwards.
fn a_waker_brings_a_sleeping_loop_back_and_it_settles_again() {
    vieww_hardware::skip_without!(display, gpu);
    arm_deadline("a_waker_brings_a_sleeping_loop_back_and_it_settles_again");

    let app = App::new().title("vieww wait-loop: wake");
    let waker = app.waker();
    let woke = Arc::new(AtomicU32::new(0));

    // Sleeping first is the point: a wake delivered while the loop is still
    // starting up proves nothing, because the loop was going to draw anyway.
    std::thread::spawn({
        let woke = Arc::clone(&woke);
        move || {
            std::thread::sleep(IDLE);
            woke.store(1, Ordering::SeqCst);
            trace("waking");
            waker.wake();
        }
    });

    let frames = Rc::new(Cell::new(0u32));
    let before_wake = Rc::new(Cell::new(0u32));

    let result = app
        .on_frame({
            let frames = Rc::clone(&frames);
            let before_wake = Rc::clone(&before_wake);
            let woke = Arc::clone(&woke);
            move |log| {
                frames.set(frames.get() + 1);
                trace(&format!("frame {}", frames.get()));

                if woke.load(Ordering::SeqCst) == 0 {
                    before_wake.set(frames.get());
                    return;
                }

                assert!(
                    frames.get() > before_wake.get(),
                    "the loop drew {} frames before the wake and {} after — a \
                     `Waker` from another thread did not produce a frame, which \
                     is the failure mode where an application stops responding \
                     to finished background work",
                    before_wake.get(),
                    frames.get()
                );

                // A wake must cost a frame, not a frame *rate*. If waking
                // flipped the loop into `Poll` and left it there, the total is
                // where it shows up — the whole session is one startup plus one
                // wake.
                let report = log.report();
                assert!(
                    report.frames <= 12,
                    "{} frames for one wake — the loop did not return to `Wait`",
                    report.frames
                );
                pass("wake");
            }
        })
        .run(|driver| driver.set_root(Still));

    panic!("the loop ended before the wake landed: {result:?}");
}

/// Idle time is not reported as a slow frame.
///
/// The `stats.rs` claim. An untouched 216-second session once reported a worst
/// frame of 1979.50ms, and the run that verified the layout-write fix reported
/// 48302.83ms — numbers that say the framework is broken when what happened is
/// that it was doing nothing, correctly and at no cost. `Frame::continuous` is
/// the distinction and the loop is what draws it, so the loop is where it has to
/// be checked.
///
/// This scenario is the reason the file is worth its weight: the accounting it
/// checks is *only* wrong in the presence of real idle time, and real idle time
/// is exactly what a harness fabricates rather than experiences.
fn idle_time_is_not_counted_as_the_worst_frame() {
    vieww_hardware::skip_without!(display, gpu);
    arm_deadline("idle_time_is_not_counted_as_the_worst_frame");

    let app = App::new().title("vieww wait-loop: accounting");
    let waker = app.waker();
    let elapsed = Arc::new(AtomicU32::new(0));
    std::thread::spawn({
        let elapsed = Arc::clone(&elapsed);
        move || {
            std::thread::sleep(IDLE);
            elapsed.store(1, Ordering::SeqCst);
            trace("waking");
            waker.wake();
        }
    });

    let result = app
        .on_frame({
            let elapsed = Arc::clone(&elapsed);
            move |log| {
                trace("frame");
                if elapsed.load(Ordering::SeqCst) == 0 {
                    return;
                }

                // The frame this hook is in has not been recorded yet, so the
                // report describes the session up to the sleep — which is the
                // session this scenario is about.
                let report = log.report();
                trace(&format!("{report:?}"));

                // If the idle period leaked into the interval statistics it
                // lands here, and it lands *enormous*: hundreds of milliseconds
                // against a budget of about sixteen.
                assert!(
                    report.worst_interval < IDLE / 2,
                    "worst interval {:?} over a session that was idle for \
                     {IDLE:?} — idle time is being reported as a slow frame, \
                     which is the 1979.50ms bug",
                    report.worst_interval
                );

                // And the honest-answer clause of the same doc: a session with
                // no continuous intervals reports zero rather than inventing a
                // median.
                if report.continuous_intervals == 0 {
                    assert_eq!(
                        report.worst_interval,
                        Duration::ZERO,
                        "no continuous intervals, so there is nothing to report \
                         — but a non-zero worst interval was reported anyway"
                    );
                }
                pass("accounting");
            }
        })
        .run(|driver| driver.set_root(Still));

    panic!("the loop ended before the idle period was over: {result:?}");
}

/// An application can close its own last window, and gets its report back.
///
/// The regression test for the two defects this file found on the day it was
/// written, both of which needed a real window and neither of which any of the
/// 2,057 other tests could reach.
///
/// **The close.** `Windows::close` from a background task queues the close and
/// wakes the loop; `service_requests` destroyed the window and never asked
/// whether it was the last one, because that rule lived inline in the
/// `WindowEvent::CloseRequested` arm — the path where the *user* clicks the
/// button. So an application that closed itself — a sync finishing, a sign-out
/// — destroyed its window and kept running, invisible, for ever. Without this
/// scenario the assertion is a hang, which is why it arms a watchdog.
///
/// **The report.** Fixing the first exposed the second: `App::run` answered
/// `frames: 0` for a session that had visibly drawn, because `primary()` is
/// `None` once the window is destroyed and the fallback invents an empty
/// report. That hole was not specific to the programmatic close — it swallowed
/// the measurement of *every* application that closed normally, and had done so
/// for longer. `frames >= 1` is the assertion, and it fails against either bug.
fn an_application_can_close_its_own_window_and_still_gets_its_report() {
    vieww_hardware::skip_without!(display, gpu);
    arm_deadline("an_application_can_close_its_own_window_and_still_gets_its_report");

    let app = App::new().title("vieww wait-loop: self-close");
    let windows = app.windows();
    let waker = app.waker();
    let elapsed = Arc::new(AtomicU32::new(0));

    // From off the UI thread and after the loop has settled, which is the case
    // that was broken: a close asked for while the loop is already busy would
    // have been serviced by the next turn it was going to take anyway.
    std::thread::spawn({
        let elapsed = Arc::clone(&elapsed);
        move || {
            std::thread::sleep(IDLE);
            elapsed.store(1, Ordering::SeqCst);
            trace("waking");
            waker.wake();
        }
    });

    let asked = Rc::new(Cell::new(false));
    let report = app
        .on_frame({
            let elapsed = Arc::clone(&elapsed);
            let asked = Rc::clone(&asked);
            move |_log| {
                trace("frame");
                if elapsed.load(Ordering::SeqCst) == 1 && !asked.get() {
                    asked.set(true);
                    trace("closing");
                    let _ = Windows::close(&*windows, WindowKey::PRIMARY);
                }
            }
        })
        .run(|driver| driver.set_root(Still))
        // Reaching this line at all is the first assertion. Before the fix the
        // loop ran on with no window and the watchdog aborted the process.
        .expect("the application closed its own window; that is not a failure");

    assert!(
        asked.get(),
        "the close was never asked for, so nothing was tested"
    );
    trace(&format!("run returned: {report:?}"));

    assert!(
        report.frames >= 1,
        "the session drew and the report says {} frames — the measurement was \
         discarded when the window was destroyed, which is what happens to \
         every application that closes normally",
        report.frames
    );
    assert!(
        report.rasterised > 0,
        "a report with no rasterised pixels for a session that presented a \
         frame is the invented empty report, not a measurement"
    );
    pass("self-close");
}

/// A GPU-planned frame presents to a real window.
///
/// The worklist's §2.6 ask (closed 2026-10-09; see `TRACKER.md`), made
/// checkable: the GPU rasterizer could execute
/// a whole frame and the swapchain could present pixels, and nothing
/// connected them — the swapchain was presenting the CPU rasterizer's buffer
/// whatever the GPU could do. [`App::prefer_gpu`] routes frames through
/// `NativeRenderer::present_planned`, and this scenario asserts, from the
/// frame log of a *running window on a real compositor*, that frames were
/// drawn by the GPU: `gpu_frames` counts them, and it is zero for every
/// application that never asked.
///
/// The assertion is `>= 1` and not "all of them", deliberately: a frame the
/// planner cannot express falls back to the CPU per frame, and how many did
/// is a property of the scene, not of the plumbing. The claim being tested
/// is that the join exists and works, which one drawn frame proves and zero
/// refutes.
fn a_gpu_planned_frame_presents_to_a_real_window() {
    vieww_hardware::skip_without!(display, gpu);
    arm_deadline("a_gpu_planned_frame_presents_to_a_real_window");

    let app = App::new().title("vieww wait-loop: gpu frame").prefer_gpu();
    let windows = app.windows();
    let waker = app.waker();
    let elapsed = Arc::new(AtomicU32::new(0));

    // As in the self-close scenario: close from off the UI thread, after the
    // loop has settled, so the run is finite and returns its report.
    let on_screen = Arc::new(std::sync::Mutex::new(None::<usize>));
    std::thread::spawn({
        let elapsed = Arc::clone(&elapsed);
        let on_screen = Arc::clone(&on_screen);
        move || {
            std::thread::sleep(IDLE);
            // What the X server is actually showing, while the window is up:
            // the only evidence that the GPU's frame — not a readback of it —
            // reached the screen with the right colours.
            *on_screen.lock().unwrap() = blue_pixels_on_screen();
            elapsed.store(1, Ordering::SeqCst);
            trace("waking");
            waker.wake();
        }
    });

    let asked = Rc::new(Cell::new(false));
    let report = app
        .on_frame({
            let elapsed = Arc::clone(&elapsed);
            let asked = Rc::clone(&asked);
            move |_log| {
                trace("frame");
                if elapsed.load(Ordering::SeqCst) == 1 && !asked.get() {
                    asked.set(true);
                    trace("closing");
                    let _ = Windows::close(&*windows, WindowKey::PRIMARY);
                }
            }
        })
        .run(|driver| driver.set_root(Still))
        .expect("the window opened, drew, and closed; that is not a failure");

    assert!(
        asked.get(),
        "the close was never asked for, so nothing was tested"
    );

    assert!(
        report.frames >= 1,
        "a session that visibly drew reports {} frames",
        report.frames
    );
    assert!(
        report.gpu_frames >= 1,
        "prefer_gpu was set and the GPU drew {} of {} frames — the join \
         between SceneRenderer and the swapchain did not run, and this \
         scenario is the only thing that checks it on a real window",
        report.gpu_frames,
        report.frames
    );
    match *on_screen.lock().unwrap() {
        // `Still` is a window-filling blue box. A dropped frame reads black,
        // a swapped channel order reads red; both leave no blue at all.
        Some(blue) => assert!(
            blue >= 10_000,
            "the window should be showing pure blue; the screen has {blue} blue pixels"
        ),
        None => eprintln!("wait_loop: no `import` (ImageMagick) — screen contents not checked"),
    }

    // The background is opaque and lavapipe/SwiftShader blit RGBA16F into
    // a UNORM swapchain, so every GPU frame here must have skipped the
    // readback: presented straight from the GPU's own render target.
    assert_eq!(
        report.gpu_direct_frames, report.gpu_frames,
        "{} of {} GPU frames went straight to the swapchain image",
        report.gpu_direct_frames, report.gpu_frames
    );
    pass("gpu frame");
}

/// A window that is all blue but for a small square in its corner, which
/// alternates red and green with `phase`.
#[derive(Debug)]
struct Blinker {
    phase: vieww_element::Signal<u32>,
}

impl Widget for Blinker {
    fn debug_name(&self) -> &'static str {
        "Blinker"
    }

    fn kind(&self) -> WidgetKind<'_> {
        WidgetKind::Composed
    }

    fn build(&self, _ctx: &BuildContext) -> WidgetNode {
        let square = if self.phase.get().is_multiple_of(2) {
            Color::RED
        } else {
            Color::GREEN
        };
        ColoredBox::new(Color::BLUE)
            .child(
                Align::new(Alignment::TOP_LEFT)
                    .child(SizedBox::square(24.0).child(ColoredBox::new(square))),
            )
            .into()
    }
}

vieww_widget::widget_node_from!(Blinker);

/// How many frames the blinking square is changed for.
const BLINKS: u32 = 40;

/// A GPU frame redraws only what changed — in a running window, through the
/// whole loop: driver damage, `present_planned`, `SceneRenderer`.
///
/// Until 2026-10-20 the GPU path repainted every pixel of every frame,
/// whatever the damage said (Device Farm run 39402544760: the LG Stylo 5's
/// GPU frame was 32 ms of fill for 8.6% of the screen changing). The frame
/// log counts the pixels each frame actually rasterised, and a GPU frame now
/// reports what it redrew; here a 24-pixel square changes forty times on an
/// otherwise still window, so all but the first frame should be a sliver of
/// the surface. `vieww-hal`'s `vulkan_damage` suite is the proof that what
/// was redrawn is the right picture; this is the proof that the app uses it.
///
/// The parent runs this scenario with `VIEWW_GPU_DIRECT=0`, so the blit
/// route — the one that carries damage — is what is measured. The direct
/// route (a depth-0 opaque frame straight into the swapchain image) redraws
/// in full by design, so on a surface that accepts colour attachments it
/// would turn every frame here into a whole-surface repaint without anything
/// being wrong; `main`'s spawn loop has the whole story.
fn a_gpu_frame_redraws_only_what_changed() {
    vieww_hardware::skip_without!(display, gpu);
    arm_deadline("a_gpu_frame_redraws_only_what_changed");

    let app = App::new().title("vieww wait-loop: gpu damage").prefer_gpu();
    let windows = app.windows();
    let waker = Arc::new(app.waker());
    let phase: Rc<std::cell::RefCell<Option<vieww_element::Signal<u32>>>> = Rc::default();
    let blinks = Rc::new(Cell::new(0u32));
    let done = Rc::new(Cell::new(false));
    let on_screen = Rc::new(Cell::new(None::<usize>));

    let report = app
        .before_frame({
            let phase = Rc::clone(&phase);
            let blinks = Rc::clone(&blinks);
            move |_driver| {
                if let Some(phase) = &*phase.borrow() {
                    if blinks.get() < BLINKS {
                        blinks.set(blinks.get() + 1);
                        phase.set(blinks.get());
                    }
                }
            }
        })
        .after_frame({
            // Keep frames coming until the closing frame has run: a still
            // tree would otherwise put the loop to sleep with the close
            // never asked for.
            let waker = Arc::clone(&waker);
            let done = Rc::clone(&done);
            move |_driver| {
                if !done.get() {
                    waker.wake();
                }
            }
        })
        .on_frame({
            let blinks = Rc::clone(&blinks);
            let done = Rc::clone(&done);
            let on_screen = Rc::clone(&on_screen);
            let waker = Arc::clone(&waker);
            move |_log| {
                trace("frame");
                if blinks.get() >= BLINKS && !done.get() {
                    done.set(true);
                    on_screen.set(blue_pixels_on_screen());
                    trace("closing");
                    let _ = Windows::close(&*windows, WindowKey::PRIMARY);
                    waker.wake();
                }
            }
        })
        .run({
            let phase = Rc::clone(&phase);
            move |driver| {
                let signal = driver.elements().runtime().signal(0_u32);
                *phase.borrow_mut() = Some(signal.clone());
                driver.set_root(Blinker { phase: signal });
            }
        })
        .expect("the window opened, blinked, and closed; that is not a failure");

    assert!(
        done.get(),
        "the square never finished blinking, so nothing was tested"
    );
    assert!(
        report.gpu_frames >= u64::from(BLINKS) / 2,
        "prefer_gpu was set and the GPU drew {} of {} frames",
        report.gpu_frames,
        report.frames
    );
    #[expect(clippy::cast_precision_loss, reason = "pixel counts, for a ratio")]
    let repaints_per_frame =
        report.rasterised as f64 / (report.surface_pixels as f64 * report.frames as f64);
    trace(&format!(
        "{} frames ({} on the GPU), {:.4} full repaints per frame, {} frame(s) a whole surface",
        report.frames, report.gpu_frames, repaints_per_frame, report.full_repaint_frames
    ));
    // The first frame, and the resize a new window gets, are whole; the
    // blinking frames must not be.
    assert!(
        report.full_repaint_frames <= 3,
        "{} of {} frames repainted the whole surface while only a square changed",
        report.full_repaint_frames,
        report.frames
    );
    assert!(
        repaints_per_frame < 0.25,
        "a 24-pixel square changed and each frame redrew {repaints_per_frame:.3} of the \
         surface: the GPU is still repainting whole frames ({} of {} frames on the GPU)",
        report.gpu_frames,
        report.frames
    );
    match on_screen.get() {
        // Everything but the square is blue: a frame that redrew only its
        // damage over a target holding nothing reads black around it.
        Some(blue) => assert!(
            blue >= 10_000,
            "the window should be blue around the square; the screen has {blue} blue pixels"
        ),
        None => eprintln!("wait_loop: no `import` (ImageMagick) — screen contents not checked"),
    }
    pass("gpu damage");
}

// A former scenario here, `two_windows_share_one_gpu_device`, counted
// `vieww_paint::gpu::GpuContext`'s shared-device bookkeeping across two
// windows. That type is gone with vello — the new Vulkan backend
// (`vieww_platform_winit::native`) builds every window its own
// `vieww_hal::vulkan::VulkanDevice` with no shared-instance equivalent yet;
// see that module's own doc comment. Re-add a scenario here once device
// sharing exists to measure.

/// How many lines of a failed scenario's trace to print.
const TRACE_TAIL: usize = 80;

/// A frame whose whole surface changes, so every GPU frame is a full redraw.
#[derive(Debug)]
struct Flasher {
    phase: vieww_element::Signal<u32>,
}

/// The colour [`Flasher`] fills the window with at `phase`.
fn flasher_colour(phase: u32) -> Color {
    if phase.is_multiple_of(2) {
        Color::rgba(255, 0, 255, 255)
    } else {
        Color::rgba(0, 255, 255, 255)
    }
}

impl Widget for Flasher {
    fn debug_name(&self) -> &'static str {
        "Flasher"
    }

    fn kind(&self) -> WidgetKind<'_> {
        WidgetKind::Composed
    }

    fn build(&self, _ctx: &BuildContext) -> WidgetNode {
        ColoredBox::new(flasher_colour(self.phase.get())).into()
    }
}

vieww_widget::widget_node_from!(Flasher);

/// Frames [`measure_gpu_overlap`] draws; the medians come from all of them.
const OVERLAP_FRAMES: u32 = 90;

/// CPU work each frame does before its build: the application's share that
/// the GPU's work on the previous frame can hide behind.
const OVERLAP_CPU_WORK: Duration = Duration::from_millis(6);

/// One run for [`the_app_builds_the_next_frame_while_the_gpu_draws_this_one`],
/// under whatever `VIEWW_GPU_OVERLAP` its parent set: every frame spins the
/// CPU for [`OVERLAP_CPU_WORK`] before its build and changes the whole window,
/// and the run prints its median GPU wait and frame work, its GPU frame count,
/// and whether the last frame's colour is what is on the screen.
fn measure_gpu_overlap() {
    vieww_hardware::skip_without!(display, gpu);
    arm_deadline("measure_gpu_overlap");

    let app = App::new()
        .title("vieww wait-loop: gpu overlap")
        .prefer_gpu();
    let windows = app.windows();
    let waker = Arc::new(app.waker());
    let phase: Rc<std::cell::RefCell<Option<vieww_element::Signal<u32>>>> = Rc::default();
    let frames = Rc::new(Cell::new(0u32));
    let done = Rc::new(Cell::new(false));

    let report = app
        .before_frame({
            let phase = Rc::clone(&phase);
            let frames = Rc::clone(&frames);
            move |_driver| {
                if let Some(phase) = &*phase.borrow() {
                    if frames.get() < OVERLAP_FRAMES {
                        frames.set(frames.get() + 1);
                        phase.set(frames.get());
                        let spin = std::time::Instant::now();
                        while spin.elapsed() < OVERLAP_CPU_WORK {
                            std::hint::spin_loop();
                        }
                    }
                }
            }
        })
        .after_frame({
            let waker = Arc::clone(&waker);
            let done = Rc::clone(&done);
            move |_driver| {
                if !done.get() {
                    waker.wake();
                }
            }
        })
        .on_frame({
            let frames = Rc::clone(&frames);
            let done = Rc::clone(&done);
            let waker = Arc::clone(&waker);
            move |log| {
                if frames.get() >= OVERLAP_FRAMES && !done.get() {
                    done.set(true);
                    let stages = log.stage_medians();
                    // The last frame is presented by now; give the X server a
                    // moment to have composed it before reading the screen.
                    std::thread::sleep(Duration::from_millis(200));
                    let want = flasher_colour(OVERLAP_FRAMES);
                    let matching = screen_pixels_matching(want);
                    println!(
                        "OVERLAP gpu_wait_us={} acquire_us={} present_us={} plan_us={} record_us={} gpu_time_us={} work_us={} gpu_frames={} frames={} last_colour_pixels={}",
                        stages.gpu.wait.as_micros(),
                        stages.acquire.as_micros(),
                        stages.present.as_micros(),
                        stages.plan.as_micros(),
                        stages.gpu.record.as_micros(),
                        stages.gpu_passes.map_or(0, |p| p.total().as_micros()),
                        log.report().median_work.as_micros(),
                        log.report().gpu_frames,
                        log.report().frames,
                        matching.map_or_else(|| "unknown".to_owned(), |n| n.to_string()),
                    );
                    let _ = Windows::close(&*windows, WindowKey::PRIMARY);
                    waker.wake();
                }
            }
        })
        .run({
            let phase = Rc::clone(&phase);
            move |driver| {
                let signal = driver.elements().runtime().signal(0_u32);
                *phase.borrow_mut() = Some(signal.clone());
                driver.set_root(Flasher { phase: signal });
            }
        });
    report.expect("the window opened, flashed, and closed");
}

/// Pixels of the root window exactly `colour`, from ImageMagick's `import`.
fn screen_pixels_matching(colour: Color) -> Option<usize> {
    let out = std::process::Command::new("import")
        .args(["-window", "root", "-depth", "8", "rgb:-"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let near = |a: u8, b: u8| a.abs_diff(b) <= 4;
    Some(
        out.stdout
            .as_chunks::<3>()
            .0
            .iter()
            .filter(|p| near(p[0], colour.r) && near(p[1], colour.g) && near(p[2], colour.b))
            .count(),
    )
}

/// One run of [`measure_gpu_overlap`] in its own process with
/// `VIEWW_GPU_OVERLAP` set to `overlap`: `(fence wait, present, GPU frames,
/// frames, last-colour pixels)`, medians for the first two. Its own process because the switch is read
/// once per process.
fn overlap_run(overlap: &str) -> (Duration, Duration, u64, u64, Option<usize>) {
    let binary = std::env::current_exe().expect("a test binary knows its own path");
    let output = std::process::Command::new(&binary)
        .arg("gpu_overlap_measure")
        .env("VIEWW_GPU_OVERLAP", overlap)
        .output()
        .unwrap_or_else(|error| panic!("could not re-execute {binary:?}: {error}"));
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success(),
        "the VIEWW_GPU_OVERLAP={overlap} run failed: {}\n{stdout}",
        String::from_utf8_lossy(&output.stderr)
    );
    let line = stdout
        .lines()
        .find(|l| l.starts_with("OVERLAP "))
        .unwrap_or_else(|| {
            panic!("the VIEWW_GPU_OVERLAP={overlap} run reported nothing:\n{stdout}")
        });
    let field = |name: &str| -> &str {
        line.split_whitespace()
            .find_map(|kv| kv.strip_prefix(name)?.strip_prefix('='))
            .unwrap_or_else(|| panic!("no {name} in {line:?}"))
    };
    let number = |name: &str| -> u64 { field(name).parse().expect("a number") };
    (
        Duration::from_micros(number("gpu_wait_us")),
        Duration::from_micros(number("present_us")),
        number("gpu_frames"),
        number("frames"),
        field("last_colour_pixels").parse().ok(),
    )
}

/// The GPU draws a frame while the application builds the next one.
///
/// `SceneRenderer` used to wait for every frame's fence before returning, so
/// the CPU's work and the GPU's ran one after the other: on the LG Stylo 5,
/// about 5 ms and 12 ms, a 17.3 ms frame against a 16.7 ms budget (Device
/// Farm run 39538891917). Now a frame into the swapchain is left in flight
/// and waited for only when the next one needs the renderer
/// (`SceneRenderer::settle`).
///
/// Measured, not assumed: the same window — every frame a full redraw after
/// [`OVERLAP_CPU_WORK`] of application work — runs with overlap on and off.
/// Off, the CPU blocks on the fence for the GPU's whole frame (`gpu_wait`);
/// on, it returns and the wait on the fence all but disappears. On both,
/// every frame is a GPU frame, and with overlap on the screen shows the last
/// frame's colour: a present that did not wait for the GPU would show a stale
/// or half-drawn one.
///
/// **What this cannot show here is the frame getting faster**, and the
/// printed breakdown says why: on lavapipe under Xvfb, `vkQueuePresentKHR`
/// itself blocks until the frame is rendered — Mesa's software X11 present
/// copies the finished image to the server on the CPU — so the GPU's time
/// moves from `gpu_wait` into `present` (2026-10-21: 8.86 ms waited on the
/// fence serial; 7.66 ms in present overlapped, against 7.52 ms of GPU time).
/// Android's WSI hands the semaphore to the compositor and returns, which is
/// where the overlap pays; Device Farm's `gpu` and `gpuserial` passes
/// measure it.
fn the_app_builds_the_next_frame_while_the_gpu_draws_this_one() {
    vieww_hardware::skip_without!(display, gpu);
    arm_deadline("the_app_builds_the_next_frame_while_the_gpu_draws_this_one");

    let (serial_wait, serial_present, serial_gpu, serial_frames, _) = overlap_run("0");
    let (overlap_wait, overlap_present, overlap_gpu, overlap_frames, last_colour) =
        overlap_run("1");
    eprintln!(
        "wait_loop: gpu_overlap: median fence wait {:.2} ms serial, {:.2} ms overlapped; \
         median present {:.2} ms serial, {:.2} ms overlapped (a present that blocks on \
         rendering, as lavapipe's X11 one does, takes the GPU's time instead)",
        serial_wait.as_secs_f64() * 1000.0,
        overlap_wait.as_secs_f64() * 1000.0,
        serial_present.as_secs_f64() * 1000.0,
        overlap_present.as_secs_f64() * 1000.0,
    );
    assert_eq!(serial_gpu, serial_frames, "every serial frame on the GPU");
    assert_eq!(
        overlap_gpu, overlap_frames,
        "every overlapped frame on the GPU"
    );
    // Serial: the CPU waits for the GPU's whole frame — and there has to be
    // one to wait for, or this compares nothing with nothing.
    //
    // The floor was half a millisecond, which is right for lavapipe (it
    // waits eight) and wrong for a real GPU: the reference laptop's draws
    // this frame in 0.41 ms, and overlapping still takes the wait to 0.01 —
    // a result the old floor threw away as "too quick to measure". Under a
    // tenth of a millisecond there really is nothing to overlap; the
    // scenario says so and stops there rather than fail a machine for
    // being fast.
    if serial_wait < Duration::from_micros(100) {
        eprintln!(
            "wait_loop: gpu_overlap: this GPU finishes the frame in {serial_wait:?}, \
             too little to measure an overlap against — every frame was a GPU frame, \
             and that is all this run can say"
        );
        return;
    }
    // Overlapped: the application's work covered most of it.
    assert!(
        overlap_wait * 2 <= serial_wait,
        "overlap left the CPU waiting {overlap_wait:?} against {serial_wait:?} serial"
    );
    if let Some(pixels) = last_colour {
        assert!(
            pixels > 10_000,
            "the screen does not show the last frame's colour ({pixels} pixels match)"
        );
    }
}

/// Every other frame nests more layers than the GPU planner can express, so
/// that frame falls back to the CPU and is presented through `present_pixels`
/// — straight after a GPU frame that may still be in flight.
#[derive(Debug)]
struct Mixer {
    phase: vieww_element::Signal<u32>,
}

impl Widget for Mixer {
    fn debug_name(&self) -> &'static str {
        "Mixer"
    }

    fn kind(&self) -> WidgetKind<'_> {
        WidgetKind::Composed
    }

    fn build(&self, _ctx: &BuildContext) -> WidgetNode {
        let phase = self.phase.get();
        let mut node: WidgetNode = ColoredBox::new(flasher_colour(phase)).into();
        if phase % 2 == 1 {
            // Deeper than `vieww_gpu::MAX_TARGET_DEPTH` (32): the plan has a
            // gap, and the CPU draws this frame.
            for _ in 0..40 {
                node = Opacity::new(0.99).child(node).into();
            }
        }
        node
    }
}

vieww_widget::widget_node_from!(Mixer);

/// A CPU frame presented right after a GPU frame left in flight.
///
/// The swapchain reuses one acquire semaphore, and a GPU frame in flight may
/// still be waiting on it when the CPU path's `present_pixels` acquires and
/// signals it again — undefined behaviour that a lenient driver hides. The
/// platform layer settles the GPU frame first (`SceneRenderer::settle`). Here
/// frames alternate between the GPU and a CPU fallback forty times; both
/// kinds must have drawn, and the last frame's colour must be on the screen.
/// The run under Vulkan's synchronisation validation is the half of the proof
/// a test cannot assert by itself (`ci` runs it plainly).
fn cpu_frames_between_gpu_frames_in_flight_present_cleanly() {
    vieww_hardware::skip_without!(display, gpu);
    arm_deadline("cpu_frames_between_gpu_frames_in_flight_present_cleanly");

    const MIXED: u32 = 40;
    let app = App::new()
        .title("vieww wait-loop: gpu/cpu mix")
        .prefer_gpu();
    let windows = app.windows();
    let waker = Arc::new(app.waker());
    let phase: Rc<std::cell::RefCell<Option<vieww_element::Signal<u32>>>> = Rc::default();
    let frames = Rc::new(Cell::new(0u32));
    let done = Rc::new(Cell::new(false));
    let seen = Rc::new(Cell::new((0u64, 0u64, None::<usize>)));

    let report = app
        .before_frame({
            let phase = Rc::clone(&phase);
            let frames = Rc::clone(&frames);
            move |_driver| {
                if let Some(phase) = &*phase.borrow() {
                    if frames.get() < MIXED {
                        frames.set(frames.get() + 1);
                        phase.set(frames.get());
                    }
                }
            }
        })
        .after_frame({
            let waker = Arc::clone(&waker);
            let done = Rc::clone(&done);
            move |_driver| {
                if !done.get() {
                    waker.wake();
                }
            }
        })
        .on_frame({
            let frames = Rc::clone(&frames);
            let done = Rc::clone(&done);
            let seen = Rc::clone(&seen);
            let waker = Arc::clone(&waker);
            move |log| {
                if frames.get() >= MIXED && !done.get() {
                    done.set(true);
                    std::thread::sleep(Duration::from_millis(200));
                    let report = log.report();
                    seen.set((
                        report.gpu_frames,
                        report.frames,
                        screen_pixels_matching(flasher_colour(MIXED)),
                    ));
                    let _ = Windows::close(&*windows, WindowKey::PRIMARY);
                    waker.wake();
                }
            }
        })
        .run({
            let phase = Rc::clone(&phase);
            move |driver| {
                let signal = driver.elements().runtime().signal(0_u32);
                *phase.borrow_mut() = Some(signal.clone());
                driver.set_root(Mixer { phase: signal });
            }
        });
    report.expect("the window opened, alternated, and closed");
    let (gpu_frames, frames, last_colour) = seen.get();
    eprintln!(
        "wait_loop: gpu_cpu_mix: {gpu_frames} of {frames} frames on the GPU, the rest on the CPU"
    );
    assert!(
        gpu_frames >= u64::from(MIXED) / 4,
        "too few GPU frames: {gpu_frames} of {frames}"
    );
    assert!(
        gpu_frames + u64::from(MIXED) / 4 <= frames,
        "too few CPU frames: {gpu_frames} of {frames} on the GPU"
    );
    if let Some(pixels) = last_colour {
        assert!(
            pixels > 10_000,
            "the last frame's colour is not on screen ({pixels} pixels)"
        );
    }
}

// ─── Real input: a wheel and a trackpad, through the compositor ─────────

/// A tall list on a scroll controller, for the real-input scenario.
#[derive(Debug)]
struct TallList {
    scroll: vieww_element::ScrollController,
}

impl Widget for TallList {
    fn debug_name(&self) -> &'static str {
        "TallList"
    }

    fn kind(&self) -> WidgetKind<'_> {
        WidgetKind::Composed
    }

    fn build(&self, _ctx: &BuildContext) -> WidgetNode {
        let rows: Vec<WidgetNode> = (0..400_u32)
            .map(|row| {
                let shade = 40 + u8::try_from(row % 12).unwrap_or(0) * 14;
                SizedBox::height(48.0)
                    .child(ColoredBox::new(Color::rgb(shade, shade, 70)))
                    .into()
            })
            .collect();
        Scrollable::vertical(self.scroll.offset())
            .on_drag(self.scroll.on_drag())
            .on_drag_end(self.scroll.on_drag_end())
            .on_extents(self.scroll.on_extents())
            .child(
                Flex::column()
                    .cross_axis_alignment(CrossAxisAlignment::Stretch)
                    .children(rows),
            )
            .into()
    }
}

vieww_widget::widget_node_from!(TallList);

/// Milliseconds on the wall clock, which is the one clock the injector
/// (another process) and this one share.
fn wall_ms() -> u64 {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "milliseconds since 1970 fit"
    )]
    let ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64);
    ms
}

/// `MARK name ms` lines from the injector, in order.
fn marks(stdout: &str) -> Vec<(String, u64)> {
    stdout
        .lines()
        .filter_map(|line| {
            let mut parts = line.split_whitespace();
            (parts.next()? == "MARK").then_some(())?;
            Some((parts.next()?.to_owned(), parts.next()?.parse().ok()?))
        })
        .collect()
}

/// What the list did in the `window` ms after `from`: how far it moved in
/// all, over how many frames, how long after `from` it last moved, and
/// whether every step went the same way.
struct Motion {
    distance: f32,
    frames: usize,
    last_ms: u64,
    one_way: bool,
    biggest_share: f32,
}

fn motion(samples: &[(u64, f32)], from: u64, window: u64) -> Motion {
    let before = samples
        .iter()
        .rev()
        .find(|(at, _)| *at <= from)
        .map_or_else(|| samples.first().map_or(0.0, |s| s.1), |s| s.1);
    let mut last = before;
    let (mut frames, mut last_ms, mut up, mut down) = (0, 0, 0, 0);
    let mut biggest = 0.0_f32;
    for (at, offset) in samples
        .iter()
        .filter(|(at, _)| *at > from && *at <= from + window)
    {
        let step = offset - last;
        if step.abs() > 0.01 {
            frames += 1;
            last_ms = at - from;
            biggest = biggest.max(step.abs());
            if step > 0.0 {
                up += 1;
            } else {
                down += 1;
            }
        }
        last = *offset;
    }
    let distance = last - before;
    Motion {
        distance,
        frames,
        last_ms,
        one_way: up == 0 || down == 0,
        biggest_share: if distance.abs() > 0.0 {
            biggest / distance.abs()
        } else {
            0.0
        },
    }
}

/// A real wheel notch is eased over several frames, a trackpad swipe moves
/// the list with the fingers, and fingers lifted in motion glide to a stop
/// — all three sent through the compositor, the way a person's arrive.
///
/// # Why this needs its own scenario
///
/// `crate::wheel` is unit-tested against the numbers winit *documents*. What
/// a compositor actually delivers is a different question, and it is the one
/// a hand asks: whether a notch arrives as lines or as pixels, whether the
/// finger leaving the pad is reported at all (on X11 it is not, which is why
/// the glide is this platform's to add), and whether the events and the
/// frames interleave the way the easing assumes. None of that has a
/// representation in a harness.
///
/// # What sends the input
///
/// `ci/tools/mutter-input.py`, over mutter's remote-desktop interface: the
/// compositor itself synthesises the pointer events, so they reach this
/// window over Wayland exactly as a device's would. It runs only where that
/// interface exists — `VIEWW_REAL_INPUT=mutter`, set by a run under
/// `ci/tools/with-headless-gnome.sh` — and says so when it does not.
fn a_real_wheel_is_eased_and_lifted_fingers_glide() {
    vieww_hardware::skip_without!(display, gpu);
    if std::env::var("VIEWW_REAL_INPUT").as_deref() != Ok("mutter") {
        eprintln!(
            "wait_loop: real_input skipped — nothing here can send real input \
             (run under ci/tools/with-headless-gnome.sh with VIEWW_REAL_INPUT=mutter)"
        );
        return;
    }
    // Its own deadline: the script below takes about eleven seconds.
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_secs(75));
        eprintln!("wait_loop: real_input did not finish within 75s; aborting");
        std::process::abort();
    });

    let script = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../ci/tools/mutter-input.py"
    );
    let app = App::new()
        .title("vieww wait-loop: real input")
        .size(vieww_foundation::Size::new(1100.0, 720.0));
    let waker = app.waker();

    // Made by the window once it has been told where the pointer is.
    let heard = std::env::temp_dir().join(format!("vieww-heard-{}", std::process::id()));
    let _ = std::fs::remove_file(&heard);
    // 0 running, 1 finished, 2 could not send.
    let done = Arc::new(AtomicU32::new(0));
    let output = Arc::new(std::sync::Mutex::new(String::new()));
    std::thread::spawn({
        let (done, output) = (Arc::clone(&done), Arc::clone(&output));
        let (heard, waker) = (heard.clone(), waker.clone());
        // A pointer that moves over a still window draws nothing, so the
        // window is asked to look until it has heard one.
        std::thread::spawn({
            let (heard, waker) = (heard.clone(), waker.clone());
            move || {
                while !heard.exists() {
                    std::thread::sleep(Duration::from_millis(150));
                    waker.wake();
                }
            }
        });
        move || {
            // Let the window map first.
            std::thread::sleep(Duration::from_millis(1500));
            let ran = std::process::Command::new("python3")
                .arg(script)
                // Bring the pointer over the window, and go on only once the
                // window says it is there: how long the shell takes to leave
                // its overview is the machine's business, and everything sent
                // before that goes to the shell. The window is 1100 by 720 on
                // a 1440 by 900 monitor, so 601, 401 is inside it wherever the
                // shell put it. From the far corner: the near one is GNOME's
                // hot corner, which opens the overview again.
                .arg(format!("seek:-839,-499,{}", heard.display()))
                .args([
                    "sleep:500",
                    // Three notches of a mouse wheel, apart.
                    "wheel:v,1",
                    "sleep:700",
                    "wheel:v,1",
                    "sleep:700",
                    "wheel:v,1",
                    "sleep:900",
                    // Two fingers, fast, lifted in motion: 40 samples of 9 px
                    // 8 ms apart is about 1100 px a second.
                    "swipe:0,9,40,8",
                    "lift",
                    "sleep:1800",
                    // Two fingers, then held still before lifting: no glide.
                    "swipe:0,9,20,8",
                    "sleep:250",
                    "lift",
                    "sleep:900",
                ])
                .output();
            match ran {
                Ok(out) if out.status.success() => {
                    *output.lock().unwrap() = String::from_utf8_lossy(&out.stdout).into_owned();
                    done.store(1, Ordering::SeqCst);
                }
                Ok(out) => {
                    eprintln!(
                        "wait_loop: the injector failed ({}): {}",
                        out.status,
                        String::from_utf8_lossy(&out.stderr)
                    );
                    done.store(2, Ordering::SeqCst);
                }
                Err(error) => {
                    eprintln!("wait_loop: could not run python3: {error}");
                    done.store(2, Ordering::SeqCst);
                }
            }
            let _ = std::fs::remove_file(&heard);
            waker.wake();
        }
    });

    let scroll: Rc<RefCell<Option<vieww_element::ScrollController>>> = Rc::default();
    let samples: Rc<RefCell<Vec<(u64, f32)>>> = Rc::default();

    let result = app
        .before_frame({
            let heard = heard.clone();
            move |driver| {
                if driver.pointer_sense().position().is_some() && !heard.exists() {
                    let _ = std::fs::write(&heard, "");
                }
            }
        })
        .on_frame({
            let (scroll, samples) = (Rc::clone(&scroll), Rc::clone(&samples));
            let (done, output) = (Arc::clone(&done), Arc::clone(&output));
            move |_log| {
                if let Some(scroll) = scroll.borrow().as_ref() {
                    samples.borrow_mut().push((wall_ms(), scroll.peek()));
                }
                match done.load(Ordering::SeqCst) {
                    0 => return,
                    1 => {}
                    _ => panic!("real input could not be sent; see the injector's message above"),
                }
                let samples = samples.borrow();
                let marks = marks(&output.lock().unwrap());
                let at = |name: &str, nth: usize| {
                    marks
                        .iter()
                        .filter(|(mark, _)| mark == name)
                        .nth(nth)
                        .map(|(_, at)| *at)
                        .unwrap_or_else(|| {
                            panic!("the injector never said {name} #{nth}: {marks:?}")
                        })
                };
                let moved_at_all = samples
                    .iter()
                    .any(|(_, offset)| (offset - samples[0].1).abs() > 1.0);
                assert!(
                    moved_at_all,
                    "nothing scrolled: the events did not reach this window \
                     ({} frames, marks {marks:?})",
                    samples.len()
                );

                // 1. A wheel notch: eased over frames, not delivered in one.
                for notch in 0..3 {
                    let m = motion(&samples, at("wheel", notch), 600);
                    eprintln!(
                        "wait_loop: MEASURE wheel notch {notch}: {:.1} px over {} frames, \
                         settled {} ms after it, biggest step {:.0}% of it",
                        m.distance,
                        m.frames,
                        m.last_ms,
                        m.biggest_share * 100.0
                    );
                    assert!(
                        m.distance.abs() > 8.0,
                        "a notch scrolls: {:.1} px",
                        m.distance
                    );
                    assert!(m.one_way, "and only one way");
                    assert!(
                        m.frames >= 3,
                        "a notch is eased over several frames, not jumped: {} frame(s)",
                        m.frames
                    );
                    assert!(
                        m.biggest_share < 0.7,
                        "no one frame carries most of a notch: {:.0}%",
                        m.biggest_share * 100.0
                    );
                    assert!(m.last_ms < 450, "and it has settled: {} ms", m.last_ms);
                }
                let first = motion(&samples, at("wheel", 0), 600).distance;
                let third = motion(&samples, at("wheel", 2), 600).distance;
                assert!(
                    (first - third).abs() < first.abs() * 0.25 + 1.0,
                    "every notch scrolls the same distance: {first:.1} and {third:.1}"
                );

                // 2. Two fingers: the list follows them while they are down…
                let (swipe, lifted) = (at("swipe", 0), at("lift", 0));
                let under = motion(&samples, swipe, lifted - swipe);
                eprintln!(
                    "wait_loop: MEASURE swipe: {:.1} px over {} frames in {} ms under the fingers",
                    under.distance,
                    under.frames,
                    lifted - swipe
                );
                assert!(
                    (under.distance.abs() - 360.0).abs() < 90.0,
                    "40 samples of 9 px move it about 360 px: {:.1}",
                    under.distance
                );
                assert!(under.one_way);
                // …and glides after they lift in motion.
                let glide = motion(&samples, lifted, 1700);
                eprintln!(
                    "wait_loop: MEASURE glide: {:.1} px over {} frames, for {} ms after the lift",
                    glide.distance, glide.frames, glide.last_ms
                );
                assert!(
                    glide.distance.abs() > 40.0 && glide.last_ms > 200,
                    "fingers lifted at 1100 px/s glide on: {:.1} px for {} ms",
                    glide.distance,
                    glide.last_ms
                );
                assert!(glide.one_way, "the glide only slows, it does not turn");
                assert_eq!(
                    glide.distance.signum(),
                    under.distance.signum(),
                    "and it goes the way the fingers were going"
                );
                assert!(glide.last_ms < 1600, "and it stops: {} ms", glide.last_ms);

                // 3. Fingers that rest before lifting leave it where it is.
                let rested = motion(&samples, at("lift", 1), 800);
                eprintln!(
                    "wait_loop: MEASURE rested lift: {:.1} px over {} frames",
                    rested.distance, rested.frames
                );
                assert!(
                    rested.distance.abs() < 6.0,
                    "a pause before the lift means stop here: {:.1} px",
                    rested.distance
                );
                pass("a wheel is eased, a swipe is followed, a lift glides");
            }
        })
        .run({
            let scroll = Rc::clone(&scroll);
            move |driver| {
                let runtime = driver.elements().runtime().clone();
                let controller = vieww_element::ScrollController::new(
                    &runtime,
                    vieww_gestures::ScrollPhysics::android(),
                );
                controller.attach(driver.tickers());
                // From the middle, so either direction has somewhere to go.
                controller.resize(ScrollExtents::new(720.0, 400.0 * 48.0));
                controller.drag(-6000.0);
                *scroll.borrow_mut() = Some(controller.clone());
                driver.set_root(TallList { scroll: controller });
            }
        });
    panic!("the real-input scenario's loop ended before it judged anything: {result:?}");
}

/// The scenarios, by the name a child process is given.
///
/// One table rather than three `if` arms so that the parent's list and the
/// child's dispatch cannot drift apart — adding a scenario is one line, and a
/// name the parent spawns that the child does not know is impossible rather
/// than merely unlikely.
const SCENARIOS: &[(&str, fn())] = &[
    (
        "idle",
        an_idle_application_stops_drawing_rather_than_spinning,
    ),
    (
        "wake",
        a_waker_brings_a_sleeping_loop_back_and_it_settles_again,
    ),
    ("accounting", idle_time_is_not_counted_as_the_worst_frame),
    (
        "self_close",
        an_application_can_close_its_own_window_and_still_gets_its_report,
    ),
    ("gpu_frame", a_gpu_planned_frame_presents_to_a_real_window),
    ("gpu_damage", a_gpu_frame_redraws_only_what_changed),
    (
        "gpu_overlap",
        the_app_builds_the_next_frame_while_the_gpu_draws_this_one,
    ),
    (
        "gpu_cpu_mix",
        cpu_frames_between_gpu_frames_in_flight_present_cleanly,
    ),
    ("real_input", a_real_wheel_is_eased_and_lifted_fingers_glide),
];

/// Processes a scenario starts for itself, not run on their own.
const HELPERS: &[(&str, fn())] = &[("gpu_overlap_measure", measure_gpu_overlap)];

/// Parent: run each scenario in a child. Child: run the one it was named.
///
/// The gate is checked in *both* roles and for different reasons. In the child
/// it is what makes a scenario skip rather than fail. In the parent it is what
/// stops three processes being spawned only to skip — and, more importantly, it
/// is where `VIEWW_REQUIRE_HARDWARE=display` turns the whole run into a failure
/// rather than a silent success. The environment variable is inherited, so a
/// child reaches the same verdict the parent did.
fn main() {
    let mut args = std::env::args().skip(1);
    if let Some(name) = args.next() {
        let (_, scenario) = SCENARIOS
            .iter()
            .chain(HELPERS)
            .find(|(known, _)| *known == name)
            .unwrap_or_else(|| panic!("no scenario named {name:?}"));
        scenario();
        return;
    }

    vieww_hardware::skip_without!(display, gpu);

    let binary = std::env::current_exe().expect("a test binary knows its own path");
    let mut failed = Vec::new();
    for (name, _) in SCENARIOS {
        eprintln!("wait_loop: {name}");
        // **Every child runs traced; the trace is printed only if it fails.**
        //
        // These scenarios have failed only where nobody was watching: the
        // idle scenario timed out inside `ci/check/checks.sh` on a GNOME/
        // Wayland laptop, several times, and passed in every run made by hand
        // to investigate it — traced or not. A failure that cannot be
        // reproduced on demand has to bring its own evidence, so both traces
        // (this file's and the event loop's `VIEWW_TRACE_FRAMES`, which logs
        // each window event — `Occluded`, `Resized`, `RedrawRequested` — and
        // each sleep decision) are captured on every run and the last lines
        // are shown when a scenario fails. A passing run prints what it
        // always printed. The event-loop trace is deduplicated by design
        // (see `trace_line` in `src/app.rs`), so it does not change timing.
        //
        // The damage scenario runs with the direct route off: its subject is
        // the blit route's damage machinery, and a direct-route frame redraws
        // in full by design (each swapchain image is one of several), which
        // on a surface that accepts colour attachments — lavapipe's does —
        // turned all 41 of its frames into whole-surface repaints and the
        // scenario into a claim the direct route never made.
        let mut child = std::process::Command::new(&binary);
        child
            .arg(name)
            .env("VIEWW_TRACE_FRAMES", "1")
            .env("VIEWW_WAIT_LOOP_TRACE", "1");
        if *name == "gpu_damage" {
            child.env("VIEWW_GPU_DIRECT", "0");
        }
        let output = child
            .stderr(std::process::Stdio::piped())
            .output()
            .unwrap_or_else(|error| panic!("could not re-execute {binary:?}: {error}"));
        let stderr = String::from_utf8_lossy(&output.stderr);
        if output.status.success() {
            for line in stderr
                .lines()
                .filter(|l| l.starts_with("wait_loop: ") && !l.starts_with("wait_loop: pass"))
            {
                eprintln!("{line}");
            }
            eprintln!("wait_loop: {name} ok");
        } else {
            let lines: Vec<&str> = stderr.lines().collect();
            let tail = &lines[lines.len().saturating_sub(TRACE_TAIL)..];
            eprintln!(
                "wait_loop: {name} FAILED ({}) — last {} of {} trace lines:",
                output.status,
                tail.len(),
                lines.len()
            );
            for line in tail {
                eprintln!("    | {line}");
            }
            failed.push(*name);
        }
    }

    assert!(failed.is_empty(), "wait-loop scenarios failed: {failed:?}");
    eprintln!("wait_loop: {} scenarios ok", SCENARIOS.len());
}
