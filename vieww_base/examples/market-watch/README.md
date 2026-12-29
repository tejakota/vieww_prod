# Market Watch — Valdi vs Flutter vs Vieww

One screen, written in three frameworks, measured the same way on real phones,
with each framework as it ships: Valdi as native Android views from a release
build, Flutter as its release APK, Vieww as its APK on its CPU rasterizer and
on its GPU path.

The point of it is the report's **target** section: every measure, on every
phone, where Vieww trails the better of the two rivals, with the number to
reach.

The screen is a live stock-ticker list: rounded shadowed cards, a circular
avatar, two text lines, a 32-point sparkline, a price and a red/green pill,
under a gradient header holding the portfolio total. All versions use the
same data generator, tick rule and load schedule, and
`cargo test -p market-watch` checks that the Rust data matches the
TypeScript generator row for row. Flutter's own test
(`compare/flutter/test`) holds it to the same rows and the same schedule.

What is not the same: the font. Valdi and Flutter draw Android's Roboto, Vieww
the face it carries. The strings, sizes and weights are equal.

## Running it

Actions → **2 · Devices** → Run workflow → **Phone farm: "Valdi vs Vieww
(Android)"**, with the tiers you want (low / mid / high). It runs from `main`
only, like the rest of the farm, and needs the farm's secrets
(`DEVICE_FARM_PROJECT_ARN`, and `AWS_ROLE_ARN` or an access key pair).

| phase | job | does |
|---|---|---|
| 1 | `compare-vieww-apk` | Vieww's APK (`dev.vieww.marketwatch`) |
| 1 | `compare-valdi-apk` | Valdi's APK (`com.snap.valdi.marketwatch`), built as Valdi ships, Valdi pinned in `ci.toml` |
| 1 | `compare-flutter-apk` | Flutter's APK (`dev.compare.marketwatch_flutter`), Flutter pinned in `ci.toml` |
| 2 | `compare-farm` | all three on every picked phone |
| 3 | `compare-report` | `COMPARE.md` + `compare.json` → job summary and `ci-runs/compare-<branch>` |

### Wide: phones and machines

**Phone farm: "Valdi vs Vieww · wide (phones + machines)"** widens the run:

- **More phones.** The farm picks 8 phones spread cheapest → most capable instead of 3.
- **Your USB phone.** With *USB phone* ticked, `compare-usb` runs the same
  schedule on the phone plugged into your self-hosted `android` runner. That
  runner must be a Linux host with `adb`.
- **Machines.** `compare-machines` runs Vieww's CPU path headless (`cpu_bench`,
  the phone's 1081×2340 @ 2.75 frame) on GitHub's Linux, Windows and macOS
  runners, both x64 and arm64. When the *Linux / Windows / Mac* boxes are
  ticked, it also runs on your own `vieww-linux`, `vieww-windows` and
  `vieww-macos` machines. Each machine benches this ref and `main` side by
  side, with the serial walk the phones use and with its default walk. It then
  compares the pixel hashes per phase. A moved pixel fails the leg unless the
  commit carries a `Pixels-Changed:` line (docs/FIDELITY.md).

The report adds a machines table: p50 raster per phase, pixels vs main, and
the verdict. Hashes are only compared on the same machine, never across
machines.

**Runs from a branch:** only GitHub's machines and the report run. The farm,
the USB phone and your own machines run from `main` only. On a private repo,
the arm64, Windows and macOS runners use Actions minutes at their own rates.

## How Valdi is built

The way a Valdi developer ships an app: `valdi package android
--build_config release` for an arm64 phone. `compare/valdi/release-flags.mjs`
reads that command's flags from the pinned checkout's own CLI source
(`--snap_flavor=production -c opt`, the Android and arm64 flags), so the APK
follows Valdi if those flags change.

The JS engine is **QuickJS**. Valdi's workspace asks for Hermes, but Valdi
links Hermes only into debug-flavor and desktop builds, and JavaScriptCore only
on Apple platforms (`valdi/BUILD.bazel`), so a production Android build runs
QuickJS. The job asks Bazel's build graph which engines the APK links, rather
than reading strings in the binary, and fails if QuickJS is missing or Hermes is
present. It also checks for `lib/arm64-v8a/libvaldi.so` and that the APK is not
debuggable. It records all of this in `valdi-build.txt`, which the report
prints at the top.

### Build time

A cold build compiles Valdi's whole native stack from source: about 12,500
Bazel actions on a 4-core runner, about 80 minutes. Bazel's critical path is
under 6 minutes, so the rest is waiting for cores. The job keeps one cache
(`~/.cache/valdi-mw`):

- When Valdi's commit and `compare/valdi/` are unchanged, it reuses the built
  APK, and no build runs.
- When only the app changed, or Valdi moved, it warms Bazel's action and
  download caches, so only what changed is rebuilt. The action cache is capped
  at 3 GB to leave room for vieww's own caches.

The cache is saved when a job succeeds, so the first successful run pays the
80 minutes once. A bigger runner shortens that first build roughly in
proportion to its cores; set `runs_on` for `compare-valdi-apk` in `ci.toml`
to a larger runner label if your organisation has one.

### Two corrections to the Valdi app, 2026-12

Reports from before then compare unequal screens, in Valdi's favour on work
and against it on the long list:

- Its rows used Vieww's wide layout, which does not fit a phone: the company
  name had no width and was not drawn, and the price ran off the card. It
  now has the phone layout the other two draw, and their bold weights.
- Its 20,000-row results are mostly blank, and that is Valdi's own: every
  phone whose frames could be counted (seven, 2026-11-16) stopped drawing at
  that load. Valdi's guide offers `lazy` rows for very large lists; with them
  no row was drawn at any size (Galaxy A35, 2026-12-29, whose Valdi column is
  therefore of an empty list and means nothing), so they are not used.

## How Flutter is built

`compare/flutter/create.sh` runs `flutter create`, so the Gradle and release
settings are the ones every new Flutter app gets, and lays the app over it.
Then `flutter build apk --release --target-platform android-arm64`. The job
checks for ahead-of-time compiled arm64 code and that the APK is not
debuggable, and uploads the screen drawn at three phone widths
(`flutter-*.png`) to look at beside the others. It needs no secret and no
phone, so it runs from a branch.

The app is written as a Flutter developer would: `ListView.builder` with a
fixed extent, a listenable per row, a `CustomPainter` for the sparkline, and
no packages. It applies one change per frame in a `Ticker`, and prints the same
`__MW__` lines as Vieww, with frame times from the engine's `FrameTiming`.

## What each phone runs

Five configurations, each through the full schedule: **Vieww on its CPU
rasterizer**, **Valdi** (native Android views, drawn by HWUI), **Flutter**
(its own engine), **Vieww on
its CPU rasterizer with the row-parallel walk pinned serial** (the A/B leg
— same phone, same run, so the report can say what the pool bought) and
**Vieww on its GPU path**. They run in that order, with a minute's rest
between them, so heat from one run doesn't throttle the next. The A/B leg
skips its cold starts (the binary is the CPU pass's) and stays out of the
headline tables, which remain the comparison between frameworks.

The GPU path renders a depth-0 opaque frame — Market Watch's, on phones —
straight into the acquired swapchain image: one render pass, no `RGBA16F`
intermediate, no carry copies, no f16→8-bit blit, the planner's changed
atlases recorded into the frame's single submission. A plan with layers, a
translucent window, a resolution scale or a surface that refuses
`COLOR_ATTACHMENT` usage takes the blit route instead.

Per configuration: 5 cold starts (`am start -W`), then this schedule, which
each app plays by itself:

| phase | what changes | length |
|---|---|---|
| `load` | the list is replaced with 2,000 (then 20,000) rows | 2 s |
| `idle` | nothing; a framework that draws here is wasting battery | 2 s |
| `tick` | three rows and the header get new prices | 1 s |
| `jump` | the list jumps 4,000 px | 1 s |
| `scroll` | 8 px every frame | 8 s |
| `live` | 8 px and three rows ticking every frame | 8 s |
| `storm` | every visible row and the header ticking every frame | 8 s |
| `thermal` | `live` for a minute, at 2,000 rows | 60 s |

Each continuous phase applies one change per drawn frame: Vieww in
`before_frame`, Flutter in a `Ticker`, Valdi on its platform draw callback
(`onNextDraw`).

### The GPU pass's two routes, on one phone

Unset, the renderer measures both routes on the phone and keeps the faster
one (`vieww-platform-winit`'s `gpu_route`): it starts direct, and where the
GPU frame does not fit it tries the blit route for thirty frames. `adb shell
setprop debug.mw.direct 0` pins the blit route and `1` the direct one (the
app sets `VIEWW_GPU_DIRECT` from it; `adb shell setprop debug.mw.direct ""`
clears it). The app's `__MW__ {"ev":"route"}` line says which route the
numbers came through, with the medians it compared, and is printed again
whenever the route changes.

### The CPU pass's raster policy, on one phone

The CPU rasterizer's row-parallel walk (region clears, RGBA8 converts,
big composites, large scanline walks — everything above 128 device pixels
on the CPU path) runs on a persistent worker pool whose size the device
tier picks (`quality::raster_threads_for`). `adb shell setprop
debug.mw.threads 0` pins it serial and a number pins that many workers — the A/B
leg sets `0` — and unset leaves the tier's default (the app sets
`VIEWW_RASTER_THREADS` from it; `setprop debug.mw.threads ""` clears it).
The app's `__MW__ {"ev":"quality"}` line says what a run took: the thread
request and the cache budgets, straight from the phone.

`adb shell setprop debug.mw.profile 1` adds a `kinds` field to every
`stages` line — the raster stage split by command kind (text, paths,
shadows, layers, composites), the numbers that pick the next optimisation.
It costs two clock reads a command, so the farm leaves it off except on the
two CPU legs, whose A/B is then apples to apples.

## What is measured

SurfaceFlinger's per-layer timestats are the common yardstick. They time
Vieww's NativeActivity surface and Valdi's HWUI views the same way, giving
frames presented and the gap between them. Alongside that: each app's own
frame cost, HWUI's gfxinfo (Valdi), process CPU time, RSS and PSS, battery
temperature and thermal status, APK size, and a screenshot after each event.

A narrating app's numbers reach the runner as `__MW__` lines in logcat — one
line per event, which is why the app's emitter writes each as a single line.
A production Valdi narrates nothing at all: `--snap_flavor=production`
compiles its runtime logging out, and the 2026-11-14 run watched three phones
play the whole schedule without one `__MW__` line reaching logcat. So the
on-phone runner also carries the schedule itself and closes Valdi's phases at
the same wall-clock boundaries the app plays them by (both apps settle 1.5 s,
then the same lengths) — narration stays primary for an app that has it, and
a PASS asks the compositor for frames in the last phase, so a dead app cannot
pass the clock. Valdi's JS-side numbers (`render_ms`) are unobservable in a
build that ships; its columns come from SurfaceFlinger, `gfxinfo`, and the
runner's own per-phase measurements.

## Files

| path | what |
|---|---|
| `src/lib.rs` | the Vieww screen, model, schedule |
| `src/main.rs` | a development tool: the schedule headless, `cargo run --release -p market-watch -- OUT [--thermal]` |
| `examples/android.rs` | the Vieww phone app |
| `examples/gpu_plan.rs` | a development tool: what the GPU path is asked to redraw, carry and overdraw per phase at a phone's size and density, with no GPU — `cargo run --release -p market-watch --example gpu_plan -- [--size 393x851] [--dpr 2.75]` |
| `examples/kind_profile.rs` | a development tool: where a damaged frame's raster time goes, by kind of command, at 2.75x — `cargo run --release -p market-watch --example kind_profile` |
| `tests/retained_scroll.rs` | a scroll drawn by its damage shows the full frames, at 1x and 2.75x, and does carry |
| `compare/valdi/` | the Valdi app, `checkout.sh` (pins and prepares a Valdi tree), `release-flags.mjs` (Valdi's release flags) |
| `compare/flutter/` | the Flutter app and its tests, `create.sh` (makes the project it is built from) |
| `firebase/` | the free Test Lab runs: `probe/` (measures any app from outside), `merge_runs.py` |
| `device-farm/` | the farm's test spec, the on-phone runner, the package builder |
| `compare_report.py` | raw output → `COMPARE.md`; `--self-test` checks its parsers |
| `ci.toml`, `ci/jobs/` | the jobs |

## Known limits

- Android only. An iPhone leg would need a signed Valdi `.ipa` built on
  macOS, which this doesn't set up yet.
- SurfaceFlinger timestats need Android 10 or later. On older phones the
  presented-fps column is empty, and the app-side numbers remain.
