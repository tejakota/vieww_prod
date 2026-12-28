//! The browser-drawn pages as static HTML files, one a screen, to open or
//! screenshot without building for wasm.
//! `cargo run --example domshots -- /tmp/out [width height]`

use vieww::element::Runtime;
use vieww::foundation::Size;

use travelnn::cal::Day;
use travelnn::store::Saved;
use travelnn::{build, dom, Host, Motion, Screen};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let out = args.next().unwrap_or_else(|| "domshots".to_owned());
    let width: f32 = args.next().and_then(|a| a.parse().ok()).unwrap_or(1366.0);
    let height: f32 = args.next().and_then(|a| a.parse().ok()).unwrap_or(768.0);
    std::fs::create_dir_all(&out)?;
    for screen in Screen::ALL {
        let runtime = Runtime::new();
        let app = build(&runtime, Motion::Still, Day::ymd(2026, 12, 27).ok_or("date")?, Saved::fresh(), Host::default());
        app.draw_with_browser(Size::new(width, height));
        app.budget.set(3);
        let windows = app.windows();
        let index = app.keep(app.draft(&windows[0]), Some(&windows[0]));
        app.open_trip.set(index);
        app.month.set((2027, 3));
        app.go(screen);
        if screen == Screen::Map {
            app.spot.set(Some(app.peek(|s| s.trips[index].stops[0].place)));
        }
        let page = format!(
            "<!doctype html><html><head><meta charset=\"utf-8\"><link rel=\"stylesheet\" href=\"style.css\">\
             <style>*{{animation:none!important}}</style></head><body><div id=\"app\">{}</div></body></html>",
            dom::html(&app, runtime)
        );
        std::fs::write(format!("{out}/{}.html", screen.name()), page)?;
        println!("{out}/{}.html", screen.name());
    }
    Ok(())
}
