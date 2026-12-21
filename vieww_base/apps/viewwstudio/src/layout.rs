//! Where a project keeps what: the Say-only layout and the Rust one.
//!
//! # Two layouts
//!
//! A **Rust** project is an ordinary Cargo package: `Cargo.toml` at the root,
//! screens in `src/screens/`, and every build file beside the code.
//!
//! A **Say** project holds only what its author edits:
//!
//! ```text
//! myapp/
//!   app.toml          the app's name, and where vieww comes from
//!   screens/*.say     the screens
//!   assets/           images, fonts, data
//!   .vieww/           generated — the Cargo package that builds the app
//! ```
//!
//! Say exists to take the technical surface away, and a Say project used to
//! open as `Cargo.toml`, `build.rs`, `rust-toolchain.toml`, `src/lib.rs`,
//! `src/main.rs` and `src/screens/mod.rs` around the one `.say` file anybody
//! meant to touch. Now those are generated into `.vieww/` from `app.toml`,
//! and regenerated whenever they are missing ([`ensure_build_crate`]) — so
//! `.vieww/` can be left out of version control entirely, and a project is
//! its screens, its assets and one short settings file.
//!
//! Everything that *builds* — export, the Build command, the platform
//! folders an export writes — runs in [`crate_root`]: `.vieww/` for a Say
//! project, the root for a Rust one. Everything a person *reads* — the
//! screens, the Explorer — is at the root. [`eject`] turns a Say project into
//! the Rust layout, for whoever outgrows the generated package.
//!
//! # What decides the layout
//!
//! `app.toml` at the root. Nothing else: a Say project scaffolded before this
//! layout existed has `Cargo.toml` at its root and no `app.toml`, and keeps
//! working exactly as it did.

use std::path::{Path, PathBuf};

use crate::scaffold::Dependency;

/// The one settings file of a Say project.
pub const APP_FILE: &str = "app.toml";

/// The generated Cargo package of a Say project.
pub const BUILD_DIR: &str = ".vieww";

/// Whether `root` is a Say-only project.
#[must_use]
pub fn is_say_only(root: &Path) -> bool {
    root.join(APP_FILE).is_file()
}

/// Whether `dir` is the root of a project of either layout.
#[must_use]
pub fn is_project(dir: &Path) -> bool {
    dir.join(APP_FILE).is_file() || dir.join("Cargo.toml").is_file()
}

/// Where the project's Cargo package is: `.vieww/` for a Say project, the
/// root for a Rust one. What builds runs here.
#[must_use]
pub fn crate_root(root: &Path) -> PathBuf {
    if is_say_only(root) {
        root.join(BUILD_DIR)
    } else {
        root.to_path_buf()
    }
}

/// Where the project's screens are.
#[must_use]
pub fn screens_dir(root: &Path) -> PathBuf {
    if is_say_only(root) {
        root.join("screens")
    } else {
        root.join("src").join("screens")
    }
}

/// The nearest project around `path`, walking up.
///
/// A file under `.vieww/` belongs to the project *above* it — that package is
/// the Say project's machinery, not a project of its own — so an `app.toml`
/// one level up wins over the `Cargo.toml` beside the file.
#[must_use]
pub fn project_root_of(path: &Path) -> Option<PathBuf> {
    let mut dir = if path.is_dir() { path } else { path.parent()? };
    loop {
        if dir.join(APP_FILE).is_file() {
            return Some(dir.to_path_buf());
        }
        if dir.join("Cargo.toml").is_file() {
            let parent = dir.parent();
            if dir.file_name().is_some_and(|n| n == BUILD_DIR)
                && parent.is_some_and(|p| p.join(APP_FILE).is_file())
            {
                return parent.map(Path::to_path_buf);
            }
            return Some(dir.to_path_buf());
        }
        dir = dir.parent()?;
    }
}

/// What `app.toml` says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct App {
    /// The app's name: the package, the binary, the window title.
    pub name: String,
    /// Where vieww comes from.
    pub vieww: Dependency,
}

/// `app.toml` for a new project.
#[must_use]
pub fn app_toml(name: &str, vieww: &Dependency) -> String {
    let source = match vieww {
        Dependency::Path(path) => {
            format!("path = \"{}\"", path.to_string_lossy().replace('\\', "/"))
        }
        Dependency::Version(version) => format!("version = \"{version}\""),
        Dependency::Git { url, rev } => {
            let mut line = format!(
                "git = \"{}\"",
                url.replace('\\', "\\\\").replace('"', "\\\"")
            );
            if let Some(rev) = rev {
                line.push_str(&format!("\nrev = \"{rev}\""));
            }
            line
        }
    };
    format!(
        "# {name} — the app's settings. This is the one settings file a Say\n\
         # project has: everything else the build needs is generated from it\n\
         # into .vieww/, which can be deleted at any time and comes back.\n\
         \n\
         # The app's name: the window title, the package, the exported file.\n\
         name = \"{name}\"\n\
         \n\
         # Where the vieww framework comes from. Written by New Project.\n\
         [vieww]\n\
         {source}\n"
    )
}

/// Read `root/app.toml`. A line scan, like `cli::package_name`: the shape is
/// the one [`app_toml`] writes, and a hand edit that breaks it is reported by
/// name rather than half-parsed.
///
/// # Errors
///
/// When the file is missing, or has no `name` or no `[vieww]` source.
pub fn read_app(root: &Path) -> Result<App, String> {
    let path = root.join(APP_FILE);
    let text = std::fs::read_to_string(&path)
        .map_err(|error| format!("{} cannot be read — {error}", path.display()))?;
    let mut section = String::new();
    let mut name = None;
    let (mut dep_path, mut version, mut git, mut rev) = (None, None, None, None);
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') {
            section = line
                .trim_matches(|c| c == '[' || c == ']')
                .trim()
                .to_owned();
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let value = value
            .trim()
            .trim_start_matches('"')
            .trim_end_matches('"')
            .replace("\\\"", "\"")
            .replace("\\\\", "\\");
        match (section.as_str(), key.trim()) {
            ("", "name") => name = Some(value),
            ("vieww", "path") => dep_path = Some(value),
            ("vieww", "version") => version = Some(value),
            ("vieww", "git") => git = Some(value),
            ("vieww", "rev") => rev = Some(value),
            _ => {}
        }
    }
    let name = name.ok_or_else(|| format!("{} has no `name = \"…\"` line", path.display()))?;
    let vieww = if let Some(path) = dep_path {
        let path = PathBuf::from(path);
        Dependency::Path(if path.is_absolute() {
            path
        } else {
            root.join(path)
        })
    } else if let Some(url) = git {
        Dependency::Git { url, rev }
    } else if let Some(version) = version {
        Dependency::Version(version)
    } else {
        return Err(format!(
            "{} has no [vieww] path, version or git line — it says where the \
             framework comes from",
            path.display()
        ));
    };
    Ok(App { name, vieww })
}

/// The app's name: `app.toml`'s for a Say project, the package's otherwise.
#[must_use]
pub fn app_name(root: &Path) -> Option<String> {
    if is_say_only(root) {
        read_app(root).ok().map(|app| app.name)
    } else {
        crate::cli::package_name(root)
    }
}

/// Write the generated package's files that `.vieww/` does not have, from
/// `app.toml`. Never overwrites: a file there is either what this wrote last
/// time or somebody's deliberate edit, and both are left alone. A Rust
/// project has nothing to generate.
///
/// Called before anything builds, so deleting `.vieww/` — or cloning a
/// project whose version control left it out — costs nothing.
///
/// # Errors
///
/// When `app.toml` cannot be read, or a file cannot be written.
pub fn ensure_build_crate(root: &Path) -> Result<Vec<PathBuf>, String> {
    if !is_say_only(root) {
        return Ok(Vec::new());
    }
    let app = read_app(root)?;
    let build = root.join(BUILD_DIR);
    let mut written = Vec::new();
    for (relative, text) in crate::scaffold::build_crate_files(&app.name, &app.vieww) {
        let path = build.join(&relative);
        if path.exists() {
            continue;
        }
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("{} cannot be made — {e}", parent.display()))?;
        }
        std::fs::write(&path, text)
            .map_err(|e| format!("{} cannot be written — {e}", path.display()))?;
        written.push(relative);
    }
    Ok(written)
}

/// Turn a Say project into the Rust layout, in place: the generated package
/// moves to the root, the screens into `src/screens/`, and `app.toml` goes —
/// its name is in `Cargo.toml` from here on. Every generated file the
/// project lacked is written first, so the result is a complete package.
///
/// The move that would overwrite something is refused before anything moves
/// (a `src/` or `Cargo.toml` already at the root), so a refusal leaves the
/// project exactly as it was.
///
/// # Errors
///
/// When the project is not Say-only, a destination is taken, or a move
/// fails.
pub fn eject(root: &Path) -> Result<Vec<String>, String> {
    if !is_say_only(root) {
        return Err(format!(
            "{} is already a Rust project — there is no app.toml to eject from",
            root.display()
        ));
    }
    ensure_build_crate(root)?;
    let build = root.join(BUILD_DIR);
    let screens = root.join("screens");

    // Everything in `.vieww/` except what cargo made, to the same place at
    // the root. Checked as a whole before any of it moves.
    let mut moves: Vec<(PathBuf, PathBuf)> = Vec::new();
    for entry in std::fs::read_dir(&build).map_err(|e| format!("{} — {e}", build.display()))? {
        let entry = entry.map_err(|e| e.to_string())?;
        let name = entry.file_name();
        if name == "target" {
            continue;
        }
        moves.push((entry.path(), root.join(&name)));
    }
    let src_screens = root.join("src").join("screens");
    for (_, to) in &moves {
        if to.exists() {
            return Err(format!(
                "{} is already there — move it aside and eject again",
                to.display()
            ));
        }
    }

    let mut done = Vec::new();
    for (from, to) in &moves {
        std::fs::rename(from, to)
            .map_err(|e| format!("{} → {}: {e}", from.display(), to.display()))?;
        done.push(format!(
            "{} → {}",
            from.strip_prefix(root).unwrap_or(from).display(),
            to.strip_prefix(root).unwrap_or(to).display()
        ));
    }
    // The screens join the generated `mod.rs` in `src/screens/`.
    if screens.is_dir() {
        std::fs::create_dir_all(&src_screens).map_err(|e| e.to_string())?;
        for entry in std::fs::read_dir(&screens).map_err(|e| e.to_string())? {
            let entry = entry.map_err(|e| e.to_string())?;
            let to = src_screens.join(entry.file_name());
            if to.exists() {
                return Err(format!("{} is already there", to.display()));
            }
            std::fs::rename(entry.path(), &to).map_err(|e| e.to_string())?;
            done.push(format!(
                "screens/{} → src/screens/{}",
                entry.file_name().to_string_lossy(),
                entry.file_name().to_string_lossy()
            ));
        }
        std::fs::remove_dir(&screens).ok();
    }
    // The generated build script read `../screens`; at the root it reads
    // `src/screens`, which is what a scaffolded Rust-layout project's does.
    let build_rs = root.join("build.rs");
    if let Ok(text) = std::fs::read_to_string(&build_rs) {
        let text = text.replace("../screens", "src/screens");
        std::fs::write(&build_rs, text).map_err(|e| e.to_string())?;
    }
    // What cargo built under `.vieww/` is not worth keeping; the folder goes.
    std::fs::remove_dir_all(&build).ok();
    std::fs::remove_file(root.join(APP_FILE)).map_err(|e| e.to_string())?;
    done.push(format!(
        "{APP_FILE} removed — the name is in Cargo.toml now"
    ));
    // The ignore file named `.vieww/`; the Rust layout's names `target/`.
    let ignore = root.join(".gitignore");
    if let Ok(text) = std::fs::read_to_string(&ignore) {
        let text = text.replace("/.vieww/\n", "");
        std::fs::write(&ignore, text).ok();
    }
    Ok(done)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(tag: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("viewwstudio-layout-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn app_toml_round_trips_every_source() {
        for vieww in [
            Dependency::Path(PathBuf::from("/opt/vieww")),
            Dependency::Version("0.2.0".to_owned()),
            Dependency::Git {
                url: "https://example.com/vieww.git".to_owned(),
                rev: Some("abc123".to_owned()),
            },
        ] {
            let dir = scratch("round");
            std::fs::create_dir_all(&dir).expect("mkdir");
            std::fs::write(dir.join(APP_FILE), app_toml("my-app", &vieww)).expect("write");
            let app = read_app(&dir).expect("reads back");
            assert_eq!(
                app,
                App {
                    name: "my-app".to_owned(),
                    vieww
                }
            );
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    #[test]
    fn a_say_project_regenerates_its_build_crate_and_finds_its_root_from_inside_it() {
        let dir = scratch("regen");
        std::fs::create_dir_all(dir.join("screens")).expect("mkdir");
        std::fs::write(
            dir.join(APP_FILE),
            app_toml("my-app", &Dependency::Version("0.2.0".to_owned())),
        )
        .expect("write");
        assert!(is_say_only(&dir));
        assert_eq!(crate_root(&dir), dir.join(BUILD_DIR));
        assert_eq!(screens_dir(&dir), dir.join("screens"));

        let written = ensure_build_crate(&dir).expect("generates");
        assert!(
            written.contains(&PathBuf::from("Cargo.toml")),
            "{written:?}"
        );
        assert!(written.contains(&PathBuf::from("build.rs")), "{written:?}");
        assert!(
            ensure_build_crate(&dir).expect("again").is_empty(),
            "never twice"
        );
        let build_rs = std::fs::read_to_string(dir.join(BUILD_DIR).join("build.rs")).expect("read");
        assert!(build_rs.contains("../screens"), "reads the root's screens");

        // A file inside the generated package belongs to the app above it.
        let inner = dir.join(BUILD_DIR).join("src").join("lib.rs");
        assert_eq!(project_root_of(&inner), Some(dir.clone()));
        assert_eq!(app_name(&dir).as_deref(), Some("my-app"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn eject_produces_the_rust_layout_and_refuses_to_overwrite() {
        let dir = scratch("eject");
        std::fs::create_dir_all(dir.join("screens")).expect("mkdir");
        std::fs::write(dir.join("screens").join("home.say"), "screen \"Home\":\n").expect("w");
        std::fs::write(
            dir.join(APP_FILE),
            app_toml("my-app", &Dependency::Version("0.2.0".to_owned())),
        )
        .expect("write");
        std::fs::write(dir.join(".gitignore"), "/.vieww/\n/target/\n").expect("w");

        // A `src/` already at the root: refused, nothing moved.
        std::fs::create_dir_all(dir.join("src")).expect("mkdir");
        assert!(eject(&dir).is_err());
        assert!(dir.join(APP_FILE).is_file(), "untouched");
        assert!(dir.join("screens").join("home.say").is_file(), "untouched");
        std::fs::remove_dir(dir.join("src")).expect("rm");

        eject(&dir).expect("ejects");
        assert!(!dir.join(APP_FILE).exists());
        assert!(!dir.join(BUILD_DIR).exists());
        assert!(dir.join("Cargo.toml").is_file());
        assert!(dir.join("src").join("screens").join("home.say").is_file());
        assert!(dir.join("src").join("screens").join("mod.rs").is_file());
        let build_rs = std::fs::read_to_string(dir.join("build.rs")).expect("read");
        assert!(build_rs.contains("src/screens") && !build_rs.contains("../screens"));
        assert_eq!(
            std::fs::read_to_string(dir.join(".gitignore")).expect("r"),
            "/target/\n"
        );
        assert!(!is_say_only(&dir) && is_project(&dir));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
