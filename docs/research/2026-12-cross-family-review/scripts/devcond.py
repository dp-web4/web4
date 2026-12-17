#!/usr/bin/env python3
"""Development aid, development PRs only: items the rules call approve, with the sentences that may carry a condition.
Usage: devcond.py n seed [verdict]"""
import csv, os, random, re, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import load_prs, items_of, DATA
CUE = re.compile(r"\b(?:before (?:merge|merging|it merges|landing|this lands|promotion)|once|until|needs?|must|after|requires?|provided|not (?:merge|deploy|ready)|should|waits?|hold|block\w*|condition\w*|approval|stack\w*|order|#\d{2,4} first)\b", re.I)
n, seed = int(sys.argv[1]), int(sys.argv[2])
want = sys.argv[3] if len(sys.argv) > 3 else "approve"
I = [r for r in csv.DictReader(open(os.path.join(DATA, "items.csv"))) if r["split"] == "dev" and r["role"] == "reviewer" and r["verdict"] == want and r["family"] != "unknown"]
random.Random(seed).shuffle(I)
I = I[:n]
by = {}
for r in I:
    by.setdefault((r["repo"], int(r["pr"])), {})[(r["kind"], r["id"])] = r
for p in load_prs():
    d = by.get((p["repo"], p["number"]))
    if not d:
        continue
    for t in items_of(p):
        r = d.get((t["kind"], str(t["id"])))
        if not r:
            continue
        b = re.sub(r"\s+", " ", t["body"].strip())
        rest = b[230:]
        s = [x.strip()[:230] for x in re.split(r"(?<=[.!?;])\s+", rest) if CUE.search(x)]
        print("=== %s#%d %s %s zone=%s ci=%s\n  %s" % (p["repo"], p["number"], r["seat"], r["verdict"], r["verdict_zone"], r["ci_wait"], b[:230]))
        for x in (s[:2] + s[-4:] if len(s) > 6 else s):
            print("   -", x)
