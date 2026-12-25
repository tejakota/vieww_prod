//! Puts the CLIP model inside phone builds.
//!
//! SnapSearch's whole purpose is finding a photo from a description, and that
//! needs a model. A phone build that shipped without one would launch, look
//! finished, and match on colour — so for Android and iOS targets this script
//! makes the model part of the binary, and fails the build loudly if it
//! cannot.
//!
//! What it does:
//!
//! 1. Finds the published weights: `SNAPSEARCH_MODEL_DIR` if set (a directory
//!    with `model.safetensors` and `config.json`), otherwise downloads them
//!    once into `OUT_DIR` with `curl`.
//! 2. Rewrites them as half-precision, with the config in the header, into
//!    one file — 337 MB becomes about 170 MB.
//! 3. Hands that file to `include_bytes!` in `src/embed/clip.rs` and sets
//!    `cfg(snapsearch_bundled_model)`.
//!
//! Desktop builds skip all of it unless `--features bundle-model` is on; they
//! read a model directory at run time instead (`SNAPSEARCH_CLIP_DIR`).
//!
//! `SNAPSEARCH_NO_MODEL=1` builds a phone target without the model — for a
//! type-check on a machine with no network. The app then says, on screen,
//! that it is matching on colour.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use vieww_foundation::json::Json;

include!("src/embed/f16.rs");

/// TinyCLIP ViT-40M/32 + Text-19M, LAION-400M. MIT licence.
const MODEL: &str = "wkcn/TinyCLIP-ViT-40M-32-Text-19M-LAION400M";
const NAME: &str = "TinyCLIP ViT-40M/32";

fn main() {
    println!("cargo::rustc-check-cfg=cfg(snapsearch_bundled_model)");
    for key in ["SNAPSEARCH_MODEL_DIR", "SNAPSEARCH_NO_MODEL"] {
        println!("cargo:rerun-if-env-changed={key}");
    }
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=src/embed/f16.rs");

    let os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let phone = os == "android" || os == "ios";
    if !phone && env::var_os("CARGO_FEATURE_BUNDLE_MODEL").is_none() {
        return;
    }
    if env::var_os("SNAPSEARCH_NO_MODEL").is_some() {
        println!("cargo:warning=SNAPSEARCH_NO_MODEL is set: this build has no CLIP model and will match on colour only");
        return;
    }

    let out: PathBuf = env::var_os("OUT_DIR").expect("OUT_DIR").into();
    let source = match env::var_os("SNAPSEARCH_MODEL_DIR") {
        Some(dir) => PathBuf::from(dir),
        None => download(&out.join("model-src")),
    };
    let packed = out.join("model.pack");
    pack(&source, &packed);
    println!("cargo:rustc-env=SNAPSEARCH_MODEL_PACK={}", packed.display());
    println!("cargo:rustc-cfg=snapsearch_bundled_model");
}

fn download(dir: &Path) -> PathBuf {
    fs::create_dir_all(dir).expect("create the model directory");
    for file in ["config.json", "model.safetensors"] {
        let target = dir.join(file);
        if fs::metadata(&target).is_ok_and(|m| m.len() > 0) {
            continue;
        }
        let url = format!("https://huggingface.co/{MODEL}/resolve/main/{file}");
        let partial = dir.join(format!("{file}.partial"));
        // `--fail` so an error page is never written out as if it were weights.
        let status = Command::new("curl")
            .args(["--fail", "--location", "--silent", "--show-error", "--retry", "3", "--output"])
            .arg(&partial)
            .arg(&url)
            .status();
        match status {
            Ok(s) if s.success() => fs::rename(&partial, &target).expect("keep the download"),
            other => panic!(
                "\n\nSnapSearch needs its CLIP model to build for a phone and could not download\n\
                 {url}\n({other:?}).\n\n\
                 Either give this machine network access, or fetch the model once with\n\
                 `./scripts/fetch-clip.sh` and set SNAPSEARCH_MODEL_DIR to that directory,\n\
                 or set SNAPSEARCH_NO_MODEL=1 to build without search by meaning.\n\n"
            ),
        }
    }
    dir.to_path_buf()
}

fn pack(source: &Path, target: &Path) {
    let weights = source.join("model.safetensors");
    println!("cargo:rerun-if-changed={}", weights.display());
    let raw = fs::read(&weights).unwrap_or_else(|e| panic!("{}: {e}", weights.display()));
    let config = fs::read_to_string(source.join("config.json"))
        .unwrap_or_else(|e| panic!("{}/config.json: {e}", source.display()));
    Json::parse(&config).expect("config.json is not JSON");

    let header_len = u64::from_le_bytes(raw[..8].try_into().expect("a header length")) as usize;
    let header = std::str::from_utf8(&raw[8..8 + header_len]).expect("a text header");
    let header = Json::parse(header).expect("a JSON header");
    let body = &raw[8 + header_len..];

    let mut data: Vec<u8> = Vec::with_capacity(body.len() / 2);
    let mut fields: Vec<(String, Json)> = vec![(
        "__metadata__".to_string(),
        Json::object([
            ("config", Json::String(config)),
            ("name", Json::String(NAME.to_string())),
            ("source", Json::String(MODEL.to_string())),
        ]),
    )];
    let mut kept = 0usize;
    for (name, entry) in header.as_object().expect("a header object") {
        if name == "__metadata__" {
            continue;
        }
        // Only the float tensors are weights; index buffers are dropped.
        if entry.get("dtype").and_then(Json::as_str) != Some("F32") {
            continue;
        }
        let offsets = entry.get("data_offsets").and_then(Json::as_array).expect("offsets");
        let (a, b) = (offsets[0].as_usize().expect("start"), offsets[1].as_usize().expect("end"));
        let start = data.len();
        for v in body[a..b].chunks_exact(4) {
            let half = f32_to_f16(f32::from_le_bytes([v[0], v[1], v[2], v[3]]));
            data.extend_from_slice(&half.to_le_bytes());
        }
        fields.push((
            name.clone(),
            Json::object([
                ("dtype", Json::String("F16".into())),
                ("shape", entry.get("shape").cloned().expect("a shape")),
                ("data_offsets", Json::numbers([start as f64, data.len() as f64])),
            ]),
        ));
        kept += 1;
    }
    for needed in [
        "text_model.embeddings.token_embedding.weight",
        "vision_model.embeddings.patch_embedding.weight",
        "visual_projection.weight",
        "text_projection.weight",
    ] {
        assert!(
            fields.iter().any(|(n, _)| n == needed),
            "{} is not a CLIP model: it has no {needed}",
            weights.display()
        );
    }

    let header = Json::object(fields).pretty();
    let mut out = (header.len() as u64).to_le_bytes().to_vec();
    out.extend_from_slice(header.as_bytes());
    out.extend_from_slice(&data);
    fs::write(target, &out).expect("write the packed model");
    println!(
        "cargo:warning=bundled {NAME}: {kept} tensors, {} MB",
        out.len() / (1024 * 1024)
    );
}
