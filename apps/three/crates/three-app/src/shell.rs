//! The root of the app, the window, and headless snapshots.

use std::path::Path;
use std::rc::Rc;
use std::time::Duration;

use three_capture::{CapturePlan, CaptureSession};
use three_social::journal::Store;
use three_social::UserId;
use vieww::prelude::*;

use crate::kit::*;
use crate::screens;
use crate::state::*;

/// The root: the tab's page and the tab bar, and every pushed screen as a
/// layer that slides in over them and away again.
struct Root {
    ui: Ui,
}

impl std::fmt::Debug for Root {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Root")
    }
}

impl Widget for Root {
    fn debug_name(&self) -> &'static str {
        "root"
    }

    fn kind(&self) -> WidgetKind<'_> {
        WidgetKind::Composed
    }

    fn build(&self, ctx: &vieww::widget::BuildContext) -> WidgetNode {
        use vieww_ui_kit::flow::{Swipe, Toward};
        let ui = &self.ui;
        // The surface first: everything below is laid out for it.
        ui.set_surface(Surface::from(
            &ctx.inherit_or(vieww::ViewMetrics::default()),
            &ctx.inherit_or(vieww::foundation::QualityProfile::HIGH),
            vieww::widget::AccessibilityOf::of(ctx).reduce_motion,
        ));
        let page: WidgetNode = match ui.tab.get() {
            Tab::Home | Tab::Create => screens::home(ui),
            Tab::Explore => screens::explore(ui),
            Tab::Activity => screens::activity(ui),
            Tab::Profile => screens::profile(ui, ui.me, true),
        };
        let base: WidgetNode = Container::new()
            .color(pal::GROUND)
            .child(
                Flex::column()
                    .cross_axis_alignment(CrossAxisAlignment::Stretch)
                    .children(vec![
                        expanded(Clip::rect().child(page)),
                        screens::tab_bar(ui),
                    ]),
            )
            .into();
        let mut layers = vec![base];
        // Every screen on the stack stays mounted under the one on top, so
        // going back uncovers it as it was left rather than building it anew.
        let stack = ui.stack.get();
        let closing = ui.closing.get();
        let instant = ui.inner.instant.get();
        for (depth, screen) in stack.iter().enumerate() {
            let on_top = depth + 1 == stack.len();
            let body: WidgetNode = match screen.clone() {
                Screen::Viewer(p) => screens::viewer(ui, p),
                Screen::Comments(p) => screens::comments(ui, p),
                Screen::Profile(u) => Flex::column()
                    .cross_axis_alignment(CrossAxisAlignment::Stretch)
                    .children(vec![
                        expanded(screens::profile(ui, u, false)),
                        screens::tab_bar(ui),
                    ])
                    .into(),
                Screen::Capture => screens::capture(ui),
                Screen::Processing => screens::processing(ui),
                Screen::Compose => screens::compose(ui),
            };
            // A page is pushed from the right and swiped back; the create
            // flow rises from the bottom. The viewer keeps every drag for
            // turning the model, so it leaves by its button and by Back.
            let (toward, draggable) = match screen {
                Screen::Viewer(_) => (Toward::Right, false),
                Screen::Comments(_) | Screen::Profile(_) => (Toward::Right, true),
                Screen::Capture | Screen::Processing | Screen::Compose => (Toward::Down, false),
            };
            let gone = ui.clone();
            layers.push(
                Positioned::fill()
                    .key(format!("{depth}:{screen:?}"))
                    .child(
                        Swipe::new(toward, Container::new().color(pal::GROUND).child(body))
                            .draggable(draggable)
                            .enter(!instant)
                            .closing(on_top && closing)
                            .on_dismiss(move || gone.pop_now()),
                    )
                    .into(),
            );
        }
        layers.push(
            Positioned::new()
                .left(16.0)
                .right(16.0)
                .bottom(TAB_BAR + surface().bottom + 16.0)
                .child(Center::new().child(screens::toast(ui)))
                .into(),
        );
        Stack::new().fit(StackFit::Expand).children(layers).into()
    }
}

vieww::widget::widget_node_from!(Root);

pub fn root(ui: &Ui) -> WidgetNode {
    Root { ui: ui.clone() }.into()
}

/// Have the frame loop run the scrolling and the tilt.
fn attach(driver: &mut FrameDriver, ui: &Ui) {
    ui.feed_scroll.attach(driver.tickers());
    ui.page_scroll.attach(driver.tickers());
    ui.tilt.attach(driver.tickers());
}

/// The app on `driver`, signed in as `me`: what a window gets, and what a
/// test drives.
pub fn mount(driver: &mut FrameDriver, store: Store, me: UserId) -> Ui {
    let ui = Ui::new(driver.elements().runtime(), store, me);
    attach(driver, &ui);
    driver.set_root(root(&ui));
    ui
}

/// Sign in as the store's owner: the demo store's first account, or — in a
/// fresh store, as on a newly installed phone — a new local account.
pub fn open(store_dir: &Path) -> Result<(Store, UserId), String> {
    let mut store = Store::open(store_dir).map_err(|e| format!("{}: {e}", store_dir.display()))?;
    let found = store
        .social
        .by_handle("teja")
        .map(|u| u.id)
        .or_else(|| store.social.user(UserId(1)).map(|u| u.id));
    let me = match found {
        Some(id) => id,
        None => {
            let at = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);
            match store.apply(three_social::Op::SignUp {
                handle: "you".into(),
                name: "You".into(),
                at,
            }) {
                Ok(three_social::Applied::User(id)) => id,
                Ok(_) => return Err("sign-up made no account".into()),
                Err(e) => return Err(e.to_string()),
            }
        }
    };
    Ok((store, me))
}

/// The app object for a store, and how to mount it once the window exists.
///
/// `splash` is off for a farm run, which measures the app.
fn app_for(
    store_dir: &Path,
    splash: bool,
) -> Result<(vieww_platform_winit::App, impl FnOnce(&mut FrameDriver)), String> {
    let (store, me) = open(store_dir)?;
    let store = std::cell::RefCell::new(Some(store));
    let ui: Rc<std::cell::RefCell<Option<Ui>>> = Rc::new(std::cell::RefCell::new(None));
    let app = vieww_platform_winit::App::new()
        .title("3")
        .size(Size::new(W, H));
    // Frames while something moves, and none while nothing does: a repeating
    // animation nobody reads asks for them for as long as `pump` says a view
    // is turning, a capture is running or a flick is coasting, so the loop
    // draws on the display's own refresh. (It was a thread that slept sixteen
    // milliseconds and woke the loop; see `hosted::Open` for what that cost.)
    let for_hook = Rc::clone(&ui);
    let for_back = Rc::clone(&ui);
    let moving: std::cell::RefCell<Option<vieww::element::Animation<f32>>> = std::cell::RefCell::new(None);
    let app = app
        .before_frame(move |driver| {
            if let Some(u) = for_hook.borrow().as_ref() {
                u.on_display(driver.display_period());
                let busy = u.tick_real();
                let mut moving = moving.borrow_mut();
                match (busy, moving.is_some()) {
                    (true, false) => {
                        let run = driver.animation(vieww::animation::Tween::new(0.0_f32, 1.0), Duration::from_secs(1));
                        run.repeat(true, Duration::ZERO);
                        *moving = Some(run);
                    }
                    (false, true) => *moving = None,
                    _ => {}
                }
            }
        })
        .on_back(move |_driver| for_back.borrow().as_ref().is_some_and(Ui::back));
    let mount = move |driver: &mut FrameDriver| {
        if splash {
            let splash = crate::splash::splash()
                .after(vieww_platform_winit::launch_screen_cover())
                .around(driver.elements().runtime());
            driver.set_around(Some(splash));
        }
        let u = mount(driver, store.borrow_mut().take().expect("one window"), me);
        u.start_sample();
        // The accelerometer only where idle motion is in the device's budget.
        if driver.quality().ambient_motion {
            u.tilt.listen(&*vieww_platform_winit::sensors::device());
        }
        *ui.borrow_mut() = Some(u);
    };
    Ok((app, mount))
}

/// The desktop window.
pub fn window(store_dir: &Path) -> Result<(), String> {
    #[cfg(target_os = "ios")]
    vieww_ui_kit::sense::set_haptics(Rc::new(vieww_platform_winit::mobile_services::IosServices));
    let (app, mount) = app_for(store_dir, true)?;
    app.run(mount).map(|_| ()).map_err(|e| {
        format!("could not open a window ({e}); try `three-app <store> --snapshot <dir>`")
    })
}

/// The phone: the store lives in the app's private files directory.
#[cfg(target_os = "android")]
pub fn android(android: vieww_platform_winit::AndroidApp) -> Result<(), String> {
    vieww_ui_kit::sense::set_haptics(Rc::new(
        vieww_platform_winit::mobile_services::AndroidServices::new(&android),
    ));
    let dir = android
        .internal_data_path()
        .ok_or("no private files directory")?
        .join("three-store");
    let farm = vieww_platform_winit::farm::Farm::from_launch(&android, "three");
    let (app, mount) = app_for(&dir, farm.is_none())?;
    let app = match farm {
        Some(farm) => farm.install(app),
        // Not a farm run: let the framework measure this phone and choose
        // the CPU or the GPU rasteriser (`App::auto_rasterizer`). Nothing
        // asked for the GPU before, so every phone drew on the CPU; on a
        // Galaxy A06 that was 15 frames a second where the GPU path held 40
        // (soma at rest, 2026-12-26). A farm run keeps the path its scenario
        // names.
        None => app.auto_rasterizer(),
    };
    app.run_android(android, mount)
        .map(|_| ())
        .map_err(|e| e.to_string())
}

fn png(
    driver: &mut FrameDriver,
    renderer: &mut vieww::paint::native::NativeRenderer,
    path: &Path,
) -> Result<(), String> {
    let (bytes, _) = renderer
        .render_to_png(driver.scene(), W as u32, H as u32, pal::GROUND)
        .map_err(|e| format!("render: {e}"))?;
    std::fs::write(path, bytes).map_err(|e| format!("{}: {e}", path.display()))
}

/// Render every screen to PNG, headless.
pub fn snapshots(store_dir: &Path, out: &Path) -> Result<usize, String> {
    use vieww::paint::native::NativeRenderer;
    std::fs::create_dir_all(out).map_err(|e| e.to_string())?;
    let (store, me) = open(store_dir)?;
    let mut driver = FrameDriver::new(Size::new(W, H));
    let ui = Ui::new(driver.elements().runtime(), store, me);
    // A snapshot is of a screen, not of the slide that brings it in.
    ui.inner.instant.set(true);
    attach(&mut driver, &ui);
    driver.set_root(root(&ui));
    let mut renderer = NativeRenderer::new();
    let mut clock = 0u64;
    let mut n = 0;
    let mut shot =
        |driver: &mut FrameDriver, ui: &Ui, name: &str, frames: u32| -> Result<(), String> {
            for _ in 0..frames.max(2) {
                ui.pump(1.0 / 20.0);
                clock += 50;
                driver.draw_frame_at(Duration::from_millis(clock));
            }
            png(driver, &mut renderer, &out.join(format!("{name}.png")))?;
            n += 1;
            Ok(())
        };
    shot(&mut driver, &ui, "01-home", 6)?;
    // The feed's post, a little later: it has turned on its own.
    shot(&mut driver, &ui, "02-home-spinning", 30)?;
    let first = ui
        .social(|s| s.feed(ui.me, None, 1).first().map(|v| v.post.id))
        .ok_or("empty feed")?;
    ui.open_viewer(first);
    shot(&mut driver, &ui, "03-viewer-front", 4)?;
    ui.with_full(|v| v.orbit.orbit(H * 0.3, 0.0, H));
    shot(&mut driver, &ui, "04-viewer-turned", 2)?;
    ui.with_full(|v| v.orbit.orbit(H * 0.45, -60.0, H));
    shot(&mut driver, &ui, "05-viewer-back", 2)?;
    ui.with_full(|v| {
        v.orbit.go_home(0.0);
        v.orbit.orbit(-H * 0.15, -40.0, H);
        v.orbit.zoom(2.4, (W * 0.5, H * 0.3), W, H);
    });
    shot(&mut driver, &ui, "06-viewer-zoomed", 2)?;
    ui.pop_now();
    ui.push(Screen::Comments(first));
    shot(&mut driver, &ui, "07-comments", 3)?;
    ui.pop_now();
    ui.go_tab(Tab::Explore);
    shot(&mut driver, &ui, "08-explore", 3)?;
    ui.search
        .set(vieww::foundation::TextEditingValue::new("ma"));
    shot(&mut driver, &ui, "09-search", 3)?;
    ui.search.set(vieww::foundation::TextEditingValue::new(""));
    let maya = ui.social(|s| s.by_handle("maya.k").map(|u| u.id));
    if let Some(m) = maya {
        ui.push(Screen::Profile(m));
        shot(&mut driver, &ui, "10-profile-other", 3)?;
        ui.pop_now();
    }
    ui.go_tab(Tab::Profile);
    shot(&mut driver, &ui, "11-profile-own", 3)?;
    ui.go_tab(Tab::Activity);
    shot(&mut driver, &ui, "12-activity", 3)?;
    // Create: the intro, then a real capture partway, from the simulated phone.
    ui.go_tab(Tab::Home);
    ui.go_tab(Tab::Create);
    shot(&mut driver, &ui, "13-create", 3)?;
    let mode = ui.mode.get();
    let (sim, ro) = crate::capture::demo_options(mode);
    let mut phone = three_sim::SimPhone::new(mode, sim);
    let mut session = CaptureSession::new(CapturePlan::person(mode), ro);
    let mut last = None;
    let mut preview = None;
    for i in 0..80 {
        let Some((f, _)) = phone.next_frame() else {
            break;
        };
        if i == 79 {
            preview = Some(f.color.clone());
        }
        last = Some(session.push(f));
    }
    // Hand it to the screen the way the capture worker does.
    let shared = CaptureShared {
        guidance: last,
        preview,
        ..CaptureShared::default()
    };
    *ui.inner.capture.borrow_mut() = Some(std::sync::Arc::new(std::sync::Mutex::new(shared)));
    shot(&mut driver, &ui, "14-capturing", 3)?;
    *ui.inner.capture.borrow_mut() = None;
    let mut cv = ui.cap.get();
    cv.progress = 0.62;
    cv.stage = "Painting it from the sharpest photos";
    ui.cap.set(cv);
    ui.stack.set(vec![Screen::Processing]);
    shot(&mut driver, &ui, "15-processing", 3)?;
    // Compose, with an existing capture as the draft.
    let media = ui
        .social(|s| s.post(first).map(|p| p.media.clone()))
        .ok_or("post")?;
    let bytes = ui
        .inner
        .store
        .borrow()
        .media(&media)
        .map_err(|e| e.to_string())?;
    let m = three_format::decode(&bytes).map_err(|e| e.to_string())?;
    ui.set_draft(bytes, m);
    ui.caption.set(vieww::foundation::TextEditingValue::new(
        "Golden hour on the bench #3d",
    ));
    shot(&mut driver, &ui, "16-compose", 3)?;
    Ok(n)
}
