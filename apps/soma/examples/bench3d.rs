//! How long the body takes to draw, moving and at rest, the scene built once.
use std::time::Instant;

use soma::anatomy::{build_scene, render_frame, Camera, Pose, Vec3};

/// The app's own field of view.
const FOV: f32 = 0.62;

fn main() {
    let db = soma::db::parse();
    let (mut scene, parts, placements) = build_scene(&db);
    let target = Vec3::new(0.0, 0.86, 0.0);
    for (name, w, h) in [("small 240", 240_u32, 514_u32), ("moving 540", 540, 1158), ("settled 1080", 1080, 2316)] {
        for xray in [0.0_f32, 1.0] {
            for moving in [true, false] {
                parts.set_moving(moving);
                let (mut best, mut all) = (f64::MAX, 0.0);
                for turn in 0..8 {
                    let yaw = 0.3 + turn as f32 * 0.4;
                    let camera = Camera::perspective(Vec3::new(target.x + 3.5 * yaw.sin(), target.y + 0.175, target.z + 3.5 * yaw.cos()), target, FOV);
                    let pose = Pose { camera, blur: 0.0, xray, panel: 0.0, pill: 0.0 };
                    let t = Instant::now();
                    let img = render_frame(&mut scene, &parts, &placements, &pose, None, w, h, None);
                    let ms = t.elapsed().as_secs_f64() * 1e3;
                    std::hint::black_box(img);
                    best = best.min(ms);
                    all += ms;
                }
                println!("{name:<13} xray {xray} {}: best {best:6.1} ms, mean {:6.1} ms", if moving { "moving mesh" } else { "full mesh  " }, all / 8.0);
            }
        }
    }
}
