# Valdi, Flutter and Vieww on Firebase Test Lab (free)

Three runs on one mid-range phone model (a Galaxy A35, 120 Hz), one per app.
Each installs that app and `probe/`, a small test app that launches it five
times cold, plays it through the schedule and measures it from outside, as
`device-farm/run-android.sh` does over adb:

- frames shown and the gaps between them, from SurfaceFlinger
- the process's CPU time and memory, per phase
- cold starts, from `am start -W`

So a production Valdi, which prints nothing, is measured like the others.
Vieww's run plays the schedule three times: the GPU path, the CPU rasterizer,
and the GPU path again. `merge_runs.py` puts the three runs into one phone's folder and
`compare_report.py` writes the report.

What to know when reading it:

- **Same model, not always the same unit.** Test Lab hands out any free phone
  of the model for each run.
- **Valdi's phases are timed by the clock**, from its first frame; the others
  announce theirs. The two agree to about a tenth of a second.
- The probe turns accessibility off for its session. With it on, Flutter and
  Android's views would do work a user's phone does not.

## Why it costs nothing

- **The Spark plan cannot be billed.** It has no payment method, and allows 5
  physical-device test runs a day. This job uses 3, one per app, and none
  unless all three APKs were built. The per-app farm runs draw on the same 5.
- **The job refuses a billable project.** It checks the project's billing
  state first and stops if billing is on (the Blaze plan), unless the
  repository variable `FIREBASE_ALLOW_BLAZE=yes` says that was meant. Blaze
  includes 30 free physical-device minutes a day, then charges for more.
- **Each run is capped** at 25 minutes, and a failed one is not repeated.

## One-time setup (about 10 minutes)

1. **Create the project.** In the [Firebase console](https://console.firebase.google.com),
   create a project and leave it on the **Spark** plan. Do not add billing.
   Note its project ID.
2. **Create a service account.** In the Google Cloud console for that
   project, go to IAM & Admin → Service accounts → Create. Give it these
   roles:
   - **Firebase Test Lab Admin**, which runs tests.
   - **Storage Object Viewer**, which reads the results.
   - **Project Viewer**, which lets it read the project's settings and
     catalog.
   Then open the account, go to Keys → Add key → JSON, and download the file.
3. **Add the GitHub secrets.** Under Settings → Secrets and variables →
   Actions → New repository secret, add:
   - `FIREBASE_PROJECT`: the project ID.
   - `FIREBASE_SA_KEY`: the whole JSON key file's contents.

## Running it

Actions → **2 · Devices** → Run workflow, with **Phone farm** set to
**"Vieww on Firebase Test Lab (free)"**. It runs from `main`. The report goes
to the run's summary and to `ci-runs/compare-main`.

## The per-app farm runs

`travelnn`, `snapsearch` and the other apps run as Game Loop tests, reading
each app's own narration; `to_farm.py` turns their logs into the same layout,
and the `FIREBASE_DEVICES` variable and `FARM_TIERS` pick their phones.

## Trying the launch on your own phone

The same launch Test Lab makes, over USB:

```console
adb shell am start -W -a com.google.intent.action.TEST_LOOP \
  -t application/javascript --ei scenario 2 \
  -n dev.vieww.marketwatch/android.app.NativeActivity
adb logcat -s vieww | grep __MW__
```

The app should play the schedule on the GPU path (`"path":"gpu"`) and close
itself after the `done` line.
