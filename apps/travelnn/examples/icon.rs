//! The compass, as the splash finishes it, into `icon/mark.png`.
//! `cargo run --example icon && python3 ../../ci/lib/app_icons.py write travelnn`
//! Fails if the splash and ci.toml disagree on the colour behind it.

use vieww::foundation::{Color, Size};
use vieww::FrameDriver;
use vieww_paint::native::NativeRenderer;

const SIDE: u32 = 1024;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let splash = travelnn::splash::splash();
    let ground = splash.ground();
    let hex = format!("#{:02X}{:02X}{:02X}", ground.r, ground.g, ground.b);
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    if !std::fs::read_to_string(folder.join("ci.toml"))?.contains(&format!("ground = \"{hex}\"")) {
        return Err(format!("the splash is on {hex}; say so under [icon] in ci.toml").into());
    }
    #[allow(clippy::cast_precision_loss)]
    let side = SIDE as f32;
    let mut driver = FrameDriver::new(Size::new(side, side));
    driver.set_root(splash.mark(side));
    driver.draw_frame_at(std::time::Duration::from_millis(16));
    let (png, _) = NativeRenderer::new().render_to_png(driver.scene(), SIDE, SIDE, Color::rgba(0, 0, 0, 0))?;
    std::fs::create_dir_all(folder.join("icon"))?;
    std::fs::write(folder.join("icon/mark.png"), png)?;
    println!("icon/mark.png on {hex}");
    Ok(())
}
