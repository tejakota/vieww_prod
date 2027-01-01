//! A conversation, frame by frame: `cargo run --example reel -- DIR`, thirty
//! PNGs a second.

use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use cheyi::pretend::Pretend;
use cheyi::vault::Vault;
use cheyi::when::Now;
use cheyi::{attach, build, Motion, World, GROUND};
use vieww::foundation::{Offset, PointerEvent, PointerId, Size};
use vieww::FrameDriver;
use vieww_paint::native::NativeRenderer;

const SIZE: Size = Size { width: 390.0, height: 844.0 };

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let out = std::env::args().nth(1).unwrap_or_else(|| "reel".into());
    std::fs::create_dir_all(&out)?;
    let mut driver = FrameDriver::new(SIZE);
    let phone = Pretend::new();
    phone.slow.set(16);
    let now = Now::at(2026, 12, 31, 13, 30);
    let mut vault = Vault::default();
    for t in ["call Amma at 5", "pay the electricity bill"] {
        cheyi::brain::hear(&mut vault, t, now);
    }
    // What is said, a word at a time, as a recogniser hears it.
    let speak = |words: &str| {
        let all: Vec<&str> = words.split(' ').collect();
        let mut ears = phone.ears.borrow_mut();
        for n in 1..=all.len() {
            for loud in [7, 3] {
                ears.push_back(format!("wait|{loud}|{}", all[..n].join(" ")));
            }
        }
        ears.push_back(format!("done|0|{words}"));
    };
    let world = World { vault, phone: Rc::new(phone.clone()), wire: Arc::new(cheyi::cloud::Direct), clock: Rc::new(move || now), live: false };
    let app = build(driver.elements().runtime(), Motion::Still, world);
    cheyi::flesh::prepare(cheyi::flesh::Build::Woman);
    cheyi::flesh::prepare(cheyi::flesh::Build::Man);
    let welcome = cheyi::splash::around(driver.elements().runtime(), std::path::Path::new("/nonexistent"), &Default::default(), Duration::ZERO);
    driver.set_around(Some(welcome));
    attach(&mut driver, &app);
    std::thread::sleep(Duration::from_millis(400));
    let mut renderer = NativeRenderer::new();
    let mut at = Duration::ZERO;
    let (w, h) = (SIZE.width as u32, SIZE.height as u32);
    for frame in 0..1140_u32 {
        match frame {
            0 => app.greet(cheyi::splash::DURATION.mul_f32(0.9)),
            100 | 240 => {
                speak(if frame == 100 { "remind me to pick up the cake at six" } else { "done with one" });
                let id = PointerId(1);
                let on = Offset::new(180.0, 260.0);
                driver.handle_pointer(&PointerEvent::down(id, on, at));
                driver.handle_pointer(&PointerEvent::up(id, on, at + Duration::from_millis(30)));
            }
            390 => {
                speak("my boss shouted at me today and I feel so small");
                app.back();
                app.listen();
            }
            // Waited for: it goes on listening by itself after it speaks.
            480 => speak("he did it in front of the whole team"),
            760 => app.shaken(),
            // Somebody else's hand.
            850 => {
                app.back();
                app.change(|v, _| v.set(|s| { s.build = cheyi::flesh::Build::Man; s.tone = Some(3); }));
                app.answer(cheyi::brain::Reply::new(cheyi::hand::Gesture::Super, "Super.", "The male hand, a deeper skin tone."));
            }
            910 => {
                app.back();
                app.play(cheyi::hand::Gesture::HighFive);
            }
            970 => app.play(cheyi::hand::Gesture::Shake),
            1030 => app.play(cheyi::hand::Gesture::HeartHands),
            // Out: it waves, and goes.
            1100 => {
                app.back();
            }
            _ => {}
        }
        // The phone turned slowly in the hand that holds it.
        app.sway.set(((frame as f32 / 38.0).sin() * 0.55, (frame as f32 / 61.0).sin() * 0.4));
        for _ in 0..2 {
            at += Duration::from_micros(16_667);
            driver.draw_frame_at(at);
        }
        let (pixels, _) = renderer.render_to_pixels(driver.scene(), w, h, GROUND)?;
        image::RgbaImage::from_raw(w, h, pixels.data().to_vec()).ok_or("bad frame")?.save(format!("{out}/{frame:04}.png"))?;
    }
    Ok(())
}
