#!/usr/bin/env python3
"""data/pairs.csv, blocks.csv, items.csv -> data/results.json (every number used in the paper).
Intervals: percentile bootstrap over whole PRs, B=4000, seed 20261215."""
import collections, csv, json, os, sys
import numpy as np
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import DATA

SEED, B = 20261215, 4000
V = ["approve", "conditional", "block"]
OUT = ["acted", "changed_unlinked", "rejected", "merged_unchanged", "unresolved"]


def rd(n):
    return list(csv.DictReader(open(os.path.join(DATA, n))))


def ci(x):
    x = np.asarray(x, float)
    x = x[np.isfinite(x)]
    if len(x) < 50:
        return [None, None]
    return [round(float(np.percentile(x, 2.5)), 4), round(float(np.percentile(x, 97.5)), 4)]


def boot_weights(n, b=B, seed=SEED):
    rng = np.random.default_rng(seed)
    return rng.multinomial(n, np.ones(n) / n, size=b).astype(float)


def cluster_sums(rows, keyf, feats):
    """feats: function row -> vector. Returns matrix clusters x k."""
    idx, out = {}, []
    for r in rows:
        k = keyf(r)
        if k not in idx:
            idx[k] = len(out)
            out.append(np.zeros(len(feats(r))))
        out[idx[k]] += feats(r)
    return np.array(out) if out else np.zeros((0, 1))


prkey = lambda r: (r["repo"], r["pr"])


def verdicts(r, opt):
    a, b = (r["last_a"], r["last_b"]) if opt.get("last") else (r["verdict_a"], r["verdict_b"])
    if opt.get("ci_cond"):
        a = "conditional" if a == "approve" and r["ci_a"] == "1" else a
        b = "conditional" if b == "approve" and r["ci_b"] == "1" else b
    return a, b


def pair_vec(r, opt):
    a, b = verdicts(r, opt)
    s = 0 if r["type"] == "cross" else 9
    v = np.zeros(18)
    v[s] = 1                                             # pairs
    v[s + 1] = a != b                                    # 3-way disagreement
    v[s + 2] = (a == "block") != (b == "block")          # block / not-block disagreement
    v[s + 3] = {a, b} == {"approve", "block"}            # clash
    v[s + 4 + V.index(a)] += 1
    v[s + 4 + V.index(b)] += 1
    v[s + 7] = lone_real(r) is not None
    v[s + 8] = lone_any(r)
    return v


def lone_any(r):
    return (r["verdict_a"] == "block") != (r["verdict_b"] == "block")


def lone_real(r):
    """index of the seat that alone blocked with an outcome of 'acted', else None"""
    if not lone_any(r):
        return None
    i = "a" if r["verdict_a"] == "block" else "b"
    return i if r["outcome_" + i] == "acted" else None


def kappa(n, d, counts):
    p = counts / counts.sum(axis=-1, keepdims=True)
    pe = (p ** 2).sum(axis=-1)
    return ((1 - d / n) - pe) / (1 - pe)


def summarize(S):
    """S: (..., 18) summed vectors -> dict of arrays"""
    with np.errstate(all="ignore"):
        o = {}
        for t, s in (("cross", 0), ("same", 9)):
            n = S[..., s]
            o[t + "_dis"] = S[..., s + 1] / n
            o[t + "_blockdis"] = S[..., s + 2] / n
            o[t + "_clash"] = S[..., s + 3] / n
            o[t + "_kappa"] = kappa(n, S[..., s + 1], S[..., s + 4:s + 7])
            c = S[..., s + 4:s + 7]
            o[t + "_kappa_block"] = kappa(n, S[..., s + 2], np.stack([c[..., 2], c[..., 0] + c[..., 1]], -1))
            o[t + "_lone"] = S[..., s + 7] / n
            o[t + "_blockrate"] = c[..., 2] / c.sum(-1)
        for k in ("dis", "blockdis", "clash", "kappa", "kappa_block", "lone"):
            o["diff_" + k] = o["cross_" + k] - o["same_" + k]
        o["lone_cross_share"] = S[..., 7] / (S[..., 7] + S[..., 16])
        o["pair_cross_share"] = S[..., 0] / (S[..., 0] + S[..., 9])
        o["diff_share"] = o["lone_cross_share"] - o["pair_cross_share"]
        o["ratio_lone"] = o["cross_lone"] / o["same_lone"]
    return o


def pair_block(rows, opt=None, full=True):
    opt = opt or {}
    M = cluster_sums(rows, prkey, lambda r: pair_vec(r, opt))
    if len(M) < 5:
        return {"n_cross": sum(r["type"] == "cross" for r in rows), "n_same": sum(r["type"] == "same" for r in rows), "prs": len(M)}
    T = M.sum(0)
    pt = summarize(T)
    bs = summarize(boot_weights(len(M)) @ M)
    res = {"prs": len(M), "heads": len({(r["repo"], r["pr"], r["head"]) for r in rows}),
           "n_cross": int(T[0]), "n_same": int(T[9]), "dis_cross_n": int(T[1]), "dis_same_n": int(T[10]),
           "blockdis_cross_n": int(T[2]), "blockdis_same_n": int(T[11]),
           "clash_cross_n": int(T[3]), "clash_same_n": int(T[12]), "lone_cross_n": int(T[7]), "lone_same_n": int(T[16])}
    for k, v in pt.items():
        if not full and not (k.startswith("diff") or k.endswith("_dis") or k.endswith("_lone")):
            continue
        res[k] = None if not np.isfinite(v) else round(float(v), 4)
        res[k + "_ci"] = ci(bs[k])
    for t, s in (("cross", 0), ("same", 9)):
        for nm, j in (("dis", 1), ("lone", 7)):
            n, p = T[s], T[s + j] / T[s] if T[s] else float("nan")
            var = float(np.nanvar(bs[t + "_" + nm]))
            res["neff_%s_%s" % (t, nm)] = round(float(p * (1 - p) / var), 0) if var > 0 else None
    return res


def seat_expected(rows, b=1000):
    """Observed disagreement vs that expected if each seat kept its own verdict rates and judged independently."""
    seats = sorted({r["seat_a"] for r in rows} | {r["seat_b"] for r in rows})
    ix = {s: i for i, s in enumerate(seats)}
    cl = {}
    for r in rows:
        cl.setdefault(prkey(r), len(cl))
    c = np.array([cl[prkey(r)] for r in rows])
    a = np.array([ix[r["seat_a"]] for r in rows]); bb = np.array([ix[r["seat_b"]] for r in rows])
    va = np.array([V.index(r["verdict_a"]) for r in rows]); vb = np.array([V.index(r["verdict_b"]) for r in rows])
    cross = np.array([r["type"] == "cross" for r in rows])
    # marginals from distinct (seat, head) verdicts inside the pair set
    ver = {}
    for r in rows:
        ver[(prkey(r), r["head"], r["seat_a"])] = V.index(r["verdict_a"])
        ver[(prkey(r), r["head"], r["seat_b"])] = V.index(r["verdict_b"])
    vs = np.array([ix[k[2]] for k in ver]); vv = np.array(list(ver.values())); vc = np.array([cl[k[0]] for k in ver])

    def run(w):
        Q = np.zeros((len(seats), 3))
        np.add.at(Q, (vs, vv), w[vc])
        Q = Q / np.maximum(Q.sum(1, keepdims=True), 1e-9)
        e = 1 - (Q[a] * Q[bb]).sum(1)
        o = (va != vb).astype(float)
        W = w[c]
        out = []
        for m in (cross, ~cross):
            ww = W * m
            O, E = (ww * o).sum() / ww.sum(), (ww * e).sum() / ww.sum()
            out += [O, E, 1 - O / E]
        return out + [out[2] - out[5]]
    pt = run(np.ones(len(cl)))
    W = boot_weights(len(cl), b)
    with np.errstate(all="ignore"):
        bs = np.array([run(w) for w in W])
    names = ["cross_observed", "cross_expected", "cross_seat_kappa", "same_observed", "same_expected", "same_seat_kappa", "diff_seat_kappa"]
    return {n: {"v": round(float(x), 4), "ci": ci(bs[:, i])} for i, (n, x) in enumerate(zip(names, pt))}


def logit(rows, yf, b=500, lam=1.0):
    """Ridge logistic: outcome ~ cross + one term per seat (value = number of that seat in the pair)."""
    seats = sorted({r["seat_a"] for r in rows} | {r["seat_b"] for r in rows})
    ix = {s: i + 2 for i, s in enumerate(seats)}
    X = np.zeros((len(rows), len(seats) + 2)); X[:, 0] = 1
    cl = {}
    for i, r in enumerate(rows):
        X[i, 1] = r["type"] == "cross"; X[i, ix[r["seat_a"]]] += 1; X[i, ix[r["seat_b"]]] += 1
        cl.setdefault(prkey(r), len(cl))
    c = np.array([cl[prkey(r)] for r in rows]); y = np.array([float(yf(r)) for r in rows])
    P = np.eye(X.shape[1]) * lam; P[0, 0] = P[1, 1] = 1e-6

    def fit(w):
        be = np.zeros(X.shape[1])
        for _ in range(40):
            mu = 1 / (1 + np.exp(-np.clip(X @ be, -30, 30)))
            g = X.T @ (w * (y - mu)) - P @ be
            H = (X * (w * mu * (1 - mu))[:, None]).T @ X + P
            st = np.linalg.solve(H, g)
            be = be + st
            if np.abs(st).max() < 1e-7:
                break
        return be
    be = fit(np.ones(len(rows)))
    bs = [fit(w[c])[1] for w in boot_weights(len(cl), b)]
    return {"log_odds_cross": round(float(be[1]), 4), "odds_ratio": round(float(np.exp(be[1])), 3), "or_ci": [round(float(np.exp(q)), 3) for q in ci(bs)],
            "n": len(rows), "seats": len(seats)}


def within_head(rows):
    g = collections.defaultdict(list)
    for r in rows:
        g[(r["repo"], r["pr"], r["head"])].append(r)
    keep = {k: v for k, v in g.items() if {x["type"] for x in v} == {"cross", "same"}}
    cl = collections.defaultdict(lambda: np.zeros(5))
    for k, v in keep.items():
        d = {t: np.mean([x["verdict_a"] != x["verdict_b"] for x in v if x["type"] == t]) for t in ("cross", "same")}
        l = {t: np.mean([lone_real(x) is not None for x in v if x["type"] == t]) for t in ("cross", "same")}
        cl[k[:2]] += np.array([1, d["cross"], d["same"], l["cross"], l["same"]])
    if len(cl) < 5:
        return {"heads": len(keep)}
    M = np.array(list(cl.values())); T = M.sum(0); S = boot_weights(len(M)) @ M
    f = lambda Z: {"cross_dis": Z[..., 1] / Z[..., 0], "same_dis": Z[..., 2] / Z[..., 0], "diff_dis": (Z[..., 1] - Z[..., 2]) / Z[..., 0],
                   "cross_lone": Z[..., 3] / Z[..., 0], "same_lone": Z[..., 4] / Z[..., 0], "diff_lone": (Z[..., 3] - Z[..., 4]) / Z[..., 0]}
    pt, bs = f(T), f(S)
    return {"heads": len(keep), "prs": len(M), "pairs": sum(len(v) for v in keep.values()),
            **{k: {"v": round(float(v), 4), "ci": ci(bs[k])} for k, v in pt.items()}}


def block_table(blocks, keyf):
    res = {}
    keys = sorted({keyf(b) for b in blocks})
    for k in keys:
        rs = [b for b in blocks if keyf(b) == k]
        M = cluster_sums(rs, prkey, lambda b: np.array([b["outcome"] == o for o in OUT], float))
        T = M.sum(0)
        d = {"blocks": len(rs), "prs": len(M), **{o: int(T[i]) for i, o in enumerate(OUT)}}
        den = T[:4].sum(); d["resolved"] = int(den)
        if den:
            f = lambda Z: Z[..., 0] / Z[..., :4].sum(-1)
            d["real"] = round(float(f(T)), 4)
            if len(M) >= 5:
                with np.errstate(all="ignore"):
                    S = boot_weights(len(M)) @ M
                    d["real_ci"] = ci(f(S))
                    var = float(np.nanvar(f(S)))
                    d["neff"] = round(d["real"] * (1 - d["real"]) / var, 0) if var > 0 else None
        d["real_low"] = round(float(T[0] / T.sum()), 4)
        d["real_high"] = round(float((T[0] + T[4]) / T.sum()), 4)
        res[k] = d
    return res


def real_diff(blocks, f1, f2):
    def v(b):
        i = 0 if b["family"] == f1 else 2
        z = np.zeros(4); z[i] = b["outcome"] == "acted"; z[i + 1] = b["outcome"] != "unresolved"; return z
    rs = [b for b in blocks if b["family"] in (f1, f2)]
    M = cluster_sums(rs, prkey, v); T = M.sum(0)
    f = lambda Z: Z[..., 0] / Z[..., 1] - Z[..., 2] / Z[..., 3]
    with np.errstate(all="ignore"):
        return {"v": round(float(f(T)), 4), "ci": ci(f(boot_weights(len(M)) @ M))}


def main():
    items, prs, blocks, pairs = rd("items.csv"), rd("prs.csv"), rd("blocks.csv"), rd("pairs_read.csv")
    rule_pairs, blocks_read = rd("pairs.csv"), rd("blocks_read.csv")
    R = {"counts": json.load(open(os.path.join(DATA, "counts.json")))}
    C = collections.Counter
    R["dates"] = {"first_pr": min(p["created"] for p in prs if len(p["created"]) > 7)[:10], "last_pr": max(p["created"] for p in prs if len(p["created"]) > 7)[:10],
                  "first_pair": min(p["time_a"] for p in pairs if len(p["time_a"]) > 7)[:10], "last_pair": max(p["time_b"] for p in pairs if len(p["time_b"]) > 7)[:10]}
    R["prs_by_repo"] = C(p["repo"] for p in prs).most_common()
    R["role"] = C(i["role"] for i in items); R["grade"] = C(i["grade"] or "none" for i in items)
    revs = [i for i in items if i["role"] == "reviewer" and i["verdict"] != "none" and i["family"] != "unknown"]
    R["reviews"] = {"n": len(revs), "prs": len({prkey(r) for r in revs}), "by_family": C(r["family"] for r in revs), "by_seat": C(r["seat"] for r in revs).most_common(),
                    "head_how": C(r["head_how"] for r in revs)}
    R["verdict_by_family"] = {f: C(r["verdict"] for r in revs if r["family"] == f) for f in sorted({r["family"] for r in revs})}
    R["verdict_by_seat"] = {s: C(r["verdict"] for r in revs if r["seat"] == s) for s in sorted({r["seat"] for r in revs})}

    ok = lambda r: r["head_how_a"] != "inferred" and r["head_how_b"] != "inferred" and r["ambiguous_seats"] == "0"
    prim = [r for r in pairs if ok(r)]
    R["pair_flow"] = {"all": len(pairs), "ambiguous": sum(r["ambiguous_seats"] == "1" for r in pairs),
                      "inferred_head": sum(r["ambiguous_seats"] == "0" and "inferred" in (r["head_how_a"], r["head_how_b"]) for r in pairs), "primary": len(prim)}
    R["primary"] = pair_block(prim)
    R["pair_families"] = C("+".join(sorted((r["family_a"], r["family_b"]))) for r in prim).most_common()
    R["pair_seats"] = C("+".join(sorted((r["seat_a"], r["seat_b"]))) for r in prim).most_common()
    R["pair_repo"] = C((r["repo"] + ":" + r["type"]) for r in prim).most_common()

    # influence
    g = np.array([float(r["gap_min"]) for r in prim])
    R["influence"] = {"mention_cross": float(np.mean([r["mention"] == "1" for r in prim if r["type"] == "cross"])) if prim else None,
                      "mention_same": float(np.mean([r["mention"] == "1" for r in prim if r["type"] == "same"])),
                      "gap_median": float(np.median(g)), "gap_q": [float(x) for x in np.percentile(g, [25, 75])],
                      "gap_median_cross": float(np.median([float(r["gap_min"]) for r in prim if r["type"] == "cross"])),
                      "gap_median_same": float(np.median([float(r["gap_min"]) for r in prim if r["type"] == "same"])),
                      "dis_by_mention": {m: round(float(np.mean([r["verdict_a"] != r["verdict_b"] for r in prim if r["mention"] == m])), 4) for m in ("0", "1")}}
    nm = [r for r in prim if r["mention"] == "0"]
    R["least_influence"] = pair_block([r for r in nm if float(r["gap_min"]) <= 60])
    R["no_mention"] = pair_block(nm)

    # sensitivity
    S = {}
    S["rule_verdicts"] = pair_block([r for r in rule_pairs if ok(r)])
    S["rule_least_influence"] = pair_block([r for r in rule_pairs if ok(r) and r["mention"] == "0" and float(r["gap_min"]) <= 60])
    S["exclude_kimi"] = pair_block([r for r in prim if "kimi" not in (r["family_a"], r["family_b"])])
    S["grades_AB"] = pair_block([r for r in prim if "C" not in (r["grade_a"], r["grade_b"])])
    S["with_inferred_heads"] = pair_block([r for r in rule_pairs if r["ambiguous_seats"] == "0"])
    S["with_ambiguous_seats"] = pair_block([r for r in pairs if "inferred" not in (r["head_how_a"], r["head_how_b"])])
    S["last_verdict"] = pair_block(prim, {"last": 1})
    S["ci_wait_as_conditional"] = pair_block(prim, {"ci_cond": 1})
    for repo in ("hestia", "web4", "SAGE"):
        S["repo_" + repo] = pair_block([r for r in prim if r["repo"] == repo])
    S["docs_only"] = pair_block([r for r in prim if r["docs_only"] == "1"])
    S["code"] = pair_block([r for r in prim if r["docs_only"] == "0"])
    S["not_held"] = pair_block([r for r in prim if r["hold_or_draft"] == "0"])
    sz = np.median([int(r["size"]) for r in prim])
    S["small"] = pair_block([r for r in prim if int(r["size"]) <= sz]); S["large"] = pair_block([r for r in prim if int(r["size"]) > sz])
    R["size_median"] = float(sz)
    fourpairs = collections.Counter(r["type"] for r in prim)
    R["sensitivity"] = S
    R["leave_one_seat_out"] = {s: pair_block([r for r in prim if s not in (r["seat_a"], r["seat_b"])], full=False)
                               for s in sorted({r["seat_a"] for r in prim} | {r["seat_b"] for r in prim})}
    R["seat_expected"] = seat_expected(prim)
    R["logit_dis"] = logit(prim, lambda r: r["verdict_a"] != r["verdict_b"])
    R["logit_lone"] = logit(prim, lambda r: lone_real(r) is not None)
    R["within_head"] = within_head(prim)

    # direction of lone real catches
    d = collections.defaultdict(lambda: [0, 0, 0])
    for r in prim:
        for i, j in (("a", "b"), ("b", "a")):
            k = r["family_" + i] + ">" + r["family_" + j]
            d[k][0] += 1
            d[k][1] += lone_any(r) and r["verdict_" + i] == "block"
            d[k][2] += lone_real(r) == i
    R["direction"] = {k: {"pairs": v[0], "lone_blocks": int(v[1]), "lone_real": int(v[2]), "rate": round(v[2] / v[0], 4)} for k, v in sorted(d.items())}
    d = collections.defaultdict(lambda: [0, 0, 0])
    for r in prim:
        for i, j in (("a", "b"), ("b", "a")):
            k = r["seat_" + i]
            d[k][0] += 1; d[k][1] += lone_any(r) and r["verdict_" + i] == "block"; d[k][2] += lone_real(r) == i
    R["lone_by_seat"] = {k: {"pairs": v[0], "lone_blocks": int(v[1]), "lone_real": int(v[2])} for k, v in sorted(d.items())}
    # order: who was first
    d = collections.defaultdict(lambda: [0, 0])
    for r in prim:
        x = lone_real(r)
        if x:
            d[r["type"]][0] += 1; d[r["type"]][1] += x == "b"
    R["lone_second"] = {k: {"n": v[0], "finder_second": v[1]} for k, v in d.items()}

    # question 2
    R["blocks_family"] = block_table(blocks, lambda b: b["family"])
    R["blocks_seat"] = block_table(blocks, lambda b: b["seat"])
    R["blocks_read_family"] = block_table(blocks_read, lambda b: b["family"])
    R["blocks_read_all"] = block_table(blocks_read, lambda b: "all")["all"]
    R["blocks_all"] = block_table(blocks, lambda b: "all")["all"]
    R["blocks_family_code"] = block_table([b for b in blocks if b["docs_only"] == "0"], lambda b: b["family"])
    R["blocks_author_rel"] = block_table([b for b in blocks if b["author_family"] not in ("unknown", "external")], lambda b: "same" if b["author_family"] == b["family"] else "cross")
    R["blocks_family_author"] = block_table([b for b in blocks if b["author_family"] not in ("unknown", "external")], lambda b: b["family"] + " on " + b["author_family"])
    fams = [f for f, v in R["blocks_family"].items() if v["resolved"] >= 20]
    R["real_diff"] = {a + "-" + b: real_diff(blocks, a, b) for i, a in enumerate(fams) for b in fams[i + 1:]}

    # PR mix by family
    pm = {prkey(p): p for p in prs}
    mix = {}
    for f in sorted({r["family"] for r in revs}):
        ks = sorted({prkey(r) for r in revs if r["family"] == f})
        ps = [pm[k] for k in ks]
        mix[f] = {"prs": len(ps), "docs_share": round(float(np.mean([p["docs_only"] == "1" for p in ps])), 4),
                  "median_size": float(np.median([int(p["additions"]) + int(p["deletions"]) for p in ps])),
                  "held_share": round(float(np.mean([p["hold_or_draft"] == "1" for p in ps])), 4),
                  "repos": C(p["repo"] for p in ps).most_common(4), "author_family": C(p["author_family"] for p in ps).most_common()}
    R["mix"] = mix
    json.dump(R, open(os.path.join(DATA, "results.json"), "w"), indent=1, sort_keys=False, default=lambda o: o.item())
    print("results.json written")


if __name__ == "__main__":
    main()
