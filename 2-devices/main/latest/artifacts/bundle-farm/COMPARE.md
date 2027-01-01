# Valdi vs Vieww — Market Watch

bundle · run: https://github.com/tejakota/vieww_prod/actions/runs/53185395541 · 7bd966b083 · Firebase Test Lab (free) · phases: scroll, sheet, idle

Same screen in both frameworks (identical data generator, tick rule and schedule; each app's tests check its data against the same rows). Cells read **Vieww CPU / Vieww GPU / Valdi**; the clearly best of them (by 5% or more) is bold.

## Phones (Firebase Test Lab)

### SM-S918B · Android 14 · SM8550 · – · 120.0 Hz

Runs — vieww-cpu: PASS, vieww-gpu: PASS
- vieww-cpu frame rate: `window#primary reports 120.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 8.33 ms)` · `window#primary asks for 120 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)` · `window#primary frame rate 120 -> 60 Hz on a 120 Hz panel; paced by the window; last 120 frames: 25 missed a vsync at 120 Hz; own work p50 6.98 / p95 34.17 ms against the panel's 8.33 ms`
- vieww-gpu frame rate: `window#primary reports 120.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 8.33 ms)` · `window#primary asks for 120 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)`

_Firebase Test Lab (free): Vieww CPU and GPU only. Presented fps and jank come from each app's own frame log, as Test Lab has no compositor counts._
- vieww-cpu: `blur 8 MiB (tier high), fill off (tier high), raster threads serial (tier high); GPU path at full resolution; text crisp on; startup: before run 231 ms | app setup 0.1 | event loop started 0.0 | resumed 18.0 | window created 0.0 | present ready 0.5 | accessibility and show 0.0 | tree built 26.6 | window ready 3.2 | until first draw 0.0 | app before-frame hooks 14.1 | first build and layout 12.3 | first raster and present 71.0 = 377.2 ms from process start`

| | Vieww CPU / Vieww GPU / Valdi |
|---|---|
| cold start (ms) | 396 / **363** / – |
| memory after the run, PSS (MB) | 461.8 / **322.8** / – |
| APK (MB) | 161.6 / 161.6 / – |

| phase | presented fps | frame gap p95 (ms) | jank % | app work p95 (ms) | app wait p95 (ms) | CPU % |
|---|---|---|---|---|---|---|
| idle | 0.2 / 0.2 / – | – / – / – | 50.0 / 50.0 / – | 1.86 / **1.30** / – | **0.00** / 0.00 / – | **0.1** / 0.3 / – |
| scroll | 68.8 / **117.8** / – | – / – / – | 41.9 / **0.0** / – | 34.17 / **9.67** / – | **0.44** / 5.94 / – | 165.4 / **90.4** / – |
| sheet | 57.1 / **118.3** / – | – / – / – | 99.1 / **1.5** / – | 25.82 / **7.67** / – | 0.22 / **0.03** / – | **21.4** / 28.8 / – |


| event | app time (ms) | app wait (ms) | frames presented | CPU % |
|---|---|---|---|---|

## Reading this

- **Presented fps** is what a user sees. A phase that changes something every frame can show at most the panel's rate.
- **Idle** phases should present nothing; any frames there are wasted battery.
- Valdi runs as native Android views drawn by HWUI; Vieww draws its own surface, on its CPU rasterizer or its GPU path.
- A production Valdi build narrates nothing (its runtime logs are compiled out), so the runner reads its phases from the schedule both apps share — 'app work' is blank for Valdi, its JS-side numbers being unobservable in a build that ships; the compositor and HWUI numbers cover it.
- Flutter's app work is its build on the UI thread plus its raster on the raster thread, from the engine's own frame timings. The two overlap, so a frame can be on time with work above the budget.
- **App wait** is the other half of a frame's wall clock beside app work: what the display made the frame wait (the image acquire and the flight-slot fence). Runs from before the field was logged show a dash there — and their work counts the waits in, so it runs high beside a new run's work + wait.
- Valdi's continuous phases are paced on its platform draw callback (`onNextDraw`), Vieww's on `before_frame`: one change per drawn frame on both sides.
- Configurations run in the order Vieww CPU → Valdi → Flutter (when it is in the run) → Vieww CPU (serial, the A/B leg) → Vieww GPU with a minute's rest between, so heat from one run does not throttle the next; the thermal phase (60 s of live load) shows sustained behaviour. The serial leg draws the same screen with the raster walk pinned to one core (`debug.mw.threads=0`): the same-unit measure of what the row-parallel walk bought.
