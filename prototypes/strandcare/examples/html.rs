//! Write the website's HTML for one screen to a file, on the host, to look
//! at the DOM backend's output without a wasm build.
//!
//!     cargo run --features dom --example html -- out.html [page|13 for sign-in] [wide|narrow]
#[cfg(feature = "dom")]
fn main() {
    let mut args = std::env::args().skip(1);
    let out = args.next().unwrap_or_else(|| "out.html".into());
    let page: usize = args.next().and_then(|s| s.parse().ok()).unwrap_or(13);
    let wide = args.next().is_none_or(|s| s != "narrow");
    let runtime = vieww::Runtime::new();
    let st = strandcare::state(&runtime, page.min(12));
    st.signed.set(page < 13);
    let site = strandcare::dom::Site {
        st,
        wide: runtime.signal(wide),
    };
    let mut tree = vieww::ElementTree::with_runtime(runtime);
    let root = tree.set_root(site);
    let html: String = vieww_platform_web_dom::tree::walk(&tree, root)
        .iter()
        .map(vieww_platform_web_dom::VNode::to_html)
        .collect();
    let css = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../kit/web/site.css"))
        .unwrap_or_default();
    std::fs::write(&out, format!("<!DOCTYPE html><meta charset=utf-8><meta name=viewport content='width=device-width,initial-scale=1'><style>{css}</style><div id=app>{html}</div>")).unwrap();
    println!("{out}");
}

#[cfg(not(feature = "dom"))]
fn main() {
    eprintln!("build with --features dom");
}
