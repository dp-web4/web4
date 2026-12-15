#!/usr/bin/env python3
"""Format exploration only (no outcome statistics). Prints counts of signature-like strings,
accounts, event types and trailers, to design the seat/verdict parser."""
import json, os, re, sys, glob, collections
ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
pat = sys.argv[1] if len(sys.argv) > 1 else "*"
C = collections.Counter
accts, sigs, states, trail, heads, brs, per = C(), C(), C(), C(), C(), C(), C()
for f in sorted(glob.glob(os.path.join(ROOT, "raw/prs", pat + ".jsonl*"))):
    if f.endswith(".state"):
        continue
    seen = set()
    for line in open(f):
        try:
            p = json.loads(line)
        except Exception:
            continue
        if p["number"] in seen:
            continue
        seen.add(p["number"])
        repo = os.path.basename(f).split(".")[0]
        per[repo + ":prs"] += 1
        accts["PR:" + ((p["author"] or {}).get("login") or "ghost")] += 1
        brs[p["headRefName"].split("/")[0]] += 1
        for c in p["commits"]["nodes"]:
            for m in re.findall(r"(?im)^co-authored-by:\s*(.+)$", c["commit"]["message"]):
                trail[m.strip()[:60]] += 1
            a = c["commit"]["author"]
            trail["AUTHOR " + str(a["name"])[:40]] += 1
        items = [("c", x) for x in p["comments"]["nodes"]] + [("r", x) for x in p["reviews"]["nodes"]]
        for k, x in items:
            per[repo + ":" + k] += 1
            accts[k + ":" + ((x["author"] or {}).get("login") or "ghost")] += 1
            if k == "r":
                states[x["state"]] += 1
            b = x["body"].strip()
            if not b:
                sigs["<empty>"] += 1
                continue
            last = [l for l in b.splitlines() if l.strip()][-1]
            m = re.search(r"(?:—|--|–|signed:?)\s*([^—]{2,60})$", last, re.I)
            sigs[m.group(1).strip()[:45] if m else "<none>"] += 1
            heads[re.sub(r"[^A-Za-z /()-]", "", b.splitlines()[0])[:45].strip().lower()] += 1
for n, c, k in [("repos", per, 80), ("accounts", accts, 40), ("review states", states, 9), ("signatures", sigs, 160),
                ("trailers", trail, 60), ("branch prefixes", brs, 60), ("first lines", heads, 90)]:
    print("\n##", n)
    print("; ".join("%s=%d" % t for t in c.most_common(k)))
