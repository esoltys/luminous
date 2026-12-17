"""Peak-chroma family for TRAIN tracks only: gamma, band, harmonics, tuning ablations."""
import os
import numpy as np
from multiprocessing import Pool
from features import load, stft, here
from score import references

def one(i):
    sr, x = load(here / "pcm" / f"{i}.pcm")
    win = 16384
    m = np.concatenate(list(stft(x, win, win // 2)))
    f = np.arange(win // 2) * sr / win
    pk = np.zeros_like(m, bool)
    pk[:, 1:-1] = (m[:, 1:-1] > m[:, :-2]) & (m[:, 1:-1] >= m[:, 2:])
    pk &= (f >= 40) & (f <= 5000)
    pk &= m > 0.005 * m.max(1, keepdims=True)
    fr, k = np.nonzero(pk)
    a, b, c = (np.log(m[fr, k + d] + 1e-9) for d in (-1, 0, 1))
    freq = (k + 0.5 * (a - c) / (a - 2 * b + c - 1e-12)) * sr / win
    mag = m[fr, k]
    pitch = 12 * np.log2(freq / 440) + 69
    tune = np.angle(np.sum(np.sqrt(mag) * np.exp(2j * np.pi * pitch))) / (2 * np.pi)
    loud = m.sum(1)
    out = {}
    def build(name, lo, hi, gamma, roll, harm, hdecay=0.6, tuned=True, norm="sum", exp=2.0):
        sel = (freq >= lo) & (freq <= hi)
        p = pitch[sel] - (tune if tuned else 0)
        w0 = mag[sel] ** gamma * np.minimum(1.0, roll / freq[sel])
        acc = np.zeros((len(m), 12))
        for h in range(1, harm + 1):
            q = p - 12 * np.log2(h)
            base = np.floor(q).astype(int)
            for n in (base, base + 1):
                w = np.cos(np.pi / 2 * np.clip(np.abs(q - n) / (2 / 3), 0, 1)) ** exp * hdecay ** (h - 1)
                np.add.at(acc, (fr[sel], n % 12), w0 * w)
        acc = acc[loud > 0.02 * np.median(loud[loud > 0])]
        e = acc.sum(1)
        out[name] = (acc[e > 0] / e[e > 0, None]).sum(0)
    build("p_base", 75, 2400, 1.0, 400, 1)
    build("p_notune", 75, 2400, 1.0, 400, 1, tuned=False)
    build("p_g15", 75, 2400, 1.5, 400, 1)
    build("p_g2", 75, 2400, 2.0, 400, 1)
    build("p_wide", 55, 4000, 1.0, 400, 1)
    build("p_roll800", 75, 2400, 1.0, 800, 1)
    build("p_noroll", 75, 2400, 1.0, 1e9, 1)
    build("p_h2", 75, 2400, 1.0, 400, 2, 0.5)
    build("p_h3", 75, 2400, 1.0, 400, 3, 0.6)
    build("p_hard", 75, 2400, 1.0, 400, 1, exp=8.0)
    np.savez(here / "feat" / f"{i}_kf.npz", **out)

if __name__ == "__main__":
    ids = [i for i, r in references().items() if r["split"] == "train" and r.get("key")]
    with Pool(12) as pool:
        pool.map(one, ids, chunksize=4)
    print("done", len(ids))
