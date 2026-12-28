//! Text that moves reuses its glyphs, as an application draws it.
//!
//! A test binary of its own because `set_crisp_text` is process-wide, and an
//! application's text is always crisp: upright glyphs sit on whole device
//! rows, so one bitmap serves every vertical position. The atlas used to key
//! on the position it was asked at instead of the one the glyph was drawn at,
//! and took every glyph on screen again on every frame of a scroll.

use vieww_foundation::{Color, Offset, TextStyle};
use vieww_gpu::Planner;
use vieww_paint::native::set_crisp_text;
use vieww_paint::{Canvas, Scene};
use vieww_text::{FontStore, Paragraph, TextSpan};

#[test]
fn text_moving_down_a_screen_adds_nothing_to_the_atlas() {
    set_crisp_text(true);
    let mut fonts = FontStore::embedded_only();
    let spans = [TextSpan::new("Kodaikanal", TextStyle::new(22.0))];
    let mut run = Paragraph::layout(&mut fonts, &spans, f32::INFINITY)
        .runs()
        .first()
        .cloned()
        .expect("a shaped run");
    run.color = Color::BLACK;
    let mut planner = Planner::new();
    let mut at = |y: f32| {
        let mut scene = Scene::new();
        run.origin = Offset::new(12.0, y);
        scene.draw_glyphs(&run);
        let scene = scene.scaled(2.8125);
        let plan = planner.plan(&scene, 900.0, 900.0);
        assert!(plan.is_complete());
        let top = plan
            .vertices
            .iter()
            .map(|v| v.position[1])
            .fold(f32::INFINITY, f32::min);
        (planner.atlas().len(), planner.atlas().version(), top)
    };
    let first = at(40.0);
    assert!(first.0 > 3);
    for step in 1_u8..60 {
        let y = 40.0 + f32::from(step) * 0.37;
        let now = at(y);
        assert_eq!((now.0, now.1), (first.0, first.1), "{y}: a glyph again");
        // And it did move, by the whole rows nearest to where it was put.
        let moved = now.2 - first.2;
        assert!((moved - (y - 40.0) * 2.8125).abs() <= 1.0, "{y}: {moved}");
    }
}
