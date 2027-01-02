# Valdi vs Vieww — Market Watch

bundle · run: https://github.com/tejakota/vieww_prod/actions/runs/53247784814 · 58f328bab7 · Firebase Test Lab (free) · phases: scroll, sheet, idle

Same screen in both frameworks (identical data generator, tick rule and schedule; each app's tests check its data against the same rows). Cells read **Vieww CPU / Vieww GPU / Valdi**; the clearly best of them (by 5% or more) is bold.

## Phones (Firebase Test Lab)

### SM-S918U1 · Android 14 · SM8550 · – · 120.0 Hz

Runs — vieww-cpu: PASS, vieww-gpu: PASS
- vieww-cpu frame rate: `window#primary reports 120.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 8.33 ms)` · `window#primary asks for 120 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)` · `window#primary frame rate 120 -> 60 Hz on a 120 Hz panel; paced by the window; last 120 frames: 25 missed a vsync at 120 Hz; own work p50 7.88 / p95 37.63 ms against the panel's 8.33 ms`
- vieww-gpu frame rate: `window#primary reports 120.0Hz; frame budget follows it, falling to 60 Hz while it cannot be held` · `performance hint on (target 8.33 ms)` · `window#primary asks for 120 Hz at start; asked (ANativeWindow_setFrameRateWithChangeStrategy, seamless only)`

_Firebase Test Lab (free): Vieww CPU and GPU only. Presented fps and jank come from each app's own frame log, as Test Lab has no compositor counts._
- vieww-cpu: `blur off (tier medium), fill off (tier medium), raster threads serial (tier medium); GPU path at full resolution; text crisp on; startup: before run 148 ms | app setup 1.8 | event loop started 0.0 | resumed 44.5 | window created 0.0 | present ready 2.1 | accessibility and show 0.0 | tree built 55.1 | window ready 7.3 | until first draw 0.0 | app before-frame hooks 28.4 | first build and layout 149.7 | first raster and present 88.9 = 526.3 ms from process start`

| | Vieww CPU / Vieww GPU / Valdi |
|---|---|
| cold start (ms) | 535 / **375** / – |
| memory after the run, PSS (MB) | 449.5 / **313.9** / – |
| APK (MB) | 161.6 / 161.6 / – |

| phase | presented fps | frame gap p95 (ms) | jank % | app work p95 (ms) | app wait p95 (ms) | CPU % |
|---|---|---|---|---|---|---|
| idle | 0.2 / 0.2 / – | – / – / – | 50.0 / 50.0 / – | 1.27 / **0.99** / – | **0.00** / 0.00 / – | **0.0** / 0.1 / – |
| scroll | 62.2 / **117.6** / – | – / – / – | 71.9 / **0.3** / – | 38.11 / **8.62** / – | **0.43** / 6.45 / – | 174.5 / **89.4** / – |
| sheet | 57.6 / **120.4** / – | – / – / – | 99.1 / **0.0** / – | 24.79 / **8.03** / – | 0.23 / **0.10** / – | **22.9** / 31.0 / – |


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
