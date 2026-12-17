use three_core::{
    CaptureMode, DepthMap, DepthSource, FrontLoop, HomeView, Intrinsics, Moment, Pose, Provenance,
    RgbImage, TexturedMesh, Vec3,
};

use crate::{loop_weight, Viewer};

/// A 0.4 m cube on the floor: front (+z) red, back (−z) blue, sides green,
/// top and bottom grey — each face its own quarter of the atlas.
fn cube() -> TexturedMesh {
    let h = 0.2;
    let faces: [(Vec3, Vec3, Vec3, [u8; 3]); 6] = [
        (Vec3::Z, Vec3::X, Vec3::Y, [220, 30, 30]),
        (-Vec3::Z, -Vec3::X, Vec3::Y, [30, 30, 220]),
        (Vec3::X, -Vec3::Z, Vec3::Y, [30, 200, 30]),
        (-Vec3::X, Vec3::Z, Vec3::Y, [30, 200, 30]),
        (Vec3::Y, Vec3::X, -Vec3::Z, [150, 150, 150]),
        (-Vec3::Y, Vec3::X, Vec3::Z, [150, 150, 150]),
    ];
    let mut atlas = RgbImage::new(96, 64);
    let mut m = TexturedMesh {
        positions: vec![],
        normals: vec![],
        uvs: vec![],
        indices: vec![],
        atlas: RgbImage::new(1, 1),
    };
    for (fi, (n, u, v, col)) in faces.iter().enumerate() {
        let (cx, cy) = ((fi % 3) as u32 * 32, (fi / 3) as u32 * 32);
        for y in cy..cy + 32 {
            for x in cx..cx + 32 {
                atlas.set(x, y, *col);
            }
        }
        let centre = Vec3::new(0.0, h, 0.0) + *n * h;
        let corner = |a: f32, b: f32| centre + *u * (a * h) + *v * (b * h);
        let quad = [
            corner(-1.0, -1.0),
            corner(1.0, -1.0),
            corner(1.0, 1.0),
            corner(-1.0, 1.0),
        ];
        let uv = |a: f32, b: f32| {
            [
                (cx as f32 + 4.0 + a * 24.0) / 96.0,
                (cy as f32 + 4.0 + (1.0 - b) * 24.0) / 64.0,
            ]
        };
        let quv = [uv(0.0, 0.0), uv(1.0, 0.0), uv(1.0, 1.0), uv(0.0, 1.0)];
        for t in [[0, 1, 2], [0, 2, 3]] {
            for k in t {
                m.positions.push(quad[k].to_array());
                m.normals.push(n.to_array());
                m.uvs.push(quv[k]);
                m.indices.push(m.indices.len() as u32);
            }
        }
    }
    m.atlas = atlas;
    m.validate().unwrap();
    m
}

fn moment(with_loop: bool) -> Moment {
    let home = HomeView {
        target: Vec3::new(0.0, 0.2, 0.0),
        distance: 1.5,
        yaw: 0.0,
        pitch: -0.1,
    };
    let front_loop = with_loop.then(|| {
        let pose = Pose::look_at(Vec3::new(0.0, 0.2, 1.2), Vec3::new(0.0, 0.2, 0.0), Vec3::Y);
        let k = Intrinsics::from_hfov(64, 64, 0.8);
        // The loop saw the front face at depth 1.0 m.
        let mut depth = DepthMap::new(32, 32);
        let dk = k.scaled(32, 32);
        for y in 0..32 {
            for x in 0..32 {
                let r = dk.ray(x as f32 + 0.5, y as f32 + 0.5);
                let t = 1.0 / r.z;
                let p = pose.apply(r * t);
                if p.x.abs() <= 0.2 && p.y >= 0.0 && p.y <= 0.4 {
                    depth.set(x, y, 1.0, 2);
                }
            }
        }
        FrontLoop {
            pose,
            k,
            fps: 10.0,
            frames: vec![RgbImage::filled(64, 64, [255, 230, 0]); 3],
            depth,
        }
    });
    Moment {
        mesh: cube(),
        front_loop,
        provenance: Provenance {
            mode: CaptureMode::WalkAround,
            depth_source: DepthSource::Synthetic,
            frames_fused: 1,
            coverage: 1.0,
            voxel_size: 0.005,
        },
        home,
        poster: RgbImage::new(4, 4),
        surroundings: None,
    }
}

fn centre(img: &RgbImage) -> [u8; 3] {
    img.get(img.width / 2, img.height / 2)
}

#[test]
fn the_front_is_red_the_back_is_blue_the_side_is_green() {
    let m = moment(false);
    let mut v = Viewer::new(&m, 160, 160);
    let c = centre(&v.frame(&m));
    assert!(c[0] > 150 && c[2] < 80, "front red: {c:?}");
    v.orbit.orbit(160.0, 0.0, 160.0); // half a turn
    let c = centre(&v.frame(&m));
    assert!(c[2] > 150 && c[0] < 80, "back blue: {c:?}");
    v.orbit.orbit(-80.0, 0.0, 160.0); // a profile
    let c = centre(&v.frame(&m));
    assert!(c[1] > 140 && c[0] < 80, "side green: {c:?}");
}

#[test]
fn empty_space_shows_the_backdrop() {
    let m = moment(false);
    let mut v = Viewer::new(&m, 160, 160);
    let img = v.frame(&m);
    let corner = img.get(2, 2);
    let top = v.backdrop.top;
    assert!(
        (0..3).all(|i| (corner[i] as i32 - top[i] as i32).abs() <= 2),
        "top-left is backdrop: {corner:?}"
    );
}

#[test]
fn the_loop_plays_from_the_front_and_fades_away_from_it() {
    let m = moment(true);
    let mut v = Viewer::new(&m, 160, 160);
    let c = centre(&v.frame(&m));
    assert!(
        c[1] > 180 && c[0] > 180,
        "front: the loop's yellow shows: {c:?}"
    );
    // 45° round: the still model's red, no loop.
    v.orbit.orbit(40.0, 0.0, 160.0);
    assert_eq!(
        loop_weight(
            &v.orbit.pose(),
            m.front_loop.as_ref().unwrap(),
            v.orbit.target
        ),
        0.0
    );
    let c = centre(&v.frame(&m));
    assert!(c[0] > 150 && c[1] < 80, "turned away: red again: {c:?}");
}

#[test]
fn the_loop_never_paints_surfaces_it_did_not_see() {
    let m = moment(true);
    let mut v = Viewer::new(&m, 160, 160);
    // From high above, looking down, near the loop direction in yaw but
    // seeing the top face: the loop camera did not see the top.
    v.orbit.pitch = 1.2;
    v.orbit.distance = 1.2;
    let img = v.frame(&m);
    let top = img.get(80, 80);
    assert!(
        top[1] < 200 || top[0] < 200,
        "the grey top stays grey: {top:?}"
    );
}

#[test]
fn ticking_reports_motion_only_while_something_moves() {
    let m = moment(false);
    let mut v = Viewer::new(&m, 64, 64);
    assert!(!v.tick(&m, 0.016), "still");
    v.orbit.flick(2000.0, 0.0, 64.0);
    assert!(v.tick(&m, 0.016), "spinning");
    let looped = moment(true);
    let mut v = Viewer::new(&looped, 64, 64);
    assert!(
        v.tick(&looped, 0.016),
        "the loop keeps the front view alive"
    );
}
