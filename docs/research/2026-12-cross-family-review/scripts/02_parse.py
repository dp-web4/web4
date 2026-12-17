#!/usr/bin/env python3
"""Raw cache -> data/items.csv, data/prs.csv, data/seat_evidence.csv, data/counts.json.
Derived rows only; no review text is written."""
import collections, csv, json, os, re, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import load_prs, items_of, commits_of, known_oids, events_of, DATA, SHARED, ts, login
from rules import (split, seat_of, head_of, verdict_of, norm_name, MACH, REPLY_LEAD, strip_md, lines_of)

# Grade B: a public document states the vendor for this seat name (sources listed in the paper).
DOC_FAMILY = {
    "cbp-being": ("qwen", "SAGE sage/gateway/BEING_REPLY_DELIVERY.md"),
    "sprout-being": ("qwen", "SAGE sage/gateway/SMALL_MODEL_LEGIBILITY.md"),
    "legion-being": ("qwen", "SAGE research-notes/what-it-said-and-what-it-did-2026-11-10.md"),
    "mcnugget-being": ("gemma", "SAGE explorations/bonsai-2.5-being-model-2026-11-25/EXPLORATION.md"),
}
TRAILFAM = [("claude", r"claude|anthropic"), ("gpt", r"codex|openai|gpt|nova"), ("kimi", r"kimi|moonshot"),
            ("gemini", r"gemini|antigravity|google"), ("qwen", r"qwen")]
PREFIX = re.compile(r"^(cbp-pm|cbp|mcnugget|legion|thor|sprout|pub|nomad|hub|kimi|codex|gpt|nova|agy|gemini|antigravity|claude)(?=[/-])", re.I)
SAYS_REVIEW = re.compile(r"\b(?:re-?review|review|re-?check|recheck|verdict|not-?same)\b", re.I)


def trailer_family(msg):
    for m in re.finditer(r"(?im)^co-authored-by:\s*(.+)$", msg):
        for f, p in TRAILFAM:
            if re.search(p, m.group(1), re.I):
                return f, m.group(1).strip()
    return None, None


def main():
    os.makedirs(DATA, exist_ok=True)
    prs = list(load_prs("--partial" in sys.argv))
    # ---- grade C evidence: trailers on a seat's own branches
    ev = collections.defaultdict(collections.Counter)
    models = collections.defaultdict(collections.Counter)
    for p in prs:
        m = PREFIX.match(p["headRefName"])
        if not m or login(p) not in SHARED:
            continue
        k = m.group(1).lower()
        for c in commits_of(p):
            f, full = trailer_family(c["message"])
            if f:
                ev[k][f] += 1
                model = re.sub(r"\s*\(.*?\)|\s*<.*", "", full)
                models[(k, model)][p["createdAt"][:7]] += 1
    machine_fam, rows = {}, []
    for k in sorted(ev):
        tot = sum(ev[k].values())
        f, n = ev[k].most_common(1)[0]
        ok = tot >= 5 and n / tot >= 0.95
        rows.append([k, tot, f, n, round(n / tot, 4), "yes" if ok else "no", json.dumps(dict(ev[k]))])
        if ok:
            machine_fam[k] = f
    with open(os.path.join(DATA, "seat_evidence.csv"), "w", newline="") as fh:
        w = csv.writer(fh); w.writerow(["branch_prefix", "trailer_commits", "top_family", "top_n", "share", "passes_95pct_rule", "all"]); w.writerows(rows)
    with open(os.path.join(DATA, "seat_models_by_month.csv"), "w", newline="") as fh:
        w = csv.writer(fh); w.writerow(["branch_prefix", "model_in_trailer", "pr_month", "commits"])
        for (k, mo), c in sorted(models.items()):
            for mon, n in sorted(c.items()):
                w.writerow([k, mo, mon, n])

    def resolve(seat, fam, mach):
        """Apply evidence grades. -> (seat, family, grade)"""
        if seat is None:
            return None, "unknown", ""
        if fam:
            return seat, fam, "B" if seat in ("nova",) else "A"
        if seat in DOC_FAMILY:
            return seat, DOC_FAMILY[seat][0], "B"
        if seat in machine_fam:
            f = machine_fam[seat]
            if seat in MACH.split("|"):
                return seat + "-" + f, f, "C"
            return seat, f, "C"
        return seat, "unknown", ""

    def author_of(p):
        s = seat_of(p["body"] or "")
        seat, fam, mach, how = s["seat"], s["family"], s["machine"], "body"
        if seat is None or seat == "claude-unplaced":
            m = PREFIX.match(p["headRefName"])
            if m:
                n = norm_name(m.group(1))
                if n:
                    s2, f2, m2, how2 = n[0], n[1], n[2], "branch"
                    if f2 is None and s2 != "cbp-pm":
                        fams = collections.Counter(trailer_family(c["message"])[0] for c in commits_of(p))
                        fams.pop(None, None)
                        f3 = fams.most_common(1)[0][0] if fams else None
                        if f3 and (fam is None or fam == f3):
                            s2, f2 = s2 + "-" + f3, f3
                    seat, fam, mach, how = s2, f2, m2, how2
        if seat is None:
            fams = collections.Counter(trailer_family(c["message"])[0] for c in commits_of(p))
            fams.pop(None, None)
            if fams:
                f3 = fams.most_common(1)[0][0]
                seat, fam, mach, how = f3 + "-unplaced" if f3 != "gpt" else "gpt", f3, None, "trailers"
        r = resolve(seat, fam, mach)
        return r[0], r[1], how if seat else ""

    counts = collections.Counter()
    irows, prows = [], []
    for p in prs:
        repo, num = p["repo"], p["number"]
        cs, kn = commits_of(p), known_oids(p)
        its = items_of(p)
        shared_author = login(p) in SHARED
        aseat, afam, ahow = author_of(p) if shared_author else (None, "external", "")
        files = [f["path"] for f in p["files"]["nodes"]]
        docs = bool(files) and all(re.search(r"\.(md|txt|rst|png|svg|jpg|pdf|html?)$|^docs/|^forum/|^findings/|LICENSE", f, re.I) for f in files)
        merged = p["mergedAt"]
        counts["prs"] += 1
        counts["prs_" + p["state"].lower()] += 1
        counts["prs_external_author"] += (not shared_author)
        if not shared_author:
            counts["items_on_external_prs"] += len(its)
            continue
        prows.append([repo, num, p["url"], p["state"], p["createdAt"], p["mergedAt"] or "", p["closedAt"] or "",
                      "shared" if shared_author else "external", aseat or "unknown", afam, ahow, p["additions"], p["deletions"], p["changedFiles"],
                      int(docs), int(p["isDraft"] or bool(re.search(r"\bHOLD\b|\[draft\]", p["title"]))), len(cs), p["headRefOid"], split(repo, num)])
        for it in its:
            counts["items"] += 1
            if it["login"] not in SHARED:
                counts["items_bot" if it["bot"] or it["login"] in ("vercel",) else "items_external"] += 1
                continue
            counts["items_shared"] += 1
            if len(it["body"].strip()) < 2 or it.get("reply_only"):
                counts["items_empty_or_inline_reply"] += 1
                continue
            s = seat_of(it["body"])
            seat, fam, grade = resolve(s["seat"], s["family"], s["machine"])
            hd, how = head_of(it, kn, cs)
            v, zone, ci = verdict_of(it["body"])
            # author test
            ls = lines_of(it["body"])
            first = strip_md(ls[0])[:260] if ls else ""
            says = bool(SAYS_REVIEW.search(first)) and not REPLY_LEAD.search(first)
            if not shared_author:
                rel = "reviewer" if seat else "unknown"
            elif seat is None:
                rel = "unknown"
            elif seat == aseat:
                rel = "author"
                if seat.endswith("-unplaced") and says:
                    rel = "reviewer"
            elif aseat is None:
                rel = "reviewer" if says else "ambiguous"
            elif fam == afam and (seat.endswith("-unplaced") or aseat.endswith("-unplaced") or {seat, aseat} <= {"gpt", "nova", "codex"}):
                rel = "reviewer" if says else "ambiguous"
            else:
                rel = "reviewer"
            irows.append([repo, num, it["kind"], it["id"], it["url"], it["iso"], seat or "unknown", fam, grade, s["how"] or "", hd or "", how or "",
                          v, zone or "", int(ci), rel, len(it["body"]), it["inline"], int(it["edited"]), split(repo, num), len(irows)])
    with open(os.path.join(DATA, "prs.csv"), "w", newline="") as fh:
        w = csv.writer(fh)
        w.writerow("repo pr url state created merged closed author_account author_seat author_family author_how additions deletions files docs_only hold_or_draft commits final_head split".split())
        w.writerows(prows)
    with open(os.path.join(DATA, "items.csv"), "w", newline="") as fh:
        w = csv.writer(fh)
        w.writerow("repo pr kind id url time seat family grade seat_how head head_how verdict verdict_zone ci_wait role chars inline edited split seq".split())
        w.writerows(irows)
    rp = os.path.join(os.path.dirname(DATA), "raw", "repos.json")
    counts["repos"] = len(json.load(open(rp))) if os.path.exists(rp) else len({p["repo"] for p in prs})
    json.dump(counts, open(os.path.join(DATA, "counts.json"), "w"), indent=1, sort_keys=True)
    print(json.dumps(counts, sort_keys=True))


if __name__ == "__main__":
    main()
