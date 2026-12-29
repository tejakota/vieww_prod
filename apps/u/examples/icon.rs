//! The letter and its eye, into `icon/mark.png`: what the launcher icon and
//! Android's launch screen are cut from.
//! `cargo run --example icon && python3 ../../ci/lib/app_icons.py write U`

use vieww::prelude::*;
use vieww_foundation::{Color, Size};
use vieww_paint::native::NativeRenderer;
use vieww_render::FrameDriver;

const SIDE: u32 = 1024;
/// The part of the mark's 108-unit canvas the letter fills, and its middle.
const FILLS: f32 = 62.0;
const MIDDLE: (f32, f32) = (54.0, 52.0);

fn main() -> Result<(), Box<dyn std::error::Error>> {
    #[allow(clippy::cast_precision_loss)]
    let side = SIDE as f32;
    let k = side / FILLS;
    let mut driver = FrameDriver::new(Size::new(side, side));
    driver.set_root(
        Stack::new().children(vec![Positioned::new()
            .left(side / 2.0 - MIDDLE.0 * k)
            .top(side / 2.0 - MIDDLE.1 * k)
            // A moment between two blinks.
            .child(u::mark::mark(108.0 * k, 1.0))
            .into()]),
    );
    driver.draw_frame_at(std::time::Duration::from_millis(16));
    let (png, _) =
        NativeRenderer::new().render_to_png(driver.scene(), SIDE, SIDE, Color::rgba(0, 0, 0, 0))?;
    let icon = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("icon");
    std::fs::create_dir_all(&icon)?;
    std::fs::write(icon.join("mark.png"), png)?;
    Ok(())
}
