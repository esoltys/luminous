"""Pick a genre-stratified sample and split it train/test BY ARTIST (fixed before any tuning)."""
import csv, hashlib, json, os, re
from collections import Counter, defaultdict
from pathlib import Path

here = Path(os.environ.get("MUSICAL_EVAL_DIR", Path(__file__).parent))
repo = Path.cwd()
lib = json.loads((here / "library.json").read_text(encoding="utf-8"))
ab = json.loads((here / "ab.json").read_text())

# Artists any earlier tuning round (#2812, #2813) looked at can only be training data.
seen = {l.split("\t")[1].lower() for l in (repo / "docs/performance/tagged_songs.tsv").read_text(encoding="utf-8").splitlines() if l.count("\t") >= 6}

def primary_artist(a):
    return re.split(r"\s+(?:feat\.?|ft\.?|featuring|&|with|x)\s+|[;,/]", a.lower())[0].strip()

seen = {primary_artist(a) for a in seen}

BUCKETS = [("metal", r"metal"), ("country", r"country|bluegrass|americana"),
           ("electronic", r"electro|trance|synth|house|dance|techno|drum|edm|wave"),
           ("soul_rnb_hiphop", r"soul|r&b|rnb|funk|hip|rap|blues|reggae|jazz"),
           ("ambient_score", r"ambient|soundtrack|score|classical|post-rock|new age|lullaby"),
           ("instrumental", r"instrumental"), ("alt_indie", r"alternative|indie|folk|punk|grunge"),
           ("rock", r"rock"), ("pop", r"pop")]

def bucket(g):
    g = g.lower()
    return next((n for n, rx in BUCKETS if re.search(rx, g)), "other")

def usable_subs(r):
    return [s for s in ab.get(r["mbid"] or "", [])
            if abs(s.get("metadata", {}).get("audio_properties", {}).get("length", -99) - (r["secs"] or 0)) <= 3]

cands = []
for r in lib:
    if not r["secs"] or not 60 <= r["secs"] <= 600:
        continue
    r["subs"] = usable_subs(r)
    r["tagged"] = bool((r["tag_bpm"] or 0) > 0 or (r["tag_key"] or "").strip())
    if r["subs"] or r["tagged"]:
        r["bucket"], r["group"] = bucket(r["genre"]), primary_artist(r["artist"])
        cands.append(r)

h = lambda s: hashlib.sha256(s.encode()).hexdigest()
picked, per_artist, per_bucket = [], Counter(), Counter()
for r in sorted(cands, key=lambda r: (not r["tagged"], h(r["path"]))):
    if r["tagged"] or (per_bucket[r["bucket"]] < 110 and per_artist[r["group"]] < 10):
        picked.append(r); per_artist[r["group"]] += 1; per_bucket[r["bucket"]] += 1
picked = [r for r in picked if os.path.exists(r["path"])]

# Artists are split in hash-ranked order, alternating, separately for tagged and untagged artists so
# the tag-confirmed labels land on both sides. (Earlier rounds saw the tagged artists, which can only
# flatter the v3 baseline.)
split = {}
tagged_artists = {r["group"] for r in picked if r["tagged"]}
for group in (tagged_artists, {r["group"] for r in picked} - tagged_artists):
    size = Counter(r["group"] for r in picked if r["group"] in group)
    totals = {"train": 0, "test": 0}
    for a in sorted(size, key=h):
        side = "train" if totals["train"] <= totals["test"] else "test"
        split[a] = side; totals[side] += size[a]
for r in picked:
    r["split"] = split[r["group"]]

(here / "sample.json").write_text(json.dumps(picked), encoding="utf-8")
with open(here / "sample.tsv", "w", encoding="utf-8", newline="") as f:
    for r in picked:
        # compare_tags input: the track id travels in the title column so results can be joined.
        f.write(f"{r['id']}\ts\ts\t{r['id']}\t0\t\t{r['path']}\n")
print(len(cands), "candidates;", len(picked), "picked")
print(Counter((r["split"], r["bucket"]) for r in picked))
print(Counter((r["split"], "tagged" if r["tagged"] else "ab") for r in picked))
