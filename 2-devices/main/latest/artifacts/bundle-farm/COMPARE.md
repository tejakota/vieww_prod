# Valdi vs Vieww — Market Watch

bundle · run: https://github.com/tejakota/vieww_prod/actions/runs/53158053471 · d94d28b0ca · Firebase Test Lab (free) · phases: scroll, sheet, idle

Same screen in both frameworks (identical data generator, tick rule and schedule; each app's tests check its data against the same rows). Cells read **Vieww CPU / Vieww GPU / Valdi**; the clearly best of them (by 5% or more) is bold.

## Phones (Firebase Test Lab)

### Pixel 9 · snapsearch · Android 16 · Tensor G4 · – · 60.0 Hz

Runs — vieww-cpu: PASS, vieww-gpu: PASS
- vieww-cpu frame rate: `window#primary reports 60.0Hz; frame budget follows it` · `performance hint on (target 16.67 ms)`
- vieww-gpu frame rate: `window#primary reports 60.0Hz; frame budget follows it` · `performance hint on (target 16.67 ms)`

_Firebase Test Lab (free): Vieww CPU and GPU only. Presented fps and jank come from each app's own frame log, as Test Lab has no compositor counts._
- vieww-cpu: `blur 8 MiB (tier high), fill off (tier high), raster threads serial (tier high); GPU path at full resolution; text crisp on; startup: before run 139 ms | app setup 0.2 | event loop started 0.0 | resumed 39.4 | window created 0.0 | present ready 0.7 | accessibility and show 0.0 | tree built 76.9 | window ready 0.5 | until first draw 0.1 | app before-frame hooks 13.3 | first build and layout 6.8 | first raster and present 112.2 = 389.4 ms from process start`

| | Vieww CPU / Vieww GPU / Valdi |
|---|---|
| cold start (ms) | 391 / 406 / – |
| memory after the run, PSS (MB) | 422.0 / **285.3** / – |
| APK (MB) | 161.6 / 161.6 / – |

| phase | presented fps | frame gap p95 (ms) | jank % | app work p95 (ms) | app wait p95 (ms) | CPU % |
|---|---|---|---|---|---|---|
| idle | 0.2 / 0.2 / – | – / – / – | 50.0 / 50.0 / – | 2.97 / **2.69** / – | **0.00** / 0.00 / – | 0.1 / 0.1 / – |
| scroll | 52.9 / **58.6** / – | – / – / – | 8.4 / **0.0** / – | 26.92 / **4.19** / – | **5.25** / 15.54 / – | 168.9 / **85.5** / – |
| sheet | 56.4 / **60.3** / – | – / – / – | 4.4 / **0.0** / – | 2.59 / **2.41** / – | **0.00** / 14.10 / – | 27.3 / **11.5** / – |


| event | app time (ms) | app wait (ms) | frames presented | CPU % |
|---|---|---|---|---|

### Pixel 9 · soma · Android 16 · Tensor G4 · – · 60.0 Hz

Runs — vieww-cpu: PASS, vieww-gpu: PASS
- vieww-cpu frame rate: `window#primary reports 60.0Hz; frame budget follows it` · `performance hint on (target 16.67 ms)`
- vieww-gpu frame rate: `window#primary reports 60.0Hz; frame budget follows it` · `performance hint on (target 16.67 ms)`

_Firebase Test Lab (free): Vieww CPU and GPU only. Presented fps and jank come from each app's own frame log, as Test Lab has no compositor counts._
- vieww-cpu: `blur 8 MiB (tier high), fill off (tier high), raster threads serial (tier high); GPU path at full resolution; text crisp on; startup: before run 79 ms | app setup 0.1 | event loop started 0.0 | resumed 22.6 | window created 0.0 | present ready 0.4 | accessibility and show 0.0 | tree built 31.7 | window ready 3.1 | until first draw 0.1 | app before-frame hooks 10.5 | first build and layout 11.7 | first raster and present 42.2 = 201.9 ms from process start`

| | Vieww CPU / Vieww GPU / Valdi |
|---|---|
| cold start (ms) | 203 / 208 / – |
| memory after the run, PSS (MB) | 128.6 / **75.5** / – |
| APK (MB) | 161.6 / 161.6 / – |

| phase | presented fps | frame gap p95 (ms) | jank % | app work p95 (ms) | app wait p95 (ms) | CPU % |
|---|---|---|---|---|---|---|
| idle | 0.2 / 0.2 / – | – / – / – | 50.0 / 50.0 / – | 0.16 / **0.11** / – | **0.00** / 0.00 / – | **0.1** / 0.2 / – |
| scroll | 58.9 / 60.4 / – | – / – / – | 0.5 / **0.4** / – | 12.43 / **1.99** / – | 0.21 / **0.00** / – | 45.5 / 45.4 / – |
| sheet | 45.8 / **60.9** / – | – / – / – | 20.8 / **0.4** / – | 46.97 / **12.99** / – | **0.27** / 9.09 / – | 61.0 / **41.1** / – |


| event | app time (ms) | app wait (ms) | frames presented | CPU % |
|---|---|---|---|---|

### Pixel 9 · three · Android 16 · Tensor G4 · – · 60.0 Hz

Runs — vieww-cpu: PASS, vieww-gpu: PASS
- vieww-cpu frame rate: `window#primary reports 60.0Hz; frame budget follows it` · `performance hint on (target 16.67 ms)`
- vieww-gpu frame rate: `window#primary reports 60.0Hz; frame budget follows it` · `performance hint on (target 16.67 ms)`

_Firebase Test Lab (free): Vieww CPU and GPU only. Presented fps and jank come from each app's own frame log, as Test Lab has no compositor counts._
- vieww-cpu: `blur 8 MiB (tier high), fill off (tier high), raster threads serial (tier high); GPU path at full resolution; text crisp on; startup: before run 73 ms | app setup 0.1 | event loop started 0.0 | resumed 15.6 | window created 0.0 | present ready 0.4 | accessibility and show 0.0 | tree built 102.6 | window ready 79.9 | until first draw 0.1 | app before-frame hooks 19.3 | first build and layout 2.9 | first raster and present 30.4 = 324.3 ms from process start`

| | Vieww CPU / Vieww GPU / Valdi |
|---|---|
| cold start (ms) | 326 / **290** / – |
| memory after the run, PSS (MB) | 116.9 / **73.2** / – |
| APK (MB) | 161.6 / 161.6 / – |

| phase | presented fps | frame gap p95 (ms) | jank % | app work p95 (ms) | app wait p95 (ms) | CPU % |
|---|---|---|---|---|---|---|
| idle | 55.2 / **59.9** / – | – / – / – | **0.0** / 0.0 / – | 9.10 / **1.13** / – | **0.37** / 11.67 / – | 150.8 / – / – |
| scroll | 55.8 / **59.8** / – | – / – / – | 0.5 / **0.2** / – | 8.83 / **1.30** / – | **0.34** / 11.17 / – | 168.2 / **138.9** / – |
| sheet | 59.8 / 60.0 / – | – / – / – | **0.0** / 0.0 / – | 8.51 / **1.17** / – | **0.28** / 11.93 / – | 140.6 / **105.2** / – |


| event | app time (ms) | app wait (ms) | frames presented | CPU % |
|---|---|---|---|---|

### Pixel 9 · travelnn · Android 16 · Tensor G4 · – · 60.0 Hz

Runs — vieww-cpu: PASS, vieww-gpu: PASS
- vieww-cpu frame rate: `window#primary reports 60.0Hz; frame budget follows it` · `performance hint on (target 16.67 ms)`
- vieww-gpu frame rate: `window#primary reports 60.0Hz; frame budget follows it` · `performance hint on (target 16.67 ms)`

_Firebase Test Lab (free): Vieww CPU and GPU only. Presented fps and jank come from each app's own frame log, as Test Lab has no compositor counts._
- vieww-cpu: `blur 8 MiB (tier high), fill off (tier high), raster threads serial (tier high); GPU path at full resolution; text crisp on; startup: before run 80 ms | app setup 0.0 | event loop started 0.0 | resumed 9.1 | window created 0.0 | present ready 0.5 | accessibility and show 0.0 | tree built 3.3 | window ready 0.9 | until first draw 0.1 | app before-frame hooks 5.8 | first build and layout 6.7 | first raster and present 42.8 = 148.9 ms from process start`

| | Vieww CPU / Vieww GPU / Valdi |
|---|---|
| cold start (ms) | **150** / 174 / – |
| memory after the run, PSS (MB) | 116.8 / **54.0** / – |
| APK (MB) | 161.6 / 161.6 / – |

| phase | presented fps | frame gap p95 (ms) | jank % | app work p95 (ms) | app wait p95 (ms) | CPU % |
|---|---|---|---|---|---|---|
| idle | 0.2 / 0.2 / – | – / – / – | 50.0 / 50.0 / – | **0.23** / 0.28 / – | **0.00** / 0.00 / – | 0.2 / 0.2 / – |
| scroll | 59.4 / 60.0 / – | – / – / – | 0.2 / 0.2 / – | 8.38 / **2.83** / – | **0.72** / 17.11 / – | 45.5 / **18.9** / – |
| sheet | 59.3 / 59.9 / – | – / – / – | 0.8 / **0.0** / – | 3.23 / **0.36** / – | **0.00** / 0.00 / – | 12.0 / **5.3** / – |


| event | app time (ms) | app wait (ms) | frames presented | CPU % |
|---|---|---|---|---|

### Pixel 9 · twin · Android 16 · Tensor G4 · – · 60.0 Hz

Runs — vieww-cpu: PASS, vieww-gpu: PASS
- vieww-cpu frame rate: `window#primary reports 60.0Hz; frame budget follows it` · `performance hint on (target 16.67 ms)`
- vieww-gpu frame rate: `window#primary reports 60.0Hz; frame budget follows it` · `performance hint on (target 16.67 ms)`

_Firebase Test Lab (free): Vieww CPU and GPU only. Presented fps and jank come from each app's own frame log, as Test Lab has no compositor counts._
- vieww-cpu: `blur 8 MiB (tier high), fill off (tier high), raster threads serial (tier high); GPU path at full resolution; text crisp on; startup: before run 73 ms | app setup 0.1 | event loop started 0.0 | resumed 21.2 | window created 0.0 | present ready 0.4 | accessibility and show 0.0 | tree built 32.2 | window ready 3.1 | until first draw 0.1 | app before-frame hooks 13.1 | first build and layout 16.2 | first raster and present 51.2 = 211.0 ms from process start`

| | Vieww CPU / Vieww GPU / Valdi |
|---|---|
| cold start (ms) | 213 / **183** / – |
| memory after the run, PSS (MB) | 81.5 / **49.4** / – |
| APK (MB) | 161.6 / 161.6 / – |

| phase | presented fps | frame gap p95 (ms) | jank % | app work p95 (ms) | app wait p95 (ms) | CPU % |
|---|---|---|---|---|---|---|
| idle | 0.2 / 0.2 / – | – / – / – | 50.0 / 50.0 / – | 0.37 / **0.26** / – | **0.00** / 0.00 / – | 0.1 / 0.1 / – |
| scroll | 59.3 / 60.1 / – | – / – / – | **0.0** / 0.2 / – | 6.55 / **1.09** / – | **1.24** / 17.44 / – | 40.9 / **15.1** / – |
| sheet | 59.9 / 60.8 / – | – / – / – | **0.0** / 0.0 / – | 4.11 / **0.69** / – | **0.39** / 16.20 / – | 11.0 / **5.2** / – |


| event | app time (ms) | app wait (ms) | frames presented | CPU % |
|---|---|---|---|---|

### Pixel 9 · u · Android 16 · Tensor G4 · – · 60.0 Hz

Runs — vieww-cpu: PASS, vieww-gpu: PASS
- vieww-cpu frame rate: `window#primary reports 60.0Hz; frame budget follows it` · `performance hint on (target 16.67 ms)`
- vieww-gpu frame rate: `window#primary reports 60.0Hz; frame budget follows it` · `performance hint on (target 16.67 ms)`

_Firebase Test Lab (free): Vieww CPU and GPU only. Presented fps and jank come from each app's own frame log, as Test Lab has no compositor counts._
- vieww-cpu: `blur 8 MiB (tier high), fill off (tier high), raster threads serial (tier high); GPU path at full resolution; text crisp on; startup: before run 91 ms | app setup 0.3 | event loop started 0.0 | resumed 23.3 | window created 0.0 | present ready 0.7 | accessibility and show 0.0 | tree built 17.1 | window ready 1.6 | until first draw 0.0 | app before-frame hooks 7.7 | first build and layout 11.7 | first raster and present 55.3 = 209.2 ms from process start`

| | Vieww CPU / Vieww GPU / Valdi |
|---|---|
| cold start (ms) | 210 / **176** / – |
| memory after the run, PSS (MB) | 130.1 / **48.6** / – |
| APK (MB) | 161.6 / 161.6 / – |

| phase | presented fps | frame gap p95 (ms) | jank % | app work p95 (ms) | app wait p95 (ms) | CPU % |
|---|---|---|---|---|---|---|
| idle | 14.2 / **85.7** / – | – / – / – | 99.4 / **0.0** / – | 67.31 / **2.53** / – | 0.35 / **0.07** / – | 86.0 / **11.3** / – |
| scroll | 28.4 / **80.0** / – | – / – / – | 48.8 / **1.2** / – | 65.26 / **8.54** / – | 0.56 / **0.08** / – | 88.9 / **18.3** / – |
| sheet | 15.8 / **83.8** / – | – / – / – | 98.4 / **0.0** / – | 86.36 / **3.08** / – | **0.35** / 12.15 / – | 103.2 / **13.8** / – |


| event | app time (ms) | app wait (ms) | frames presented | CPU % |
|---|---|---|---|---|

### Pixel 9 · upxcale · Android 16 · Tensor G4 · – · 60.0 Hz

Runs — vieww-cpu: PASS, vieww-gpu: PASS
- vieww-cpu frame rate: `window#primary reports 60.0Hz; frame budget follows it` · `performance hint on (target 16.67 ms)`
- vieww-gpu frame rate: `window#primary reports 60.0Hz; frame budget follows it` · `performance hint on (target 16.67 ms)`

_Firebase Test Lab (free): Vieww CPU and GPU only. Presented fps and jank come from each app's own frame log, as Test Lab has no compositor counts._
- vieww-cpu: `blur 8 MiB (tier high), fill off (tier high), raster threads serial (tier high); GPU path at full resolution; text crisp on; startup: before run 72 ms | app setup 0.0 | event loop started 0.0 | resumed 13.3 | window created 0.0 | present ready 0.4 | accessibility and show 0.0 | tree built 22.7 | window ready 0.6 | until first draw 0.0 | app before-frame hooks 8.2 | first build and layout 4.6 | first raster and present 50.1 = 172.6 ms from process start`

| | Vieww CPU / Vieww GPU / Valdi |
|---|---|
| cold start (ms) | **174** / 196 / – |
| memory after the run, PSS (MB) | 232.5 / **55.7** / – |
| APK (MB) | 161.6 / 161.6 / – |

| phase | presented fps | frame gap p95 (ms) | jank % | app work p95 (ms) | app wait p95 (ms) | CPU % |
|---|---|---|---|---|---|---|
| idle | 0.2 / 0.2 / – | – / – / – | 50.0 / 50.0 / – | **0.19** / 0.22 / – | **0.00** / 0.00 / – | **0.1** / 0.2 / – |
| scroll | 59.3 / 60.1 / – | – / – / – | **0.2** / 0.4 / – | 14.76 / **2.11** / – | **2.47** / 17.07 / – | 75.7 / **18.7** / – |
| sheet | 46.5 / **58.6** / – | – / – / – | 5.9 / **2.1** / – | 67.85 / **18.17** / – | 0.19 / **0.04** / – | 30.4 / **9.8** / – |


| event | app time (ms) | app wait (ms) | frames presented | CPU % |
|---|---|---|---|---|

### Pixel 9 · vavlt · Android 16 · Tensor G4 · – · 60.0 Hz

Runs — vieww-cpu: PASS, vieww-gpu: PASS
- vieww-cpu frame rate: `window#primary reports 60.0Hz; frame budget follows it` · `performance hint on (target 16.67 ms)`
- vieww-gpu frame rate: `window#primary reports 60.0Hz; frame budget follows it` · `performance hint on (target 16.67 ms)`

_Firebase Test Lab (free): Vieww CPU and GPU only. Presented fps and jank come from each app's own frame log, as Test Lab has no compositor counts._
- vieww-cpu: `blur 8 MiB (tier high), fill off (tier high), raster threads serial (tier high); GPU path at full resolution; text crisp on; startup: before run 76 ms | app setup 0.1 | event loop started 0.0 | resumed 23.3 | window created 0.0 | present ready 0.6 | accessibility and show 0.0 | tree built 1.8 | window ready 0.7 | until first draw 0.0 | app before-frame hooks 5.7 | first build and layout 1.5 | first raster and present 64.4 = 174.3 ms from process start`

| | Vieww CPU / Vieww GPU / Valdi |
|---|---|
| cold start (ms) | **175** / 200 / – |
| memory after the run, PSS (MB) | 118.5 / **49.2** / – |
| APK (MB) | 161.6 / 161.6 / – |

| phase | presented fps | frame gap p95 (ms) | jank % | app work p95 (ms) | app wait p95 (ms) | CPU % |
|---|---|---|---|---|---|---|
| idle | 0.2 / 0.2 / – | – / – / – | 50.0 / 50.0 / – | **0.30** / 0.32 / – | **0.00** / 0.00 / – | **0.0** / 0.1 / – |
| scroll | 57.9 / 59.2 / – | – / – / – | 1.6 / **0.2** / – | **0.59** / 0.91 / – | **0.00** / 0.00 / – | 8.7 / **4.8** / – |
| sheet | 52.8 / **61.0** / – | – / – / – | 9.0 / **0.0** / – | 34.40 / **2.12** / – | **0.22** / 15.84 / – | 24.5 / **6.0** / – |


| event | app time (ms) | app wait (ms) | frames presented | CPU % |
|---|---|---|---|---|

### Across phones · median presented fps

| phase | Pixel 9 · snapsearch | Pixel 9 · soma | Pixel 9 · three | Pixel 9 · travelnn | Pixel 9 · twin | Pixel 9 · u | Pixel 9 · upxcale | Pixel 9 · vavlt |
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
