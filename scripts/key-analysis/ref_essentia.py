"""Essentia reference estimates on the same cached 120 s excerpts (runs in WSL)."""
import os
import json, struct, sys
from multiprocessing import Pool
from pathlib import Path
import numpy as np

here = Path(os.environ.get("MUSICAL_EVAL_DIR", Path(__file__).parent))

def one(path):
    import essentia
    essentia.log.warningActive = False
    import essentia.standard as es
    raw = path.read_bytes()
    sr = struct.unpack("<I", raw[:4])[0]
    x = np.frombuffer(raw, dtype="<f4", offset=4).astype(np.float32)
    if sr != 44100:
        x = es.Resample(inputSampleRate=sr, outputSampleRate=44100, quality=1)(x)
    out = {"bpm": float(es.RhythmExtractor2013(method="multifeature")(x)[0])}
    for p in ("edma", "bgate"):
        key, scale, _ = es.KeyExtractor(profileType=p)(x)
        out[p] = f"{key} {scale}"
    return path.stem, out

if __name__ == "__main__":
    cache = here / "es.json"
    done = json.loads(cache.read_text()) if cache.exists() else {}
    todo = [p for p in sorted((here / "pcm").glob("*.pcm")) if p.stem not in done]
    with Pool(4, maxtasksperchild=20) as pool:
        for i, (k, v) in enumerate(pool.imap_unordered(one, todo), 1):
            done[k] = v
            if i % 25 == 0 or i == len(todo):
                cache.write_text(json.dumps(done))
                print(i, "/", len(todo), flush=True)
