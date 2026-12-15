#!/usr/bin/env python3
"""Needs full dates (so it runs before the release copy is made). Adds to prs.csv the day label of each PR, and to the pair
files the period flags used in the author-family checks, so that those checks need no exact dates afterwards.
later_half: second review after the median of the main pair set. in_kimi_period: inside the middle 90% of reviews of Kimi-authored PRs."""
import csv, hashlib, os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import DATA


def rd(f):
    return list(csv.DictReader(open(os.path.join(DATA, f))))


def wr(f, rows):
    with open(os.path.join(DATA, f), "w", newline="") as fh:
        w = csv.DictWriter(fh, fieldnames=list(rows[0])); w.writeheader(); w.writerows(rows)


prs = rd("prs.csv")
days = sorted({p["created"][:10] for p in prs}, key=lambda d: hashlib.sha256(("day" + d).encode()).hexdigest())
lab = {d: "day-%03d" % i for i, d in enumerate(days)}
for p in prs:
    p["pr_day"] = lab[p["created"][:10]]
    p["opened_nov21_22"] = int(p["created"][:10] in ("2026-11-21", "2026-11-22"))
wr("prs.csv", prs)
R = rd("pairs_read.csv")
main = [r for r in R if r["ambiguous_seats"] == "0" and "inferred" not in (r["head_how_a"], r["head_how_b"])]
split = sorted(r["time_b"] for r in main)[len(main) // 2]
k = sorted(r["time_b"] for r in main if r["author_family"] == "kimi")
lo, hi = k[len(k) // 20], k[-len(k) // 20]
for f in ("pairs_read.csv", "pairs.csv"):
    rows = rd(f)
    for r in rows:
        r["later_half"] = int(r["time_b"] >= split); r["in_kimi_period"] = int(lo <= r["time_b"] <= hi)
    wr(f, rows)
print("split", split, "kimi period", lo, hi)
