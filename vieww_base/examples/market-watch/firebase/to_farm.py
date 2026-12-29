#!/usr/bin/env python3
"""Firebase Test Lab's Game Loop results -> the layout compare_report.py reads.

    to_farm.py --results DIR --out DIR
    to_farm.py --self-test

Test Lab keeps each phone's device log as a file named `logcat` somewhere
under its results directory. On a Game Loop run Market Watch is launched once
per scenario (1: CPU rasterizer, 2: GPU path) and narrates the same `__MW__`
lines it prints for the device runner. This splits each phone's log at every
launch's `start` line and writes, per phone, the files the AWS runner would
have:

    OUT/<model>/mw/result.txt               device facts, statuses, mode=firebase
    OUT/<model>/mw/vieww-cpu/events.jsonl   that launch's __MW__ events
    OUT/<model>/mw/vieww-cpu/runner.jsonl   each phase's wall time
    OUT/<model>/mw/vieww-cpu/logcat.txt     that launch's `vieww: ` lines

Flutter's Market Watch (compare/flutter) is a second app run on the same
phones: its log becomes OUT/<model>/mw/flutter/, beside Vieww's.

There is no SurfaceFlinger timestats on Test Lab, so the report reads
presented fps and jank from the app's own frame log there (it says so).
"""

import argparse
import json
import pathlib
import re
import sys

# The two runs the comparison report reads, and the rest of an app's own
# scenario (vieww_platform_winit::farm::Path): the GPU path at full resolution
# and the three launches of the automatic choice. Those are filed beside the
# first two and summarised in scenarios.json (`scenario_rows`), which
# scenario_table.py turns into a table; the comparison report ignores them.
PATHS = {"cpu": "vieww-cpu", "gpu": "vieww-gpu", "gpu-full": "vieww-gpufull",
         "flutter": "flutter",
         "auto-1": "vieww-auto1", "auto-2": "vieww-auto2", "auto-3": "vieww-auto3"}


def launches(text):
    """The log split into launches: [(events, rate_lines)], in order."""
    out = []
    for line in text.splitlines():
        if "__MW__ " in line:
            raw = line.split("__MW__ ", 1)[1].strip()
            try:
                event = json.loads(raw)
            except ValueError:
                continue
            if event.get("ev") == "start" or not out:
                out.append(([], []))
            out[-1][0].append(event)
        elif "vieww: " in line and out:
            out[-1][1].append(line)
    return out


def scenario_rows(results):
    """Every launch of every phone's log, as plain rows: which app, which
    path, start-up, memory at the start and at the end, what the framework
    chose, where the picture went, and each phase's frame numbers."""
    rows = []
    for log in sorted(p for p in results.rglob("logcat*") if p.is_file()):
        runs = launches(log.read_text(errors="replace"))
        # The phone says who it is before each launch's `start`, which is
        # where a launch is cut: one answer for the whole log.
        device = next((e for events, _ in runs for e in events if e.get("ev") == "device"), {})
        for events, _ in runs:
            start = next((e for e in events if e.get("ev") == "start"), None)
            if not start:
                continue
            first = lambda name: next((e for e in events if e.get("ev") == name), {})  # noqa: E731
            row = {
                "model": device.get("model") or log.parent.name,
                "soc": device.get("soc", ""),
                "android": device.get("android", ""),
                "app": start.get("app", ""),
                "path": start.get("path", ""),
                "finished": any(e.get("ev") == "done" for e in events),
                "cold_start_ms": first("first_frame").get("since_process_ms"),
                "pss_start_kb": first("mem_start").get("pss_kb"),
                "pss_end_kb": first("mem").get("pss_kb"),
                "choice": first("choice").get("text"),
                "shot": first("shot").get("text"),
                "quality": first("quality").get("text") or first("quality").get("line"),
                "phases": {},
            }
            marks = [(e["phase"], e["t"]) for e in events if e.get("ev") == "phase" and "t" in e]
            end = next((e["t"] for e in events if e.get("ev") == "done" and "t" in e), None)
            wall = {name: (marks[i + 1][1] if i + 1 < len(marks) else end) for i, (name, _) in enumerate(marks)}
            began = dict(marks)
            for e in events:
                if e.get("ev") != "stats" or "phase" not in e:
                    continue
                name = e["phase"]
                seconds = None
                if wall.get(name) is not None and name in began:
                    seconds = (wall[name] - began[name]) / 1000.0
                frames = e.get("frames") or 0
                stages = e.get("stages_ms") or {}
                row["phases"][name] = {
                    "frames": frames,
                    "seconds": round(seconds, 2) if seconds else None,
                    "fps": round(frames / seconds, 1) if seconds else None,
                    "work_ms": (e.get("work_ms") or [None])[0],
                    "work_p95_ms": (e.get("work_ms") or [None, None])[1],
                    "hook_ms": (e.get("hook_ms") or [None])[0],
                    "cpu_raster_ms": (stages.get("cpu_raster") or [None])[0],
                    "gpu_frames": e.get("gpu_frames"),
                    "jank": e.get("jank"),
                }
            rows.append(row)
    return rows


def scenario_table(rows):
    """`scenario_rows` as Markdown: one line per launch."""
    def mb(kb):
        return "–" if kb is None else f"{float(kb) / 1024:.0f}"

    def cell(phase):
        if not phase or phase.get("fps") is None:
            return "–"
        work = phase.get("work_ms")
        return f"{phase['fps']:.0f} fps" + ("" if work is None else f" ({work:.1f} ms)")

    names = []
    for row in rows:
        for name in row["phases"]:
            if name not in names:
                names.append(name)
    head = ["phone", "app", "path", "finished", "cold start (ms)", "PSS at start / end (MB)"] + names + ["GPU frames", "chose", "picture"]
    md = ["## Every scenario", "",
          "Frames a second are frames presented over the phase's length; in brackets, the median work of a frame.",
          "", "| " + " | ".join(head) + " |", "|" + "---|" * len(head)]
    for row in rows:
        cold = row.get("cold_start_ms")
        gpu = sum((p.get("gpu_frames") or 0) for p in row["phases"].values())
        frames = sum((p.get("frames") or 0) for p in row["phases"].values())
        md.append("| " + " | ".join([
            row["model"], row["app"], row["path"], "yes" if row["finished"] else "**no**",
            "–" if cold is None else f"{float(cold):.0f}",
            f"{mb(row.get('pss_start_kb'))} / {mb(row.get('pss_end_kb'))}",
            *[cell(row["phases"].get(name)) for name in names],
            f"{gpu} of {frames}",
            row.get("choice") or "–",
            row.get("shot") or "–",
        ]) + " |")
    return "\n".join(md) + "\n"


def safe(name):
    return re.sub(r"[^A-Za-z0-9._-]+", "_", name).strip("_") or "phone"


def convert(results, out, apk=None, apk_flutter=None):
    """Every phone's log under RESULTS into OUT; returns the phones written.

    APK and APK_FLUTTER, when given, are the files that were tested: their
    sizes are the report's APK row."""
    phones = []
    for log in sorted(p for p in results.rglob("logcat*") if p.is_file()):
        runs = launches(log.read_text(errors="replace"))
        if not runs:
            continue
        device = next((e for ev, _ in runs for e in ev if e.get("ev") == "device"), {})
        model = device.get("model") or log.parent.name
        # A bundle of apps launches each in turn: one report row per app.
        apps = []
        for events, _ in runs:
            app = next((e.get("app") for e in events if e.get("ev") == "start"), None)
            if app and app not in apps:
                apps.append(app)
        if len(apps) > 1:
            for app in apps:
                mine = [r for r in runs if next((e.get("app") for e in r[0] if e.get("ev") == "start"), None) == app]
                phones.append(write_phone(out, log, mine, device, f"{model} · {app}", apk))
            continue
        name = write_phone(out, log, runs, device, model, apk, apk_flutter)
        if name not in phones:
            phones.append(name)
    return phones


def write_phone(out, log, runs, device, model, apk, apk_flutter=None):
    """One phone's launches (of one app) as the files the report reads."""
    if True:
        mw = out / safe(f"{model}-{log.parent.name}") / "mw"
        info = {
            "device_name": model,
            "model": model,
            "android": device.get("android", ""),
            "soc": device.get("soc", ""),
            "mode": "firebase",
        }
        if apk and apk.is_file():
            info["apk_file_bytes_vieww"] = str(apk.stat().st_size)
        if apk_flutter and apk_flutter.is_file():
            info["apk_file_bytes_flutter"] = str(apk_flutter.stat().st_size)
        overall = "PASS"
        # The other app's log from this same phone may be filed already.
        filed = mw / "result.txt"
        if filed.is_file():
            before = dict(line.split("=", 1) for line in filed.read_text().splitlines() if "=" in line)
            overall = before.get("status", overall)
            info = {**before, **{k: v for k, v in info.items() if v}}
        for events, rate in runs:
            start = next((e for e in events if e.get("ev") == "start"), {})
            config = PATHS.get(start.get("path"))
            if not config:
                continue
            d = mw / config
            d.mkdir(parents=True, exist_ok=True)
            (d / "events.jsonl").write_text("".join(json.dumps(e) + "\n" for e in events))
            (d / "logcat.txt").write_text("".join(line + "\n" for line in rate))
            # Each phase's wall time, from one phase line to the next.
            marks = [(e["phase"], e["t"]) for e in events if e.get("ev") == "phase" and "t" in e]
            # When the last phase ended: the `done` line's time, or the `end` it
            # names where the app had to wait for its last timings.
            end = next((e.get("end", e["t"]) for e in events if e.get("ev") == "done" and "t" in e), None)
            # The app's own `proc` readings (CPU ticks over the phase, RSS
            # and battery temperature at its end): what the device runner
            # samples from adb, which Test Lab has none of.
            proc = {e["phase"]: e for e in events if e.get("ev") == "proc" and "phase" in e}
            rows = []
            for i, (name, t) in enumerate(marks):
                t_next = marks[i + 1][1] if i + 1 < len(marks) else end
                if t_next is not None:
                    row = {"phase": name, "wall_ms": round(t_next - t)}
                    for key in ("cpu_ticks", "rss_kb", "batt_temp_dC"):
                        if proc.get(name, {}).get(key) is not None:
                            row[key] = proc[name][key]
                    rows.append(row)
            (d / "runner.jsonl").write_text("".join(json.dumps(r) + "\n" for r in rows))
            budget = next((e.get("budget_ms") for e in events if e.get("ev") == "stats" and e.get("budget_ms")), None)
            if budget and "refresh_hz" not in info:
                info["refresh_hz"] = f"{1000.0 / budget:.1f}"
            # Cold start (process start to first presented frame: Test Lab's
            # launch is cold) and memory after the run.
            first = next((e for e in events if e.get("ev") == "first_frame"), {})
            if first.get("since_process_ms") is not None:
                info[f"{config}_cold_start_ms"] = f"{float(first['since_process_ms']):.0f}"
            mem = next((e for e in events if e.get("ev") == "mem"), {})
            if mem.get("pss_kb") is not None:
                info[f"{config}_pss_kb"] = str(mem["pss_kb"])
            done = any(e.get("ev") == "done" for e in events)
            info[f"{config}_status"] = "PASS" if done else "FAIL (the schedule did not finish)"
            if not done:
                overall = "FAIL"
        info["status"] = overall
        mw.mkdir(parents=True, exist_ok=True)
        (mw / "result.txt").write_text("".join(f"{k}={v}\n" for k, v in info.items()))
    return model


def self_test():
    import tempfile
    tmp = pathlib.Path(tempfile.mkdtemp())
    log = tmp / "results" / "Pixel8-34-en-portrait" / "logcat"
    log.parent.mkdir(parents=True)

    def mw(e):
        return f"11-17 10:00:00.000  123  123 I vieww   : __MW__ {json.dumps(e)}"

    lines = []
    for path, scenario in (("cpu", 1), ("gpu", 2)):
        lines += [
            mw({"fw": "vieww", "ev": "device", "scenario": scenario, "model": "Pixel 8", "android": "14", "soc": "Tensor G3"}),
            mw({"fw": "vieww", "ev": "start", "path": path, "phases": 2}),
            "11-17 10:00:00.100  123  123 I vieww   : vieww: window#primary asks for 120 Hz at start; asked",
            mw({"fw": "vieww", "ev": "phase", "phase": "scroll2k", "t": 1500.0}),
            # With the per-app scenario's extra fields (hook time, present
            # stages): unknown keys ride along untouched.
            mw({"fw": "vieww", "ev": "stats", "phase": "scroll2k", "frames": 960, "work_ms": [3, 4, 5, 6],
                "hook_ms": [1, 2, 3, 4], "gpu_frames": 0, "staged_frames": 960,
                "stages_ms": {"cpu_raster": [2.0, 3.0], "present": [0.5, 0.9]},
                "interval_ms": [8.3, 8.4, 8.6, 9.0], "jank": 2, "budget_ms": 8.33}),
            mw({"fw": "vieww", "ev": "first_frame", "since_process_ms": 412.5, "t": 300.0}),
            mw({"fw": "vieww", "ev": "proc", "phase": "scroll2k", "cpu_ticks": 400, "rss_kb": 90000,
                "batt_temp_dC": 312, "t": 9500.0}),
            mw({"fw": "vieww", "ev": "phase", "phase": "live2k", "t": 9500.0}),
            mw({"fw": "vieww", "ev": "mem", "pss_kb": 81920, "rss_kb": 120000, "t": 17500.0}),
            mw({"fw": "vieww", "ev": "done", "t": 17500.0}),
            "11-17 10:00:20.000  999  999 I other   : unrelated",
        ]
    log.write_text("\n".join(lines) + "\n")
    out = tmp / "farm"
    apk = tmp / "app.apk"
    apk.write_bytes(b"x" * (3 * 2**20))
    assert convert(tmp / "results", out, apk) == ["Pixel 8"]
    mwdir = next(out.rglob("mw"))
    info = dict(l.split("=", 1) for l in (mwdir / "result.txt").read_text().splitlines())
    assert info["vieww-cpu_status"] == "PASS" and info["vieww-gpu_status"] == "PASS", info
    assert info["refresh_hz"] == "120.0" and info["mode"] == "firebase", info
    runner = [json.loads(l) for l in (mwdir / "vieww-gpu" / "runner.jsonl").read_text().splitlines()]
    assert runner == [{"phase": "scroll2k", "wall_ms": 8000, "cpu_ticks": 400, "rss_kb": 90000, "batt_temp_dC": 312},
                      {"phase": "live2k", "wall_ms": 8000}], runner
    assert info["vieww-gpu_cold_start_ms"] == "412" and info["vieww-gpu_pss_kb"] == "81920", info
    assert info["apk_file_bytes_vieww"] == str(3 * 2**20), info
    assert "asks for 120 Hz" in (mwdir / "vieww-cpu" / "logcat.txt").read_text()
    # And the report reads it: fps from the app's own frames, 960 in 8 s.
    sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent.parent))
    import compare_report
    farm = compare_report.parse_farm(out)
    scroll = farm[0]["configs"]["vieww-gpu"]["phases"]["scroll2k"]
    assert scroll["app_fps"] == 120.0, scroll
    md = compare_report.render(farm, {"header": "", "valdi_build": {}})
    assert "| scroll2k | 120.0 / 120.0 / – |" in md, md
    assert "Firebase Test Lab" in md, md
    assert "## Phones (Firebase Test Lab)" in md, md
    assert "| cold start (ms) | 412 / 412 / – |" in md, md
    assert "| memory after the run, PSS (MB) | 80.0 / 80.0 / – |" in md, md
    assert "| APK (MB) | 3.0 / 3.0 / – |" in md, md
    assert scroll["cpu_pct"] == 50.0, scroll  # 400 ticks = 4000 ms over 8000 ms
    # Flutter's run on the same phone joins Vieww's: one phone, three columns.
    # Its `done` comes after the timings it waits for; `end` is the phase's.
    flutter = tmp / "results" / "flutter-run" / "Pixel8-34-en-portrait" / "logcat"
    flutter.parent.mkdir(parents=True)
    fl = lambda e: f"11-17 10:05:00.000  77  77 I flutter : __MW__ {json.dumps(e)}"  # noqa: E731
    flutter.write_text("\n".join([
        fl({"fw": "flutter", "ev": "device", "scenario": 1, "model": "Pixel 8", "android": "14", "soc": "Tensor G3"}),
        fl({"fw": "flutter", "ev": "start", "path": "flutter", "phases": 1, "hz": 120.0}),
        fl({"fw": "flutter", "ev": "first_frame", "since_process_ms": 300.0, "t": 200.0}),
        fl({"fw": "flutter", "ev": "phase", "phase": "scroll2k", "t": 1500.0}),
        fl({"fw": "flutter", "ev": "stats", "phase": "scroll2k", "frames": 480, "work_ms": [3, 4, 5, 6],
            "interval_ms": [8.3, 8.4, 8.6, 9.0], "jank": 48, "budget_ms": 8.33, "t": 10900.0}),
        fl({"fw": "flutter", "ev": "done", "end": 9500.0, "t": 11200.0}),
    ]) + "\n")
    out1 = tmp / "farm-flutter"
    assert convert(tmp / "results", out1, apk, apk) == ["Pixel 8"]
    assert len(list(out1.rglob("result.txt"))) == 1
    farm = compare_report.parse_farm(out1)
    assert farm[0]["configs"]["flutter"]["phases"]["scroll2k"]["app_fps"] == 60.0, farm
    md = compare_report.render(farm, {})
    assert "| scroll2k | 120.0 / 120.0 / – / 60.0 |" in md, md
    assert "| cold start (ms) | 412 / 412 / – / **300** |" in md, md
    assert "| APK (MB) | 3.0 / 3.0 / – / 3.0 |" in md, md
    flutter.unlink()
    # A bundle: two apps in one log are two rows, each with its own two paths.
    both = []
    for app in ("soma", "twin"):
        for path in ("cpu", "gpu"):
            both += [mw({"fw": "vieww", "ev": "device", "app": app, "model": "Pixel 8", "android": "14"}),
                     mw({"fw": "vieww", "ev": "start", "app": app, "path": path, "phases": 1}),
                     mw({"fw": "vieww", "ev": "phase", "phase": "scroll", "t": 1500.0}),
                     mw({"fw": "vieww", "ev": "done", "t": 7500.0})]
    log.write_text("\n".join(both) + "\n")
    out2 = tmp / "farm2"
    assert convert(tmp / "results", out2) == ["Pixel 8 · soma", "Pixel 8 · twin"]
    assert len(list(out2.rglob("events.jsonl"))) == 4
    # The rest of an app's scenario: filed, and summarised a launch a row.
    more = []
    for path, extra in (("cpu", [mw({"fw": "vieww", "ev": "shot", "text": "saved /x/farm/soma.png (720x1600, 9 bytes)"})]),
                        ("gpu-full", []),
                        ("auto-3", [mw({"fw": "vieww", "ev": "choice", "text": "gpu (calibrated earlier: cpu 30.00 ms, gpu 9.00 ms)"})])):
        more += [mw({"fw": "vieww", "ev": "device", "app": "soma", "model": "SM-A065M", "android": "15", "soc": "MT6769V"}),
                 mw({"fw": "vieww", "ev": "start", "app": "soma", "path": path, "phases": 1}),
                 mw({"fw": "vieww", "ev": "first_frame", "since_process_ms": 600.0, "t": 300.0}),
                 mw({"fw": "vieww", "ev": "mem_start", "pss_kb": 51200, "rss_kb": 70000, "t": 1500.0}),
                 mw({"fw": "vieww", "ev": "phase", "phase": "idle", "t": 1500.0}),
                 mw({"fw": "vieww", "ev": "stats", "phase": "idle", "frames": 300, "work_ms": [12.5, 14, 15, 16],
                     "hook_ms": [0.1, 0.2, 0.3, 0.4], "gpu_frames": 0 if path == "cpu" else 300,
                     "stages_ms": {"cpu_raster": [7.0, 9.0]}, "jank": 3, "budget_ms": 16.67}),
                 mw({"fw": "vieww", "ev": "mem", "pss_kb": 102400, "rss_kb": 150000, "t": 11500.0}),
                 *extra,
                 mw({"fw": "vieww", "ev": "done", "t": 11500.0})]
    log.write_text("\n".join(more) + "\n")
    out3 = tmp / "farm3"
    assert convert(tmp / "results", out3) == ["SM-A065M"]
    assert sorted(p.parent.name for p in out3.rglob("events.jsonl")) == ["vieww-auto3", "vieww-cpu", "vieww-gpufull"]
    rows = scenario_rows(tmp / "results")
    assert [r["path"] for r in rows] == ["cpu", "gpu-full", "auto-3"], rows
    assert rows[0]["phases"]["idle"] == {"frames": 300, "seconds": 10.0, "fps": 30.0, "work_ms": 12.5,
                                         "work_p95_ms": 14, "hook_ms": 0.1, "cpu_raster_ms": 7.0,
                                         "gpu_frames": 0, "jank": 3}, rows[0]
    assert rows[0]["pss_start_kb"] == 51200 and rows[0]["pss_end_kb"] == 102400 and rows[0]["finished"], rows[0]
    assert rows[2]["choice"].startswith("gpu (calibrated") and rows[0]["shot"].startswith("saved "), rows
    table = scenario_table(rows)
    assert "| SM-A065M | soma | auto-3 | yes | 600 | 50 / 100 | 30 fps (12.5 ms) | 300 of 300 | gpu (calibrated earlier: cpu 30.00 ms, gpu 9.00 ms) | – |" in table, table
    print("to_farm self-test: ok")


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--results", type=pathlib.Path)
    ap.add_argument("--out", type=pathlib.Path)
    ap.add_argument("--apk", type=pathlib.Path, help="the APK that was tested, for the report's APK row")
    ap.add_argument("--apk-flutter", type=pathlib.Path, help="Flutter's APK, the same way")
    ap.add_argument("--scenarios", type=pathlib.Path,
                    help="write every launch's numbers here as JSON, and as a Markdown table beside it (.md)")
    ap.add_argument("--self-test", action="store_true")
    a = ap.parse_args(argv)
    if a.self_test:
        self_test()
        return 0
    if not a.results or not a.out:
        ap.error("--results and --out are required")
    phones = convert(a.results, a.out, a.apk, a.apk_flutter)
    if a.scenarios:
        rows = scenario_rows(a.results)
        a.scenarios.parent.mkdir(parents=True, exist_ok=True)
        a.scenarios.write_text(json.dumps(rows, indent=1) + "\n")
        a.scenarios.with_suffix(".md").write_text(scenario_table(rows))
    print(f"to_farm: {len(phones)} phone(s): {', '.join(phones) or 'none'}")
    return 0 if phones else 1


if __name__ == "__main__":
    sys.exit(main())
