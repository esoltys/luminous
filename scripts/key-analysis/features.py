"""Cache prototype features per track: chroma variants and the onset envelope."""
import os
import struct
from multiprocessing import Pool
from pathlib import Path
import numpy as np
from scipy.ndimage import median_filter

here = Path(os.environ.get("MUSICAL_EVAL_DIR", Path(__file__).parent))

def load(path):
    raw = path.read_bytes()
    return struct.unpack("<I", raw[:4])[0], np.frombuffer(raw, "<f4", offset=4)

def stft(x, win, hop):
    frames = np.lib.stride_tricks.sliding_window_view(x, win)[::hop]
    w = (0.5 - 0.5 * np.cos(2 * np.pi * np.arange(win) / win)).astype(np.float32)
    for i in range(0, len(frames), 256):
        yield np.abs(np.fft.rfft(frames[i:i + 256] * w, axis=1))[:, : win // 2]

def chromas(sr, x):
    win = 16384 if sr * 0.35 > 8192 else max(4096, 1 << int(np.ceil(np.log2(sr * 0.35))))
    mags = np.concatenate(list(stft(x, win, win // 2)))
    f = np.arange(win // 2) * sr / win
    out = {}
    # v3: every bin, normalised by bins per semitone, rolled off above 400 Hz.
    midi = np.round(12 * np.log2(np.maximum(f, 1) / 440)).astype(int) + 69
    ok = (f >= 75) & (f <= 2400)
    counts = np.bincount(midi[ok], minlength=128)
    W = np.zeros((win // 2, 12), np.float32)
    for k in np.where(ok)[0]:
        W[k, midi[k] % 12] = min(400 / f[k], 1) / counts[midi[k]]
    c = mags @ W
    e = c.sum(1)
    out["v3"] = (c[e > 1e-3] / e[e > 1e-3, None]).sum(0)
    # Spectral peaks with parabolic refinement, kept as (midi pitch, magnitude) per frame.
    band = (f >= 40) & (f <= 5000)
    m = mags
    is_peak = np.zeros_like(m, bool)
    is_peak[:, 1:-1] = (m[:, 1:-1] > m[:, :-2]) & (m[:, 1:-1] >= m[:, 2:])
    is_peak &= band
    is_peak &= m > 0.005 * m.max(1, keepdims=True)
    fr, k = np.nonzero(is_peak)
    a, b, cc = (np.log(m[fr, k + d] + 1e-9) for d in (-1, 0, 1))
    delta = 0.5 * (a - cc) / (a - 2 * b + cc - 1e-12)
    freq = (k + delta) * sr / win
    mag = m[fr, k]
    pitch = 12 * np.log2(freq / 440) + 69
    # Global tuning offset from the magnitude-weighted circular mean of peak deviations.
    z = np.sum(np.sqrt(mag) * np.exp(2j * np.pi * pitch))
    tune = np.angle(z) / (2 * np.pi)
    out["tune"] = float(tune)
    p = pitch - tune
    nframes = len(m)
    loud = m.sum(1)
    voiced = loud > 0.02 * np.median(loud[loud > 0]) if (loud > 0).any() else loud > 0

    def build(lo, hi, gamma, roll, harm, frame_norm=True):
        sel = (freq >= lo) & (freq <= hi)
        acc = np.zeros((nframes, 12))
        pp, ff, mm, rr = p[sel], freq[sel], mag[sel], fr[sel]
        weight = mm ** gamma * np.minimum(1.0, roll / ff)
        for h in range(1, harm + 1):
            q = pp - 12 * np.log2(h)          # the peak seen as harmonic h of a lower note
            base = np.floor(q).astype(int)
            for n in (base, base + 1):
                d = np.abs(q - n)
                w = np.cos(np.pi / 2 * np.clip(d / (2 / 3), 0, 1)) ** 2 * 0.6 ** (h - 1)
                np.add.at(acc, (rr, n % 12), weight * w)
        acc = acc[voiced]
        if frame_norm:
            e = acc.max(1) if frame_norm == "max" else acc.sum(1)
            acc = acc[e > 0] / e[e > 0, None]
        return acc.sum(0)

    out["peak"] = build(75, 2400, 1.0, 400, 1)
    out["peak_sqrt"] = build(75, 3500, 0.5, 1000, 1)
    out["peak_max"] = build(75, 3500, 1.0, 1000, 1, "max")
    out["harm"] = build(75, 3500, 1.0, 600, 4)
    out["harm_sqrt"] = build(75, 3500, 0.5, 1000, 4)
    out["bass"] = build(40, 250, 1.0, 1000, 1)
    out["treble"] = build(250, 2000, 0.5, 1000, 1)
    # Harmonic part only: median-filter across time (kept), across frequency (percussive).
    lim = int(2500 * win / sr)
    s = m[:, :lim]
    hm = median_filter(s, (9, 1))
    pm = median_filter(s, (1, 9))
    soft = s * (hm ** 2 / (hm ** 2 + pm ** 2 + 1e-12))
    c = soft @ W[:lim]
    e = c.sum(1)
    out["hpss"] = (c[e > 1e-3] / e[e > 1e-3, None]).sum(0)
    return out

def onset(sr, x):
    hop = max(int(sr * 0.0116), 64)
    win = 1 << int(np.ceil(np.log2(hop * 2)))
    flux, low, sf, prev, prevmax = [], [], [], None, None
    f = np.arange(win // 2) * sr / win
    for mags in stft(x, win, hop):
        lm = np.log1p(10 * mags)
        full = np.vstack([prev if prev is not None else lm[:1], lm])
        d = np.maximum(np.diff(full, axis=0), 0)
        flux.append(d.sum(1)); low.append(d[:, f < 200].sum(1))
        # SuperFlux: compare against a frequency-max-filtered previous frame (ignores vibrato).
        mx = np.maximum(np.maximum(full, np.roll(full, 1, 1)), np.roll(full, -1, 1))
        sf.append(np.maximum(full[1:] - mx[:-1], 0).sum(1))
        prev = lm[-1:]
    fps = sr / hop
    def detrend(v):
        v = np.concatenate(v)[1:]
        h = int(fps * 0.25)
        cs = np.concatenate([[0], np.cumsum(v)])
        n = len(v)
        lo = np.maximum(np.arange(n) - h, 0); hi = np.minimum(np.arange(n) + h + 1, n)
        return np.maximum(v - (cs[hi] - cs[lo]) / (hi - lo), 0).astype(np.float32)
    return fps, detrend(flux), detrend(low), detrend(sf)

def one(path):
    sr, x = load(path)
    out = chromas(sr, x)
    out["fps"], out["flux"], out["low"], out["superflux"] = onset(sr, x)
    np.savez(here / "feat" / (path.stem + ".npz"), **out)

if __name__ == "__main__":
    (here / "feat").mkdir(exist_ok=True)
    todo = [p for p in (here / "pcm").glob("*.pcm") if not (here / "feat" / (p.stem + ".npz")).exists()]
    with Pool(12) as pool:
        for i, _ in enumerate(pool.imap_unordered(one, todo), 1):
            if i % 100 == 0:
                print(i, "/", len(todo), flush=True)
    print("features done", len(todo))
