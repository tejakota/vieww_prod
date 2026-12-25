//! What preparing the studio's frames for the GPU costs the CPU, frame by
//! frame, with no GPU: `vieww_gpu::Planner` is a pure function of the scene.
//!
//! ```console
//! cargo run -p viewwstudio --release --example plan_cost
//! ```
//!
//! `window_bench` measures the whole path on a real surface; this says which
//! frames are expensive to plan, and which cannot be planned at all.

use std::time::{Duration, Instant};

use vieww_foundation::TargetPlatform;
use vieww_render::FrameDriver;
use viewwstudio::state::{View, OPEN_SIDEBAR};
use viewwstudio::{Shell, Studio, WINDOW};

/// A named change to the shell.
type Beat = (&'static str, fn(&Studio));

fn main() {
    let mut driver = FrameDriver::new(WINDOW);
    viewwstudio::install(&mut driver);
    let runtime = driver.elements().runtime().clone();
    let studio = Studio::new(&runtime).with_host(TargetPlatform::Linux);
    studio.window_size.set(WINDOW);
    studio.chrome_motion.set(true);
    driver.set_root(Shell {
        studio: studio.clone(),
    });
    let mut planner = vieww_gpu::Planner::new();
    let mut now = Duration::ZERO;
    let beats: [Beat; 9] = [
        ("open", |_| {}),
        ("right pane shuts", |s| s.right_open.set(false)),
        ("right pane opens", |s| s.right_open.set(true)),
        ("sidebar shuts", |s| s.sidebar_width.set(0.0)),
        ("sidebar opens", |s| s.sidebar_width.set(OPEN_SIDEBAR)),
        ("panel shuts", |s| s.panel_open.set(false)),
        ("view changes", |s| s.view.set(View::ALL[2])),
        ("dialog opens", |s| s.about.set(true)),
        ("dialog shuts", |s| s.about.set(false)),
    ];
    for (name, change) in beats {
        change(&studio);
        let (mut times, mut gaps) = (Vec::new(), Vec::new());
        for _ in 0..32 {
            now += Duration::from_millis(16);
            driver.draw_frame_at(now);
            let started = Instant::now();
            let plan = planner.plan(driver.scene(), WINDOW.width, WINDOW.height);
            times.push(started.elapsed());
            if !plan.is_complete() {
                gaps.push(format!("{:?}", plan.unsupported));
            }
        }
        times.sort_unstable();
        let ms = |at: usize| times[at].as_secs_f64() * 1000.0;
        println!(
            "{name:18} plan p50 {:7.2} ms, worst {:7.2} ms, {} of 32 cannot be planned {} | masks {} in {}²",
            ms(16),
            ms(31),
            gaps.len(),
            gaps.first().cloned().unwrap_or_default(),
            planner.mask_atlas().len(),
            planner.mask_atlas().side(),
        );
    }
}
