#!/usr/bin/env python3
"""One phone from three Test Lab runs, for compare_report.py.

    merge_runs.py --runs RESULTS --out FARM [--apk app=FILE ...]
    merge_runs.py --self-test

Each app is a Test Lab run of its own (firebase/probe measures it), so its
files come back in a folder of their own. The runs are asked for on one phone
model; this puts every run of a model into one FARM/<model>/mw, as
run-android.sh would have left it. The phone's facts are the same in each; the
sizes of the APKs that were tested are added here.
"""

import argparse
import pathlib
import re
import shutil
import tempfile


def kv(path):
    return dict(line.split("=", 1) for line in path.read_text(errors="replace").splitlines() if "=" in line)


def merge(runs, out, apks=()):
    phones = {}
    for result in sorted(runs.rglob("mw/result.txt")):
        info = kv(result)
        model = info.get("model") or "phone"
        mw = out / re.sub(r"[^A-Za-z0-9._-]+", "_", model) / "mw"
        for leg in (d for d in result.parent.iterdir() if d.is_dir()):
            shutil.copytree(leg, mw / leg.name, dirs_exist_ok=True)
        before = phones.setdefault(mw, {})
        # Every app is one third of the comparison: any that failed fails it.
        status = "FAIL" if "FAIL" in (before.get("status"), info.get("status")) else "PASS"
        before.update(info, status=status)
    for mw, info in phones.items():
        for app, apk in apks:
            if apk.is_file():
                info[f"apk_file_bytes_{app}"] = apk.stat().st_size
        mw.mkdir(parents=True, exist_ok=True)
        (mw / "result.txt").write_text("".join(f"{k}={v}\n" for k, v in info.items()))
    return sorted(phones)


def self_test():
    with tempfile.TemporaryDirectory() as t:
        tmp = pathlib.Path(t)
        for app, leg in (("vieww", "vieww-gpu"), ("valdi", "valdi")):
            mw = tmp / "runs" / app / "a35x-34-en-portrait" / "artifacts" / "sdcard" / "mw"
            (mw / leg).mkdir(parents=True)
            (mw / leg / "runner.jsonl").write_text("{}\n")
            (mw / "result.txt").write_text(f"model=SM-A356E\n{leg}_status=PASS\nstatus={'PASS' if app == 'vieww' else 'FAIL'}\n")
        apk = tmp / "a.apk"
        apk.write_bytes(b"1234")
        [mw] = merge(tmp / "runs", tmp / "farm", [("valdi", apk)])
        info = kv(mw / "result.txt")
        assert mw.parent.name == "SM-A356E" and info["status"] == "FAIL", info
        assert info["vieww-gpu_status"] == info["valdi_status"] == "PASS" and info["apk_file_bytes_valdi"] == "4", info
        assert (mw / "vieww-gpu" / "runner.jsonl").is_file() and (mw / "valdi" / "runner.jsonl").is_file()
    print("merge_runs self-test: ok")


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--runs", type=pathlib.Path)
    ap.add_argument("--out", type=pathlib.Path)
    ap.add_argument("--apk", action="append", default=[], metavar="APP=FILE")
    ap.add_argument("--self-test", action="store_true")
    a = ap.parse_args()
    if a.self_test:
        self_test()
        return
    apks = [(s.split("=", 1)[0], pathlib.Path(s.split("=", 1)[1])) for s in a.apk]
    phones = merge(a.runs, a.out, apks)
    print("phones:", ", ".join(p.parent.name for p in phones) or "none")
    raise SystemExit(0 if phones else 1)


if __name__ == "__main__":
    main()
