//! The app as somebody uses it: spoken to, answered, on every size of phone.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use cheyi::cloud::Wire;
use cheyi::pretend::Pretend;
use cheyi::vault::Vault;
use cheyi::when::Now;
use cheyi::{attach, build, App, Ear, Motion, Over, World, GROUND, INK, MUTED, PANEL, ROSE, SURFACE, VIOLET};
use vieww::foundation::{Accessibility, Color, Offset, PointerEvent, PointerId, QualityProfile, Size};
use vieww::network::{HttpRequest, HttpResponse, NetError};
use vieww::FrameDriver;
use vieww_paint::native::NativeRenderer;

/// A network that writes down what it was given, and never answers well.
#[derive(Default)]
struct Tap(Mutex<Vec<String>>);

impl Wire for Tap {
    fn send(&self, r: &HttpRequest) -> Result<HttpResponse, NetError> {
        self.0.lock().unwrap().push(format!("{} {}", r.url.to_string_full(), String::from_utf8_lossy(&r.body)));
        Ok(HttpResponse::status(500, "no"))
    }
}

struct Rig {
    driver: FrameDriver,
    app: Rc<App>,
    phone: Rc<Pretend>,
    tap: Arc<Tap>,
    now: Duration,
}

impl Rig {
    fn with(size: Size, motion: Motion, phone: Rc<Pretend>, told: &[&str]) -> Self {
        let mut driver = FrameDriver::new(size);
        let clock = Now::at(2026, 12, 31, 13, 30);
        let mut vault = Vault::default();
        for t in told {
            cheyi::brain::hear(&mut vault, t, clock);
        }
        let tap = Arc::new(Tap::default());
        let world = World { vault, phone: Rc::new(phone.clone()), wire: tap.clone(), clock: Rc::new(move || clock), live: false };
        let app = build(driver.elements().runtime(), motion, world);
        // These are about what is said and where things go, not the skin.
        app.studio.borrow().at_most(96);
        attach(&mut driver, &app);
        let mut rig = Self { driver, app, phone, tap, now: Duration::ZERO };
        rig.run(4);
        rig
    }

    fn new(told: &[&str]) -> Self {
        Self::with(SURFACE, Motion::Still, Pretend::new(), told)
    }

    fn run(&mut self, frames: u32) {
        for _ in 0..frames {
            self.now += Duration::from_millis(16);
            self.driver.draw_frame_at(self.now);
        }
    }

    fn settle(&mut self) {
        self.run(2);
        for _ in 0..2000 {
            if !self.driver.is_animating() {
                return;
            }
            self.run(1);
        }
        panic!("never came to rest");
    }

    fn tap(&mut self, at: Offset) {
        let id = PointerId(1);
        self.driver.handle_pointer(&PointerEvent::down(id, at, self.now));
        self.now += Duration::from_millis(40);
        self.driver.handle_pointer(&PointerEvent::up(id, at, self.now));
        self.run(2);
    }

    fn drag(&mut self, from: Offset, to: Offset) {
        let id = PointerId(1);
        self.driver.handle_pointer(&PointerEvent::down(id, from, self.now));
        let mut last = from;
        for step in 1..=10_u8 {
            let t = f32::from(step) / 10.0;
            let at = Offset::new(from.dx + (to.dx - from.dx) * t, from.dy + (to.dy - from.dy) * t);
            self.now += Duration::from_millis(16);
            self.driver.handle_pointer(&PointerEvent::moved(id, last, at, self.now));
            self.driver.draw_frame_at(self.now);
            last = at;
        }
        self.driver.handle_pointer(&PointerEvent::up(id, to, self.now));
        self.run(2);
    }

    fn title(&self) -> String {
        self.app.says.peek().map(|r| r.title).unwrap_or_default()
    }

    fn aloud(&self) -> String {
        self.phone.aloud.borrow().last().cloned().unwrap_or_default()
    }

    fn inked(&self, renderer: &mut NativeRenderer) -> usize {
        let size = self.driver.size();
        let (pixels, _) = renderer.render_to_pixels(self.driver.scene(), size.width as u32, size.height as u32, GROUND).expect("renders");
        pixels.data().chunks(4).filter(|p| p[..3] != [GROUND.r, GROUND.g, GROUND.b]).count()
    }
}

/// The middle of the hand on a 390 by 844 phone with nothing on today.
const HAND: Offset = Offset { dx: 200.0, dy: 440.0 };

#[test]
fn touch_the_hand_speak_and_it_answers_aloud() {
    let mut rig = Rig::new(&[]);
    rig.phone.will_hear("remind me to pick up the cake at six thirty");
    rig.tap(HAND);
    assert_eq!(rig.app.ear.peek(), Ear::Listening);
    rig.settle();
    assert_eq!(rig.app.ear.peek(), Ear::Quiet, "it stops when the answer is said");
    assert_eq!(rig.app.today()[0].1.what, "Pick up the cake");
    assert_eq!(rig.aloud(), "Pick up the cake. Today, 6:30 pm");
}

#[test]
fn letting_it_out_is_a_conversation_that_is_kept_nowhere() {
    let mut rig = Rig::new(&[]);
    rig.phone.will_hear("my boss humiliated me today and I'm so angry");
    rig.phone.will_hear("he said it in front of the whole team");
    rig.phone.will_hear("I felt so small");
    rig.tap(HAND);
    // One touch; after that it goes on listening by itself.
    rig.settle();
    assert_eq!(rig.phone.aloud.borrow().len(), 3, "{:?}", rig.phone.aloud.borrow());
    assert!(rig.phone.aloud.borrow()[0].starts_with("Anyone would be angry at that."));
    assert!(rig.app.venting.peek());
    assert!(!rig.title().is_empty(), "silence does not take the comfort off the screen");
    // Shaken off.
    rig.app.shaken();
    rig.settle();
    assert!(!rig.app.venting.peek() && rig.app.heard.peek().is_empty());
    assert!(rig.app.vault(|v| v.records().is_empty()), "nothing of it was written down");
    assert!(rig.tap.0.lock().unwrap().is_empty(), "nothing of it was sent");
}

#[test]
fn danger_stays_on_screen_and_a_shake_does_not_throw_it_away() {
    let mut rig = Rig::new(&[]);
    rig.app.say("I want to die");
    rig.settle();
    rig.app.shaken();
    rig.settle();
    let offers = rig.app.says.peek().unwrap().offers;
    assert!(offers.contains(&cheyi::brain::Offer::Dial("14416".into())));
    assert!(rig.app.vault(|v| v.records().is_empty()));
}

#[test]
fn an_errand_in_the_middle_of_it_is_still_done() {
    let mut rig = Rig::new(&[]);
    rig.app.say("I'm so stressed today");
    rig.app.say("remind me to call the doctor at 5");
    rig.run(2);
    assert_eq!(rig.app.today().len(), 1);
    assert!(rig.app.venting.peek(), "and it is still with them");
}

#[test]
fn a_row_pulled_right_is_done_and_left_is_tomorrow() {
    let mut rig = Rig::new(&["gym at 7", "buy milk", "pay rent"]);
    rig.settle();
    rig.drag(Offset::new(90.0, 598.0), Offset::new(330.0, 602.0));
    rig.settle();
    assert_eq!(rig.app.today().len(), 2, "done");
    assert!(rig.app.vault(|v| v.done_on(Now::at(2026, 12, 31, 0, 0).day)) == 1);
    rig.app.back();
    rig.settle();
    rig.drag(Offset::new(330.0, 730.0), Offset::new(90.0, 726.0));
    rig.settle();
    assert_eq!(rig.app.today().len(), 1, "tomorrow");
}

#[test]
fn a_question_is_sent_only_when_they_send_it_and_without_the_names() {
    let mut rig = Rig::new(&["Amma's birthday is 4 March"]);
    rig.app.change(|v, _| {
        v.set(|s| {
            s.ask_on = true;
            s.ask_url = "https://llm.example/v1".into();
        });
    });
    rig.app.say("what saree would amma like");
    let offer = rig.app.says.peek().unwrap().offers[0].clone();
    assert!(matches!(offer, cheyi::brain::Offer::AskFurther(_)));
    rig.app.open(Over::Ask(cheyi::cloud::mask("what saree would amma like", &["Amma".into()])));
    rig.settle();
    assert!(rig.tap.0.lock().unwrap().is_empty(), "looking is not sending");
    rig.app.ask_further();
    for _ in 0..200 {
        std::thread::sleep(Duration::from_millis(5));
        rig.run(8);
        if !rig.tap.0.lock().unwrap().is_empty() && rig.title() == "No answer." {
            break;
        }
    }
    let sent = rig.tap.0.lock().unwrap().join("\n");
    assert!(sent.contains("[name-1]") && !sent.to_lowercase().contains("amma"), "{sent}");
    assert!(rig.app.vault(|v| v.total_sent()) > 0, "a failure is on the list as well");
}

#[test]
fn reminders_say_nothing_on_the_lock_screen_until_told_they_may() {
    let rig = Rig::new(&["see the oncologist at 5", "water plants every day at 7am", "Amma's birthday is 4 March"]);
    let alarms = rig.app.alarms();
    assert!(alarms.len() > 10 && alarms.iter().all(|a| a.title.is_empty()));
    assert!(alarms.windows(2).all(|w| w[0].at <= w[1].at && w[0].id + 1 == w[1].id));
    rig.app.change(|v, _| v.set(|s| s.words_on_lock = true));
    let titles: Vec<_> = rig.app.alarms().into_iter().map(|a| a.title).collect();
    assert_eq!(titles[0], "See the oncologist");
    assert!(titles.contains(&"It's Amma's birthday.".to_owned()));
}

#[test]
fn back_closes_then_quietens_then_leaves() {
    let mut rig = Rig::new(&["gym"]);
    rig.app.say("hello");
    rig.app.open(Over::Settings);
    rig.settle();
    assert!(rig.app.back());
    rig.settle();
    assert_eq!(rig.app.over.peek(), None);
    assert!(rig.app.back());
    assert_eq!(rig.app.says.peek(), None);
    // Then out: it waves, and goes when it has.
    assert!(rig.app.back());
    assert_eq!(rig.app.cheer.peek(), Some("Bye!"));
    rig.settle();
    assert!(rig.phone.asked.borrow().contains(&"leave".to_owned()));
    // In a hurry, it does not keep anyone.
    assert!(rig.app.back());
    assert!(!rig.app.back(), "nowhere left to go");
}

/// Small phones, tall ones, a foldable's cover and its inside, a tablet, a
/// phone on its side, and what a keyboard leaves of a small one.
#[test]
fn everything_fits_every_phone() {
    let mut renderer = NativeRenderer::new();
    let day = ["call the electricity office about the bill at 5", "gym at 7", "pay rent", "buy milk", "book tickets", "iron shirts", "Venkata Subrahmanyam's birthday is 31 December"];
    for (w, h) in [(280.0, 653.0), (320.0, 568.0), (360.0, 640.0), (360.0, 800.0), (412.0, 915.0), (320.0, 300.0), (673.0, 841.0), (800.0, 1280.0), (844.0, 390.0), (640.0, 360.0)] {
        for voice in [true, false] {
            let phone = || if voice { Pretend::new() } else { Pretend::mute() };
            type Step = (&'static str, fn(&Rc<App>));
            let states: [Step; 10] = [
                ("home", |_| {}),
                ("answer", |a| a.say("what do I have today")),
                ("vent", |a| a.say("I'm so tired of everything today and nobody at work even notices how much I do")),
                ("danger", |a| a.say("I don't want to live")),
                ("hurt", |a| {
                    a.say("I'm scared");
                    a.say("my husband hits me");
                }),
                ("item", |a| a.open(Over::Item(a.today()[0].0.clone()))),
                ("all", |a| a.open(Over::All)),
                ("wish", |a| a.open(Over::Wish(a.vault(|v| v.birthdays(Now::at(2026, 12, 31, 0, 0).day)[0].0.clone())))),
                ("ask", |a| a.open(Over::Ask(cheyi::cloud::mask("What should I cook for Priya on Friday when she visits us here", &[])))),
                ("settings", |a| a.open(Over::Settings)),
            ];
            for (name, reach) in states {
                vieww_render::overflow::forget_reported();
                let mut rig = Rig::with(Size::new(w, h), Motion::Ambient, phone(), &day);
                rig.phone.slow.set(10_000);
                reach(&rig.app);
                rig.run(70);
                assert_eq!(vieww_render::overflow::reported(), 0, "{name} spills at {w}x{h}, voice {voice}");
                assert!(rig.inked(&mut renderer) > 1_500, "{name} is blank at {w}x{h}");
            }
        }
    }
}

#[test]
fn it_runs_on_every_tier_and_with_less_motion() {
    for quality in [QualityProfile::LOW, QualityProfile::MEDIUM, QualityProfile::HIGH] {
        for still in [false, true] {
            let mut rig = Rig::new(&["gym", "buy milk"]);
            rig.driver.set_quality(quality);
            rig.driver.set_accessibility(Accessibility { reduce_motion: still, ..Accessibility::default() });
            rig.app.say("I'm so sad today");
            rig.app.say("breathe with me");
            rig.run(100);
            rig.app.say("let it go");
            rig.settle();
            assert_eq!(rig.app.today().len(), 2);
        }
    }
}

#[test]
fn at_rest_it_asks_for_no_frames() {
    let mut rig = Rig::new(&["gym", "buy milk"]);
    rig.settle();
    assert!(!rig.driver.is_animating());
}

/// While it listens it looks ten times a second, not sixty.
#[test]
fn waiting_is_not_busy() {
    let mut rig = Rig::new(&[]);
    rig.phone.ears.borrow_mut().extend(std::iter::repeat_n("wait|0|".to_owned(), 1000));
    rig.app.listen();
    rig.run(90);
    let looks = Cell::new(1000 - rig.phone.ears.borrow().len());
    assert!(looks.get() < 20, "{} looks in a second and a half", looks.get());
}

#[test]
fn whose_hand_it_is_is_chosen_and_kept() {
    use cheyi::flesh::{Build, TONES};
    let mut rig = Rig::new(&[]);
    let skin = |rig: &Rig| rig.app.vault(|v| v.settings().skin());
    assert!(skin(&rig).build == Build::Woman && skin(&rig).henna);
    let mut renderer = NativeRenderer::new();
    let before = rig.inked(&mut renderer);
    rig.app.change(|v, _| v.set(|s| (s.build, s.tone) = (Build::Man, Some(4))));
    rig.settle();
    assert!(!skin(&rig).henna, "no gorintaku on it unless it is asked for");
    assert_eq!(skin(&rig).tone, TONES[4]);
    assert!(rig.inked(&mut renderer) > before, "it is a larger hand, not another colour");
}

/// WCAG AA for everything that is read.
#[test]
fn what_is_written_can_be_read() {
    fn light(c: Color) -> f32 {
        let l = |v: u8| {
            let c = f32::from(v) / 255.0;
            if c <= 0.039_28 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * l(c.r) + 0.7152 * l(c.g) + 0.0722 * l(c.b)
    }
    for (ink, on) in [(INK, GROUND), (INK, PANEL), (MUTED, GROUND), (MUTED, PANEL), (VIOLET, GROUND), (VIOLET, PANEL), (ROSE, GROUND), (ROSE, PANEL), (Color::WHITE, VIOLET), (Color::WHITE, cheyi::ALTA)] {
        let (a, b) = (light(ink), light(on));
        let ratio = (a.max(b) + 0.05) / (a.min(b) + 0.05);
        assert!(ratio >= 4.5, "{ink:?} on {on:?}: {ratio:.2}");
    }
}

#[test]
fn it_holds_still_while_it_listens_however_loud_and_long_one_talks() {
    use vieww::foundation::capability::{MotionReading, Sensor, Vector3};
    let mut rig = Rig::with(SURFACE, Motion::Ambient, Pretend::new(), &["call Amma at 5"]);
    let all: Vec<&str> = "I want to tell you about all of the things that went wrong at work today because it was one after another and nobody helped me".split(' ').collect();
    for n in 1..=all.len() {
        for loud in [9, 0, 6, 10, 1] {
            rig.phone.ears.borrow_mut().push_back(format!("wait|{loud}|{}", all[..n].join(" ")));
        }
    }
    rig.app.listen();
    // Let it open, and get to where it listens from.
    rig.run(90);
    let still = |rig: &Rig| (rig.app.pose.peek(), rig.app.steady.borrow().lean.peek(), rig.app.steady.borrow().place.peek());
    let (was, mut brightest) = (still(&rig), 0.0_f32);
    for frame in 0..500_u16 {
        // The phone trembles, as in any hand.
        let shake = f32::from(frame % 7) * 0.35;
        rig.app.tilt.feed(MotionReading { sensor: Sensor::Accelerometer, values: Vector3::new(shake, 9.0 - shake, 0.0), timestamp_ns: u64::from(frame) * 16_000_000 });
        rig.run(1);
        assert_eq!(rig.app.ear.peek(), Ear::Listening);
        assert_eq!(still(&rig), was, "it moved at frame {frame}");
        brightest = brightest.max(rig.app.steady.borrow().glow.peek());
    }
    assert!(brightest > 0.3, "the voice shows behind it instead: {brightest}");
}

#[test]
fn it_waves_when_opened_and_answers_a_gesture_with_one() {
    let mut rig = Rig::new(&[]);
    let rested = rig.app.pose.peek();
    rig.app.greet(Duration::from_millis(200));
    let (mut left, mut right) = (false, false);
    for _ in 0..90 {
        rig.run(1);
        let thumb = rig.app.pose.peek().tip(2, 100.0, false).dx - rested.tip(2, 100.0, false).dx;
        (left, right) = (left || thumb < -5.0, right || thumb > 5.0);
    }
    assert!(left && right, "side to side");
    assert_eq!(rig.app.cheer.peek(), Some("Hi!"));
    rig.settle();
    assert_eq!((rig.app.cheer.peek(), rig.app.pose.peek()), (None, rested));

    for (to, word) in [(Offset::new(200.0, 260.0), "High five!"), (Offset::new(200.0, 600.0), "Bump!"), (Offset::new(340.0, 440.0), "Hi!")] {
        rig.drag(HAND, to);
        assert_eq!(rig.app.cheer.peek(), Some(word));
        rig.settle();
    }
    assert!(rig.phone.aloud.borrow().is_empty(), "none of that is said aloud");
    // Nobody who is upset is played with.
    rig.app.say("I feel so sad and alone");
    rig.settle();
    let comfort = rig.title();
    rig.drag(HAND, Offset::new(200.0, 260.0));
    rig.settle();
    assert_eq!((rig.app.cheer.peek(), rig.title()), (None, comfort));
}

#[test]
fn bye_is_waved_and_then_it_goes() {
    let mut rig = Rig::new(&[]);
    rig.app.say("bye");
    rig.settle();
    assert_eq!(rig.aloud(), "Bye! I'm here when you need a hand.");
    assert!(rig.phone.asked.borrow().contains(&"leave".to_owned()));
}

#[test]
fn a_hand_typed_from_the_keyboard_is_given_back() {
    use cheyi::hand::{typed, Gesture, KEYS};
    // Whatever tone the keyboard is set to.
    assert_eq!(typed("\u{1F44D}\u{1F3FD}").map(|g| g.0), Some(Gesture::Like));
    assert_eq!(typed("\u{270C}\u{FE0F}").map(|g| g.0), Some(Gesture::Peace));
    assert_eq!((typed("\u{1F44D}\u{1F44E}"), typed("call Amma \u{1F919}"), typed("")), (None, None, None));
    let mut rig = Rig::new(&[]);
    for (key, gesture, _) in KEYS {
        rig.app.say(&key.to_string());
        assert_eq!(rig.app.says.peek().unwrap().gesture, gesture);
        rig.settle();
    }
    assert!(rig.app.vault(|v| v.records().is_empty()), "and none of them is something to do");
}

#[test]
fn a_voice_goes_to_an_outside_service_only_when_they_say_it_may() {
    let mut rig = Rig::with(SURFACE, Motion::Still, Pretend::outside(), &[]);
    assert!(!rig.app.voice.get() && rig.app.outside.get(), "it could, and has not been told it may");
    rig.app.usual_ears(true);
    rig.phone.will_hear("call Amma at five");
    rig.app.touched();
    rig.settle();
    assert_eq!(rig.app.today()[0].1.what, "Call Amma");
    rig.app.usual_ears(false);
    assert!(!rig.app.voice.get());
}

#[test]
fn when_it_cannot_hear_it_says_why() {
    let mut rig = Rig::new(&[]);
    rig.phone.ears.borrow_mut().push_back("fail:fetching 40|0|".into());
    rig.app.touched();
    rig.settle();
    assert_eq!(rig.title(), "Getting my English.");
    assert!(rig.app.says.peek().unwrap().body.contains("40%"));
    assert!(rig.app.says.peek().unwrap().offers.is_empty(), "this phone has nothing else to offer");

    // One that has its own, without English, and a usual service as well.
    let mut rig = Rig::with(SURFACE, Motion::Still, Pretend::outside(), &[]);
    rig.app.voice.set(true);
    rig.phone.ears.borrow_mut().push_back("fail:language|0|".into());
    rig.app.touched();
    rig.settle();
    let reply = rig.app.says.peek().unwrap();
    assert_eq!(reply.offers, [cheyi::brain::Offer::UsualEars]);
    assert!(reply.body.contains("may send your voice"), "what it means is said before it is pressed");
    rig.phone.will_hear("gym at 7");
    rig.app.take(&cheyi::brain::Offer::UsualEars);
    rig.settle();
    assert_eq!(rig.app.today()[0].1.what, "Gym");
}

#[test]
fn a_welcome_is_there_from_the_first_and_is_of_their_own_hand_the_next_time() {
    use cheyi::{splash, vault::Settings};
    let dir = std::env::temp_dir().join(format!("cheyi-welcome-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let files = || std::fs::read_dir(&dir).unwrap().flatten().map(|f| f.file_name().into_string().unwrap()).collect::<Vec<_>>();
    // The hand the app comes with is part of it.
    splash::keep(&dir, &Settings::default());
    assert!(files().is_empty());
    let mine = Settings { build: cheyi::flesh::Build::Man, tone: Some(4), ..Settings::default() };
    splash::keep(&dir, &mine);
    assert_eq!(files(), ["welcome4-m400.rgba"]);
    splash::keep(&dir, &Settings::default());
    assert!(files().is_empty(), "and gone when it is not their hand any more");
    std::fs::remove_dir_all(&dir).unwrap();

    let mut driver = FrameDriver::new(SURFACE);
    let clock = Now::at(2026, 12, 31, 13, 30);
    let world = World { vault: Vault::default(), phone: Rc::new(Pretend::new()), wire: Arc::new(Tap::default()), clock: Rc::new(move || clock), live: false };
    let app = build(driver.elements().runtime(), Motion::Still, world);
    app.studio.borrow().at_most(96);
    let welcome = splash::around(driver.elements().runtime(), &dir, &Settings::default(), Duration::ZERO);
    driver.set_around(Some(welcome));
    attach(&mut driver, &app);
    let mut frames = 0;
    while driver.is_animating() || frames < 5 {
        frames += 1;
        driver.draw_frame_at(Duration::from_millis(16 * frames));
        assert!(frames < 400, "it never went");
    }
    assert!(frames > 80, "gone before it was seen: {frames} frames");
}
