#!/usr/bin/env python3
"""Write the comparison-set texts for blind reading (raw/label/items_r4_*.txt, key in data/label_key_r4.csv)."""
import collections, csv, glob, os, random, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import load_prs, items_of, DATA, RAW
LAB = os.path.join(RAW, "label")
I = list(csv.DictReader(open(os.path.join(DATA, "items.csv"))))
done = set()
for f in glob.glob(os.path.join(DATA, "labels_joined_items_r[123].csv")):
    done |= {r["url"] for r in csv.DictReader(open(f))}
g = collections.defaultdict(lambda: collections.defaultdict(list))
fam = {}
for r in I:
    if r["role"] == "reviewer" and r["family"] != "unknown" and r["head_how"] in ("text", "recorded") and r["verdict"] != "none":
        g[(r["repo"], r["pr"], r["head"])][r["seat"]].append(r)
        fam[r["seat"]] = r["family"]


def amb(a, b):
    return fam[a] == fam[b] and (a.endswith("-unplaced") or b.endswith("-unplaced") or "gpt" in (a, b))


need = {}
for seats in g.values():
    s = list(seats)
    for i, a in enumerate(s):
        if any(not amb(a, b) for b in s if b != a):
            for r in seats[a]:
                need[r["url"]] = r
left = [r for u, r in sorted(need.items()) if u not in done]
rng = random.Random(4004)
dup = rng.sample([r for u, r in sorted(need.items()) if u in done], 60)
allr = [("read", r) for r in left] + [("repeat", r) for r in dup]
rng.shuffle(allr)
prs = {(p["repo"], p["number"]): p for p in load_prs()}
texts, key = [], []
for k, (half, x) in enumerate(allr):
    p = prs[(x["repo"], int(x["pr"]))]
    it = next(t for t in items_of(p) if t["kind"] == x["kind"] and str(t["id"]) == x["id"])
    b = it["body"].strip()
    if len(b) > 5200:
        b = b[:3700] + "\n[... %d characters cut ...]\n" % (len(b) - 5000) + b[-1300:]
    pb = (p["body"] or "").strip()
    tid = "R4-%04d" % (k + 1)
    texts.append("########## %s\nPR TITLE: %s\nPR BRANCH: %s\nPR DESCRIPTION (last 160 characters): %s\nITEM TYPE: %s\n----- TEXT -----\n%s\n----- END %s -----\n" % (
        tid, p["title"], p["headRefName"], pb[-160:].replace("\n", " "), x["kind"], b, tid))
    key.append([tid, half, x["url"]])
with open(os.path.join(DATA, "label_key_r4.csv"), "w", newline="") as f:
    w = csv.writer(f); w.writerow(["id", "half", "url"]); w.writerows(key)
n = len(texts); size = -(-n // 14)
for i in range(0, n, size):
    t = "\n".join(texts[i:i + size])
    open(os.path.join(LAB, "items_r4_%02d.txt" % (i // size + 1)), "w").write(t)
    print("items_r4_%02d.txt" % (i // size + 1), key[i][0], "to", key[min(i + size, n) - 1][0], len(t))
print("needed", len(need), "left", len(left), "repeats", len(dup))
