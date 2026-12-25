//! What the figure costs: triangles and build time per mesh.
use std::time::Instant;
use soma::figure;

fn main() {
    let t = Instant::now();
    let body = figure::body_meshes();
    println!("body {:?} triangles in {:?}", body.iter().map(vieww_mesh::Mesh::triangles).collect::<Vec<_>>(), t.elapsed());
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
