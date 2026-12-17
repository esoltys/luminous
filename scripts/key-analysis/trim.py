"""Cut cached PCM to the middle 120 s: the only part the analyser reads, so results are unchanged."""
import os, struct
from pathlib import Path

for p in (Path(os.environ.get("MUSICAL_EVAL_DIR", Path(__file__).parent)) / "pcm").glob("*.pcm"):
    with open(p, "rb") as f:
        sr = struct.unpack("<I", f.read(4))[0]
        n = (os.path.getsize(p) - 4) // 4
        keep = 120 * sr
        if n <= keep:
            continue
        f.seek(4 + 4 * ((n - keep) // 2))
        data = f.read(4 * keep)
    p.write_bytes(struct.pack("<I", sr) + data)
