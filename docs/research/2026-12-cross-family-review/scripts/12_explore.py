#!/usr/bin/env python3
"""Exploratory checks, run after the planned results were seen -> data/explore.json. Labelled as exploratory in the paper."""
import collections, csv, json, os, sys
import numpy as np
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import DATA
from importlib import import_module
S = import_module("05_stats")
C = collections.Counter
P = [r for r in csv.DictReader(open(os.path.join(DATA, "pairs_read.csv"))) if r["ambiguous_seats"] == "0" and "inferred" not in (r["head_how_a"], r["head_how_b"])]
low = [r for r in P if r["mention"] == "0" and float(r["gap_min"]) <= 60]
E = {}
KEEP = ("prs", "n_cross", "n_same", "dis_cross_n", "dis_same_n", "cross_dis", "same_dis", "diff_dis", "diff_dis_ci", "cross_dis_ci", "same_dis_ci", "diff_blockdis", "diff_blockdis_ci", "cross_blockdis", "same_blockdis", "diff_lone", "diff_lone_ci", "cross_lone", "same_lone", "diff_kappa", "diff_kappa_ci")
sm = lambda rows: {k: v for k, v in S.pair_block(rows).items() if k in KEEP}


def strat(rows, keyf, f, b=4000):
    """Difference (cross minus same) averaged over strata, each weighted by n_cross*n_same/(n_cross+n_same); PR-clustered bootstrap."""
    ks = sorted({keyf(r) for r in rows}); ix = {k: i for i, k in enumerate(ks)}
    def v(r):
        z = np.zeros((len(ks), 4)); i = ix[keyf(r)]; j = 0 if r["type"] == "cross" else 2
        z[i, j] = 1; z[i, j + 1] = f(r); return z.ravel()
    M = S.cluster_sums(rows, S.prkey, v)
    def g(Z):
        Z = Z.reshape(Z.shape[:-1] + (len(ks), 4)); nc, dc, ns, ds = (Z[..., i] for i in range(4))
        w = np.where((nc > 0) & (ns > 0), nc * ns / np.maximum(nc + ns, 1), 0)
        d = np.where((nc > 0) & (ns > 0), dc / np.maximum(nc, 1e-9) - ds / np.maximum(ns, 1e-9), 0)
        return (w * d).sum(-1) / np.maximum(w.sum(-1), 1e-9)
    return {"v": round(float(g(M.sum(0))), 4), "ci": S.ci(g(S.boot_weights(len(M), b) @ M)), "n": len(rows)}


dis = lambda r: r["verdict_a"] != r["verdict_b"]
blk = lambda r: (r["verdict_a"] == "block") != (r["verdict_b"] == "block")
lone = lambda r: S.lone_real(r) is not None
E["repo_stratified"] = {"dis": strat(P, lambda r: r["repo"], dis), "block": strat(P, lambda r: r["repo"], blk), "lone": strat(P, lambda r: r["repo"], lone)}
E["repo_type_counts"] = {"%s:%s" % k: v for k, v in sorted(C((r["repo"], r["type"]) for r in P).items())}
# ---- the least-influence subset
E["low"] = {"all": sm(low), "repo_counts": {"%s:%s" % k: v for k, v in sorted(C((r["repo"], r["type"]) for r in low).items())},
            "seat_pairs": C(r["type"] + ":" + "+".join(sorted((r["seat_a"], r["seat_b"]))) for r in low).most_common(25),
            "repo_stratified_dis": strat(low, lambda r: r["repo"], dis), "repo_stratified_block": strat(low, lambda r: r["repo"], blk),
            "hestia": sm([r for r in low if r["repo"] == "hestia"]), "SAGE": sm([r for r in low if r["repo"] == "SAGE"])}
E["low"]["verdicts_in_cross"] = {f: C(r["verdict_" + i] for r in low if r["type"] == "cross" for i in "ab" if r["family_" + i] == f) for f in ("claude", "gpt")}
E["low"]["verdicts_in_same"] = {f: C(r["verdict_" + i] for r in low if r["type"] == "same" for i in "ab" if r["family_" + i] == f) for f in ("claude", "gpt")}
E["low"]["verdict_pairs_cross"] = C("/".join(sorted((r["verdict_a"], r["verdict_b"]))) for r in low if r["type"] == "cross")
E["low"]["verdict_pairs_same"] = C("/".join(sorted((r["verdict_a"], r["verdict_b"]))) for r in low if r["type"] == "same")
E["low"]["leave_one_seat_out"] = {s: sm([r for r in low if s not in (r["seat_a"], r["seat_b"])]) for s in sorted({r["seat_a"] for r in low} | {r["seat_b"] for r in low})}
E["low"]["seat_expected"] = S.seat_expected(low)
E["not_low"] = sm([r for r in P if not (r["mention"] == "0" and float(r["gap_min"]) <= 60)])
E["grid"] = {"%s, gap %s" % (m, g): sm([r for r in P if r["mention"] == k and (float(r["gap_min"]) <= 60) == (g == "60 min or less")]) for k, m in (("0", "no mention"), ("1", "mention")) for g in ("60 min or less", "over 60 min")}
# ---- does a second reviewer catch what the first passed?
passed = [r for r in P if r["verdict_a"] != "block"]
def sec(r, typ):
    z = np.zeros(6); j = 0 if r["type"] == "cross" else 3
    z[j] = 1; z[j + 1] = r["verdict_b"] == "block"; z[j + 2] = r["verdict_b"] == "block" and r["outcome_b"] == "acted"; return z
def second(rows):
    M = S.cluster_sums(rows, S.prkey, lambda r: sec(r, None)); T = M.sum(0); B = S.boot_weights(len(M)) @ M
    f = lambda Z: {"cross": Z[..., 2] / Z[..., 0], "same": Z[..., 5] / Z[..., 3], "diff": Z[..., 2] / Z[..., 0] - Z[..., 5] / Z[..., 3]}
    with np.errstate(all="ignore"):
        bs = f(B)
        return {"n_cross": int(T[0]), "n_same": int(T[3]), "caught_cross": int(T[2]), "caught_same": int(T[5]), **{k: {"v": round(float(v), 4), "ci": S.ci(bs[k])} for k, v in f(T).items()}}
E["second_after_pass"] = {"all": second(passed), "repo_hestia": second([r for r in passed if r["repo"] == "hestia"]), "repo_SAGE": second([r for r in passed if r["repo"] == "SAGE"]),
                          "without_nova": second([r for r in passed if "nova" not in (r["seat_a"], r["seat_b"])])}
E["second_after_pass_direction"] = {}
for a in ("claude", "gpt"):
    for b in ("claude", "gpt"):
        z = [r for r in passed if r["family_a"] == a and r["family_b"] == b]
        E["second_after_pass_direction"][a + " then " + b] = {"n": len(z), "caught": sum(r["verdict_b"] == "block" and r["outcome_b"] == "acted" for r in z)}
# ---- verdict mix of each seat inside the comparison set (distinct seat-head verdicts, read)
ver = {}
for r in P:
    for i in "ab":
        ver[(r["repo"], r["pr"], r["head"], r["seat_" + i])] = (r["family_" + i], r["verdict_" + i])
E["read_verdicts_by_family"] = {f: C(v for g, v in ver.values() if g == f) for f in ("claude", "gpt", "kimi")}
E["read_verdicts_by_seat"] = {s: C(v for k, (g, v) in ver.items() if k[3] == s) for s in sorted({k[3] for k in ver})}
E["seat_first_share"] = {s: {"pairs": sum(s in (r["seat_a"], r["seat_b"]) for r in P), "first": sum(r["seat_a"] == s for r in P)} for s in ("nova", "mcnugget-claude", "cbp-claude", "legion-claude", "codex", "hub-claude")}
# ---- both reviewed at one head: union coverage of acted-on blocks, by finder family (cross pairs only)
E["cross_acted_heads"] = {}
X = [r for r in P if {r["family_a"], r["family_b"]} == {"claude", "gpt"}]
hit = {"both": 0, "claude_only": 0, "gpt_only": 0}
for r in X:
    z = {r["family_" + i]: r["verdict_" + i] == "block" and r["outcome_" + i] == "acted" for i in "ab"}
    if z["claude"] and z["gpt"]: hit["both"] += 1
    elif z["claude"]: hit["claude_only"] += 1
    elif z["gpt"]: hit["gpt_only"] += 1
E["cross_acted_heads"] = {"pairs": len(X), **hit}
# ---- planned (rule-based) labels: the same robustness checks as the main result
RP = [r for r in csv.DictReader(open(os.path.join(DATA, "pairs.csv"))) if r["ambiguous_seats"] == "0" and "inferred" not in (r["head_how_a"], r["head_how_b"])]
E["rule"] = {"all": sm(RP), "repo_stratified_dis": strat(RP, lambda r: r["repo"], dis), "seat_expected": S.seat_expected(RP),
             "leave_one_seat_out": {s: sm([r for r in RP if s not in (r["seat_a"], r["seat_b"])]) for s in sorted({r["seat_a"] for r in RP} | {r["seat_b"] for r in RP})}}
# ---- placebo for the outcome proxy: how often does an approval also look "acted on"?
F = list(csv.DictReader(open(os.path.join(DATA, "followup_read.csv"))))
E["placebo"] = {v: {"n": sum(r["verdict"] == v for r in F), "changed": sum(r["verdict"] == v and r["changed"] == "1" for r in F), "changed_and_ack": sum(r["verdict"] == v and r["changed_and_ack"] == "1" for r in F)} for v in ("approve", "conditional", "block")}
# ---- authoring against reviewing, by seat
PR = list(csv.DictReader(open(os.path.join(DATA, "prs.csv")))); IT = list(csv.DictReader(open(os.path.join(DATA, "items.csv"))))
rev = collections.defaultdict(set)
for r in IT:
    if r["role"] == "reviewer" and r["verdict"] != "none":
        rev[r["seat"]].add((r["repo"], r["pr"]))
au = C(p["author_seat"] for p in PR)
E["authored_reviewed"] = {s: {"authored": au.get(s, 0), "reviewed": len(rev[s])} for s in ("nova", "codex", "gpt", "kimi-unplaced", "mcnugget-claude", "cbp-claude", "legion-claude", "hub-claude", "sprout-claude", "nomad-claude", "pub-claude", "thor-claude", "cbp-pm")}
# ---- model names in commit trailers: how many versions sit behind one family or one seat
ML = list(csv.DictReader(open(os.path.join(DATA, "seat_models_by_month.csv"))))
E["claude_models"] = C(); vers = collections.defaultdict(set)
for r in ML:
    if r["model_in_trailer"].lower().startswith("claude"):
        E["claude_models"][r["model_in_trailer"]] += int(r["commits"])
        if r["pr_month"] >= "2026-10":
            vers[r["branch_prefix"]].add(r["model_in_trailer"])
E["claude_models_since_oct_by_branch"] = {k: sorted(v) for k, v in sorted(vers.items())}
E["by_month"] = {"%s:%s" % k: v for k, v in sorted(C((r["time_b"][:7], r["type"]) for r in P).items())}
json.dump(E, open(os.path.join(DATA, "explore.json"), "w"), indent=1, default=lambda o: o.item())
for k, v in E.items():
    print(k, json.dumps(v, default=lambda o: o.item()))
