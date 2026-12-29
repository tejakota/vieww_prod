# Valdi vs Vieww — Market Watch

bundle · run: https://github.com/tejakota/vieww_prod/actions/runs/52593086927 · 1607adb72f · Firebase Test Lab (free) · phases: scroll, sheet, idle

Same screen in both frameworks (identical data generator, tick rule and schedule; each app's tests check its data against the same rows). Cells read **Vieww CPU / Vieww GPU / Valdi**; the clearly best of them (by 5% or more) is bold.

## Phones (Firebase Test Lab)

### SM-A047F · snapsearch · Android 14 · Exynos 850 · – · 90.0 Hz

Runs — vieww-cpu: PASS, vieww-gpu: PASS
- vieww-cpu frame rate: `window#primary reports 90.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 11.11 ms)` · `window#primary asks for 90 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)` · `window#primary frame rate 90 -> 60 Hz on a 90 Hz panel; paced by the window; last 90 frames: 16 missed a vsync at 90 Hz; own work p50 6.54 / p95 25.95 ms against the panel's 11.11 ms`
- vieww-gpu frame rate: `window#primary reports 90.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 11.11 ms)` · `window#primary asks for 90 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)`

_Firebase Test Lab (free): Vieww CPU and GPU only. Presented fps and jank come from each app's own frame log, as Test Lab has no compositor counts._
- vieww-cpu: `blur off (tier medium), fill off (tier medium), raster threads serial (tier medium); GPU path at full resolution; text crisp on; startup: before run 629 ms | app setup 0.3 | event loop started 0.0 | resumed 74.4 | window created 0.1 | present ready 1.4 | accessibility and show 0.0 | tree built 198.9 | window ready 4.2 | until first draw 0.2 | app before-frame hooks 26.9 | first build and layout 58.9 | first raster and present 196.2 = 1190.7 ms from process start`

| | Vieww CPU / Vieww GPU / Valdi |
|---|---|
| cold start (ms) | **1204** / 2380 / – |
| memory after the run, PSS (MB) | **188.7** / 211.5 / – |
| APK (MB) | 161.3 / 161.3 / – |

| phase | presented fps | frame gap p95 (ms) | jank % | app work p95 (ms) | app wait p95 (ms) | CPU % |
|---|---|---|---|---|---|---|
| idle | 0.2 / 0.2 / – | – / – / – | 50.0 / 50.0 / – | **6.76** / 11.67 / – | **0.00** / 0.00 / – | 96.2 / 99.7 / – |
| scroll | 24.8 / 25.3 / – | – / – / – | 87.8 / **76.1** / – | 86.92 / 83.66 / – | **0.48** / 12.30 / – | 197.4 / 192.8 / – |
| sheet | 55.7 / **84.1** / – | – / – / – | 34.4 / **2.7** / – | 28.02 / **8.16** / – | **0.00** / 0.00 / – | 155.6 / 163.2 / – |


| event | app time (ms) | app wait (ms) | frames presented | CPU % |
|---|---|---|---|---|

### SM-A047F · soma · Android 14 · Exynos 850 · – · 90.0 Hz

Runs — vieww-cpu: PASS, vieww-gpu: PASS
- vieww-cpu frame rate: `window#primary reports 90.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 11.11 ms)` · `window#primary asks for 90 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)` · `window#primary frame rate 90 -> 60 Hz on a 90 Hz panel; paced by the window; last 90 frames: 75 missed a vsync at 90 Hz; own work p50 0.68 / p95 203.81 ms against the panel's 11.11 ms`
- vieww-gpu frame rate: `window#primary reports 90.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 11.11 ms)` · `window#primary asks for 90 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)` · `window#primary frame rate 90 -> 60 Hz on a 90 Hz panel; paced by the window; last 90 frames: 42 missed a vsync at 90 Hz; own work p50 0.36 / p95 181.71 ms against the panel's 11.11 ms`

_Firebase Test Lab (free): Vieww CPU and GPU only. Presented fps and jank come from each app's own frame log, as Test Lab has no compositor counts._
- vieww-cpu: `blur off (tier medium), fill off (tier medium), raster threads serial (tier medium); GPU path at full resolution; text crisp on; startup: before run 275 ms | app setup 0.2 | event loop started 0.0 | resumed 47.6 | window created 0.1 | present ready 1.1 | accessibility and show 0.0 | tree built 228.2 | window ready 2.0 | until first draw 0.1 | app before-frame hooks 21.8 | first build and layout 83.7 | first raster and present 130.3 = 789.7 ms from process start`

| | Vieww CPU / Vieww GPU / Valdi |
|---|---|
| cold start (ms) | 795 / 810 / – |
| memory after the run, PSS (MB) | 115.4 / **99.3** / – |
| APK (MB) | 161.3 / 161.3 / – |

| phase | presented fps | frame gap p95 (ms) | jank % | app work p95 (ms) | app wait p95 (ms) | CPU % |
|---|---|---|---|---|---|---|
| idle | **4.4** / 3.1 / – | – / – / – | 97.8 / 96.8 / – | 130.08 / **0.52** / – | 0.35 / **0.00** / – | 11.4 / **0.7** / – |
| scroll | 29.7 / **36.4** / – | – / – / – | 17.6 / **14.9** / – | 162.89 / **137.41** / – | 0.36 / **0.13** / – | 77.1 / **69.4** / – |
| sheet | 6.0 / **10.7** / – | – / – / – | 95.8 / **76.7** / – | 213.51 / **184.95** / – | 0.39 / **0.14** / – | 102.8 / 98.6 / – |


| event | app time (ms) | app wait (ms) | frames presented | CPU % |
|---|---|---|---|---|

### SM-A047F · three · Android 14 · Exynos 850 · – · 90.0 Hz

Runs — vieww-cpu: PASS, vieww-gpu: PASS
- vieww-cpu frame rate: `window#primary reports 90.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 11.11 ms)` · `window#primary asks for 90 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)` · `window#primary frame rate 90 -> 60 Hz on a 90 Hz panel; paced by the window; last 90 frames: 172 missed a vsync at 90 Hz; own work p50 21.13 / p95 25.09 ms against the panel's 11.11 ms`
- vieww-gpu frame rate: `window#primary reports 90.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 11.11 ms)` · `window#primary asks for 90 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)` · `window#primary frame rate 90 -> 60 Hz on a 90 Hz panel; paced by the window; last 90 frames: 150 missed a vsync at 90 Hz; own work p50 10.08 / p95 12.19 ms against the panel's 11.11 ms` · `window#primary frame rate 60 -> 90 Hz on a 90 Hz panel; paced by the window; last 90 frames: 76 missed a vsync at 60 Hz; own work p50 10.03 / p95 10.50 ms against the panel's 11.11 ms; probing the panel's rate`

_Firebase Test Lab (free): Vieww CPU and GPU only. Presented fps and jank come from each app's own frame log, as Test Lab has no compositor counts._
- vieww-cpu: `blur off (tier medium), fill off (tier medium), raster threads serial (tier medium); GPU path at full resolution; text crisp on; startup: before run 258 ms | app setup 0.3 | event loop started 0.0 | resumed 53.5 | window created 0.1 | present ready 1.2 | accessibility and show 0.0 | tree built 407.9 | window ready 310.2 | until first draw 0.1 | app before-frame hooks 47.5 | first build and layout 18.3 | first raster and present 77.5 = 1174.7 ms from process start`

| | Vieww CPU / Vieww GPU / Valdi |
|---|---|
| cold start (ms) | 1181 / **909** / – |
| memory after the run, PSS (MB) | 87.4 / **63.9** / – |
| APK (MB) | 161.3 / 161.3 / – |

| phase | presented fps | frame gap p95 (ms) | jank % | app work p95 (ms) | app wait p95 (ms) | CPU % |
|---|---|---|---|---|---|---|
| idle | 21.2 / **33.5** / – | – / – / – | 99.6 / 99.7 / – | 25.09 / **4.57** / – | 0.47 / **0.20** / – | **144.3** / 185.0 / – |
| scroll | 19.8 / **27.5** / – | – / – / – | 99.2 / 96.4 / – | 27.68 / **4.68** / – | 0.48 / **0.20** / – | **160.9** / 185.7 / – |
| sheet | 22.3 / **33.3** / – | – / – / – | 98.9 / 99.2 / – | 27.20 / **4.71** / – | 0.43 / **0.20** / – | **153.8** / 184.4 / – |


| event | app time (ms) | app wait (ms) | frames presented | CPU % |
|---|---|---|---|---|

### SM-A047F · travelnn · Android 14 · Exynos 850 · – · 90.0 Hz

Runs — vieww-cpu: PASS, vieww-gpu: PASS
- vieww-cpu frame rate: `window#primary reports 90.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 11.11 ms)` · `window#primary asks for 90 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)`
- vieww-gpu frame rate: `window#primary reports 90.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 11.11 ms)` · `window#primary asks for 90 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)`

_Firebase Test Lab (free): Vieww CPU and GPU only. Presented fps and jank come from each app's own frame log, as Test Lab has no compositor counts._
- vieww-cpu: `blur off (tier medium), fill off (tier medium), raster threads serial (tier medium); GPU path at full resolution; text crisp on; startup: before run 295 ms | app setup 0.2 | event loop started 0.0 | resumed 68.4 | window created 0.1 | present ready 1.4 | accessibility and show 0.0 | tree built 71.7 | window ready 4.5 | until first draw 0.2 | app before-frame hooks 33.1 | first build and layout 40.4 | first raster and present 98.8 = 613.6 ms from process start`

| | Vieww CPU / Vieww GPU / Valdi |
|---|---|
| cold start (ms) | 620 / **580** / – |
| memory after the run, PSS (MB) | 78.2 / 78.4 / – |
| APK (MB) | 161.3 / 161.3 / – |

| phase | presented fps | frame gap p95 (ms) | jank % | app work p95 (ms) | app wait p95 (ms) | CPU % |
|---|---|---|---|---|---|---|
| idle | 3.9 / 3.8 / – | – / – / – | 97.5 / 97.4 / – | 0.87 / **0.39** / – | **0.00** / 0.00 / – | 0.8 / **0.7** / – |
| scroll | 86.2 / 82.5 / – | – / – / – | **1.1** / 6.1 / – | **11.04** / 19.06 / – | 6.46 / **6.03** / – | 86.0 / **78.2** / – |
| sheet | 73.0 / **84.9** / – | – / – / – | 3.1 / **0.9** / – | 1.59 / **0.57** / – | **0.00** / 0.00 / – | 35.4 / **13.5** / – |


| event | app time (ms) | app wait (ms) | frames presented | CPU % |
|---|---|---|---|---|

### SM-A047F · twin · Android 14 · Exynos 850 · – · 90.0 Hz

Runs — vieww-cpu: PASS, vieww-gpu: PASS
- vieww-cpu frame rate: `window#primary reports 90.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 11.11 ms)` · `window#primary asks for 90 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)`
- vieww-gpu frame rate: `window#primary reports 90.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 11.11 ms)` · `window#primary asks for 90 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)`

_Firebase Test Lab (free): Vieww CPU and GPU only. Presented fps and jank come from each app's own frame log, as Test Lab has no compositor counts._
- vieww-cpu: `blur off (tier medium), fill off (tier medium), raster threads serial (tier medium); GPU path at full resolution; text crisp on; startup: before run 283 ms | app setup 0.2 | event loop started 0.0 | resumed 55.9 | window created 0.1 | present ready 2.3 | accessibility and show 0.0 | tree built 60.3 | window ready 32.1 | until first draw 0.2 | app before-frame hooks 21.9 | first build and layout 38.0 | first raster and present 77.4 = 571.0 ms from process start`

| | Vieww CPU / Vieww GPU / Valdi |
|---|---|
| cold start (ms) | 577 / 549 / – |
| memory after the run, PSS (MB) | 53.2 / **40.4** / – |
| APK (MB) | 161.3 / 161.3 / – |

| phase | presented fps | frame gap p95 (ms) | jank % | app work p95 (ms) | app wait p95 (ms) | CPU % |
|---|---|---|---|---|---|---|
| idle | 88.5 / 89.7 / – | – / – / – | **0.0** / 0.0 / – | 0.40 / 0.40 / – | **0.00** / 0.00 / – | 8.9 / 9.2 / – |
| scroll | 86.8 / 88.8 / – | – / – / – | **1.3** / 2.6 / – | **9.81** / 15.12 / – | 4.84 / **0.23** / – | 78.3 / **53.0** / – |
| sheet | 89.7 / 90.8 / – | – / – / – | **0.0** / 1.7 / – | **6.20** / 11.06 / – | 0.53 / **0.17** / – | 22.0 / **17.2** / – |


| event | app time (ms) | app wait (ms) | frames presented | CPU % |
|---|---|---|---|---|

### SM-A047F · u · Android 14 · Exynos 850 · – · 90.0 Hz

Runs — vieww-cpu: PASS, vieww-gpu: PASS
- vieww-cpu frame rate: `window#primary reports 90.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 11.11 ms)` · `window#primary asks for 90 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)`
- vieww-gpu frame rate: `window#primary reports 90.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 11.11 ms)` · `window#primary asks for 90 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)` · `window#primary frame rate 90 -> 60 Hz on a 90 Hz panel; paced by the window; last 90 frames: 90 missed a vsync at 90 Hz; own work p50 82.23 / p95 90.27 ms against the panel's 11.11 ms`

_Firebase Test Lab (free): Vieww CPU and GPU only. Presented fps and jank come from each app's own frame log, as Test Lab has no compositor counts._
- vieww-cpu: `blur off (tier medium), fill off (tier medium), raster threads serial (tier medium); GPU path at full resolution; text crisp on; startup: before run 276 ms | app setup 0.2 | event loop started 0.0 | resumed 46.2 | window created 0.0 | present ready 1.2 | accessibility and show 0.0 | tree built 122.9 | window ready 1.8 | until first draw 0.1 | app before-frame hooks 22.0 | first build and layout 37.8 | first raster and present 121.0 = 629.2 ms from process start`

| | Vieww CPU / Vieww GPU / Valdi |
|---|---|
| cold start (ms) | 635 / 612 / – |
| memory after the run, PSS (MB) | 111.8 / **64.0** / – |
| APK (MB) | 161.3 / 161.3 / – |

| phase | presented fps | frame gap p95 (ms) | jank % | app work p95 (ms) | app wait p95 (ms) | CPU % |
|---|---|---|---|---|---|---|
| idle | 5.4 / **12.9** / – | – / – / – | 98.2 / 99.2 / – | 189.27 / **90.42** / – | 0.37 / **0.19** / – | 95.4 / 90.9 / – |
| scroll | 14.1 / **28.8** / – | – / – / – | 70.2 / **41.7** / – | 217.52 / **86.94** / – | 0.40 / **0.14** / – | 97.8 / **83.9** / – |
| sheet | 4.4 / **12.8** / – | – / – / – | 94.4 / 98.0 / – | 353.60 / **94.48** / – | 0.38 / **0.14** / – | 101.3 / **91.8** / – |


| event | app time (ms) | app wait (ms) | frames presented | CPU % |
|---|---|---|---|---|

### SM-A047F · upxcale · Android 14 · Exynos 850 · – · 90.0 Hz

Runs — vieww-cpu: PASS, vieww-gpu: PASS
- vieww-cpu frame rate: `window#primary reports 90.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 11.11 ms)` · `window#primary asks for 90 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)` · `window#primary frame rate 90 -> 60 Hz on a 90 Hz panel; paced by the window; last 90 frames: 64 missed a vsync at 90 Hz; own work p50 20.19 / p95 27.42 ms against the panel's 11.11 ms` · `window#primary frame rate 60 -> 90 Hz on a 90 Hz panel; paced by the window; last 90 frames: 23 missed a vsync at 60 Hz; own work p50 0.60 / p95 0.81 ms against the panel's 11.11 ms; probing the panel's rate`
- vieww-gpu frame rate: `window#primary reports 90.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 11.11 ms)` · `window#primary asks for 90 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)`

_Firebase Test Lab (free): Vieww CPU and GPU only. Presented fps and jank come from each app's own frame log, as Test Lab has no compositor counts._
- vieww-cpu: `blur off (tier medium), fill off (tier medium), raster threads serial (tier medium); GPU path at full resolution; text crisp on; startup: before run 355 ms | app setup 0.3 | event loop started 0.0 | resumed 53.8 | window created 0.1 | present ready 1.3 | accessibility and show 0.0 | tree built 165.4 | window ready 2.0 | until first draw 0.2 | app before-frame hooks 16.7 | first build and layout 21.9 | first raster and present 125.5 = 742.5 ms from process start`

| | Vieww CPU / Vieww GPU / Valdi |
|---|---|
| cold start (ms) | **748** / 855 / – |
| memory after the run, PSS (MB) | 154.7 / 158.1 / – |
| APK (MB) | 161.3 / 161.3 / – |

| phase | presented fps | frame gap p95 (ms) | jank % | app work p95 (ms) | app wait p95 (ms) | CPU % |
|---|---|---|---|---|---|---|
| idle | 3.5 / **4.2** / – | – / – / – | 97.3 / 97.6 / – | 0.74 / **0.44** / – | **0.00** / 0.00 / – | 0.6 / 0.6 / – |
| scroll | 45.6 / **83.1** / – | – / – / – | 64.8 / **2.3** / – | 32.16 / **13.54** / – | **0.90** / 2.04 / – | 109.5 / **69.1** / – |
| sheet | **37.1** / 33.3 / – | – / – / – | 55.7 / **6.0** / – | **2.13** / 16.43 / – | **0.00** / 0.00 / – | **46.3** / 67.9 / – |


| event | app time (ms) | app wait (ms) | frames presented | CPU % |
|---|---|---|---|---|

### SM-A047F · vavlt · Android 14 · Exynos 850 · – · 90.0 Hz

Runs — vieww-cpu: PASS, vieww-gpu: PASS
- vieww-cpu frame rate: `window#primary reports 90.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 11.11 ms)` · `window#primary asks for 90 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)` · `window#primary frame rate 90 -> 60 Hz on a 90 Hz panel; paced by the window; last 90 frames: 9 missed a vsync at 90 Hz; own work p50 1.22 / p95 35.52 ms against the panel's 11.11 ms` · `window#primary frame rate 60 -> 90 Hz on a 90 Hz panel; paced by the window; last 90 frames: 4 missed a vsync at 60 Hz; own work p50 0.58 / p95 88.04 ms against the panel's 11.11 ms; probing the panel's rate`
- vieww-gpu frame rate: `window#primary reports 90.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 11.11 ms)` · `window#primary asks for 90 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)`

_Firebase Test Lab (free): Vieww CPU and GPU only. Presented fps and jank come from each app's own frame log, as Test Lab has no compositor counts._
- vieww-cpu: `blur off (tier medium), fill off (tier medium), raster threads serial (tier medium); GPU path at full resolution; text crisp on; startup: before run 269 ms | app setup 0.2 | event loop started 0.0 | resumed 50.8 | window created 0.1 | present ready 1.2 | accessibility and show 0.0 | tree built 25.5 | window ready 39.1 | until first draw 0.2 | app before-frame hooks 61.5 | first build and layout 29.9 | first raster and present 156.2 = 633.4 ms from process start`

| | Vieww CPU / Vieww GPU / Valdi |
|---|---|
| cold start (ms) | 638 / 607 / – |
| memory after the run, PSS (MB) | 105.9 / **74.7** / – |
| APK (MB) | 161.3 / 161.3 / – |

| phase | presented fps | frame gap p95 (ms) | jank % | app work p95 (ms) | app wait p95 (ms) | CPU % |
|---|---|---|---|---|---|---|
| idle | 0.2 / 0.2 / – | – / – / – | 50.0 / 50.0 / – | **0.38** / 0.49 / – | **0.00** / 0.00 / – | 0.1 / 0.1 / – |
| scroll | 64.7 / **86.1** / – | – / – / – | 22.1 / **1.1** / – | 37.35 / **11.83** / – | 0.34 / **0.12** / – | 34.2 / **19.8** / – |
| sheet | 50.5 / **75.1** / – | – / – / – | 29.2 / **5.0** / – | 72.53 / **17.39** / – | 0.34 / **0.14** / – | 38.0 / **28.5** / – |


| event | app time (ms) | app wait (ms) | frames presented | CPU % |
|---|---|---|---|---|

### Across phones · median presented fps

| phase | SM-A047F · snapsearch | SM-A047F · soma | SM-A047F · three | SM-A047F · travelnn | SM-A047F · twin | SM-A047F · u | SM-A047F · upxcale | SM-A047F · vavlt |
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
