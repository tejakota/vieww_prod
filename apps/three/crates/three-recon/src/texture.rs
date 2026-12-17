//! Painting the model: UV-unwrap the mesh into an atlas, then fill every
//! texel from the capture's photos.
//!
//! For each texel the surface point it stands for is projected into every
//! keyframe. A keyframe counts only if the point is in its picture, faces
//! it, and is not hidden behind other parts of the model there (a depth
//! buffer of the model from that keyframe settles it — no painting the
//! face onto the back of the head). The best few views, weighted by how
//! squarely and how closely they saw the spot and how sharp they were, are
//! blended. Texels between charts are grown outward so filtering never
//! reads black at a seam.

use three_core::{Intrinsics, Pose, RgbImage, TexturedMesh, Vec3};

use crate::mesh::RawMesh;
use crate::raster::{depth_buffer, raster_uv, ZBuffer};

/// One photo the atlas can be painted from.
#[derive(Debug, Clone)]
pub struct TexView {
    pub color: RgbImage,
    pub k: Intrinsics,
    /// Camera-to-model.
    pub pose: Pose,
    pub sharpness: f32,
}

#[derive(Debug, Clone, Copy)]
pub struct TextureOptions {
    pub atlas_size: u32,
    /// How many of the best views blend into one texel.
    pub blend: usize,
}

impl Default for TextureOptions {
    fn default() -> Self {
        TextureOptions {
            atlas_size: 2048,
            blend: 3,
        }
    }
}

/// Lay every triangle out in its own spot of the atlas: two triangles per
/// square cell (one in each half), cells sized in three tiers by triangle
/// area so big flat triangles are not starved of texels, shelf-packed.
///
/// Scans are noisy: chart-growing unwrappers (Smart UV Project, LSCM)
/// shatter them into thousands of tiny charts. A triangle-pair atlas is
/// what scanning apps use instead — every triangle gets an undistorted-
/// enough patch, seams are hidden by padding, and it never fails.
///
/// Every output triangle gets three fresh vertices; `source` says which
/// input triangle it is.
pub fn pair_atlas(mesh: &RawMesh, size: u32) -> PairAtlas {
    let nt = mesh.triangle_count();
    let tri = |t: usize| {
        let i = &mesh.indices[3 * t..3 * t + 3];
        [i[0] as usize, i[1] as usize, i[2] as usize]
    };
    let area = |t: usize| {
        let [a, b, c] = tri(t);
        0.5 * (mesh.positions[b] - mesh.positions[a])
            .cross(mesh.positions[c] - mesh.positions[a])
            .length()
    };
    let mut areas: Vec<f32> = (0..nt).map(area).collect();
    let mut sorted = areas.clone();
    sorted.sort_by(f32::total_cmp);
    let median = sorted.get(nt / 2).copied().unwrap_or(1.0).max(1e-12);
    // Tier multiplier 1, 2 or 4 (cell side), by sqrt of relative area.
    let tier = |a: f32| {
        let r = (a / median).sqrt();
        if r > 2.8 {
            4u32
        } else if r > 1.4 {
            2
        } else {
            1
        }
    };
    let mut order: Vec<usize> = (0..nt).collect();
    order.sort_by(|&a, &b| {
        tier(areas[b])
            .cmp(&tier(areas[a]))
            .then(areas[b].total_cmp(&areas[a]))
    });
    // Cells: pairs of consecutive triangles of the same tier.
    let mut cells: Vec<(u32, usize, Option<usize>)> = Vec::new();
    let mut i = 0;
    while i < order.len() {
        let m = tier(areas[order[i]]);
        let second = order.get(i + 1).filter(|&&t| tier(areas[t]) == m).copied();
        cells.push((m, order[i], second));
        i += if second.is_some() { 2 } else { 1 };
    }
    // Base cell side so all cells fill ~88 % of the atlas.
    let units: f32 = cells.iter().map(|c| (c.0 * c.0) as f32).sum();
    let mut base = ((0.88 * (size as f32).powi(2) / units.max(1.0)).sqrt())
        .floor()
        .max(4.0) as u32;
    // Shelf-pack (largest first); shrink the base until everything fits.
    let place = |base: u32| -> Option<Vec<(u32, u32, u32)>> {
        let mut out = Vec::with_capacity(cells.len());
        let (mut x, mut y, mut row_h) = (0u32, 0u32, 0u32);
        for c in &cells {
            let side = c.0 * base;
            if x + side > size {
                x = 0;
                y += row_h;
                row_h = 0;
            }
            if y + side > size {
                return None;
            }
            out.push((x, y, side));
            x += side;
            row_h = row_h.max(side);
        }
        Some(out)
    };
    let slots = loop {
        if let Some(s) = place(base) {
            break s;
        }
        base -= 1;
        assert!(base >= 4, "atlas of {size} too small for {nt} triangles");
    };
    areas.clear();

    let mut positions = Vec::with_capacity(nt * 3);
    let mut normals = Vec::with_capacity(nt * 3);
    let mut uvs = Vec::with_capacity(nt * 3);
    let mut indices = Vec::with_capacity(nt * 3);
    let mut source = Vec::with_capacity(nt);
    let fs = size as f32;
    // Gutters (texels) to the cell border and at the shared diagonal;
    // thinner in tiny cells so a triangle never turns inside out.
    let (g, gd) = if base >= 8 {
        (1.0f32, 2.2f32)
    } else {
        (0.5, 1.0)
    };
    for ((_, ta, tb), (cx, cy, side)) in cells.iter().zip(&slots) {
        let (cx, cy, c) = (*cx as f32, *cy as f32, *side as f32);
        let halves: [(usize, [[f32; 2]; 3]); 2] = [
            (*ta, [[g, g], [c - g - gd, g], [g, c - g - gd]]),
            (
                usize::MAX,
                [[c - g, c - g], [g + gd, c - g], [c - g, g + gd]],
            ),
        ];
        for (hi, (t, corners)) in halves.iter().enumerate() {
            let t = if hi == 0 {
                *t
            } else {
                match tb {
                    Some(t) => *t,
                    None => continue,
                }
            };
            let v = tri(t);
            // The right-angle corner takes the vertex opposite the longest edge.
            let e = |a: usize, b: usize| (mesh.positions[v[a]] - mesh.positions[v[b]]).length();
            let lens = [e(1, 2), e(2, 0), e(0, 1)];
            let apex = (0..3)
                .max_by(|&a, &b| lens[a].total_cmp(&lens[b]))
                .expect("three");
            let order = [apex, (apex + 1) % 3, (apex + 2) % 3];
            let base_i = positions.len() as u32;
            source.push(t as u32);
            let mut corner_of = [0usize; 3];
            for (slot, &k) in order.iter().enumerate() {
                corner_of[k] = slot;
            }
            for k in 0..3 {
                let uv = corners[corner_of[k]];
                positions.push(mesh.positions[v[k]]);
                normals.push(mesh.normals.get(v[k]).copied().unwrap_or(Vec3::Y));
                uvs.push([
                    ((cx + uv[0]) / fs).clamp(0.0, 1.0),
                    ((cy + uv[1]) / fs).clamp(0.0, 1.0),
                ]);
                indices.push(base_i + k as u32);
            }
        }
    }
    PairAtlas {
        positions,
        normals,
        uvs,
        indices,
        source,
    }
}

/// The result of [`pair_atlas`].
pub struct PairAtlas {
    pub positions: Vec<Vec3>,
    pub normals: Vec<Vec3>,
    pub uvs: Vec<[f32; 2]>,
    pub indices: Vec<u32>,
    pub source: Vec<u32>,
}

/// The most triangles an atlas of `size` gives ~10 texels a cell side.
pub fn max_triangles(size: u32) -> usize {
    (0.0117 * (size as f32).powi(2)) as usize
}

/// Lay the mesh out in an atlas and bake it from `views`.
pub fn bake(mesh: &RawMesh, views: &[TexView], opts: &TextureOptions) -> TexturedMesh {
    bake_impl(mesh, views, opts, None)
}

/// Something in front of the surface being painted that the photos also
/// show: the subject, when painting the surroundings. `per_view[i]` places
/// it (its own space → the painted mesh's space) as it was in view `i` —
/// in a turn-in-place capture the person is turned differently in each.
pub struct Occluder<'a> {
    pub positions: &'a [Vec3],
    pub indices: &'a [u32],
    pub per_view: &'a [Pose],
}

/// Paint the surroundings: like [`bake`], but the subject hides what is
/// behind it in each photo, and colour near the subject's outline (where
/// the photo mixes person and wall) is used only when nothing better saw it.
pub fn bake_surroundings(
    mesh: &RawMesh,
    views: &[TexView],
    opts: &TextureOptions,
    subject: &Occluder,
) -> TexturedMesh {
    bake_impl(mesh, views, opts, Some(subject))
}

/// Make every photo agree on brightness and colour balance before painting.
///
/// A phone's auto-exposure and white balance change as the view changes
/// (sky behind from one side, a dark wall from another); painted as they
/// are, the model would come out patchy. Points of `mesh` that several
/// photos see are compared: each photo gets one gain per channel that best
/// matches the per-point median, twice over. Returns the gains applied.
#[allow(clippy::needless_range_loop)]
pub fn match_exposure(mesh: &RawMesh, views: &mut [TexView]) -> Vec<[f32; 3]> {
    let nv = views.len();
    if nv < 2 || mesh.positions.is_empty() {
        return vec![[1.0; 3]; nv];
    }
    let step = (mesh.positions.len() / 3000).max(1);
    let samples: Vec<(Vec3, Vec3)> = mesh
        .positions
        .iter()
        .zip(&mesh.normals)
        .step_by(step)
        .map(|(p, n)| (*p, *n))
        .collect();
    // Observed colour per (sample, view), from views that see it squarely.
    let obs: Vec<Vec<Option<Vec3>>> = std::thread::scope(|sc| {
        let hs: Vec<_> = views
            .iter()
            .map(|v| {
                let samples = &samples;
                sc.spawn(move || {
                    let zb = depth_buffer(
                        &mesh.positions,
                        &mesh.indices,
                        &v.pose,
                        &v.k,
                        (v.k.width / 2).max(1),
                        (v.k.height / 2).max(1),
                    );
                    let inv = v.pose.inverse();
                    samples
                        .iter()
                        .map(|(p, n)| {
                            let to_cam = (v.pose.position() - *p).normalized();
                            if n.dot(to_cam) < 0.35 {
                                return None;
                            }
                            let pc = inv.apply(*p);
                            if !zb.visible(&v.k, pc, 0.01) || zb.near_silhouette(&v.k, pc, 2) {
                                return None;
                            }
                            let (u, w) = v.k.project(pc)?;
                            Some(v.color.sample(u, w))
                        })
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        hs.into_iter()
            .map(|h| h.join().expect("exposure thread"))
            .collect()
    });
    let mut gains = vec![[1.0f32; 3]; nv];
    for _round in 0..3 {
        // Reference: per sample, the median corrected colour over views.
        let mut refs: Vec<Option<Vec3>> = Vec::with_capacity(samples.len());
        for si in 0..samples.len() {
            let mut cs: Vec<[f32; 3]> = (0..nv)
                .filter_map(|vi| {
                    obs[vi][si]
                        .map(|c| [c.x * gains[vi][0], c.y * gains[vi][1], c.z * gains[vi][2]])
                })
                .collect();
            if cs.len() < 3 {
                refs.push(None);
                continue;
            }
            let mut m = [0.0; 3];
            for ch in 0..3 {
                cs.sort_by(|a, b| a[ch].total_cmp(&b[ch]));
                m[ch] = cs[cs.len() / 2][ch];
            }
            refs.push(Some(Vec3::new(m[0], m[1], m[2])));
        }
        for vi in 0..nv {
            let mut ratios: [Vec<f32>; 3] = [Vec::new(), Vec::new(), Vec::new()];
            for (si, r) in refs.iter().enumerate() {
                if let (Some(r), Some(c)) = (r, obs[vi][si]) {
                    for (ch, (rv, cv)) in
                        [(r.x, c.x), (r.y, c.y), (r.z, c.z)].into_iter().enumerate()
                    {
                        if cv > 0.04 && rv > 0.04 && cv < 0.97 {
                            ratios[ch].push(rv / cv);
                        }
                    }
                }
            }
            for ch in 0..3 {
                if ratios[ch].len() >= 30 {
                    ratios[ch].sort_by(f32::total_cmp);
                    gains[vi][ch] = ratios[ch][ratios[ch].len() / 2].clamp(0.6, 1.6);
                }
            }
        }
        // Keep the overall level where the photos had it.
        for ch in 0..3 {
            let mean_log = gains.iter().map(|g| g[ch].ln()).sum::<f32>() / nv as f32;
            for g in &mut gains {
                g[ch] /= mean_log.exp();
            }
        }
    }
    for (v, g) in views.iter_mut().zip(&gains) {
        if g.iter().all(|x| (x - 1.0).abs() < 0.004) {
            continue;
        }
        for px in v.color.data.as_chunks_mut::<3>().0 {
            for (c, k) in px.iter_mut().zip(g) {
                *c = (*c as f32 * k).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    gains
}

fn bake_impl(
    mesh: &RawMesh,
    views: &[TexView],
    opts: &TextureOptions,
    occluder: Option<&Occluder>,
) -> TexturedMesh {
    let PairAtlas {
        positions,
        normals,
        uvs,
        indices,
        source,
    } = pair_atlas(mesh, opts.atlas_size);

    // Visibility: a depth buffer of the model from every view, at half the
    // photo's resolution (plenty to decide what is hidden).
    let zbufs: Vec<ZBuffer> = views
        .iter()
        .enumerate()
        .map(|(vi, v)| {
            let (w, h) = ((v.k.width / 2).max(1), (v.k.height / 2).max(1));
            match occluder {
                None => depth_buffer(&positions, &indices, &v.pose, &v.k, w, h),
                Some(o) => {
                    let place = o.per_view[vi];
                    let mut all = positions.clone();
                    all.extend(o.positions.iter().map(|p| place.apply(*p)));
                    let base = positions.len() as u32;
                    let mut idx = indices.clone();
                    idx.extend(o.indices.iter().map(|i| i + base));
                    depth_buffer(&all, &idx, &v.pose, &v.k, w, h)
                }
            }
        })
        .collect();
    let occluded = occluder.is_some();
    let inv: Vec<Pose> = views.iter().map(|v| v.pose.inverse()).collect();
    let max_sharp = views.iter().map(|v| v.sharpness).fold(1e-6f32, f32::max);

    let s = opts.atlas_size;
    // Colour (0..1 floats would cost 16 bytes a texel: 268 MB at 4096²).
    let mut acc = vec![[0u8; 4]; (s * s) as usize];
    let tri_count = indices.len() / 3;
    // Bake in parallel over triangle ranges, each thread into its own
    // sparse list of texels, merged afterwards.
    let threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(2)
        .min(8);
    let per = tri_count.div_ceil(threads);
    // Per texel: painted colour, or (alpha 0) the triangle it belongs to.
    let parts: Vec<Vec<(u32, u32, [f32; 4])>> = std::thread::scope(|sc| {
        let mut hs = Vec::new();
        for ti in 0..threads {
            let (positions, normals, uvs, indices, views, zbufs, inv) =
                (&positions, &normals, &uvs, &indices, views, &zbufs, &inv);
            hs.push(sc.spawn(move || {
                let mut out = Vec::new();
                let mut cand: Vec<(f32, Vec3, bool)> = Vec::with_capacity(views.len());
                for t in ti * per..((ti + 1) * per).min(tri_count) {
                    let i = [
                        indices[3 * t] as usize,
                        indices[3 * t + 1] as usize,
                        indices[3 * t + 2] as usize,
                    ];
                    let uv = [uvs[i[0]], uvs[i[1]], uvs[i[2]]];
                    // Pad 0.9 texel: cells sit 2 texels apart, so padding
                    // never reaches into a neighbouring (unrelated) triangle.
                    raster_uv(uv, (s, s), 0.9, |x, y, b| {
                        let p = positions[i[0]] * b[0]
                            + positions[i[1]] * b[1]
                            + positions[i[2]] * b[2];
                        let n =
                            (normals[i[0]] * b[0] + normals[i[1]] * b[1] + normals[i[2]] * b[2])
                                .normalized();
                        cand.clear();
                        for (vi, v) in views.iter().enumerate() {
                            let to_cam = v.pose.position() - p;
                            let dist = to_cam.length();
                            let cos = n.dot(to_cam / dist);
                            if cos < 0.15 {
                                continue;
                            }
                            let pc = inv[vi].apply(p);
                            if !zbufs[vi].visible(&v.k, pc, 0.012) {
                                continue;
                            }
                            let (u, vv) = v.k.project(pc).expect("visible ⇒ in front");
                            let mut wgt =
                                cos.powi(3) * (0.4 + 0.6 * v.sharpness / max_sharp) / (dist * dist);
                            // At the outline the photo mixes in background:
                            // use such a view only when nothing better saw it.
                            let edge = if occluded {
                                zbufs[vi].near_edge(&v.k, pc, 2, 0.08)
                            } else {
                                zbufs[vi].near_silhouette(&v.k, pc, 2)
                            };
                            if edge {
                                wgt *= 1e-4;
                            }
                            cand.push((wgt, v.color.sample(u, vv), edge));
                        }
                        cand.sort_by(|a, b| b.0.total_cmp(&a.0));
                        // Seen only at outlines (or not at all): borrow
                        // colour from the surface around instead.
                        if cand.first().is_none_or(|c| c.2) {
                            out.push((y * s + x, t as u32, [0.0; 4]));
                            return;
                        }
                        let mut c = Vec3::ZERO;
                        let mut wsum = 0.0;
                        for (wgt, col, _) in cand.iter().take(opts.blend) {
                            c += *col * *wgt;
                            wsum += wgt;
                        }
                        let c = c / wsum;
                        out.push((y * s + x, t as u32, [c.x, c.y, c.z, 1.0]));
                    });
                }
                out
            }));
        }
        hs.into_iter()
            .map(|h| h.join().expect("bake thread"))
            .collect()
    });
    // Mean painted colour per triangle; triangles no photo saw (the
    // underside of a bench, a crevice) take the colour of the nearest
    // painted triangle *on the surface* — never of an atlas neighbour,
    // which in a pair atlas is an unrelated piece of the model.
    let nt_out = indices.len() / 3;
    let mut tri_sum = vec![[0.0f32; 4]; nt_out];
    let mut holes: Vec<(u32, u32)> = Vec::new();
    for part in &parts {
        for &(i, t, c) in part {
            if c[3] > 0.0 {
                let a = &mut acc[i as usize];
                if a[3] == 0 {
                    *a = to8(c);
                }
                let ts = &mut tri_sum[t as usize];
                ts[0] += c[0];
                ts[1] += c[1];
                ts[2] += c[2];
                ts[3] += 1.0;
            } else {
                holes.push((i, t));
            }
        }
    }
    let tri_color = spread_colors(mesh, &source, &tri_sum);
    for (i, t) in holes {
        let a = &mut acc[i as usize];
        if a[3] == 0 {
            let c = tri_color[t as usize];
            *a = to8([c.x, c.y, c.z, 1.0]);
        }
    }
    let atlas = finish_atlas(acc, s);
    TexturedMesh {
        positions: positions.iter().map(|p| p.to_array()).collect(),
        normals: normals.iter().map(|n| n.to_array()).collect(),
        uvs,
        indices,
        atlas,
    }
}

/// Per output triangle: its painted mean, or the colour spread from the
/// nearest painted triangle across shared vertices of the source mesh.
fn spread_colors(mesh: &RawMesh, source: &[u32], tri_sum: &[[f32; 4]]) -> Vec<Vec3> {
    let n_src = mesh.triangle_count();
    let mut src_color: Vec<Option<Vec3>> = vec![None; n_src];
    let mut src_acc = vec![[0.0f32; 4]; n_src];
    for (t, ts) in tri_sum.iter().enumerate() {
        let a = &mut src_acc[source[t] as usize];
        for k in 0..4 {
            a[k] += ts[k];
        }
    }
    for (t, a) in src_acc.iter().enumerate() {
        if a[3] > 0.0 {
            src_color[t] = Some(Vec3::new(a[0], a[1], a[2]) / a[3]);
        }
    }
    // Vertex → triangles, then breadth-first from every painted triangle.
    let mut by_vertex: Vec<Vec<u32>> = vec![Vec::new(); mesh.positions.len()];
    for t in 0..n_src {
        for k in 0..3 {
            by_vertex[mesh.indices[3 * t + k] as usize].push(t as u32);
        }
    }
    let mut queue: std::collections::VecDeque<usize> =
        (0..n_src).filter(|t| src_color[*t].is_some()).collect();
    while let Some(t) = queue.pop_front() {
        let c = src_color[t];
        for k in 0..3 {
            for &nb in &by_vertex[mesh.indices[3 * t + k] as usize] {
                if src_color[nb as usize].is_none() {
                    src_color[nb as usize] = c;
                    queue.push_back(nb as usize);
                }
            }
        }
    }
    source
        .iter()
        .map(|&t| src_color[t as usize].unwrap_or(Vec3::splat(0.5)))
        .collect()
}

fn to8(c: [f32; 4]) -> [u8; 4] {
    let f = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
    [f(c[0]), f(c[1]), f(c[2]), 255]
}

/// Grow painted texels outward two texels (bilinear filtering at a cell's
/// edge reads one beyond it) and drop the painted flag.
#[allow(clippy::manual_checked_ops)]
fn finish_atlas(mut acc: Vec<[u8; 4]>, s: u32) -> RgbImage {
    let n = s as i64;
    for _ in 0..2 {
        let mut grow = Vec::new();
        for y in 0..n {
            for x in 0..n {
                let i = (y * n + x) as usize;
                if acc[i][3] != 0 {
                    continue;
                }
                let mut c = [0u32; 3];
                let mut k = 0u32;
                for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                    let (nx, ny) = (x + dx, y + dy);
                    if nx < 0 || ny < 0 || nx >= n || ny >= n {
                        continue;
                    }
                    let q = acc[(ny * n + nx) as usize];
                    if q[3] != 0 {
                        c[0] += q[0] as u32;
                        c[1] += q[1] as u32;
                        c[2] += q[2] as u32;
                        k += 1;
                    }
                }
                if k > 0 {
                    grow.push((
                        i,
                        [(c[0] / k) as u8, (c[1] / k) as u8, (c[2] / k) as u8, 255],
                    ));
                }
            }
        }
        for (i, c) in grow {
            acc[i] = c;
        }
    }
    let mut img = RgbImage::new(s, s);
    for (px, a) in img.data.as_chunks_mut::<3>().0.iter_mut().zip(&acc) {
        px.copy_from_slice(&a[..3]);
    }
    img
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::volume::Volume;

    fn sphere_mesh() -> RawMesh {
        // ~4k triangles: cells of ~10 texels in a 512 atlas.
        let mut vol = Volume::new(Vec3::splat(-0.3), Vec3::splat(0.3), 0.02, 0.06);
        for i in 0..vol.len() {
            let (x, y, z) = (
                i % vol.dims[0],
                (i / vol.dims[0]) % vol.dims[1],
                i / (vol.dims[0] * vol.dims[1]),
            );
            let p = vol.center(x, y, z);
            vol.tsdf[i] = ((p.length() - 0.2) / 0.06).clamp(-1.0, 1.0);
            vol.weight[i] = 1.0;
        }
        crate::mesh::surface_nets(&vol)
    }

    #[test]
    fn the_pair_atlas_uses_the_whole_square_without_overlap() {
        let m = sphere_mesh();
        let PairAtlas {
            uvs, indices: idx, ..
        } = pair_atlas(&m, 512);
        assert_eq!(idx.len(), m.indices.len());
        let (mut lo, mut hi) = ([1.0f32; 2], [0.0f32; 2]);
        for uv in &uvs {
            for k in 0..2 {
                lo[k] = lo[k].min(uv[k]);
                hi[k] = hi[k].max(uv[k]);
            }
        }
        assert!(hi[0] > 0.9 && hi[1] > 0.7, "uses the atlas: {lo:?}..{hi:?}");
        // No texel is claimed by two triangles.
        let mut owner = vec![u32::MAX; 512 * 512];
        for (t, tri) in idx.as_chunks::<3>().0.iter().enumerate() {
            let uv = [
                uvs[tri[0] as usize],
                uvs[tri[1] as usize],
                uvs[tri[2] as usize],
            ];
            crate::raster::raster_uv(uv, (512, 512), 0.0, |x, y, _| {
                let o = &mut owner[(y * 512 + x) as usize];
                assert!(*o == u32::MAX || *o == t as u32, "texel ({x},{y}) shared");
                *o = t as u32;
            });
        }
    }

    #[test]
    fn baking_paints_what_the_cameras_saw() {
        // A sphere, red on its +x half and blue on its −x half, photographed
        // from around: the atlas must carry red where x > 0.
        let mesh = sphere_mesh();
        let k = Intrinsics::from_hfov(96, 96, 0.8);
        let mut views = Vec::new();
        for i in 0..8 {
            let a = i as f32 / 8.0 * std::f32::consts::TAU;
            let pose = Pose::look_at(Vec3::new(a.sin(), 0.25, a.cos()), Vec3::ZERO, Vec3::Y);
            let mut img = RgbImage::new(96, 96);
            for y in 0..96 {
                for x in 0..96 {
                    let rc = k.ray(x as f32 + 0.5, y as f32 + 0.5);
                    let d = pose.rotate(rc);
                    let o = pose.position();
                    let b = o.dot(d);
                    let disc = b * b - (o.dot(o) - 0.04);
                    let c = if disc >= 0.0 {
                        let p = o + d * (-b - disc.sqrt());
                        if p.x > 0.0 {
                            [220, 30, 30]
                        } else {
                            [30, 30, 220]
                        }
                    } else {
                        [0, 200, 0]
                    };
                    img.set(x, y, c);
                }
            }
            views.push(TexView {
                color: img,
                k,
                pose,
                sharpness: 1.0,
            });
        }
        let tm = bake(
            &mesh,
            &views,
            &TextureOptions {
                atlas_size: 512,
                blend: 3,
            },
        );
        tm.validate().unwrap();
        let mut right = 0;
        let mut wrong = 0;
        for (t, tri) in tm.indices.as_chunks::<3>().0.iter().enumerate() {
            let c: Vec3 = tri
                .iter()
                .map(|&v| Vec3::from_array(tm.positions[v as usize]))
                .fold(Vec3::ZERO, |a, b| a + b)
                / 3.0;
            if c.x.abs() < 0.03 || c.y < -0.12 {
                continue; // the seam between colours, and the unseen underside
            }
            let uv: [f32; 2] = [0, 1, 2].iter().fold([0.0; 2], |a, &j| {
                let q = tm.uvs[tri[j] as usize];
                [a[0] + q[0] / 3.0, a[1] + q[1] / 3.0]
            });
            let px = tm.atlas.sample(uv[0] * 512.0, uv[1] * 512.0);
            let is_red = px.x > px.z;
            if is_red == (c.x > 0.0) && px.y < 0.3 {
                right += 1
            } else {
                wrong += 1
            }
            let _ = t;
        }
        assert!(right > 20 * wrong.max(1), "{right} right, {wrong} wrong");
        // And the unseen underside took colours from the surface around it,
        // not green from the background or a stray cell.
        for tri in tm.indices.as_chunks::<3>().0 {
            let c: Vec3 = tri
                .iter()
                .map(|&v| Vec3::from_array(tm.positions[v as usize]))
                .fold(Vec3::ZERO, |a, b| a + b)
                / 3.0;
            if c.y < -0.17 {
                let q: [f32; 2] = [0, 1, 2].iter().fold([0.0; 2], |a, &j| {
                    let u = tm.uvs[tri[j] as usize];
                    [a[0] + u[0] / 3.0, a[1] + u[1] / 3.0]
                });
                let px = tm.atlas.sample(q[0] * 512.0, q[1] * 512.0);
                assert!(px.y < 0.3, "underside is red or blue, not {px:?}");
            }
        }
    }
}
