//! Records the `rustc` this crate was built with, and the commit this is.
//!
//! Two stamps, both of which can only be taken now:
//!
//! * `VIEWWSTUDIO_RUSTC` — the compiler, for the ABI guard, explained below.
//! * `VIEWWSTUDIO_BUILD` — the checkout, for the About box and bug reports.
//! * `VIEWWSTUDIO_REPO` — where releases are published, for the updater (ST-14);
//!   set by `packaging/package.sh`, which resolves it the same way the download
//!   page does. A development build has none, and the updater then refuses
//!   rather than guessing.
//!
//! A preview is a `cdylib` handing a `Box<dyn Widget>` across a library
//! boundary. That is only sound if the same compiler built both sides, and the
//! only moment the studio can *know* which compiler built the host is now.
//! `compile::Toolchain::discover` compares this against the `rustc` it finds.

// `pub` there is for the library, which shares the file.
#[allow(unreachable_pub)]
#[path = "src/app_icon.rs"]
mod app_icon;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=src/app_icon.rs");
    windows_icon();
    build_identifier();
    link_arg_rpath();
    // ST-14: the repository this build will be published to, for the updater.
    // Passed through rather than resolved here because `package.sh` already
    // resolves it (environment, Actions, then `git remote`), and a second
    // resolution in a second language is a second way to disagree with the
    // download page. `option_env!` in `update::repo` reads it; unset in every
    // build that did not come out of the packager.
    if let Some(repo) = std::env::var_os("VIEWWSTUDIO_REPO") {
        println!(
            "cargo:rustc-env=VIEWWSTUDIO_REPO={}",
            repo.to_string_lossy()
        );
    }

    let version =
        std::process::Command::new(std::env::var("RUSTC").unwrap_or_else(|_| "rustc".into()))
            .arg("--version")
            .output()
            .ok()
            .filter(|out| out.status.success())
            .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_string());

    if let Some(version) = version {
        println!("cargo:rustc-env=VIEWWSTUDIO_RUSTC={version}");
    }

    // The triple this binary is *for*, which under cross-compilation is not
    // the machine building it. `sdk::Manifest::verify` compares an SDK bundle
    // against this, because rlibs are not portable between targets and a
    // bundle assembled for the build host would fail at the first Render with
    // a linker error rather than at startup with a sentence.
    println!(
        "cargo:rustc-env=VIEWWSTUDIO_HOST={}",
        std::env::var("TARGET").unwrap_or_else(|_| "unknown".into())
    );
}

/// Put the icon inside the Windows executable, where Explorer, a shortcut and
/// the taskbar look for it.
///
/// A `.res` file, which the MSVC linker takes like any object: a list of
/// resources, each a small header and its bytes. Written here rather than by
/// `rc.exe` from a `.ico`, so a build needs no extra crate and no picture in
/// the repository. The GNU linker wants COFF instead and gets no icon.
fn windows_icon() {
    let is = |key: &str, value: &str| std::env::var(key).is_ok_and(|v| v == value);
    if !is("CARGO_CFG_TARGET_OS", "windows") || !is("CARGO_CFG_TARGET_ENV", "msvc") {
        return;
    }
    const ICON: u16 = 3;
    const GROUP_ICON: u16 = 14;
    fn resource(out: &mut Vec<u8>, kind: u16, id: u16, data: &[u8]) {
        let length = u32::try_from(data.len()).expect("an icon is small");
        out.extend(length.to_le_bytes());
        out.extend(32u32.to_le_bytes()); // this header
        for number in [kind, id] {
            out.extend([0xFF, 0xFF]); // a number, not a name
            out.extend(number.to_le_bytes());
        }
        out.extend([0; 4]); // data version
        out.extend(0x1030u16.to_le_bytes()); // moveable, pure, discardable
        out.extend(0x0409u16.to_le_bytes()); // US English
        out.extend([0; 8]); // version, characteristics
        out.extend(data);
        out.resize(out.len().next_multiple_of(4), 0);
    }

    let sizes = [16u32, 32, 48, 64, 256];
    let mut res = Vec::new();
    resource(&mut res, 0, 0, &[]); // what marks the file as 32-bit resources
    let mut group = vec![0, 0, 1, 0, sizes.len() as u8, 0];
    for (id, side) in (1u16..).zip(sizes) {
        // A BITMAPINFOHEADER, the picture bottom row first as BGRA, and the
        // old one-bit mask, empty: the alpha channel is what is used.
        let mut bitmap = Vec::new();
        bitmap.extend(40u32.to_le_bytes());
        bitmap.extend(side.to_le_bytes());
        bitmap.extend((side * 2).to_le_bytes()); // picture and mask
        bitmap.extend(1u16.to_le_bytes());
        bitmap.extend(32u16.to_le_bytes());
        bitmap.extend([0; 24]);
        for row in app_icon::draw(side).chunks_exact(side as usize * 4).rev() {
            for &[red, green, blue, alpha] in row.as_chunks().0 {
                bitmap.extend([blue, green, red, alpha]);
            }
        }
        let mask = side.div_ceil(32) * 4 * side;
        bitmap.resize(bitmap.len() + mask as usize, 0);

        let shown = u8::try_from(side).unwrap_or(0); // 0 says 256
        group.extend([shown, shown, 0, 0, 1, 0, 32, 0]);
        group.extend(
            u32::try_from(bitmap.len())
                .expect("an icon is small")
                .to_le_bytes(),
        );
        group.extend(id.to_le_bytes());
        resource(&mut res, ICON, id, &bitmap);
    }
    resource(&mut res, GROUP_ICON, 1, &group);

    let path = std::path::PathBuf::from(std::env::var_os("OUT_DIR").expect("cargo sets OUT_DIR"))
        .join("icon.res");
    std::fs::write(&path, res).expect("writing the icon resource");
    println!("cargo:rustc-link-arg-bins={}", path.display());
}

/// Bake an absolute path to the toolchain's `libstd` into every binary.
///
/// # Why a build script has to do what `-C rpath` already claims to
///
/// The studio links `libstd-<hash>.so` dynamically (`.cargo/config.toml`,
/// `prefer-dynamic`) so that a panic inside previewed code is caught by the
/// host's `catch_unwind` rather than aborting the process — see
/// `src/loaded.rs`'s panic section for why both sides have to share one
/// `std`. That makes the binary depend on a file in the toolchain, and the
/// loader has to find it when the studio starts.
///
/// `cargo run` arranges that with `LD_LIBRARY_PATH`. A binary started any
/// other way — a desktop entry, a double click, a bare
/// `./target/debug/viewwstudio` — has only its runpath, and rustc's own
/// `-C rpath` computes a `$ORIGIN`-relative path **for the directory rustc
/// linked into** (`target/debug/deps/`), while cargo copies binaries one
/// level up (`target/debug/`). The relative entry is therefore wrong by one
/// `..` for exactly the binary a person launches, and the studio that
/// supposed to survive a guest panic dies before drawing a window:
///
/// ```text
/// target/debug/viewwstudio: error while loading shared libraries:
/// libstd-<hash>.so: cannot open shared object file
/// ```
///
/// An absolute path has no such ambiguity: it names where the file is on the
/// machine that built, which is the machine that runs a dev checkout. The
/// packaged studio cannot use it — the build machine's toolchain is not on
/// the install machine — which is why `.cargo/config.toml` also carries the
/// two `$ORIGIN`-relative entries for the layouts `packaging/package.sh`
/// installs into, where the depth *is* fixed.
///
/// Unix only, and not because Windows links `std` statically — it does not,
/// since `.cargo/config.toml` sets `prefer-dynamic` there too. Because Windows
/// has **no runpath at all**: `LoadLibrary` reads the executable's own
/// directory, the system directories and `PATH`, never a list baked into the
/// image, so there is nothing for this function to write. Windows gets the same
/// guarantee by having the DLL placed beside the executable —
/// `packaging/package.sh`'s `copy_windows_std`.
///
/// A phone target never runs the studio. The `libstd` check rather than a bare
/// `is_dir` so that an unexpected sysroot layout degrades to the `cargo run`
/// behaviour instead of baking a path to nothing.
fn link_arg_rpath() {
    let target = std::env::var("TARGET").unwrap_or_default();
    if ["windows", "android", "ios"]
        .iter()
        .any(|os| target.contains(os))
    {
        return;
    }
    let rustc = std::env::var("RUSTC").unwrap_or_else(|_| "rustc".into());
    let Some(sysroot) = std::process::Command::new(&rustc)
        .arg("--print")
        .arg("sysroot")
        .output()
        .ok()
        .filter(|out| out.status.success())
        .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_string())
    else {
        return;
    };
    // The same directory `compile::sysroot_lib` finds at runtime, reached
    // through the triple this build is *for* rather than the host triple
    // `rustc -vV` would report, so a cross-compiled studio gets its own
    // target's libstd rather than the build machine's.
    let lib = std::path::Path::new(&sysroot)
        .join("lib")
        .join("rustlib")
        .join(&target)
        .join("lib");
    let holds_libstd = std::fs::read_dir(&lib).is_ok_and(|entries| {
        entries
            .flatten()
            .any(|entry| entry.file_name().to_string_lossy().starts_with("libstd-"))
    });
    if !holds_libstd {
        return;
    }
    println!("cargo:rustc-link-arg=-Wl,-rpath,{}", lib.display());
}

/// Set `VIEWWSTUDIO_BUILD` from the checkout, unless the release workflow
/// already set it.
///
/// # Why the About box used to be useless
///
/// `about::build` reads `option_env!("VIEWWSTUDIO_BUILD")` and falls back to
/// the string "development build". Nothing ever set the variable outside a
/// release workflow that does not exist yet, so **every** build — including one
/// a user is running — reported "development build", and the field in a bug
/// report carried no information at all.
///
/// `git describe --always --dirty --tags` is the answer a checkout can give:
/// `v0.1.0-3-gab12cd`, or a bare short hash in a repository with no tags, with
/// `-dirty` appended when the working tree has uncommitted changes — which is
/// exactly the thing you want to know before trusting a bug report against a
/// commit.
///
/// A source tarball with no `.git`, and a machine with no `git`, still fall
/// back to "development build" through `about`. That is the honest answer
/// there, and it is now the *rare* answer rather than the only one.
///
/// `rerun-if-changed` on `.git/HEAD` and the packed refs keeps the stamp
/// current across a checkout or a commit without rebuilding on every `cargo
/// build`.
fn build_identifier() {
    if std::env::var_os("VIEWWSTUDIO_BUILD").is_some() {
        // The release workflow's value wins: it names the release, and this
        // would overwrite it with a description of the builder's checkout.
        return;
    }
    let Some(root) = git_root() else { return };
    for path in ["HEAD", "packed-refs"] {
        println!("cargo:rerun-if-changed={}", root.join(path).display());
    }
    let described = std::process::Command::new("git")
        .args(["describe", "--always", "--dirty", "--tags"])
        .current_dir(std::env::var("CARGO_MANIFEST_DIR").unwrap_or_else(|_| ".".into()))
        .output()
        .ok()
        .filter(|out| out.status.success())
        .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_string())
        .filter(|described| !described.is_empty());
    if let Some(described) = described {
        println!("cargo:rustc-env=VIEWWSTUDIO_BUILD={described}");
    }
}

/// The `.git` directory above the manifest, if this is a checkout at all.
fn git_root() -> Option<std::path::PathBuf> {
    let manifest = std::path::PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").ok()?);
    manifest
        .ancestors()
        .map(|dir| dir.join(".git"))
        .find(|candidate| candidate.is_dir())
}
