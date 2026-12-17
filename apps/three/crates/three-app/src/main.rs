//! `three-app [store-dir] [--snapshot <out-dir>]`
//!
//! Make a demo store with `three seed <store-dir>`; with no store named, the
//! app opens (or starts) the user's own.

use std::path::PathBuf;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // No store named (as when an iPhone launches the app): the user's own,
    // in Documents where the platform has one (the iOS sandbox does).
    let store = match args.first().filter(|a| !a.starts_with("--")) {
        Some(dir) => PathBuf::from(dir),
        None => {
            let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_else(|| ".".into()));
            let docs = home.join("Documents");
            if docs.is_dir() {
                docs.join("three-store")
            } else {
                home.join(".three-store")
            }
        }
    };
    let snap = args
        .iter()
        .position(|a| a == "--snapshot")
        .and_then(|i| args.get(i + 1))
        .map(PathBuf::from);
    let r = match snap {
        Some(out) => three_app::shell::snapshots(&store, &out)
            .map(|n| eprintln!("{n} screens in {}", out.display())),
        None => three_app::shell::window(&store),
    };
    match r {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("three-app: {e}");
            ExitCode::FAILURE
        }
    }
}
