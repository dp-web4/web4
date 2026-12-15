#!/usr/bin/env python3
"""Exploratory, post hoc (deviation D9): does the cross-minus-same gap depend on the PR author's model family?
Suggested by a second analyst after the results were known. Writes data/author_family.json.
gap = cross minus same; interaction = gap on Claude-authored PRs minus gap on Kimi-authored PRs."""
import collections, csv, json, os, sys
import numpy as np
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import DATA
from importlib import import_module
S = import_module("05_stats")
C = collections.Counter
PRS = {(p["repo"], p["pr"]): p for p in csv.DictReader(open(os.path.join(DATA, "prs.csv")))}
ok = lambda r: r["ambiguous_seats"] == "0" and "inferred" not in (r["head_how_a"], r["head_how_b"])
P = [r for r in csv.DictReader(open(os.path.join(DATA, "pairs_read.csv"))) if ok(r)]
RP = [r for r in csv.DictReader(open(os.path.join(DATA, "pairs.csv"))) if ok(r)]
dis = lambda r: r["verdict_a"] != r["verdict_b"]
blk = lambda r: (r["verdict_a"] == "block") != (r["verdict_b"] == "block")
lone = lambda r: S.lone_real(r) is not None
caught = lambda r: r["verdict_b"] == "block" and r["outcome_b"] == "acted"
B = 4000


def cells(rows, f, clus=S.prkey, b=B):
    """4 cells (author claude/kimi x cross/same): counts, rates, gaps and interaction with clustered intervals."""
    rows = [r for r in rows if r["author_family"] in ("claude", "kimi")]
    ix = lambda r: (0 if r["author_family"] == "claude" else 4) + (0 if r["type"] == "cross" else 2)
    def v(r):
        z = np.zeros(8); z[ix(r)] = 1; z[ix(r) + 1] = f(r); return z
    if not rows:
        return None
    M = S.cluster_sums(rows, clus, v); T = M.sum(0)
    if min(T[0], T[2], T[4], T[6]) == 0:
        return {"n": [int(x) for x in T[::2]], "hits": [int(x) for x in T[1::2]], "note": "empty cell"}
    def g(Z):
        with np.errstate(all="ignore"):
            r = Z[..., 1::2] / Z[..., ::2]
        c, k = r[..., 0] - r[..., 1], r[..., 2] - r[..., 3]
        return c, k, c - k
    pt = g(T); bs = g(S.boot_weights(len(M), b) @ M)
    q = lambda i: {"v": round(float(pt[i]), 4), "ci": S.ci(bs[i])}
    return {"clusters": len(M), "n": [int(x) for x in T[::2]], "hits": [int(x) for x in T[1::2]], "rates": [round(float(x), 4) for x in T[1::2] / T[::2]],
            "gap_claude": q(0), "gap_kimi": q(1), "interaction": q(2)}


size = lambda r: int(r["size"])
med = np.median([size(r) for r in P])
day = lambda r: PRS[(r["repo"], r["pr"])]["pr_day"]            # opaque label of the day the PR was opened
batch = lambda r: PRS[(r["repo"], r["pr"])]["opened_nov21_22"] == "1"
A = {"cells": {"dis": cells(P, dis), "lone": cells(P, lone), "block": cells(P, blk), "second_after_pass": cells([r for r in P if r["verdict_a"] != "block"], caught)}}
A["author_counts"] = {"%s:%s" % k: v for k, v in sorted(C((r["author_family"], r["type"]) for r in P).items())}
A["prs_per_cell"] = {"%s:%s" % k: len({S.prkey(r) for r in P if (r["author_family"], r["type"]) == k}) for k in (("claude", "cross"), ("claude", "same"), ("kimi", "cross"), ("kimi", "same"))}
A["repo_by_author"] = {"%s:%s:%s" % k: v for k, v in sorted(C((r["author_family"], r["repo"], r["type"]) for r in P if r["author_family"] in ("claude", "kimi")).items())}
A["seat_pairs"] = {"%s:%s" % k: C("+".join(sorted((r["seat_a"], r["seat_b"]))) for r in P if (r["author_family"], r["type"]) == k).most_common(8) for k in (("claude", "same"), ("kimi", "same"), ("claude", "cross"), ("kimi", "cross"))}
A["author_seats_same"] = C(r["author_seat"] for r in P if r["author_family"] == "claude").most_common(8)
COM = {(r["repo"], r["pr"]): r for r in csv.DictReader(open(os.path.join(DATA, "pr_commits.csv")))}
clean = lambda r: r["author_family"] != "kimi" or int(COM[S.prkey(r)]["claude"]) == 0
pairname = lambda r: "+".join(sorted((r["seat_a"], r["seat_b"])))
H = [r for r in P if r["repo"] == "hestia"]
low = lambda r: r["mention"] == "0" and float(r["gap_min"]) <= 60
CUTS = {
    "all": P, "hestia only": H,
    "without Nova": [r for r in P if "nova" not in (r["seat_a"], r["seat_b"])],
    "without McNugget": [r for r in P if "mcnugget-claude" not in (r["seat_a"], r["seat_b"])],
    "without Legion": [r for r in P if "legion-claude" not in (r["seat_a"], r["seat_b"])],
    "without cbp-claude": [r for r in P if "cbp-claude" not in (r["seat_a"], r["seat_b"])],
    "without Hub": [r for r in P if "hub-claude" not in (r["seat_a"], r["seat_b"])],
    "only Claude and GPT reviewers": [r for r in P if "kimi" not in (r["family_a"], r["family_b"])],
    "only Claude-GPT against Claude-Claude": [r for r in P if sorted((r["family_a"], r["family_b"])) in (["claude", "gpt"], ["claude", "claude"])],
    "smaller PRs": [r for r in P if size(r) <= med], "larger PRs": [r for r in P if size(r) > med],
    "code only": [r for r in P if r["docs_only"] == "0"],
    "no draft or held PRs": [r for r in P if r["hold_or_draft"] == "0"],
    "earlier half": [r for r in P if r["later_half"] == "0"], "later half": [r for r in P if r["later_half"] == "1"],
    "second review mentions first": [r for r in P if r["mention"] == "1"], "no mention": [r for r in P if r["mention"] == "0"],
    "gap 60 min or less": [r for r in P if float(r["gap_min"]) <= 60], "gap over 60 min": [r for r in P if float(r["gap_min"]) > 60],
    "least sign of influence": [r for r in P if low(r)],
    "one pair of each type per PR": None,
    "hestia, no draft or held PRs": [r for r in H if r["hold_or_draft"] == "0"],
    "hestia, without cbp-claude": [r for r in H if "cbp-claude" not in (r["seat_a"], r["seat_b"])],
    "hestia, without Nova": [r for r in H if "nova" not in (r["seat_a"], r["seat_b"])],
    "hestia, same period as Kimi pairs": None,
    "without the cbp-claude+mcnugget-claude pair": [r for r in P if pairname(r) != "cbp-claude+mcnugget-claude"],
    "Kimi PRs without commits by Claude": [r for r in P if clean(r)],
    "without PRs opened 21-22 November": [r for r in P if not batch(r)],
    "only Kimi PRs opened 21-22 November": [r for r in P if r["author_family"] != "kimi" or batch(r)],
    "without PRs by sprout-claude": [r for r in P if r["author_seat"] != "sprout-claude"],
}
seen, one = set(), []
for r in sorted(P, key=lambda r: (r["repo"], r["pr"], r["url_a"], r["url_b"])):
    k = (S.prkey(r), r["type"])
    if k not in seen:
        seen.add(k); one.append(r)
CUTS["one pair of each type per PR"] = one
CUTS["hestia, same period as Kimi pairs"] = [r for r in H if r["in_kimi_period"] == "1"]
A["cuts"] = {k: {m: cells(v, f) for m, f in (("dis", dis), ("lone", lone))} for k, v in CUTS.items()}
seats = sorted({r["seat_a"] for r in P} | {r["seat_b"] for r in P})
A["leave_one_seat_out"] = {s: {m: cells([r for r in P if s not in (r["seat_a"], r["seat_b"])], f) for m, f in (("dis", dis), ("lone", lone))} for s in seats}
A["cluster_by_pr_day"] = {m: cells(P, f, clus=lambda r: (r["repo"], day(r))) for m, f in (("dis", dis), ("lone", lone))}
A["cluster_by_pr_day_hestia"] = {m: cells(H, f, clus=lambda r: (r["repo"], day(r))) for m, f in (("dis", dis), ("lone", lone))}
A["rule_labels"] = {m: cells(RP, f) for m, f in (("dis", dis), ("lone", lone))}
A["rule_labels_hestia"] = {m: cells([r for r in RP if r["repo"] == "hestia"], f) for m, f in (("dis", dis), ("lone", lone))}
A["rule_labels_without_cbp"] = {m: cells([r for r in RP if "cbp-claude" not in (r["seat_a"], r["seat_b"])], f) for m, f in (("dis", dis), ("lone", lone))}
pas = lambda L: [r for r in L if r["verdict_a"] != "block"]
A["second_hestia"] = cells(pas(H), caught)
# ---- verdict mix and agreement in each cell: is it disagreement, or just a different base rate of blocking?
A["cell_detail"] = {}
for nm, L in (("all", P), ("hestia", H)):
    for af in ("claude", "kimi"):
        for t in ("cross", "same"):
            z = [r for r in L if r["author_family"] == af and r["type"] == t]
            if not z:
                continue
            c = C(r["verdict_" + i] for r in z for i in "ab"); n = sum(c.values()); d = np.mean([dis(r) for r in z])
            pe = sum((v / n) ** 2 for v in c.values())
            A["cell_detail"]["%s %s %s" % (nm, af, t)] = {"pairs": len(z), "block": round(c["block"] / n, 4), "conditional": round(c["conditional"] / n, 4), "kappa": round(float(((1 - d) - pe) / (1 - pe)), 4),
                                                              "median_size": float(np.median([size(r) for r in z])), "held": round(float(np.mean([r["hold_or_draft"] == "1" for r in z])), 4), "gap_median_min": float(np.median([float(r["gap_min"]) for r in z]))}


# ---- where does the swing come from? each kind of pair, Claude-authored minus Kimi-authored
def swing(rows, t, f, key=None, b=B):
    rows = [r for r in rows if r["author_family"] in ("claude", "kimi") and r["type"] == t]
    ks = sorted({key(r) for r in rows}) if key else [0]; ix = {k: i for i, k in enumerate(ks)}
    def v(r):
        z = np.zeros((len(ks), 4)); j = 0 if r["author_family"] == "claude" else 2; i = ix[key(r)] if key else 0
        z[i, j] = 1; z[i, j + 1] = f(r); return z.ravel()
    M = S.cluster_sums(rows, S.prkey, v)
    def g(Z):
        Z = Z.reshape(Z.shape[:-1] + (len(ks), 4)); a, x, c, y = (Z[..., i] for i in range(4)); both = (a > 0) & (c > 0)
        w = np.where(both, a * c / np.maximum(a + c, 1), 0); d = np.where(both, x / np.maximum(a, 1e-9) - y / np.maximum(c, 1e-9), 0)
        with np.errstate(all="ignore"):
            return (w * d).sum(-1) / w.sum(-1)
    T = M.sum(0).reshape(len(ks), 4); use = [k for k, r in zip(ks, T) if r[0] and r[2]]
    return {"v": round(float(g(M.sum(0))), 4), "ci": S.ci(g(S.boot_weights(len(M), b) @ M)), "n_claude": int(sum(T[ix[k], 0] for k in use) if key else T[0, 0]), "n_kimi": int(sum(T[ix[k], 2] for k in use) if key else T[0, 2]), "strata": len(use)}


A["swing"] = {t: {m: swing(P, t, f) for m, f in (("dis", dis), ("lone", lone))} for t in ("cross", "same")}
A["swing_same_seat_pair"] = {t: {m: swing(P, t, f, pairname) for m, f in (("dis", dis), ("lone", lone))} for t in ("cross", "same")}
NB = [r for r in P if not batch(r)]
A["swing_same_seat_pair_no_batch"] = {t: {m: swing(NB, t, f, pairname) for m, f in (("dis", dis), ("lone", lone))} for t in ("cross", "same")}
A["second_no_batch"] = cells([r for r in NB if r["verdict_a"] != "block"], caught)
A["swing_hestia"] = {t: {m: swing(H, t, f) for m, f in (("dis", dis), ("lone", lone))} for t in ("cross", "same")}
A["seat_pair_rates"] = {n: {a: [sum(dis(r) for r in z), len(z)] for a in ("claude", "kimi") for z in [[r for r in P if pairname(r) == n and r["author_family"] == a]]}
                        for n in ("cbp-claude+mcnugget-claude", "cbp-claude+legion-claude", "legion-claude+mcnugget-claude", "mcnugget-claude+nova", "legion-claude+nova", "cbp-claude+nova")}
# ---- who catches what: if reviewers share blind spots with the author, GPT should catch more on Claude-authored PRs
A["who_catches"] = {}
for af, pool, lab in (("claude", P, ""), ("kimi", P, ""), ("claude", NB, " no batch"), ("kimi", NB, " no batch")):
    z = [r for r in pool if r["author_family"] == af and sorted((r["family_a"], r["family_b"])) == ["claude", "gpt"]]
    side = C(r["family_" + S.lone_real(r)] for r in z if S.lone_real(r))
    A["who_catches"][af + lab] = {"pairs": len(z), "gpt_alone": side["gpt"], "claude_alone": side["claude"], "claude_blocks": sum(r["verdict_" + i] == "block" for r in z for i in "ab" if r["family_" + i] == "claude"),
                            "gpt_blocks": sum(r["verdict_" + i] == "block" for r in z for i in "ab" if r["family_" + i] == "gpt")}
W = [dict(r) for r in P if sorted((r["family_a"], r["family_b"])) == ["claude", "gpt"]]
A["gpt_alone_diff"] = swing(W, "cross", lambda r: S.lone_real(r) is not None and r["family_" + S.lone_real(r)] == "gpt")
# ---- are Kimi's branches purely Kimi's code?
kp = sorted({S.prkey(r) for r in P if r["author_family"] == "kimi"})
A["kimi_prs"] = {"prs": len(kp), "with_claude_commits": sum(int(COM[k]["claude"]) > 0 for k in kp), "created_2026_11_21_or_22": sum(PRS[k]["opened_nov21_22"] == "1" for k in kp), "distinct_days": len({PRS[k]["pr_day"] for k in kp})}
cp = sorted({S.prkey(r) for r in P if r["author_family"] == "claude"})
A["claude_prs"] = {"prs": len(cp), "distinct_days": len({PRS[k]["pr_day"] for k in cp})}
A["author_how"] = {"%s:%s" % k: v for k, v in C((PRS[k]["author_family"], PRS[k]["author_how"]) for k in kp + cp).items()}
# ---- block rates by reviewer family and author family; rule-based verdicts, one (first) per seat, PR and commit
IT = [r for r in csv.DictReader(open(os.path.join(DATA, "items.csv"))) if r["role"] == "reviewer" and r["verdict"] != "none" and r["family"] in ("claude", "gpt")]
fst = {}
for r in sorted(IT, key=lambda r: int(r["seq"])):
    a = PRS[(r["repo"], r["pr"])]["author_family"]
    if a in ("claude", "kimi"):
        fst.setdefault((r["repo"], r["pr"], r["head"], r["seat"]), dict(r, af=a))
BR = list(fst.values()); inset = {S.prkey(r) for r in P}


def blockdid(rows, b=B):
    """Block rate on Claude-authored minus Kimi-authored PRs, for Claude reviewers, GPT reviewers, and the difference."""
    def v(r):
        z = np.zeros(8); i = (0 if r["family"] == "claude" else 4) + (0 if r["af"] == "claude" else 2)
        z[i] = 1; z[i + 1] = r["verdict"] == "block"; return z
    M = S.cluster_sums(rows, S.prkey, v); T = M.sum(0)
    def g(Z):
        with np.errstate(all="ignore"):
            q = Z[..., 1::2] / Z[..., ::2]
        return q[..., 0] - q[..., 1], q[..., 2] - q[..., 3], (q[..., 0] - q[..., 1]) - (q[..., 2] - q[..., 3])
    pt = g(T); bs = g(S.boot_weights(len(M), b) @ M)
    return {"n": [int(x) for x in T[::2]], "blocks": [int(x) for x in T[1::2]], "rates": [round(float(x), 4) for x in T[1::2] / T[::2]],
            **{k: {"v": round(float(pt[i]), 4), "ci": S.ci(bs[i])} for i, k in enumerate(("claude_reviewers", "gpt_reviewers", "difference"))}}


hb = [r for r in BR if r["repo"] == "hestia"]
A["block_rates"] = {"all": blockdid(BR), "hestia": blockdid(hb), "hestia_outside_set": blockdid([r for r in hb if S.prkey(r) not in inset]), "hestia_in_set": blockdid([r for r in hb if S.prkey(r) in inset]),
                    "hestia_without_batch": blockdid([r for r in hb if not batch(r)]),
                    "hestia_outside_set_without_batch": blockdid([r for r in hb if S.prkey(r) not in inset and not batch(r)])}
# ---- how many ways had the cross-minus-same gap been cut before this one was noticed?
RR = json.load(open(os.path.join(DATA, "results.json"))); EE = json.load(open(os.path.join(DATA, "explore.json")))
A["cuts_before"] = {"first_analyst": 3 + len(RR["sensitivity"]) + len(RR["leave_one_seat_out"]) + 1 + 2 + len(EE["low"]["leave_one_seat_out"]) + 1 + len(EE["grid"]) + len(EE["rule"]["leave_one_seat_out"]) + 1, "second_analyst": 13}
A["cuts_before"]["total"] = sum(A["cuts_before"].values())
T = [d["dis"]["interaction"] for k, d in A["cuts"].items() if k != "all" and d["dis"] and "interaction" in d["dis"]]
A["cut_tally"] = {"n": len(T), "positive": sum(t["v"] > 0 for t in T), "excludes_zero": sum(t["ci"][0] > 0 for t in T), "min": min(t["v"] for t in T), "max": max(t["v"] for t in T)}
A["cuts_in_this_section"] = len(CUTS) + len(seats) + 5


# ---- one model with everything at once: seats, repository, size, held, period, plus cross x author
def logit(rows, f, b=1000, lam=1.0):
    rows = [r for r in rows if r["author_family"] in ("claude", "kimi")]
    st = sorted({r["seat_a"] for r in rows} | {r["seat_b"] for r in rows}); rp = sorted({r["repo"] for r in rows})[1:]
    X = np.array([[1, r["type"] == "cross", r["author_family"] == "kimi", (r["type"] == "cross") * (r["author_family"] == "kimi"), np.log1p(size(r)) - np.log1p(med), r["hold_or_draft"] == "1", r["later_half"] == "1"]
                  + [r["repo"] == q for q in rp] + [(r["seat_a"] == s) + (r["seat_b"] == s) for s in st] for r in rows], float)
    y = np.array([f(r) for r in rows], float); cl = {}
    c = np.array([cl.setdefault(S.prkey(r), len(cl)) for r in rows])
    Q = np.eye(X.shape[1]) * lam; Q[[0, 1, 2, 3], [0, 1, 2, 3]] = 1e-6
    def fit(w):
        be = np.zeros(X.shape[1])
        for _ in range(60):
            mu = 1 / (1 + np.exp(-np.clip(X @ be, -30, 30)))
            H_ = (X * (w * mu * (1 - mu))[:, None]).T @ X + Q
            st_ = np.linalg.solve(H_, X.T @ (w * (y - mu)) - Q @ be); be = be + st_
            if np.abs(st_).max() < 1e-7:
                break
        return be[3]
    e = fit(np.ones(len(rows))); bs = [fit(w[c]) for w in S.boot_weights(len(cl), b)]
    return {"n": len(rows), "odds_ratio_kimi_vs_claude": round(float(np.exp(e)), 3), "ci": [round(float(np.exp(x)), 3) for x in S.ci(bs)]}


A["model"] = {"dis": logit(P, dis), "lone": logit(P, lone), "dis_hestia": logit(H, dis), "lone_hestia": logit(H, lone)}


# ---- permutation: shuffle the author family between PRs, keeping each PR's pairs together
def perm(rows, f, n=10000):
    rows = [r for r in rows if r["author_family"] in ("claude", "kimi")]
    ks = sorted({S.prkey(r) for r in rows}); ix = {k: i for i, k in enumerate(ks)}
    M = np.zeros((len(ks), 4)); kim = np.zeros(len(ks), bool)
    for r in rows:
        j = 0 if r["type"] == "cross" else 2
        M[ix[S.prkey(r)], j] += 1; M[ix[S.prkey(r)], j + 1] += f(r); kim[ix[S.prkey(r)]] = r["author_family"] == "kimi"
    def g(k):
        a, b = M[~k].sum(0), M[k].sum(0)
        return (a[1] / a[0] - a[3] / a[2]) - (b[1] / b[0] - b[3] / b[2])
    o = g(kim); rng = np.random.default_rng(S.SEED); hit = sum(abs(g(rng.permutation(kim))) >= abs(o) - 1e-12 for _ in range(n))
    return {"observed": round(float(o), 4), "p": round((hit + 1) / (n + 1), 5), "permutations": n}


A["permutation"] = {"dis": perm(P, dis), "lone": perm(P, lone), "dis_hestia": perm(H, dis), "lone_hestia": perm(H, lone)}
json.dump(A, open(os.path.join(DATA, "author_family.json"), "w"), indent=1, default=lambda o: o.item())
if "--show" in sys.argv:
    f = lambda d: "n/a" if not d else str(d) if "note" in d else "n%s hit%s gapC %.1f %s gapK %.1f %s INT %.1f %s" % (d["n"], d["hits"], 100 * d["gap_claude"]["v"], d["gap_claude"]["ci"], 100 * d["gap_kimi"]["v"], d["gap_kimi"]["ci"], 100 * d["interaction"]["v"], d["interaction"]["ci"])
    for k, d in A["cells"].items(): print("CELL", k, f(d))
    for k, d in A["cuts"].items(): print("CUT", k, "\n   dis ", f(d["dis"]), "\n   lone", f(d["lone"]))
    for k, d in A["leave_one_seat_out"].items(): print("LOSO", k, "| dis", f(d["dis"])[-40:], "| lone", f(d["lone"])[-40:])
    for k in ("cluster_by_pr_day", "cluster_by_pr_day_hestia", "rule_labels", "rule_labels_hestia", "rule_labels_without_cbp"): print(k, "\n   dis ", f(A[k]["dis"]), "\n   lone", f(A[k]["lone"]))
    print("second hestia", f(A["second_hestia"]))
    for k in ("author_counts", "prs_per_cell", "repo_by_author", "seat_pairs", "author_seats_same", "cell_detail", "model", "permutation", "swing", "swing_same_seat_pair", "swing_hestia", "seat_pair_rates", "who_catches", "gpt_alone_diff", "kimi_prs", "claude_prs", "author_how", "cuts_before", "cuts_in_this_section", "block_rates", "swing_same_seat_pair_no_batch", "second_no_batch", "cut_tally"): print(k, json.dumps(A[k]))
