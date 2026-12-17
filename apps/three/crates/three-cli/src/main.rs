//! `three` — the 3 app's command line.
//!
//! ```text
//! three sim-capture <walk|turn> <out.3> [--fast]   simulated guided capture → post
//! three inspect <post.3>                            what a post holds
//! three render <post.3> <dir> [frames] [size]       turntable frames (PPM)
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
        "usage:\n  three sim-capture <walk|turn> <out.3> [--fast]\n  three inspect <post.3>\n  three render <post.3> <dir> [frames=72] [WxH=540x720]"
    );
    ExitCode::from(2)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let r = match args.first().map(String::as_str) {
        Some("sim-capture") if args.len() >= 3 => sim_capture(&args[1], &args[2], args.iter().any(|a| a == "--fast")),
        Some("inspect") if args.len() == 2 => inspect(&args[1]),
        Some("render") if args.len() >= 3 => render(&args[1], &args[2], args.get(3), args.get(4)),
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
    let mut sim = SimOptions::default();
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
                    Phase::Ring(i) => format!("ring {} {:>3.0}%", i + 1, g.ring_progress(i) * 100.0),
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
                        Stage::Texturing => "painting the texture…",
                        Stage::Finishing => "placing the moment…",
                    }
                );
            }
        })
        .map_err(|e| e.to_string())?;
    let bytes = three_format::encode(&rec.moment).map_err(|e| e.to_string())?;
    std::fs::write(out, &bytes).map_err(|e| format!("{out}: {e}"))?;
    eprintln!("[{:5.1}s] wrote {out} ({:.1} MB)", t0.elapsed().as_secs_f32(), bytes.len() as f64 / 1e6);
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
    println!("  capture       {} ({})", p.mode.tag(), p.depth_source.tag());
    println!("  model         {} triangles, {:.2} × {:.2} × {:.2} m", m.mesh.triangle_count(), hi.x - lo.x, hi.y - lo.y, hi.z - lo.z);
    println!("  texture       {}×{} atlas", m.mesh.atlas.width, m.mesh.atlas.height);
    println!("  fused         {} depth frames at {:.0} mm", p.frames_fused, p.voxel_size * 1000.0);
    println!("  coverage      {:.0}% of the way round", p.coverage * 100.0);
    match &m.front_loop {
        Some(l) => println!("  front loop    {} frames at {:.0} fps", l.frames.len(), l.fps),
        None => println!("  front loop    none"),
    }
    if p.depth_source == three_core::DepthSource::Synthetic {
        println!("  note          synthetic test data — not a capture of a real person");
    }
    Ok(())
}

fn render(path: &str, dir: &str, frames: Option<&String>, size: Option<&String>) -> Result<(), String> {
    let m = load(path)?;
    let n: usize = frames.map(|f| f.parse().map_err(|_| "frames must be a number")).transpose()?.unwrap_or(72);
    let (w, h) = match size {
        Some(s) => {
            let (a, b) = s.split_once('x').ok_or("size is WxH")?;
            (a.parse().map_err(|_| "bad width")?, b.parse().map_err(|_| "bad height")?)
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
        v.tick(&m, dt);
        let img = v.frame(&m);
        std::fs::write(format!("{dir}/frame-{i:04}.ppm"), img.to_ppm()).map_err(|e| e.to_string())?;
    }
    eprintln!("{n} frames in {dir}/");
    Ok(())
}
