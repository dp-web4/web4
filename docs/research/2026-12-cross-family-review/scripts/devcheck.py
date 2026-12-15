#!/usr/bin/env python3
"""Development aid: show rule output beside the text, for development PRs only.
Usage: devcheck.py n seed chars [verdict|-] [repo|-] [nochk: seat|-]"""
import random, sys, os
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import load_prs, items_of, commits_of, known_oids
from rules import split, seat_of, head_of, verdict_of
n, seed, ch = int(sys.argv[1]), int(sys.argv[2]), int(sys.argv[3])
want = sys.argv[4] if len(sys.argv) > 4 else "-"
rp = sys.argv[5] if len(sys.argv) > 5 else "-"
st = sys.argv[6] if len(sys.argv) > 6 else "-"
pool = []
for p in load_prs(True):
    if split(p["repo"], p["number"]) != "dev" or (rp != "-" and p["repo"] != rp):
        continue
    cs, kn = commits_of(p), known_oids(p)
    for it in items_of(p):
        if it["login"] != "dp-web4" or len(it["body"].strip()) < 2:
            continue
        s = seat_of(it["body"])
        v = verdict_of(it["body"])
        if want != "-" and v[0] != want:
            continue
        if st != "-" and str(s["seat"]) != st:
            continue
        if os.environ.get("REVIEWISH") and v[0] == "none":
            continue
        if os.environ.get("MINPR") and p["number"] < int(os.environ["MINPR"]):
            continue
        if os.environ.get("KNOWN") and not s["seat"]:
            continue
        pool.append((p, it, s, v, head_of(it, kn, cs)))
random.Random(seed).shuffle(pool)
print(len(pool), "items")
for p, it, s, v, h in pool[:n]:
    b = it["body"].strip()
    t = b if len(b) <= ch * 1.4 else b[:ch] + " [...] " + b[-int(ch / 2.5):]
    print("=== %s#%d %s | seat=%s fam=%s (%s) | VERDICT %s/%s ci=%s | head %s %s" % (
        p["repo"], p["number"], it["kind"], s["seat"], s["family"], s["how"], v[0], v[1], v[2], str(h[0])[:8], h[1]))
    print(t.replace("\n\n", "\n"))
