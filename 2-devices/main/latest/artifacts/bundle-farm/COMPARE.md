# Valdi vs Vieww — Market Watch

bundle · run: https://github.com/tejakota/vieww_prod/actions/runs/51989427526 · 5dbbfaeb1d · Firebase Test Lab (free) · phases: scroll, sheet, idle

Same screen in both frameworks (identical data generator, tick rule and schedule; `cargo test -p market-watch` checks the data matches Valdi's). Cells read **Vieww CPU / Vieww GPU / Valdi**; the clearly best of three (by 5% or more) is bold.

## Phones (Firebase Test Lab)

### SM-A065M · snapsearch · Android 15 · MT6769V/CZ · – · 60.0 Hz

Runs — vieww-cpu: PASS, vieww-gpu: PASS
- vieww-cpu frame rate: `window#primary reports 60.0Hz; frame budget follows it` · `performance hint on (target 16.67 ms)`
- vieww-gpu frame rate: `window#primary reports 60.0Hz; frame budget follows it` · `performance hint on (target 16.67 ms)`

_Firebase Test Lab (free): Vieww CPU and GPU only. Presented fps and jank come from the app's own frame log, as Test Lab has no compositor counts._
- vieww-cpu: `blur off (tier medium), fill off (tier medium), raster threads serial (tier medium); GPU path renders at 0.75x resolution (default for tier medium); text crisp on; startup: before run 628 ms | app setup 3.2 | event loop started 0.0 | resumed 97.6 | window created 0.1 | present ready 25.4 | accessibility and show 0.0 | tree built 271.4 | window ready 17.2 | until first draw 1.3 | app before-frame hooks 153.3 | first build and layout 59.0 | first raster and present 351.0 = 1608.0 ms from process start`

| | Vieww CPU / Vieww GPU / Valdi |
|---|---|
| cold start (ms) | **1632** / 1896 / – |
| memory after the run, PSS (MB) | 174.2 / 168.1 / – |
| APK (MB) | 159.4 / 159.4 / – |

| phase | presented fps | frame gap p95 (ms) | jank % | app work p95 (ms) | app wait p95 (ms) | CPU % |
|---|---|---|---|---|---|---|
| idle | 0.2 / 0.2 / – | – / – / – | 50.0 / 50.0 / – | **3.63** / 8.38 / – | **0.00** / 0.00 / – | 91.9 / 95.9 / – |
| scroll | 20.1 / **26.6** / – | – / – / – | 77.1 / **54.4** / – | 101.66 / **56.62** / – | 1.11 / **0.51** / – | **127.5** / 179.1 / – |
| sheet | 49.0 / **57.7** / – | – / – / – | 7.1 / **1.3** / – | 17.88 / **13.93** / – | **0.00** / 0.00 / – | 130.4 / 134.3 / – |


| event | app time (ms) | app wait (ms) | frames presented | CPU % |
|---|---|---|---|---|

### SM-A065M · soma · Android 15 · MT6769V/CZ · – · 60.0 Hz

Runs — vieww-cpu: PASS, vieww-gpu: PASS
- vieww-cpu frame rate: `window#primary reports 60.0Hz; frame budget follows it` · `performance hint on (target 16.67 ms)`
- vieww-gpu frame rate: `window#primary reports 60.0Hz; frame budget follows it` · `performance hint on (target 16.67 ms)`

_Firebase Test Lab (free): Vieww CPU and GPU only. Presented fps and jank come from the app's own frame log, as Test Lab has no compositor counts._
- vieww-cpu: `blur off (tier medium), fill off (tier medium), raster threads serial (tier medium); GPU path renders at 0.75x resolution (default for tier medium); text crisp on; startup: before run 245 ms | app setup 0.3 | event loop started 0.0 | resumed 66.2 | window created 0.1 | present ready 0.7 | accessibility and show 0.0 | tree built 199.5 | window ready 1.7 | until first draw 0.1 | app before-frame hooks 20.3 | first build and layout 58.2 | first raster and present 81.2 = 673.6 ms from process start`

| | Vieww CPU / Vieww GPU / Valdi |
|---|---|
| cold start (ms) | 677 / **582** / – |
| memory after the run, PSS (MB) | 124.8 / **103.8** / – |
| APK (MB) | 159.4 / 159.4 / – |

| phase | presented fps | frame gap p95 (ms) | jank % | app work p95 (ms) | app wait p95 (ms) | CPU % |
|---|---|---|---|---|---|---|
| idle | 0.2 / 0.2 / – | – / – / – | 50.0 / 50.0 / – | 0.50 / **0.22** / – | **0.00** / 0.00 / – | 0.3 / **0.1** / – |
| scroll | 36.7 / **40.3** / – | – / – / – | 16.1 / **12.9** / – | 86.30 / **73.43** / – | 0.40 / **0.23** / – | 52.9 / **46.5** / – |
| sheet | 15.1 / **33.3** / – | – / – / – | 68.3 / **31.6** / – | 108.86 / **70.65** / – | 0.41 / **0.25** / – | 100.6 / **64.8** / – |


| event | app time (ms) | app wait (ms) | frames presented | CPU % |
|---|---|---|---|---|

### SM-A065M · three · Android 15 · MT6769V/CZ · – · 60.0 Hz

Runs — vieww-cpu: PASS, vieww-gpu: PASS
- vieww-cpu frame rate: `window#primary reports 60.0Hz; frame budget follows it` · `performance hint on (target 16.67 ms)`
- vieww-gpu frame rate: `window#primary reports 60.0Hz; frame budget follows it` · `performance hint on (target 16.67 ms)`

_Firebase Test Lab (free): Vieww CPU and GPU only. Presented fps and jank come from the app's own frame log, as Test Lab has no compositor counts._
- vieww-cpu: `blur off (tier medium), fill off (tier medium), raster threads serial (tier medium); GPU path renders at 0.75x resolution (default for tier medium); text crisp on; startup: before run 219 ms | app setup 0.1 | event loop started 0.0 | resumed 32.5 | window created 0.1 | present ready 1.3 | accessibility and show 0.0 | tree built 252.9 | window ready 260.1 | until first draw 0.2 | app before-frame hooks 52.3 | first build and layout 18.3 | first raster and present 60.4 = 897.3 ms from process start`

| | Vieww CPU / Vieww GPU / Valdi |
|---|---|
| cold start (ms) | 902 / **712** / – |
| memory after the run, PSS (MB) | 84.6 / **69.6** / – |
| APK (MB) | 159.4 / 159.4 / – |

| phase | presented fps | frame gap p95 (ms) | jank % | app work p95 (ms) | app wait p95 (ms) | CPU % |
|---|---|---|---|---|---|---|
| idle | 36.1 / **48.0** / – | – / – / – | 77.9 / **11.0** / – | 15.43 / **4.93** / – | 0.57 / **0.28** / – | **174.1** / 201.3 / – |
| scroll | 28.6 / **35.8** / – | – / – / – | 79.4 / **41.4** / – | 19.36 / **5.72** / – | 0.60 / **0.29** / – | **181.6** / 196.0 / – |
| sheet | 35.1 / **47.3** / – | – / – / – | 77.0 / **14.3** / – | 20.35 / **5.38** / – | 0.55 / **0.30** / – | **179.6** / 196.8 / – |


| event | app time (ms) | app wait (ms) | frames presented | CPU % |
|---|---|---|---|---|

### SM-A065M · twin · Android 15 · MT6769V/CZ · – · 60.0 Hz

Runs — vieww-cpu: PASS, vieww-gpu: PASS
- vieww-cpu frame rate: `window#primary reports 60.0Hz; frame budget follows it` · `performance hint on (target 16.67 ms)`
- vieww-gpu frame rate: `window#primary reports 60.0Hz; frame budget follows it` · `performance hint on (target 16.67 ms)`

_Firebase Test Lab (free): Vieww CPU and GPU only. Presented fps and jank come from the app's own frame log, as Test Lab has no compositor counts._
- vieww-cpu: `blur off (tier medium), fill off (tier medium), raster threads serial (tier medium); GPU path renders at 0.75x resolution (default for tier medium); text crisp on; startup: before run 221 ms | app setup 0.2 | event loop started 0.0 | resumed 35.7 | window created 0.0 | present ready 1.4 | accessibility and show 0.0 | tree built 19.0 | window ready 1.5 | until first draw 0.1 | app before-frame hooks 22.0 | first build and layout 42.1 | first raster and present 55.5 = 398.3 ms from process start`

| | Vieww CPU / Vieww GPU / Valdi |
|---|---|
| cold start (ms) | **402** / 442 / – |
| memory after the run, PSS (MB) | 57.8 / **50.7** / – |
| APK (MB) | 159.4 / 159.4 / – |

| phase | presented fps | frame gap p95 (ms) | jank % | app work p95 (ms) | app wait p95 (ms) | CPU % |
|---|---|---|---|---|---|---|
| idle | 59.3 / 59.3 / – | – / – / – | **0.0** / 0.0 / – | 0.51 / **0.43** / – | **0.00** / 0.00 / – | 6.9 / **6.3** / – |
| scroll | 56.3 / 56.6 / – | – / – / – | **1.2** / 8.8 / – | **11.34** / 21.67 / – | 13.21 / **8.06** / – | 64.2 / **52.8** / – |
| sheet | 59.6 / 59.8 / – | – / – / – | **0.0** / 2.5 / – | **7.95** / 14.55 / – | 0.93 / **0.72** / – | 18.5 / **13.2** / – |


| event | app time (ms) | app wait (ms) | frames presented | CPU % |
|---|---|---|---|---|

### SM-A065M · upxcale · Android 15 · MT6769V/CZ · – · 60.0 Hz

Runs — vieww-cpu: PASS, vieww-gpu: PASS
- vieww-cpu frame rate: `window#primary reports 60.0Hz; frame budget follows it` · `performance hint on (target 16.67 ms)`
- vieww-gpu frame rate: `window#primary reports 60.0Hz; frame budget follows it` · `performance hint on (target 16.67 ms)`

_Firebase Test Lab (free): Vieww CPU and GPU only. Presented fps and jank come from the app's own frame log, as Test Lab has no compositor counts._
- vieww-cpu: `blur off (tier medium), fill off (tier medium), raster threads serial (tier medium); GPU path renders at 0.75x resolution (default for tier medium); text crisp on; startup: before run 667 ms | app setup 0.4 | event loop started 0.0 | resumed 120.5 | window created 5.6 | present ready 10.7 | accessibility and show 0.0 | tree built 297.5 | window ready 1.9 | until first draw 0.1 | app before-frame hooks 30.5 | first build and layout 18.7 | first raster and present 121.8 = 1275.0 ms from process start`

| | Vieww CPU / Vieww GPU / Valdi |
|---|---|
| cold start (ms) | 1290 / **814** / – |
| memory after the run, PSS (MB) | 154.2 / **136.3** / – |
| APK (MB) | 159.4 / 159.4 / – |

| phase | presented fps | frame gap p95 (ms) | jank % | app work p95 (ms) | app wait p95 (ms) | CPU % |
|---|---|---|---|---|---|---|
| idle | 0.2 / 0.2 / – | – / – / – | 50.0 / 50.0 / – | 0.30 / **0.12** / – | **0.00** / 0.00 / – | 0.1 / 0.1 / – |
| scroll | 43.8 / **53.0** / – | – / – / – | 25.9 / **14.8** / – | 37.92 / **32.30** / – | 9.17 / **0.34** / – | 79.5 / 76.1 / – |
| sheet | 38.4 / 40.2 / – | – / – / – | **4.5** / 7.5 / – | **3.74** / 37.25 / – | **0.00** / 0.23 / – | 48.8 / **33.5** / – |


| event | app time (ms) | app wait (ms) | frames presented | CPU % |
|---|---|---|---|---|

### SM-A065M · vavlt · Android 15 · MT6769V/CZ · – · 60.0 Hz

Runs — vieww-cpu: PASS, vieww-gpu: PASS
- vieww-cpu frame rate: `window#primary reports 60.0Hz; frame budget follows it` · `performance hint on (target 16.67 ms)`
- vieww-gpu frame rate: `window#primary reports 60.0Hz; frame budget follows it` · `performance hint on (target 16.67 ms)`

_Firebase Test Lab (free): Vieww CPU and GPU only. Presented fps and jank come from the app's own frame log, as Test Lab has no compositor counts._
- vieww-cpu: `blur off (tier medium), fill off (tier medium), raster threads serial (tier medium); GPU path renders at 0.75x resolution (default for tier medium); text crisp on; startup: before run 216 ms | app setup 0.1 | event loop started 0.0 | resumed 35.7 | window created 0.0 | present ready 0.8 | accessibility and show 0.0 | tree built 8.5 | window ready 1.8 | until first draw 0.1 | app before-frame hooks 39.2 | first build and layout 23.9 | first raster and present 132.3 = 458.2 ms from process start`

| | Vieww CPU / Vieww GPU / Valdi |
|---|---|
| cold start (ms) | 463 / **410** / – |
| memory after the run, PSS (MB) | **102.3** / 110.2 / – |
| APK (MB) | 159.4 / 159.4 / – |

| phase | presented fps | frame gap p95 (ms) | jank % | app work p95 (ms) | app wait p95 (ms) | CPU % |
|---|---|---|---|---|---|---|
| idle | 0.2 / 0.2 / – | – / – / – | 50.0 / 50.0 / – | 0.34 / **0.27** / – | **0.00** / 0.00 / – | 0.1 / 0.1 / – |
| scroll | 54.2 / **59.7** / – | – / – / – | 4.0 / **0.5** / – | 23.24 / **10.82** / – | 0.41 / **0.25** / – | 26.4 / **18.2** / – |
| sheet | 48.0 / **56.6** / – | – / – / – | 7.3 / **3.1** / – | 49.56 / **16.79** / – | 0.37 / **0.25** / – | 34.5 / **24.8** / – |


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
