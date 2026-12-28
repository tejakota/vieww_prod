//! Every screen as a PNG, at a phone's size.
//! `cargo run --example shots -- /tmp/travelnn-shots [width height]`

use std::time::Duration;

use vieww::foundation::Size;
use vieww::FrameDriver;
use vieww_paint::native::NativeRenderer;

use travelnn::cal::Day;
use travelnn::{mount, Motion, Screen, PAPER, SURFACE};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let out = args.next().unwrap_or_else(|| "shots".to_owned());
    let width: f32 = args.next().and_then(|a| a.parse().ok()).unwrap_or(SURFACE.width);
    let height: f32 = args.next().and_then(|a| a.parse().ok()).unwrap_or(SURFACE.height);
    std::fs::create_dir_all(&out)?;
    let size = Size::new(width, height);
    let mut driver = FrameDriver::new(size);
    let day = Day::ymd(2026, 12, 27).ok_or("date")?;
    // TRAVELNN_SHOT_TILES=1: with a stand-in tile server, to see the map as
    // it is with OpenStreetMap under it (grey squares for the tiles).
    let app = if std::env::var_os("TRAVELNN_SHOT_TILES").is_some() {
        let dir = std::env::temp_dir().join(format!("travelnn-shots-{}", std::process::id()));
        let host = travelnn::Host { dir: Some(dir), client: Some(std::rc::Rc::new(Squares)), ..travelnn::Host::default() };
        let app = travelnn::build(driver.elements().runtime(), Motion::Still, day, travelnn::store::Saved::fresh(), host);
        travelnn::attach(&mut driver, app)
    } else {
        mount(&mut driver, Motion::Still, day)
    };
    app.budget.set(3);
    let windows = app.windows();
    let index = app.keep(app.draft(&windows[0]), Some(&windows[0]));
    app.open_trip.set(index);
    app.month.set((2027, 3));

    let mut renderer = NativeRenderer::new();
    let mut now = Duration::ZERO;
    for screen in Screen::ALL {
        app.go(screen);
        if screen == Screen::Map {
            for _ in 0..3 {
                now += Duration::from_millis(16);
                driver.draw_frame_at(now);
            }
            let trip = app.peek(|s| s.trips[index].clone());
            app.spot.set(Some(trip.stops[0].place));
        }
        for _ in 0..40 {
            now += Duration::from_millis(16);
            driver.draw_frame_at(now);
        }
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let (w, h) = (width as u32, height as u32);
        let (pixels, _) = renderer.render_to_pixels(driver.scene(), w, h, PAPER)?;
        image::RgbaImage::from_raw(w, h, pixels.data().to_vec())
            .ok_or("bad frame")?
            .save(format!("{out}/{}.png", screen.name()))?;
        println!("{out}/{}.png", screen.name());
    }
    Ok(())
}

/// A tile server that answers every request with a grey square.
struct Squares;

impl vieww::network::HttpClient for Squares {
    fn send(&self, _: vieww::network::HttpRequest) -> vieww::foundation::task::Task<vieww::network::HttpResponse, vieww::network::NetError> {
        let mut pixels = Vec::with_capacity(64 * 64 * 4);
        for y in 0..64 {
            for x in 0..64 {
                let edge = x == 0 || y == 0;
                pixels.extend(if edge { [150, 150, 150, 255] } else { [236, 232, 220, 255] });
            }
        }
        vieww::foundation::task::Task::ready(vieww::network::HttpResponse::ok(vieww_image::codec::png::encode(64, 64, &pixels)))
    }
}
