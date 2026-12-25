#!/usr/bin/env python3
"""Collect soma's source data from open sources only.

    python3 fetch.py OUT_DIR              # MedlinePlus: a minute
    python3 fetch.py OUT_DIR --wiki N     # and N Wikipedia articles; 0 = all, hours

| Source | What | Terms |
|---|---|---|
| MedlinePlus health topics (NLM) | plain-language summaries, synonyms, MeSH | public domain; credit MedlinePlus |
| MedlinePlus Genetics (NLM) | genetic conditions | public domain; credit MedlinePlus |
| Wikipedia, WikiProject Medicine / Anatomy / Pharmacology | articles | CC BY-SA 4.0; credit, link, share alike |
| Wikidata | identifiers used to classify and join | CC0 |

Not used, because their text may not be republished: Cleveland Clinic, Mayo
Clinic, WebMD, and MedlinePlus's own licensed parts (the A.D.A.M.
encyclopedia, the ASHP drug monographs).

Standard library only. One request at a time, with a named agent and
`maxlag`, as Wikimedia asks.
"""
import argparse
import gzip
import html
import io
import json
import re
import sys
import time
import urllib.error
import urllib.parse
import urllib.request
import xml.etree.ElementTree as ET
import zipfile
from pathlib import Path

AGENT = "soma-open-data/1.0 (https://github.com/tejakota/vieww_prod)"
WP = "https://en.wikipedia.org/w/api.php"
WD = "https://www.wikidata.org/w/api.php"
# Wikidata properties that say what a thing is.
IDS = {
    "P31": "is_a", "P486": "mesh", "P672": "mesh_tree", "P699": "doid", "P494": "icd10",
    "P267": "atc", "P1402": "fma", "P1554": "uberon", "P1995": "specialty",
    "P780": "symptoms", "P2176": "drugs", "P927": "location", "P828": "causes",
}


def get(url, tries=6):
    for n in range(tries):
        try:
            req = urllib.request.Request(url, headers={"User-Agent": AGENT, "Accept-Encoding": "gzip"})
            with urllib.request.urlopen(req, timeout=90) as r:
                raw = r.read()
                return gzip.decompress(raw) if r.headers.get("Content-Encoding") == "gzip" else raw
        except (urllib.error.URLError, TimeoutError, ConnectionError) as e:
            if isinstance(e, urllib.error.HTTPError) and e.code in (400, 403, 404):
                raise
            wait = 5 * (n + 1)
            print(f"  {e}; again in {wait}s", file=sys.stderr)
            time.sleep(wait)
    raise SystemExit(f"gave up on {url}")


def api(base, **params):
    params |= {"format": "json", "formatversion": "2", "maxlag": "5"}
    while True:
        data = json.loads(get(base + "?" + urllib.parse.urlencode(params)))
        if data.get("error", {}).get("code") == "maxlag":
            time.sleep(5)
            continue
        if "error" in data:
            raise SystemExit(data["error"])
        return data


def pages(base, **params):
    more = {}
    while True:
        data = api(base, **params, **more)
        yield data
        more = data.get("continue")
        if not more:
            return


def markdown(fragment):
    """MedlinePlus summaries are small, clean HTML."""
    t = re.sub(r"<li[^>]*>\s*(<p>)?", "\n- ", fragment or "")
    t = re.sub(r"<h[1-6][^>]*>", "\n\n## ", t)
    t = re.sub(r"</h[1-6]>|</p>|</ul>|<br\s*/?>", "\n\n", t)
    t = html.unescape(re.sub(r"<[^>]+>", "", t))
    t = re.sub(r"[ \t\xa0]+", " ", t)
    return re.sub(r"\n\s*\n+", "\n\n", re.sub(r"\n +", "\n", t)).strip()


def save(path, records):
    if not records:
        raise SystemExit(f"{path.name}: nothing found; has the source changed its format?")
    with gzip.open(path, "wt", encoding="utf8") as f:
        for r in records:
            f.write(json.dumps(r, ensure_ascii=False) + "\n")
    print(f"{path.name}: {len(records)}")


def medlineplus(out):
    index = get("https://medlineplus.gov/xml.html").decode("utf8", "replace")
    found = re.search(r'href="([^"]*mplus_topics_compressed_[^"]*\.zip)"', index)
    if not found:
        raise SystemExit("the MedlinePlus page no longer links its compressed topics")
    url = urllib.parse.urljoin("https://medlineplus.gov/xml.html", found[1])
    print(url)
    z = zipfile.ZipFile(io.BytesIO(get(url)))
    root = ET.fromstring(z.read(next(n for n in z.namelist() if n.endswith(".xml"))))
    topics = []
    for t in root.iter("health-topic"):
        if t.get("language") != "English":
            continue
        topics.append({
            "id": t.get("id"), "title": t.get("title"), "url": t.get("url"),
            "also": [a.text for a in t.findall("also-called") if a.text],
            "mesh": [d.get("id") for d in t.iter("descriptor")],
            "groups": [g.text for g in t.findall("group")],
            "related": [r.text for r in t.findall("related-topic")],
            "description": t.get("meta-desc") or "",
            "body": markdown(t.findtext("full-summary")),
        })
    save(out / "medlineplus.jsonl.gz", topics)


def genetics(out):
    root = ET.fromstring(get("https://medlineplus.gov/download/ghr-summaries.xml"))
    for e in root.iter():  # the schema's namespace carries a date, so match without it
        e.tag = e.tag.rpartition("}")[2]
    items = []
    for c in root.iter("health-condition-summary"):
        parts = []
        for text in c.iter("text"):
            role = (text.findtext("text-role") or "").strip()
            holder = text.find("html")
            raw = "".join(ET.tostring(e, encoding="unicode") for e in holder) if holder is not None else ""
            parts.append((role, markdown(raw or (holder.text if holder is not None else "") or "")))
        items.append({
            "title": (c.findtext("name") or "").strip(), "url": c.findtext("ghr-page"),
            "also": [s.text for s in c.iter("synonym") if s.text],
            "parts": parts,
            "inheritance": [m.text for m in c.iter("memo") if m.text],
            "genes": [g.text for g in c.iter("gene-symbol") if g.text],
            "db_keys": [(k.findtext("db"), k.findtext("key")) for k in c.iter("db-key")],
        })
    save(out / "genetics.jsonl.gz", items)


def wiki_titles(limit):
    seen = {}
    for project in ("medicine", "Anatomy", "pharmacology"):
        for rank in ("Top", "High", "Mid"):
            n = 0
            for data in pages(WP, action="query", list="categorymembers", cmlimit="500",
                              cmtitle=f"Category:{rank}-importance {project} articles"):
                for m in data["query"]["categorymembers"]:
                    if m["ns"] == 1:
                        n += 1
                        seen.setdefault(m["title"].removeprefix("Talk:"), (project.lower(), rank))
            print(f"  {rank}-importance {project}: {n}")
    return list(seen.items())[:limit] if limit else list(seen.items())


def claim(value):
    v = value.get("mainsnak", {}).get("datavalue", {}).get("value")
    return v.get("id") if isinstance(v, dict) else v


def wikidata(titles):
    out = {}
    for i in range(0, len(titles), 50):
        data = api(WD, action="wbgetentities", sites="enwiki", titles="|".join(titles[i:i + 50]),
                   props="claims|sitelinks|descriptions", languages="en", sitefilter="enwiki")
        for q, e in data["entities"].items():
            if "sitelinks" not in e:
                continue
            out[e["sitelinks"]["enwiki"]["title"]] = {
                "q": q, "description": e.get("descriptions", {}).get("en", {}).get("value", ""),
                **{name: [c for c in map(claim, e.get("claims", {}).get(p, [])) if c]
                   for p, name in IDS.items()},
            }
    return out


def medical(e):
    """Whether Wikidata knows it as medicine, and not a hospital or a person."""
    return "Q5" not in e["is_a"] and any(
        e[k] for k in ("mesh", "mesh_tree", "doid", "icd10", "atc", "fma", "uberon", "specialty", "symptoms"))


def wikipedia(out, limit):
    titles = wiki_titles(limit)
    print(f"candidates: {len(titles)}")
    facts = wikidata([t for t, _ in titles])
    keep = [(t, p) for t, p in titles if t in facts and medical(facts[t])]
    print(f"medical by Wikidata: {len(keep)}")
    articles = []
    for n, (title, project) in enumerate(keep):
        redirects, page = [], {}
        for data in pages(WP, action="query", prop="extracts|info|redirects", explaintext="1",
                          exsectionformat="wiki", rdlimit="max", titles=title):
            p = data["query"]["pages"][0]
            redirects += [r["title"] for r in p.get("redirects", [])]
            page = {**p, **{k: v for k, v in page.items() if k == "extract"}}
        if not page.get("extract"):
            continue
        articles.append({"title": title, "project": project, "rev": page["lastrevid"],
                         "also": redirects, "text": page["extract"], "facts": facts[title]})
        if n % 500 == 0:
            print(f"  {n}/{len(keep)}", flush=True)
    save(out / "wikipedia.jsonl.gz", articles)
    # Names for the things the facts point at.
    wanted = sorted({q for a in articles for k in ("is_a", "specialty", "symptoms", "drugs", "location", "causes")
                     for q in a["facts"][k]})
    labels = {}
    for i in range(0, len(wanted), 50):
        data = api(WD, action="wbgetentities", ids="|".join(wanted[i:i + 50]), props="labels", languages="en")
        labels |= {q: e["labels"]["en"]["value"] for q, e in data["entities"].items() if "en" in e.get("labels", {})}
    save(out / "labels.jsonl.gz", [labels])


if __name__ == "__main__":
    ap = argparse.ArgumentParser()
    ap.add_argument("out", type=Path)
    ap.add_argument("--wiki", type=int, default=None, help="also fetch the first N Wikipedia candidates (0 = all; hours)")
    args = ap.parse_args()
    args.out.mkdir(parents=True, exist_ok=True)
    medlineplus(args.out)
    genetics(args.out)
    if args.wiki is not None:
        wikipedia(args.out, args.wiki)
