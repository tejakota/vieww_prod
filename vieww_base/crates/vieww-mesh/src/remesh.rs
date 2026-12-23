//! Voxel remeshing — Blender's *Voxel Remesh*, ZBrush's *DynaMesh*.
//!
//! The surface is turned into a signed distance field on a regular grid and
//! re-extracted with [`crate::implicit::polygonize`]. The result is an
//! even, watertight triangulation whose edge length is about the voxel
//! size, whatever the input looked like — stretched triangles from a
//! long Grab, overlapping SDF parts, a subdivided mesh that grew uneven.
//!
//! # How the sign is decided
//!
//! Unsigned distance is exact near the surface (every triangle writes the
//! grid points within two voxels of it). The sign is decided in two ways:
//!
//! * **far points** by a flood fill from the grid's border through points
//!   more than half a voxel from the surface. A grid edge that crosses the
//!   surface always has an end within half a voxel of it, so the fill can
//!   never leak inside a *closed* surface;
//! * **near points** by the angle-weighted pseudo-normal of the closest
//!   feature (Bærentzen & Aanæs 2005), which is correct at edges and
//!   corners where a face normal alone is not.
//!
//! The input must be closed. An open surface lets the fill run inside, and
//! the result comes back empty rather than wrong.

use std::collections::{HashMap, VecDeque};

use crate::geom::{add, closest_on_triangle, dot, face_cross, norm, scale, sub, tri, weld, V3};
use crate::implicit::polygonize;
use crate::Mesh;

/// Remesh a closed surface at `voxel` resolution.
#[must_use]
#[allow(
    clippy::too_many_lines,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]
pub fn voxel_remesh(mesh: &Mesh, voxel: f32) -> Mesh {
    let Some((lo, hi)) = mesh.bounds() else {
        return Mesh::default();
    };
    let w = weld(mesh, 0.0);
    let ps = &w.positions;
    let ix = &w.indices;
    let nt = ix.len() / 3;
    let vox = voxel.max(1e-5);
    let pad = 3.0 * vox;
    let glo = sub(lo, [pad; 3]);
    let ext = sub(add(hi, [pad; 3]), glo);
    let dims = ext.map(|e| (e / vox).ceil() as usize + 1);
    let at = |x: usize, y: usize, z: usize| (z * dims[1] + y) * dims[0] + x;
    let gp = |x: usize, y: usize, z: usize| {
        [
            glo[0] + x as f32 * vox,
            glo[1] + y as f32 * vox,
            glo[2] + z as f32 * vox,
        ]
    };
    let total = dims[0] * dims[1] * dims[2];

    // Pseudo-normals: faces, angle-weighted vertices, edges.
    let fnorm: Vec<V3> = (0..nt).map(|t| norm(face_cross(tri(ps, ix, t)))).collect();
    let mut vnorm = vec![[0.0f32; 3]; ps.len()];
    let mut enorm: HashMap<(u32, u32), V3> = HashMap::new();
    for t in 0..nt {
        let c = [ix[3 * t], ix[3 * t + 1], ix[3 * t + 2]];
        for k in 0..3 {
            let a = ps[c[k] as usize];
            let b = ps[c[(k + 1) % 3] as usize];
            let d = ps[c[(k + 2) % 3] as usize];
            let u = norm(sub(b, a));
            let v = norm(sub(d, a));
            let ang = dot(u, v).clamp(-1.0, 1.0).acos();
            vnorm[c[k] as usize] = add(vnorm[c[k] as usize], scale(fnorm[t], ang));
            let key = (c[k].min(c[(k + 1) % 3]), c[k].max(c[(k + 1) % 3]));
            let e = enorm.entry(key).or_insert([0.0; 3]);
            *e = add(*e, fnorm[t]);
        }
    }

    let band = 2.0 * vox;
    let mut udist = vec![f32::INFINITY; total];
    let mut near_inside = vec![false; total];
    for t in 0..nt {
        let p = tri(ps, ix, t);
        let c = [ix[3 * t], ix[3 * t + 1], ix[3 * t + 2]];
        let mut tlo = [f32::INFINITY; 3];
        let mut thi = [f32::NEG_INFINITY; 3];
        for q in p {
            for k in 0..3 {
                tlo[k] = tlo[k].min(q[k]);
                thi[k] = thi[k].max(q[k]);
            }
        }
        let r0: Vec<usize> = (0..3)
            .map(|k| (((tlo[k] - band - glo[k]) / vox).floor().max(0.0)) as usize)
            .collect();
        let r1: Vec<usize> = (0..3)
            .map(|k| ((((thi[k] + band - glo[k]) / vox).ceil()) as usize).min(dims[k] - 1))
            .collect();
        for z in r0[2]..=r1[2] {
            for y in r0[1]..=r1[1] {
                for x in r0[0]..=r1[0] {
                    let g = gp(x, y, z);
                    let (q, bc) = closest_on_triangle(g, p[0], p[1], p[2]);
                    let d = crate::geom::dist(g, q);
                    let i = at(x, y, z);
                    if d < udist[i] {
                        udist[i] = d;
                        let zeros = bc.iter().filter(|v| **v <= 1e-6).count();
                        let pn = if zeros >= 2 {
                            let k = (0..3).max_by(|a, b| bc[*a].total_cmp(&bc[*b])).unwrap_or(0);
                            vnorm[c[k] as usize]
                        } else if zeros == 1 {
                            let k = (0..3).find(|k| bc[*k] <= 1e-6).unwrap_or(0);
                            let (a, b) = (c[(k + 1) % 3], c[(k + 2) % 3]);
                            enorm
                                .get(&(a.min(b), a.max(b)))
                                .copied()
                                .unwrap_or(fnorm[t])
                        } else {
                            fnorm[t]
                        };
                        near_inside[i] = dot(sub(g, q), pn) < 0.0;
                    }
                }
            }
        }
    }

    // Flood the outside from the border.
    let mut outside = vec![false; total];
    let mut queue = VecDeque::new();
    for z in 0..dims[2] {
        for y in 0..dims[1] {
            for x in 0..dims[0] {
                let border = x == 0
                    || y == 0
                    || z == 0
                    || x == dims[0] - 1
                    || y == dims[1] - 1
                    || z == dims[2] - 1;
                if border && udist[at(x, y, z)] > 0.5 * vox {
                    outside[at(x, y, z)] = true;
                    queue.push_back((x, y, z));
                }
            }
        }
    }
    while let Some((x, y, z)) = queue.pop_front() {
        let mut visit = |x: usize, y: usize, z: usize| {
            let i = at(x, y, z);
            if !outside[i] && udist[i] > 0.5 * vox {
                outside[i] = true;
                queue.push_back((x, y, z));
            }
        };
        if x > 0 {
            visit(x - 1, y, z);
        }
        if y > 0 {
            visit(x, y - 1, z);
        }
        if z > 0 {
            visit(x, y, z - 1);
        }
        if x + 1 < dims[0] {
            visit(x + 1, y, z);
        }
        if y + 1 < dims[1] {
            visit(x, y + 1, z);
        }
        if z + 1 < dims[2] {
            visit(x, y, z + 1);
        }
    }
    // A near point is outside only if its pseudo-normal says so *and* it
    // touches the flooded outside: a surface buried inside another part
    // (overlapping shells) then reads as inside, which is the union.
    let touches_outside = |x: usize, y: usize, z: usize| {
        (x > 0 && outside[at(x - 1, y, z)])
            || (y > 0 && outside[at(x, y - 1, z)])
            || (z > 0 && outside[at(x, y, z - 1)])
            || (x + 1 < dims[0] && outside[at(x + 1, y, z)])
            || (y + 1 < dims[1] && outside[at(x, y + 1, z)])
            || (z + 1 < dims[2] && outside[at(x, y, z + 1)])
    };
    let mut sdf = vec![0.0f32; total];
    for z in 0..dims[2] {
        for y in 0..dims[1] {
            for x in 0..dims[0] {
                let i = at(x, y, z);
                let d = udist[i].min(band * 1.5);
                let inside = if udist[i] <= 0.5 * vox {
                    near_inside[i] || !touches_outside(x, y, z)
                } else {
                    !outside[i]
                };
                sdf[i] = if inside { -d } else { d };
            }
        }
    }

    let field = move |p: [f32; 3]| {
        let f = [
            (p[0] - glo[0]) / vox,
            (p[1] - glo[1]) / vox,
            (p[2] - glo[2]) / vox,
        ];
        let i0: Vec<usize> = (0..3)
            .map(|k| (f[k].floor().max(0.0) as usize).min(dims[k] - 2))
            .collect();
        let t: Vec<f32> = (0..3)
            .map(|k| (f[k] - i0[k] as f32).clamp(0.0, 1.0))
            .collect();
        let s = |dx: usize, dy: usize, dz: usize| sdf[at(i0[0] + dx, i0[1] + dy, i0[2] + dz)];
        let l = |a: f32, b: f32, t: f32| a + (b - a) * t;
        let x00 = l(s(0, 0, 0), s(1, 0, 0), t[0]);
        let x10 = l(s(0, 1, 0), s(1, 1, 0), t[0]);
        let x01 = l(s(0, 0, 1), s(1, 0, 1), t[0]);
        let x11 = l(s(0, 1, 1), s(1, 1, 1), t[0]);
        l(l(x00, x10, t[1]), l(x01, x11, t[1]), t[2])
    };
    let longest = (0..3).max_by_key(|k| dims[*k]).unwrap_or(0);
    let res = dims[longest] - 1;
    let ghi = [
        glo[0] + (dims[0] - 1) as f32 * vox,
        glo[1] + (dims[1] - 1) as f32 * vox,
        glo[2] + (dims[2] - 1) as f32 * vox,
    ];
    let mut out = polygonize(&field, glo, ghi, res, 0.0, false);
    // Weld the extracted surface so downstream tools see one vertex per position.
    let w = weld(&out, 0.0);
    out = Mesh {
        positions: w.positions,
        normals: Vec::new(),
        uvs: Vec::new(),
        indices: w.indices,
    };
    out.indices = out
        .indices
        .as_chunks::<3>()
        .0
        .iter()
        .filter(|t| t[0] != t[1] && t[1] != t[2] && t[0] != t[2])
        .flatten()
        .copied()
        .collect();
    out.compute_normals();
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::cross;
    use crate::implicit::Sdf;

    fn volume(m: &Mesh) -> f32 {
        m.indices
            .as_chunks::<3>()
            .0
            .iter()
            .map(|t| {
                let (a, b, c) = (
                    m.positions[t[0] as usize],
                    m.positions[t[1] as usize],
                    m.positions[t[2] as usize],
                );
                dot(a, cross(b, c)) / 6.0
            })
            .sum()
    }

    #[test]
    fn remesh_keeps_shape_and_volume() {
        let cube = crate::modifiers::cube(1.0);
        let r = voxel_remesh(&cube, 0.04);
        let v = volume(&r);
        assert!((v - 1.0).abs() < 0.06, "volume {v}");
        let (lo, hi) = r.bounds().expect("not empty");
        assert!((hi[0] - lo[0] - 1.0).abs() < 0.05);
        // Even triangulation: many more, smaller triangles than the cube's 12.
        assert!(r.triangles() > 1000);
    }

    #[test]
    fn overlapping_parts_merge_into_one_shell() {
        let a = polygonize(
            &Sdf::Sphere {
                center: [0.0; 3],
                radius: 0.5,
            },
            [-0.7; 3],
            [0.7; 3],
            20,
            0.0,
            false,
        );
        let b = polygonize(
            &Sdf::Sphere {
                center: [0.4, 0.0, 0.0],
                radius: 0.5,
            },
            [-0.3, -0.7, -0.7],
            [1.1, 0.7, 0.7],
            20,
            0.0,
            false,
        );
        let mut both = a.clone();
        let off = both.positions.len() as u32;
        both.positions.extend(&b.positions);
        both.indices.extend(b.indices.iter().map(|i| i + off));
        let r = voxel_remesh(&both, 0.03);
        // Union volume is less than the sum (the overlap counted once).
        let v = volume(&r);
        assert!(v > volume(&a) && v < volume(&a) + volume(&b) - 0.05, "{v}");
    }
}
