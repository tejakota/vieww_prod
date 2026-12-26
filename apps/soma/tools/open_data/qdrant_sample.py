#!/usr/bin/env python3
"""Put a sample of soma's open data in Qdrant and ask it real questions.

    python3 qdrant_sample.py DATA_DIR

With QDRANT_URL and QDRANT_API_KEY set it uses that cluster; otherwise
Qdrant's own in-memory engine, through the same client calls. The key is read
from the environment only and never printed.
"""
import gzip
import json
import os
import sys
import time
from pathlib import Path

from qdrant_client import QdrantClient, models

MODEL = "BAAI/bge-small-en-v1.5"
NAME = "soma_sample"
QUESTIONS = [
    ("tired all the time", ["Fatigue", "Chronic Fatigue", "Sleep"]),
    ("heart attack", ["Heart Attack"]),
    ("i can't sleep", ["Insomnia", "Sleep"]),
    ("burning when i pee", ["Urinary", "Urinat"]),
    ("sugar in the blood too high", ["Diabetes", "Hyperglycemia", "Blood Glucose"]),
    ("my chest hurts", ["Chest Pain", "Angina"]),
    ("feeling sad for weeks", ["Depression"]),
    ("child has itchy red spots", ["Chickenpox", "Rash", "Eczema", "Itching", "Hives", "Measles"]),
    ("swollen painful big toe", ["Gout", "Toe"]),
    ("ringing in my ears", ["Tinnitus"]),
]

data = Path(sys.argv[1])
with gzip.open(data / "medlineplus.jsonl.gz", "rt", encoding="utf8") as f:
    topics = [json.loads(line) for line in f]

url, key = os.environ.get("QDRANT_URL"), os.environ.get("QDRANT_API_KEY")
where = "the cluster" if url and key else "Qdrant in memory"
client = QdrantClient(url=url, api_key=key, timeout=60) if url and key else QdrantClient(":memory:")

if client.collection_exists(NAME):
    client.delete_collection(NAME)  # only ever this script's own sample
client.create_collection(NAME, vectors_config=models.VectorParams(
    size=client.get_embedding_size(MODEL), distance=models.Distance.COSINE))
started = time.time()
client.upload_points(NAME, points=[
    models.PointStruct(
        id=int(t["id"]),
        vector=models.Document(model=MODEL, text=f"{t['title']}. {', '.join(t['also'])}. {t['body'][:900]}"),
        payload={"title": t["title"], "url": t["url"], "source": "MedlinePlus", "license": "public domain"},
    ) for t in topics], batch_size=64, wait=True)
print(f"{client.count(NAME).count} of {len(topics)} topics in {where}, {time.time() - started:.0f}s")

right = 0
for text, wanted in QUESTIONS:
    t = time.time()
    hits = client.query_points(NAME, query=models.Document(model=MODEL, text=text), limit=3).points
    titles = [h.payload["title"] for h in hits]
    good = any(w.lower() in x.lower() for w in wanted for x in titles)
    right += good
    print(f"{'ok ' if good else 'NO '} {text!r:40} {(time.time() - t) * 1000:4.0f} ms  {titles}")
print(f"{right}/{len(QUESTIONS)} in the top three")
sys.exit(right < 8)
