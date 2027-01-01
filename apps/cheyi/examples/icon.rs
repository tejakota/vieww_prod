//! The mark the app icon is made from: `cargo run --example icon`, then
//! `python3 ci/lib/app_icons.py write cheyi` from the repository's root.

use cheyi::flesh::{Build, Skin, TONES};
use cheyi::hand::{self, Gesture, Pose};

const SIDE: u32 = 1024;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let skin = Skin { build: Build::Woman, tone: TONES[2], henna: true };
    // Drawn larger and brought down: an icon has no second frame to look
    // better in.
    let drawn = hand::picture(Pose::of(Gesture::Super), SIDE as usize * 2, false, &skin);
    let large = image::RgbaImage::from_raw(SIDE * 2, SIDE * 2, drawn.pixels().to_vec()).ok_or("bad size")?;
    image::imageops::resize(&large, SIDE, SIDE, image::imageops::FilterType::Triangle).save("icon/mark.png")?;
    println!("icon/mark.png");
    Ok(())
}
