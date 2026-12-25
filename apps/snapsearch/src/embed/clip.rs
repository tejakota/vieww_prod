//! The semantic encoder: a CLIP model, run on the device.
//!
//! This is the backend that makes the app's premise work — finding a photo by
//! what it *depicts*. Images and text go through CLIP's two towers into one
//! space, which is exactly the joint space [`super::EmbeddingIndex`] wants.
//! No photo and no query leaves the phone: there is no network call anywhere
//! in this path.
//!
//! # Which model
//!
//! Phone builds carry **TinyCLIP ViT-40M/32 + Text-19M** (Microsoft, MIT
//! licence, trained on LAION-400M; about 60% zero-shot ImageNet top-1, where
//! OpenAI's ViT-B/32 is 63%) at half the compute and — stored as f16 — about
//! 170 MB instead of 600 MB. `build.rs` fetches and packs it; see there.
//!
//! Any model in Hugging Face's `CLIPModel` layout loads, so a desktop run can
//! point [`MODEL_DIR_ENV`] at OpenAI's ViT-B/32 or anything else:
//!
//! ```console
//! ./scripts/fetch-clip.sh
//! SNAPSEARCH_CLIP_DIR=models/clip cargo run
//! ```
//!
//! # Cost
//!
//! One image is roughly 2 GMACs: a few hundred milliseconds on one phone
//! core. Indexing a camera roll is therefore a background job on the pool
//! (`library::Loader`), cached per file so it happens once. A text query runs
//! only its own tokens through a six-layer tower and takes milliseconds.

use std::path::Path;
use std::sync::{Arc, OnceLock};

use vieww::foundation::json::Json;

use super::net::{Act, Spec, Text, Vision};
use super::pack::{Bytes, Pack};
use super::{bpe, normalize, Embedder};
use crate::photo::Image_;

/// The channel statistics CLIP was trained against. These are not
/// ImageNet's, and using ImageNet's by mistake degrades similarity silently.
const MEAN: [f32; 3] = [0.481_454_7, 0.457_827_5, 0.408_210_7];
const STD: [f32; 3] = [0.268_629_5, 0.261_302_6, 0.275_777_1];

/// A directory holding `model.safetensors` and `config.json`.
pub const MODEL_DIR_ENV: &str = "SNAPSEARCH_CLIP_DIR";

/// The model compiled into this build, when `build.rs` packed one.
#[cfg(snapsearch_bundled_model)]
static BUNDLED: &[u8] = include_bytes!(env!("SNAPSEARCH_MODEL_PACK"));

pub struct ClipEmbedder {
    pack: Arc<Pack>,
    spec: Spec,
    lean: bool,
    dim: usize,
    name: &'static str,
    // Each tower is built the first time it is needed, on the thread that
    // needs it: the image tower by the indexing workers, the text tower by
    // the first query. Startup pays for neither.
    vision: OnceLock<Result<Vision, String>>,
    text: OnceLock<Result<Text, String>>,
}

impl std::fmt::Debug for ClipEmbedder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ClipEmbedder")
            .field("name", &self.name)
            .field("dim", &self.dim)
            .field("lean", &self.lean)
            .finish()
    }
}

impl ClipEmbedder {
    /// The model this build carries, if it carries one.
    pub fn bundled(lean: bool) -> Result<Self, String> {
        #[cfg(snapsearch_bundled_model)]
        {
            Self::from_pack(Pack::open(Bytes::Static(BUNDLED))?, None, lean)
        }
        #[cfg(not(snapsearch_bundled_model))]
        {
            let _ = lean;
            Err("this build carries no model".into())
        }
    }

    /// Load from the directory named by `SNAPSEARCH_CLIP_DIR`.
    pub fn from_env() -> Result<Self, String> {
        let dir = std::env::var(MODEL_DIR_ENV).map_err(|_| format!("{MODEL_DIR_ENV} is not set"))?;
        Self::load(dir)
    }

    /// Load a model directory: `model.safetensors`, and `config.json` beside
    /// it when the weights do not carry their own.
    pub fn load(dir: impl AsRef<Path>) -> Result<Self, String> {
        let dir = dir.as_ref();
        let weights = dir.join("model.safetensors");
        let bytes = std::fs::read(&weights).map_err(|e| format!("{}: {e}", weights.display()))?;
        let config = std::fs::read_to_string(dir.join("config.json")).ok();
        Self::from_pack(Pack::open(Bytes::Owned(Arc::new(bytes)))?, config.as_deref(), false)
    }

    /// From weights already in memory.
    pub fn from_bytes(bytes: Vec<u8>, config: Option<&str>, lean: bool) -> Result<Self, String> {
        Self::from_pack(Pack::open(Bytes::Owned(Arc::new(bytes)))?, config, lean)
    }

    fn from_pack(pack: Pack, config: Option<&str>, lean: bool) -> Result<Self, String> {
        let config = config.map(str::to_string).or_else(|| pack.meta.get("config").cloned());
        let config = match &config {
            Some(text) => Json::parse(text).map_err(|e| format!("config.json: {e:?}"))?,
            None => Json::Null,
        };
        let width = |name: &str| -> Result<usize, String> {
            pack.shape(name)?.first().copied().ok_or_else(|| format!("{name} has no shape"))
        };
        let text_width = width("text_model.final_layer_norm.weight")?;
        let vision_width = width("vision_model.post_layernorm.weight")?;
        let field = |tower: &str, key: &str| config.get(tower).and_then(|t| t.get(key)).cloned();
        // CLIP's convention where a config does not say: 64 dimensions a
        // head, and OpenAI's sigmoid GELU.
        let heads = |tower: &str, width: usize| {
            field(tower, "num_attention_heads")
                .and_then(|v| v.as_usize())
                .filter(|h| *h > 0 && width.is_multiple_of(*h))
                .unwrap_or((width / 64).max(1))
        };
        let act = match field("vision_config", "hidden_act").as_ref().and_then(Json::as_str) {
            Some("gelu") => Act::Gelu,
            _ => Act::QuickGelu,
        };
        let spec = Spec {
            text_heads: heads("text_config", text_width),
            vision_heads: heads("vision_config", vision_width),
            act,
        };
        let dim = width("visual_projection.weight")?;
        if width("text_projection.weight")? != dim {
            return Err("the two towers project to different widths".into());
        }
        // Part of every cache key, so vectors from one model are never read
        // back as another's. Leaked once per process: there is one model.
        let name = pack.meta.get("name").map_or("CLIP", String::as_str);
        let name: &'static str = Box::leak(name.to_string().into_boxed_str());
        Ok(Self {
            pack: Arc::new(pack),
            spec,
            lean,
            dim,
            name,
            vision: OnceLock::new(),
            text: OnceLock::new(),
        })
    }

    fn vision(&self) -> Option<&Vision> {
        self.vision
            .get_or_init(|| {
                Vision::load(&self.pack, self.spec, self.lean)
                    .inspect_err(|e| eprintln!("snapsearch: the image tower did not load: {e}"))
            })
            .as_ref()
            .ok()
    }

    fn text(&self) -> Option<&Text> {
        self.text
            .get_or_init(|| {
                Text::load(&self.pack, self.spec, self.lean)
                    .inspect_err(|e| eprintln!("snapsearch: the text tower did not load: {e}"))
            })
            .as_ref()
            .ok()
    }

    /// Build both towers now and report whether the model is usable. Called
    /// off the frame thread before the model is trusted with a library.
    pub fn check(&self) -> Result<(), String> {
        self.vision.get_or_init(|| Vision::load(&self.pack, self.spec, self.lean));
        self.text.get_or_init(|| Text::load(&self.pack, self.spec, self.lean));
        match (self.vision.get(), self.text.get()) {
            (Some(Err(e)), _) | (_, Some(Err(e))) => Err(e.clone()),
            _ => Ok(()),
        }
    }
}

/// RGBA8 → the normalised `3 × side × side` tensor CLIP expects: the centre
/// square of the photo, scaled with an area average so a 12-megapixel
/// original and its thumbnail land on nearly the same vector.
#[must_use]
pub fn pixel_values(image: &Image_, side: usize) -> Vec<f32> {
    let (w, h) = (image.width() as usize, image.height() as usize);
    let mut out = vec![0f32; 3 * side * side];
    if w == 0 || h == 0 || side == 0 {
        return out;
    }
    let px = image.pixels();
    let crop = w.min(h);
    let (x0, y0) = ((w - crop) / 2, (h - crop) / 2);
    let step = crop as f32 / side as f32;
    let plane = side * side;
    for dy in 0..side {
        let top = y0 as f32 + dy as f32 * step;
        for dx in 0..side {
            let left = x0 as f32 + dx as f32 * step;
            let mut sum = [0f32; 3];
            if step >= 1.0 {
                // Shrinking: average every source pixel the cell covers.
                let (xa, xb) = (left as usize, ((left + step).ceil() as usize).min(w).max(left as usize + 1));
                let (ya, yb) = (top as usize, ((top + step).ceil() as usize).min(h).max(top as usize + 1));
                for y in ya..yb {
                    for x in xa..xb {
                        let i = (y * w + x) * 4;
                        for c in 0..3 {
                            sum[c] += f32::from(px[i + c]);
                        }
                    }
                }
                let n = ((xb - xa) * (yb - ya)) as f32;
                sum = sum.map(|s| s / n);
            } else {
                // Enlarging: bilinear between the four neighbours.
                let fx = (left + step * 0.5 - 0.5).clamp(0.0, (w - 1) as f32);
                let fy = (top + step * 0.5 - 0.5).clamp(0.0, (h - 1) as f32);
                let (xa, ya) = (fx as usize, fy as usize);
                let (xb, yb) = ((xa + 1).min(w - 1), (ya + 1).min(h - 1));
                let (tx, ty) = (fx - xa as f32, fy - ya as f32);
                for c in 0..3 {
                    let at = |x: usize, y: usize| f32::from(px[(y * w + x) * 4 + c]);
                    sum[c] = (at(xa, ya) * (1.0 - tx) + at(xb, ya) * tx) * (1.0 - ty)
                        + (at(xa, yb) * (1.0 - tx) + at(xb, yb) * tx) * ty;
                }
            }
            for c in 0..3 {
                out[c * plane + dy * side + dx] = (sum[c] / 255.0 - MEAN[c]) / STD[c];
            }
        }
    }
    out
}

impl Embedder for ClipEmbedder {
    fn dim(&self) -> usize {
        self.dim
    }

    fn name(&self) -> &'static str {
        self.name
    }

    fn is_semantic(&self) -> bool {
        true
    }

    /// A genuine image/text match in CLIP's space rarely passes ~0.35 and an
    /// unrelated pair sits near 0.1–0.15, so the floor is low and
    /// `AppState::rank` then keeps only what is close to the best match.
    fn min_similarity(&self) -> f32 {
        0.16
    }

    fn embed_image(&self, image: &Image_) -> Vec<f32> {
        match self.vision() {
            Some(vision) => vision.embed(&pixel_values(image, vision.image)),
            // A zero vector matches nothing — the documented "nothing to say".
            None => vec![0.0; self.dim],
        }
    }

    fn embed_text(&self, text: &str) -> Vec<f32> {
        let text = text.trim();
        let Some(tower) = self.text().filter(|_| !text.is_empty()) else {
            return vec![0.0; self.dim];
        };
        // The words as typed, and the same words framed the way CLIP's
        // captions usually read. Averaging the two is the standard prompt
        // ensemble: it steadies short queries ("dog") without hurting
        // descriptive ones ("my dog asleep on the red sofa").
        let bpe = bpe::shared();
        let mut sum = vec![0f32; self.dim];
        for prompt in [text.to_string(), format!("a photo of {text}")] {
            let v = tower.embed(&bpe.encode(&prompt, tower.context));
            for (s, x) in sum.iter_mut().zip(&v) {
                *s += x;
            }
        }
        normalize(&mut sum);
        sum
    }
}

#[cfg(test)]
mod tests {
    use super::super::net::tests::tiny_model;
    use super::*;

    fn image(w: u32, h: u32, f: impl Fn(u32, u32) -> [u8; 3]) -> Image_ {
        let mut px = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h {
            for x in 0..w {
                let [r, g, b] = f(x, y);
                px.extend_from_slice(&[r, g, b, 255]);
            }
        }
        Image_::from_rgba8(px, w, h)
    }

    fn tiny() -> ClipEmbedder {
        ClipEmbedder::from_bytes(tiny_model(true), None, true).unwrap()
    }

    #[test]
    fn the_config_carried_in_the_weights_sets_heads_and_activation() {
        let model = tiny();
        assert_eq!(model.spec, Spec { text_heads: 4, vision_heads: 4, act: Act::Gelu });
        assert_eq!(model.dim(), 8);
        model.check().unwrap();
    }

    #[test]
    fn a_config_that_says_nothing_falls_back_to_clips_conventions() {
        let model = ClipEmbedder::from_bytes(tiny_model(false), Some("{}"), false).unwrap();
        assert_eq!(model.spec, Spec { text_heads: 1, vision_heads: 1, act: Act::QuickGelu });
    }

    #[test]
    fn images_and_text_embed_to_unit_vectors_in_one_space() {
        let model = tiny();
        let picture = model.embed_image(&image(40, 30, |x, y| [(x * 6) as u8, (y * 8) as u8, 90]));
        let words = model.embed_text("a dog on a beach");
        assert_eq!(picture.len(), words.len());
        for v in [&picture, &words] {
            assert!((v.iter().map(|x| x * x).sum::<f32>() - 1.0).abs() < 1e-3);
            assert!(v.iter().all(|x| x.is_finite()));
        }
    }

    #[test]
    fn an_empty_query_says_nothing_rather_than_matching_everything() {
        assert!(tiny().embed_text("   ").iter().all(|x| *x == 0.0));
    }

    #[test]
    fn preprocessing_takes_the_centre_square_and_normalises() {
        // Left third red, middle third green, right third blue, 3:1 wide: the
        // centre square is entirely the green band.
        let img = image(90, 30, |x, _| match x / 30 {
            0 => [255, 0, 0],
            1 => [0, 255, 0],
            _ => [0, 0, 255],
        });
        let t = pixel_values(&img, 16);
        let plane = 16 * 16;
        let want = |c: usize, v: f32| (v - MEAN[c]) / STD[c];
        assert!(t[..plane].iter().all(|v| (v - want(0, 0.0)).abs() < 1e-4));
        assert!(t[plane..2 * plane].iter().all(|v| (v - want(1, 1.0)).abs() < 1e-4));
        assert!(t[2 * plane..].iter().all(|v| (v - want(2, 0.0)).abs() < 1e-4));
    }

    #[test]
    fn a_photo_and_its_thumbnail_embed_almost_identically() {
        let model = tiny();
        let paint = |x: u32, y: u32, s: u32| [(x / s * 9) as u8, (y / s * 7) as u8, ((x / s + y / s) * 4) as u8];
        let big = model.embed_image(&image(256, 256, |x, y| paint(x, y, 8)));
        let small = model.embed_image(&image(32, 32, |x, y| paint(x, y, 1)));
        assert!(super::super::cosine(&big, &small) > 0.98);
    }

    #[test]
    fn enlarging_a_tiny_image_stays_finite() {
        let t = pixel_values(&image(3, 5, |x, y| [(x * 80) as u8, (y * 50) as u8, 7]), 16);
        assert!(t.iter().all(|v| v.is_finite()));
    }

    #[test]
    fn weights_that_are_not_a_clip_model_are_refused() {
        let bytes = super::super::pack::write(&[("x".into(), vec![1], vec![0.0])], &[], false);
        assert!(ClipEmbedder::from_bytes(bytes, None, false).is_err());
    }
}
