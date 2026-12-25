//! Drives the real UI headlessly: the same signals, the same worker
//! bridge, the same widget tree — no window, no clicks.
//!
//! `WRIGHT_HOME` is process-global and cargo runs these tests on parallel
//! threads of one process, so every drive that touches the environment
//! holds `HOME` for its whole run: one owner of `WRIGHT_HOME` at a time.

use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use vieww::foundation::{KeyEvent, LogicalKey, NamedKey, ScrollEvent};
use vieww::paint::native::NativeRenderer;
use vieww::render::FrameDriver;

use super::session::State;
use super::*;

fn temp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("wright-ui-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn scroll(dx: f32, t: u64) -> ScrollEvent {
    ScrollEvent {
        position: Offset::new(600.0, 400.0),
        delta: Offset::new(dx, 0.0),
        timestamp: Duration::from_millis(t),
    }
}

/// The environment is process-global and the tests share it: whoever
/// holds `HOME` owns `WRIGHT_HOME` for the length of a drive. Without
/// it, whichever `set_var` landed last pointed every later
/// `wright_home()` read — the store lists, the config, the engine's
/// provider — at another test's home, and a finished test's teardown
/// dropped the variable out from under a running one.
static HOME: Mutex<()> = Mutex::new(());

fn home_lock() -> MutexGuard<'static, ()> {
    HOME.lock().unwrap_or_else(|p| p.into_inner())
}

/// The four product-page screens (`apps/wrightsite/assets/`), captured from
/// the real shell so the page cannot drift from the app: describe (Home with
/// the request typed), the confirm gate (the plan card, before anything
/// runs), the firing (the engine live, the gate up), and the receipt. Runs
/// against the mock provider, offline; writes to `WRIGHT_UI_SHOTS`.
#[test]
fn the_site_screens() {
    let _home = home_lock();
    let home = temp("site-shots");
    std::env::set_var("WRIGHT_HOME", &home);
    let mock = wright_engine::mock::MockProvider::start(0).unwrap();
    std::fs::write(
        home.join("config.kdl"),
        format!(
            "provider \"mock\" base=\"{}\" models=\"*\"\nvoice model=\"mock-whisper\"\n",
            mock.base_url()
        ),
    )
    .unwrap();
    std::env::set_var("WRIGHT_ALLOW_PRIVATE_NETWORK", "1");

    // A local sink the demo's Fetcher reads from and the Mailer delivers to,
    // so the firing exercises the network, the gate and the delivery.
    let sink = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = sink.local_addr().unwrap().port();
    std::thread::spawn(move || {
        use std::io::{Read as _, Write as _};
        for s in sink.incoming().flatten() {
            let mut s = s;
            let mut buf = [0u8; 65536];
            let _ = s.read(&mut buf);
            let _ = s.write_all(
                b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 2\r\n\r\nok",
            );
        }
    });

    // The demo project the page's story tells: the repository's own
    // hn-digest blueprint, aimed at the sink so the gate is real.
    let dir = temp("hn-digest");
    let bp = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../examples/hn-digest/blueprint.kdl"))
        .unwrap()
        .replace(
            "goal \"Fetch top 30 HN stories: id, title, url, points\"",
            &format!("goal \"Fetch the top stories from http://127.0.0.1:{port}/top.json: id, title, url, points\""),
        )
        .replace(
            "goal \"Compose and send the digest email\"",
            &format!("goal \"Compose and send the digest to http://127.0.0.1:{port}/send\""),
        );
    std::fs::write(dir.join("blueprint.kdl"), bp).unwrap();

    let out = std::env::var("WRIGHT_UI_SHOTS")
        .map(PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir());
    std::fs::create_dir_all(&out).unwrap();
    let size = Size::new(1280.0, 800.0);
    let mut clock = 0u64;
    // Frames until the stage's fades and glides have settled: the shell's
    // transitions run on the frame clock, so a capture taken too soon
    // catches them halfway.
    let mut settle = |driver: &mut FrameDriver, ui: &Ui, frames: usize| {
        for _ in 0..frames {
            clock += 16;
            ui.pump(driver);
            driver.draw_frame_at(Duration::from_millis(clock));
        }
    };

    // ── 1-describe: Home, the request typed, nothing sent yet ──
    let mut driver = FrameDriver::new(size);
    shell::register(&mut driver);
    let ui = Ui::new(
        driver.elements().runtime(),
        None,
        std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
    );
    driver.set_root(shell::root(&ui));
    ui.splash.set(false);
    ui.home.prompt.set(TextEditingValue::new(
        "Every morning at 8, fetch the top Hacker News stories, summarize them, and email me the digest.",
    ));
    settle(&mut driver, &ui, 8);
    let (png, _) = NativeRenderer::new()
        .render_to_png(driver.scene(), 1280, 800, ui.pal().ground)
        .unwrap();
    std::fs::write(out.join("1-describe.png"), png).unwrap();
    drop(driver);

    // ── a second launch, straight into the project: the plan, before
    //    anything has run ──
    let mut driver = FrameDriver::new(size);
    shell::register(&mut driver);
    let ui = Ui::new(
        driver.elements().runtime(),
        Some(dir.clone()),
        std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
    );
    driver.set_root(shell::root(&ui));
    ui.splash.set(false);
    settle(&mut driver, &ui, 8);
    let (png, _) = NativeRenderer::new()
        .render_to_png(driver.scene(), 1280, 800, ui.pal().ground)
        .unwrap();
    std::fs::write(out.join("2-plan.png"), png).unwrap();

    let s = ui
        .current_session()
        .expect("the project opened as a session");
    assert!(
        s.plan.get().is_some(),
        "the blueprint is on disk, so the plan is ready"
    );

    // ── 3-run: the firing. The thread scrolled to the gate: the run card's
    //    steps with their last notes, and the Mailer's approval card ──
    s.start_run();
    let mut saw_card = false;
    let deadline = Instant::now() + Duration::from_secs(120);
    while s.result.get().is_none() && Instant::now() < deadline {
        settle(&mut driver, &ui, 1);
        if let Some((run, n, agent, _)) = s.approvals.get().first().cloned() {
            if !saw_card {
                saw_card = true;
                assert_eq!(
                    agent, "Mailer",
                    "the before-send gate belongs to the Mailer"
                );
                s.scroll.to_end();
                settle(&mut driver, &ui, 40);
                let (png, _) = NativeRenderer::new()
                    .render_to_png(driver.scene(), 1280, 800, ui.pal().ground)
                    .unwrap();
                std::fs::write(out.join("3-run.png"), png).unwrap();
                // The same moment with the engine open on the live graph.
                ui.set_engine(EngineView::Open);
                settle(&mut driver, &ui, 40);
                let (png, _) = NativeRenderer::new()
                    .render_to_png(driver.scene(), 1280, 800, ui.pal().ground)
                    .unwrap();
                std::fs::write(out.join("3-run-engine.png"), png).unwrap();
                ui.set_engine(EngineView::Hidden);
                settle(&mut driver, &ui, 40);
            }
            s.answer_approval(run, n, true);
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(
        saw_card,
        "the approval request reached the UI (result: {:?})",
        s.result.get()
    );
    let r = s.result.get().expect("the run finished");
    assert!(r.ok, "{}", r.headline);

    // ── 4-result: the receipt, with the run card above it ──
    s.scroll.to_end();
    settle(&mut driver, &ui, 40);
    let (png, _) = NativeRenderer::new()
        .render_to_png(driver.scene(), 1280, 800, ui.pal().ground)
        .unwrap();
    std::fs::write(out.join("4-result.png"), png).unwrap();
}

#[test]
fn open_folder_follows_the_latest_successful_export() {
    use wright_engine::export::{Exported, Kind};

    let project = PathBuf::from("projects/demo");
    let older = Exported {
        kind: Kind::Zip,
        path: PathBuf::from("Exports/demo/old.zip"),
        bytes: 12,
        sha256: "older".into(),
        // Docker-only (ADR-046); a zip export pins no base image.
        base_image: None,
        digest: None,
    };
    let latest = Exported {
        kind: Kind::Zip,
        path: PathBuf::from("Exports/demo/source.zip"),
        bytes: 24,
        sha256: "latest".into(),
        base_image: None,
        digest: None,
    };
    let exports = vec![
        Err("one export attempt failed".into()),
        Ok(latest),
        Ok(older),
    ];

    assert_eq!(
        thread::folder_to_open(&project, &exports),
        PathBuf::from("Exports/demo")
    );
    assert_eq!(
        thread::folder_to_open(&project, &[]),
        project,
        "before the first export, the folder action still opens the project"
    );
}

#[test]
fn the_shell_end_to_end() {
    let _home = home_lock();
    let home = temp("home");
    std::env::set_var("WRIGHT_HOME", &home);
    let mock = wright_engine::mock::MockProvider::start(0).unwrap();
    std::fs::write(
        home.join("config.kdl"),
        format!(
            "provider \"mock\" base=\"{}\" models=\"*\"\nvoice model=\"mock-whisper\"\n",
            mock.base_url()
        ),
    )
    .unwrap();
    std::env::set_var("WRIGHT_ALLOW_PRIVATE_NETWORK", "1");

    // A one-agent project that sends (needs approval) to a local sink.
    let sink = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = sink.local_addr().unwrap().port();
    std::thread::spawn(move || {
        use std::io::{Read, Write};
        for s in sink.incoming().flatten() {
            let mut s = s;
            let mut buf = [0u8; 65536];
            let _ = s.read(&mut buf);
            let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok");
        }
    });
    let dir = temp("proj");
    std::fs::write(
        dir.join("blueprint.kdl"),
        format!(
            "meta {{ name \"UI drive\" }}\nintent {{ summary \"send a note\" confirmed \"v1\" }}\n\
agent Notifier {{ goal \"Send a hello to http://127.0.0.1:{port}/hook\" tools \"http-post\" approval \"before-send\" permissions network=true }}\n\
deliverable kind=\"message\" {{ check \"the hook got a hello\" }}\nmodels {{ tier cheap prefer=\"mock-1\" fallback=\"\" tier quality prefer=\"mock-1\" fallback=\"\" }}\n"
        ),
    )
    .unwrap();
    let dir = dir.canonicalize().unwrap();

    let size = Size::new(1280.0, 800.0);
    let mut driver = FrameDriver::new(size);
    shell::register(&mut driver);
    let ui = Ui::new(
        driver.elements().runtime(),
        Some(dir.clone()),
        std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
    );
    driver.set_root(shell::root(&ui));
    ui.splash.set(false);
    let mut frame = 0u64;
    let mut draw = |driver: &mut FrameDriver| {
        frame += 1;
        driver.draw_frame_at(Duration::from_millis(frame * 16));
    };
    draw(&mut driver);

    // Nothing is being typed into at start: no field draws a caret, and the
    // keyboard reaches the shortcuts (Space, E, O) instead of a text box.
    ui.pump(&mut driver);
    draw(&mut driver);
    ui.pump(&mut driver);
    assert_eq!(
        ui.typing.get(),
        None,
        "a fresh window has no text field focused"
    );

    // Opening a project puts it in the row, after Home, and shows it.
    assert_eq!(ui.page.get(), 1);
    let s = ui.current_session().expect("the project is a session");
    assert_eq!(s.title(), "UI drive");
    assert_eq!(
        super::store::read_list("ui-open"),
        vec![dir.clone()],
        "the row is remembered"
    );

    // ── the run: plan -> approval (dragged) -> result ──
    s.start_run();
    let mut saw_card = false;
    let deadline = Instant::now() + Duration::from_secs(60);
    while s.result.get().is_none() && Instant::now() < deadline {
        ui.pump(&mut driver);
        draw(&mut driver);
        if let Some((run, n, agent, _)) = s.approvals.get().first().cloned() {
            assert_eq!(agent, "Notifier");
            if !saw_card {
                saw_card = true;
                let (png, _) = NativeRenderer::new()
                    .render_to_png(driver.scene(), 1280, 800, ui.pal().ground)
                    .unwrap();
                let out = std::env::var("WRIGHT_UI_SHOTS")
                    .map(PathBuf::from)
                    .unwrap_or_else(|_| std::env::temp_dir());
                std::fs::write(out.join("run-approval.png"), png).unwrap();
                // While a run waits for you, the engine shows it.
                let progress = super::session::Progress::of(&s.events.get());
                assert_eq!(progress.state("Notifier"), State::Waiting);
            }
            s.answer_approval(run, n, true);
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(
        saw_card,
        "the approval request reached the UI (result: {:?})",
        s.result.get()
    );
    let r = s.result.get().expect("the run finished");
    assert!(r.ok, "{}", r.headline);
    assert!(s.events.get().iter().any(|e| e.kind
        == wright_core::events::EventKind::ApprovalResolved
        && e.note.contains("approved")));

    // ── export: from the result card, in the background, next to the project ──
    s.export_menu.set(true);
    draw(&mut driver);
    s.export(wright_engine::export::Kind::Zip);
    assert!(!s.export_menu.get(), "choosing an export closes the menu");
    let deadline = Instant::now() + Duration::from_secs(30);
    while s.exports.get().is_empty() && Instant::now() < deadline {
        ui.pump(&mut driver);
        draw(&mut driver);
        std::thread::sleep(Duration::from_millis(20));
    }
    let made = s.exports.get()[0].clone().expect("the zip was made");
    assert!(
        made.path.starts_with(dir.parent().unwrap().join("Exports")),
        "{}",
        made.path.display()
    );
    assert!(made.path.exists() && s.exporting.get().is_none());

    // ── scrolling: the conversation reports its length; the bar can move it ──
    for _ in 0..3 {
        draw(&mut driver);
    }
    let (view, content) = s.scroll.extent.get();
    assert!(
        view > 0.0 && content > 0.0,
        "the conversation measured itself: {view} / {content}"
    );
    s.scroll.to_end();
    assert_eq!(
        s.scroll.at(),
        (content - view).max(0.0),
        "past the end is clamped to the end"
    );
    s.scroll.by(-1e6);
    assert_eq!(s.scroll.at(), 0.0);

    // ── swiping: sideways scroll follows the fingers, then settles ──
    ui.on_wheel(scroll(-500.0, 0));
    assert_eq!(
        ui.page.get(),
        2,
        "a long swipe left moves one page on (to the new-session page)"
    );
    ui.on_wheel(scroll(-500.0, 10));
    assert_eq!(
        ui.page.get(),
        2,
        "momentum right after a swipe does not move a second page"
    );
    std::thread::sleep(Duration::from_millis(400));
    ui.on_wheel(scroll(60.0, 500));
    assert!(
        ui.dragging.get() && ui.drag.get() > 0.0,
        "a short swipe follows the fingers"
    );
    std::thread::sleep(Duration::from_millis(200));
    ui.pump(&mut driver);
    assert_eq!(
        (ui.page.get(), ui.dragging.get()),
        (2, false),
        "a short swipe settles back where it was"
    );
    ui.go(1);

    // ── keys: Space peeks at the engine while held, Esc backs out ──
    let space = LogicalKey::Named(NamedKey::Space);
    assert!(ui.handle_key(&KeyEvent::down(space.clone(), Duration::ZERO)));
    assert_eq!(ui.engine.get(), EngineView::Peek);
    draw(&mut driver);
    assert!(ui.handle_key(&KeyEvent::up(space, Duration::ZERO)));
    assert_eq!(ui.engine.get(), EngineView::Hidden);
    assert!(ui.handle_key(&KeyEvent::down(
        LogicalKey::Character("o".into()),
        Duration::ZERO
    )));
    assert!(ui.overview.get());
    draw(&mut driver);
    assert!(ui.handle_key(&KeyEvent::down(
        LogicalKey::Named(NamedKey::Escape),
        Duration::ZERO
    )));
    assert!(!ui.overview.get());

    // ── closing into Saved, Undo, and reopening ──
    ui.close_session(0);
    assert!(ui.sessions.get().is_empty());
    assert_eq!(ui.saved.get(), vec![dir.clone()]);
    assert_eq!(
        super::store::read_list("ui-saved"),
        vec![dir.clone()],
        "Saved survives a restart"
    );
    assert!(
        ui.toast.get().and_then(|t| t.undo).is_some(),
        "closing offers Undo"
    );
    ui.reopen_last();
    assert_eq!(ui.sessions.get().len(), 1);
    assert!(ui.saved.get().is_empty());
    assert_eq!(ui.page.get(), 1);

    // ── files: dropping or picking attaches to the composer in view ──
    let note = dir.join("notes.txt");
    std::fs::write(&note, "hello").unwrap();
    let c = ui.current_composer();
    c.attach(std::slice::from_ref(&note));
    c.prompt.set(TextEditingValue::new("use this"));
    let msg = c.take_message(Some(&dir)).unwrap();
    assert!(msg.contains("artifacts/notes.txt"), "{msg}");
    assert!(
        dir.join("artifacts/notes.txt").exists(),
        "attachments are copied where agents read"
    );

    // ── voice: speech goes to the configured model, text comes back ──
    let speech = vec![0.1f32; 16_000];
    let text = wright_runtime::voice::transcribe(
        &wright_runtime::config::Config::load().unwrap(),
        &wright_runtime::voice::wav(&speech),
    )
    .unwrap();
    assert!(text.starts_with("mock transcript of"), "{text}");

    // ── appearance: any accent; the look is remembered ──
    ui.set_look(Mode::Light, Color::hex(0xD6336C));
    draw(&mut driver);
    assert_eq!(super::theme::load(), (Mode::Light, Color::hex(0xD6336C)));

    // ── settings: the project's limits go into its blueprint ──
    let commit = super::settings::save_project(
        &dir,
        [
            "mock-1".into(),
            String::new(),
            "mock-1".into(),
            String::new(),
        ],
        "0.40",
        "2",
    )
    .unwrap();
    let bp = wright_engine::load_blueprint(&dir).unwrap();
    assert_eq!(
        (
            bp.guardrails.per_firing_micro_usd,
            bp.guardrails.daily_micro_usd
        ),
        (400_000, 2_000_000)
    );
    assert!(!commit.is_empty());
    assert!(
        super::settings::save_project(
            &dir,
            [
                "mock-1".into(),
                String::new(),
                "mock-1".into(),
                String::new()
            ],
            "5",
            "1"
        )
        .is_err(),
        "a day cannot allow less than one run"
    );

    // ── a conversation: something on screen at once, the reply as it comes,
    //    and all of it kept for when the session is reopened ──
    let fresh = temp("talk").canonicalize().unwrap();
    let talk = super::session::Session::open(&ui.rt, fresh.clone(), 9_001);
    talk.say("Every Monday, email me a summary of my sales folder".into());
    assert!(
        talk.pending.get().is_some(),
        "the moment you send, the screen says something is happening"
    );
    assert!(talk.interviewing.get());
    let deadline = Instant::now() + Duration::from_secs(60);
    while talk.confirm.get().is_none() && Instant::now() < deadline {
        talk.pump();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(
        talk.confirm.get().is_some(),
        "the interview reached its summary"
    );
    assert!(
        talk.pending.get().is_none(),
        "waiting for you is not 'working'"
    );
    talk.answer_confirm(true);
    let deadline = Instant::now() + Duration::from_secs(30);
    while talk.plan.get().is_none() && Instant::now() < deadline {
        talk.pump();
        std::thread::sleep(Duration::from_millis(5));
    }
    let plan = talk.plan.get().expect("the plan was written");
    assert!(!talk.interviewing.get() && talk.pending.get().is_none());
    let said = talk.chat.get();
    assert!(said.len() >= 2 && said[0].0 && !said[1].0, "{said:?}");
    let again = super::session::Session::open(&ui.rt, fresh.clone(), 9_002);
    assert_eq!(
        again.chat.get(),
        said,
        "the conversation comes back with the session"
    );
    assert_eq!(
        again.drafted.get(),
        said.len(),
        "and knows which part drafted the plan"
    );
    let card = super::session::saved_summary(&fresh);
    assert_eq!((card.title, card.messages), (plan.name.clone(), said.len()));
    assert!(card.last.is_some());
    // Its card on Home, among the saved.
    ui.saved.set(vec![fresh.clone()]);
    ui.go(0);
    for _ in 0..90 {
        ui.pump(&mut driver);
        draw(&mut driver);
    }
    let (png, _) = NativeRenderer::new()
        .render_to_png(driver.scene(), 1280, 800, ui.pal().ground)
        .unwrap();
    let out = std::env::var("WRIGHT_UI_SHOTS")
        .map(PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir());
    std::fs::write(out.join("home-saved.png"), png).unwrap();
    ui.saved.set(Vec::new());
    ui.go(1);

    // ── every screen renders ──
    let shots = temp("shots");
    let n = shell::snapshots(Some(&dir), &shots).unwrap();
    // The count is the shots that exist, named one by one — a lump sum
    // once said 9 while the directory held 10.
    let written = [
        "1-splash",
        "2-home",
        "3-session",
        "4-engine",
        "5-overview",
        "6-settings",
        "6-settings-download",
        "6-settings-agents",
        "6-settings-network",
        "6-settings-fleet",
        "6-settings-organization",
        "6-settings-appearance",
        "6-help",
        "7-light",
        "8-export",
        "9-thinking",
        "9b-thinking-model",
        "10-stopped",
        "11-receipt",
        "12-light-session",
        "13-light-engine",
        "6-settings-agent-edit",
        "6-settings-tools",
        "6-settings-own-tools",
        "14-question-deck",
        "15-question-deck-back",
        "16-edit-agent",
        "17-edit-refused",
        "18-edit-library",
        "19-edit-review",
    ];
    for f in written {
        assert!(shots.join(format!("{f}.png")).exists(), "{f}");
    }
    assert_eq!(n, written.len(), "the count is the screens on disk");
    let icon = shots.join("icon.png");
    shell::render_icon(&icon, 256, true).unwrap();
    assert!(std::fs::metadata(&icon).unwrap().len() > 100);
}

/// The receipt, in the window: a finished run's evidence opens over the
/// session page as `wright verify` reads it — every check, its own
/// words, the verdict — and Esc puts it away. The CLI and the window
/// read the same store; this is what keeps them honest about it.
#[test]
fn the_receipt_opens_over_the_result() {
    let _home = home_lock();
    let home = temp("receipt");
    std::env::set_var("WRIGHT_HOME", &home);
    let mock = wright_engine::mock::MockProvider::start(0).unwrap();
    std::fs::write(
        home.join("config.kdl"),
        format!(
            "provider \"mock\" base=\"{}\" models=\"*\"\n",
            mock.base_url()
        ),
    )
    .unwrap();
    std::env::set_var("WRIGHT_ALLOW_PRIVATE_NETWORK", "1");

    let sink = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = sink.local_addr().unwrap().port();
    std::thread::spawn(move || {
        use std::io::{Read, Write};
        for s in sink.incoming().flatten() {
            let mut s = s;
            let mut buf = [0u8; 65536];
            let _ = s.read(&mut buf);
            let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok");
        }
    });
    let dir = temp("receipt-proj");
    std::fs::write(
        dir.join("blueprint.kdl"),
        format!(
            "meta {{ name \"Receipt drive\" }}\nintent {{ summary \"send a note\" confirmed \"v1\" }}\n\
agent Notifier {{ goal \"Send a hello to http://127.0.0.1:{port}/hook\" tools \"http-post\" approval \"before-send\" permissions network=true }}\n\
deliverable kind=\"message\" {{ check \"the hook got a hello\" }}\nmodels {{ tier cheap prefer=\"mock-1\" fallback=\"\" tier quality prefer=\"mock-1\" fallback=\"\" }}\n"
        ),
    )
    .unwrap();
    let dir = dir.canonicalize().unwrap();

    let size = Size::new(1280.0, 800.0);
    let mut driver = FrameDriver::new(size);
    shell::register(&mut driver);
    let ui = Ui::new(
        driver.elements().runtime(),
        Some(dir),
        std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
    );
    driver.set_root(shell::root(&ui));
    ui.splash.set(false);
    let mut frame = 0u64;
    let mut draw = |driver: &mut FrameDriver| {
        frame += 1;
        driver.draw_frame_at(Duration::from_millis(frame * 16));
    };
    draw(&mut driver);
    let s = ui.current_session().expect("the project is a session");
    s.start_run();
    let deadline = Instant::now() + Duration::from_secs(60);
    while s.result.get().is_none() && Instant::now() < deadline {
        ui.pump(&mut driver);
        draw(&mut driver);
        if let Some((run, n, _, _)) = s.approvals.get().first().cloned() {
            s.answer_approval(run, n, true);
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(
        s.result.get().expect("the run finished").ok,
        "the mock run delivers"
    );

    // The receipt loaded with the result: every check, and all of them ok.
    let r = s.receipt.get().expect("the receipt is in the window");
    assert!(r.ok, "a delivered run verifies: {}", r.report);
    let names: Vec<&str> = r.checks.iter().map(|(n, _, _)| n.as_str()).collect();
    for check in [
        "signature",
        "event log",
        "artifacts",
        "inputs",
        "blueprint",
        "identities",
    ] {
        assert!(
            names.contains(&check),
            "the {check} check is there: {names:?}"
        );
    }
    assert!(
        r.report.contains("verified"),
        "the report ends in a verdict"
    );
    let result = s.result.get().unwrap();
    let card = vieww::debug_tree(super::thread::result_card(&ui, &ui.pal(), &s, &result));
    assert!(
        card.contains("Delivered and verified") && card.contains("Receipt verified"),
        "a receipt that verifies earns the word"
    );

    // The card says "verified" only while the receipt does. Edit one byte
    // of the signed event log, re-read the receipt, and the green word
    // must go — the card and the overlay may never disagree.
    let run = result.run;
    let log = wright_runtime::store::Store::open(&s.project)
        .unwrap()
        .run_dir(run)
        .join("events.jsonl");
    let mut bytes = std::fs::read(&log).unwrap();
    let last = bytes.len() - 2;
    bytes[last] ^= 0x01;
    std::fs::write(&log, &bytes).unwrap();
    s.receipt.set(super::session::load_receipt(&s.project, run));
    assert!(!s.receipt.get().unwrap().ok, "the edited log fails verify");
    let card = vieww::debug_tree(super::thread::result_card(&ui, &ui.pal(), &s, &result));
    assert!(
        !card.contains("Delivered and verified"),
        "a receipt that fails never sits under 'verified'"
    );
    assert!(
        card.contains("does NOT verify") && card.contains("Receipt NOT verified"),
        "the card says the receipt fails"
    );
    // Put the byte back: the rest of this test reads a good receipt.
    bytes[last] ^= 0x01;
    std::fs::write(&log, &bytes).unwrap();
    s.receipt.set(super::session::load_receipt(&s.project, run));
    assert!(s.receipt.get().unwrap().ok);

    // Over the page, it draws its own words — on the MOUNTED tree, not a
    // rebuild: the frame itself must change when the overlay rises
    // (a plain `if` at page level is read once at mount; the overlay is
    // its own Live region exactly so it is not).
    settle_frames(&mut driver, &ui, &mut frame);
    let before = frame_bytes(&mut driver);
    s.receipt_open.set(true);
    settle_frames(&mut driver, &ui, &mut frame);
    let after = frame_bytes(&mut driver);
    let drift: f64 = before
        .chunks(4)
        .zip(after.chunks(4))
        .map(|(a, b)| {
            (a[0] as i32 - b[0] as i32).abs() as f64
                + (a[1] as i32 - b[1] as i32).abs() as f64
                + (a[2] as i32 - b[2] as i32).abs() as f64
        })
        .sum::<f64>()
        / before.len() as f64;
    assert!(
        drift > 1.0,
        "the overlay mounted over the page (mean channel drift {drift:.2})"
    );
    let tree = vieww::debug_tree(super::thread::page(&ui, &s));
    assert!(tree.contains("The receipt"), "the overlay is up");
    assert!(tree.contains("signature"), "the checks are on screen");
    assert!(
        ui.handle_key(&KeyEvent::down(
            LogicalKey::Named(NamedKey::Escape),
            Duration::ZERO
        )),
        "Esc is handled"
    );
    assert!(
        !s.receipt_open.get(),
        "Esc closes the receipt, not the page"
    );
}

/// The frame as RGBA bytes, for before/after comparison.
fn frame_bytes(driver: &mut FrameDriver) -> Vec<u8> {
    let (pixels, _) = NativeRenderer::new()
        .render_to_pixels(driver.scene(), 1280, 800, Color::BLACK)
        .unwrap();
    pixels.data().to_vec()
}

/// Draw frames with the clock and pump advancing together: twelve, and then
/// as many more as anything still moving needs (a sheet sliding in, a notice
/// easing out), up to two seconds.
fn settle_frames(driver: &mut FrameDriver, ui: &Ui, frame: &mut u64) {
    let mut drawn = 0;
    while drawn < 12 || (driver.is_animating() && drawn < 125) {
        drawn += 1;
        *frame += 1;
        ui.pump(driver);
        driver.draw_frame_at(Duration::from_millis(*frame * 16));
    }
}

#[test]
fn the_palette_keeps_any_accent_readable() {
    for hex in [0x0078D4u32, 0xFFEB3B, 0x111111, 0xD6336C] {
        for mode in [Mode::Dark, Mode::Light] {
            let p = theme::palette(mode, Color::hex(hex));
            let lum = |c: Color| 0.2126 * c.r as f32 + 0.7152 * c.g as f32 + 0.0722 * c.b as f32;
            let (ink, ground) = (lum(p.accent_ink), lum(p.ground));
            assert!(
                (ink - ground).abs() > 45.0,
                "accent text {hex:06X} on {mode:?} ground is too close: {ink} vs {ground}"
            );
            assert!(
                (lum(p.on_accent) - lum(p.accent)).abs() > 60.0,
                "button label on {hex:06X} must contrast"
            );
        }
    }
}

/// The brand has one place at the top of the window: the title bar, the
/// strip that carries the minimise and close buttons — its title text and
/// its icon. The shell's own top bar, one strip below, starts with the page
/// title; a second "wright" directly under the first read as a stutter, and
/// this test is what keeps it from coming back.
#[test]
fn the_brand_is_on_the_title_bar_not_the_top_bar() {
    let size = Size::new(1280.0, 800.0);
    let mut driver = FrameDriver::new(size);
    shell::register(&mut driver);
    let ui = Ui::new(
        driver.elements().runtime(),
        None,
        std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
    );
    ui.splash.set(false);
    let dump = vieww::debug_tree(shell::top_bar(&ui));
    assert!(
        !dump.contains("wright"),
        "the top bar repeats the name the title bar now carries:\n{dump}"
    );
    assert!(
        dump.contains("Home"),
        "the page title is still the bar's first label:\n{dump}"
    );
}

/// The session dots own the window's centre line: the pager sits centred
/// in the top bar, whatever the title on the left and the toggles on the
/// right weigh. (The dots began life tucked against the title box, visibly
/// left of centre.) The pill of the page you are on is read from both ends
/// of the pager — Home and the new-session page — because the pill moves:
/// the midpoint of the two pill centres is the pager's centre.
#[test]
fn the_dots_own_the_middle_of_the_top_bar() {
    let size = Size::new(1280.0, 800.0);
    let mut driver = FrameDriver::new(size);
    shell::register(&mut driver);
    let ui = Ui::new(
        driver.elements().runtime(),
        None,
        std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
    );
    driver.set_root(shell::root(&ui));
    ui.splash.set(false);
    let accent = ui.pal().accent;
    // The active dot is the accent-filled pill; in the top strip it is the
    // only thing drawn in that colour, so its span says where it sits.
    let pill = |driver: &mut FrameDriver| -> (usize, usize) {
        ui.pump(driver);
        driver.draw_frame_at(Duration::from_millis(16));
        let (pixels, _) = NativeRenderer::new()
            .render_to_pixels(driver.scene(), 1280, 800, ui.pal().ground)
            .unwrap();
        let data = pixels.data();
        let (mut lo, mut hi) = (usize::MAX, 0);
        for y in 0..45 {
            for x in 0..1280 {
                let i = (y * 1280 + x) * 4;
                if (data[i], data[i + 1], data[i + 2], data[i + 3])
                    == (accent.r, accent.g, accent.b, 255)
                {
                    lo = lo.min(x);
                    hi = hi.max(x);
                }
            }
        }
        assert!(
            hi > lo,
            "the active dot's pill renders in the accent colour on the top strip"
        );
        (lo, hi)
    };
    let (lo, hi) = pill(&mut driver);
    let home_centre = (lo + hi) as f32 / 2.0;
    ui.go(ui.sessions.get().len() + 1);
    let (lo, hi) = pill(&mut driver);
    let new_centre = (lo + hi) as f32 / 2.0;
    let centre = (home_centre + new_centre) / 2.0;
    assert!(
        (centre - 640.0).abs() <= 1.0,
        "the pager centres on {}, not the window's middle (pills at {home_centre} and {new_centre})",
        centre
    );
}

/// The window icon is the installers' tile, rendered headlessly: the blue
/// ground, the white W somewhere on it, the corners rounded away so the
/// window's own background shows through them.
#[test]
fn the_window_icon_is_the_installers_tile() {
    let icon = shell::window_icon().expect("the window icon renders headlessly");
    assert_eq!((icon.width, icon.height), (32, 32));
    assert_eq!(icon.rgba.len(), 32 * 32 * 4);
    let at = |x: u32, y: u32| {
        let i = ((y * icon.width + x) as usize) * 4;
        (
            icon.rgba[i],
            icon.rgba[i + 1],
            icon.rgba[i + 2],
            icon.rgba[i + 3],
        )
    };
    let ground = logo::ICON_GROUND;
    let (r, g, b, a) = at(16, 30);
    assert_eq!(
        (r, g, b, a),
        (ground.r, ground.g, ground.b, 255),
        "the tile's blue ground, clear of the W"
    );
    assert!(
        icon.rgba.as_chunks::<4>().0.contains(&[255, 255, 255, 255]),
        "the white W is on the tile"
    );
    assert_eq!(at(1, 1).3, 0, "the corner is rounded away");
}

/// Scrolling by a fraction of a pixel moves the page as one piece: the
/// frame at 100.6 is the frame at 100.0 moved up exactly one pixel, text and
/// boxes alike. (Before vieww snapped the shift, each line of text rounded
/// to the pixel grid on its own and scrolled text looked wavy.)
#[test]
fn scrolling_moves_the_page_as_one_piece() {
    let size = Size::new(1280.0, 800.0);
    let mut driver = FrameDriver::new(size);
    shell::register(&mut driver);
    let ui = Ui::new(
        driver.elements().runtime(),
        None,
        std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
    );
    driver.set_root(shell::root(&ui));
    ui.splash.set(false);
    ui.open_settings();
    let mut t = 0u64;
    // The sheet slides in; this is about the page inside it once it is home.
    loop {
        t += 1;
        driver.draw_frame_at(Duration::from_millis(t * 16));
        if t > 12 && (!driver.is_animating() || t > 200) {
            break;
        }
    }
    let mut frame_at = |at: f32| {
        ui.form.scroll.offset.set(at);
        for _ in 0..3 {
            t += 1;
            driver.draw_frame_at(Duration::from_millis(t * 16));
        }
        let (pixels, _) = NativeRenderer::new()
            .render_to_pixels(driver.scene(), 1280, 800, ui.pal().ground)
            .unwrap();
        pixels.data().to_vec()
    };
    let (a, b) = (frame_at(100.0), frame_at(100.6));
    // Inside the settings page's scrolling column.
    let row = |img: &[u8], y: usize| img[(y * 1280 + 360) * 4..(y * 1280 + 1100) * 4].to_vec();
    // Equal to within one level of 255 per channel: an antialiased edge
    // that sits at a fractional y can round one level differently after
    // the shift (a pill's rim, 51 vs 50). The failure this guards against
    // — each line of text snapping on its own — moves whole glyph rows,
    // which is tens of levels across many pixels.
    let same = |x: &[u8], y: &[u8]| x.iter().zip(y).all(|(p, q)| p.abs_diff(*q) <= 1);
    // Below the scroll area's top fade: the fade is fixed to the window
    // (that is its job), so the rows under it are not supposed to move.
    for y in (140 + super::kit::TOP_FADE as usize)..700 {
        assert!(
            same(&row(&a, y + 1), &row(&b, y)),
            "row {y} of the page did not move by exactly one pixel"
        );
    }
}

/// Time a scroll step the way the window paints it (damage-limited, kept
/// pixels), at device ratios 1 and 2: `cargo test --release -p wright
/// --features ui scroll_frame_cost -- --ignored --nocapture`.
#[test]
#[ignore]
fn scroll_frame_cost() {
    let _home = home_lock();
    use vieww::paint::Damage;
    let home = temp("scrollbench");
    std::env::set_var("WRIGHT_HOME", &home);
    let size = Size::new(1280.0, 800.0);
    let mut driver = FrameDriver::new(size);
    shell::register(&mut driver);
    let ui = Ui::new(
        driver.elements().runtime(),
        None,
        std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
    );
    driver.set_root(shell::root(&ui));
    ui.splash.set(false);
    ui.open_settings();
    let mut t = 0u64;
    for dpr in [1.0f32, 2.0] {
        let (w, h) = ((1280.0 * dpr) as u32, (800.0 * dpr) as u32);
        let mut r = NativeRenderer::new();
        ui.form.scroll.offset.set(0.0);
        for _ in 0..3 {
            t += 1;
            driver.draw_frame_at(Duration::from_millis(t * 16));
            r.render_in_place(&driver.scene().scaled(dpr), w, h, ui.pal().ground)
                .unwrap();
        }
        let (mut paint, mut area) = (Duration::ZERO, 0.0);
        for _ in 0..30 {
            ui.form.scroll.by(7.0);
            t += 1;
            driver.draw_frame_at(Duration::from_millis(t * 16));
            let mut damage =
                Damage::new(vieww::foundation::Rect::new(0.0, 0.0, w as f32, h as f32));
            for r0 in driver.damage().regions() {
                damage.add(vieww::foundation::Rect::new(
                    r0.left * dpr,
                    r0.top * dpr,
                    r0.right * dpr,
                    r0.bottom * dpr,
                ));
            }
            area += damage.covered_area() / (w as f32 * h as f32);
            let a = Instant::now();
            r.render_retained_in_place(&driver.scene().scaled(dpr), &damage, w, h, ui.pal().ground)
                .unwrap();
            paint += a.elapsed();
        }
        eprintln!(
            "dpr {dpr}: {:5.1} ms/frame repaint, {:3.0}% of the window damaged per scroll step",
            paint.as_secs_f64() * 1e3 / 30.0,
            area * 100.0 / 30.0
        );
    }
}

/// A two-finger pinch on a trackpad: fingers together shows every session,
/// apart goes back; a small twitch does nothing, and one pinch moves once.
#[test]
fn pinching_opens_and_closes_the_overview() {
    use vieww_platform_winit::{Pinch, PinchPhase};
    let mut driver = FrameDriver::new(Size::new(1280.0, 800.0));
    shell::register(&mut driver);
    let ui = Ui::new(
        driver.elements().runtime(),
        None,
        std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
    );
    ui.splash.set(false);
    let pinch = |delta: f32, phase| ui.on_pinch(Pinch { delta, phase });
    assert!(!pinch(0.0, PinchPhase::Started));
    assert!(!pinch(-0.05, PinchPhase::Moved), "a twitch is not a pinch");
    assert!(!ui.overview.get());
    assert!(pinch(-0.1, PinchPhase::Moved));
    assert!(ui.overview.get(), "fingers together: the overview");
    assert!(
        !pinch(-0.3, PinchPhase::Moved) && !pinch(0.4, PinchPhase::Moved),
        "one pinch, one move"
    );
    assert!(ui.overview.get());
    pinch(0.0, PinchPhase::Ended);
    assert!(
        pinch(0.2, PinchPhase::Moved),
        "Ctrl + wheel (Windows) has no Started; a new pinch counts"
    );
    assert!(!ui.overview.get(), "fingers apart: back");
    ui.help.set(true);
    pinch(0.0, PinchPhase::Ended);
    assert!(!pinch(-0.5, PinchPhase::Moved), "not while a panel is open");
}

/// Leaving the overview puts the live pages back under the cards while
/// both are still on screen. The pages are inserted ahead of the cards
/// in one stack, so an unkeyed stack matched them to the previous
/// frame's children by index and laid "A new session" out for a frame in
/// a 30px caption slot: 237px of page into 0px of room. Every frame of
/// the way out must fit.
#[test]
fn leaving_the_overview_never_overflows() {
    let size = Size::new(1280.0, 800.0);
    let mut driver = FrameDriver::new(size);
    shell::register(&mut driver);
    let ui = Ui::new(
        driver.elements().runtime(),
        None,
        std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
    );
    driver.set_root(shell::root(&ui));
    ui.splash.set(false);
    let mut clock = 0u64;
    let mut frames = |driver: &mut FrameDriver, ms: u64| {
        for _ in 0..ms / 16 {
            clock += 16;
            driver.draw_frame_at(Duration::from_millis(clock));
        }
    };
    frames(&mut driver, 300);
    ui.set_overview(true);
    frames(&mut driver, 900);
    vieww::render::overflow::forget_reported();
    ui.set_overview(false);
    frames(&mut driver, 900);
    assert_eq!(
        vieww::render::overflow::reported(),
        0,
        "a frame of the overview's exit did not fit (its report is printed above)"
    );
}

#[test]
fn speech_alone_starts_a_session_on_home() {
    let _home = home_lock();
    // Voice-first (the memo's item 6): the mic is the main way to start
    // on Home. Driving the same path the mic worker takes — a transcript
    // lands in the inbox, the shell pumps — the session must begin from
    // the spoken words alone, with the Confirm Gate still ahead of it.
    let home = temp("voice-first");
    std::env::set_var("WRIGHT_HOME", &home);
    let size = Size::new(1280.0, 800.0);
    let mut driver = FrameDriver::new(size);
    shell::register(&mut driver);
    let ui = Ui::new(
        driver.elements().runtime(),
        None,
        std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
    );
    driver.set_root(shell::root(&ui));
    ui.splash.set(false);
    ui.pump(&mut driver);
    assert_eq!(ui.sessions.get().len(), 0, "Home starts with no sessions");

    // A transcript arrives from the voice worker for the home composer.
    ui.home.voice.set(super::session::Voice::Transcribing);
    ui.inner
        .inbox
        .voice
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .push((
            ui.home.id,
            Ok("A command line tool that counts words in files, with tests".to_string()),
        ));
    ui.pump(&mut driver);

    assert_eq!(
        ui.sessions.get().len(),
        1,
        "speech alone starts the session"
    );
    assert_eq!(
        ui.home.voice.get(),
        super::session::Voice::Idle,
        "the composer settles"
    );
    // The spoken words are the session's opening message: typing them
    // and pressing send does the same thing; this test pins that.
    let chat = ui.sessions.get()[0].chat.get();
    assert!(!chat.is_empty(), "the session opened with the spoken words");
    assert!(
        chat[0].1.contains("counts words in files"),
        "chat: {chat:?}"
    );
    assert!(chat[0].0, "the first message is the person's");
    std::env::remove_var("WRIGHT_HOME");
}

/// Copyable text: select it, copy it, and the words land on the window's
/// pasteboard — while letters typed at it still reach the shortcuts.
#[test]
fn reading_text_can_be_selected_and_copied() {
    use std::rc::Rc;
    use vieww::foundation::{
        Clipboard, MemoryClipboard, Modifiers, Services, SharedServices, TargetPlatform,
    };
    let mut driver = FrameDriver::new(Size::new(600.0, 200.0));
    let board = Rc::new(MemoryClipboard::new());
    kit::init_copy(
        driver.elements().runtime(),
        Rc::clone(&board) as Rc<dyn Clipboard>,
    );
    let mut registry = Services::new();
    registry.provide::<dyn Clipboard>(Rc::clone(&board) as Rc<dyn Clipboard>);
    let reply = "The plan reads the CSVs and emails a one-page summary.";
    driver.set_root(Inherited::new(
        SharedServices::new(registry),
        kit::copyable(reply, 15.0, Color::hex(0x222222)),
    ));
    driver.draw_frame();
    // Not a Tab stop (the first focus must stay with the composer)...
    assert!(!driver.focus_next(true), "reading text is not a Tab stop");
    // ...a press is what puts the keyboard there.
    let at = driver
        .semantics()
        .nodes()
        .iter()
        .find(|n| n.label.as_deref() == Some(reply))
        .expect("the text is in the tree")
        .bounds;
    let p = Offset::new(at.left + 4.0, at.top + at.height() / 2.0);
    driver.handle_pointer(&vieww::foundation::PointerEvent::down(
        vieww::foundation::PointerId(1),
        p,
        Duration::ZERO,
    ));
    driver.handle_pointer(&vieww::foundation::PointerEvent::up(
        vieww::foundation::PointerId(1),
        p,
        Duration::from_millis(40),
    ));
    driver.draw_frame();
    let shortcut = Modifiers::shortcut_for(TargetPlatform::current());
    for c in ["a", "c"] {
        assert!(driver.handle_key(
            &KeyEvent::down(LogicalKey::Character(c.into()), Duration::ZERO)
                .with_modifiers(shortcut)
        ));
        driver.draw_frame();
    }
    assert_eq!(board.read_text().unwrap().as_deref(), Some(reply));
    // A plain letter is not the text's: it goes on to the app (E, O, ?).
    assert!(!driver.handle_key(&KeyEvent::down(
        LogicalKey::Character("e".into()),
        Duration::ZERO
    )));
    // And the Copy buttons write to the same pasteboard.
    assert!(kit::copy_text("a whole plan"));
    assert_eq!(board.read_text().unwrap().as_deref(), Some("a whole plan"));
}

// ── the reply, rendered and interruptible ──────────────────────────────

/// A reply with markdown in it renders as what the model meant, not as
/// the asterisks it typed: the tree holds the framework's Markdown, and
/// a reply with none renders the same way it always did.
#[test]
fn a_reply_renders_its_markdown() {
    let _home = home_lock();
    let home = temp("markdown");
    std::env::set_var("WRIGHT_HOME", &home);
    let size = Size::new(1280.0, 800.0);
    let mut driver = FrameDriver::new(size);
    shell::register(&mut driver);
    let ui = Ui::new(
        driver.elements().runtime(),
        None,
        std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
    );
    driver.set_root(shell::root(&ui));
    ui.splash.set(false);
    let dir = temp("markdown-proj").canonicalize().unwrap();
    let s = super::session::Session::open(driver.elements().runtime(), dir, 7_001);

    // The smaller models answer in markdown whether or not they were
    // asked to: a heading, a list, a code span.
    s.chat.set(vec![
        (true, "Make it weekly".into()),
        (
            false,
            "# Done\n\nThe plan now runs **weekly**:\n\n- fetch on Mondays\n- email by 9\n\nRun `wright plan` to read it back.".into(),
        ),
    ]);
    let tree = vieww::debug_tree(super::thread::page(&ui, &s));
    assert!(
        tree.contains("Markdown"),
        "the reply went through the renderer"
    );
    assert!(
        tree.contains("Copy"),
        "the whole reply is still one Copy away"
    );

    // Plain prose is unchanged by the renderer: same page, no markdown
    // in the text, the tree still builds (a paragraph is a Markdown
    // block — what changed is nothing the eye can see).
    s.chat.set(vec![
        (true, "Make it weekly".into()),
        (
            false,
            "Done. The plan now runs weekly and emails by nine.".into(),
        ),
    ]);
    let plain = vieww::debug_tree(super::thread::page(&ui, &s));
    assert!(plain.contains("Markdown"));
}

/// The chat takes a chat app's share of the window: the thread and the
/// composer under it widen with the pane (86% of it, up to a ceiling)
/// instead of floating in a fixed reading column's margins. The probe is
/// the first bubble — accent-tinted, right-aligned to the column's edge,
/// and the only thing on a fresh thread — so the rightmost strong pixel
/// in its band *is* the column's right edge. (The thread was a 760px
/// column centred in the window: at the default 1280 that left 260px of
/// dead margin each side, and more the wider the window grew.)
#[test]
fn the_chat_takes_a_chat_apps_share_of_the_window() {
    let _home = home_lock();
    let home = temp("chat-width");
    std::env::set_var("WRIGHT_HOME", &home);

    // The bubble's right edge at a given window size: the rightmost
    // pixel that is clearly not the ground, in the band a fresh thread's
    // one message occupies.
    let right_edge = |w: u32, h: u32, tag: &str, id: u64| -> usize {
        let size = Size::new(w as f32, h as f32);
        let mut driver = FrameDriver::new(size);
        shell::register(&mut driver);
        let ui = Ui::new(
            driver.elements().runtime(),
            None,
            std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
        );
        let dir = temp(&format!("chat-width-{tag}")).canonicalize().unwrap();
        let s = super::session::Session::open(driver.elements().runtime(), dir, id);
        s.chat.set(vec![(
            true,
            "A message long enough to reach the bubble's own width cap, so its right edge is the \
             column's right edge, however wide the window it sits in."
                .into(),
        )]);
        driver.set_root(super::thread::page(&ui, &s));
        ui.pump(&mut driver);
        driver.draw_frame_at(Duration::from_millis(16));
        ui.pump(&mut driver);
        driver.draw_frame_at(Duration::from_millis(32));
        let (pixels, _) = NativeRenderer::new()
            .render_to_pixels(driver.scene(), w, h, ui.pal().ground)
            .unwrap();
        let data = pixels.data();
        let ground = ui.pal().ground;
        let (gr, gg, gb) = (ground.r as i32, ground.g as i32, ground.b as i32);
        let mut rightmost = 0usize;
        for y in 34..120usize {
            for x in (0..w as usize).rev() {
                let i = (y * w as usize + x) * 4;
                if data[i + 3] == 255
                    && (data[i] as i32 - gr).abs()
                        + (data[i + 1] as i32 - gg).abs()
                        + (data[i + 2] as i32 - gb).abs()
                        > 60
                {
                    rightmost = rightmost.max(x);
                    break;
                }
            }
        }
        assert!(
            rightmost > 0,
            "the bubble renders in the scanned band at {w}x{h}"
        );
        rightmost
    };

    // The default window: 86% of the pane past the gutters puts the
    // column's edge near 1170. The old fixed column stopped at 1020,
    // which is what this test is here to keep from coming back.
    let at_1280 = right_edge(1280, 800, "1280", 7_003);
    assert!(
        (1140..=1200).contains(&at_1280),
        "the chat's right edge at 1280 is {at_1280}, not a chat app's share of the pane"
    );

    // A wider window: the column stops at its ceiling (1160), so the
    // edge lands near 1380 — wider than the pane's share would be, and
    // narrower than filling the window outright would read.
    let at_1600 = right_edge(1600, 900, "1600", 7_004);
    assert!(
        (1350..=1410).contains(&at_1600),
        "the chat's right edge at 1600 is {at_1600}, not the column's ceiling"
    );
}

/// A model that thinks before it answers: its thinking shows, live, under
/// the spinner while nothing else is written — the latest lines, with
/// "Show all" for the rest — and goes once the answer starts or lands.
#[test]
fn a_thinking_model_shows_its_thinking_while_you_wait() {
    let _home = home_lock();
    let home = temp("thinking");
    std::env::set_var("WRIGHT_HOME", &home);
    let size = Size::new(1280.0, 800.0);
    let mut driver = FrameDriver::new(size);
    shell::register(&mut driver);
    let ui = Ui::new(
        driver.elements().runtime(),
        None,
        std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
    );
    driver.set_root(shell::root(&ui));
    ui.splash.set(false);
    let dir = temp("thinking-proj").canonicalize().unwrap();
    let s = super::session::Session::open(driver.elements().runtime(), dir, 7_005);

    use wright_engine::interview::InterviewIo as _;
    let (_tx, rx) = std::sync::mpsc::channel::<super::session::Reply>();
    let mut io = super::session::ChannelIo {
        earlier: Vec::new(),
        now: Default::default(),
        first: None,
        rx,
        shared: std::sync::Arc::clone(&s.shared),
        wake: super::session::WakeHandle(None),
        how: Default::default(),
    };
    io.working("Thinking");
    io.thinking("The person wants OpenWeatherMap data as markdown.");
    s.pump();
    let tree = vieww::debug_tree(super::thread::page(&ui, &s));
    assert!(
        tree.contains("OpenWeatherMap data as markdown"),
        "thinking shows: {tree}"
    );
    assert!(
        !tree.contains("Show all"),
        "short thinking has nothing hidden"
    );

    // Long thinking: the latest lines, the start cut, a way to see it all.
    let long: String = (1..=40)
        .map(|i| format!("Step {i} of the reasoning.\n"))
        .collect();
    io.thinking(&long);
    s.pump();
    let tree = vieww::debug_tree(super::thread::page(&ui, &s));
    assert!(
        tree.contains("Step 40 of the reasoning."),
        "the latest line: {tree}"
    );
    assert!(
        !tree.contains("Step 1 of the reasoning."),
        "the start is cut"
    );
    assert!(tree.contains("Show all"));
    s.show_thinking.set(true);
    let tree = vieww::debug_tree(super::thread::page(&ui, &s));
    assert!(
        tree.contains("Step 1 of the reasoning."),
        "all of it: {tree}"
    );
    assert!(tree.contains("Show less"));
    s.show_thinking.set(false);

    // The answer starts: the thinking steps aside for it.
    io.partial("Here is the plan");
    s.pump();
    let tree = vieww::debug_tree(super::thread::page(&ui, &s));
    assert!(tree.contains("Here is the plan"));
    assert!(
        !tree.contains("Step 40 of the reasoning."),
        "thinking gone: {tree}"
    );

    // The answer lands: nothing of the thinking is kept.
    io.say("Here is the plan.");
    s.pump();
    assert_eq!(s.pending.get().map(|p| p.thinking), Some(String::new()));
    assert!(
        !s.chat.get().iter().any(|(_, t)| t.contains("reasoning")),
        "thinking is never part of the conversation"
    );
}

#[test]
fn thinking_tail_keeps_the_latest_lines_from_a_whole_word() {
    use super::thread::{thinking_tail, THINKING_TAIL_CHARS, THINKING_TAIL_LINES};
    assert_eq!(thinking_tail("  short  "), ("short", false));
    let lines: String = (1..=20).map(|i| format!("line {i}\n")).collect();
    let (tail, cut) = thinking_tail(&lines);
    assert!(cut);
    assert_eq!(tail.lines().count(), THINKING_TAIL_LINES);
    assert!(tail.starts_with("line 13"), "{tail}");
    // One long line: cut by size, at a word, never mid-character.
    let words = "héllo wörld ".repeat(200);
    let (tail, cut) = thinking_tail(&words);
    assert!(cut);
    assert!(tail.len() <= THINKING_TAIL_CHARS);
    assert!(
        tail.starts_with("héllo") || tail.starts_with("wörld"),
        "{tail}"
    );
}

/// The send button is stop while a reply is on its way: the same circle,
/// the opposite deed, and a tap ends the wait and swallows the rest of
/// the stream — the worker's words are not kept, not shown, not written.
#[test]
fn the_send_button_becomes_stop_and_stops() {
    let _home = home_lock();
    let home = temp("stop");
    std::env::set_var("WRIGHT_HOME", &home);
    let size = Size::new(1280.0, 800.0);
    let mut driver = FrameDriver::new(size);
    shell::register(&mut driver);
    let ui = Ui::new(
        driver.elements().runtime(),
        None,
        std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
    );
    driver.set_root(shell::root(&ui));
    ui.splash.set(false);
    let dir = temp("stop-proj").canonicalize().unwrap();
    let s = super::session::Session::open(driver.elements().runtime(), dir, 7_002);

    // Idle: the button says Send.
    let tree = vieww::debug_tree(super::thread::page(&ui, &s));
    assert!(tree.contains("Send"), "idle is send: {tree}");
    assert!(!tree.contains("Stop"));

    // A reply on its way: the same button says Stop.
    s.pending.set(Some(super::session::Pending {
        what: "Thinking".into(),
        text: String::new(),
        thinking: String::new(),
        since: Instant::now(),
    }));
    let tree = vieww::debug_tree(super::thread::page(&ui, &s));
    assert!(tree.contains("Stop"), "busy is stop: {tree}");

    // The stop itself, driven through the worker bridge the window runs
    // on: the spinner goes now, and what the model says next lands
    // nowhere.
    use wright_engine::interview::InterviewIo as _;
    let (_tx, rx) = std::sync::mpsc::channel::<super::session::Reply>();
    let shared = std::sync::Arc::clone(&s.shared);
    let mut io = super::session::ChannelIo {
        earlier: Vec::new(),
        now: Default::default(),
        first: None,
        rx,
        shared,
        wake: super::session::WakeHandle(None),
        how: Default::default(),
    };
    io.working("Thinking");
    io.partial("Half a sentence");
    s.pump();
    assert!(s.pending.get().is_some());
    s.stop_reply();
    assert!(s.pending.get().is_none(), "the wait ends on the tap");
    assert!(!s.interviewing.get());
    // The model finishes anyway — the words are dropped.
    io.say("A full sentence that arrived too late");
    io.partial("More words streaming in");
    s.pump();
    assert!(
        s.pending.get().is_none(),
        "a stopped stream does not bring the spinner back"
    );
    assert!(
        !s.chat.get().iter().any(|(_, t)| t.contains("too late")),
        "the late words are not kept: {:?}",
        s.chat.get()
    );
    // And the interview's next question is the last: a stop ends it.
    assert_eq!(io.ask(), None);
    // When the interview then reports back, the notice is the stop's own
    // one line — not the machine's "nothing was written" verdict, which
    // describes the interview's choices rather than the person's.
    *s.shared
        .interview_done
        .lock()
        .unwrap_or_else(|p| p.into_inner()) = Some(Ok(false));
    s.pump();
    assert_eq!(s.notice.get(), "Stopped — nothing further was written.");
}

/// Esc is the keyboard's stop: a pending reply is the deepest thing open
/// on the page, and backing out of it is stopping it.
#[test]
fn esc_stops_a_reply_on_its_way() {
    let _home = home_lock();
    let home = temp("esc-stop");
    std::env::set_var("WRIGHT_HOME", &home);
    let size = Size::new(1280.0, 800.0);
    let mut driver = FrameDriver::new(size);
    shell::register(&mut driver);
    let ui = Ui::new(
        driver.elements().runtime(),
        None,
        std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
    );
    driver.set_root(shell::root(&ui));
    ui.splash.set(false);
    let dir = temp("esc-stop-proj").canonicalize().unwrap();
    ui.sessions.set(vec![super::session::Session::open(
        driver.elements().runtime(),
        dir,
        7_003,
    )]);
    ui.go(1);
    let s = ui.current_session().expect("the project is the open page");
    s.pending.set(Some(super::session::Pending {
        what: "Thinking".into(),
        text: String::new(),
        thinking: String::new(),
        since: Instant::now(),
    }));
    assert!(ui.handle_key(&KeyEvent::down(
        LogicalKey::Named(NamedKey::Escape),
        Duration::ZERO
    )));
    assert!(s.pending.get().is_none(), "Esc stopped the reply");
}

/// A thread scrolled far from its end grows a one-tap way back: the
/// jump-to-latest chip is there when the end is more than a screen away
/// and is not when it is not.
#[test]
fn a_thread_far_from_its_end_offers_the_jump_back() {
    let _home = home_lock();
    let home = temp("jump");
    std::env::set_var("WRIGHT_HOME", &home);
    let size = Size::new(1280.0, 800.0);
    let mut driver = FrameDriver::new(size);
    shell::register(&mut driver);
    let ui = Ui::new(
        driver.elements().runtime(),
        None,
        std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
    );
    driver.set_root(shell::root(&ui));
    ui.splash.set(false);
    let dir = temp("jump-proj").canonicalize().unwrap();
    let s = super::session::Session::open(driver.elements().runtime(), dir, 7_004);

    // Nothing to scroll: no chip.
    let tree = vieww::debug_tree(super::thread::page(&ui, &s));
    assert!(!tree.contains("Jump to the latest"));

    // A long thread, scrolled to its top: the end is far, the chip is up.
    let talk: Vec<(bool, String)> = (0..80)
        .map(|i| {
            (
                i % 2 == 0,
                format!("line {i} of a conversation long enough to scroll"),
            )
        })
        .collect();
    s.chat.set(talk);
    s.scroll.extent.set((800.0, 6000.0));
    s.scroll.offset.set(0.0);
    let tree = vieww::debug_tree(super::thread::page(&ui, &s));
    assert!(
        tree.contains("Jump to the latest"),
        "the chip is up when the end is far: {tree}"
    );

    // Back at the end: gone.
    s.scroll.to_end();
    let tree = vieww::debug_tree(super::thread::page(&ui, &s));
    assert!(!tree.contains("Jump to the latest"));
}

/// The top bar's centre belongs to the pager alone: the dots stay on the
/// window's centre line while the session, engine, settings and help
/// controls hug the bar's right edge. (The toggles' row once filled its
/// flank but packed from the start, so the buttons crowded the pager and
/// the right quarter of the bar sat empty.)
#[test]
fn the_toggles_hug_the_right_edge_of_the_top_bar() {
    let size = Size::new(1280.0, 800.0);
    let mut driver = FrameDriver::new(size);
    shell::register(&mut driver);
    let ui = Ui::new(
        driver.elements().runtime(),
        None,
        std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
    );
    driver.set_root(shell::root(&ui));
    ui.splash.set(false);
    ui.pump(&mut driver);
    driver.draw_frame_at(Duration::from_millis(16));
    let (pixels, _) = NativeRenderer::new()
        .render_to_pixels(driver.scene(), 1280, 800, ui.pal().ground)
        .unwrap();
    let data = pixels.data();
    // The strip's own background, read from the padding left of the title
    // on each scanned row, so the bar's paint can change without breaking
    // the test's meaning.
    let mut rightmost = 0usize;
    for y in 6..45usize {
        let i = (y * 1280 + 4) * 4;
        let (r0, g0, b0) = (data[i] as i32, data[i + 1] as i32, data[i + 2] as i32);
        for x in (0..1280usize).rev() {
            let i = (y * 1280 + x) * 4;
            if data[i + 3] == 255
                && (data[i] as i32 - r0).abs()
                    + (data[i + 1] as i32 - g0).abs()
                    + (data[i + 2] as i32 - b0).abs()
                    > 60
            {
                rightmost = rightmost.max(x);
                break;
            }
        }
    }
    // 1280 − 16 px of bar padding − the last icon's width leaves the
    // rightmost glyph near 1254; the broken layout stopped near 965.
    assert!(
        rightmost >= 1230,
        "the top bar's rightmost control ends at {rightmost}, not at the right edge"
    );
}

#[test]
fn wr01_the_opening_is_long_once_and_short_after_and_any_key_skips_it() {
    assert_eq!(splash_ms(true), SPLASH_FIRST_MS);
    assert!(splash_ms(false) <= 800, "a repeat launch is a blink");
    assert!(SPLASH_FIRST_MS > splash_ms(false));

    let mut driver = FrameDriver::new(vieww::foundation::Size::new(900.0, 600.0));
    let ui = Ui::new(
        driver.elements().runtime(),
        None,
        std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
    );
    ui.choose_splash(false);
    assert_eq!(ui.splash_len(), SPLASH_REPEAT_MS);
    assert!(ui.splash.get(), "the splash starts up");
    let key = KeyEvent::down(LogicalKey::Named(NamedKey::Enter), Duration::ZERO);
    assert!(ui.handle_key(&key), "the key that skips it is consumed");
    assert!(!ui.splash.get(), "any key skips the splash");
}

#[test]
fn wr01_pages_and_flings_move_a_scroll_area_and_stop() {
    let mut driver = FrameDriver::new(vieww::foundation::Size::new(900.0, 600.0));
    let s = kit::ScrollState::new(driver.elements().runtime());
    s.extent.set((500.0, 5000.0));
    s.page(1.0);
    assert!((s.at() - 450.0).abs() < 0.01, "a page is 90% of the window");
    s.page(-1.0);
    assert!(s.at() < 0.01);

    s.fling(2000.0);
    let mut frames = 0;
    while kit::step_flings(0.016) {
        frames += 1;
        assert!(frames < 600, "a fling must come to rest");
    }
    assert!(s.at() > 300.0, "it carried on after release: {}", s.at());

    s.to_end();
    s.fling(2000.0);
    assert!(!kit::step_flings(0.016), "a fling into the end stops there");
}

/// WR-01: a long session is a virtual list. 5,000 messages mount a
/// screenful of rows, scrolling moves the mounted window rather than growing
/// it, and a frame of scrolling stays inside a 60 Hz budget (measured here
/// on the CI/VM CPU in release; the farm's i5-7200U row is the receipt).
#[test]
fn wr01_a_5000_message_thread_mounts_a_screenful_and_scrolls_in_budget() {
    let _home = home_lock();
    std::env::set_var("WRIGHT_HOME", temp("virtual-home"));
    let size = Size::new(1280.0, 800.0);
    let mut driver = FrameDriver::new(size);
    shell::register(&mut driver);
    let ui = Ui::new(
        driver.elements().runtime(),
        None,
        std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
    );
    ui.splash.set(false);
    let dir = temp("virtual-proj").canonicalize().unwrap();
    let s = super::session::Session::open(driver.elements().runtime(), dir, 7_101);
    s.chat.set(
        (0..5000)
            .map(|i| {
                let text = if i % 3 == 0 {
                    format!("Message {i}: a longer reply that wraps onto a second line in the column, with **some markdown** and a `code span` in it so the row is not trivial.")
                } else {
                    format!("Message {i}")
                };
                (i % 2 == 0, text)
            })
            .collect(),
    );
    driver.set_root(super::thread::page(&ui, &s));
    let mut now = Duration::ZERO;
    for _ in 0..10 {
        now += Duration::from_millis(16);
        driver.draw_frame_at(now);
    }
    let rows = |d: &mut FrameDriver| d.elements().debug_tree().matches("Measured").count();
    let at_end = rows(&mut driver);
    assert!(at_end > 0 && at_end < 80, "{at_end} rows mounted of 5,000");

    s.scroll.to_start();
    let mut worst = Duration::ZERO;
    let mut total = Duration::ZERO;
    for _ in 0..120 {
        s.scroll.by(60.0);
        now += Duration::from_millis(16);
        let t = Instant::now();
        driver.draw_frame_at(now);
        let took = t.elapsed();
        total += took;
        worst = worst.max(took);
    }
    let mounted = rows(&mut driver);
    assert!(
        mounted < 80,
        "the window slid rather than grew: {mounted} rows"
    );
    let mean = total / 120;
    eprintln!(
        "wr01 virtual thread: {at_end} rows at the end, {mounted} after scrolling; \
         mean {mean:?}, worst {worst:?} per scrolled frame"
    );
    assert!(
        mean < Duration::from_micros(16_700),
        "mean {mean:?} per scrolled frame"
    );
}

#[test]
fn scrolled_content_fades_under_the_top_edge_instead_of_being_sliced() {
    // The stopped page once showed "Run 2" sliced in half right under
    // the stop banner, and the session page a stray hairline of the
    // request's bubble at the top: content scrolled up under the edge was
    // cut by a hard line. Now it fades into the page there.
    let _home = home_lock();
    let home = temp("fade");
    std::env::set_var("WRIGHT_HOME", &home);
    let size = Size::new(1280.0, 800.0);
    let mut driver = FrameDriver::new(size);
    shell::register(&mut driver);
    let ui = Ui::new(
        driver.elements().runtime(),
        None,
        std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
    );
    let p = ui.pal();
    let loud = Color::rgb(255, 0, 255);
    let state = super::kit::ScrollState::new(driver.elements().runtime());
    let tall: Vec<WidgetNode> = (0..40)
        .map(|_| Container::new().height(100.0).color(loud).into())
        .collect();
    let body: WidgetNode = Flex::column()
        .cross_axis_alignment(CrossAxisAlignment::Stretch)
        .children(tall)
        .into();
    driver.set_root(super::kit::scroll_area(&ui, &state, body));
    let mut frame = 0u64;
    settle_frames(&mut driver, &ui, &mut frame);
    let pixel = |bytes: &[u8], x: usize, y: usize| {
        let i = (y * 1280 + x) * 4;
        (bytes[i], bytes[i + 1], bytes[i + 2])
    };

    // At the top nothing is under the edge: the content starts there.
    let at_top = frame_bytes(&mut driver);
    assert_eq!(pixel(&at_top, 640, 1), (255, 0, 255), "unscrolled: no fade");

    // Scrolled: the very top row is the page, not a slice of content...
    state.offset.set(250.0);
    settle_frames(&mut driver, &ui, &mut frame);
    let scrolled = frame_bytes(&mut driver);
    let (r, g, b) = pixel(&scrolled, 640, 0);
    let ground = (p.ground.r, p.ground.g, p.ground.b);
    let near = |a: u8, b: u8| (a as i32 - b as i32).abs() <= 12;
    assert!(
        near(r, ground.0) && near(g, ground.1) && near(b, ground.2),
        "the top edge shows the page ({ground:?}), got {:?}",
        (r, g, b)
    );
    // ...and below the fade the content is untouched.
    let below = super::kit::TOP_FADE as usize + 12;
    assert_eq!(
        pixel(&scrolled, 640, below),
        (255, 0, 255),
        "content below the fade is drawn as is"
    );
}

// ── the postcard: hold, then drag, turns the session over ──────────

/// A shell on a project page with a short conversation, settled.
fn postcard_shell(tag: &str, id: u64) -> (FrameDriver, Ui, std::path::PathBuf) {
    let home = temp(tag);
    std::env::set_var("WRIGHT_HOME", &home);
    let mut driver = FrameDriver::new(Size::new(1280.0, 800.0));
    shell::register(&mut driver);
    let ui = Ui::new(
        driver.elements().runtime(),
        None,
        std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
    );
    driver.set_root(shell::root(&ui));
    ui.splash.set(false);
    let dir = temp(&format!("{tag}-proj")).canonicalize().unwrap();
    let s = super::session::Session::open(driver.elements().runtime(), dir, id);
    s.chat.set(vec![
        (true, "Summarise the CSVs every Monday".into()),
        (
            false,
            "Done. The plan reads the CSVs and emails a one-page summary.".into(),
        ),
    ]);
    ui.sessions.set(vec![s]);
    ui.go(1);
    let mut frame = 0;
    settle_frames(&mut driver, &ui, &mut frame);
    (driver, ui, home)
}

/// Press at `from`, rest `rest_ms`, then move to `to` in steps and let go.
/// Returns the time of the release.
fn hold_and_drag(driver: &mut FrameDriver, from: Offset, to: Offset, rest_ms: u64) -> Duration {
    use vieww::foundation::{PointerEvent, PointerId};
    let id = PointerId(1);
    let ms = Duration::from_millis;
    driver.handle_pointer(&PointerEvent::down(id, from, ms(1000)));
    let mut t = 1000 + rest_ms;
    driver.tick_pointers(ms(t));
    driver.draw_frame_at(ms(t));
    let mut last = from;
    for i in 1..=12 {
        t += 16;
        let k = i as f32 / 12.0;
        let p = Offset::new(
            from.dx + (to.dx - from.dx) * k,
            from.dy + (to.dy - from.dy) * k,
        );
        driver.handle_pointer(&PointerEvent::moved(id, last, p, ms(t)));
        driver.tick_pointers(ms(t));
        driver.draw_frame_at(ms(t));
        last = p;
    }
    t += 16;
    driver.handle_pointer(&PointerEvent::up(id, to, ms(t)));
    driver.draw_frame_at(ms(t));
    ms(t)
}

#[test]
fn holding_then_dragging_turns_the_session_over_to_its_engine_and_back() {
    let _home = home_lock();
    let (mut driver, ui, _) = postcard_shell("postcard", 7_101);
    assert_eq!(ui.engine.get(), EngineView::Hidden);
    // Over the reply itself, not only the gaps: the words do not take a
    // grab that goes sideways.
    let reply = driver
        .semantics()
        .nodes()
        .iter()
        .find(|n| {
            n.label
                .as_deref()
                .is_some_and(|l| l.starts_with("Done. The plan"))
        })
        .map(|n| n.bounds)
        .expect("the reply is on screen");
    let from = Offset::new(reply.left + 30.0, reply.top + reply.height() / 2.0);
    hold_and_drag(
        &mut driver,
        from,
        Offset::new(from.dx + 600.0, from.dy),
        400,
    );
    assert_eq!(
        ui.engine.get(),
        EngineView::Open,
        "turned past half way: the engine is up"
    );
    assert!(!ui.lifted.get(), "and the card was put down");

    // Back the other way, from anywhere on the engine side.
    let from = Offset::new(900.0, 500.0);
    hold_and_drag(
        &mut driver,
        from,
        Offset::new(from.dx - 600.0, from.dy),
        400,
    );
    assert_eq!(
        ui.engine.get(),
        EngineView::Hidden,
        "and back to the conversation"
    );
}

#[test]
fn a_short_turn_settles_back_and_a_quick_drag_is_not_a_turn() {
    let _home = home_lock();
    let (mut driver, ui, _) = postcard_shell("postcard-short", 7_102);
    let from = Offset::new(640.0, 400.0);
    hold_and_drag(
        &mut driver,
        from,
        Offset::new(from.dx + 120.0, from.dy),
        400,
    );
    assert_eq!(
        ui.engine.get(),
        EngineView::Hidden,
        "a nudge falls back face up"
    );
    assert!(!ui.lifted.get());
    // No rest first: a swipe, a scroll, a selection, never a turn.
    hold_and_drag(&mut driver, from, Offset::new(from.dx + 600.0, from.dy), 0);
    assert_eq!(
        ui.engine.get(),
        EngineView::Hidden,
        "a hand already moving is not a grab"
    );
    // Rested, then up or down: that is the thread's scroll, not a turn.
    hold_and_drag(
        &mut driver,
        from,
        Offset::new(from.dx, from.dy - 300.0),
        400,
    );
    assert_eq!(
        ui.engine.get(),
        EngineView::Hidden,
        "a rested scroll still scrolls"
    );
    assert!(!ui.lifted.get(), "and nothing was picked up");
}

/// Mid-turn pictures, for the eye: the card a third of the way over
/// (conversation side, squeezed and shading) and two thirds (engine side).
#[test]
fn postcard_mid_turn_pictures() {
    let _home = home_lock();
    let (mut driver, ui, _) = postcard_shell("postcard-shots", 7_104);
    let out = std::env::var("WRIGHT_SHOTS").ok().map(PathBuf::from);
    let mut frame = 100;
    for (name, dx) in [("flip-a-third", 0.33), ("flip-two-thirds", 0.67)] {
        ui.pick_up_card();
        ui.flip_drag.set(1280.0 * shell::FLIP_REACH * dx);
        settle_frames(&mut driver, &ui, &mut frame);
        let (png, _) = NativeRenderer::new()
            .render_to_png(driver.scene(), 1280, 800, ui.pal().ground)
            .unwrap();
        assert!(!png.is_empty());
        if let Some(dir) = &out {
            std::fs::write(dir.join(format!("{name}.png")), png).unwrap();
        }
        ui.lifted.set(false);
        ui.flip_drag.set(0.0);
    }
}

#[test]
fn the_turn_follows_the_hand_and_lands_on_either_side() {
    // Held, the card is as far over as it was dragged, either way.
    assert_eq!(shell::flip_progress(0.0, 0.0, 1000.0, true), 0.0);
    let half = 1000.0 * shell::FLIP_REACH / 2.0;
    assert!((shell::flip_progress(0.0, half, 1000.0, true) - 0.5).abs() < 1e-4);
    assert!((shell::flip_progress(0.0, -half, 1000.0, true) - 0.5).abs() < 1e-4);
    assert_eq!(
        shell::flip_progress(0.0, 99_999.0, 1000.0, true),
        1.0,
        "never past over"
    );
    assert!(
        (shell::flip_progress(1.0, half, 1000.0, true) - 0.5).abs() < 1e-4,
        "from the back, toward the front"
    );
    // At rest, which side is up.
    assert_eq!(shell::flip_progress(1.0, 400.0, 1000.0, false), 1.0);
}

#[test]
fn a_fling_turns_it_however_short() {
    let _home = home_lock();
    let (_driver, ui, _) = postcard_shell("postcard-fling", 7_103);
    ui.pick_up_card();
    ui.drag_card(60.0);
    ui.put_down_card(shell::FLIP_FLING + 100.0);
    assert_eq!(ui.engine.get(), EngineView::Open, "flung, it goes over");
    ui.pick_up_card();
    ui.drag_card(60.0);
    ui.put_down_card(-(shell::FLIP_FLING + 100.0));
    assert_eq!(
        ui.engine.get(),
        EngineView::Open,
        "a fling against the drag does not"
    );
    ui.set_overview(true);
    ui.pick_up_card();
    assert!(
        !ui.lifted.get(),
        "no single card to pick up in the overview"
    );
}

// ── the back of a reply: how it was made ──────────────────────────

#[test]
fn each_reply_keeps_a_note_of_how_it_was_made_and_a_reopen_still_has_it() {
    let _home = home_lock();
    let home = temp("reply-notes");
    std::env::set_var("WRIGHT_HOME", &home);
    let mut driver = FrameDriver::new(Size::new(800.0, 600.0));
    let dir = temp("reply-notes-proj").canonicalize().unwrap();
    let s = super::session::Session::open(driver.elements().runtime(), dir.clone(), 7_201);
    s.say("Make a weekly report".into());

    use wright_engine::interview::InterviewIo as _;
    let (_tx, rx) = std::sync::mpsc::channel::<super::session::Reply>();
    let mut io = super::session::ChannelIo {
        earlier: Vec::new(),
        now: Default::default(),
        first: Some("Make a weekly report".into()),
        rx,
        shared: std::sync::Arc::clone(&s.shared),
        wake: super::session::WakeHandle(None),
        how: Default::default(),
    };
    io.endpoint(
        "glm-5.3-flash",
        "zai",
        "https://api.z.ai/api/paas/v4",
        Some("low"),
    );
    assert_eq!(io.ask().as_deref(), Some("Make a weekly report"));
    io.thinking("They want it every Monday, as one page.");
    std::thread::sleep(Duration::from_millis(30));
    io.partial("Which");
    io.partial("Which folder holds the CSVs?");
    io.say("Which folder holds the CSVs?");
    s.pump();

    let chat = s.chat.get();
    let at = chat.len() - 1;
    assert!(!chat[at].0, "the reply is the last message");
    let note = s
        .notes
        .get()
        .get(&at)
        .cloned()
        .expect("the reply has a note");
    assert_eq!(note.model, "glm-5.3-flash");
    assert_eq!(note.via, "zai");
    assert_eq!(note.host, "api.z.ai");
    assert_eq!(note.effort.as_deref(), Some("low"));
    assert_eq!(note.thinking, "They want it every Monday, as one page.");
    assert!(note.first_word_ms.is_some_and(|f| f >= 25), "{note:?}");
    assert!(note.took_ms >= note.first_word_ms.unwrap(), "{note:?}");

    // Reopened (from Saved, or the next launch): the back is still there,
    // at the same place, and your own message has none.
    let again = super::session::Session::open(driver.elements().runtime(), dir, 7_202);
    let notes = again.notes.get();
    assert_eq!(notes.get(&at), Some(&note));
    assert!(!notes.contains_key(&(at - 1)));
    std::env::remove_var("WRIGHT_HOME");
}

#[test]
fn where_a_reply_came_from_reads_as_a_place() {
    use super::session::host_of;
    assert_eq!(host_of("https://api.z.ai/api/paas/v4"), "api.z.ai");
    assert_eq!(
        host_of("https://b8afeead4ca6b8967b.gradio.live/v1"),
        "b8afeead4ca6b8967b.gradio.live"
    );
    assert_eq!(host_of("http://localhost:11434/v1"), "this machine");
    assert_eq!(host_of("http://127.0.0.1:8080"), "this machine");
    assert_eq!(host_of("https://example.com:8443/v1?x=1"), "example.com");
    assert_eq!(host_of(""), "this machine");
}

fn noted_shell(tag: &str, id: u64) -> (FrameDriver, Ui, super::session::Session) {
    let (driver, ui, _) = postcard_shell(tag, id);
    let s = ui.current_session().unwrap();
    s.notes.set(
        [(
            1usize,
            super::session::ReplyNote {
                model: "glm-5.3-flash".into(),
                via: "zai".into(),
                host: "api.z.ai".into(),
                effort: Some("low".into()),
                first_word_ms: Some(1_840),
                took_ms: 4_210,
                thinking: "They want a weekly summary of the CSVs, sent Monday morning. \
                           Ask which folder, then confirm the recipient."
                    .into(),
            },
        )]
        .into_iter()
        .collect(),
    );
    (driver, ui, s)
}

#[test]
fn holding_still_on_a_reply_turns_it_over_and_how_turns_it_back() {
    use vieww::foundation::{PointerEvent, PointerId};
    let _home = home_lock();
    let (mut driver, ui, s) = noted_shell("reply-turn", 7_203);
    let mut frame = 20;
    settle_frames(&mut driver, &ui, &mut frame);
    let tree = vieww::debug_tree(super::thread::page(&ui, &s));
    assert!(tree.contains("How"), "the front offers How");
    assert!(
        !tree.contains("How this reply was made\""),
        "and shows its words, not its note"
    );

    let reply = driver
        .semantics()
        .nodes()
        .iter()
        .find(|n| {
            n.label
                .as_deref()
                .is_some_and(|l| l.starts_with("Done. The plan"))
        })
        .map(|n| n.bounds)
        .expect("the reply is on screen");
    let p = Offset::new(reply.left + 30.0, reply.top + reply.height() / 2.0);
    let ms = Duration::from_millis;
    driver.handle_pointer(&PointerEvent::down(PointerId(1), p, ms(5_000)));
    driver.tick_pointers(ms(5_600));
    driver.draw_frame_at(ms(5_600));
    driver.handle_pointer(&PointerEvent::up(PointerId(1), p, ms(5_650)));
    assert_eq!(
        s.turned.get(),
        Some(1),
        "held still: this reply turned over"
    );
    assert_eq!(ui.engine.get(), EngineView::Hidden, "the session did not");

    let back = vieww::debug_tree(super::thread::page(&ui, &s));
    for fact in [
        "glm-5.3-flash",
        "zai · api.z.ai",
        "first words after 1.8 s, all of it in 4.2 s",
        "Turn back",
    ] {
        assert!(back.contains(fact), "the back says {fact:?}");
    }
    // Only one reply is ever turned; How (or Turn back) puts it back.
    s.turned.set(None);
    assert!(!vieww::debug_tree(super::thread::page(&ui, &s)).contains("Turn back"));
}

#[test]
fn a_reply_without_a_note_says_so_on_its_back() {
    let _home = home_lock();
    let (_driver, ui, _) = postcard_shell("reply-no-note", 7_204);
    let s = ui.current_session().unwrap();
    s.turned.set(Some(1));
    let tree = vieww::debug_tree(super::thread::page(&ui, &s));
    assert!(tree.contains("Not recorded"), "{tree}");
}

/// Pictures for the eye: a reply half-way over and fully turned.
#[test]
fn reply_turn_pictures() {
    let _home = home_lock();
    let (mut driver, ui, s) = noted_shell("reply-shots", 7_205);
    let out = std::env::var("WRIGHT_SHOTS").ok().map(PathBuf::from);
    let mut frame = 100;
    s.turned.set(Some(1));
    for (name, frames) in [("reply-turning", 14), ("reply-back", 60)] {
        for _ in 0..frames {
            frame += 1;
            ui.pump(&mut driver);
            driver.draw_frame_at(Duration::from_millis(frame * 8));
        }
        let (png, _) = NativeRenderer::new()
            .render_to_png(driver.scene(), 1280, 800, ui.pal().ground)
            .unwrap();
        if let Some(dir) = &out {
            std::fs::write(dir.join(format!("{name}.png")), png).unwrap();
        }
    }
}

// ── Allow has to mean it ──────────────────────────────────────────

fn approval_shell(tag: &str, id: u64) -> (FrameDriver, Ui, super::session::Session) {
    let (driver, ui, _) = postcard_shell(tag, id);
    let s = ui.current_session().unwrap();
    s.approvals.set(vec![(
        42,
        1,
        "Notifier".into(),
        "Send the summary email to the team list".into(),
    )]);
    (driver, ui, s)
}

fn button_at(driver: &FrameDriver, starts: &str) -> Offset {
    let b = driver
        .semantics()
        .nodes()
        .iter()
        .find(|n| n.label.as_deref().is_some_and(|l| l.starts_with(starts)))
        .map(|n| n.bounds)
        .unwrap_or_else(|| panic!("no {starts:?} on screen"));
    Offset::new(b.left + b.width() / 2.0, b.top + b.height() / 2.0)
}

fn press(driver: &mut FrameDriver, at: Offset, from_ms: u64, hold_ms: u64) {
    use vieww::foundation::{PointerEvent, PointerId};
    let ms = Duration::from_millis;
    driver.handle_pointer(&PointerEvent::down(PointerId(1), at, ms(from_ms)));
    let mut t = from_ms;
    while t < from_ms + hold_ms {
        t = (t + 50).min(from_ms + hold_ms);
        driver.tick_pointers(ms(t));
        driver.draw_frame_at(ms(t));
    }
    driver.handle_pointer(&PointerEvent::up(
        PointerId(1),
        at,
        ms(from_ms + hold_ms + 10),
    ));
    driver.draw_frame_at(ms(from_ms + hold_ms + 20));
}

#[test]
fn one_quick_press_never_allows_but_a_second_does() {
    let _home = home_lock();
    let (mut driver, ui, s) = approval_shell("allow-twice", 7_301);
    let mut frame = 20;
    settle_frames(&mut driver, &ui, &mut frame);
    let allow = button_at(&driver, "Allow: hold, or press twice");
    press(&mut driver, allow, 5_000, 60);
    assert_eq!(s.approvals.get().len(), 1, "a slip is not a yes");
    assert_eq!(
        s.allow_armed.get(),
        Some((42, 1)),
        "it is ready for a second press"
    );
    settle_frames(&mut driver, &ui, &mut frame);
    let again = button_at(&driver, "Press again to allow");
    press(&mut driver, again, 6_000, 60);
    assert!(s.approvals.get().is_empty(), "the second press allows");
    assert_eq!(s.allow_armed.get(), None);
}

#[test]
fn holding_allow_down_allows_and_letting_go_early_does_not() {
    let _home = home_lock();
    let (mut driver, ui, s) = approval_shell("allow-hold", 7_302);
    let mut frame = 20;
    settle_frames(&mut driver, &ui, &mut frame);
    let allow = button_at(&driver, "Allow: hold, or press twice");
    // Let go at 400 ms: short of the hold, and too long for a tap.
    press(&mut driver, allow, 5_000, 400);
    assert_eq!(s.approvals.get().len(), 1, "let go early: nothing happens");
    assert_eq!(s.allow_armed.get(), None, "and nothing is armed either");
    press(
        &mut driver,
        allow,
        7_000,
        super::thread::HOLD_TO_ALLOW.as_millis() as u64 + 100,
    );
    assert!(s.approvals.get().is_empty(), "held until full: allowed");
}

#[test]
fn refusing_is_still_one_press() {
    let _home = home_lock();
    let (mut driver, ui, s) = approval_shell("refuse-once", 7_303);
    let mut frame = 20;
    settle_frames(&mut driver, &ui, &mut frame);
    // The button, not the "Don't allow" that a left drag uncovers under
    // the card: the one in the row beside Allow.
    let allow = button_at(&driver, "Allow: hold, or press twice");
    let no = driver
        .semantics()
        .nodes()
        .iter()
        .filter(|n| n.label.as_deref() == Some("Don't allow"))
        .map(|n| n.bounds)
        .min_by(|a, b| {
            (a.left - allow.dx)
                .abs()
                .total_cmp(&(b.left - allow.dx).abs())
        })
        .map(|b| Offset::new(b.left + b.width() / 2.0, b.top + b.height() / 2.0))
        .expect("Don't allow is on screen");
    press(&mut driver, no, 5_000, 60);
    assert!(s.approvals.get().is_empty(), "one press refuses");
}

/// How much of the Allow button is filled with the accent colour: the
/// share of the row of pixels through its middle, from its left edge to its
/// right, that is the fill and not the darker pill behind it.
fn allow_fill(driver: &FrameDriver, ui: &Ui) -> f32 {
    let bounds = driver
        .semantics()
        .nodes()
        .iter()
        .find(|n| {
            n.label
                .as_deref()
                .is_some_and(|l| l.starts_with("Allow: hold, or press twice"))
        })
        .map(|n| n.bounds)
        .expect("Allow is on screen");
    let size = driver.size();
    let (w, h) = (size.width as u32, size.height as u32);
    let (pixels, _) = NativeRenderer::new()
        .render_to_pixels(driver.scene(), w, h, ui.pal().ground)
        .unwrap();
    let data = pixels.data();
    let accent = ui.pal().accent;
    // Just under the top edge, clear of the words in the middle.
    let y = (bounds.top + 4.0) as usize;
    let (from, to) = (bounds.left as usize + 8, bounds.right as usize - 8);
    let filled = (from..to)
        .filter(|x| {
            let i = (y * w as usize + x) * 4;
            data[i].abs_diff(accent.r) <= 6
                && data[i + 1].abs_diff(accent.g) <= 6
                && data[i + 2].abs_diff(accent.b) <= 6
        })
        .count();
    filled as f32 / (to - from) as f32
}

/// The fill is the hold's own clock, so it runs under Reduce Motion as it
/// does without: part-way through the hold it is part-way full. (As an
/// animation it jumped to full the moment the button was pressed there, and
/// sat full for the half second in which nothing had been allowed.)
#[test]
fn the_allow_fill_follows_the_hold_under_reduced_motion_too() {
    use vieww::foundation::{Accessibility, PointerEvent, PointerId};
    let _home = home_lock();
    for reduce in [false, true] {
        let (mut driver, ui, s) = approval_shell("allow-reduced", 7_305);
        driver.set_accessibility(Accessibility {
            reduce_motion: reduce,
            ..Accessibility::default()
        });
        let mut frame = 20;
        settle_frames(&mut driver, &ui, &mut frame);
        let allow = button_at(&driver, "Allow: hold, or press twice");
        assert!(
            allow_fill(&driver, &ui) < 0.05,
            "empty before it is touched"
        );

        let ms = Duration::from_millis;
        driver.handle_pointer(&PointerEvent::down(PointerId(1), allow, ms(5_000)));
        let hold = super::thread::HOLD_TO_ALLOW.as_millis() as u64;
        let mut seen = Vec::new();
        for t in (5_000..5_000 + hold - 40).step_by(16) {
            driver.tick_pointers(ms(t));
            driver.draw_frame_at(ms(t));
            seen.push(allow_fill(&driver, &ui));
        }
        let half = seen[seen.len() / 2];
        assert!(
            (0.15..0.85).contains(&half),
            "reduce {reduce}: half way through the hold it is part-way full, not {half}: {seen:?}"
        );
        assert!(
            seen.windows(2).all(|w| w[1] >= w[0] - 0.02),
            "reduce {reduce}: and it only fills: {seen:?}"
        );
        assert_eq!(s.approvals.get().len(), 1, "nothing is allowed yet");

        // Held to the end: full, and allowed.
        for t in (5_000 + hold - 40..5_000 + hold + 120).step_by(16) {
            driver.tick_pointers(ms(t));
            driver.draw_frame_at(ms(t));
        }
        assert!(
            s.approvals.get().is_empty(),
            "reduce {reduce}: held until full: allowed"
        );
        driver.handle_pointer(&PointerEvent::up(
            PointerId(1),
            allow,
            ms(5_000 + hold + 200),
        ));
    }
}

/// For the eye: Allow part-way filled under a held press.
#[test]
fn hold_to_allow_picture() {
    use vieww::foundation::{PointerEvent, PointerId};
    let _home = home_lock();
    let (mut driver, ui, _s) = approval_shell("allow-shot", 7_304);
    let mut frame = 20;
    settle_frames(&mut driver, &ui, &mut frame);
    let allow = button_at(&driver, "Allow: hold, or press twice");
    let ms = Duration::from_millis;
    driver.handle_pointer(&PointerEvent::down(PointerId(1), allow, ms(5_000)));
    for t in (5_000..=5_300).step_by(16) {
        driver.tick_pointers(ms(t));
        driver.draw_frame_at(ms(t));
    }
    let (png, _) = NativeRenderer::new()
        .render_to_png(driver.scene(), 1280, 800, ui.pal().ground)
        .unwrap();
    if let Ok(dir) = std::env::var("WRIGHT_SHOTS") {
        std::fs::write(PathBuf::from(dir).join("hold-to-allow.png"), png).unwrap();
    }
}

// ── a crash last time is said once ────────────────────────────────

#[test]
fn a_crash_last_time_is_said_once_and_dismissed_for_good() {
    let _home = home_lock();
    let home = temp("crashed");
    std::env::set_var("WRIGHT_HOME", &home);
    let dir = wright_runtime::crash::dir();
    wright_runtime::crash::save(&dir, "Wright crash report\nboom\n").unwrap();

    let mut driver = FrameDriver::new(Size::new(1280.0, 800.0));
    shell::register(&mut driver);
    let ui = Ui::new(
        driver.elements().runtime(),
        None,
        std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
    );
    driver.set_root(shell::root(&ui));
    ui.splash.set(false);
    let mut frame = 0;
    settle_frames(&mut driver, &ui, &mut frame);
    let said = |d: &FrameDriver| {
        d.semantics().nodes().iter().any(|n| {
            n.label
                .as_deref()
                .is_some_and(|l| l.starts_with("Wright closed unexpectedly"))
        })
    };
    assert!(said(&driver), "the window says what happened");
    ui.dismiss_crash();
    settle_frames(&mut driver, &ui, &mut frame);
    assert!(!said(&driver), "and stops saying it");

    // The next launch does not say it again.
    let again = Ui::new(
        driver.elements().runtime(),
        None,
        std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
    );
    assert_eq!(again.crashed.get(), None);
    std::env::remove_var("WRIGHT_HOME");
}

/// A question the Interviewer asks becomes a card; a tap answers it, the
/// answer goes back to the interview as the person's words, and the card
/// joins the deck behind the next one.
#[test]
fn questions_are_cards_and_a_tap_answers() {
    let size = Size::new(1280.0, 800.0);
    let mut driver = FrameDriver::new(size);
    shell::register(&mut driver);
    let ui = Ui::new(
        driver.elements().runtime(),
        None,
        std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
    );
    driver.set_root(shell::root(&ui));
    ui.splash.set(false);
    let dir = temp("deck-proj").canonicalize().unwrap();
    let s = super::session::Session::open(driver.elements().runtime(), dir, 7_003);
    let (tx, rx) = std::sync::mpsc::channel::<super::session::Reply>();
    *s.shared.to_interview.lock().unwrap() = Some(tx);
    let shared = std::sync::Arc::clone(&s.shared);
    let worker = std::thread::spawn(move || {
        use wright_engine::interview::{InterviewIo as _, Question};
        let mut io = super::session::ChannelIo {
            earlier: Vec::new(),
            now: Default::default(),
            first: None,
            rx,
            shared,
            wake: super::session::WakeHandle(None),
            how: Default::default(),
        };
        let one = io.clarify(&Question {
            text: "When?".into(),
            options: vec!["7am".into(), "8am".into()],
            multiple: false,
            other: true,
        });
        let two = io.clarify(&Question {
            text: "What should it show?".into(),
            options: vec!["Titles".into(), "Summaries".into(), "Points".into()],
            multiple: true,
            other: true,
        });
        (one, two)
    });
    let wait_for = |s: &super::session::Session, want: &str| {
        for _ in 0..200 {
            s.pump();
            if s.question.get().is_some_and(|q| q.text == want) {
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("no card for {want}");
    };
    wait_for(&s, "When?");
    let tree = vieww::debug_tree(super::thread::page(&ui, &s));
    assert!(
        tree.contains("Wright asks") && tree.contains("8am"),
        "the card is on the page: {tree}"
    );
    s.pick(1);
    assert!(
        s.question.get().is_none(),
        "a one-answer card answers at once"
    );
    wait_for(&s, "What should it show?");
    s.pick(0);
    s.pick(2);
    s.pick(2);
    s.pick(1);
    assert_eq!(s.picks.get(), vec![0, 1]);
    let tree = vieww::debug_tree(super::thread::page(&ui, &s));
    assert!(
        tree.contains("Send 2 choices") && tree.contains("answered"),
        "{tree}"
    );
    s.send_picks();
    let (one, two) = worker.join().unwrap();
    assert_eq!(one.as_deref(), Some("8am"));
    assert_eq!(two.as_deref(), Some("Titles, Summaries"));
    assert_eq!(s.asked.get().len(), 2);
    let chat = s.chat.get();
    assert!(
        chat.iter().any(|(you, t)| *you && t == "8am"),
        "answers are the person's words: {chat:?}"
    );
}

/// Editing a plan by hand: each edit is checked, a bad one is refused
/// with the reason, and nothing reaches the project before the Confirm
/// Gate says yes.
#[test]
fn a_plan_edited_by_hand_is_saved_only_through_the_gate() {
    let _home = home_lock();
    let home = temp("edit-home");
    std::env::set_var("WRIGHT_HOME", &home);
    let size = Size::new(1280.0, 800.0);
    let mut driver = FrameDriver::new(size);
    shell::register(&mut driver);
    let ui = Ui::new(
        driver.elements().runtime(),
        None,
        std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
    );
    driver.set_root(shell::root(&ui));
    ui.splash.set(false);
    let dir = temp("edit-proj").canonicalize().unwrap();
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../examples/hn-digest/blueprint.kdl");
    let bp =
        wright_core::blueprint::parse::blueprint(&std::fs::read_to_string(src).unwrap()).unwrap();
    wright_engine::interview::write_confirmed(&dir, bp).unwrap();
    let s = super::session::Session::open(driver.elements().runtime(), dir.clone(), 7_004);
    use wright_engine::edit::Edit;
    assert!(s.edit(Edit::AddAgent {
        name: "Translator".into(),
        goal: "Translate the summaries".into()
    }));
    assert!(s.edit(Edit::Feed {
        from: "Summarizer".into(),
        to: "Translator".into(),
        on: true
    }));
    assert!(!s.edit(Edit::Feed {
        from: "Mailer".into(),
        to: "Fetcher".into(),
        on: true
    }));
    assert!(matches!(s.edit_note.get(), Some(Err(e)) if e.contains("loop")));
    // The project still has its confirmed plan.
    let on_disk = wright_engine::load_blueprint(&dir).unwrap();
    assert!(on_disk.agent("Translator").is_none());
    assert!(s
        .draft_view
        .get()
        .unwrap()
        .cards()
        .any(|c| c.name == "Translator"));
    // Review: the gate opens with the changes first.
    s.review_edits();
    let lines = s.confirm.get().unwrap();
    assert_eq!(lines[0].source, "edit");
    assert!(lines.iter().any(|l| l.text == "Adds Translator."));
    // "Keep editing" keeps the draft; "Save the plan" writes it.
    s.answer_confirm(false);
    assert!(s.draft.get().is_some() && s.confirm.get().is_none());
    s.review_edits();
    s.answer_confirm(true);
    assert!(s.draft.get().is_none());
    assert!(wright_engine::load_blueprint(&dir)
        .unwrap()
        .agent("Translator")
        .is_some());
    assert!(s
        .plan
        .get()
        .unwrap()
        .cards()
        .any(|c| c.name == "Translator"));
    // The editor renders for the new agent, with its tools as chips.
    ui.go(0);
    ui.editing_plan.set(true);
    let tree = vieww::debug_tree(super::edit::editor(&ui, &ui.pal(), &s, "Translator"));
    assert!(
        tree.contains("Edit Translator")
            && tree.contains("http-read")
            && tree.contains("Save to library"),
        "{tree}"
    );
    std::env::remove_var("WRIGHT_HOME");
}

/// Frame cost of the window's busiest moments, measured: build + layout +
/// scene for one frame, on the main thread (what decides whether a frame
/// makes its 8 ms at 120 Hz). Prints p50 / p95 / worst per scenario.
/// `cargo test --release --features ui -- --ignored frame_budget --nocapture`
#[test]
#[ignore]
fn frame_budget() {
    let _home = home_lock();
    let home = temp("frames-home");
    std::env::set_var("WRIGHT_HOME", &home);
    let size = Size::new(1280.0, 800.0);
    let mut driver = FrameDriver::new(size);
    shell::register(&mut driver);
    let dir = temp("frames-proj").canonicalize().unwrap();
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../examples/hn-digest/blueprint.kdl");
    let bp =
        wright_core::blueprint::parse::blueprint(&std::fs::read_to_string(src).unwrap()).unwrap();
    wright_engine::interview::write_confirmed(&dir, bp).unwrap();
    let ui = Ui::new(
        driver.elements().runtime(),
        Some(dir.clone()),
        std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
    );
    driver.set_root(shell::root(&ui));
    ui.splash.set(false);
    ui.go(1);
    let s = ui.current_session().unwrap();
    // A long conversation, as a busy session has.
    s.chat.set(
        (0..400)
            .map(|i| {
                (
                    i % 2 == 0,
                    format!("Message {i}: {}", "words and more words ".repeat(1 + i % 7)),
                )
            })
            .collect(),
    );
    let mut t = 0u64;
    let mut run = |name: &str, frames: usize, step: &mut dyn FnMut(usize)| {
        let mut times = Vec::new();
        for i in 0..frames {
            step(i);
            ui.pump(&mut driver);
            t += 8;
            let start = Instant::now();
            driver.draw_frame_at(Duration::from_millis(t));
            times.push(start.elapsed().as_secs_f64() * 1000.0);
        }
        if std::env::var_os("FRAMES_RAW").is_some() {
            println!(
                "{name}: {:?}",
                times
                    .iter()
                    .map(|t| (t * 10.0).round() / 10.0)
                    .collect::<Vec<_>>()
            );
        }
        times.sort_by(f64::total_cmp);
        let q = |f: f64| times[((times.len() - 1) as f64 * f) as usize];
        println!(
            "{name:<28} p50 {:6.2} ms   p95 {:6.2} ms   worst {:6.2} ms",
            q(0.5),
            q(0.95),
            q(1.0)
        );
        q(0.95)
    };
    // Warm up: first frames build everything.
    run("open (warm-up)", 10, &mut |_| {});
    run("idle", 60, &mut |_| {});
    run("scroll the thread", 120, &mut |i| {
        s.scroll.offset.set(2000.0 + i as f32 * 37.0)
    });
    run("reply streaming in", 120, &mut |i| {
        s.pending.set(Some(super::session::Pending {
            what: "Thinking".into(),
            text: "word ".repeat(i),
            thinking: String::new(),
            since: Instant::now(),
        }))
    });
    s.pending.set(None);
    run("swipe between pages", 120, &mut |i| {
        ui.dragging.set(i % 40 != 39);
        ui.drag.set(-((i % 40) as f32) * 12.0);
    });
    ui.dragging.set(false);
    ui.drag.set(0.0);
    use wright_engine::interview::Question;
    s.question.set(Some(Question {
        text: "Which?".into(),
        options: vec!["A".into(), "B".into(), "C".into()],
        multiple: true,
        other: true,
    }));
    run("question deck drag", 120, &mut |i| {
        s.deck_drag.set((i % 30 != 29, 0.0, i as u64 / 30));
        s.deck_at.set((i % 30) as f32 / 30.0);
    });
    s.question.set(None);
    ui.set_engine(EngineView::Open);
    ui.editing_plan.set(true);
    ui.selected.set(Some("Fetcher".into()));
    run("engine: edit an agent", 120, &mut |i| {
        if i % 20 == 0 {
            s.edit(wright_engine::edit::Edit::Tier {
                agent: "Fetcher".into(),
                quality: (i / 20) % 2 == 0,
            });
        }
    });
    std::env::remove_var("WRIGHT_HOME");
}

/// A short film of the new motion, frame by frame at 30 fps, for eyes:
/// a question arrives, is answered, the deck is swiped back; the plan is
/// edited in the Engine view; a page swipe lands with its speed.
/// `WRIGHT_FILM=<dir> cargo test --release --features ui -- --ignored motion_film`
#[test]
#[ignore]
fn motion_film() {
    let Some(out) = std::env::var_os("WRIGHT_FILM").map(PathBuf::from) else {
        return;
    };
    std::fs::create_dir_all(&out).unwrap();
    let _home = home_lock();
    let home = temp("film-home");
    std::env::set_var("WRIGHT_HOME", &home);
    let size = Size::new(1280.0, 800.0);
    let mut driver = FrameDriver::new(size);
    shell::register(&mut driver);
    let dir = temp("film-proj").canonicalize().unwrap();
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../examples/hn-digest/blueprint.kdl");
    let bp =
        wright_core::blueprint::parse::blueprint(&std::fs::read_to_string(src).unwrap()).unwrap();
    wright_engine::interview::write_confirmed(&dir, bp).unwrap();
    let ui = Ui::new(
        driver.elements().runtime(),
        Some(dir.clone()),
        std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
    );
    driver.set_root(shell::root(&ui));
    ui.splash.set(false);
    ui.go(1);
    let s = ui.current_session().unwrap();
    s.chat.set(vec![(
        true,
        "Email me the top Hacker News stories every morning, summarised.".into(),
    )]);
    let mut renderer = NativeRenderer::new();
    let mut t = 0u64;
    let mut n = 0usize;
    let mut film = |frames: usize, driver: &mut FrameDriver, step: &mut dyn FnMut(usize)| {
        for i in 0..frames {
            step(i);
            ui.pump(driver);
            t += 33;
            driver.draw_frame_at(Duration::from_millis(t));
            let (bytes, _) = renderer
                .render_to_png(driver.scene(), 1280, 800, ui.pal().ground)
                .unwrap();
            std::fs::write(out.join(format!("f{n:04}.png")), bytes).unwrap();
            n += 1;
        }
    };
    use wright_engine::interview::Question;
    let q1 = Question {
        text: "What time should it arrive?".into(),
        options: vec!["7am".into(), "8am".into(), "9am".into()],
        multiple: false,
        other: true,
    };
    let q2 = Question {
        text: "What should each story show?".into(),
        options: vec![
            "The title and link".into(),
            "A two-sentence summary".into(),
            "Points and comments".into(),
        ],
        multiple: true,
        other: true,
    };
    s.scroll.to_end();
    film(12, &mut driver, &mut |_| {});
    s.question.set(Some(q1.clone()));
    film(22, &mut driver, &mut |_| {});
    // Tap "8am": the card slides into the deck, the next one rises.
    s.asked.set(vec![super::session::Asked {
        question: q1.clone(),
        answer: "8am".into(),
    }]);
    s.question.set(Some(q2.clone()));
    film(26, &mut driver, &mut |i| {
        if i == 10 {
            s.picks.set(vec![0]);
        }
        if i == 16 {
            s.picks.set(vec![0, 1]);
        }
    });
    // Drag the deck right to look back, then let go with a flick home.
    film(30, &mut driver, &mut |i| {
        if i < 14 {
            s.deck_drag.set((true, 0.0, 0));
            s.deck_at.set(i as f32 / 13.0);
        } else if i == 14 {
            s.deck_drag.set((false, -3.0, 1));
            s.deck_at.set(0.0);
        }
    });
    s.question.set(None);
    s.asked.set(Vec::new());
    // The Engine view: edit the plan.
    use wright_engine::edit::Edit;
    film(70, &mut driver, &mut |i| match i {
        0 => ui.set_engine(EngineView::Open),
        14 => ui.editing_plan.set(true),
        22 => ui.selected.set(Some("Fetcher".into())),
        34 => {
            s.edit(Edit::Tool {
                agent: "Fetcher".into(),
                tool: "files-read".into(),
                on: true,
            });
        }
        42 => {
            s.edit(Edit::Tier {
                agent: "Fetcher".into(),
                quality: true,
            });
        }
        52 => {
            s.edit(Edit::AddAgent {
                name: "Translator".into(),
                goal: "Translate the summaries into Hindi".into(),
            });
            ui.selected.set(Some("Translator".into()));
        }
        _ => {}
    });
    film(30, &mut driver, &mut |i| {
        if i == 6 {
            s.review_edits();
        }
    });
    s.discard_edits();
    ui.editing_plan.set(false);
    ui.set_engine(EngineView::Hidden);
    // A page swipe that lands with its speed.
    film(36, &mut driver, &mut |i| {
        if i < 8 {
            ui.dragging.set(true);
            ui.drag.set(i as f32 * 40.0);
        } else if i == 8 {
            ui.dragging.set(false);
            let (seq, _) = ui.swipe_kick.get();
            ui.swipe_kick.set((seq + 1, 2400.0));
            ui.drag.set(0.0);
            ui.go(0);
        }
    });
    std::env::remove_var("WRIGHT_HOME");
}

/// Typing your own answer while a card is open answers the card: it joins
/// the deck and its choices are gone, so a later tap cannot send a second,
/// stale answer.
#[test]
fn a_typed_answer_closes_the_open_card() {
    let mut driver = FrameDriver::new(Size::new(1280.0, 800.0));
    shell::register(&mut driver);
    let dir = temp("deck-typed").canonicalize().unwrap();
    let s = super::session::Session::open(driver.elements().runtime(), dir, 7_005);
    let (tx, rx) = std::sync::mpsc::channel::<super::session::Reply>();
    *s.shared.to_interview.lock().unwrap() = Some(tx);
    let shared = std::sync::Arc::clone(&s.shared);
    let worker = std::thread::spawn(move || {
        use wright_engine::interview::{InterviewIo as _, Question};
        let mut io = super::session::ChannelIo {
            earlier: Vec::new(),
            now: Default::default(),
            first: None,
            rx,
            shared,
            wake: super::session::WakeHandle(None),
            how: Default::default(),
        };
        io.clarify(&Question {
            text: "When?".into(),
            options: vec!["7am".into(), "8am".into()],
            multiple: false,
            other: true,
        })
    });
    for _ in 0..200 {
        s.pump();
        if s.question.get().is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(s.question.get().is_some(), "the card is open");
    s.composer
        .prompt
        .set(TextEditingValue::new("half past six"));
    assert!(s.send());
    assert_eq!(worker.join().unwrap().as_deref(), Some("half past six"));
    assert!(s.question.get().is_none(), "the card closed");
    let asked = s.asked.get();
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].answer, "half past six");
    // A tap now has no card to answer, and sends nothing.
    s.pick(0);
    assert_eq!(s.chat.get().iter().filter(|(you, _)| *you).count(), 1);
}

/// A policy that runs Wright's agents as shipped: the settings say so,
/// nothing can be opened for editing, and an edit already on disk can
/// still be reset (or no run could start).
#[test]
fn a_stock_agents_policy_locks_the_editor_but_keeps_reset() {
    let _home = home_lock();
    let home = temp("stock-home");
    std::env::set_var("WRIGHT_HOME", &home);
    let kind = wright_core::compiler::SystemKind::Reviewer;
    let edited = format!(
        "{}\nAlso check the spelling.",
        wright_agents::spec(kind).prompt
    );
    wright_agents::save_edit(&home, kind, &edited).unwrap();
    let mut driver = FrameDriver::new(Size::new(1280.0, 800.0));
    shell::register(&mut driver);
    let ui = Ui::new(
        driver.elements().runtime(),
        None,
        std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
    );
    ui.form.stock_agents.set(true);
    ui.form.agent_open.set(Some("Reviewer"));
    ui.form.tab.set(super::settings::Tab::AgentsTools);
    let tree = vieww::debug_tree(super::settings::page(&ui));
    assert!(
        tree.contains("runs these agents as shipped"),
        "the lock is said"
    );
    assert!(!tree.contains("Keep the words"), "the editor does not open");
    assert!(
        tree.contains("Reset to the original"),
        "the way back is there"
    );
    // Unlocked, the same card opens its editor.
    ui.form.stock_agents.set(false);
    let tree = vieww::debug_tree(super::settings::page(&ui));
    assert!(tree.contains("Keep the words"));
    let _ = wright_agents::reset_edit(&home, kind);
    std::env::remove_var("WRIGHT_HOME");
}

/// A question the model asks is one of its replies: it has a back too.
#[test]
fn a_question_has_a_back_like_any_reply() {
    let mut driver = FrameDriver::new(Size::new(800.0, 600.0));
    let dir = temp("question-note").canonicalize().unwrap();
    let s = super::session::Session::open(driver.elements().runtime(), dir, 7_006);
    let (tx, rx) = std::sync::mpsc::channel::<super::session::Reply>();
    *s.shared.to_interview.lock().unwrap() = Some(tx.clone());
    let shared = std::sync::Arc::clone(&s.shared);
    let worker = std::thread::spawn(move || {
        use wright_engine::interview::{InterviewIo as _, Question};
        let mut io = super::session::ChannelIo {
            earlier: Vec::new(),
            now: Default::default(),
            first: Some("a digest".into()),
            rx,
            shared,
            wake: super::session::WakeHandle(None),
            how: Default::default(),
        };
        io.endpoint("glm-5.3-flash", "zai", "https://api.z.ai/api/paas/v4", None);
        let _ = io.ask();
        io.thinking("They did not say when.");
        io.clarify(&Question {
            text: "When?".into(),
            options: vec!["7am".into(), "8am".into()],
            multiple: false,
            other: true,
        })
    });
    for _ in 0..200 {
        s.pump();
        if s.question.get().is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let chat = s.chat.get();
    let at = chat
        .iter()
        .position(|(you, t)| !*you && t == "When?")
        .expect("the question is in the chat");
    let note = s
        .notes
        .get()
        .get(&at)
        .cloned()
        .expect("the question has a note");
    assert_eq!(note.model, "glm-5.3-flash");
    assert_eq!(note.thinking, "They did not say when.");
    tx.send(super::session::Reply::Text("8am".into())).unwrap();
    assert_eq!(worker.join().unwrap().as_deref(), Some("8am"));
}

// ── sheets and pop-ups arrive and leave (UX-04) ───────────────────

/// A bare shell at `size`, past its opening, with its clock at `*t` ms.
fn shell_at(size: Size, t: &mut u64) -> (FrameDriver, Ui) {
    let mut driver = FrameDriver::new(size);
    shell::register(&mut driver);
    let ui = Ui::new(
        driver.elements().runtime(),
        None,
        std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
    );
    driver.set_root(shell::root(&ui));
    ui.splash.set(false);
    rest(&mut driver, t);
    (driver, ui)
}

/// Draw 60 Hz frames until nothing is moving (at least twelve, at most two
/// seconds' worth).
fn rest(driver: &mut FrameDriver, t: &mut u64) {
    let mut drawn = 0;
    while drawn < 12 || (driver.is_animating() && drawn < 125) {
        drawn += 1;
        *t += 16;
        driver.draw_frame_at(Duration::from_millis(*t));
    }
}

/// Whether anything on screen has a label starting with `label`.
fn said(driver: &FrameDriver, label: &str) -> bool {
    driver
        .semantics()
        .nodes()
        .iter()
        .any(|n| n.label.as_deref().is_some_and(|l| l.starts_with(label)))
}

/// Where a sheet's top edge is *drawn*, down the column at `x`: the first
/// row painted in the sheet's own surface colour. From the pixels, because a
/// sheet in flight is moved at paint time and its layout does not say where.
/// Only meaningful while the scrim is up: it is what keeps the window behind
/// (which has surfaces of its own) from being mistaken for the sheet.
fn sheet_top(driver: &FrameDriver, ui: &Ui, x: usize) -> Option<f32> {
    let size = driver.size();
    let (w, h) = (size.width as u32, size.height as u32);
    let (pixels, _) = NativeRenderer::new()
        .render_to_pixels(driver.scene(), w, h, ui.pal().ground)
        .unwrap();
    let data = pixels.data();
    let surface = ui.pal().surface;
    (0..h as usize)
        .find(|y| {
            let i = (y * w as usize + x) * 4;
            data[i].abs_diff(surface.r) <= 1
                && data[i + 1].abs_diff(surface.g) <= 1
                && data[i + 2].abs_diff(surface.b) <= 1
        })
        .map(|y| y as f32)
}

/// Settings used to be on screen in one frame and off it in the next. It
/// slides up into place, and when it is closed it stays in the tree until it
/// has slid away again.
#[test]
fn settings_slide_in_and_slide_out() {
    let _home = home_lock();
    std::env::set_var("WRIGHT_HOME", temp("sheet-slides"));
    let mut t = 0;
    let (mut driver, ui) = shell_at(Size::new(1280.0, 800.0), &mut t);
    assert!(!said(&driver, "Esc closes"));

    ui.open_settings();
    let mut tops = Vec::new();
    for _ in 0..30 {
        // Three frames a sample: the picture is what is measured, and a
        // picture of every frame is slow in a debug build.
        for _ in 0..3 {
            t += 16;
            driver.draw_frame_at(Duration::from_millis(t));
        }
        assert!(said(&driver, "Esc closes"), "the sheet is in the tree");
        tops.push(sheet_top(&driver, &ui, 640).unwrap_or(800.0));
    }
    let home = *tops.last().unwrap();
    assert!(
        tops[0] > home + 100.0,
        "it starts well below its place: {} against {home}",
        tops[0]
    );
    let moving = tops
        .windows(2)
        .filter(|w| (w[0] - w[1]).abs() > 0.5)
        .count();
    assert!(moving >= 4, "it travels over frames, not in one: {tops:?}");
    assert!(!driver.is_animating(), "and comes to rest");
    // Where the sheet has always sat: centred, 720 tall, in an 800 window.
    assert!((48.0..54.0).contains(&home), "at rest at {home}");

    ui.settings.set(false);
    for _ in 0..4 {
        t += 16;
        driver.draw_frame_at(Duration::from_millis(t));
    }
    assert!(said(&driver, "Esc closes"), "still drawn while it leaves");
    let leaving = sheet_top(&driver, &ui, 640).unwrap_or(800.0);
    assert!(leaving > home + 4.0, "on its way down: {leaving}");
    rest(&mut driver, &mut t);
    assert!(!said(&driver, "Esc closes"), "gone once it has left");
}

/// A sheet follows a drag downward and leaves when it is let go most of the
/// way out; a click on the dimmed window behind one closes it too. Both tell
/// the app, so its `open` never disagrees with the screen.
#[test]
fn a_sheet_is_thrown_away_by_a_drag_and_closed_by_a_click_outside() {
    use vieww::foundation::{PointerEvent, PointerId};
    let _home = home_lock();
    std::env::set_var("WRIGHT_HOME", temp("sheet-thrown"));
    let mut t = 0;
    let (mut driver, ui) = shell_at(Size::new(1280.0, 800.0), &mut t);
    let ms = Duration::from_millis;

    ui.help.set(true);
    rest(&mut driver, &mut t);
    let home = sheet_top(&driver, &ui, 640).expect("Help is open");

    // Take the sheet by its title and pull it down.
    let id = PointerId(1);
    let from = Offset::new(640.0, home + 24.0);
    driver.handle_pointer(&PointerEvent::down(id, from, ms(t)));
    let mut last = from;
    for _ in 0..20 {
        t += 16;
        let next = Offset::new(last.dx, last.dy + 16.0);
        driver.handle_pointer(&PointerEvent::moved(id, last, next, ms(t)));
        driver.draw_frame_at(ms(t));
        last = next;
    }
    let held = sheet_top(&driver, &ui, 640).expect("still held");
    // All of the hand's travel but the slop a drag needs to be told from a
    // tap (two 16 px steps of a finger's 18).
    assert!(
        (270.0..=320.0).contains(&(held - home)),
        "the sheet is under the hand: moved {} of 320",
        held - home
    );
    assert!(ui.help.get(), "nothing is decided while it is held");
    t += 16;
    driver.handle_pointer(&PointerEvent::up(id, last, ms(t)));
    rest(&mut driver, &mut t);
    assert!(!ui.help.get(), "thrown away: the app is told");
    // (By its first entry: the help button in the bar carries the sheet's
    // title as its own label.)
    assert!(
        !said(&driver, "Two-finger swipe"),
        "and it is out of the tree"
    );

    // Open again; a short drag is not a dismissal.
    ui.help.set(true);
    rest(&mut driver, &mut t);
    driver.handle_pointer(&PointerEvent::down(id, from, ms(t)));
    let mut last = from;
    for _ in 0..4 {
        t += 40;
        let next = Offset::new(last.dx, last.dy + 10.0);
        driver.handle_pointer(&PointerEvent::moved(id, last, next, ms(t)));
        driver.draw_frame_at(ms(t));
        last = next;
    }
    t += 400;
    driver.handle_pointer(&PointerEvent::up(id, last, ms(t)));
    rest(&mut driver, &mut t);
    assert!(ui.help.get(), "a nudge springs back");
    let back = sheet_top(&driver, &ui, 640).unwrap();
    assert!(
        (back - home).abs() < 1.5,
        "to where it was: {back} against {home}"
    );

    // A click on the dimmed window closes it.
    let outside = Offset::new(40.0, 400.0);
    driver.handle_pointer(&PointerEvent::down(id, outside, ms(t)));
    driver.handle_pointer(&PointerEvent::up(id, outside, ms(t + 30)));
    rest(&mut driver, &mut t);
    assert!(!ui.help.get(), "a click outside closes the sheet");
}

/// Where the device may not travel (the quality governor's last step, or a
/// person's choice), a sheet is simply there and then simply gone.
#[test]
fn where_the_device_may_not_travel_a_sheet_arrives_in_place() {
    use vieww::foundation::QualityProfile;
    let _home = home_lock();
    std::env::set_var("WRIGHT_HOME", temp("sheet-still"));
    let mut t = 0;
    let (mut driver, ui) = shell_at(Size::new(1280.0, 800.0), &mut t);
    ui.open_settings();
    rest(&mut driver, &mut t);
    let home = sheet_top(&driver, &ui, 640).unwrap();
    ui.settings.set(false);
    rest(&mut driver, &mut t);

    driver.set_quality(QualityProfile {
        layer_motion: false,
        ..QualityProfile::HIGH.without_effects()
    });
    ui.open_settings();
    t += 16;
    driver.draw_frame_at(Duration::from_millis(t));
    let first = sheet_top(&driver, &ui, 640).expect("there on the first frame");
    assert!((first - home).abs() < 1.5, "in place at once: {first}");

    ui.settings.set(false);
    for _ in 0..3 {
        t += 16;
        driver.draw_frame_at(Duration::from_millis(t));
    }
    assert!(!said(&driver, "Esc closes"), "and gone at once");
}

/// How many layouts overflow with the tree at rest as it is now.
///
/// Measured from a **whole** layout, top down, rather than from whatever was
/// reported on the way here: a frame that changes one part lays out the
/// subtrees that changed, and a child can be visited with its old
/// constraints before the parent that is about to hand it new ones — which
/// reports an overflow the same frame then corrects and nothing paints.
/// Resizing the surface by a point and back makes the root lay everything
/// out again, in order, and what that reports is what is on screen.
fn overflowing(driver: &mut FrameDriver, t: &mut u64, size: Size) -> usize {
    rest(driver, t);
    // Both ways: a row bounded only by its width is not laid out again for a
    // change of height, and would keep its overflow to itself.
    driver.resize(Size::new(size.width + 1.0, size.height + 1.0));
    *t += 16;
    driver.draw_frame_at(Duration::from_millis(*t));
    driver.resize(size);
    vieww::render::overflow::forget_reported();
    *t += 16;
    driver.draw_frame_at(Duration::from_millis(*t));
    vieww::render::overflow::reported()
}

/// Every screen, sheet and card Wright has, one after another, in a window
/// of `size`: `look` is called at each once it is the thing on screen. The
/// one list of "everything", so a check that must hold everywhere (it fits;
/// it can be reached by a finger) cannot miss a screen another check knows.
fn every_screen(
    size: Size,
    tag: &str,
    mut look: impl FnMut(&mut FrameDriver, &Ui, &mut u64, &str),
) {
    use wright_engine::interview::Question;
    let mut t = 0;
    let (mut driver, ui) = shell_at(size, &mut t);
    look(&mut driver, &ui, &mut t, "home");
    ui.set_overview(true);
    look(&mut driver, &ui, &mut t, "all sessions");
    ui.set_overview(false);
    ui.open_settings();
    for tab in [
        settings::Tab::Models,
        settings::Tab::AgentsTools,
        settings::Tab::Defaults,
        settings::Tab::Appearance,
        settings::Tab::Network,
        settings::Tab::Fleet,
        settings::Tab::Organization,
        settings::Tab::Workspace,
        settings::Tab::Project,
    ] {
        ui.form.tab.set(tab);
        look(&mut driver, &ui, &mut t, &format!("settings: {tab:?}"));
    }
    ui.settings.set(false);
    ui.help.set(true);
    look(&mut driver, &ui, &mut t, "help");
    ui.help.set(false);

    // A session with a conversation in it, then everything that can sit
    // on top of one: a question with its choices, a request to allow
    // something, and the engine behind it.
    let dir = temp(tag).canonicalize().unwrap();
    let s = super::session::Session::open(driver.elements().runtime(), dir, 7_400);
    s.chat.set(vec![
        (true, "Summarise the CSVs in my sales folder every Monday and email the team a one-page summary".into()),
        (
            false,
            "Done. The plan reads the CSVs, totals each region, and emails a one-page summary to the team list every Monday at nine.".into(),
        ),
    ]);
    ui.sessions.set(vec![s.clone()]);
    ui.go(1);
    look(&mut driver, &ui, &mut t, "a session");
    s.question.set(Some(Question {
        text: "Which regions should the summary cover, and who should it go to?".into(),
        options: vec![
            "Every region, to the whole team".into(),
            "Only the regions that changed, to their leads".into(),
            "Just the totals, to me".into(),
        ],
        multiple: true,
        other: true,
    }));
    look(&mut driver, &ui, &mut t, "a question");
    s.question.set(None);
    s.approvals.set(vec![(
        42,
        1,
        "Notifier".into(),
        "Send the summary email to the team list (twelve people) from your work address".into(),
    )]);
    look(&mut driver, &ui, &mut t, "a request to allow");
    s.approvals.set(Vec::new());
    ui.set_engine(EngineView::Open);
    look(&mut driver, &ui, &mut t, "the engine");
    ui.set_engine(EngineView::Hidden);
    ui.set_overview(true);
    look(&mut driver, &ui, &mut t, "all sessions, with one");
    ui.set_overview(false);
    ui.say(
        "Closed the session",
        Some(std::path::PathBuf::from("/tmp/nowhere")),
    );
    look(&mut driver, &ui, &mut t, "a toast");
}

/// Every screen, sheet and card fits the smallest window Wright allows
/// (half a 1366-wide laptop screen) and the sizes above it: nothing is laid
/// out into room it does not have, and no sheet is larger than its window.
#[test]
fn everything_fits_from_the_smallest_window_up() {
    let _home = home_lock();
    let home = temp("fits-small");
    std::env::set_var("WRIGHT_HOME", &home);
    // A crash notice too: it is the widest single line in the window.
    wright_runtime::crash::save(&wright_runtime::crash::dir(), "Wright crash report\n").unwrap();
    let smallest = super::MIN_WINDOW;
    let mut misfits = Vec::new();
    for size in [
        smallest,
        Size::new(800.0, 560.0),
        Size::new(960.0, 600.0),
        Size::new(1024.0, 640.0),
        Size::new(1366.0, 700.0),
        Size::new(1920.0, 1080.0),
    ] {
        let mut found: Vec<String> = Vec::new();
        every_screen(size, "fits-small-proj", |driver, _ui, t, what| {
            if overflowing(driver, t, size) > 0 {
                found.push(what.to_owned());
            }
        });
        if !found.is_empty() {
            misfits.push(format!("{}x{}: {found:?}", size.width, size.height));
        }
        for want in [Size::new(1000.0, 720.0), Size::new(560.0, 640.0)] {
            let fit = shell::sheet_size(size, want);
            assert!(fit.width <= size.width && fit.height <= size.height);
        }
    }
    std::env::remove_var("WRIGHT_HOME");
    assert!(
        misfits.is_empty(),
        "something did not fit (the reports are printed above):\n{}",
        misfits.join("\n")
    );
}

/// A finger, not only a mouse pointer, can press everything: on every screen
/// each thing that takes a tap can be reached across 44 points on one axis and
/// at least 24 on the other (or 36 both ways), however small it is drawn.
///
/// A laptop with a touch screen runs the same Wright as one without, and a
/// 14-point cross that must be hit exactly is a control only a mouse can use.
/// What is measured is where a press may land and still come to it, on the
/// screen as it is (`RenderTree::hit_test_reaching`). Two targets side by side
/// share the space between them, which is why the second number is smaller.
#[test]
fn a_finger_can_press_everything() {
    let _home = home_lock();
    let home = temp("finger");
    std::env::set_var("WRIGHT_HOME", &home);
    wright_runtime::crash::save(&wright_runtime::crash::dir(), "Wright crash report\n").unwrap();
    let mut small: Vec<String> = Vec::new();
    for size in [super::MIN_WINDOW, Size::new(1280.0, 800.0)] {
        every_screen(size, "finger-proj", |driver, _ui, t, what| {
            rest(driver, t);
            for target in driver.tap_targets() {
                // Drawn off the side of the window: no scroll reaches it.
                if target.drawn.left < -0.5 || target.drawn.right > size.width + 0.5 {
                    small.push(format!(
                        "{}x{} {what}: \"{}\" runs off the window, {:.0} to {:.0}",
                        size.width, size.height, target.says, target.drawn.left, target.drawn.right,
                    ));
                }
                if !target.suits_a_finger() {
                    small.push(format!(
                        "{}x{} {what}: \"{}\" drawn {:.0}x{:.0} at ({:.0}, {:.0}) can be reached across {:.0}x{:.0}",
                        size.width,
                        size.height,
                        target.says,
                        target.drawn.width(),
                        target.drawn.height(),
                        target.drawn.left,
                        target.drawn.top,
                        target.reach.width,
                        target.reach.height,
                    ));
                }
            }
        });
    }
    std::env::remove_var("WRIGHT_HOME");
    assert!(
        small.is_empty(),
        "{} targets a finger cannot reliably press:\n{}",
        small.len(),
        small.join("\n")
    );
}

/// The sentence on the Appearance page says what the governor is doing, and
/// a pinned choice is kept for the next launch.
#[test]
fn the_motion_setting_is_said_in_words_and_remembered() {
    use vieww_platform_winit::{QualityChoice, QualityLevel};
    let _home = home_lock();
    std::env::set_var("WRIGHT_HOME", temp("quality-choice"));
    let mut t = 0;
    let (_driver, ui) = shell_at(Size::new(1280.0, 800.0), &mut t);
    assert_eq!(ui.quality_choice.get(), QualityChoice::Automatic);
    assert_eq!(
        ui.quality_now.get(),
        "Everything is on: this computer is drawing on time."
    );

    ui.set_quality(QualityChoice::Pinned(QualityLevel::Still));
    assert_eq!(
        ui.quality_now.get(),
        "Soft shadows, fades and sliding pages are off: you chose this."
    );
    assert!(!ui.quality.profile().layer_motion);
    assert_eq!(
        store::quality_choice(),
        QualityChoice::Pinned(QualityLevel::Still),
        "kept for the next launch"
    );

    ui.set_quality(QualityChoice::Automatic);
    assert_eq!(store::quality_choice(), QualityChoice::Automatic);
    assert!(ui.quality.profile().layer_motion);
}

/// The cards on Home light as the pointer comes near, before it is on them,
/// and go dark again when it leaves. A device without effects draws none.
#[test]
fn a_card_lights_as_the_pointer_comes_near() {
    use vieww::foundation::QualityProfile;
    let _home = home_lock();
    std::env::set_var("WRIGHT_HOME", temp("lit"));
    let size = Size::new(1280.0, 800.0);
    let mut t = 0;
    let (mut driver, ui) = shell_at(size, &mut t);
    let picture = |driver: &FrameDriver| {
        let (pixels, _) = NativeRenderer::new()
            .render_to_pixels(driver.scene(), 1280, 800, ui.pal().ground)
            .unwrap();
        pixels.data().to_vec()
    };
    let hero = driver
        .tap_targets()
        .into_iter()
        .find(|target| target.says.contains("Speak instead"))
        .expect("the speak card is on Home")
        .drawn;
    let beside = Offset::new((hero.left + hero.right) / 2.0, hero.top - 10.0);

    let dark = picture(&driver);
    driver.handle_hover(Some(beside));
    rest(&mut driver, &mut t);
    assert!(picture(&driver) != dark, "ten points off, it has noticed");
    driver.handle_hover(None);
    rest(&mut driver, &mut t);
    assert!(picture(&driver) == dark, "and it is itself again after");

    driver.set_quality(QualityProfile::HIGH.without_effects());
    rest(&mut driver, &mut t);
    let plain = picture(&driver);
    driver.handle_hover(Some(beside));
    rest(&mut driver, &mut t);
    assert!(picture(&driver) == plain, "no effects, no light");
}

/// A toast that has been cleared still has its words on the way out. The
/// pop keeps the last bar it was given (`Pop::showing`); nothing outside it
/// remembers what the toast said, which is what a thread-local used to do.
#[test]
fn a_toast_keeps_its_words_while_it_sinks_away() {
    let _home = home_lock();
    std::env::set_var("WRIGHT_HOME", temp("toast-leaving"));
    let mut t = 0;
    let (mut driver, ui) = shell_at(Size::new(1280.0, 800.0), &mut t);
    ui.say("Closed the session", None);
    rest(&mut driver, &mut t);
    assert!(said(&driver, "Closed the session"));

    ui.toast.set(None);
    t += 16;
    driver.draw_frame_at(Duration::from_millis(t));
    assert!(
        said(&driver, "Closed the session"),
        "a frame after it was cleared it is still sinking, with its words"
    );
    assert!(driver.is_animating(), "it is on its way out");
    rest(&mut driver, &mut t);
    assert!(
        !said(&driver, "Closed the session"),
        "once it has sunk it is gone"
    );

    // A second toast while the first is leaving replaces it at once.
    ui.say("First", None);
    rest(&mut driver, &mut t);
    ui.say("Second", None);
    t += 16;
    driver.draw_frame_at(Duration::from_millis(t));
    assert!(said(&driver, "Second") && !said(&driver, "First"));
}

/// What a frame of a sheet sliding in costs on this machine: the build, the
/// layout and a whole-window raster on the CPU, at two window sizes, with
/// the effects on and with them off (the governor's "lean").
///
/// A measurement, not a gate: the numbers are what the governor reacts to on
/// real hardware, and this prints them so a run on the reference laptop and
/// on a Retina Mac can be read side by side.
///
/// ```console
/// cargo test -p wright --features ui --release --lib -- --ignored --nocapture measure_
/// ```
#[test]
#[ignore = "a measurement for real hardware: run in release with --ignored --nocapture"]
fn measure_a_sheet_sliding_in() {
    use vieww::foundation::QualityProfile;
    let _home = home_lock();
    std::env::set_var("WRIGHT_HOME", temp("measure-sheet"));
    for (w, h) in [(1280.0, 800.0), (1920.0, 1080.0)] {
        for (level, profile) in [
            ("full", QualityProfile::HIGH),
            ("lean", QualityProfile::HIGH.without_effects()),
        ] {
            let mut t = 0;
            let (mut driver, ui) = shell_at(Size::new(w, h), &mut t);
            driver.set_quality(profile);
            rest(&mut driver, &mut t);
            let mut renderer = NativeRenderer::new();
            let ground = ui.pal().ground;
            // Warm the caches a first frame fills (glyphs, shadows).
            let _ = renderer.render_to_pixels(driver.scene(), w as u32, h as u32, ground);
            ui.open_settings();
            let mut costs = Vec::new();
            for _ in 0..45 {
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
                "MEASURE wright sheet {w}x{h} {level}: p50 {:.1} ms, p95 {:.1} ms, worst {:.1} ms, {late} of {} frames over 16.7 ms",
                ms(costs[costs.len() / 2]),
                ms(costs[costs.len() * 95 / 100]),
                ms(*costs.last().unwrap()),
                costs.len()
            );
        }
    }
}
