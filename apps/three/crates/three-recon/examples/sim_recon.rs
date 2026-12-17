//! Run the whole pipeline on the simulated phone and score it.
//!
//! `cargo run --release -p three-recon --example sim_recon -- walk|turn OUT_DIR [fast]`
use std::f32::consts::TAU;

use three_core::{CaptureMode, Intrinsics, Pose, RgbImage, Vec3};
use three_recon::{orbit_pose, raster, ReconOptions, Reconstructor, Role};
use three_sim::{SimOptions, SimPhone, Subject};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mode = if args.get(1).map(String::as_str) == Some("turn") {
        CaptureMode::TurnInPlace
    } else {
        CaptureMode::WalkAround
    };
    let out = args.get(2).cloned().unwrap_or_else(|| "recon-out".into());
    let fast = args.get(3).map(String::as_str) == Some("fast");
    std::fs::create_dir_all(&out).unwrap();
    let mut so = SimOptions::default();
    let mut ro = ReconOptions::new(mode);
    if fast {
        so.color = (180, 240);
        so.ring_seconds = 12.0;
        so.fps = 8.0;
        ro.atlas_size = 2048;
        ro.triangles = 30_000;
        ro.fuse_every = 1;
    }
    let mut phone = SimPhone::new(mode, so);
    let mut rec = Reconstructor::new(ro);
    let t0 = std::time::Instant::now();
    let (mut worst_rot, mut worst_tr, mut lost) = (0.0f32, 0.0f32, 0);
    let mut sum_tr = 0.0;
    let mut n = 0;
    // Truth of the first capture frame: the capture model frame is the
    // device world at that moment, which drift has already moved.
    let mut first: Option<(Pose, Pose)> = None;
    let mut first_world: Option<Pose> = None;
    while let Some((frame, truth)) = phone.next_frame() {
        let role = if truth.phase == 0 {
            Role::Loop
        } else {
            Role::Capture
        };
        let device = frame.pose;
        if let Some(rep) = rec.push(frame, role) {
            if first.is_none() {
                first = Some((truth.camera_in_subject(), rep.pose));
                // True world from the device's world at the first frame.
                first_world = Some(truth.camera.compose(&device.inverse()));
            }
            if !rep.tracked {
                lost += 1;
                continue;
            }
            // Error of the camera relative to the subject, up to the fixed
            // offset of the first frame (the model frame's origin).
            let (t_cam0, m_cam0) = first.unwrap();
            let truth_rel = t_cam0.inverse().compose(&truth.camera_in_subject());
            let est_rel = m_cam0.inverse().compose(&rep.pose);
            let (r, t) = est_rel.delta(&truth_rel);
            worst_rot = worst_rot.max(r);
            worst_tr = worst_tr.max(t);
            sum_tr += t;
            n += 1;
            let _ = device;
        }
    }
    let track_s = t0.elapsed().as_secs_f32();
    println!(
        "tracked {} frames ({} lost) in {:.1}s; coverage {:.0}%",
        rec.tracked_frames(),
        lost,
        track_s,
        rec.coverage() * 100.0
    );
    println!(
        "tracking error vs truth: mean {:.1} mm, worst {:.1} mm / {:.2}°",
        sum_tr / n as f32 * 1000.0,
        worst_tr * 1000.0,
        worst_rot.to_degrees()
    );
    let t1 = std::time::Instant::now();
    let rec = rec
        .finish(&mut |stage, f| {
            if f == 0.0 {
                eprintln!("  {stage:?}…");
            }
        })
        .expect("reconstruction");
    println!("finish in {:.1}s", t1.elapsed().as_secs_f32());
    let m = &rec.moment;
    println!(
        "mesh: {} triangles, atlas {}², loop: {}, coverage {:.0}%",
        m.mesh.triangle_count(),
        m.mesh.atlas.width,
        m.front_loop.as_ref().map(|l| l.frames.len()).unwrap_or(0),
        m.provenance.coverage * 100.0
    );
    // Accuracy vs the true shape: map model vertices back to subject space.
    // capture-model frame == subject frame up to the first frame's offset
    // between estimated and true camera.
    let (t_cam0, m_cam0) = first.unwrap();
    let model_to_subject = t_cam0
        .compose(&m_cam0.inverse())
        .compose(&rec.model_from_capture.inverse());
    let subject = Subject::new(three_sim::Expression::HOLD);
    let mut errs: Vec<f32> = m
        .mesh
        .positions
        .iter()
        .map(|p| {
            subject
                .distance(model_to_subject.apply(Vec3::from_array(*p)))
                .abs()
        })
        .collect();
    errs.sort_by(f32::total_cmp);
    let pct = |q: f32| errs[((errs.len() - 1) as f32 * q) as usize] * 1000.0;
    println!(
        "surface accuracy vs truth: median {:.1} mm, 90% {:.1} mm, 99% {:.1} mm",
        pct(0.5),
        pct(0.9),
        pct(0.99)
    );
    if let Some(env) = &m.surroundings {
        let to_world = first_world
            .unwrap()
            .compose(&rec.model_from_capture.inverse());
        let mut e: Vec<f32> = env
            .positions
            .iter()
            .map(|p| {
                three_sim::Scene::surroundings_distance(to_world.apply(Vec3::from_array(*p))).abs()
            })
            .collect();
        e.sort_by(f32::total_cmp);
        let q = |f: f32| e[((e.len() - 1) as f32 * f) as usize] * 1000.0;
        let (lo, hi) = env.bounds();
        println!(
            "surroundings: {} triangles, atlas {}², extent {:.1}×{:.1}×{:.1} m; accuracy median {:.1} mm, 90% {:.1} mm",
            env.triangle_count(),
            env.atlas.width,
            hi.x - lo.x,
            hi.y - lo.y,
            hi.z - lo.z,
            q(0.5),
            q(0.9)
        );
        std::fs::write(format!("{out}/env-atlas.ppm"), env.atlas.to_ppm()).unwrap();
    } else {
        println!("surroundings: none");
    }
    std::fs::write(format!("{out}/poster.ppm"), m.poster.to_ppm()).unwrap();
    std::fs::write(format!("{out}/atlas.ppm"), m.mesh.atlas.to_ppm()).unwrap();
    let k = Intrinsics::from_hfov(300, 400, 0.82);
    for i in 0..8 {
        let yaw = i as f32 / 8.0 * TAU;
        let pose = orbit_pose(
            m.home.target,
            m.home.distance,
            yaw,
            if i % 2 == 0 { -0.1 } else { 0.35 },
        );
        let img: RgbImage = raster::render_layers(
            &[Some(&m.mesh), m.surroundings.as_ref()],
            &pose,
            &k,
            [24, 24, 28],
        );
        std::fs::write(format!("{out}/view-{i}.ppm"), img.to_ppm()).unwrap();
    }
    // A close-up of the chest and face, for texture detail.
    let kc = Intrinsics::from_hfov(400, 400, 0.5);
    let close = orbit_pose(m.home.target + Vec3::new(0.0, 0.25, 0.0), 0.9, 0.35, -0.05);
    std::fs::write(
        format!("{out}/closeup.ppm"),
        raster::render_layers(
            &[Some(&m.mesh), m.surroundings.as_ref()],
            &close,
            &kc,
            [24, 24, 28],
        )
        .to_ppm(),
    )
    .unwrap();
    // Wide: the subject in its place.
    let kw = Intrinsics::from_hfov(480, 360, 1.25);
    for (i, yaw) in [0.0f32, 1.2, 2.6, 4.4].iter().enumerate() {
        let pose = orbit_pose(m.home.target, m.home.distance * 1.25, *yaw, 0.18);
        std::fs::write(
            format!("{out}/wide-{i}.ppm"),
            raster::render_layers(
                &[Some(&m.mesh), m.surroundings.as_ref()],
                &pose,
                &kw,
                [24, 24, 28],
            )
            .to_ppm(),
        )
        .unwrap();
    }
    println!("renders in {out}/");
}
