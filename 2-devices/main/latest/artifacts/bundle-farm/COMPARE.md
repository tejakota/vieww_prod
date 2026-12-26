# Valdi vs Vieww — Market Watch

bundle · run: https://github.com/tejakota/vieww_prod/actions/runs/51973342799 · 5813c7f707 · Firebase Test Lab (free) · phases: scroll, sheet, idle

Same screen in both frameworks (identical data generator, tick rule and schedule; `cargo test -p market-watch` checks the data matches Valdi's). Cells read **Vieww CPU / Vieww GPU / Valdi**; the clearly best of three (by 5% or more) is bold.

## Phones (Firebase Test Lab)

### SM-A065M · snapsearch · Android 15 · MT6769V/CZ · – · 60.0 Hz

Runs — vieww-cpu: PASS, vieww-gpu: PASS
- vieww-cpu frame rate: `window#primary reports 60.0Hz; frame budget follows it` · `performance hint on (target 16.67 ms)`
- vieww-gpu frame rate: `window#primary reports 60.0Hz; frame budget follows it` · `performance hint on (target 16.67 ms)`

_Firebase Test Lab (free): Vieww CPU and GPU only. Presented fps and jank come from the app's own frame log, as Test Lab has no compositor counts._
- vieww-cpu: `blur off (tier medium), fill off (tier medium), raster threads serial (tier medium); GPU path renders at 0.75x resolution (default for tier medium); text crisp on; startup: before run 520 ms | app setup 3.2 | event loop started 0.0 | resumed 68.7 | window created 0.1 | present ready 5.7 | accessibility and show 0.0 | tree built 131.3 | window ready 13.5 | until first draw 2.1 | app before-frame hooks 25.3 | first build and layout 28.7 | first raster and present 259.8 = 1058.6 ms from process start`

| | Vieww CPU / Vieww GPU / Valdi |
|---|---|
| cold start (ms) | **1095** / 2032 / – |
| memory after the run, PSS (MB) | **96.0** / 179.5 / – |
| APK (MB) | 159.4 / 159.4 / – |

| phase | presented fps | frame gap p95 (ms) | jank % | app work p95 (ms) | app wait p95 (ms) | CPU % |
|---|---|---|---|---|---|---|
| idle | 0.2 / 0.2 / – | – / – / – | 50.0 / 50.0 / – | 8.12 / **6.72** / – | **0.00** / 0.00 / – | 96.9 / 98.0 / – |
| scroll | 23.8 / 24.3 / – | – / – / – | 75.3 / **60.2** / – | 92.33 / **66.01** / – | 1.02 / **0.39** / – | **161.8** / 189.3 / – |
| sheet | 52.1 / **57.1** / – | – / – / – | **3.4** / 3.9 / – | **12.47** / 22.72 / – | **0.00** / 0.19 / – | 139.7 / 146.1 / – |


| event | app time (ms) | app wait (ms) | frames presented | CPU % |
|---|---|---|---|---|

### SM-A065M · soma · Android 15 · MT6769V/CZ · – · 60.0 Hz

Runs — vieww-cpu: PASS, vieww-gpu: PASS
- vieww-cpu frame rate: `window#primary reports 60.0Hz; frame budget follows it` · `performance hint on (target 16.67 ms)`
- vieww-gpu frame rate: `window#primary reports 60.0Hz; frame budget follows it` · `performance hint on (target 16.67 ms)`

_Firebase Test Lab (free): Vieww CPU and GPU only. Presented fps and jank come from the app's own frame log, as Test Lab has no compositor counts._
- vieww-cpu: `blur off (tier medium), fill off (tier medium), raster threads serial (tier medium); GPU path renders at 0.75x resolution (default for tier medium); text crisp on; startup: before run 221 ms | app setup 0.1 | event loop started 0.0 | resumed 33.9 | window created 0.0 | present ready 0.7 | accessibility and show 0.0 | tree built 155.3 | window ready 1.6 | until first draw 0.2 | app before-frame hooks 21.0 | first build and layout 59.1 | first raster and present 77.8 = 570.7 ms from process start`

| | Vieww CPU / Vieww GPU / Valdi |
|---|---|
| cold start (ms) | 575 / **540** / – |
| memory after the run, PSS (MB) | 128.0 / **110.7** / – |
| APK (MB) | 159.4 / 159.4 / – |

| phase | presented fps | frame gap p95 (ms) | jank % | app work p95 (ms) | app wait p95 (ms) | CPU % |
|---|---|---|---|---|---|---|
| idle | 24.9 / **40.1** / – | – / – / – | 99.6 / **0.5** / – | 29.53 / **19.09** / – | 0.47 / **0.31** / – | 77.9 / **62.2** / – |
| scroll | 36.4 / **40.0** / – | – / – / – | 18.4 / **12.6** / – | 86.67 / **74.22** / – | 0.44 / **0.26** / – | 54.6 / **47.7** / – |
| sheet | 13.8 / **34.2** / – | – / – / – | 98.2 / **30.1** / – | 106.95 / **67.00** / – | 0.42 / **0.28** / – | 108.4 / **84.7** / – |


| event | app time (ms) | app wait (ms) | frames presented | CPU % |
|---|---|---|---|---|

### SM-A065M · three · Android 15 · MT6769V/CZ · – · 60.0 Hz

Runs — vieww-cpu: PASS, vieww-gpu: PASS
- vieww-cpu frame rate: `window#primary reports 60.0Hz; frame budget follows it` · `performance hint on (target 16.67 ms)`
- vieww-gpu frame rate: `window#primary reports 60.0Hz; frame budget follows it` · `performance hint on (target 16.67 ms)`

_Firebase Test Lab (free): Vieww CPU and GPU only. Presented fps and jank come from the app's own frame log, as Test Lab has no compositor counts._
- vieww-cpu: `blur off (tier medium), fill off (tier medium), raster threads serial (tier medium); GPU path renders at 0.75x resolution (default for tier medium); text crisp on; startup: before run 235 ms | app setup 0.3 | event loop started 0.0 | resumed 41.5 | window created 0.1 | present ready 1.3 | accessibility and show 0.0 | tree built 243.9 | window ready 208.6 | until first draw 0.1 | app before-frame hooks 55.7 | first build and layout 14.8 | first raster and present 58.0 = 859.6 ms from process start`

| | Vieww CPU / Vieww GPU / Valdi |
|---|---|
| cold start (ms) | 863 / **783** / – |
| memory after the run, PSS (MB) | 97.9 / **79.3** / – |
| APK (MB) | 159.4 / 159.4 / – |

| phase | presented fps | frame gap p95 (ms) | jank % | app work p95 (ms) | app wait p95 (ms) | CPU % |
|---|---|---|---|---|---|---|
| idle | 36.5 / **48.6** / – | – / – / – | 72.8 / **9.7** / – | 15.66 / **5.03** / – | 0.56 / **0.28** / – | **175.9** / 199.8 / – |
| scroll | 28.0 / **35.1** / – | – / – / – | 77.4 / **43.0** / – | 21.43 / **6.35** / – | 0.71 / **0.29** / – | **177.4** / 194.9 / – |
| sheet | 34.3 / **49.6** / – | – / – / – | 75.2 / **7.5** / – | 20.28 / **4.91** / – | 0.57 / **0.26** / – | **184.8** / 202.4 / – |


| event | app time (ms) | app wait (ms) | frames presented | CPU % |
|---|---|---|---|---|

### SM-A065M · twin · Android 15 · MT6769V/CZ · – · 60.0 Hz

Runs — vieww-cpu: PASS, vieww-gpu: PASS
- vieww-cpu frame rate: `window#primary reports 60.0Hz; frame budget follows it` · `performance hint on (target 16.67 ms)`
- vieww-gpu frame rate: `window#primary reports 60.0Hz; frame budget follows it` · `performance hint on (target 16.67 ms)`

_Firebase Test Lab (free): Vieww CPU and GPU only. Presented fps and jank come from the app's own frame log, as Test Lab has no compositor counts._
- vieww-cpu: `blur off (tier medium), fill off (tier medium), raster threads serial (tier medium); GPU path renders at 0.75x resolution (default for tier medium); text crisp on; startup: before run 243 ms | app setup 0.2 | event loop started 0.0 | resumed 41.3 | window created 0.1 | present ready 1.2 | accessibility and show 0.0 | tree built 19.7 | window ready 16.7 | until first draw 0.1 | app before-frame hooks 21.7 | first build and layout 27.5 | first raster and present 56.3 = 427.9 ms from process start`

| | Vieww CPU / Vieww GPU / Valdi |
|---|---|
| cold start (ms) | **432** / 480 / – |
| memory after the run, PSS (MB) | 64.3 / **58.6** / – |
| APK (MB) | 159.4 / 159.4 / – |

| phase | presented fps | frame gap p95 (ms) | jank % | app work p95 (ms) | app wait p95 (ms) | CPU % |
|---|---|---|---|---|---|---|
| idle | 59.4 / 59.4 / – | – / – / – | **0.0** / 0.0 / – | 0.54 / **0.45** / – | **0.00** / 0.00 / – | 7.1 / **6.7** / – |
| scroll | 56.5 / 56.6 / – | – / – / – | **0.2** / 9.1 / – | **12.04** / 20.76 / – | 13.19 / **8.40** / – | 63.1 / **54.0** / – |
| sheet | 59.4 / 60.2 / – | – / – / – | **0.0** / 2.1 / – | **6.53** / 15.89 / – | 3.62 / **0.54** / – | 16.5 / **14.0** / – |


| event | app time (ms) | app wait (ms) | frames presented | CPU % |
|---|---|---|---|---|

### SM-A065M · upxcale · Android 15 · MT6769V/CZ · – · 60.0 Hz

Runs — vieww-cpu: PASS, vieww-gpu: PASS
- vieww-cpu frame rate: `window#primary reports 60.0Hz; frame budget follows it` · `performance hint on (target 16.67 ms)`
- vieww-gpu frame rate: `window#primary reports 60.0Hz; frame budget follows it` · `performance hint on (target 16.67 ms)`

_Firebase Test Lab (free): Vieww CPU and GPU only. Presented fps and jank come from the app's own frame log, as Test Lab has no compositor counts._
- vieww-cpu: `blur off (tier medium), fill off (tier medium), raster threads serial (tier medium); GPU path renders at 0.75x resolution (default for tier medium); text crisp on; startup: before run 220 ms | app setup 0.2 | event loop started 0.0 | resumed 42.0 | window created 0.1 | present ready 1.2 | accessibility and show 0.0 | tree built 121.4 | window ready 1.4 | until first draw 0.1 | app before-frame hooks 18.9 | first build and layout 12.6 | first raster and present 78.9 = 496.9 ms from process start`

| | Vieww CPU / Vieww GPU / Valdi |
|---|---|
| cold start (ms) | 501 / 506 / – |
| memory after the run, PSS (MB) | 179.0 / **94.1** / – |
| APK (MB) | 159.4 / 159.4 / – |

| phase | presented fps | frame gap p95 (ms) | jank % | app work p95 (ms) | app wait p95 (ms) | CPU % |
|---|---|---|---|---|---|---|
| idle | 0.2 / 0.2 / – | – / – / – | 50.0 / 50.0 / – | 0.34 / **0.29** / – | **0.00** / 0.00 / – | 0.2 / **0.1** / – |
| scroll | 54.3 / 55.2 / – | – / – / – | **1.8** / 13.3 / – | **21.32** / 33.36 / – | 9.95 / **0.34** / – | 102.9 / **83.3** / – |
| sheet | 38.1 / **50.6** / – | – / – / – | **4.6** / 11.3 / – | **5.43** / 35.47 / – | **0.00** / 0.21 / – | 52.6 / **22.0** / – |


| event | app time (ms) | app wait (ms) | frames presented | CPU % |
|---|---|---|---|---|

### SM-A065M · vavlt · Android 15 · MT6769V/CZ · – · 60.0 Hz

Runs — vieww-cpu: PASS, vieww-gpu: PASS
- vieww-cpu frame rate: `window#primary reports 60.0Hz; frame budget follows it` · `performance hint on (target 16.67 ms)`
- vieww-gpu frame rate: `window#primary reports 60.0Hz; frame budget follows it` · `performance hint on (target 16.67 ms)`

_Firebase Test Lab (free): Vieww CPU and GPU only. Presented fps and jank come from the app's own frame log, as Test Lab has no compositor counts._
- vieww-cpu: `blur off (tier medium), fill off (tier medium), raster threads serial (tier medium); GPU path renders at 0.75x resolution (default for tier medium); text crisp on; startup: before run 264 ms | app setup 0.5 | event loop started 0.0 | resumed 44.9 | window created 0.0 | present ready 0.7 | accessibility and show 0.0 | tree built 10.4 | window ready 12.6 | until first draw 0.2 | app before-frame hooks 21.3 | first build and layout 24.9 | first raster and present 106.5 = 486.2 ms from process start`

| | Vieww CPU / Vieww GPU / Valdi |
|---|---|
| cold start (ms) | 490 / **436** / – |
| memory after the run, PSS (MB) | 109.3 / 112.5 / – |
| APK (MB) | 159.4 / 159.4 / – |

| phase | presented fps | frame gap p95 (ms) | jank % | app work p95 (ms) | app wait p95 (ms) | CPU % |
|---|---|---|---|---|---|---|
| idle | 0.2 / 0.2 / – | – / – / – | 50.0 / 50.0 / – | 0.35 / **0.22** / – | **0.00** / 0.00 / – | 0.1 / **0.0** / – |
| scroll | 54.0 / **59.9** / – | – / – / – | 5.0 / **0.2** / – | 24.30 / **11.76** / – | 0.42 / **0.31** / – | 27.3 / **19.2** / – |
| sheet | 48.4 / **57.4** / – | – / – / – | 7.2 / **2.2** / – | 51.24 / **18.81** / – | 0.38 / **0.27** / – | 34.9 / **24.6** / – |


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
