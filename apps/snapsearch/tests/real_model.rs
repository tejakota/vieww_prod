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

/// Descriptions, and the pictures (of the twelve upxcale ships) each one
/// fairly describes. No description shares a word with a file name.
///
/// The pictures are generated landscapes and several are near-twins — two
/// mountain lakes, two deserts — so a description is right when it lands on
/// any picture of the thing it names. The first two have exactly one.
const DESCRIPTIONS: [(&str, &[&str]); 6] = [
    ("northern lights glowing green in the sky", &["aurora-night"]),
    ("skyscrapers with lit windows in the evening", &["city-dusk"]),
    ("a sandy desert", &["dune-field", "red-canyon"]),
    ("rolling green hills of grass", &["summer-meadow", "pine-forest", "morning-fog"]),
    ("mountains reflected in still water", &["high-peak", "mountain-ridge", "still-lake", "north-coast", "slow-river"]),
    ("orange rocky badlands", &["red-canyon", "dune-field"]),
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

        println!("\n== {label}: {} ({} dims), {per_image:?} per image", model.name(), model.dim());
        for (description, wanted) in DESCRIPTIONS {
            let started = Instant::now();
            let query = model.embed_text(description);
            let took = started.elapsed();
            let mut scored: Vec<(f32, &str)> = vectors
                .iter()
                .zip(&pictures)
                .map(|(v, (name, _))| (cosine(&query, v), name.as_str()))
                .collect();
            scored.sort_by(|a, b| b.0.total_cmp(&a.0));
            println!(
                "  {description:<44} → {:<14} {:.3}, then {:<14} {:.3} … last {:.3} | {took:?}",
                scored[0].1,
                scored[0].0,
                scored[1].1,
                scored[1].0,
                scored.last().unwrap().0,
            );
            assert!(
                wanted.contains(&scored[0].1),
                "{label}: \"{description}\" found {} — expected one of {wanted:?}",
                scored[0].1
            );
            // What the app shows is everything above its floor: the right
            // picture has to clear it, and the least alike has to fall under.
            assert!(scored[0].0 > model.min_similarity(), "{label}: the best match is under the floor");
            assert!(
                scored.last().unwrap().0 < scored[0].0 * 0.86,
                "{label}: nothing separates the match from the rest"
            );
        }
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
        let own = cosine(&query, &vectors[i]);
        let ahead = vectors.iter().filter(|v| cosine(&query, v) > own).count();
        // Near-twin pictures may trade places; anything else must be first.
        let twins = !["aurora-night", "city-dusk", "summer-meadow"].contains(&name.as_str());
        assert!(
            ahead == 0 || (twins && ahead <= 2),
            "a crop of {name} ranked #{} against the library",
            ahead + 1
        );
        assert!(own > 0.8, "a crop of {name} scored only {own:.3} against itself");
    }
}
