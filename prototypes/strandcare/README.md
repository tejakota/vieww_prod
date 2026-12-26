# strandcare

Strandcare: a home care prototype built on vieww. A sign-in screen with a
feature slideshow, then thirteen connected screens (scheduling, visit
verification, clinical notes, billing, workforce compliance and others) on
sample data for a fictional agency. No real data, no server.

The same screens build two ways:

- **The website** (`--features dom`, the default for `build-site.sh`): real
  HTML through vieww's DOM backend. The browser lays out and draws it, so
  text is sharp at any zoom, scrolling is the browser's, and selection, find,
  translation, the phone keyboard, autofill and screen readers need nothing
  special. About 370 KB of wasm.
- **The canvas** (`BACKEND=canvas`): every pixel drawn by vieww's own
  renderer, as a native app would be. About 4.7 MB of wasm.

## Get the website files

**From CI:** Actions → **3 · Build** → Run workflow → Project `strandcare`,
platform web. The run's artifact `site-strandcare` is the whole site:

    index.html
    site.css
    strandcare.js            the wasm loader
    strandcare_bg.wasm       the application
    fonts/                   Geist, under the Open Font License

Unzip it and upload the folder as it is to Cloudflare Pages or any other
static host.

The stylesheet and fonts are shared with the other prototypes and live in
`../kit/web`; the build copies them in.

**Locally:**

```sh
rustup target add wasm32-unknown-unknown
prototypes/strandcare/build-site.sh                    # the website -> dist/
BACKEND=canvas prototypes/strandcare/build-site.sh     # the canvas build -> dist/
```

## Look at it without a browser

```sh
cd prototypes/strandcare
cargo run --features dom --example html -- out.html 0 wide   # one screen of the website as HTML
cargo run --example render -- shots                          # every canvas screen as PNG
```

## Where things are

| file | what it is |
|---|---|
| `src/model.rs` | the sample data and every rule that connects one section to another |
| `src/pages.rs` | the thirteen screens, shared by both builds |
| `src/dom.rs` | the website's shell, sign-in screen and start-up |
| `src/lib.rs` | the shared building blocks, and the canvas build's shell and start-up |
| `src/login.rs` | the canvas build's sign-in screen |
| `web/index.html`, `web/site.css` | the website's host page and stylesheet: font, hover and focus states, motion, form controls |
| `web/canvas.html` | the canvas build's host page |

## Known gaps

- The sign-in accepts any value; elsewhere choices are made by tapping.
- Voice transcription, photo search and the assistant's drafts are simulated.
- Light theme only; state resets on reload.
- The website has been run in desktop Chrome and Chrome's phone emulation,
  not on a real phone or in Safari or Firefox.
- The canvas build's WebGPU path has not been seen on a real graphics card
  by its author.
