#!/usr/bin/env python3
"""The files every published crate must carry, written from one place.

    python3 -I ci/release/crate-files.py            # write them
    python3 -I ci/release/crate-files.py --check    # fail if any is missing or stale

A `.crate` holds only what is under the crate's own folder. The workspace's
LICENSE and README are above it, so without this no crate shipped the licence
that Apache-2.0 section 4(a) requires with every copy, and all of them showed
the workspace README, whose relative links go nowhere on crates.io.

For each publishable crate:

* `LICENSE` is a copy of the workspace's (a copy, not a symlink: a Windows
  checkout turns a symlink into a file holding a path).
* `README.md` is generated from the crate's description. A README without the
  marker below was written by hand and is left alone.
* `Cargo.toml` must name that README, and carry keywords and categories.
"""

import pathlib
import subprocess
import sys
import json

ROOT = pathlib.Path(__file__).resolve().parents[2]
MARK = "<!-- Written by ci/release/crate-files.py. Delete this line to keep your own edits. -->"


def readme(package):
    name, repo = package["name"], package["repository"]
    tree = f"{repo}/blob/main/vieww_base"
    # A crate's own notices, where it carries somebody else's work.
    notices = sorted(
        str(p.relative_to(ROOT / "crates" / name))
        for p in (ROOT / "crates" / name).rglob("*")
        if p.is_file()
        and "target" not in p.parts
        and ("-LICENSE" in p.name or p.name.startswith("LICENSE-") or p.name in ("PATENTS.md", "THIRD_PARTY.md"))
    )
    extra = ""
    if notices:
        links = ", ".join(f"[`{n}`]({tree}/crates/{name}/{n})" for n in notices)
        extra = f"\n\nIt also carries work by others, under its own terms: {links}."
    return f"""{MARK}

# {name}

{package["description"].strip()}

This crate is one layer of [vieww]({repo}), a UI framework for Rust. To build
an application, start with the [`vieww`](https://crates.io/crates/vieww) crate
and [the guide]({tree}/docs/guide/README.md); depend on `{name}` directly when
this layer is all you need.

- [API documentation](https://docs.rs/{name})
- [Changelog]({tree}/CHANGELOG.md)

Every vieww crate has the same version. Before 1.0, a minor release may break
the API and a patch release does not. The oldest supported Rust is
{package["rust_version"]}.

## Licence

[Apache-2.0]({tree}/LICENSE).{extra}
"""


def main():
    check = sys.argv[1:] == ["--check"]
    if sys.argv[1:] and not check:
        sys.exit(__doc__)
    meta = json.loads(
        subprocess.run(
            ["cargo", "metadata", "--format-version", "1", "--no-deps", "--locked"],
            cwd=ROOT, check=True, capture_output=True, text=True,
        ).stdout
    )
    licence = (ROOT / "LICENSE").read_text()
    bad, wrote = [], 0

    def want(path, text):
        nonlocal wrote
        if path.exists() and path.read_text() == text:
            return
        if check:
            bad.append(f"{path.relative_to(ROOT)}: missing or stale")
        else:
            path.write_text(text, newline="\n")
            wrote += 1

    crates = [p for p in meta["packages"] if p["publish"] != []]
    for package in crates:
        folder = pathlib.Path(package["manifest_path"]).parent
        want(folder / "LICENSE", licence)
        page = folder / "README.md"
        if not page.exists() or page.read_text().startswith(MARK):
            want(page, readme(package))
        for key in ("keywords", "categories", "homepage"):
            if not package.get(key):
                bad.append(f"{package['name']}: no `{key}` in Cargo.toml")
        if package.get("readme") != "README.md":
            bad.append(f"{package['name']}: Cargo.toml needs readme = \"README.md\"")
    if bad:
        print("crate-files:", *bad, sep="\n  ", file=sys.stderr)
        if check:
            print("fix: python3 -I ci/release/crate-files.py", file=sys.stderr)
        sys.exit(1)
    print(f"crate-files: {len(crates)} crates carry a licence and a README" + (f" ({wrote} files written)" if wrote else ""))


main()
