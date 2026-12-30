//! Screens full of layers, drawn off screen on this machine's Vulkan driver:
//! `layers_stress [FRAMES] [SEED] [WEIGHT] [KIND]`, WEIGHT times as many
//! shapes; KIND 1 without layers, 2 redrawing only parts of the frame, 3 both.
//!
//! The Adreno 512's 2020 driver (Redmi Note 7) overran its own command
//! memory on frames with much in them, and a layer's passes are what most
//! often puts it there. Pushed to a phone and run from its shell, this says
//! in seconds whether a driver takes such frames:
//!
//! ```text
//! cargo ndk -t arm64-v8a build --release -p vieww-hal --features vulkan --example layers_stress
//! adb push .../layers_stress /data/local/tmp && adb shell /data/local/tmp/layers_stress
//! ```

use vieww_foundation::{BlendMode, Color, ImageFilter, Offset, Path, Rect, Transform};
use vieww_hal::vulkan::{SceneRenderer, VulkanDevice};
use vieww_paint::{Clip, Command, Paint, Scene, Stroke};

/// A small repeatable generator: the same frames for the same seed.
struct Dice(u64);

impl Dice {
    fn below(&mut self, n: u32) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 33) as u32 % n
    }
    fn unit(&mut self) -> f32 {
        self.below(10_000) as f32 / 10_000.0
    }
}

const W: u32 = 1080;
const H: u32 = 2340;

fn shapes(scene: &mut Scene, dice: &mut Dice, within: Rect, count: u32) {
    for _ in 0..count {
        let (w, h) = (
            20.0 + dice.unit() * within.width() * 0.8,
            10.0 + dice.unit() * 160.0,
        );
        let x = within.left + dice.unit() * (within.width() - w).max(1.0);
        let y = within.top + dice.unit() * (within.height() - h).max(1.0);
        let rect = Rect::new(x, y, x + w, y + h);
        let alpha = if dice.below(2) == 0 { 255 } else { 120 };
        let paint = Paint::solid(Color::rgba(
            dice.below(256) as u8,
            dice.below(256) as u8,
            dice.below(256) as u8,
            alpha,
        ));
        let mut clip = Clip::NONE;
        if dice.below(3) == 0 {
            clip.add_rect(rect.inflate(-3.0));
        }
        let transform = Transform::translate(Offset::new(0.0, dice.unit()));
        scene.push_command(match dice.below(4) {
            0 => Command::FillRect {
                rect,
                paint,
                transform,
                clip,
            },
            1 | 2 => Command::FillPath {
                path: Path::rounded_rect(rect, 8.0),
                paint,
                transform,
                clip,
            },
            _ => {
                let mut path = Path::new();
                path.move_to(Offset::new(rect.left, rect.top));
                path.line_to(Offset::new(rect.right, rect.bottom));
                Command::StrokePath {
                    path,
                    stroke: Stroke::new(3.0),
                    paint,
                    transform,
                    clip,
                }
            }
        });
    }
}

fn main() {
    let mut args = std::env::args()
        .skip(1)
        .filter_map(|a| a.parse::<u64>().ok());
    let (frames, seed) = (args.next().unwrap_or(150), args.next().unwrap_or(7));
    #[expect(clippy::cast_possible_truncation, reason = "a small count")]
    let weight = args.next().unwrap_or(1) as u32;
    let kind = args.next().unwrap_or(0);
    let (plain, partial) = (kind & 1 != 0, kind & 2 != 0);
    let device = VulkanDevice::new().expect("a Vulkan device");
    let mut renderer = SceneRenderer::new(&device).expect("the renderer");
    let mut planner = vieww_gpu::Planner::new();
    let mut dice = Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let screen = Rect::new(0.0, 0.0, W as f32, H as f32);
    for frame in 0..frames {
        let mut scene = Scene::default();
        let n = (5 + dice.below(40)) * weight;
        shapes(&mut scene, &mut dice, screen, n);
        let layers = if plain { 0 } else { dice.below(16) };
        for _ in 0..layers {
            let top = dice.unit() * 1800.0;
            let bounds = Rect::new(40.0, top, 1000.0, top + 60.0 + dice.unit() * 480.0);
            scene.push_command(Command::PushLayer {
                bounds,
                alpha: if dice.below(2) == 0 { 1.0 } else { 0.6 },
                blend: if dice.below(2) == 0 {
                    BlendMode::Plus
                } else {
                    BlendMode::Normal
                },
                clip: Clip::NONE,
                filter: ImageFilter::NONE,
            });
            let n = 1 + dice.below(12);
            shapes(&mut scene, &mut dice, bounds, n);
            scene.push_command(Command::PopLayer);
            let n = dice.below(10);
            shapes(&mut scene, &mut dice, screen, n);
        }
        let plan = planner.plan(&scene, W as f32, H as f32);
        if frame % 10 == 0 {
            println!(
                "frame {frame}: {} steps, {} runs",
                plan.steps.len(),
                plan.runs.len()
            );
        }
        let damage: Vec<vieww_gpu::PixelRect> = (0..1 + dice.below(6))
            .map(|i| {
                let top = i as i32 * 380 + dice.below(100) as i32;
                let left = dice.below(300) as i32;
                vieww_gpu::PixelRect {
                    x0: left,
                    y0: top,
                    x1: left + 200 + dice.below(500) as i32,
                    y1: top + 20 + dice.below(240) as i32,
                }
            })
            .collect();
        renderer
            .render_planned_damaged(
                &planner,
                &plan,
                W,
                H,
                Color::rgb(10, 12, 20),
                (partial && frame > 0).then_some(damage.as_slice()),
            )
            .expect("a frame");
    }
    println!("ALL {frames} FRAMES DRAWN");
}
