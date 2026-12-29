//! Draw the application icon, at every size a packager asks for.
//!
//! # Why the icon is generated rather than committed as a binary
//!
//! An application with no icon is an application with the operating system's
//! grey placeholder in the dock, the alt-tab strip, the taskbar and the
//! installer — and the studio had no icon file of **any** kind: no `.icns`, no
//! `.ico`, no PNG, nothing for a `.desktop` entry to point at.
//!
//! Committing a PNG would fix that and leave the repository with a picture
//! nobody can edit. This draws it instead, from the studio's own theme colours,
//! with the same `png` writer the screenshot harness uses — so the icon is
//! recoloured by changing a constant, reproducible from source, and reviewable
//! as a diff.
//!
//! ```text
//! cargo run -p viewwstudio --example icon -- packaging/icons
//! ```
//!
//! Writes `icon-16.png` through `icon-1024.png`. `packaging/package.sh` turns
//! those into the per-platform containers (`.icns`, `.ico`) where the tools to
//! do so exist, and falls back to shipping the PNGs where they do not.
//!
//! The picture itself is `viewwstudio::app_icon`, which the window and the
//! Windows executable show too.

use std::path::PathBuf;

/// The sizes every desktop platform between them asks for.
const SIZES: [u32; 8] = [16, 32, 48, 64, 128, 256, 512, 1024];

fn main() {
    let out = PathBuf::from(
        std::env::args()
            .nth(1)
            .unwrap_or_else(|| "packaging/icons".to_owned()),
    );
    std::fs::create_dir_all(&out).expect("the output directory");

    for size in SIZES {
        let pixels = viewwstudio::app_icon::draw(size);
        let path = out.join(format!("icon-{size}.png"));
        viewwstudio::png::write(&path, &pixels, size, size).expect("writing the PNG");
        println!("{}", path.display());
    }
}
