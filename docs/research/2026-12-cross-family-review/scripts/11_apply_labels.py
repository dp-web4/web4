#!/usr/bin/env python3
"""All blind labels -> data/verdict_read.csv, plus labeller consistency and rule-versus-reading on the whole set
-> data/read_set.json. An item labelled twice keeps its first label."""
import collections, csv, glob, json, os, sys
import numpy as np
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import DATA
items = {r["url"]: r for r in csv.DictReader(open(os.path.join(DATA, "items.csv")))}
first, second, third = {}, {}, {}


def rd(pat):
    d = {}
    for f in sorted(glob.glob(os.path.join(DATA, pat))):
        for r in csv.DictReader(open(f)):
            d[r["id"].strip()] = {k: (v or "").strip().lower() for k, v in r.items() if k}
    return d


eff = lambda l: l["verdict"] if l["role"] == "review" else "none"
missing = []
for rnd in (1, 2, 3, 4):
    key = {r["id"]: r for r in csv.DictReader(open(os.path.join(DATA, "label_key_r%d.csv" % rnd)))}
    L = rd("labels_items_r%d_[ABDEFG].csv" % rnd) if rnd < 4 else rd("labels_items_r4_[A-G].csv")
    for i, k in key.items():
        if i not in L:
            missing.append(i); continue
        v = eff(L[i])
        assert v in ("approve", "conditional", "block", "none"), (i, v)
        if k["url"] in first:
            second[k["url"]] = v
        else:
            first[k["url"]] = (v, rnd, L[i]["head"] if L[i]["head"].startswith("withheld") else L[i]["head"][:7])
with open(os.path.join(DATA, "verdict_read.csv"), "w", newline="") as f:
    w = csv.writer(f); w.writerow(["url", "verdict", "round", "head_read", "second_verdict"])
    for u in sorted(first):
        if u in items:
            w.writerow([u, *first[u], second.get(u, "")])


def kappa(a, b):
    c = set(a) | set(b); n = len(a); po = np.mean([x == y for x, y in zip(a, b)])
    pe = sum(a.count(x) / n * (b.count(x) / n) for x in c)
    return float((po - pe) / (1 - pe))


def rep(a, b):
    rng = np.random.default_rng(20261215); n = len(a); bs = []
    for _ in range(2000):
        i = rng.integers(0, n, n); bs.append(kappa([a[j] for j in i], [b[j] for j in i]))
    return {"n": n, "agree": sum(x == y for x, y in zip(a, b)), "share": round(float(np.mean([x == y for x, y in zip(a, b)])), 4), "kappa": round(kappa(a, b), 3),
            "kappa_ci": [round(float(np.percentile(bs, q)), 3) for q in (2.5, 97.5)]}


u2 = [u for u in second]
R = {"labelled_items": len(first), "missing_labels": missing, "repeat_consistency": rep([first[u][0] for u in u2], [second[u] for u in u2])}
u4 = [u for u in first if u in items and items[u]["role"] == "reviewer" and items[u]["verdict"] != "none" and items[u]["head_how"] in ("text", "recorded") and items[u]["family"] != "unknown"]
R["rule_vs_read"] = rep([items[u]["verdict"] for u in u4], [first[u][0] for u in u4])
R["rule_vs_read_block"] = rep([items[u]["verdict"] == "block" for u in u4], [first[u][0] == "block" for u in u4])
R["rule_vs_read_by_family"] = {f: rep([items[u]["verdict"] for u in u4 if items[u]["family"] == f], [first[u][0] for u in u4 if items[u]["family"] == f]) for f in ("claude", "gpt")}
R["block_precision_by_family"] = {}
for f in ("claude", "gpt", "kimi"):
    z = [u for u in u4 if items[u]["family"] == f and items[u]["verdict"] == "block"]
    R["block_precision_by_family"][f] = {"rule_blocks": len(z), "read_blocks": sum(first[u][0] == "block" for u in z)}
h = [u for u in first if u in items and first[u][2] not in ("none", "") and items[u]["head_how"] in ("text", "recorded")]
R["head_agree"] = {"n": len(h), "agree": sum(items[u]["head"].startswith(first[u][2]) for u in h), "share": round(float(np.mean([items[u]["head"].startswith(first[u][2]) for u in h])), 4)}
lost = [(rnd, r) for rnd in (1, 2) for r in csv.DictReader(open(os.path.join(DATA, "labels_joined_items_r%d.csv" % rnd))) if r["half"] == "all" and r["role"] == "reviewer" and r["rule_verdict"] == "none"]
R["rule_none_but_read"] = {"n": len(lost), "had_verdict": sum(r["label_verdict"] != "none" for _, r in lost)}
R["read_verdicts"] = collections.Counter(v[0] for v in first.values())
json.dump(R, open(os.path.join(DATA, "read_set.json"), "w"), indent=1)
print(json.dumps(R, indent=1))
