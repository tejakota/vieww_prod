# Valdi vs Vieww — Market Watch

bundle · run: https://github.com/tejakota/vieww_prod/actions/runs/52131238696 · 2413b71225 · Firebase Test Lab (free) · phases: scroll, sheet, idle

Same screen in both frameworks (identical data generator, tick rule and schedule; `cargo test -p market-watch` checks the data matches Valdi's). Cells read **Vieww CPU / Vieww GPU / Valdi**; the clearly best of three (by 5% or more) is bold.

## Phones (Firebase Test Lab)

### SM-A047F · snapsearch · Android 14 · Exynos 850 · – · 90.0 Hz

Runs — vieww-cpu: PASS, vieww-gpu: PASS
- vieww-cpu frame rate: `window#primary reports 90.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 11.11 ms)` · `window#primary asks for 90 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)` · `window#primary frame rate 90 -> 60 Hz on a 90 Hz panel; paced by the window; last 90 frames: 16 missed a vsync at 90 Hz; own work p50 6.90 / p95 23.37 ms against the panel's 11.11 ms`
- vieww-gpu frame rate: `window#primary reports 90.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 11.11 ms)` · `window#primary asks for 90 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)`

_Firebase Test Lab (free): Vieww CPU and GPU only. Presented fps and jank come from the app's own frame log, as Test Lab has no compositor counts._
- vieww-cpu: `blur off (tier medium), fill off (tier medium), raster threads serial (tier medium); GPU path renders at 0.75x resolution (default for tier medium); text crisp on; startup: before run 682 ms | app setup 0.3 | event loop started 0.0 | resumed 76.7 | window created 0.1 | present ready 5.0 | accessibility and show 0.0 | tree built 645.2 | window ready 16.3 | until first draw 0.2 | app before-frame hooks 26.1 | first build and layout 508.5 | first raster and present 180.5 = 2140.9 ms from process start`

| | Vieww CPU / Vieww GPU / Valdi |
|---|---|
| cold start (ms) | **2163** / 2977 / – |
| memory after the run, PSS (MB) | 186.0 / **161.7** / – |
| APK (MB) | 159.4 / 159.4 / – |

| phase | presented fps | frame gap p95 (ms) | jank % | app work p95 (ms) | app wait p95 (ms) | CPU % |
|---|---|---|---|---|---|---|
| idle | 0.2 / 0.2 / – | – / – / – | 50.0 / 50.0 / – | 12.65 / **6.32** / – | **0.00** / 0.00 / – | 96.2 / 99.7 / – |
| scroll | 20.6 / 20.6 / – | – / – / – | 87.8 / 85.0 / – | 91.01 / **78.71** / – | 0.55 / **0.18** / – | **176.9** / 187.9 / – |
| sheet | 58.6 / **82.2** / – | – / – / – | 29.8 / **3.4** / – | 24.80 / **9.34** / – | **0.00** / 0.00 / – | 158.7 / 164.7 / – |


| event | app time (ms) | app wait (ms) | frames presented | CPU % |
|---|---|---|---|---|

### SM-A047F · soma · Android 14 · Exynos 850 · – · 90.0 Hz

Runs — vieww-cpu: PASS, vieww-gpu: PASS
- vieww-cpu frame rate: `window#primary reports 90.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 11.11 ms)` · `window#primary asks for 90 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)` · `window#primary frame rate 90 -> 60 Hz on a 90 Hz panel; paced by the window; last 90 frames: 68 missed a vsync at 90 Hz; own work p50 0.57 / p95 211.65 ms against the panel's 11.11 ms`
- vieww-gpu frame rate: `window#primary reports 90.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 11.11 ms)` · `window#primary asks for 90 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)` · `window#primary frame rate 90 -> 60 Hz on a 90 Hz panel; paced by the window; last 90 frames: 38 missed a vsync at 90 Hz; own work p50 0.45 / p95 133.28 ms against the panel's 11.11 ms`

_Firebase Test Lab (free): Vieww CPU and GPU only. Presented fps and jank come from the app's own frame log, as Test Lab has no compositor counts._
- vieww-cpu: `blur off (tier medium), fill off (tier medium), raster threads serial (tier medium); GPU path renders at 0.75x resolution (default for tier medium); text crisp on; startup: before run 339 ms | app setup 0.3 | event loop started 0.0 | resumed 48.9 | window created 0.1 | present ready 2.1 | accessibility and show 0.0 | tree built 259.7 | window ready 2.0 | until first draw 0.2 | app before-frame hooks 18.5 | first build and layout 206.9 | first raster and present 125.4 = 1002.7 ms from process start`

| | Vieww CPU / Vieww GPU / Valdi |
|---|---|
| cold start (ms) | 1008 / **943** / – |
| memory after the run, PSS (MB) | 116.1 / **98.9** / – |
| APK (MB) | 159.4 / 159.4 / – |

| phase | presented fps | frame gap p95 (ms) | jank % | app work p95 (ms) | app wait p95 (ms) | CPU % |
|---|---|---|---|---|---|---|
| idle | **3.9** / 3.6 / – | – / – / – | 95.0 / 94.4 / – | 142.04 / **0.46** / – | 0.36 / **0.00** / – | 12.1 / **0.8** / – |
| scroll | 29.6 / **35.9** / – | – / – / – | 17.2 / **15.1** / – | 162.47 / **136.20** / – | 0.36 / **0.13** / – | 77.0 / **69.9** / – |
| sheet | 5.7 / **12.5** / – | – / – / – | 95.7 / **72.0** / – | 220.82 / **145.72** / – | 0.42 / **0.13** / – | 102.0 / 97.6 / – |


| event | app time (ms) | app wait (ms) | frames presented | CPU % |
|---|---|---|---|---|

### SM-A047F · three · Android 14 · Exynos 850 · – · 90.0 Hz

Runs — vieww-cpu: PASS, vieww-gpu: PASS
- vieww-cpu frame rate: `window#primary reports 90.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 11.11 ms)` · `window#primary asks for 90 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)` · `window#primary frame rate 90 -> 60 Hz on a 90 Hz panel; paced by the window; last 90 frames: 90 missed a vsync at 90 Hz; own work p50 20.97 / p95 24.42 ms against the panel's 11.11 ms`
- vieww-gpu frame rate: `window#primary reports 90.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 11.11 ms)` · `window#primary asks for 90 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)` · `window#primary frame rate 90 -> 60 Hz on a 90 Hz panel; paced by the window; last 90 frames: 90 missed a vsync at 90 Hz; own work p50 12.99 / p95 13.61 ms against the panel's 11.11 ms` · `window#primary frame rate 60 -> 90 Hz on a 90 Hz panel; paced by the window; last 90 frames: 79 missed a vsync at 60 Hz; own work p50 13.00 / p95 13.85 ms against the panel's 11.11 ms; probing the panel's rate`

_Firebase Test Lab (free): Vieww CPU and GPU only. Presented fps and jank come from the app's own frame log, as Test Lab has no compositor counts._
- vieww-cpu: `blur off (tier medium), fill off (tier medium), raster threads serial (tier medium); GPU path renders at 0.75x resolution (default for tier medium); text crisp on; startup: before run 301 ms | app setup 0.8 | event loop started 0.1 | resumed 54.4 | window created 0.1 | present ready 2.0 | accessibility and show 0.0 | tree built 404.6 | window ready 320.1 | until first draw 0.1 | app before-frame hooks 47.8 | first build and layout 33.0 | first raster and present 71.0 = 1235.0 ms from process start`

| | Vieww CPU / Vieww GPU / Valdi |
|---|---|
| cold start (ms) | 1240 / **941** / – |
| memory after the run, PSS (MB) | 86.0 / **63.3** / – |
| APK (MB) | 159.4 / 159.4 / – |

| phase | presented fps | frame gap p95 (ms) | jank % | app work p95 (ms) | app wait p95 (ms) | CPU % |
|---|---|---|---|---|---|---|
| idle | 21.7 / **33.3** / – | – / – / – | 99.6 / 99.7 / – | 24.42 / **5.16** / – | 0.47 / **0.24** / – | **144.6** / 182.7 / – |
| scroll | 18.9 / **26.4** / – | – / – / – | 99.2 / 98.4 / – | 29.16 / **5.86** / – | 0.55 / **0.25** / – | **162.4** / 183.0 / – |
| sheet | 22.2 / **33.4** / – | – / – / – | 98.9 / 99.3 / – | 30.28 / **4.99** / – | 0.48 / **0.21** / – | **152.9** / 182.3 / – |


| event | app time (ms) | app wait (ms) | frames presented | CPU % |
|---|---|---|---|---|

### SM-A047F · twin · Android 14 · Exynos 850 · – · 90.0 Hz

Runs — vieww-cpu: PASS, vieww-gpu: PASS
- vieww-cpu frame rate: `window#primary reports 90.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 11.11 ms)` · `window#primary asks for 90 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)`
- vieww-gpu frame rate: `window#primary reports 90.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 11.11 ms)` · `window#primary asks for 90 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)`

_Firebase Test Lab (free): Vieww CPU and GPU only. Presented fps and jank come from the app's own frame log, as Test Lab has no compositor counts._
- vieww-cpu: `blur off (tier medium), fill off (tier medium), raster threads serial (tier medium); GPU path renders at 0.75x resolution (default for tier medium); text crisp on; startup: before run 274 ms | app setup 0.2 | event loop started 0.0 | resumed 54.5 | window created 0.1 | present ready 1.2 | accessibility and show 0.0 | tree built 31.3 | window ready 33.0 | until first draw 0.2 | app before-frame hooks 44.6 | first build and layout 38.4 | first raster and present 78.5 = 555.8 ms from process start`

| | Vieww CPU / Vieww GPU / Valdi |
|---|---|
| cold start (ms) | **561** / 599 / – |
| memory after the run, PSS (MB) | 54.0 / **45.9** / – |
| APK (MB) | 159.4 / 159.4 / – |

| phase | presented fps | frame gap p95 (ms) | jank % | app work p95 (ms) | app wait p95 (ms) | CPU % |
|---|---|---|---|---|---|---|
| idle | 88.4 / 89.7 / – | – / – / – | **0.0** / 0.0 / – | 0.49 / **0.35** / – | **0.00** / 0.00 / – | 9.0 / 8.9 / – |
| scroll | 86.7 / 88.3 / – | – / – / – | **1.4** / 4.6 / – | **10.05** / 16.24 / – | 5.77 / **0.27** / – | 79.5 / **53.7** / – |
| sheet | 89.5 / 91.4 / – | – / – / – | **0.0** / 1.1 / – | **6.23** / 10.82 / – | 0.51 / **0.16** / – | 21.9 / **18.0** / – |


| event | app time (ms) | app wait (ms) | frames presented | CPU % |
|---|---|---|---|---|

### SM-A047F · upxcale · Android 14 · Exynos 850 · – · 90.0 Hz

Runs — vieww-cpu: PASS, vieww-gpu: PASS
- vieww-cpu frame rate: `window#primary reports 90.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 11.11 ms)` · `window#primary asks for 90 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)` · `window#primary frame rate 90 -> 60 Hz on a 90 Hz panel; paced by the window; last 90 frames: 56 missed a vsync at 90 Hz; own work p50 19.93 / p95 28.54 ms against the panel's 11.11 ms` · `window#primary frame rate 60 -> 90 Hz on a 90 Hz panel; paced by the window; last 90 frames: 29 missed a vsync at 60 Hz; own work p50 0.47 / p95 0.69 ms against the panel's 11.11 ms; probing the panel's rate`
- vieww-gpu frame rate: `window#primary reports 90.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 11.11 ms)` · `window#primary asks for 90 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)` · `window#primary frame rate 90 -> 60 Hz on a 90 Hz panel; paced by the window; last 90 frames: 51 missed a vsync at 90 Hz; own work p50 17.00 / p95 57.57 ms against the panel's 11.11 ms`

_Firebase Test Lab (free): Vieww CPU and GPU only. Presented fps and jank come from the app's own frame log, as Test Lab has no compositor counts._
- vieww-cpu: `blur off (tier medium), fill off (tier medium), raster threads serial (tier medium); GPU path renders at 0.75x resolution (default for tier medium); text crisp on; startup: before run 299 ms | app setup 0.3 | event loop started 0.0 | resumed 54.5 | window created 0.1 | present ready 1.3 | accessibility and show 0.0 | tree built 204.3 | window ready 1.7 | until first draw 0.1 | app before-frame hooks 16.9 | first build and layout 17.8 | first raster and present 140.0 = 735.8 ms from process start`

| | Vieww CPU / Vieww GPU / Valdi |
|---|---|
| cold start (ms) | 744 / 754 / – |
| memory after the run, PSS (MB) | 153.9 / **75.5** / – |
| APK (MB) | 159.4 / 159.4 / – |

| phase | presented fps | frame gap p95 (ms) | jank % | app work p95 (ms) | app wait p95 (ms) | CPU % |
|---|---|---|---|---|---|---|
| idle | **4.1** / 3.8 / – | – / – / – | 97.7 / 97.4 / – | 0.67 / **0.42** / – | **0.00** / 0.00 / – | 0.7 / **0.5** / – |
| scroll | 45.2 / 45.7 / – | – / – / – | 64.6 / **55.9** / – | **32.98** / 58.40 / – | 1.00 / **0.21** / – | 108.8 / **88.7** / – |
| sheet | 37.0 / **48.0** / – | – / – / – | 53.4 / 56.2 / – | **1.70** / 44.95 / – | **0.00** / 0.13 / – | 45.8 / **22.5** / – |


| event | app time (ms) | app wait (ms) | frames presented | CPU % |
|---|---|---|---|---|

### SM-A047F · vavlt · Android 14 · Exynos 850 · – · 90.0 Hz

Runs — vieww-cpu: PASS, vieww-gpu: PASS
- vieww-cpu frame rate: `window#primary reports 90.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 11.11 ms)` · `window#primary asks for 90 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)` · `window#primary frame rate 90 -> 60 Hz on a 90 Hz panel; paced by the window; last 90 frames: 6 missed a vsync at 90 Hz; own work p50 0.40 / p95 70.89 ms against the panel's 11.11 ms`
- vieww-gpu frame rate: `window#primary reports 90.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 11.11 ms)` · `window#primary asks for 90 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)`

_Firebase Test Lab (free): Vieww CPU and GPU only. Presented fps and jank come from the app's own frame log, as Test Lab has no compositor counts._
- vieww-cpu: `blur off (tier medium), fill off (tier medium), raster threads serial (tier medium); GPU path renders at 0.75x resolution (default for tier medium); text crisp on; startup: before run 271 ms | app setup 0.2 | event loop started 0.0 | resumed 52.7 | window created 0.1 | present ready 1.3 | accessibility and show 0.0 | tree built 19.7 | window ready 30.5 | until first draw 0.2 | app before-frame hooks 53.7 | first build and layout 59.9 | first raster and present 157.7 = 646.7 ms from process start`

| | Vieww CPU / Vieww GPU / Valdi |
|---|---|
| cold start (ms) | 651 / **602** / – |
| memory after the run, PSS (MB) | 100.6 / **58.3** / – |
| APK (MB) | 159.4 / 159.4 / – |

| phase | presented fps | frame gap p95 (ms) | jank % | app work p95 (ms) | app wait p95 (ms) | CPU % |
|---|---|---|---|---|---|---|
| idle | 0.2 / 0.2 / – | – / – / – | 50.0 / 50.0 / – | 0.55 / **0.21** / – | **0.00** / 0.00 / – | 0.1 / 0.1 / – |
| scroll | 72.4 / **85.3** / – | – / – / – | 6.8 / **3.8** / – | 34.89 / **14.25** / – | 0.35 / **0.12** / – | 37.0 / **20.0** / – |
| sheet | 57.4 / **80.4** / – | – / – / – | 21.3 / **5.3** / – | **1.37** / 17.95 / – | **0.00** / 0.14 / – | 34.7 / **26.3** / – |


| event | app time (ms) | app wait (ms) | frames presented | CPU % |
|---|---|---|---|---|

### Across phones · median presented fps

| phase | SM-A047F · snapsearch | SM-A047F · soma | SM-A047F · three | SM-A047F · twin | SM-A047F · upxcale | SM-A047F · vavlt |
|---|---|---|---|---|---|---|
| scroll2k | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – |
| live2k | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – |
| storm2k | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – |
| scroll20k | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – |
| live20k | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – |
| storm20k | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – |
| thermal | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – |

## Reading this

- **Presented fps** is what a user sees. A phase that changes something every frame can show at most the panel's rate.
- **Idle** phases should present nothing; any frames there are wasted battery.
- Valdi runs as native Android views drawn by HWUI; Vieww draws its own surface, on its CPU rasterizer or its GPU path.
- A production Valdi build narrates nothing (its runtime logs are compiled out), so the runner reads its phases from the schedule both apps share — 'app work' is blank for Valdi, its JS-side numbers being unobservable in a build that ships; the compositor and HWUI numbers cover it.
- **App wait** is the other half of a frame's wall clock beside app work: what the display made the frame wait (the image acquire and the flight-slot fence). Runs from before the field was logged show a dash there — and their work counts the waits in, so it runs high beside a new run's work + wait.
- Valdi's continuous phases are paced on its platform draw callback (`onNextDraw`), Vieww's on `before_frame`: one change per drawn frame on both sides.
- Configurations run in the order Vieww CPU → Valdi → Vieww CPU (serial, the A/B leg) → Vieww GPU with a minute's rest between, so heat from one run does not throttle the next; the thermal phase (60 s of live load) shows sustained behaviour. The serial leg draws the same screen with the raster walk pinned to one core (`debug.mw.threads=0`): the same-unit measure of what the row-parallel walk bought.
