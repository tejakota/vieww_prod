# ViewW pending work

Everything known to be missing, in one place.

## How this file relates to `TRACKER.md`

They answer opposite questions and nothing belongs on both.

- [`TRACKER.md`](./TRACKER.md) is what has been **done**, and how it was
  verified. It is a record, written after the fact, and its value is that its
  claims are checkable.
- This file is what has **not**. Its value is different: it is the thing that
  stops a gap from being rediscovered, re-scoped and re-argued by the next
  person, and it is the answer to "what would I work on".

When an item here is finished it moves to `TRACKER.md` with the evidence
attached, and its entry here is deleted rather than ticked. A file of
struck-through lines is an archive; this is meant to be a worklist.

Every item says four things: **what** it is, **why** it is not done, **what**
it blocks, and **where to start** — a real command or a real file, not a
gesture. An item that cannot say the fourth is not understood well enough to be
written down yet, and there are two of those, marked as such.

## Read this before believing anything is easy here

Three facts sit behind most of the list and are not repeated in every entry
(the evidence is in `TRACKER.md`, 2026-10-14, and `TODO.md`, 2026-11-20 to 23):

1. **GPU correctness is proven on real hardware; GPU speed is proven on one
   phone.** The Vulkan suites pass on Intel (Mesa) and NVIDIA drivers, and the
   planned GPU path is 1.7x faster than the CPU rasterizer on an Adreno 612.
   Metal has passed its suite on one real Mac and D3D12 on one laptop's Intel
   HD 620, which also held 60 frames a second presenting through it. No other
   desktop GPU has been timed (§1.1).
2. **Every `framework-*` job of 1 · Check has passed** — Linux, macOS (Metal),
   Windows (D3D12 on WARP), the cross type-check, web in three browsers, the
   Android emulator and the iOS simulator. Every workflow is
   started by hand, so a green mark is only as new as its last run.
3. **Frames have reached real screens on every platform, but few of each** — one
   laptop for Linux and Windows, one Mac, and a handful of phones.

---

# 1. Blocked on hardware or a toolchain

Not ordinary work. Each of these needs a machine this one is not, and none of
them can be closed by reading the code more carefully.

## 1.1 GPU timings on a desktop GPU

Correctness on real GPUs is closed (TRACKER, 2026-10-14). What is left is
speed on a desktop.

**What.** `examples/fixtures` timed with its scenes planned onto the GPU
(`Placement::Gpu` where `ScenePlan::is_complete` allows), beside its CPU
numbers (185.3 ms for the gallery on the Kaby Lake laptop).

**Why not.** Only for want of the machine. (The previous wording here said the
gallery had no GPU mode; it has had one all along — `fixtures --census` renders
every plannable fixture through `vulkan::SceneRenderer`, with CPU/GPU parity —
and since 2026-10-15 it writes a receipt naming the GPU, driver type, build and
commit beside every raw run, plus a planner shadow log.)

**Blocks.** A desktop answer to §6.1 (the phone already has one: 1.7x), and
the GPU half of the planner's calibration (§2.3).

**Start.** `ci/hardware/close-remaining.sh gallery` on the Kaby Lake laptop:
it now runs the gallery and the census with `--runs 30 --receipt --shadow`.
Read `census/receipt.json`'s `gpu` block first — if it says `CPU`, the run
picked lavapipe and the numbers are not a GPU's. Then update the "unmeasured
for speed" wording in `docs/guide/README.md`, `crates/vieww-hal/src/lib.rs`
and `docs/GPU-RENDERER-STATUS.md`.

## 1.2 macOS — the Metal scene renderer has run; the iPhone half is open

**What.** `crates/vieww-hal/src/metal/scene.rs` is
`MetalSceneRenderer` (2026-10-24): the *shared* plan traversal
(`vieww-hal::scene_exec`, the extraction `vulkan::scene`'s own `execute`
now interprets too) on top of `MetalDevice::pipeline`/`render_target` and
the blit readback, converted through the shared
`straight_rgba8_from_rgba16f`. Premultiplied RGBA16F levels and scratch,
the four atlases, the clear-colour contract, the retained-damage path —
`vulkan::scene`'s contract, one definition of what a frame does. A damaged
frame's region clears are blits of the clear colour (Metal has no
`cmd_clear_attachments` inside an encoder; the `clear.wgsl` draw this port
first used came back all-zero inside the damage on the macOS CI, and the
blit replaced it — commit c19661d0).

**2026-11-19: it has run.** The `framework-macos` leg executes again
(`macos-15` runners, `c7e8056`), and the Metal suite passed 28/28 on the
runner's paravirtual GPU: the compositor matrix the plan asked for
(twenty-eight blend modes, backdrop blur, colour matrices, nested layers
with mixed effects, gradients per pixel, every shadow variant, shaped
clips), the partial glyph/image/mask/ramp uploads, and the idle target
trim (`cb8c641` and the atlas-diet round). The parity certificate is
uploaded per run (`parity-certificate-metal-paravirtual.json`). No number
from a paravirtual GPU is a performance claim.

**Why not closed.** The window path still renders through MoltenVK — a
winit surface for this backend (a `CAMetalLayer` swapchain/drawable path,
selected in the platform layer on Apple targets) is the remaining bring-up,
with `MTLCounterSampleBuffer` timestamps beside it; and the iPhone numbers
(Device Farm, GPU frame time separated from drawable wait) do not exist
yet.

**Blocks.** Native Metal presenting (dropping the MoltenVK dependency on
iOS), and every Metal performance claim.

**Start.** `crates/vieww-platform-winit/src/ios.rs` presents through
MoltenVK today; the `CAMetalLayer` path is selected in
`{ios,app,native}.rs` on Apple targets, and the done criterion is the
Device Farm's GPU-frame-time number on the iPhone 14 and 18 Pro Max (under
8.3 ms at 120 Hz, below the 16.2 ms pacing figure).

## 1.3 Windows — the D3D12 scene renderer has run on WARP; hardware timing is open

**What.** `crates/vieww-hal/src/d3d12/scene.rs` is `D3d12SceneRenderer`
(2026-10-24): the shared `scene_exec` traversal through this backend's own
primitives — WGSL → HLSL and `d3dcompiler_47`, root signatures, committed
resources, the fenced submit, the placed-footprint readback encoded row by
row through the shared conversion. The binding model is the port's own
half: one eight-descriptor shader-visible heap (four atlases, the post
triplet every post pass rewrites with its `src`/`aux`/mask, the dummy),
three root signatures (scene constants at `b0` plus the atlas table,
`post.wgsl`'s immediates as 32 root-constant dwords at `b15` plus the
triplet table, the clear's colour at `b0`), and per-target resource-state
tracking.

**2026-11-19: it has run.** The `framework-windows` leg executes the full
parity matrix on WARP — nested layers with mixed effects, backdrop blur,
colour matrices, image transforms, the twenty-eight blend modes, every
shadow variant, the partial glyph/image/ramp uploads, the idle target trim
— 10 tests, 0 interior violations, worst delta 1/255, certificate uploaded
per run (`parity-certificate-d3d12-warp.json`). The compositor-matrix
port the plan asked for is on `main` (`cb8c641`).

**Why not closed.** WARP is correctness evidence, never performance
evidence. The suite has never run on a hardware adapter; the Kaby Lake
laptop's GPU is the one the receipts name, and no `fixtures`/`baseline`
number exists for this backend.

**Blocks.** Every D3D12 performance claim, and the plan's T2 receipt row
(a hardware-adapter receipt under `receipts/` closes it).

**Start.** `ci/hardware/close-remaining.sh` shapes the laptop runs; the
same suite that runs on WARP
(`VIEWW_D3D12_ALLOW_WARP=0 cargo test -p vieww-hal --features d3d12 --
--ignored --test-threads=1`) picks the hardware adapter when one exists,
then `fixtures --runs 10 --receipt` beside it.

## 1.4 iOS — runs on a real iPhone; its numbers are not recorded

**2026-10-16: the first automated real-iPhone run** (AWS Device Farm,
`ci/mobile/device-farm/run-ios.sh`, ad-hoc .ipa re-signed by Device Farm).
iPhone 15 Plus, iOS 17.4: device suite **PASS on both paths**, 13/13 checks,
taps through XCUITest landing. CPU path median 5.9 ms (raster 3.1, present
2.5); GPU path (MoltenVK) median 16.3 ms — `gpu_submit` 6.9 + `gpu_wait` 8.0,
so on this phone the CPU path is the faster one by ~3x. First frame from
`main` ~377 ms (CPU) / ~400 ms (GPU), well over the 120 ms target. The iPhone
13 (iOS 16) and iPhone 18 Pro Max (iOS 27) did not run — fixed in the scripts,
not yet re-run.

**Second run, same day — three iPhones, three routes:**

| iPhone | iOS | route | CPU path | GPU path (MoltenVK) | first frame CPU / GPU |
|---|---|---|---|---|---|
| 13 | 16.0 | Appium only | 7.8 ms PASS | 16.2 ms PASS | n/a (no console below 17) |
| 14 | 17.6 | devicectl | 8.0 ms PASS | 16.2 ms PASS | 352 / ~390 ms |
| 18 Pro Max | 27.0 | devicectl | 2.8 ms PASS (120 Hz budget) | 16.3 ms **FAIL** (8.3 ms budget) | 280 / ~290 ms |

The GPU path's ~16.2 ms is the same on every iPhone, from a 2021 A15 to a 2026
part, with `gpu_submit` 7-14 ms of it: that is vsync, not work. MoltenVK
acquires the Metal drawable lazily inside the submit, so waiting for the next
display refresh lands in `gpu_submit`, and the app was held to 60 Hz on the
120 Hz phone because the bundle lacked `CADisableMinimumFrameDurationOnPhone`
(now set). Separating drawable wait from GPU work on MoltenVK is open; until
then the iOS GPU path's frame time is a pacing figure, and the CPU path —
which is under budget on all three — is the honest work number.

Closed 2026-10-14 (TRACKER): the simulator (device suite 12/12, 6.8 ms
median) and a real **iPhone 13 Pro on iOS 15** through LambdaTest's
real-device cloud, driven by hand: rendering, taps, the system keyboard,
shared selection, animation and the drawer all work.

**What is left.**
- The device suite's verdict and frame times on a real iPhone. The suite
  prints them as `__VIEWW_SUITE__` lines to the device log; that session's
  log was not exported.
- iOS 16 and later on a real device (only iOS 15 was available free).
- An unattended run: `ci/mobile/test-lab.sh ios` / the `test-lab-ios` job need
  a `.ipa` signed with a real Apple development identity (`IOS_*` secrets);
  Firebase Test Lab refuses ad-hoc signatures.
- **Marked-text composition on iOS** (found 2026-11-19, the XCUITest typing
  round). The suite's CJK test types romaji at a field with the Chinese
  (Pinyin) keyboard installed and the keystrokes land — after the same day's
  burst-chaining fix in `RenderEditableText` (TRACKER), every one of them —
  but as plain ASCII: no
  composition, no candidate, no hanzi. Either the active input mode is not
  pinyin on that simulator after all, or the winit UIKit bridge does not
  implement the marked-text half of the text-entry protocol a composing
  keyboard needs (`setMarkedText` lives in `UITextInput`, one protocol above
  the `UIKeyInput` a hardware-keyboard path needs). The test now skips with
  this item's name when delivery is proven and composition is not, so the
  gate is red only for lost keystrokes. **Start:** vendor-and-patch winit
  (`ci/tools/patch-winit.sh` exists for exactly this) with a `UITextInput`
  conformer on the view, mapping `setMarkedText`/`insertText` to
  `Ime::Preedit`/`Ime::Commit` — the Android `InputConnection` mapping is
  the shape to copy.

**Start.** On LambdaTest, type `VIEWW` into Device Logs' filter (or download
the log) during a run and record the suite's lines here. With an Apple
developer account: set the `IOS_*` secrets and run the workflow with
`test_lab_ios` ticked.

## 1.5 Android — runs on a phone; the GPU path is 4.3 ms over budget

Closed 2026-10-14 (TRACKER): emulator and a real phone (Redmi Note 7 Pro,
Adreno 612) — device suite, accessibility suite, Maestro, TalkBack by ear, and
the planned GPU path correct and 1.7x faster than the CPU rasterizer.

**What is left.**
- **21.0 ms median on the GPU path against a 16.7 ms budget.** Where the time
  goes — planning on the CPU, the GPU's own work, or the present — is not
  measured.
- **The GPU path is not the default.** `examples/android.rs` takes it only
  with `debug.vieww.gpu=1` or Test Lab's scenario 2.
- **More than one phone.** `ci/mobile/test-lab.sh android` (and the
  `test-lab-android` job) runs CPU and GPU scenarios on three phones from
  different makers. Not run yet: the console rejected the first upload ("One
  of your APKs that should contain code has none" — a pure-Rust APK has no
  `classes.dex`); `ci/mobile/apk-add-code.sh` now adds one, and the CI APK
  build runs it. Test Lab shuts down on 30 September 2027.

**2026-10-18: the default decision has an input, a lever and a procedure; what
it does not have yet is the data.** The device-shaped input every quality
decision below the rasterizer choice was missing now exists:
`vieww-platform-winit`'s `device_tier` (RAM, core count, SoC and API level,
read from system properties without loading a driver; Low/Medium/High;
`VIEWW_DEVICE_TIER` overrides). It feeds a `QualityProfile` whose one field is
the GPU path's resolution scale: `debug.vieww.scale=auto` renders the planned
scene at the tier's resolution (Low 0.5×) and blits up; the CPU path never
scales, because its bytes are the fidelity reference (FIDELITY.md). The
Device Farm's sixth pass runs exactly that, the farm summary carries
`quality_overlay` — the tier policy and the frame clock on one line, a report
out of `vieww-devtools` rather than a widget (no egui in this tree, and
overlay pixels drawn into the scene would be CPU-path pixels the fidelity
rule does not own) — and `ci/mobile/gpuscale_verdict.py` applies the
promotion rule `quality.rs` documents: a device needs the tier default only
if the best of its CPU and GPU medians misses the pass's own budget; the
scale earns it only if it engaged below 1.0 and landed at or under that
budget; a tier is promoted only when every device of it passes. The tool
writes `gpuscale-verdict.json` and the SUMMARY.md memo. What remains is the
farm run itself — until then the scale stays opt-in, and the flip in
`quality.rs` is the one line a promoted verdict licenses.

**Start.** `ci/mobile/device-suite.sh --gpu` on the phone and read the new
`frame_stages` observation (added 2026-10-15): median scale, plan, CPU raster,
GPU upload / record / submit / fence wait / readback, acquire and present, per
frame. The fence wait is an upper bound on the GPU's own work while one frame
is in flight. Then decide the default.
For more phones: the `GCP_SA_KEY`/`FTL_PROJECT` secrets and the workflow with
`test_lab_android` ticked, or upload `vieww-arm64.apk` from the `vieww-apk`
artifact to Test Lab's console as a **Game Loop** test.

## 1.6 The web backend on other browsers — closed 2026-10-14

Canvas parity passes in Chromium, Firefox and WebKit in the `web` leg of
`framework-checks.yml` (`verify_web.py` through Playwright). See TRACKER.

## 1.7 The GPU 3D seam: unlit, Lambert and Phong passes, per-call bring-up

**What.** `vieww-3d`'s `GpuRenderer` (behind the crate's `vulkan` feature) holds
the CPU renderer's `(scene, camera) -> RGBA8` contract with two passes through
`vieww-hal`'s Vulkan backend, both held to the CPU oracle in interiors on
lavapipe (and, 2026-10-14, 7/7 on a real Intel HD 620 under Mesa):
- **unlit** (2026-10-11) — `Shading::Basic` scenes, `tests/gpu_unlit.rs`;
- **lit** (2026-10-12) — `Shading::Lambert` (and Basic alongside) under
  ambient, hemisphere and directional lights, with the shadow map of the first
  shadow-casting directional light, `tests/gpu_lit.rs`: a smooth and a flat
  sphere, a rotated box, a coloured second light, a long cast shadow (lit and
  shadowed ground both asserted), and single-/double-sided back faces.
  Mutation-checked: disabling the shadow lookup fails it by 1,644 interior
  pixels, not flipping back-face normals by 4,670;
- **Phong + point/spot** (2026-10-23) — `Shading::Phong` under all five light
  kinds: the CPU's Blinn-Phong term (`pow(max(n.hv, 0), max(shininess, 1)) *
  specular` in white) per directional/point/spot light, the CPU's
  `saturate(1 - (dist/range)^4)^2` falloff and its spot cone with the
  outer/inner cosines precomputed at pack time so both renderers evaluate
  identical numbers. `tests/gpu_lit.rs`'s point-light *fallback* test became
  false by construction and is replaced by two parity tests (point+spot,
  Phong specular); `pack_light` is unit-tested with the Lambert-era records
  pinned unchanged; every embedded WGSL now parses and validates through
  naga in a plain unit test (`vieww-shaders`'s library), so a shader typo
  fails on every CI leg instead of only inside a hardware parity run.

The lit pass decides back faces per triangle on the CPU while packing (cull
single-sided, flip double-sided — the CPU rasterizer's rule, by the side of
the triangle's plane the eye is on), and uses the **CPU renderer's own shadow
map**, uploaded as a storage buffer and filtered with the CPU's 3×3 PCF in
the shader. Both `vieww-hal` passes now share one `render_3d_pass` (the unlit
one became a thin wrapper; its tests are unchanged and green). Anything
outside the reach falls back to the CPU renderer for the whole frame; the
module doc lists it.

**Why not closed.** Standard/Toon/Normal shading, image-based lighting and
GI probes are not in the passes yet. The shadow map is rasterised on the
CPU, not the GPU. And the whole pipeline — render pass, shaders, descriptor
sets, per-batch pipelines — is still brought up and torn down per render; a
cached-pipeline struct is the step the 2D path took with `SceneRenderer`.
The parity tests themselves still need a run on the CI runners' hardware
(`cargo test -p vieww-3d --features vulkan -- --ignored --test-threads=1`)
to attach evidence beside them.

**2026-10-24: textures and the transparent pass are in.** The lit pass now
samples the oracle's own linear texels (uploaded as f16 through the shared
`f32_to_half`, so both renderers sample one texture) with the material's own
filter, and multiplies albedo / sets alpha exactly as `shade` does. The
transparent pass is the CPU's per-fragment rule drawn as two disjoint draws
per batch — `a >= 1.0` writes colour and depth, `a < 1.0` blends in linear
light and writes no depth — with the batches in the CPU's own order (opaque
in scene order, transparent far to near by the CPU's own `view_depth`). To
blend in the oracle's space the colour target moved to linear RGBA16F and
the sRGB encode moved to the CPU readback, where it is `to_image`'s own
arithmetic. `tests/gpu_textured.rs` (bilinear and nearest checkers, a
textured `Basic` material, an alpha cutout whose holes must not write
depth) and `tests/gpu_transparent.rs` (a pane blending over an opaque box,
stacked panes in depth order, the no-depth-write property) pin the new
reach, with anti-vacuity checks that each scene actually exercises the
property under test — all `#[ignore]`d for the runners. Also fixed here:
two latent bugs in `gpu.rs`'s tests that never compiled in a build without
`--features vulkan` (`gpu.rs` is feature-gated): `geometry::sphere_mesh` is
`geometry::sphere`, `Texture::solid` is `from_rgba8`.

**Blocks.** Nothing; the CPU renderer remains the full-fidelity path.

**Start.** The runners' hardware run, to attach evidence beside the six
parity files. A GPU-rendered shadow map has to reproduce the CPU's
`raster_depth` sampling to keep shadow decisions identical, so measure
first whether the CPU shadow pass matters next to the per-render bring-up —
which is also the remaining argument for the cached-pipeline struct.

---

# 2. GPU renderer coverage

`vieww_gpu::ScenePlan::is_complete` is the gate. As of 2026-10-09 every
`Command` plans on the GPU, geometry edges are antialiased analytically for the
rect family and with the CPU's own coverage for every other shape, a GPU frame is rendered straight into a real window's
swapchain image ([`App::prefer_gpu`]), and the glyph atlas evicts between frames — all closed
with evidence in `TRACKER.md`; the full picture is
[`docs/GPU-RENDERER-STATUS.md`](./docs/GPU-RENDERER-STATUS.md). What remains:

## 2.1 A general path that changes every frame — measured; the upload was the cost, and is fixed

**What.** Non-analytic shapes are antialiased on the GPU with the CPU
rasterizer's own coverage, cached in the mask atlas by content
(`GpuSeam::shape_coverage`; `TRACKER.md` 2026-10-11). A shape that changes
every frame misses that cache every frame. This item asked to measure that
before reaching for MSAA, and `vieww-gpu`'s `examples/anim_paths` now does:

```
scenario (120 frames, 1366x679)   coverage/frame   upload/frame: before   after (mean)
rotating 12-point star, r=160          0.37 ms             1.05 MB         0.26 MB
3px stroke drawn along a wave          0.004 ms              —             0.15 MB
rotating 600x360 rounded panel         1.3 ms              4.19 MB         1.02 MB
all three                              1.9 ms             16.78 MB         1.91 MB
```

The CPU coverage is real but bounded — ~1.3 ms for a large rotating panel —
and does not justify an MSAA path that would differ from the CPU on every
edge. **The upload was the cost**: the Vulkan backend re-uploaded the whole
mask texture on every version change, and the atlas, which compacted only
on live texels, *grew* to 4096² under churn instead of compacting. Fixed
2026-10-12:
- `MaskAtlas::changes_since` reports the rectangles blitted since the frame
  began (or `Full` after a compaction, a grow, or a skipped frame), and
  `SceneRenderer::upload_masks` copies only those, keeping the rest of the
  texture.
- Compaction triggers on the packing frontier (past three quarters) when at
  least half the packed texels are dead — so a churning atlas compacts at
  its size instead of growing, and never every frame.

Held by `mask_atlas::changes_since_brings_a_texture_exactly_up_to_date`
(replays the changes onto a model texture across compactions, grows and a
skipped frame) and `vulkan_scene::partial_mask_uploads_match_full_uploads_frame_for_frame`
(48 animated frames on lavapipe, each byte-identical to a fresh renderer's
full upload). The GPU census's parity numbers are unchanged.

**What remains.** Frames with a compaction still upload the whole texture
(a compaction moves every live mask); a frame with a grow allocates a new
one. On lavapipe the upload is a memcpy, so the real-GPU benefit — PCIe
bytes and the submit-and-wait per upload — needs hardware to put a number
on (§1.1).

## 2.2 Backdrop blur edge mode — closed 2026-10-13

`vulkan_compositor::a_backdrop_blur_blurs_what_is_behind_and_keeps_the_foreground_sharp`
failed on lavapipe (Mesa 25.2): 816 pixels over tolerance, worst 34, all on
the rim of the frosted panel. Cause: `post.wgsl`'s box passes read past their
region as **transparent** (right for shadows, which must fade at their own
edge), while `effects::blur` **clamps** to the edge pixel. A backdrop copy
blurred with transparent edges loses alpha along its rim, so the composite
showed the unblurred page through it.

Decision: CSS's `duplicate` edge mode, which the CPU oracle already
implements. The GPU blur now takes an `Edge` — `Transparent` for shadows,
`Duplicate` for layer and backdrop filters (`pc.args.z`). Vulkan suite 17/17
(and the rest of `vieww-hal --features vulkan -- --ignored`) on lavapipe.
Metal/D3D12 do not run `post.wgsl` yet; their `SceneRenderer` ports must pass
the same flag.

## 2.3 The hybrid planner runs in shadow; it is not authoritative

**What.** `vieww_render_planner::plan_frame` places each pass on the CPU, the
GPU or both, and since 2026-10-15 it runs beside real frames in shadow
(`fixtures --shadow`, `VIEWW_PLANNER_SHADOW` on a window) and logs what it
would have done. Since 2026-10-18 it also has the machinery to be trusted
and then obeyed, both behind data:

- **Per-command complexity.** `CostHint::cpu_complexity` prices strokes,
  curves and shadows at 2–2.7x a plain fill of the same area (the gallery
  shadow log's measured band; the within-band attribution — strokes worst,
  shadows least — is stated as an assumption in `vieww-scene`'s
  `cost.rs`), and `HeuristicCostModel` multiplies its CPU estimate by it.
  An area-only model priced a strokes-heavy pass identically to a plain
  fill, which is what made every close CPU/GPU call on such a scene wrong.
- **A calibration the planner applies itself.** `Calibration` tracks both
  the ratio of sums (what `Calibration::calibrated` corrects the profile
  with) and the per-frame ratio RMSE (how *consistent* the error is). The
  raw model's 8.4x GPU optimism on the reference laptop is exactly a
  steady-multiplicative error, which is the kind a calibration removes.
- **A mode machine.** `ShadowPlanner` goes `Shadow` → `ShadowCalibrated`
  (after 1,000 observed frames it plans with the calibrated profile and
  starts a fresh gate) → `Authoritative` (the gate cleared), only when the
  application opts in with `VIEWW_PLANNER_AUTHORITATIVE=1` beside
  `VIEWW_PLANNER_SHADOW`. Actuation is deliberately narrow: whole-frame
  CPU recommendations only, only while the gate is `ready` at that moment
  (RMSE ≤ 5% over 1,000+ frames), `Mixed` never (no backend can execute a
  split pass), GPU never (the live path already prefers the GPU when
  `ScenePlan::is_complete` passes). `is_complete` remains the per-frame
  fallback gate; a resolution-scaled frame is never planned for a decision
  (the plan would describe a picture nobody drew).
- **Since 2026-10-23, the audit's planner fixes (this branch):** the log's
  JSON line carries the mode its predictions were made under
  (`"mode":"shadow"|"shadow-calibrated"|"authoritative"`), so a promotion
  no longer silently changes what every later number means;
  `MeasuredCostModel` is connected to the live loop for the first time —
  the Vulkan backend's per-kind timestamp buckets (`GpuPassTimes`:
  draw/layers/filters/shadows/blit) feed an EMA per kind of work through
  `ShadowPlanner::note_gpu_pass_kind`, and an `Authoritative` planner
  plans the frames it acts on through that measured history (the logged
  predictions stay the raw model's — the module doc's own rule); a
  `TimingRing` (240-frame window of predicted-vs-actual per executor)
  guards actuation with a *recent* RMSE reading the lifetime gate cannot
  have — a steady 20% device drift leaves the diluted gate `ready` and
  the ring vetoes within sixteen frames, releasing when the record
  recovers; `VIEWW_PLANNER_CALIBRATE=1` runs a one-time startup
  micro-benchmark (`probe::calibrate_cpu_fill`) that replaces the
  profile's round-number CPU throughput with a measurement of this
  machine's own rasterizer and fills `cpu_cores` from the scheduler; and
  `policy::hybrid_min_pixels(device)` derives the hybrid split threshold
  from the GPU's own dispatch overhead × fill rate (800k pixels on the
  discrete-desktop profile, 720k on the phone) instead of the 250,000
  guess, clamped to keep the guess as floor and fallback.

**Why not closed.** The gate has never been fed real frames. The checked-in
receipts are raw-model runs (`receipts/2026-10-15-kabylake-*/baseline/`,
11.5k GPU frames per OS, every one labeled `window`, every one on the GPU) —
enough to *derive* a calibration, not enough to *test* one. No CPU-side
shadow log from the gallery or the phone exists yet, so the CPU gate — the
one actuation actually needs — has zero real samples, and the startup
calibration's `VIEWW_PLANNER_CALIBRATE` has no run recorded against it
either. The per-command weights' within-band attribution is still an
assumption for the same reason: the per-fixture gallery log was never
checked in. And `Mixed` remains unactionable until a backend can execute a
split frame — per-pass dispatch across `vieww_paint::native` and `vieww-gpu`
with a merge is the remaining architectural step, larger than everything
above put together.

**Blocks.** Roadmap P2 — the hybrid engine making the live decision.

**Start.** On the reference laptop: `close-remaining.sh gallery` with both
`VIEWW_PLANNER_SHADOW=<log>` and `VIEWW_PLANNER_AUTHORITATIVE=1` set. The
machine promotes itself when its windows fill; the log's frames carry the
mode in the predictions' provenance. When an authoritative CPU decision
fires, compare that frame's time against the `is_complete` path's on the
same content — that comparison, not a benchmark, is the number that says
the planner belongs in charge. Land the per-fixture gallery shadow log in
`receipts/` and re-attribute the complexity band if the data disagrees
with the stated assumption.
---

# 3. Platform and product gaps

## 3.1 Outgoing drag-and-drop is a stub

**What.** `vieww-interaction`'s `NullDragStarter`. Dragging a file *out* of a
vieww window to another application does nothing.

**Where it moved, 2026-10-18.** Windows is no longer a stub in the way this
entry described: `drag_out_windows.rs` implements
`PlatformDragStarter` through OLE `DoDragDrop` — the shell's own data
object carrying a `CF_HDROP` built by `drag_out::hdrop_bytes` (a pure
function, unit-tested on every machine: the exact `DROPFILES` byte layout),
a two-decision drop source, and the effect mapping back to `DropEffect`.
It type-checks against the fetched `windows` 0.58 crate on the
`x86_64-pc-windows-msvc` target and has **never run** — the
[session-verifies] list in that file's module doc (shell data object
accepts `SetData`; `OleInitialize` on the calling thread; blocking the
event loop for the drag's duration) is what a first Windows session
confirms. The remaining platforms are untouched, and the adapter that
would construct the starter does not exist yet.

**Why not closed.** No portable API in `winit` 0.30 — tracked upstream as
winit issue #1550 — so every platform is below winit, and nothing here can
be proven without sessions this container does not have.

**Blocks.** File-manager-shaped applications.

**Start.** On Windows: wire `WindowsDragStarter` into the adapter, run
`ci/check/checks.sh`'s build, then drag a file from the demo into Explorer
and confirm the path arrives — that one observation closes items 1–3 of
the [session-verifies] list. Text formats (`CF_UNICODETEXT`/
`CFSTR_INETURLW`) after that, macOS `NSDraggingSession` and Linux
XDND / `wlr-data-control` after that.

## 3.2 A monitor change re-reads the refresh rate — untested with two monitors

**What.** The rate is read from the platform everywhere vieww runs: winit
answers on macOS, iOS, Windows, X11 and Wayland, and Android (where winit
hard-codes `None`) is read below it through `Display.getRefreshRate()`. Since
2026-10-11 it is also re-read when a window moves to another monitor or a
Wayland surface enters an output (`WindowState::display_may_have_changed`),
where before it was read only at open.

**Why not closed.** The re-read has never seen a real monitor change: this
machine has one virtual display, and Xvfb's single CRTC is all winit's X11
backend enumerates.

**Blocks.** Nothing until someone drags a window between a 60Hz and a 120Hz
display; then the `vieww: … reports …Hz` log line should appear again.

**Start.** Do exactly that, with `RUST_LOG=info`.

**2026-10-14, first attempt on a real two-monitor GNOME/Wayland laptop:** no
refresh-rate line at all — not at open, not after the drag. Two causes, both
fixed: the desktop example installed no logger, so `RUST_LOG` printed nothing
(it now has a minimal stderr logger); and on Wayland none of the three
re-read triggers fired (`current_monitor` is `None` at open, `Moved` is never
sent, `ScaleFactorChanged` only when the scale changes). The draw path now
re-checks the monitor at most once a second (`WindowState::recheck_display`).
The second run still printed nothing: the re-check sat on `RedrawRequested`,
and most frames are drawn straight from `about_to_wait`. It now runs inside
`WindowState::draw`. Verified on a headless Weston (a real Wayland compositor):
`vieww: window#primary reports 60.0Hz` now appears, after the open-time read
found no monitor. A monitor that names no rate is now logged too. Needs one
more run of `ci/hardware/close-remaining.sh monitors` with two monitors.
**Paused (2026-10-14): no second monitor available.** Open until one is.

## 3.3 The out-of-process preview exists; it is not yet complete or proven on Windows

**What.** `apps/viewwstudio/src/remote.rs` + the `viewwstudio-preview` binary
(2026-10-11): each Render's guest runs in a child process, drawn back over a
pipe; a guest `abort` costs the child, not the studio. Setting "Run preview in
its own process", on by default on Windows. `tests/remote.rs` (4 tests) passes
on Linux: frames, taps, 2x scale, abort isolation with the guest's stderr
returned, later-rebuild panic, and the studio's own Render into a child.

**Not done.** Keyboard/IME, scroll and hover are not forwarded; preview state
capture across Renders (`capture_preview_state`) has no remote counterpart;
the full `viewwstudio` suite was not re-run after the change (the disk filled
mid-run). `tests/remote.rs` **passed on Windows** on 2026-10-15 (Windows 10,
`ci/hardware/windows.ps1 remote`) — the platform it was written for.

**Start.** `cargo test -p viewwstudio` on Linux, then on Windows; then add
key/scroll forwarding to the wire in `remote.rs`.

## 3.5 Windows start-up is ~4x Linux on the same laptop

**What.** `examples/baseline.rs`, warm cache, median of 5: `main` to first
frame **840 ms on Windows vs 221 ms on Linux** (same i5-7200U, same commit).
The window test's trace attributes the big pieces on Windows: Vulkan device
ready after **215 ms**, the first swapchain present **197–236 ms**, and on the
GPU path the first frame's command recording **302 ms** (pipeline creation,
no pipeline cache).

**2026-10-18: the first of these is done.** `vieww_hal::vulkan::pipeline_cache`
(1c589d4) opens one `VkPipelineCache` per device, seeded from the file
`set_pipeline_cache_file` names when its 32-byte header names this GPU
(vendor, device) and driver (cache UUID) — anything else is dropped before
the driver sees it, because old mobile drivers have crashed on foreign data —
and saved atomically on Drop. The platform layer points devices at
`pipelines-<exe>.bin` beside the rasterizer calibration
(`VIEWW_PIPELINE_CACHE=<file>` or `=off` override), saves after the first GPU
frame (a phone app is killed, not exited), and the device suite observes
`pipeline_cache`. The 302 ms of first-frame pipeline creation measured above
on Windows, and the 1463 ms first frame the Device Farm timed on the LG
Stylo 5 on every launch, are the numbers that motivated it; what the cache
actually removes on a real driver is still Device Farm's run to show
(lavapipe keeps no compiled code, so the local test only proves the header
round-trip).

**2026-11-18: the start-up work itself landed** (`9b82b2b`, deferred
initialisation through the frame path — the plan's 840 → ~250 ms item).
The code is on `main`; the before/after `baseline` trace with
`VIEWW_TRACE_FRAMES=1` on the Windows laptop is the receipt that closes
this, and it has not been run yet.

**Start.** Create the device in parallel with the window; run `baseline` with
`VIEWW_TRACE_FRAMES=1` to attribute the remainder.

## 3.6 iOS — VoiceOver has never been heard on vieww

**What.** The screen-reader contract is half-proven. The static half is
machine-checked: `vieww-accessibility`'s `audit.rs` walks a `SemanticsTree`
and names every interactive node with no label, every button missing the
button trait, every interactive node that is not focusable — exactly the
bugs that otherwise only surface in a manual session. The Android half is
real: TalkBack has been heard speaking (1.5, 2026-10-14) and
`ci/mobile/a11y-android.sh` runs the suite. What does not exist is the iOS
half: no VoiceOver run is recorded, no XCUITest asserts that a vieww button
is *heard* — label, traits, focus — the way the Android suite does, and no
`UIAccessibility` notification is ever posted from vieww's semantics.

**Where it moved, 2026-10-18.** The iOS side now exists as code:
`vieww-platform-winit`'s `ios_accessibility.rs` builds
`UIAccessibilityElement`s from the same semantics tree `a11y.rs` feeds
AccessKit — label, button/static-text/`NotEnabled` traits, screen-point
frame, the packed render id as identifier — sets the host view up as a
container, and posts `screenChanged` with the focused node's element,
VoiceOver-gated so a device without a screen reader pays nothing. It
type-checks on `aarch64-apple-ios` (selectors verified against the fetched
`objc2-ui-kit` 0.2.2 source) and has **never run** — same standing as
`ios.rs`, whose doc explains why that is still progress. The assertion set
(`ci/mobile/xcuitest/ViewwA11yTests.swift`) and the runner
(`ci/mobile/a11y-ios.sh`) are checked in and equally unrun; the XCUITest
half is blocked on an Xcode project, which `ios-app.sh`'s doc explains the
repository deliberately does not carry.

**Why not closed.** Nothing has been *heard*. The code publishes; a
simulator or device run — and the manual session beside the TalkBack
record — is the part that no container without Apple hardware can do.

**Blocks.** The claim that vieww's accessibility is platform-parity rather
than Android-parity.

**Start.** On macOS: `cargo check --target aarch64-apple-ios` still, then
`ci/mobile/ios-app.sh --sim`, `ci/mobile/a11y-ios.sh --sim`, and the
XCUITest set once a project exists; record what VoiceOver says beside the
TalkBack record. On this container, the honest check is the type-check
and the module docs.

---

# 4. CPU rasterizer performance

## 4.1 Two fixtures are over a 60 Hz full-repaint budget — narrowed, not closed

**What.** `00-layers-nested` and `23-editor-glass`, full repaint at their
sizes, against 16.7 ms. On the session machine (2026-10-12, 2 cores) they
went from ~28.5 ms and ~27 ms to **~20–22 ms and ~21 ms**; the whole gallery
from 232.7 ms to 164.6 ms. Every gallery output (30 files: stills, motion
GIFs, interaction frames) is byte-identical before and after.

**What was done** (TRACKER.md's rendering-performance section has the
detail):
- `-C target-cpu=x86-64-v2` restored in `.cargo/config.toml` — the file's
  reconstruction (`375aa13`) had dropped it, so `floor`/`ceil` were library
  calls again. Worth ~3% of instructions here.
- The RGBA8 output conversion as SSE2, four pixels per 16-byte store
  (`color::write_straight_u8`).
- `composite_flat`'s and `composite_layer`'s normal-blend rows as SSE2
  (`native/simd.rs`), branches kept only where they are long, predictable
  runs (no coverage; an opaque colour at full coverage).
- A layer's pool clear fused into its composite
  (`Target::composite_layer_and_clear`) — memory traffic, timed: nested
  25.7 → 22.0 ms median of ten interleaved runs.

callgrind, whole fixture run (warm-up + 3 frames + PNG encode): glass
1,454 M → 1,172 M instructions, nested 1,573 M → 1,005 M.

**Why not closed.** Still ~4–5 ms over. What is left is spread out: blur
(~12% of glass), shadows, glyph and path rasterisation, the root buffer's
reset, and — for nested — memory bandwidth on 16-byte-per-pixel layers
rather than arithmetic (the layer row is ~19 instructions a pixel, near the
SSE2 floor). A retained repaint of glass is now ~7.5 ms.

**2026-10-15, the reference laptop itself** (i5-7200U, pinned rustc 1.98.1,
30 runs, receipts in `receipts/2026-10-15-kabylake-i5-7200u-{linux,windows}/`):
`00-layers-nested` best 20.2 / p50 23.8 ms on Linux, 20.8 / 22.2 on Windows;
`23-editor-glass` 24.6 / 24.8 on Linux, 23.3 / 24.2 on Windows; the whole
gallery 195 ms on both. Over budget by 4–8 ms on both OSes alike — this is the
renderer, not an OS. The cloud-VM figures below were optimistic.

**2026-10-15, a different machine.** A 2-core cloud Xeon (AVX-512, rustc
1.97), `fixtures --runs 10 --receipt`: nested best 14.0 / p50 14.2 ms and
glass 15.6 / 15.6 ms in one run; nested 13.1 / **19.4** ms and glass 15.9 /
**16.7** ms in the next, same binary. Under budget at best-of, not reliably at
the median, on a machine that is not the reference laptop — so this stays
open, and the reference number should come from a receipt on that laptop.

**2026-12-30, the reference laptop again** (run 52734699279, commit
09e82b6, AVX2 in, 30 runs — on the `powersave` governor, so the budget
check refused the numbers and these are a floor, not a receipt):
`00-layers-nested` best 19.5 / p50 23.3 ms, `23-editor-glass` best 17.4 /
p50 18.5 ms (was 24.8), the gallery 146.6 ms (was 195). A retained repaint
of glass is 8.4–9.6 ms. Both are still over 16.7 ms at full repaint; the
run to repeat is the same one with the governor on `performance`.

**2027-01-01, that run** (53137988338, `a76c75b`, `performance`, on
mains; every check passed): `00-layers-nested` best 16.4 / p50 20.5 ms,
`23-editor-glass` best 16.9 / p50 17.7 ms. The budgets are re-recorded at
those p50s. Both still miss 60 Hz at full repaint, by less.

**Start.** Measure first, both ways (callgrind counts `rep stosb` per byte,
so `memset` looks ~20x worse than it is; time anything that moves memory).
Candidates: an SSE2 blur (the horizontal running sum and the vertical strip
pass); half-float or 8-bit layer storage for layers that need no extended
range (cuts nested's traffic in half or more, but changes bytes — needs a
tolerance decision). ~~AVX2 behind runtime detection~~ — shipped
2026-11-18 (`3736a4a`), runtime-detected; CI's Linux leg now shows glass at
4.4 ms and nested at 4.6 ms, and the i5-7200U receipt on the reference
laptop is what closes this (the numbers above are that laptop's, before
AVX2).

**2026-10-18, the walk goes row-parallel and the general fill is
memoised** (commits f004294, 0502ae0; no machine receipt yet — this
container cannot produce one honestly, which is why this paragraph names
the measurement that would). Two of the "spread out" leftovers took their
hit: the gray scanline walk now splits a mask's rows across up to eight
`std::thread::scope` workers (size-gated at 128 rows/columns,
`VIEWW_RASTER_THREADS=0` the off switch) with the serial path kept as the
shared row function; and `paint_shape`'s general fill — icons, rounded
outlines, arbitrary vector shapes — is memoised in a content-addressed
`ResidencyCache` (`native/fill_cache.rs`, 8 MiB default,
`VIEWW_PATH_CACHE_MB`), the last uncached hot `rasterize` site. Identity
is not a claim here: `raster-identity.sh` reports all 30 gallery files
byte-identical, and the walk's serial-vs-parallel bit equality is tested
over a seeded polygon soup. What would credit the speed: a `fixtures
--runs 10 --receipt` pair with `VIEWW_RASTER_THREADS=0` and unset on the
reference laptop, and a callgrind count for glass with a warm fill cache.

## 4.2 Memory and size are the farthest from the "lightest" targets

Measured 2026-10-15; targets from the audit's Phase 6.

| | Measured | Target |
|---|---|---|
| Baseline window peak RSS, laptop | CPU path **35.3 MB** Linux (2026-12-30, met); GPU path 164 MB Linux; 89 MB Windows (October); **macOS, first measured 2027-01-01 on an M1 Pro: CPU path 155 MB, GPU path 89 MB** | under 40 MB |
| Device suite RSS, phones | 285–388 MB (Galaxy S20, S26 Ultra) | — |
| Windowed app, stripped release | 13.1 MB Linux (static std) / 7.4 MB Windows | — |
| Android release APK | 15.6 MB → **2.6 MB** (`dist` profile, 2026-10-16 Device Farm run) | under 6 MB — **met** |

**2026-10-16, after the CPU present path and the `dist` profile** (Device
Farm run 393108fd, three phones): device-suite PSS on the CPU path 80 / 86 /
86 MB (LG Stylo 5 / Galaxy A36 / S26 Ultra), GPU path 137 / 104 / 176 MB.
Desktop under Xvfb: ~31 MB steady RSS on the CPU path (no GPU driver loaded).
On the LG the CPU path's present fell from 19.8 ms to 5.1 ms, but its
rasterisation rose from 20.1 to 29.8 ms in the same run — an A/B of the
`dist` and `release` profiles on that phone (`device-farm.yml`'s `profile`
input) is what tells a build regression from a different device instance.

**Same build, same phone, both present paths** (run 38876153617, `dist`; the
`cpuvk` pass presents CPU frames through Vulkan):

| phone | CPU present: raster + present = frame | Vulkan present: raster + present = frame | PSS CPU / Vulkan present |
|---|---|---|---|
| LG Stylo 5 | 30.6 + 5.0 = 36.3 ms | 20.9 + 19.6 = 42.0 ms | 76 / 133 MB |
| Galaxy S20 (1440x3200) | 8.1 + 7.1 = 15.4 ms | 7.7 + 3.2 = 11.4 ms | 133 / 267 MB |
| Galaxy S26 Ultra | 4.7 + 0.7 = 5.6 ms | 3.3 + 1.1 = 4.5 ms | 78 / 168 MB |

So the build is not what slowed the LG's raster — the present path is: the
same code rasterises ~45% slower (LG, S26) when frames go through
`ANativeWindow_lock`. Not understood yet; the leading suspect is memory-bus
frequency scaling (the raster is bandwidth-bound, and with no GPU work the
bus may clock down). The present itself was paying Android's copy-back,
which reads the uncached window buffer every frame; it now locks the whole
buffer and writes only what each buffer is missing (`BufferAges`). The CPU
present halves memory on every phone, so it stays the default while this is
measured.

**After the no-copy-back present** (2026-10-16 evening, reconciled main):

| phone | CPU present: raster + acquire + present = frame | Vulkan present | GPU path |
|---|---|---|---|
| LG Stylo 5 | 30.6 + 0.4 + 3.8 = 36.0 ms | 17.7 + 20.0 = 39.0 ms | 40.1 ms (GPU 32.5) |
| Galaxy S20 | 9.1 + 0.6 + 1.4 = **11.5 ms** (was 15.4) | 7.4 + 3.1 = 10.9 ms | 7.2 ms |
| Galaxy S26 Ultra | 4.9 + 0.8 + 0.2 = 6.0 ms | 3.3 + 1.1 = 4.5 ms | 2.2 ms |

The present itself is now cheap everywhere (S20: 7.1 -> 1.4 ms, with 0.6 ms
of waiting for a buffer). What remains is the raster running slower on the
CPU present path on every phone (LG 30.6 vs 17.7 ms) — still open, and now
the largest single item on the low-end phone.

Idle is already right: 0 frames and 0 pixels while nothing changes, on both
OSes. Linux shows 3.4% idle CPU on the CPU path with no frames — something
wakes without drawing. **2026-11-19: the wake half landed** (`d05bf95`) —
a wake that carries no delivery no longer forces a frame; whether the
3.4% dropped is the device suite's next run to show.

**Start.** A heap profile of `baseline` (`heaptrack`) and a size breakdown
(`cargo bloat --release --example baseline -p vieww-platform-winit -n 40`);
on the phone, `dumpsys meminfo` by category is already in the Device Farm
artifacts. **2026-11-19: the GPU half of the diet reached every backend** —
partial atlas uploads (a grow carried by one copy) and the idle target trim
are on Vulkan, Metal, D3D12 and WebGPU alike; the 40 MB desktop budget has
not been re-measured against it, which is this section's own receipt to
commit.

## 4.3 The sixteen-fix "same pixels, faster" advisory, mapped to what actually exists

**What.** A third external advisory proposed sixteen performance fixes
under one hard constraint — *same pixels, faster; frame time is the only
quantity allowed to move* — against crates (`vieww-render`, `vieww-raster`,
`vieww-text`, `vieww-assets`) and mechanisms (SSAA-2×, a scanline-lerp
inner loop, 256×256 tile rasterisation) that mostly do not exist here.
This entry is the honest re-mapping onto the real codebase, so the next
session starts from the map instead of re-deriving it. Re-audited against
main at 0502ae0, 2026-10-18.

**Already closed before the advisory arrived** (each in TRACKER.md):
the blur-band cache keyed on the input band's bits (advisory Fix 6 —
landed as `effects::blur_cached` a month of advisories early); the
authoritative hybrid planner behind its RMSE gate (Fix 16 — machinery,
PENDING 2.3 owns the actuation); the pipeline cache across launches
(roughly half of Fix 15 — `pipeline_cache.rs`); background font-store
loading (`vieww-text`'s `system_fallback_in_background` — the loading
half of Fix 12).

**Landed by the re-mapping itself** (f004294, 0502ae0):
- Fix 10 (parallel rasterisation) → the honest form here is **row**-
  parallel, not tile-parallel: the scanline walk is row-wise, rows are
  independent, and row chunks keep byte identity structural. §4.1's
  dated paragraph.
- Fix 7 (tessellation cache) → the shadow/clip/glyph/shape caches already
  covered the named cases; the remainder was `paint_shape`'s general fill,
  now `fill_cache.rs`.
- Fix 9 (NEON scanline) → the doc's premise (a scalar lerp inner loop)
  does not match this rasterizer, but its target audience does: the aarch64
  gap was real, and it was in the compositing loops, not the scanline.
  `native/simd/neon.rs` is the NEON half, written and cross-type-checked,
  **not yet run on ARM** — its Start is below.

**Rejected under the advisory's own hard constraint** (each would move
pixels by design, and "perceptually identical" is not "byte-identical"):
Fix 3 (MSAA-4× instead of supersampling — also moot: there is no SSAA-2×
here to replace; the quality lever is `QualityProfile`'s resolution
scale), Fix 4 (narrowing the scene target's `R16G16B16A16_SFLOAT` or the
shadow/blur intermediates), Fix 5 (ASTC — also needs an encoder and an
Adreno-506 support check). If the pixel-equality policy ever changes,
these re-open with device diffs as the referee; until then they are not
gaps, they are decisions.

**Open, and why — with a Start each:**
- **Fix 1/2 (load/store ops and the subpass chain).** The audit: the three
  `vulkan/mod.rs` render passes are already correct (CLEAR on first use,
  STORE only where the content is consumed, depth CLEAR + DONT_CARE, all
  initial UNDEFINED); `scene.rs` builds LOAD and CLEAR pass variants and
  its all-STORE color attachment is the conservative choice for targets
  some pass later samples. Proving which intermediate targets nobody
  reads — the prerequisite for DONT_CARE and for folding shadow→blur into
  subpasses with input attachments — needs the render-graph's target
  lifecycle written down and then a real GPU run to validate the fold.
  Start: annotate each `scene.rs` target with its consumers (read or
  never-read), then `ci/check/`-style reasoning on paper before any device
  run; `vulkan/scene.rs`'s 2,433 lines are the reason this is not a
  one-session change.
- **Fix 8 (temporal tile reuse via `copy_texture_to_texture`).** The hal
  has image→buffer copies but no image→image copy, and the CPU side's
  equivalent already exists (`damage.rs` + `TargetPool`). GPU tile reuse
  is a `scene.rs` change with no in-container referee. Start: same
  target-consumer annotation as Fix 1/2; the reuse key is the fill
  cache's (`FillKey`) discipline carried to tiles.
- **Fix 12's remainder (async glyph rasterisation), Fix 13 (async image
  decode).** *Fix 13 done, Fix 12 closed by measurement, 2026-10-19 (§4.4).* `vieww-foundation`'s `Pool` is the worker infrastructure;
  the gap is that paint's glyph raster is synchronous inside the frame.
  A placeholder-first design changes visible pixels mid-load — it needs
  the fidelity policy's answer to "a frame with placeholders" written
  down before code. Start: `crates/vieww-image/src/codec/` decode
  off-thread first (decode is deterministic, so bytes are safe) with
  `Pool`, measuring an A36-like workload before the glyph half.
- **Fix 14 (FrameBudgetGuard).** *Done 2026-10-19 (§4.4): the census and the guard.* Was: buildable, deferred deliberately: the
  scheduler has budget accounting (`FrameReport::over_budget`) but no
  census of what work is "non-critical" — the type is easy, the deferral
  policy without callers is a stub. Start: list the frame's deferrable
  work (image decode, mip building, shadow re-render) with their phases
  in `scheduler.rs`, then the guard is a small type over that list.
- **Fix 15's remainder (splash-time full warm-up).** *Closed by audit 2026-10-19 (§4.4): nothing in the UI path is created lazily.* Pipelines are
  created at `SceneRenderer::new` through the persistent pipeline cache;
  what "warm every shader variant" adds is enumerating variants the
  first frames would compile lazily — a GPU-side claim needing a device
  to verify the cold-start delta. Start: instrument first-frame pipeline
  compiles on Device Farm (`Claude-Session` receipts already carry
  start-up stages), then decide whether the enumeration is worth its
  splash time.

**The NEON half's Start.** ~~Run `framework-checks.yml`'s Android-emulator
or iOS-simulator leg~~ — neither runs vieww-paint on ARM (the emulator is
x86_64; the simulator leg tests vieww-foundation and vieww-text only), and
until 2026-10-19 the workflow could not run at all (§4.4). Now: Actions →
Framework checks → Run workflow; the macOS leg's "NEON compositing loops,
bit for bit (aarch64)" step is the verdict. A Device Farm frame-time A/B
(scalar fallback vs NEON dispatch) on the LG Stylo 5 is still the number
the advisory wanted.

## 4.4 After Device Farm f91d07c: what the first run on the new code said, and what was done about it

**What the run said** (2026-10-19, main at d3bf2f6, three Android phones
and three iPhones; `ci-results/device-farm-main`):

- The CPU raster stage did not get faster after the row-parallel walk,
  the fill cache and NEON landed — LG Stylo 5 30.6 → 34.8 ms, S26 Ultra
  4.7–4.9 → 6.6 ms — and CPU-path PSS rose 10–16 MB (LG 76 → 92, S26
  78 → 88 MB). Different units of each phone than the earlier runs, so a
  reading, not a proof.
- The `gpuscale` pass on the Pixel 5a and S26 Ultra drew 0 of 600 frames
  on the GPU under a "GPU at 0.75x" label.
- `auto` kept the CPU on the iPhone 15 Pro (CPU 8.77, GPU 8.19, budget
  8.33 ms) and then failed the budget at 11.1 ms.
- The LG's GPU path is fill-bound, not bandwidth-bound as the sixteen-fix
  advisory assumed: at 0.5x, `gpu_wait` falls 34.6 → 12.4 ms.
- On iPhone, the GPU path's cost is `gpu_submit` (MoltenVK translation:
  iPhone 13 p95 24.7 ms submit vs 8.5 ms wait) — the strongest evidence
  yet for a native Metal `SceneRenderer` (§1.2).

**Done** (2026-10-19, this entry's patch; TRACKER has the evidence):

- `run-android.sh` sets `debug.vieww.gpu=1` *before* the `gpuscale`
  launch; `device_farm.py` flags any GPU-labelled pass the CPU drew, and
  `gpuscale_verdict.py` no longer counts one as the scale engaging
  (self-test fixture `cpu_drew_it`).
- `rasterizer_choice::after_gpu` takes the budget: the GPU also wins when
  it is the only one of the two inside it. The f91d07c phones are fixtures.
- A `cpubare` Device Farm pass (`debug.vieww.bare=1`: raster threads,
  fill cache and blur cache off) is the same-unit A/B for both the speed
  and the PSS readings above; every pass now prints its PSS.
- The blur and fill cache budgets follow the device tier
  (`quality::cache_budgets_for`: Low 2+2 MiB, Medium 4+4, High 8+8 as
  shipped); the env overrides still win. Pixels cannot move — both caches
  memoise a deterministic function.
- Fix 13: `vieww_image::codec::decode_async` — the audit found no decode
  inside a frame anywhere in the framework, so this is the app-facing
  half: same bytes as `decode`, on a `Spawn`.
- Fix 14: `frame_budget::FrameBudgetGuard` over a written census of the
  UI thread's non-drawing chores; the pipeline-cache save runs in a frame
  with slack or at a 500 ms deadline, and is flushed on surface drop.
- Fix 15: closed by audit — all three UI scene pipelines are built eagerly
  in `SceneRenderer::new` through the persistent cache (seeded ~39 KB on
  every phone in f91d07c); nothing lazy exists to warm. The four pipelines
  outside the UI path (clear, mesh, 3D, compute) now use the same cache.
- **`framework-checks.yml` moved to the repository root.** It had lived
  at `vieww_base/.github/workflows/`, which GitHub never reads, so on
  `main` none of its legs could run — including every "referee" this file
  names for written-not-run code. Manual trigger, like the root's other
  workflows; its macOS leg now runs the NEON bit-for-bit test on arm64.

**Still open, and why.** The next Device Farm run is the verdict on the
first four bullets (`cpubare` vs `cpu` per phone; `cache budgets` and PSS
per pass; the `gpuscale` rows drawing on the GPU; the iPhone 15 Pro's
`auto` choice). Fix 12's pre-warm: see §4.3's open list and this patch's
TRACKER entry for the measurement that decided it: closed by
measurement — outlining every printable ASCII glyph of the embedded face
from cold takes 0.11 ms in total (release, x86-64, 2026-10-19), so a
pre-warm would move ~2 ms once even on the LG; the per-size coverage
raster that remains is this frame's pixels and cannot be deferred without
a placeholder the fidelity policy forbids. The platform ports
(§1.2, §1.3, §3.1's iOS/Android halves, §3.6, §6.2) were not attempted:
the session had no cross targets (rustup could not download them), so
the code could not even be type-checked — below this repository's
"written, type-checked, labelled" bar.

## 4.5 After Device Farm 39382602099: the A/B answered, and what is left is policy

**What the run said** (2026-10-20, main at 1c30b7a; Stylo 5, A73 5G, S26
Ultra). It FAILED on the two gating passes: Stylo 5 CPU and GPU, A73 CPU.

**Done** (this entry's patch):

- *Harness race.* The A73 and Stylo 5 `auto` passes drew 600/600 frames on
  the CPU: `device-suite.sh --no-build` reset `debug.vieww.gpu` to 0 while
  the app was starting. It now leaves the property to the launcher; the app
  reads it first thing; `run-android.sh` fails the run when a pass's
  `rasterizer:` observation does not match its mode.
- *Caches.* The same-unit A/B: the path-fill cache cost frame time on all
  three phones (−1.89 / −6.62 / −0.73 ms median with it off) and 13–15 MB
  PSS; the blur cache cost on Low/Medium, paid on High. Fill cache off by
  default everywhere, blur cache on High/desktop only, a zero budget a real
  bypass. The row-parallel walk stays (+2.68 ms without it on the Stylo 5).
- *Tier line.* `MEDIUM_MAX_KB` 7 → 8 GiB: the A73 (7,477,188 kB) was High.
  The S20 (8 GB) moves to Medium with it.
- *Stall check.* `no_frame_stalled` judges against max(4 × budget,
  3 × median), so a slow phone's normal spread is not a second failure; the
  A73's 5.7-median stall still fails.

**Still open — decisions, not code** (none of these is implemented; each
needs a choice or a phone):

- *The budget follows the panel's maximum refresh* (RC4). **Decided and
  implemented in §4.6**: the rate adapts (panel or a steady 60 Hz), and
  the farm gates on `auto`.
- *The LG Stylo 5 does not meet 16.7 ms on any path today* (RC5): CPU bare
  35.9, CPU 38.3, GPU 40.4 (`gpu_wait` 32.5), GPU at 0.5× 18.0 ms. This
  entry first called it a hardware limit; **it is not shown to be one** —
  see §4.6: the GPU path was repainting every pixel while 8.6% changed.
  Decided: 60 Hz at full resolution stays the target; no 30 fps tier, no
  observe-only. Keep CPU present there either way (`cpuvk`: Vulkan present
  19.1 ms vs 2.4).
- *Cold-core stalls* (RC6, engine half). The worst frames land on cores
  that drew 1–3 frames (A73 cpu5 125.6 ms, cpu4 108 ms). Pinning the raster
  thread's affinity, or a bounded spin to keep the big core warm, needs a
  phone to show it helps and does not cost battery; APerformanceHint is
  absent on API 28 and was declined on the A73. Not attempted blind.
- *A fill cache that could earn its keep*: shared masks instead of clones,
  a size cap, admission only for keys seen twice. Only worth building
  against a workload that repeats geometry; the farm demo does not.

## 4.6 After Device Farm 39402544760: redraw what changed, hold a rate you can

**What the run said** (2026-10-20, main at 1495c40, the §4.5 patch). Every
§4.5 fix showed: the A73's `auto` calibrated to the GPU and ran a 7.76 ms
median; it reported tier Medium; CPU PSS fell to 77/84/76 MB; the A73's
CPU median fell ~23 → 16.6 ms. Two findings changed the picture:

- **The GPU path repainted the whole screen every frame.** The Stylo 5's
  frame log: 0.086 full repaints per frame — 8.6% of the screen changing —
  while `present_planned` ignored damage. Its GPU is fill-bound (0.5× cut
  `gpu_wait` 32 → 12 ms), so it was paying for ~11× the pixels that
  changed. RC5 is a design gap first, not a hardware limit.
- **A median inside budget is not smooth.** The A73's shipping path:
  median 7.7 ms, 52 of 240 frames over 8.33 ms — visible stutter at 120 Hz.

Also: the CPU path redraws only damage, yet the Stylo's raster stage is
30 ms for 8.6% of the screen — ~10× what a full repaint at that rate would
predict; most of that cost does not scale with what changed. And
calibration underestimates the CPU's steady cost by 34–38% (Stylo 22.1 vs
35.7 ms, A73 11.0 vs 16.6); it changed no choice this run.

**Done** (this entry's patch; byte-exact and end-to-end evidence in the
commit messages):

- *GPU damage.* `SceneRenderer` keeps `L[0]` and redraws only a frame's
  damage: writes into the frame target are clipped; layers, blurs and
  shadow work run in full and are skipped when their composite misses the
  damage; a backdrop filter reaching outside the damage, a new size or
  clear colour, or any non-GPU frame in between redraws in full.
  `vulkan_damage` (lavapipe) holds damaged frames byte-identical to full
  ones; `wait_loop`'s `gpu_damage` measures 0.05 repaints per frame on a
  blinking square (1.00 with damage disabled).
- *Adaptive rate* (`vieww_platform_winit` `cadence`). Panel rate while ≤5%
  of frames miss it; a steady 60 Hz otherwise (`ANativeWindow_setFrameRate`
  on Android 11+, the display link on iOS, a fixed pacing grid everywhere);
  back up after three clean windows with 25% headroom; the first second
  (start-up) is not evidence. Resolution is never
  traded for rate. `VIEWW_CADENCE=panel` / `debug.vieww.cadence=panel`.
- *Gating.* `auto` and `cpu` gate (the CPU judged at its adapted rate — the
  fallback's bar), `gpu` where `auto` chose it. The suite adds
  `frames_inside_their_budget` (≤ 1 in 20). `known-failures.txt` names the
  Stylo 5 (RC5) and the A73's CPU fallback with their reasons; anything
  else fails the run, and a listed entry that passes is flagged stale.
- *Row-parallel walk.* Serial by default on Medium and High phones; kept on
  Low phones (it won on the Stylo in both runs) and on desktops
  (`quality::raster_threads_for` has the numbers).

**Still open:**

- The next Device Farm run is the verdict on the GPU damage path (Stylo 5
  `gpu`/`gpuscale` `gpu_wait`, and whether `auto` now picks the GPU there)
  and on the adapted rate (each pass's `frame rate:` line; whether the
  compositor honoured 60 Hz — `adb shell dumpsys display` shows the mode).
- The CPU path's cost per damaged pixel (above): needs a profile of a
  Stylo 5 frame, not a guess.
- Calibration's CPU underestimate: measure which frames the calibration
  launch times against the steady state.
- Rendering the GPU frame straight into the swapchain image, without the
  host round trip (the module docs' follow-up).
- Cold-core stalls (RC6) and the ideas in §4.5's list, unchanged.

## 4.7 After Device Farm 39538891917: overlap the CPU and the GPU, and measure the GPU

**What the run said** (2026-10-21, main at 8e6996a). The run passed: the
Stylo 5 and the A73's CPU fallback as known failures, the S26's CPU entry
flagged stale. The GPU damage path took the Stylo 5's GPU frame from
40 ms to 17.3 ms — over a 16.7 ms budget by 0.6 ms, with 11.9 ms of it the
CPU blocked on the GPU (`gpu_wait`). `SceneRenderer` waited for every
frame's fence before returning, so the application's ~5 ms and the GPU's
~12 ms ran one after the other.

Read against the cross-framework research (Flutter's UI/raster threads,
Qt's render thread, Lynx's background thread, Impeller's precompiled
pipelines, Qt's batching, Uno's partial repaint, Flutter's dynamic
resolution): vieww already has every technique on that list except two —
CPU/GPU overlap, and reusing a layer's *pixels* across frames
(`RepaintBoundary` keeps a subtree's recording, not its raster). Which of
the two the Stylo needs could not be read from one `gpu_wait` number.

**Done** (this entry's patch; evidence in the commit messages):

- *GPU time by kind of work.* Timestamp queries split each GPU frame into
  draw, layers, filters, shadows and blit (`GpuPassTimes`); the device
  suite reports `gpu_passes`, or that the queue records no timestamps.
- *Input to present.* `latency.rs`'s log is wired per window (presses,
  touches, wheel, key presses, IME text; not hover, releases or IME
  enable/disable); an input belongs to the first frame whose build starts
  after it; an input nothing answers within 1 s is counted apart. The
  suite reports `input_latency`, observed and not gated.
- *Frames in flight.* A GPU frame into the swapchain is submitted and left
  in flight; the present waits on a per-image semaphore instead of the CPU
  on a fence; the renderer settles it before touching any resource, and
  the platform layer before any acquire or CPU present. One frame in
  flight: the application's work overlaps the GPU's, two frames' GPU work
  never does. `VIEWW_GPU_OVERLAP=0` / `debug.vieww.overlap=0` turns it off;
  Device Farm's new `gpuserial` pass is that, beside `gpu`.
- *`auto` judges the CPU's pacing, not only its median.* The S26's first
  launch measured a 3.52 ms CPU median, under 60% of 8.33 ms, so the GPU
  was never tried; the CPU then fell to 60 Hz while the GPU held 120 Hz at
  1.5 ms. The CPU is now kept only if no more than one frame in twenty of
  its calibration is over the budget, the same bar as `cadence` and
  `frames_inside_their_budget`. Whether the S26's calibration frames show
  it is the next run's to say: they are the start-up screen, not the
  suite's.
- *Found by running everything under Vulkan's synchronisation validation*
  (now the way to check this renderer): readback copies unordered after
  the render passes writing them (three offscreen passes), and
  `present_pixels`' layout transition unordered after the acquire — both
  predating this patch, both fixed; and, in this patch's own first draft,
  an abandoned image presented on a semaphore nothing signalled — a hang
  on a resize — fixed before it shipped.

**What lavapipe cannot show.** Its X11 present blocks until the frame is
rendered, so the GPU's time moves from `gpu_wait` into `present` and the
frame gets no faster there (`wait_loop`'s `gpu_overlap` prints the
breakdown). Android's WSI hands the semaphore to the compositor. The
`gpu` against `gpuserial` passes are the measurement.

**Still open:**

- The next run's numbers: the Stylo 5's `gpu` frame time against
  `gpuserial`, and its `gpu_passes`. Filters, shadows and layers
  dominating says reuse layer pixels next; plain draw dominating says
  overdraw.
- Two frames' resources (separate command buffers, uniform, vertex and
  index buffers) would also overlap recording with the GPU; only if one
  frame in flight falls short.
- Input latency from the platform's own event time (Android's
  `MotionEvent.getEventTime`), and to scan-out rather than present.

# 5. Process and infrastructure

## 4.8 The Galaxy S23 Ultra drew on the CPU — fixed and seen on the phone; with other apps open, not yet

**What was wrong.** On a high-tier Android phone the automatic choice
(`App::auto_rasterizer`) went back to the CPU rasteriser after the second
launch. Firebase run 52732815512 (SM-S918B, 120 Hz, 2026-12-30) has it for
six of the bundle's eight applications:

| app | kept | CPU scroll / sheet (fps) | GPU scroll / sheet (fps) |
|---|---|---|---|
| U | CPU | 36 / 20 | 115 / 120 |
| vavlt | CPU | 108 / 69 | 122 / 120 |
| soma | CPU | 74 / 49 | 79 / 59 |
| upxcale | CPU | 114 / 87 | 119 / 62 |
| travelnn, twin | CPU | 118 / 117–120 | 120 / 119–122 |
| snapsearch, three | GPU | 73 / 58, 39 / 32 | 104 / 112, 58 / 60 |

The GPU's measured time holds the wait for the display and read 8.1–8.3 ms
against an 8.33 ms budget, so it was never "comfortable"; the CPU settled on
a launch's calm first frames. The rule that repairs this was written on
2026-12-30 for phones **below** the high tier only.

**What was done (2027-01-01).** Every Android phone now keeps a GPU that
draws the frames and fits the budget, on the first launch
(`rasterizer_choice::prefers_gpu`); answers kept by earlier builds are
dropped (file header 3). The farm's three automatic launches now follow a new
install's order — they asked for an order no phone takes, which is why no run
showed this. The app farm job reads the form's phone boxes (it ignored them,
so the 31 December runs had no high-tier phone).

**Open.**

- ~~Run it on the S23 Ultra.~~ **Done, Firebase run 53169541356
  (SM-S918B, main `ae73330c`, 2027-01-01).** Every one of the eight apps
  chose the GPU on its first launch and no launch was drawn on the CPU.
  Scroll / sheet, frames a second, on what the phone now picks: snapsearch
  120 / 120 (CPU 65 / 58), upxcale 120 / 121 (114 / 102), soma 122 / 121
  (117 / 81), three 120 / 120 (83 / 68), twin 120 / 122, vavlt 121 / 121
  (112 / 101), U 132 / 140 (39 / 20), travelnn 120 / 120. Memory at the end
  of a launch is lower on the GPU for all eight (vavlt 66 MB against 205).
  A Pixel 9 (run 53158053471, 60 Hz in the lab) chose the GPU for seven;
  twin read 16.71 ms against a 16.67 ms budget, was compared, and kept the
  CPU at the same 60 frames a second.
- **Other apps open behind.** The same run now ends with one scenario that
  opens the phone's own applications and eight that play each app again
  (path `busy`, `farm::Beyond`); `busy` beside `auto-3` in the scenario table
  is the answer, and the log's "MB of memory available" lines say what the
  others left. The opening relies on Android letting an application start
  others for ten seconds after its own launch; the log says how many were
  asked for. **Run twice and not yet answered:** on both phones the first
  launch after the others were opened never finished and sat until Test
  Lab's 45 minutes ran out. A scenario that draws no frame now ends itself,
  the phone is sent home after the others are opened, and the phones' log
  lines about them come back (`others.txt`).
- **One choice for a whole bundle.** A farm run keeps a choice per application
  (`calibration_scope`); a person's launch of the bundle keeps one, measured
  on whatever was on screen first. With the GPU kept wherever it fits this no
  longer picks the slow path on the phones measured, but an old phone whose
  GPU suits one application and not another gets one answer for both.
  Choosing per application inside a running bundle needs the present path to
  change without a relaunch.
- upxcale's sheet on the GPU (62 fps, p95 50 ms on 30 December) was worked on
  after that run and has not been measured on this phone since.

## 4.9 macOS: a CPU window misses 120 Hz and holds 155 MB — measured, default not changed

M1 Pro, 120 Hz, run 53157156293 (2027-01-01), the baseline window, CPU
rasteriser:

| frames reach the screen by | fps | frame work | CPU | peak RSS | main() to first frame |
|---|---|---|---|---|---|
| `softbuffer` (CoreGraphics) — the default | 93 | 5.97 ms (present 5.77) | 61% | 155 MB | 174 ms |
| a `CAMetalLayer` (`VIEWW_PRESENT=metal`) | 120 | 3.78 ms | 62% | 135 MB | 231 ms |
| GPU rasteriser on Metal (`--gpu`) | 122 | — | 34% | 89 MB | 220 ms |

The cause is in `softbuffer` 0.4.8's CoreGraphics backend: every frame is a
new zeroed buffer the size of the window, filled whole (no damage, no buffer
age), wrapped in a `CGImage` and handed to Core Animation, which keeps
several alive. Rasterising costs 0.18 ms of the 5.97.

**Open — a decision.** Making the Metal layer the default for a CPU window on
macOS buys the display's rate and 20 MB for 57 ms of start-up; making the GPU
rasteriser the default buys half the CPU and 66 MB for 46 ms. Neither was
switched: it changes every Mac application's default and has been run on one
screen of one Mac.

The measuring window now asks to stay above other windows
(`App::always_on_top`): the Mac was in use and macOS does not draw a covered
window. It helped and did not cure: 14 of the 20 launches since reported
(7 of the last 8), against 2 of 11 in the run before. A launch can still be
told it is hidden a few seconds in (`Occluded(true)` in the trace) while
somebody is using the Mac; the cause was not found.

## 5.1 The coverage number is produced, not watched

**What.** Closed as a gate: `ci/check/coverage.sh` fails below the floor
(70% of lines) and the `framework-checks` workflow's `coverage` job runs it on
every push with no `continue-on-error` — a number below the floor reds the
build. (The workflow is live at the repository root, `.github/workflows/`,
and manual-only; the coverage leg runs with `run_passed` ticked.) The number is produced on the pinned toolchain; see `TRACKER.md` for
the runs. (History note: the earlier shape of this item — "drop
`continue-on-error` once it has history" — was overtaken by events: the
`framework-checks` workflow was written fresh with the job already a gate,
2026-10-11, and the first number plus the floor holding across the session's
full-workspace rerun was taken as the history the old wording asked for.)

**Blocks.** A merge whose tests' line coverage falls below the floor, which is
the point.

**Start.** Nothing — unless the floor itself needs arguing about, in which
case the place is `ci/check/coverage.sh`'s `FLOOR=70` and the reasons in its
header comment, not this file.

---

# 6. Known-unknowns

Two things are worth working on and are not yet understood well enough to have
a "start here". They are listed so they are not mistaken for oversights.

## 6.1 Is the GPU path actually worth it on this workload?

Half answered. On a phone, yes: on the Adreno 612 the planned GPU path draws
the demo in 21.0 ms against the CPU rasterizer's 36.4 ms, and its worst frame
is 4x better. On a desktop nobody knows yet. The CPU rasterizer there is
unusually good — a full studio frame in about 49 ms of wall clock, a
*retained* repaint in under 10 ms, 1.76 ms for the demo on the laptop — so it
is still possible that for dense, static, text-heavy interfaces on a desktop
the honest answer is "the CPU path is the product and the GPU path is for
phones and animation-heavy screens". §1.1 is what would tell us.

**2026-12-30, the first desktop reading** (run 52734699279, the Kaby Lake
laptop, `powersave`): it leans that way. In a real window the CPU path
held 59.6 fps with 0.8 ms of work a frame and 35 MB; the GPU path held
49.0 fps with 1.05 ms of work, 164 MB, and a first frame 150 ms later.
Its missing frames were not work: the median frame waits 15.7 ms in
`acquire`, which is the display's own refresh. Two days later (run
53132619271, `7705eca`, on battery) the GPU path held 61.0 fps with the
same wait, so the 49 was not repeated and its cause is not known; memory
was 165 MB again and the first frame 508 ms.

**2027-01-01, the first Mac reading** (an M1 Pro on a 120 Hz screen, runs
53138042629 and 53139738289): every gallery screen is under 6 ms on the CPU
and the stress p95 is 1.9 ms. In a window the GPU path (Metal) holds 122
fps and the CPU path 93: the CPU path's frame is 0.2 ms of raster and
5.8 ms of `present`, at 60% of a core against the GPU path's 33%. On this
machine the GPU is the better default, the reverse of the laptop. The Mac
is somebody's working machine: the idle gate needs its screen left alone
for a minute and has not had it since memory and CPU time began to be read
there, so macOS has no idle-wakeup or RSS budget row yet.
The census (offscreen, GeForce 920MX, every frame read back) put the GPU
at 0.14x the CPU, which is the readback's cost and not a window's.

## 6.2 What is the story for embedded native views?

Video, a map, a web view, a camera preview — anything the OS draws that vieww
must position and clip but not rasterize. `vieww_foundation::capability` has
`platform_view` types, and no application has ever used one. Whether the
existing shape is the right one is unknown, and it is the kind of thing whose
design is decided by the second consumer rather than the first.

---

# Deliberate non-goals

Listed so they are not repeatedly re-raised as gaps. Each has its reasoning
written where the decision lives.

- **`serde`.** Not used anywhere in this workspace, by choice — see
  `crates/vieww-devtools/src/json_export.rs`'s module doc.
- **`wgpu`.** Removed with vello and not coming back. The render graph, the
  damage tracking, the CPU/GPU placement decision and the frame scheduling are
  what vieww exists to own; designing them around another abstraction's model
  is the outcome that choice avoids. See `README.md`.
- **Cross-backend parity as a suite.** There is one renderer compiled two ways,
  not two renderers. Where two genuinely independent implementations *do* meet
  — tessellated geometry versus analytic scanline coverage — `vulkan_scene.rs`
  compares them. Where they do not, `vulkan_text.rs` demands exactness instead.
  See `TRACKER.md`.
- **A separate container-query widget.** `LayoutBuilder` already is one.
- **Renaming crates to match an earlier architecture sketch**
  (`vieww-window`, `vieww-native`). The functionality exists under other names;
  a risky rename to match a document is not a fix.
- **COLRv1 paint graphs.** The colour-glyph resolver does COLRv0 exactly and
  bitmap strikes, and stays out of v1 deliberately: an approximate paint-graph
  interpreter is worse than none. See
  `crates/vieww-paint/src/native/color_glyphs.rs`'s module doc.
