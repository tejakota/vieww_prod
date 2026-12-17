//! Writes a few simulated frames (colour + depth) as PPM files, for a look.
use three_core::CaptureMode;
use three_sim::{SimOptions, SimPhone};

fn main() {
    let out = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "sim-frames".into());
    std::fs::create_dir_all(&out).unwrap();
    for (mode, name) in [
        (CaptureMode::WalkAround, "walk"),
        (CaptureMode::TurnInPlace, "turn"),
    ] {
        let opts = SimOptions::default();
        let mut phone = SimPhone::new(mode, opts);
        let n = phone.frame_count();
        let picks: Vec<usize> = vec![
            0,
            11,
            20 + n / 8,
            20 + n / 4,
            20 + 3 * n / 8,
            n - n / 4,
            n - 2,
        ];
        let mut i = 0;
        let t0 = std::time::Instant::now();
        while let Some((f, _)) = phone.next_frame() {
            if picks.contains(&i) {
                std::fs::write(format!("{out}/{name}-{i:04}-color.ppm"), f.color.to_ppm()).unwrap();
                let mut d = three_core::RgbImage::new(f.depth.width, f.depth.height);
                for y in 0..f.depth.height {
                    for x in 0..f.depth.width {
                        let z = f.depth.at(x, y);
                        let v = if z > 0.0 {
                            (255.0 * (1.0 - ((z - 0.6) / 2.5).clamp(0.0, 1.0))) as u8
                        } else {
                            0
                        };
                        d.set(x, y, [v, v, v]);
                    }
                }
                std::fs::write(format!("{out}/{name}-{i:04}-depth.ppm"), d.to_ppm()).unwrap();
            }
            i += 1;
            if i > *picks.last().unwrap() {
                break;
            }
        }
        eprintln!(
            "{name}: {} frames rendered in {:.1}s ({} in the full capture)",
            i,
            t0.elapsed().as_secs_f32(),
            n
        );
    }
}
