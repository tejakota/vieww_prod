//! What the figure costs: triangles and build time per mesh.
use std::time::Instant;
use soma::figure;

fn main() {
    let t = Instant::now();
    let body = figure::Body::build();
    println!("body {:?} in {:?}", body, t.elapsed());
    for y in [1.70_f32, 1.66, 1.62, 1.58, 1.54, 1.50, 1.46, 1.40, 1.30, 1.20, 1.12, 1.05, 0.98, 0.90, 0.84, 0.78] {
        let half = (0..400).map(|i| i as f32 * 0.001).take_while(|x| body.depth_at(*x, y) > 0.0).last().unwrap_or(0.0);
        println!("  y {y:.2}: half-width {half:.3}, depth at 0 {:.3}, at 0.05 {:.3}, at 0.09 {:.3}", body.depth_at(0.0, y), body.depth_at(0.05, y), body.depth_at(0.09, y));
    }
    for organ in figure::ORGANS {
        let mesh = organ.mesh();
        let out: Vec<_> = mesh.positions.iter().filter(|p| !body.inside(**p, 0.003)).collect();
        if !out.is_empty() {
            let worst = out.iter().map(|p| { let (b, f) = body.span_at(p[0], p[1]); (b - p[2]).max(p[2] - f) }).fold(f32::MIN, f32::max);
            let behind = out.iter().filter(|p| p[2] < body.span_at(p[0], p[1]).0 + 0.003).count();
            print!("  ({behind} behind) ");
            println!("  OUT {:12} {} of {} points, worst by {:.3}", organ.key, out.len(), mesh.positions.len(), worst);
        }
    }
    let mut total = 0;
    let t = Instant::now();
    for organ in figure::ORGANS {
        let t1 = Instant::now();
        let m = organ.mesh();
        total += m.triangles();
        println!("{:12} {:6} triangles {:?}", organ.key, m.triangles(), t1.elapsed());
    }
    println!("organs {total} triangles in {:?}", t.elapsed());
}
