//! The account, end to end, against the real server in this process: sign
//! up, sign in on a second device, sync, groups — and, each time, what the
//! server was left holding.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use travelnn::account::{Call, Kept, Pending, Remote, Reply, Status};
use travelnn::cal::Day;
use travelnn::store::Saved;
use travelnn::{build, App, Host, Motion, Pump, Screen};
use travelnn_crypto::account::Cost;
use travelnn_server::api::{Api, Request};
use travelnn_server::store::Memory;
use vieww::element::Runtime;
use vieww::TextEditingValue;

/// The server, called directly.
struct Direct(Arc<Api<Arc<Memory>>>);

impl Remote for Direct {
    fn send(&self, call: Call) -> Pending<Reply> {
        let api = self.0.clone();
        Box::pin(async move {
            let answer = api.handle(&Request::new(call.method, &call.path, call.token.as_deref(), &call.body)).await;
            Reply { status: answer.status, body: answer.body }
        })
    }
}

struct Server {
    api: Arc<Api<Arc<Memory>>>,
    store: Arc<Memory>,
}

fn server() -> Server {
    let store = Arc::new(Memory::default());
    Server { api: Arc::new(Api::new(store.clone(), [3u8; 32])), store }
}

/// One phone or browser.
struct Device {
    app: Rc<App>,
    pump: Rc<Pump>,
    kept: Rc<RefCell<Option<Kept>>>,
    _runtime: Runtime,
}

fn today() -> Day {
    Day::ymd(2026, 12, 27).unwrap()
}

fn device(server: &Server) -> Device {
    let runtime = Runtime::new();
    let pump = Pump::new();
    let kept = Rc::new(RefCell::new(None));
    let keeper = kept.clone();
    let host = Host {
        remote: Some(Rc::new(Direct(server.api.clone()))),
        spawn: Some(pump.spawner()),
        keep: Some(Rc::new(move |k: Option<&Kept>| *keeper.borrow_mut() = k.cloned())),
        // Quick, so the tests are: the shape is the same.
        cost: Some(Cost { memory_kib: 8 * 1024, passes: 1 }),
        ..Host::default()
    };
    let app = build(&runtime, Motion::Still, today(), Saved::fresh(), host);
    Device { app, pump, kept, _runtime: runtime }
}

impl Device {
    fn enter(&self, username: &str, password: &str, new: bool) {
        self.app.username.set(TextEditingValue::new(username));
        self.app.password.set(TextEditingValue::new(password));
        self.app.again.set(TextEditingValue::new(password));
        self.app.sign_in(new);
        self.pump.run();
    }

    fn status(&self) -> Status {
        self.app.account().unwrap().status.peek()
    }

    fn said(&self) -> String {
        self.app.account().unwrap().said.peek().unwrap_or_default()
    }

    fn refresh(&self) {
        self.app.refresh();
        self.pump.run();
    }

    fn groups(&self) -> Vec<travelnn::account::GroupView> {
        self.app.account().unwrap().groups.peek()
    }

    fn typed(&self, text: &str) {
        self.app.paste.set(TextEditingValue::new(text));
    }
}

#[test]
fn nothing_of_the_app_until_signed_in_and_the_password_is_not_kept() {
    let server = server();
    let phone = device(&server);
    assert_eq!(phone.app.gate(), Some(Status::SignedOut));
    phone.enter("teja", "short", true);
    assert_eq!(phone.status(), Status::SignedOut);
    assert!(phone.said().contains("8 characters"), "{}", phone.said());
    phone.enter("Te Ja!", "long enough password", true);
    assert!(phone.said().contains("username"), "{}", phone.said());

    phone.enter("teja", "long enough password", true);
    assert_eq!(phone.status(), Status::SignedIn, "{}", phone.said());
    assert_eq!(phone.app.gate(), None);
    assert_eq!(phone.app.password.peek().text, "", "the password is dropped once it has made keys");
    assert_eq!(phone.app.account().unwrap().username().as_deref(), Some("teja"));
    assert!(phone.kept.borrow().is_some(), "the device remembers the session");

    let other = device(&server);
    other.enter("teja", "long enough password", true);
    assert!(other.said().contains("taken"), "{}", other.said());
    other.enter("teja", "not the password", false);
    assert_eq!(other.status(), Status::SignedOut);
    assert!(other.said().contains("wrong username or password"), "{}", other.said());
    other.enter("nobody", "not the password", false);
    assert!(other.said().contains("wrong username or password"), "a name that does not exist reads the same");
}

#[test]
fn a_second_device_signs_in_and_has_everything_and_the_server_can_read_none_of_it() {
    let server = server();
    let phone = device(&server);
    phone.enter("teja", "correct horse battery", true);
    // A leave, a holiday with a telling name, and a trip.
    phone.app.toggle_leave(Day::ymd(2027, 1, 25).unwrap());
    phone.app.change(|s| {
        s.me.holidays.insert(Day::ymd(2027, 6, 9).unwrap(), "Hospital appointment".to_owned());
    });
    phone.app.budget.set(3);
    let windows = phone.app.windows();
    let trip = phone.app.draft(&windows[0]);
    phone.app.keep(trip.clone(), Some(&windows[0]));
    phone.pump.run();

    let laptop = device(&server);
    laptop.enter("teja", "correct horse battery", false);
    assert_eq!(laptop.status(), Status::SignedIn, "{}", laptop.said());
    assert_eq!(laptop.app.peek(|s| s.me.clone()), phone.app.peek(|s| s.me.clone()), "the laptop has the phone's calendar");
    assert_eq!(laptop.app.peek(|s| s.trips.len()), 1);
    assert_eq!(laptop.app.peek(|s| s.trips[0].stops.clone()), trip.stops);

    // What somebody who took the database would have.
    let dump = server.store.dump();
    assert!(dump.contains("account/teja") && dump.contains("vault/teja"), "{}", &dump[..200.min(dump.len())]);
    for secret in ["Hospital", "Republic Day", "correct horse", "holiday ", "leave ", &trip.name, "TNT1"] {
        assert!(!dump.contains(secret), "the database holds “{secret}” in the clear");
    }
    let token = phone.kept.borrow().as_ref().unwrap().token.clone();
    assert!(!dump.contains(&token), "sessions are kept hashed");

    // A change on the laptop reaches the phone when it next writes or looks.
    laptop.app.toggle_leave(Day::ymd(2027, 1, 27).unwrap());
    laptop.pump.run();
    phone.app.toggle_leave(Day::ymd(2027, 2, 1).unwrap());
    phone.pump.run();
    assert!(phone.said().contains("another device"), "{}", phone.said());
    assert_eq!(phone.app.peek(|s| s.me.leaves.clone()), laptop.app.peek(|s| s.me.leaves.clone()), "the phone took the laptop's");
}

#[test]
fn opening_the_app_again_does_not_ask_for_the_password_and_signing_out_forgets() {
    let server = server();
    let phone = device(&server);
    phone.enter("teja", "correct horse battery", true);
    phone.app.toggle_leave(Day::ymd(2027, 1, 25).unwrap());
    phone.pump.run();
    let kept = phone.kept.borrow().clone().unwrap();

    // The app is closed and opened: a new instance, the kept session.
    let reopened = device(&server);
    let account = reopened.app.account().unwrap();
    futures::executor::block_on(account.clone().resume(kept.clone()));
    assert_eq!(reopened.status(), Status::SignedIn);
    assert!(reopened.app.peek(|s| s.me.leaves.contains(&Day::ymd(2027, 1, 25).unwrap())));

    reopened.app.sign_out();
    reopened.pump.run();
    assert_eq!(reopened.status(), Status::SignedOut);
    assert!(reopened.kept.borrow().is_none());
    assert_eq!(reopened.app.peek(|s| s.clone()), Saved::fresh(), "what was theirs is off the device");
    assert_eq!(reopened.app.gate(), Some(Status::SignedOut));
    // The session is over on the server too: the old one opens nothing.
    let stale = device(&server);
    futures::executor::block_on(stale.app.account().unwrap().resume(kept));
    assert_eq!(stale.status(), Status::SignedOut);
}

#[test]
fn a_group_shares_free_days_and_trips_and_only_with_its_members() {
    let server = server();
    let (teja, asha, ravi) = (device(&server), device(&server), device(&server));
    teja.enter("teja", "correct horse battery", true);
    asha.enter("asha", "another long password", true);
    ravi.enter("ravi", "a third long password", true);
    // Asha works Saturdays and has one leave.
    asha.app.change(|s| {
        s.me.weekend = travelnn::leave::Weekend::Sun;
        s.me.allowance = 1;
    });
    asha.pump.run();

    teja.typed("Goa in March");
    teja.app.create_group();
    teja.pump.run();
    let group = teja.groups()[0].clone();
    assert_eq!((group.name.as_str(), group.members.clone(), group.locked), ("Goa in March", vec!["teja".to_owned()], false));

    teja.typed("nobody_here");
    teja.app.add_member(&group.id);
    teja.pump.run();
    assert!(teja.said().contains("nobody") || teja.said().contains("not signed in"), "{}", teja.said());
    teja.typed("asha");
    teja.app.add_member(&group.id);
    teja.pump.run();
    assert!(teja.said().contains("asha is in"), "{}", teja.said());

    // Asha opens the app: the secret is in her mail, and the group opens.
    asha.refresh();
    let hers = asha.groups()[0].clone();
    assert_eq!((hers.name.as_str(), hers.locked), ("Goa in March", false), "{}", asha.said());
    assert_eq!(hers.free.len(), 1, "she sees Teja's free days");
    assert_eq!(hers.free[0].name, "teja");
    // And Teja, looking again, sees hers.
    teja.refresh();
    let his = teja.groups()[0].clone();
    assert_eq!(his.free.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["asha"]);
    assert_eq!(his.free[0].left, 1);
    // Ravi is in no group and sees none.
    ravi.refresh();
    assert!(ravi.groups().is_empty());

    // Planning together: nobody spends more leave than Asha has.
    teja.app.budget.set(3);
    let alone = teja.app.windows();
    teja.app.plan_with(&his);
    teja.pump.run();
    assert_eq!(teja.app.screen.peek(), Screen::Plan);
    let together = teja.app.windows();
    assert!(together.iter().all(|w| w.cost <= 1), "{together:?}");
    assert!(alone[0].days() > together[0].days());

    // A trip put to the group reaches Asha, who takes it.
    let trip = teja.app.draft(&together[0]);
    let index = teja.app.keep(trip.clone(), None);
    teja.app.open_trip.set(index);
    teja.app.share_trip(&group.id);
    teja.pump.run();
    assert!(teja.said().contains("with the group"), "{}", teja.said());
    asha.refresh();
    let shared = asha.groups()[0].trips.clone();
    assert_eq!(shared.len(), 1);
    assert_eq!((shared[0].0.as_str(), shared[0].1.stops.clone()), ("teja", trip.stops.clone()));

    // The server has carried all of it and can read none of it.
    let dump = server.store.dump();
    assert!(dump.contains("group/"));
    for secret in ["Goa in March", "TNF1", "TNT1", &trip.name] {
        assert!(!dump.contains(secret), "the database holds “{secret}” in the clear");
    }
    // What it does know: who is in the group.
    assert!(dump.contains("\"members\":[\"teja\",\"asha\"]"), "membership is the server's to enforce");
}

#[test]
fn somebody_removed_cannot_read_what_comes_after() {
    let server = server();
    let (teja, asha, ravi) = (device(&server), device(&server), device(&server));
    teja.enter("teja", "correct horse battery", true);
    asha.enter("asha", "another long password", true);
    ravi.enter("ravi", "a third long password", true);
    teja.typed("Leh");
    teja.app.create_group();
    teja.pump.run();
    let id = teja.groups()[0].id.clone();
    for name in ["asha", "ravi"] {
        teja.typed(name);
        teja.app.add_member(&id);
        teja.pump.run();
    }
    asha.refresh();
    ravi.refresh();
    assert_eq!(ravi.groups()[0].members.len(), 3);

    // Teja removes Ravi: the group gets a new secret, sent to Asha only.
    teja.app.remove_member(&id, "ravi");
    teja.pump.run();
    assert!(teja.said().contains("new secret"), "{}", teja.said());
    asha.refresh();
    assert_eq!((asha.groups()[0].members.len(), asha.groups()[0].locked), (2, false), "Asha still reads it: {}", asha.said());
    ravi.refresh();
    assert!(ravi.groups().is_empty(), "the server no longer lists it for him");

    // The document is under a new secret: epoch 1, where Ravi holds epoch 0.
    let epoch = |server: &Server| {
        let dump = server.store.dump();
        let line = dump.lines().find(|l| l.starts_with(&format!("group/{id}"))).unwrap().to_owned();
        let doc: serde_json::Value = serde_json::from_str(line.split_once(' ').unwrap().1).unwrap();
        let sealed = travelnn_crypto::bytes::decode(doc["blob"].as_str().unwrap()).unwrap();
        (travelnn_crypto::group::GroupKey::epoch_of(&sealed).unwrap(), doc["members"].clone())
    };
    assert_eq!(epoch(&server), (1, serde_json::json!(["teja", "asha"])));

    // Asha leaves on her own: Teja, the one who remains, replaces the secret when he next looks.
    asha.app.remove_member(&id, "asha");
    asha.pump.run();
    assert!(asha.groups().is_empty());
    teja.refresh();
    assert_eq!(teja.groups()[0].members, ["teja"]);
    assert!(!teja.groups()[0].locked);
    assert_eq!(epoch(&server).0, 2, "and again when Asha left");
}

/// The phone's own path, over the wire: vieww's transport with TLS, to a
/// running `travelnn-server --cert … --key …`. Run with
/// `TRAVELNN_TEST_HTTPS=https://localhost:8791 TRAVELNN_TEST_CA=ca.pem`.
#[test]
fn the_phone_signs_in_over_https() {
    let (Ok(base), Ok(ca)) = (std::env::var("TRAVELNN_TEST_HTTPS"), std::env::var("TRAVELNN_TEST_CA")) else {
        eprintln!("skipped: set TRAVELNN_TEST_HTTPS and TRAVELNN_TEST_CA to run against a server");
        return;
    };
    let trust = vieww::network::tcp::Trust::only_pem(&std::fs::read(ca).unwrap()).unwrap();
    let phone = |trust: vieww::network::tcp::Trust| {
        let runtime = Runtime::new();
        let pump = Pump::new();
        let host = Host {
            remote: Some(Rc::new(travelnn::SocketRemote { base: base.clone(), trust })),
            spawn: Some(pump.spawner()),
            cost: Some(Cost { memory_kib: 8 * 1024, passes: 1 }),
            ..Host::default()
        };
        (build(&runtime, Motion::Still, today(), Saved::fresh(), host), pump, runtime)
    };
    let wait = |app: &Rc<App>, pump: &Rc<Pump>| {
        for _ in 0..400 {
            pump.run();
            if !matches!(app.account().unwrap().status.peek(), Status::Working(_)) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
        // Whatever followed the answer (the first upload) gets its turn too.
        for _ in 0..40 {
            pump.run();
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
        app.account().unwrap().status.peek()
    };
    let name = format!("wire{}", std::process::id());
    let (app, pump, _rt) = phone(trust.clone());
    app.username.set(TextEditingValue::new(&name));
    app.password.set(TextEditingValue::new("a long enough password"));
    app.again.set(TextEditingValue::new("a long enough password"));
    app.sign_in(true);
    assert_eq!(wait(&app, &pump), Status::SignedIn, "{:?}", app.account().unwrap().said.peek());
    app.toggle_leave(Day::ymd(2027, 1, 25).unwrap());
    wait(&app, &pump);

    // A second phone signs in and has the leave.
    let (second, pump2, _rt2) = phone(trust);
    second.username.set(TextEditingValue::new(&name));
    second.password.set(TextEditingValue::new("a long enough password"));
    second.sign_in(false);
    assert_eq!(wait(&second, &pump2), Status::SignedIn);
    assert!(second.peek(|s| s.me.leaves.contains(&Day::ymd(2027, 1, 25).unwrap())), "the leave did not arrive: first {:?} {:?}, second {:?} {:?}", app.peek(|s| s.me.leaves.clone()), app.account().unwrap().said.peek(), second.peek(|s| s.me.leaves.clone()), second.account().unwrap().said.peek());

    // A phone that trusts only the public web will not talk to this server.
    let (wary, pump3, _rt3) = phone(vieww::network::tcp::Trust::web());
    wary.username.set(TextEditingValue::new(&name));
    wary.password.set(TextEditingValue::new("a long enough password"));
    wary.sign_in(false);
    assert_ne!(wait(&wary, &pump3), Status::SignedIn);
}

/// The server, until the network goes.
struct Patchy(Direct, Rc<std::cell::Cell<bool>>);

impl Remote for Patchy {
    fn send(&self, call: Call) -> Pending<Reply> {
        if self.1.get() { self.0.send(call) } else { Box::pin(async { Reply { status: 0, body: String::new() } }) }
    }
}

/// Logging out takes everything off the device, so what is not in the
/// account yet is saved first; where it cannot be, the first tap says so
/// and stays, and only a second one leaves without it.
#[test]
fn logging_out_does_not_quietly_lose_what_was_not_saved() {
    let server = server();
    let online = Rc::new(std::cell::Cell::new(true));
    let runtime = Runtime::new();
    let pump = Pump::new();
    let host = Host {
        remote: Some(Rc::new(Patchy(Direct(server.api.clone()), online.clone()))),
        spawn: Some(pump.spawner()),
        cost: Some(Cost { memory_kib: 8 * 1024, passes: 1 }),
        ..Host::default()
    };
    let app = build(&runtime, Motion::Still, today(), Saved::fresh(), host);
    let account = app.account().unwrap();
    app.username.set(TextEditingValue::new("teja"));
    app.password.set(TextEditingValue::new("correct horse battery"));
    app.again.set(TextEditingValue::new("correct horse battery"));
    app.sign_in(true);
    pump.run();
    assert_eq!(account.status.peek(), Status::SignedIn);

    let day = Day::ymd(2027, 1, 25).unwrap();
    online.set(false);
    app.toggle_leave(day);
    pump.run();
    app.sign_out();
    pump.run();
    assert_eq!(account.status.peek(), Status::SignedIn, "still here");
    assert!(app.peek(|s| s.me.leaves.contains(&day)), "and so is the leave");
    assert!(account.held.peek());

    // The network is back: now it is saved on the way out.
    online.set(true);
    app.toggle_leave(Day::ymd(2027, 1, 27).unwrap());
    pump.run();
    assert!(!account.held.peek(), "saved, so there is nothing to warn of");
    app.sign_out();
    pump.run();
    assert_eq!(account.status.peek(), Status::SignedOut);
    let again = device(&server);
    again.enter("teja", "correct horse battery", false);
    assert!(again.app.peek(|s| s.me.leaves.contains(&day)), "it was saved");

    // Offline and asked twice: it goes.
    let gone = Rc::new(std::cell::Cell::new(true));
    let host = Host { remote: Some(Rc::new(Patchy(Direct(server.api.clone()), gone.clone()))), spawn: Some(pump.spawner()), cost: Some(Cost { memory_kib: 8 * 1024, passes: 1 }), ..Host::default() };
    let app = build(&runtime, Motion::Still, today(), Saved::fresh(), host);
    app.username.set(TextEditingValue::new("teja"));
    app.password.set(TextEditingValue::new("correct horse battery"));
    app.sign_in(false);
    pump.run();
    gone.set(false);
    app.sign_out();
    pump.run();
    app.sign_out();
    pump.run();
    assert_eq!(app.account().unwrap().status.peek(), Status::SignedOut);
}

/// Two passwords that differ make no account, and nothing is sent.
#[test]
fn a_mistyped_password_is_caught_before_it_makes_an_account() {
    let server = server();
    let phone = device(&server);
    phone.app.show_joining(true);
    phone.app.username.set(TextEditingValue::new("asha"));
    phone.app.password.set(TextEditingValue::new("correct horse battery"));
    phone.app.again.set(TextEditingValue::new("correct horse batery"));
    phone.app.sign_in(true);
    phone.pump.run();
    assert_eq!(phone.status(), Status::SignedOut);
    assert!(phone.app.account().unwrap().said.peek().unwrap().contains("not the same"));
    // Going to the other tab takes the complaint away.
    phone.app.show_joining(false);
    assert!(phone.app.account().unwrap().said.peek().is_none());
    phone.app.show_joining(true);
    phone.enter("asha", "correct horse battery", true);
    assert_eq!(phone.status(), Status::SignedIn);
}

/// The phone's sign-in, as fingers find it: a tap anywhere on a box gives
/// that box the keyboard, what is typed lands in it, and one caret shows.
#[test]
fn every_box_at_sign_in_can_be_tapped_and_typed_into() {
    use vieww::foundation::{ImeEvent, Offset, PointerDeviceKind, PointerEvent, PointerId, Size};
    let server = server();
    let mut driver = vieww::FrameDriver::new(Size::new(390.0, 844.0));
    let pump = Pump::new();
    let host = Host { remote: Some(Rc::new(Direct(server.api.clone()))), spawn: Some(pump.spawner()), ..Host::default() };
    let app = build(driver.elements().runtime(), Motion::Still, today(), Saved::fresh(), host);
    let app = travelnn::attach(&mut driver, app);
    app.show_joining(true);
    let mut now = std::time::Duration::ZERO;
    let mut frame = |driver: &mut vieww::FrameDriver| {
        now += std::time::Duration::from_millis(16);
        driver.draw_frame_at(now);
        now
    };
    for _ in 0..4 {
        frame(&mut driver);
    }
    let boxes: Vec<_> = driver
        .semantics()
        .nodes()
        .iter()
        .filter(|n| format!("{:?}", n.role) == "TextField")
        .map(|n| n.bounds)
        .collect();
    assert_eq!(boxes.len(), 3);
    // The caret is the one bar two pixels wide.
    let carets = |driver: &vieww::FrameDriver| {
        driver.scene().fills().iter().filter(|(rect, _)| (rect.width() - 2.0).abs() < 0.01 && rect.height() > 10.0).count()
    };
    assert_eq!(carets(&driver), 0, "nothing is being typed into yet");
    for (index, name) in ["username", "password", "again"].iter().enumerate() {
        let b = boxes[index];
        let middle = Offset::new((b.left + b.right) / 2.0, (b.top + b.bottom) / 2.0);
        for at in [middle, Offset::new(b.left + 6.0, b.top - 9.0)] {
            driver.set_focus(None);
            let t = frame(&mut driver);
            driver.handle_pointer(&PointerEvent::down(PointerId(1), at, t).with_kind(PointerDeviceKind::Touch));
            let t = frame(&mut driver);
            driver.handle_pointer(&PointerEvent::up(PointerId(1), at, t).with_kind(PointerDeviceKind::Touch));
            frame(&mut driver);
            assert!(driver.accepts_text(), "{name} has the keyboard");
            assert_eq!(carets(&driver), 1, "and {name} alone shows a caret");
            let before = app.text(name).peek().text.chars().count();
            driver.handle_ime(&ImeEvent::Commit("x".to_owned()));
            frame(&mut driver);
            assert_eq!(app.text(name).peek().text.chars().count(), before + 1, "{name} took the letter");
        }
    }
}
