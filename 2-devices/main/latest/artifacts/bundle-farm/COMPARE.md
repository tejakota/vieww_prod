# Valdi vs Vieww — Market Watch

bundle · run: https://github.com/tejakota/vieww_prod/actions/runs/52809276437 · 5438592636 · Firebase Test Lab (free) · phases: scroll, sheet, idle

Same screen in both frameworks (identical data generator, tick rule and schedule; each app's tests check its data against the same rows). Cells read **Vieww CPU / Vieww GPU / Valdi**; the clearly best of them (by 5% or more) is bold.

## Phones (Firebase Test Lab)

### SM-A047F · snapsearch · Android 14 · Exynos 850 · – · 90.0 Hz

Runs — vieww-cpu: PASS, vieww-gpu: PASS
- vieww-cpu frame rate: `window#primary reports 90.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 11.11 ms)` · `window#primary asks for 90 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)` · `window#primary frame rate 90 -> 60 Hz on a 90 Hz panel; paced by the window; last 90 frames: 12 missed a vsync at 90 Hz; own work p50 5.99 / p95 20.73 ms against the panel's 11.11 ms`
- vieww-gpu frame rate: `window#primary reports 90.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 11.11 ms)` · `window#primary asks for 90 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)` · `window#primary frame rate 90 -> 60 Hz on a 90 Hz panel; paced by the window; last 90 frames: 42 missed a vsync at 90 Hz; own work p50 14.70 / p95 35.17 ms against the panel's 11.11 ms`

_Firebase Test Lab (free): Vieww CPU and GPU only. Presented fps and jank come from each app's own frame log, as Test Lab has no compositor counts._
- vieww-cpu: `blur off (tier medium), fill off (tier medium), raster threads serial (tier medium); GPU path at full resolution; text crisp on; startup: before run 534 ms | app setup 0.4 | event loop started 0.0 | resumed 87.4 | window created 0.1 | present ready 1.8 | accessibility and show 0.0 | tree built 199.2 | window ready 9.0 | until first draw 1.1 | app before-frame hooks 22.3 | first build and layout 261.7 | first raster and present 227.5 = 1344.9 ms from process start`

| | Vieww CPU / Vieww GPU / Valdi |
|---|---|
| cold start (ms) | **1361** / 2596 / – |
| memory after the run, PSS (MB) | 188.0 / **163.5** / – |
| APK (MB) | 161.5 / 161.5 / – |

| phase | presented fps | frame gap p95 (ms) | jank % | app work p95 (ms) | app wait p95 (ms) | CPU % |
|---|---|---|---|---|---|---|
| idle | 0.2 / 0.2 / – | – / – / – | 50.0 / 50.0 / – | **6.18** / 7.13 / – | **0.00** / 0.00 / – | 96.0 / 99.7 / – |
| scroll | 23.9 / **33.5** / – | – / – / – | 87.3 / **53.1** / – | 90.13 / **62.44** / – | 0.58 / **0.33** / – | 193.5 / 195.3 / – |
| sheet | 59.2 / 61.0 / – | – / – / – | **29.1** / 47.5 / – | 22.61 / **17.84** / – | **0.00** / 0.13 / – | 154.2 / 149.7 / – |


| event | app time (ms) | app wait (ms) | frames presented | CPU % |
|---|---|---|---|---|

### SM-A047F · soma · Android 14 · Exynos 850 · – · 90.0 Hz

Runs — vieww-cpu: PASS, vieww-gpu: PASS
- vieww-cpu frame rate: `window#primary reports 90.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 11.11 ms)` · `window#primary asks for 90 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)` · `window#primary frame rate 90 -> 60 Hz on a 90 Hz panel; paced by the window; last 90 frames: 12 missed a vsync at 90 Hz; own work p50 0.40 / p95 90.87 ms against the panel's 11.11 ms` · `window#primary frame rate 60 -> 90 Hz on a 90 Hz panel; paced by the window; last 90 frames: 60 missed a vsync at 60 Hz; own work p50 0.50 / p95 170.54 ms against the panel's 11.11 ms; probing the panel's rate`
- vieww-gpu frame rate: `window#primary reports 90.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 11.11 ms)` · `window#primary asks for 90 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)` · `window#primary frame rate 90 -> 60 Hz on a 90 Hz panel; paced by the window; last 90 frames: 12 missed a vsync at 90 Hz; own work p50 0.28 / p95 141.63 ms against the panel's 11.11 ms`

_Firebase Test Lab (free): Vieww CPU and GPU only. Presented fps and jank come from each app's own frame log, as Test Lab has no compositor counts._
- vieww-cpu: `blur off (tier medium), fill off (tier medium), raster threads serial (tier medium); GPU path at full resolution; text crisp on; startup: before run 315 ms | app setup 0.4 | event loop started 0.0 | resumed 48.9 | window created 0.1 | present ready 1.4 | accessibility and show 0.0 | tree built 200.3 | window ready 1.8 | until first draw 0.1 | app before-frame hooks 18.5 | first build and layout 41.4 | first raster and present 103.5 = 731.0 ms from process start`

| | Vieww CPU / Vieww GPU / Valdi |
|---|---|
| cold start (ms) | 736 / 746 / – |
| memory after the run, PSS (MB) | 118.4 / **93.0** / – |
| APK (MB) | 161.5 / 161.5 / – |

| phase | presented fps | frame gap p95 (ms) | jank % | app work p95 (ms) | app wait p95 (ms) | CPU % |
|---|---|---|---|---|---|---|
| idle | 4.7 / 4.6 / – | – / – / – | 98.0 / 95.7 / – | 99.42 / **0.46** / – | 0.52 / **0.00** / – | 7.5 / **0.6** / – |
| scroll | 48.3 / **50.8** / – | – / – / – | 20.3 / 20.4 / – | 77.19 / **61.57** / – | 0.47 / **0.14** / – | 104.5 / 103.6 / – |
| sheet | 7.2 / **35.4** / – | – / – / – | 96.6 / **63.8** / – | 177.14 / **65.44** / – | 0.60 / **0.16** / – | 121.0 / **92.8** / – |


| event | app time (ms) | app wait (ms) | frames presented | CPU % |
|---|---|---|---|---|

### SM-A047F · three · Android 14 · Exynos 850 · – · 90.0 Hz

Runs — vieww-cpu: PASS, vieww-gpu: PASS
- vieww-cpu frame rate: `window#primary reports 90.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 11.11 ms)` · `window#primary asks for 90 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)` · `window#primary frame rate 90 -> 60 Hz on a 90 Hz panel; paced by the window; last 90 frames: 94 missed a vsync at 90 Hz; own work p50 24.67 / p95 29.40 ms against the panel's 11.11 ms`
- vieww-gpu frame rate: `window#primary reports 90.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 11.11 ms)` · `window#primary asks for 90 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)` · `window#primary frame rate 90 -> 60 Hz on a 90 Hz panel; paced by the window; last 90 frames: 178 missed a vsync at 90 Hz; own work p50 10.12 / p95 11.09 ms against the panel's 11.11 ms` · `window#primary frame rate 60 -> 90 Hz on a 90 Hz panel; paced by the window; last 90 frames: 87 missed a vsync at 60 Hz; own work p50 10.05 / p95 10.90 ms against the panel's 11.11 ms; probing the panel's rate`

_Firebase Test Lab (free): Vieww CPU and GPU only. Presented fps and jank come from each app's own frame log, as Test Lab has no compositor counts._
- vieww-cpu: `blur off (tier medium), fill off (tier medium), raster threads serial (tier medium); GPU path at full resolution; text crisp on; startup: before run 309 ms | app setup 0.2 | event loop started 0.0 | resumed 48.8 | window created 0.1 | present ready 1.1 | accessibility and show 0.0 | tree built 402.8 | window ready 305.9 | until first draw 0.2 | app before-frame hooks 62.8 | first build and layout 17.0 | first raster and present 68.2 = 1216.1 ms from process start`

| | Vieww CPU / Vieww GPU / Valdi |
|---|---|
| cold start (ms) | 1222 / **904** / – |
| memory after the run, PSS (MB) | 86.8 / **63.1** / – |
| APK (MB) | 161.5 / 161.5 / – |

| phase | presented fps | frame gap p95 (ms) | jank % | app work p95 (ms) | app wait p95 (ms) | CPU % |
|---|---|---|---|---|---|---|
| idle | 18.2 / **30.4** / – | – / – / – | 99.5 / 99.7 / – | 29.40 / **5.13** / – | 0.60 / **0.22** / – | **146.0** / 187.6 / – |
| scroll | 18.5 / **22.9** / – | – / – / – | 99.2 / 99.4 / – | **30.18** / 43.80 / – | 0.59 / **0.27** / – | **161.5** / 174.3 / – |
| sheet | 19.3 / **29.8** / – | – / – / – | 98.7 / 99.2 / – | 34.16 / **5.33** / – | 0.61 / **0.24** / – | **156.9** / 180.7 / – |


| event | app time (ms) | app wait (ms) | frames presented | CPU % |
|---|---|---|---|---|

### SM-A047F · travelnn · Android 14 · Exynos 850 · – · 90.0 Hz

Runs — vieww-cpu: PASS, vieww-gpu: PASS
- vieww-cpu frame rate: `window#primary reports 90.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 11.11 ms)` · `window#primary asks for 90 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)`
- vieww-gpu frame rate: `window#primary reports 90.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 11.11 ms)` · `window#primary asks for 90 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)`

_Firebase Test Lab (free): Vieww CPU and GPU only. Presented fps and jank come from each app's own frame log, as Test Lab has no compositor counts._
- vieww-cpu: `blur off (tier medium), fill off (tier medium), raster threads serial (tier medium); GPU path at full resolution; text crisp on; startup: before run 278 ms | app setup 0.2 | event loop started 0.0 | resumed 53.2 | window created 0.1 | present ready 1.3 | accessibility and show 0.0 | tree built 90.6 | window ready 1.9 | until first draw 0.2 | app before-frame hooks 18.4 | first build and layout 36.4 | first raster and present 95.0 = 574.7 ms from process start`

| | Vieww CPU / Vieww GPU / Valdi |
|---|---|
| cold start (ms) | **580** / 624 / – |
| memory after the run, PSS (MB) | 75.2 / **69.2** / – |
| APK (MB) | 161.5 / 161.5 / – |

| phase | presented fps | frame gap p95 (ms) | jank % | app work p95 (ms) | app wait p95 (ms) | CPU % |
|---|---|---|---|---|---|---|
| idle | **4.7** / 4.4 / – | – / – / – | 97.9 / 97.7 / – | 0.88 / **0.43** / – | **0.00** / 0.00 / – | 0.9 / **0.7** / – |
| scroll | **86.2** / 78.9 / – | – / – / – | **1.1** / 2.8 / – | 11.70 / 11.65 / – | **0.76** / 5.63 / – | 90.3 / 88.0 / – |
| sheet | 84.3 / 87.8 / – | – / – / – | 2.4 / **0.9** / – | 3.45 / **0.65** / – | **0.00** / 0.00 / – | 26.0 / **14.2** / – |


| event | app time (ms) | app wait (ms) | frames presented | CPU % |
|---|---|---|---|---|

### SM-A047F · twin · Android 14 · Exynos 850 · – · 90.0 Hz

Runs — vieww-cpu: PASS, vieww-gpu: PASS
- vieww-cpu frame rate: `window#primary reports 90.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 11.11 ms)` · `window#primary asks for 90 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)`
- vieww-gpu frame rate: `window#primary reports 90.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 11.11 ms)` · `window#primary asks for 90 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)`

_Firebase Test Lab (free): Vieww CPU and GPU only. Presented fps and jank come from each app's own frame log, as Test Lab has no compositor counts._
- vieww-cpu: `blur off (tier medium), fill off (tier medium), raster threads serial (tier medium); GPU path at full resolution; text crisp on; startup: before run 285 ms | app setup 0.2 | event loop started 0.0 | resumed 56.5 | window created 0.2 | present ready 1.5 | accessibility and show 0.0 | tree built 77.1 | window ready 2.6 | until first draw 0.1 | app before-frame hooks 17.2 | first build and layout 40.7 | first raster and present 78.5 = 560.1 ms from process start`

| | Vieww CPU / Vieww GPU / Valdi |
|---|---|
| cold start (ms) | 566 / 593 / – |
| memory after the run, PSS (MB) | 52.7 / **42.5** / – |
| APK (MB) | 161.5 / 161.5 / – |

| phase | presented fps | frame gap p95 (ms) | jank % | app work p95 (ms) | app wait p95 (ms) | CPU % |
|---|---|---|---|---|---|---|
| idle | 4.5 / 4.7 / – | – / – / – | 97.8 / 97.9 / – | 0.44 / **0.34** / – | **0.00** / 0.00 / – | 0.8 / **0.7** / – |
| scroll | **86.6** / 80.7 / – | – / – / – | **1.7** / 2.5 / – | 9.95 / **8.92** / – | **4.55** / 8.97 / – | 80.7 / **69.2** / – |
| sheet | 89.6 / 90.8 / – | – / – / – | **0.0** / 0.3 / – | 6.33 / 6.62 / – | **0.53** / 5.40 / – | 22.0 / 21.3 / – |


| event | app time (ms) | app wait (ms) | frames presented | CPU % |
|---|---|---|---|---|

### SM-A047F · u · Android 14 · Exynos 850 · – · 90.0 Hz

Runs — vieww-cpu: PASS, vieww-gpu: PASS
- vieww-cpu frame rate: `window#primary reports 90.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 11.11 ms)` · `window#primary asks for 90 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)`
- vieww-gpu frame rate: `window#primary reports 90.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 11.11 ms)` · `window#primary asks for 90 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)` · `window#primary frame rate 90 -> 60 Hz on a 90 Hz panel; paced by the window; last 90 frames: 172 missed a vsync at 90 Hz; own work p50 38.25 / p95 60.72 ms against the panel's 11.11 ms` · `window#primary frame rate 60 -> 90 Hz on a 90 Hz panel; paced by the window; last 90 frames: 117 missed a vsync at 60 Hz; own work p50 38.34 / p95 39.20 ms against the panel's 11.11 ms; probing the panel's rate`

_Firebase Test Lab (free): Vieww CPU and GPU only. Presented fps and jank come from each app's own frame log, as Test Lab has no compositor counts._
- vieww-cpu: `blur off (tier medium), fill off (tier medium), raster threads serial (tier medium); GPU path at full resolution; text crisp on; startup: before run 307 ms | app setup 0.2 | event loop started 0.0 | resumed 64.5 | window created 0.1 | present ready 1.4 | accessibility and show 0.0 | tree built 128.4 | window ready 5.0 | until first draw 0.1 | app before-frame hooks 16.8 | first build and layout 33.5 | first raster and present 120.0 = 676.7 ms from process start`

| | Vieww CPU / Vieww GPU / Valdi |
|---|---|
| cold start (ms) | 681 / **598** / – |
| memory after the run, PSS (MB) | 114.8 / **57.2** / – |
| APK (MB) | 161.5 / 161.5 / – |

| phase | presented fps | frame gap p95 (ms) | jank % | app work p95 (ms) | app wait p95 (ms) | CPU % |
|---|---|---|---|---|---|---|
| idle | 3.5 / **26.0** / – | – / – / – | 97.4 / 99.6 / – | 272.85 / **39.08** / – | 0.57 / **0.23** / – | 93.2 / **56.7** / – |
| scroll | 12.5 / **37.5** / – | – / – / – | 72.8 / **54.5** / – | 234.32 / **70.92** / – | 0.48 / **0.32** / – | 98.7 / **66.9** / – |
| sheet | 3.3 / **24.0** / – | – / – / – | **92.3** / 99.0 / – | 379.30 / **54.88** / – | 0.52 / **0.22** / – | 101.2 / **55.7** / – |


| event | app time (ms) | app wait (ms) | frames presented | CPU % |
|---|---|---|---|---|

### SM-A047F · upxcale · Android 14 · Exynos 850 · – · 90.0 Hz

Runs — vieww-cpu: PASS, vieww-gpu: PASS
- vieww-cpu frame rate: `window#primary reports 90.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 11.11 ms)` · `window#primary asks for 90 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)` · `window#primary frame rate 90 -> 60 Hz on a 90 Hz panel; paced by the window; last 90 frames: 86 missed a vsync at 90 Hz; own work p50 24.60 / p95 484.11 ms against the panel's 11.11 ms` · `window#primary frame rate 60 -> 90 Hz on a 90 Hz panel; paced by the window; last 90 frames: 22 missed a vsync at 60 Hz; own work p50 0.39 / p95 0.67 ms against the panel's 11.11 ms; probing the panel's rate`
- vieww-gpu frame rate: `window#primary reports 90.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 11.11 ms)` · `window#primary asks for 90 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)`

_Firebase Test Lab (free): Vieww CPU and GPU only. Presented fps and jank come from each app's own frame log, as Test Lab has no compositor counts._
- vieww-cpu: `blur off (tier medium), fill off (tier medium), raster threads serial (tier medium); GPU path at full resolution; text crisp on; startup: before run 269 ms | app setup 0.4 | event loop started 0.0 | resumed 58.4 | window created 0.1 | present ready 1.1 | accessibility and show 0.0 | tree built 189.5 | window ready 1.9 | until first draw 0.1 | app before-frame hooks 16.5 | first build and layout 19.0 | first raster and present 118.3 = 674.5 ms from process start`

| | Vieww CPU / Vieww GPU / Valdi |
|---|---|
| cold start (ms) | **679** / 875 / – |
| memory after the run, PSS (MB) | 168.4 / **64.4** / – |
| APK (MB) | 161.5 / 161.5 / – |

| phase | presented fps | frame gap p95 (ms) | jank % | app work p95 (ms) | app wait p95 (ms) | CPU % |
|---|---|---|---|---|---|---|
| idle | **4.7** / 4.4 / – | – / – / – | 98.0 / 97.7 / – | 0.63 / **0.41** / – | **0.00** / 0.00 / – | 0.7 / **0.6** / – |
| scroll | 43.7 / **83.9** / – | – / – / – | 63.5 / **1.8** / – | 33.53 / **13.49** / – | 2.88 / **0.29** / – | 109.2 / **68.8** / – |
| sheet | 18.8 / **51.9** / – | – / – / – | 61.3 / **5.3** / – | 484.11 / **53.14** / – | 0.52 / **0.17** / – | 74.4 / **27.9** / – |


| event | app time (ms) | app wait (ms) | frames presented | CPU % |
|---|---|---|---|---|

### SM-A047F · vavlt · Android 14 · Exynos 850 · – · 90.0 Hz

Runs — vieww-cpu: PASS, vieww-gpu: PASS
- vieww-cpu frame rate: `window#primary reports 90.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 11.11 ms)` · `window#primary asks for 90 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)`
- vieww-gpu frame rate: `window#primary reports 90.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 11.11 ms)` · `window#primary asks for 90 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)`

_Firebase Test Lab (free): Vieww CPU and GPU only. Presented fps and jank come from each app's own frame log, as Test Lab has no compositor counts._
- vieww-cpu: `blur off (tier medium), fill off (tier medium), raster threads serial (tier medium); GPU path at full resolution; text crisp on; startup: before run 279 ms | app setup 0.3 | event loop started 0.0 | resumed 50.0 | window created 0.1 | present ready 2.0 | accessibility and show 0.0 | tree built 19.6 | window ready 12.6 | until first draw 1.3 | app before-frame hooks 38.4 | first build and layout 23.4 | first raster and present 137.7 = 564.2 ms from process start`

| | Vieww CPU / Vieww GPU / Valdi |
|---|---|
| cold start (ms) | 570 / 582 / – |
| memory after the run, PSS (MB) | 108.2 / **45.7** / – |
| APK (MB) | 161.5 / 161.5 / – |

| phase | presented fps | frame gap p95 (ms) | jank % | app work p95 (ms) | app wait p95 (ms) | CPU % |
|---|---|---|---|---|---|---|
| idle | 0.2 / 0.2 / – | – / – / – | 50.0 / 50.0 / – | 0.48 / **0.23** / – | **0.00** / 0.00 / – | 0.1 / **0.0** / – |
| scroll | 85.1 / 84.6 / – | – / – / – | **0.5** / 0.8 / – | 1.44 / **1.31** / – | **0.00** / 0.00 / – | 18.2 / 17.4 / – |
| sheet | 63.0 / **68.1** / – | – / – / – | **3.2** / 4.4 / – | **0.70** / 0.87 / – | **0.00** / 0.00 / – | 39.2 / **28.8** / – |


| event | app time (ms) | app wait (ms) | frames presented | CPU % |
|---|---|---|---|---|

### SM-A356E · snapsearch · Android 16 · s5e8835 · – · 120.0 Hz

Runs — vieww-cpu: PASS, vieww-gpu: PASS
- vieww-cpu frame rate: `window#primary reports 120.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 8.33 ms)` · `window#primary asks for 120 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)` · `window#primary frame rate 120 -> 60 Hz on a 120 Hz panel; paced by the window; last 120 frames: 50 missed a vsync at 120 Hz; own work p50 1.38 / p95 42.82 ms against the panel's 8.33 ms`
- vieww-gpu frame rate: `window#primary reports 120.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 8.33 ms)` · `window#primary asks for 120 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)` · `window#primary frame rate 120 -> 60 Hz on a 120 Hz panel; paced by the window; last 120 frames: 20 missed a vsync at 120 Hz; own work p50 8.69 / p95 16.38 ms against the panel's 8.33 ms`

_Firebase Test Lab (free): Vieww CPU and GPU only. Presented fps and jank come from each app's own frame log, as Test Lab has no compositor counts._
- vieww-cpu: `blur off (tier medium), fill off (tier medium), raster threads serial (tier medium); GPU path at full resolution; text crisp on; startup: before run 242 ms | app setup 1.5 | event loop started 0.0 | resumed 39.7 | window created 0.0 | present ready 2.5 | accessibility and show 0.0 | tree built 115.1 | window ready 1.0 | until first draw 0.1 | app before-frame hooks 9.9 | first build and layout 32.0 | first raster and present 198.2 = 642.1 ms from process start`

| | Vieww CPU / Vieww GPU / Valdi |
|---|---|
| cold start (ms) | 646 / 671 / – |
| memory after the run, PSS (MB) | 414.3 / **312.5** / – |
| APK (MB) | 161.5 / 161.5 / – |

| phase | presented fps | frame gap p95 (ms) | jank % | app work p95 (ms) | app wait p95 (ms) | CPU % |
|---|---|---|---|---|---|---|
| idle | **1.2** / 0.9 / – | – / – / – | 91.7 / 88.9 / – | 8.74 / 8.43 / – | **0.00** / 0.00 / – | 2.0 / **0.6** / – |
| scroll | 42.4 / **69.6** / – | – / – / – | 92.7 / **43.1** / – | 48.24 / **22.61** / – | 1.18 / **0.33** / – | 193.2 / **167.2** / – |
| sheet | **67.5** / 59.5 / – | – / – / – | **70.9** / 99.2 / – | **1.59** / 15.12 / – | **0.00** / 0.09 / – | 114.3 / **87.9** / – |


| event | app time (ms) | app wait (ms) | frames presented | CPU % |
|---|---|---|---|---|

### SM-A356E · soma · Android 16 · s5e8835 · – · 120.0 Hz

Runs — vieww-cpu: PASS, vieww-gpu: PASS
- vieww-cpu frame rate: `window#primary reports 120.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 8.33 ms)` · `window#primary asks for 120 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)` · `window#primary frame rate 120 -> 60 Hz on a 120 Hz panel; paced by the window; last 120 frames: 24 missed a vsync at 120 Hz; own work p50 0.14 / p95 26.18 ms against the panel's 8.33 ms` · `window#primary frame rate 60 -> 120 Hz on a 120 Hz panel; paced by the window; last 120 frames: 75 missed a vsync at 60 Hz; own work p50 3.15 / p95 58.86 ms against the panel's 8.33 ms; probing the panel's rate`
- vieww-gpu frame rate: `window#primary reports 120.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 8.33 ms)` · `window#primary asks for 120 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)` · `window#primary frame rate 120 -> 60 Hz on a 120 Hz panel; paced by the window; last 120 frames: 10 missed a vsync at 120 Hz; own work p50 0.17 / p95 12.17 ms against the panel's 8.33 ms` · `window#primary frame rate 60 -> 120 Hz on a 120 Hz panel; paced by the window; last 120 frames: 4 missed a vsync at 60 Hz; own work p50 1.23 / p95 20.30 ms against the panel's 8.33 ms; probing the panel's rate`

_Firebase Test Lab (free): Vieww CPU and GPU only. Presented fps and jank come from each app's own frame log, as Test Lab has no compositor counts._
- vieww-cpu: `blur off (tier medium), fill off (tier medium), raster threads serial (tier medium); GPU path at full resolution; text crisp on; startup: before run 130 ms | app setup 0.1 | event loop started 0.0 | resumed 26.4 | window created 0.0 | present ready 0.7 | accessibility and show 0.0 | tree built 60.4 | window ready 1.3 | until first draw 0.1 | app before-frame hooks 16.4 | first build and layout 21.5 | first raster and present 71.0 = 328.2 ms from process start`

| | Vieww CPU / Vieww GPU / Valdi |
|---|---|
| cold start (ms) | 331 / 329 / – |
| memory after the run, PSS (MB) | 144.1 / **130.1** / – |
| APK (MB) | 161.5 / 161.5 / – |

| phase | presented fps | frame gap p95 (ms) | jank % | app work p95 (ms) | app wait p95 (ms) | CPU % |
|---|---|---|---|---|---|---|
| idle | 1.1 / **1.3** / – | – / – / – | 90.9 / 92.3 / – | **0.58** / 0.96 / – | **0.00** / 0.00 / – | **0.4** / 0.6 / – |
| scroll | 77.8 / **85.8** / – | – / – / – | 34.7 / **32.2** / – | 26.18 / **14.62** / – | 0.26 / **0.08** / – | 56.2 / **52.1** / – |
| sheet | 53.1 / **67.7** / – | – / – / – | **49.1** / 67.6 / – | 56.39 / **20.16** / – | 0.26 / **0.09** / – | 64.5 / **50.0** / – |


| event | app time (ms) | app wait (ms) | frames presented | CPU % |
|---|---|---|---|---|

### SM-A356E · three · Android 16 · s5e8835 · – · 120.0 Hz

Runs — vieww-cpu: PASS, vieww-gpu: PASS
- vieww-cpu frame rate: `window#primary reports 120.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 8.33 ms)` · `window#primary asks for 120 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)` · `window#primary frame rate 120 -> 60 Hz on a 120 Hz panel; paced by the window; last 120 frames: 176 missed a vsync at 120 Hz; own work p50 11.87 / p95 16.32 ms against the panel's 8.33 ms` · `window#primary frame rate 60 -> 120 Hz on a 120 Hz panel; paced by the window; last 120 frames: 15 missed a vsync at 60 Hz; own work p50 11.64 / p95 13.71 ms against the panel's 8.33 ms; probing the panel's rate`
- vieww-gpu frame rate: `window#primary reports 120.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 8.33 ms)` · `window#primary asks for 120 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)` · `window#primary frame rate 120 -> 60 Hz on a 120 Hz panel; paced by the window; last 120 frames: 45 missed a vsync at 120 Hz; own work p50 4.69 / p95 7.30 ms against the panel's 8.33 ms` · `window#primary frame rate 60 -> 120 Hz on a 120 Hz panel; paced by the window; last 120 frames: 0 missed a vsync at 60 Hz; own work p50 7.18 / p95 7.65 ms against the panel's 8.33 ms; probing the panel's rate`

_Firebase Test Lab (free): Vieww CPU and GPU only. Presented fps and jank come from each app's own frame log, as Test Lab has no compositor counts._
- vieww-cpu: `blur off (tier medium), fill off (tier medium), raster threads serial (tier medium); GPU path at full resolution; text crisp on; startup: before run 150 ms | app setup 0.1 | event loop started 0.0 | resumed 24.8 | window created 0.0 | present ready 0.8 | accessibility and show 0.0 | tree built 151.8 | window ready 93.2 | until first draw 0.1 | app before-frame hooks 19.5 | first build and layout 7.8 | first raster and present 46.1 = 494.4 ms from process start`

| | Vieww CPU / Vieww GPU / Valdi |
|---|---|
| cold start (ms) | 496 / **391** / – |
| memory after the run, PSS (MB) | 129.2 / **73.6** / – |
| APK (MB) | 161.5 / 161.5 / – |

| phase | presented fps | frame gap p95 (ms) | jank % | app work p95 (ms) | app wait p95 (ms) | CPU % |
|---|---|---|---|---|---|---|
| idle | 50.5 / **117.6** / – | – / – / – | 99.8 / **0.2** / – | 13.37 / **1.65** / – | 0.30 / **0.11** / – | **116.2** / 130.5 / – |
| scroll | 45.7 / **77.6** / – | – / – / – | 99.7 / **53.4** / – | 17.07 / **1.67** / – | 3.10 / **0.11** / – | 119.9 / 119.9 / – |
| sheet | 51.8 / **60.9** / – | – / – / – | 99.5 / 96.7 / – | 15.90 / **1.77** / – | 0.49 / **0.13** / – | 121.0 / **77.5** / – |


| event | app time (ms) | app wait (ms) | frames presented | CPU % |
|---|---|---|---|---|

### SM-A356E · travelnn · Android 16 · s5e8835 · – · 120.0 Hz

Runs — vieww-cpu: PASS, vieww-gpu: PASS
- vieww-cpu frame rate: `window#primary reports 120.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 8.33 ms)` · `window#primary asks for 120 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)`
- vieww-gpu frame rate: `window#primary reports 120.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 8.33 ms)` · `window#primary asks for 120 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)`

_Firebase Test Lab (free): Vieww CPU and GPU only. Presented fps and jank come from each app's own frame log, as Test Lab has no compositor counts._
- vieww-cpu: `blur off (tier medium), fill off (tier medium), raster threads serial (tier medium); GPU path at full resolution; text crisp on; startup: before run 135 ms | app setup 0.1 | event loop started 0.0 | resumed 25.9 | window created 0.0 | present ready 0.6 | accessibility and show 0.0 | tree built 13.1 | window ready 2.5 | until first draw 1.8 | app before-frame hooks 19.0 | first build and layout 30.1 | first raster and present 66.2 = 294.2 ms from process start`

| | Vieww CPU / Vieww GPU / Valdi |
|---|---|
| cold start (ms) | 296 / 284 / – |
| memory after the run, PSS (MB) | 133.5 / **68.9** / – |
| APK (MB) | 161.5 / 161.5 / – |

| phase | presented fps | frame gap p95 (ms) | jank % | app work p95 (ms) | app wait p95 (ms) | CPU % |
|---|---|---|---|---|---|---|
| idle | **2.0** / 1.8 / – | – / – / – | 90.0 / 88.9 / – | 1.25 / **0.85** / – | **0.00** / 0.00 / – | 0.9 / **0.7** / – |
| scroll | 116.6 / 119.0 / – | – / – / – | 1.0 / **0.3** / – | 7.44 / 7.62 / – | **0.41** / 5.65 / – | 88.3 / **69.4** / – |
| sheet | 115.1 / 115.9 / – | – / – / – | 1.1 / 1.1 / – | 2.23 / **0.72** / – | **0.00** / 0.00 / – | 20.0 / **12.7** / – |


| event | app time (ms) | app wait (ms) | frames presented | CPU % |
|---|---|---|---|---|

### SM-A356E · twin · Android 16 · s5e8835 · – · 120.0 Hz

Runs — vieww-cpu: PASS, vieww-gpu: PASS
- vieww-cpu frame rate: `window#primary reports 120.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 8.33 ms)` · `window#primary asks for 120 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)`
- vieww-gpu frame rate: `window#primary reports 120.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 8.33 ms)` · `window#primary asks for 120 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)`

_Firebase Test Lab (free): Vieww CPU and GPU only. Presented fps and jank come from each app's own frame log, as Test Lab has no compositor counts._
- vieww-cpu: `blur off (tier medium), fill off (tier medium), raster threads serial (tier medium); GPU path at full resolution; text crisp on; startup: before run 138 ms | app setup 0.2 | event loop started 0.0 | resumed 27.3 | window created 0.0 | present ready 0.8 | accessibility and show 0.0 | tree built 25.2 | window ready 4.1 | until first draw 0.1 | app before-frame hooks 11.9 | first build and layout 25.2 | first raster and present 53.0 = 285.9 ms from process start`

| | Vieww CPU / Vieww GPU / Valdi |
|---|---|
| cold start (ms) | **288** / 319 / – |
| memory after the run, PSS (MB) | 98.0 / **67.1** / – |
| APK (MB) | 161.5 / 161.5 / – |

| phase | presented fps | frame gap p95 (ms) | jank % | app work p95 (ms) | app wait p95 (ms) | CPU % |
|---|---|---|---|---|---|---|
| idle | **1.3** / 1.1 / – | – / – / – | 92.3 / 90.9 / – | 0.97 / **0.39** / – | **0.00** / 0.00 / – | 0.6 / **0.4** / – |
| scroll | 117.1 / 119.1 / – | – / – / – | 0.6 / **0.1** / – | 6.86 / **4.91** / – | **3.42** / 6.73 / – | 80.1 / **54.1** / – |
| sheet | 117.5 / 114.7 / – | – / – / – | **0.0** / 1.3 / – | 5.04 / **3.37** / – | **0.39** / 5.08 / – | 26.6 / **17.5** / – |


| event | app time (ms) | app wait (ms) | frames presented | CPU % |
|---|---|---|---|---|

### SM-A356E · u · Android 16 · s5e8835 · – · 120.0 Hz

Runs — vieww-cpu: PASS, vieww-gpu: PASS
- vieww-cpu frame rate: `window#primary reports 120.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 8.33 ms)` · `window#primary asks for 120 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)`
- vieww-gpu frame rate: `window#primary reports 120.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 8.33 ms)` · `window#primary asks for 120 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)` · `window#primary frame rate 120 -> 60 Hz on a 120 Hz panel; paced by the window; last 120 frames: 13 missed a vsync at 120 Hz; own work p50 0.23 / p95 32.09 ms against the panel's 8.33 ms` · `window#primary frame rate 60 -> 120 Hz on a 120 Hz panel; paced by the window; last 120 frames: 2 missed a vsync at 60 Hz; own work p50 11.49 / p95 24.08 ms against the panel's 8.33 ms; probing the panel's rate` · `window#primary frame rate 120 -> 60 Hz on a 120 Hz panel; paced by the window; last 120 frames: 11 missed a vsync at 120 Hz; own work p50 0.21 / p95 23.06 ms against the panel's 8.33 ms`

_Firebase Test Lab (free): Vieww CPU and GPU only. Presented fps and jank come from each app's own frame log, as Test Lab has no compositor counts._
- vieww-cpu: `blur off (tier medium), fill off (tier medium), raster threads serial (tier medium); GPU path at full resolution; text crisp on; startup: before run 152 ms | app setup 0.1 | event loop started 0.0 | resumed 27.8 | window created 0.0 | present ready 0.8 | accessibility and show 0.0 | tree built 55.4 | window ready 2.5 | until first draw 0.1 | app before-frame hooks 10.1 | first build and layout 14.8 | first raster and present 64.6 = 328.1 ms from process start`

| | Vieww CPU / Vieww GPU / Valdi |
|---|---|
| cold start (ms) | 330 / **303** / – |
| memory after the run, PSS (MB) | 286.6 / **69.8** / – |
| APK (MB) | 161.5 / 161.5 / – |

| phase | presented fps | frame gap p95 (ms) | jank % | app work p95 (ms) | app wait p95 (ms) | CPU % |
|---|---|---|---|---|---|---|
| idle | 10.4 / **71.7** / – | – / – / – | 99.1 / **64.6** / – | 97.16 / **12.88** / – | 0.29 / **0.22** / – | 96.4 / **42.9** / – |
| scroll | 27.7 / **87.3** / – | – / – / – | 54.6 / **33.4** / – | 101.89 / **15.41** / – | 0.31 / **0.20** / – | 91.9 / **43.7** / – |
| sheet | 9.5 / **69.8** / – | – / – / – | 97.4 / **68.8** / – | 129.81 / **14.18** / – | 0.26 / **0.21** / – | 101.4 / **45.8** / – |


| event | app time (ms) | app wait (ms) | frames presented | CPU % |
|---|---|---|---|---|

### SM-A356E · upxcale · Android 16 · s5e8835 · – · 120.0 Hz

Runs — vieww-cpu: PASS, vieww-gpu: PASS
- vieww-cpu frame rate: `window#primary reports 120.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 8.33 ms)` · `window#primary asks for 120 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)` · `window#primary frame rate 120 -> 60 Hz on a 120 Hz panel; paced by the window; last 120 frames: 44 missed a vsync at 120 Hz; own work p50 11.23 / p95 14.27 ms against the panel's 8.33 ms` · `window#primary frame rate 60 -> 120 Hz on a 120 Hz panel; paced by the window; last 120 frames: 7 missed a vsync at 60 Hz; own work p50 0.45 / p95 164.41 ms against the panel's 8.33 ms; probing the panel's rate`
- vieww-gpu frame rate: `window#primary reports 120.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 8.33 ms)` · `window#primary asks for 120 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)`

_Firebase Test Lab (free): Vieww CPU and GPU only. Presented fps and jank come from each app's own frame log, as Test Lab has no compositor counts._
- vieww-cpu: `blur off (tier medium), fill off (tier medium), raster threads serial (tier medium); GPU path at full resolution; text crisp on; startup: before run 143 ms | app setup 0.1 | event loop started 0.0 | resumed 24.7 | window created 0.0 | present ready 0.8 | accessibility and show 0.0 | tree built 64.8 | window ready 1.5 | until first draw 0.1 | app before-frame hooks 7.9 | first build and layout 8.9 | first raster and present 70.2 = 322.2 ms from process start`

| | Vieww CPU / Vieww GPU / Valdi |
|---|---|
| cold start (ms) | 324 / **304** / – |
| memory after the run, PSS (MB) | 195.7 / **70.0** / – |
| APK (MB) | 161.5 / 161.5 / – |

| phase | presented fps | frame gap p95 (ms) | jank % | app work p95 (ms) | app wait p95 (ms) | CPU % |
|---|---|---|---|---|---|---|
| idle | 1.0 / **1.5** / – | – / – / – | 90.0 / 93.3 / – | 0.94 / **0.33** / – | **0.00** / 0.00 / – | 0.5 / 0.5 / – |
| scroll | 75.4 / **118.6** / – | – / – / – | 60.5 / **1.6** / – | 16.45 / **9.80** / – | **2.85** / 4.73 / – | 102.5 / **72.2** / – |
| sheet | 47.4 / **94.7** / – | – / – / – | 61.6 / **7.4** / – | 28.32 / **25.98** / – | 0.25 / **0.15** / – | 44.9 / **19.7** / – |


| event | app time (ms) | app wait (ms) | frames presented | CPU % |
|---|---|---|---|---|

### SM-A356E · vavlt · Android 16 · s5e8835 · – · 120.0 Hz

Runs — vieww-cpu: PASS, vieww-gpu: PASS
- vieww-cpu frame rate: `window#primary reports 120.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 8.33 ms)` · `window#primary asks for 120 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)`
- vieww-gpu frame rate: `window#primary reports 120.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 8.33 ms)` · `window#primary asks for 120 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)`

_Firebase Test Lab (free): Vieww CPU and GPU only. Presented fps and jank come from each app's own frame log, as Test Lab has no compositor counts._
- vieww-cpu: `blur off (tier medium), fill off (tier medium), raster threads serial (tier medium); GPU path at full resolution; text crisp on; startup: before run 145 ms | app setup 0.1 | event loop started 0.0 | resumed 26.1 | window created 0.0 | present ready 0.7 | accessibility and show 0.0 | tree built 5.1 | window ready 1.5 | until first draw 0.1 | app before-frame hooks 14.8 | first build and layout 4.8 | first raster and present 106.5 = 304.7 ms from process start`

| | Vieww CPU / Vieww GPU / Valdi |
|---|---|
| cold start (ms) | 306 / 314 / – |
| memory after the run, PSS (MB) | 139.6 / **70.3** / – |
| APK (MB) | 161.5 / 161.5 / – |

| phase | presented fps | frame gap p95 (ms) | jank % | app work p95 (ms) | app wait p95 (ms) | CPU % |
|---|---|---|---|---|---|---|
| idle | 0.2 / 0.2 / – | – / – / – | 50.0 / 50.0 / – | **0.35** / 0.64 / – | **0.00** / 0.00 / – | **0.1** / 0.2 / – |
| scroll | 106.6 / **115.2** / – | – / – / – | 2.9 / **0.5** / – | **1.57** / 4.75 / – | **0.00** / 0.02 / – | 25.3 / **21.9** / – |
| sheet | 94.4 / **107.5** / – | – / – / – | 4.2 / **1.6** / – | **1.18** / 9.94 / – | **0.00** / 0.12 / – | 33.1 / **18.9** / – |


| event | app time (ms) | app wait (ms) | frames presented | CPU % |
|---|---|---|---|---|

### Across phones · median presented fps

| phase | SM-A047F · snapsearch | SM-A047F · soma | SM-A047F · three | SM-A047F · travelnn | SM-A047F · twin | SM-A047F · u | SM-A047F · upxcale | SM-A047F · vavlt | SM-A356E · snapsearch | SM-A356E · soma | SM-A356E · three | SM-A356E · travelnn | SM-A356E · twin | SM-A356E · u | SM-A356E · upxcale | SM-A356E · vavlt |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| scroll2k | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – |
| live2k | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – |
| storm2k | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – |
| scroll20k | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – |
| live20k | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – |
| storm20k | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – |
| thermal | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – | – / – / – |

## Reading this

- **Presented fps** is what a user sees. A phase that changes something every frame can show at most the panel's rate.
- **Idle** phases should present nothing; any frames there are wasted battery.
- Valdi runs as native Android views drawn by HWUI; Vieww draws its own surface, on its CPU rasterizer or its GPU path.
- A production Valdi build narrates nothing (its runtime logs are compiled out), so the runner reads its phases from the schedule both apps share — 'app work' is blank for Valdi, its JS-side numbers being unobservable in a build that ships; the compositor and HWUI numbers cover it.
- Flutter's app work is its build on the UI thread plus its raster on the raster thread, from the engine's own frame timings. The two overlap, so a frame can be on time with work above the budget.
- **App wait** is the other half of a frame's wall clock beside app work: what the display made the frame wait (the image acquire and the flight-slot fence). Runs from before the field was logged show a dash there — and their work counts the waits in, so it runs high beside a new run's work + wait.
- Valdi's continuous phases are paced on its platform draw callback (`onNextDraw`), Vieww's on `before_frame`: one change per drawn frame on both sides.
- Configurations run in the order Vieww CPU → Valdi → Flutter (when it is in the run) → Vieww CPU (serial, the A/B leg) → Vieww GPU with a minute's rest between, so heat from one run does not throttle the next; the thermal phase (60 s of live load) shows sustained behaviour. The serial leg draws the same screen with the raster walk pinned to one core (`debug.mw.threads=0`): the same-unit measure of what the row-parallel walk bought.
