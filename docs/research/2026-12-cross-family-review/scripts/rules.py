#!/usr/bin/env python3
"""Rules that read seat, family, reviewed head and verdict from an item's text.
Tuned only on development PRs (see split() below); frozen before validation."""
import hashlib, re

# ------------------------------------------------------------------ dev / validation split, by PR
EXPLORED = {("hestia", n) for n in (1851, 1849, 1848, 1845, 1838, 1837, 1834, 1829, 1828, 1827, 1824, 1821, 1820, 1818)}
EXPLORED |= {("hestia", n) for n in range(1, 400)}     # peeked at for format before the plan


def split(repo, num):
    if (repo, num) in EXPLORED:
        return "dev"
    h = int(hashlib.sha256(("%s#%d" % (repo, num)).encode()).hexdigest(), 16) % 100
    return "dev" if h < 35 else "val"


# ------------------------------------------------------------------ seat names
FAM = [
    ("claude", r"claude(?:[- ]?code)?|anthropic|opus|sonnet|fable|haiku"),
    ("gpt", r"nova|codex|chatgpt|gpt(?:-?\d[\w.]*)?|openai"),
    ("kimi", r"kimi(?:[- ]?code)?|moonshot"),
    ("gemini", r"gemini|agy|antigravity"),
    ("qwen", r"qwen[\w.]*"),
    ("grok", r"grok"),
]
MACH = r"cbp|mcnugget|legion|thor|sprout|pub|nomad|hub"
FAMRX = "|".join(p for _, p in FAM)
NAME = r"(?:cbp-pm|(?:%s)-being|(?:%s)-sage|(?:%s)[- ](?:%s)|(?:%s)|(?:%s))" % (MACH, MACH, MACH, FAMRX, FAMRX, MACH)


def norm_name(s):
    """-> (seat key, family or None, machine or None, tool) from a short name string."""
    t = s.lower()
    if re.search(r"\bcbp-pm\b", t):
        return ("cbp-pm", None, "cbp", "pm")
    m = re.search(r"(?<![a-z0-9])((?:%s)-(?:being|sage))(?![a-z0-9])" % MACH, t)
    if m:
        return (m.group(1), None, m.group(1).split("-")[0], "resident")
    fam = tool = None
    best = 10 ** 6
    for f, p in FAM:
        m = re.search(r"(?<![a-z0-9])(?:%s)(?![a-z0-9])" % p, t)
        if m and m.start() < best:
            best, fam, tool = m.start(), f, m.group(0)
    m = re.search(r"(?<![a-z0-9])(%s)(?![a-z0-9])" % MACH, t)
    mach = m.group(1) if m else None
    if m and fam and m.start() > best + 60:
        mach = None
    if fam is None and mach is None:
        return None
    if fam == "gpt":
        base = "nova" if "nova" in tool else "codex" if "codex" in tool else "gpt"
        return (base, fam, mach, tool)
    if fam:
        return ((mach + "-" + fam) if mach else fam + "-unplaced", fam, mach, tool)
    return (mach, None, mach, None)


def strip_md(s):
    s = re.sub(r"\]\((?:https?:|#)[^)\s]*\)", "]", s)
    s = re.sub(r"\[([^\[\]]{1,120})\]", r"\1", s) if "[P" not in s else s
    return re.sub(r"[*_`#>]+", "", s).strip()


SIG_END = re.compile(r"(?:^|[.!?)\]:;|·\"”]\s*|\s{2,})(?:—|–|--|-)\s*((?:the )?%s\b(?!['’]s)[^\n]{0,110})$" % NAME, re.I)
SIG_SIGNED = re.compile(r"^(?:signed|reviewer|reviewed by|review by|seat)\s*[:\-—]?\s*((?:the )?%s\b(?!['’]s)[^\n]{0,110})$" % NAME, re.I)
SIG_SEAT = re.compile(r"\bseat:\s*((?:%s)\b[^\n]{0,60})$" % NAME, re.I)
H_LEAD2 = re.compile(r"^(?:the )?(?:%s)(?:[- ](?!ruled|found|said|asked|wrote|cleared|confirmed|posted|filed|is\b|was\b|has\b)[\w.#/]+){0,3}?\s+(?:review|sweep|check|hold|pass|follow-?up|note|audit|finding|verdict)\b"
                     r"|^(?:the )?(?:%s)(?:[- ](?!ruled|found|said|asked|wrote|cleared|confirmed|posted|filed|is\b|was\b|has\b)[\w.]+){0,2}\s*(?::|—|–)" % (NAME, NAME), re.I)
MEMBER = re.compile(r"web4-member:\s*([\w./ -]+)", re.I)

REPLY_LEAD = re.compile(r"^(?:response|reply|replying|re:|re |answer|answers|answering|addressed|addresses|addressing|changes address|"
                        r"thanks|thank you|all (?:four|three|five|both|of)|both |fixed|rebased|requesting|r\d+ at|note for|@)", re.I)
REVW = r"(?:review|re-?review|re-?check|recheck|verdict|arbitration|verification|check|update|pass|concurrence|addendum|approval|read|shepherd|endorsement|corroborate|corroboration|data point|hazard)"
H_PAREN = re.compile(r"^[^\n]{0,80}?%s[^\n(]{0,60}\(\s*(?:by |from |seat:? )?(%s\b(?!['’]s)[^)\n]{0,80})\)" % (REVW, NAME), re.I)
H_BY = re.compile(r"^[^\n]{0,60}?%s\s*(?:by|from|—|–|--|-|:|,)\s*(?:the )?(%s\b(?!['’]s)[^\n]{0,60})" % (REVW, NAME), re.I)
H_LEAD = re.compile(r"^(?:the )?(%s)(?:\s*\([^)\n]{0,80}\))?(?:\s+seat)?\s*(?::|—|–|--|,|\.|-\s|"
                    r"(?:['’]s\s+)?(?:not-?same|independent|final|second|first|full|exact|fresh|source|merge|cross|peer|adapter|lineage|"
                    r"sweep|seat|current|follow-?up|note|integration|security|design|architecture|\([^)\n]{0,40}\)\s*(?:review|—|:)|"
                    r"re-?review|review|re-?check|recheck|verdict|verification|concur|on\s+`?[0-9a-f]{7}|at\s+`?[0-9a-f]{7}))" % NAME, re.I)
H_FROM = re.compile(r"\b(?:reviewed|verified|checked|measured|reviewing|posted|filed)\s+(?:from|by|as)\s+(?:the )?(%s(?:\s*\([^)\n]{0,60}\))?)" % NAME, re.I)
REPLYISH = re.compile(r"\b(?:folded in|folded into|taken\b|addressed\b|fixed (?:at|in)|accepted\b|requested from|asking|requesting)", re.I)
H_LEAD_NAME = re.compile(r"^(?:the )?(%s(?:\s*\([^)\n]{0,80}\))?)" % NAME, re.I)
H_TRAIL = re.compile(r"\((%s\b(?!['’]s)(?:(?:[ -](?:track|seat|interactive|claude[- ]code|codex|kimi)|\s*[,;:—(])[^)\n]{0,60})?)\)" % NAME, re.I)


def lines_of(body):
    main = body.split("\n\n[inline] ")[0] if not body.startswith("[inline]") else body
    return [l.strip() for l in main.splitlines() if l.strip()]


def seat_of(body):
    """-> dict(seat, family, machine, how, raw) or seat None."""
    ls = lines_of(body)
    gen = bool(re.search(r"generated with \[?claude code", body, re.I))
    core = [l for l in ls if not re.search(r"generated with \[?claude code|^co-authored-by|^-{3,}$", l, re.I)]
    out = dict(seat=None, family=None, machine=None, how=None, raw=None)

    def take(raw, how):
        n = norm_name(raw)
        if not n:
            return False
        out.update(seat=n[0], family=n[1], machine=n[2], how=how, raw=strip_md(raw)[:80])
        return True

    for l in reversed(core[-4:]):
        s = strip_md(l)
        m = SIG_END.search(s) or SIG_SIGNED.search(s) or SIG_SEAT.search(s)
        if m and take(m.group(1), "signature"):
            break
    if not out["seat"]:
        m = MEMBER.search(body)
        if m:
            take(m.group(1), "member-line")
    if not out["seat"] or (out["family"] is None) or (out["machine"] is None):
        for l in core[:2]:
            s = strip_md(l)
            if REPLY_LEAD.search(s):
                break
            raw = None
            if H_LEAD.search(s) or H_LEAD2.search(s):
                raw = H_LEAD_NAME.search(s).group(1)
            m = None
            if not raw and not REPLYISH.search(s[:160]):
                m = H_PAREN.search(s) or H_BY.search(s)
            if not raw and not m:
                m = H_FROM.search(s[:300])
            raw = raw or (m.group(1) if m else None)
            if not raw and core and l is core[0] and not REPLYISH.search(s[:200]):
                m = H_TRAIL.search(s[:200])
                raw = m.group(1) if m else None
            if raw:
                n = norm_name(raw)
                if n and not out["seat"]:
                    take(raw, "opening")
                elif n and out["seat"]:
                    # fill in a missing machine or family only when the two names are compatible
                    if out["family"] in (None, n[1]) or n[1] is None:
                        fam = out["family"] or n[1]
                        mach = out["machine"] or n[2]
                        if out["seat"] not in ("cbp-pm", "nova", "codex", "gpt") and "-being" not in out["seat"] and "-sage" not in out["seat"]:
                            out.update(family=fam, machine=mach,
                                       seat=(mach + "-" + fam) if fam and mach else (fam + "-unplaced") if fam else mach)
                break
    if not out["seat"] and gen:
        out.update(seat="claude-unplaced", family="claude", how="tool-footer", raw="Generated with Claude Code")
    elif gen and out["family"] is None and out["machine"] and out["seat"] in MACH.split("|"):
        out.update(family="claude", seat=out["machine"] + "-claude")
    return out


# ------------------------------------------------------------------ head
HEXRX = re.compile(r"(?<![0-9a-zA-Z/_=-])([0-9a-f]{7,40})(?![0-9a-zA-Z_])")
CUE = re.compile(r"(?:head|at|of|on|against|verified|reviewed|review|sha|commit|checked out|unchanged)\W{0,12}$", re.I)
NOTCUE = re.compile(r"(?:since|from|prior|previous|old|base|main|over|delta|between|merged as|as|before|was|than)\W{0,12}$", re.I)


def head_of(item, known, commits):
    """-> (oid, how). how: text, recorded, inferred or None."""
    body = item.get("main_body") or item["body"]
    zone = body[:900]
    cands = []
    order = {c["oid"]: i for i, c in enumerate(commits)}
    for m in HEXRX.finditer(zone):
        h = m.group(1)
        if not re.search(r"\d", h) or not re.search(r"[a-f]", h) and len(h) < 12:
            continue
        hit = [k for k in known if k.startswith(h)]
        if len(hit) != 1:
            continue
        pre = zone[max(0, m.start() - 28):m.start()]
        score = 2 if re.search(r"exact[- ]head|\bhead\b", pre, re.I) else 1 if CUE.search(pre) else 0
        if NOTCUE.search(pre):
            score -= 2
        if item["time"] is not None:
            ct = next((c["time"] for c in commits if c["oid"] == hit[0]), None)
            if ct and ct > item["time"] + 600:
                score -= 3
        first = 1 if m.start() < 220 else 0
        cands.append((score + first, order.get(hit[0], -1), -m.start(), hit[0]))
    if cands:
        best = max(cands)
        if best[0] >= 1:
            return best[3], "text"
        if item["kind"] == "comment":
            return best[3], "text"
    if item["kind"] == "review" and item.get("review_oid"):
        return item["review_oid"], "recorded"
    prior = [c for c in commits if c["time"] <= item["time"]]
    if prior:
        return prior[-1]["oid"], "inferred"
    return None, None


# ------------------------------------------------------------------ verdict
I = re.I
NEG = re.compile(
    r"\b(?:no|zero|0|nothing|non|not|neither|none|isn['’]t|without|aren['’]t|never)[- ]?(?:\w+[- ]){0,2}?block(?:ing|ers?|s)?\b(?: (?:finding|issue|defect|merge)s?)?"
    r"|\bno (?:\w+ )?HOLDs?\b|\bnonblocking\b|\bnon-blocking\b|\bunblock\w*", I)
PRIOR = re.compile(
    r"\b(?:(?:my|the|that|prior|previous|former|earlier|initial|old|both|nova['’]?s?|codex['’]?s?|gpt['’]?s?|kimi['’]?s?|its|their|your|his|executable-bit|\w+['’]s)\s+)+(?:[\w/.-]+ ){0,4}?"
    r"(?:HOLDs?|REQUEST[_ ]?CHANGES|changes[_ -]requested|block(?:er|ing \w+)s?)"
    r"(?:\s+(?:at|from|on|in)\s+\S+)?(?:\s+\(?[\w#`-]+\)?){0,4}?\s*(?:(?:is|are|was|were|has been|have been|now)\s+)*"
    r"(?:fully |now |also |all |both )?(?:resolved|cleared|repaired|closed|lifted|satisfied|fixed|addressed|met|answered|withdrawn|discharged|superseded)"
    r"|(?:HOLD|REQUEST_CHANGES|blockers?|blocking findings?)\s+(?:is |are |now |has been |have been )*(?:resolved|cleared|lifted|closed|withdrawn|repaired|addressed|fixed|discharged)"
    r"|(?:resolves?|supersed\w+|clears?|lifts?|closes?|satisf\w+|withdraw\w*|lifting|clearing|clears)\s+(?:[\w'’/-]+ ){0,6}(?:HOLD|REQUEST_CHANGES|blockers?|blocking \w+)", I)
HOLDDRAFT = re.compile(r"\bHOLD (?:draft|PR|file|text|bundle|directory|is unchanged|stands|status|label|package)\b|\bheld\b|\bhold(?:s|ing)\b|\bthis is a HOLD draft\b|\bthreshold\b", I)

P_BLOCK = [
    r"\b(?-i:HOLD)\b",
    r"\b(?-i:BLOCK(?:ED|ING)?)\b",
    r"\b(?:review|merge|release|current) blocker\b|\bblocker on\b|^(?:\W*)(?:blocker|needs a fix)\b",
    r"\bhold\s*(?:—|–|-|:|\*\*)|\bverdict\W{0,8}(?:hold|block|needs? )",
    r"\brequest[_ -]?(?:ing )?changes\b|\bREQUESTCHANGES\b|\bchanges[_ -]?(?:requested|required|needed)\b|\b(?:one|two|three|four|\d) (?:\w+ )?(?:required changes?|changes? required)\b",
    r"\b(?:do not|don['’]t|must not|should not|shouldn['’]t|cannot|can['’]t|not safe to|not ready to|not yet)\s+(?:be\s+)?(?:merge|land|go in|be merged|promote)\w*",
    r"\bnot (?:merge[- ]ready|mergeable as|ready|approved?|a GO|GO)\b|\bNO[- ]?GO\b|\bNACK\b",
    r"\b(?:(?:one|two|three|four|five|\d+|a|still|has|real|new|remaining|the) )(?:\w+ )?(?:blocking|blocker|P0|P1)\b(?: (?:finding|defect|issue|item|bug|problem|regression|gap)s?)?|\*\*blocking\b|^blocking\b|\bblocking[: —(]",
    r"\bwithdraw\w* (?:my|the|that) (?:GO|approval|concur\w*|merge|verdict)\b|\bkeep(?:ing)? (?:it |this )?(?-i:HELD)\b|\bdissent\b|\bkeep (?:this |it )?(?:in |as )?draft (?:for|until|while)\b",
    r"^(?:\W*)reject(?:ed|ing)?\b|\bverdict\W{0,6}reject",
    r"\b(?:issue|finding|defect|problem|gap|item|correction|boundary|arm)s? (?:still )?(?:remains?|left|stands?)\b[^.\n]{0,30}\bbefore\b|\bbefore I(?:['’]d| would| can) (?:merge|approve|clear|call)\b",
    r"\bmust (?:be )?(?:fix|repair|address|resolve|change)\w*\s+(?:\w+ ){0,4}before\b|\b(?:needs?|requires?) (?:a |one |another )?(?:repair|rework|revision|fix)\b[^.\n]{0,40}\bbefore\b",
    r"^(?:\W*)(?:review finding\W+)?needs? (?:a |an )?(?:revision|repair|fix|recut|rework)\b",
]
P_COND = [
    r"\b(?:approv\w+|GO|merge|LGTM|concur)\b[^.\n]{0,30}\b(?:with (?:(?:one|two|three|four|five|\d) )?(?:changes|conditions?|one change|fixes|one fix|a condition|required)|subject to|conditional(?:ly)?|conditioned on|provided|if and only if)\b",
    r"\b(?-i:GO)\b[^.\n]{0,80}\b(?:controls?|changes?|fix\w*|tests?|repairs?)\b[^.\n]{0,20}\brequested\b",
    r"\bconditional(?:ly)?\s+(?:GO|approv\w+|merge|LGTM)",
    r"\b(?:GO|merge|approve|land)\w*\s+(?:after|once|when|if)\b",
    r"\b(?:I['’]d|I would|I) (?:still )?(?:want|like|ask for|need)\b[^.\n]{0,60}\bbefore\b",
    r"\b(?:items?|findings?|questions?|things?|changes?|fix(?:es)?)\b[^.\n]{0,50}\b(?:before (?:it |this |the )?(?:merg|promot|land|go)\w*)",
    r"\bsource(?:/\w+)? GO\b[^.\n]{0,60}\b(?:merge|integration|promotion|landing)\b[^.\n]{0,12}\bHOLD\b|\b(?:merge|integration|promotion)[- ]HOLD\b",
    r"\bonce (?:that|those|these|the|it)\b[^.\n]{0,60}\b(?:fixed|addressed|resolved|answered|changed|in)\b",
    r"\bone (?:real )?(?:condition|ask|caveat to fix)\b",
]
P_APPROVE = [
    r"\b(?-i:GO)\b(?!\w)",
    r"\b(?-i:CLEAR(?:ED)?|CORROBORATED?)\b",
    r"\b(?:substantively|semantically|source|now|still) clear\b|\bsubstantive clearance\b|\blooks? (?:good|right|fine|correct|sound)(?: to (?:me|merge))?\b|\bsafe to land\b",
    r"\bLGTM\b|\bship it\b|\bland it\b",
    r"\bapprov(?:e|ed|es|ing|al)\b",
    r"\bverdict\W{0,8}(?:is )?\W{0,4}(?:merge|concur|correct|accept|clean|pass|ok|sound)\b|\b(?-i:MERGE)\b|\brecommend(?:ed|ing)? (?:for )?(?:a )?merge\b|\bmerging\b(?! (?:is|it|this|these|now would|main))",
    r"\bsafe to merge\b|\bmerge[- ]worthy\b|\bmerge[- ]ready\b|\bready to merge\b|\bclear(?:ed)? (?:to|for) (?:merge|land|integrat)\w*|\bgood to (?:go|merge|land)\b|\bmergeable from my\b",
    r"(?:^|[:—–-]\s*|\bis |\bare |\*\*)correct\b(?! (?:this|the|it|me))",
    r"\bconcur(?:s|red|rence|ring)?\b",
    r"\bno (?:\w+ )?(?:\w+ )?(?:findings?|blockers?|objections?|defects?|issues?|holds?)\b|\bnothing (?:blocking|blocks|to block)\b|\bno blocking\b|\bnone blocking\b|\bnot blocking\b",
    r"\bno open items\b|\bmy (?:\w+ )?(?:review|verdict|GO) (?:stands|carries over)\b",
]
P_WEAK = [
    r"\b(?:is|are|all|now|both findings|my finding\w*|finding\w*) (?:\w+ )?(?:addressed|resolved|fixed)\b",
    r"\b(?:sound|verified|reproduced|holds up|checks out)\b",
]
CI = re.compile(r"\b(?:conditional on|condition\W|must be|needs?|once|when|after|until|pending|subject to|waits? (?:for|on)|if|contingent on)\b[^.\n]{0,70}\b(?:CI|checks?|cargo|green|job|dry run|hosted|build|tests?)\b"
                r"|\bCI[- ](?:pending|wait)\b|\bintegration GO\b|\bmerge waits\b", I)
NONCI_ORDER = re.compile(r"\b(?:merge|land|wait)\w*[^.\n]{0,40}\b(?:after|first|before|behind|with or after)\b[^.\n]{0,20}#\d+|#\d+[^.\n]{0,30}\b(?:merg|land)\w* first", I)
NOT_REVIEW = re.compile(r"^(?:claimed by|received |applied (?:and|at|under)|operator authorization|revision \w+ \(for|new head|repair round|withdrawn as|retiring|re: |re (?:nova|kimi|gpt|codex|cbp|legion|thor|mcnugget|hub)|addressing|adding|implemented|correction|all (?:three|four|five|six|both) |both |integrated|merged|closing|closed|superseded|rebased|reopened|pushed|status|merge record|ready for not-same|reply|response|answer|"
                        r"requesting|asking|review request|addressed|r\d+ at|fixed|done|landed|both nits|folded)\b", I)


PASTBLOCK = re.compile(r"\b(?:blockers?|blocking \w+)\b[^.\n]{0,40}\b(?:was|were|had been)\b", I)


PROCEDURAL = re.compile(r"\b(?:integration|merge|CI|stack\w*|governance|activation|promotion|publication|custod\w+|release|rollout|deployment|draft|original PR|readiness)\b[^.;\n]{0,24}\b(?-i:HOLD)\b"
                        r"|\b(?-i:HOLD)\b[^.;\n]{0,12}\b(?:until|pending|on (?:the )?(?:stack|parent|merge|integration|#?\d)|for (?:integration|CI|governance|operator|dp|order|the parent)|solely)", I)
QUOTED = re.compile(r"[\"“*]*can ?not request changes on your own pull request\.?[\"”*]*|\brequest changes on your own\b", I)


def _clean(s):
    s = QUOTED.sub(" ", s)
    s = PASTBLOCK.sub(" priorresolved ", s)
    s = PRIOR.sub(" priorresolved ", s)
    s = HOLDDRAFT.sub(" ", s)
    return s


def _hits(pats, s, flags=0):
    for p in pats:
        m = re.search(p, s, I)
        if m:
            return m
    return None


def classify(zone, weak=True):
    """Classify one stretch of text: block / conditional / approve / None."""
    z = _clean(zone)
    nb = NEG.sub(" noblock ", z)
    b = _hits(P_BLOCK, nb)
    c = _hits(P_COND, nb)
    a = _hits(P_APPROVE, z) or (_hits(P_WEAK, z) if weak else None)
    ci = bool(CI.search(z))
    if b:
        go = re.search(r"\b(?:source|code|design|content|docs?)(?:[/ ]\w+)? GO\b|\bGO (?:on|for) (?:the )?(?:source|code|content)|\bGO\b", z)
        onlyhold = re.search(r"\bHOLD\b|\bnot (?:yet )?merge|\bnot merge", b.group(0)) is not None
        if go and (onlyhold or b.re.pattern.startswith(r"\b(?:do not")):
            if ci and not NONCI_ORDER.search(z) and not re.search(r"\[P[0-3]\]|finding|defect|collision|regression", nb, I):
                return "approve", True
            return ("conditional" if PROCEDURAL.search(z) else "block"), ci
        return "block", ci
    if c:
        if ci and not re.search(r"\b(?:fixed|addressed|resolved|answered|changed|I['’]d want|with changes|with conditions?)\b", c.group(0), I) and not NONCI_ORDER.search(z):
            return "approve", True
        return "conditional", ci
    if a:
        if NONCI_ORDER.search(z) and re.search(r"\b(?:only|must|do not|not before|hold)\b", z, I):
            return "conditional", ci
        return "approve", ci
    return None, ci


# ---- round 2: an approval in the opening can carry its condition later in the text
COND_BODY = [
    r"\bHOLD on (?:merge|integration|landing|promotion|activation)\b",
    r"\bone (?:P\d|\w+) to fix before\b|\bwill not merge (?:it|this) before\b|\brequires an additional (?:revision|change|fix)\b",
    r"\b(?:needs?|requires?|waits? (?:for|on)|pending|subject to|awaits?|with|after|until)\b[^.\n]{0,50}\b(?:dp|operator|escalation|governed|governance|human)(?:['’]s)?\b[^.\n]{0,40}\b(?:yes|approval|go\b|go-ahead|authori[sz]ation|ruling|decision)",
    r"\bdp['’]s (?:explicit )?(?:yes|go\b|approval|go-ahead)",
    r"\b(?:approv\w+|GO|merge|MERGE-OK|concur)\b[^.\n]{0,20}\bwith (?:\w+ ){0,3}(?:changes?|fix(?:es)?|conditions?|asks?|requests?)\b",
    r"\bconditional on\b|\bconditional (?:\w+ )?(?:GO|approval)\b|\bon condition\b",
    r"\bHOLD (?:is |stays |remains |stands |unchanged|until|pending|for)\b|\b(?:remains|stays|still) (?:on |a |in )?(?:HOLD|HELD|draft)\b",
    r"\bmerge (?:them |these |it )?in (?:that|this|stack|the stated) order\b|\b(?:merge|land)s? (?:only )?(?:after|behind) (?:#\d+|that|its parent|the parent)|\b#\d+ (?:must|should|has to|needs to) (?:merge|land|go) first\b",
    r"\b(?:must|should|needs? to|has to|have to)\b[^.\n]{0,70}\bbefore (?:it |this |the )?(?:\w+ )?(?:merg|land|promot|appl|activ)\w*",
    r"\b(?:I['’]d|I would) (?:still )?(?:want|like|ask|fix|add|do|require|change)\b[^.\n]{0,80}\bbefore\b",
    r"\b(?:do not|don['’]t|not to be|must not be) (?:merge|apply|applied|promote|convert|activate|deploy)\w*\b[^.\n]{0,40}\b(?:until|before|without|on this)\b",
    r"\bplease (?:fix|add|rebase|update|change|correct|regenerate|re-?cut|refresh|merge main)\b[^.\n]{0,90}\b(?:before|then|first|and (?:I|rerun))\b",
]
SKIP_SENT = re.compile(r"\b(?:non-?blocking|not blocking|nit\b|nits\b|follow-?ups?|later pr|separate pr|not this pr|out of scope|optional|already (?:has|have|been|given)|was (?:given|granted)|"
                       r"has (?:since )?(?:been )?(?:approved|given|granted|cleared)|is (?:now )?(?:met|satisfied|cleared|resolved)|would have)\b", I)


def body_condition(body):
    t = _clean(re.sub(r"```.*?```", " ", body, flags=re.S))
    for sent in re.split(r"(?<=[.!?;])\s+|\n+", t):
        if SKIP_SENT.search(sent):
            continue
        if CI.search(sent) and not re.search(r"\b(?:dp|operator|human|escalation|governed|approval|parent|stack\w*|#\d+)\b", sent, I):
            continue
        for q in COND_BODY:
            fl = 0 if q.startswith(r"\bHOLD") else I
            if re.search(q, sent, fl):
                return True
    return False


VLINE = re.compile(r"(?:^|[.!?)\]|;—–-]\s*|\b(?:my|final|so|the) )(?:verdict|disposition|recommendation)\s*(?:\([^)]{0,40}\))?\s*(?:(?:is|stays|stands|holds|remains|unchanged)\b\s*)?(?:[:—–-]+|(?<=is )|(?<=stays )|(?<=remains ))\s*(.{3,400})", I)


def verdict_of(body):
    """-> (verdict, zone, ci_wait). verdict in approve, conditional, block, none."""
    v, zone, ci = _verdict_of(body)
    if v != "approve":
        return v, zone, ci
    ls = [strip_md(l) for l in lines_of(body)]
    op = " ".join(ls[:2])[:700]
    strong = _hits(P_APPROVE, _clean(op)) or zone == "verdict-line"
    if not strong and not re.search(r"\b(?:re-?review|review|re-?check|verified at|reproduced)\b", op, I):
        if zone == "opening":
            return "none", "weak-only", ci
    last = [l for l in ls[-4:] if not re.match(r"^(?:—|–|--|-)\s*%s\b" % NAME, l, I)]
    if len(ls) > 2 and last:
        z = NEG.sub(" ", _clean(last[-1][-420:]))
        if re.search(r"\b(?:narrow |remaining |one )?HOLD (?:now|on|for|at)\b|\b(?:do not|don't) merge\b|\bchanges (?:needed|requested)\b|\bverdict is (?:changes|hold|block)", z):
            return ("conditional" if strong and re.search(r"\b(?:GO|MERGE|APPROVED?)\b", _clean(op)) else "block"), "closing-override", ci
    if body_condition(body):
        return "conditional", "body-condition", ci
    return v, zone, ci


def _verdict_of(body):
    ls = [strip_md(l) for l in lines_of(body)]
    ls = [l for l in ls if l and not re.search(r"generated with \[?claude code|^co-authored-by|^(?:acting_on|thread|head|reviewer)\s*:|^-{3,}$", l, I)]
    if not ls:
        return "none", None, False
    if NOT_REVIEW.search(ls[0]) and not re.search(r"\breview\b.{0,60}\bverdict\b", ls[0], I):
        return "none", "not-review", False
    if re.search(r"^\S+: all (?:\d+|ten) (?:required |hosted )*checks", ls[0]):
        return "none", "ci-status", False
    if re.search(r"\b(?:READY FOR FINAL REVIEW|NEEDS DECISION)\b|^review fixes pushed|\b(?:fix|merge|integration) (?:pushed|published) at\b", ls[0]):
        return "none", "integrator", False
    head = ls[0][:420]
    ov, oc = classify(head)
    if ov == "block" and re.search(r"\b(?:HOLD|REQUEST[_ ]?CHANGES|CHANGES REQUESTED|NO-GO)\b", _clean(head)):
        return "block", "opening", oc
    for i, l in enumerate(ls):
        m = VLINE.search(l[:600])
        if m and not re.search(r"\b(?:prior|previous|earlier|stands from)\b", l[:m.start(1)], I):
            txt = m.group(1) if len(m.group(1)) > 12 or i + 1 >= len(ls) else m.group(1) + " " + ls[i + 1][:300]
            one = re.split(r"(?<=[.!?])\s", txt, maxsplit=1)[0][:220]
            v, ci = classify("verdict: " + one)
            if not v:
                v, ci = classify("verdict: " + txt[:400])
            if v and not (i > 0 and ov == "block" and v != "block" and not re.search(r"\bverdict\b", l, I)):
                return v, "verdict-line", ci
    v, ci = ov, oc
    if v:
        return v, "opening", ci
    tail = [l for l in ls[1:] if not re.match(r"^(?:—|–|--|-)\s*%s\b" % NAME, l, I)]
    second = " ".join(tail[:2])[:420]
    last = tail[-1][-420:] if tail else ""
    v2, c2 = classify(last, weak=False)
    v1, c1 = classify(second, weak=False)
    if v2 == "block" or v1 == "block":
        return "block", "second/closing", c1 or c2
    if v2:
        return v2, "closing", c2
    if v1:
        return v1, "second", c1
    return "none", None, False
