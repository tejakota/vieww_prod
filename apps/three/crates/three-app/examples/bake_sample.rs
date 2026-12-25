//! Make the sample post the app ships with: `assets/sample.3`.
//!
//! A practice capture of the simulated figure, at the sample's smaller size.
//! Run it again only to change the sample; the app reads the file it wrote.
//!
//! ```text
//! cargo run --release -p three-app --example bake_sample
//! ```

use std::sync::{Arc, Mutex};
use three_app::capture::{sample_options, spawn_with};
use three_app::state::CaptureShared;
use three_core::CaptureMode;

fn main() {
    let mode = CaptureMode::TurnInPlace;
    let (sim, ro) = sample_options(mode);
    let shared = Arc::new(Mutex::new(CaptureShared::default()));
    spawn_with(mode, Arc::clone(&shared), sim, ro);
    let bytes = loop {
        std::thread::sleep(std::time::Duration::from_millis(200));
        if let Some(result) = shared.lock().expect("capture state").result.take() {
            break result.expect("a capture");
        }
    };
    let moment = three_format::decode(&bytes).expect("it reads back");
    assert_eq!(moment.provenance.depth_source, three_core::DepthSource::Synthetic, "the sample must be tagged synthetic");
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/assets/sample.3");
    std::fs::write(path, &bytes).expect("write the sample");
    println!("{path}: {} KB", bytes.len() / 1024);
}
