# Valdi vs Vieww — Market Watch

bundle · run: https://github.com/tejakota/vieww_prod/actions/runs/52732815512 · 09e82b69fd · Firebase Test Lab (free) · phases: scroll, sheet, idle

Same screen in both frameworks (identical data generator, tick rule and schedule; each app's tests check its data against the same rows). Cells read **Vieww CPU / Vieww GPU / Valdi**; the clearly best of them (by 5% or more) is bold.

## Phones (Firebase Test Lab)

### SM-S918B · snapsearch · Android 14 · SM8550 · – · 120.0 Hz

Runs — vieww-cpu: PASS, vieww-gpu: PASS
- vieww-cpu frame rate: `window#primary reports 120.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 8.33 ms)` · `window#primary asks for 120 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)` · `window#primary frame rate 120 -> 60 Hz on a 120 Hz panel; paced by the window; last 120 frames: 26 missed a vsync at 120 Hz; own work p50 6.96 / p95 20.20 ms against the panel's 8.33 ms`
- vieww-gpu frame rate: `window#primary reports 120.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 8.33 ms)` · `window#primary asks for 120 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)`

_Firebase Test Lab (free): Vieww CPU and GPU only. Presented fps and jank come from each app's own frame log, as Test Lab has no compositor counts._
- vieww-cpu: `blur 8 MiB (tier high), fill off (tier high), raster threads serial (tier high); GPU path at full resolution; text crisp on; startup: before run 98 ms | app setup 0.2 | event loop started 0.0 | resumed 16.3 | window created 0.0 | present ready 0.4 | accessibility and show 0.0 | tree built 24.5 | window ready 3.2 | until first draw 0.1 | app before-frame hooks 8.4 | first build and layout 11.5 | first raster and present 49.6 = 212.0 ms from process start`

| | Vieww CPU / Vieww GPU / Valdi |
|---|---|
| cold start (ms) | **214** / 404 / – |
| memory after the run, PSS (MB) | **478.6** / 568.9 / – |
| APK (MB) | 161.5 / 161.5 / – |

| phase | presented fps | frame gap p95 (ms) | jank % | app work p95 (ms) | app wait p95 (ms) | CPU % |
|---|---|---|---|---|---|---|
| idle | 1.1 / **2.4** / – | – / – / – | **90.9** / 95.8 / – | 4.09 / 4.12 / – | **0.00** / 0.00 / – | **0.4** / 0.9 / – |
| scroll | 72.8 / **103.5** / – | – / – / – | 45.1 / **13.3** / – | 29.89 / **24.50** / – | **0.43** / 5.60 / – | 162.2 / **131.7** / – |
| sheet | 57.5 / **112.3** / – | – / – / – | 99.1 / **3.6** / – | 24.91 / **7.83** / – | 0.22 / **0.04** / – | **23.2** / 32.4 / – |


| event | app time (ms) | app wait (ms) | frames presented | CPU % |
|---|---|---|---|---|

### SM-S918B · soma · Android 14 · SM8550 · – · 120.0 Hz

Runs — vieww-cpu: PASS, vieww-gpu: PASS
- vieww-cpu frame rate: `window#primary reports 120.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 8.33 ms)` · `window#primary asks for 120 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)` · `window#primary frame rate 120 -> 60 Hz on a 120 Hz panel; paced by the window; last 120 frames: 21 missed a vsync at 120 Hz; own work p50 0.04 / p95 34.35 ms against the panel's 8.33 ms` · `window#primary frame rate 60 -> 120 Hz on a 120 Hz panel; paced by the window; last 120 frames: 0 missed a vsync at 60 Hz; own work p50 13.64 / p95 18.01 ms against the panel's 8.33 ms; probing the panel's rate`
- vieww-gpu frame rate: `window#primary reports 120.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 8.33 ms)` · `window#primary asks for 120 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)` · `window#primary frame rate 120 -> 60 Hz on a 120 Hz panel; paced by the window; last 120 frames: 27 missed a vsync at 120 Hz; own work p50 0.03 / p95 27.68 ms against the panel's 8.33 ms` · `window#primary frame rate 60 -> 120 Hz on a 120 Hz panel; paced by the window; last 120 frames: 1 missed a vsync at 60 Hz; own work p50 0.07 / p95 16.22 ms against the panel's 8.33 ms; probing the panel's rate`

_Firebase Test Lab (free): Vieww CPU and GPU only. Presented fps and jank come from each app's own frame log, as Test Lab has no compositor counts._
- vieww-cpu: `blur 8 MiB (tier high), fill off (tier high), raster threads serial (tier high); GPU path at full resolution; text crisp on; startup: before run 86 ms | app setup 0.2 | event loop started 0.0 | resumed 14.4 | window created 0.0 | present ready 0.4 | accessibility and show 0.0 | tree built 32.3 | window ready 0.4 | until first draw 0.0 | app before-frame hooks 3.5 | first build and layout 12.5 | first raster and present 26.2 = 176.0 ms from process start`

| | Vieww CPU / Vieww GPU / Valdi |
|---|---|
| cold start (ms) | **177** / 204 / – |
| memory after the run, PSS (MB) | **163.3** / 256.1 / – |
| APK (MB) | 161.5 / 161.5 / – |

| phase | presented fps | frame gap p95 (ms) | jank % | app work p95 (ms) | app wait p95 (ms) | CPU % |
|---|---|---|---|---|---|---|
| idle | **10.9** / 1.3 / – | – / – / – | 97.3 / **92.3** / – | 17.56 / **0.17** / – | 0.27 / **0.00** / – | 15.0 / **0.2** / – |
| scroll | 74.4 / **79.1** / – | – / – / – | 33.5 / **31.5** / – | 34.62 / **27.87** / – | 0.21 / **0.05** / – | 39.4 / **35.0** / – |
| sheet | 48.8 / **59.4** / – | – / – / – | 99.0 / **93.2** / – | 39.01 / **16.84** / – | 0.26 / **0.05** / – | 72.1 / **34.8** / – |


| event | app time (ms) | app wait (ms) | frames presented | CPU % |
|---|---|---|---|---|

### SM-S918B · three · Android 14 · SM8550 · – · 120.0 Hz

Runs — vieww-cpu: PASS, vieww-gpu: PASS
- vieww-cpu frame rate: `window#primary reports 120.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 8.33 ms)` · `window#primary asks for 120 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)` · `window#primary frame rate 120 -> 60 Hz on a 120 Hz panel; paced by the window; last 120 frames: 238 missed a vsync at 120 Hz; own work p50 19.35 / p95 24.62 ms against the panel's 8.33 ms` · `window#primary frame rate 60 -> 120 Hz on a 120 Hz panel; paced by the window; last 120 frames: 104 missed a vsync at 60 Hz; own work p50 19.26 / p95 24.55 ms against the panel's 8.33 ms; probing the panel's rate`
- vieww-gpu frame rate: `window#primary reports 120.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 8.33 ms)` · `window#primary asks for 120 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)` · `window#primary frame rate 120 -> 60 Hz on a 120 Hz panel; paced by the window; last 120 frames: 121 missed a vsync at 120 Hz; own work p50 1.57 / p95 1.88 ms against the panel's 8.33 ms` · `window#primary frame rate 60 -> 120 Hz on a 120 Hz panel; paced by the window; last 120 frames: 0 missed a vsync at 60 Hz; own work p50 1.64 / p95 1.87 ms against the panel's 8.33 ms` · `window#primary frame rate 120 -> 60 Hz on a 120 Hz panel; paced by the window; last 120 frames: 65 missed a vsync at 120 Hz; own work p50 1.62 / p95 1.72 ms against the panel's 8.33 ms`

_Firebase Test Lab (free): Vieww CPU and GPU only. Presented fps and jank come from each app's own frame log, as Test Lab has no compositor counts._
- vieww-cpu: `blur 8 MiB (tier high), fill off (tier high), raster threads serial (tier high); GPU path at full resolution; text crisp on; startup: before run 98 ms | app setup 0.1 | event loop started 0.0 | resumed 14.0 | window created 0.0 | present ready 0.4 | accessibility and show 0.0 | tree built 77.8 | window ready 70.3 | until first draw 0.1 | app before-frame hooks 24.1 | first build and layout 4.6 | first raster and present 23.2 = 312.5 ms from process start`

| | Vieww CPU / Vieww GPU / Valdi |
|---|---|
| cold start (ms) | 314 / **267** / – |
| memory after the run, PSS (MB) | 132.7 / **79.3** / – |
| APK (MB) | 161.5 / 161.5 / – |

| phase | presented fps | frame gap p95 (ms) | jank % | app work p95 (ms) | app wait p95 (ms) | CPU % |
|---|---|---|---|---|---|---|
| idle | 30.5 / **69.1** / – | – / – / – | 99.7 / **70.2** / – | 24.91 / **1.72** / – | 0.46 / **0.08** / – | **114.2** / 135.8 / – |
| scroll | 39.1 / **57.7** / – | – / – / – | 97.2 / **70.4** / – | 16.59 / **1.92** / – | 0.54 / **0.09** / – | **138.1** / 148.5 / – |
| sheet | 31.8 / **59.9** / – | – / – / – | 99.2 / 99.2 / – | 24.62 / **1.63** / – | 0.45 / **0.08** / – | 119.0 / 119.8 / – |


| event | app time (ms) | app wait (ms) | frames presented | CPU % |
|---|---|---|---|---|

### SM-S918B · travelnn · Android 14 · SM8550 · – · 120.0 Hz

Runs — vieww-cpu: PASS, vieww-gpu: PASS
- vieww-cpu frame rate: `window#primary reports 120.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 8.33 ms)` · `window#primary asks for 120 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)`
- vieww-gpu frame rate: `window#primary reports 120.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 8.33 ms)` · `window#primary asks for 120 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)`

_Firebase Test Lab (free): Vieww CPU and GPU only. Presented fps and jank come from each app's own frame log, as Test Lab has no compositor counts._
- vieww-cpu: `blur 8 MiB (tier high), fill off (tier high), raster threads serial (tier high); GPU path at full resolution; text crisp on; startup: before run 85 ms | app setup 0.1 | event loop started 0.0 | resumed 12.7 | window created 0.0 | present ready 0.5 | accessibility and show 0.0 | tree built 3.2 | window ready 3.1 | until first draw 0.1 | app before-frame hooks 8.5 | first build and layout 8.1 | first raster and present 26.0 = 147.5 ms from process start`

| | Vieww CPU / Vieww GPU / Valdi |
|---|---|
| cold start (ms) | **149** / 179 / – |
| memory after the run, PSS (MB) | 140.8 / **100.4** / – |
| APK (MB) | 161.5 / 161.5 / – |

| phase | presented fps | frame gap p95 (ms) | jank % | app work p95 (ms) | app wait p95 (ms) | CPU % |
|---|---|---|---|---|---|---|
| idle | 3.5 / **4.9** / – | – / – / – | 74.3 / **67.3** / – | 0.20 / **0.12** / – | **0.00** / 0.00 / – | 0.3 / 0.3 / – |
| scroll | 118.2 / 120.3 / – | – / – / – | 0.8 / **0.1** / – | **6.64** / 7.70 / – | **3.43** / 7.67 / – | 60.0 / **45.7** / – |
| sheet | 117.4 / 119.2 / – | – / – / – | 0.9 / **0.4** / – | 0.31 / **0.07** / – | **0.00** / 0.00 / – | 9.7 / **5.2** / – |


| event | app time (ms) | app wait (ms) | frames presented | CPU % |
|---|---|---|---|---|

### SM-S918B · twin · Android 14 · SM8550 · – · 120.0 Hz

Runs — vieww-cpu: PASS, vieww-gpu: PASS
- vieww-cpu frame rate: `window#primary reports 120.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 8.33 ms)` · `window#primary asks for 120 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)`
- vieww-gpu frame rate: `window#primary reports 120.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 8.33 ms)` · `window#primary asks for 120 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)`

_Firebase Test Lab (free): Vieww CPU and GPU only. Presented fps and jank come from each app's own frame log, as Test Lab has no compositor counts._
- vieww-cpu: `blur 8 MiB (tier high), fill off (tier high), raster threads serial (tier high); GPU path at full resolution; text crisp on; startup: before run 94 ms | app setup 0.1 | event loop started 0.0 | resumed 15.8 | window created 0.0 | present ready 0.4 | accessibility and show 0.0 | tree built 11.2 | window ready 4.3 | until first draw 0.1 | app before-frame hooks 7.3 | first build and layout 10.5 | first raster and present 22.8 = 166.2 ms from process start`

| | Vieww CPU / Vieww GPU / Valdi |
|---|---|
| cold start (ms) | **168** / 184 / – |
| memory after the run, PSS (MB) | 98.3 / **78.8** / – |
| APK (MB) | 161.5 / 161.5 / – |

| phase | presented fps | frame gap p95 (ms) | jank % | app work p95 (ms) | app wait p95 (ms) | CPU % |
|---|---|---|---|---|---|---|
| idle | **3.8** / 3.6 / – | – / – / – | 97.4 / 94.4 / – | 0.21 / **0.17** / – | **0.00** / 0.00 / – | 0.4 / **0.3** / – |
| scroll | 118.0 / 120.2 / – | – / – / – | 1.2 / **0.2** / – | 6.93 / **1.59** / – | **0.93** / 8.69 / – | 65.4 / **19.3** / – |
| sheet | 119.8 / 121.5 / – | – / – / – | **0.0** / 0.0 / – | 3.48 / **1.02** / – | **0.61** / 7.73 / – | 13.8 / **5.2** / – |


| event | app time (ms) | app wait (ms) | frames presented | CPU % |
|---|---|---|---|---|

### SM-S918B · u · Android 14 · SM8550 · – · 120.0 Hz

Runs — vieww-cpu: PASS, vieww-gpu: PASS
- vieww-cpu frame rate: `window#primary reports 120.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 8.33 ms)` · `window#primary asks for 120 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)` · `window#primary frame rate 120 -> 60 Hz on a 120 Hz panel; paced by the window; last 120 frames: 120 missed a vsync at 120 Hz; own work p50 47.40 / p95 49.10 ms against the panel's 8.33 ms` · `window#primary frame rate 60 -> 120 Hz on a 120 Hz panel; paced by the window; last 120 frames: 206 missed a vsync at 60 Hz; own work p50 46.68 / p95 49.07 ms against the panel's 8.33 ms; probing the panel's rate`
- vieww-gpu frame rate: `window#primary reports 120.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 8.33 ms)` · `window#primary asks for 120 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)`

_Firebase Test Lab (free): Vieww CPU and GPU only. Presented fps and jank come from each app's own frame log, as Test Lab has no compositor counts._
- vieww-cpu: `blur 8 MiB (tier high), fill off (tier high), raster threads serial (tier high); GPU path at full resolution; text crisp on; startup: before run 91 ms | app setup 0.1 | event loop started 0.0 | resumed 15.1 | window created 0.0 | present ready 0.4 | accessibility and show 0.0 | tree built 33.8 | window ready 0.9 | until first draw 0.0 | app before-frame hooks 5.6 | first build and layout 8.7 | first raster and present 35.9 = 192.0 ms from process start`

| | Vieww CPU / Vieww GPU / Valdi |
|---|---|
| cold start (ms) | **193** / 218 / – |
| memory after the run, PSS (MB) | 175.6 / **127.9** / – |
| APK (MB) | 161.5 / 161.5 / – |

| phase | presented fps | frame gap p95 (ms) | jank % | app work p95 (ms) | app wait p95 (ms) | CPU % |
|---|---|---|---|---|---|---|
| idle | 20.8 / **120.9** / – | – / – / – | 99.5 / **0.2** / – | 48.96 / **10.74** / – | 0.24 / **0.12** / – | 96.8 / **26.7** / – |
| scroll | 36.2 / **115.3** / – | – / – / – | 64.2 / **4.3** / – | 52.44 / **11.48** / – | 0.74 / **0.12** / – | 90.9 / **31.0** / – |
| sheet | 20.1 / **120.0** / – | – / – / – | 98.8 / **2.1** / – | 60.32 / **11.32** / – | 0.23 / **0.13** / – | 100.5 / **30.5** / – |


| event | app time (ms) | app wait (ms) | frames presented | CPU % |
|---|---|---|---|---|

### SM-S918B · upxcale · Android 14 · SM8550 · – · 120.0 Hz

Runs — vieww-cpu: PASS, vieww-gpu: PASS
- vieww-cpu frame rate: `window#primary reports 120.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 8.33 ms)` · `window#primary asks for 120 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)`
- vieww-gpu frame rate: `window#primary reports 120.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 8.33 ms)` · `window#primary asks for 120 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)`

_Firebase Test Lab (free): Vieww CPU and GPU only. Presented fps and jank come from each app's own frame log, as Test Lab has no compositor counts._
- vieww-cpu: `blur 8 MiB (tier high), fill off (tier high), raster threads serial (tier high); GPU path at full resolution; text crisp on; startup: before run 88 ms | app setup 0.2 | event loop started 0.0 | resumed 13.9 | window created 0.0 | present ready 0.4 | accessibility and show 0.0 | tree built 41.2 | window ready 0.6 | until first draw 0.0 | app before-frame hooks 5.2 | first build and layout 6.7 | first raster and present 28.6 = 185.3 ms from process start`

| | Vieww CPU / Vieww GPU / Valdi |
|---|---|
| cold start (ms) | **186** / 207 / – |
| memory after the run, PSS (MB) | **328.5** / 435.5 / – |
| APK (MB) | 161.5 / 161.5 / – |

| phase | presented fps | frame gap p95 (ms) | jank % | app work p95 (ms) | app wait p95 (ms) | CPU % |
|---|---|---|---|---|---|---|
| idle | **1.6** / 1.2 / – | – / – / – | 93.8 / 91.7 / – | 0.22 / **0.15** / – | **0.00** / 0.00 / – | 0.2 / 0.2 / – |
| scroll | 114.5 / 118.9 / – | – / – / – | 1.9 / **1.1** / – | 10.01 / **5.95** / – | **0.61** / 7.83 / – | 101.5 / **41.4** / – |
| sheet | **87.0** / 62.2 / – | – / – / – | **4.9** / 16.5 / – | **15.72** / 50.16 / – | 0.21 / **0.00** / – | **33.4** / 56.4 / – |


| event | app time (ms) | app wait (ms) | frames presented | CPU % |
|---|---|---|---|---|

### SM-S918B · vavlt · Android 14 · SM8550 · – · 120.0 Hz

Runs — vieww-cpu: PASS, vieww-gpu: PASS
- vieww-cpu frame rate: `window#primary reports 120.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 8.33 ms)` · `window#primary asks for 120 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)` · `window#primary frame rate 120 -> 60 Hz on a 120 Hz panel; paced by the window; last 120 frames: 18 missed a vsync at 120 Hz; own work p50 0.05 / p95 30.88 ms against the panel's 8.33 ms`
- vieww-gpu frame rate: `window#primary reports 120.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 8.33 ms)` · `window#primary asks for 120 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)`

_Firebase Test Lab (free): Vieww CPU and GPU only. Presented fps and jank come from each app's own frame log, as Test Lab has no compositor counts._
- vieww-cpu: `blur 8 MiB (tier high), fill off (tier high), raster threads serial (tier high); GPU path at full resolution; text crisp on; startup: before run 99 ms | app setup 0.1 | event loop started 0.0 | resumed 15.2 | window created 0.0 | present ready 0.4 | accessibility and show 0.0 | tree built 2.9 | window ready 2.8 | until first draw 0.1 | app before-frame hooks 8.4 | first build and layout 11.3 | first raster and present 56.6 = 196.6 ms from process start`

| | Vieww CPU / Vieww GPU / Valdi |
|---|---|
| cold start (ms) | 198 / 202 / – |
| memory after the run, PSS (MB) | 145.6 / **104.2** / – |
| APK (MB) | 161.5 / 161.5 / – |

| phase | presented fps | frame gap p95 (ms) | jank % | app work p95 (ms) | app wait p95 (ms) | CPU % |
|---|---|---|---|---|---|---|
| idle | 0.2 / 0.2 / – | – / – / – | 50.0 / 50.0 / – | **0.07** / 0.08 / – | **0.00** / 0.00 / – | **0.0** / 0.0 / – |
| scroll | 107.9 / **122.3** / – | – / – / – | 6.7 / **1.1** / – | 15.30 / **2.25** / – | 0.24 / **0.10** / – | 24.6 / **9.7** / – |
| sheet | 69.2 / **120.2** / – | – / – / – | 58.6 / **0.2** / – | 25.31 / **8.09** / – | **0.22** / 5.16 / – | 23.1 / **7.5** / – |


| event | app time (ms) | app wait (ms) | frames presented | CPU % |
|---|---|---|---|---|

### Across phones · median presented fps

| phase | SM-S918B · snapsearch | SM-S918B · soma | SM-S918B · three | SM-S918B · travelnn | SM-S918B · twin | SM-S918B · u | SM-S918B · upxcale | SM-S918B · vavlt |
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
