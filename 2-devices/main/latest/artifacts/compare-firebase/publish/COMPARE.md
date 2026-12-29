# Valdi vs Flutter vs Vieww — Market Watch

run: https://github.com/tejakota/vieww_prod/actions/runs/52465165295 · vieww 8eadce9873 · Firebase Test Lab (free), one run per app

Same screen in all three frameworks (identical data generator, tick rule and schedule; each app's tests check its data against the same rows). Cells read **Vieww CPU / Vieww GPU / Valdi / Flutter**; the clearly best of them (by 5% or more) is bold.

Valdi built as it ships: `--snap_flavor=production -c opt --copt=-DANDROID_WITH_JNI --repo_env=VALDI_PLATFORM_DEPENDENCIES=android --define=client_repo_arm64=true --android_platforms=@snap_platforms//os:android_arm64` at `e90a983749b3` — arm64-v8a, JS engine quickjs, debuggable false (the flags Valdi's CLI uses for `valdi package android --build_config release`).

Flutter 3.50.4 built as it ships: `flutter build apk --release --target-platform android-arm64` — arm64-v8a, debuggable false.

## The target

Vieww (its GPU path) against the better of Valdi and Flutter on the same phone. Level is within 5%.

Ahead on 3, level on 5, behind on 8 of 16 measures.

| phone | measure | Vieww now | target | set by |
|---|---|---|---|---|
| SM-A356U1 | scroll2k, fps | 88.7 | 118.9 | Valdi |
| SM-A356U1 | live2k, fps | 83.3 | 119.4 | Valdi |
| SM-A356U1 | storm2k, CPU % | 108.0 | 98.9 | Flutter |
| SM-A356U1 | scroll20k, fps | 87.3 | 119.3 | Flutter |
| SM-A356U1 | live20k, fps | 78.8 | 119.3 | Flutter |
| SM-A356U1 | storm20k, CPU % | 105.2 | 97.1 | Flutter |
| SM-A356U1 | thermal, fps | 94.1 | 119.9 | Flutter |
| SM-A356U1 | memory, MB | 221.7 | 134.0 | Flutter |

## Phones (Firebase Test Lab)

### SM-A356U1 · Android 14 · s5e8835 · 5.3 GB · 120.00001 Hz

Runs — vieww-cpu: PASS, vieww-gpu: PASS, valdi: PASS, flutter: PASS
- vieww-cpu frame rate: `window#primary reports 120.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 8.33 ms)` · `window#primary asks for 120 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)` · `window#primary frame rate 120 -> 60 Hz on a 120 Hz panel; paced by the window; last 120 frames: 120 missed a vsync at 120 Hz; own work p50 19.27 / p95 21.66 ms against the panel's 8.33 ms` · `window#primary frame rate 60 -> 120 Hz on a 120 Hz panel; paced by the window; last 120 frames: 1 missed a vsync at 60 Hz; own work p50 7.37 / p95 10.25 ms against the panel's 8.33 ms; probing the panel's rate` · `window#primary frame rate 120 -> 60 Hz on a 120 Hz panel; paced by the window; last 120 frames: 120 missed a vsync at 120 Hz; own work p50 19.71 / p95 22.25 ms against the panel's 8.33 ms` · `window#primary frame rate 60 -> 120 Hz on a 120 Hz panel; paced by the window; last 120 frames: 0 missed a vsync at 60 Hz; own work p50 11.00 / p95 12.57 ms against the panel's 8.33 ms; probing the panel's rate`
- vieww-gpu frame rate: `window#primary reports 120.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 8.33 ms)` · `window#primary asks for 120 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)` · `window#primary frame rate 120 -> 60 Hz on a 120 Hz panel; paced by the window; last 120 frames: 8 missed a vsync at 120 Hz; own work p50 10.44 / p95 12.52 ms against the panel's 8.33 ms` · `window#primary frame rate 60 -> 120 Hz on a 120 Hz panel; paced by the window; last 120 frames: 0 missed a vsync at 60 Hz; own work p50 13.91 / p95 20.89 ms against the panel's 8.33 ms; probing the panel's rate` · `window#primary frame rate 120 -> 60 Hz on a 120 Hz panel; paced by the window; last 120 frames: 26 missed a vsync at 120 Hz; own work p50 11.28 / p95 15.27 ms against the panel's 8.33 ms` · `window#primary frame rate 60 -> 120 Hz on a 120 Hz panel; paced by the window; last 120 frames: 2 missed a vsync at 60 Hz; own work p50 13.58 / p95 21.53 ms against the panel's 8.33 ms; probing the panel's rate` · `window#primary frame rate 120 -> 60 Hz on a 120 Hz panel; paced by the window; last 120 frames: 12 missed a vsync at 120 Hz; own work p50 10.22 / p95 12.57 ms against the panel's 8.33 ms` · `window#primary frame rate 60 -> 120 Hz on a 120 Hz panel; paced by the window; last 120 frames: 2 missed a vsync at 60 Hz; own work p50 13.44 / p95 19.12 ms against the panel's 8.33 ms; probing the panel's rate` · `window#primary frame rate 120 -> 60 Hz on a 120 Hz panel; paced by the window; last 120 frames: 10 missed a vsync at 120 Hz; own work p50 10.05 / p95 12.78 ms against the panel's 8.33 ms` · `window#primary frame rate 60 -> 120 Hz on a 120 Hz panel; paced by the window; last 120 frames: 0 missed a vsync at 60 Hz; own work p50 13.66 / p95 20.15 ms against the panel's 8.33 ms; probing the panel's rate`
- vieww-cpu: `blur off (tier medium), fill off (tier medium), raster threads serial (tier medium)`

| | Vieww CPU / Vieww GPU / Valdi / Flutter |
|---|---|
| cold start, median of 5 (ms) | **256** / 287 / 397 / 426 |
| memory after the run, PSS (MB) | **113.3** / 221.7 / 155.3 / 134.0 |
| APK (MB) | 2.8 / 2.8 / 9.2 / 13.5 |

| phase | presented fps | frame gap p95 (ms) | jank % | app work p95 (ms) | app wait p95 (ms) | CPU % |
|---|---|---|---|---|---|---|
| scroll2k | 118.5 / 88.7 / 118.9 / 118.9 | 8 / 16 / 8 / 8 | 0.3 / 31.4 / 0.2 / **0.1** | 6.14 / 13.82 / – / **4.97** | 1.85 / **0.82** / – / – | 133.0 / **74.6** / 95.5 / 81.7 |
| live2k | 84.7 / 83.3 / 119.4 / 119.3 | 16 / 17 / 8 / 8 | 39.3 / 37.1 / 0.1 / **0.0** | 11.83 / 15.91 / – / **5.82** | 0.42 / **0.17** / – / – | 135.2 / **84.1** / 129.2 / 91.8 |
| storm2k | 48.2 / 118.4 / 59.2 / 118.5 | 25 / 8 / 16 / 8 | 100.0 / **0.0** / 99.2 / 0.1 | 21.83 / 11.05 / – / **6.35** | **0.40** / 1.27 / – / – | 109.8 / 108.0 / 100.5 / 98.9 |
| scroll20k | 104.7 / 87.3 / 89.6 / **119.3** | 16 / 16 / 8 / 8 | 11.5 / 34.0 / 0.3 / **0.0** | 7.75 / 14.45 / – / **4.99** | 1.71 / **0.21** / – / – | 122.9 / 75.9 / 76.8 / 81.4 |
| live20k | 83.0 / 78.8 / 45.5 / **119.3** | 16 / 24 / 86 / **8** | 42.5 / 43.4 / 17.5 / **0.0** | 11.99 / 16.19 / – / **5.21** | 0.42 / **0.18** / – / – | 133.8 / 83.0 / 112.4 / 82.3 |
| storm20k | 47.4 / 118.4 / 13.1 / 118.9 | 25 / 8 / 102 / 8 | 100.0 / 0.4 / 79.0 / **0.0** | 22.37 / 11.10 / – / **6.39** | **0.41** / 1.22 / – / – | 109.3 / 105.2 / 104.1 / **97.1** |
| thermal | 73.5 / 94.1 / 115.0 / 119.9 | 33 / 16 / 8 / 8 | 47.8 / 24.8 / 0.2 / **0.0** | 32.30 / 13.07 / – / **5.12** | 0.42 / **0.15** / – / – | 128.5 / 79.6 / 125.1 / 79.4 |
| idle20k | 0.5 / 0.5 / – / – | – / – / – / – | **0.0** / 0.0 / – / – | 0.16 / 0.10 / – / **0.00** | **0.00** / 0.00 / – / – | 1.5 / 1.0 / **0.5** / 1.0 |
| idle2k | 0.5 / 0.5 / – / – | – / – / – / – | **0.0** / 0.0 / – / – | 0.16 / 0.11 / – / **0.00** | **0.00** / 0.00 / – / – | 3.0 / 2.0 / **1.0** / 2.0 |
| load2k-thermal | 1.5 / 2.0 / **9.5** / 0.5 | 8 / 8 / 102 / 8 | **0.0** / 0.0 / 100.0 / 0.0 | 43.65 / 16.54 / – / **10.84** | 0.43 / **0.09** / – / – | 3.5 / 2.0 / 103.7 / **1.5** |


| event | app time (ms) | app wait (ms) | frames presented | CPU % |
|---|---|---|---|---|
| load2k | 31.87 / **1.69** / – / 25.32 | 0.53 / **0.03** / – / – | – / – / – / – | **0.3** / 0.6 / 0.5 / 2.9 |
| tick2k | 20.89 / 18.76 / – / **14.29** | 0.34 / **0.07** / – / – | – / – / – / – | 5.0 / 4.0 / **2.1** / 4.0 |
| jump2k | 46.18 / **18.46** / – / 25.60 | 0.31 / **0.07** / – / – | **8** / 3 / – / 4 | 8.7 / 5.9 / **1.0** / 4.9 |
| load20k | 36.58 / **10.38** / – / 19.53 | 0.32 / **0.11** / – / – | – / – / – / – | 1.5 / **1.0** / 100.0 / 6.8 |
| tick20k | 10.79 / **8.07** / – / 10.13 | 0.38 / **0.10** / – / – | – / – / – / – | 5.0 / 3.0 / **0.0** / 3.0 |
| jump20k | 38.70 / **13.74** / – / 20.84 | 0.37 / **0.09** / – / – | 3 / 3 / – / – | 5.0 / 5.0 / 9.2 / **3.0** |
| idle2k | 0.16 / 0.11 / – / **0.00** | **0.00** / 0.00 / – / – | – / – / – / – | 3.0 / 2.0 / **1.0** / 2.0 |
| idle20k | 0.16 / 0.10 / – / **0.00** | **0.00** / 0.00 / – / – | – / – / – / – | 1.5 / 1.0 / **0.5** / 1.0 |

## Reading this

- **Presented fps** is what a user sees. A phase that changes something every frame can show at most the panel's rate.
- **Idle** phases should present nothing; any frames there are wasted battery.
- Valdi runs as native Android views drawn by HWUI; Vieww draws its own surface, on its CPU rasterizer or its GPU path.
- A production Valdi build narrates nothing (its runtime logs are compiled out), so the runner reads its phases from the schedule both apps share — 'app work' is blank for Valdi, its JS-side numbers being unobservable in a build that ships; the compositor and HWUI numbers cover it.
- Flutter's app work is its build on the UI thread plus its raster on the raster thread, from the engine's own frame timings. The two overlap, so a frame can be on time with work above the budget.
- **App wait** is the other half of a frame's wall clock beside app work: what the display made the frame wait (the image acquire and the flight-slot fence). Runs from before the field was logged show a dash there — and their work counts the waits in, so it runs high beside a new run's work + wait.
- Valdi's continuous phases are paced on its platform draw callback (`onNextDraw`), Vieww's on `before_frame`: one change per drawn frame on both sides.
- Configurations run in the order Vieww CPU → Valdi → Flutter (when it is in the run) → Vieww CPU (serial, the A/B leg) → Vieww GPU with a minute's rest between, so heat from one run does not throttle the next; the thermal phase (60 s of live load) shows sustained behaviour. The serial leg draws the same screen with the raster walk pinned to one core (`debug.mw.threads=0`): the same-unit measure of what the row-parallel walk bought.
