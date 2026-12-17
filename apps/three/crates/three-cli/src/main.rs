//! `three` — the 3 app's command line.
//!
//! ```text
//! three sim-capture <walk|turn> <out.3> [--fast]   simulated guided capture → post
//! three inspect <post.3>                            what a post holds
//! three render <post.3> <dir> [frames] [size]       turntable frames (PPM)
//! three seed <store-dir>                            a demo store: people, posts
//! ```
//!
//! `sim-capture` drives the real capture engine and reconstruction with the
//! simulated phone and its synthetic test subject; the post it writes says
//! `depth_source=synthetic-test` forever.

use std::process::ExitCode;

use three_capture::{CapturePlan, CaptureSession, Phase};
use three_core::CaptureMode;
use three_recon::{ReconOptions, Stage};
use three_sim::{SimOptions, SimPhone};
use three_viewer::Viewer;

fn usage() -> ExitCode {
    eprintln!(
        "usage:\n  three sim-capture <walk|turn> <out.3> [--fast]\n  three inspect <post.3>\n  three render <post.3> <dir> [frames=72] [WxH=540x720]\n  three seed <store-dir>"
    );
    ExitCode::from(2)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let r = match args.first().map(String::as_str) {
        Some("sim-capture") if args.len() >= 3 => {
            sim_capture(&args[1], &args[2], args.iter().any(|a| a == "--fast"))
        }
        Some("inspect") if args.len() == 2 => inspect(&args[1]),
        Some("render") if args.len() >= 3 => render(&args[1], &args[2], args.get(3), args.get(4)),
        Some("seed") if args.len() == 2 => seed(&args[1]),
        _ => return usage(),
    };
    match r {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("three: {e}");
            ExitCode::FAILURE
        }
    }
}

fn sim_capture(mode: &str, out: &str, fast: bool) -> Result<(), String> {
    let mode = match mode {
        "walk" => CaptureMode::WalkAround,
        "turn" => CaptureMode::TurnInPlace,
        other => return Err(format!("unknown mode {other:?} (walk or turn)")),
    };
    let bytes = capture_bytes(mode, fast, three_sim::Look::RED_PLAID, 3)?;
    std::fs::write(out, &bytes).map_err(|e| format!("{out}: {e}"))?;
    eprintln!("wrote {out} ({:.1} MB)", bytes.len() as f64 / 1e6);
    Ok(())
}

/// Run a simulated guided capture to a `.3`.
fn capture_bytes(
    mode: CaptureMode,
    fast: bool,
    look: three_sim::Look,
    seed: u64,
) -> Result<Vec<u8>, String> {
    let mut sim = SimOptions {
        look,
        seed,
        ..SimOptions::default()
    };
    let mut ro = ReconOptions::new(mode);
    if fast {
        sim.color = (180, 240);
        sim.fps = 8.0;
        sim.ring_seconds = 14.0;
        ro.atlas_size = 2048;
        ro.triangles = 30_000;
    } else {
        sim.ring_seconds = 16.0;
    }
    let mut phone = SimPhone::new(mode, sim);
    let mut session = CaptureSession::new(CapturePlan::person(mode), ro);
    let mut last_prompt = None;
    let t0 = std::time::Instant::now();
    while let Some((frame, _)) = phone.next_frame() {
        let g = session.push(frame);
        if last_prompt != Some(g.prompt) {
            eprintln!(
                "[{:5.1}s] {:<14} {}",
                t0.elapsed().as_secs_f32(),
                match g.phase {
                    Phase::Aim => "aim".to_string(),
                    Phase::Moment(_) => "moment".to_string(),
                    Phase::Ring(i) =>
                        format!("ring {} {:>3.0}%", i + 1, g.ring_progress(i) * 100.0),
                    Phase::Raise(_) => "raise".to_string(),
                    Phase::Done => "done".to_string(),
                },
                g.prompt.text(mode)
            );
            last_prompt = Some(g.prompt);
        }
    }
    let rec = session
        .finish(&mut |stage, f| {
            if f == 0.0 {
                eprintln!(
                    "[{:5.1}s] {}",
                    t0.elapsed().as_secs_f32(),
                    match stage {
                        Stage::Fusing => "fusing depth…",
                        Stage::Meshing => "meshing…",
                        Stage::Surroundings => "fusing the surroundings…",
                        Stage::Texturing => "painting the texture…",
                        Stage::Finishing => "placing the moment…",
                    }
                );
            }
        })
        .map_err(|e| e.to_string())?;
    three_format::encode(&rec.moment).map_err(|e| e.to_string())
}

/// A demo store: five people, four posts captured with the simulated
/// phone (different subjects, both modes), follows, likes and comments.
fn seed(dir: &str) -> Result<(), String> {
    use three_social::journal::Store;
    use three_social::{Applied, Op, UserId};
    let dir = std::path::Path::new(dir);
    let mut st = Store::open(dir).map_err(|e| e.to_string())?;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let people = [
        (
            "teja",
            "Teja Kota",
            "Building 3 — every post a real 3D capture.",
        ),
        ("maya.k", "Maya Kapoor", "Portraits you can walk around."),
        ("kai.lee", "Kai Lee", "Turn-in-place enjoyer."),
        ("rio", "Rio Santos", ""),
        ("ana.m", "Ana M", "photos are flat. this isn't."),
    ];
    let mut ids = Vec::new();
    for (i, (h, n, bio)) in people.iter().enumerate() {
        let at = now - 86_400 * 9 + i as u64 * 60;
        let id = match st
            .apply(Op::SignUp {
                handle: (*h).into(),
                name: (*n).into(),
                at,
            })
            .map_err(|e| e.to_string())?
        {
            Applied::User(id) => id,
            _ => unreachable!(),
        };
        if !bio.is_empty() {
            st.apply(Op::EditProfile {
                user: id,
                name: (*n).into(),
                bio: (*bio).into(),
                private: false,
            })
            .map_err(|e| e.to_string())?;
        }
        ids.push(id);
    }
    let [teja, maya, kai, rio, ana]: [UserId; 5] = ids.try_into().expect("five");
    for (by, who) in [
        (teja, maya),
        (teja, kai),
        (teja, rio),
        (maya, teja),
        (kai, teja),
        (rio, maya),
        (ana, maya),
        (ana, teja),
        (maya, kai),
    ] {
        st.apply(Op::Follow {
            by,
            who,
            at: now - 86_400 * 8,
        })
        .map_err(|e| e.to_string())?;
    }
    let posts = [
        (maya, CaptureMode::WalkAround, three_sim::Look::BLUE_PLAID, "Sunday on the stone bench. Drag me round — the back of my head is in here too. #3d #portrait", 3 * 3600),
        (kai, CaptureMode::TurnInPlace, three_sim::Look::GREEN_CHECK, "Phone on a stand, slow spin on the stool. Turn me around! #turninplace", 7 * 3600),
        (rio, CaptureMode::WalkAround, three_sim::Look::RED_PLAID, "@maya.k taught me the two-ring trick 🙌 #3d", 26 * 3600),
        (teja, CaptureMode::TurnInPlace, three_sim::Look::BLUE_PLAID, "First post on 3. Pinch in on the shirt. #hello", 50 * 3600),
    ];
    let mut post_ids = Vec::new();
    for (i, (who, mode, look, caption, ago)) in posts.iter().enumerate() {
        eprintln!(
            "capturing post {} of {} ({})…",
            i + 1,
            posts.len(),
            mode.tag()
        );
        let bytes = capture_bytes(*mode, true, *look, 11 + i as u64)?;
        let id = st
            .publish(*who, caption, &bytes, now - ago)
            .map_err(|e| e.to_string())?;
        post_ids.push(id);
    }
    let [p_maya, p_kai, p_rio, p_teja]: [three_social::PostId; 4] =
        post_ids.try_into().expect("four");
    let likes = [
        (teja, p_maya),
        (kai, p_maya),
        (rio, p_maya),
        (ana, p_maya),
        (teja, p_kai),
        (maya, p_kai),
        (maya, p_rio),
        (teja, p_rio),
        (maya, p_teja),
        (kai, p_teja),
        (ana, p_teja),
    ];
    for (by, post) in likes {
        st.apply(Op::Like {
            by,
            post,
            at: now - 3000,
        })
        .map_err(|e| e.to_string())?;
    }
    let comments = [
        (teja, p_maya, "the plaid wraps all the way round 🤯"),
        (kai, p_maya, "how is the side profile this clean"),
        (maya, p_kai, "spin speed perfect"),
        (maya, p_teja, "welcome! zoom on the collar"),
        (ana, p_teja, "first of many"),
    ];
    for (by, post, text) in comments {
        st.apply(Op::Comment {
            by,
            post,
            text: text.into(),
            at: now - 2000,
        })
        .map_err(|e| e.to_string())?;
    }
    eprintln!("seeded {}", dir.display());
    Ok(())
}

fn load(path: &str) -> Result<three_core::Moment, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
    three_format::decode(&bytes).map_err(|e| format!("{path}: {e}"))
}

fn inspect(path: &str) -> Result<(), String> {
    let m = load(path)?;
    let p = &m.provenance;
    let (lo, hi) = m.mesh.bounds();
    println!("{path}");
    println!(
        "  capture       {} ({})",
        p.mode.tag(),
        p.depth_source.tag()
    );
    println!(
        "  model         {} triangles, {:.2} × {:.2} × {:.2} m",
        m.mesh.triangle_count(),
        hi.x - lo.x,
        hi.y - lo.y,
        hi.z - lo.z
    );
    println!(
        "  texture       {}×{} atlas",
        m.mesh.atlas.width, m.mesh.atlas.height
    );
    println!(
        "  fused         {} depth frames at {:.0} mm",
        p.frames_fused,
        p.voxel_size * 1000.0
    );
    println!(
        "  coverage      {:.0}% of the way round",
        p.coverage * 100.0
    );
    match &m.front_loop {
        Some(l) => println!(
            "  front loop    {} frames at {:.0} fps",
            l.frames.len(),
            l.fps
        ),
        None => println!("  front loop    none"),
    }
    match &m.surroundings {
        Some(e) => {
            let (lo, hi) = e.bounds();
            println!(
                "  surroundings  {} triangles, {:.1} × {:.1} × {:.1} m, {}×{} atlas",
                e.triangle_count(),
                hi.x - lo.x,
                hi.y - lo.y,
                hi.z - lo.z,
                e.atlas.width,
                e.atlas.height
            );
        }
        None => println!("  surroundings  none (subject only)"),
    }
    if p.depth_source == three_core::DepthSource::Synthetic {
        println!("  note          synthetic test data — not a capture of a real person");
    }
    Ok(())
}

fn render(
    path: &str,
    dir: &str,
    frames: Option<&String>,
    size: Option<&String>,
) -> Result<(), String> {
    let m = load(path)?;
    let n: usize = frames
        .map(|f| f.parse().map_err(|_| "frames must be a number"))
        .transpose()?
        .unwrap_or(72);
    let (w, h) = match size {
        Some(s) => {
            let (a, b) = s.split_once('x').ok_or("size is WxH")?;
            (
                a.parse().map_err(|_| "bad width")?,
                b.parse().map_err(|_| "bad height")?,
            )
        }
        None => (540u32, 720u32),
    };
    std::fs::create_dir_all(dir).map_err(|e| format!("{dir}: {e}"))?;
    let mut v = Viewer::new(&m, w, h);
    let dt = 1.0 / 24.0;
    for i in 0..n {
        // One full turn, with a gentle bob so the top shows too.
        let u = i as f32 / n as f32;
        v.orbit.yaw = m.home.yaw + u * std::f32::consts::TAU;
        v.orbit.pitch = -m.home.pitch + 0.18 * (u * std::f32::consts::TAU).sin();
        if m.surroundings.is_some() {
            // Stand back a little: the place is part of the picture.
            v.orbit.distance = m.home.distance * 1.3;
        }
        v.tick(&m, dt);
        let img = v.frame(&m);
        std::fs::write(format!("{dir}/frame-{i:04}.ppm"), img.to_ppm())
            .map_err(|e| e.to_string())?;
    }
    eprintln!("{n} frames in {dir}/");
    Ok(())
}
