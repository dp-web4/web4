#!/usr/bin/env python3
"""Compare rule output with labels made by reading. Usage: 06_validate.py ROUND [--show]
Writes data/validation_rROUND.json and data/labels_rROUND_items.csv (labels joined to item URLs)."""
import collections, csv, glob, json, os, sys
import numpy as np
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import DATA, RAW
rnd = int(sys.argv[1]); show = "--show" in sys.argv
LAB = os.path.join(RAW, "label")
keyf = os.path.join(DATA, "label_key_r%d.csv" % rnd)
rawkey = os.path.join(LAB, "key_r%d.csv" % rnd)
if os.path.exists(rawkey):
    open(keyf, "w").write(open(rawkey).read())
key = {r["id"]: r for r in csv.DictReader(open(keyf))}
items = {r["url"]: r for r in csv.DictReader(open(os.path.join(DATA, "items.csv")))}


def load(pat):
    d = {}
    for f in sorted(glob.glob(os.path.join(DATA, pat))):
        for r in csv.DictReader(open(f)):
            d[r["id"]] = {k: (v or "").strip().lower() for k, v in r.items() if k}
            d[r["id"]]["id"] = r["id"]
    return d


main = load("labels_items_r%d_[AB].csv" % rnd)
second = load("labels_items_r%d_C.csv" % rnd)


cut7 = lambda h: h if h.startswith("withheld") else h[:7]


def kappa(a, b):
    cats = sorted(set(a) | set(b)); n = len(a)
    po = np.mean([x == y for x, y in zip(a, b)])
    pe = sum((a.count(c) / n) * (b.count(c) / n) for c in cats)
    return (po - pe) / (1 - pe) if pe < 1 else 1.0


def kci(a, b, f):
    rng = np.random.default_rng(20261215); n = len(a); o = []
    for _ in range(2000):
        i = rng.integers(0, n, n); o.append(f([a[j] for j in i], [b[j] for j in i]))
    return [round(float(np.percentile(o, q)), 3) for q in (2.5, 97.5)]


def rule_seat(r):
    s = r["seat"]
    if s == "unknown": return ("none", "none")
    if s in ("nova", "codex", "gpt"): return (s, "none")
    if s == "cbp-pm": return ("pm", "cbp")
    if s.endswith("-being"): return ("being", s.split("-")[0])
    if s.endswith("-unplaced"): return (s.split("-")[0], "none")
    if "-" in s: return (s.split("-")[1], s.split("-")[0])
    return ("none", s)


def lab_seat(l):
    t, m = l["tool"], l["machine"]
    if t in ("nova", "codex", "gpt"): m = "none"
    if t == "none" and m != "none": t = "claude" if m != "pub" else "none"     # grade C rule (trailers), applied to the label too
    return (t, m)


FAM = {"nova": "gpt", "codex": "gpt", "gpt": "gpt", "claude": "claude", "kimi": "kimi", "gemini": "gemini", "pm": "claude", "being": "qwen", "none": "unknown"}
rows = []
joined = os.path.join(DATA, "labels_joined_items_r%d.csv" % rnd)
frozen = "--frozen" in sys.argv        # recompute from the stored rule outputs of that round (the rules changed later)
if frozen:
    prs = {(r["repo"], r["pr"]) for r in csv.DictReader(open(os.path.join(DATA, "prs.csv")))}
    rows = [r for r in csv.DictReader(open(joined)) if not r["url"].startswith("http") or (r["url"].split("/")[4], r["url"].split("/")[6].split("#")[0]) in prs]
    keep = {r["id"] for r in rows}
    main = {i: l for i, l in main.items() if i in keep}; second = {i: l for i, l in second.items() if i in keep}
for i, l in ({} if frozen else main).items():
    r = items[key[i]["url"]]
    rs, ls = rule_seat(r), lab_seat(l)
    rv = "none" if r["role"] == "author" else r["verdict"]
    lv = l["verdict"] if l["role"] == "review" else "none"
    rh = r["head"][:7] if r["head_how"] == "text" else "none"
    lh = l["head"][:7]
    rows.append(dict(id=i, half=key[i]["half"], url=r["url"], rule_seat="/".join(rs), label_seat="/".join(ls), rule_family=r["family"], label_family=FAM.get(ls[0], "unknown"),
                     rule_head=rh, label_head=lh, used_head=r["head"][:7], head_how=r["head_how"], rule_verdict=rv, label_verdict=lv, role=r["role"], label_role=l["role"]))
res = {}
for half in ("all", "pair", "both"):
    s = [x for x in rows if half == "both" or x["half"] == half]
    if not s: continue
    d = {"n": len(s)}
    for nm in ("seat", "family", "verdict"):
        a, b = [x["rule_" + nm] for x in s], [x["label_" + nm] for x in s]
        d[nm] = {"agree": sum(p == q for p, q in zip(a, b)), "share": round(float(np.mean([p == q for p, q in zip(a, b)])), 4), "kappa": round(float(kappa(a, b)), 3), "kappa_ci": kci(a, b, kappa)}
    a = ["block" if x["rule_verdict"] == "block" else "not" for x in s]; b = ["block" if x["label_verdict"] == "block" else "not" for x in s]
    d["block_vs_not"] = {"share": round(float(np.mean([p == q for p, q in zip(a, b)])), 4), "kappa": round(float(kappa(a, b)), 3), "kappa_ci": kci(a, b, kappa),
                         "precision": round(sum(p == q == "block" for p, q in zip(a, b)) / max(1, a.count("block")), 3), "recall": round(sum(p == q == "block" for p, q in zip(a, b)) / max(1, b.count("block")), 3)}
    h = [x for x in s if x["label_head"] != "none"]
    d["head"] = {"n_with_stated_head": len(h), "agree": sum(x["used_head"] == x["label_head"] for x in h), "share": round(float(np.mean([x["used_head"] == x["label_head"] for x in h])), 4)}
    v = [x for x in s if x["rule_verdict"] != "none" and x["label_verdict"] != "none"]
    if v:
        a, b = [x["rule_verdict"] for x in v], [x["label_verdict"] for x in v]
        d["verdict_when_both_see_one"] = {"n": len(v), "share": round(float(np.mean([p == q for p, q in zip(a, b)])), 4), "kappa": round(float(kappa(a, b)), 3)}
    d["confusion_rule_label"] = {"%s>%s" % k: n for k, n in sorted(collections.Counter((x["rule_verdict"], x["label_verdict"]) for x in s).items())}
    if half != "all":
        # does the error differ by family? (rule verdict vs label verdict)
        d["verdict_by_family"] = {f: {"n": len(z), "share": round(float(np.mean([x["rule_verdict"] == x["label_verdict"] for x in z])), 4)}
                                  for f in ("claude", "gpt", "kimi") for z in [[x for x in s if x["rule_family"] == f]] if z}
    res[half] = d
if second:
    c = [i for i in second if i in main]
    g = lambda d, i: d[i]["verdict"] if d[i]["role"] == "review" else "none"
    a, b = [g(main, i) for i in c], [g(second, i) for i in c]
    res["two_labellers"] = {"n": len(c), "verdict_share": round(float(np.mean([p == q for p, q in zip(a, b)])), 4), "verdict_kappa": round(float(kappa(a, b)), 3), "verdict_kappa_ci": kci(a, b, kappa),
                            "head_share": round(float(np.mean([cut7(main[i]["head"]) == cut7(second[i]["head"]) for i in c])), 4),
                            "tool_share": round(float(np.mean([main[i]["tool"] == second[i]["tool"] for i in c])), 4)}
json.dump(res, open(os.path.join(DATA, "validation_r%d.json" % rnd), "w"), indent=1)
with open(os.path.join(DATA, "labels_joined_items_r%d.csv" % rnd), "w", newline="") as f:
    w = csv.DictWriter(f, fieldnames=list(rows[0])); w.writeheader(); w.writerows(rows)
print(json.dumps(res, indent=1))
if show:
    for x in rows:
        bad = [n for n in ("seat", "verdict") if x["rule_" + n] != x["label_" + n]]
        if x["label_head"] != "none" and x["used_head"] != x["label_head"]: bad.append("head")
        if bad:
            print(x["id"], x["half"], x["role"], bad, "seat", x["rule_seat"], "|", x["label_seat"], " verdict", x["rule_verdict"], "|", x["label_verdict"], " head", x["used_head"], x["head_how"], "|", x["label_head"])
