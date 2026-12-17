# Key and tempo accuracy experiments

Scripts that produced `KEY_PROFILES` in `crates/luminous-analysis/src/musical.rs` and the numbers behind it. They are research tooling, not part of the build or CI. Data (library export, cached audio, features) lives in a scratch directory named by `MUSICAL_EVAL_DIR`; nothing here is written into the repo.

Python needs `numpy`, `scipy`, `scikit-learn`. Essentia (`pip install essentia`, Linux or WSL) is only for `ref_essentia.py`.

1. `fetch_ab.py` exports local tracks from `luminous.db` (read-only) and fetches AcousticBrainz estimates by MusicBrainz recording id.
2. `make_set.py` (run from the repo root) picks a genre-stratified sample and splits it train/test **by artist**. Decide the split before tuning and look at the test half only as aggregates.
3. Decode the sample with `cargo run --release -p luminous-analysis --example compare_tags -- sample.tsv --cache <dir>/pcm`, then `trim.py` cuts each cached file to the 120 s the analyser reads.
4. `ref_essentia.py` runs Essentia on the same excerpts. `score.py` builds the reference labels: **gold** is a file tag confirmed by Essentia, **silver** is AcousticBrainz and the local Essentia run agreeing. Silver labels are not independent of Essentia, so a detector fitted to them partly learns to imitate it. Judge changes on gold, the raw tags and `equiv.py` as well.
5. `features.py` and `keyfam.py` cache prototype chroma and onset features. `key_exp2.py` compares variants with artist-grouped cross-validation; `key_gate.py` fits the final 2x12 profiles on the train split (`W_key.npy`) and prints the confidence-gate curve.
6. `equiv.py` is the label-free gate: analyse each track resampled 1, -2 and 0.5 semitones away (`compare_tags --shift`) and check the key rotates and the tempo scales.
7. `bpm_exp.py` holds the tempo experiments, none of which beat the current estimator.

The profiles are tied to the exact chroma in `chromagram` (peak picking, 400 Hz roll-off, per-frame normalisation). Change that chroma and refit with `key_gate.py` before trusting them.
