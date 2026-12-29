#!/usr/bin/env python3
"""Pick Firebase Test Lab phones for Market Watch: high refresh rate first.

    gcloud firebase test android models list --format=json > models.json
    pick_devices.py models.json [--count N] [--only "id:version,id:version"]
    pick_devices.py models.json --tiers low,mid,high [--table]
    pick_devices.py --self-test

Prints one `model=ID,version=V,orientation=portrait` per line, for
`gcloud firebase test android run --device`. Physical phones only, each at
its newest Android version. Models on PREFERRED come first, in its order: the
90 and 120 Hz panels the cadence work is about. Then any other physical phone,
newest Android first, so a catalog that has dropped them all still runs.
`--only` names the phones and skips the choosing (a repository variable,
FIREBASE_DEVICES, sets it in CI).

`--tiers` picks one phone for each tier named, in that order: `low` is what
says whether an app is usable on the phones most people have, and the list
above never reaches one. A tier's phone is the first of its list the catalog
has; when it has none of them, `low` falls back to the physical phone whose
newest Android is the oldest (the oldest hardware the lab still runs), `high`
to the PREFERRED order, and `mid` to the phone in the middle of those two.
Only phones that run 64-bit ARM code are considered — the apps ship one
arm64 library, and a 32-bit phone would only be skipped. `--prefer` names
phones (`id` or `id:version`) ahead of the `mid` and `high` lists, when a run is
about one phone. `--table` prints
the catalog's physical phones to stderr, so the lists can follow the catalog.
"""

import argparse
import json
import sys

# Firebase catalog ids, highest refresh rate and newest first. Ids missing
# from a given catalog are skipped.
PREFERRED = [
    "tokay", "caiman", "komodo", "comet",   # Pixel 9, 9 Pro, 9 Pro XL, 9 Pro Fold (120 Hz)
    "shiba", "husky", "akita",              # Pixel 8, 8 Pro, 8a (120 Hz)
    "e3q", "e2s", "e1q",                    # Galaxy S24 Ultra, S24+, S24 (120 Hz)
    "dm3q", "dm1q",                         # Galaxy S23 Ultra, S23 (120 Hz)
    "cheetah", "lynx",                      # Pixel 7 Pro (120 Hz), 7a (90 Hz)
    "b0q",                                  # Galaxy S22 Ultra (120 Hz)
    "redfin",                               # Pixel 5 (90 Hz)
]


# The same catalog ids by what the phone can do. Low: two to four gigabytes
# and an entry-level chip. Mid: the phones between.
# Weakest first: the Galaxy A04s and A12 (Exynos 850 / Helio P35) are a step
# below the A06 (Helio G85), which runs 2 to 4 of 2026-12-26 measured.
LOW = [
    "a04s", "a04e", "a12", "a05", "a06", "a13", "a14", "a15", "a16",   # Galaxy A0x/A1x
    "java", "austin", "rhode", "devon", "hawao", "fogos",      # Moto G/E
    "pettyl", "a10", "a20", "a21s", "a23", "m23",
]
MID = [
    "a36x", "a35x", "a34x", "a33x", "a54x", "a53x", "a52q", "a52sxq", "a51", "a56x", "a55x",
    "akita", "bluejay", "sunfish", "bramble", "barbet", "lynx",  # Pixel a-series
    "oriole", "redfin", "flame", "coral",
]


def runs_arm64(model):
    """Whether the phone can load an arm64 library. Unknown counts as yes."""
    abis = model.get("supportedAbis")
    return not abis or any("arm64" in a for a in abis)


def is_phone(model):
    return model.get("formFactor", "PHONE") == "PHONE"


def pick_tiers(models, tiers, prefer=()):
    physical = {m["id"]: m for m in models
                if m.get("form") == "PHYSICAL" and m.get("supportedVersionIds")
                and runs_arm64(m) and is_phone(m)}
    if not physical:
        return []
    age = lambda i: int(newest(physical[i]["supportedVersionIds"]) or 0)
    by_age = sorted(physical, key=lambda i: (age(i), i))
    chosen = []
    wanted = dict(p.partition(":")[::2] for p in prefer)

    def version(i):
        have = physical[i]["supportedVersionIds"]
        return wanted[i] if wanted.get(i) in have else newest(have)

    def take(candidates):
        for i in candidates:
            if i in physical and i not in chosen:
                chosen.append(i)
                return True
        return False

    for tier in tiers:
        if tier == "low":
            take(LOW) or take(by_age)
        elif tier == "high":
            take([*wanted, *PREFERRED]) or take(reversed(by_age))
        elif tier == "mid":
            middle = sorted(by_age, key=lambda i: abs(by_age.index(i) - len(by_age) // 2))
            take([*wanted, *MID]) or take(middle)
    return [f"model={i},version={version(i)},orientation=portrait" for i in chosen]


def table(models):
    rows = sorted((m for m in models if m.get("form") == "PHYSICAL"),
                  key=lambda m: (int(newest(m.get("supportedVersionIds") or ["0"]) or 0), m["id"]))
    for m in rows:
        print(f"  {m['id']:<14} {m.get('name', ''):<28} {m.get('formFactor', '?'):<8} "
              f"android {','.join(m.get('supportedVersionIds') or [])} abis {','.join(m.get('supportedAbis') or ['?'])}",
              file=sys.stderr)


def newest(versions):
    def key(v):
        try:
            return int(v)
        except ValueError:
            return -1
    return max(versions, key=key) if versions else None


def pick(models, count, only=""):
    if only.strip():
        out = []
        for item in only.split(","):
            model, _, version = item.strip().partition(":")
            if model:
                out.append(f"model={model}" + (f",version={version}" if version else "") + ",orientation=portrait")
        return out[:count]
    physical = {m["id"]: m for m in models
                if m.get("form") == "PHYSICAL" and m.get("supportedVersionIds")}
    order = [i for i in PREFERRED if i in physical]
    rest = sorted((i for i in physical if i not in order),
                  key=lambda i: -int(newest(physical[i]["supportedVersionIds"]) or 0))
    out = []
    for i in order + rest:
        v = newest(physical[i]["supportedVersionIds"])
        if v:
            out.append(f"model={i},version={v},orientation=portrait")
        if len(out) == count:
            break
    return out


def self_test():
    models = [
        {"id": "redfin", "form": "PHYSICAL", "supportedVersionIds": ["30"]},
        {"id": "shiba", "form": "PHYSICAL", "supportedVersionIds": ["34", "33"]},
        {"id": "MediumPhone.arm", "form": "VIRTUAL", "supportedVersionIds": ["34"]},
        {"id": "a10", "form": "PHYSICAL", "supportedVersionIds": ["29"]},
        {"id": "x1q", "form": "PHYSICAL", "supportedVersionIds": ["33"]},
    ]
    assert pick(models, 2) == ["model=shiba,version=34,orientation=portrait",
                               "model=redfin,version=30,orientation=portrait"], pick(models, 2)
    assert pick(models, 4)[2:] == ["model=x1q,version=33,orientation=portrait",
                                   "model=a10,version=29,orientation=portrait"], pick(models, 4)
    assert pick(models, 3, "husky:34, oriole") == ["model=husky,version=34,orientation=portrait",
                                                    "model=oriole,orientation=portrait"]
    catalog = [
        {"id": "tokay", "form": "PHYSICAL", "formFactor": "PHONE", "supportedVersionIds": ["36"], "supportedAbis": ["arm64-v8a"]},
        {"id": "a10", "form": "PHYSICAL", "formFactor": "PHONE", "supportedVersionIds": ["29"], "supportedAbis": ["armeabi-v7a"]},
        {"id": "a14", "form": "PHYSICAL", "formFactor": "PHONE", "supportedVersionIds": ["34"], "supportedAbis": ["arm64-v8a", "armeabi-v7a"]},
        {"id": "a54x", "form": "PHYSICAL", "formFactor": "PHONE", "supportedVersionIds": ["34"], "supportedAbis": ["arm64-v8a"]},
        {"id": "gts8", "form": "PHYSICAL", "formFactor": "TABLET", "supportedVersionIds": ["33"], "supportedAbis": ["arm64-v8a"]},
        {"id": "Pixel2.arm", "form": "VIRTUAL", "supportedVersionIds": ["30"]},
    ]
    # One per tier, low first; the 32-bit phone and the tablet never.
    assert pick_tiers(catalog, ["low", "mid", "high"]) == [
        "model=a14,version=34,orientation=portrait",
        "model=a54x,version=34,orientation=portrait",
        "model=tokay,version=36,orientation=portrait"], pick_tiers(catalog, ["low", "mid", "high"])
    # A catalog with none of the listed phones: oldest, middle, newest.
    unknown = [{"id": name, "form": "PHYSICAL", "supportedVersionIds": [v]}
               for name, v in (("p", "28"), ("q", "31"), ("r", "33"), ("s", "35"), ("t", "36"))]
    assert pick_tiers(unknown, ["low", "mid", "high"]) == [
        "model=p,version=28,orientation=portrait",
        "model=r,version=33,orientation=portrait",
        "model=t,version=36,orientation=portrait"], pick_tiers(unknown, ["low", "mid", "high"])
    assert pick_tiers(unknown, ["low"]) == ["model=p,version=28,orientation=portrait"]
    assert pick_tiers([], ["low"]) == []
    # The phone a run is about, when the catalog has it; the list when not.
    s23 = {"id": "dm3q", "form": "PHYSICAL", "supportedVersionIds": ["33", "34"], "supportedAbis": ["arm64-v8a"]}
    assert pick_tiers([*catalog, s23], ["high", "low"], ["dm3q"]) == [
        "model=dm3q,version=34,orientation=portrait",
        "model=a14,version=34,orientation=portrait"]
    assert pick_tiers([*catalog, s23], ["mid"], ["dm3q:33"]) == ["model=dm3q,version=33,orientation=portrait"]
    assert pick_tiers([*catalog, s23], ["mid"], ["dm3q:9"]) == ["model=dm3q,version=34,orientation=portrait"]
    assert pick_tiers(catalog, ["high"], ["dm3q"]) == ["model=tokay,version=36,orientation=portrait"]
    print("pick_devices self-test: ok")


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("models", nargs="?")
    ap.add_argument("--count", type=int, default=3)
    ap.add_argument("--only", default="")
    ap.add_argument("--tiers", default="", help="one phone per tier: low,mid,high")
    ap.add_argument("--prefer", default="", help="ids (or id:version) tried first for the mid and high tiers")
    ap.add_argument("--table", action="store_true", help="print the catalog's physical phones to stderr")
    ap.add_argument("--self-test", action="store_true")
    a = ap.parse_args(argv)
    if a.self_test:
        self_test()
        return 0
    models = json.load(open(a.models)) if a.models and not a.only.strip() else []
    if a.table:
        table(models)
    tiers = [t.strip() for t in a.tiers.split(",") if t.strip()]
    prefer = [p.strip() for p in a.prefer.split(",") if p.strip()]
    devices = pick_tiers(models, tiers, prefer) if tiers and not a.only.strip() else pick(models, a.count, a.only)
    print("\n".join(devices))
    return 0 if devices else 1


if __name__ == "__main__":
    sys.exit(main())
