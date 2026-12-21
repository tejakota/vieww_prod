//! Sculpting — Blender's Sculpt Mode and ZBrush's standard brushes over a
//! [`Mesh`], driven from code or from a viewport.
//!
//! # The model
//!
//! A [`SculptMesh`] is the welded surface of a mesh (one vertex per
//! position, see [`crate::geom::weld`]) plus a per-vertex **mask**. Brushes
//! move welded vertices; [`SculptMesh::to_mesh`] writes the result back
//! into the *original* vertex layout, so UVs and seams survive a sculpt
//! untouched — sculpt after unwrapping and the texture still fits.
//!
//! A **dab** is one application of a [`Brush`] at a point: every vertex
//! within `radius` is moved by an amount shaped by the brush's
//! [`Falloff`] and scaled by `strength` and `1 − mask`. A **stroke** is a
//! polyline of dabs, spaced at `spacing × radius` like a tablet stroke.
//! Strokes can be given as 3D points (each dab snaps to the surface) or as
//! 2D points seen through a [`View`] (each is ray-cast onto the surface,
//! exactly what a mouse does in a viewport).
//!
//! | brush | what it does |
//! |---|---|
//! | [`BrushKind::Draw`] | raise (or with `invert`, carve) along the area normal |
//! | [`BrushKind::Clay`] | build up toward a plane above the surface — fills hollows first, so layers read as added material |
//! | [`BrushKind::Flatten`] | pull toward the area's average plane |
//! | [`BrushKind::Smooth`] | Laplacian relax toward neighbours |
//! | [`BrushKind::Inflate`] | push along each vertex's own normal — swells forms |
//! | [`BrushKind::Pinch`] | pull toward the dab centre across the surface — sharpens ridges |
//! | [`BrushKind::Crease`] | carve (or raise) a narrow line and pinch into it — fabric folds, seams, lids |
//! | [`BrushKind::Grab`] | translate a region by a drag vector ([`SculptMesh::grab`]) |
//! | [`BrushKind::Mask`] | paint the mask instead of moving anything |
//!
//! [`Symmetry`] mirrors every dab across chosen axis planes; vertices that
//! start on a mirror plane stay on it, so the two halves never tear apart.
//! **Front faces only** (on by default) ignores vertices facing away from
//! the dab — the other side of a sleeve or a coat flap is left alone.
//!
//! Topology is fixed while sculpting. For more detail, [`SculptMesh::subdivide`]
//! (Loop) or [`SculptMesh::remesh`] (voxel, [`crate::remesh`]) rebuild it;
//! both drop UVs, as they must, so do them *before* unwrapping.

use crate::geom::{
    add, dot, len, norm, scale, sub, vertex_neighbors, vertex_normals, weld, Bvh, V3,
};
use crate::Mesh;

/// Source vertex to welded vertex, the source's UVs, and its indices.
type SourceLayout = (Vec<u32>, Vec<[f32; 2]>, Vec<u32>);

/// How a brush's influence fades from its centre (1) to its rim (0).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Falloff {
    /// Smoothstep — the default, soft at both ends.
    #[default]
    Smooth,
    /// Spherical (`√(1−x²)`): broad and round.
    Sphere,
    /// Quadratic toward the centre: a sharp peak.
    Sharp,
    /// Linear.
    Linear,
    /// Full strength to the rim.
    Constant,
}

impl Falloff {
    /// The weight at `x = distance / radius` (0 at or beyond 1).
    #[must_use]
    pub fn weight(self, x: f32) -> f32 {
        if x >= 1.0 {
            return 0.0;
        }
        let x = x.max(0.0);
        match self {
            Self::Smooth => {
                let t = 1.0 - x;
                t * t * (3.0 - 2.0 * t)
            }
            Self::Sphere => (1.0 - x * x).max(0.0).sqrt(),
            Self::Sharp => (1.0 - x) * (1.0 - x),
            Self::Linear => 1.0 - x,
            Self::Constant => 1.0,
        }
    }
}

/// Which brush.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrushKind {
    Draw,
    Clay,
    Flatten,
    Smooth,
    Inflate,
    Pinch,
    Crease,
    Grab,
    Mask,
}

/// A brush: what it does and how hard.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Brush {
    pub kind: BrushKind,
    /// World-space radius.
    pub radius: f32,
    /// 0..=1 (higher values are allowed and simply push harder).
    pub strength: f32,
    pub falloff: Falloff,
    /// Carve instead of add (Draw, Clay, Crease, Inflate, Pinch); for
    /// [`BrushKind::Mask`], erase the mask.
    pub invert: bool,
    /// Dab spacing along a stroke, as a fraction of the radius.
    pub spacing: f32,
    /// Ignore vertices whose normal faces away from the dab.
    pub front_faces_only: bool,
}

impl Brush {
    /// A brush of `kind` with Blender-like defaults.
    #[must_use]
    pub fn new(kind: BrushKind, radius: f32, strength: f32) -> Self {
        Self {
            kind,
            radius,
            strength,
            falloff: if matches!(kind, BrushKind::Crease) {
                Falloff::Sharp
            } else {
                Falloff::Smooth
            },
            invert: false,
            spacing: 0.15,
            front_faces_only: true,
        }
    }

    /// The same brush, carving instead of adding.
    #[must_use]
    pub fn inverted(mut self) -> Self {
        self.invert = !self.invert;
        self
    }

    /// The same brush with another falloff.
    #[must_use]
    pub fn with_falloff(mut self, f: Falloff) -> Self {
        self.falloff = f;
        self
    }
}

/// Mirror planes: `x` mirrors across `x = 0`, and so on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Symmetry {
    pub x: bool,
    pub y: bool,
    pub z: bool,
}

impl Symmetry {
    /// Left–right symmetry across `x = 0` — characters.
    pub const X: Self = Self {
        x: true,
        y: false,
        z: false,
    };
    /// None.
    pub const NONE: Self = Self {
        x: false,
        y: false,
        z: false,
    };

    fn flips(self) -> Vec<[f32; 3]> {
        let mut out = vec![[1.0, 1.0, 1.0]];
        for (axis, on) in [(0, self.x), (1, self.y), (2, self.z)] {
            if on {
                let more: Vec<[f32; 3]> = out
                    .iter()
                    .map(|f| {
                        let mut g = *f;
                        g[axis] = -g[axis];
                        g
                    })
                    .collect();
                out.extend(more);
            }
        }
        out
    }
}

/// An orthographic view for 2D strokes: screen point `(sx, sy)` is the
/// world point `origin + sx·right + sy·up`, looking along `forward`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct View {
    pub origin: [f32; 3],
    pub right: [f32; 3],
    pub up: [f32; 3],
    pub forward: [f32; 3],
}

impl View {
    /// Looking at the character's front (down −Z with +Y up, +X to the
    /// screen's right): screen `(x, y)` is world `(x, y)`.
    #[must_use]
    pub fn front() -> Self {
        Self {
            origin: [0.0, 0.0, 10.0],
            right: [1.0, 0.0, 0.0],
            up: [0.0, 1.0, 0.0],
            forward: [0.0, 0.0, -1.0],
        }
    }

    /// Looking at the back (down +Z): screen `x` is world `−x`.
    #[must_use]
    pub fn back() -> Self {
        Self {
            origin: [0.0, 0.0, -10.0],
            right: [-1.0, 0.0, 0.0],
            up: [0.0, 1.0, 0.0],
            forward: [0.0, 0.0, 1.0],
        }
    }

    /// Looking at the character's left side (down −X): screen `x` is world `−z`.
    #[must_use]
    pub fn left() -> Self {
        Self {
            origin: [10.0, 0.0, 0.0],
            right: [0.0, 0.0, -1.0],
            up: [0.0, 1.0, 0.0],
            forward: [-1.0, 0.0, 0.0],
        }
    }

    /// Looking at the character's right side (down +X): screen `x` is world `z`.
    #[must_use]
    pub fn right() -> Self {
        Self {
            origin: [-10.0, 0.0, 0.0],
            right: [0.0, 0.0, 1.0],
            up: [0.0, 1.0, 0.0],
            forward: [1.0, 0.0, 0.0],
        }
    }

    fn ray(&self, s: [f32; 2]) -> (V3, V3) {
        (
            add(
                self.origin,
                add(scale(self.right, s[0]), scale(self.up, s[1])),
            ),
            self.forward,
        )
    }
}

/// The welded, sculptable surface of a mesh.
#[derive(Debug, Clone)]
pub struct SculptMesh {
    /// One position per welded vertex.
    pub positions: Vec<[f32; 3]>,
    /// Triangles over [`positions`](Self::positions).
    pub indices: Vec<u32>,
    /// Per-vertex mask: 0 free, 1 frozen.
    pub mask: Vec<f32>,
    /// Mirror symmetry applied to every dab.
    pub symmetry: Symmetry,
    neighbors: Vec<Vec<u32>>,
    vert_faces: Vec<Vec<u32>>,
    normals: Vec<V3>,
    /// Per vertex and axis: started on that mirror plane.
    on_plane: Vec<[bool; 3]>,
    /// The source layout to write back into (source vertex → welded
    /// vertex, and the source's UVs and indices), until topology changes.
    source: Option<SourceLayout>,
}

impl SculptMesh {
    /// Weld `mesh` and prepare it for sculpting (left–right symmetry on).
    #[must_use]
    pub fn new(mesh: &Mesh) -> Self {
        let w = weld(mesh, 0.0);
        let mut s = Self::from_parts(w.positions, w.indices);
        s.source = Some((w.remap, mesh.uvs.clone(), mesh.indices.clone()));
        s
    }

    fn from_parts(positions: Vec<V3>, indices: Vec<u32>) -> Self {
        let n = positions.len();
        let (lo, hi) = bounds(&positions);
        let tol = len(sub(hi, lo)) * 1e-5;
        let on_plane: Vec<[bool; 3]> = positions
            .iter()
            .map(|p| [p[0].abs() <= tol, p[1].abs() <= tol, p[2].abs() <= tol])
            .collect();
        // Snap plane vertices exactly onto their plane once, so keeping
        // them there later never moves anything.
        let mut positions = positions;
        for (p, on) in positions.iter_mut().zip(&on_plane) {
            for k in 0..3 {
                if on[k] {
                    p[k] = 0.0;
                }
            }
        }
        let neighbors = vertex_neighbors(n, &indices);
        let normals = vertex_normals(&positions, &indices);
        let mut vert_faces: Vec<Vec<u32>> = vec![Vec::new(); n];
        for (f, t) in indices.as_chunks::<3>().0.iter().enumerate() {
            for &v in t {
                #[allow(clippy::cast_possible_truncation)]
                vert_faces[v as usize].push(f as u32);
            }
        }
        Self {
            positions,
            indices,
            mask: vec![0.0; n],
            symmetry: Symmetry::X,
            neighbors,
            vert_faces,
            normals,
            on_plane,
            source: None,
        }
    }

    /// Vertex count (welded).
    #[must_use]
    pub fn vertex_count(&self) -> usize {
        self.positions.len()
    }

    /// The current per-vertex normals.
    #[must_use]
    pub fn normals(&self) -> &[[f32; 3]] {
        &self.normals
    }

    /// Recompute normals (done after every dab; call it yourself after
    /// editing [`positions`](Self::positions) directly).
    pub fn update_normals(&mut self) {
        self.normals = vertex_normals(&self.positions, &self.indices);
    }

    /// Recompute normals of `moved` vertices and their neighbours only.
    fn update_normals_near(&mut self, moved: &[u32]) {
        let mut touched: Vec<u32> = moved.to_vec();
        for &v in moved {
            touched.extend_from_slice(&self.neighbors[v as usize]);
        }
        touched.sort_unstable();
        touched.dedup();
        for v in touched {
            let mut n = [0.0; 3];
            for &f in &self.vert_faces[v as usize] {
                let f = f as usize;
                let p = [
                    self.positions[self.indices[3 * f] as usize],
                    self.positions[self.indices[3 * f + 1] as usize],
                    self.positions[self.indices[3 * f + 2] as usize],
                ];
                n = add(n, crate::geom::face_cross(p));
            }
            let n = norm(n);
            self.normals[v as usize] = if n == [0.0; 3] { [0.0, 1.0, 0.0] } else { n };
        }
    }

    /// The sculpted surface, in the original vertex layout (UVs kept) if
    /// topology has not changed, else as the welded mesh. Normals are
    /// smooth across UV seams.
    #[must_use]
    pub fn to_mesh(&self) -> Mesh {
        match &self.source {
            Some((remap, uvs, indices)) => Mesh {
                positions: remap.iter().map(|&w| self.positions[w as usize]).collect(),
                normals: remap.iter().map(|&w| self.normals[w as usize]).collect(),
                uvs: uvs.clone(),
                indices: indices.clone(),
            },
            None => Mesh {
                positions: self.positions.clone(),
                normals: self.normals.clone(),
                uvs: Vec::new(),
                indices: self.indices.clone(),
            },
        }
    }

    /// A ray-picking structure for the current shape.
    #[must_use]
    pub fn bvh(&self) -> Bvh {
        Bvh::new(&self.positions, &self.indices)
    }

    // ── dabs ────────────────────────────────────────────────────────────

    /// Vertices within `radius` of `c` (and their falloff weight × free mask).
    fn gather(&self, brush: &Brush, c: V3, facing: Option<V3>) -> Vec<(u32, f32)> {
        let r = brush.radius;
        let r2 = r * r;
        let mut out = Vec::new();
        for (i, p) in self.positions.iter().enumerate() {
            let d = sub(*p, c);
            let dd = dot(d, d);
            if dd >= r2 {
                continue;
            }
            if brush.front_faces_only && facing.is_some_and(|f| dot(self.normals[i], f) < 0.0) {
                continue;
            }
            let free = if matches!(brush.kind, BrushKind::Mask) {
                1.0
            } else {
                1.0 - self.mask[i].clamp(0.0, 1.0)
            };
            let w = brush.falloff.weight(dd.sqrt() / r) * free;
            if w > 0.0 {
                #[allow(clippy::cast_possible_truncation)]
                out.push((i as u32, w));
            }
        }
        out
    }

    /// The falloff-weighted normal and centre of the surface near `c`.
    fn area(&self, brush: &Brush, c: V3) -> Option<(V3, V3)> {
        // Facing comes from the nearest vertex so a dab on a thin sheet
        // picks one side.
        let near = self
            .positions
            .iter()
            .enumerate()
            .min_by(|a, b| {
                dot(sub(*a.1, c), sub(*a.1, c)).total_cmp(&dot(sub(*b.1, c), sub(*b.1, c)))
            })?
            .0;
        let facing = self.normals[near];
        let probe = Brush {
            kind: BrushKind::Mask,
            ..*brush
        };
        let vs = self.gather(&probe, c, Some(facing));
        if vs.is_empty() {
            return None;
        }
        let mut n = [0.0; 3];
        let mut cen = [0.0; 3];
        let mut wsum = 0.0;
        for &(i, w) in &vs {
            n = add(n, scale(self.normals[i as usize], w));
            cen = add(cen, scale(self.positions[i as usize], w));
            wsum += w;
        }
        let n = norm(n);
        if n == [0.0; 3] {
            return None;
        }
        Some((n, scale(cen, 1.0 / wsum)))
    }

    /// Apply one dab of `brush` at `center` (and its mirror images).
    pub fn dab(&mut self, brush: &Brush, center: [f32; 3]) {
        let mut moved = Vec::new();
        for f in self.symmetry.flips() {
            let c = [center[0] * f[0], center[1] * f[1], center[2] * f[2]];
            moved.extend(self.dab_once(brush, c));
        }
        self.keep_planes();
        if !matches!(brush.kind, BrushKind::Mask) {
            self.update_normals_near(&moved);
        }
    }

    #[allow(clippy::too_many_lines)]
    fn dab_once(&mut self, brush: &Brush, c: V3) -> Vec<u32> {
        let Some((an, ac)) = self.area(brush, c) else {
            return Vec::new();
        };
        let vs = self.gather(brush, c, Some(an));
        let moved: Vec<u32> = vs.iter().map(|v| v.0).collect();
        let r = brush.radius;
        let s = brush.strength;
        let sign = if brush.invert { -1.0 } else { 1.0 };
        match brush.kind {
            BrushKind::Mask => {
                for (i, w) in vs {
                    let m = &mut self.mask[i as usize];
                    let target = if brush.invert { 0.0 } else { 1.0 };
                    *m += (target - *m) * (w * s).min(1.0);
                }
            }
            BrushKind::Draw => {
                for (i, w) in vs {
                    let p = &mut self.positions[i as usize];
                    *p = add(*p, scale(an, sign * w * s * r * 0.06));
                }
            }
            BrushKind::Inflate => {
                for (i, w) in vs {
                    let n = self.normals[i as usize];
                    let p = &mut self.positions[i as usize];
                    *p = add(*p, scale(n, sign * w * s * r * 0.05));
                }
            }
            BrushKind::Clay => {
                let plane = add(ac, scale(an, sign * r * 0.25 * s.min(1.0)));
                for (i, w) in vs {
                    let p = &mut self.positions[i as usize];
                    let d = dot(sub(*p, plane), an);
                    // Adding: only what lies below the plane rises to it.
                    if d * sign < 0.0 {
                        *p = sub(*p, scale(an, d * (w * s * 0.5).min(1.0)));
                    }
                }
            }
            BrushKind::Flatten => {
                for (i, w) in vs {
                    let p = &mut self.positions[i as usize];
                    let d = dot(sub(*p, ac), an);
                    *p = sub(*p, scale(an, d * (w * s * 0.5).min(1.0)));
                }
            }
            BrushKind::Smooth => {
                let targets: Vec<(u32, V3, f32)> = vs
                    .iter()
                    .filter_map(|&(i, w)| {
                        let nb = &self.neighbors[i as usize];
                        if nb.is_empty() {
                            return None;
                        }
                        let mut avg = [0.0; 3];
                        for &j in nb {
                            avg = add(avg, self.positions[j as usize]);
                        }
                        #[allow(clippy::cast_precision_loss)]
                        let avg = scale(avg, 1.0 / nb.len() as f32);
                        Some((i, avg, (w * s).min(1.0)))
                    })
                    .collect();
                for (i, avg, w) in targets {
                    let p = &mut self.positions[i as usize];
                    *p = add(*p, scale(sub(avg, *p), w));
                }
            }
            BrushKind::Pinch => {
                for (i, w) in vs {
                    let p = &mut self.positions[i as usize];
                    let to = sub(c, *p);
                    let tangent = sub(to, scale(an, dot(to, an)));
                    *p = add(*p, scale(tangent, sign * w * s * 0.3));
                }
            }
            BrushKind::Crease => {
                for (i, w) in vs {
                    let p = &mut self.positions[i as usize];
                    let to = sub(c, *p);
                    let tangent = sub(to, scale(an, dot(to, an)));
                    *p = add(
                        *p,
                        add(
                            scale(an, sign * w * s * r * 0.05),
                            scale(tangent, w * s * 0.25),
                        ),
                    );
                }
            }
            BrushKind::Grab => {}
        }
        moved
    }

    /// Keep vertices that started on an active mirror plane on it.
    fn keep_planes(&mut self) {
        let axes = [self.symmetry.x, self.symmetry.y, self.symmetry.z];
        for (p, on) in self.positions.iter_mut().zip(&self.on_plane) {
            for k in 0..3 {
                if axes[k] && on[k] {
                    p[k] = 0.0;
                }
            }
        }
    }

    /// Drag the region around `from` by `to − from` (the Grab brush). The
    /// region and its weights are chosen once, at `from`, as a grab does.
    pub fn grab(&mut self, brush: &Brush, from: [f32; 3], to: [f32; 3]) {
        let delta = sub(to, from);
        let mut moved = Vec::new();
        for f in self.symmetry.flips() {
            let c = [from[0] * f[0], from[1] * f[1], from[2] * f[2]];
            let d = [delta[0] * f[0], delta[1] * f[1], delta[2] * f[2]];
            let facing = self.area(brush, c).map(|a| a.0);
            let vs = self.gather(brush, c, facing);
            for &(i, w) in &vs {
                let p = &mut self.positions[i as usize];
                *p = add(*p, scale(d, w * brush.strength.min(1.0)));
            }
            moved.extend(vs.iter().map(|v| v.0));
        }
        self.keep_planes();
        self.update_normals_near(&moved);
    }

    /// Resample `points` at the brush's spacing.
    fn resample(brush: &Brush, points: &[V3]) -> Vec<V3> {
        let step = (brush.radius * brush.spacing).max(1e-6);
        let mut out = Vec::new();
        if let Some(&first) = points.first() {
            out.push(first);
        }
        let mut carry = 0.0;
        for w in points.windows(2) {
            let seg = sub(w[1], w[0]);
            let l = len(seg);
            let mut t = step - carry;
            while t <= l {
                out.push(add(w[0], scale(seg, t / l)));
                t += step;
            }
            carry = l - (t - step);
        }
        out
    }

    /// A stroke through 3D points; each dab snaps to the nearest point of
    /// the surface as it is when that dab lands.
    pub fn stroke(&mut self, brush: &Brush, points: &[[f32; 3]]) {
        for p in Self::resample(brush, points) {
            let snapped = self
                .positions
                .iter()
                .min_by(|a, b| {
                    dot(sub(**a, p), sub(**a, p)).total_cmp(&dot(sub(**b, p), sub(**b, p)))
                })
                .copied()
                .unwrap_or(p);
            self.dab(brush, snapped);
        }
    }

    /// A stroke drawn in 2D through `view`, as a mouse would: the screen
    /// polyline is resampled, each sample ray-cast onto the surface as it
    /// was when the stroke began, and samples that miss are skipped.
    /// Returns how many dabs landed.
    pub fn stroke_view(&mut self, brush: &Brush, view: &View, screen: &[[f32; 2]]) -> usize {
        let pts: Vec<V3> = screen.iter().map(|s| view.ray(*s).0).collect();
        let samples = Self::resample(brush, &pts);
        let bvh = self.bvh();
        let mut n = 0;
        for o in samples {
            if let Some(h) = bvh.raycast(o, view.forward, 0.0, 1e4) {
                self.dab(brush, h.point);
                n += 1;
            }
        }
        n
    }

    /// Ray-pick the surface through `view` at screen point `s`.
    #[must_use]
    pub fn pick(&self, view: &View, s: [f32; 2]) -> Option<[f32; 3]> {
        let (o, d) = view.ray(s);
        self.bvh().raycast(o, d, 0.0, 1e4).map(|h| h.point)
    }

    // ── whole-mesh operations ──────────────────────────────────────────

    /// Set the mask from a function of position and normal (0 free … 1 frozen).
    pub fn mask_by(&mut self, f: impl Fn([f32; 3], [f32; 3]) -> f32) {
        for i in 0..self.positions.len() {
            self.mask[i] = f(self.positions[i], self.normals[i]).clamp(0.0, 1.0);
        }
    }

    /// Clear the mask.
    pub fn clear_mask(&mut self) {
        self.mask.iter_mut().for_each(|m| *m = 0.0);
    }

    /// Invert the mask.
    pub fn invert_mask(&mut self) {
        self.mask.iter_mut().for_each(|m| *m = 1.0 - *m);
    }

    /// Relax the whole surface (respecting the mask).
    pub fn relax(&mut self, iterations: usize, factor: f32) {
        for _ in 0..iterations {
            let next: Vec<V3> = (0..self.positions.len())
                .map(|i| {
                    let nb = &self.neighbors[i];
                    let p = self.positions[i];
                    if nb.is_empty() {
                        return p;
                    }
                    let mut avg = [0.0; 3];
                    for &j in nb {
                        avg = add(avg, self.positions[j as usize]);
                    }
                    #[allow(clippy::cast_precision_loss)]
                    let avg = scale(avg, 1.0 / nb.len() as f32);
                    add(p, scale(sub(avg, p), factor * (1.0 - self.mask[i])))
                })
                .collect();
            self.positions = next;
            self.keep_planes();
        }
        self.update_normals();
    }

    /// Loop-subdivide once (smooth). Drops UVs and the mask.
    pub fn subdivide(&mut self) {
        let m = crate::modifiers::Modifier::Subdivide {
            levels: 1,
            smooth: true,
        }
        .apply(&Mesh {
            positions: self.positions.clone(),
            normals: Vec::new(),
            uvs: Vec::new(),
            indices: self.indices.clone(),
        });
        let w = weld(&m, 0.0);
        let sym = self.symmetry;
        *self = Self::from_parts(w.positions, w.indices);
        self.symmetry = sym;
    }

    /// Voxel-remesh at `voxel` size: an even, watertight surface (drops
    /// UVs and the mask). See [`crate::remesh::voxel_remesh`].
    pub fn remesh(&mut self, voxel: f32) {
        let m = crate::remesh::voxel_remesh(
            &Mesh {
                positions: self.positions.clone(),
                normals: Vec::new(),
                uvs: Vec::new(),
                indices: self.indices.clone(),
            },
            voxel,
        );
        let sym = self.symmetry;
        *self = Self::from_parts(m.positions, m.indices);
        self.symmetry = sym;
    }
}

fn bounds(ps: &[V3]) -> (V3, V3) {
    let mut lo = [f32::INFINITY; 3];
    let mut hi = [f32::NEG_INFINITY; 3];
    for p in ps {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    if ps.is_empty() {
        ([0.0; 3], [0.0; 3])
    } else {
        (lo, hi)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::implicit::{polygonize, Sdf};

    fn sphere(res: usize) -> Mesh {
        polygonize(
            &Sdf::Sphere {
                center: [0.0; 3],
                radius: 1.0,
            },
            [-1.2; 3],
            [1.2; 3],
            res,
            0.0,
            false,
        )
    }

    fn radius_at(s: &SculptMesh, dir: V3) -> f32 {
        let bvh = s.bvh();
        let h = bvh
            .raycast([0.0; 3], dir, 0.0, 10.0)
            .expect("inside the sphere");
        h.t
    }

    #[test]
    fn draw_raises_and_inverted_draw_carves_only_locally() {
        let mut s = SculptMesh::new(&sphere(32));
        let top = [0.0, 1.0, 0.0];
        let side = radius_at(&s, [1.0, 0.0, 0.0]);
        for _ in 0..10 {
            s.dab(&Brush::new(BrushKind::Draw, 0.4, 1.0), top);
        }
        assert!(radius_at(&s, [0.0, 1.0, 0.0]) > 1.1, "the top rose");
        assert!(
            (radius_at(&s, [1.0, 0.0, 0.0]) - side).abs() < 1e-4,
            "the side is untouched"
        );
        let mut t = SculptMesh::new(&sphere(32));
        for _ in 0..10 {
            t.dab(&Brush::new(BrushKind::Draw, 0.4, 1.0).inverted(), top);
        }
        assert!(radius_at(&t, [0.0, 1.0, 0.0]) < 0.9, "the top sank");
    }

    #[test]
    fn symmetry_mirrors_dabs_and_keeps_the_seam() {
        let mut s = SculptMesh::new(&sphere(32));
        s.dab(&Brush::new(BrushKind::Draw, 0.5, 1.0), [0.7, 0.7, 0.0]);
        let a = radius_at(&s, norm([0.7, 0.7, 0.0]));
        let b = radius_at(&s, norm([-0.7, 0.7, 0.0]));
        assert!((a - b).abs() < 2e-3, "{a} vs {b}");
        assert!(a > 1.0);
        for (p, on) in s.positions.iter().zip(&s.on_plane) {
            if on[0] {
                assert!(p[0] == 0.0);
            }
        }
    }

    #[test]
    fn mask_freezes_vertices() {
        let mut s = SculptMesh::new(&sphere(24));
        s.mask_by(|p, _| if p[1] > 0.0 { 1.0 } else { 0.0 });
        let before = s.positions.clone();
        s.dab(&Brush::new(BrushKind::Inflate, 3.0, 1.0), [0.0, 1.0, 0.0]);
        for (i, (a, b)) in before.iter().zip(&s.positions).enumerate() {
            if s.mask[i] >= 1.0 {
                assert_eq!(a, b);
            }
        }
    }

    #[test]
    fn smooth_reduces_noise_and_flatten_flattens() {
        let mut m = sphere(28);
        let mut d = crate::modifiers::Modifier::Displace {
            strength: 0.08,
            scale: 8.0,
            seed: 3,
        }
        .apply(&m);
        d.compute_normals();
        m = d;
        let mut s = SculptMesh::new(&m);
        let rough = |s: &SculptMesh| {
            let mut e = 0.0;
            for (i, nb) in s.neighbors.iter().enumerate() {
                let mut avg = [0.0; 3];
                for &j in nb {
                    avg = add(avg, s.positions[j as usize]);
                }
                #[allow(clippy::cast_precision_loss)]
                let avg = scale(avg, 1.0 / nb.len().max(1) as f32);
                e += len(sub(avg, s.positions[i]));
            }
            e
        };
        let r0 = rough(&s);
        for _ in 0..5 {
            s.dab(&Brush::new(BrushKind::Smooth, 3.0, 1.0), [0.0, 1.0, 0.0]);
        }
        assert!(rough(&s) < r0 * 0.7);
        let mut f = SculptMesh::new(&sphere(32));
        for _ in 0..30 {
            f.dab(&Brush::new(BrushKind::Flatten, 0.6, 1.0), [0.0, 1.0, 0.0]);
        }
        let top: Vec<f32> = f
            .positions
            .iter()
            .filter(|p| p[0].hypot(p[2]) < 0.25 && p[1] > 0.5)
            .map(|p| p[1])
            .collect();
        let spread = top.iter().copied().fold(f32::MIN, f32::max)
            - top.iter().copied().fold(f32::MAX, f32::min);
        assert!(spread < 0.02, "the cap is flat: spread {spread}");
    }

    #[test]
    fn view_strokes_land_on_the_surface_and_uvs_survive() {
        let mut m = sphere(24);
        m.uvs = m
            .positions
            .iter()
            .map(|p| [p[0] * 0.5 + 0.5, p[1] * 0.5 + 0.5])
            .collect();
        let mut s = SculptMesh::new(&m);
        let n = s.stroke_view(
            &Brush::new(BrushKind::Crease, 0.15, 1.0).inverted(),
            &View::front(),
            &[[-0.5, 0.0], [0.5, 0.0]],
        );
        assert!(n > 5);
        let out = s.to_mesh();
        assert_eq!(out.uvs, m.uvs);
        assert_eq!(out.indices, m.indices);
        assert!(
            radius_at(&s, [0.0, 0.0, 1.0]) < 0.99,
            "the groove was carved"
        );
    }

    #[test]
    fn grab_moves_a_region() {
        let mut s = SculptMesh::new(&sphere(24));
        s.symmetry = Symmetry::NONE;
        s.grab(
            &Brush::new(BrushKind::Grab, 0.5, 1.0),
            [0.0, 1.0, 0.0],
            [0.0, 1.5, 0.0],
        );
        assert!(radius_at(&s, [0.0, 1.0, 0.0]) > 1.4);
    }
}
