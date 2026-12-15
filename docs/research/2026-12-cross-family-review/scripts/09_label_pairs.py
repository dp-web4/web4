#!/usr/bin/env python3
"""Disagreement computed from the blind labels alone, on the round 3 sample of whole pairs -> data/label_pairs.json"""
import csv, json, os, sys
import numpy as np
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import DATA
from importlib import import_module
S = import_module("05_stats")
lab = {r["url"]: r for r in csv.DictReader(open(os.path.join(DATA, "labels_joined_items_r3.csv")))}
pairs = {(r["url_a"], r["url_b"]): r for r in csv.DictReader(open(os.path.join(DATA, "pairs.csv")))}
out = {}
for src in ("label", "rule"):
    rows, drop = [], 0
    for ln in open(os.path.join(DATA, "label_pairs_r3.csv")):
        t, a, b = ln.strip().split(",")
        if a not in lab or b not in lab or (a, b) not in pairs:
            drop += 1; continue
        r = dict(pairs[(a, b)]); va, vb = lab[a][src + "_verdict"], lab[b][src + "_verdict"]
        if "none" in (va, vb):
            drop += 1; continue
        r["verdict_a"], r["verdict_b"] = va, vb
        if src == "label" and (va == "block") != (pairs[(a, b)]["verdict_a"] == "block"):
            r["outcome_a"] = ""
        rows.append(r)
    d = S.pair_block(rows)
    out[src] = {"dropped": drop, **{k: d[k] for k in d if k.split("_ci")[0] in ("prs", "n_cross", "n_same", "dis_cross_n", "dis_same_n", "cross_dis", "same_dis", "diff_dis", "cross_kappa", "same_kappa", "diff_kappa", "cross_blockdis", "same_blockdis", "diff_blockdis")}}
json.dump(out, open(os.path.join(DATA, "label_pairs.json"), "w"), indent=1)
print(json.dumps(out, indent=1))
