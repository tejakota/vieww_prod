#!/usr/bin/env python3
"""Stage 2 of soma's figure: the body and organs the app draws.

    python3 build.py BODYPARTS3D_DATA CACHE_DIR VISIBLE_TOOL [OUT]

Makes `assets/figure/figure.bin` from BodyParts3D (see `prepare.py`):

* **the shell**, twice (60 000 triangles for a still picture, 20 000 for a
  moving one) — every muscle, tendon, bone and cartilage that can be seen
  from outside, and nothing that cannot: the source is 430 muscles deep, a
  phone draws the outermost surface. Each part is simplified so that what is
  seen of it carries its share of the triangle budget, with more for the face
  and hands. Muscles carry texture coordinates for the app's fibre texture:
  `u` runs from belly to tendon, `v` across the fibres.
* **the organs** — one mesh per region the database knows, simplified, with
  their insides (heart chambers, the folds between gyri) removed the same way.

`VISIBLE_TOOL` is `visible.c`, compiled. Needs numpy and fast-simplification.

BodyParts3D, (c) The Database Center for Life Science, licensed under
CC Attribution-Share Alike 2.1 Japan.
"""
import collections
import os
import re
import struct
import subprocess
import sys
import tempfile

import fast_simplification
import numpy as np

# The shell twice: for a still picture, and for a picture that is moving.
SHELLS = (("shell", 60000), ("shell_moving", 15000))
HEIGHT = 1.72

TENDON = re.compile(r"tendon|aponeurosis|retinaculum|ligament|membrane|tract\b|linea alba|fascia|sheath|plantar plate")
CARTILAGE = re.compile(r"cartilage|meniscus|disc\b|disk\b|symphysis|labrum")
SHELL_EXTRA = re.compile(r"cartilage|vertebra|\batlas\b|\baxis\b|rectus abdominis|linea alba|eyeball|\bear\b|tooth|gingiva|labial part|nasal|humeral head")
# Inside the heart, not on the body.
NOT_SHELL = re.compile(r"papillary|pectinate|trabecula|chorda|penis|scrot|testis")

# key -> (composites, extra names, without, triangles, layer)
# A layer is drawn only when it is the region asked for.
ORGANS = [
    ("brain", ["brain"], r"pituitary|gyri straight", None, 3200, 0),
    ("lungs", ["lung"], r"^trachea$|bronchus", None, 2400, 0),
    ("heart", ["heart"], r"ascending aorta|arch of aorta|pulmonary trunk", None, 2200, 0),
    ("liver", [], r"^liver$", None, 1300, 0),
    ("liver_gall", [], r"^gallbladder$", None, 300, 0),
    ("stomach", [], r"^stomach$|^esophagus$", None, 1200, 0),
    ("spleen", [], r"^spleen$", None, 360, 0),
    ("pancreas", ["pancreas"], r"^pancreas$|pancreatic duct", None, 600, 0),
    ("kidneys", [], r"^(left|right) (kidney|ureter|adrenal gland)$", None, 1300, 0),
    ("intestines", ["small intestine", "large intestine"], r"^rectum$|^appendix$|duodenum", None, 3600, 0),
    ("bladder", [], r"^urinary bladder$", None, 340, 0),
    ("spine", ["vertebral column"], r"vertebra$|^atlas$|^axis$|^sacrum$|^coccyx$|intervertebral", None, 3000, 0),
    ("eyes", [], r"^eyeball$", None, 360, 0),
    ("ears", [], r"^ear$", None, 500, 0),
    ("mouth", ["mouth"], r"tooth|gingiva", r"muscle|labial|orbicularis|buccinator|depressor|levator|mentalis|risorius|zygomat", 1900, 0),
    ("bones", ["skeletal system"], r"cartilage|vertebra$|^atlas$|^axis$", None, 9000, 1),
    ("blood", ["cardiovascular system"], r"artery|vein|vena cava|aorta", r"papillary|ventricle|atrium|valve|septum", 3200, 1),
    ("nerves", ["nervous system", "spinal cord"], r"nerve|spinal cord", r"gyrus|lobule|nucleus|ventricle|callosum|capsule|cerebell|pons|medulla|midbrain|thalam|collicul|fornix|hippocamp|amygdal|insula|commissure|putamen|pallidus|habenula|pineal|tegmentum|peduncle|geniculate|mammillary|aqueduct|chiasm|bulb|lamina|fossa|foramen|plexus|substantia|olive|pyramid|uncus|cuneus|operculum|gyri|brain", 1200, 1),
]


def tables(data):
    names = {}
    for line in open(os.path.join(data, "parts_list_e.txt"), encoding="utf8", errors="replace"):
        cols = line.rstrip("\n").split("\t")
        if len(cols) > 1:
            names[cols[0].strip('"')] = cols[1]
    composite, composite_id = collections.defaultdict(set), {}
    for n, line in enumerate(open(os.path.join(data, "composite_parts.txt"), encoding="utf8", errors="replace")):
        cols = line.rstrip("\n").split("\t")
        if n and len(cols) > 2:
            composite[cols[0]].add(cols[2])
            composite_id[cols[1]] = cols[0]
    return names, composite, composite_id


class Parts:
    def __init__(self, data, cache):
        self.names, self.composite, self.composite_id = tables(data)
        self.cache = cache
        self.ids = sorted(f[:-4] for f in os.listdir(cache))
        skin = self.raw(next(i for i in self.ids if self.names.get(i) == "skin"))[0]
        self.floor = skin[:, 2].min()
        self.scale = HEIGHT / (skin[:, 2].max() - self.floor)
        chest = skin[(skin[:, 2] > 1250) & (skin[:, 2] < 1350) & (np.abs(skin[:, 0]) < 100)]
        self.middle = (chest[:, 1].min() + chest[:, 1].max()) / 2

    def raw(self, part):
        z = np.load(os.path.join(self.cache, part + ".npz"))
        return z["points"], z["faces"]

    def mesh(self, part):
        """In the app's space: metres, heels at y = 0, facing +z, the
        person's left at +x."""
        p, f = self.raw(part)
        out = np.empty_like(p)
        out[:, 0] = p[:, 0] * self.scale
        out[:, 1] = (p[:, 2] - self.floor) * self.scale
        out[:, 2] = -(p[:, 1] - self.middle) * self.scale
        # The change of handedness turns every triangle over; turn it back.
        return out, f[:, [0, 2, 1]]

    def within(self, composite):
        return {p for p in self.composite[self.composite_id[composite]] if p in self.ids}

    def named(self, pattern):
        rx = re.compile(pattern)
        return {p for p in self.ids if rx.search(self.names.get(p, ""))}


def area(p, f):
    return 0.5 * np.linalg.norm(np.cross(p[f[:, 1]] - p[f[:, 0]], p[f[:, 2]] - p[f[:, 0]]), axis=1)


def visible(tool, p, f, res, dirs):
    with tempfile.TemporaryDirectory() as tmp:
        src, dst = os.path.join(tmp, "in"), os.path.join(tmp, "out")
        with open(src, "wb") as out:
            out.write(struct.pack("<ii", len(p), len(f)))
            out.write(p.astype("<f4").tobytes())
            out.write(f.astype("<i4").tobytes())
        subprocess.run([tool, src, dst, str(res), str(dirs)], check=True)
        return np.fromfile(dst, dtype=np.uint8).astype(bool)


def simplify(p, f, target):
    target = int(max(target, 8))
    if len(f) <= target:
        return p, f
    p2, f2 = fast_simplification.simplify(p.astype(np.float32), f.astype(np.int32), target_count=target)
    return p2, f2.astype(np.int32)


def join(meshes):
    points, faces, owner, base = [], [], [], 0
    for n, (p, f) in enumerate(meshes):
        points.append(p)
        faces.append(f + base)
        owner.append(np.full(len(f), n))
        base += len(p)
    return np.concatenate(points), np.concatenate(faces), np.concatenate(owner)


def spread(f, seen, vertices):
    """Keep the neighbours of what is seen: no pinholes at grazing angles."""
    touched = np.zeros(vertices, bool)
    touched[f[seen].ravel()] = True
    return touched[f].any(axis=1)


def compact(p, f, *per_vertex):
    used = np.unique(f)
    remap = np.full(len(p), -1)
    remap[used] = np.arange(len(used))
    return (p[used], remap[f]) + tuple(a[used] for a in per_vertex)


def fibres(p, f, seen):
    """Texture coordinates of a muscle: how tendinous, and across the fibres."""
    centre = p.mean(axis=0)
    _, _, vt = np.linalg.svd(p - centre, full_matrices=False)
    along = vt[0]
    t = (p - centre) @ along
    lo, hi = t.min(), t.max()
    bins = np.clip(((t - lo) / max(hi - lo, 1e-6) * 20).astype(int), 0, 19)
    girth = np.zeros(20)
    for b in range(20):
        q = p[bins == b]
        if len(q) > 2:
            off = q - q.mean(axis=0)
            off -= np.outer(off @ along, along)
            girth[b] = np.sqrt((off ** 2).sum(axis=1).mean())
    for b in range(20):  # an empty slab takes its neighbours'
        if girth[b] == 0:
            near = [girth[c] for c in (b - 1, b + 1) if 0 <= c < 20 and girth[c] > 0]
            girth[b] = np.mean(near) if near else 0
    girth = np.convolve(np.pad(girth, 1, mode="edge"), [0.25, 0.5, 0.25], mode="valid")
    full = max(girth.max(), 1e-6)
    x = np.clip((0.46 - girth / full) / 0.36, 0, 1)
    tendon = (x * x * (3 - 2 * x))[bins]
    # Across the fibres, in the plane of the surface that faces out.
    faces = f[seen] if seen.any() else f
    normal = np.cross(p[faces[:, 1]] - p[faces[:, 0]], p[faces[:, 2]] - p[faces[:, 0]]).sum(axis=0)
    across = np.cross(along, normal)
    if np.linalg.norm(across) < 1e-9:
        across = vt[1]
    across /= np.linalg.norm(across)
    return tendon, (p - centre) @ across


def weight(p):
    """How much finer than the trunk a part is cut: the face, hands, feet."""
    y, x = p[:, 1].mean(), abs(p[:, 0]).mean()
    if p[:, 1].max() - p[:, 1].min() < 0.04 and y > 1.57 and p[:, 2].mean() > 0.05 and abs(p[:, 0]).max() < 0.05:
        return 14.0  # the eyes: round, and looked at
    if y > 1.50:
        return 4.5
    if (y < 0.86 and x > 0.26) or y < 0.09:
        return 1.7
    return 1.0


def shells(parts, tool):
    muscles = parts.within("muscular system")
    bones = parts.within("skeletal system")
    chosen = sorted(
        p for p in (muscles | bones | parts.named(SHELL_EXTRA.pattern)) if not NOT_SHELL.search(parts.names[p])
    )
    source = [parts.mesh(p) for p in chosen]
    p, f, owner = join(source)
    seen = visible(tool, p, f, 800, 160)
    a = area(p, f)
    seen_area = np.bincount(owner, weights=a * seen, minlength=len(chosen))
    whole_area = np.bincount(owner, weights=a, minlength=len(chosen))
    kept = [n for n in range(len(chosen)) if seen_area[n] > 2e-5]
    print(f"shell: {len(chosen)} parts, {len(kept)} seen from outside, {seen_area.sum():.2f} m2 of {whole_area.sum():.2f}")

    return [
        (key, 0) + shell(parts, tool, budget, chosen, muscles, bones, source, kept, seen_area, whole_area)
        for key, budget in SHELLS
    ]


def shell(parts, tool, budget, chosen, muscles, bones, source, kept, seen_area, whole_area):
    density = budget / sum(seen_area[n] * weight(source[n][0]) for n in kept)
    for attempt in range(3):
        meshes, kinds = [], []
        for n in kept:
            sp, sf = source[n]
            target = density * weight(sp) * whole_area[n]
            meshes.append(simplify(sp, sf, target))
        p, f, owner = join(meshes)
        seen = visible(tool, p, f, 800, 320)
        keep = spread(f, seen, len(p))
        # The skull, whole. The muscles of the face are thin straps with gaps
        # between them, and what shows through a gap is bone a few
        # millimetres back — too little of it, too deep, for the visibility
        # pass to see once both are simplified. Without it the gaps are holes
        # straight through the head.
        for m, n in enumerate(kept):
            if chosen[n] in bones and meshes[m][0][:, 1].min() > 1.50:
                keep |= owner == m
        print(f"  density {density:.0f}/m2: {len(f)} triangles, {keep.sum()} kept")
        if abs(keep.sum() - budget) < 0.03 * budget:
            break
        density *= budget / keep.sum()

    points, faces, uvs = [], [], []
    base, count = 0, collections.Counter()
    for m, n in enumerate(kept):
        mp, mf = meshes[m]
        mine = owner == m
        local_seen, local_keep = seen[mine], keep[mine]
        if not local_keep.any():
            continue
        name = parts.names[chosen[n]]
        is_muscle = chosen[n] in muscles and not TENDON.search(name)
        if is_muscle:
            tendon, across = fibres(mp, mf, local_seen)
            shade = sum(name.replace("left", "").replace("right", "").encode()) % 3
            u = (shade + 0.06 + 0.88 * tendon) / 6.0
            v = across / 0.011
            kind = "muscle"
        else:
            if TENDON.search(name):
                column, kind = 0, "tendon"
            elif name == "ear":
                column, kind = 7, "ear"
            elif CARTILAGE.search(name) or "nasal" in name:
                column, kind = 2, "cartilage"
            elif "tooth" in name:
                column, kind = 3, "tooth"
            elif name == "eyeball":
                column, kind = 4, "eye"
            elif "gingiva" in name or "labial" in name:
                column, kind = 6, "gum"
            else:
                column, kind = 1, "bone"
            u = np.full(len(mp), 0.5 + (column + 0.5) / 16.0)
            v = np.zeros(len(mp))
            if kind == "eye":
                # Both eyes are one part. The iris is the cap of each ball
                # that faces forward; the texture's next column is its colour.
                for side in (mp[:, 0] < 0, mp[:, 0] >= 0):
                    ball = mp[side]
                    out = ball - ball.mean(axis=0)
                    facing = out[:, 2] / np.maximum(np.linalg.norm(out, axis=1), 1e-9)
                    u[side] += np.clip((facing - 0.66) / 0.08, 0, 1) / 16.0
        count[kind] += int(local_keep.sum())
        cp, cf, cu, cv = compact(mp, mf[local_keep], u, v)
        points.append(cp)
        faces.append(cf + base)
        uvs.append(np.stack([cu, cv], axis=1))
        base += len(cp)
    print("  ", dict(count))
    return np.concatenate(points), np.concatenate(faces), np.concatenate(uvs)


def organ(parts, tool, key, composites, extra, without, budget):
    chosen = set()
    for c in composites:
        chosen |= parts.within(c)
    if extra:
        chosen |= parts.named(extra)
    if without:
        rx = re.compile(without)
        chosen = {c for c in chosen if not rx.search(parts.names[c])}
    chosen = sorted(chosen)
    assert chosen, key
    source = [parts.mesh(c) for c in chosen]
    p, f, owner = join(source)
    if len(chosen) > 1:
        seen = visible(tool, p, f, 1500, 120)
        a = area(p, f)
        seen_area = np.bincount(owner, weights=a * seen, minlength=len(chosen))
        whole_area = np.bincount(owner, weights=a, minlength=len(chosen))
        kept = [n for n in range(len(chosen)) if seen_area[n] > 1e-6]
        density = budget / seen_area[kept].sum()
        for attempt in range(3):
            meshes = [simplify(*source[n], density * whole_area[n]) for n in kept]
            p, f, owner = join(meshes)
            keep = spread(f, visible(tool, p, f, 1500, 200), len(p))
            if abs(keep.sum() - budget) < 0.05 * budget:
                break
            density *= budget / keep.sum()
        p, f = compact(p, f[keep])
    else:
        p, f = simplify(p, f, budget)
    print(f"{key:11} {len(chosen):3} parts {len(f):6} triangles  x {p[:,0].min():+.3f}..{p[:,0].max():+.3f}  y {p[:,1].min():.3f}..{p[:,1].max():.3f}  z {p[:,2].min():+.3f}..{p[:,2].max():+.3f}")
    return p, f


def record(out, key, layer, p, f, uv=None):
    lo, hi = p.min(axis=0), p.max(axis=0)
    q = np.round((p - lo) / np.maximum(hi - lo, 1e-9) * 65535).astype("<u2")
    name = key.encode()
    out.write(struct.pack("<B", len(name)) + name)
    out.write(struct.pack("<BBII", layer, 1 if uv is not None else 0, len(p), len(f)))
    out.write(lo.astype("<f4").tobytes() + hi.astype("<f4").tobytes())
    out.write(q.tobytes())
    if uv is not None:
        out.write(uv.astype("<f4").tobytes())
    out.write(f.astype("<u4" if len(p) > 65535 else "<u2").tobytes())


def main(data, cache, tool, out):
    parts = Parts(data, cache)
    meshes = shells(parts, tool)
    for key, composites, extra, without, budget, layer in ORGANS:
        meshes.append((key, layer) + organ(parts, tool, key, composites, extra, without, budget) + (None,))
    os.makedirs(os.path.dirname(out), exist_ok=True)
    with open(out, "wb") as f:
        f.write(b"SOMAFIG1" + struct.pack("<I", len(meshes)))
        for key, layer, p, faces, uv in meshes:
            record(f, key, layer, p, faces, uv)
    print(f"{out}: {os.path.getsize(out) / 1e6:.2f} MB, {sum(len(m[3]) for m in meshes)} triangles")


if __name__ == "__main__":
    here = os.path.dirname(os.path.abspath(__file__))
    main(sys.argv[1], sys.argv[2], sys.argv[3],
         sys.argv[4] if len(sys.argv) > 4 else os.path.join(here, "../../assets/figure/figure.bin"))
