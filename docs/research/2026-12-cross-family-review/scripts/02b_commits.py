#!/usr/bin/env python3
"""Needs the raw cache. Per PR: how many of its own commits (first seen on this PR, not merges of main) carry a model
trailer of each family -> data/pr_commits.csv. Used to see whether a 'Kimi-authored' PR also holds Claude's code."""
import collections, csv, os, re, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import load_prs, commits_of, login, SHARED, DATA
from importlib import import_module
P = import_module("02_parse")
MERGE = re.compile(r"^merge\b", re.I)
first, prs = {}, [p for p in load_prs()]
for p in prs:
    for c in commits_of(p):
        first.setdefault((p["repo"], c["oid"]), p["number"])
with open(os.path.join(DATA, "pr_commits.csv"), "w", newline="") as fh:
    w = csv.writer(fh); w.writerow("repo pr own_commits claude kimi gpt no_trailer first_commit_family".split())
    for p in prs:
        if login(p) not in SHARED:
            continue
        own = [c for c in commits_of(p) if first[(p["repo"], c["oid"])] == p["number"] and not MERGE.search(c["headline"])]
        f = [P.trailer_family(c["message"])[0] for c in own]
        n = collections.Counter(f)
        w.writerow([p["repo"], p["number"], len(own), n["claude"], n["kimi"], n["gpt"], n[None], (f[0] or "none") if f else ""])
print("pr_commits.csv written")
