//! `vieww_paint::native::set_crisp_text`, in a test binary of its own: the
//! switch is process-wide, and no other test may see it on.

use vieww_foundation::{Color, Offset, TextStyle};
use vieww_paint::native::{set_crisp_text, NativeRenderer};
use vieww_paint::{Canvas, Scene};
use vieww_text::{FontStore, Paragraph, TextSpan};

const WIDTH: u32 = 240;
const HEIGHT: u32 = 60;

/// "HELL" in white on black with its baseline `baseline` device pixels down.
fn draw(fonts: &mut FontStore, baseline: f32) -> Vec<u8> {
    let spans = [TextSpan::new("HELL", TextStyle::new(22.0))];
    let mut run = Paragraph::layout(fonts, &spans, f32::INFINITY)
        .runs()
        .first()
        .cloned()
        .expect("a shaped run");
    run.color = Color::WHITE;
    run.origin = Offset::new(8.0, baseline);
    let mut scene = Scene::new();
    scene.draw_glyphs(&run);
    let (pixels, _) = NativeRenderer::new()
        .render_to_pixels(&scene, WIDTH, HEIGHT, Color::BLACK)
        .expect("vieww's own rasterizer needs no display");
    pixels.data().to_vec()
}

/// How many pixels are neither background nor full ink: the grey fringe.
fn fringe(picture: &[u8]) -> usize {
    picture
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|pixel| pixel[0] > 8 && pixel[0] < 247)
        .count()
}

/// The lowest row with any ink in it, and that row's brightest pixel.
fn foot(picture: &[u8]) -> (usize, u8) {
    let row = WIDTH as usize * 4;
    picture
        .chunks_exact(row)
        .enumerate()
        .filter_map(|(y, pixels)| {
            let brightest = pixels
                .as_chunks::<4>()
                .0
                .iter()
                .map(|pixel| pixel[0])
                .max()?;
            (brightest > 8).then_some((y, brightest))
        })
        .next_back()
        .expect("some ink")
}

/// One test, because the two halves need the switch in opposite positions
/// and tests in one binary run side by side.
#[test]
fn crisp_text_sits_on_whole_rows_with_a_narrower_fringe() {
    let mut fonts = FontStore::embedded_only();

    set_crisp_text(false);
    let exact = draw(&mut fonts, 40.4);
    assert_ne!(
        exact,
        draw(&mut fonts, 40.2),
        "exact text follows every fraction of a pixel"
    );
    let (_, exact_foot) = foot(&exact);
    assert!(
        exact_foot < 200,
        "the feet of an off-grid line are a grey row, not {exact_foot}"
    );

    set_crisp_text(true);
    let crisp = draw(&mut fonts, 40.4);
    // The same row for any baseline that rounds to it…
    assert_eq!(crisp, draw(&mut fonts, 40.0));
    assert_eq!(crisp, draw(&mut fonts, 39.6));
    // …a whole row further down is the same picture one row down…
    let below = draw(&mut fonts, 41.3);
    let row = WIDTH as usize * 4;
    assert_eq!(crisp[..crisp.len() - row], below[row..]);
    // …the letters stand on a solid row, the last one above the baseline…
    assert_eq!(foot(&crisp), (39, 255));
    // …and less of the picture is fringe.
    assert!(
        fringe(&crisp) * 10 < fringe(&exact) * 8,
        "crisp left {} grey pixels where exact left {}",
        fringe(&crisp),
        fringe(&exact)
    );
    set_crisp_text(false);
}
