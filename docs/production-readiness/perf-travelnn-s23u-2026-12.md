# travelnn on a Galaxy S23 Ultra: why it lagged, and what changed

A tester's report, 2026-12-28. **No S23 Ultra was available for this work.** Everything below was measured headless
on a 2.1 GHz x86 server core at the phone's size (1080x2318, 120 Hz), with the real app driven through the real
input path. Compare the numbers with each other; the phone's own are still to be taken (last section).

    cd apps/travelnn && cargo run --release --example bench

## What was wrong

1. **The phone drew on its CPU.** The CPU path was the default and an app had to ask for `App::auto_rasterizer`.
   travelnn and twin did not. Those that did still spent their first launch, and the first after every update, on it.
2. **The GPU path would not have saved it.** The planner made any shape that is not a rounded rectangle into one
   mask the size of its bounding box, on the CPU: a screenful each for the coast, each route and each ring, on
   every frame a map moves. A mask over the size limit was made in full, thrown away, and made again next frame.
3. **Text in motion was drawn again on every frame.** App text sits on whole pixel rows so that a moved glyph can be
   reused, but the GPU's glyph atlas was keyed on the position before that. Each frame of a vertical move added
   every visible glyph again, until the atlas was full and the frame went back to the CPU.
4. **`Enter` and `Lean` moved by fractions of a pixel**, so everything on them was drawn again each frame. The other
   transitions already used `on_pixel`.
5. **Map tiles were read, decoded and written on the UI thread**: 20 to 40 ms a time.

## Before and after

Milliseconds a frame spends on the UI thread on the GPU path (tree + plan), and frames whose tree and plan alone
overran 8.3 ms. "CPU raster" is what the tester's build spent on top of the tree instead of the plan.

| Gesture | CPU raster, before (median) | Tree + plan, before (median) | Tree + plan, after (median) | Late, before | Late, after |
|---|---|---|---|---|---|
| Drag the map | 49.0 | 35.2 | 5.4 | 664 of 664 | 23 of 664 |
| Drag it, zoomed in | 45.9 | 30.3 | 2.1 | 664 of 664 | 0 of 664 |
| Swipe between tabs | 16.3 | 6.9 | 2.3 | 125 of 292 | 8 of 292 |
| Open a trip | 38.4 | 11.7 | 1.4 | 67 of 111 | 2 of 111 |
| Scroll a trip | 28.9 | 2.7 | 1.6 | 23 of 444 | 2 of 444 |

The GPU could not draw 12 frames of the run before, and draws all of them now.

## What did not help, and was not kept

- Building every frame-path crate at `opt-level = 3` in the apps' `dist` profile: no difference beyond noise.
- Drawing circles in the shader: no faster here, and their edges leave the parity bound (43/255 against 2).

## Open

- **Measure it on the phone.** The GPU's own time (fill, blending, present) is not in any number above.
  `adb logcat | grep 'vieww: rasterizer'` says which path a launch took and what it measured.
- The first frame of a page with much new text took 10 to 18 ms here. A crisp letter now starts at the nearest quarter
  of a pixel, so a page's letters share rasters: opening a trip went from 18 to 11 ms at worst, offline maps from 16
  to 4, the calendar from 13 to 7. A trip's first frame is still over 8.3 ms.
- One thread does the input, the tree, the plan and the submit. Native toolkits draw on another.
- `2 · Devices` has "App on Firebase Test Lab · travelnn" (from main only): Home scrolled, then the map travelling, on
  the CPU, on the GPU and as the framework chooses.
- iPhones still start on the CPU: their numbers for the Metal path are older than it is.
