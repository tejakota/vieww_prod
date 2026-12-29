# Valdi vs Vieww — Market Watch

run: https://github.com/tejakota/vieww_prod/actions/runs/52538905475 · vieww aca0b6205c · Firebase Test Lab (free), one run per app

Same screen in both frameworks (identical data generator, tick rule and schedule; each app's tests check its data against the same rows). Cells read **Vieww CPU / Vieww GPU / Valdi**; the clearly best of them (by 5% or more) is bold.

Valdi built as it ships: `--snap_flavor=production -c opt --copt=-DANDROID_WITH_JNI --repo_env=VALDI_PLATFORM_DEPENDENCIES=android --define=client_repo_arm64=true --android_platforms=@snap_platforms//os:android_arm64` at `e90a983749b3` — arm64-v8a, JS engine quickjs, debuggable false (the flags Valdi's CLI uses for `valdi package android --build_config release`).

## Phones (Firebase Test Lab)

### SM-A356U1 · Android 14 · s5e8835 · 5.3 GB · 120.00001 Hz

Runs — vieww-cpu: PASS, vieww-gpu: PASS
- vieww-cpu frame rate: `window#primary reports 120.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 8.33 ms)` · `window#primary asks for 120 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)` · `window#primary frame rate 120 -> 60 Hz on a 120 Hz panel; paced by the window; last 120 frames: 110 missed a vsync at 120 Hz; own work p50 12.50 / p95 13.44 ms against the panel's 8.33 ms` · `window#primary frame rate 60 -> 120 Hz on a 120 Hz panel; paced by the window; last 120 frames: 0 missed a vsync at 60 Hz; own work p50 19.53 / p95 23.20 ms against the panel's 8.33 ms; probing the panel's rate` · `window#primary frame rate 120 -> 60 Hz on a 120 Hz panel; paced by the window; last 120 frames: 116 missed a vsync at 120 Hz; own work p50 12.72 / p95 13.61 ms against the panel's 8.33 ms` · `window#primary frame rate 60 -> 120 Hz on a 120 Hz panel; paced by the window; last 120 frames: 10 missed a vsync at 60 Hz; own work p50 20.77 / p95 24.63 ms against the panel's 8.33 ms; probing the panel's rate` · `window#primary frame rate 120 -> 60 Hz on a 120 Hz panel; paced by the window; last 120 frames: 108 missed a vsync at 120 Hz; own work p50 12.67 / p95 13.38 ms against the panel's 8.33 ms` · `window#primary frame rate 60 -> 120 Hz on a 120 Hz panel; paced by the window; last 120 frames: 0 missed a vsync at 60 Hz; own work p50 12.55 / p95 15.43 ms against the panel's 8.33 ms; probing the panel's rate` · `window#primary frame rate 120 -> 60 Hz on a 120 Hz panel; paced by the window; last 120 frames: 110 missed a vsync at 120 Hz; own work p50 12.65 / p95 14.03 ms against the panel's 8.33 ms` · `window#primary frame rate 60 -> 120 Hz on a 120 Hz panel; paced by the window; last 120 frames: 0 missed a vsync at 60 Hz; own work p50 12.76 / p95 13.77 ms against the panel's 8.33 ms; probing the panel's rate` · `window#primary frame rate 120 -> 60 Hz on a 120 Hz panel; paced by the window; last 120 frames: 113 missed a vsync at 120 Hz; own work p50 12.69 / p95 14.13 ms against the panel's 8.33 ms`
- vieww-gpu frame rate: `window#primary reports 120.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 8.33 ms)` · `window#primary asks for 120 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)` · `window#primary frame rate 120 -> 60 Hz on a 120 Hz panel; paced by the window; last 120 frames: 11 missed a vsync at 120 Hz; own work p50 6.87 / p95 13.74 ms against the panel's 8.33 ms` · `window#primary frame rate 60 -> 120 Hz on a 120 Hz panel; paced by the window; last 120 frames: 0 missed a vsync at 60 Hz; own work p50 10.58 / p95 13.81 ms against the panel's 8.33 ms; probing the panel's rate` · `window#primary frame rate 120 -> 60 Hz on a 120 Hz panel; paced by the window; last 120 frames: 10 missed a vsync at 120 Hz; own work p50 6.86 / p95 14.21 ms against the panel's 8.33 ms` · `window#primary frame rate 60 -> 120 Hz on a 120 Hz panel; paced by the window; last 120 frames: 0 missed a vsync at 60 Hz; own work p50 10.99 / p95 14.85 ms against the panel's 8.33 ms; probing the panel's rate` · `window#primary frame rate 120 -> 60 Hz on a 120 Hz panel; paced by the window; last 120 frames: 8 missed a vsync at 120 Hz; own work p50 6.53 / p95 12.87 ms against the panel's 8.33 ms` · `window#primary frame rate 60 -> 120 Hz on a 120 Hz panel; paced by the window; last 120 frames: 0 missed a vsync at 60 Hz; own work p50 9.61 / p95 13.78 ms against the panel's 8.33 ms; probing the panel's rate` · `window#primary frame rate 120 -> 60 Hz on a 120 Hz panel; paced by the window; last 120 frames: 7 missed a vsync at 120 Hz; own work p50 6.37 / p95 11.86 ms against the panel's 8.33 ms` · `window#primary frame rate 60 -> 120 Hz on a 120 Hz panel; paced by the window; last 120 frames: 0 missed a vsync at 60 Hz; own work p50 8.49 / p95 12.34 ms against the panel's 8.33 ms; probing the panel's rate` · `window#primary frame rate 120 -> 60 Hz on a 120 Hz panel; paced by the window; last 120 frames: 7 missed a vsync at 120 Hz; own work p50 6.31 / p95 12.71 ms against the panel's 8.33 ms`
- vieww-cpu: `blur off (tier medium), fill off (tier medium), raster threads serial (tier medium)`

| | Vieww CPU / Vieww GPU / Valdi |
|---|---|
| cold start, median of 5 (ms) | **275** / 327 / – |
| memory after the run, PSS (MB) | **109.4** / 124.1 / – |
| APK (MB) | 2.9 / 2.9 / 9.2 |

| phase | presented fps | frame gap p95 (ms) | jank % | app work p95 (ms) | app wait p95 (ms) | CPU % |
|---|---|---|---|---|---|---|
| scroll2k | 117.9 / 119.1 / – | 8 / 8 / – | 0.5 / **0.0** / – | 7.30 / **6.78** / – | **0.92** / 5.16 / – | 157.6 / **89.1** / – |
| live2k | 68.2 / **119.4** / – | 17 / **8** / – | 72.7 / **0.0** / – | 13.73 / **12.18** / – | **0.48** / 4.06 / – | 124.6 / **96.7** / – |
| storm2k | 47.4 / **73.6** / – | 25 / 24 / – | 100.0 / **52.0** / – | 23.42 / **13.55** / – | **0.45** / 1.84 / – | 110.3 / **84.6** / – |
| scroll20k | 118.3 / 119.1 / – | 8 / 8 / – | 0.7 / **0.0** / – | **7.33** / 7.83 / – | **1.13** / 3.52 / – | 155.0 / **89.8** / – |
| live20k | 67.7 / **119.3** / – | 17 / **8** / – | 72.5 / **0.0** / – | 13.92 / 13.79 / – | **0.50** / 2.24 / – | 128.8 / **98.9** / – |
| storm20k | 44.9 / **73.6** / – | 25 / 24 / – | 100.0 / **51.9** / – | 24.72 / **13.94** / – | **0.46** / 1.49 / – | 109.6 / **85.7** / – |
| thermal | 64.8 / **78.9** / – | **17** / 24 / – | 83.4 / **46.4** / – | 13.89 / **13.02** / – | **0.50** / 3.27 / – | 121.4 / **80.9** / – |
| idle20k | 0.5 / 0.5 / – | – / – / – | **0.0** / 0.0 / – | 0.18 / **0.11** / – | **0.00** / 0.00 / – | 1.0 / 1.0 / – |
| idle2k | 0.5 / 0.5 / – | – / – / – | **0.0** / 0.0 / – | 0.31 / **0.17** / – | **0.00** / 0.00 / – | 2.5 / **2.0** / – |
| load2k-thermal | 2.0 / 2.0 / – | 16 / **8** / – | 75.0 / **0.0** / – | 47.56 / **18.67** / – | 0.35 / **0.07** / – | 4.5 / **3.0** / – |


| event | app time (ms) | app wait (ms) | frames presented | CPU % |
|---|---|---|---|---|
| load2k | 31.61 / **8.59** / – | 0.55 / **0.03** / – | – / – / – | 0.6 / 0.6 / – |
| tick2k | 21.86 / **13.57** / – | 0.35 / **0.04** / – | – / – / – | 6.0 / **4.0** / – |
| jump2k | 50.61 / **16.54** / – | 0.38 / **0.06** / – | **6** / 3 / – | 7.0 / **5.0** / – |
| load20k | 39.15 / **9.77** / – | 0.34 / **0.09** / – | – / – / – | 2.0 / **1.0** / – |
| tick20k | 11.41 / **8.04** / – | 0.42 / **0.10** / – | – / – / – | 5.8 / **3.0** / – |
| jump20k | 43.29 / **10.13** / – | 0.39 / **0.11** / – | **7** / 1 / – | 7.9 / **4.0** / – |
| idle2k | 0.31 / **0.17** / – | **0.00** / 0.00 / – | – / – / – | 2.5 / **2.0** / – |
| idle20k | 0.18 / **0.11** / – | **0.00** / 0.00 / – | – / – / – | 1.0 / 1.0 / – |

## Reading this

- **Presented fps** is what a user sees. A phase that changes something every frame can show at most the panel's rate.
- **Idle** phases should present nothing; any frames there are wasted battery.
- Valdi runs as native Android views drawn by HWUI; Vieww draws its own surface, on its CPU rasterizer or its GPU path.
- A production Valdi build narrates nothing (its runtime logs are compiled out), so the runner reads its phases from the schedule both apps share — 'app work' is blank for Valdi, its JS-side numbers being unobservable in a build that ships; the compositor and HWUI numbers cover it.
- Flutter's app work is its build on the UI thread plus its raster on the raster thread, from the engine's own frame timings. The two overlap, so a frame can be on time with work above the budget.
- **App wait** is the other half of a frame's wall clock beside app work: what the display made the frame wait (the image acquire and the flight-slot fence). Runs from before the field was logged show a dash there — and their work counts the waits in, so it runs high beside a new run's work + wait.
- Valdi's continuous phases are paced on its platform draw callback (`onNextDraw`), Vieww's on `before_frame`: one change per drawn frame on both sides.
- Configurations run in the order Vieww CPU → Valdi → Flutter (when it is in the run) → Vieww CPU (serial, the A/B leg) → Vieww GPU with a minute's rest between, so heat from one run does not throttle the next; the thermal phase (60 s of live load) shows sustained behaviour. The serial leg draws the same screen with the raster walk pinned to one core (`debug.mw.threads=0`): the same-unit measure of what the row-parallel walk bought.
