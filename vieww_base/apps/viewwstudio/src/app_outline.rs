//! The project as an app, not as a folder: what the Explorer's App view shows.
//!
//! # The problem this answers
//!
//! A new Say project was 27 files, and exactly one of them — `home.say` — was
//! a file its author was ever meant to open. `Cargo.toml`, `build.rs`,
//! `src/lib.rs`, `src/screens/mod.rs`, `rust-toolchain.toml`, a Gradle
//! project, an Xcode project and the rest sat at the same level in the tree,
//! with nothing to say which was which. Say exists to take the technical
//! surface away, and the first thing a Say user saw was all of it.
//!
//! So the default Explorer reads the project by *meaning*: the screens (by
//! the names their `screen "…"` lines give them, at the line that starts
//! each), the components, the images and fonts, the theme, the platforms —
//! and everything that is machinery, gathered under "Behind the scenes" with
//! a sentence each on what it is for. The folder tree is still one click
//! away, unchanged, for whoever wants the files.
//!
//! # Pure, on purpose
//!
//! [`outline`] takes a root and a list of paths and returns rows; the only
//! I/O is reading `.say` and screen `.rs` files to find their screens. The
//! sidebar draws what it returns, and the tests below classify a project
//! without a window.

use std::path::{Path, PathBuf};

/// One row of the App view.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// What the row says: a screen's own title, a file's name.
    pub title: String,
    /// The small text after it: which file, or what the thing is for.
    pub detail: String,
    /// The file it opens.
    pub path: PathBuf,
    /// The line it opens at, counted from 1, when it is one place in a file.
    pub line: Option<u32>,
}

/// One platform, and whether the project has its folder yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlatformRow {
    /// As a person names it: "iOS", "Android".
    pub name: &'static str,
    /// The folder under the project root.
    pub dir: &'static str,
    /// Whether that folder exists — it is written by the first export.
    pub set_up: bool,
}

/// The project, sorted by what each file is.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Outline {
    pub screens: Vec<Entry>,
    pub components: Vec<Entry>,
    pub assets: Vec<Entry>,
    pub theme: Vec<Entry>,
    /// `app.toml`, the one settings file of a Say-only project
    /// (`crate::layout`).
    pub settings: Vec<Entry>,
    /// Code the author wrote that is not a screen or a component.
    pub code: Vec<Entry>,
    pub platforms: Vec<PlatformRow>,
    /// The machinery, each with a sentence on what it is for.
    pub behind: Vec<Entry>,
}

/// The platforms, in the order the Export view lists them.
const PLATFORMS: [(&str, &str); 5] = [
    ("iOS", "ios"),
    ("Android", "android"),
    ("Web", "web"),
    ("macOS", "macos"),
    ("Linux", "linux"),
];

/// What each piece of machinery is for, in one sentence a non-programmer can
/// read. A file that is here is one the studio or the build looks after.
const BEHIND: [(&str, &str); 11] = [
    ("Cargo.toml", "The app's name and what it is built from"),
    ("Cargo.lock", "The exact versions the last build used"),
    (
        "build.rs",
        "Turns your .say screens into Rust when the app builds",
    ),
    (
        "rust-toolchain.toml",
        "Which Rust the studio previews and builds with",
    ),
    ("src/lib.rs", "Starts the app on each platform"),
    ("src/main.rs", "Starts the app on a desktop"),
    ("src/screens/mod.rs", "Gathers the screens into the app"),
    ("src/widgets/mod.rs", "Gathers the components into the app"),
    ("live.rs", "The Live Preview's sketch of the app's flow"),
    (".gitignore", "Files version control leaves out"),
    ("README.md", "Notes about the project"),
];

/// Read the project at `root`, whose files are `files`, as an app.
#[must_use]
pub fn outline(root: &Path, files: &[PathBuf]) -> Outline {
    let mut out = Outline::default();
    let mut sorted: Vec<&PathBuf> = files.iter().collect();
    sorted.sort();
    for path in sorted {
        let Ok(relative) = path.strip_prefix(root) else {
            continue;
        };
        let rel = relative.to_string_lossy().replace('\\', "/");
        let name = relative
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let first = rel.split('/').next().unwrap_or("");

        // The generated package of a Say-only project is one row below, not
        // a list of the files it happens to hold.
        if first == crate::layout::BUILD_DIR {
            continue;
        }
        if rel == crate::layout::APP_FILE {
            out.settings.push(Entry {
                title: "App settings".to_owned(),
                detail: rel.clone(),
                path: path.clone(),
                line: None,
            });
            continue;
        }
        if PLATFORMS.iter().any(|(_, dir)| *dir == first) {
            continue;
        }
        if let Some((_, what)) = BEHIND.iter().find(|(file, _)| *file == rel) {
            out.behind.push(Entry {
                title: rel.clone(),
                detail: (*what).to_owned(),
                path: path.clone(),
                line: None,
            });
            continue;
        }
        if first == "assets" {
            if name.starts_with('.') {
                continue;
            }
            out.assets.push(Entry {
                title: name.clone(),
                detail: asset_kind(&name).to_owned(),
                path: path.clone(),
                line: None,
            });
            continue;
        }
        let extension = relative
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        match extension.as_str() {
            "say" => {
                let text = read_small(path);
                let (screens, theme) = say_parts(&text);
                for (title, line) in &screens {
                    out.screens.push(Entry {
                        title: title.clone(),
                        detail: name.clone(),
                        path: path.clone(),
                        line: Some(*line),
                    });
                }
                if let Some(line) = theme {
                    out.theme.push(Entry {
                        title: "Colours and type".to_owned(),
                        detail: name.clone(),
                        path: path.clone(),
                        line: Some(line),
                    });
                }
                if screens.is_empty() && theme.is_none() {
                    out.code.push(Entry {
                        title: name.clone(),
                        detail: "Say".to_owned(),
                        path: path.clone(),
                        line: None,
                    });
                }
            }
            "rs" if rel.starts_with("src/screens/") => {
                let text = read_small(path);
                let line = rust_screen_line(&text);
                out.screens.push(Entry {
                    title: humanise(
                        relative
                            .file_stem()
                            .map_or("", |s| s.to_str().unwrap_or("")),
                    ),
                    detail: name.clone(),
                    path: path.clone(),
                    line,
                });
            }
            "rs" if rel.starts_with("src/widgets/") => {
                out.components.push(Entry {
                    title: humanise(
                        relative
                            .file_stem()
                            .map_or("", |s| s.to_str().unwrap_or("")),
                    ),
                    detail: name.clone(),
                    path: path.clone(),
                    line: None,
                });
            }
            "rs" => out.code.push(Entry {
                title: name.clone(),
                detail: rel.clone(),
                path: path.clone(),
                line: None,
            }),
            _ => out.behind.push(Entry {
                title: rel.clone(),
                detail: String::new(),
                path: path.clone(),
                line: None,
            }),
        }
    }
    // A Say-only project builds in `.vieww/`, and its platform folders are
    // written there too; one row stands for the whole generated package.
    let build = crate::layout::crate_root(root);
    if crate::layout::is_say_only(root) {
        out.behind.insert(
            0,
            Entry {
                title: format!("{}/", crate::layout::BUILD_DIR),
                detail: "The build, generated from app.toml — safe to delete; it comes back"
                    .to_owned(),
                path: build.join("Cargo.toml"),
                line: None,
            },
        );
    }
    out.platforms = PLATFORMS
        .iter()
        .map(|(name, dir)| PlatformRow {
            name,
            dir,
            set_up: build.join(dir).is_dir(),
        })
        .collect();
    out
}

/// A file's text, unless it is too large to be a screen worth parsing here.
fn read_small(path: &Path) -> String {
    const LIMIT: u64 = 512 * 1024;
    match std::fs::metadata(path) {
        Ok(meta) if meta.len() <= LIMIT => std::fs::read_to_string(path).unwrap_or_default(),
        _ => String::new(),
    }
}

/// The screens a `.say` file defines (title and 1-based line), and the line
/// its `the theme:` block starts on. Both are top-level lines, at the left
/// margin, which is all Say allows them to be.
#[must_use]
pub fn say_parts(text: &str) -> (Vec<(String, u32)>, Option<u32>) {
    let mut screens = Vec::new();
    let mut theme = None;
    for (index, line) in text.lines().enumerate() {
        #[expect(
            clippy::cast_possible_truncation,
            reason = "a source file's line count"
        )]
        let number = index as u32 + 1;
        if line.starts_with(char::is_whitespace) {
            continue;
        }
        if let Some(rest) = line.strip_prefix("screen ") {
            let rest = rest.trim_start();
            if let Some(quoted) = rest.strip_prefix('"') {
                if let Some(end) = quoted.find('"') {
                    screens.push((quoted[..end].to_owned(), number));
                }
            }
        } else if line.trim_end() == "the theme:" && theme.is_none() {
            theme = Some(number);
        }
    }
    (screens, theme)
}

/// The line `pub fn screen()` is on in a Rust screen, if it has one.
fn rust_screen_line(text: &str) -> Option<u32> {
    text.lines()
        .position(|line| line.trim_start().starts_with("pub fn screen()"))
        .and_then(|index| u32::try_from(index + 1).ok())
}

/// `settings_form` as a person would name it: "Settings form".
fn humanise(stem: &str) -> String {
    let spaced = stem.replace(['_', '-'], " ");
    let mut chars = spaced.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().collect::<String>() + chars.as_str()
    })
}

/// What kind of asset a file is, from its name.
fn asset_kind(name: &str) -> &'static str {
    let lower = name.to_lowercase();
    let ext = lower.rsplit('.').next().unwrap_or("");
    match ext {
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "bmp" => "Image",
        "ttf" | "otf" | "woff" | "woff2" => "Font",
        "json" | "csv" | "txt" | "toml" => "Data",
        "wav" | "mp3" | "ogg" | "flac" => "Sound",
        _ => "File",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project(files: &[(&str, &str)]) -> (PathBuf, Vec<PathBuf>) {
        let root = std::env::temp_dir().join(format!(
            "viewwstudio-outline-{}-{}",
            std::process::id(),
            files.len()
        ));
        let _ = std::fs::remove_dir_all(&root);
        let mut paths = Vec::new();
        for (rel, text) in files {
            let path = root.join(rel);
            std::fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
            std::fs::write(&path, text).expect("write");
            paths.push(path);
        }
        (root, paths)
    }

    #[test]
    fn a_say_project_reads_as_its_screens_and_hides_the_machinery() {
        let (root, files) = project(&[
            ("Cargo.toml", "[package]"),
            ("build.rs", ""),
            ("rust-toolchain.toml", ""),
            ("src/lib.rs", ""),
            ("src/main.rs", ""),
            ("src/screens/mod.rs", ""),
            (
                "src/screens/home.say",
                "-- say-language: 1\nscreen \"Home\":\n    a text \"x\"\n\nscreen \"Details\" with a slide transition:\n    a text \"y\"\n",
            ),
            ("assets/.gitkeep", ""),
            ("assets/logo.png", ""),
            ("live.rs", ""),
        ]);
        let outline = outline(&root, &files);
        let screens: Vec<(&str, Option<u32>)> = outline
            .screens
            .iter()
            .map(|e| (e.title.as_str(), e.line))
            .collect();
        assert_eq!(screens, vec![("Home", Some(2)), ("Details", Some(5))]);
        assert_eq!(outline.assets.len(), 1, "the .gitkeep is not an asset");
        assert_eq!(outline.assets[0].detail, "Image");
        assert_eq!(outline.behind.len(), 7);
        assert!(
            outline.behind.iter().all(|e| !e.detail.is_empty()),
            "each says what it is for"
        );
        assert!(outline.code.is_empty());
        assert!(
            outline.platforms.iter().all(|p| !p.set_up),
            "none exported yet"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn rust_screens_and_widgets_are_named_and_a_theme_is_found() {
        let (root, files) = project(&[
            (
                "src/screens/settings_form.rs",
                "use x;\n\npub fn screen() -> impl Widget {}\n",
            ),
            ("src/widgets/price_tag.rs", ""),
            ("src/screens/style.say", "the theme:\n    primary #123456\n"),
            ("src/data.rs", ""),
            ("ios/App/main.m", ""),
        ]);
        let outline = outline(&root, &files);
        assert_eq!(outline.screens[0].title, "Settings form");
        assert_eq!(outline.screens[0].line, Some(3));
        assert_eq!(outline.components[0].title, "Price tag");
        assert_eq!(outline.theme[0].line, Some(1));
        assert_eq!(outline.code[0].title, "data.rs");
        let ios = outline
            .platforms
            .iter()
            .find(|p| p.dir == "ios")
            .expect("ios");
        assert!(ios.set_up, "its folder exists");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn only_left_margin_lines_name_screens() {
        let (screens, theme) =
            say_parts("screen \"A\":\n    a text \"screen \\\"B\\\"\"\n  screen \"C\":\n");
        assert_eq!(screens, vec![("A".to_owned(), 1)]);
        assert_eq!(theme, None);
    }
}
