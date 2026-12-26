#!/usr/bin/env python3
"""Stage 1 of soma's figure: read BodyParts3D and thin every part once.

    python3 prepare.py BODYPARTS3D_DATA CACHE_DIR

BODYPARTS3D_DATA is `assets/BodyParts3D_data` of a checkout of
https://github.com/Kevin-Mattheus-Moerman/BodyParts3D (BodyParts3D 3.0, the
95 % reduction, as binary STL). The source is 26 million triangles; this
welds each part's vertices, simplifies it to at most 12 000 triangles, and
saves it, so `build.py` can be re-run in seconds.

Needs: numpy, fast-simplification.
"""
import os
import sys

import fast_simplification
import numpy as np

REC = np.dtype([("n", "<f4", 3), ("v", "<f4", (3, 3)), ("a", "<u2")])


def load(path):
    raw = np.fromfile(path, dtype=np.uint8)
    count = int(np.frombuffer(raw[80:84], dtype="<u4")[0])
    assert 84 + 50 * count == len(raw), path
    tris = np.frombuffer(raw[84:], dtype=REC)["v"].reshape(-1, 3)
    points, index = np.unique(np.round(tris, 3), axis=0, return_inverse=True)
    faces = index.reshape(-1, 3)
    keep = (faces[:, 0] != faces[:, 1]) & (faces[:, 1] != faces[:, 2]) & (faces[:, 0] != faces[:, 2])
    return points.astype(np.float32), faces[keep].astype(np.int32)


def main(data, cache):
    os.makedirs(cache, exist_ok=True)
    for name in sorted(os.listdir(os.path.join(data, "stl"))):
        out = os.path.join(cache, name[:-4] + ".npz")
        if os.path.exists(out):
            continue
        points, faces = load(os.path.join(data, "stl", name))
        whole = len(faces)
        if whole > 12000:
            points, faces = fast_simplification.simplify(points, faces, target_count=12000)
        np.savez(out, points=points.astype(np.float32), faces=faces.astype(np.int32), whole=whole)
    print(len(os.listdir(cache)), "parts")


if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2])
