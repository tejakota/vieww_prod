//! `three-app <store-dir> [--snapshot <out-dir>]`

use std::path::PathBuf;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(store) = args.first().map(PathBuf::from) else {
        eprintln!("usage: three-app <store-dir> [--snapshot <out-dir>]\n(make a demo store with `three seed <store-dir>`)");
        return ExitCode::from(2);
    };
    let snap = args.iter().position(|a| a == "--snapshot").and_then(|i| args.get(i + 1)).map(PathBuf::from);
    let r = match snap {
        Some(out) => three_app::shell::snapshots(&store, &out).map(|n| eprintln!("{n} screens in {}", out.display())),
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
