//! The guided capture, driven by the simulated phone.

use three_capture::{CapturePlan, CaptureSession, Phase, Prompt};
use three_core::CaptureMode;
use three_recon::ReconOptions;
use three_sim::{SimOptions, SimPhone};

fn small(ring_seconds: f32) -> SimOptions {
    SimOptions {
        color: (120, 160),
        depth: (144, 192),
        fps: 8.0,
        ring_seconds,
        ..SimOptions::default()
    }
}

fn recon(mode: CaptureMode) -> ReconOptions {
    let mut o = ReconOptions::new(mode);
    o.atlas_size = 1024;
    o.triangles = 8_000;
    o.fuse_voxel = 0.008;
    o
}

/// Run a whole simulated capture; return every guidance and the session.
fn run(mode: CaptureMode, sim: SimOptions) -> (Vec<three_capture::Guidance>, CaptureSession) {
    let mut phone = SimPhone::new(mode, sim);
    let mut session = CaptureSession::new(CapturePlan::person(mode), recon(mode));
    let mut log = Vec::new();
    while let Some((frame, _)) = phone.next_frame() {
        log.push(session.push(frame));
    }
    (log, session)
}

#[test]
fn a_good_walk_around_goes_through_every_phase_and_makes_a_model() {
    let (log, session) = run(CaptureMode::WalkAround, small(14.0));
    let phases: Vec<Phase> = log.iter().map(|g| g.phase).collect();
    assert_eq!(
        phases[0],
        Phase::Moment(0.0),
        "aimed at once, the moment starts"
    );
    assert!(phases.iter().any(|p| matches!(p, Phase::Ring(0))));
    assert!(
        phases.iter().any(|p| matches!(p, Phase::Raise(1))),
        "asked to raise the phone"
    );
    assert!(phases.iter().any(|p| matches!(p, Phase::Ring(1))));
    let last = log.last().unwrap();
    assert_eq!(
        last.phase,
        Phase::Done,
        "both rings filled: {:?} / {:?}",
        last.ring_progress(0),
        last.ring_progress(1)
    );
    assert!(log.iter().any(|g| g.prompt == Prompt::RaiseForRingTwo));
    assert!(
        log.iter().all(|g| g.prompt != Prompt::SlowDown),
        "a steady pace never needs slowing"
    );
    let moved = log
        .iter()
        .filter(|g| g.prompt == Prompt::SubjectMoved)
        .count();
    assert!(
        moved <= 1,
        "sway and breathing are not movement ({moved} warnings)"
    );
    let rec = session.finish(&mut |_, _| {}).expect("model");
    let m = &rec.moment;
    assert!(m.mesh.triangle_count() > 3_000);
    assert!(
        m.front_loop.as_ref().is_some_and(|l| l.frames.len() >= 12),
        "the moment became the loop"
    );
    assert!(m.provenance.coverage > 0.9);
    m.mesh.validate().unwrap();
    // The place around them came too: the courtyard reaches metres out.
    let env = m.surroundings.as_ref().expect("surroundings");
    env.validate().unwrap();
    let (lo, hi) = env.bounds();
    assert!(hi.x - lo.x > 3.0 && hi.z - lo.z > 3.0, "{lo:?}..{hi:?}");
}

#[test]
fn a_subject_who_shifts_in_their_seat_is_noticed_and_the_capture_recovers() {
    let mut sim = small(14.0);
    // Shift a third of the way round the first ring.
    sim.fidget_at = Some(sim.loop_seconds + 14.0 / 3.0);
    let (log, session) = run(CaptureMode::WalkAround, sim);
    let moved = log
        .iter()
        .filter(|g| g.prompt == Prompt::SubjectMoved)
        .count();
    assert!(moved >= 1, "the shift is noticed");
    assert!(
        moved <= 4,
        "and then followed, not complained about forever ({moved})"
    );
    assert_eq!(log.last().unwrap().phase, Phase::Done);
    let rec = session.finish(&mut |_, _| {}).expect("model");
    assert!(rec.moment.mesh.triangle_count() > 3_000);
}

#[test]
fn turn_in_place_fills_the_rings_from_a_still_phone() {
    let (log, session) = run(CaptureMode::TurnInPlace, small(14.0));
    let last = log.last().unwrap();
    assert_eq!(
        last.phase,
        Phase::Done,
        "{:?} / {:?}",
        last.ring_progress(0),
        last.ring_progress(1)
    );
    assert!(log.iter().any(|g| g.prompt == Prompt::TurnSlowly));
    let rec = session.finish(&mut |_, _| {}).expect("model");
    // Seen from every side: the model is as deep as it is wide-ish (a
    // front-only relief would be flat).
    let (lo, hi) = rec.moment.mesh.bounds();
    assert!(hi.z - lo.z > 0.5, "depth {} m", hi.z - lo.z);
}

#[test]
fn rushing_round_is_told_to_slow_down_and_fills_nothing_blurred() {
    // One ring in 3 s is 120°/s: far too fast for sharp photos.
    let mut sim = small(3.0);
    sim.ring_seconds = 3.0;
    let (log, session) = run(CaptureMode::WalkAround, sim);
    let slow = log.iter().filter(|g| g.prompt == Prompt::SlowDown).count();
    assert!(slow > 5, "told to slow down ({slow} times)");
    let last = log.last().unwrap();
    assert!(
        last.ring_progress(0) < 0.5,
        "rushed angles do not count: {}",
        last.ring_progress(0)
    );
    assert!(!session.can_finish());
    assert!(
        session.finish(&mut |_, _| {}).is_err(),
        "cannot post a half capture"
    );
}

#[test]
fn moving_during_the_moment_starts_it_again() {
    let mode = CaptureMode::WalkAround;
    let mut phone = SimPhone::new(mode, small(14.0));
    let mut session = CaptureSession::new(CapturePlan::person(mode), recon(mode));
    let (f0, _) = phone.next_frame().unwrap();
    assert_eq!(session.push(f0.clone()).prompt, Prompt::HoldStill);
    // The same frame, but the phone jumped 10 cm sideways.
    let mut moved = f0;
    moved.t = 0.125;
    moved.pose.t.x += 0.1;
    assert_eq!(session.push(moved).prompt, Prompt::MomentRestarted);
    assert_eq!(session.phase(), Phase::Moment(0.0));
}
