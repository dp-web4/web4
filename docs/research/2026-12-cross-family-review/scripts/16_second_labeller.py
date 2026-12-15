#!/usr/bin/env python3
"""Second labeller from another model family. What is reported was fixed in deviations.md: D11, before any label existed,
and D12 (without_split), before the labels were compared with anything.
  16_second_labeller.py --join LABELS KEY [OUT]   private step: labels + key -> data/second_labels.csv (no notes)
  16_second_labeller.py [--labels FILE --out FILE] analysis -> data/second_labeller.json; does nothing if there are no labels
Verdict 'none' from the second labeller counts as a disagreement in the main figures."""
import collections, csv, json, os, sys
import numpy as np
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import DATA
from importlib import import_module
S = import_module("05_stats")
C = collections.Counter
SPLIT = {**{i: "split" for i in "T016 T023 T027 T035 T040 T049 T093 T101 T105 T114 T116".split()}, **{i: "softer" for i in "T006 T032 T038 T050 T051 T074 T094 T118".split()}}   # D12
VAL = {"verdict": {"approve", "conditional", "block", "none"}, "followup": {"acted_on", "not_acted_on", "unclear"}}
rd = lambda p: list(csv.DictReader(open(p, encoding="utf-8-sig")))


def join(labf, keyf, out):
    key = {k["id"]: k for k in rd(keyf)}; L = {}; bad = []
    for r in rd(labf):
        i = (r.get("id") or "").strip(); v = (r.get("label") or "").strip().lower()
        if i not in key or v not in VAL[key[i]["task"]] or i in L:
            bad.append(i or "?"); continue
        L[i] = dict(key[i], split_verdict=SPLIT.get(i, ""), label=v, confidence=(r.get("confidence") or "").strip().lower())
    for r in L.values():                      # the analysis needs only 'acted' here; other outcomes are not published beside a link
        if r["task"] == "verdict" and r["outcome_if_block"] != "acted":
            r["outcome_if_block"] = ""
    cols = "id url pr_group task writer_family first_verdict stratum n_set n_sampled outcome_if_block label confidence split_verdict".split()
    rows = sorted(L.values(), key=lambda r: r["url"])
    with open(out, "w", newline="") as f:
        w = csv.DictWriter(f, fieldnames=cols, extrasaction="ignore"); w.writeheader(); w.writerows(rows)
    print("joined", len(L), "of", len(key), "| invalid, unknown or repeated:", bad, "| missing:", sorted(set(key) - set(L)))


def kappa(a, b, w):
    cats = sorted(set(a) | set(b)); w = w / w.sum(); a, b = np.array(a), np.array(b); po = (w * (a == b)).sum()
    pe = sum((w * (a == c)).sum() * (w * (b == c)).sum() for c in cats)
    return float(po), float((po - pe) / (1 - pe)) if pe < 1 else 1.0


def agree(rows, fa, fb, weighted, B=2000):
    """Share and kappa with intervals from resampling PRs."""
    if len(rows) < 5:
        return {"n": len(rows)}
    a, b = [fa(r) for r in rows], [fb(r) for r in rows]
    w = np.array([float(r["n_set"]) / float(r["n_sampled"]) if weighted else 1.0 for r in rows])
    g = {}; c = np.array([g.setdefault(r["pr_group"], len(g)) for r in rows]); W = S.boot_weights(len(g), B); bs = []
    for x in W:
        z = w * x[c]
        if z.sum() > 0:
            bs.append(kappa(a, b, z))
    s, k = kappa(a, b, w); bs = np.array(bs)
    return {"n": len(rows), "agree": sum(x == y for x, y in zip(a, b)), "share": round(s, 4), "share_ci": S.ci(bs[:, 0]), "kappa": round(k, 4), "kappa_ci": S.ci(bs[:, 1])}


SEV = {"approve": 0, "conditional": 1, "block": 2}


def stricter(rows, B=4000):
    """Second labeller minus first, on approve 0, conditional 1, block 2, by writer family; and the Claude-GPT difference."""
    R = [r for r in rows if r["label"] in SEV and r["writer_family"] in ("claude", "gpt")]
    def v(r):
        w = float(r["n_set"]) / float(r["n_sampled"]); z = np.zeros(4); j = 0 if r["writer_family"] == "claude" else 2
        z[j] = w; z[j + 1] = w * (SEV[r["label"]] - SEV[r["first_verdict"]]); return z
    M = S.cluster_sums(R, lambda r: r["pr_group"], v); g = lambda Z: (Z[..., 1] / Z[..., 0], Z[..., 3] / Z[..., 2], Z[..., 1] / Z[..., 0] - Z[..., 3] / Z[..., 2])
    with np.errstate(all="ignore"):
        p, b = g(M.sum(0)), g(S.boot_weights(len(M), B) @ M)
    return {k: {"v": round(float(p[i]), 4), "ci": S.ci(b[i])} for i, k in enumerate(("claude_texts", "gpt_texts", "difference"))}


KEEP = ("n_cross", "n_same", "dis_cross_n", "dis_same_n", "cross_dis", "same_dis", "diff_dis", "diff_dis_ci", "cross_kappa", "same_kappa", "diff_kappa", "diff_kappa_ci", "lone_cross_n", "lone_same_n", "cross_lone", "same_lone", "diff_lone", "diff_lone_ci")
OUTC = {"acted_on": "acted", "not_acted_on": "rejected", "unclear": "unresolved"}


def rerun(V, F, oc):
    """Questions 1 to 3 with the second labels in place of the first ones where they exist."""
    P = [r for r in rd(os.path.join(DATA, "pairs_read.csv")) if r["ambiguous_seats"] == "0" and "inferred" not in (r["head_how_a"], r["head_how_b"])]
    out, dropped, touched = [], 0, 0
    for r in P:
        r = dict(r); t = False
        for i in "ab":
            u = r["url_" + i]
            if u in V:
                t = True; r["verdict_" + i] = V[u]; r["outcome_" + i] = (r["outcome_" + i] or oc.get(u, "")) if V[u] == "block" else ""
            if u in F and r["verdict_" + i] == "block":
                t = True; r["outcome_" + i] = OUTC[F[u]]
        touched += t
        if "none" in (r["verdict_a"], r["verdict_b"]):
            dropped += 1; continue
        out.append(r)
    d = S.pair_block(out); R = {"pairs": len(P), "pairs_with_a_second_label": touched, "pairs_dropped": dropped, "pairs_result": {k: d[k] for k in KEEP}}
    for f in ("blocks.csv", "blocks_read.csv"):
        B, n = [], 0
        for b in rd(os.path.join(DATA, f)):
            if b["url"] in V and V[b["url"]] != "block":
                n += 1; continue
            if b["url"] in F:
                b["outcome"] = OUTC[F[b["url"]]]
            B.append(b)
        t = S.block_table(B, lambda b: b["family"])
        R[f] = {"removed": n, **{k: {x: t[k][x] for x in ("acted", "resolved", "real", "real_ci") if x in t[k]} for k in ("claude", "gpt", "kimi") if k in t}}
    return R, P


def project(rows, P, V, draws=1000):
    """If the second labeller had read everything: draw a verdict for every text from the error pattern seen in the sample
    (by writer family and first verdict, resampling the sample's PRs each time) and recompute the gap. Adds noise by design."""
    cat = ["approve", "conditional", "block", "none"]; rng = np.random.default_rng(S.SEED)
    grp = collections.defaultdict(list)
    for r in rows:
        grp[r["pr_group"]].append(r)
    gk = sorted(grp); cl = {}; c = np.array([cl.setdefault((r["repo"], r["pr"]), len(cl)) for r in P])
    items = {}
    for r in P:
        for i in "ab":
            items.setdefault((r["repo"], r["pr"], r["head"], r["seat_" + i]), (r["family_" + i], S.V.index(r["verdict_" + i]), r["url_" + i]))
    ik = list(items); ix = {k: j for j, k in enumerate(ik)}; fam = np.array([0 if items[k][0] == "claude" else 1 if items[k][0] == "gpt" else 2 for k in ik]); fv = np.array([items[k][1] for k in ik])
    known = np.array([cat.index(V[items[k][2]]) if items[k][2] in V else -1 for k in ik])
    A = np.array([[ix[(r["repo"], r["pr"], r["head"], r["seat_" + i])] for i in "ab"] for r in P]); cross = np.array([r["type"] == "cross" for r in P]); res = []
    for _ in range(draws):
        T = np.full((3, 3, 4), 0.0)
        for g in rng.integers(0, len(gk), len(gk)):
            for r in grp[gk[g]]:
                T[{"claude": 0, "gpt": 1}.get(r["writer_family"], 2), S.V.index(r["first_verdict"]), cat.index(r["label"])] += 1
        pool = T.sum(0) + 0.1; T = T + pool / pool.sum(-1, keepdims=True); T /= T.sum(-1, keepdims=True)
        v = (T[fam, fv].cumsum(-1) < rng.random(len(ik))[:, None]).sum(-1).clip(0, 3); v = np.where(known >= 0, known, v)
        w = np.bincount(rng.integers(0, len(cl), len(cl)), minlength=len(cl))[c] * ((v[A[:, 0]] < 3) & (v[A[:, 1]] < 3)); d = v[A[:, 0]] != v[A[:, 1]]
        res.append([(w * cross * d).sum() / (w * cross).sum(), (w * ~cross * d).sum() / (w * ~cross).sum()])
    res = np.array(res); g = res[:, 0] - res[:, 1]
    return {"draws": draws, "cross_median": round(float(np.median(res[:, 0])), 4), "same_median": round(float(np.median(res[:, 1])), 4), "gap_median": round(float(np.median(g)), 4), "gap_interval": S.ci(g)}


def analyse(labf, outf):
    L = rd(labf); X = [r for r in L if r["task"] == "verdict"]; F_ = [r for r in L if r["task"] == "followup"]
    one, two = (lambda r: r["first_verdict"]), (lambda r: r["label"]); b1, b2 = (lambda r: r["first_verdict"] == "block"), (lambda r: r["label"] == "block")
    R = {"labels": len(L), "verdict_texts": len(X), "said_none": sum(r["label"] == "none" for r in X), "three_class": {}, "block_or_not": {}}
    for nm, z in [("all", X)] + [(f, [r for r in X if r["writer_family"] == f]) for f in ("claude", "gpt", "kimi")]:
        R["three_class"][nm] = {"sample": agree(z, one, two, False), "weighted": agree(z, one, two, True)}
        R["block_or_not"][nm] = {"sample": agree(z, b1, b2, False), "weighted": agree(z, b1, b2, True)}
    R["three_class_without_none"] = agree([r for r in X if r["label"] != "none"], one, two, True)
    R["confusion_first_second"] = {"%s>%s" % k: v for k, v in sorted(C((one(r), two(r)) for r in X).items())}
    R["second_minus_first_severity"] = stricter(X)
    R["without_split"] = {}
    for nm, z in (("11", [r for r in X if r["split_verdict"] != "split"]), ("19", [r for r in X if not r["split_verdict"]])):
        R["without_split"][nm] = {"three_class": {"sample": agree(z, one, two, False), "weighted": agree(z, one, two, True)}, "block_or_not": {"sample": agree(z, b1, b2, False), "weighted": agree(z, b1, b2, True)}, "strictness": stricter(z)}
    R["split_by_family"] = {f: {s: sum(r["split_verdict"] == s for r in X if r["writer_family"] == f) for s in ("split", "softer")} for f in ("claude", "gpt", "kimi")}
    R["by_confidence"] = {c: [sum(one(r) == two(r) for r in z), len(z)] for c in ("high", "medium", "low") for z in [[r for r in X if r["confidence"] == c]]}
    R["followup"] = {"n": len(F_), "by_proxy": {"%s>%s" % k: v for k, v in sorted(C((r["outcome_if_block"], r["label"]) for r in F_).items())},
                     "match": sum((r["outcome_if_block"] == "acted") == (r["label"] == "acted_on") for r in F_ if r["label"] != "unclear"), "unclear": sum(r["label"] == "unclear" for r in F_)}
    V = {r["url"]: r["label"] for r in X}; F = {r["url"]: r["label"] for r in F_}; oc = {r["url"]: r["outcome_if_block"] for r in X}
    R["substituted"], P = rerun(V, F, oc)
    R["projected"] = project(X, P, V)
    json.dump(R, open(outf, "w"), indent=1, default=lambda o: o.item())
    return R


if __name__ == "__main__":
    a = sys.argv
    if "--join" in a:
        i = a.index("--join"); join(a[i + 1], a[i + 2], a[i + 3] if len(a) > i + 3 else os.path.join(DATA, "second_labels.csv"))
    else:
        f = a[a.index("--labels") + 1] if "--labels" in a else os.path.join(DATA, "second_labels.csv")
        o = a[a.index("--out") + 1] if "--out" in a else os.path.join(DATA, "second_labeller.json")
        if not os.path.exists(f):
            print("no second labels yet")
        else:
            print(json.dumps(analyse(f, o), indent=1, default=lambda x: x.item()))
