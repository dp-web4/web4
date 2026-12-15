#!/usr/bin/env python3
"""data/items.csv + raw cache -> data/blocks.csv (every blocking review and what followed)
and data/pairs.csv (two different seats with a verdict on the same head)."""
import collections, csv, itertools, os, re, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import load_prs, items_of, commits_of, events_of, DATA, ts
from rules import MACH, PRIOR

I = re.I
ACK = re.compile(r"\b(?:fixed|fixes|addressed|addresses|addressing|accepted|taken|resolved|repaired|corrected|closed|implemented|reproduced|"
                 r"confirmed|you(?:['’]re| are| were) right|good catch|right on|both (?:hold|found)|folded in|valid|agreed)\b", I)
REFER = re.compile(r"\b(?:your|review(?:er)?|finding|hold|blocker|request(?:ed)?[_ ]changes|changes requested)\b", I)
WITHDRAW = re.compile(r"\b(?:withdraw(?:n|ing|al)?|retract(?:ed|ing)?|rescind\w*)\b[^.\n]{0,60}\b(?:hold|finding|blocker|objection|request|dissent|block)\b"
                      r"|\b(?:hold|finding|blocker|objection|dissent)\b[^.\n]{0,40}\b(?:withdrawn|retracted|was wrong|is wrong|was mistaken|rescinded)\b"
                      r"|\bI was wrong\b|\bmy (?:hold|finding|blocker) (?:was|is) (?:wrong|mistaken|a false positive)\b", I)
REBUT = re.compile(r"\b(?:refuted|does(?:n['’]t| not) reproduce|not a (?:defect|bug|regression|blocker)|false positive|disagree|declin(?:e|ed|ing)|by design|"
                   r"not (?:changing|taking)|deliberately not|already (?:handled|covered|on main)|is unfounded|pushing back)\b", I)
MAINMERGE = re.compile(r"^merge (?:remote-tracking )?(?:branch |commit )?['\"]?(?:origin/)?(?:main|master)\b|^merge (?:current |latest )?(?:origin/)?main\b|^merge origin", I)

NAMES = {"nova": r"nova|chatgpt|gpt", "codex": r"codex", "gpt": r"gpt|chatgpt"}


def name_rx(seat, fam, other_fam):
    if seat in NAMES:
        return NAMES[seat]
    m = seat.split("-")[0]
    parts = []
    if m in MACH.split("|"):
        parts.append(m)
    if fam == "kimi" and other_fam != "kimi":
        parts.append("kimi")
    if fam == "claude" and other_fam != "claude":
        parts.append("claude")
    if seat == "cbp-pm":
        parts = ["cbp-pm"]
    if not parts:
        parts = [fam]
    return "|".join(parts)


GENERIC = re.compile(r"\b(?:concur with|agree with|prior review|earlier review|previous reviews?|review above|above review|other review\w*|"
                     r"both reviews?|peer review|independent review by|first review|second (?:seat|reviewer|review)|third[- ](?:seat|lineage)|already (?:found|raised|noted|flagged))\b", I)


def main():
    rows = list(csv.DictReader(open(os.path.join(DATA, "items.csv"))))
    read = "--read" in sys.argv
    tag = "_read" if read else ""
    vr = {r["url"]: r for r in csv.DictReader(open(os.path.join(DATA, "verdict_read.csv")))} if read else {}
    if read:       # only items that were read count as reviews in the comparison set
        for r in rows:
            r["verdict"] = vr[r["url"]]["verdict"] if r["url"] in vr and r["verdict"] != "none" else ("none" if r["role"] == "reviewer" else r["verdict"])
    prmeta = {(r["repo"], r["pr"]): r for r in csv.DictReader(open(os.path.join(DATA, "prs.csv")))}
    byid = {}
    bypr = collections.defaultdict(list)
    for r in rows:
        bypr[(r["repo"], r["pr"])].append(r)
        byid[(r["kind"], r["id"])] = r
    blocks, pairs, follow = [], [], []
    for p in load_prs("--partial" in sys.argv):
        key = (p["repo"], str(p["number"]))
        rs = bypr.get(key)
        if not rs:
            continue
        pm = prmeta[key]
        its = [x for x in items_of(p)]
        text = {(x["kind"], str(x["id"])): x["body"] for x in its}
        commits = commits_of(p)
        order = {c["oid"]: i for i, c in enumerate(commits)}
        forced = [ts(e["createdAt"]) for e in events_of(p, "HeadRefForcePushedEvent")]
        merged = ts(p["mergedAt"])
        revs = [r for r in rs if r["role"] == "reviewer" and r["verdict"] != "none" and r["family"] != "unknown"]
        for r in rs:
            r["_t"] = ts(r["time"])
        outcome = {}
        for r in revs:
            t, H = r["_t"], r["head"]
            after = [c for c in commits if c["time"] > t or (H in order and r["head_how"] != "inferred" and order[c["oid"]] > order[H])]
            if H and H not in order and r["head_how"] != "inferred":      # head no longer on the branch: rewritten since
                after = after or commits[-1:]
            real_after = [c for c in after if not MAINMERGE.search(c["headline"])]
            changed = bool(real_after) or (any(f > t for f in forced) and p["headRefOid"] != H)
            fam = r["family"]
            rx = re.compile(r"(?<![a-z0-9])(?:%s)(?![a-z0-9])" % name_rx(r["seat"], fam, None), I)
            ack = rebut = withdrawn = cleared = cleared_same = False
            for c in real_after:
                if ACK.search(c["message"]) and (rx.search(c["message"]) or re.search(r"\b(?:review|hold|finding|blocker)\b", c["message"], I)):
                    ack = True
            for x in its:
                if x["time"] <= t:
                    continue
                rr = byid.get((x["kind"], str(x["id"])))
                z = x["body"][:900]
                if rr is not None and rr["seat"] == r["seat"]:
                    if WITHDRAW.search(z):
                        withdrawn = True
                    if rr["verdict"] in ("approve", "conditional") or PRIOR.search(z):
                        if rr["head"] and rr["head"] != H:
                            cleared = True
                        else:
                            cleared_same = True
                elif x["login"] == "dp-web4":
                    if ACK.search(z) and (rx.search(z) or REFER.search(z)):
                        ack = True
                    if REBUT.search(z) and (rx.search(z) or REFER.search(z)):
                        rebut = True
            if withdrawn and not cleared:
                o = "rejected"
            elif changed and (ack or cleared):
                o = "acted"
            elif changed:
                o = "changed_unlinked"
            elif cleared_same or rebut:
                o = "rejected"
            elif merged and merged > t:
                o = "merged_unchanged"
            else:
                o = "unresolved"
            follow.append([r["repo"], r["pr"], r["url"], r["seat"], fam, r["verdict"], r["head_how"], int(changed), int(changed and ack), o])
            if r["verdict"] != "block":       # kept only as a placebo: the same test applied to approvals
                continue
            outcome[(r["kind"], r["id"])] = o
            blocks.append([r["repo"], r["pr"], r["kind"], r["id"], r["url"], r["time"], r["seat"], fam, r["grade"], H, r["head_how"], o,
                           int(changed), int(ack), int(cleared), int(withdrawn), int(rebut), int(bool(merged and merged > t)),
                           pm["author_seat"], pm["author_family"], pm["docs_only"], pm["split"]])
        # ---- pairs: first (and last) verdict of each seat at each head
        g = collections.defaultdict(dict)
        for r in sorted(revs, key=lambda r: (r["_t"], r["id"])):
            if not r["head"]:
                continue
            d = g[r["head"]].setdefault(r["seat"], [r, r])
            d[1] = r
        for H, seats in g.items():
            for a, b in itertools.combinations(sorted(seats, key=lambda s: (seats[s][0]["_t"], s)), 2):
                ra, rb = seats[a][0], seats[b][0]
                la, lb = seats[a][1], seats[b][1]
                fa, fb = ra["family"], rb["family"]
                amb = fa == fb and (a.endswith("-unplaced") or b.endswith("-unplaced") or "gpt" in (a, b))
                tb = text.get((rb["kind"], rb["id"]), "")
                rx = re.compile(r"(?<![a-z0-9])(?:%s)(?![a-z0-9])" % name_rx(a, fa, fb), I)
                mention = bool(rx.search(tb)) or bool(GENERIC.search(tb)) or (ra["id"] in tb)
                oa, ob = outcome.get((ra["kind"], ra["id"]), ""), outcome.get((rb["kind"], rb["id"]), "")
                pairs.append([p["repo"], p["number"], H, a, fa, ra["grade"], ra["verdict"], ra["ci_wait"], ra["head_how"], ra["time"], ra["url"], oa,
                              b, fb, rb["grade"], rb["verdict"], rb["ci_wait"], rb["head_how"], rb["time"], rb["url"], ob,
                              la["verdict"], lb["verdict"], "cross" if fa != fb else "same", int(amb), round((rb["_t"] - ra["_t"]) / 60, 1), int(mention),
                              pm["author_seat"], pm["author_family"], pm["docs_only"], pm["hold_or_draft"], int(pm["additions"]) + int(pm["deletions"])])
    with open(os.path.join(DATA, "blocks%s.csv" % tag), "w", newline="") as fh:
        w = csv.writer(fh)
        w.writerow("repo pr kind id url time seat family grade head head_how outcome changed ack cleared_later withdrawn rebutted merged_after author_seat author_family docs_only split".split())
        w.writerows(blocks)
    with open(os.path.join(DATA, "pairs%s.csv" % tag), "w", newline="") as fh:
        w = csv.writer(fh)
        w.writerow(("repo pr head seat_a family_a grade_a verdict_a ci_a head_how_a time_a url_a outcome_a seat_b family_b grade_b verdict_b ci_b head_how_b time_b url_b outcome_b "
                    "last_a last_b type ambiguous_seats gap_min mention author_seat author_family docs_only hold_or_draft size").split())
        w.writerows(pairs)
    with open(os.path.join(DATA, "followup%s.csv" % tag), "w", newline="") as fh:
        w = csv.writer(fh); w.writerow("repo pr url seat family verdict head_how changed changed_and_ack outcome_rule".split()); w.writerows(follow)
    print(len(blocks), "blocking reviews;", len(pairs), "pairs written")


if __name__ == "__main__":
    main()
