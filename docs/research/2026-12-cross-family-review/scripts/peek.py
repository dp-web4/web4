#!/usr/bin/env python3
"""Format exploration: print random items (seeded) from the cache. Usage: peek.py repo n seed chars [minlen]"""
import random, sys, os
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import load_prs, items_of
repo, n, seed, ch = sys.argv[1], int(sys.argv[2]), int(sys.argv[3]), int(sys.argv[4])
ml = int(sys.argv[5]) if len(sys.argv) > 5 else 60
pool = []
for p in load_prs(True):
    if p["repo"] != repo:
        continue
    for it in items_of(p):
        if it["login"] == "dp-web4" and len(it["body"]) >= ml:
            pool.append((p["number"], it))
random.Random(seed).shuffle(pool)
print(len(pool), "items")
for num, it in pool[:n]:
    b = it["body"].strip()
    s = b if len(b) <= ch * 1.5 else b[:ch] + " [...] " + b[-int(ch / 3):]
    print("=== %s#%s %s %s %s" % (repo, num, it["kind"], it["iso"], it["state"] or ""))
    print(s)
