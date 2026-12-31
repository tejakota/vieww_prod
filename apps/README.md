This folder consists of real apps that must be deployed in mobiles and
desktops (if supported).

## How they move (UX-03)

Every app sits on one motion, gesture and sensor layer, `vieww-ui-kit`'s
`flow` and `sense`, so they move as one hand made them:

| rule | what it is here |
|---|---|
| smooth | springs with the release velocity carried through; a finger is never behind a spring |
| flowing | lists arrive as a staggered wave; scrolls are flung and bounce |
| sliding | pushed screens slide in and are swiped back; tabs are pages swiped between (twin) |
| fluid | a target can change mid-flight and the motion bends to it with no restart |
| interactive | controls sink under the finger and tick (haptics); the system Back button works in every app |
| sensors | the accelerometer: twin's room leans, 3's post turns, soma looks round the body, upxcale's divider slides; a shake clears SnapSearch's search |

And the rules that make it fit any phone on any graphics path:

* **Any size.** twin and 3 are laid out from the surface they are given and
  its safe area, and tested headless from 280 to 844 wide with no overflow.
* **Any tier.** Effects follow `QualityProfile`: the low tier keeps movement
  and drops fades; tilt is only listened for where idle motion is in budget;
  3 renders its 3D at the tier's scale.
* **Any rasteriser.** twin's scenes and sprites are baked to images, one
  picture moved rather than thousands of rectangles filled, the same cost on
  the CPU path as on a GPU.
* **Nothing at rest.** A still screen asks for no frames. Reduced motion is
  honoured by the layer itself, so no app has to remember to.

## The apps

All four are migrated off the old vello-backed vieww onto the in-repo
`vieww_base` checkout — `vieww_paint::native::NativeRenderer` is the one
renderer, headless and windowed alike (see `vieww_base/docs/
RENDERER-MIGRATION.md`) — and each carries the UI enrichment pass: real
frosted glass where a flat translucency stood in, transitions and elevation
where screens appeared instantly and floated flat, and the host platform's
control shapes through `ThemeData::platform`.

Each app also carries a **round-3 capability ramp-up**: the new framework
crates put to work rather than merely linked. `upxcale` measures what it
ships (the compare sheet's `vieww-dataviz` chart of plain-4x vs sharpened);
`snapsearch` shows the embedding space it promises (a `vieww-dataviz::force`
map of the library, matches ringed in viridis); `vavlt` composes the grant
(the Activity tab's `vieww-dataviz::hierarchy` treemap of what was handed
over); `three` renders its captures through the framework's own 3D stack
(`vieww-3d`: depth buffer, lights, shadows) by default.

| app | what it is | status |
|---|---|---|
| **3** (`three/`) | temporal 3D capture and the `.3` binary container, plus the social product around it — profiles, feeds, remixes. `three-vieww` owns media state + presentation prep for Vieww. | round 3: the capture renders through `vieww-3d` by default (engine.rs: MeshFrame bridge, orbit-camera mapping, light rig, occluded instanced motes, `Viewport3D`); the painter stays a toggle away and remains the wireframe path; 37 tests in `vieww-integration` |
| **vavlt** (`vavlt/`) | consent-first photo vault: keeps smaller, checked copies and puts them back. One Vieww UI (`crates/app`) mounted by desktop, Android and iOS hosts; codec measurement harness with audit chain. | round 3: the Activity tab's composition card — what was handed over as a `vieww-dataviz::hierarchy` treemap (by class, by bytes, the engine's own numbers); 5 new unit tests; a mixed-vault screenshot state |
| **upxcale** (`upxcale/`) | photo upscaler — Lanczos-3 resampler + unsharp mask behind a real render flow (grid → picker → progress → compare); takes the person's own photos and saves to their gallery. | enriched round 2: landing masthead with a live count chip, fresh-tile success mark, ramped AFTER chip on the compare stage; 21 tests pass |
| **SnapSearch** (`snapsearch/`) | find a photo by describing it, or by handing it one. Joint embedding space; an on-device CLIP model (TinyCLIP ViT-40M/32) in every phone build; reads the phone's own photo library. | round 3: the Space view — the library placed on a deterministic `vieww-dataviz::force` map of its own embeddings, kNN cosine links, mean-colour dots, viridis match rings, tap-to-open; 43 tests |
| **twin** (`twin/`) | a pixel twin that learns the person it belongs to, and lives in a small world while they are away. See `twin/CONCEPT.md` for where it is headed. | a working twin on one phone (`src/life.rs`): tell it things and ask for them back, correct or drag its personality and it speaks differently, walk it about by tapping the ground, signal to it in Morse and feel it answer; saved between launches. Rules over a memory, not a language model. No server, so no other people's twins and nothing to encrypt yet. |
| **U** (`u/`) | an offline decision companion: bring any situation, read back an assessment; a persona it learns a question at a time. The app and the six crates of its decision engine (`crates/`), its own workspace. | moved here from `vieww_base/examples/u` (2026-12-28). A new mark (the letter holding an eye) everywhere U shows itself: launcher icon, the top of home, the companion at the centre of home and in settings, the splash that assembles it, the sheets and the lock; primary buttons' labels centred and the workspace's and history's cards given the margin the other rooms keep; the companion leans with the phone; the haptics setting fires haptics; everything it keeps is sealed (`sealed/`). 94 tests. Also in the bundle (`bundle/`). |
| **Cheyi** (`cheyi/`) | a private voice assistant that is a hand: touch it and talk. The day on five fingers, birthdays and wishes, and somebody to let it out to. | one home screen and settings; everything on the phone and sealed; an optional sealed copy in the person's own Qdrant and an optional masked question to a language model; a ledger of every byte sent; the hand is a rigged, lit 3D one, a woman's or a man's, with thirty gestures. 56 tests. Not yet run on a phone. |
| **travelnn** (`travelnn/`) | trips planned from the leave you actually have: holidays (from a company's PDF or Excel list) and leaves in, long breaks and a route for each out, on OpenStreetMap. The website is the same screens through `vieww-platform-web-dom`. | accounts, sync and group plans, everything encrypted on the device; a Rust API (`server/`, or `worker/` and `pages/` on Cloudflare) in front of Qdrant; 86 tests. Also in the bundle (`bundle/`). |

## renders/

Each app ships the three receipts, following the `film_lab/renders`
convention:

- `sheet.png` — the audit surface: every screen of the app's story on one
  dark plate, numbered and captioned.
- `anim.gif` — the motion receipt: the app's flow as a seamless loop
  (two-pass palette GIF, floyd-steinberg dither — the house recipe).
- `metrics.txt` — the measured numbers, including the `gif=` receipt line.

Every receipt is now a **real render** of the real app through the native
rasteriser, headless, no display and no adapter:

- **upxcale** — `examples/shots.rs`, its clock advanced so route
  transitions settle before capture.
- **SnapSearch** — `src/bin/screenshot.rs`, the app's nine states
  including a live encoder-progress frame, the staggered reveal, and the
  no-match empty state.
- **3** — the receipts test in `examples/social-app` mounts the social
  shell through `vieww-test-harness`; the GIF's thirty frames are thirty
  real renders of the 3-second `demo_capture()` playing through the
  actual frame loop, the way the feed shows it — engine-rendered now,
  through `vieww-3d`.
- **vavlt** — the screenshot suite (`crates/app/tests/screenshots.rs`)
  renders phone and desktop, dark and light — forty PNGs; the sheet
  carries eight of them.

The archives these folders replaced were removed once extracted; this
pass replaced the reproductions the first receipts shipped with the
renders themselves.

Every receipt is regenerable: each app carries `tools/make_receipts.py`,
which composes the sheet and the GIF from the screenshot tool's own
output (`shots/`, `target/screens`, `target/moment`) — the two-pass
palette, floyd-steinberg-dithered GIF recipe and the dark-plate sheet
layout live in one script per app rather than in a session's history.

## sealed/

What an app keeps about a person, encrypted before it is written anywhere:
a key made on the device, AES-256-GCM sealing bound to each record's name,
sealed files and sealed lines for append-only logs, and the `Record` a
database is handed (an opaque owner, a kind, a name, ciphertext). U's event
log and decision store, twin's memory, the journal of 3 and snapsearch's
photo vectors are kept through it; a file from
before is read once and written back sealed. Nothing in it opens a
connection: `Remote` is the seam a database client implements. Its own
module documentation says what this protects and what it does not.

Not sealed, on purpose: vavlt's vault (a device key lost would be the
photographs lost, and it needs a passphrase and a recovery path first, as
its own `store.rs` says), the `.3` posts of 3 (a post is what it publishes),
and the copies snapsearch makes of photos picked from the gallery. soma and
upxcale keep nothing about a person; travelnn already encrypts end to end.
