//! Each app's motion as a strip of frames: `-- OUT_DIR [APP]`.
//!
//! Twelve frames an app: arriving, its sheet opening, the sheet closing, and
//! a finger dragging up the middle of the screen and letting go.
use std::sync::Arc;
use std::time::Duration;

use vieww::foundation::task::NoWaker;
use vieww::foundation::{Offset, PointerEvent, PointerId};
use vieww::paint::native::NativeRenderer;
use vieww::prelude::*;

const W: f32 = 390.0;
const H: f32 = 844.0;

fn main() {
    // As a run on a phone has it: crisp text.
    vieww::paint::native::set_crisp_text(true);
    let out = std::path::PathBuf::from(std::env::args().nth(1).unwrap_or_else(|| "bundle-film".into()));
    std::fs::create_dir_all(&out).expect("out dir");
    let mut driver = FrameDriver::new(Size::new(W, H));
    let dir = std::env::temp_dir().join(format!("vieww-bundle-film-{}", std::process::id()));
    let bundle = bundle::Bundle::new(driver.elements().runtime(), dir.clone(), Arc::new(NoWaker));
    bundle.show_home(&mut driver);
    let mut renderer = NativeRenderer::new();
    let mut now = Duration::ZERO;
    for (index, app) in bundle::APPS.iter().enumerate() {
        // `-- OUT_DIR APP`: only that app.
        if std::env::args().nth(2).is_some_and(|only| only != app.id) {
            continue;
        }
        let mut n = 0;
        let mut step = |driver: &mut FrameDriver, frames: u32, keep: bool| {
            for _ in 0..frames {
                now += Duration::from_millis(16);
                // In real time: apps load pictures on other threads, and a
                // film run faster than a phone shows tiles the phone would
                // have filled by then as blank.
                std::thread::sleep(Duration::from_millis(16));
                bundle.frame(driver);
                driver.draw_frame_at(now);
            }
            if keep {
                let (png, _) = renderer.render_to_png(driver.scene(), W as u32, H as u32, bundle::home::GROUND).expect("render");
                std::fs::write(out.join(format!("{}-{n:02}.png", app.id)), png).expect("write");
                n += 1;
            }
            now
        };
        eprintln!("== {}", app.id);
        bundle.go(index);
        // Arriving: 30 ms, 130 ms, 400 ms, 1.5 s.
        for frames in [2, 6, 17, 70] {
            step(&mut driver, frames, true);
        }
        // The sheet opening: 50 ms, 150 ms, 300 ms, 800 ms.
        eprintln!("-- sheet opens");
        bundle.sheet(true);
        for frames in [3, 6, 10, 31] {
            step(&mut driver, frames, true);
        }
        // And closing: 100 ms, 600 ms.
        eprintln!("-- sheet closes");
        bundle.sheet(false);
        for frames in [6, 31] {
            step(&mut driver, frames, true);
        }
        eprintln!("-- drag");
        // A drag up the middle, a third of the screen in 160 ms, then let go.
        let finger = PointerId(3);
        let mut at = Offset::new(W * 0.5, H * 0.7);
        let t = step(&mut driver, 1, false);
        driver.handle_pointer(&PointerEvent::down(finger, at, t));
        for _ in 0..10 {
            let next = Offset::new(at.dx, at.dy - H * 0.033);
            let t = step(&mut driver, 1, false);
            driver.handle_pointer(&PointerEvent::moved(finger, at, next, t));
            at = next;
        }
        step(&mut driver, 1, true);
        let t = step(&mut driver, 1, false);
        driver.handle_pointer(&PointerEvent::up(finger, at, t));
        step(&mut driver, 12, true);
        bundle.go_home();
        step(&mut driver, 3, false);
    }
    let _ = std::fs::remove_dir_all(dir);
}
