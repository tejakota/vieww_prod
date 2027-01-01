//! The welcome's pictures: `cargo run --release --example welcome` writes the
//! ones the app is shipped with, and with a folder a look at every other one.

use cheyi::splash::{draw, FRAMES, SIDE};
use cheyi::vault::Settings;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let strip = draw(&Settings::default().skin(), false);
    let (w, h) = (SIDE as u32, (SIDE * FRAMES) as u32);
    let image = image::RgbaImage::from_raw(w, h, strip).ok_or("bad size")?;
    image.save("assets/splash/namaste.png")?;
    println!("assets/splash/namaste.png");
    Ok(())
}
