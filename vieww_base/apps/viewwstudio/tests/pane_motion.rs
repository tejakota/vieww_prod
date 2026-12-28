//! The panes slide (UX-04).
//!
//! The right pane, the sidebar, the activity bar and the bottom panel used to
//! be `if open { pane }`: on screen in one frame, gone in the next, with
//! everything beside them jumping to fill the space. They open and shut on
//! `vieww_ui_kit::layer::Reveal` now, and these pin the three things that
//! makes true:
//!
//! - with the chrome's motion on (a window), a pane takes frames to shut and
//!   its neighbours follow it the whole way;
//! - headless, where `Studio::chrome_motion` is off, a toggle is still one
//!   frame — which is what every other test in this crate assumes;
//! - a person's reduce-motion preference and a device that may not travel
//!   (`QualityProfile::layer_motion`) each make it one frame in a window too.

use std::time::Duration;

use vieww_foundation::{Cursor, Offset, QualityProfile, Size, TargetPlatform};
use vieww_render::FrameDriver;
use viewwstudio::{Shell, Studio};

const WINDOW: Size = Size::new(1440.0, 900.0);
/// Down the middle of the window, clear of the tab strips and the status bar.
const MIDDLE: f32 = 400.0;

fn shell(motion: bool) -> (FrameDriver, Studio) {
    let mut driver = FrameDriver::new(WINDOW);
    viewwstudio::install(&mut driver);
    let runtime = driver.elements().runtime().clone();
    let studio = Studio::new(&runtime).with_host(TargetPlatform::Linux);
    studio.chrome_motion.set(motion);
    driver.set_root(Shell {
        studio: studio.clone(),
    });
    driver.draw_frame_at(Duration::ZERO);
    (driver, studio)
}

/// Where the seams are at `y`: the left edge of each band in which the
/// pointer takes the column-resize shape. The sidebar's seam, then the right
/// pane's while that pane is in the tree.
fn seams(driver: &FrameDriver, y: f32) -> Vec<f32> {
    let mut found = Vec::new();
    let mut inside = false;
    for x in 0..(WINDOW.width as u32) {
        let here = driver.cursor_at(Offset::new(x as f32, y)) == Cursor::ResizeColumn;
        if here && !inside {
            found.push(x as f32);
        }
        inside = here;
    }
    found
}

/// Draw 60 Hz frames from `*t` until nothing moves, returning the right
/// pane's seam (or `None` once it has gone) at each frame.
fn watch(driver: &mut FrameDriver, t: &mut u64) -> Vec<Option<f32>> {
    let mut seen = Vec::new();
    for _ in 0..240 {
        *t += 16;
        driver.draw_frame_at(Duration::from_millis(*t));
        seen.push(seams(driver, MIDDLE).get(1).copied());
        if !driver.is_animating() && seen.len() > 2 {
            break;
        }
    }
    seen
}

#[test]
fn the_right_pane_slides_shut_and_open_and_the_editor_follows() {
    let (mut driver, studio) = shell(true);
    let mut t = 0;
    watch(&mut driver, &mut t);
    let home = seams(&driver, MIDDLE)[1];

    studio.right_open.set(false);
    let shutting = watch(&mut driver, &mut t);
    let moved: Vec<f32> = shutting.iter().flatten().copied().collect();
    assert!(
        moved.len() >= 6,
        "it takes frames to shut, not one: {shutting:?}"
    );
    assert!(
        moved.windows(2).all(|w| w[1] >= w[0] - 0.5),
        "the seam only ever moves toward the wall: {moved:?}"
    );
    assert!(
        moved.last().unwrap() - home > 200.0,
        "and the editor has followed it most of the way: {moved:?}"
    );
    assert_eq!(
        shutting.last().copied().flatten(),
        None,
        "shut, the pane and its seam are out of the tree"
    );
    assert_eq!(seams(&driver, MIDDLE).len(), 1, "only the sidebar's seam");

    studio.right_open.set(true);
    let opening = watch(&mut driver, &mut t);
    let moved: Vec<f32> = opening.iter().flatten().copied().collect();
    assert!(moved.len() >= 6, "and frames to open: {opening:?}");
    assert!(moved[0] > home + 100.0, "it starts at the wall: {moved:?}");
    let rest = *moved.last().unwrap();
    assert!(
        (rest - home).abs() < 0.5,
        "and comes to rest where it was: {rest} against {home}"
    );
}

#[test]
fn a_pane_turned_round_mid_flight_comes_back_from_where_it_was() {
    let (mut driver, studio) = shell(true);
    let mut t = 0;
    watch(&mut driver, &mut t);
    let home = seams(&driver, MIDDLE)[1];

    studio.right_open.set(false);
    for _ in 0..6 {
        t += 16;
        driver.draw_frame_at(Duration::from_millis(t));
    }
    let midway = seams(&driver, MIDDLE)[1];
    assert!(midway > home + 20.0, "part of the way shut: {midway}");

    studio.right_open.set(true);
    t += 16;
    driver.draw_frame_at(Duration::from_millis(t));
    let next = seams(&driver, MIDDLE)[1];
    assert!(
        (next - midway).abs() < 120.0,
        "no jump back to an end: {midway} then {next}"
    );
    let back = watch(&mut driver, &mut t);
    let rest = back.iter().flatten().last().copied().unwrap();
    assert!((rest - home).abs() < 0.5, "home again: {rest}");
}

#[test]
fn headless_a_toggle_is_still_one_frame() {
    let (mut driver, studio) = shell(false);
    assert_eq!(seams(&driver, MIDDLE).len(), 2);
    studio.right_open.set(false);
    driver.draw_frame_at(Duration::from_millis(16));
    assert_eq!(
        seams(&driver, MIDDLE).len(),
        1,
        "gone in the frame it was shut"
    );
    assert!(!driver.is_animating());
    studio.right_open.set(true);
    driver.draw_frame_at(Duration::from_millis(32));
    assert_eq!(seams(&driver, MIDDLE).len(), 2, "and back in one");
}

#[test]
fn reduce_motion_and_a_device_that_may_not_travel_are_one_frame_in_a_window_too() {
    // A person's preference.
    let (mut driver, studio) = shell(true);
    driver.set_accessibility(vieww_foundation::Accessibility {
        reduce_motion: true,
        ..vieww_foundation::Accessibility::default()
    });
    driver.draw_frame_at(Duration::from_millis(16));
    studio.right_open.set(false);
    driver.draw_frame_at(Duration::from_millis(32));
    assert_eq!(seams(&driver, MIDDLE).len(), 1, "reduce motion: no journey");

    // A device measured dropping frames through a slide.
    let (mut driver, studio) = shell(true);
    driver.set_quality(QualityProfile {
        layer_motion: false,
        ..QualityProfile::HIGH
    });
    driver.draw_frame_at(Duration::from_millis(16));
    studio.right_open.set(false);
    driver.draw_frame_at(Duration::from_millis(32));
    assert_eq!(seams(&driver, MIDDLE).len(), 1, "no travel: no journey");
}

#[test]
fn the_sidebar_and_the_bottom_panel_slide_too() {
    let (mut driver, studio) = shell(true);
    let mut t = 0;
    watch(&mut driver, &mut t);
    let sidebar_seam = seams(&driver, MIDDLE)[0];

    // The sidebar collapses to a width of zero; its seam walks to the wall.
    studio.sidebar_width.set(0.0);
    let mut walked = Vec::new();
    for _ in 0..240 {
        t += 16;
        driver.draw_frame_at(Duration::from_millis(t));
        walked.push(seams(&driver, MIDDLE)[0]);
        if !driver.is_animating() && walked.len() > 2 {
            break;
        }
    }
    let distinct = walked
        .windows(2)
        .filter(|w| (w[0] - w[1]).abs() > 0.5)
        .count();
    assert!(distinct >= 5, "the sidebar shuts over frames: {walked:?}");
    assert!(
        sidebar_seam - walked.last().unwrap() > 200.0,
        "all the way: {walked:?}"
    );

    // The bottom panel: while its body is shutting, frames are still owed.
    studio.panel_open.set(false);
    t += 16;
    driver.draw_frame_at(Duration::from_millis(t));
    assert!(driver.is_animating(), "the panel's body is on its way down");
    let mut frames = 0;
    while driver.is_animating() && frames < 240 {
        frames += 1;
        t += 16;
        driver.draw_frame_at(Duration::from_millis(t));
    }
    assert!((3..120).contains(&frames), "and arrives: {frames} frames");
}

/// What a frame of the right pane sliding shut costs on this machine: the
/// build, the layout (the editor reflows every frame) and a whole-window
/// raster on the CPU, with the effects on and off.
///
/// A measurement, not a gate — see `docs/UX-RULES.md`. Run it in release:
///
/// ```console
/// cargo test -p viewwstudio --release --test pane_motion -- --ignored --nocapture
/// ```
#[test]
#[ignore = "a measurement for real hardware: run in release with --ignored --nocapture"]
fn measure_the_right_pane_sliding() {
    use std::time::Instant;
    use vieww_paint::native::NativeRenderer;
    for (w, h) in [(1440.0, 900.0), (1920.0, 1080.0)] {
        for (level, profile) in [
            ("full", QualityProfile::HIGH),
            ("lean", QualityProfile::HIGH.without_effects()),
        ] {
            let mut driver = FrameDriver::new(Size::new(w, h));
            viewwstudio::install(&mut driver);
            let runtime = driver.elements().runtime().clone();
            let studio = Studio::new(&runtime).with_host(TargetPlatform::Linux);
            studio.chrome_motion.set(true);
            driver.set_root(Shell {
                studio: studio.clone(),
            });
            driver.set_quality(profile);
            let mut t = 0;
            watch(&mut driver, &mut t);
            let mut renderer = NativeRenderer::new();
            let ground = vieww_foundation::Color::rgba(0, 0, 0, 255);
            let _ = renderer.render_to_pixels(driver.scene(), w as u32, h as u32, ground);
            studio.right_open.set(false);
            let mut costs = Vec::new();
            for _ in 0..40 {
                t += 16;
                let started = Instant::now();
                driver.draw_frame_at(Duration::from_millis(t));
                let _ = renderer.render_to_pixels(driver.scene(), w as u32, h as u32, ground);
                costs.push(started.elapsed());
            }
            costs.sort();
            let ms = |d: Duration| d.as_secs_f64() * 1000.0;
            let late = costs.iter().filter(|c| ms(**c) > 16.667).count();
            eprintln!(
                "MEASURE studio right pane {w}x{h} {level}: p50 {:.1} ms, p95 {:.1} ms, worst {:.1} ms, {late} of {} frames over 16.7 ms",
                ms(costs[costs.len() / 2]),
                ms(costs[costs.len() * 95 / 100]),
                ms(*costs.last().unwrap()),
                costs.len()
            );
        }
    }
}

/// The command palette eases in and out: it is in the tree the frame it is
/// opened, stays there while it leaves, and is gone once it has — and
/// headless it is simply there or not.
#[test]
fn the_palette_eases_in_and_out() {
    let said = |driver: &mut FrameDriver| {
        driver
            .elements()
            .debug_tree()
            .contains("CommandPaletteBody")
    };
    let (mut driver, studio) = shell(true);
    let mut t = 0;
    watch(&mut driver, &mut t);
    assert!(!said(&mut driver));

    studio.palette_open.set(true);
    t += 16;
    driver.draw_frame_at(Duration::from_millis(t));
    assert!(said(&mut driver), "there the frame it is opened");
    assert!(driver.is_animating(), "and on its way in");
    watch(&mut driver, &mut t);

    studio.palette_open.set(false);
    t += 16;
    driver.draw_frame_at(Duration::from_millis(t));
    assert!(said(&mut driver), "still drawn while it leaves");
    let mut frames = 0;
    while driver.is_animating() && frames < 120 {
        frames += 1;
        t += 16;
        driver.draw_frame_at(Duration::from_millis(t));
    }
    assert!(
        (3..60).contains(&frames),
        "it takes frames to leave: {frames}"
    );
    t += 16;
    driver.draw_frame_at(Duration::from_millis(t));
    assert!(!said(&mut driver), "and is out of the tree once it has");

    // Headless: there or not, in the frame it changes.
    let (mut driver, studio) = shell(false);
    studio.palette_open.set(true);
    driver.draw_frame_at(Duration::from_millis(16));
    assert!(said(&mut driver));
    assert!(!driver.is_animating());
    studio.palette_open.set(false);
    driver.draw_frame_at(Duration::from_millis(32));
    assert!(!said(&mut driver));
}

// ─── Everything that floats (UX-04) ──────────────────────────────────────

/// Whether the element tree has `marker` in it.
fn drawn(driver: &mut FrameDriver, marker: &str) -> bool {
    driver.elements().debug_tree().contains(marker)
}

/// One 60 Hz frame.
fn frame(driver: &mut FrameDriver, t: &mut u64) {
    *t += 16;
    driver.draw_frame_at(Duration::from_millis(*t));
}

/// Frames until nothing moves.
fn rest(driver: &mut FrameDriver, t: &mut u64) -> usize {
    let mut frames = 0;
    while driver.is_animating() && frames < 240 {
        frames += 1;
        frame(driver, t);
    }
    frames
}

/// `open` puts a layer on screen and `close` takes it away. With the chrome's
/// motion on it eases in, is still drawn while it leaves, and is out of the
/// tree once it has left; headless it is there or not in the frame it changes.
fn eases(what: &str, marker: &str, open: impl Fn(&Studio), close: impl Fn(&Studio)) {
    let (mut driver, studio) = shell(true);
    let mut t = 0;
    watch(&mut driver, &mut t);
    assert!(
        !drawn(&mut driver, marker),
        "{what}: not there to begin with"
    );

    open(&studio);
    frame(&mut driver, &mut t);
    assert!(
        drawn(&mut driver, marker),
        "{what}: there the frame it opens"
    );
    assert!(driver.is_animating(), "{what}: and on its way in");
    let arriving = rest(&mut driver, &mut t);
    assert!(
        (3..60).contains(&arriving),
        "{what}: it takes frames to arrive: {arriving}"
    );

    close(&studio);
    frame(&mut driver, &mut t);
    assert!(
        drawn(&mut driver, marker),
        "{what}: still drawn while it leaves"
    );
    let leaving = rest(&mut driver, &mut t);
    assert!(
        (3..60).contains(&leaving),
        "{what}: it takes frames to leave: {leaving}"
    );
    frame(&mut driver, &mut t);
    assert!(
        !drawn(&mut driver, marker),
        "{what}: out of the tree once it has left"
    );
    assert!(!driver.is_animating(), "{what}: gone, it costs no frames");

    // Headless: there or not, in the frame it changes.
    let (mut driver, studio) = shell(false);
    open(&studio);
    driver.draw_frame_at(Duration::from_millis(16));
    assert!(
        drawn(&mut driver, marker),
        "{what}: headless, there at once"
    );
    assert!(!driver.is_animating(), "{what}: headless, nothing is owed");
    close(&studio);
    driver.draw_frame_at(Duration::from_millis(32));
    assert!(
        !drawn(&mut driver, marker),
        "{what}: headless, gone at once"
    );
}

#[test]
fn the_menus_ease_in_and_out() {
    use viewwstudio::command::Menu;
    eases(
        "a menu",
        "Floating",
        |studio| studio.open_menu(Some(Menu::File)),
        |studio| studio.open_menu(None),
    );
}

#[test]
fn the_context_menu_eases_in_and_out() {
    eases(
        "the context menu",
        "Floating",
        |studio| {
            studio.open_context_menu(Offset::new(300.0, 300.0), std::path::PathBuf::from("a.rs"));
        },
        Studio::close_context_menu,
    );
}

#[test]
fn the_dialogs_ease_in_and_out() {
    // The card itself, not one of the prompts that are always mounted
    // (`NamePromptDialog` and the rest).
    eases(
        "a dialog",
        "─ Dialog ",
        |studio| studio.live_missing.set(true),
        |studio| studio.live_missing.set(false),
    );
    eases(
        "About",
        "─ Dialog ",
        |studio| studio.about.set(true),
        |studio| studio.about.set(false),
    );
}

#[test]
fn the_folder_picker_and_the_welcome_card_ease_in_and_out() {
    eases(
        "the folder picker",
        "Floating",
        Studio::open_picker,
        Studio::close_picker,
    );
    eases(
        "the welcome card",
        "Floating",
        |studio| studio.welcome.set(true),
        |studio| studio.welcome.set(false),
    );
}

#[test]
fn a_tooltip_fades_in_and_the_last_name_fades_out() {
    use viewwstudio::state::View;
    eases(
        "a tooltip",
        "TooltipCard",
        |studio| studio.hovered_view.set(Some(View::Explorer)),
        |studio| studio.hovered_view.set(None),
    );
}

/// A layer on its way out must not take the click that follows the one that
/// dismissed it: the dialog's scrim swallows every click while it is up, and
/// none from the frame it is answered.
#[test]
fn a_dialog_that_is_leaving_takes_no_input() {
    use vieww_foundation::{PointerEvent, PointerId};
    let click = |driver: &mut FrameDriver, t: &mut u64, at: Offset| {
        let now = Duration::from_millis(*t);
        driver.handle_pointer(&PointerEvent::down(PointerId(1), at, now));
        driver.handle_pointer(&PointerEvent::up(
            PointerId(1),
            at,
            now + Duration::from_millis(30),
        ));
        frame(driver, t);
    };
    let (mut driver, studio) = shell(true);
    let mut t = 0;
    watch(&mut driver, &mut t);
    // The simplest thing under a dialog's scrim that answers a click is
    // another layer's scrim, so use two: a dialog over an open menu, whose
    // own scrim shuts it when clicked.
    studio.live_missing.set(true);
    rest(&mut driver, &mut t);
    frame(&mut driver, &mut t);
    let at = Offset::new(700.0, 700.0);

    // Up: the click is swallowed (a menu under it would have been shut).
    studio.open_menu(Some(viewwstudio::command::Menu::File));
    rest(&mut driver, &mut t);
    click(&mut driver, &mut t, at);
    assert!(
        studio.menu_open.get().is_some(),
        "the dialog's scrim took the click, so the menu under it is still open"
    );

    // Answered: from that frame the click goes through to what is under it.
    studio.live_missing.set(false);
    frame(&mut driver, &mut t);
    assert!(
        drawn(&mut driver, "─ Dialog "),
        "it is still on screen, leaving"
    );
    click(&mut driver, &mut t, at);
    assert!(
        studio.menu_open.get().is_none(),
        "the leaving dialog let the click through, and it shut the menu"
    );
}

// ─── Two fingers on a page track (UX-04) ─────────────────────────────────

/// A point over the sidebar's list, clear of the activity bar and the seam.
const OVER_SIDEBAR: Offset = Offset::new(190.0, 420.0);

/// One wheel event of `dx` finger travel at `over`, then the frame it lands
/// in. 12 ms apart, as a trackpad reports.
fn wheel(driver: &mut FrameDriver, t: &mut u64, over: Offset, delta: Offset) -> bool {
    use vieww_foundation::ScrollEvent;
    *t += 12;
    let taken = driver.handle_scroll(&ScrollEvent::new(over, delta, Duration::from_millis(*t)));
    driver.draw_frame_at(Duration::from_millis(*t));
    taken
}

/// The sidebar pages in the tree, by index.
fn sidebar_pages(driver: &mut FrameDriver) -> Vec<usize> {
    let tree = driver.elements().debug_tree();
    (0..viewwstudio::state::View::ALL.len())
        .filter(|index| tree.contains(&format!("sidebar-page-{index}>")))
        .collect()
}

#[test]
fn two_fingers_over_the_sidebar_drag_its_view_and_let_go_onto_the_next() {
    use viewwstudio::state::View;
    let (mut driver, studio) = shell(true);
    let mut t = 0;
    watch(&mut driver, &mut t);
    assert_eq!(studio.view.get(), View::ALL[0]);
    assert_eq!(sidebar_pages(&mut driver), vec![0], "one page at rest");

    // Content dragged left: the next view comes in beside this one.
    for _ in 0..10 {
        assert!(
            wheel(&mut driver, &mut t, OVER_SIDEBAR, Offset::new(-14.0, 0.0)),
            "the track takes a sideways wheel"
        );
    }
    assert_eq!(
        sidebar_pages(&mut driver),
        vec![0, 1],
        "both are on the track while the fingers are down"
    );
    assert_eq!(studio.view.get(), View::ALL[0], "nothing is chosen yet");
    assert!(driver.is_animating());

    // The fingers lift: it was dragged well past a third of the way.
    for _ in 0..12 {
        frame(&mut driver, &mut t);
    }
    assert_eq!(
        studio.view.get(),
        View::ALL[1],
        "let go, onto the next view"
    );
    rest(&mut driver, &mut t);
    frame(&mut driver, &mut t);
    assert_eq!(sidebar_pages(&mut driver), vec![1], "and one page again");
    assert!(!driver.is_animating(), "at rest it costs no frames");

    // And back: content dragged right brings the earlier view in.
    for _ in 0..40 {
        frame(&mut driver, &mut t);
    }
    for _ in 0..10 {
        wheel(&mut driver, &mut t, OVER_SIDEBAR, Offset::new(14.0, 0.0));
    }
    assert_eq!(sidebar_pages(&mut driver), vec![0, 1]);
    for _ in 0..12 {
        frame(&mut driver, &mut t);
    }
    assert_eq!(studio.view.get(), View::ALL[0]);
}

#[test]
fn a_short_swipe_comes_back_and_the_first_view_has_nothing_before_it() {
    use viewwstudio::state::View;
    let (mut driver, studio) = shell(true);
    let mut t = 0;
    watch(&mut driver, &mut t);

    // A nudge, slowly: not a third of the way and not a flick.
    for _ in 0..4 {
        wheel(&mut driver, &mut t, OVER_SIDEBAR, Offset::new(-6.0, 0.0));
        frame(&mut driver, &mut t);
        frame(&mut driver, &mut t);
    }
    assert_eq!(sidebar_pages(&mut driver), vec![0, 1]);
    rest(&mut driver, &mut t);
    frame(&mut driver, &mut t);
    assert_eq!(studio.view.get(), View::ALL[0], "it sprang back");
    assert_eq!(sidebar_pages(&mut driver), vec![0]);

    // Dragged the other way on the first view: there is no view before it.
    for _ in 0..40 {
        frame(&mut driver, &mut t);
    }
    for _ in 0..20 {
        wheel(&mut driver, &mut t, OVER_SIDEBAR, Offset::new(14.0, 0.0));
    }
    assert_eq!(sidebar_pages(&mut driver), vec![0], "nothing comes in");
    rest(&mut driver, &mut t);
    assert_eq!(studio.view.get(), View::ALL[0]);
}

#[test]
fn an_up_and_down_wheel_over_the_sidebar_is_still_the_lists() {
    use viewwstudio::state::View;
    let (mut driver, studio) = shell(true);
    let mut t = 0;
    watch(&mut driver, &mut t);
    for _ in 0..20 {
        // Mostly vertical, with the sideways drift a trackpad always has.
        wheel(&mut driver, &mut t, OVER_SIDEBAR, Offset::new(-3.0, -24.0));
    }
    rest(&mut driver, &mut t);
    assert_eq!(studio.view.get(), View::ALL[0]);
    assert_eq!(sidebar_pages(&mut driver), vec![0]);
}

#[test]
fn headless_a_swipe_still_changes_the_view_in_one_step() {
    use viewwstudio::state::View;
    let (mut driver, studio) = shell(false);
    let mut t = 0;
    let mut changed_at = None;
    for i in 0..12 {
        wheel(&mut driver, &mut t, OVER_SIDEBAR, Offset::new(-14.0, 0.0));
        assert_eq!(sidebar_pages(&mut driver).len(), 1, "one page, always");
        if changed_at.is_none() && studio.view.get() == View::ALL[1] {
            changed_at = Some(i);
        }
        if changed_at.is_none() {
            // (Once the view changes the activity bar's marker moves, which
            // is its own motion and not the track's.)
            assert!(
                !driver.is_animating(),
                "nothing travels, so the swipe owes no frames"
            );
        }
    }
    assert!(changed_at.is_some(), "the swipe chose the next view");
    assert_eq!(
        studio.view.get(),
        View::ALL[1],
        "once: the rest is the same swipe"
    );
}

#[test]
fn the_panel_and_the_right_pane_take_two_fingers_too() {
    use viewwstudio::state::{PanelTab, RightTab};
    let (mut driver, studio) = shell(true);
    let mut t = 0;
    watch(&mut driver, &mut t);
    let was = studio.panel_tab.get().index();
    // Over the bottom panel's body.
    let over_panel = Offset::new(700.0, WINDOW.height - 90.0);
    for _ in 0..12 {
        wheel(&mut driver, &mut t, over_panel, Offset::new(-40.0, 0.0));
    }
    for _ in 0..12 {
        frame(&mut driver, &mut t);
    }
    assert_eq!(
        studio.panel_tab.get(),
        PanelTab::ALL[was + 1],
        "the panel went to the tab beside it"
    );
    rest(&mut driver, &mut t);

    // Over the right pane, under its tab strip.
    let pane = seams(&driver, MIDDLE)[1];
    let over_right = Offset::new(pane + 40.0, 120.0);
    let was = RightTab::ALL
        .iter()
        .position(|tab| *tab == studio.right_tab.get())
        .unwrap();
    for _ in 0..12 {
        wheel(&mut driver, &mut t, over_right, Offset::new(-24.0, 0.0));
    }
    for _ in 0..12 {
        frame(&mut driver, &mut t);
    }
    assert_eq!(studio.right_tab.get(), RightTab::ALL[was + 1]);
}

// ─── Seams: a grip that sees the pointer coming, and panes put away ──────

/// Press on `from`, move by `by` over `ms` milliseconds in sixteen steps,
/// and let go. The first frames are the gesture arena's own (a press is not
/// a drag until its timeout has passed).
fn drag_over(driver: &mut FrameDriver, t: &mut u64, from: Offset, by: Offset, ms: u64) {
    use vieww_foundation::{PointerEvent, PointerId};
    driver.handle_pointer(&PointerEvent::down(
        PointerId(1),
        from,
        Duration::from_millis(*t),
    ));
    driver.draw_frame_at(Duration::from_millis(*t));
    *t += 110;
    driver.draw_frame_at(Duration::from_millis(*t));
    let mut previous = from;
    for step in 1..=16_u64 {
        let k = step as f32 / 16.0;
        let to = Offset::new(from.dx + by.dx * k, from.dy + by.dy * k);
        *t += (ms / 16).max(1);
        driver.handle_pointer(&PointerEvent::moved(
            PointerId(1),
            previous,
            to,
            Duration::from_millis(*t),
        ));
        driver.draw_frame_at(Duration::from_millis(*t));
        previous = to;
    }
    *t += 4;
    driver.handle_pointer(&PointerEvent::up(
        PointerId(1),
        previous,
        Duration::from_millis(*t),
    ));
    driver.draw_frame_at(Duration::from_millis(*t));
}

#[test]
fn a_seam_dragged_to_its_smallest_stays_and_pushed_well_past_shuts_the_pane() {
    use viewwstudio::state::{MIN_PANE, MIN_SIDEBAR};
    let (mut driver, studio) = shell(true);
    let mut t = 0;
    watch(&mut driver, &mut t);
    let seam = seams(&driver, MIDDLE)[0] + 2.0;
    let open = studio.sidebar_width.get();

    // To its smallest and thirty points further, slowly: a resize.
    let by = -(open - MIN_SIDEBAR) - 30.0;
    drag_over(
        &mut driver,
        &mut t,
        Offset::new(seam, MIDDLE),
        Offset::new(by, 0.0),
        900,
    );
    assert_eq!(
        studio.sidebar_width.get(),
        MIN_SIDEBAR,
        "it stops at its smallest size and stays open"
    );
    assert!(!studio.seam_armed.get(), "and nothing is left armed");
    rest(&mut driver, &mut t);

    // From there, a hundred points into the wall: put away.
    let seam = seams(&driver, MIDDLE)[0] + 2.0;
    drag_over(
        &mut driver,
        &mut t,
        Offset::new(seam, MIDDLE),
        Offset::new(-100.0, 0.0),
        900,
    );
    assert_eq!(studio.sidebar_width.get(), 0.0, "pushed well past: shut");
    rest(&mut driver, &mut t);

    // The right pane the same way, and it keeps the width it had.
    let seam = seams(&driver, MIDDLE)
        .last()
        .copied()
        .expect("the right pane's seam")
        + 2.0;
    let width = studio.preview_width.get();
    let by = (width - MIN_PANE) + 120.0;
    drag_over(
        &mut driver,
        &mut t,
        Offset::new(seam, MIDDLE),
        Offset::new(by, 0.0),
        900,
    );
    assert!(!studio.right_open.get(), "pushed into the right wall: shut");
    assert_eq!(
        studio.preview_width.get(),
        width,
        "at the width it had before the drag, for when it is opened again"
    );
    // It slides shut from where the hand left it, without jumping back out.
    let shutting = watch(&mut driver, &mut t);
    let moved: Vec<f32> = shutting.iter().flatten().copied().collect();
    assert!(
        moved.windows(2).all(|w| w[1] >= w[0] - 0.5),
        "the seam only moves toward the wall: {moved:?}"
    );
}

#[test]
fn a_seam_says_when_letting_go_would_shut_the_pane_and_coming_back_unsays_it() {
    use vieww_foundation::{PointerEvent, PointerId};
    use viewwstudio::state::MIN_SIDEBAR;
    let (mut driver, studio) = shell(true);
    let mut t = 0;
    watch(&mut driver, &mut t);
    let seam = seams(&driver, MIDDLE)[0] + 2.0;
    let open = studio.sidebar_width.get();
    let from = Offset::new(seam, MIDDLE);
    let at = |dx: f32| Offset::new(seam + dx, MIDDLE);
    let step = |driver: &mut FrameDriver, t: &mut u64, a: Offset, b: Offset| {
        *t += 30;
        driver.handle_pointer(&PointerEvent::moved(
            PointerId(1),
            a,
            b,
            Duration::from_millis(*t),
        ));
        driver.draw_frame_at(Duration::from_millis(*t));
    };

    driver.handle_pointer(&PointerEvent::down(
        PointerId(1),
        from,
        Duration::from_millis(t),
    ));
    driver.draw_frame_at(Duration::from_millis(t));
    t += 110;
    driver.draw_frame_at(Duration::from_millis(t));

    let to_min = -(open - MIN_SIDEBAR);
    // A drag begins a few points after the press (the arena's slop), and
    // those points are not the pane's: spend them on a small first move and
    // measure what was lost rather than assume it.
    step(&mut driver, &mut t, from, at(-12.0));
    step(&mut driver, &mut t, at(-12.0), at(-24.0));
    step(&mut driver, &mut t, at(-24.0), at(to_min / 2.0));
    let slop = studio.sidebar_width.get() - (open + to_min / 2.0);
    assert!((0.0..=24.0).contains(&slop), "slop {slop}");

    step(&mut driver, &mut t, at(to_min / 2.0), at(to_min - 40.0));
    assert_eq!(studio.sidebar_width.get(), MIN_SIDEBAR);
    assert!(!studio.seam_armed.get(), "a little past is not enough");

    step(&mut driver, &mut t, at(to_min - 40.0), at(to_min - 130.0));
    assert!(studio.seam_armed.get(), "well past: letting go shuts it");
    assert_eq!(
        studio.sidebar_width.get(),
        MIN_SIDEBAR,
        "still open meanwhile"
    );

    // Back toward the pane: the edge waits for the pointer to return to it.
    step(&mut driver, &mut t, at(to_min - 130.0), at(to_min - 30.0));
    assert!(!studio.seam_armed.get(), "come back: it will stay open");
    assert_eq!(studio.sidebar_width.get(), MIN_SIDEBAR);
    step(&mut driver, &mut t, at(to_min - 30.0), at(to_min + 60.0));
    assert!(
        (studio.sidebar_width.get() - (MIN_SIDEBAR + 60.0 + slop)).abs() < 0.5,
        "and the edge is under the pointer again: {} (slop {slop})",
        studio.sidebar_width.get()
    );

    t += 300;
    driver.handle_pointer(&PointerEvent::up(
        PointerId(1),
        at(to_min + 60.0),
        Duration::from_millis(t),
    ));
    driver.draw_frame_at(Duration::from_millis(t));
    assert!(studio.sidebar_width.get() > 0.0, "let go there: open");
}

#[test]
fn a_seam_thrown_into_its_wall_shuts_and_a_fast_resize_elsewhere_does_not() {
    use viewwstudio::state::MIN_SIDEBAR;
    // Fast, but it ends in the middle of its range: a resize.
    let (mut driver, studio) = shell(true);
    let mut t = 0;
    watch(&mut driver, &mut t);
    let seam = seams(&driver, MIDDLE)[0] + 2.0;
    drag_over(
        &mut driver,
        &mut t,
        Offset::new(seam, MIDDLE),
        Offset::new(-30.0, 0.0),
        16,
    );
    assert!(
        studio.sidebar_width.get() > MIN_SIDEBAR,
        "a quick nudge narrower is only narrower: {}",
        studio.sidebar_width.get()
    );

    // Fast, and it reaches the smallest size still moving: thrown.
    let (mut driver, studio) = shell(true);
    let mut t = 0;
    watch(&mut driver, &mut t);
    let seam = seams(&driver, MIDDLE)[0] + 2.0;
    let to_min = studio.sidebar_width.get() - MIN_SIDEBAR;
    drag_over(
        &mut driver,
        &mut t,
        Offset::new(seam, MIDDLE),
        // Past the arena's slop and thirty points more: it arrives at its
        // smallest size still moving, but is not pushed far past it.
        Offset::new(-(to_min + 44.0), 0.0),
        32,
    );
    assert_eq!(
        studio.sidebar_width.get(),
        0.0,
        "thrown into the wall: shut"
    );
}

#[test]
fn the_grip_rises_as_the_pointer_nears_a_seam_and_sits_level_with_it() {
    let (mut driver, _studio) = shell(true);
    let mut t = 0;
    watch(&mut driver, &mut t);
    let seam = seams(&driver, MIDDLE)[0] + 3.0;
    // The grip is the only `Positioned` under the seam's `Near`: count the
    // bars drawn beside the first seam by looking for its clip.
    let grips = |driver: &mut FrameDriver| {
        let tree = driver.elements().debug_tree();
        let mut inside = false;
        let mut count = 0;
        for line in tree.lines() {
            if line.contains("VerticalDivider") {
                inside = true;
            } else if inside && line.contains("Positioned") {
                count += 1;
            } else if inside && line.contains("Flexible") {
                inside = false;
            }
        }
        count
    };
    assert_eq!(grips(&mut driver), 0, "at rest the gutter is only ground");

    // Fifteen points to the side: on its way, the grip is there already.
    assert!(driver.handle_hover(Some(Offset::new(seam + 15.0, 300.0))));
    frame(&mut driver, &mut t);
    assert_eq!(grips(&mut driver), 1, "it shows before the pointer arrives");

    // Far away again: it fades and goes.
    driver.handle_hover(Some(Offset::new(seam + 200.0, 300.0)));
    rest(&mut driver, &mut t);
    frame(&mut driver, &mut t);
    assert_eq!(grips(&mut driver), 0);
    assert!(!driver.is_animating());
}

// ─── A pinch ─────────────────────────────────────────────────────────────

#[test]
fn a_pinch_sizes_the_code_and_over_the_preview_zooms_the_device() {
    let (mut driver, studio) = shell(true);
    let mut t = 0;
    watch(&mut driver, &mut t);
    *studio.pointer.borrow_mut() = Some(driver.pointer_sense().clone());

    // Over the editor: the code grows with the fingers, in half points.
    driver.handle_hover(Some(Offset::new(600.0, 300.0)));
    let was = studio.font_size.get();
    let mut sizes = vec![was];
    for _ in 0..10 {
        if studio.pinch(0.02, false) {
            sizes.push(studio.font_size.get());
        }
    }
    studio.pinch(0.0, true);
    let now = studio.font_size.get();
    assert!(
        (now - was * 1.02_f32.powi(10)).abs() <= 0.5,
        "ten spreads of 2% grow {was} to about {}: {now}",
        was * 1.02_f32.powi(10)
    );
    assert!(
        sizes.windows(2).all(|w| w[1] > w[0]),
        "only larger: {sizes:?}"
    );
    assert!(
        sizes
            .iter()
            .all(|s| (s * 2.0 - (s * 2.0).round()).abs() < 1e-4),
        "in half points: {sizes:?}"
    );
    assert!(
        studio.preview_zoom.get().is_none(),
        "the preview is left alone"
    );

    // It stops at the largest and the smallest size the settings allow.
    for _ in 0..200 {
        studio.pinch(0.05, false);
    }
    studio.pinch(0.0, true);
    assert_eq!(studio.font_size.get(), 32.0);
    for _ in 0..200 {
        studio.pinch(-0.05, false);
    }
    studio.pinch(0.0, true);
    assert_eq!(studio.font_size.get(), 8.0);

    // Over the right pane: the device, and the code is left alone.
    let pane = seams(&driver, MIDDLE)[1];
    driver.handle_hover(Some(Offset::new(pane + 120.0, 300.0)));
    let code = studio.font_size.get();
    for _ in 0..10 {
        studio.pinch(0.03, false);
    }
    studio.pinch(0.0, true);
    let zoom = studio.preview_zoom.get().expect("the preview is zoomed");
    assert!((zoom - 1.03_f32.powi(10)).abs() < 0.02, "{zoom}");
    assert_eq!(studio.font_size.get(), code);
}
