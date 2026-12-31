//! How long a hand takes to draw: `cargo run --release --example speed`.

use std::time::Instant;

use cheyi::flesh::{self, Build, Skin, TONES};
use cheyi::hand::{picture, Gesture, Pose};

fn main() {
    let skin = Skin { build: Build::Woman, tone: TONES[2], henna: true };
    let began = Instant::now();
    flesh::prepare(Build::Woman);
    println!("read and painted in {:?}", began.elapsed());
    for side in [240, 320, 400, 560, 900] {
        let began = Instant::now();
        for i in 0..20_u8 {
            let _ = picture(Pose::of(Gesture::Open).spread(f32::from(i) * 0.1), side, false, &skin);
        }
        println!("{side} px: {:.1} ms", began.elapsed().as_secs_f32() * 50.0);
    }
}
