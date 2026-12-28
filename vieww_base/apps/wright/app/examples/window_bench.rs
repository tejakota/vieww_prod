//! Wright's real shell, in a real window, through its motions — timed on
//! the rasterizer you name.
//!
//! ```console
//! cargo run -p wright --features ui --release --example window_bench -- cpu
//! cargo run -p wright --features ui --release --example window_bench -- gpu
//! cargo run -p wright --features ui --release --example window_bench -- auto
//! ```
//!
//! The twin of the studio's `window_bench`, for the same reason: a headless
//! test can say what a sheet sliding in costs the CPU rasterizer, and only a
//! real window on a real surface can say what the machine's GPU makes of
//! it. This opens one, on the same `Ui` and shell the app runs, and walks
//! it: settings in and out, a page of settings, every session at once, the
//! help sheet.
//!
//! `auto` asks `App::auto_rasterizer` to decide, which is what Wright does
//! (run it twice: the first run measures the CPU, the second the GPU). It
//! prints one `MEASURE wright window …` line.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use vieww::foundation::task::FrameWaker;
use vieww::foundation::Size;
use vieww::render::{WindowKey, Windows};
use vieww_platform_winit::App;
use wright::ui::{settings, shell, Ui};

/// How long the walk lasts.
const WALK: Duration = Duration::from_millis(9_000);
/// Then left alone this long, to see that it goes quiet.
const REST: Duration = Duration::from_millis(2_000);
/// Frames before this are the window arriving (and the opening playing).
const SETTLE: Duration = Duration::from_millis(1_500);

fn beat(ui: &Ui, step: u32) {
    match step {
        0 => ui.open_settings(),
        1 => ui.form.tab.set(settings::Tab::Appearance),
        2 => ui.form.tab.set(settings::Tab::Models),
        3 => ui.settings.set(false),
        4 => ui.set_overview(true),
        5 => ui.set_overview(false),
        6 => ui.help.set(true),
        7 => ui.help.set(false),
        8 => ui.open_settings(),
        9 => ui.settings.set(false),
        10 => ui.set_overview(true),
        11 => ui.set_overview(false),
        _ => {}
    }
}

fn percentile(sorted: &[Duration], p: f64) -> Duration {
    if sorted.is_empty() {
        return Duration::ZERO;
    }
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
        .unwrap_or(Size::new(1280.0, 800.0));
    // A home of its own: the walk must not read or write a person's Wright.
    let home = std::env::temp_dir().join(format!("wright-window-bench-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&home);
    std::env::set_var("WRIGHT_HOME", &home);

    let app = App::new().title("wright — window bench").size(size);
    let app = match mode.as_str() {
        "gpu" => app.prefer_gpu(),
        "auto" => app.auto_rasterizer(),
        _ => app,
    };
    let windows = app.windows();
    let waker = app.waker();

    // Between two motions the shell is at rest and asks for no frames; this
    // is what wakes it for the next beat.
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

    let shared: Rc<RefCell<Option<Ui>>> = Rc::default();
    let started = Instant::now();
    let step = Rc::new(Cell::new(0_u32));
    // Every frame of the walk that moved something, and frames drawn at rest.
    let walked = Rc::new(RefCell::new(Vec::<Duration>::new()));
    let at_rest = Rc::new(Cell::new(0_u32));

    let result = app
        .before_frame({
            let (shared, step) = (Rc::clone(&shared), Rc::clone(&step));
            move |driver| {
                let Some(ui) = shared.borrow().clone() else {
                    return;
                };
                ui.pump(driver);
                let at = started.elapsed();
                if at < SETTLE {
                    return;
                }
                let due = ((at - SETTLE).as_millis() / 700) as u32;
                while step.get() <= due {
                    beat(&ui, step.get());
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
                    "MEASURE wright window {mode} {}x{}: {} frames ({} on the GPU, {} direct), \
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
                println!("MEASURE wright window {mode} stages (median): {stages:?}");
                let _ = Windows::close(&*windows, WindowKey::PRIMARY);
                waker.wake();
            }
        })
        .run({
            let shared = Rc::clone(&shared);
            move |driver| {
                shell::register(driver);
                let ui = Ui::new(
                    driver.elements().runtime(),
                    None,
                    Arc::new(AtomicBool::new(false)),
                );
                ui.splash.set(false);
                driver.set_root(shell::root(&ui));
                *shared.borrow_mut() = Some(ui);
            }
        });
    done.store(true, Ordering::SeqCst);
    let _ = std::fs::remove_dir_all(&home);
    if let Err(error) = result {
        println!("MEASURE wright window {mode}: could not run: {error}");
        std::process::exit(1);
    }
}
