# Valdi vs Vieww — Market Watch

bundle · run: https://github.com/tejakota/vieww_prod/actions/runs/53169541356 · ae73330c0a · Firebase Test Lab (free) · phases: scroll, sheet, idle

Same screen in both frameworks (identical data generator, tick rule and schedule; each app's tests check its data against the same rows). Cells read **Vieww CPU / Vieww GPU / Valdi**; the clearly best of them (by 5% or more) is bold.

## Phones (Firebase Test Lab)

### SM-S918U1 · snapsearch · Android 14 · SM8550 · – · 120.0 Hz

Runs — vieww-cpu: PASS, vieww-gpu: PASS
- vieww-cpu frame rate: `window#primary reports 120.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 8.33 ms)` · `window#primary asks for 120 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)` · `window#primary frame rate 120 -> 60 Hz on a 120 Hz panel; paced by the window; last 120 frames: 21 missed a vsync at 120 Hz; own work p50 7.42 / p95 37.08 ms against the panel's 8.33 ms`
- vieww-gpu frame rate: `window#primary reports 120.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 8.33 ms)` · `window#primary asks for 120 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)`

_Firebase Test Lab (free): Vieww CPU and GPU only. Presented fps and jank come from each app's own frame log, as Test Lab has no compositor counts._
- vieww-cpu: `blur off (tier medium), fill off (tier medium), raster threads serial (tier medium); GPU path at full resolution; text crisp on; startup: before run 230 ms | app setup 0.1 | event loop started 0.0 | resumed 17.9 | window created 0.0 | present ready 0.5 | accessibility and show 0.0 | tree built 29.0 | window ready 3.7 | until first draw 0.1 | app before-frame hooks 15.5 | first build and layout 2.4 | first raster and present 72.6 = 371.9 ms from process start`

| | Vieww CPU / Vieww GPU / Valdi |
|---|---|
| cold start (ms) | 376 / 368 / – |
| memory after the run, PSS (MB) | 444.3 / **313.6** / – |
| APK (MB) | 161.6 / 161.6 / – |

| phase | presented fps | frame gap p95 (ms) | jank % | app work p95 (ms) | app wait p95 (ms) | CPU % |
|---|---|---|---|---|---|---|
| idle | 0.2 / 0.2 / – | – / – / – | 50.0 / 50.0 / – | **1.22** / 1.61 / – | **0.00** / 0.00 / – | 0.1 / 0.1 / – |
| scroll | 64.9 / **118.0** / – | – / – / – | 66.7 / **0.2** / – | 38.29 / **8.49** / – | **0.56** / 6.52 / – | 169.8 / **88.1** / – |
| sheet | 58.0 / **120.2** / – | – / – / – | 99.1 / **0.0** / – | 23.89 / **8.02** / – | 0.23 / **0.10** / – | **22.7** / 29.9 / – |


| event | app time (ms) | app wait (ms) | frames presented | CPU % |
|---|---|---|---|---|

### SM-S918U1 · soma · Android 14 · SM8550 · – · 120.0 Hz

Runs — vieww-cpu: PASS, vieww-gpu: PASS
- vieww-cpu frame rate: `window#primary reports 120.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 8.33 ms)` · `window#primary asks for 120 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)` · `window#primary frame rate 120 -> 60 Hz on a 120 Hz panel; paced by the window; last 120 frames: 28 missed a vsync at 120 Hz; own work p50 9.78 / p95 12.19 ms against the panel's 8.33 ms`
- vieww-gpu frame rate: `window#primary reports 120.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 8.33 ms)` · `window#primary asks for 120 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)`

_Firebase Test Lab (free): Vieww CPU and GPU only. Presented fps and jank come from each app's own frame log, as Test Lab has no compositor counts._
- vieww-cpu: `blur off (tier medium), fill off (tier medium), raster threads serial (tier medium); GPU path at full resolution; text crisp on; startup: before run 108 ms | app setup 0.1 | event loop started 0.0 | resumed 16.3 | window created 0.0 | present ready 0.4 | accessibility and show 0.0 | tree built 43.0 | window ready 0.6 | until first draw 0.1 | app before-frame hooks 7.2 | first build and layout 11.6 | first raster and present 39.4 = 226.3 ms from process start`

| | Vieww CPU / Vieww GPU / Valdi |
|---|---|
| cold start (ms) | 228 / 225 / – |
| memory after the run, PSS (MB) | 185.2 / **162.2** / – |
| APK (MB) | 161.6 / 161.6 / – |

| phase | presented fps | frame gap p95 (ms) | jank % | app work p95 (ms) | app wait p95 (ms) | CPU % |
|---|---|---|---|---|---|---|
| idle | **4.3** / 0.2 / – | – / – / – | 93.2 / **50.0** / – | 15.20 / **0.16** / – | 0.41 / **0.00** / – | 7.8 / **0.0** / – |
| scroll | 116.7 / 121.4 / – | – / – / – | 1.0 / **0.1** / – | 0.91 / 0.90 / – | **0.00** / 0.00 / – | 38.7 / **34.8** / – |
| sheet | 81.2 / **120.8** / – | – / – / – | 18.2 / **0.6** / – | 32.16 / **7.65** / – | **0.23** / 3.36 / – | 91.9 / **52.8** / – |


| event | app time (ms) | app wait (ms) | frames presented | CPU % |
|---|---|---|---|---|

### SM-S918U1 · three · Android 14 · SM8550 · – · 120.0 Hz

Runs — vieww-cpu: PASS, vieww-gpu: PASS
- vieww-cpu frame rate: `window#primary reports 120.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 8.33 ms)` · `window#primary asks for 120 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)` · `window#primary frame rate 120 -> 60 Hz on a 120 Hz panel; paced by the window; last 120 frames: 21 missed a vsync at 120 Hz; own work p50 3.91 / p95 7.42 ms against the panel's 8.33 ms` · `window#primary frame rate 60 -> 120 Hz on a 120 Hz panel; paced by the window; last 120 frames: 0 missed a vsync at 60 Hz; own work p50 8.45 / p95 10.56 ms against the panel's 8.33 ms; probing the panel's rate`
- vieww-gpu frame rate: `window#primary reports 120.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 8.33 ms)` · `window#primary asks for 120 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)`

_Firebase Test Lab (free): Vieww CPU and GPU only. Presented fps and jank come from each app's own frame log, as Test Lab has no compositor counts._
- vieww-cpu: `blur off (tier medium), fill off (tier medium), raster threads serial (tier medium); GPU path at full resolution; text crisp on; startup: before run 97 ms | app setup 0.1 | event loop started 0.0 | resumed 16.0 | window created 0.0 | present ready 0.4 | accessibility and show 0.0 | tree built 91.2 | window ready 66.0 | until first draw 0.1 | app before-frame hooks 10.2 | first build and layout 5.7 | first raster and present 28.1 = 314.8 ms from process start`

| | Vieww CPU / Vieww GPU / Valdi |
|---|---|
| cold start (ms) | 316 / **279** / – |
| memory after the run, PSS (MB) | 126.0 / **85.7** / – |
| APK (MB) | 161.6 / 161.6 / – |

| phase | presented fps | frame gap p95 (ms) | jank % | app work p95 (ms) | app wait p95 (ms) | CPU % |
|---|---|---|---|---|---|---|
| idle | 109.8 / **120.0** / – | – / – / – | 0.3 / **0.0** / – | 7.31 / **1.00** / – | **0.31** / 5.63 / – | 149.3 / **128.5** / – |
| scroll | 83.3 / **119.6** / – | – / – / – | 43.9 / **0.7** / – | 9.55 / **1.09** / – | **0.50** / 4.95 / – | 151.6 / 146.3 / – |
| sheet | 68.4 / **120.1** / – | – / – / – | 73.6 / **0.0** / – | 10.38 / **1.03** / – | **0.48** / 5.28 / – | **113.9** / 129.1 / – |


| event | app time (ms) | app wait (ms) | frames presented | CPU % |
|---|---|---|---|---|

### SM-S918U1 · travelnn · Android 14 · SM8550 · – · 120.0 Hz

Runs — vieww-cpu: PASS, vieww-gpu: PASS
- vieww-cpu frame rate: `window#primary reports 120.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 8.33 ms)` · `window#primary asks for 120 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)`
- vieww-gpu frame rate: `window#primary reports 120.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 8.33 ms)` · `window#primary asks for 120 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)`

_Firebase Test Lab (free): Vieww CPU and GPU only. Presented fps and jank come from each app's own frame log, as Test Lab has no compositor counts._
- vieww-cpu: `blur off (tier medium), fill off (tier medium), raster threads serial (tier medium); GPU path at full resolution; text crisp on; startup: before run 97 ms | app setup 0.1 | event loop started 0.0 | resumed 14.2 | window created 0.0 | present ready 0.4 | accessibility and show 0.0 | tree built 10.5 | window ready 0.9 | until first draw 0.0 | app before-frame hooks 6.7 | first build and layout 11.9 | first raster and present 42.8 = 184.5 ms from process start`

| | Vieww CPU / Vieww GPU / Valdi |
|---|---|
| cold start (ms) | 186 / 192 / – |
| memory after the run, PSS (MB) | 134.7 / **71.8** / – |
| APK (MB) | 161.6 / 161.6 / – |

| phase | presented fps | frame gap p95 (ms) | jank % | app work p95 (ms) | app wait p95 (ms) | CPU % |
|---|---|---|---|---|---|---|
| idle | 0.2 / 0.2 / – | – / – / – | 50.0 / 50.0 / – | 0.21 / **0.20** / – | **0.00** / 0.00 / – | 0.1 / 0.1 / – |
| scroll | 116.9 / 119.8 / – | – / – / – | 2.2 / **0.0** / – | 7.19 / 7.20 / – | **0.81** / 8.16 / – | 74.7 / **34.4** / – |
| sheet | 118.6 / 119.5 / – | – / – / – | 0.4 / 0.4 / – | 0.55 / **0.09** / – | **0.00** / 0.00 / – | 8.8 / **4.3** / – |


| event | app time (ms) | app wait (ms) | frames presented | CPU % |
|---|---|---|---|---|

### SM-S918U1 · twin · Android 14 · SM8550 · – · 120.0 Hz

Runs — vieww-cpu: PASS, vieww-gpu: PASS
- vieww-cpu frame rate: `window#primary reports 120.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 8.33 ms)` · `window#primary asks for 120 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)`
- vieww-gpu frame rate: `window#primary reports 120.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 8.33 ms)` · `window#primary asks for 120 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)`

_Firebase Test Lab (free): Vieww CPU and GPU only. Presented fps and jank come from each app's own frame log, as Test Lab has no compositor counts._
- vieww-cpu: `blur off (tier medium), fill off (tier medium), raster threads serial (tier medium); GPU path at full resolution; text crisp on; startup: before run 97 ms | app setup 0.1 | event loop started 0.0 | resumed 15.4 | window created 0.0 | present ready 0.4 | accessibility and show 0.0 | tree built 10.5 | window ready 0.7 | until first draw 0.0 | app before-frame hooks 7.5 | first build and layout 14.3 | first raster and present 33.3 = 179.5 ms from process start`

| | Vieww CPU / Vieww GPU / Valdi |
|---|---|
| cold start (ms) | **181** / 231 / – |
| memory after the run, PSS (MB) | 89.6 / **78.5** / – |
| APK (MB) | 161.6 / 161.6 / – |

| phase | presented fps | frame gap p95 (ms) | jank % | app work p95 (ms) | app wait p95 (ms) | CPU % |
|---|---|---|---|---|---|---|
| idle | 0.2 / 0.2 / – | – / – / – | 50.0 / 50.0 / – | **0.12** / 0.16 / – | **0.00** / 0.00 / – | 0.1 / **0.0** / – |
| scroll | 117.6 / 119.7 / – | – / – / – | 0.8 / **0.0** / – | 5.52 / **1.36** / – | **0.77** / 8.94 / – | 67.2 / **18.5** / – |
| sheet | 119.8 / 125.0 / – | – / – / – | **0.0** / 0.0 / – | 3.57 / **1.01** / – | **0.68** / 7.38 / – | 14.5 / **5.0** / – |


| event | app time (ms) | app wait (ms) | frames presented | CPU % |
|---|---|---|---|---|

### SM-S918U1 · u · Android 14 · SM8550 · – · 120.0 Hz

Runs — vieww-cpu: PASS, vieww-gpu: PASS
- vieww-cpu frame rate: `window#primary reports 120.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 8.33 ms)` · `window#primary asks for 120 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)` · `window#primary frame rate 120 -> 60 Hz on a 120 Hz panel; paced by the window; last 120 frames: 120 missed a vsync at 120 Hz; own work p50 44.13 / p95 51.64 ms against the panel's 8.33 ms` · `window#primary frame rate 60 -> 120 Hz on a 120 Hz panel; paced by the window; last 120 frames: 210 missed a vsync at 60 Hz; own work p50 50.30 / p95 52.11 ms against the panel's 8.33 ms; probing the panel's rate`
- vieww-gpu frame rate: `window#primary reports 120.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 8.33 ms)` · `window#primary asks for 120 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)`

_Firebase Test Lab (free): Vieww CPU and GPU only. Presented fps and jank come from each app's own frame log, as Test Lab has no compositor counts._
- vieww-cpu: `blur off (tier medium), fill off (tier medium), raster threads serial (tier medium); GPU path at full resolution; text crisp on; startup: before run 95 ms | app setup 0.1 | event loop started 0.0 | resumed 14.7 | window created 0.0 | present ready 0.4 | accessibility and show 0.0 | tree built 25.9 | window ready 0.8 | until first draw 0.0 | app before-frame hooks 6.8 | first build and layout 11.1 | first raster and present 42.7 = 197.7 ms from process start`

| | Vieww CPU / Vieww GPU / Valdi |
|---|---|
| cold start (ms) | 199 / **185** / – |
| memory after the run, PSS (MB) | 131.4 / **90.0** / – |
| APK (MB) | 161.6 / 161.6 / – |

| phase | presented fps | frame gap p95 (ms) | jank % | app work p95 (ms) | app wait p95 (ms) | CPU % |
|---|---|---|---|---|---|---|
| idle | 21.4 / **141.0** / – | – / – / – | 99.5 / **0.0** / – | 51.76 / **3.08** / – | 0.24 / **0.13** / – | 97.7 / **10.7** / – |
| scroll | 39.4 / **131.3** / – | – / – / – | 53.7 / **2.4** / – | 56.44 / **3.74** / – | 0.60 / **0.12** / – | 87.7 / **17.9** / – |
| sheet | 19.5 / **139.8** / – | – / – / – | 98.7 / **0.2** / – | 71.48 / **3.74** / – | **0.23** / 3.06 / – | 100.9 / **14.0** / – |


| event | app time (ms) | app wait (ms) | frames presented | CPU % |
|---|---|---|---|---|

### SM-S918U1 · upxcale · Android 14 · SM8550 · – · 120.0 Hz

Runs — vieww-cpu: PASS, vieww-gpu: PASS
- vieww-cpu frame rate: `window#primary reports 120.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 8.33 ms)` · `window#primary asks for 120 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)`
- vieww-gpu frame rate: `window#primary reports 120.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 8.33 ms)` · `window#primary asks for 120 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)`

_Firebase Test Lab (free): Vieww CPU and GPU only. Presented fps and jank come from each app's own frame log, as Test Lab has no compositor counts._
- vieww-cpu: `blur off (tier medium), fill off (tier medium), raster threads serial (tier medium); GPU path at full resolution; text crisp on; startup: before run 96 ms | app setup 0.1 | event loop started 0.0 | resumed 17.3 | window created 0.0 | present ready 0.4 | accessibility and show 0.0 | tree built 64.9 | window ready 0.7 | until first draw 0.1 | app before-frame hooks 7.2 | first build and layout 5.2 | first raster and present 42.7 = 234.6 ms from process start`

| | Vieww CPU / Vieww GPU / Valdi |
|---|---|
| cold start (ms) | 236 / **215** / – |
| memory after the run, PSS (MB) | 206.7 / **107.3** / – |
| APK (MB) | 161.6 / 161.6 / – |

| phase | presented fps | frame gap p95 (ms) | jank % | app work p95 (ms) | app wait p95 (ms) | CPU % |
|---|---|---|---|---|---|---|
| idle | 0.2 / 0.2 / – | – / – / – | 50.0 / 50.0 / – | **0.12** / 0.29 / – | **0.00** / 0.00 / – | 0.1 / 0.1 / – |
| scroll | 114.4 / 120.1 / – | – / – / – | 0.9 / **0.1** / – | 10.14 / **2.82** / – | **0.62** / 8.21 / – | 100.2 / **30.8** / – |
| sheet | 101.9 / **120.6** / – | – / – / – | 4.4 / **0.4** / – | **0.40** / 6.60 / – | **0.00** / 6.32 / – | 22.2 / **12.2** / – |


| event | app time (ms) | app wait (ms) | frames presented | CPU % |
|---|---|---|---|---|

### SM-S918U1 · vavlt · Android 14 · SM8550 · – · 120.0 Hz

Runs — vieww-cpu: PASS, vieww-gpu: PASS
- vieww-cpu frame rate: `window#primary reports 120.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 8.33 ms)` · `window#primary asks for 120 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)`
- vieww-gpu frame rate: `window#primary reports 120.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 8.33 ms)` · `window#primary asks for 120 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)`

_Firebase Test Lab (free): Vieww CPU and GPU only. Presented fps and jank come from each app's own frame log, as Test Lab has no compositor counts._
- vieww-cpu: `blur off (tier medium), fill off (tier medium), raster threads serial (tier medium); GPU path at full resolution; text crisp on; startup: before run 113 ms | app setup 0.1 | event loop started 0.0 | resumed 15.0 | window created 0.0 | present ready 0.4 | accessibility and show 0.0 | tree built 5.7 | window ready 3.3 | until first draw 0.1 | app before-frame hooks 7.1 | first build and layout 11.6 | first raster and present 61.4 = 218.0 ms from process start`

| | Vieww CPU / Vieww GPU / Valdi |
|---|---|
| cold start (ms) | 219 / **190** / – |
| memory after the run, PSS (MB) | 204.5 / **66.4** / – |
| APK (MB) | 161.6 / 161.6 / – |

| phase | presented fps | frame gap p95 (ms) | jank % | app work p95 (ms) | app wait p95 (ms) | CPU % |
|---|---|---|---|---|---|---|
| idle | 0.2 / 0.2 / – | – / – / – | 50.0 / 50.0 / – | **0.08** / 0.19 / – | **0.00** / 0.00 / – | 0.1 / **0.0** / – |
| scroll | 112.2 / **120.9** / – | – / – / – | 3.0 / **0.0** / – | **0.36** / 0.59 / – | **0.00** / 0.09 / – | 14.3 / **6.0** / – |
| sheet | 100.8 / **120.5** / – | – / – / – | 6.2 / **0.0** / – | 23.41 / **1.30** / – | **0.20** / 7.57 / – | 24.2 / **6.8** / – |


| event | app time (ms) | app wait (ms) | frames presented | CPU % |
|---|---|---|---|---|

### Across phones · median presented fps

| phase | SM-S918U1 · snapsearch | SM-S918U1 · soma | SM-S918U1 · three | SM-S918U1 · travelnn | SM-S918U1 · twin | SM-S918U1 · u | SM-S918U1 · upxcale | SM-S918U1 · vavlt |
|---|---|---|---|---|---|---|---|---|
| scroll2k | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – |
| live2k | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – |
| storm2k | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – |
| scroll20k | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – |
| live20k | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – |
| storm20k | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – |
| thermal | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – |

## Reading this

- **Presented fps** is what a user sees. A phase that changes something every frame can show at most the panel's rate.
- **Idle** phases should present nothing; any frames there are wasted battery.
- Valdi runs as native Android views drawn by HWUI; Vieww draws its own surface, on its CPU rasterizer or its GPU path.
- A production Valdi build narrates nothing (its runtime logs are compiled out), so the runner reads its phases from the schedule both apps share — 'app work' is blank for Valdi, its JS-side numbers being unobservable in a build that ships; the compositor and HWUI numbers cover it.
- Flutter's app work is its build on the UI thread plus its raster on the raster thread, from the engine's own frame timings. The two overlap, so a frame can be on time with work above the budget.
- **App wait** is the other half of a frame's wall clock beside app work: what the display made the frame wait (the image acquire and the flight-slot fence). Runs from before the field was logged show a dash there — and their work counts the waits in, so it runs high beside a new run's work + wait.
- Valdi's continuous phases are paced on its platform draw callback (`onNextDraw`), Vieww's on `before_frame`: one change per drawn frame on both sides.
- Configurations run in the order Vieww CPU → Valdi → Flutter (when it is in the run) → Vieww CPU (serial, the A/B leg) → Vieww GPU with a minute's rest between, so heat from one run does not throttle the next; the thermal phase (60 s of live load) shows sustained behaviour. The serial leg draws the same screen with the raster walk pinned to one core (`debug.mw.threads=0`): the same-unit measure of what the row-parallel walk bought.
