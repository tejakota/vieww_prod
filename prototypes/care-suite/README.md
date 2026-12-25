# care-suite

Care Operations Suite: a home care prototype built on vieww. Thirteen
connected screens (scheduling, visit verification, clinical notes, billing,
workforce compliance and others) on sample data for a fictional agency. No
real data, no server.

## Get the website files

**From CI:** Actions → **3 · Build** → Run workflow → Project `care-suite`,
platform web. The run's artifact `site-care-suite` holds `index.html`,
`care_suite.js` and `care_suite_bg.wasm`. Unzip it and upload the three files
together to Cloudflare Pages or any other static host.

**Locally:**

```sh
rustup target add wasm32-unknown-unknown
prototypes/care-suite/build-site.sh          # -> prototypes/care-suite/dist/
```

## Look at it without a browser

```sh
cd prototypes/care-suite
cargo run --example render -- shots          # every screen as PNG, desktop and phone
```

## Where things are

| file | what it is |
|---|---|
| `src/model.rs` | the sample data and every rule that connects one section to another |
| `src/pages.rs` | the thirteen screens |
| `src/lib.rs` | the shell: navigation, page transitions, swipe and scroll, start-up |
| `web/index.html` | the host page: one canvas and one script |

## Known gaps

- Text entry is not used; choices are made by tapping.
- Voice transcription, photo search and the assistant's drafts are simulated.
- Light theme only; state resets on reload.
