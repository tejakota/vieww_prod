# Valdi vs Vieww — Market Watch

bundle · run: https://github.com/tejakota/vieww_prod/actions/runs/51915916933 · 62a8a7a146 · Firebase Test Lab (free) · phases: scroll, sheet, idle

Same screen in both frameworks (identical data generator, tick rule and schedule; `cargo test -p market-watch` checks the data matches Valdi's). Cells read **Vieww CPU / Vieww GPU / Valdi**; the clearly best of three (by 5% or more) is bold.

## Phones (Firebase Test Lab)

### SM-A065M · snapsearch · Android 15 · MT6769V/CZ · – · ? Hz

Runs — vieww-cpu: PASS, vieww-gpu: PASS
- vieww-cpu frame rate: `window#primary reports 60.0Hz; frame budget follows it` · `performance hint on (target 16.67 ms)`
- vieww-gpu frame rate: `window#primary reports 60.0Hz; frame budget follows it` · `performance hint on (target 16.67 ms)`

_Firebase Test Lab (free): Vieww CPU and GPU only. Presented fps and jank come from the app's own frame log, as Test Lab has no compositor counts._
- vieww-cpu: `blur off (tier medium), fill off (tier medium), raster threads serial (tier medium); startup: before run 482 ms | app setup 2.2 | event loop started 0.0 | resumed 82.0 | window created 0.1 | present ready 7.7 | accessibility and show 0.0 | tree built 45327.0 | window ready 4.8 | until first draw 0.6 | app before-frame hooks 52.2 | first build and layout 70.1 | first raster and present 134.8 = 46163.5 ms from process start`

| | Vieww CPU / Vieww GPU / Valdi |
|---|---|
| cold start (ms) | 46171 / **41744** / – |
| memory after the run, PSS (MB) | **102.8** / 113.4 / – |
| APK (MB) | 159.1 / 159.1 / – |

| phase | presented fps | frame gap p95 (ms) | jank % | app work p95 (ms) | app wait p95 (ms) | CPU % |
|---|---|---|---|---|---|---|


| event | app time (ms) | app wait (ms) | frames presented | CPU % |
|---|---|---|---|---|

### SM-A065M · soma · Android 15 · MT6769V/CZ · – · 60.0 Hz

Runs — vieww-cpu: PASS, vieww-gpu: PASS
- vieww-cpu frame rate: `window#primary reports 60.0Hz; frame budget follows it` · `performance hint on (target 16.67 ms)`
- vieww-gpu frame rate: `window#primary reports 60.0Hz; frame budget follows it` · `performance hint on (target 16.67 ms)`

_Firebase Test Lab (free): Vieww CPU and GPU only. Presented fps and jank come from the app's own frame log, as Test Lab has no compositor counts._
- vieww-cpu: `blur off (tier medium), fill off (tier medium), raster threads serial (tier medium); startup: before run 239 ms | app setup 0.1 | event loop started 0.0 | resumed 41.0 | window created 0.1 | present ready 1.4 | accessibility and show 0.0 | tree built 189.3 | window ready 1.4 | until first draw 0.1 | app before-frame hooks 3.0 | first build and layout 64.4 | first raster and present 81.1 = 620.5 ms from process start`

| | Vieww CPU / Vieww GPU / Valdi |
|---|---|
| cold start (ms) | 624 / **563** / – |
| memory after the run, PSS (MB) | 134.2 / **117.4** / – |
| APK (MB) | 159.1 / 159.1 / – |

| phase | presented fps | frame gap p95 (ms) | jank % | app work p95 (ms) | app wait p95 (ms) | CPU % |
|---|---|---|---|---|---|---|
| idle | 15.2 / **40.4** / – | – / – / – | 99.3 / **1.7** / – | 47.52 / **20.48** / – | 0.42 / **0.37** / – | 75.0 / 73.2 / – |
| scroll | 29.6 / **36.4** / – | – / – / – | 19.9 / **13.4** / – | 118.03 / **88.37** / – | 0.40 / **0.23** / – | 63.8 / **53.6** / – |
| sheet | 10.8 / **23.0** / – | – / – / – | 97.7 / **48.4** / – | 135.75 / **114.53** / – | 0.60 / **0.36** / – | 100.5 / 98.4 / – |


| event | app time (ms) | app wait (ms) | frames presented | CPU % |
|---|---|---|---|---|

### SM-A065M · three · Android 15 · MT6769V/CZ · – · 60.0 Hz

Runs — vieww-cpu: PASS, vieww-gpu: PASS
- vieww-cpu frame rate: `window#primary reports 60.0Hz; frame budget follows it` · `performance hint on (target 16.67 ms)`
- vieww-gpu frame rate: `window#primary reports 60.0Hz; frame budget follows it` · `performance hint on (target 16.67 ms)`

_Firebase Test Lab (free): Vieww CPU and GPU only. Presented fps and jank come from the app's own frame log, as Test Lab has no compositor counts._
- vieww-cpu: `blur off (tier medium), fill off (tier medium), raster threads serial (tier medium); startup: before run 233 ms | app setup 0.2 | event loop started 0.0 | resumed 44.2 | window created 0.1 | present ready 1.3 | accessibility and show 0.0 | tree built 277.1 | window ready 247.2 | until first draw 0.2 | app before-frame hooks 43.8 | first build and layout 21.9 | first raster and present 62.3 = 931.0 ms from process start`

| | Vieww CPU / Vieww GPU / Valdi |
|---|---|
| cold start (ms) | 936 / **769** / – |
| memory after the run, PSS (MB) | 85.7 / **75.4** / – |
| APK (MB) | 159.1 / 159.1 / – |

| phase | presented fps | frame gap p95 (ms) | jank % | app work p95 (ms) | app wait p95 (ms) | CPU % |
|---|---|---|---|---|---|---|
| idle | 19.3 / **22.6** / – | – / – / – | 99.5 / 99.6 / – | 22.31 / **8.23** / – | 0.54 / **0.36** / – | **255.7** / 277.2 / – |
| scroll | 14.9 / **16.5** / – | – / – / – | 99.0 / 99.1 / – | 22.44 / **12.26** / – | 0.67 / **0.39** / – | 267.5 / 277.0 / – |
| sheet | 19.5 / **22.3** / – | – / – / – | 98.7 / 98.9 / – | 23.06 / **8.27** / – | 0.55 / **0.38** / – | **259.4** / 275.3 / – |


| event | app time (ms) | app wait (ms) | frames presented | CPU % |
|---|---|---|---|---|

### SM-A065M · twin · Android 15 · MT6769V/CZ · – · 60.0 Hz

Runs — vieww-cpu: PASS, vieww-gpu: PASS
- vieww-cpu frame rate: `window#primary reports 60.0Hz; frame budget follows it` · `performance hint on (target 16.67 ms)`
- vieww-gpu frame rate: `window#primary reports 60.0Hz; frame budget follows it` · `performance hint on (target 16.67 ms)`

_Firebase Test Lab (free): Vieww CPU and GPU only. Presented fps and jank come from the app's own frame log, as Test Lab has no compositor counts._
- vieww-cpu: `blur off (tier medium), fill off (tier medium), raster threads serial (tier medium); startup: before run 234 ms | app setup 0.1 | event loop started 0.0 | resumed 34.1 | window created 0.0 | present ready 1.2 | accessibility and show 0.0 | tree built 19.0 | window ready 2.8 | until first draw 0.1 | app before-frame hooks 3.7 | first build and layout 54.5 | first raster and present 63.1 = 412.4 ms from process start`

| | Vieww CPU / Vieww GPU / Valdi |
|---|---|
| cold start (ms) | 418 / 433 / – |
| memory after the run, PSS (MB) | 52.7 / 52.0 / – |
| APK (MB) | 159.1 / 159.1 / – |

| phase | presented fps | frame gap p95 (ms) | jank % | app work p95 (ms) | app wait p95 (ms) | CPU % |
|---|---|---|---|---|---|---|
| idle | 59.4 / 59.3 / – | – / – / – | **0.0** / 0.0 / – | 0.52 / **0.41** / – | **0.00** / 0.00 / – | 7.0 / **6.5** / – |
| scroll | 56.1 / 56.5 / – | – / – / – | **2.9** / 8.3 / – | **17.52** / 22.12 / – | 13.51 / **8.29** / – | 65.7 / **51.9** / – |
| sheet | 59.4 / 60.0 / – | – / – / – | **0.0** / 1.2 / – | **6.08** / 15.94 / – | 0.89 / **0.38** / – | 13.9 / **13.0** / – |


| event | app time (ms) | app wait (ms) | frames presented | CPU % |
|---|---|---|---|---|

### SM-A065M · upxcale · Android 15 · MT6769V/CZ · – · 60.0 Hz

Runs — vieww-cpu: PASS, vieww-gpu: PASS
- vieww-cpu frame rate: `window#primary reports 60.0Hz; frame budget follows it` · `performance hint on (target 16.67 ms)`
- vieww-gpu frame rate: `window#primary reports 60.0Hz; frame budget follows it` · `performance hint on (target 16.67 ms)`

_Firebase Test Lab (free): Vieww CPU and GPU only. Presented fps and jank come from the app's own frame log, as Test Lab has no compositor counts._
- vieww-cpu: `blur off (tier medium), fill off (tier medium), raster threads serial (tier medium); startup: before run 242 ms | app setup 0.2 | event loop started 0.0 | resumed 41.3 | window created 0.0 | present ready 2.5 | accessibility and show 0.0 | tree built 106.6 | window ready 1.4 | until first draw 0.1 | app before-frame hooks 3.2 | first build and layout 12.2 | first raster and present 93.6 = 502.9 ms from process start`

| | Vieww CPU / Vieww GPU / Valdi |
|---|---|
| cold start (ms) | 507 / 518 / – |
| memory after the run, PSS (MB) | 163.0 / **82.2** / – |
| APK (MB) | 159.1 / 159.1 / – |

| phase | presented fps | frame gap p95 (ms) | jank % | app work p95 (ms) | app wait p95 (ms) | CPU % |
|---|---|---|---|---|---|---|
| idle | 0.4 / **0.8** / – | – / – / – | **75.0** / 87.5 / – | 0.59 / **0.33** / – | **0.00** / 0.00 / – | **0.2** / 0.3 / – |
| scroll | 38.7 / **55.1** / – | – / – / – | 47.9 / **12.3** / – | 36.36 / **32.74** / – | 2.47 / **0.35** / – | 106.1 / **83.1** / – |
| sheet | 40.2 / **50.6** / – | – / – / – | **3.7** / 12.3 / – | **2.29** / 35.33 / – | **0.00** / 0.27 / – | 40.4 / **22.2** / – |


| event | app time (ms) | app wait (ms) | frames presented | CPU % |
|---|---|---|---|---|

### SM-A065M · vavlt · Android 15 · MT6769V/CZ · – · 60.0 Hz

Runs — vieww-cpu: PASS, vieww-gpu: PASS
- vieww-cpu frame rate: `window#primary reports 60.0Hz; frame budget follows it` · `performance hint on (target 16.67 ms)`
- vieww-gpu frame rate: `window#primary reports 60.0Hz; frame budget follows it` · `performance hint on (target 16.67 ms)`

_Firebase Test Lab (free): Vieww CPU and GPU only. Presented fps and jank come from the app's own frame log, as Test Lab has no compositor counts._
- vieww-cpu: `blur off (tier medium), fill off (tier medium), raster threads serial (tier medium); startup: before run 235 ms | app setup 0.1 | event loop started 0.0 | resumed 38.5 | window created 0.1 | present ready 1.3 | accessibility and show 0.0 | tree built 15.6 | window ready 20.0 | until first draw 0.1 | app before-frame hooks 8.2 | first build and layout 29.1 | first raster and present 103.7 = 451.5 ms from process start`

| | Vieww CPU / Vieww GPU / Valdi |
|---|---|
| cold start (ms) | **455** / 495 / – |
| memory after the run, PSS (MB) | 103.1 / **68.0** / – |
| APK (MB) | 159.1 / 159.1 / – |

| phase | presented fps | frame gap p95 (ms) | jank % | app work p95 (ms) | app wait p95 (ms) | CPU % |
|---|---|---|---|---|---|---|
| idle | 0.2 / 0.2 / – | – / – / – | 50.0 / 50.0 / – | 0.50 / **0.35** / – | **0.00** / 0.00 / – | 0.1 / 0.1 / – |
| scroll | 54.2 / **59.7** / – | – / – / – | 4.5 / **0.0** / – | 23.70 / **11.45** / – | 0.41 / **0.27** / – | 26.0 / **19.5** / – |
| sheet | 47.8 / **55.8** / – | – / – / – | 6.3 / **4.5** / – | 59.03 / **23.41** / – | 0.37 / **0.19** / – | 31.0 / **26.2** / – |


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
