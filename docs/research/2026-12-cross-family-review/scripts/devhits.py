#!/usr/bin/env python3
"""Development aid, development PRs only: which phrase made an item a block, when it is not a plain HOLD or REQUEST_CHANGES."""
import csv, os, random, re, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import rules as R
from common import load_prs, items_of, DATA
mode = sys.argv[1]; n = int(sys.argv[2])
I = {(r["kind"], r["id"]): r for r in csv.DictReader(open(os.path.join(DATA, "items.csv"))) if r["split"] == "dev" and r["role"] == "reviewer" and r["family"] != "unknown"}
out = []
for p in load_prs():
    for t in items_of(p):
        r = I.get((t["kind"], str(t["id"])))
        if not r:
            continue
        ls = [R.strip_md(l) for l in R.lines_of(t["body"])]
        if mode == "softblock" and r["verdict"] == "block":
            z = R.NEG.sub(" noblock ", R._clean(" ".join(ls)[:1500]))
            if re.search(r"\b(?:HOLD|REQUEST[_ ]CHANGES|CHANGES REQUESTED|changes requested|DISSENT|NO-GO)\b", z):
                continue
            m = R._hits(R.P_BLOCK, z)
            out.append("%s#%d %s zone=%s hit=[%s]\n    %s" % (p["repo"], p["number"], r["seat"], r["verdict_zone"], m.group(0) if m else None, " ".join(ls)[:330]))
        if mode == "split" and re.search(r"\bGO\b", ls[0][:420] if ls else "") and re.search(r"\bHOLD\b", R._clean(ls[0][:420] if ls else "")):
            out.append("%s#%d %s -> %s zone=%s\n    %s" % (p["repo"], p["number"], r["seat"], r["verdict"], r["verdict_zone"], ls[0][:300]))
random.Random(4).shuffle(out)
print(len(out)); print("\n".join(out[:n]))
