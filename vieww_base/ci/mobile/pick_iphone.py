#!/usr/bin/env python3
"""Pick one iPhone from Firebase Test Lab's catalog.

    gcloud firebase test ios models list --format=json > models.json
    pick_iphone.py models.json [--only iphone14pro:16.6]

Prints `model:version` — the phone named by `--only` (its version is the
newest the model supports when left out), or the middle iPhone of the catalog
by model number at its newest iOS: neither the oldest phone Test Lab keeps nor
the newest. Prints nothing when the catalog has no iPhone, or none by that
name. The catalog it chose from goes to stderr.

Standard library only.
"""
import argparse
import json
import re
import sys


def version_key(version):
    try:
        return tuple(int(part) for part in str(version).split("."))
    except ValueError:
        return (0,)


def newest(model):
    versions = model.get("supportedVersionIds") or []
    return max(versions, key=version_key) if versions else None


def generation(model):
    """`iphone14pro` → 14; a model without a number (`iphonexsmax`) sorts first."""
    found = re.search(r"\d+", model.get("id", ""))
    return int(found.group()) if found else 0


def iphones(models):
    kept = []
    for model in models:
        if not str(model.get("id", "")).lower().startswith("iphone"):
            continue
        if any(str(tag).startswith("deprecated") for tag in model.get("tags") or []):
            continue
        if newest(model) is None:
            continue
        kept.append(model)
    return sorted(kept, key=lambda m: (generation(m), m["id"]))


def pick(models, only=""):
    phones = iphones(models)
    if only:
        name, _, version = only.partition(":")
        for model in phones:
            if model["id"].lower() == name.strip().lower():
                versions = [str(v) for v in model.get("supportedVersionIds") or []]
                if version and version not in versions:
                    return None
                return f"{model['id']}:{version or newest(model)}"
        return None
    if not phones:
        return None
    model = phones[len(phones) // 2]
    return f"{model['id']}:{newest(model)}"


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("models")
    parser.add_argument("--only", default="")
    args = parser.parse_args()
    with open(args.models, encoding="utf-8") as handle:
        models = json.load(handle)
    for model in iphones(models):
        versions = " ".join(str(v) for v in model.get("supportedVersionIds") or [])
        print(f"{model['id']:<18} {model.get('name', ''):<22} iOS {versions}", file=sys.stderr)
    chosen = pick(models, args.only.strip())
    if chosen:
        print(chosen)


if __name__ == "__main__":
    main()
