//! Write the website's HTML for one screen to a file, on the host, to look
//! at the output without a wasm build.
//!
//!     cargo run --example html -- out.html [section number | 12 for sign-in] [wide|narrow]
fn main() {
    let mut args = std::env::args().skip(1);
    let out = args.next().unwrap_or_else(|| "out.html".into());
    let page: usize = args.next().and_then(|s| s.parse().ok()).unwrap_or(12);
    let wide = args.next().is_none_or(|s| s != "narrow");
    let runtime = vieww::Runtime::new();
    let (spec, st) = strandfield::site(&runtime, wide);
    std::fs::write(&out, strand_kit::render_html(runtime, spec, st.nav, page)).unwrap();
    println!("{out}");
}
