//! The motion receipt: a finger swipes Home to World, a screen is pushed and
//! swiped back, every frame to a PNG.
//! `cargo run --example reel -- /tmp/twin-reel`

use std::time::Duration;

use vieww::foundation::{Offset, PointerEvent, PointerId};
use vieww::FrameDriver;
use vieww_paint::native::NativeRenderer;

use twin::{mount, Motion, Screen, SURFACE};

struct Reel {
    driver: FrameDriver,
    renderer: NativeRenderer,
    now: Duration,
    out: String,
    frame: u32,
}

impl Reel {
    /// One frame, 33 ms on: the receipt plays at thirty a second.
    fn shoot(&mut self) -> Result<(), Box<dyn std::error::Error>> {
        self.now += Duration::from_millis(33);
        self.driver.draw_frame_at(self.now);
        let (w, h) = (SURFACE.width as u32, SURFACE.height as u32);
        let (pixels, _) = self
            .renderer
            .render_to_pixels(self.driver.scene(), w, h, twin::GROUND)?;
        image::RgbaImage::from_raw(w, h, pixels.data().to_vec())
            .ok_or("bad frame")?
            .save(format!("{}/{:03}.png", self.out, self.frame))?;
        self.frame += 1;
        Ok(())
    }

    fn hold(&mut self, frames: u32) -> Result<(), Box<dyn std::error::Error>> {
        for _ in 0..frames {
            self.shoot()?;
        }
        Ok(())
    }

    fn drag(&mut self, from: Offset, to: Offset, frames: u32) -> Result<(), Box<dyn std::error::Error>> {
        let id = PointerId(1);
        self.driver.handle_pointer(&PointerEvent::down(id, from, self.now));
        let mut last = from;
        for step in 1..=frames {
            let t = step as f32 / frames as f32;
            let at = Offset::new(from.dx + (to.dx - from.dx) * t, from.dy + (to.dy - from.dy) * t);
            self.driver
                .handle_pointer(&PointerEvent::moved(id, last, at, self.now + Duration::from_millis(33)));
            self.shoot()?;
            last = at;
        }
        self.driver.handle_pointer(&PointerEvent::up(id, to, self.now));
        Ok(())
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let out = std::env::args().nth(1).unwrap_or_else(|| "twin-reel".to_owned());
    std::fs::create_dir_all(&out)?;
    let mut driver = FrameDriver::new(SURFACE);
    let state = mount(&mut driver, Motion::Ambient);
    let mut reel = Reel { driver, renderer: NativeRenderer::new(), now: Duration::ZERO, out, frame: 0 };
    reel.hold(24)?;
    // A swipe left: Home to World, the page following the finger.
    reel.drag(Offset::new(330.0, 420.0), Offset::new(70.0, 428.0), 8)?;
    reel.hold(22)?;
    // A screen pushed over the tabs, and swiped back.
    state.go(Screen::Friends);
    reel.hold(22)?;
    reel.drag(Offset::new(30.0, 400.0), Offset::new(330.0, 408.0), 8)?;
    reel.hold(18)?;
    // And home again, by the tab bar.
    state.go(Screen::Home);
    reel.hold(26)?;
    println!("{} frames in {}", reel.frame, reel.out);
    Ok(())
}
