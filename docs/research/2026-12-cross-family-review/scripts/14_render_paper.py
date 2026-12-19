#!/usr/bin/env python3
"""paper_template.md.tmpl + result files -> paper.md. Every {{...}} is an expression over the result files.
Also lists digits that appear in the template outside placeholders, so hand-written numbers can be checked."""
import csv, json, os, re, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import DATA, ROOT


class D(dict):
    def __getattr__(self, k):
        return self[k]


def J(n):
    return json.load(open(os.path.join(DATA, n)), object_hook=D)


R, E, RS, OV, V1, V2, V3 = (J(x) for x in ("results.json", "explore.json", "read_set.json", "outcome_validation.json", "validation_r1.json", "validation_r2.json", "validation_r3.json"))
M = "−"
AF = J("author_family.json")
SL = J("second_labeller.json")
sg = lambda s: s.replace("-", M)
n = lambda x: sg("{:,}".format(int(round(x))))
pct = lambda x: "{:.1f}%".format(100 * x)
pts = lambda x: sg("{:.1f}".format(100 * x))
ptsci = lambda c: "%s to %s" % (pts(c[0]), pts(c[1]))
pctci = lambda c: "%s to %s" % (pct(c[0]), pct(c[1]))
k = lambda x: sg("{:.2f}".format(x))
kci = lambda c: "%s to %s" % (k(c[0]), k(c[1]))
fam = lambda s: dict(map(tuple, R.pair_families)).get(s, 0)
repo = lambda r, t: dict(map(tuple, R.pair_repo)).get(r + ":" + t, 0)
vb = lambda f: E.read_verdicts_by_family[f].block / sum(E.read_verdicts_by_family[f].values())


def t3():
    out = []
    for f, nm in (("claude", "Claude"), ("gpt", "GPT"), ("kimi", "Kimi")):
        b = R.blocks_family[f]
        out.append("| %s | %s | %s | %s | %s | %s | %s | %s (%s) | %s to %s |" % (nm, n(b.blocks), n(b.acted), b.changed_unlinked, b.rejected, b.merged_unchanged, b.unresolved, pct(b.real), pctci(b.real_ci), pct(b.real_low), pct(b.real_high)))
    return "\n".join(out)


AD, AL = AF.cells.dis, AF.cells.lone
cut = lambda name, m="dis": AF.cuts[name][m]


def t4():
    out = []
    for i, nm, g in ((0, "Claude", "gap_claude"), (2, "Kimi", "gap_kimi")):
        for c, m in ((AD, "Different verdicts"), (AL, "One seat alone made an acted-on block")):
            out.append("| %s | %s | %s (%d of %d) | %s (%d of %d) | %s (%s) |" % (nm, m, pct(c.hits[i] / c.n[i]), c.hits[i], c.n[i], pct(c.hits[i + 1] / c.n[i + 1]), c.hits[i + 1], c.n[i + 1], pts(c[g].v), ptsci(c[g].ci)))
    return "\n".join(out)


vers = sorted({v for b, l in E.claude_models_since_oct_by_branch.items() if b not in ("kimi", "codex", "gpt", "nova") for v in l if re.search(r"\d", v)})
env = dict(R=R, E=E, RS=RS, OV=OV, V1=V1, V2=V2, V3=V3, C=R.counts, P=R.primary, L=R.least_influence, LO=E.low, RU=R.sensitivity.rule_verdicts, ER=E.rule, SN=R.sensitivity, IN=R.influence, SE=R.seat_expected,
           BF=R.blocks_family, BA=R.blocks_all, BR=R.blocks_read_family, AU=R.blocks_author_rel, DI=R.direction, S2=E.second_after_pass["all"], SH=E.second_after_pass.repo_hestia, AR=E.authored_reviewed, SF=E.seat_first_share,
           PL=E.placebo, n=n, pct=pct, pts=pts, ptsci=ptsci, pctci=pctci, k=k, kci=kci, fam=fam, repo=repo, vb=vb, t3=t3, date="2026-12-15",
           repos=R.counts.repos, AF=AF, SL=SL, S3=SL.three_class, S2B=SL.block_or_not, SD=SL.second_minus_first_severity, SP=SL.substituted.pairs_result, FB=AF.block_rates, AD=AD, AL=AL, cut=cut, t4=t4,
           fetch=max(p["created"] for p in csv.DictReader(open(os.path.join(DATA, "prs.csv"))) if len(p["created"]) > 7)[:10],
           claude_versions=", ".join(vers[:-1]) + " and " + vers[-1])
T = open(os.path.join(ROOT, "paper_template.md.tmpl")).read()
out = re.sub(r"\{\{(.+?)\}\}", lambda m: str(eval(m.group(1), env)), T)
assert "{{" not in out
open(os.path.join(ROOT, "paper.md"), "w").write(out)
body = out.split("## References")[0]
print("words, abstract to section 8:", len(re.sub(r"\|.*\||!\[.*?\]\(.*?\)", " ", body[body.index("## Abstract"):]).split()))
# checks on claims made in words
loo = R.leave_one_seat_out
print("main: every leave-one-out interval includes zero:", all(d["diff_dis_ci"][0] < 0 < d["diff_dis_ci"][1] for d in loo.values()))
print("lone catches: every leave-one-out interval includes zero:", all(d["diff_lone_ci"][0] < 0 < d["diff_lone_ci"][1] for d in loo.values()))
d = SL.second_minus_first_severity.difference.ci
print("D11 rules: kappa band", "0.60+" if SL.three_class["all"].weighted.kappa >= .6 else "0.40-0.60" if SL.three_class["all"].weighted.kappa >= .4 else "<0.40", "| strictness interval excludes zero:", d[0] * d[1] > 0,
      "| question 1 sign kept:", SL.substituted.pairs_result.diff_dis > 0, "| interval still includes zero:", SL.substituted.pairs_result.diff_dis_ci[0] < 0)
print("interval excludes 19.1:", R.primary.diff_dis_ci[1] < 0.191)
if "--digits" in sys.argv:
    t = re.sub(r"\{\{.+?\}\}", "", T).split("## References")[0]
    for l in t.splitlines():
        d = re.findall(r"(?<![\w./`-])\d[\d,.]*%?", l)
        if d:
            print(d, "|", l[:90])
