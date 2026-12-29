//! Each app's mark, as its splash finishes it, into `<app>/icon/mark.png`.
//!
//! ```text
//! cargo run --example icon && python3 ../../ci/lib/app_icons.py write
//! ```
//!
//! The splash is the one drawing of the mark; the icon and the system's launch
//! screen are cut from this picture. Fails if an app's splash and its ci.toml
//! disagree on the colour behind the mark.

use std::path::Path;

use vieww::paint::native::NativeRenderer;
use vieww::prelude::*;
use vieww::FrameDriver;

const SIDE: u32 = 1024;

fn save(app: &str, ground: Color, mark: WidgetNode) {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join(app);
    let hex = format!("#{:02X}{:02X}{:02X}", ground.r, ground.g, ground.b);
    let manifest = std::fs::read_to_string(folder.join("ci.toml")).expect("the app's ci.toml");
    assert!(
        manifest.contains(&format!("ground = \"{hex}\"")),
        "{app}: the splash is on {hex}; say so under [icon] in its ci.toml"
    );
    #[allow(clippy::cast_precision_loss)]
    let mut driver = FrameDriver::new(Size::new(SIDE as f32, SIDE as f32));
    driver.set_root(mark);
    driver.draw_frame_at(std::time::Duration::from_millis(16));
    let (png, _) = NativeRenderer::new()
        .render_to_png(driver.scene(), SIDE, SIDE, Color::rgba(0, 0, 0, 0))
        .expect("the mark renders");
    std::fs::create_dir_all(folder.join("icon")).expect("the icon folder");
    std::fs::write(folder.join("icon/mark.png"), png).expect("mark.png");
    println!("{app}: icon/mark.png on {hex}");
}

fn main() {
    #[allow(clippy::cast_precision_loss)]
    let side = SIDE as f32;
    for (app, splash) in [
        ("bundle", bundle::splash::splash()),
        ("snapsearch", snapsearch::splash::splash()),
        ("soma", soma::splash::splash()),
        ("three", three_app::splash::splash()),
        ("twin", twin::splash::splash()),
        ("upxcale", upxcale::splash::splash()),
    ] {
        save(app, splash.ground(), splash.mark(side));
    }
    // vavlt's splash is its own; the mark in it is this.
    let mark = Icon::new(vavlt_app::ui::icons::vavlt_mark()).size(side).color(Color::WHITE);
    save("vavlt", Color::rgb(0x06, 0x09, 0x12), mark.into());
}
