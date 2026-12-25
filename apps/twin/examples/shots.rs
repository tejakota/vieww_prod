//! Headless PNGs of the eight screens:
//! `cargo run --example shots -- /tmp/twin-shots [width height]`

use std::time::Duration;

use vieww::foundation::Size;
use vieww::FrameDriver;
use vieww_paint::native::NativeRenderer;

use twin::{mount, Motion, Screen, SURFACE};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let out = args.next().unwrap_or_else(|| "twin-shots".to_owned());
    let size = match (args.next(), args.next()) {
        (Some(w), Some(h)) => Size::new(w.parse()?, h.parse()?),
        _ => SURFACE,
    };
    std::fs::create_dir_all(&out)?;
    vieww_render::overflow::forget_reported();
    let mut renderer = NativeRenderer::new();
    let mut driver = FrameDriver::new(size);
    let state = mount(&mut driver, Motion::Still);
    // A twin somebody has been talking to for a while.
    state.change(|life, now| {
        for said in [
            "My name is Teja",
            "my sister lives in pune",
            "i like filter coffee",
            "be more playful",
            "i'm learning to cook",
            "where does my sister live?",
        ] {
            let reply = life.hear(said, now);
            life.answer(reply, now);
        }
        life.set_trait(0, 0.8);
        life.catch_up(now);
    });
    state.walk(0.6);
    let mut now = Duration::ZERO;
    for screen in Screen::ALL {
        state.go(screen);
        // Let the slide finish: a shot is of the screen, not of the way there.
        for _ in 0..90 {
            now += Duration::from_millis(16);
            driver.draw_frame_at(now);
        }
        let (pixels, _) = renderer.render_to_pixels(
            driver.scene(),
            size.width as u32,
            size.height as u32,
            twin::GROUND,
        )?;
        let image = image::RgbaImage::from_raw(
            size.width as u32,
            size.height as u32,
            pixels.data().to_vec(),
        )
        .ok_or("bad frame")?;
        image.save(format!("{out}/{}.png", screen.name()))?;
    }
    println!("done: {out} ({} overflows)", vieww_render::overflow::reported());
    Ok(())
}
