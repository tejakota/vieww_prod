# Valdi vs Vieww — Market Watch

bundle · run: https://github.com/tejakota/vieww_prod/actions/runs/51944793378 · a17136e245 · Firebase Test Lab (free) · phases: scroll, sheet, idle

Same screen in both frameworks (identical data generator, tick rule and schedule; `cargo test -p market-watch` checks the data matches Valdi's). Cells read **Vieww CPU / Vieww GPU / Valdi**; the clearly best of three (by 5% or more) is bold.

## Phones (Firebase Test Lab)

### SM-A065M · snapsearch · Android 15 · MT6769V/CZ · – · 60.0 Hz

Runs — vieww-cpu: PASS, vieww-gpu: PASS
- vieww-cpu frame rate: `window#primary reports 60.0Hz; frame budget follows it` · `performance hint on (target 16.67 ms)`
- vieww-gpu frame rate: `window#primary reports 60.0Hz; frame budget follows it` · `performance hint on (target 16.67 ms)`

_Firebase Test Lab (free): Vieww CPU and GPU only. Presented fps and jank come from the app's own frame log, as Test Lab has no compositor counts._
- vieww-cpu: `blur off (tier medium), fill off (tier medium), raster threads serial (tier medium); GPU path renders at 0.75x resolution (default for tier medium); text crisp on; startup: before run 410 ms | app setup 4.4 | event loop started 0.0 | resumed 74.8 | window created 0.0 | present ready 4.6 | accessibility and show 0.0 | tree built 113.3 | window ready 6.0 | until first draw 2.6 | app before-frame hooks 11.8 | first build and layout 38.6 | first raster and present 303.2 = 969.4 ms from process start`

| | Vieww CPU / Vieww GPU / Valdi |
|---|---|
| cold start (ms) | **986** / 2368 / – |
| memory after the run, PSS (MB) | 201.4 / **169.0** / – |
| APK (MB) | 159.4 / 159.4 / – |

| phase | presented fps | frame gap p95 (ms) | jank % | app work p95 (ms) | app wait p95 (ms) | CPU % |
|---|---|---|---|---|---|---|
| idle | 0.2 / 0.2 / – | – / – / – | 50.0 / 50.0 / – | **5.27** / 10.62 / – | **0.00** / 0.00 / – | 96.2 / 92.5 / – |
| scroll | 11.4 / **25.2** / – | – / – / – | 84.5 / **58.2** / – | 134.03 / **60.52** / – | 1.10 / **0.35** / – | **161.2** / 181.6 / – |
| sheet | 50.2 / **56.0** / – | – / – / – | **2.0** / 2.7 / – | **11.34** / 15.62 / – | **0.00** / 0.00 / – | **117.0** / 137.5 / – |


| event | app time (ms) | app wait (ms) | frames presented | CPU % |
|---|---|---|---|---|

### SM-A065M · soma · Android 15 · MT6769V/CZ · – · 60.0 Hz

Runs — vieww-cpu: PASS, vieww-gpu: PASS
- vieww-cpu frame rate: `window#primary reports 60.0Hz; frame budget follows it` · `performance hint on (target 16.67 ms)`
- vieww-gpu frame rate: `window#primary reports 60.0Hz; frame budget follows it` · `performance hint on (target 16.67 ms)`

_Firebase Test Lab (free): Vieww CPU and GPU only. Presented fps and jank come from the app's own frame log, as Test Lab has no compositor counts._
- vieww-cpu: `blur off (tier medium), fill off (tier medium), raster threads serial (tier medium); GPU path renders at 0.75x resolution (default for tier medium); text crisp on; startup: before run 252 ms | app setup 0.3 | event loop started 0.0 | resumed 55.1 | window created 0.0 | present ready 0.8 | accessibility and show 0.0 | tree built 226.2 | window ready 1.7 | until first draw 0.2 | app before-frame hooks 5.6 | first build and layout 72.2 | first raster and present 111.8 = 725.8 ms from process start`

| | Vieww CPU / Vieww GPU / Valdi |
|---|---|
| cold start (ms) | **731** / 780 / – |
| memory after the run, PSS (MB) | 118.0 / 113.6 / – |
| APK (MB) | 159.4 / 159.4 / – |

| phase | presented fps | frame gap p95 (ms) | jank % | app work p95 (ms) | app wait p95 (ms) | CPU % |
|---|---|---|---|---|---|---|
| idle | 13.8 / **40.1** / – | – / – / – | 99.3 / **1.2** / – | 83.66 / **20.78** / – | 0.50 / **0.25** / – | 74.9 / **56.1** / – |
| scroll | 29.6 / **37.7** / – | – / – / – | 19.9 / **17.5** / – | 113.98 / **71.60** / – | 0.40 / **0.20** / – | 61.4 / **47.3** / – |
| sheet | 9.3 / **36.1** / – | – / – / – | 97.3 / **29.2** / – | 156.87 / **62.39** / – | 0.60 / **0.23** / – | 97.4 / **80.3** / – |


| event | app time (ms) | app wait (ms) | frames presented | CPU % |
|---|---|---|---|---|

### SM-A065M · three · Android 15 · MT6769V/CZ · – · 60.0 Hz

Runs — vieww-cpu: PASS, vieww-gpu: PASS
- vieww-cpu frame rate: `window#primary reports 60.0Hz; frame budget follows it` · `performance hint on (target 16.67 ms)`
- vieww-gpu frame rate: `window#primary reports 60.0Hz; frame budget follows it` · `performance hint on (target 16.67 ms)`

_Firebase Test Lab (free): Vieww CPU and GPU only. Presented fps and jank come from the app's own frame log, as Test Lab has no compositor counts._
- vieww-cpu: `blur off (tier medium), fill off (tier medium), raster threads serial (tier medium); GPU path renders at 0.75x resolution (default for tier medium); text crisp on; startup: before run 250 ms | app setup 0.2 | event loop started 0.0 | resumed 60.2 | window created 0.0 | present ready 1.3 | accessibility and show 0.0 | tree built 279.2 | window ready 210.8 | until first draw 0.1 | app before-frame hooks 26.4 | first build and layout 11.3 | first raster and present 53.1 = 892.8 ms from process start`

| | Vieww CPU / Vieww GPU / Valdi |
|---|---|
| cold start (ms) | **896** / 1149 / – |
| memory after the run, PSS (MB) | 84.0 / **67.4** / – |
| APK (MB) | 159.4 / 159.4 / – |

| phase | presented fps | frame gap p95 (ms) | jank % | app work p95 (ms) | app wait p95 (ms) | CPU % |
|---|---|---|---|---|---|---|
| idle | 36.1 / **50.3** / – | – / – / – | 65.0 / **8.7** / – | 19.28 / **4.30** / – | 0.50 / **0.24** / – | **155.7** / 181.0 / – |
| scroll | 29.9 / 29.2 / – | – / – / – | 71.6 / **63.4** / – | 15.02 / **10.70** / – | 0.53 / **0.29** / – | 165.7 / **149.2** / – |
| sheet | 37.7 / **51.2** / – | – / – / – | 55.9 / **7.4** / – | 13.39 / **4.41** / – | 0.46 / **0.24** / – | **158.8** / 182.7 / – |


| event | app time (ms) | app wait (ms) | frames presented | CPU % |
|---|---|---|---|---|

### SM-A065M · twin · Android 15 · MT6769V/CZ · – · 60.0 Hz

Runs — vieww-cpu: PASS, vieww-gpu: PASS
- vieww-cpu frame rate: `window#primary reports 60.0Hz; frame budget follows it` · `performance hint on (target 16.67 ms)`
- vieww-gpu frame rate: `window#primary reports 60.0Hz; frame budget follows it` · `performance hint on (target 16.67 ms)`

_Firebase Test Lab (free): Vieww CPU and GPU only. Presented fps and jank come from the app's own frame log, as Test Lab has no compositor counts._
- vieww-cpu: `blur off (tier medium), fill off (tier medium), raster threads serial (tier medium); GPU path renders at 0.75x resolution (default for tier medium); text crisp on; startup: before run 270 ms | app setup 0.2 | event loop started 0.0 | resumed 40.9 | window created 0.0 | present ready 0.8 | accessibility and show 0.0 | tree built 19.8 | window ready 2.5 | until first draw 0.1 | app before-frame hooks 9.7 | first build and layout 8.6 | first raster and present 55.7 = 408.5 ms from process start`

| | Vieww CPU / Vieww GPU / Valdi |
|---|---|
| cold start (ms) | **412** / 570 / – |
| memory after the run, PSS (MB) | 52.9 / **48.5** / – |
| APK (MB) | 159.4 / 159.4 / – |

| phase | presented fps | frame gap p95 (ms) | jank % | app work p95 (ms) | app wait p95 (ms) | CPU % |
|---|---|---|---|---|---|---|
| idle | 59.5 / 59.5 / – | – / – / – | **0.0** / 0.0 / – | 0.52 / **0.41** / – | **0.00** / 0.00 / – | 4.4 / 4.4 / – |
| scroll | 56.6 / 56.4 / – | – / – / – | **0.2** / 7.9 / – | **13.18** / 20.47 / – | 14.68 / **9.73** / – | 48.5 / **30.9** / – |
| sheet | 59.6 / 58.8 / – | – / – / – | **0.0** / 0.4 / – | 4.38 / **0.46** / – | 5.49 / **0.00** / – | 8.5 / **5.3** / – |


| event | app time (ms) | app wait (ms) | frames presented | CPU % |
|---|---|---|---|---|

### SM-A065M · upxcale · Android 15 · MT6769V/CZ · – · 60.0 Hz

Runs — vieww-cpu: PASS, vieww-gpu: PASS
- vieww-cpu frame rate: `window#primary reports 60.0Hz; frame budget follows it` · `performance hint on (target 16.67 ms)`
- vieww-gpu frame rate: `window#primary reports 60.0Hz; frame budget follows it` · `performance hint on (target 16.67 ms)`

_Firebase Test Lab (free): Vieww CPU and GPU only. Presented fps and jank come from the app's own frame log, as Test Lab has no compositor counts._
- vieww-cpu: `blur off (tier medium), fill off (tier medium), raster threads serial (tier medium); GPU path renders at 0.75x resolution (default for tier medium); text crisp on; startup: before run 266 ms | app setup 0.2 | event loop started 0.0 | resumed 48.6 | window created 0.0 | present ready 0.7 | accessibility and show 0.0 | tree built 138.5 | window ready 2.4 | until first draw 0.1 | app before-frame hooks 4.4 | first build and layout 22.6 | first raster and present 92.1 = 575.4 ms from process start`

| | Vieww CPU / Vieww GPU / Valdi |
|---|---|
| cold start (ms) | **579** / 822 / – |
| memory after the run, PSS (MB) | 162.5 / **146.6** / – |
| APK (MB) | 159.4 / 159.4 / – |

| phase | presented fps | frame gap p95 (ms) | jank % | app work p95 (ms) | app wait p95 (ms) | CPU % |
|---|---|---|---|---|---|---|
| idle | 0.2 / 0.2 / – | – / – / – | 50.0 / 50.0 / – | **0.20** / 0.38 / – | **0.00** / 0.00 / – | **0.1** / 0.2 / – |
| scroll | 39.7 / **45.4** / – | – / – / – | 44.7 / **25.5** / – | **35.72** / 40.51 / – | 5.59 / **0.76** / – | 100.8 / **77.8** / – |
| sheet | 38.8 / 38.1 / – | – / – / – | **4.5** / 6.0 / – | **6.02** / 37.97 / – | **0.00** / 0.25 / – | 41.0 / **27.3** / – |


| event | app time (ms) | app wait (ms) | frames presented | CPU % |
|---|---|---|---|---|

### SM-A065M · vavlt · Android 15 · MT6769V/CZ · – · 60.0 Hz

Runs — vieww-cpu: PASS, vieww-gpu: PASS
- vieww-cpu frame rate: `window#primary reports 60.0Hz; frame budget follows it` · `performance hint on (target 16.67 ms)`
- vieww-gpu frame rate: `window#primary reports 60.0Hz; frame budget follows it` · `performance hint on (target 16.67 ms)`

_Firebase Test Lab (free): Vieww CPU and GPU only. Presented fps and jank come from the app's own frame log, as Test Lab has no compositor counts._
- vieww-cpu: `blur off (tier medium), fill off (tier medium), raster threads serial (tier medium); GPU path renders at 0.75x resolution (default for tier medium); text crisp on; startup: before run 379 ms | app setup 0.2 | event loop started 0.0 | resumed 67.8 | window created 0.0 | present ready 0.8 | accessibility and show 0.0 | tree built 34.7 | window ready 2.0 | until first draw 0.1 | app before-frame hooks 5.1 | first build and layout 12.0 | first raster and present 157.4 = 658.9 ms from process start`

| | Vieww CPU / Vieww GPU / Valdi |
|---|---|
| cold start (ms) | 665 / **480** / – |
| memory after the run, PSS (MB) | 103.1 / **72.6** / – |
| APK (MB) | 159.4 / 159.4 / – |

| phase | presented fps | frame gap p95 (ms) | jank % | app work p95 (ms) | app wait p95 (ms) | CPU % |
|---|---|---|---|---|---|---|
| idle | 0.2 / 0.2 / – | – / – / – | 50.0 / 50.0 / – | 0.38 / **0.36** / – | **0.00** / 0.00 / – | **0.0** / 0.1 / – |
| scroll | 51.2 / **60.1** / – | – / – / – | 6.1 / **0.2** / – | 31.18 / **11.47** / – | 0.43 / **0.18** / – | 26.0 / **14.0** / – |
| sheet | 43.5 / **55.5** / – | – / – / – | 6.3 / **2.7** / – | 77.33 / **20.09** / – | 0.38 / **0.21** / – | 30.8 / **18.5** / – |


| event | app time (ms) | app wait (ms) | frames presented | CPU % |
|---|---|---|---|---|

### Across phones · median presented fps

| phase | SM-A065M · snapsearch | SM-A065M · soma | SM-A065M · three | SM-A065M · twin | SM-A065M · upxcale | SM-A065M · vavlt |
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
