//! The home screen and every app inside the bundle, as PNGs: `-- OUT_DIR`.
use std::sync::Arc;
use std::time::Duration;

use vieww::foundation::task::NoWaker;
use vieww::paint::native::NativeRenderer;
use vieww::prelude::*;

fn main() {
    // As a run on a phone has it: crisp text.
    vieww::paint::native::set_crisp_text(true);
    let out = std::path::PathBuf::from(std::env::args().nth(1).unwrap_or_else(|| "bundle-shots".into()));
    std::fs::create_dir_all(&out).expect("out dir");
    let (w, h) = (390.0, 844.0);
    let mut driver = FrameDriver::new(Size::new(w, h));
    let dir = std::env::temp_dir().join(format!("vieww-bundle-shots-{}", std::process::id()));
    let bundle = bundle::Bundle::new(driver.elements().runtime(), dir.clone(), Arc::new(NoWaker));
    bundle.show_home(&mut driver);
    let mut renderer = NativeRenderer::new();
    let mut now = Duration::ZERO;
    let mut shot = |driver: &mut FrameDriver, bundle: &bundle::Bundle, name: &str, frames: u32| {
        for _ in 0..frames {
            now += Duration::from_millis(16);
            bundle.frame(driver);
            driver.draw_frame_at(now);
        }
        let (png, _) = renderer.render_to_png(driver.scene(), w as u32, h as u32, bundle::home::GROUND).expect("render");
        std::fs::write(out.join(format!("{name}.png")), png).expect("write");
    };
    shot(&mut driver, &bundle, "0-home", 4);
    for (index, app) in bundle::APPS.iter().enumerate() {
        bundle.go(index);
        shot(&mut driver, &bundle, &format!("{}-{}", index + 1, app.id), 90);
    }
    bundle.go_home();
    shot(&mut driver, &bundle, "7-home-after", 4);
    let _ = std::fs::remove_dir_all(dir);
}
