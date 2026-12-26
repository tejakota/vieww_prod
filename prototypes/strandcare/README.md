# strandcare

Strandcare: a home care prototype built on vieww. A sign-in screen with a
feature slideshow, then thirteen
connected screens (scheduling, visit verification, clinical notes, billing,
workforce compliance and others) on sample data for a fictional agency. No
real data, no server.

## Get the website files

**From CI:** Actions → **3 · Build** → Run workflow → Project `strandcare`,
platform web. The run's artifact `site-strandcare` is the whole site:

    index.html
    strandcare.js            the wasm loader
    strandcare_bg.wasm       the application
    vieww-gpu-web.js         the browser side of the WebGPU renderer
    snippets/…/inline0.js    the browser bridge's script

Unzip it and upload the folder as it is, keeping `snippets/`, to Cloudflare
Pages or any other static host.

**Locally:**

```sh
rustup target add wasm32-unknown-unknown
prototypes/strandcare/build-site.sh          # -> prototypes/strandcare/dist/
```

## What the browser can do with it

The page is a canvas drawn by vieww, with the browser bridge
(`WebApp::browser_bridge`) keeping invisible HTML in step with it:

- **Text:** select with the mouse, copy, find in page (the app scrolls to a
  match that is out of view), screen readers, reader mode.
- **Fields:** each text field has a real `<input>` over it, so the phone
  keyboard, IME, paste, autofill and password managers work.
- **Font size:** follows the browser's default text size.
- **Translation:** when the browser translates the page, the canvas is
  redrawn with the translated words.
- **Zoom:** browser zoom and pinch zoom are redrawn sharp.
- **Graphics card:** frames are drawn with WebGPU wherever the browser has
  a hardware adapter. The first GPU frame is checked against the CPU's, both
  as rendered and as it lands on the canvas, before it is shown; any failure
  hands the page to the CPU rasteriser. Every frame is drawn at full
  resolution on either path.

Address-bar switches, for testing:

| switch | effect |
|---|---|
| `?stats=on` | a corner label says whether the graphics card or the processor is drawing, and why |
| `?gpu=off` | always draw on the processor |
| `?gpu=software` | also accept a software WebGPU adapter |
| `?soft=on` | on the processor, draw moving frames at reduced resolution and sharpen at rest |

## Look at it without a browser

```sh
cd prototypes/strandcare
cargo run --example render -- shots          # every screen as PNG, desktop and phone
```

## Where things are

| file | what it is |
|---|---|
| `src/model.rs` | the sample data and every rule that connects one section to another |
| `src/pages.rs` | the thirteen screens |
| `src/login.rs` | the sign-in screen and feature slideshow |
| `src/lib.rs` | the shell: navigation, page transitions, swipe and scroll, start-up |
| `web/index.html` | the host page: one canvas, the loader, and the WebGPU shim's import map |

## Known gaps

- Text entry is used only on the sign-in screen (any value signs in);
  elsewhere choices are made by tapping.
- Voice transcription, photo search and the assistant's drafts are simulated.
- Light theme only; state resets on reload.
- In a field, a click puts the caret at the end; arrow keys move it from
  there. Text selection inside a field is not drawn.
- Selecting text by touch is not available: a touch on the canvas is the
  app's (scroll, swipe). Zoomed in, pan with two fingers.
- Buttons are not yet announced as buttons to screen readers; their labels
  are read as text.
- Translation has been tested by rewriting the hidden text the way a
  translator does, not with a browser's own translator.
- The WebGPU path has not been seen on a real graphics card by its author:
  headless Chrome cannot show a WebGPU canvas, so there the canvas check
  fails and the processor draws.
- On the processor, scrolling a phone-sized screen is sharp but not smooth.
