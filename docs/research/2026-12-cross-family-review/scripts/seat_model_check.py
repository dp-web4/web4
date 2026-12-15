#!/usr/bin/env python3
"""Does a seat's name agree with the model trailers on its own commits? Writes data/seat_trailer_check.csv.
A commit counts for a branch prefix only if its PR is the first PR (by number) that contains it, and the PR's
own branch has that prefix; commits carried in from other branches are counted separately."""
import collections, csv, os, re, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import load_prs, commits_of, DATA
from importlib import import_module
P = import_module("02_parse")
first = {}
big = collections.defaultdict(list)
prs = [p for p in load_prs("--partial" in sys.argv)]
for p in prs:
    for c in commits_of(p):
        first.setdefault((p["repo"], c["oid"]), p["number"])
own = collections.defaultdict(collections.Counter)
carried = collections.defaultdict(collections.Counter)
tip = collections.defaultdict(collections.Counter)
for p in prs:
    m = P.PREFIX.match(p["headRefName"])
    if not m:
        continue
    k = m.group(1).lower()
    cs = commits_of(p)
    n = 0
    for i, c in enumerate(cs):
        f, full = P.trailer_family(c["message"])
        a = c["author"].lower()
        f = f or ("author-name:" + next((x for x, q in P.TRAILFAM if re.search(q, a)), "none"))
        own_c = first[(p["repo"], c["oid"])] == p["number"]
        (own if own_c else carried)[k][f] += 1
        n += f == "claude"
    if len(cs) <= 5:
        for c in cs:
            f, _ = P.trailer_family(c["message"])
            tip[k][f or "none"] += 1
    if k in ("kimi", "codex") and n > 15:
        big[k].append((p["repo"], p["number"], len(cs), n))
w = csv.writer(open(os.path.join(DATA, "seat_trailer_check.csv"), "w", newline=""))
w.writerow(["branch_prefix", "commits_first_seen_here", "commits_carried_from_other_prs", "commits_on_prs_of_5_or_fewer"])
for k in sorted(set(own) | set(carried)):
    w.writerow([k, dict(own[k]), dict(carried[k]), dict(tip[k])])
    print(k, "| own", dict(own[k]), "| carried", dict(carried[k]), "| small PRs", dict(tip[k]))
for k in big:
    print(k, "PRs with many Claude-trailer commits:", sorted(big[k], key=lambda x: -x[3])[:12])
