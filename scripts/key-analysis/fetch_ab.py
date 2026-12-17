"""Export local tracks from the library (read-only) and fetch AcousticBrainz estimates by MBID."""
import json, os, sqlite3, sys, time, urllib.request
from pathlib import Path

here = Path(os.environ.get("MUSICAL_EVAL_DIR", Path(__file__).parent))
db = Path(os.environ["APPDATA"]) / "39231EricJamesSoltys.LuminousMusicPlayer" / "luminous.db"
con = sqlite3.connect(db.as_uri() + "?mode=ro", uri=True)
con.row_factory = sqlite3.Row
rows = [dict(r) for r in con.execute("""
  select s.id, coalesce(s.artist,'') artist, coalesce(s.album,'') album, coalesce(s.title,'') title,
         coalesce(s.genre,'') genre, s.path, s.length_nanosec/1e9 secs, s.musicbrainz_recording_id mbid,
         case when coalesce(a.bpm_detected,0)=0 then s.bpm end tag_bpm,
         case when coalesce(a.key_detected,0)=0 then s.initial_key end tag_key
  from songs s left join song_musical_analysis a on a.song_id=s.id
  where s.source=1 and s.unavailable=0 and coalesce(s.beginning_nanosec,0)=0""")]
(here / "library.json").write_text(json.dumps(rows), encoding="utf-8")

mbids = sorted({r["mbid"] for r in rows if r["mbid"] and len(r["mbid"]) == 36})
cache = here / "ab.json"
ab = json.loads(cache.read_text()) if cache.exists() else {}
todo = [m for m in mbids if m not in ab]
features = "rhythm.bpm;tonal.key_key;tonal.key_scale;tonal.key_strength;metadata.audio_properties.length"
for i in range(0, len(todo), 25):
    batch = todo[i:i + 25]
    url = f"https://acousticbrainz.org/api/v1/low-level?recording_ids={';'.join(batch)}&features={features}"
    for attempt in range(4):
        try:
            req = urllib.request.Request(url, headers={"User-Agent": "bpm-key-eval/1.0"})
            data = json.load(urllib.request.urlopen(req, timeout=60))
            break
        except Exception as e:
            print("retry", e, file=sys.stderr)
            time.sleep(10)
    else:
        continue
    mapping = data.pop("mbid_mapping", {}) or {}
    for m in batch:
        subs = data.get(mapping.get(m, m)) or data.get(m) or {}
        ab[m] = list(subs.values())
    cache.write_text(json.dumps(ab))
    time.sleep(1.2)
print(len(rows), "tracks;", len(mbids), "mbids;", sum(1 for v in ab.values() if v), "with AB data")
