# Valdi vs Vieww — Market Watch

run: https://github.com/tejakota/vieww_prod/actions/runs/52545175922 · vieww 39c7bea9b9 · Firebase Test Lab (free), one run per app

Same screen in both frameworks (identical data generator, tick rule and schedule; each app's tests check its data against the same rows). Cells read **Vieww CPU / Vieww GPU / Valdi**; the clearly best of them (by 5% or more) is bold.

Valdi built as it ships: `--snap_flavor=production -c opt --copt=-DANDROID_WITH_JNI --repo_env=VALDI_PLATFORM_DEPENDENCIES=android --define=client_repo_arm64=true --android_platforms=@snap_platforms//os:android_arm64` at `e90a983749b3` — arm64-v8a, JS engine quickjs, debuggable false (the flags Valdi's CLI uses for `valdi package android --build_config release`).

## The target

Vieww (its GPU path) against the better of Valdi and Flutter on the same phone. Level is within 5%.

Ahead on 5, level on 1, behind on 0 of 6 measures.

## Phones (Firebase Test Lab)

### SM-A356U1 · Android 14 · s5e8835 · 5.3 GB · 120.00001 Hz

Runs — vieww-cpu: PASS, vieww-gpu: PASS, valdi: FAIL (no frames presented in thermal: the app is not drawing)
- vieww-cpu frame rate: `window#primary reports 120.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 8.33 ms)` · `window#primary asks for 120 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)` · `window#primary frame rate 120 -> 60 Hz on a 120 Hz panel; paced by the window; last 120 frames: 21 missed a vsync at 120 Hz; own work p50 9.36 / p95 10.61 ms against the panel's 8.33 ms` · `window#primary frame rate 60 -> 120 Hz on a 120 Hz panel; paced by the window; last 120 frames: 0 missed a vsync at 60 Hz; own work p50 13.61 / p95 16.70 ms against the panel's 8.33 ms; probing the panel's rate` · `window#primary frame rate 120 -> 60 Hz on a 120 Hz panel; paced by the window; last 120 frames: 90 missed a vsync at 120 Hz; own work p50 14.11 / p95 15.97 ms against the panel's 8.33 ms` · `window#primary frame rate 60 -> 120 Hz on a 120 Hz panel; paced by the window; last 120 frames: 0 missed a vsync at 60 Hz; own work p50 9.61 / p95 11.66 ms against the panel's 8.33 ms; probing the panel's rate` · `window#primary frame rate 120 -> 60 Hz on a 120 Hz panel; paced by the window; last 120 frames: 33 missed a vsync at 120 Hz; own work p50 10.34 / p95 12.31 ms against the panel's 8.33 ms` · `window#primary frame rate 60 -> 120 Hz on a 120 Hz panel; paced by the window; last 120 frames: 0 missed a vsync at 60 Hz; own work p50 9.06 / p95 12.34 ms against the panel's 8.33 ms; probing the panel's rate` · `window#primary frame rate 120 -> 60 Hz on a 120 Hz panel; paced by the window; last 120 frames: 270 missed a vsync at 120 Hz; own work p50 26.75 / p95 27.16 ms against the panel's 8.33 ms` · `window#primary frame rate 60 -> 120 Hz on a 120 Hz panel; paced by the window; last 120 frames: 76 missed a vsync at 60 Hz; own work p50 26.91 / p95 27.59 ms against the panel's 8.33 ms; probing the panel's rate`
- vieww-gpu frame rate: `window#primary reports 120.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 8.33 ms)` · `window#primary asks for 120 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)` · `window#primary frame rate 120 -> 60 Hz on a 120 Hz panel; paced by the window; last 120 frames: 8 missed a vsync at 120 Hz; own work p50 6.43 / p95 14.99 ms against the panel's 8.33 ms` · `window#primary frame rate 60 -> 120 Hz on a 120 Hz panel; paced by the window; last 120 frames: 0 missed a vsync at 60 Hz; own work p50 5.76 / p95 7.58 ms against the panel's 8.33 ms; probing the panel's rate` · `window#primary frame rate 120 -> 60 Hz on a 120 Hz panel; paced by the window; last 120 frames: 13 missed a vsync at 120 Hz; own work p50 7.09 / p95 14.91 ms against the panel's 8.33 ms` · `window#primary frame rate 60 -> 120 Hz on a 120 Hz panel; paced by the window; last 120 frames: 0 missed a vsync at 60 Hz; own work p50 5.74 / p95 6.70 ms against the panel's 8.33 ms; probing the panel's rate`
- vieww-cpu: `blur off (tier medium), fill off (tier medium), raster threads serial (tier medium)`

| | Vieww CPU / Vieww GPU / Valdi |
|---|---|
| cold start, median of 5 (ms) | 367 / **297** / 397 |
| memory after the run, PSS (MB) | **112.3** / 122.7 / 444.8 |
| APK (MB) | 2.9 / 2.9 / 9.2 |

| phase | presented fps | frame gap p95 (ms) | jank % | app work p95 (ms) | app wait p95 (ms) | CPU % |
|---|---|---|---|---|---|---|
| scroll2k | 116.9 / 119.4 / 95.1 | 8 / 8 / 8 | 1.4 / **0.0** / 0.3 | **7.34** / 8.03 / – | **0.43** / 4.83 / – | 107.9 / **46.2** / 80.3 |
| live2k | 76.8 / 119.3 / 115.3 | 24 / 8 / 8 | 47.6 / **0.0** / 3.5 | **12.38** / 13.93 / – | **0.48** / 3.45 / – | 110.4 / **62.5** / 135.3 |
| storm2k | 64.8 / **111.4** / 84.0 | 16 / 16 / 24 | 80.1 / **5.7** / 34.8 | 16.27 / **14.70** / – | **0.52** / 2.89 / – | 103.3 / **69.6** / 132.8 |
| scroll20k | 59.4 / **89.8** / – | 16 / 16 / – | 99.8 / **31.4** / – | **6.10** / 7.77 / – | **0.42** / 3.05 / – | 54.6 / **29.9** / 99.1 |
| live20k | 77.6 / **119.3** / – | 24 / **8** / – | 42.9 / **0.0** / – | **11.34** / 13.20 / – | **0.35** / 3.49 / – | 113.7 / **53.1** / 99.0 |
| storm20k | 51.1 / **80.2** / – | 25 / 24 / – | 100.0 / **39.8** / – | 22.56 / **13.47** / – | **0.34** / 0.43 / – | 111.0 / **51.1** / 98.9 |
| thermal | 80.0 / **117.9** / – | 25 / **8** / – | 29.7 / **1.5** / – | 26.89 / **12.85** / – | **0.32** / 4.34 / – | 121.9 / **58.5** / 99.0 |
| idle20k | 0.5 / 0.5 / – | – / – / – | **0.0** / 0.0 / – | 0.13 / **0.09** / – | **0.00** / 0.00 / – | 1.5 / **1.0** / 99.0 |
| idle2k | 0.5 / 0.5 / – | – / – / – | **0.0** / 0.0 / – | 0.15 / **0.07** / – | **0.00** / 0.00 / – | 1.5 / **1.0** / 56.0 |
| load2k-thermal | **2.0** / 1.5 / – | 16 / **8** / – | 25.0 / **0.0** / – | 41.71 / **13.61** / – | 0.28 / **0.09** / – | 3.5 / **1.0** / 99.1 |


| event | app time (ms) | app wait (ms) | frames presented | CPU % |
|---|---|---|---|---|
| load2k | 35.19 / **8.23** / – | 0.52 / **0.03** / – | – / – / – | **0.0** / 0.3 / 102.6 |
| tick2k | 14.63 / **10.03** / – | 0.28 / **0.04** / – | – / – / – | 4.0 / 2.1 / **0.0** |
| jump2k | 36.66 / **12.09** / – | 0.28 / **0.05** / – | 3 / – / – | 4.9 / **2.0** / 4.0 |
| load20k | 40.55 / **7.06** / – | 0.43 / **0.07** / – | – / – / 121 | 1.0 / **0.5** / 125.0 |
| tick20k | 8.45 / **5.62** / – | 0.33 / **0.15** / – | – / – / – | 3.0 / **1.9** / 99.9 |
| jump20k | 32.16 / **12.52** / – | 0.28 / **0.09** / – | **3** / 2 / – | 4.9 / **2.0** / 97.9 |
| idle2k | 0.15 / **0.07** / – | **0.00** / 0.00 / – | – / – / – | 1.5 / **1.0** / 56.0 |
| idle20k | 0.13 / **0.09** / – | **0.00** / 0.00 / – | – / – / – | 1.5 / **1.0** / 99.0 |

## Reading this

- **Presented fps** is what a user sees. A phase that changes something every frame can show at most the panel's rate.
- **Idle** phases should present nothing; any frames there are wasted battery.
- Valdi runs as native Android views drawn by HWUI; Vieww draws its own surface, on its CPU rasterizer or its GPU path.
- A production Valdi build narrates nothing (its runtime logs are compiled out), so the runner reads its phases from the schedule both apps share — 'app work' is blank for Valdi, its JS-side numbers being unobservable in a build that ships; the compositor and HWUI numbers cover it.
- Flutter's app work is its build on the UI thread plus its raster on the raster thread, from the engine's own frame timings. The two overlap, so a frame can be on time with work above the budget.
- **App wait** is the other half of a frame's wall clock beside app work: what the display made the frame wait (the image acquire and the flight-slot fence). Runs from before the field was logged show a dash there — and their work counts the waits in, so it runs high beside a new run's work + wait.
- Valdi's continuous phases are paced on its platform draw callback (`onNextDraw`), Vieww's on `before_frame`: one change per drawn frame on both sides.
- Configurations run in the order Vieww CPU → Valdi → Flutter (when it is in the run) → Vieww CPU (serial, the A/B leg) → Vieww GPU with a minute's rest between, so heat from one run does not throttle the next; the thermal phase (60 s of live load) shows sustained behaviour. The serial leg draws the same screen with the raster walk pinned to one core (`debug.mw.threads=0`): the same-unit measure of what the row-parallel walk bought.
