# Musical Analysis Accuracy (BPM & Key)

Tracks how `luminous_analysis::analyze_musical_properties` performs against tracks in a real music library that carry existing BPM and/or `initial_key` tags (excluding Luminous-detected values).

## How to Run

1. Use the reference dataset in [`docs/performance/tagged_songs.tsv`](tagged_songs.tsv) (or export fresh tagged, non-detected tracks from `luminous.db` to a tab-separated file: `id`, `artist`, `album`, `title`, `bpm`, `initial_key`, `path`).
2. Run the comparison example in release mode:

```bash
cargo run --release -p luminous-analysis --example compare_tags -- docs/performance/tagged_songs.tsv > results.tsv
```

Add `--cache <dir>` to keep each decoded track on local disk, so repeat runs skip decoding, and `--threads 1` when comparing analysis times (the summary's `TIME` line).

## Dataset

188 local tracks from the developer's library with tagged metadata:
- **174** tracks with a `bpm` tag
- **70** tracks with an `initial_key` tag (**69** parsed as standard/Camelot; **1** OpenKey `12m`)
- **56** tracks with both `bpm` and `initial_key` tags

Albums with key tags: *Blue October — Sway* (13), *Cannons — Shadows* (7), *Joe Satriani — The Extremist* (10), *Mr.Kitty — Time* (13), *Pom Pom Squad — Death of a Cheerleader* (13), *The Reklaws — Sophomore Slump* (12), *Trilucid — Kasamansa* (1), *Wardruna — Skald* (1).

## Version History

### Summary Comparison

| Version | Date | BPM Exact (≤1) | BPM Close (≤2%) | BPM Half/Double | BPM `NONE` | BPM Miss | Key Exact | Key Relative | Key Fifth | Key Parallel | Key `NONE` | Key Miss |
| :--- | :--- | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: |
| `v2` (baseline, #2810) | 2026-12-11 | 121 / 174 (69.5%) | 6 / 174 (3.4%) | 15 / 174 (8.6%) | 19 / 174 (10.9%) | 13 / 174 (7.5%) | 23 / 69 (33.3%) | 3 / 69 (4.3%) | 11 / 69 (15.9%) | 1 / 69 (1.4%) | 14 / 69 (20.3%) | 17 / 69 (24.6%) |
| `v3` (#2812) | 2026-12-11 | 123 / 174 (70.7%) | 6 / 174 (3.4%) | 15 / 174 (8.6%) | 17 / 174 (9.8%) | 13 / 174 (7.5%) | 39 / 69 (56.5%) | 4 / 69 (5.8%) | 6 / 69 (8.7%) | 1 / 69 (1.4%) | 10 / 69 (14.5%) | 9 / 69 (13.0%) |

### `v2` Baseline Details (2026-12-11)

- **Key biases observed:**
  - **Fifth (`+7` semitones) bias:** 10 of 11 `FIFTH` results were shifted up a fifth (e.g., `C → G`, `D → A`, `Em → Bm`, `A# → F`, `Db → Ab`, `F → C`).
  - **Mediant-minor (`+4` semitones) bias:** 10 of 17 `MISS` results were major keys detected as their mediant minor (e.g., `G → Bm` ×3, `A → C#m`, `E → G#m`, `Eb/D# → Gm` ×2, `G# → Cm` ×2, `A# → Dm`).
  - **Unicode accidental panic:** `KeySignature::parse` panicked on `B♭`, `E♭`, `D♭` (normalized to `b`/`#` in the `v2` benchmark harness).
- **BPM observations:**
  - *Cannons — Shadows* (7/7) and *Mr.Kitty — Time* (13/13) were 100% exact.
  - *The Reklaws — Sophomore Slump* had 7/12 tracks detected at `2×` (tagged 74–89 BPM, detected 148–178.5 BPM).
  - *Wardruna* (9/10), *Blue October — Sway* (3/13), and *Leon Bridges* (3 tracks) accounted for most `NONE` results.

#### Reference Album: *Blue October — Sway* (`v2`)

| Track | Tag BPM | Detected BPM | BPM Status | Tag Key | Detected Key | Key Status |
| :--- | :---: | :---: | :--- | :---: | :---: | :--- |
| Breathe, It’s Over | 92.0 | `NONE` | `NONE` | D | D | `EXACT` |
| Sway | 92.0 | 92.0 | `EXACT` | C# | Db | `EXACT` |
| Angels in Everything | 145.0 | 145.0 | `EXACT` | C | G | `FIFTH` |
| Bleed Out | 142.0 | 142.0 | `EXACT` | D# | Eb | `EXACT` |
| Debris | 150.0 | 150.0 | `EXACT` | Bm | `NONE` | `NONE` |
| Fear | 102.0 | 102.0 | `EXACT` | A | A | `EXACT` |
| Things We Don’t Know About | 111.0 | 111.0 | `EXACT` | D | A | `FIFTH` |
| Hard Candy | 119.0 | 119.0 | `EXACT` | G | `NONE` | `NONE` |
| Put It In | 126.0 | 126.0 | `EXACT` | Em | Bm | `FIFTH` |
| Light You Up | 130.0 | 130.0 | `EXACT` | A# | F | `FIFTH` |
| Things We Do at Night | 96.0 | 96.0 | `EXACT` | D | D | `EXACT` |
| Not Broken Anymore | 148.0 | `NONE` | `NONE` | C | C | `EXACT` |
| To Be | 101.0 | `NONE` | `NONE` | A | C#m | `MISS` |

### `v3` Results (#2812, 2026-12-11)

- **Key detection:** Exact matches rose from **33.3% → 56.5%** (39/69; 43/69 = 62.3% including relative keys), `FIFTH` errors dropped from 11 → 6, and non-related misses dropped from 17 → 9.
  - *Blue October — Sway*: **12 / 13** exact (up from 6 / 13).
  - *The Reklaws — Sophomore Slump*: **11 / 12** exact (up from 6 / 12; remaining 1 is `Gm → G` parallel).
  - *Joe Satriani — The Extremist*: **8 / 10** exact (up from 5 / 10).
- **BPM detection:** Exact+close rose from **73.0% → 74.1%** (129/174; `NONE` dropped from 19 → 17).
- **`KeySignature::parse`:** Fixed UTF-8 slicing panic on `B♭`, `E♭`, `D♭` (verified directly on the dataset without normalization).

### External Cross-Validation with Essentia (`2.1b6`)

To separate detector errors from noisy/questionable file tags, all 188 tracks were also analyzed with Essentia (`RhythmExtractor2013(method="multifeature")` + `KeyExtractor`, the engine used by AcousticBrainz):

- **Tag vs. Essentia agreement:**
  - **BPM:** Tag & Essentia agree on **129 / 174 (74.1%)** tracks. On this high-confidence consensus subset, Luminous `v3` matches **117 / 129 (90.7%)**. On the 45 tracks where Tag & Essentia disagree, Luminous `v3` agrees with Essentia on **23 / 45 (51.1%)**.
  - **Key:** Tag & Essentia agree on **46 / 69 (66.7%)** tracks. On this high-confidence consensus subset, Luminous `v3` hits **35 / 46 (76.1%)** exact (**38 / 46 = 82.6%** including relative keys).
  - **Noisy tag example (*Mr.Kitty — Time*, 13 tracks):** Tag & Essentia agree on only **4 / 13** keys, whereas Essentia & Luminous `v3` agree on **7 / 13**.
  - ***Blue October — Sway* (13 tracks):** Tag & Essentia agree on **11 / 13** keys; Luminous `v3` matches **12 / 13** tags and **11 / 13** Essentia predictions.

### Experimental Investigations (#2813, 2026-12-11 — not shipped)

Several single-pass DSP variations were benchmarked against [`docs/performance/tagged_songs.tsv`](tagged_songs.tsv) and **rejected** because net accuracy gains were marginal or negative and did not justify bumping `MUSICAL_ANALYSIS_VERSION` (which triggers re-analysis of un-tagged tracks across existing libraries):

| Experiment | BPM Exact+Close | BPM `NONE` | Key Exact | Key Exact+Relative | Key `NONE` | Key Miss | Notes |
| :--- | :---: | :---: | :---: | :---: | :---: | :---: | :--- |
| `v3` (shipped baseline) | **129 / 174 (74.1%)** | **17** | 39 / 69 | 43 / 69 (62.3%) | 10 | 9 | Best overall BPM; strong consensus accuracy |
| 3-band flux (`1/rms` per band) + HPCP + Sha'ath (`rolloff^1.0`) | 89 / 174 (51.1%) | 69 | 38 / 69 | 43 / 69 (62.3%) | 6 | 13 | `1/rms` amplified non-periodic high-freq noise, collapsing autocorrelation |
| 3-band flux (`1/sqrt(bins)`) + HPCP + KS (`rolloff^1.0`) | 122 / 174 (70.1%) | 25 | 39 / 69 | 42 / 69 (60.9%) | 4 | 10 | Over-weighting `< 200 Hz` hurt soft-kick tracks; `1/f` peak rolloff doubled `FIFTH` errors (6 → 12) |
| 3-band flux (`[3.0, 1.0, 0.5]`) + HPCP + Temperley (`rolloff^2.0`) | 123 / 174 (70.7%) | 23 | **43 / 69** | 47 / 69 (68.1%) | 7 | 5 | Temperley CBMS failed natural-minor progressions (`Am-Dm-Em-Am` → `C`) |
| 3-band flux (equal `1.0`) + HPCP + Temperley (`rolloff^1.5`) | 127 / 174 (73.0%) | 18 | **43 / 69** | **48 / 69 (69.6%)** | 6 | **4** | Best real-track key score, but failed natural-minor synthetic unit tests |
| 3-band flux (equal `1.0`) + HPCP + Sha'ath (`rolloff^1.5`) | 127 / 174 (73.0%) | 18 | 39 / 69 | 44 / 69 (63.8%) | 6 | 13 | Passes all unit tests, but only +1 key / −2 BPM vs `v3` |
| Periodicity-weighted 3-band ACF + dual natural/harmonic Temperley | 115 / 174 (66.1%) | 34 | 39 / 69 | 46 / 69 (66.7%) | **2** | 13 | Natural-minor profile stole major keys into relative minor; `peak^2` ACF weighting increased BPM `NONE`s |

**Key takeaways for future work:**
- **BPM:** Equal-weight 3-band trend removal (`< 200 Hz`, `200–2500 Hz`, `>= 2500 Hz`) is neutral vs `v3`, while any low-band boosting (`1/rms`, `1/sqrt(bins)`, `[3.0, 1.0, 0.5]`, or `peak^2` ACF) hurts rock/acoustic tracks where bass sustain dilutes beat periodicity. Meaningful BPM improvements likely require a dedicated beat-tracker / comb-filterbank approach rather than single-envelope autocorrelation tweaks.
- **Key:** Parabolic peak-picking + A4 tuning estimation + raised-cosine HPCP consistently reduced `NONE`s (`10 → 2–7`), and Temperley CBMS profiles hit `48/69` exact+relative on real tracks, but Temperley's heavy leading-tone weight breaks pure natural-minor progressions unless balanced without letting relative minors steal major keys.

### Speed (#2887, 2026-12-13, output unchanged)

Single-threaded analysis time on the 188 cached tracks, interleaved A/B runs: **~205 → ~132 ms/track (1.55×)**, with every per-track result identical, so `MUSICAL_ANALYSIS_VERSION` stays at `3`. A further 150 library tracks outside this dataset (FLAC, MP3, M4A and Opus at 44.1, 48 and 96 kHz) also gave identical results, at ~239 → ~155 ms/track. Gains came from real-input FFTs (`realfft`) and replacing `Complex::norm()` (a scalar `hypot` call that cost more than the onset FFT) with `norm_sqr().sqrt()`. Rejected as not worth their cost: `opt-level = 3` for the analysis and FFT crates (a further ~12% for +0.8 MB of binary) and a vectorisable custom `ln` (~15 ms/track for 30 lines of hand-written math). Decoding (~360 ms/track for FLAC) now dominates the analysis pass. Re-tuning the tempo prior (centre 100–140 BPM, width 0.6–1.4 octaves) gained at most one track, as did raising the `bpm < 90` guard on the 2× promotion to 95 (100+ lost eight tracks), and lifting the BPM confidence gates turned 17 `NONE`s into 4 correct and 13 wrong tempos, so none of these was changed.
