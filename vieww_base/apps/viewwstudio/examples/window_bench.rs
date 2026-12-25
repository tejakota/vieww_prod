//! The real shell, in a real window, through its motions — timed on the
//! rasterizer you name.
//!
//! ```console
//! cargo run -p viewwstudio --release --example window_bench -- cpu
//! cargo run -p viewwstudio --release --example window_bench -- gpu
//! cargo run -p viewwstudio --release --example window_bench -- auto
//! ```
//!
//! # Why this exists
//!
//! `tests/pane_motion.rs` can say what a pane sliding costs the CPU
//! rasterizer with no window at all, and on the reference laptop the answer
//! was two to four frame budgets. What it cannot say is whether that
//! machine's *GPU* does better, because the GPU path only exists in a real
//! window on a real surface. This opens one — the same `Shell` the studio
//! runs, laid out and drawn through the same event loop — and walks it
//! through the things that move: the right pane shut and open, the sidebar,
//! the bottom panel, a tab switch, a dialog.
//!
//! `cpu` and `gpu` pin the rasterizer; `auto` asks
//! `App::auto_rasterizer` to decide, which is what the studio itself does
//! (run it twice: the first run measures the CPU, the second the GPU).
//!
//! The one line it prints is the measurement:
//!
//! ```text
//! MEASURE studio window gpu 1440x900: 412 frames (412 on the GPU), work p50 3.1 ms p95 5.9 ms worst 9.2 ms, 0 over 16.7 ms
//! ```

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use vieww_foundation::task::FrameWaker;
use vieww_foundation::{Size, TargetPlatform};
use vieww_platform_winit::App;
use vieww_render::{WindowKey, Windows};
use viewwstudio::state::{PanelTab, RightTab, View};
use viewwstudio::{Shell, Studio};

/// How long the walk lasts.
const WALK: Duration = Duration::from_millis(9_000);
/// Then left alone this long, to see that it goes quiet.
const REST: Duration = Duration::from_millis(2_000);
/// Frames before this are the window arriving, not the shell moving.
const SETTLE: Duration = Duration::from_millis(1_200);

/// What happens when, in milliseconds from the start of the walk.
fn beat(studio: &Studio, step: u32) {
    match step {
        0 => studio.right_open.set(false),
        1 => studio.right_open.set(true),
        2 => studio.sidebar_width.set(0.0),
        3 => studio.sidebar_width.set(viewwstudio::state::OPEN_SIDEBAR),
        4 => studio.panel_open.set(false),
        5 => studio.panel_open.set(true),
        6 => studio.view.set(View::ALL[2]),
        7 => studio.view.set(View::ALL[0]),
        8 => studio.right_tab.set(RightTab::ALL[1]),
        9 => studio.right_tab.set(RightTab::ALL[0]),
        10 => studio.panel_tab.set(PanelTab::ALL[1]),
        11 => studio.about.set(true),
        12 => studio.about.set(false),
        13 => studio.palette_open.set(true),
        14 => studio.palette_open.set(false),
        _ => {}
    }
}

fn percentile(sorted: &[Duration], p: f64) -> Duration {
    if sorted.is_empty() {
        return Duration::ZERO;
    }
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss,
        reason = "an index into a few hundred samples"
    )]
    let index = ((sorted.len() - 1) as f64 * p).round() as usize;
    sorted[index]
}

fn main() {
    let mode = std::env::args().nth(1).unwrap_or_else(|| "cpu".to_owned());
    let size = std::env::var("VIEWW_BENCH_SIZE")
        .ok()
        .and_then(|text| {
            let (w, h) = text.split_once('x')?;
            Some(Size::new(w.parse().ok()?, h.parse().ok()?))
        })
        .unwrap_or(viewwstudio::WINDOW);

    let app = App::new()
        .title("vieww Studio — window bench")
        .size(size)
        .background(viewwstudio::StudioTheme::dark().chrome_0);
    let app = match mode.as_str() {
        "gpu" => app.prefer_gpu(),
        "auto" => app.auto_rasterizer(),
        _ => app,
    };
    let windows = app.windows();
    let waker = app.waker();

    // Something has to wake a sleeping loop for the next beat: between two
    // motions the shell is at rest and asks for no frames, which is right
    // for the studio and would stop this walk at its first pause.
    let done = Arc::new(AtomicBool::new(false));
    std::thread::spawn({
        let (done, waker) = (Arc::clone(&done), waker.clone());
        move || {
            let began = Instant::now();
            while !done.load(Ordering::SeqCst) {
                let at = began.elapsed();
                // At rest nobody wakes it; whatever draws then, draws itself.
                if at < SETTLE + WALK || at > SETTLE + WALK + REST {
                    waker.wake();
                }
                std::thread::sleep(Duration::from_millis(40));
            }
        }
    });

    let shared: Rc<RefCell<Option<Studio>>> = Rc::default();
    let started = Instant::now();
    let step = Rc::new(Cell::new(0_u32));
    // Frames drawn once the shell has settled and the walk is under way.
    // Every frame of the walk that moved something, and frames drawn at rest.
    let walked = Rc::new(RefCell::new(Vec::<Duration>::new()));
    let at_rest = Rc::new(Cell::new(0_u32));

    let result = app
        .before_frame({
            let (shared, step) = (Rc::clone(&shared), Rc::clone(&step));
            move |_driver| {
                let Some(studio) = shared.borrow().clone() else {
                    return;
                };
                let at = started.elapsed();
                if at < SETTLE {
                    return;
                }
                // A beat every 520 ms: long enough for a pane to arrive.
                #[expect(clippy::cast_possible_truncation, reason = "a few dozen beats")]
                let due = ((at - SETTLE).as_millis() / 520) as u32;
                while step.get() <= due {
                    beat(&studio, step.get());
                    step.set(step.get() + 1);
                }
            }
        })
        .on_frame({
            let (done, walked, at_rest) =
                (Arc::clone(&done), Rc::clone(&walked), Rc::clone(&at_rest));
            let mode = mode.clone();
            move |log| {
                let at = started.elapsed();
                if let Some(frame) = log.last_frame() {
                    if at >= SETTLE && at < SETTLE + WALK {
                        walked
                            .borrow_mut()
                            .push(frame.work.saturating_sub(frame.wait));
                    } else if at >= SETTLE + WALK + REST / 4 && at < SETTLE + WALK + REST {
                        at_rest.set(at_rest.get() + 1);
                    }
                }
                if at < SETTLE + WALK + REST || done.load(Ordering::SeqCst) {
                    return;
                }
                done.store(true, Ordering::SeqCst);
                let report = log.report();
                let mut walked = walked.borrow().clone();
                walked.sort();
                let over = walked.iter().filter(|work| **work > log.budget()).count();
                let ms = |d: Duration| d.as_secs_f64() * 1000.0;
                println!(
                    "MEASURE studio window {mode} {}x{}: {} frames ({} on the GPU, {} direct), \
                     work p50 {:.1} ms p95 {:.1} ms worst {:.1} ms, {over} of {} over {:.1} ms, {} drawn at rest{}",
                    size.width,
                    size.height,
                    report.frames,
                    report.gpu_frames,
                    report.gpu_direct_frames,
                    ms(percentile(&walked, 0.5)),
                    ms(percentile(&walked, 0.95)),
                    ms(walked.last().copied().unwrap_or_default()),
                    walked.len(),
                    ms(log.budget()),
                    at_rest.get(),
                    vieww_platform_winit::rasterizer_choice()
                        .map(|choice| format!("; chose: {choice}"))
                        .unwrap_or_default(),
                );
                let stages = log.stage_medians();
                println!("MEASURE studio window {mode} stages (median): {stages:?}");
                let _ = Windows::close(&*windows, WindowKey::PRIMARY);
                waker.wake();
            }
        })
        .run({
            let shared = Rc::clone(&shared);
            move |driver| {
                viewwstudio::install(driver);
                let runtime = driver.elements().runtime().clone();
                let studio = Studio::new(&runtime).with_host(TargetPlatform::Linux);
                studio.window_size.set(size);
                studio.chrome_motion.set(true);
                driver.set_root(Shell {
                    studio: studio.clone(),
                });
                *shared.borrow_mut() = Some(studio);
            }
        });
    done.store(true, Ordering::SeqCst);
    if let Err(error) = result {
        println!("MEASURE studio window {mode}: could not run: {error}");
        std::process::exit(1);
    }
}
