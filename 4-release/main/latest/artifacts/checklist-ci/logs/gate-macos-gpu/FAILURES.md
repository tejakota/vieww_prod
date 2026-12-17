## Failures, with logs

### `macos-gpu`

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
