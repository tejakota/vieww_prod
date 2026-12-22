#!/usr/bin/env python3
"""Wright, end to end, against a hosted model: the interview, a run, the
checks, a receipt that verifies. What CI cannot get from the mock provider.

    WRIGHT_SECRET_WRIGHT_ZAI=…  python3 scripts/e2e/hosted_model.py [out-dir]

Environment:
    WRIGHT_BIN       the wright binary (default: target/debug/wright)
    E2E_PROVIDER     a provider line for config.kdl (default: the built-in
                     Z.ai provider, whose key is WRIGHT_SECRET_WRIGHT_ZAI)
    E2E_MODEL        the model (default: glm-5.3-flash)
    E2E_PRICE        "in out cached" USD per million tokens
                     (default: 0.04 0.08 0.01)
    E2E_REQUIRE_KEY  1 = no key is a failure; otherwise it is a skip

Costs about $0.001 with the defaults. Writes everything it saw to out-dir
(the interview, the run, the receipt check, the explanation, the report),
and a summary to $GITHUB_STEP_SUMMARY when there is one.

Exit codes: 0 passed (or skipped), 1 failed.
"""

import os
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
WRIGHT_DIR = HERE.parent.parent
REQUEST = (
    "Read sales.csv in this folder and write report.md: total revenue "
    "(units x unit_price), revenue per region sorted highest first, and the "
    "best-selling product by units. Formatted markdown."
)
FALLBACK = "Your call: choose the simplest sensible option and propose the plan now."
INTERVIEW_LIMIT_S = 600
RUN_LIMIT_S = 900


def log(msg):
    print(f"[e2e] {msg}", flush=True)


def drive_interview(wright, proj, env, transcript):
    """`wright new`, answering like a person who already said everything."""
    p = subprocess.Popen(
        [wright, "new", str(proj)],
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        env=env,
        bufsize=0,
    )
    buf, asked, t0 = b"", 0, time.time()
    with open(transcript, "wb") as out:
        while True:
            if time.time() - t0 > INTERVIEW_LIMIT_S:
                p.kill()
                out.write(b"\n[e2e] interview timed out\n")
                return False, asked
            ch = p.stdout.read(1)
            if not ch:
                break
            out.write(ch)
            sys.stdout.buffer.write(ch)
            sys.stdout.flush()
            buf += ch
            answer = None
            if buf.endswith(b"you> "):
                answer = REQUEST if asked == 0 else FALLBACK
                asked += 1
            elif buf.endswith(b"[y/N] "):
                answer = "y"
            if answer is not None:
                buf = b""
                out.write(f"{answer}\n".encode())
                p.stdin.write(f"{answer}\n".encode())
                p.stdin.flush()
                if asked > 8:
                    p.kill()
                    out.write(b"\n[e2e] the interview kept asking\n")
                    return False, asked
    return p.wait() == 0, asked


def run(cmd, env, out, limit):
    log(" ".join(str(c) for c in cmd))
    try:
        r = subprocess.run(
            cmd, env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=limit
        )
    except subprocess.TimeoutExpired:
        Path(out).write_text(f"timed out after {limit}s\n")
        return 124, ""
    text = r.stdout.decode(errors="replace")
    Path(out).write_text(text)
    print(text, flush=True)
    return r.returncode, text


def main():
    out = Path(sys.argv[1] if len(sys.argv) > 1 else tempfile.mkdtemp(prefix="wright-e2e-out-"))
    out.mkdir(parents=True, exist_ok=True)
    summary = []

    def finish(ok, why):
        line = ("PASSED" if ok else "FAILED") + f": {why}"
        log(line)
        summary.append(line)
        if os.environ.get("GITHUB_STEP_SUMMARY"):
            with open(os.environ["GITHUB_STEP_SUMMARY"], "a") as f:
                f.write("### Wright end to end against a hosted model\n\n")
                f.write("\n".join(f"- {s}" for s in summary) + "\n")
        return 0 if ok else 1

    if not os.environ.get("WRIGHT_SECRET_WRIGHT_ZAI") and not os.environ.get("E2E_PROVIDER"):
        if os.environ.get("E2E_REQUIRE_KEY") == "1":
            return finish(False, "no WRIGHT_SECRET_WRIGHT_ZAI (and no E2E_PROVIDER) on this runner")
        log("skipped: no WRIGHT_SECRET_WRIGHT_ZAI on this runner (a fork, or the secret is not set)")
        print("::warning::wright hosted-model end to end skipped: no key", flush=True)
        return 0

    wright = os.environ.get("WRIGHT_BIN") or str(WRIGHT_DIR / "target" / "debug" / "wright")
    if os.name == "nt" and not wright.endswith(".exe"):
        wright += ".exe"
    if not Path(wright).exists():
        return finish(False, f"no wright binary at {wright} (cargo build -p wright first)")

    model = os.environ.get("E2E_MODEL", "glm-5.3-flash")
    price = (os.environ.get("E2E_PRICE") or "0.04 0.08 0.01").split()
    work = Path(tempfile.mkdtemp(prefix="wright-e2e-"))
    home, proj = work / "home", work / "proj"
    home.mkdir()
    proj.mkdir()
    shutil.copy(HERE / "sales.csv", proj / "sales.csv")
    config = []
    if os.environ.get("E2E_PROVIDER"):
        config.append(os.environ["E2E_PROVIDER"])
    config += [
        f'interview model="{model}"',
        f'price model="{model}" in="{price[0]}" out="{price[1]}" cached="{price[2]}"',
        "builtin fallback=false",
    ]
    (home / "config.kdl").write_text("\n".join(config) + "\n")
    env = dict(os.environ, WRIGHT_HOME=str(home), NO_COLOR="1")

    t0 = time.time()
    ok, asked = drive_interview(wright, proj, env, out / "interview.log")
    summary.append(f"interview: {asked} answer(s), {time.time() - t0:.0f}s")
    if not ok or not (proj / "blueprint.kdl").exists():
        return finish(False, "the interview did not write a blueprint (see interview.log)")
    shutil.copy(proj / "blueprint.kdl", out / "blueprint.kdl")

    t1 = time.time()
    code, text = run([wright, "run", str(proj), "--yes", "--quiet"], env, out / "run.log", RUN_LIMIT_S)
    summary.append(f"run: exit {code}, {time.time() - t1:.0f}s")
    run([wright, "explain", str(proj)], env, out / "explain.txt", 120)
    if code != 0:
        return finish(False, "the run did not finish (see run.log and explain.txt)")

    reports = [p for p in proj.rglob("report.md") if p.stat().st_size > 0]
    if not reports:
        return finish(False, "the run finished but wrote no report.md")
    shutil.copy(reports[0], out / "report.md")

    code, _ = run([wright, "verify", str(proj)], env, out / "verify.log", 120)
    if code != 0:
        return finish(False, "the receipt did not verify (see verify.log)")
    run([wright, "spend", str(proj)], env, out / "spend.txt", 60)
    return finish(True, f"interview, run, checks and receipt with {model} in {time.time() - t0:.0f}s")


if __name__ == "__main__":
    sys.exit(main())
