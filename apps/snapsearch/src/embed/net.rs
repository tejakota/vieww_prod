//! The two CLIP towers, as plain arithmetic over `f32` slices.
//!
//! A CLIP forward pass is a small set of operations — a linear map, a layer
//! norm, scaled dot-product attention, a GELU — repeated a dozen times. They
//! are written out here over one matrix-multiply kernel (`matrixmultiply`,
//! which has NEON and AVX paths) rather than through a tensor framework:
//! the whole model then builds for Android and iOS with no C toolchain, the
//! binary grows by kilobytes, and weights can stay half-precision on disk
//! until the moment they are used (see [`super::pack::Weights`]).
//!
//! The layout follows Hugging Face's `CLIPModel` tensor names exactly, so any
//! model published in that layout loads: OpenAI CLIP, TinyCLIP, and others.

use std::sync::Arc;

use super::pack::{Pack, Weights};

/// The MLP non-linearity. OpenAI's CLIP uses the sigmoid approximation;
/// OpenCLIP- and TinyCLIP-trained models use the exact one. Using the wrong
/// one still returns plausible vectors — just worse ones.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    Gelu,
    QuickGelu,
}

impl Act {
    fn apply(self, xs: &mut [f32]) {
        match self {
            Self::QuickGelu => {
                for x in xs {
                    *x *= 1.0 / (1.0 + (-1.702 * *x).exp());
                }
            }
            Self::Gelu => {
                for x in xs {
                    *x = 0.5 * *x * (1.0 + erf(*x * std::f32::consts::FRAC_1_SQRT_2));
                }
            }
        }
    }
}

/// The error function (Abramowitz & Stegun 7.1.26, |error| < 1.5e-7).
fn erf(x: f32) -> f32 {
    let sign = x.signum();
    let x = x.abs();
    let t = 1.0 / (1.0 + 0.327_591_1 * x);
    let poly = ((((1.061_405_4 * t - 1.453_152_1) * t + 1.421_413_8) * t - 0.284_496_72) * t
        + 0.254_829_6)
        * t;
    sign * (1.0 - poly * (-x * x).exp())
}

/// `c (m×n) = a (m×k) · b (k×n)`, with explicit strides so a transposed or
/// per-head view needs no copy.
#[allow(clippy::too_many_arguments)]
fn matmul(
    m: usize,
    k: usize,
    n: usize,
    a: &[f32],
    (a_off, a_rs, a_cs): (usize, usize, usize),
    b: &[f32],
    (b_off, b_rs, b_cs): (usize, usize, usize),
    beta: f32,
    c: &mut [f32],
    (c_off, c_rs, c_cs): (usize, usize, usize),
) {
    if m == 0 || k == 0 || n == 0 {
        return;
    }
    // Every index the kernel will touch, checked before the unsafe call.
    let last = |off: usize, rows: usize, rs: usize, cols: usize, cs: usize| {
        off + (rows - 1) * rs + (cols - 1) * cs
    };
    assert!(last(a_off, m, a_rs, k, a_cs) < a.len(), "matmul: a out of bounds");
    assert!(last(b_off, k, b_rs, n, b_cs) < b.len(), "matmul: b out of bounds");
    assert!(last(c_off, m, c_rs, n, c_cs) < c.len(), "matmul: c out of bounds");
    // SAFETY: the three asserts above bound every element the strides reach,
    // and `c` is a unique borrow that does not alias `a` or `b`.
    unsafe {
        matrixmultiply::sgemm(
            m,
            k,
            n,
            1.0,
            a.as_ptr().add(a_off),
            a_rs as isize,
            a_cs as isize,
            b.as_ptr().add(b_off),
            b_rs as isize,
            b_cs as isize,
            beta,
            c.as_mut_ptr().add(c_off),
            c_rs as isize,
            c_cs as isize,
        );
    }
}

/// `y = x · Wᵀ + b`, with `W` stored `[out, inp]` as PyTorch stores it.
pub struct Linear {
    w: Weights,
    b: Option<Arc<Vec<f32>>>,
    inp: usize,
    out: usize,
}

impl Linear {
    fn load(pack: &Arc<Pack>, name: &str, bias: bool, lean: bool) -> Result<Self, String> {
        let weight = format!("{name}.weight");
        let shape = pack.shape(&weight)?;
        let out = *shape.first().ok_or_else(|| format!("{weight} has no shape"))?;
        let inp: usize = shape[1..].iter().product();
        let b = if bias {
            let b = pack.read(&format!("{name}.bias"))?;
            if b.len() != out {
                return Err(format!("{name}.bias does not match its weight"));
            }
            Some(Arc::new(b))
        } else {
            None
        };
        Ok(Self { w: pack.weights(&weight, lean)?, b, inp, out })
    }

    /// `rows × inp` in, `rows × out` out.
    fn apply(&self, x: &[f32], rows: usize, y: &mut Vec<f32>, scratch: &mut Vec<f32>) {
        debug_assert_eq!(x.len(), rows * self.inp);
        y.clear();
        match &self.b {
            Some(b) => {
                for _ in 0..rows {
                    y.extend_from_slice(b);
                }
            }
            None => y.resize(rows * self.out, 0.0),
        }
        let (inp, out) = (self.inp, self.out);
        self.w.with(scratch, |w| {
            // Wᵀ as a strided view: element (i, j) of the k×n operand is
            // w[j * inp + i].
            matmul(rows, inp, out, x, (0, inp, 1), w, (0, 1, inp), 1.0, y, (0, out, 1));
        });
    }
}

struct Norm {
    g: Vec<f32>,
    b: Vec<f32>,
}

impl Norm {
    fn load(pack: &Pack, name: &str) -> Result<Self, String> {
        let g = pack.read(&format!("{name}.weight"))?;
        let b = pack.read(&format!("{name}.bias"))?;
        if g.len() != b.len() || g.is_empty() {
            return Err(format!("{name} is not a layer norm"));
        }
        Ok(Self { g, b })
    }

    fn apply(&self, x: &[f32], y: &mut Vec<f32>) {
        let d = self.g.len();
        y.clear();
        for row in x.chunks_exact(d) {
            let mean = row.iter().sum::<f32>() / d as f32;
            let var = row.iter().map(|v| (v - mean) * (v - mean)).sum::<f32>() / d as f32;
            let inv = 1.0 / (var + 1e-5).sqrt();
            y.extend(
                row.iter()
                    .zip(&self.g)
                    .zip(&self.b)
                    .map(|((v, g), b)| (v - mean) * inv * g + b),
            );
        }
    }
}

/// Buffers one forward pass reuses, so a pass allocates once and not per
/// layer.
#[derive(Default)]
struct Scratch {
    h: Vec<f32>,
    q: Vec<f32>,
    k: Vec<f32>,
    v: Vec<f32>,
    ctx: Vec<f32>,
    scores: Vec<f32>,
    o: Vec<f32>,
    wide: Vec<f32>,
    w: Vec<f32>,
}

/// One pre-norm transformer block.
struct Block {
    ln1: Norm,
    q: Linear,
    k: Linear,
    v: Linear,
    o: Linear,
    ln2: Norm,
    fc1: Linear,
    fc2: Linear,
}

impl Block {
    fn load(pack: &Arc<Pack>, prefix: &str, lean: bool) -> Result<Self, String> {
        let lin = |name: &str| Linear::load(pack, &format!("{prefix}.{name}"), true, lean);
        Ok(Self {
            ln1: Norm::load(pack, &format!("{prefix}.layer_norm1"))?,
            q: lin("self_attn.q_proj")?,
            k: lin("self_attn.k_proj")?,
            v: lin("self_attn.v_proj")?,
            o: lin("self_attn.out_proj")?,
            ln2: Norm::load(pack, &format!("{prefix}.layer_norm2"))?,
            fc1: lin("mlp.fc1")?,
            fc2: lin("mlp.fc2")?,
        })
    }

    /// `x` is `t × d`, updated in place.
    fn forward(&self, x: &mut [f32], t: usize, heads: usize, causal: bool, act: Act, s: &mut Scratch) {
        let d = x.len() / t;
        let hd = d / heads;
        let scale = 1.0 / (hd as f32).sqrt();

        self.ln1.apply(x, &mut s.h);
        self.q.apply(&s.h, t, &mut s.q, &mut s.w);
        self.k.apply(&s.h, t, &mut s.k, &mut s.w);
        self.v.apply(&s.h, t, &mut s.v, &mut s.w);

        s.ctx.clear();
        s.ctx.resize(t * d, 0.0);
        s.scores.clear();
        s.scores.resize(t * t, 0.0);
        for head in 0..heads {
            let off = head * hd;
            // scores = Q_h · K_hᵀ, each a strided t×hd view into the t×d rows.
            matmul(t, hd, t, &s.q, (off, d, 1), &s.k, (off, 1, d), 0.0, &mut s.scores, (0, t, 1));
            for (i, row) in s.scores.chunks_exact_mut(t).enumerate() {
                let visible = if causal { i + 1 } else { t };
                let mut max = f32::NEG_INFINITY;
                for v in &mut row[..visible] {
                    *v *= scale;
                    max = max.max(*v);
                }
                let mut sum = 0.0;
                for v in &mut row[..visible] {
                    *v = (*v - max).exp();
                    sum += *v;
                }
                for v in &mut row[..visible] {
                    *v /= sum;
                }
                // A token never attends to one after it.
                row[visible..].fill(0.0);
            }
            matmul(t, t, hd, &s.scores, (0, t, 1), &s.v, (off, d, 1), 0.0, &mut s.ctx, (off, d, 1));
        }
        self.o.apply(&s.ctx, t, &mut s.o, &mut s.w);
        for (x, o) in x.iter_mut().zip(&s.o) {
            *x += o;
        }

        self.ln2.apply(x, &mut s.h);
        self.fc1.apply(&s.h, t, &mut s.wide, &mut s.w);
        act.apply(&mut s.wide);
        self.fc2.apply(&s.wide, t, &mut s.o, &mut s.w);
        for (x, o) in x.iter_mut().zip(&s.o) {
            *x += o;
        }
    }
}

fn load_blocks(pack: &Arc<Pack>, prefix: &str, lean: bool) -> Result<Vec<Block>, String> {
    let mut blocks = Vec::new();
    while pack.has(&format!("{prefix}.{}.layer_norm1.weight", blocks.len())) {
        blocks.push(Block::load(pack, &format!("{prefix}.{}", blocks.len()), lean)?);
    }
    if blocks.is_empty() {
        return Err(format!("the model has no layers under {prefix}"));
    }
    Ok(blocks)
}

fn unit(mut v: Vec<f32>) -> Vec<f32> {
    super::normalize(&mut v);
    v
}

/// What the weights alone do not say.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Spec {
    pub text_heads: usize,
    pub vision_heads: usize,
    pub act: Act,
}

/// The image tower: pixels → a unit vector in the shared space.
pub struct Vision {
    patch: Linear,
    class: Vec<f32>,
    position: Vec<f32>,
    pre: Norm,
    blocks: Vec<Block>,
    post: Norm,
    project: Linear,
    heads: usize,
    act: Act,
    /// Side of the square the tower expects, in pixels.
    pub image: usize,
    patch_px: usize,
}

impl Vision {
    pub fn load(pack: &Arc<Pack>, spec: Spec, lean: bool) -> Result<Self, String> {
        let p = "vision_model";
        let patch_name = format!("{p}.embeddings.patch_embedding");
        let shape = pack.shape(&format!("{patch_name}.weight"))?;
        let [width, 3, patch_px, _] = shape[..] else {
            return Err("the patch embedding is not a 3-channel convolution".into());
        };
        let position = pack.read(&format!("{p}.embeddings.position_embedding.weight"))?;
        let tokens = position.len() / width;
        let grid = (tokens.saturating_sub(1) as f64).sqrt().round() as usize;
        if grid * grid + 1 != tokens || width % spec.vision_heads != 0 {
            return Err("the vision tower's shapes do not describe a square ViT".into());
        }
        // Layer names differ by one historical typo; accept either.
        let pre = [format!("{p}.pre_layrnorm"), format!("{p}.pre_layernorm")]
            .iter()
            .find(|n| pack.has(&format!("{n}.weight")))
            .cloned()
            .ok_or("the vision tower has no pre-norm")?;
        Ok(Self {
            patch: Linear::load(pack, &patch_name, false, lean)?,
            class: pack.read(&format!("{p}.embeddings.class_embedding"))?,
            position,
            pre: Norm::load(pack, &pre)?,
            blocks: load_blocks(pack, &format!("{p}.encoder.layers"), lean)?,
            post: Norm::load(pack, &format!("{p}.post_layernorm"))?,
            project: Linear::load(pack, "visual_projection", false, lean)?,
            heads: spec.vision_heads,
            act: spec.act,
            image: grid * patch_px,
            patch_px,
        })
    }

    /// The projection's width — the dimension of the shared space.
    #[must_use]
    pub fn dim(&self) -> usize {
        self.project.out
    }

    /// `chw` is `3 × image × image`, already normalised.
    #[must_use]
    pub fn embed(&self, chw: &[f32]) -> Vec<f32> {
        let (side, p) = (self.image, self.patch_px);
        assert_eq!(chw.len(), 3 * side * side, "the image tensor has the wrong size");
        let grid = side / p;
        let width = self.class.len();
        let mut s = Scratch::default();

        // Each patch flattened in (channel, y, x) order — the order the
        // convolution's weight is stored in — so the conv is one matmul.
        let mut patches = Vec::with_capacity(grid * grid * 3 * p * p);
        for gy in 0..grid {
            for gx in 0..grid {
                for c in 0..3 {
                    for y in 0..p {
                        let row = c * side * side + (gy * p + y) * side + gx * p;
                        patches.extend_from_slice(&chw[row..row + p]);
                    }
                }
            }
        }
        let mut embedded = Vec::new();
        self.patch.apply(&patches, grid * grid, &mut embedded, &mut s.w);

        let t = grid * grid + 1;
        let mut x = Vec::with_capacity(t * width);
        x.extend_from_slice(&self.class);
        x.extend_from_slice(&embedded);
        for (v, pos) in x.iter_mut().zip(&self.position) {
            *v += pos;
        }

        let mut normed = Vec::new();
        self.pre.apply(&x, &mut normed);
        for block in &self.blocks {
            block.forward(&mut normed, t, self.heads, false, self.act, &mut s);
        }
        let mut pooled = Vec::new();
        self.post.apply(&normed[..width], &mut pooled);
        let mut out = Vec::new();
        self.project.apply(&pooled, 1, &mut out, &mut s.w);
        unit(out)
    }
}

/// The text tower: token ids → a unit vector in the shared space.
pub struct Text {
    pack: Arc<Pack>,
    position: Vec<f32>,
    blocks: Vec<Block>,
    last: Norm,
    project: Linear,
    heads: usize,
    act: Act,
    width: usize,
    /// How many tokens the tower was trained to read.
    pub context: usize,
}

const TOKENS: &str = "text_model.embeddings.token_embedding.weight";

impl Text {
    pub fn load(pack: &Arc<Pack>, spec: Spec, lean: bool) -> Result<Self, String> {
        let p = "text_model";
        let [_, width] = pack.shape(TOKENS)?[..] else {
            return Err("the token table is not a table".into());
        };
        let position = pack.read(&format!("{p}.embeddings.position_embedding.weight"))?;
        if width == 0 || width % spec.text_heads != 0 {
            return Err("the text tower's width does not divide into its heads".into());
        }
        Ok(Self {
            pack: pack.clone(),
            context: position.len() / width,
            position,
            blocks: load_blocks(pack, &format!("{p}.encoder.layers"), lean)?,
            last: Norm::load(pack, &format!("{p}.final_layer_norm"))?,
            project: Linear::load(pack, "text_projection", false, lean)?,
            heads: spec.text_heads,
            act: spec.act,
            width,
        })
    }

    #[must_use]
    pub fn dim(&self) -> usize {
        self.project.out
    }

    /// `ids` ends with the end-of-text token; its position is the pooled one.
    ///
    /// Only the tokens actually present are run. Attention here is causal —
    /// no token sees one after it — so the padding a 77-wide batch would
    /// carry cannot change the answer, and a five-word query costs a tenth
    /// of a full context.
    #[must_use]
    pub fn embed(&self, ids: &[u32]) -> Vec<f32> {
        let t = ids.len().min(self.context);
        if t == 0 {
            return vec![0.0; self.dim()];
        }
        let mut x = Vec::with_capacity(t * self.width);
        for id in &ids[..t] {
            // The table stays packed: one row per token is decoded, never
            // the whole 49k-row matrix.
            if self.pack.read_row(TOKENS, *id as usize, &mut x).is_err() {
                x.resize(x.len() + self.width, 0.0);
            }
        }
        for (v, pos) in x.iter_mut().zip(&self.position) {
            *v += pos;
        }
        let mut s = Scratch::default();
        for block in &self.blocks {
            block.forward(&mut x, t, self.heads, true, self.act, &mut s);
        }
        let mut pooled = Vec::new();
        self.last.apply(&x[(t - 1) * self.width..], &mut pooled);
        let mut out = Vec::new();
        self.project.apply(&pooled, 1, &mut out, &mut s.w);
        unit(out)
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::super::pack::{write, Bytes};
    use super::*;

    /// A deterministic stand-in for trained weights: small, non-degenerate,
    /// reproducible.
    fn noise(seed: &mut u64, n: usize, scale: f32) -> Vec<f32> {
        (0..n)
            .map(|_| {
                *seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
                ((*seed >> 40) as f32 / (1u64 << 24) as f32 - 0.5) * 2.0 * scale
            })
            .collect()
    }

    /// A complete two-tower model in the published tensor layout: 16-pixel
    /// images in 8-pixel patches, width 16, two layers a side.
    pub fn tiny_model(half: bool) -> Vec<u8> {
        let (d, wide, proj, vocab, ctx, patch, grid) = (16usize, 32usize, 8usize, 49408usize, 12usize, 8usize, 2usize);
        type Add<'a> = &'a mut dyn FnMut(String, Vec<usize>, f32, &mut u64);
        let mut seed = 7u64;
        let mut t: Vec<(String, Vec<usize>, Vec<f32>)> = Vec::new();
        let mut add = |name: String, shape: Vec<usize>, scale: f32, seed: &mut u64| {
            let n = shape.iter().product();
            t.push((name, shape, noise(seed, n, scale)));
        };
        let tower = |p: &str, add: Add<'_>, seed: &mut u64| {
            for l in 0..2 {
                let b = format!("{p}.encoder.layers.{l}");
                for name in ["q_proj", "k_proj", "v_proj", "out_proj"] {
                    add(format!("{b}.self_attn.{name}.weight"), vec![d, d], 0.3, seed);
                    add(format!("{b}.self_attn.{name}.bias"), vec![d], 0.1, seed);
                }
                for ln in ["layer_norm1", "layer_norm2"] {
                    add(format!("{b}.{ln}.weight"), vec![d], 1.0, seed);
                    add(format!("{b}.{ln}.bias"), vec![d], 0.1, seed);
                }
                add(format!("{b}.mlp.fc1.weight"), vec![wide, d], 0.3, seed);
                add(format!("{b}.mlp.fc1.bias"), vec![wide], 0.1, seed);
                add(format!("{b}.mlp.fc2.weight"), vec![d, wide], 0.3, seed);
                add(format!("{b}.mlp.fc2.bias"), vec![d], 0.1, seed);
            }
        };
        add("text_model.embeddings.token_embedding.weight".into(), vec![vocab, d], 0.5, &mut seed);
        add("text_model.embeddings.position_embedding.weight".into(), vec![ctx, d], 0.5, &mut seed);
        tower("text_model", &mut add, &mut seed);
        add("text_model.final_layer_norm.weight".into(), vec![d], 1.0, &mut seed);
        add("text_model.final_layer_norm.bias".into(), vec![d], 0.1, &mut seed);
        add("text_projection.weight".into(), vec![proj, d], 0.5, &mut seed);
        add("vision_model.embeddings.class_embedding".into(), vec![d], 0.5, &mut seed);
        add("vision_model.embeddings.patch_embedding.weight".into(), vec![d, 3, patch, patch], 0.2, &mut seed);
        add("vision_model.embeddings.position_embedding.weight".into(), vec![grid * grid + 1, d], 0.5, &mut seed);
        for ln in ["pre_layrnorm", "post_layernorm"] {
            add(format!("vision_model.{ln}.weight"), vec![d], 1.0, &mut seed);
            add(format!("vision_model.{ln}.bias"), vec![d], 0.1, &mut seed);
        }
        tower("vision_model", &mut add, &mut seed);
        add("visual_projection.weight".into(), vec![proj, d], 0.5, &mut seed);
        write(
            &t,
            &[("config", r#"{"text_config":{"num_attention_heads":4,"hidden_act":"gelu"},"vision_config":{"num_attention_heads":4,"hidden_act":"gelu"}}"#)],
            half,
        )
    }

    const SPEC: Spec = Spec { text_heads: 4, vision_heads: 4, act: Act::Gelu };

    fn open(half: bool) -> Arc<Pack> {
        Arc::new(Pack::open(Bytes::Owned(Arc::new(tiny_model(half)))).unwrap())
    }

    fn close(a: &[f32], b: &[f32], tol: f32) -> bool {
        a.len() == b.len() && a.iter().zip(b).all(|(x, y)| (x - y).abs() <= tol)
    }

    #[test]
    fn erf_matches_known_values() {
        for (x, want) in [(0.0, 0.0), (0.5, 0.520_499_9), (1.0, 0.842_700_8), (-2.0, -0.995_322_3)] {
            assert!((erf(x) - want).abs() < 1e-6, "erf({x})");
        }
    }

    /// The strided kernel against the textbook triple loop, on the exact
    /// shapes attention uses.
    #[test]
    fn a_linear_layer_matches_the_naive_sum() {
        let mut seed = 3;
        let (rows, inp, out) = (5, 7, 4);
        let w = noise(&mut seed, out * inp, 1.0);
        let b = noise(&mut seed, out, 1.0);
        let x = noise(&mut seed, rows * inp, 1.0);
        let bytes = write(
            &[("l.weight".into(), vec![out, inp], w.clone()), ("l.bias".into(), vec![out], b.clone())],
            &[],
            false,
        );
        let pack = Arc::new(Pack::open(Bytes::Owned(Arc::new(bytes))).unwrap());
        let mut want = Vec::new();
        for r in 0..rows {
            for o in 0..out {
                want.push(b[o] + (0..inp).map(|i| x[r * inp + i] * w[o * inp + i]).sum::<f32>());
            }
        }
        for lean in [false, true] {
            let mut y = Vec::new();
            Linear::load(&pack, "l", true, lean).unwrap().apply(&x, rows, &mut y, &mut Vec::new());
            assert!(close(&y, &want, 1e-5), "lean={lean}");
        }
    }

    /// Attention written the slow, obvious way — per head, per token pair —
    /// must agree with the strided version, causal and not.
    #[test]
    fn a_block_matches_attention_written_out_longhand() {
        let pack = open(false);
        let block = Block::load(&pack, "text_model.encoder.layers.0", false).unwrap();
        let (t, d, heads) = (5usize, 16usize, 4usize);
        let hd = d / heads;
        let mut seed = 11;
        let x0 = noise(&mut seed, t * d, 1.0);
        let lin = |name: &str, x: &[f32], rows: usize| {
            let w = pack.read(&format!("text_model.encoder.layers.0.{name}.weight")).unwrap();
            let b = pack.read(&format!("text_model.encoder.layers.0.{name}.bias")).unwrap();
            let (out, inp) = (b.len(), w.len() / b.len());
            let mut y = Vec::new();
            for r in 0..rows {
                for o in 0..out {
                    y.push(b[o] + (0..inp).map(|i| x[r * inp + i] * w[o * inp + i]).sum::<f32>());
                }
            }
            y
        };
        for causal in [false, true] {
            let mut h = Vec::new();
            block.ln1.apply(&x0, &mut h);
            let (q, k, v) = (lin("self_attn.q_proj", &h, t), lin("self_attn.k_proj", &h, t), lin("self_attn.v_proj", &h, t));
            let mut ctx = vec![0.0; t * d];
            for head in 0..heads {
                for i in 0..t {
                    let n = if causal { i + 1 } else { t };
                    let logits: Vec<f32> = (0..n)
                        .map(|j| {
                            (0..hd).map(|c| q[i * d + head * hd + c] * k[j * d + head * hd + c]).sum::<f32>()
                                / (hd as f32).sqrt()
                        })
                        .collect();
                    let z: f32 = logits.iter().map(|l| l.exp()).sum();
                    for (j, l) in logits.iter().enumerate() {
                        for c in 0..hd {
                            ctx[i * d + head * hd + c] += l.exp() / z * v[j * d + head * hd + c];
                        }
                    }
                }
            }
            let attn = lin("self_attn.out_proj", &ctx, t);
            let mut x: Vec<f32> = x0.iter().zip(&attn).map(|(a, b)| a + b).collect();
            block.ln2.apply(&x.clone(), &mut h);
            let mut wide = lin("mlp.fc1", &h, t);
            Act::Gelu.apply(&mut wide);
            let mlp = lin("mlp.fc2", &wide, t);
            for (a, b) in x.iter_mut().zip(&mlp) {
                *a += b;
            }

            let mut got = x0.clone();
            block.forward(&mut got, t, heads, causal, Act::Gelu, &mut Scratch::default());
            assert!(close(&got, &x, 1e-4), "causal={causal}");
        }
    }

    #[test]
    fn both_towers_return_unit_vectors_of_the_shared_width() {
        let pack = open(false);
        let vision = Vision::load(&pack, SPEC, false).unwrap();
        let text = Text::load(&pack, SPEC, false).unwrap();
        assert_eq!((vision.image, vision.dim(), text.dim(), text.context), (16, 8, 8, 12));
        let mut seed = 5;
        let image = vision.embed(&noise(&mut seed, 3 * 16 * 16, 1.0));
        let words = text.embed(&[49406, 320, 2368, 49407]);
        for v in [&image, &words] {
            assert_eq!(v.len(), 8);
            assert!((v.iter().map(|x| x * x).sum::<f32>() - 1.0).abs() < 1e-4);
        }
    }

    #[test]
    fn different_inputs_land_in_different_places() {
        let pack = open(false);
        let text = Text::load(&pack, SPEC, false).unwrap();
        let a = text.embed(&[49406, 320, 2368, 49407]);
        let b = text.embed(&[49406, 320, 1929, 49407]);
        assert!(!close(&a, &b, 1e-3));
        assert!(close(&a, &text.embed(&[49406, 320, 2368, 49407]), 0.0), "the same input twice");
    }

    /// Low-memory mode and half-precision storage must not change the answer
    /// beyond rounding.
    #[test]
    fn packed_and_half_precision_weights_agree_with_full_precision() {
        let full = open(false);
        let half = open(true);
        let mut seed = 9;
        let pixels = noise(&mut seed, 3 * 16 * 16, 1.0);
        let want = Vision::load(&full, SPEC, false).unwrap().embed(&pixels);
        assert!(close(&Vision::load(&full, SPEC, true).unwrap().embed(&pixels), &want, 1e-5));
        assert!(close(&Vision::load(&half, SPEC, true).unwrap().embed(&pixels), &want, 2e-2));
        let ids = [49406, 1125, 539, 49407];
        let want = Text::load(&full, SPEC, false).unwrap().embed(&ids);
        assert!(close(&Text::load(&half, SPEC, true).unwrap().embed(&ids), &want, 2e-2));
    }

    #[test]
    fn a_model_missing_a_tensor_is_refused_with_its_name() {
        let pack = Arc::new(
            Pack::open(Bytes::Owned(Arc::new(write(
                &[("text_model.embeddings.token_embedding.weight".into(), vec![4, 2], vec![0.0; 8])],
                &[],
                false,
            ))))
            .unwrap(),
        );
        let err = Text::load(&pack, SPEC, false).err().unwrap();
        assert!(err.contains("position_embedding"), "{err}");
    }
}
