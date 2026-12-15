#!/usr/bin/env python3
"""Draw validation samples and write them as text for a labeller who does not see the rules or their output.
Usage: 04_sample.py items ROUND N_EACH    -> raw/label/items_rROUND_*.txt + raw/label/key_rROUND.csv
       04_sample.py blocks ROUND N        -> raw/label/blocks_rROUND_*.txt
Texts stay in raw/ (not committed); the labels and the item URLs go to data/."""
import csv, os, random, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import load_prs, items_of, commits_of, DATA, RAW
LAB = os.path.join(RAW, "label")
os.makedirs(LAB, exist_ok=True)
mode, rnd, n = sys.argv[1], int(sys.argv[2]), int(sys.argv[3])
rng = random.Random(1000 + rnd)
items = list(csv.DictReader(open(os.path.join(DATA, "items.csv"))))
used = set()
for r in range(1, rnd):
    f = os.path.join(LAB, "key_r%d.csv" % r)
    if os.path.exists(f):
        used |= {x["url"] for x in csv.DictReader(open(f))}
prs = {(p["repo"], p["number"]): p for p in load_prs()}


def chunk(name, texts, size):
    for i in range(0, len(texts), size):
        open(os.path.join(LAB, "%s_%d.txt" % (name, i // size + 1)), "w").write("\n".join(texts[i:i + size]))
    print(name, len(texts), "texts in", (len(texts) + size - 1) // size, "files")


if mode in ("items", "pairs"):
    val = [i for i in items if i["split"] == "val" and i["url"] not in used]
    pu = set()
    for r in csv.DictReader(open(os.path.join(DATA, "pairs.csv"))):
        pu |= {r["url_a"], r["url_b"]}
    a = rng.sample(val, n)
    ch = {x["url"] for x in a}
    pool = [i for i in val if i["url"] in pu and i["url"] not in ch]
    b = rng.sample(pool, min(n, len(pool)))
    allr = [("all", x) for x in a] + [("pair", x) for x in b]
    if mode == "pairs":       # whole pairs: n of each type, primary rules, neither item labelled before
        byurl = {i["url"]: i for i in val}
        P = [r for r in csv.DictReader(open(os.path.join(DATA, "pairs.csv"))) if r["ambiguous_seats"] == "0" and "inferred" not in (r["head_how_a"], r["head_how_b"])
             and r["url_a"] in byurl and r["url_b"] in byurl]
        ch, allr = {}, []
        for t in ("cross", "same"):
            c = [r for r in P if r["type"] == t]
            print(t, "eligible pairs:", len(c))
            for r in rng.sample(c, min(n, len(c))):
                for u in (r["url_a"], r["url_b"]):
                    ch[u] = byurl[u]
                with open(os.path.join(LAB, "pairs_r%d.csv" % rnd), "a") as f:
                    f.write("%s,%s,%s\n" % (t, r["url_a"], r["url_b"]))
        allr = [("pair", x) for x in ch.values()]
    rng.shuffle(allr)
    texts, key = [], []
    for k, (half, x) in enumerate(allr):
        p = prs[(x["repo"], int(x["pr"]))]
        it = next(t for t in items_of(p) if t["kind"] == x["kind"] and str(t["id"]) == x["id"])
        b_ = it["body"].strip()
        if len(b_) > 5200:
            b_ = b_[:3700] + "\n[... %d characters cut ...]\n" % (len(b_) - 5000) + b_[-1300:]
        pb = (p["body"] or "").strip()
        tid = "R%d-%03d" % (rnd, k + 1)
        texts.append("########## %s\nPR TITLE: %s\nPR BRANCH: %s\nPR DESCRIPTION (last 160 characters): %s\nITEM TYPE: %s\n----- TEXT -----\n%s\n----- END %s -----\n" % (
            tid, p["title"], p["headRefName"], pb[-160:].replace("\n", " "), x["kind"], b_, tid))
        key.append([tid, half, x["url"]])
    with open(os.path.join(LAB, "key_r%d.csv" % rnd), "w", newline="") as f:
        w = csv.writer(f); w.writerow(["id", "half", "url"]); w.writerows(key)
    chunk("items_r%d" % rnd, texts, 60)
else:
    bl = list(csv.DictReader(open(os.path.join(DATA, "blocks.csv"))))
    s = rng.sample(bl, n)
    texts, key = [], []
    for k, x in enumerate(s):
        p = prs[(x["repo"], int(x["pr"]))]
        its = items_of(p)
        i0 = next(i for i, t in enumerate(its) if t["kind"] == x["kind"] and str(t["id"]) == x["id"])
        t0 = its[i0]
        cut = lambda z, m: z if len(z) <= m else z[:int(m * .75)] + " [...] " + z[-int(m * .25):]
        ev = [(t["time"], "%s by shared account, %s:\n%s" % (t["kind"], t["iso"], cut(t["body"].strip(), 1100))) for t in its[i0 + 1:] if t["login"] == "dp-web4"][:7]
        ev += [(c["time"], "commit %s: %s" % (c["oid"][:9], cut(c["message"].strip(), 350))) for c in commits_of(p) if c["time"] > t0["time"]][:14]
        ev.sort()
        tid = "B%d-%03d" % (rnd, k + 1)
        texts.append("########## %s\nPR TITLE: %s\nPR STATE: %s (merged %s, closed %s)\n----- REVIEW (%s) -----\n%s\n----- WHAT FOLLOWED (time order, up to 7 items and 14 commits) -----\n%s\n----- END %s -----\n" % (
            tid, p["title"], p["state"], p["mergedAt"], p["closedAt"], t0["iso"], cut(t0["body"].strip(), 2600), "\n\n".join(e[1] for e in ev) or "(nothing)", tid))
        key.append([tid, "block", x["url"]])
    with open(os.path.join(LAB, "bkey_r%d.csv" % rnd), "w", newline="") as f:
        w = csv.writer(f); w.writerow(["id", "half", "url"]); w.writerows(key)
    chunk("blocks_r%d" % rnd, texts, 30)
