//! The photo catalogue: what the app has, and how a file becomes pixels.
//!
//! In the HTML prototype this was a `PHOTOS` array of picsum.photos seeds and a
//! `src()` that built a URL. Here it is the same list against real files in
//! `assets/photos/`, decoded through `vieww-asset` and cached, because
//! `vieww_foundation::Image` compares by identity rather than by pixels: decode
//! the same file twice and the two are unequal, so every frame repaints the
//! whole picture. The cache is what makes a scroll cost nothing.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use vieww_asset::{decode, AssetBundle, AssetError};
use vieww_foundation::Image;

use crate::upscale;

/// The shape a tile takes in the masonry.
///
/// The prototype called this the tile's "extent" and drove it from a CSS
/// `aspect-ratio`. It is kept as an enum rather than a bare `f32` because the
/// grid packs by it and the picker ignores it — a name survives that refactor,
/// a magic ratio does not.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Extent {
    Portrait,
    Square,
    Landscape,
    Tall,
    Wide,
}

impl Extent {
    /// Width over height, the way [`AspectRatio`](vieww_widget::AspectRatio)
    /// wants it.
    #[must_use]
    pub const fn ratio(self) -> f32 {
        match self {
            Self::Portrait => 3.0 / 4.0,
            Self::Square => 1.0,
            Self::Landscape => 4.0 / 3.0,
            Self::Tall => 9.0 / 16.0,
            Self::Wide => 16.0 / 9.0,
        }
    }
}

/// One entry in the catalogue. Cheap to clone — it is an id and a path, not
/// pixels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Photo {
    pub id: &'static str,
    /// The file under `assets/photos/`, without the directory or the extension.
    pub slug: &'static str,
    /// What the compare sheet puts in its title.
    pub title: &'static str,
    pub extent: Extent,
    /// How many times larger the result is. The shipped pictures are small
    /// and go up 4x; one of the person's own goes up as far as a phone can
    /// hold (see [`factor_for`]).
    pub factor: u32,
}

impl Photo {
    /// The bundle-relative path, slash-separated with no leading slash — the
    /// only form `AssetBundle::open` accepts.
    #[must_use]
    pub fn asset_path(&self) -> String {
        if self.is_user() {
            // Unique per photo, where a camera's file names are not.
            self.id.to_string()
        } else {
            format!("photos/{}.png", self.slug)
        }
    }
}

/// The twelve photographs the app ships with.
///
/// A real build would populate this from the device's photo library; the
/// picker's job and the grid's job do not change when it does, which is why
/// every screen below takes `&[Photo]` rather than reaching for this constant.
pub const CATALOGUE: &[Photo] = &[
    Photo {
        id: "a1",
        slug: "mountain-ridge",
        title: "Mountain ridge",
        extent: Extent::Portrait,
        factor: UPSCALE_FACTOR,
    },
    Photo {
        id: "a2",
        slug: "still-lake",
        title: "Still lake",
        extent: Extent::Square,
        factor: UPSCALE_FACTOR,
    },
    Photo {
        id: "a3",
        slug: "pine-forest",
        title: "Pine forest",
        extent: Extent::Landscape,
        factor: UPSCALE_FACTOR,
    },
    Photo {
        id: "a4",
        slug: "dune-field",
        title: "Dune field",
        extent: Extent::Tall,
        factor: UPSCALE_FACTOR,
    },
    Photo {
        id: "a5",
        slug: "city-dusk",
        title: "City at dusk",
        extent: Extent::Square,
        factor: UPSCALE_FACTOR,
    },
    Photo {
        id: "a6",
        slug: "aurora-night",
        title: "Aurora",
        extent: Extent::Portrait,
        factor: UPSCALE_FACTOR,
    },
    Photo {
        id: "a7",
        slug: "north-coast",
        title: "North coast",
        extent: Extent::Landscape,
        factor: UPSCALE_FACTOR,
    },
    Photo {
        id: "a8",
        slug: "summer-meadow",
        title: "Summer meadow",
        extent: Extent::Square,
        factor: UPSCALE_FACTOR,
    },
    Photo {
        id: "a9",
        slug: "red-canyon",
        title: "Red canyon",
        extent: Extent::Portrait,
        factor: UPSCALE_FACTOR,
    },
    Photo {
        id: "a10",
        slug: "morning-fog",
        title: "Morning fog",
        extent: Extent::Wide,
        factor: UPSCALE_FACTOR,
    },
    Photo {
        id: "a11",
        slug: "high-peak",
        title: "High peak",
        extent: Extent::Square,
        factor: UPSCALE_FACTOR,
    },
    Photo {
        id: "a12",
        slug: "slow-river",
        title: "Slow river",
        extent: Extent::Landscape,
        factor: UPSCALE_FACTOR,
    },
];

/// Look one up by the id the signals carry — a shipped picture, or one of
/// the person's own.
#[must_use]
pub fn by_id(id: &str) -> Option<&'static Photo> {
    CATALOGUE
        .iter()
        .find(|p| p.id == id)
        .or_else(|| user_photos().into_iter().find(|p| p.id == id))
}

// ── the person's own photos ─────────────────────────────────────────────────
//
// Every screen in this app passes photographs around as `&'static Photo` —
// an id, a title, a shape. A photo from the person's library joins that
// world by being registered once and kept for the life of the process: a
// few dozen bytes each, for as many photos as somebody scrolls past in one
// sitting. In exchange nothing downstream had to learn a second kind of
// photograph.

static USER: std::sync::Mutex<Vec<&'static Photo>> = std::sync::Mutex::new(Vec::new());

/// The most pixels a source may have and still be enlarged.
///
/// The result has to exist in memory, twice (the plain resample and the
/// sharpened one), and be encoded: 3.2 MP doubles to 12.8 MP, about 50 MB a
/// copy. That admits a full-HD screenshot, a messaging-app photo, an old
/// digital camera's picture — the things worth enlarging — and turns away a
/// modern 12 MP camera shot, which is already larger than this could make it.
pub const MAX_SOURCE_PIXELS: u64 = 3_200_000;

/// What the person is told when a photo is past [`MAX_SOURCE_PIXELS`].
pub const TOO_LARGE: &str = "is already larger than this phone can enlarge";

/// Sources this small still fit after 4x.
const PIXELS_FOR_4X: u64 = 800_000;

/// How far a source of this size is enlarged, or `None` when it is already
/// too large to gain anything.
#[must_use]
pub fn factor_for(width: u32, height: u32) -> Option<u32> {
    let pixels = u64::from(width) * u64::from(height);
    if pixels == 0 || pixels > MAX_SOURCE_PIXELS {
        None
    } else if pixels <= PIXELS_FOR_4X {
        Some(UPSCALE_FACTOR)
    } else {
        Some(2)
    }
}

/// The nearest of the grid's five shapes to a real aspect ratio.
#[must_use]
pub fn extent_for(width: u32, height: u32) -> Extent {
    if width == 0 || height == 0 {
        return Extent::Square;
    }
    let aspect = width as f32 / height as f32;
    [Extent::Tall, Extent::Portrait, Extent::Square, Extent::Landscape, Extent::Wide]
        .into_iter()
        .min_by(|a, b| (a.ratio() - aspect).abs().total_cmp(&(b.ratio() - aspect).abs()))
        .unwrap_or(Extent::Square)
}

/// Register one of the person's photos, or return it if `key` (its library
/// URI, say) was registered before.
pub fn register_user(key: &str, name: &str, width: u32, height: u32) -> &'static Photo {
    let id = format!("user:{key}");
    let mut user = USER.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(photo) = user.iter().find(|p| p.id == id) {
        return photo;
    }
    let stem = std::path::Path::new(name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("photo");
    let slug: String = stem
        .chars()
        .map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '-' })
        .collect();
    let photo: &'static Photo = Box::leak(Box::new(Photo {
        id: Box::leak(id.into_boxed_str()),
        slug: Box::leak(slug.into_boxed_str()),
        title: Box::leak(stem.to_string().into_boxed_str()),
        extent: extent_for(width, height),
        factor: factor_for(width, height).unwrap_or(2),
    }));
    user.push(photo);
    photo
}

/// Every photo registered so far, oldest registration first.
#[must_use]
pub fn user_photos() -> Vec<&'static Photo> {
    USER.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone()
}

impl Photo {
    /// Whether this is one of the person's own rather than a shipped one.
    #[must_use]
    pub fn is_user(&self) -> bool {
        self.id.starts_with("user:")
    }
}

/// The factor the Upscale button applies, and what the badge says.
pub const UPSCALE_FACTOR: u32 = 4;

/// Decoded sources and their upscaled results, kept for the life of the app.
///
/// `RefCell` rather than `&mut` throughout: a widget's `build` takes `&self`,
/// and the whole point of this type is to be read during one. Every method here
/// takes `&self` for that reason.
pub struct Library {
    bundle: Rc<dyn AssetBundle>,
    sources: RefCell<HashMap<String, Image>>,
    upscaled: RefCell<HashMap<String, Image>>,
    /// Plain resamples at the result's size — the "what Lanczos alone would
    /// have shipped" stage the measurements strip measures against. See
    /// [`Library::baseline`].
    baselines: RefCell<HashMap<String, Image>>,
    /// Baseline keys, oldest first, for eviction.
    baseline_order: RefCell<Vec<String>>,
    budget: std::cell::Cell<usize>,
}

/// Hand-written because `dyn AssetBundle` is not `Debug` and the orphan rule
/// puts an `impl Debug for dyn AssetBundle` out of reach from here. Every
/// `Widget` in this crate needs `Debug`, and one that holds a `Library` needs
/// this — printing the counts is also more use in a tree dump than a bundle's
/// address would be.
impl std::fmt::Debug for Library {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Library")
            .field("sources", &self.sources.borrow().len())
            .field("upscaled", &self.upscaled.borrow().len())
            .finish()
    }
}
impl Library {
    #[must_use]
    pub fn new(bundle: Rc<dyn AssetBundle>) -> Self {
        Self {
            bundle,
            sources: RefCell::new(HashMap::new()),
            upscaled: RefCell::new(HashMap::new()),
            baselines: RefCell::new(HashMap::new()),
            baseline_order: RefCell::new(Vec::new()),
            budget: std::cell::Cell::new(8),
        }
    }

    /// Keep pixels for one of the person's photos: the small preview the
    /// picker shows, and later the full source the render worked from —
    /// whichever arrives replaces what was there, so [`source`](Self::source)
    /// always returns the best there is.
    pub fn adopt_source(&self, photo: &Photo, image: Image) {
        self.sources.borrow_mut().insert(photo.asset_path(), image);
    }

    /// Whether any pixels for this photo are held yet.
    #[must_use]
    pub fn has_source(&self, photo: &Photo) -> bool {
        self.sources.borrow().contains_key(&photo.asset_path())
    }

    /// The photo as shot: decoded once, then handed out by clone.
    ///
    /// `Image` clones share their pixel buffer through an `Arc`
    /// (`Image::from_shared_rgba8`), so this is a refcount bump rather than a
    /// copy of the bitmap.
    pub fn source(&self, photo: &Photo) -> Result<Image, AssetError> {
        let path = photo.asset_path();
        if let Some(image) = self.sources.borrow().get(&path) {
            return Ok(image.clone());
        }
        if photo.is_user() {
            // Not in the bundle: its pixels arrive through `adopt_source`.
            return Err(AssetError::NotFound(path));
        }
        let bytes = self.bundle.open(&path)?;
        let (image, _format) = decode(&bytes)?;
        self.sources.borrow_mut().insert(path, image.clone());
        Ok(image)
    }

    /// The upscaled result, if this photo has been through the renderer.
    #[must_use]
    pub fn result(&self, photo: &Photo) -> Option<Image> {
        self.upscaled.borrow().get(photo.id).cloned()
    }

    /// Whether this photo already has a result.
    #[must_use]
    pub fn is_upscaled(&self, photo: &Photo) -> bool {
        self.upscaled.borrow().contains_key(photo.id)
    }

    /// The plain 4x resample at the result's own size, if there is a result.
    ///
    /// This is the control the compare sheet's measurements need: the same
    /// photograph, resampled by the same Lanczos pass, **without** the
    /// unsharp mask — so the measurements strip's two curves differ by
    /// exactly the sharpening pass and nothing else. Measuring the source at
    /// its native size against the 4x result instead would ask per-pixel
    /// contrast of two different pixel pitches and call the resample a loss
    /// it never was.
    ///
    /// Cached like every other stage, so a sheet that reopens (or a divider
    /// drag that rebuilds it) resamples nothing.
    #[must_use]
    pub fn baseline(&self, photo: &Photo) -> Option<Image> {
        if let Some(image) = self.baselines.borrow().get(photo.id) {
            return Some(image.clone());
        }
        let result = self.result(photo)?;
        let source = self.source(photo).ok()?;
        let plain = upscale::resample(&source, result.width(), result.height());
        self.keep_baseline(photo.id, plain.clone());
        Some(plain)
    }

    /// Run the upscaler and keep the result.
    ///
    /// This is synchronous and it is the expensive call in the app — a 300x300
    /// source at 4x is a 1200x1200 Lanczos resample plus an unsharp pass. The
    /// progress route is what stands in front of it; see `render.rs` for how it
    /// is driven off the main thread.
    pub fn render(&self, photo: &Photo) -> Result<Image, AssetError> {
        if let Some(done) = self.result(photo) {
            return Ok(done);
        }
        let source = self.source(photo)?;
        let output = upscale::upscale(&source, photo.factor);
        self.upscaled
            .borrow_mut()
            .insert(photo.id.to_string(), output.clone());
        Ok(output)
    }

    /// Insert an already-computed result — the path a background render takes
    /// when it hands its work back to the tree.
    pub fn adopt(&self, photo: &Photo, image: Image) {
        self.upscaled
            .borrow_mut()
            .insert(photo.id.to_string(), image);
    }

    /// [`adopt`](Self::adopt), and keep the worker's plain resample as the
    /// baseline so the compare sheet never computes one on the UI thread.
    pub fn adopt_with_baseline(&self, photo: &Photo, image: Image, baseline: Image) {
        self.adopt(photo, image);
        self.keep_baseline(photo.id, baseline);
    }

    /// The baseline if it is already held. Never computes: the UI thread must
    /// not run a 1200² Lanczos pass on the first compare open (UP-01).
    #[must_use]
    pub fn baseline_cached(&self, photo: &Photo) -> Option<Image> {
        self.baselines.borrow().get(photo.id).cloned()
    }

    /// How many baselines (and decoded sources) the library keeps — about
    /// 11.5 MB per photo — before the oldest go. Results are never evicted:
    /// they are the user's work.
    pub fn set_cache_budget(&self, photos: usize) {
        self.budget.set(photos.max(1));
        self.trim();
    }

    /// The default budget for a device tier: 4, 8 or 24 photos.
    #[must_use]
    pub const fn budget_for_tier(tier: vieww_foundation::DeviceTier) -> usize {
        match tier {
            vieww_foundation::DeviceTier::Low => 4,
            vieww_foundation::DeviceTier::Medium => 8,
            vieww_foundation::DeviceTier::High => 24,
        }
    }

    fn keep_baseline(&self, id: &str, baseline: Image) {
        let mut order = self.baseline_order.borrow_mut();
        order.retain(|k| k != id);
        order.push(id.to_string());
        drop(order);
        self.baselines.borrow_mut().insert(id.to_string(), baseline);
        self.trim();
    }

    fn trim(&self) {
        let budget = self.budget.get();
        let mut order = self.baseline_order.borrow_mut();
        while order.len() > budget {
            let oldest = order.remove(0);
            self.baselines.borrow_mut().remove(&oldest);
        }
    }

    /// Forget every result. The app never calls this; a "clear cache" setting
    /// would.
    pub fn clear_results(&self) {
        self.upscaled.borrow_mut().clear();
    }
}
