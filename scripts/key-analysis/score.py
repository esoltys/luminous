"""score.py <results.tsv> [<baseline.tsv>] [--split train|test] [--detail]

Reference labels are agreements between independent sources. Test-split output is aggregate only.
"""
import os
import json, random, re, statistics, sys
from pathlib import Path

here = Path(os.environ.get("MUSICAL_EVAL_DIR", Path(__file__).parent))
PC = {"C": 0, "B#": 0, "C#": 1, "DB": 1, "D": 2, "D#": 3, "EB": 3, "E": 4, "FB": 4, "F": 5, "E#": 5,
      "F#": 6, "GB": 6, "G": 7, "G#": 8, "AB": 8, "A": 9, "A#": 10, "BB": 10, "B": 11, "CB": 11}

def key(text):
    t = (text or "").strip().replace("♯", "#").replace("♭", "b")
    m = re.fullmatch(r"(1[0-2]|[1-9])([ABab])", t)
    if m:
        rel = ((int(m[1]) + 4) * 7) % 12
        minor = m[2] in "Aa"
        return ((rel + 9) % 12 if minor else rel, minor)
    m = re.fullmatch(r"([A-Ga-g][#b]?)\s*(maj|major|m|min|minor)?", t, re.I)
    if not m or m[1].upper() not in PC:
        return None
    return (PC[m[1].upper()], (m[2] or "").lower() in ("m", "min", "minor"))

def near(a, b, tol=0.04):
    return abs(a - b) <= tol * b

def key_score(det, ref):
    if det == ref: return 1.0
    if det[1] == ref[1] and (det[0] - ref[0]) % 12 == 7: return 0.5
    if det[1] != ref[1] and det[0] == (ref[0] + (3 if ref[1] else 9)) % 12: return 0.3
    if det[0] == ref[0]: return 0.2
    return 0.0

def ab_values(r):
    bpms = [s["rhythm"]["bpm"] for s in r["subs"] if "rhythm" in s]
    keys = {key(f"{s['tonal']['key_key']} {s['tonal']['key_scale']}") for s in r["subs"] if "tonal" in s}
    med = statistics.median(bpms) if bpms else None
    return (med if bpms and all(near(b, med) for b in bpms) else None,
            keys.pop() if len(keys) == 1 else None)

def references():
    es = json.loads((here / "es.json").read_text())
    out = {}
    for r in json.loads((here / "sample.json").read_text(encoding="utf-8")):
        e = es.get(str(r["id"]))
        if not e:
            continue
        ab_bpm, ab_key = ab_values(r)
        tag_bpm = r["tag_bpm"] if (r["tag_bpm"] or 0) > 0 else None
        tag_key = key(r["tag_key"])
        ref = {"split": r["split"], "bucket": r["bucket"], "artist": r["group"]}
        # "gold": the file's tag confirmed by Essentia (AcousticBrainz or local). "silver": the two
        # Essentia runs (different version, excerpt and key profile) agree.
        if tag_bpm:
            hit = next((x for x in (ab_bpm, e["bpm"]) if x and near(x, tag_bpm)), None)
            if hit: ref["gold_bpm"] = tag_bpm
        if ab_bpm and near(e["bpm"], ab_bpm):
            ref["silver_bpm"] = ab_bpm
        es_keys = [key(e["edma"]), key(e["bgate"])]
        if tag_key and tag_key in [ab_key, *es_keys]:
            ref["gold_key"] = tag_key
        if ab_key and ab_key in es_keys:
            ref["silver_key"] = ab_key
        ref["bpm"] = ref.get("gold_bpm", ref.get("silver_bpm"))
        ref["key"] = ref.get("gold_key", ref.get("silver_key"))
        ref["tag_bpm"], ref["tag_key"] = tag_bpm, tag_key
        out[str(r["id"])] = ref
    return out

def results(path):
    out = {}
    for line in open(path, encoding="utf-8").read().splitlines()[1:]:
        p = line.split("\t")
        out[p[2]] = (None if p[4] == "NONE" else float(p[4]), None if p[7] == "NONE" else key(p[7]))
    return out

def per_track(res, refs, ids, field):
    rows = []
    for i in ids:
        want, got = refs[i][field], res[i][0 if field.endswith("bpm") else 1]
        if field.endswith("bpm"):
            a1 = bool(got) and near(got, want)
            a2 = bool(got) and any(near(got, want * m) for m in (1, 2, .5, 3, 1 / 3))
            rows.append((got is not None, float(a1), float(a2)))
        else:
            rows.append((got is not None, float(got == want), key_score(got, want) if got else 0.0))
    return rows

def show(res, refs, split, base=None, detail=False):
    for field in ("bpm", "gold_bpm", "silver_bpm", "tag_bpm", "key", "gold_key", "silver_key", "tag_key"):
        ids = [i for i, r in refs.items() if r["split"] == split and r.get(field) is not None and i in res]
        if not ids:
            continue
        cur = per_track(res, refs, ids, field)
        names = ("acc1", "acc2") if field.endswith("bpm") else ("exact", "mirex")
        def fmt(rows):
            n, ans = len(rows), sum(r[0] for r in rows)
            return (f"cov {ans/n:6.1%} {names[0]} {sum(r[1] for r in rows)/n:6.1%} {names[1]} "
                    f"{sum(r[2] for r in rows)/n:6.1%} prec {sum(r[1] for r in rows)/max(ans,1):6.1%} "
                    f"wrong {int(ans - sum(r[1] for r in rows))}")
        line = f"{split:5} {field:10} n={len(ids):4}  {fmt(cur)}"
        if base:
            old = per_track(base, refs, ids, field)
            rng = random.Random(1)
            # Paired bootstrap over ARTISTS, since tracks by one artist are not independent.
            groups = {}
            for i, c, o in zip(ids, cur, old):
                groups.setdefault(refs[i]["artist"], []).append((c, o))
            gs = list(groups.values())
            for col, name in ((1, names[0]), (2, names[1])):
                deltas = []
                for _ in range(4000):
                    s = [x for _ in gs for x in rng.choice(gs)]
                    deltas.append(sum(c[col] - o[col] for c, o in s) / len(s))
                deltas.sort()
                d = sum(c[col] - o[col] for c, o in zip(cur, old)) / len(ids)
                line += f"\n      d{name} {d:+.1%} 95% CI [{deltas[100]:+.1%}, {deltas[3899]:+.1%}]"
            better = sum(c[1] > o[1] for c, o in zip(cur, old)); worse = sum(c[1] < o[1] for c, o in zip(cur, old))
            line += f"  (fixed {better}, broke {worse})\n      baseline {fmt(old)}"
        print(line)
    if detail and split == "train":
        for field in ("bpm", "key"):
            print(f"-- train {field} by genre (hit/n)")
            ids = [i for i, r in refs.items() if r["split"] == split and r.get(field) is not None]
            by = {}
            for i, row in zip(ids, per_track(res, refs, ids, field)):
                h = by.setdefault(refs[i]["bucket"], [0, 0]); h[0] += row[1]; h[1] += 1
            print("  " + ", ".join(f"{b} {int(h)}/{n}" for b, (h, n) in sorted(by.items())))

if __name__ == "__main__":
    args = [a for a in sys.argv[1:] if not a.startswith("--")]
    splits = ["test"] if "--test" in sys.argv else ["train"]
    refs = references()
    for s in splits:
        show(results(args[0]), refs, s, results(args[1]) if len(args) > 1 else None, "--detail" in sys.argv)
