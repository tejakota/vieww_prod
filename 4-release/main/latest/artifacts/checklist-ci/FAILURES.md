## Failures, with logs

### `gate-linux-export`

No failed rows.

### `gate-macos-gpu`

#### ❌ G1.3 — certification (gpu)

`FAIL(exit=1)`

<details><summary>errors in logs/G1.3.txt</summary>

```text
FAILED: gpu/vulkan-suite (see target/release-gate/macos-gpu/cert/gpu/vulkan-suite.txt)

    FAILED: gpu/workload (see target/release-gate/macos-gpu/cert/gpu/workload.txt)

FAILED=1
```

</details>

<details><summary>end of logs/G1.3.txt</summary>

```text
… 8 earlier lines omitted
    FAILED: gpu/workload (see target/release-gate/macos-gpu/cert/gpu/workload.txt)
>>> cargo run --release -p fixtures -- target/release-gate/macos-gpu/cert/gpu/census-out --census --receipt target/release-gate/macos-gpu/cert/gpu/census-out/receipt.json --shadow target/release-gate/macos-gpu/cert/gpu/census-out/shadow.jsonl
    skipped: desktop/suite — VIEWW_CERT_NO_DESKTOP=1
Vieww macos certification
===========================
COMPLETE=false (skipped stages: 1)
FAILED=1
git_rev=bc70cb159f2c7a70f63b9e9c68e403691473897d
git_dirty=0
source_digest=git-tree:f98359c213f24fa014fde0f3dd15789584bafb0f

gpu/hal-build                PASS
gpu/metal-build              PASS
gpu/metal-backend            BUILD-ONLY(metal does not execute a ScenePlan yet; not certified)
gpu/adapter                  PASS
gpu/device-class             PASS(virtual GPU: Apple Paravirtual device; pixels are evidence, timings are not)
gpu/vulkan-suite             FAIL(exit=101)
gpu/vulkan-validation        INFO(validation layer not installed: apt install vulkan-validationlayers)
gpu/workload                 FAIL(exit=1)
gpu/census                   PASS
desktop/suite                SKIPPED(VIEWW_CERT_NO_DESKTOP=1)
gate/gpu-unsupported-zero    PASS
gate/census-all-complete     PASS
gate/census-no-flat-region-mismatch PASS
exit=1
```

</details>

- certification stage **gpu/vulkan-suite**: `FAIL(exit=101)`

<details><summary>errors in cert/gpu/vulkan-suite.txt</summary>

```text
test gpu_time_is_split_by_the_kind_of_work_that_spent_it ... FAILED

failures:

---- gpu_time_is_split_by_the_kind_of_work_that_spent_it stdout ----

thread 'gpu_time_is_split_by_the_kind_of_work_that_spent_it' (42332) panicked at crates/vieww-hal/tests/vulkan_damage.rs:585:5:
GpuPassTimes { draw: 0ns, layers: 0ns, filters: 0ns, shadows: 0ns, blit: 0ns }
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace



failures:

test result: FAILED. 8 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 5.37s

error: test failed, to rerun pass `-p vieww-hal --test vulkan_damage`
exit=101
seconds=137
```

</details>

<details><summary>end of cert/gpu/vulkan-suite.txt</summary>

```text
… 66 earlier lines omitted
test a_blur_inside_a_blur_matches_a_full_redraw_under_partial_damage ... ok
test a_damaged_frame_is_the_full_frame_through_blurs_shadows_and_blends ... ok
test a_new_clear_colour_or_size_redraws_everything ... ok
test a_partially_damaged_backdrop_blur_matches_a_full_redraw ... ok
test gpu_time_is_split_by_the_kind_of_work_that_spent_it ... FAILED
test overlapping_damage_rectangles_draw_each_pixel_once ... ok
test pixels_outside_the_damage_are_last_frames ... ok

failures:

---- gpu_time_is_split_by_the_kind_of_work_that_spent_it stdout ----

thread 'gpu_time_is_split_by_the_kind_of_work_that_spent_it' (42332) panicked at crates/vieww-hal/tests/vulkan_damage.rs:585:5:
GpuPassTimes { draw: 0ns, layers: 0ns, filters: 0ns, shadows: 0ns, blit: 0ns }
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    gpu_time_is_split_by_the_kind_of_work_that_spent_it

test result: FAILED. 8 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 5.37s

error: test failed, to rerun pass `-p vieww-hal --test vulkan_damage`
exit=101
seconds=137
```

</details>

- certification stage **gpu/workload**: `FAIL(exit=1)`

<details><summary>end of cert/gpu/workload.txt</summary>

```text
>>> cargo run --release -p test-gpu-work -- target/release-gate/macos-gpu/cert/gpu/workload
    Finished `release` profile [optimized] target(s) in 36.10s
     Running `target/release/test-gpu-work target/release-gate/macos-gpu/cert/gpu/workload`
adapter.name=Apple Paravirtual device
adapter.type=INTEGRATED_GPU
adapter.backend=vulkan
frames=24
changed_from_first=24
mean_triangles=42.000
mean_draw_calls=11.000
mean_offscreen_steps=5.000
gpu_render_mean_ms=31.467
gpu_render_worst_ms=291.397
parity_tolerance=8
parity_worst_fraction=0.02155
parity_worst_channel_diff=211
unsupported_gpu_commands=0
gif=target/release-gate/macos-gpu/cert/gpu/workload/gpu-scene.gif
Error: "GPU/CPU parity: 2.16% of a frame differs by more than 8"
exit=1
seconds=40
```

</details>

#### ❌ G1.5 — Vulkan compositor pixel parity (17 tests)

`FAIL(exit=101)`

### `gate-windows-cpu`

#### ❌ G0.8 — cargo deny check all

`FAIL(exit=1)`

<details><summary>errors in logs/G0.8.txt</summary>

```text
warning[duplicate]: found 2 duplicate entries for crate 'bitflags'
   ┌─ D:\a\vieww_prod\vieww_prod\vieww_base/Cargo.lock:52:1
52 │ ╭ bitflags 1.3.2 registry+https://github.com/rust-lang/crates.io-index
53 │ │ bitflags 2.13.2 registry+https://github.com/rust-lang/crates.io-index


warning[duplicate]: found 2 duplicate entries for crate 'font-types'
    ┌─ D:\a\vieww_prod\vieww_prod\vieww_base/Cargo.lock:217:1
217 │ ╭ font-types 0.11.3 registry+https://github.com/rust-lang/crates.io-index
218 │ │ font-types 0.12.5 registry+https://github.com/rust-lang/crates.io-index


warning[duplicate]: found 2 duplicate entries for crate 'getrandom'
    ┌─ D:\a\vieww_prod\vieww_prod\vieww_base/Cargo.lock:232:1
232 │ ╭ getrandom 0.3.4 registry+https://github.com/rust-lang/crates.io-index
233 │ │ getrandom 0.4.3 registry+https://github.com/rust-lang/crates.io-index


warning[duplicate]: found 2 duplicate entries for crate 'jni'
    ┌─ D:\a\vieww_prod\vieww_prod\vieww_base/Cargo.lock:246:1
246 │ ╭ jni 0.21.1 registry+https://github.com/rust-lang/crates.io-index
247 │ │ jni 0.22.4 registry+https://github.com/rust-lang/crates.io-index


warning[duplicate]: found 2 duplicate entries for crate 'jni-sys'
    ┌─ D:\a\vieww_prod\vieww_prod\vieww_base/Cargo.lock:249:1
249 │ ╭ jni-sys 0.3.1 registry+https://github.com/rust-lang/crates.io-index
250 │ │ jni-sys 0.4.1 registry+https://github.com/rust-lang/crates.io-index


warning[duplicate]: found 2 duplicate entries for crate 'linux-raw-sys'
    ┌─ D:\a\vieww_prod\vieww_prod\vieww_base/Cargo.lock:258:1
258 │ ╭ linux-raw-sys 0.4.15 registry+https://github.com/rust-lang/crates.io-index
259 │ │ linux-raw-sys 0.12.1 registry+https://github.com/rust-lang/crates.io-index


warning[duplicate]: found 2 duplicate entries for crate 'miniz_oxide'
    ┌─ D:\a\vieww_prod\vieww_prod\vieww_base/Cargo.lock:272:1
272 │ ╭ miniz_oxide 0.8.9 registry+https://github.com/rust-lang/crates.io-index
273 │ │ miniz_oxide 0.9.1 registry+https://github.com/rust-lang/crates.io-index


warning[duplicate]: found 2 duplicate entries for crate 'objc2'
    ┌─ D:\a\vieww_prod\vieww_prod\vieww_base/Cargo.lock:286:1
286 │ ╭ objc2 0.5.2 registry+https://github.com/rust-lang/crates.io-index
287 │ │ objc2 0.6.4 registry+https://github.com/rust-lang/crates.io-index


warning[duplicate]: found 2 duplicate entries for crate 'objc2-app-kit'
    ┌─ D:\a\vieww_prod\vieww_prod\vieww_base/Cargo.lock:288:1
288 │ ╭ objc2-app-kit 0.2.2 registry+https://github.com/rust-lang/crates.io-index
289 │ │ objc2-app-kit 0.3.2 registry+https://github.com/rust-lang/crates.io-index


warning[duplicate]: found 2 duplicate entries for crate 'objc2-foundation'
    ┌─ D:\a\vieww_prod\vieww_prod\vieww_base/Cargo.lock:293:1
293 │ ╭ objc2-foundation 0.2.2 registry+https://github.com/rust-lang/crates.io-index
294 │ │ objc2-foundation 0.3.2 registry+https://github.com/rust-lang/crates.io-index


warning[duplicate]: found 2 duplicate entries for crate 'read-fonts'
    ┌─ D:\a\vieww_prod\vieww_prod\vieww_base/Cargo.lock:326:1
326 │ ╭ read-fonts 0.37.0 registry+https://github.com/rust-lang/crates.io-index
327 │ │ read-fonts 0.41.0 registry+https://github.com/rust-lang/crates.io-index


warning[duplicate]: found 2 duplicate entries for crate 'rustc-hash'
    ┌─ D:\a\vieww_prod\vieww_prod\vieww_base/Cargo.lock:335:1
335 │ ╭ rustc-hash 1.1.0 registry+https://github.com/rust-lang/crates.io-index
336 │ │ rustc-hash 2.1.3 registry+https://github.com/rust-lang/crates.io-index


warning[duplicate]: found 2 duplicate entries for crate 'rustix'
    ┌─ D:\a\vieww_prod\vieww_prod\vieww_base/Cargo.lock:338:1
338 │ ╭ rustix 0.38.44 registry+https://github.com/rust-lang/crates.io-index
339 │ │ rustix 1.1.5 registry+https://github.com/rust-lang/crates.io-index


warning[duplicate]: found 2 duplicate entries for crate 'skrifa'
    ┌─ D:\a\vieww_prod\vieww_prod\vieww_base/Cargo.lock:360:1
360 │ ╭ skrifa 0.40.0 registry+https://github.com/rust-lang/crates.io-index
361 │ │ skrifa 0.44.0 registry+https://github.com/rust-lang/crates.io-index


warning[duplicate]: found 2 duplicate entries for crate 'smol_str'
    ┌─ D:\a\vieww_prod\vieww_prod\vieww_base/Cargo.lock:366:1
366 │ ╭ smol_str 0.2.2 registry+https://github.com/rust-lang/crates.io-index
367 │ │ smol_str 0.3.6 registry+https://github.com/rust-lang/crates.io-index


… more errors in the full log
```

</details>

<details><summary>end of logs/G0.8.txt</summary>

```text
… 342 earlier lines omitted
    ┌─ D:\a\vieww_prod\vieww_prod\vieww_base/Cargo.lock:350:1
    │
350 │ serde_derive 1.0.229 registry+https://github.com/rust-lang/crates.io-index
    │ ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━ yanked version

warning[advisory-not-detected]: advisory was not encountered
   ┌─ D:\a\vieww_prod\vieww_prod\vieww_base\deny.toml:72:6
   │
72 │     "RUSTSEC-2026-0370",
   │      ━━━━━━━━━━━━━━━━━ no crate matched advisory criteria

warning[advisory-not-detected]: advisory was not encountered
   ┌─ D:\a\vieww_prod\vieww_prod\vieww_base\deny.toml:73:6
   │
73 │     "RUSTSEC-2026-0371",
   │      ━━━━━━━━━━━━━━━━━ no crate matched advisory criteria

warning[advisory-not-detected]: advisory was not encountered
   ┌─ D:\a\vieww_prod\vieww_prod\vieww_base\deny.toml:74:6
   │
74 │     "RUSTSEC-2026-0372",
   │      ━━━━━━━━━━━━━━━━━ no crate matched advisory criteria

advisories FAILED, bans ok, licenses ok, sources ok
exit=1
```

</details>

#### ❌ G1.1 — ci/vieww checks (fmt, clippy, check, docs, MSRV, tests, fixtures, packaging)

`FAIL(exit=1)`

<details><summary>errors in logs/G1.1.txt</summary>

```text
FAILED: formatting (exit 1)

error: the loop variable `k` is used to index `p`
   --> crates\vieww-mesh\src\geom.rs:460:22
    |
460 |             for k in 0..3 {
    |                      ^^^^
    |
    = help: for further information visit https://rust-lang.github.io/rust-clippy/rust-1.98.0/index.html#needless_range_loop

error: very complex type used. Consider factoring parts into `type` definitions
   --> crates\vieww-mesh\src\sculpt.rs:272:13
    |
272 |     source: Option<(Vec<u32>, Vec<[f32; 2]>, Vec<u32>)>,
    |             ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
    |
    = help: for further information visit https://rust-lang.github.io/rust-clippy/rust-1.98.0/index.html#type_complexity

error: the loop variable `k` is used to index `weights`
   --> crates\vieww-mesh\src\skin.rs:240:14
    |
240 |     for k in 0..bones.len() {
    |              ^^^^^^^^^^^^^^
    |
    = help: for further information visit https://rust-lang.github.io/rust-clippy/rust-1.98.0/index.html#needless_range_loop

error: the loop variable `s` is only used to index `v`
   --> crates\vieww-mesh\src\skin.rs:280:22
    |
280 |             for s in 1..4 {
    |                      ^^^^
    |
    = help: for further information visit https://rust-lang.github.io/rust-clippy/rust-1.98.0/index.html#needless_range_loop

error: the loop variable `k` is used to index `acc`
  --> crates\vieww-mesh\src\texpaint.rs:87:38
   |
87 | ...                   for k in 0..4 {
   |                                ^^^^
   |
   = help: for further information visit https://rust-lang.github.io/rust-clippy/rust-1.98.0/index.html#needless_range_loop

error: the loop variable `t` is used to index `extra`
   --> crates\vieww-mesh\src\texpaint.rs:223:18
    |
223 |         for t in 0..nt {
    |                  ^^^^^
    |
    = help: for further information visit https://rust-lang.github.io/rust-clippy/rust-1.98.0/index.html#needless_range_loop

error: use of `extend` instead of `append` for adding the full range of a second vector
   --> crates\vieww-mesh\src\texpaint.rs:277:17
    |
277 |                 merged.extend(extra[t].drain(..));
    |                 ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^ help: try: `merged.append(&mut extra[t])`
    |
    = help: for further information visit https://rust-lang.github.io/rust-clippy/rust-1.98.0/index.html#extend_with_drain

error: this function has too many arguments (8/7)
   --> crates\vieww-mesh\src\texpaint.rs:316:5
    |
316 | /     pub fn dab(
317 | |         &self,
318 | |         tex: &mut Texture,
319 | |         center: [f32; 3],

error: the loop variable `c` is used to index `count`
   --> crates\vieww-mesh\src\uv.rs:173:18
    |
173 |         for c in 0..nch as usize {
    |                  ^^^^^^^^^^^^^^^
    |
    = help: for further information visit https://rust-lang.github.io/rust-clippy/rust-1.98.0/index.html#needless_range_loop

error: the loop variable `t` is only used to index `chart`
   --> crates\vieww-mesh\src\uv.rs:190:26
    |
190 |                 for t in 0..nt {
    |                          ^^^^^
    |
    = help: for further information visit https://rust-lang.github.io/rust-clippy/rust-1.98.0/index.html#needless_range_loop

error: very complex type used. Consider factoring parts into `type` definitions
   --> crates\vieww-mesh\src\uv.rs:221:24
    |
221 |     let mut charts_uv: Vec<(Vec<u32>, Vec<[f64; 2]>, Vec<usize>)> = Vec::with_capacity(nch);
    |                        ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
    |
    = help: for further information visit https://rust-lang.github.io/rust-clippy/rust-1.98.0/index.html#type_complexity

… more errors in the full log
```

</details>

<details><summary>end of logs/G1.1.txt</summary>

```text
… 1957 earlier lines omitted
--- tests (workspace): its diagnostics ---
warning: output filename collision at D:\a\vieww_prod\vieww_prod\vieww_base\target\debug\examples\android.dll
warning: output filename collision at D:\a\vieww_prod\vieww_prod\vieww_base\target\debug\examples\android.dll.lib
warning: output filename collision at D:\a\vieww_prod\vieww_prod\vieww_base\target\debug\examples\android.dll.exp
warning: output filename collision at D:\a\vieww_prod\vieww_prod\vieww_base\target\debug\examples\android.pdb
warning: output filename collision at D:\a\vieww_prod\vieww_prod\vieww_base\target\debug\examples\baseline.exe
warning: output filename collision at D:\a\vieww_prod\vieww_prod\vieww_base\target\debug\examples\baseline.pdb
warning: output filename collision at D:\a\vieww_prod\vieww_prod\vieww_base\target\debug\examples\snapshot.exe
warning: output filename collision at D:\a\vieww_prod\vieww_prod\vieww_base\target\debug\examples\snapshot.pdb
warning: output filename collision at D:\a\vieww_prod\vieww_prod\vieww_base\target\debug\examples\bench.exe
warning: output filename collision at D:\a\vieww_prod\vieww_prod\vieww_base\target\debug\examples\bench.pdb
warning: output filename collision at D:\a\vieww_prod\vieww_prod\vieww_base\target\debug\examples\render.exe
warning: output filename collision at D:\a\vieww_prod\vieww_prod\vieww_base\target\debug\examples\render.pdb
test cohort::tests::meminfo_parsing_tolerates_the_kernels_own_spacing ... FAILED
---- cohort::tests::meminfo_parsing_tolerates_the_kernels_own_spacing stdout ----
thread 'cohort::tests::meminfo_parsing_tolerates_the_kernels_own_spacing' (2092) panicked at examples\u\crates\u-ml-runtime\src\cohort.rs:211:9:
error: test failed, to rerun pass `-p u-ml-runtime --lib`

5 stage(s) failed:
  - formatting (exit 1)
  - clippy (workspace, all targets, warnings are errors) (exit 101)
  - docs (workspace, broken intra-doc links are errors) (exit 101)
  - licences and advisories (exit 1)
  - tests (workspace) (exit 101)
exit=1
```

</details>

Failed stages in `checks`:

- formatting (exit 1)
- clippy (workspace, all targets, warnings are errors) (exit 101)
- docs (workspace, broken intra-doc links are errors) (exit 101)
- licences and advisories (exit 1)
- tests (workspace) (exit 101)

<details><summary>errors in stage: formatting</summary>

```text
    FAILED: formatting (exit 1)
```

</details>

<details><summary>errors in stage: clippy (workspace, all targets, warnings are errors)</summary>

```text
error: the loop variable `k` is used to index `p`
   --> crates\vieww-mesh\src\geom.rs:460:22
    |
460 |             for k in 0..3 {
error: very complex type used. Consider factoring parts into `type` definitions
   --> crates\vieww-mesh\src\sculpt.rs:272:13
    |
272 |     source: Option<(Vec<u32>, Vec<[f32; 2]>, Vec<u32>)>,
error: the loop variable `k` is used to index `weights`
   --> crates\vieww-mesh\src\skin.rs:240:14
    |
240 |     for k in 0..bones.len() {
error: the loop variable `s` is only used to index `v`
   --> crates\vieww-mesh\src\skin.rs:280:22
    |
280 |             for s in 1..4 {
error: the loop variable `k` is used to index `acc`
  --> crates\vieww-mesh\src\texpaint.rs:87:38
   |
87 | ...                   for k in 0..4 {
error: the loop variable `t` is used to index `extra`
   --> crates\vieww-mesh\src\texpaint.rs:223:18
    |
223 |         for t in 0..nt {
error: use of `extend` instead of `append` for adding the full range of a second vector
   --> crates\vieww-mesh\src\texpaint.rs:277:17
    |
277 |                 merged.extend(extra[t].drain(..));
error: this function has too many arguments (8/7)
   --> crates\vieww-mesh\src\texpaint.rs:316:5
    |
316 | /     pub fn dab(
error: the loop variable `c` is used to index `count`
   --> crates\vieww-mesh\src\uv.rs:173:18
    |
173 |         for c in 0..nch as usize {
error: the loop variable `t` is only used to index `chart`
   --> crates\vieww-mesh\src\uv.rs:190:26
    |
190 |                 for t in 0..nt {
error: very complex type used. Consider factoring parts into `type` definitions
   --> crates\vieww-mesh\src\uv.rs:221:24
    |
221 |     let mut charts_uv: Vec<(Vec<u32>, Vec<[f64; 2]>, Vec<usize>)> = Vec::with_capacity(nch);
error: redundant redefinition of a binding `chart`
   --> crates\vieww-mesh\src\uv.rs:257:5
    |
257 |     let mut chart = chart;
error: could not compile `vieww-mesh` (lib) due to 12 previous errors
warning: build failed, waiting for other jobs to finish...
    Checking vieww-video v0.1.0 (D:\a\vieww_prod\vieww_prod\vieww_base\crates\vieww-video)
    Checking vieww-spatial v0.1.0 (D:\a\vieww_prod\vieww_prod\vieww_base\crates\vieww-spatial)
warning: build failed, waiting for other jobs to finish...
    Checking vieww-video v0.1.0 (D:\a\vieww_prod\vieww_prod\vieww_base\crates\vieww-video)
    Checking vieww-spatial v0.1.0 (D:\a\vieww_prod\vieww_prod\vieww_base\crates\vieww-spatial)
    Checking vieww-physics v0.1.0 (D:\a\vieww_prod\vieww_prod\vieww_base\crates\vieww-physics)
error: could not compile `vieww-mesh` (lib test) due to 12 previous errors
    FAILED: clippy (workspace, all targets, warnings are errors) (exit 101)
    FAILED: clippy (workspace, all targets, warnings are errors) (exit 101)
```

</details>

<details><summary>errors in stage: docs (workspace, broken intra-doc links are errors)</summary>

```text
error: unresolved link to `crate::platform_views`
 --> crates\vieww-platform-winit\src\platform_views_win32.rs:3:51
  |
3 | //! The Windows counterpart of [`platform_views`](crate::platform_views)'s
error: could not document `vieww-platform-winit`
warning: build failed, waiting for other jobs to finish...
    Checking u-feedback v0.1.0 (D:\a\vieww_prod\vieww_prod\vieww_base\examples\u\crates\u-feedback)
 Documenting u v0.1.0 (D:\a\vieww_prod\vieww_prod\vieww_base\examples\u)
warning: build failed, waiting for other jobs to finish...
    Checking u-feedback v0.1.0 (D:\a\vieww_prod\vieww_prod\vieww_base\examples\u\crates\u-feedback)
 Documenting u v0.1.0 (D:\a\vieww_prod\vieww_prod\vieww_base\examples\u)
 Documenting wright_film v0.1.0 (D:\a\vieww_prod\vieww_prod\vieww_base\examples\wright_film)
error: unresolved link to `D3d12Device`
  |
  = note: the link appears in this line:
error: unresolved link to `HalDevice::render_clear_to_pixels`
  |
  = note: the link appears in this line:
error: unresolved link to `D3d12Device::render_mesh_to_pixels`
  |
  = note: the link appears in this line:
error: unresolved link to `self::scene`
  |
  = note: the link appears in this line:
error: unresolved link to `super::D3d12SceneRenderer::render_planned_to_window`
  |
  = note: the link appears in this line:
error: unresolved link to `super::D3d12SceneRenderer::with_queue`
  |
  = note: the link appears in this line:
error: public documentation for `set_memory_trim_frames` links to private item `TARGET_TRIM_FRAMES`
   --> crates\vieww-hal\src\d3d12\scene.rs:938:20
    |
938 |     /// default ([`TARGET_TRIM_FRAMES`]) is for a production process; a test
error: could not document `vieww-hal`
 Documenting viewwstudio-plugin-example v0.1.0 (D:\a\vieww_prod\vieww_prod\vieww_base\apps\viewwstudio\plugins\example)
 Documenting full-showcase v0.1.0 (D:\a\vieww_prod\vieww_prod\vieww_base\examples\full-showcase)
 Documenting market-watch v0.1.0 (D:\a\vieww_prod\vieww_prod\vieww_base\examples\market-watch)
error: unresolved link to `MidiInput::open_virtual`
  --> crates\vieww-audio\src\midi_io.rs:18:35
   |
18 | //! applications to connect to ([`MidiInput::open_virtual`],
error: unresolved link to `MidiOutput::open_virtual`
  --> crates\vieww-audio\src\midi_io.rs:19:7
   |
19 | //! [`MidiOutput::open_virtual`]): a synth announces an input, a controller
error: could not document `vieww-audio`
 Documenting vieww-video v0.1.0 (D:\a\vieww_prod\vieww_prod\vieww_base\crates\vieww-video)
 Documenting vieww-accessibility v0.1.0 (D:\a\vieww_prod\vieww_prod\vieww_base\crates\vieww-accessibility)
 Documenting vieww-test-harness v0.1.0 (D:\a\vieww_prod\vieww_prod\vieww_base\crates\vieww-test-harness)
    FAILED: docs (workspace, broken intra-doc links are errors) (exit 101)
```

</details>

<details><summary>errors in stage: licences and advisories</summary>

```text
error[vulnerability]: Deserializing RawValue from Map skips JSON validation
    ┌─ D:\a\vieww_prod\vieww_prod\vieww_base/Cargo.lock:351:1
    │
351 │ serde_json 1.0.151 registry+https://github.com/rust-lang/crates.io-index
error[vulnerability]: Parsing Value from untrusted input can overflow stack
    ┌─ D:\a\vieww_prod\vieww_prod\vieww_base/Cargo.lock:351:1
    │
351 │ serde_json 1.0.151 registry+https://github.com/rust-lang/crates.io-index
error[vulnerability]: Deserialization of `bool` in a map key can produce non-UTF-8 error message
    ┌─ D:\a\vieww_prod\vieww_prod\vieww_base/Cargo.lock:351:1
    │
351 │ serde_json 1.0.151 registry+https://github.com/rust-lang/crates.io-index
error[yanked]: detected yanked crate (try `cargo update -p owned_ttf_parser`)
    ┌─ D:\a\vieww_prod\vieww_prod\vieww_base/Cargo.lock:301:1
    │
301 │ owned_ttf_parser 0.25.1 registry+https://github.com/rust-lang/crates.io-index
error[yanked]: detected yanked crate (try `cargo update -p pin-project-lite`)
    ┌─ D:\a\vieww_prod\vieww_prod\vieww_base/Cargo.lock:312:1
    │
312 │ pin-project-lite 0.2.17 registry+https://github.com/rust-lang/crates.io-index
error[yanked]: detected yanked crate (try `cargo update -p serde`)
    ┌─ D:\a\vieww_prod\vieww_prod\vieww_base/Cargo.lock:348:1
    │
348 │ serde 1.0.229 registry+https://github.com/rust-lang/crates.io-index
error[yanked]: detected yanked crate (`cargo update -p serde_core` will most likely not work)
    ┌─ D:\a\vieww_prod\vieww_prod\vieww_base/Cargo.lock:349:1
    │
349 │ serde_core 1.0.229 registry+https://github.com/rust-lang/crates.io-index
error[yanked]: detected yanked crate (try `cargo update -p serde_derive`)
    ┌─ D:\a\vieww_prod\vieww_prod\vieww_base/Cargo.lock:350:1
    │
350 │ serde_derive 1.0.229 registry+https://github.com/rust-lang/crates.io-index
advisories FAILED, bans ok, licenses ok, sources ok
    FAILED: licences and advisories (exit 1)
```

</details>

<details><summary>errors in stage: tests (workspace)</summary>

```text
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 34.28s
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

</details>

#### ❌ G1.3 — certification (cpu)

`FAIL(exit=1)`

<details><summary>errors in logs/G1.3.txt</summary>

```text
FAILED: build\fmt

    FAILED: tests\workspace

FAILED=True
```

</details>

<details><summary>end of logs/G1.3.txt</summary>

```text
… 21 earlier lines omitted
gpu\hal-build-vulkan         PASS
gpu\device-class             SKIPPED(CPU-only run requested)
gpu\adapter                  SKIPPED(CPU-only run requested)
gpu\vulkan-suite             SKIPPED(CPU-only run requested)
gpu\workload                 SKIPPED(CPU-only run requested)
gpu\census                   SKIPPED(CPU-only run requested)
gpu\d3d12-build              PASS
gpu\d3d12-backend            BUILD-ONLY(d3d12 does not execute a ScenePlan yet; not certified)
visual\premium               PASS
visual\fixtures              PASS
suites\layout-stress         PASS
suites\animation-stress      PASS
suites\text-fidelity         PASS
suites\image-effects         PASS
suites\scroll-stress         PASS
suites\native-surface        PASS
standard\vieww-standard      PASS
web\baseline                 PASS
web\build                    SKIPPED(wasm32 target, wasm-bindgen or bash unavailable)
web\verify                   SKIPPED(no freshly built wasm to verify)
desktop\suite                SKIPPED(VIEWW_CERT_NO_DESKTOP=1)
gate\premium-overflows-zero  PASS
gate\standard-passed         PASS
gate\standard-allocations-measured PASS
exit=1
```

</details>

- certification stage **build/fmt**: `FAIL(exit=1)`

<details><summary>end of cert/build/fmt.txt</summary>

```text
… 6 earlier lines omitted
Arguments:
  [rustfmt_options]...  Options passed to rustfmt

Options:
  -q, --quiet
          No output printed to stdout
  -v, --verbose
          Use verbose output
      --version
          Print rustfmt version and exit
  -p, --package <package>...
          Specify package to format
      --manifest-path <manifest-path>
          Specify path to Cargo.toml
      --message-format <message-format>
          Specify message-format: short|json|human
      --all
          Format all packages, and also their local path-based dependencies
      --check
          Run rustfmt in check mode
  -h, --help
          Print help

exit=1
seconds=1
```

</details>

- certification stage **tests/workspace**: `FAIL(exit=101)`

<details><summary>errors in cert/tests/workspace.txt</summary>

```text
test cohort::tests::meminfo_parsing_tolerates_the_kernels_own_spacing ... FAILED

failures:

---- cohort::tests::meminfo_parsing_tolerates_the_kernels_own_spacing stdout ----

thread 'cohort::tests::meminfo_parsing_tolerates_the_kernels_own_spacing' (1924) panicked at examples\u\crates\u-ml-runtime\src\cohort.rs:211:9:
assertion `left == right` failed
  left: None
 right: Some(33566908416)
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

failures:

test result: FAILED. 28 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p u-ml-runtime --lib`
     Running unittests src\lib.rs (target\debug\deps\u_persona-27d8b117ec572201.exe)

running 8 tests
test tests::a_correction_supersedes_the_old_reading ... ok
test tests::an_explicit_statement_beats_a_weak_inference ... ok
test tests::contexts_do_not_average_into_mush ... ok

test package::tests::no_moltenvk_anywhere_names_every_place_that_was_looked ... FAILED

failures:

---- package::tests::no_moltenvk_anywhere_names_every_place_that_was_looked stdout ----

thread 'package::tests::no_moltenvk_anywhere_names_every_place_that_was_looked' (212) panicked at crates\vieww-build\src\package.rs:2257:13:
missing /definitely/not/an/sdk/lib in "/definitely/not/an/sdk\\lib ; /brew-a\\lib ; /brew-b\\lib ; /nowhere/app"
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace



failures:

test result: FAILED. 76 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 10815.74s

error: test failed, to rerun pass `-p vieww-build --lib`
     Running tests\scaffold_build.rs (target\debug\deps\scaffold_build-7911930f95a4ff2b.exe)

running 1 test
test a_scaffolded_project_builds has been running for over 60 seconds
test a_scaffolded_project_builds ... ok


error: could not find `Cargo.toml` in `C:\Users\RUNNER~1\AppData\Local\Temp\vieww-cli-dev-fail` or any parent directory
test dev::tests::a_first_build_failure_is_fatal_rather_than_looped ... ok
test dev::tests::a_new_file_and_a_deleted_file_are_both_changes ... ok
test dev::tests::the_first_poll_after_start_up_is_not_a_rebuild ... ok
test tests::a_command_that_cannot_be_spawned_is_a_failure_not_a_panic ... ok
test dev::tests::cargo_toml_is_watched_because_dependencies_are_edits ... ok
test dev::tests::artifacts_in_target_do_not_look_like_edits ... ok

error: could not find `Cargo.toml` in `C:\Users\RUNNER~1\AppData\Local\Temp\vieww-cli-cmd-cargo-test` or any parent directory
test tests::cmd_cargo_runs_in_the_given_directory_and_propagates_failure ... ok
test tests::a_nonzero_exit_status_is_propagated ... ok

test result: ok. 26 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.35s

     Running tests\cli.rs (target\debug\deps\cli-6f25980959496c45.exe)

thread '<unnamed>' (8596) panicked at src\lib.rs:51:24:
on purpose
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

thread '<unnamed>' (8936) panicked at src\lib.rs:51:24:
on purpose
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

test tests::a_newer_signed_manifest_is_ready_and_stages_and_applies ... FAILED

failures:

---- tests::a_newer_signed_manifest_is_ready_and_stages_and_applies stdout ----

thread 'tests::a_newer_signed_manifest_is_ready_and_stages_and_applies' (2256) panicked at crates\vieww-update\src\lib.rs:827:14:
applies: Io(Os { code: 5, kind: PermissionDenied, message: "Access is denied." })
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace



failures:

test result: FAILED. 45 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.09s

error: test failed, to rerun pass `-p vieww-update --lib`
     Running unittests src\lib.rs (target\debug\deps\vieww_video-2809d5fda64bcc0e.exe)

running 63 tests
test comp::tests::a_3d_layer_at_z_zero_under_the_default_camera_renders_as_2d ... ok
test comp::tests::a_layer_turned_away_from_a_parallel_light_darkens ... ok
test comp::tests::blend_modes ... ok

… more errors in the full log
```

</details>

<details><summary>end of cert/tests/workspace.txt</summary>

```text
… 10951 earlier lines omitted
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

   Doc-tests viewwstudio

running 1 test
test apps\viewwstudio\src\lib.rs - (line 35) - compile ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.14s

   Doc-tests wrightsite

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

error: 7 targets failed:
    `-p u-ml-runtime --lib`
    `-p vieww-build --lib`
    `-p vieww-update --lib`
    `-p viewwstudio --lib`
    `-p viewwstudio --test component_library`
    `-p viewwstudio --test device_mirror`
    `-p viewwstudio --test scaffold_exports`
exit=101
seconds=11457
```

</details>

#### ❌ G3.0 — PGO profile trained for this host (gallery byte-identical)

`FAIL(exit=101)`

<details><summary>errors in logs/G3.0.txt</summary>

```text
error: file `target/pgo/merged.profdata` passed to `-C profile-use` does not exist

error: could not compile `quote` (build script) due to 1 previous error
warning: build failed, waiting for other jobs to finish...
error: could not compile `unicode-ident` (lib) due to 1 previous error
error: could not compile `libm` (build script) due to 1 previous error
error: could not compile `proc-macro2` (build script) due to 1 previous error
```

</details>

<details><summary>end of logs/G3.0.txt</summary>

```text
>>> bash ci/check/pgo.sh target/pgo
Thu Dec 17 18:03:34 CUT 2026
pgo: stage 1 — the plain release build (the identity reference)
    Finished `release` profile [optimized] target(s) in 2m 51s
pgo: stage 2 — the instrumented build
    Finished `release` profile [optimized] target(s) in 2m 57s
pgo: stage 3 — the training run (the whole fixture gallery)
pgo: stage 4 — merging the profile
pgo: stage 5 — the trained build
error: file `target/pgo/merged.profdata` passed to `-C profile-use` does not exist

error: could not compile `quote` (build script) due to 1 previous error
warning: build failed, waiting for other jobs to finish...
error: could not compile `unicode-ident` (lib) due to 1 previous error
error: could not compile `libm` (build script) due to 1 previous error
error: could not compile `proc-macro2` (build script) due to 1 previous error
exit=101
```

</details>

#### ❌ G8.8 — release binaries built with the trained profile

`FAIL(pixel check or training)`

<details><summary>errors in logs/G3.0.txt</summary>

```text
error: file `target/pgo/merged.profdata` passed to `-C profile-use` does not exist

error: could not compile `quote` (build script) due to 1 previous error
warning: build failed, waiting for other jobs to finish...
error: could not compile `unicode-ident` (lib) due to 1 previous error
error: could not compile `libm` (build script) due to 1 previous error
error: could not compile `proc-macro2` (build script) due to 1 previous error
```

</details>

<details><summary>end of logs/G3.0.txt</summary>

```text
>>> bash ci/check/pgo.sh target/pgo
Thu Dec 17 18:03:34 CUT 2026
pgo: stage 1 — the plain release build (the identity reference)
    Finished `release` profile [optimized] target(s) in 2m 51s
pgo: stage 2 — the instrumented build
    Finished `release` profile [optimized] target(s) in 2m 57s
pgo: stage 3 — the training run (the whole fixture gallery)
pgo: stage 4 — merging the profile
pgo: stage 5 — the trained build
error: file `target/pgo/merged.profdata` passed to `-C profile-use` does not exist

error: could not compile `quote` (build script) due to 1 previous error
warning: build failed, waiting for other jobs to finish...
error: could not compile `unicode-ident` (lib) due to 1 previous error
error: could not compile `libm` (build script) due to 1 previous error
error: could not compile `proc-macro2` (build script) due to 1 previous error
exit=101
```

</details>
