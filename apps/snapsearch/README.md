# SnapSearch

Find a photo by describing it, or by handing it one. A real application:
it reads your actual photo folder, indexes it in the background, searches
it by embedding similarity, and opens what it finds full screen.

Built on `vieww` (expected as a sibling directory, `../vieww`).

```console
cargo run                       # reads ~/Pictures, or $SNAPSEARCH_PHOTOS
SNAPSEARCH_PHOTOS=~/Photos cargo run
cargo test
```

## What it actually does

**Reads real photos.** On a phone they come from the phone's own library
(see "The person's photos" below). On a desktop it scans
`$SNAPSEARCH_PHOTOS`, or `~/Pictures`, four directories deep, skipping hidden files, up to 2000 photos. Each one
is read, decoded and downscaled to a 256px thumbnail through
`vieww_asset::decode_sized`. Files dropped onto the window are added the
same way, via `FrameDriver::take_dropped_files()`.

If no photos are found it opens on a small generated set and the header
says `SAMPLE SET · NO PHOTOS FOUND`. It never presents a gradient as a
photograph.

**Indexes off the frame thread.** Decoding a JPEG is milliseconds;
embedding one through CLIP is tens of milliseconds. A thousand photos is
therefore a minute of work, and on the UI thread that is a minute of frozen
application. The whole job — read, decode, downscale, embed — goes to
`vieww_foundation::task::Spawn`, and the UI thread only drains finished
photos, twelve a frame. The grid fills in while you use it, and the header
counts down `INDEXING · 412 LEFT`.

This is why `Embedder` is `Send + Sync`: the model runs on the worker.

**Remembers what it embedded.** Vectors are cached through
`vieww_foundation::Storage`, keyed on path + size + mtime + encoder name.
A second launch reads them back instead of re-running the model. Without
this, CLIP over a real library would re-embed everything on every start.
The encoder is in the key because one encoder's vectors are meaningless to
another, and serving one to the other produces confident nonsense.

**Opens a photo full screen.** Tapping a result opens it, kicks off a
full-resolution decode on a worker, and swaps it in when it lands — the
thumbnail is shown scaled until then, so there is something to look at
immediately. A decode that finishes after you have moved on is discarded
by identity check rather than appearing over the wrong picture.

## The embedding model

Finding a photo from a description needs a model that puts images and text in
one space. Every phone build carries one: **TinyCLIP ViT-40M/32 + Text-19M**
(Microsoft, MIT licence, LAION-400M), run on the device by `src/embed/`:

| File | What it is |
|---|---|
| `net.rs` | both CLIP towers as plain arithmetic over one matmul kernel (`matrixmultiply`: NEON on a phone, AVX on a desktop). No tensor framework, no C toolchain. |
| `bpe.rs` | CLIP's tokenizer, built from the published merge list in `assets/`. |
| `pack.rs` | the weight file: `safetensors`, f32 or f16, borrowed from the binary rather than copied. |
| `clip.rs` | preprocessing, prompt ensemble, and the `Embedder` the app talks to. |
| `local.rs` | the old colour-and-edge descriptor. Still the fallback when a build has no model, and the app says so on screen. |

`build.rs` fetches the published weights for Android and iOS targets, packs
them as half precision (337 MB → 160 MB) and compiles them in. A phone build
with no model fails rather than shipping a search that matches on colour.
`SNAPSEARCH_MODEL_DIR` points it at a local copy; `SNAPSEARCH_NO_MODEL=1`
skips it for a type-check.

On a desktop, point the app at any model in Hugging Face's `CLIPModel` layout:

```console
./scripts/fetch-clip.sh
SNAPSEARCH_CLIP_DIR=models/clip cargo run
```

### Measured, with the real weights

`tests/real_model.rs` runs the published weights over real image files and
asserts that plain descriptions retrieve the right pictures, in all three
configurations a build can run in. On a GitHub Linux runner (one core per
image):

| | per image | per text query | retrieval |
|---|---|---|---|
| f32 weights from a directory | 74 ms | 27–49 ms | 6 of 6 |
| f16 pack compiled in (a phone build) | 76 ms | 27–50 ms | 6 of 6, same scores to three decimals |
| the same, low-memory mode (phones under 4.5 GB) | 110 ms | 60–68 ms | 6 of 6, same scores |

A described picture scores about 0.25–0.33; unrelated ones 0.11–0.15. It is
ignored by default because it needs the weights:

```console
SNAPSEARCH_CLIP_DIR=models/clip cargo test --release --test real_model -- --ignored --nocapture
```

Low-memory mode leaves the weights packed in the binary and widens a layer at
a time, so the model costs no resident memory beyond the layer in use.

## The person's photos

| | How the app gets them |
|---|---|
| Android | the runtime permission (`READ_MEDIA_IMAGES`, or the pre-13 storage one), asked when the person taps **Allow access** and never at launch; then `MediaStore` through the framework's `PhotoLibrary`. A grant made in Settings is noticed on return; photos taken later join within half a minute. |
| iOS | the system picker (**Choose photos**), up to 100 at a time, kept in the app's own folder so they are there next launch. |
| desktop | `$SNAPSEARCH_PHOTOS`, else `~/Pictures`. |

Until then the grid shows the generated sample pictures and says so.
`tests/photo_access.rs` covers each branch against scripted services.

Vectors are cached in an append-only log (`cache.rs`), one short append per
photo.

## Built on the 2026-08-26 `vieww`

**Frosted glass** behind the search sheet and the detail view — `Filtered`,
blur as a σ (8.0 ≈ CSS `blur(24px)`) with a desaturation chained on, which
composes into the same matrix and stays one pass. **Staggered reveal** of
results via a `Timeline` attached once at startup so a completed search can
replay it. **Collapsing header** off one `ScrollTimeline`. **Motion from
theme tokens** on `Motion::expressive()` — spatial springs overshoot,
effects springs never do, and a test asserts it.

### A defect found on the way in

Wrapping the screen in that blur made **every photo disappear**.
`src/bin/filter_probe.rs` reduces it to stock widgets:

| subtree inside the `Filtered` | `filtered_layers` | result |
|---|---|---|
| plain content | 1 | filtered correctly |
| a `Scrollable` alone | **0** | content intact, no blur — filter dropped |
| plain content *and* a `Scrollable` | 1 | plain part filtered, **scrollable's content lost** |

A `Scrollable`'s viewport is a repaint boundary, and a boundary records into
a layer the filter's offscreen pass never reads. The third row is the
dangerous one: missing *content*, not a missing effect, and nothing reports
it. The app filters on each side of the boundary instead. Also:
`SceneReport::skipped_filters` — cited as the way to catch a dropped filter
— is GPU-only and does not compile against a CPU report.

The previous round's CPU glyph-transform bug is **fixed upstream**, with the
same one-line change, so that patch is gone from here.

## Verified, not assumed

`cargo run --bin screenshot --features cpu` renders the app through `vieww`'s
CPU backend — no display, no GPU — against real image files. Looking at
those pictures is what caught, across this and previous rounds: an
invisible reference picker (a horizontal `Scrollable` collapses to zero
height), a progress dialog pinned only horizontally, the FAB overlapping the
sheet's own Search button, an inverted flip formula, search results
reshuffling themselves mid-view, `"sunset over water"` returning pink
flowers (averaging a warm vector with a cold one lands on magenta), and a
detail caption hugging the right edge (`CrossAxisAlignment::Center` sizes
each line to its own text, leaving `TextAlign` no width to centre within).

Tests cover retrieval, not just plumbing — `"sunset"`, `"the ocean"`,
`"a walk in the forest"` and `"flowers"` must each rank their own subject
first, and the encoder only ever sees pixels, never the label it is judged
on — plus the real-file path end to end: scan, decode real PNGs on workers,
embed, and a cache round-trip proving a second run re-embeds nothing.

## Known limits

- **Nothing here has run on a physical phone.** The Android and iOS apps
  build and are signed in CI with the model inside (the APK is 152 MB); the
  permission dialog, `MediaStore` and the iOS picker are written against the
  platform APIs and type-checked for both targets, and the app's side of each
  is tested against scripted stand-ins. The first run on a device is still
  to do.
- **Indexing speed on a phone is unmeasured.** 76 ms an image on a desktop
  core suggests a few hundred on a phone core; a 2,000-photo library would
  then take some minutes, once, in the background.
- **2,000 photos**, newest first (`SCAN_LIMIT`). The index is a linear scan,
  which is instant at that size and would want an ANN index well past it.
- **iOS searches what the person picks**, not the whole library — that needs
  PhotoKit authorization, which the framework does not have.
- **English.** CLIP's text tower was trained on English captions.
- No shared-element flight from the grid into the detail view.
