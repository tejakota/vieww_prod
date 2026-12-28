//! Everything fits, from the smallest window the studio allows up.
//!
//! The shell is three resizable panes around an editor, and each pane keeps a
//! smallest size of its own. Add those up and there is a window narrower than
//! their sum — where, before this, the editor was laid out into room it did
//! not have and its tab strip ran under its card's clip, a sidebar dragged to
//! its smallest cut the last word off two of its views, and a window shorter
//! than thirteen icons hid the last of them. The window now has a floor
//! (`ui::fit::MIN_WINDOW`, enforced by the platform), the panes give way in a
//! fixed order above it (`ui::fit`), and this walks every view, tab and
//! overlay at the floor and at the sizes people actually use — with the panes
//! as they open and with every pane dragged to its smallest — asking the one
//! question the layout can answer for itself: did anything overflow.

use std::time::Duration;

use vieww_foundation::{Size, TargetPlatform};
use vieww_render::FrameDriver;
use viewwstudio::state::{PanelTab, RightTab, View, MIN_PANE, MIN_PANEL, MIN_SIDEBAR};
use viewwstudio::ui::fit::MIN_WINDOW;
use viewwstudio::{Shell, Studio};

fn shell(size: Size) -> (FrameDriver, Studio) {
    let mut driver = FrameDriver::new(size);
    viewwstudio::install(&mut driver);
    let runtime = driver.elements().runtime().clone();
    let studio = Studio::new(&runtime).with_host(TargetPlatform::Linux);
    studio.window_size.set(size);
    driver.set_root(Shell {
        studio: studio.clone(),
    });
    driver.draw_frame_at(Duration::ZERO);
    (driver, studio)
}

/// Draw until nothing moves.
fn rest(driver: &mut FrameDriver, t: &mut u64) {
    for _ in 0..240 {
        *t += 16;
        driver.draw_frame_at(Duration::from_millis(*t));
        if !driver.is_animating() {
            break;
        }
    }
}

/// How many layouts overflow with the tree at rest as it is now.
///
/// Measured from a **whole** layout, top down, rather than from whatever was
/// reported while getting here. A frame that changes one pane lays out the
/// subtrees that changed, and a child can be visited with its old
/// constraints before the parent that is about to hand it new ones — which
/// reports an overflow that the same frame then corrects and nothing paints.
/// Resizing the surface by a point and back makes the root lay everything
/// out again, in order, and what that reports is what is on screen.
fn overflowing(driver: &mut FrameDriver, t: &mut u64, size: Size) -> usize {
    rest(driver, t);
    driver.resize(Size::new(size.width + 1.0, size.height + 1.0));
    *t += 16;
    driver.draw_frame_at(Duration::from_millis(*t));
    driver.resize(size);
    vieww_render::overflow::forget_reported();
    *t += 16;
    driver.draw_frame_at(Duration::from_millis(*t));
    vieww_render::overflow::reported()
}

/// Every view, tab and overlay that does not fit at `size`.
fn misfits(size: Size, smallest: bool) -> Vec<String> {
    let mut found = Vec::new();
    every_screen(size, smallest, |driver, t, what| {
        if overflowing(driver, t, size) > 0 {
            found.push(what);
        }
    });
    found
}

/// Walk every view, tab and overlay at `size`, with the panes as they open
/// or (`smallest`) dragged to their smallest sizes, and `check` each.
fn every_screen(
    size: Size,
    smallest: bool,
    mut check: impl FnMut(&mut FrameDriver, &mut u64, String),
) {
    let (mut driver, studio) = shell(size);
    if smallest {
        studio.sidebar_width.set(MIN_SIDEBAR);
        studio.preview_width.set(MIN_PANE);
        studio.panel_height.set(MIN_PANEL);
    }
    let mut t = 0;
    check(&mut driver, &mut t, "the shell as it opens".to_owned());
    for view in View::ALL {
        studio.view.set(view);
        check(&mut driver, &mut t, format!("sidebar: {view:?}"));
    }
    studio.view.set(View::ALL[0]);
    for tab in PanelTab::ALL {
        studio.panel_tab.set(tab);
        check(&mut driver, &mut t, format!("panel: {tab:?}"));
    }
    for tab in RightTab::ALL {
        studio.right_tab.set(tab);
        check(&mut driver, &mut t, format!("right pane: {tab:?}"));
    }
    studio.right_tab.set(RightTab::ALL[0]);
    check(&mut driver, &mut t, "back on the preview".to_owned());

    studio.palette_open.set(true);
    check(&mut driver, &mut t, "the command palette".to_owned());
    studio.palette_open.set(false);
    for menu in viewwstudio::command::Menu::BAR {
        studio.open_menu(Some(menu));
        check(&mut driver, &mut t, format!("menu: {menu:?}"));
    }
    studio.open_menu(None);
    studio.open_picker();
    check(&mut driver, &mut t, "the folder picker".to_owned());
    studio.close_picker();
    studio.welcome.set(true);
    check(&mut driver, &mut t, "the welcome card".to_owned());
    studio.welcome.set(false);
    studio.about.set(true);
    check(&mut driver, &mut t, "About".to_owned());
    studio.about.set(false);
    studio.live_missing.set(true);
    check(&mut driver, &mut t, "a dialog".to_owned());
    studio.live_missing.set(false);

    // The sidebar asked for in a window that cannot hold both panes: it
    // takes the preview's place rather than squeezing the editor.
    studio.fit_prefers_sidebar.set(true);
    check(&mut driver, &mut t, "preferring the sidebar".to_owned());
    studio.fit_prefers_sidebar.set(false);

    // And with the panes put away, one at a time.
    studio.sidebar_width.set(0.0);
    check(&mut driver, &mut t, "sidebar shut".to_owned());
    studio.right_open.set(false);
    check(
        &mut driver,
        &mut t,
        "sidebar and right pane shut".to_owned(),
    );
    studio.panel_open.set(false);
    check(&mut driver, &mut t, "all three shut".to_owned());
    studio.activity_bar_open.set(false);
    check(&mut driver, &mut t, "and the activity bar".to_owned());
}

/// Every view, tab and overlay fits the smallest window the studio allows
/// and the sizes above it, however the panes are sized.
#[test]
fn everything_fits_from_the_smallest_window_up() {
    let mut wrong = Vec::new();
    for size in [
        MIN_WINDOW,
        Size::new(1024.0, 640.0),
        Size::new(1280.0, 720.0),
        Size::new(1366.0, 768.0),
        Size::new(1440.0, 900.0),
        Size::new(1920.0, 1080.0),
    ] {
        for smallest in [false, true] {
            let found = misfits(size, smallest);
            if !found.is_empty() {
                wrong.push(format!(
                    "{}x{}{}: {found:?}",
                    size.width,
                    size.height,
                    if smallest {
                        ", panes at their smallest"
                    } else {
                        ""
                    }
                ));
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "something did not fit (the reports are printed above):\n{}",
        wrong.join("\n")
    );
}

/// At the floor the editor still has its smallest width and one pane beside
/// it, and widening the window brings back what was asked for.
#[test]
fn at_the_floor_the_editor_keeps_its_width_and_a_wider_window_gives_the_panes_back() {
    use viewwstudio::ui::fit::MIN_EDITOR;
    let (mut driver, studio) = shell(MIN_WINDOW);
    let mut t = 0;
    rest(&mut driver, &mut t);
    let fitted = studio.fitted_panes();
    assert!(
        fitted.right.is_some() || fitted.sidebar > 0.0,
        "one pane is still beside the editor: {fitted:?}"
    );
    let spent = fitted.sidebar + fitted.right.unwrap_or(0.0);
    assert!(
        MIN_WINDOW.width - spent >= MIN_EDITOR,
        "and the editor has at least its smallest width: {fitted:?}"
    );
    // What was asked for is untouched…
    assert!(studio.sidebar_width.get() > fitted.sidebar);
    // …so a wider window is simply the shell as it was.
    studio.window_size.set(Size::new(1440.0, 900.0));
    driver.resize(Size::new(1440.0, 900.0));
    rest(&mut driver, &mut t);
    let wide = studio.fitted_panes();
    assert_eq!(wide.sidebar, studio.sidebar_width.get());
    assert_eq!(wide.right, Some(studio.preview_width.get()));
}

/// In a window too narrow for both panes, asking for the one that was put
/// away brings it out and puts the other away — the toggles and the activity
/// bar act on what is drawn, not on what is stored.
///
/// Narrower than the floor on purpose: the platform asks the window manager
/// to keep the window at least `MIN_WINDOW`, and a tiling one, or a snap to
/// a third of the screen, does not have to listen.
#[test]
fn asking_for_the_pane_that_was_put_away_brings_it_out() {
    use viewwstudio::command::Command;
    let (mut driver, studio) = shell(Size::new(800.0, 600.0));
    let mut t = 0;
    rest(&mut driver, &mut t);
    let before = studio.fitted_panes();
    assert!(
        before.right.is_some(),
        "the preview keeps its place: {before:?}"
    );
    assert_eq!(before.sidebar, 0.0, "and the sidebar gave way: {before:?}");

    studio.run(Command::ToggleSidebar);
    rest(&mut driver, &mut t);
    let after = studio.fitted_panes();
    assert!(after.sidebar > 0.0, "asked for: out it comes: {after:?}");
    assert!(
        after.right.is_none(),
        "and the preview gives way: {after:?}"
    );
    assert!(studio.right_open.get(), "without being closed");

    studio.run(Command::ToggleRightPane);
    rest(&mut driver, &mut t);
    let back = studio.fitted_panes();
    assert!(back.right.is_some() && back.sidebar == 0.0, "{back:?}");

    // Drawn and toggled: now it really shuts.
    studio.run(Command::ToggleRightPane);
    rest(&mut driver, &mut t);
    assert!(!studio.right_open.get());
}

/// A finger can press everything in the shell, at the smallest window and an
/// ordinary one: a laptop with a touch screen runs the same studio.
///
/// What counts is `TapTarget::suits_a_finger`, measured by pressing.
#[test]
fn a_finger_can_press_everything() {
    let mut small = std::collections::BTreeMap::<String, String>::new();
    for size in [viewwstudio::ui::fit::MIN_WINDOW, Size::new(1440.0, 900.0)] {
        every_screen(size, false, |driver, t, what| {
            rest(driver, t);
            for target in driver.tap_targets() {
                // A scroll bar is a mouse's: it takes only what lands on it, so
                // that it never eats a press meant for the text beside it, and
                // a finger scrolls by dragging the text itself.
                let bar = viewwstudio::ui::scrollbar::WIDTH;
                let scroll_bar = target.says == "(a picture)"
                    && (target.drawn.width() == bar || target.drawn.height() == bar);
                if !scroll_bar && !target.suits_a_finger() {
                    small
                        .entry(format!("{target:?}"))
                        .or_insert(format!("{}: {what}", size.width));
                }
            }
        });
    }
    assert!(
        small.is_empty(),
        "{} targets a finger cannot reliably press:\n{}",
        small.len(),
        small
            .iter()
            .map(|(target, at)| format!("{at}: {target}"))
            .collect::<Vec<_>>()
            .join("\n")
    );
}
