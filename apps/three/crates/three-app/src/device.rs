//! From a phone's camera frame to the [`RgbdFrame`] the capture eats.
//!
//! The arithmetic half of a device adapter, with nothing platform-specific
//! in it, so it is tested on any machine: colour conversion, turning the
//! sensor's landscape picture upright, and the change of camera axes. The
//! half that talks to the operating system is `arkit.rs`.
//!
//! # Turning the picture
//!
//! A phone's sensor is mounted sideways. Held upright, its picture arrives
//! with "down in the scene" along the picture's +x. Everything the person
//! sees (the preview, the dial, the clip that plays on the model) needs it
//! upright, so the frame is turned a quarter clockwise **here**, and the
//! intrinsics and the pose are turned with it. A point in the room then still
//! projects onto the pixel that shows it, which is what the tests check.

use three_core::{
    DepthMap, DepthSource, Intrinsics, Mat3, Pose, RgbImage, RgbdFrame, Tracking, Vec3,
};

/// One camera frame as the device SDK delivers it: sensor-landscape, planar
/// YCbCr (full range, 4:2:0), depth in metres.
#[derive(Debug, Clone, Copy)]
pub struct SensorFrame<'a> {
    pub t: f64,
    pub width: usize,
    pub height: usize,
    pub luma: &'a [u8],
    pub luma_stride: usize,
    /// Interleaved Cb, Cr at half resolution.
    pub chroma: &'a [u8],
    pub chroma_stride: usize,
    /// `fx, fy, cx, cy` for the full-size picture.
    pub k: [f32; 4],
    pub depth: &'a [f32],
    /// 0 low, 1 medium, 2 high. Empty when the SDK gave none.
    pub confidence: &'a [u8],
    pub depth_size: (usize, usize),
    /// Camera-to-world, columns, with the SDK's axes: +x along the picture,
    /// +y **up** the picture, the scene along **−z**.
    pub axes: [[f32; 3]; 3],
    pub position: [f32; 3],
    pub tracking: Tracking,
    pub source: DepthSource,
}

/// How tall the upright colour picture is, at most.
pub const COLOR_HEIGHT: usize = 720;

/// The upright, portrait frame.
#[must_use]
pub fn upright(f: &SensorFrame<'_>) -> RgbdFrame {
    // An integer step keeps every output pixel an average of whole sensor
    // pixels: 1920 × 1440 → step 2 → 720 × 960, 3 → 480 × 640.
    let step = f.width.div_ceil(COLOR_HEIGHT).max(1);
    let (sw, sh) = (f.width / step, f.height / step);
    let mut color = RgbImage::new(sh as u32, sw as u32);
    for sy in 0..sh {
        for sx in 0..sw {
            let rgb = average(f, sx * step, sy * step, step);
            color.set((sh - 1 - sy) as u32, sx as u32, rgb);
        }
    }
    let s = 1.0 / step as f32;
    let color_k = turned(f.k.map(|v| v * s), sw, sh);

    let (dw, dh) = f.depth_size;
    let mut depth = DepthMap::new(dh as u32, dw as u32);
    for y in 0..dh {
        for x in 0..dw {
            let i = y * dw + x;
            let d = f.depth.get(i).copied().unwrap_or(0.0);
            let good = d.is_finite() && d > 0.0;
            let c = f.confidence.get(i).copied().unwrap_or(1).min(2);
            depth.set(
                (dh - 1 - y) as u32,
                x as u32,
                if good { d } else { 0.0 },
                if good { c } else { 0 },
            );
        }
    }
    let depth_k = color_k.scaled(dh as u32, dw as u32);

    RgbdFrame {
        t: f.t,
        color,
        color_k,
        depth,
        depth_k,
        pose: pose(&f.axes, f.position),
        tracking: f.tracking,
        source: f.source,
    }
}

/// Intrinsics of a `w × h` picture after a quarter turn clockwise.
fn turned([fx, fy, cx, cy]: [f32; 4], w: usize, h: usize) -> Intrinsics {
    Intrinsics {
        fx: fy,
        fy: fx,
        cx: h as f32 - cy,
        cy: cx,
        width: h as u32,
        height: w as u32,
    }
}

/// SDK axes (x along the sensor, y up, looking down −z) → this app's camera
/// axes for the turned picture (x right, y down, z forward).
fn pose(axes: &[[f32; 3]; 3], position: [f32; 3]) -> Pose {
    let [x, y, z] = axes.map(Vec3::from_array);
    // Sensor picture: right = x, down = −y, forward = −z. Turned clockwise,
    // the picture's right is what was up (y) and its down what was right (x).
    Pose::new(Mat3::from_cols(y, x, -z), Vec3::from_array(position))
}

/// The mean colour of one `step × step` block, BT.601 full range → RGB.
fn average(f: &SensorFrame<'_>, x: usize, y: usize, step: usize) -> [u8; 3] {
    let mut sum = 0u32;
    for dy in 0..step {
        for dx in 0..step {
            sum += u32::from(f.luma[(y + dy) * f.luma_stride + x + dx]);
        }
    }
    let luma = sum as f32 / (step * step) as f32;
    // The chroma sample under the middle of the block.
    let (cx, cy) = ((x + step / 2) / 2, (y + step / 2) / 2);
    let i = cy * f.chroma_stride + cx * 2;
    let cb = f32::from(f.chroma[i]) - 128.0;
    let cr = f32::from(f.chroma[i + 1]) - 128.0;
    [
        luma + 1.402 * cr,
        luma - 0.344_136 * cb - 0.714_136 * cr,
        luma + 1.772 * cb,
    ]
    .map(|v| v.round().clamp(0.0, 255.0) as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: usize = 1440;
    const H: usize = 1080;

    struct Planes {
        luma: Vec<u8>,
        chroma: Vec<u8>,
        depth: Vec<f32>,
    }

    fn planes() -> Planes {
        Planes {
            luma: vec![40; W * H],
            chroma: vec![128; W * H / 2],
            depth: vec![0.0; 256 * 192],
        }
    }

    fn frame(p: &Planes) -> SensorFrame<'_> {
        SensorFrame {
            t: 0.5,
            width: W,
            height: H,
            luma: &p.luma,
            luma_stride: W,
            chroma: &p.chroma,
            chroma_stride: W,
            k: [1000.0, 1010.0, 700.0, 520.0],
            depth: &p.depth,
            confidence: &[],
            depth_size: (256, 192),
            axes: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            position: [0.0; 3],
            tracking: Tracking::Normal,
            source: DepthSource::Lidar,
        }
    }

    /// The whole point: a lit spot in the room must project, through the
    /// turned pose and intrinsics, onto the pixel that shows it — in both
    /// pictures — whatever way the phone is held.
    #[test]
    fn a_point_in_the_room_lands_on_the_pixel_that_shows_it() {
        for (yaw, pitch) in [(0.0f32, 0.0f32), (0.7, -0.3), (-2.1, 0.4)] {
            let r = Mat3::rot_y(yaw).mul_mat(&Mat3::rot_x(pitch));
            let position = Vec3::new(0.4, 1.3, -0.8);
            // Two metres ahead, off to one side, in SDK camera axes.
            let local = Vec3::new(0.5, 0.35, -2.0);
            let world = r.mul_vec(local) + position;
            let mut p = planes();
            let k = [1000.0, 1010.0, 700.0, 520.0];
            let (u, v) = (k[0] * local.x / 2.0 + k[2], k[1] * -local.y / 2.0 + k[3]);
            for dy in 0..9 {
                for dx in 0..9 {
                    p.luma[(v as usize - 4 + dy) * W + u as usize - 4 + dx] = 250;
                }
            }
            let (du, dv) = (u * 256.0 / W as f32, v * 192.0 / H as f32);
            p.depth[dv as usize * 256 + du as usize] = 2.0;

            let mut f = frame(&p);
            f.axes = [
                r.col(0).to_array(),
                r.col(1).to_array(),
                r.col(2).to_array(),
            ];
            f.position = position.to_array();
            let out = upright(&f);

            let cam = out.pose.r.transpose().mul_vec(world - out.pose.t);
            assert!((cam.z - 2.0).abs() < 1e-4, "forward is +z: {cam:?}");
            let (u, v) = out.color_k.project(cam).expect("in front");
            let lit = out.color.get(u as u32, v as u32);
            assert!(lit[0] > 200, "colour at ({u}, {v}) is {lit:?}");
            let (u, v) = out.depth_k.project(cam).expect("in front");
            assert!(
                (out.depth.at(u as u32, v as u32) - 2.0).abs() < 1e-6,
                "depth at ({u}, {v})"
            );
        }
    }

    #[test]
    fn the_picture_comes_out_upright_and_the_right_size() {
        let out = upright(&frame(&planes()));
        assert_eq!((out.color.width, out.color.height), (540, 720));
        assert_eq!((out.color_k.width, out.color_k.height), (540, 720));
        assert_eq!((out.depth.width, out.depth.height), (192, 256));
        assert_eq!(out.color.data.len(), 540 * 720 * 3);
        // The rotation is a rotation, not a mirror.
        let r = out.pose.r;
        assert!((r.col(0).cross(r.col(1)) - r.col(2)).length() < 1e-6);
    }

    #[test]
    fn held_upright_the_scenes_up_is_the_pictures_up() {
        // Portrait: the sensor's +x points at the floor.
        let p = planes();
        let mut f = frame(&p);
        f.axes = [[0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]];
        let out = upright(&f);
        assert!(
            (out.pose.r.col(1) - Vec3::new(0.0, -1.0, 0.0)).length() < 1e-6,
            "image down is world down"
        );
        assert!(
            (out.pose.r.col(0) - Vec3::new(1.0, 0.0, 0.0)).length() < 1e-6,
            "image right is world right"
        );
    }

    #[test]
    fn colour_converts_and_bad_depth_is_no_measurement() {
        let mut p = planes();
        // BT.601 full-range red: Y 76, Cb 85, Cr 255.
        p.luma.fill(76);
        for c in p.chroma.as_chunks_mut::<2>().0 {
            *c = [85, 255];
        }
        p.depth[0] = f32::NAN;
        p.depth[1] = -1.0;
        let out = upright(&frame(&p));
        let [r, g, b] = out.color.get(100, 100);
        assert!(r > 250 && g < 5 && b < 5, "{r} {g} {b}");
        assert_eq!(out.depth.coverage(), 0.0);
    }
}
