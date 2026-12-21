//! Texture painting — Blender's Texture Paint and Substance Painter's
//! basics: paint a mesh in 3D and have the paint land in its UV texture.
//!
//! A [`Painter`] rasterises every triangle of an unwrapped mesh into UV
//! space once, remembering for each covered texel its triangle, barycentric
//! coordinates, 3D position and normal. After that, every operation is a
//! question asked per texel:
//!
//! * [`Painter::dab`] / [`Painter::stroke`] — a round 3D brush: texels whose
//!   *surface* point lies within the radius take the colour, shaped by a
//!   [`Falloff`]. Because distance is measured on the surface, a stroke
//!   crosses UV seams with no visible break;
//! * [`Painter::fill`] — a procedural fill: a function of position and
//!   normal (gradients, masks by region, [`fbm`] grime) decides each texel;
//! * [`Painter::bake_vertex`] — interpolate per-vertex values (a cavity map
//!   from [`cavity`], skin weights for debugging) into the texture.
//!
//! [`Texture::dilate`] then bleeds the painted texels a few pixels past each
//! chart's border, so mipmaps and bilinear filtering never pull in the
//! empty background at a seam.
//!
//! Colours are stored as sRGB-encoded floats (what an image file holds and
//! what glTF's `baseColorTexture` expects), and blending happens in that
//! space, like every paint application.
//!
//! UV convention is glTF's: `(0, 0)` is the image's top-left texel.

use crate::geom::{
    add, dist, dot, len, norm, scale, sub, vertex_neighbors, vertex_normals, weld, Bvh, V3,
};
use crate::sculpt::Falloff;
use crate::Mesh;

/// An RGBA image of sRGB-encoded floats in `0..=1`.
#[derive(Debug, Clone, PartialEq)]
pub struct Texture {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<[f32; 4]>,
}

impl Texture {
    /// A texture filled with `color`.
    #[must_use]
    pub fn new(width: u32, height: u32, color: [f32; 4]) -> Self {
        Self {
            width,
            height,
            pixels: vec![color; width as usize * height as usize],
        }
    }

    /// 8-bit RGBA, row-major from the top — ready for a PNG encoder.
    #[must_use]
    pub fn to_rgba8(&self) -> Vec<u8> {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        self.pixels
            .iter()
            .flat_map(|p| p.map(|c| (c.clamp(0.0, 1.0) * 255.0 + 0.5) as u8))
            .collect()
    }

    /// Grow covered texels into uncovered ones by `iterations` pixels
    /// (each uncovered texel takes the average of its covered neighbours).
    pub fn dilate(&mut self, covered: &[bool], iterations: usize) {
        let (w, h) = (self.width as usize, self.height as usize);
        let mut cov = covered.to_vec();
        for _ in 0..iterations {
            let mut next = cov.clone();
            let mut px = self.pixels.clone();
            for y in 0..h {
                for x in 0..w {
                    let i = y * w + x;
                    if cov[i] {
                        continue;
                    }
                    let mut acc = [0.0f32; 4];
                    let mut n = 0.0;
                    for (dx, dy) in [
                        (-1i64, 0i64),
                        (1, 0),
                        (0, -1),
                        (0, 1),
                        (-1, -1),
                        (1, 1),
                        (-1, 1),
                        (1, -1),
                    ] {
                        #[allow(clippy::cast_possible_wrap)]
                        let (nx, ny) = (x as i64 + dx, y as i64 + dy);
                        #[allow(clippy::cast_possible_wrap)]
                        if nx < 0 || ny < 0 || nx >= w as i64 || ny >= h as i64 {
                            continue;
                        }
                        #[allow(clippy::cast_sign_loss, clippy::cast_possible_truncation)]
                        let j = ny as usize * w + nx as usize;
                        if cov[j] {
                            #[expect(
                                clippy::needless_range_loop,
                                reason = "four channels of a texel added into four accumulators"
                            )]
                            for k in 0..4 {
                                acc[k] += self.pixels[j][k];
                            }
                            n += 1.0;
                        }
                    }
                    if n > 0.0 {
                        px[i] = acc.map(|v| v / n);
                        next[i] = true;
                    }
                }
            }
            self.pixels = px;
            cov = next;
        }
    }
}

/// "Over" blend of `src` onto `dst` with coverage `alpha` (also scaled by
/// `src`'s own alpha).
#[must_use]
pub fn blend(dst: [f32; 4], src: [f32; 4], alpha: f32) -> [f32; 4] {
    let a = (alpha * src[3]).clamp(0.0, 1.0);
    [
        dst[0] + (src[0] - dst[0]) * a,
        dst[1] + (src[1] - dst[1]) * a,
        dst[2] + (src[2] - dst[2]) * a,
        dst[3] + (1.0 - dst[3]) * a,
    ]
}

/// One covered texel.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Texel {
    /// Index into [`Texture::pixels`].
    pub index: u32,
    /// The triangle it lies in.
    pub triangle: u32,
    pub bary: [f32; 3],
    pub position: [f32; 3],
    pub normal: [f32; 3],
}

/// The texel ↔ surface map of an unwrapped mesh at one texture size.
#[derive(Debug, Clone)]
pub struct Painter {
    pub width: u32,
    pub height: u32,
    /// Every covered texel, grouped by triangle.
    pub texels: Vec<Texel>,
    /// Per texel: covered by some triangle.
    pub covered: Vec<bool>,
    /// Per triangle: its range in `texels`, and a bounding sphere.
    tri_range: Vec<(u32, u32)>,
    tri_sphere: Vec<(V3, f32)>,
    vertex_count: usize,
    indices: Vec<u32>,
}

impl Painter {
    /// Rasterise `mesh` (which must have UVs) at `width × height`.
    ///
    /// # Panics
    /// If the mesh has no UVs.
    #[must_use]
    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss
    )]
    pub fn new(mesh: &Mesh, width: u32, height: u32) -> Self {
        assert!(mesh.has_uvs(), "texture painting needs an unwrapped mesh");
        let normals = if mesh.has_normals() {
            mesh.normals.clone()
        } else {
            vertex_normals(&mesh.positions, &mesh.indices)
        };
        let (wf, hf) = (width as f32, height as f32);
        let mut texels = Vec::new();
        let mut covered = vec![false; width as usize * height as usize];
        let nt = mesh.triangles();
        let mut tri_range = Vec::with_capacity(nt);
        let mut tri_sphere = Vec::with_capacity(nt);
        for t in 0..nt {
            let vi = [0, 1, 2].map(|k| mesh.indices[3 * t + k] as usize);
            let p = vi.map(|i| mesh.positions[i]);
            let c = scale(add(add(p[0], p[1]), p[2]), 1.0 / 3.0);
            let r = dist(c, p[0]).max(dist(c, p[1])).max(dist(c, p[2]));
            tri_sphere.push((c, r));
            let q = vi.map(|i| [mesh.uvs[i][0] * wf, mesh.uvs[i][1] * hf]);
            let start = texels.len() as u32;
            let area = (q[1][0] - q[0][0]) * (q[2][1] - q[0][1])
                - (q[2][0] - q[0][0]) * (q[1][1] - q[0][1]);
            if area.abs() > 1e-12 {
                let lo = [
                    q[0][0].min(q[1][0]).min(q[2][0]),
                    q[0][1].min(q[1][1]).min(q[2][1]),
                ];
                let hi = [
                    q[0][0].max(q[1][0]).max(q[2][0]),
                    q[0][1].max(q[1][1]).max(q[2][1]),
                ];
                let x0 = lo[0].floor().max(0.0) as u32;
                let y0 = lo[1].floor().max(0.0) as u32;
                let x1 = (hi[0].ceil() as u32).min(width);
                let y1 = (hi[1].ceil() as u32).min(height);
                for y in y0..y1 {
                    for x in x0..x1 {
                        let s = [x as f32 + 0.5, y as f32 + 0.5];
                        let e = |a: [f32; 2], b: [f32; 2]| {
                            (b[0] - a[0]) * (s[1] - a[1]) - (s[0] - a[0]) * (b[1] - a[1])
                        };
                        let b0 = e(q[1], q[2]) / area;
                        let b1 = e(q[2], q[0]) / area;
                        let b2 = 1.0 - b0 - b1;
                        let tol = -1e-4;
                        if b0 < tol || b1 < tol || b2 < tol {
                            continue;
                        }
                        let idx = y * width + x;
                        if covered[idx as usize] {
                            continue;
                        }
                        covered[idx as usize] = true;
                        let pos = add(add(scale(p[0], b0), scale(p[1], b1)), scale(p[2], b2));
                        let nrm = norm(add(
                            add(scale(normals[vi[0]], b0), scale(normals[vi[1]], b1)),
                            scale(normals[vi[2]], b2),
                        ));
                        texels.push(Texel {
                            index: idx,
                            triangle: t as u32,
                            bary: [b0, b1, b2],
                            position: pos,
                            normal: nrm,
                        });
                    }
                }
            }
            tri_range.push((start, texels.len() as u32));
        }
        // Conservative pass: a triangle thinner than a texel (a sliver at a
        // chart's edge) may own no texel centre at all, and would then show
        // whatever colour dilation drags in from a neighbouring chart. Give
        // every still-uncovered texel within ~¾ texel of a triangle to that
        // triangle, at the nearest point inside it. Texels added here are
        // appended after the exact ones, so per-triangle ranges are kept in
        // a second table.
        let mut extra: Vec<Vec<Texel>> = vec![Vec::new(); nt];
        #[expect(
            clippy::needless_range_loop,
            reason = "triangle `t` indexes the mesh's indices and its own extra-texel row"
        )]
        for t in 0..nt {
            let vi = [0, 1, 2].map(|k| mesh.indices[3 * t + k] as usize);
            let p = vi.map(|i| mesh.positions[i]);
            let q = vi.map(|i| [mesh.uvs[i][0] * wf, mesh.uvs[i][1] * hf]);
            let uv_area = (q[1][0] - q[0][0]) * (q[2][1] - q[0][1])
                - (q[2][0] - q[0][0]) * (q[1][1] - q[0][1]);
            if uv_area.abs() <= 1e-12 {
                continue;
            }
            let lo = [
                q[0][0].min(q[1][0]).min(q[2][0]) - 1.0,
                q[0][1].min(q[1][1]).min(q[2][1]) - 1.0,
            ];
            let hi = [
                q[0][0].max(q[1][0]).max(q[2][0]) + 1.0,
                q[0][1].max(q[1][1]).max(q[2][1]) + 1.0,
            ];
            let x0 = lo[0].floor().max(0.0) as u32;
            let y0 = lo[1].floor().max(0.0) as u32;
            let x1 = (hi[0].ceil().max(0.0) as u32).min(width);
            let y1 = (hi[1].ceil().max(0.0) as u32).min(height);
            for y in y0..y1 {
                for x in x0..x1 {
                    let idx = y * width + x;
                    if covered[idx as usize] {
                        continue;
                    }
                    let c = [x as f32 + 0.5, y as f32 + 0.5];
                    // Nearest point of the UV triangle to the texel centre.
                    let (near, bc) = crate::geom::closest_on_triangle(
                        [c[0], c[1], 0.0],
                        [q[0][0], q[0][1], 0.0],
                        [q[1][0], q[1][1], 0.0],
                        [q[2][0], q[2][1], 0.0],
                    );
                    if !bc.iter().all(|v| v.is_finite())
                        || (near[0] - c[0]).hypot(near[1] - c[1]) > 0.75
                    {
                        continue;
                    }
                    covered[idx as usize] = true;
                    let pos = add(
                        add(scale(p[0], bc[0]), scale(p[1], bc[1])),
                        scale(p[2], bc[2]),
                    );
                    let nrm = norm(add(
                        add(scale(normals[vi[0]], bc[0]), scale(normals[vi[1]], bc[1])),
                        scale(normals[vi[2]], bc[2]),
                    ));
                    extra[t].push(Texel {
                        index: idx,
                        triangle: t as u32,
                        bary: bc,
                        position: pos,
                        normal: nrm,
                    });
                }
            }
        }
        // Rebuild with each triangle's exact and conservative texels together.
        if extra.iter().any(|e| !e.is_empty()) {
            let mut merged =
                Vec::with_capacity(texels.len() + extra.iter().map(Vec::len).sum::<usize>());
            for t in 0..nt {
                let (s0, e0) = tri_range[t];
                let start = merged.len() as u32;
                merged.extend_from_slice(&texels[s0 as usize..e0 as usize]);
                merged.append(&mut extra[t]);
                tri_range[t] = (start, merged.len() as u32);
            }
            texels = merged;
        }
        Self {
            width,
            height,
            texels,
            covered,
            tri_range,
            tri_sphere,
            vertex_count: mesh.positions.len(),
            indices: mesh.indices.clone(),
        }
    }

    /// Fraction of the texture covered by the mesh.
    #[must_use]
    pub fn coverage(&self) -> f32 {
        #[allow(clippy::cast_precision_loss)]
        let c = self.texels.len() as f32 / self.covered.len().max(1) as f32;
        c
    }

    /// Set every covered texel from `f(position, normal)`; `None` leaves it.
    /// The returned colour is blended with its own alpha.
    pub fn fill(&self, tex: &mut Texture, f: impl Fn([f32; 3], [f32; 3]) -> Option<[f32; 4]>) {
        for t in &self.texels {
            if let Some(c) = f(t.position, t.normal) {
                let px = &mut tex.pixels[t.index as usize];
                *px = blend(*px, c, 1.0);
            }
        }
    }

    /// One round dab of `color` at `center`. Texels facing away from the
    /// dab (normal against `facing`, when given) are skipped, so a dab on
    /// the front of a sleeve does not bleed through to the back.
    #[expect(
        clippy::too_many_arguments,
        reason = "a dab is these eight things; a struct for them would be one more \
                  name at 22 call sites for no gain in safety"
    )]
    pub fn dab(
        &self,
        tex: &mut Texture,
        center: [f32; 3],
        radius: f32,
        color: [f32; 4],
        strength: f32,
        falloff: Falloff,
        facing: Option<[f32; 3]>,
    ) {
        for (t, &(c, r)) in self.tri_sphere.iter().enumerate() {
            if dist(c, center) > r + radius {
                continue;
            }
            let (s, e) = self.tri_range[t];
            for tx in &self.texels[s as usize..e as usize] {
                let d = dist(tx.position, center);
                if d >= radius {
                    continue;
                }
                if facing.is_some_and(|f| dot(f, tx.normal) < 0.0) {
                    continue;
                }
                let a = falloff.weight(d / radius) * strength;
                let px = &mut tex.pixels[tx.index as usize];
                *px = blend(*px, color, a);
            }
        }
    }

    /// Dabs along a 3D polyline, `spacing × radius` apart.
    #[allow(clippy::too_many_arguments)]
    pub fn stroke(
        &self,
        tex: &mut Texture,
        points: &[[f32; 3]],
        radius: f32,
        color: [f32; 4],
        strength: f32,
        falloff: Falloff,
        spacing: f32,
    ) {
        let step = (radius * spacing).max(1e-6);
        for w in points.windows(2) {
            let seg = sub(w[1], w[0]);
            let l = len(seg);
            let n = (l / step).ceil().max(1.0);
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            for i in 0..n as usize {
                #[allow(clippy::cast_precision_loss)]
                let p = add(w[0], scale(seg, i as f32 / n));
                self.dab(tex, p, radius, color, strength, falloff, None);
            }
        }
        if let Some(&last) = points.last() {
            self.dab(tex, last, radius, color, strength, falloff, None);
        }
    }

    /// Interpolate one value per mesh vertex into the texture through
    /// `f(value) -> colour` (blended by the colour's alpha).
    ///
    /// # Panics
    /// If `values` does not have one entry per vertex.
    pub fn bake_vertex<T: Copy>(
        &self,
        tex: &mut Texture,
        values: &[T],
        mix: impl Fn([T; 3], [f32; 3]) -> Option<[f32; 4]>,
    ) {
        assert_eq!(values.len(), self.vertex_count, "one value per vertex");
        for tx in &self.texels {
            let t = tx.triangle as usize;
            let v = [0, 1, 2].map(|k| values[self.indices[3 * t + k] as usize]);
            if let Some(c) = mix(v, tx.bary) {
                let px = &mut tex.pixels[tx.index as usize];
                *px = blend(*px, c, 1.0);
            }
        }
    }
}

impl Painter {
    /// Bake per-vertex values of a *different*, usually denser mesh — the
    /// sculpt a game mesh was decimated from — into this mesh's texture:
    /// each texel looks up the nearest point of `high` (within
    /// `max_distance`) and interpolates `values` there. This is how sculpted
    /// detail lost to decimation comes back as paint (cavity, colour IDs).
    ///
    /// # Panics
    /// If `values` does not have one entry per vertex of `high`.
    pub fn bake_from<T: Copy>(
        &self,
        tex: &mut Texture,
        high: &Mesh,
        values: &[T],
        max_distance: f32,
        mix: impl Fn([T; 3], [f32; 3]) -> Option<[f32; 4]>,
    ) {
        assert_eq!(
            values.len(),
            high.positions.len(),
            "one value per high-res vertex"
        );
        let bvh = Bvh::new(&high.positions, &high.indices);
        for tx in &self.texels {
            if let Some((_, t, b, _)) = bvh.nearest(tx.position, max_distance) {
                let v = [0, 1, 2].map(|k| values[high.indices[3 * t + k] as usize]);
                if let Some(c) = mix(v, b) {
                    let px = &mut tex.pixels[tx.index as usize];
                    *px = blend(*px, c, 1.0);
                }
            }
        }
    }
}

/// Per-vertex concavity in `-1..=1`: positive in creases and hollows,
/// negative on ridges — the "cavity" map that darkens folds. `radius_steps`
/// smoothing passes widen it.
#[must_use]
pub fn cavity(mesh: &Mesh, smoothing: usize) -> Vec<f32> {
    let w = weld(mesh, 0.0);
    let n = w.positions.len();
    let nb = vertex_neighbors(n, &w.indices);
    let nrm = vertex_normals(&w.positions, &w.indices);
    let mut c: Vec<f32> = (0..n)
        .map(|i| {
            if nb[i].is_empty() {
                return 0.0;
            }
            let mut avg = [0.0; 3];
            let mut el = 0.0;
            for &j in &nb[i] {
                avg = add(avg, w.positions[j as usize]);
                el += dist(w.positions[j as usize], w.positions[i]);
            }
            #[allow(clippy::cast_precision_loss)]
            let k = nb[i].len() as f32;
            let lap = sub(scale(avg, 1.0 / k), w.positions[i]);
            (dot(lap, nrm[i]) / (el / k).max(1e-9)).clamp(-1.0, 1.0)
        })
        .collect();
    for _ in 0..smoothing {
        c = (0..n)
            .map(|i| {
                let s: f32 = nb[i].iter().map(|&j| c[j as usize]).sum();
                #[allow(clippy::cast_precision_loss)]
                let k = nb[i].len().max(1) as f32;
                0.5 * c[i] + 0.5 * s / k
            })
            .collect();
    }
    w.remap.iter().map(|&i| c[i as usize]).collect()
}

/// Smooth 3D value noise in `0..1`, `octaves` of fractal sum — grime,
/// mottling, fabric variation.
#[must_use]
pub fn fbm(p: [f32; 3], octaves: u32, seed: u32) -> f32 {
    fn hash(x: i32, y: i32, z: i32, seed: u32) -> f32 {
        #[allow(clippy::cast_sign_loss)]
        let mut h = (x as u32).wrapping_mul(0x8da6_b343)
            ^ (y as u32).wrapping_mul(0xd816_3841)
            ^ (z as u32).wrapping_mul(0xcb1a_b31f)
            ^ seed.wrapping_mul(0x9e37_79b9);
        h ^= h >> 13;
        h = h.wrapping_mul(0x5bd1_e995);
        h ^= h >> 15;
        #[allow(clippy::cast_precision_loss)]
        let r = (h & 0x00ff_ffff) as f32 / 16_777_215.0;
        r
    }
    fn value(p: [f32; 3], seed: u32) -> f32 {
        #[allow(clippy::cast_possible_truncation)]
        let i = p.map(|v| v.floor() as i32);
        #[allow(clippy::cast_precision_loss)]
        let f: Vec<f32> = (0..3).map(|k| p[k] - i[k] as f32).collect();
        let s: Vec<f32> = f.iter().map(|t| t * t * (3.0 - 2.0 * t)).collect();
        let mut acc = 0.0;
        for dz in 0..2 {
            for dy in 0..2 {
                for dx in 0..2 {
                    #[allow(clippy::cast_precision_loss)]
                    let w = (if dx == 1 { s[0] } else { 1.0 - s[0] })
                        * (if dy == 1 { s[1] } else { 1.0 - s[1] })
                        * (if dz == 1 { s[2] } else { 1.0 - s[2] });
                    acc += w * hash(i[0] + dx, i[1] + dy, i[2] + dz, seed);
                }
            }
        }
        acc
    }
    let mut sum = 0.0;
    let mut amp = 0.5;
    let mut norm_ = 0.0;
    let mut q = p;
    for o in 0..octaves.max(1) {
        sum += amp * value(q, seed.wrapping_add(o));
        norm_ += amp;
        amp *= 0.5;
        q = scale(q, 2.03);
    }
    sum / norm_
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::implicit::{polygonize, Sdf};
    use crate::uv::{unwrap, UnwrapOptions};

    fn unwrapped_sphere() -> Mesh {
        let m = polygonize(
            &Sdf::Sphere {
                center: [0.0; 3],
                radius: 1.0,
            },
            [-1.2; 3],
            [1.2; 3],
            24,
            0.0,
            false,
        );
        unwrap(&m, &UnwrapOptions::default()).mesh
    }

    #[test]
    fn dab_paints_only_near_its_centre_across_seams() {
        let m = unwrapped_sphere();
        let p = Painter::new(&m, 256, 256);
        assert!(p.coverage() > 0.3, "coverage {}", p.coverage());
        let mut t = Texture::new(256, 256, [0.0, 0.0, 0.0, 1.0]);
        p.dab(
            &mut t,
            [0.0, 0.0, 1.0],
            0.3,
            [1.0, 0.0, 0.0, 1.0],
            1.0,
            Falloff::Constant,
            None,
        );
        let mut inside = 0;
        for tx in &p.texels {
            let red = t.pixels[tx.index as usize][0] > 0.5;
            let near = dist(tx.position, [0.0, 0.0, 1.0]) < 0.3;
            assert_eq!(red, near, "texel at {:?}", tx.position);
            if red {
                inside += 1;
            }
        }
        assert!(inside > 50);
    }

    #[test]
    fn sliver_triangles_still_get_their_own_texels() {
        // A triangle far thinner than a texel, between two big ones painted
        // differently: it must own texels of its own colour.
        let m = Mesh {
            positions: vec![
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
                [0.0, 2.0, 0.0],
                [1.0, 2.0, 0.0],
                [0.5, 1.0, 1.0],
            ],
            normals: vec![[0.0, 0.0, 1.0]; 6],
            uvs: vec![
                [0.1, 0.1],
                [0.9, 0.1],
                [0.1, 0.5],
                [0.1, 0.9],
                [0.9, 0.9],
                [0.1, 0.502],
            ],
            indices: vec![0, 1, 2, 3, 5, 4, 2, 1, 5],
        };
        let p = Painter::new(&m, 64, 64);
        let sliver = p.texels.iter().filter(|t| t.triangle == 2).count();
        assert!(sliver > 0, "the sliver owns texels");
        let mut t = Texture::new(64, 64, [0.0; 4]);
        p.fill(&mut t, |pos, _| {
            Some(if pos[2] > 0.2 {
                [1.0, 0.0, 0.0, 1.0]
            } else {
                [0.0, 0.0, 1.0, 1.0]
            })
        });
        let reds = p
            .texels
            .iter()
            .filter(|x| x.triangle == 2 && t.pixels[x.index as usize][0] > 0.5)
            .count();
        assert!(reds > 0);
    }

    #[test]
    fn fill_bake_and_dilate() {
        let m = unwrapped_sphere();
        let p = Painter::new(&m, 128, 128);
        let mut t = Texture::new(128, 128, [0.0, 0.0, 0.0, 0.0]);
        p.fill(&mut t, |pos, _| {
            Some(if pos[1] > 0.0 {
                [1.0, 1.0, 1.0, 1.0]
            } else {
                [0.0, 0.0, 1.0, 1.0]
            })
        });
        for tx in &p.texels {
            let c = t.pixels[tx.index as usize];
            assert_eq!(c[0] > 0.5, tx.position[1] > 0.0);
        }
        let heights: Vec<f32> = m.positions.iter().map(|p| p[1]).collect();
        let mut b = Texture::new(128, 128, [0.0; 4]);
        p.bake_vertex(&mut b, &heights, |v, w| {
            let h = v[0] * w[0] + v[1] * w[1] + v[2] * w[2];
            Some([h * 0.5 + 0.5, 0.0, 0.0, 1.0])
        });
        for tx in &p.texels {
            let want = tx.position[1] * 0.5 + 0.5;
            let got = b.pixels[tx.index as usize][0];
            assert!(
                (got - want).abs() < 0.02,
                "texel {} tri {} bary {:?} want {want} got {got}",
                tx.index,
                tx.triangle,
                tx.bary
            );
        }
        let before = p.covered.iter().filter(|c| **c).count();
        let mut cov = p.covered.clone();
        t.dilate(&p.covered, 3);
        // Dilation fills texels next to charts.
        let filled = t.pixels.iter().filter(|c| c[3] > 0.0).count();
        assert!(filled > before);
        cov.iter_mut().for_each(|c| *c = true);
        assert_eq!(t.to_rgba8().len(), 128 * 128 * 4);
    }

    #[test]
    fn cavity_finds_creases() {
        let mut s = crate::sculpt::SculptMesh::new(&polygonize(
            &Sdf::Sphere {
                center: [0.0; 3],
                radius: 1.0,
            },
            [-1.2; 3],
            [1.2; 3],
            32,
            0.0,
            false,
        ));
        let b = crate::sculpt::Brush::new(crate::sculpt::BrushKind::Crease, 0.15, 1.0).inverted();
        for _ in 0..4 {
            s.stroke(&b, &[[-0.6, 0.0, 0.8], [0.6, 0.0, 0.8]]);
        }
        let m = s.to_mesh();
        let c = cavity(&m, 1);
        let at = |q: [f32; 3]| {
            let i = (0..m.positions.len())
                .min_by(|a, b| dist(m.positions[*a], q).total_cmp(&dist(m.positions[*b], q)))
                .unwrap_or(0);
            c[i]
        };
        // The groove's floor: the innermost vertex across the stroke's middle.
        let floor = (0..m.positions.len())
            .filter(|&i| {
                let q = m.positions[i];
                q[0].abs() < 0.2 && q[1].abs() < 0.12 && q[2] > 0.5
            })
            .min_by(|a, b| len(m.positions[*a]).total_cmp(&len(m.positions[*b])))
            .expect("vertices under the stroke");
        assert!(len(m.positions[floor]) < 0.97, "a groove was carved");
        assert!(
            c[floor] > at([0.0, 0.7, 0.7]) + 0.05,
            "{} vs {}",
            c[floor],
            at([0.0, 0.7, 0.7])
        );
        let v = fbm([0.3, 1.2, -4.0], 4, 7);
        assert!((0.0..=1.0).contains(&v));
    }
}
