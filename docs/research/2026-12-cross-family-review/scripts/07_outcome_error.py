#!/usr/bin/env python3
"""Error of the 'acted' proxy, from the blind labels of 120 blocking reviews -> data/outcome_validation.json.
Outcomes in blocks.csv may come from a later rule version than the sample; items no longer marked as blocks are counted."""
import collections, csv, glob, json, os, sys
import numpy as np
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import DATA
key = {r["id"]: r["url"] for r in csv.DictReader(open(os.path.join(DATA, "label_key_blocks_r1.csv")))}
bl = {r["url"]: r for r in csv.DictReader(open(os.path.join(DATA, "blocks.csv")))}
it = {r["url"]: r for r in csv.DictReader(open(os.path.join(DATA, "items.csv")))}
L = []
for f in sorted(glob.glob(os.path.join(DATA, "labels_blocks_r1_*.csv"))):
    for r in csv.DictReader(open(f)):
        r = {k: (v or "").strip().lower() for k, v in r.items() if k}
        r["id"] = r["id"].upper(); r["url"] = key[r["id"]]
        if r["url"] not in it:          # PR by an outside contributor, left out of the dataset (deviation D3)
            continue
        b = bl.get(r["url"])
        r["proxy"] = b["outcome"] if b else "(no longer a block)"
        r["family"] = it[r["url"]]["family"]; r["seat"] = it[r["url"]]["seat"]
        L.append(r)
C = collections.Counter
R = {"n": len(L), "is_block": C(r["is_block"] for r in L), "still_block": sum(r["proxy"][0] != "(" for r in L)}
K = [r for r in L if r["is_block"] == "yes" and r["proxy"][0] != "("]
R["n_used"] = len(K)
R["proxy_by_label"] = {"%s>%s" % k: v for k, v in sorted(C((r["proxy"], r["outcome"]) for r in K).items())}
R["outcome_agree"] = round(float(np.mean([r["proxy"] == r["outcome"] for r in K])), 4)
A = [r for r in K if r["proxy"] == "acted"]
R["acted_n"] = len(A)
R["acted_label_acted"] = sum(r["outcome"] == "acted" for r in A)
R["acted_precision"] = round(R["acted_label_acted"] / len(A), 4)
LA = [r for r in K if r["outcome"] == "acted"]
R["label_acted_n"] = len(LA)
R["acted_recall"] = round(sum(r["proxy"] == "acted" for r in LA) / len(LA), 4)
R["truth_all"] = C(r["truth"] for r in K)
R["truth_given_acted"] = C(r["truth"] for r in A)
R["truth_by_family"] = {f: C(r["truth"] for r in K if r["family"] == f) for f in sorted({r["family"] for r in K})}
R["truth_acted_by_family"] = {f: C(r["truth"] for r in A if r["family"] == f) for f in sorted({r["family"] for r in A})}
rng = np.random.default_rng(20261215)
def ci(v):
    v = np.array(v, float); s = [v[rng.integers(0, len(v), len(v))].mean() for _ in range(4000)]
    return [round(float(np.percentile(s, q)), 4) for q in (2.5, 97.5)]
R["acted_precision_ci"] = ci([r["outcome"] == "acted" for r in A])
R["confirmed_given_acted"] = round(float(np.mean([r["truth"] == "confirmed" for r in A])), 4)
R["confirmed_given_acted_ci"] = ci([r["truth"] == "confirmed" for r in A])
R["conf_or_accepted_given_acted"] = round(float(np.mean([r["truth"] in ("confirmed", "accepted") for r in A])), 4)
R["conf_or_accepted_given_acted_ci"] = ci([r["truth"] in ("confirmed", "accepted") for r in A])
R["procedural_share"] = round(float(np.mean([r["truth"] == "procedural" for r in K])), 4)
R["procedural_n"] = sum(r["truth"] == "procedural" for r in K)
R["refuted_n"] = sum(r["truth"] == "refuted" for r in K)
json.dump(R, open(os.path.join(DATA, "outcome_validation.json"), "w"), indent=1)
with open(os.path.join(DATA, "labels_joined_blocks_r1.csv"), "w", newline="") as f:
    w = csv.DictWriter(f, fieldnames=["id", "url", "seat", "family", "is_block", "outcome", "truth", "proxy"], extrasaction="ignore"); w.writeheader(); w.writerows(L)
print(json.dumps(R, indent=1))
