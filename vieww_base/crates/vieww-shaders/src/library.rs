//! The one WGSL shader library — spec's "one shader source" (already
//! `vieww-hal::vulkan`'s own stated rule for its two shaders; this module
//! is what makes that rule hold across every backend rather than per-file).
//!
//! Every built-in shader's WGSL text lives on disk under `shaders/` next to
//! this crate's `Cargo.toml`, embedded at compile time with `include_str!`
//! — real source files a human (or an IDE with WGSL syntax highlighting)
//! can open directly, not string literals buried in Rust. `vieww-hal`'s
//! own `CLEAR_SHADER_WGSL`/`MESH_SHADER_WGSL` constants predate this crate;
//! `SOLID` is the same shader, moved here so it has exactly one home
//! instead of two copies drifting apart — see `vulkan/mod.rs`'s own
//! comment at its (now-deleted) copy.

use std::borrow::Cow;
use std::collections::BTreeMap;

/// One named WGSL module: a vertex and fragment entry point (`vs_main`/
/// `fs_main` by convention, matched exactly by every built-in below) that
/// `crate::compiler` parses, validates and cross-compiles as a unit.
#[derive(Debug, Clone)]
pub struct ShaderSource {
    pub name: Cow<'static, str>,
    pub wgsl: Cow<'static, str>,
}

impl ShaderSource {
    #[must_use]
    pub fn new_static(name: &'static str, wgsl: &'static str) -> Self {
        Self {
            name: Cow::Borrowed(name),
            wgsl: Cow::Borrowed(wgsl),
        }
    }

    #[must_use]
    pub fn new(name: impl Into<String>, wgsl: impl Into<String>) -> Self {
        Self {
            name: Cow::Owned(name.into()),
            wgsl: Cow::Owned(wgsl.into()),
        }
    }
}

/// Whole-viewport flat-colour clear — moved from `vieww-hal::vulkan`'s
/// `CLEAR_SHADER_WGSL`.
pub const CLEAR_WGSL: &str = include_str!("../shaders/clear.wgsl");
/// Solid-colour mesh fill — moved from `vieww-hal::vulkan`'s
/// `MESH_SHADER_WGSL`.
pub const SOLID_WGSL: &str = include_str!("../shaders/solid.wgsl");
/// A whole batched scene: fills, strokes, glyphs, images and gradients in one
/// vertex buffer and one pipeline, writing premultiplied colour.
///
/// What `vieww_gpu::scene`'s planner targets for its `Draw` steps. See the
/// file itself for the four materials and why every texture is fetched rather
/// than sampled.
pub const SCENE_WGSL: &str = include_str!("../shaders/scene.wgsl");
/// The opaque, flat-coloured part of the same mesh, for a second pipeline that
/// neither fetches nor blends: `scene`'s SOLID material at full alpha, pixel for
/// pixel. See the file's header for what it saves.
pub const FLATTEX_WGSL: &str = include_str!("../shaders/flattex.wgsl");
pub const FLAT_WGSL: &str = include_str!("../shaders/flat.wgsl");
/// Offscreen compositing for `vieww_gpu::Step`: copy, three-box blur passes,
/// colour matrix, mask multiply, all 28 blend modes, and the shadow
/// seed/inset/tint operations. See the file's header for the mode table.
pub const POST_WGSL: &str = include_str!("../shaders/post.wgsl");
/// The unlit 3D forward pass — world-space triangles through a
/// view-projection matrix, depth-tested, flat colour, sRGB-encoded on the
/// way out; what `vieww-hal::vulkan`'s `render_unlit3d_to_pixels` draws for
/// `vieww-3d`'s `GpuRenderer`.
pub const UNLIT3D_WGSL: &str = include_str!("../shaders/unlit3d.wgsl");
/// The lit 3D forward pass — `UNLIT3D_WGSL`'s geometry with `Basic` and
/// `Lambert` shading, ambient/hemisphere/directional lights and the CPU
/// renderer's 3x3 PCF shadow lookup; what `vieww-hal::vulkan`'s
/// `render_lit3d_to_pixels` draws for `vieww-3d`'s `GpuRenderer`.
pub const LIT3D_WGSL: &str = include_str!("../shaders/lit3d.wgsl");
/// One level of the environment prefilter chain — the split sum's first
/// half (Karis 2013), the GGX importance-sampled convolution of an
/// environment mip, written line for line from `vieww_3d::environment`'s
/// CPU oracle (`prefilter_texel`); what `vieww-hal::vulkan`'s
/// `render_env_prefilter_level` runs for FW-21. Held to the CPU's own
/// prefiltered levels by `vieww-3d`'s `tests/gpu_ibl.rs` (the lavapipe CI
/// leg) — see the file's header for the sampling equivalences that pin.
pub const IBL_PREFILTER_WGSL: &str = include_str!("../shaders/ibl_prefilter.wgsl");
/// Two-stop linear gradient.
pub const GRADIENT_WGSL: &str = include_str!("../shaders/gradient.wgsl");
/// Textured mesh, optionally tinted.
pub const IMAGE_WGSL: &str = include_str!("../shaders/image.wgsl");
/// Coverage-mask glyph rendering, for a text-only pass.
///
/// **Not what draws text today.** `vieww_gpu::scene` batches glyphs into the
/// same vertex buffer as everything else and [`SCENE_WGSL`] samples the atlas
/// for both, so a single-purpose text shader would cost a pipeline bind
/// between a panel and the label on it. This is kept for a future pass that
/// genuinely wants one — and its Y-flip was fixed only because the text work
/// went looking; nothing had ever drawn through it, so nothing could disagree
/// with it. See the file's own comment.
pub const TEXT_WGSL: &str = include_str!("../shaders/text.wgsl");
/// Separable Gaussian blur, one direction per draw.
pub const BLUR_WGSL: &str = include_str!("../shaders/blur.wgsl");
/// Offset, tinted drop shadow from a coverage mask.
pub const SHADOW_WGSL: &str = include_str!("../shaders/shadow.wgsl");
/// Alpha masking of a content texture by a coverage texture.
pub const MASK_WGSL: &str = include_str!("../shaders/mask.wgsl");
/// Blend-mode-selectable two-layer compositing.
pub const COMPOSITE_WGSL: &str = include_str!("../shaders/composite.wgsl");

/// A registry of named [`ShaderSource`]s: the built-ins above, plus whatever
/// an application or effect crate registers alongside them. Every built-in
/// is registered under its file's base name (`"solid"`, `"gradient"`, …),
/// so `library.get("solid")` and reading `shaders/solid.wgsl` refer to
/// exactly the same text.
#[derive(Debug, Clone)]
pub struct ShaderLibrary {
    sources: BTreeMap<String, ShaderSource>,
}

impl Default for ShaderLibrary {
    fn default() -> Self {
        Self::new()
    }
}

impl ShaderLibrary {
    /// A library pre-populated with every built-in shader above.
    #[must_use]
    pub fn new() -> Self {
        let mut sources = BTreeMap::new();
        for source in [
            ShaderSource::new_static("clear", CLEAR_WGSL),
            ShaderSource::new_static("solid", SOLID_WGSL),
            ShaderSource::new_static("scene", SCENE_WGSL),
            ShaderSource::new_static("flat", FLAT_WGSL),
            ShaderSource::new_static("post", POST_WGSL),
            ShaderSource::new_static("gradient", GRADIENT_WGSL),
            ShaderSource::new_static("image", IMAGE_WGSL),
            ShaderSource::new_static("text", TEXT_WGSL),
            ShaderSource::new_static("blur", BLUR_WGSL),
            ShaderSource::new_static("shadow", SHADOW_WGSL),
            ShaderSource::new_static("mask", MASK_WGSL),
            ShaderSource::new_static("composite", COMPOSITE_WGSL),
        ] {
            sources.insert(source.name.clone().into_owned(), source);
        }
        Self { sources }
    }

    /// An empty library with none of the built-ins — for a caller that
    /// wants only its own shaders, or a test that wants to control exactly
    /// what's registered.
    #[must_use]
    pub fn empty() -> Self {
        Self {
            sources: BTreeMap::new(),
        }
    }

    /// Register (or replace) a shader source under `source.name`. Returns
    /// the previous source under that name, if any — the same shape
    /// `hot_reload::ShaderLibrary::reload_from_str` builds on to
    /// detect "this is a reload" versus "this is new".
    pub fn register(&mut self, source: ShaderSource) -> Option<ShaderSource> {
        self.sources
            .insert(source.name.clone().into_owned(), source)
    }

    #[must_use]
    pub fn get(&self, name: &str) -> Option<&ShaderSource> {
        self.sources.get(name)
    }

    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.sources.keys().map(String::as_str)
    }

    pub fn iter(&self) -> impl Iterator<Item = &ShaderSource> {
        self.sources.values()
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.sources.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.sources.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_library_has_exactly_the_twelve_built_ins() {
        let library = ShaderLibrary::new();
        assert_eq!(library.len(), 12);
        for name in [
            "clear",
            "solid",
            "scene",
            "flat",
            "post",
            "gradient",
            "image",
            "text",
            "blur",
            "shadow",
            "mask",
            "composite",
        ] {
            assert!(
                library.get(name).is_some(),
                "missing built-in shader {name:?}"
            );
        }
    }

    #[test]
    fn an_empty_library_has_none() {
        assert!(ShaderLibrary::empty().is_empty());
    }

    #[test]
    fn registering_a_new_name_does_not_replace_an_existing_one() {
        let mut library = ShaderLibrary::empty();
        assert!(library.register(ShaderSource::new("a", "// a")).is_none());
        assert!(library.register(ShaderSource::new("b", "// b")).is_none());
        assert_eq!(library.len(), 2);
    }

    #[test]
    fn registering_over_an_existing_name_returns_the_old_source() {
        let mut library = ShaderLibrary::empty();
        library.register(ShaderSource::new("a", "// v1"));
        let old = library.register(ShaderSource::new("a", "// v2"));
        assert_eq!(old.unwrap().wgsl.as_ref(), "// v1");
        assert_eq!(library.get("a").unwrap().wgsl.as_ref(), "// v2");
        assert_eq!(library.len(), 1);
    }

    /// `ibl_prefilter.wgsl`'s convolution is pinned to `vieww_3d::environment`'s
    /// CPU oracle (`prefilter_texel`) by formula, on both sides of the arrow.
    /// This crate cannot depend on `vieww-3d` — the dependency points the
    /// other way, through `vieww-hal` — so each side pins its own text:
    /// these strings are the WGSL's, and `environment.rs`'s own test pins the
    /// same formulas in Rust. Editing one without the other fails exactly one
    /// of the two pins, which is the drift alarm.
    #[test]
    fn the_ibl_prefilter_convolution_is_pinned_to_the_cpu_oracle() {
        for needle in [
            // Hammersley's radical inverse, the CPU's `reverse_bits() as f32
            // * 2.328_306_4e-10`.
            "f32(reverseBits(i)) * 2.3283064e-10",
            // The GGX half-vector distribution around N = V = R.
            "sqrt((1.0 - xi2) / (1.0 + (a * a - 1.0) * xi2))",
            // The reflected direction, the CPU's `hv * (2·r·hv) − r`.
            "normalize(hv * (2.0 * dot(r, hv)) - r)",
            // The ndl-weighted accumulation and its normalisation.
            "acc = acc + source(l) * ndl;",
            "wsum = wsum + ndl;",
            "out = acc / wsum;",
        ] {
            assert!(
                IBL_PREFILTER_WGSL.contains(needle),
                "ibl_prefilter.wgsl lost the CPU oracle's formula: {needle:?}"
            );
        }
    }

    #[test]
    fn every_embedded_wgsl_parses_and_validates() {
        // The 3D passes (`UNLIT3D_WGSL`, `LIT3D_WGSL`) are not in the
        // library's built-in list — they are handed straight to
        // `render_3d_pass` — which left them with no offline check at all:
        // a WGSL typo would surface only on a machine with a Vulkan loader,
        // inside a hardware parity test. Naga's front end and validator run
        // anywhere, so every shader this crate embeds is parsed here, every
        // leg, hardware or not.
        for (name, wgsl) in [
            ("clear", CLEAR_WGSL),
            ("solid", SOLID_WGSL),
            ("scene", SCENE_WGSL),
            ("flat", FLAT_WGSL),
            ("post", POST_WGSL),
            ("gradient", GRADIENT_WGSL),
            ("image", IMAGE_WGSL),
            ("text", TEXT_WGSL),
            ("blur", BLUR_WGSL),
            ("shadow", SHADOW_WGSL),
            ("mask", MASK_WGSL),
            ("composite", COMPOSITE_WGSL),
            ("unlit3d", UNLIT3D_WGSL),
            ("lit3d", LIT3D_WGSL),
            ("ibl_prefilter", IBL_PREFILTER_WGSL),
        ] {
            crate::compiler::ParsedShader::parse(wgsl)
                .unwrap_or_else(|e| panic!("{name}.wgsl does not parse and validate: {e}"));
        }
    }

    /// FXC (`D3DCompile`, the D3D12 backend's runtime compiler) aborts with
    /// "internal error: compilation aborted unexpectedly" on a loop inside a
    /// `switch` body — it took the whole D3D12 scene renderer down on its
    /// first CI run (`post.wgsl`'s blur, a `for` inside `case 1, 2`). FXC
    /// exists only on Windows, so the shape is pinned here, on every
    /// platform: no generated HLSL entry point may nest a loop in a switch.
    #[cfg(feature = "compiler")]
    #[test]
    fn no_hlsl_entry_point_has_a_shape_fxc_cannot_compile() {
        use crate::compiler::ParsedShader;
        fn block_end(t: &str, open: usize) -> usize {
            let mut depth = 0usize;
            for (i, c) in t[open..].char_indices() {
                match c {
                    '{' => depth += 1,
                    '}' => {
                        depth -= 1;
                        if depth == 0 {
                            return open + i;
                        }
                    }
                    _ => {}
                }
            }
            t.len()
        }
        let mut offenders = Vec::new();
        for (name, wgsl) in [
            ("clear", CLEAR_WGSL),
            ("solid", SOLID_WGSL),
            ("scene", SCENE_WGSL),
            ("flat", FLAT_WGSL),
            ("post", POST_WGSL),
            ("gradient", GRADIENT_WGSL),
            ("image", IMAGE_WGSL),
            ("text", TEXT_WGSL),
            ("blur", BLUR_WGSL),
            ("shadow", SHADOW_WGSL),
            ("mask", MASK_WGSL),
            ("composite", COMPOSITE_WGSL),
            ("unlit3d", UNLIT3D_WGSL),
            ("lit3d", LIT3D_WGSL),
            ("ibl_prefilter", IBL_PREFILTER_WGSL),
        ] {
            let parsed = ParsedShader::parse(wgsl).expect("library shaders parse");
            for (entry, stage) in parsed.entry_points() {
                let hlsl = parsed
                    .to_hlsl(&entry, stage)
                    .expect("library shaders translate");
                // naga's integer negation helper, `asint(-asuint(v))`: FXC
                // warns X3092 on it and then aborts (the D3D12 renderer's
                // second CI run). Write `0 - x`, which lowers to a subtraction.
                if hlsl.contains("-asuint(") {
                    offenders.push(format!(
                        "{name}.wgsl {entry}: integer negation (write `0 - x`)"
                    ));
                }
                let mut at = 0;
                while let Some(found) = hlsl[at..].find("switch(") {
                    let start = at + found;
                    let open = start + hlsl[start..].find('{').expect("a switch has a body");
                    let end = block_end(&hlsl, open);
                    let body = &hlsl[open..end];
                    if body.contains("while(") || body.contains("for (") || body.contains("for(") {
                        offenders.push(format!("{name}.wgsl {entry}"));
                    }
                    at = open + 1;
                }
            }
        }
        assert!(
            offenders.is_empty(),
            "HLSL shapes FXC cannot compile: {offenders:?} — use an if-chain \
             and move the loop into a helper function, as post.wgsl's fs_main does"
        );
    }
}
