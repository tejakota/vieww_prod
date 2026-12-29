# Valdi vs Vieww — Market Watch

run: https://github.com/tejakota/vieww_prod/actions/runs/52579678164 · vieww 6f1a628651 · Firebase Test Lab (free), one run per app

Same screen in both frameworks (identical data generator, tick rule and schedule; each app's tests check its data against the same rows). Cells read **Vieww CPU / Vieww GPU / Valdi**; the clearly best of them (by 5% or more) is bold.

Valdi built as it ships: `--snap_flavor=production -c opt --copt=-DANDROID_WITH_JNI --repo_env=VALDI_PLATFORM_DEPENDENCIES=android --define=client_repo_arm64=true --android_platforms=@snap_platforms//os:android_arm64` at `e90a983749b3` — arm64-v8a, JS engine quickjs, debuggable false (the flags Valdi's CLI uses for `valdi package android --build_config release`).

## Phones (Firebase Test Lab)

### SM-A356U1 · Android 14 · s5e8835 · 5.3 GB · 120.00001 Hz

Runs — vieww-cpu: PASS, vieww-gpu: PASS
- vieww-cpu frame rate: `window#primary reports 120.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 8.33 ms)` · `window#primary asks for 120 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)` · `window#primary frame rate 120 -> 60 Hz on a 120 Hz panel; paced by the window; last 120 frames: 15 missed a vsync at 120 Hz; own work p50 8.75 / p95 10.30 ms against the panel's 8.33 ms` · `window#primary frame rate 60 -> 120 Hz on a 120 Hz panel; paced by the window; last 120 frames: 2 missed a vsync at 60 Hz; own work p50 16.20 / p95 17.19 ms against the panel's 8.33 ms; probing the panel's rate` · `window#primary frame rate 120 -> 60 Hz on a 120 Hz panel; paced by the window; last 120 frames: 122 missed a vsync at 120 Hz; own work p50 16.36 / p95 17.02 ms against the panel's 8.33 ms` · `window#primary frame rate 60 -> 120 Hz on a 120 Hz panel; paced by the window; last 120 frames: 0 missed a vsync at 60 Hz; own work p50 11.71 / p95 13.01 ms against the panel's 8.33 ms; probing the panel's rate` · `window#primary frame rate 120 -> 60 Hz on a 120 Hz panel; paced by the window; last 120 frames: 13 missed a vsync at 120 Hz; own work p50 8.77 / p95 9.58 ms against the panel's 8.33 ms` · `window#primary frame rate 60 -> 120 Hz on a 120 Hz panel; paced by the window; last 120 frames: 0 missed a vsync at 60 Hz; own work p50 10.19 / p95 12.42 ms against the panel's 8.33 ms; probing the panel's rate` · `window#primary frame rate 120 -> 60 Hz on a 120 Hz panel; paced by the window; last 120 frames: 7 missed a vsync at 120 Hz; own work p50 8.40 / p95 8.72 ms against the panel's 8.33 ms` · `window#primary frame rate 60 -> 120 Hz on a 120 Hz panel; paced by the window; last 120 frames: 0 missed a vsync at 60 Hz; own work p50 10.45 / p95 11.35 ms against the panel's 8.33 ms; probing the panel's rate` · `window#primary frame rate 120 -> 60 Hz on a 120 Hz panel; paced by the window; last 120 frames: 270 missed a vsync at 120 Hz; own work p50 26.65 / p95 27.10 ms against the panel's 8.33 ms`
- vieww-gpu frame rate: `window#primary reports 120.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 8.33 ms)` · `window#primary asks for 120 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)`
- vieww-cpu: `blur off (tier medium), fill off (tier medium), raster threads serial (tier medium)`

| | Vieww CPU / Vieww GPU / Valdi |
|---|---|
| cold start, median of 5 (ms) | **278** / 301 / – |
| memory after the run, PSS (MB) | **112.8** / 124.7 / – |
| APK (MB) | 2.9 / 2.9 / 9.2 |

| phase | presented fps | frame gap p95 (ms) | jank % | app work p95 (ms) | app wait p95 (ms) | CPU % |
|---|---|---|---|---|---|---|
| scroll2k | 118.8 / 119.3 / – | 8 / 8 / – | 0.3 / **0.0** / – | 6.53 / 6.76 / – | **0.62** / 5.19 / – | 155.6 / **84.6** / – |
| live2k | 78.7 / **119.4** / – | 17 / **8** / – | 47.0 / **0.0** / – | 12.73 / 12.43 / – | **0.64** / 3.82 / – | 136.8 / **86.4** / – |
| storm2k | 58.6 / **118.6** / – | 17 / **8** / – | 97.4 / **0.0** / – | 17.04 / **13.80** / – | **0.46** / 3.07 / – | 120.7 / **98.4** / – |
| scroll20k | 59.3 / **119.4** / – | 24 / **8** / – | 70.9 / **0.0** / – | 11.16 / **6.43** / – | **1.11** / 5.22 / – | 103.8 / **86.9** / – |
| live20k | 79.4 / **119.3** / – | 17 / **8** / – | 45.2 / **0.0** / – | 12.79 / 12.51 / – | **0.62** / 3.77 / – | 126.2 / **98.7** / – |
| storm20k | 59.0 / **119.0** / – | 24 / **8** / – | 92.8 / **0.0** / – | 16.94 / **13.83** / – | **0.46** / 3.01 / – | 118.8 / **101.7** / – |
| thermal | 78.3 / **119.8** / – | 25 / **8** / – | 34.7 / **0.0** / – | 26.66 / **12.60** / – | **0.52** / 4.00 / – | 118.8 / **97.3** / – |
| idle20k | 0.5 / 0.5 / – | – / – / – | **0.0** / 0.0 / – | 0.12 / **0.10** / – | **0.00** / 0.00 / – | 1.0 / 1.0 / – |
| idle2k | 0.5 / 0.5 / – | – / – / – | **0.0** / 0.0 / – | **0.16** / 0.25 / – | **0.00** / 0.00 / – | 2.0 / 2.0 / – |
| load2k-thermal | **1.5** / 1.0 / – | 16 / **8** / – | 33.3 / **0.0** / – | 36.80 / **14.56** / – | 0.46 / **0.05** / – | 3.0 / **2.5** / – |


| event | app time (ms) | app wait (ms) | frames presented | CPU % |
|---|---|---|---|---|
| load2k | 32.72 / **8.57** / – | 0.59 / **0.03** / – | – / – / – | 0.6 / 0.6 / – |
| tick2k | 16.93 / **10.74** / – | 0.37 / **0.03** / – | – / – / – | 6.0 / **2.9** / – |
| jump2k | 36.84 / **12.48** / – | 0.25 / **0.04** / – | 4 / 4 / – | 4.9 / **3.9** / – |
| load20k | 30.27 / **7.29** / – | 0.26 / **0.06** / – | – / – / – | 1.0 / 1.0 / – |
| tick20k | 8.04 / **6.60** / – | 0.30 / **0.10** / – | – / – / – | 4.0 / **2.0** / – |
| jump20k | 31.34 / **9.64** / – | 0.31 / **0.06** / – | 3 / 3 / – | 5.0 / 5.0 / – |
| idle2k | **0.16** / 0.25 / – | **0.00** / 0.00 / – | – / – / – | 2.0 / 2.0 / – |
| idle20k | 0.12 / **0.10** / – | **0.00** / 0.00 / – | – / – / – | 1.0 / 1.0 / – |

## Reading this

- **Presented fps** is what a user sees. A phase that changes something every frame can show at most the panel's rate.
- **Idle** phases should present nothing; any frames there are wasted battery.
- Valdi runs as native Android views drawn by HWUI; Vieww draws its own surface, on its CPU rasterizer or its GPU path.
- A production Valdi build narrates nothing (its runtime logs are compiled out), so the runner reads its phases from the schedule both apps share — 'app work' is blank for Valdi, its JS-side numbers being unobservable in a build that ships; the compositor and HWUI numbers cover it.
- Flutter's app work is its build on the UI thread plus its raster on the raster thread, from the engine's own frame timings. The two overlap, so a frame can be on time with work above the budget.
- **App wait** is the other half of a frame's wall clock beside app work: what the display made the frame wait (the image acquire and the flight-slot fence). Runs from before the field was logged show a dash there — and their work counts the waits in, so it runs high beside a new run's work + wait.
- Valdi's continuous phases are paced on its platform draw callback (`onNextDraw`), Vieww's on `before_frame`: one change per drawn frame on both sides.
- Configurations run in the order Vieww CPU → Valdi → Flutter (when it is in the run) → Vieww CPU (serial, the A/B leg) → Vieww GPU with a minute's rest between, so heat from one run does not throttle the next; the thermal phase (60 s of live load) shows sustained behaviour. The serial leg draws the same screen with the raster walk pinned to one core (`debug.mw.threads=0`): the same-unit measure of what the row-parallel walk bought.
