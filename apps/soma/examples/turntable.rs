//! The body from every side, solid and seen through, on one sheet: `-- OUT.png`.
use soma::anatomy::{render_view, Vec3};

fn main() {
    let out = std::env::args().nth(1).unwrap_or_else(|| "turntable.png".into());
    let db = soma::db::parse();
    let (w, h) = (300_u32, 600_u32);
    let yaws = [0.0_f32, 40.0, 90.0, 180.0, 300.0];
    // Whole figure solid; whole figure seen through; the trunk seen through.
    let rows = [(Vec3::new(0.0, 0.86, 0.0), 3.5, 0.0), (Vec3::new(0.0, 0.86, 0.0), 3.5, 1.0), (Vec3::new(0.0, 1.16, 0.0), 1.55, 1.0), (Vec3::new(0.0, 1.56, 0.0), 0.9, 0.0)];
    let mut sheet = image::RgbaImage::new(w * yaws.len() as u32, h * rows.len() as u32);
    for (col, deg) in yaws.iter().enumerate() {
        for (row, (target, dist, xray)) in rows.iter().enumerate() {
            let img = render_view(&db, w, h, deg.to_radians(), *target, *dist, *xray);
            let px = image::RgbaImage::from_raw(img.width(), img.height(), img.pixels().to_vec()).expect("rgba");
            image::imageops::overlay(&mut sheet, &px, i64::from(w) * col as i64, i64::from(h) * row as i64);
        }
    }
    sheet.save(&out).expect("save");
}
