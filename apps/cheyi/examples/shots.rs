//! Headless PNGs of every state: `cargo run --example shots -- DIR [W H]`

use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use cheyi::flesh::{Build, Skin, TONES};
use cheyi::hand::{self, Gesture, Pose};
use cheyi::pretend::Pretend;
use cheyi::vault::Vault;
use cheyi::when::Now;
use cheyi::{attach, build, App, Motion, Over, World, GROUND, SURFACE};
use vieww::foundation::Size;
use vieww::FrameDriver;
use vieww_paint::native::NativeRenderer;

type Error = Box<dyn std::error::Error>;

struct Studio {
    out: String,
    size: Size,
    renderer: NativeRenderer,
}

impl Studio {
    fn save(&mut self, driver: &FrameDriver, name: &str) -> Result<(), Error> {
        let (w, h) = (self.size.width as u32, self.size.height as u32);
        let (pixels, _) = self.renderer.render_to_pixels(driver.scene(), w, h, GROUND)?;
        image::RgbaImage::from_raw(w, h, pixels.data().to_vec()).ok_or("bad frame")?.save(format!("{}/{name}.png", self.out))?;
        Ok(())
    }

    fn shot(&mut self, name: &str, told: &[&str], hears: bool, frames: u32, then: impl Fn(&Rc<App>, &Rc<Pretend>)) -> Result<(), Error> {
        let mut driver = FrameDriver::new(self.size);
        let phone = if hears { Pretend::new() } else { Pretend::mute() };
        phone.slow.set(1000);
        let mut vault = Vault::default();
        let now = Now::at(2026, 12, 31, 13, 30);
        for t in told {
            cheyi::brain::hear(&mut vault, t, now);
        }
        let world = World { vault, phone: Rc::new(phone.clone()), wire: Arc::new(cheyi::cloud::Direct), clock: Rc::new(move || now), live: false };
        let app = build(driver.elements().runtime(), Motion::Still, world);
        attach(&mut driver, &app);
        let mut at = Duration::ZERO;
        let mut run = |driver: &mut FrameDriver, n: u32| {
            for _ in 0..n {
                at += Duration::from_millis(16);
                driver.draw_frame_at(at);
            }
        };
        run(&mut driver, 60);
        then(&app, &phone);
        run(&mut driver, frames);
        self.save(&driver, name)
    }
}

const DAY: [&str; 5] = ["call Amma at 5", "gym at 7 pm", "pay the electricity bill", "Ravi's birthday is 31 December", "Amma's birthday is 4 March"];

fn main() -> Result<(), Error> {
    let mut args = std::env::args().skip(1);
    let out = args.next().unwrap_or_else(|| "shots".into());
    let size = match (args.next(), args.next()) {
        (Some(w), Some(h)) => Size::new(w.parse()?, h.parse()?),
        _ => SURFACE,
    };
    std::fs::create_dir_all(&out)?;
    vieww_render::overflow::forget_reported();
    let mut s = Studio { out, size, renderer: NativeRenderer::new() };
    s.shot("1-home", &DAY[..3], true, 60, |_, _| {})?;
    s.shot("2-listening", &DAY[..3], true, 16, |app, phone| {
        phone.ears.borrow_mut().extend(std::iter::repeat_n("wait|8|remind me to pick up the cake at six".to_owned(), 40));
        app.listen();
    })?;
    s.shot("3-answer", &DAY[..3], true, 40, |app, _| app.say("remind me to pick up the cake at six"))?;
    s.shot("4-vent", &DAY, true, 40, |app, _| app.say("my boss yelled at me in front of everyone and I'm so angry"))?;
    s.shot("5-letting-go", &DAY, true, 30, |app, _| {
        app.say("my boss yelled at me in front of everyone and I worked all weekend on that project and nobody even said thank you I'm so angry");
        app.say("let it go");
    })?;
    s.shot("6-danger", &[], true, 40, |app, _| app.say("I don't want to live anymore"))?;
    s.shot("7-wish", &DAY, true, 60, |app, _| {
        let id = app.vault(|v| v.person_named("Ravi").map(|p| p.0)).unwrap_or_default();
        app.open(Over::Wish(id));
    })?;
    s.shot("8-item", &DAY[..3], true, 60, |app, _| {
        let id = app.today()[0].0.clone();
        app.open(Over::Item(id));
    })?;
    s.shot("9-ask", &DAY, true, 60, |app, _| {
        app.open(Over::Ask(cheyi::cloud::mask("What should I cook for Amma and Priya on 4 March?", &["Amma".into()])));
    })?;
    s.shot("10-settings", &DAY, true, 60, |app, _| app.open(Over::Settings))?;
    s.shot("11-no-voice", &DAY[..1], false, 60, |_, _| {})?;
    s.shot("12-empty", &[], true, 60, |_, _| {})?;
    s.shot("13-done", &["gym"], true, 160, |app, _| app.finish(&app.today()[0].0.clone()))?;

    // The settings, all the way down.
    let phone = std::mem::replace(&mut s.size, Size::new(390.0, 2300.0));
    s.shot("14-gestures", &DAY, true, 200, |app, _| app.open(Over::Settings))?;
    s.size = phone;

    // The welcome, as it goes.
    for (i, ms) in [120, 420, 720, 1000, 1350, 1600].into_iter().enumerate() {
        let mut driver = FrameDriver::new(s.size);
        let now = Now::at(2026, 12, 31, 13, 30);
        let world = World { vault: Vault::default(), phone: Rc::new(Pretend::new()), wire: Arc::new(cheyi::cloud::Direct), clock: Rc::new(move || now), live: false };
        let app = build(driver.elements().runtime(), Motion::Still, world);
        let welcome = cheyi::splash::around(driver.elements().runtime(), std::path::Path::new("/nonexistent"), &Default::default(), Duration::ZERO);
        driver.set_around(Some(welcome));
        attach(&mut driver, &app);
        std::thread::sleep(Duration::from_millis(400));
        for at in (0..=ms).step_by(20) {
            driver.draw_frame_at(Duration::from_millis(at));
        }
        s.save(&driver, &format!("welcome-{i}"))?;
    }

    // Every gesture, side by side.
    let all = [
        Gesture::Open, Gesture::Fist, Gesture::Like, Gesture::Dislike, Gesture::Super, Gesture::Peace, Gesture::Point, Gesture::Love,
        Gesture::Call, Gesture::Shake, Gesture::Count(3), Gesture::Promise, Gesture::Rock, Gesture::Luck, Gesture::Heart, Gesture::Pinched,
        Gesture::Little, Gesture::Parted, Gesture::Back, Gesture::Hold, Gesture::PointLeft, Gesture::PointRight, Gesture::PointDown, Gesture::Offer,
        Gesture::Namaste, Gesture::Clap, Gesture::HeartHands, Gesture::Hooray, Gesture::Cupped, Gesture::Hug,
    ];
    const CELL: u32 = 420;
    let ground = image::Rgba([GROUND.r, GROUND.g, GROUND.b, 255]);
    for (name, build) in [("female", Build::Woman), ("male", Build::Man)] {
        let mut sheet = image::RgbaImage::from_pixel(CELL * 6, CELL * 5, ground);
        for (i, g) in (0_u32..).zip(all) {
            let skin = Skin { build, tone: TONES[2], henna: build == Build::Woman };
            let drawn = hand::picture(Pose::of(g), CELL as usize * 2, false, &skin);
            let big = image::RgbaImage::from_raw(CELL * 2, CELL * 2, drawn.pixels().to_vec()).ok_or("bad picture")?;
            let small = image::imageops::resize(&big, CELL, CELL, image::imageops::FilterType::Triangle);
            image::imageops::overlay(&mut sheet, &small, i64::from(i % 6 * CELL), i64::from(i / 6 * CELL));
        }
        sheet.save(format!("{}/gestures-{name}.png", s.out))?;
    }
    // Every skin tone, on both.
    let mut sheet = image::RgbaImage::from_pixel(CELL * 5, CELL * 2, ground);
    for (row, build) in (0_u32..).zip([Build::Woman, Build::Man]) {
        for (i, tone) in (0_u32..).zip(TONES) {
            let skin = Skin { build, tone, henna: build == Build::Woman };
            let g = if i % 2 == 0 { Gesture::Open } else { Gesture::Super };
            let drawn = hand::picture(Pose::of(g), CELL as usize * 2, false, &skin);
            let big = image::RgbaImage::from_raw(CELL * 2, CELL * 2, drawn.pixels().to_vec()).ok_or("bad picture")?;
            let small = image::imageops::resize(&big, CELL, CELL, image::imageops::FilterType::Triangle);
            image::imageops::overlay(&mut sheet, &small, i64::from(i * CELL), i64::from(row * CELL));
        }
    }
    sheet.save(format!("{}/tones.png", s.out))?;
    println!("{} overflows", vieww_render::overflow::reported());
    Ok(())
}
