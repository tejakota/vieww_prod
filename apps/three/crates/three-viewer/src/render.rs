//! Drawing a post: the textured model from any orbit, with the front loop
//! brought to life where — and only where — it was filmed.
//!
//! Two passes, both multithreaded over rows:
//!
//! 1. **Visibility**: rasterize every triangle into a depth buffer that
//!    keeps, per pixel, the nearest triangle and its barycentrics.
//! 2. **Shading**: per covered pixel, the atlas colour (bilinear), a touch
//!    of view shading so the form reads, and — near the front — the loop.
//!
//! **The loop**: each surface point is projected into the loop's camera. It
//! takes the loop frame's colour only if the loop camera saw that point
//! (its recorded depth agrees within 2 cm, and the surface faces it), and
//! only as much as the viewer is looking from near where the loop was
//! filmed: full within 12° of it, fading out by 28°. Turn away and the face
//! settles into the still model; come back and it smiles again.
//!
//! **The surroundings**, when the post has them, are drawn into the same
//! depth buffer: the real floor, walls and plants around the person, so
//! turning the model turns the place too. They are open where the capture
//! saw nothing (the sky, behind a wall) and only their front faces draw, so
//! orbiting behind a wall looks through it at the person instead of at its
//! unseen back.

use three_core::{FrontLoop, Intrinsics, Moment, Pose, RgbImage, TexturedMesh, Vec3};

const NEAR: f32 = 0.03;

/// Reusable buffers for one viewport size.
pub struct Renderer {
    width: u32,
    height: u32,
    depth: Vec<f32>,
    tri: Vec<u32>,
    bary: Vec<[f32; 2]>,
    /// This frame's triangles that face the camera and touch the picture,
    /// set up once ([`Setup`]), and which of them cross each band of rows.
    setups: Vec<Setup>,
    bins: Vec<Vec<u32>>,
    /// The model in camera space, per vertex (reused between frames).
    cam: Vec<Vec3>,
}

/// Look of the backdrop.
#[derive(Debug, Clone, Copy)]
pub struct Backdrop {
    pub top: [u8; 3],
    pub bottom: [u8; 3],
    /// A soft contact shadow under the model.
    pub shadow: bool,
}

impl Default for Backdrop {
    fn default() -> Self {
        Backdrop {
            top: [26, 26, 32],
            bottom: [10, 10, 13],
            shadow: true,
        }
    }
}

/// How strongly the loop shows for a viewer at `view` (camera-to-model),
/// 0..1: full within 12° of the loop camera's direction, none past 28°.
pub fn loop_weight(view: &Pose, l: &FrontLoop, target: Vec3) -> f32 {
    let v = (view.position() - target).normalized();
    let c = (l.pose.position() - target).normalized();
    let ang = v.dot(c).clamp(-1.0, 1.0).acos().to_degrees();
    let u = ((28.0 - ang) / (28.0 - 12.0)).clamp(0.0, 1.0);
    u * u * (3.0 - 2.0 * u)
}

impl Renderer {
    pub fn new(width: u32, height: u32) -> Renderer {
        let n = (width * height) as usize;
        Renderer {
            width,
            height,
            depth: vec![f32::INFINITY; n],
            tri: vec![u32::MAX; n],
            bary: vec![[0.0; 2]; n],
            setups: Vec::new(),
            bins: Vec::new(),
            cam: Vec::new(),
        }
    }

    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    /// The intrinsics of this viewport for a vertical field of view.
    pub fn intrinsics(&self, fov_y: f32) -> Intrinsics {
        let fy = self.height as f32 * 0.5 / (fov_y * 0.5).tan();
        Intrinsics {
            fx: fy,
            fy,
            cx: self.width as f32 * 0.5,
            cy: self.height as f32 * 0.5,
            width: self.width,
            height: self.height,
        }
    }

    /// Draw `moment` from `pose` (camera-to-model). `time` (seconds) picks
    /// the loop frame; `target` is the orbit centre (for the loop weight).
    pub fn draw(
        &mut self,
        moment: &Moment,
        pose: &Pose,
        fov_y: f32,
        time: f32,
        target: Vec3,
        backdrop: &Backdrop,
    ) -> RgbImage {
        let k = self.intrinsics(fov_y);
        self.visibility(&moment.mesh, moment.surroundings.as_ref(), pose, &k);
        let looping = moment
            .front_loop
            .as_ref()
            .map(|l| (l, loop_weight(pose, l, target)))
            .filter(|(_, w)| *w > 0.0);
        self.shade(moment, pose, &k, time, looping, backdrop)
    }

    fn visibility(
        &mut self,
        mesh: &TexturedMesh,
        env: Option<&TexturedMesh>,
        pose: &Pose,
        k: &Intrinsics,
    ) {
        let m2c = pose.inverse();
        self.cam.clear();
        self.cam.extend(
            mesh.positions
                .iter()
                .map(|p| m2c.apply(Vec3::from_array(*p))),
        );
        let base = self.cam.len() as u32;
        let tri_base = (mesh.indices.len() / 3) as u32;
        if let Some(e) = env {
            self.cam
                .extend(e.positions.iter().map(|p| m2c.apply(Vec3::from_array(*p))));
        }
        let (w, h) = (self.width, self.height);
        // Every triangle is set up once. Each band of rows used to walk the
        // whole mesh for itself — project, cull, bound — so a frame's fixed
        // cost was the mesh times the number of threads, whatever size the
        // picture was drawn at; on a phone with eight cores that was most of
        // the frame, and no smaller picture could buy it back.
        self.setups.clear();
        set_up_all(&self.cam, &mesh.indices, 0, 0, k, (w, h), &mut self.setups);
        if let Some(e) = env {
            set_up_all(&self.cam, &e.indices, base, tri_base, k, (w, h), &mut self.setups);
        }
        let bands = bands(h);
        let band = h.div_ceil(bands);
        self.bins.resize_with(bands as usize, Vec::new);
        for bin in &mut self.bins {
            bin.clear();
        }
        for (i, setup) in self.setups.iter().enumerate() {
            for b in setup.miny / band..=setup.maxy / band {
                self.bins[b as usize].push(i as u32);
            }
        }
        struct Rows<'a> {
            y0: u32,
            y1: u32,
            depth: &'a mut [f32],
            tri: &'a mut [u32],
            bary: &'a mut [[f32; 2]],
        }
        struct Frame<'a> {
            setups: &'a [Setup],
            bins: &'a [Vec<u32>],
            w: u32,
        }
        let mut parts = Vec::with_capacity(bands as usize);
        let mut rest_d: &mut [f32] = &mut self.depth;
        let mut rest_t: &mut [u32] = &mut self.tri;
        let mut rest_b: &mut [[f32; 2]] = &mut self.bary;
        for b in 0..bands {
            let y0 = b * band;
            let y1 = ((b + 1) * band).min(h);
            if y0 >= y1 {
                break;
            }
            let n = ((y1 - y0) * w) as usize;
            let (depth, rd) = rest_d.split_at_mut(n);
            let (tri, rt) = rest_t.split_at_mut(n);
            let (bary, rb) = rest_b.split_at_mut(n);
            rest_d = rd;
            rest_t = rt;
            rest_b = rb;
            parts.push(Rows { y0, y1, depth, tri, bary });
        }
        let frame = Frame {
            setups: &self.setups,
            bins: &self.bins,
            w,
        };
        on_pool(&frame, parts, |frame, index, rows| {
            rows.depth.fill(f32::INFINITY);
            rows.tri.fill(u32::MAX);
            for &i in &frame.bins[index] {
                raster_rows(
                    &frame.setups[i as usize],
                    frame.w,
                    rows.y0,
                    rows.y1,
                    rows.depth,
                    rows.tri,
                    rows.bary,
                );
            }
        });
    }

    fn shade(
        &self,
        moment: &Moment,
        pose: &Pose,
        k: &Intrinsics,
        time: f32,
        looping: Option<(&FrontLoop, f32)>,
        backdrop: &Backdrop,
    ) -> RgbImage {
        let (w, h) = (self.width, self.height);
        let mesh = &moment.mesh;
        let env = moment.surroundings.as_ref();
        let n_sub = (mesh.indices.len() / 3) as u32;
        let mut img = RgbImage::new(w, h);
        // Backdrop gradient: a colour a row, written a row at a time.
        for (y, row) in img.data.chunks_exact_mut(w as usize * 3).enumerate() {
            let t = y as f32 / (h.max(2) - 1) as f32;
            let c = [0, 1, 2].map(|i| {
                (backdrop.top[i] as f32 + (backdrop.bottom[i] as f32 - backdrop.top[i] as f32) * t)
                    as u8
            });
            for px in row.chunks_exact_mut(3) {
                px.copy_from_slice(&c);
            }
        }
        if backdrop.shadow && env.is_none() {
            self.contact_shadow(&mut img, mesh, pose, k);
        }
        let view_dir = pose.forward();
        // Loop frame for this instant, and its camera.
        let lp = looping.map(|(l, wgt)| {
            let n = l.frames.len();
            let f = ((time * l.fps) as usize) % n;
            let to_loop = l.pose.inverse();
            let dk = l.k.scaled(l.depth.width, l.depth.height);
            (l, wgt, &l.frames[f], to_loop, dk)
        });
        // The bands are shaded where they lie: each is its own rows of the
        // picture, so nothing is copied out and back.
        struct Shading<'a, 'l> {
            renderer: &'a Renderer,
            mesh: &'a TexturedMesh,
            env: Option<&'a TexturedMesh>,
            n_sub: u32,
            view_dir: Vec3,
            lp: &'a Option<(&'l FrontLoop, f32, &'l RgbImage, Pose, Intrinsics)>,
            w: u32,
        }
        let bands = bands(h);
        let band = h.div_ceil(bands);
        let parts: Vec<(u32, &mut [u8])> = img
            .data
            .chunks_mut((band * w * 3) as usize)
            .enumerate()
            .map(|(b, rows)| (b as u32 * band, rows))
            .collect();
        let shading = Shading {
            renderer: self,
            mesh,
            env,
            n_sub,
            view_dir,
            lp: &lp,
            w,
        };
        on_pool(&shading, parts, |shading, _, (y0, out)| {
            let Shading { renderer, mesh, env, n_sub, view_dir, lp, w } = *shading;
            let (y0, env, n_sub, w) = (*y0, env, n_sub, w);
            let y1 = y0 + (out.len() / (w as usize * 3)) as u32;
            let this = renderer;
            {
                {
                    for y in y0..y1 {
                        for x in 0..w {
                            let i = (y * w + x) as usize;
                            let t = this.tri[i];
                            if t == u32::MAX {
                                continue;
                            }
                            let [b1, b2] = this.bary[i];
                            let b0 = 1.0 - b1 - b2;
                            let (mesh, t, is_subject) = match env {
                                Some(e) if t >= n_sub => (e, t - n_sub, false),
                                _ => (mesh, t, true),
                            };
                            let (atlas, aw, ah) = (
                                &mesh.atlas,
                                mesh.atlas.width as f32,
                                mesh.atlas.height as f32,
                            );
                            let c = &mesh.indices[t as usize * 3..t as usize * 3 + 3];
                            let (i0, i1, i2) = (c[0] as usize, c[1] as usize, c[2] as usize);
                            let u =
                                mesh.uvs[i0][0] * b0 + mesh.uvs[i1][0] * b1 + mesh.uvs[i2][0] * b2;
                            let v =
                                mesh.uvs[i0][1] * b0 + mesh.uvs[i1][1] * b1 + mesh.uvs[i2][1] * b2;
                            let mut col = atlas.sample(u * aw, v * ah);
                            let n = (Vec3::from_array(mesh.normals[i0]) * b0
                                + Vec3::from_array(mesh.normals[i1]) * b1
                                + Vec3::from_array(mesh.normals[i2]) * b2)
                                .normalized();
                            if let Some((l, wgt, frame, to_loop, dk)) =
                                lp.as_ref().filter(|_| is_subject)
                            {
                                let p = Vec3::from_array(mesh.positions[i0]) * b0
                                    + Vec3::from_array(mesh.positions[i1]) * b1
                                    + Vec3::from_array(mesh.positions[i2]) * b2;
                                let pc = to_loop.apply(p);
                                let facing = n.dot((l.pose.position() - p).normalized());
                                if facing > 0.2 {
                                    if let Some((lu, lv)) = l.k.project(pc) {
                                        let (du, dv) = (
                                            lu * dk.width as f32 / l.k.width as f32,
                                            lv * dk.height as f32 / l.k.height as f32,
                                        );
                                        let ld = l.depth.sample_nearest(du, dv);
                                        if ld > 0.0
                                            && (ld - pc.z).abs() < 0.02
                                            && l.k.contains(lu, lv)
                                        {
                                            // Feather towards the clip's edges.
                                            let edge = (lu
                                                .min(l.k.width as f32 - lu)
                                                .min(lv)
                                                .min(l.k.height as f32 - lv)
                                                / 12.0)
                                                .clamp(0.0, 1.0);
                                            let a =
                                                wgt * edge * ((facing - 0.2) / 0.3).clamp(0.0, 1.0);
                                            col = col.lerp(frame.sample(lu, lv), a);
                                        }
                                    }
                                }
                            }
                            let shade = 0.9 + 0.1 * (-n.dot(view_dir)).max(0.0);
                            let col = col * shade;
                            let j = ((y - y0) * w + x) as usize * 3;
                            let f = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                            out[j] = f(col.x);
                            out[j + 1] = f(col.y);
                            out[j + 2] = f(col.z);
                        }
                    }
                }
            }
        });
        img
    }

    /// A soft dark ellipse on the "floor" under the model (y = 0 plane).
    fn contact_shadow(&self, img: &mut RgbImage, mesh: &TexturedMesh, pose: &Pose, k: &Intrinsics) {
        let (lo, hi) = mesh.bounds();
        let c = Vec3::new((lo.x + hi.x) * 0.5, lo.y, (lo.z + hi.z) * 0.5);
        let r = ((hi.x - lo.x).max(hi.z - lo.z)) * 0.62;
        let m2c = pose.inverse();
        // Splat the ellipse by sampling its disc.
        let steps = 48;
        let mut pts = Vec::new();
        for a in 0..steps {
            let ang = a as f32 / steps as f32 * std::f32::consts::TAU;
            pts.push(c + Vec3::new(ang.cos() * r, 0.0, ang.sin() * r));
        }
        let pc: Vec<Option<(f32, f32)>> = pts.iter().map(|p| k.project(m2c.apply(*p))).collect();
        let Some(centre) = k.project(m2c.apply(c)) else {
            return;
        };
        if pc.iter().any(|p| p.is_none()) {
            return;
        }
        let (mut minx, mut maxx, mut miny, mut maxy) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
        for (x, y) in pc.iter().flatten() {
            minx = minx.min(*x);
            maxx = maxx.max(*x);
            miny = miny.min(*y);
            maxy = maxy.max(*y);
        }
        let (rx, ry) = (
            ((maxx - minx) * 0.5).max(1.0),
            ((maxy - miny) * 0.5).max(1.0),
        );
        let (cx, cy) = centre;
        let x0 = (cx - rx).max(0.0) as u32;
        let x1 = (cx + rx).min(self.width as f32 - 1.0).max(0.0) as u32;
        let y0 = (cy - ry).max(0.0) as u32;
        let y1 = (cy + ry).min(self.height as f32 - 1.0).max(0.0) as u32;
        for y in y0..=y1 {
            for x in x0..=x1 {
                let dx = (x as f32 - cx) / rx;
                let dy = (y as f32 - cy) / ry;
                let d = (dx * dx + dy * dy).sqrt();
                if d < 1.0 {
                    let a = 0.55 * (1.0 - d).powi(2);
                    let p = img.get(x, y);
                    img.set(x, y, p.map(|v| (v as f32 * (1.0 - a)) as u8));
                }
            }
        }
    }
}

/// One triangle, ready to be drawn into any rows it touches.
#[derive(Debug, Clone, Copy)]
struct Setup {
    /// Its index among the frame's triangles.
    t: u32,
    /// Its corners on the picture, and one over each corner's depth.
    s: [(f32, f32); 3],
    iz: [f32; 3],
    inv_area: f32,
    /// The pixels it can touch, inside the picture.
    minx: u32,
    maxx: u32,
    miny: u32,
    maxy: u32,
}

/// Set up the triangles of `idx` that face the camera and touch a `w` × `h`
/// picture, in order.
#[allow(clippy::too_many_arguments)]
fn set_up(
    cam: &[Vec3],
    idx: &[u32],
    base: u32,
    tri_base: u32,
    k: &Intrinsics,
    w: u32,
    h: u32,
    out: &mut Vec<Setup>,
) {
    for (t, c) in idx.as_chunks::<3>().0.iter().enumerate() {
        let t = t as u32 + tri_base;
        let p = [
            cam[(c[0] + base) as usize],
            cam[(c[1] + base) as usize],
            cam[(c[2] + base) as usize],
        ];
        if p[0].z < NEAR || p[1].z < NEAR || p[2].z < NEAR {
            continue;
        }
        // Back faces: the model is closed, so they are always hidden; the
        // surroundings are open, and seen from behind they are not drawn.
        if (p[1] - p[0]).cross(p[2] - p[0]).dot(p[0]) >= 0.0 {
            continue;
        }
        let s = p.map(|v| (k.fx * v.x / v.z + k.cx, k.fy * v.y / v.z + k.cy));
        let low = |a: f32, b: f32, c: f32| a.min(b).min(c).floor().max(0.0);
        let high = |a: f32, b: f32, c: f32, most: u32| a.max(b).max(c).ceil().min(most as f32 - 1.0);
        let miny = low(s[0].1, s[1].1, s[2].1);
        let maxy = high(s[0].1, s[1].1, s[2].1, h);
        if miny > maxy {
            continue;
        }
        let minx = low(s[0].0, s[1].0, s[2].0);
        let maxx = high(s[0].0, s[1].0, s[2].0, w);
        if minx > maxx {
            continue;
        }
        let area = (s[1].0 - s[0].0) * (s[2].1 - s[0].1) - (s[2].0 - s[0].0) * (s[1].1 - s[0].1);
        if area.abs() < 1e-9 {
            continue;
        }
        out.push(Setup {
            t,
            s,
            iz: [1.0 / p[0].z, 1.0 / p[1].z, 1.0 / p[2].z],
            inv_area: 1.0 / area,
            minx: minx as u32,
            maxx: maxx as u32,
            miny: miny as u32,
            maxy: maxy as u32,
        });
    }
}

/// [`set_up`] for a whole mesh, in runs of triangles across the pool, joined
/// in the mesh's order — the order two triangles at one depth are settled in.
fn set_up_all(
    cam: &[Vec3],
    idx: &[u32],
    base: u32,
    tri_base: u32,
    k: &Intrinsics,
    (w, h): (u32, u32),
    out: &mut Vec<Setup>,
) {
    /// Triangles a run: enough that a run is worth a thread's attention.
    const RUN: usize = 4096;
    let triangles = idx.len() / 3;
    if triangles <= RUN {
        set_up(cam, idx, base, tri_base, k, w, h, out);
        return;
    }
    struct Mesh<'a> {
        cam: &'a [Vec3],
        idx: &'a [u32],
        base: u32,
        tri_base: u32,
        k: &'a Intrinsics,
        w: u32,
        h: u32,
    }
    let mesh = Mesh { cam, idx, base, tri_base, k, w, h };
    let runs: Vec<Vec<Setup>> = (0..triangles.div_ceil(RUN)).map(|_| Vec::new()).collect();
    let runs = on_pool(&mesh, runs, |mesh, index, run| {
        let from = index * RUN;
        let to = ((index + 1) * RUN).min(mesh.idx.len() / 3);
        set_up(
            mesh.cam,
            &mesh.idx[from * 3..to * 3],
            mesh.base,
            mesh.tri_base + from as u32,
            mesh.k,
            mesh.w,
            mesh.h,
            run,
        );
    });
    for run in runs {
        out.extend(run);
    }
}

/// Draw one triangle into rows `y0..y1` of the picture: `depth`, `tri` and
/// `bary` are those rows.
fn raster_rows(
    tri_setup: &Setup,
    w: u32,
    y0: u32,
    y1: u32,
    depth: &mut [f32],
    tri: &mut [u32],
    bary: &mut [[f32; 2]],
) {
    let Setup { t, s, iz, inv_area, minx, maxx, miny, maxy } = *tri_setup;
    // What of each edge function a row fixes is worked out once a row.
    let (e0x, e0y) = (s[2].0 - s[1].0, s[2].1 - s[1].1);
    let (e1x, e1y) = (s[0].0 - s[2].0, s[0].1 - s[2].1);
    for y in miny.max(y0)..=maxy.min(y1 - 1) {
        let py = y as f32 + 0.5;
        let r0 = e0x * (py - s[1].1);
        let r1 = e1x * (py - s[2].1);
        let row = ((y - y0) * w) as usize;
        for x in minx..=maxx {
            let px = x as f32 + 0.5;
            let w0 = (r0 - (px - s[1].0) * e0y) * inv_area;
            let w1 = (r1 - (px - s[2].0) * e1y) * inv_area;
            let w2 = 1.0 - w0 - w1;
            if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 {
                continue;
            }
            let z = 1.0 / (w0 * iz[0] + w1 * iz[1] + w2 * iz[2]);
            let i = row + x as usize;
            if z < depth[i] {
                depth[i] = z;
                tri[i] = t;
                // Perspective-correct.
                bary[i] = [w1 * iz[1] * z, w2 * iz[2] * z];
            }
        }
    }
}

/// How many bands of rows a picture `h` rows tall is drawn in: a few for
/// each thread, so one busy band does not leave the others waiting on it,
/// and none thinner than eight rows.
fn bands(h: u32) -> u32 {
    (threads() as u32 * 3).min(h / 8).max(1)
}

/// The threads a frame is drawn on: the machine's, up to eight.
fn threads() -> usize {
    static THREADS: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *THREADS.get_or_init(|| {
        std::thread::available_parallelism()
            .map(std::num::NonZero::get)
            .unwrap_or(2)
            .min(8)
    })
}

/// Run `run` over each of `parts`, on the framework's raster pool: threads
/// that are already there and already warm. Two `thread::scope`s a frame
/// started and joined up to sixteen threads sixty times a second.
fn on_pool<C: Sync, T: Send>(context: &C, parts: Vec<T>, run: fn(&C, usize, &mut T)) -> Vec<T> {
    struct Job<'a, C, T> {
        context: &'a C,
        parts: Vec<std::sync::Mutex<T>>,
        run: fn(&C, usize, &mut T),
    }
    fn part<C: Sync, T: Send>(job: &Job<'_, C, T>, index: usize) {
        // Each part is taken once, by whichever thread claims its index.
        let mut part = job.parts[index]
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        (job.run)(job.context, index, &mut part);
    }
    let count = parts.len();
    let job = Job {
        context,
        parts: parts.into_iter().map(std::sync::Mutex::new).collect(),
        run,
    };
    vieww_paint::native::raster_pool::run_chunks(&job, count, threads().min(count), part::<C, T>);
    job.parts
        .into_iter()
        .map(|part| part.into_inner().unwrap_or_else(std::sync::PoisonError::into_inner))
        .collect()
}
