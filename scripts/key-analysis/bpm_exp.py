"""Tempo experiments on the TRAIN split only."""
import os
import numpy as np
from scipy.optimize import minimize
from score import references, near, here

refs = references()
ids = [i for i, r in refs.items() if r["split"] == "train" and r.get("bpm") and (here / "feat" / f"{i}.npz").exists()]
F = {i: dict(np.load(here / "feat" / f"{i}.npz")) for i in ids}
want = np.array([refs[i]["bpm"] for i in ids])
C = np.arange(60, 200.01, 0.25)

def acf(x, maxlag):
    n = len(x)
    f = np.fft.rfft(x, 2 * n)
    r = np.fft.irfft(f * np.conj(f))[: maxlag + 1] / (n - np.arange(maxlag + 1))
    return r / (np.mean(x.astype(float) ** 2) or 1)

def curves(i, env):
    """Per-candidate periodicity curves for one onset envelope."""
    x, fps = F[i][env].astype(float), float(F[i]["fps"])
    r = acf(x, int(np.ceil(8 * fps * 60 / 30)) + 2)
    at = lambda lag: np.interp(lag, np.arange(len(r)), r)
    lag = fps * 60 / C
    comb = sum(at(lag * k) for k in (1, 2, 3, 4)) / 4
    # Fourier tempogram: DFT of the envelope at the beat frequency and its 2nd harmonic.
    m = x - x.mean()
    sp = np.abs(np.fft.rfft(m * np.hanning(len(m)), 1 << 17)) / (np.abs(m).sum() + 1e-9)
    bins = np.arange(len(sp)) * fps / (1 << 17) * 60
    four = lambda mult: np.interp(C * mult, bins, sp)
    return {"comb": comb, "r1": at(lag), "r2": at(lag * 2), "rh": at(lag / 2), "r3": at(lag / 3),
            "f1": four(1), "f2": four(2), "fh": four(.5), "f4": four(4)}

def windowed_comb(i, env, secs=12):
    x, fps = F[i][env], float(F[i]["fps"])
    w, out = int(secs * fps), []
    for s in range(0, len(x) - w + 1, w // 2):
        seg = x[s:s + w]
        if not seg.any():
            continue
        r = acf(seg, int(np.ceil(4 * fps)) + 2)
        out.append(sum(np.interp(fps * 60 / C * k, np.arange(len(r)), r) for k in (1, 2, 3, 4)) / 4)
    return np.median(out, axis=0) if out else np.zeros(len(C))

def prior(centre=120, width=0.8):
    return np.exp(-0.5 * (np.log2(C / centre) / width) ** 2)

def report(name, pred):
    a1 = np.mean([near(p, w) for p, w in zip(pred, want)])
    a2 = np.mean([any(near(p, w * m) for m in (1, 2, .5, 3, 1 / 3)) for p, w in zip(pred, want)])
    g = [j for j, i in enumerate(ids) if "gold_bpm" in refs[i]]
    t = [j for j, i in enumerate(ids) if refs[i]["tag_bpm"]]
    print(f"{name:34} acc1 {a1:.1%} acc2 {a2:.1%} gold {np.mean([near(pred[j], want[j]) for j in g]):.1%} "
          f"rawtag {np.mean([near(pred[j], refs[ids[j]]['tag_bpm']) for j in t]):.1%}")

print("n =", len(ids))
CV = {env: {i: curves(i, env) for i in ids} for env in ("flux", "superflux", "low")}
for env in CV:
    cv = CV[env]
    report(f"{env} comb (v3 minus 2x rule)", [C[np.argmax(cv[i]["comb"] * prior())] for i in ids])
    for cfg, fn in {"comb*fourier": lambda c: np.maximum(c["comb"], 0) * c["f1"],
                    "comb*(f1+.5f2)": lambda c: np.maximum(c["comb"], 0) * (c["f1"] + .5 * c["f2"]),
                    "enh r1+.5r2+.25rh": lambda c: c["comb"] + .5 * c["rh"]}.items():
        for ce, wd in ((120, .8), (120, 1.0), (105, .9)):
            report(f"{env} {cfg} {ce}/{wd}", [C[np.argmax(fn(cv[i]) * prior(ce, wd))] for i in ids])
    report(f"{env} windowed comb", [C[np.argmax(windowed_comb(i, env) * prior())] for i in ids])

# Learned candidate ranker: score(t) = w . phi(t), softmax over candidates, artist-grouped CV.
def phi(i, envs):
    cols = []
    for env in envs:
        c = CV[env][i]
        scale = lambda v: v / (np.abs(v).max() + 1e-9)
        cols += [scale(c[k]) for k in ("comb", "r1", "r2", "rh", "r3", "f1", "f2", "fh", "f4")]
    l = np.log2(C / 120)
    cols += [l, l ** 2, l ** 3, l ** 4]
    return np.array(cols).T

artists = np.array([refs[i]["artist"] for i in ids])
rng = np.random.default_rng(0)
fold_of = {a: k for k, a in zip(np.arange(len(set(artists))) % 8, rng.permutation(sorted(set(artists))))}
fold = np.array([fold_of[a] for a in artists])
for envs in (["flux"], ["superflux"], ["flux", "low"], ["superflux", "low"], ["flux", "superflux", "low"]):
    X = np.array([phi(i, envs) for i in ids])
    T = np.array([[near(c, w, 0.02) for c in C] for w in want], float)
    keep = T.sum(1) > 0
    T[keep] /= T[keep].sum(1, keepdims=True)
    for l2 in (0.1, 1.0):
        pred = np.zeros(len(ids))
        for k in range(8):
            tr = (fold != k) & keep
            Xt, Tt = X[tr], T[tr]
            def loss(w):
                s = Xt @ w
                s -= s.max(1, keepdims=True)
                p = np.exp(s); Z = p.sum(1, keepdims=True); p /= Z
                return (-(Tt * s).sum() + np.log(Z).sum() + l2 * w @ w,
                        np.einsum("nc,ncd->d", p - Tt, Xt) + 2 * l2 * w)
            w = minimize(loss, np.zeros(X.shape[2]), jac=True, method="L-BFGS-B").x
            pred[fold == k] = C[np.argmax(X[fold == k] @ w, axis=1)]
        report(f"ranker {'+'.join(envs)} l2={l2}", pred)
