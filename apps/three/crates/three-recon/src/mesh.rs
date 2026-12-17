//! From the fused volume to a clean, closed, light triangle mesh.
//!
//! 1. **Surface nets** over the TSDF: one vertex per cell the surface
//!    crosses (the mean of its edge crossings), one quad per crossed edge.
//!    Voxels no camera ever observed count as *inside* and the space
//!    beyond the grid as *outside*, so the surface is closed — a 3D model,
//!    not a relief.
//! 2. **Keep the subject**: the largest connected piece; specks of noise
//!    and unobserved pockets that formed their own little islands go.
//! 3. **Smooth** lightly (Taubin λ|μ, which does not shrink), **decimate**
//!    to a phone-friendly triangle budget, recompute normals.

use std::collections::HashMap;

use three_core::Vec3;

use crate::volume::Volume;

/// A plain indexed triangle mesh (positions + normals), before texturing.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RawMesh {
    pub positions: Vec<Vec3>,
    pub normals: Vec<Vec3>,
    pub indices: Vec<u32>,
}

impl RawMesh {
    pub fn triangle_count(&self) -> usize {
        self.indices.len() / 3
    }

    pub fn compute_normals(&mut self) {
        let mut n = vec![Vec3::ZERO; self.positions.len()];
        for t in self.indices.as_chunks::<3>().0 {
            let (a, b, c) = (t[0] as usize, t[1] as usize, t[2] as usize);
            let fnrm = (self.positions[b] - self.positions[a])
                .cross(self.positions[c] - self.positions[a]);
            n[a] += fnrm;
            n[b] += fnrm;
            n[c] += fnrm;
        }
        self.normals = n.into_iter().map(|v| v.normalized()).collect();
    }

    pub fn bounds(&self) -> (Vec3, Vec3) {
        let mut lo = Vec3::splat(f32::INFINITY);
        let mut hi = Vec3::splat(f32::NEG_INFINITY);
        for p in &self.positions {
            lo = lo.min(*p);
            hi = hi.max(*p);
        }
        (lo, hi)
    }

    /// Edges used by exactly one triangle: zero for a closed surface.
    pub fn open_edges(&self) -> usize {
        let mut count: HashMap<(u32, u32), u32> = HashMap::new();
        for t in self.indices.as_chunks::<3>().0 {
            for k in 0..3 {
                let (a, b) = (t[k], t[(k + 1) % 3]);
                *count.entry((a.min(b), a.max(b))).or_default() += 1;
            }
        }
        count.values().filter(|c| **c == 1).count()
    }

    /// Total surface area, square metres.
    pub fn area(&self) -> f32 {
        self.indices
            .as_chunks::<3>()
            .0
            .iter()
            .map(|t| {
                let (a, b, c) = (
                    self.positions[t[0] as usize],
                    self.positions[t[1] as usize],
                    self.positions[t[2] as usize],
                );
                0.5 * (b - a).cross(c - a).length()
            })
            .sum()
    }
}

/// The field surface nets reads: observed voxels give their TSDF, never
/// observed ones count as inside (−1), and outside the grid is outside.
fn field(vol: &Volume, x: i64, y: i64, z: i64) -> f32 {
    let [dx, dy, dz] = vol.dims;
    if x < 0 || y < 0 || z < 0 || x >= dx as i64 || y >= dy as i64 || z >= dz as i64 {
        return 1.0;
    }
    let i = vol.index(x as usize, y as usize, z as usize);
    if vol.weight[i] > 0.0 {
        vol.tsdf[i]
    } else {
        -1.0
    }
}

/// The field for open meshing: unknown voxels and the outside are NaN — no
/// surface is invented where nothing was seen.
fn field_open(vol: &Volume, x: i64, y: i64, z: i64) -> f32 {
    let [dx, dy, dz] = vol.dims;
    if x < 0 || y < 0 || z < 0 || x >= dx as i64 || y >= dy as i64 || z >= dz as i64 {
        return f32::NAN;
    }
    let i = vol.index(x as usize, y as usize, z as usize);
    if vol.weight[i] > 0.0 {
        vol.tsdf[i]
    } else {
        f32::NAN
    }
}

/// Surface nets: a closed mesh of the zero level of the volume.
pub fn surface_nets(vol: &Volume) -> RawMesh {
    nets(vol, false)
}

/// Surface nets for surroundings: only where the volume was observed on
/// both sides of the surface. The result is open — walls end where the
/// camera stopped seeing them, and nothing closes the gaps it never saw.
pub fn surface_nets_open(vol: &Volume) -> RawMesh {
    nets(vol, true)
}

fn nets(vol: &Volume, open: bool) -> RawMesh {
    let field = |vol: &Volume, x: i64, y: i64, z: i64| {
        if open {
            field_open(vol, x, y, z)
        } else {
            field(vol, x, y, z)
        }
    };
    let [dx, dy, dz] = vol.dims;
    // Cells span grid points c..c+1 along each axis; c runs from −1 so the
    // grid's border (outside = +1) closes the surface.
    let cx = dx + 1;
    let cy = dy + 1;
    let cell_index = |x: i64, y: i64, z: i64| {
        (((z + 1) as usize * cy + (y + 1) as usize) * cx) + (x + 1) as usize
    };
    let mut vert_of_cell: HashMap<usize, u32> = HashMap::new();
    let mut positions = Vec::new();
    let corners = [
        (0, 0, 0),
        (1, 0, 0),
        (0, 1, 0),
        (1, 1, 0),
        (0, 0, 1),
        (1, 0, 1),
        (0, 1, 1),
        (1, 1, 1),
    ];
    let edges = [
        (0, 1),
        (2, 3),
        (4, 5),
        (6, 7),
        (0, 2),
        (1, 3),
        (4, 6),
        (5, 7),
        (0, 4),
        (1, 5),
        (2, 6),
        (3, 7),
    ];
    for z in -1..dz as i64 {
        for y in -1..dy as i64 {
            for x in -1..dx as i64 {
                let mut v = [0.0f32; 8];
                let mut inside = 0;
                for (i, (ox, oy, oz)) in corners.iter().enumerate() {
                    v[i] = field(vol, x + ox, y + oy, z + oz);
                    if v[i] < 0.0 {
                        inside += 1;
                    }
                }
                if inside == 0 || inside == 8 || v.iter().any(|f| f.is_nan()) {
                    continue;
                }
                let mut acc = Vec3::ZERO;
                let mut n = 0.0;
                for (a, b) in edges {
                    if (v[a] < 0.0) != (v[b] < 0.0) {
                        let t = v[a] / (v[a] - v[b]);
                        let pa = Vec3::new(
                            corners[a].0 as f32,
                            corners[a].1 as f32,
                            corners[a].2 as f32,
                        );
                        let pb = Vec3::new(
                            corners[b].0 as f32,
                            corners[b].1 as f32,
                            corners[b].2 as f32,
                        );
                        acc += pa.lerp(pb, t);
                        n += 1.0;
                    }
                }
                let local = acc / n;
                let p = vol.origin + (Vec3::new(x as f32, y as f32, z as f32) + local) * vol.voxel;
                vert_of_cell.insert(cell_index(x, y, z), positions.len() as u32);
                positions.push(p);
            }
        }
    }
    // One quad per grid edge whose two end points differ in sign; the four
    // cells around that edge each own a vertex.
    let mut indices = Vec::new();
    let mut quad = |q: [u32; 4], flip: bool| {
        let (a, b, c, d) = (q[0], q[1], q[2], q[3]);
        if flip {
            indices.extend_from_slice(&[a, c, b, a, d, c]);
        } else {
            indices.extend_from_slice(&[a, b, c, a, c, d]);
        }
    };
    // From −1: the edges entering the grid from outside close the surface
    // wherever unobserved (inside) space meets the grid's border.
    for z in -1..=dz as i64 {
        for y in -1..=dy as i64 {
            for x in -1..=dx as i64 {
                let v0 = field(vol, x, y, z);
                // Edge along +x from (x,y,z): cells (x, y-1..y, z-1..z).
                for axis in 0..3 {
                    let (ex, ey, ez) = match axis {
                        0 => (1, 0, 0),
                        1 => (0, 1, 0),
                        _ => (0, 0, 1),
                    };
                    if x + ex > dx as i64 || y + ey > dy as i64 || z + ez > dz as i64 {
                        continue;
                    }
                    let v1 = field(vol, x + ex, y + ey, z + ez);
                    if v0.is_nan() || v1.is_nan() || (v0 < 0.0) == (v1 < 0.0) {
                        continue;
                    }
                    // The four cells sharing this edge, in a consistent order.
                    let cells: [(i64, i64, i64); 4] = match axis {
                        0 => [(x, y - 1, z - 1), (x, y, z - 1), (x, y, z), (x, y - 1, z)],
                        1 => [(x - 1, y, z - 1), (x - 1, y, z), (x, y, z), (x, y, z - 1)],
                        _ => [(x - 1, y - 1, z), (x, y - 1, z), (x, y, z), (x - 1, y, z)],
                    };
                    let mut q = [0u32; 4];
                    let mut okq = true;
                    for (i, c) in cells.iter().enumerate() {
                        match vert_of_cell.get(&cell_index(c.0, c.1, c.2)) {
                            Some(&vi) => q[i] = vi,
                            None => okq = false,
                        }
                    }
                    if okq {
                        // Outward normals: the quad faces from inside to outside.
                        quad(q, v0 >= 0.0);
                    }
                }
            }
        }
    }
    let mut m = RawMesh {
        positions,
        normals: Vec::new(),
        indices,
    };
    m.compute_normals();
    m
}

/// Keep only the largest connected piece (by triangle count).
pub fn largest_component(m: &RawMesh) -> RawMesh {
    components(m, |count, max| count == max, true)
}

/// Drop connected pieces of fewer than `min_tris` triangles (specks of
/// noise floating in the surroundings).
pub fn drop_small_components(m: &RawMesh, min_tris: usize) -> RawMesh {
    components(m, |count, _| count >= min_tris, false)
}

fn components(m: &RawMesh, keep: impl Fn(usize, usize) -> bool, only_one: bool) -> RawMesh {
    let n = m.positions.len();
    let mut parent: Vec<u32> = (0..n as u32).collect();
    fn find(p: &mut [u32], mut x: u32) -> u32 {
        while p[x as usize] != x {
            p[x as usize] = p[p[x as usize] as usize];
            x = p[x as usize];
        }
        x
    }
    for t in m.indices.as_chunks::<3>().0 {
        for k in 1..3 {
            let (a, b) = (find(&mut parent, t[0]), find(&mut parent, t[k]));
            if a != b {
                parent[a as usize] = b;
            }
        }
    }
    let mut tris_of: HashMap<u32, usize> = HashMap::new();
    for t in m.indices.as_chunks::<3>().0 {
        *tris_of.entry(find(&mut parent, t[0])).or_default() += 1;
    }
    let Some((&root, &max)) = tris_of
        .iter()
        .max_by_key(|(r, c)| (**c, std::cmp::Reverse(**r)))
    else {
        return RawMesh::default();
    };
    let mut remap = vec![u32::MAX; n];
    let mut out = RawMesh::default();
    for t in m.indices.as_chunks::<3>().0 {
        let r = find(&mut parent, t[0]);
        if (only_one && r != root) || !keep(tris_of[&r], max) {
            continue;
        }
        for &v in t {
            if remap[v as usize] == u32::MAX {
                remap[v as usize] = out.positions.len() as u32;
                out.positions.push(m.positions[v as usize]);
            }
            out.indices.push(remap[v as usize]);
        }
    }
    out.compute_normals();
    out
}

/// Taubin smoothing: alternating shrink (λ) and inflate (μ) Laplacian steps,
/// which removes sensor noise without the volume loss of plain smoothing.
pub fn taubin(m: &mut RawMesh, iterations: usize) {
    let n = m.positions.len();
    let mut nbrs: Vec<Vec<u32>> = vec![Vec::new(); n];
    for t in m.indices.as_chunks::<3>().0 {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            nbrs[a as usize].push(b);
            nbrs[b as usize].push(a);
        }
    }
    for list in &mut nbrs {
        list.sort_unstable();
        list.dedup();
    }
    for it in 0..iterations * 2 {
        let f = if it % 2 == 0 { 0.5 } else { -0.53 };
        let old = m.positions.clone();
        for (i, list) in nbrs.iter().enumerate() {
            if list.is_empty() {
                continue;
            }
            let mut avg = Vec3::ZERO;
            for &j in list {
                avg += old[j as usize];
            }
            avg = avg / list.len() as f32;
            m.positions[i] = old[i] + (avg - old[i]) * f;
        }
    }
    m.compute_normals();
}

/// Simplify to about `target` triangles (quadric edge collapse, from
/// `vieww-mesh`).
pub fn decimate(m: &RawMesh, target: usize) -> RawMesh {
    if m.triangle_count() <= target {
        return m.clone();
    }
    let vm = vieww_mesh::Mesh {
        positions: m.positions.iter().map(|p| p.to_array()).collect(),
        normals: Vec::new(),
        uvs: Vec::new(),
        indices: m.indices.clone(),
    };
    let d = vieww_mesh::decimate::decimate(&vm, target);
    let mut out = RawMesh {
        positions: d.positions.iter().map(|p| Vec3::from_array(*p)).collect(),
        normals: Vec::new(),
        indices: d.indices,
    };
    out.compute_normals();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sphere_volume(r: f32, voxel: f32) -> Volume {
        let mut v = Volume::new(Vec3::splat(-0.3), Vec3::splat(0.3), voxel, voxel * 3.0);
        for z in 0..v.dims[2] {
            for y in 0..v.dims[1] {
                for x in 0..v.dims[0] {
                    let p = v.center(x, y, z);
                    let i = v.index(x, y, z);
                    v.tsdf[i] = ((p.length() - r) / v.trunc).clamp(-1.0, 1.0);
                    v.weight[i] = 1.0;
                }
            }
        }
        v
    }

    #[test]
    fn surface_nets_of_a_sphere_is_closed_and_on_the_surface() {
        let vol = sphere_volume(0.2, 0.01);
        let m = surface_nets(&vol);
        assert!(m.triangle_count() > 1000);
        assert_eq!(m.open_edges(), 0, "closed surface");
        for p in &m.positions {
            assert!(
                (p.length() - 0.2).abs() < 0.004,
                "vertex off the sphere: {}",
                p.length()
            );
        }
        let area = m.area();
        let truth = 4.0 * std::f32::consts::PI * 0.04;
        assert!(
            (area - truth).abs() / truth < 0.06,
            "area {area} vs {truth}"
        );
        // Normals point outward.
        let out = m
            .positions
            .iter()
            .zip(&m.normals)
            .filter(|(p, n)| p.dot(**n) > 0.0)
            .count();
        assert!(out as f32 > 0.99 * m.positions.len() as f32);
    }

    #[test]
    fn unobserved_space_closes_the_mesh_and_specks_are_dropped() {
        let mut vol = sphere_volume(0.15, 0.01);
        // Forget everything about one side: still a closed shape.
        for z in 0..vol.dims[2] / 3 {
            for y in 0..vol.dims[1] {
                for x in 0..vol.dims[0] {
                    let i = vol.index(x, y, z);
                    vol.weight[i] = 0.0;
                }
            }
        }
        // ...and a stray observed-inside speck far from the subject.
        let i = vol.index(2, 2, vol.dims[2] - 3);
        vol.tsdf[i] = -1.0;
        let m = largest_component(&surface_nets(&vol));
        assert_eq!(m.open_edges(), 0);
        // The speck sat near (−0.28, −0.28, +0.27); nothing is left there.
        assert!(
            !m.positions
                .iter()
                .any(|p| p.z > 0.2 && p.x < -0.2 && p.y < -0.2),
            "speck removed"
        );
    }

    #[test]
    fn space_outside_the_modelled_region_is_empty_not_unknown() {
        // A volume where nothing was observed except a sphere's shell, and
        // only a cylinder around it is modelled: the box's corners must not
        // close into a block around the subject.
        let mut vol = Volume::new(Vec3::splat(-0.3), Vec3::splat(0.3), 0.01, 0.03);
        for z in 0..vol.dims[2] {
            for y in 0..vol.dims[1] {
                for x in 0..vol.dims[0] {
                    let p = vol.center(x, y, z);
                    let d = p.length() - 0.15;
                    if d > -0.03 {
                        let i = vol.index(x, y, z);
                        vol.tsdf[i] = (d / 0.03).min(1.0);
                        vol.weight[i] = if p.x * p.x + p.z * p.z < 0.25 * 0.25 {
                            1.0
                        } else {
                            0.0
                        };
                    }
                }
            }
        }
        vol.mark_outside(&|p: Vec3| p.x * p.x + p.z * p.z < 0.25 * 0.25);
        let m = largest_component(&surface_nets(&vol));
        let (lo, hi) = m.bounds();
        assert!(
            lo.x > -0.17 && hi.x < 0.17,
            "just the sphere: {lo:?}..{hi:?}"
        );
    }

    #[test]
    fn decimation_and_smoothing_keep_the_shape() {
        let vol = sphere_volume(0.2, 0.01);
        let mut m = surface_nets(&vol);
        taubin(&mut m, 3);
        let d = decimate(&m, 800);
        assert!(
            d.triangle_count() <= 900 && d.triangle_count() > 500,
            "{}",
            d.triangle_count()
        );
        for p in &d.positions {
            assert!((p.length() - 0.2).abs() < 0.008);
        }
    }
}
