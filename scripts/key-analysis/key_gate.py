"""Key experiments on the TRAIN split only: fixed templates and artist-grouped CV of learned ones."""
import os
import numpy as np
from pathlib import Path
from scipy.optimize import minimize
from scipy.special import logsumexp
from score import references, key_score, here

refs = references()
ids = [i for i, r in refs.items() if r["split"] == "train" and r.get("key") and (here / "feat" / f"{i}.npz").exists()]
F = {i: dict(np.load(here / "feat" / f"{i}.npz")) for i in ids}
lab = np.array([refs[i]["key"][0] + 12 * refs[i]["key"][1] for i in ids])
keys = [(t, m) for m in (0, 1) for t in range(12)]   # index = tonic + 12*minor

def z(v):
    v = v - v.mean(); n = np.linalg.norm(v); return v / n if n else v

def rot(names, i):
    """[12 tonics, 12*len(names)] features with the candidate tonic rotated to bin 0."""
    return np.array([np.concatenate([np.roll(z(F[i][n]), -t) for n in names]) for t in range(12)])

TEMPLATES = {
 "ks": ([6.35,2.23,3.48,2.33,4.38,4.09,2.52,5.19,2.39,3.66,2.29,2.88],[6.33,2.68,3.52,5.38,2.60,3.53,2.54,4.75,3.98,2.69,3.34,3.17]),
 "temperley": ([5,2,3.5,2,4.5,4,2,4.5,2,3.5,1.5,4],[5,2,3.5,4.5,2,4,2,4.5,3.5,2,1.5,4]),
 "edma": ([.16519551,.04749026,.08293076,.06687112,.09994645,.09274123,.05294487,.13159476,.05218986,.07443653,.06940723,.0642515],
          [.17235348,.05336489,.0761009,.10043649,.05621498,.08527853,.0497915,.13451001,.07458916,.05003023,.09187879,.05545106]),
}
def fit(X, y, l2):
    # X: [n, 12, d]; score of key (t, mode) = w[mode] . X[t]
    n, _, d = X.shape
    onehot = np.zeros((n, 24)); onehot[np.arange(n), y] = 1
    def loss(w):
        W = w.reshape(2, d)
        s = np.concatenate([X @ W[0], X @ W[1]], axis=1)
        lz = logsumexp(s, axis=1, keepdims=True)
        p = np.exp(s - lz) - onehot
        g = np.stack([np.einsum("nt,ntd->d", p[:, :12], X), np.einsum("nt,ntd->d", p[:, 12:], X)])
        return -(s[np.arange(n), y] - lz[:, 0]).sum() + l2 * (w @ w), g.ravel() + 2 * l2 * w
    return minimize(loss, np.zeros(2 * d), jac=True, method="L-BFGS-B").x.reshape(2, d)


for i in ids:
    F[i].update(dict(np.load(here / "feat" / f"{i}_kf.npz")))
artists = np.array([refs[i]["artist"] for i in ids])
rng = np.random.default_rng(0)
fold_of = {a: k for k, a in zip(np.arange(len(set(artists))) % 8, rng.permutation(sorted(set(artists))))}
fold = np.array([fold_of[a] for a in artists])

g = [j for j, i in enumerate(ids) if "gold_key" in refs[i]]
names=["p_notune"]
X = np.array([rot(names, i) for i in ids])
l2=0.3
S = np.zeros((len(ids),24))
for k in range(8):
    W = fit(X[fold != k], lab[fold != k], l2)
    S[fold == k] = np.concatenate([X[fold == k] @ W[0], X[fold == k] @ W[1]], 1)
P = np.exp(S - logsumexp(S,axis=1,keepdims=True))
pred = S.argmax(1); conf = P.max(1)
ok = pred==lab
print("always answer exact", ok.mean())
for tau in (0,.2,.3,.4,.5,.6,.7,.8,.9):
    a = conf>=tau
    print(f"tau {tau}: coverage {a.mean():.1%} precision {ok[a].mean():.1%} correct/all {ok[a].sum()/len(ok):.1%} wrong {int((~ok[a]).sum())}  gold-prec {np.mean([ok[j] for j in g if a[j]]):.1%} ({sum(a[j] for j in g)}/{len(g)})")
W = fit(X, lab, l2)
np.save(here/"W_key.npy", W)
print(repr(np.round(W,3).tolist()))
