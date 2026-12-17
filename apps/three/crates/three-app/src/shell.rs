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

pub fn root(ui: &Ui) -> WidgetNode {
    let ui = ui.clone();
    Live::new("root", move || {
        let tab = ui.tab.get();
        let page: WidgetNode = match tab {
            Tab::Home | Tab::Create => screens::home(&ui),
            Tab::Explore => screens::explore(&ui),
            Tab::Activity => screens::activity(&ui),
            Tab::Profile => screens::profile(&ui, ui.me, true),
        };
        let base: WidgetNode = Container::new()
            .color(pal::GROUND)
            .child(
                Flex::column()
                    .cross_axis_alignment(CrossAxisAlignment::Stretch)
                    .children(vec![
                        expanded(Clip::rect().child(page)),
                        screens::tab_bar(&ui),
                    ]),
            )
            .into();
        let mut layers = vec![base];
        if let Some(top) = ui.top() {
            let screen: WidgetNode = match top {
                Screen::Viewer(p) => screens::viewer(&ui, p),
                Screen::Comments(p) => screens::comments(&ui, p),
                Screen::Profile(u) => Container::new()
                    .color(pal::GROUND)
                    .child(
                        Flex::column()
                            .cross_axis_alignment(CrossAxisAlignment::Stretch)
                            .children(vec![
                                expanded(screens::profile(&ui, u, false)),
                                screens::tab_bar(&ui),
                            ]),
                    )
                    .into(),
                Screen::Capture => screens::capture(&ui),
                Screen::Processing => screens::processing(&ui),
                Screen::Compose => screens::compose(&ui),
            };
            layers.push(
                Positioned::fill()
                    .child(Container::new().color(pal::GROUND).child(screen))
                    .into(),
            );
        }
        layers.push(
            Positioned::new()
                .left(16.0)
                .right(16.0)
                .bottom(TAB_BAR + 16.0)
                .child(Center::new().child(screens::toast(&ui)))
                .into(),
        );
        Stack::new().fit(StackFit::Expand).children(layers).into()
    })
    .into()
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
fn app_for(
    store_dir: &Path,
) -> Result<(vieww_platform_winit::App, impl FnOnce(&mut FrameDriver)), String> {
    let (store, me) = open(store_dir)?;
    let store = std::cell::RefCell::new(Some(store));
    let ui: Rc<std::cell::RefCell<Option<Ui>>> = Rc::new(std::cell::RefCell::new(None));
    let app = vieww_platform_winit::App::new()
        .title("3")
        .size(Size::new(W, H));
    let waker = app.waker();
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_millis(16));
        vieww::foundation::task::FrameWaker::wake(&waker);
    });
    let for_hook = Rc::clone(&ui);
    let app = app.before_frame(move |_driver| {
        if let Some(u) = for_hook.borrow().as_ref() {
            u.tick_real();
        }
    });
    let mount = move |driver: &mut FrameDriver| {
        let u = Ui::new(
            driver.elements().runtime(),
            store.borrow_mut().take().expect("one window"),
            me,
        );
        *ui.borrow_mut() = Some(u.clone());
        driver.set_root(root(&u));
    };
    Ok((app, mount))
}

/// The desktop window.
pub fn window(store_dir: &Path) -> Result<(), String> {
    let (app, mount) = app_for(store_dir)?;
    app.run(mount).map(|_| ()).map_err(|e| {
        format!("could not open a window ({e}); try `three-app <store> --snapshot <dir>`")
    })
}

/// The phone: the store lives in the app's private files directory.
#[cfg(target_os = "android")]
pub fn android(android: vieww_platform_winit::AndroidApp) -> Result<(), String> {
    let dir = android
        .internal_data_path()
        .ok_or("no private files directory")?
        .join("three-store");
    let (app, mount) = app_for(&dir)?;
    let app = match vieww_platform_winit::farm::Farm::from_launch(&android, "three") {
        Some(farm) => farm.install(app),
        None => app,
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
    ui.pop();
    ui.push(Screen::Comments(first));
    shot(&mut driver, &ui, "07-comments", 3)?;
    ui.pop();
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
        ui.pop();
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
