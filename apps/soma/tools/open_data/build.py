#!/usr/bin/env python3
"""Build soma's bundled database from what `fetch.py` collected.

    python3 build.py DATA_DIR [OUT_FILE]     # default ../../assets/db/soma_db.txt

Writes the five sections `src/db.rs` documents. Everything in it is
MedlinePlus (public domain): the health topics, and the genetic conditions,
which join the health topic of the same name where there is one.
"""
import gzip
import json
import re
import sys
from collections import Counter
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
from build_db_semantic import ORGAN_TERMS, build_graph, build_terms  # noqa: E402

# id order | name | key | anchor in the 3D body | camera zoom
ORGANS = """Brain|brain|0.0,1.6,0.02|0.42
Spine|spine|0.0,1.05,-0.09|0.75
Heart|heart|0.02,1.17,0.05|0.4
Lungs|lungs|0.0,1.19,0.0|0.52
Liver|liver|0.11,1.03,0.04|0.4
Kidneys|kidneys|0.0,1.01,-0.07|0.45
Stomach|stomach|-0.05,1.05,0.05|0.42
Intestines|intestines|0.0,0.92,0.03|0.5
Pancreas|pancreas|0.0,1.0,0.0|0.38
Gallbladder|liver_gall|0.09,1.0,0.06|0.36
Spleen|spleen|-0.12,1.04,0.02|0.36
Thyroid|thyroid|0.0,1.42,0.05|0.34
Breasts|breasts|0.0,1.27,0.1|0.48
Reproductive system|reproductive|0.0,0.79,0.02|0.5
Bladder|bladder|0.0,0.78,0.05|0.34
Skin|skin|0.0,1.1,0.12|0.85
Bones & joints|bones|0.0,0.55,0.02|0.95
Muscles|muscles|0.0,1.1,0.08|0.95
Eyes|eyes|0.0,1.55,0.1|0.32
Ears|ears|0.1,1.56,0.0|0.3
Mouth & teeth|mouth|0.0,1.53,0.09|0.32
Blood|blood|0.02,1.17,0.05|0.4
Nervous system|nerves|0.0,1.3,-0.02|0.7
Head & neck|head|0.0,1.5,0.04|0.55
Whole body|whole|0.0,1.05,0.0|1.3"""
KEYS = [line.split("|")[1] for line in ORGANS.splitlines()]

# MedlinePlus's own groups: the organs a group can mean, likeliest first.
GROUPS = {
    "Blood, Heart and Circulation": ["heart", "blood", "spleen"],
    "Bones, Joints and Muscles": ["bones", "muscles", "spine"],
    "Brain and Nerves": ["brain", "nerves", "spine", "head"],
    "Digestive System": ["intestines", "stomach", "liver", "pancreas", "liver_gall"],
    "Ear, Nose and Throat": ["head", "ears", "mouth"],
    "Endocrine System": ["thyroid", "pancreas"],
    "Eyes and Vision": ["eyes"],
    "Female Reproductive System": ["reproductive", "breasts"],
    "Kidneys and Urinary System": ["kidneys", "bladder"],
    "Lungs and Breathing": ["lungs"],
    "Male Reproductive System": ["reproductive"],
    "Mouth and Teeth": ["mouth"],
    "Skin, Hair and Nails": ["skin"],
    "Mental Health and Behavior": ["brain"],
    "Diabetes Mellitus": ["pancreas"],
    "Pregnancy and Reproduction": ["reproductive"],
}
# Words that name an organ in a title, beyond the graph's list.
NAMES = {
    "skin": ["hair", "nail", "nails", "acne", "eczema", "psoriasis", "dermatitis"],
    "bones": ["arthritis", "fracture", "fractures", "hip", "knee", "shoulder", "ankle", "wrist",
              "elbow", "foot", "toe", "hand", "finger", "gout", "osteoporosis", "rheumatoid"],
    "lungs": ["asthma", "copd", "pneumonia", "bronchitis", "breathing"],
    "head": ["nose", "sinus", "sinusitis", "throat", "tonsillitis"],
    "blood": ["anemia", "leukemia", "hemophilia", "sickle cell", "cholesterol"],
    "brain": ["stroke", "dementia", "alzheimer", "epilepsy", "seizures", "concussion"],
    "intestines": ["constipation", "diarrhea", "colorectal", "anal", "hernia", "celiac", "crohn"],
    "pancreas": ["diabetes", "diabetic"],
    "liver": ["hepatitis", "cirrhosis"],
    "eyes": ["glaucoma", "cataract", "macular"],
    "reproductive": ["pregnancy", "menstruation", "menopause", "infertility", "vaginal", "cervical cancer"],
}


def rx(words):
    return re.compile(r"\b(?:" + "|".join(re.escape(w) for w in words) + r")\b", re.I)


IN_NAME = {k: rx(ORGAN_TERMS[k] + NAMES.get(k, [])) for k in KEYS if ORGAN_TERMS[k]}
IN_TEXT = {k: rx(ORGAN_TERMS[k]) for k in KEYS if ORGAN_TERMS[k]}


def organ_of(title, also, text, groups):
    """The region a topic belongs to, or None when nothing says."""
    score = Counter()
    for k, r in IN_NAME.items():
        score[k] += 12 * bool(r.search(title)) + 4 * any(r.search(a) for a in also)
    allowed = [k for g in groups for k in GROUPS.get(g, [])]
    for g in groups:
        for rank, k in enumerate(GROUPS.get(g, [])):
            score[k] += 3 if rank == 0 else 2
    for k, r in IN_TEXT.items():
        n = min(len(r.findall(text[:2500])), 6)
        # Prose about one organ mentions others; outside the topic's own
        # groups it only counts when it is what the text is about.
        score[k] += n if k in allowed else (n if not allowed and n >= 3 else 0)
    if not score:
        return None
    k, best = max(score.items(), key=lambda kv: (kv[1], -KEYS.index(kv[0])))
    return k if best >= 3 else None


def kind_of(title, groups):
    g, t = set(groups), title.lower()
    if "Symptoms" in g:
        return "S"
    if "Diagnostic Tests" in g or re.search(r"\b(tests?|screening|scans?|biopsy|x-rays?|ultrasound)\b", t):
        return "X"
    if "Surgery and Rehabilitation" in g or re.search(r"\b(surgery|transplantation|replacement|transfusion)\b", t):
        return "P"
    if re.search(r"\b(medicines?|drugs|antibiotics|steroids|vaccines?|opioids|thinners|pain relievers)\b", t) \
            and not re.search(r"\b(abuse|misuse|overdose|addiction|use disorder|reactions?)\b", t):
        return "M"
    if "Drug Therapy" in g or "Complementary and Alternative Therapies" in g or re.search(r"\btherapy\b", t):
        return "T"
    general = {"Wellness and Lifestyle", "Health System", "Personal Health Issues", "Safety Issues",
               "Fitness and Exercise", "Food and Nutrition", "Social/Family Issues", "Population Groups",
               "Children and Teenagers", "Older Adults", "Men", "Women", "Sexual Health Issues"}
    return "G" if g and g <= general else "D"


def clean(s):
    return re.sub(r"\s+", " ", re.sub(r"[\x1d\x1e\x1f]", " ", s or "")).strip()


def clean_body(s):
    return re.sub(r"[\x1d\x1e\x1f]", " ", s or "").strip()


def lead(text, limit=260):
    """The first sentences that fit, for the line under a title."""
    para = clean(re.sub(r"^#+ .*$", "", text, flags=re.M))
    out = ""
    for s in re.split(r"(?<=[.!?])\s+(?=[A-Z0-9])", para):
        if out and len(out) + len(s) > limit:
            break
        out = f"{out} {s}".strip()
    return out if len(out) <= 2 * limit else out[:limit].rsplit(" ", 1)[0] + "…"


def load(path):
    with gzip.open(path, "rt", encoding="utf8") as f:
        return [json.loads(line) for line in f]


def main(data, out):
    topics = []
    for t in load(data / "medlineplus.jsonl.gz"):
        body = clean_body(t["body"])
        topics.append({
            "title": clean(t["title"]), "also": [clean(a) for a in t["also"]], "url": t["url"],
            "description": clean(t["description"]) or lead(body), "body": body,
            "kind": kind_of(t["title"], t["groups"]),
            "organ": organ_of(t["title"], t["also"], body, t["groups"]),
        })
    by_name = {t["title"].lower(): t for t in topics}
    joined = 0
    for g in load(data / "genetics.jsonl.gz"):
        text = clean_body("\n\n".join(p for _, p in g["parts"]))
        if not text or not g["title"]:
            continue
        if g["inheritance"]:
            text += "\n\n## Inheritance\n" + ", ".join(dict.fromkeys(g["inheritance"])) + "."
        genes = list(dict.fromkeys(g["genes"]))
        if genes:
            text += "\n\n## Related genes\n" + ", ".join(genes[:30]) + ("…" if len(genes) > 30 else ".")
        names = [clean(a) for a in g["also"]]
        same = by_name.get(g["title"].lower())
        if same:
            same["body"] += f"\n\n## Genetics\n{text}"
            same["also"] += names
            joined += 1
            continue
        title = clean(g["title"])
        title = title[0].upper() + title[1:]
        topics.append({"title": title, "also": names, "url": g["url"], "description": lead(text),
                       "body": f"## What it is\n{text}", "kind": "D",
                       "organ": organ_of(title, names, text, [])})
    topics.sort(key=lambda t: t["title"].lower())

    assert len(topics) > 2000, f"only {len(topics)} topics"
    assert all(t["title"] and t["description"] and t["url"].startswith("https://medlineplus.gov/") for t in topics)
    titles = Counter(t["title"].lower() for t in topics)
    assert not [t for t, n in titles.items() if n > 1], [t for t, n in titles.items() if n > 1]

    organ_index = {i: t["organ"] for i, t in enumerate(topics) if t["organ"]}
    bodies = {i: t["body"] for i, t in enumerate(topics) if t["body"]}
    terms, vocab = build_terms([(t["title"], t["also"], t["description"], t["body"]) for t in topics], len(topics))
    sections = [
        "\n".join("\x1f".join([t["kind"], str(KEYS.index(t["organ"]) if t["organ"] else -1),
                               t["title"], t["description"], t["url"]]) for t in topics),
        "\n".join(f"{i}\x1f" + "\x1f".join(line.split("|")) + "\x1f" for i, line in enumerate(ORGANS.splitlines())),
        "\x1e".join(f"{i}\x1f{b}" for i, b in bodies.items()),
        "\n".join(terms),
        "\n".join(build_graph(organ_index, bodies, KEYS)),
    ]
    out.write_text("\n\x1d\n".join(sections), encoding="utf8")
    print(f"{len(topics)} topics ({joined} genetic pages joined their health topic), {len(bodies)} articles, "
          f"{vocab} terms, {out.stat().st_size / 1e6:.1f} MB")
    print("kinds", dict(Counter(t["kind"] for t in topics)))
    print("organs", dict(Counter(t["organ"] or "none" for t in topics).most_common()))
    for k in KEYS:
        print(f"  {k:13}", [t["title"] for t in topics if t["organ"] == k][:400:25][:9])


if __name__ == "__main__":
    main(Path(sys.argv[1]), Path(sys.argv[2]) if len(sys.argv) > 2 else HERE / "../../assets/db/soma_db.txt")
