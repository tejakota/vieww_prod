//! Render screens to PNG on the host with vieww's own rasteriser.
use vieww::foundation::Size;
use vieww::paint::native::NativeRenderer;
use vieww::FrameDriver;

fn main() {
    let out = std::env::args().nth(1).unwrap_or_else(|| "shots".into());
    std::fs::create_dir_all(&out).unwrap();
    let pages: Vec<usize> = std::env::args()
        .nth(2)
        .map(|s| s.split(',').map(|x| x.parse().unwrap()).collect())
        .unwrap_or_else(|| (0..13).collect());
    for (name, w, h) in [("desktop", 1280.0_f32, 860.0_f32), ("phone", 390.0, 800.0)] {
        for &p in &pages {
            let mut driver = FrameDriver::new(Size::new(w, h));
            let st = strandcare::mount_at(&mut driver, p.min(12));
            st.signed.set(p < 13);
            for i in 0..40 {
                driver.draw_frame_at(std::time::Duration::from_millis(i * 16));
            }
            let mut r = NativeRenderer::new();
            let (png, rep) = r
                .render_to_png(driver.scene(), w as u32, h as u32, strandcare::BG)
                .unwrap();
            std::fs::write(format!("{out}/{name}-{p:02}.png"), png).unwrap();
            println!("{name} {p}: {} shapes {} glyphs", rep.shapes, rep.glyphs);
        }
    }
}
