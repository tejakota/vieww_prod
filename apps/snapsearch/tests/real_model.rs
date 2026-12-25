//! SnapSearch's purpose, checked against the real model: describe a picture,
//! get that picture.
//!
//! Everything else in the test suite uses a tiny stand-in model, which proves
//! the arithmetic and proves nothing about *meaning*. This runs the published
//! weights over real image files and asserts that plain-English descriptions
//! retrieve the right ones.
//!
//! It needs the weights, so it is ignored by default:
//!
//! ```console
//! ./scripts/fetch-clip.sh
//! SNAPSEARCH_CLIP_DIR=models/clip cargo test --release --test real_model -- --ignored --nocapture
//! ```
//!
//! With `--features bundle-model` and `SNAPSEARCH_MODEL_DIR` it instead tests
//! the half-precision pack compiled into the binary — the exact bytes a phone
//! build carries — in both memory modes.

use std::path::PathBuf;
use std::time::Instant;

use snapsearch::embed::clip::ClipEmbedder;
use snapsearch::embed::{cosine, Embedder};

/// The twelve pictures upxcale ships, and a description of each that shares
/// no word with its file name.
const PICTURES: [(&str, &str); 8] = [
    ("aurora-night", "northern lights glowing green in the sky"),
    ("city-dusk", "skyscrapers with lit windows in the evening"),
    ("dune-field", "a sandy desert"),
    ("pine-forest", "evergreen trees in the woods"),
    ("red-canyon", "orange rock cliffs and a gorge"),
    ("summer-meadow", "a grassy field with wildflowers"),
    ("high-peak", "a snow-capped summit"),
    ("still-lake", "calm water reflecting the landscape"),
];

fn models() -> Vec<(&'static str, ClipEmbedder)> {
    let mut out = Vec::new();
    if let Ok(model) = ClipEmbedder::bundled(false) {
        out.push(("bundled f16", model));
        out.push(("bundled f16, low-memory", ClipEmbedder::bundled(true).expect("the same pack")));
    } else {
        out.push(("SNAPSEARCH_CLIP_DIR", ClipEmbedder::from_env().expect(
            "set SNAPSEARCH_CLIP_DIR to a model directory (./scripts/fetch-clip.sh)",
        )));
    }
    out
}

fn pictures() -> Vec<(String, snapsearch::photo::Image_)> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../upxcale/assets/photos");
    let mut names: Vec<_> = std::fs::read_dir(&dir)
        .expect("upxcale's photographs")
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|e| e == "png"))
        .collect();
    names.sort();
    names
        .into_iter()
        .map(|path| {
            let bytes = std::fs::read(&path).expect("read");
            let (image, _) = vieww_asset::decode(&bytes).expect("decode");
            (path.file_stem().unwrap().to_string_lossy().into_owned(), image)
        })
        .collect()
}

#[test]
#[ignore = "needs the published model weights"]
fn descriptions_find_the_pictures_they_describe() {
    let pictures = pictures();
    for (label, model) in models() {
        model.check().expect("both towers load");
        let started = Instant::now();
        let vectors: Vec<Vec<f32>> = pictures.iter().map(|(_, image)| model.embed_image(image)).collect();
        let per_image = started.elapsed() / pictures.len() as u32;

        let mut top1 = 0;
        let mut top2 = 0;
        println!("\n== {label}: {} ({} dims), {per_image:?} per image", model.name(), model.dim());
        for (want, description) in PICTURES {
            let started = Instant::now();
            let query = model.embed_text(description);
            let took = started.elapsed();
            let mut scored: Vec<(f32, &str)> = vectors
                .iter()
                .zip(&pictures)
                .map(|(v, (name, _))| (cosine(&query, v), name.as_str()))
                .collect();
            scored.sort_by(|a, b| b.0.total_cmp(&a.0));
            let rank = scored.iter().position(|(_, name)| *name == want).unwrap();
            top1 += usize::from(rank == 0);
            top2 += usize::from(rank <= 1);
            println!(
                "  {description:<46} → {:<14} {:.3} | wanted {want} at #{} ({:.3}) | floor {:.3} | {took:?}",
                scored[0].1,
                scored[0].0,
                rank + 1,
                scored[rank].0,
                scored.last().unwrap().0,
            );
        }
        println!("  top-1 {top1}/{}, top-2 {top2}/{}", PICTURES.len(), PICTURES.len());
        // Illustrations, not photographs, and several are near-neighbours
        // (two mountains, a lake and a river) — so not every one must be
        // first, but a model that understands them gets nearly all.
        assert!(top1 >= 6, "{label}: only {top1} of {} descriptions ranked their picture first", PICTURES.len());
        assert!(top2 >= 7, "{label}: only {top2} of {} in the top two", PICTURES.len());
    }
}

#[test]
#[ignore = "needs the published model weights"]
fn related_words_are_closer_than_unrelated_ones() {
    for (label, model) in models() {
        let dog = model.embed_text("a dog");
        let puppy = model.embed_text("a puppy playing");
        let tower = model.embed_text("an office tower");
        assert!(
            cosine(&dog, &puppy) > cosine(&dog, &tower) + 0.1,
            "{label}: dog/puppy {:.3}, dog/tower {:.3}",
            cosine(&dog, &puppy),
            cosine(&dog, &tower)
        );
    }
}

/// A picture searched for with itself, or a crop of itself, comes back first —
/// the "hand it a photo" half of the app.
#[test]
#[ignore = "needs the published model weights"]
fn a_picture_finds_itself_and_its_own_crop() {
    let pictures = pictures();
    let (_, model) = models().remove(0);
    let vectors: Vec<Vec<f32>> = pictures.iter().map(|(_, image)| model.embed_image(image)).collect();
    for (i, (name, image)) in pictures.iter().enumerate() {
        let (w, h) = (image.width(), image.height());
        // The middle 80%.
        let (cw, ch) = (w * 4 / 5, h * 4 / 5);
        let (x0, y0) = ((w - cw) / 2, (h - ch) / 2);
        let mut crop = Vec::with_capacity((cw * ch * 4) as usize);
        for y in y0..y0 + ch {
            let row = ((y * w + x0) * 4) as usize;
            crop.extend_from_slice(&image.pixels()[row..row + (cw * 4) as usize]);
        }
        let query = model.embed_image(&snapsearch::photo::Image_::from_rgba8(crop, cw, ch));
        let best = vectors
            .iter()
            .enumerate()
            .max_by(|a, b| cosine(&query, a.1).total_cmp(&cosine(&query, b.1)))
            .unwrap()
            .0;
        assert_eq!(best, i, "a crop of {name} matched {}", pictures[best].0);
    }
}
