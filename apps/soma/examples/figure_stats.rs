//! What the figure costs: triangles per mesh and the time to load them.
use std::time::Instant;

fn main() {
    let t = Instant::now();
    let figure = soma::figure::Figure::load();
    println!("loaded in {:?}", t.elapsed());
    println!("shell {} triangles, {} vertices", figure.shell.triangles(), figure.shell.positions.len());
    for organ in &figure.organs {
        println!("  {organ:?}{}", if organ.layer { " (layer)" } else { "" });
    }
}
