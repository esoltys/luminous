import os
import sys
from score import key, near, references
refs = references()
def load(p):
    return {l.split("\t")[2]: (None if l.split("\t")[4]=="NONE" else float(l.split("\t")[4]), key(l.split("\t")[7]))
            for l in open(p, encoding="utf-8").read().splitlines()[1:]}
for v in ("v3","new"):
    base = load(f"eq_{v}_0.tsv")
    ids = [i for i in base if refs.get(i, {}).get("split") == "test"]
    for sh in ("1","-2","0.5"):
        s = load(f"eq_{v}_{sh}.tsv"); n=float(sh); f=2**(n/12)
        kb=[i for i in ids if base[i][1]]; both=[i for i in kb if s[i][1]]
        if n==int(n):
            rot=sum(s[i][1]==((base[i][1][0]+int(n))%12, base[i][1][1]) for i in both)
            ks=f"rotates exactly {rot}/{len(both)} ({rot/len(both):.1%}); answered shifted {len(both)}/{len(kb)}"
        else:
            same=sum(s[i][1][1]==base[i][1][1] and (s[i][1][0]-base[i][1][0])%12 in (0,1) for i in both)
            ks=f"stays within +0/+1 semitone {same}/{len(both)} ({same/len(both):.1%})"
        bb=[i for i in ids if base[i][0] and s[i][0]]
        bs=sum(near(s[i][0], base[i][0]*f, 0.03) for i in bb)
        print(f"{v:4} shift {sh:>4}: key {ks}; tempo scales x{f:.3f} {bs}/{len(bb)} ({bs/len(bb):.1%})")
