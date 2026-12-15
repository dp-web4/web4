# Do AI reviewers from different model families catch more? {{n(C.prs)}} pull requests from one organization

Dennis Palatov

*Preprint, {{date}}. Not peer reviewed. The analysis and the text were produced with an AI model (Claude Opus 5.5, Anthropic); see "Use of AI" at the end. Paper and data: CC BY 4.0. Code: MIT.*

## Abstract

Teams that let AI agents review each other's code often pair models from different vendors, expecting them to miss different things. We tested this on the public pull requests (PRs) of one organization whose code is written and reviewed largely by AI agents. We collected {{n(C.prs)}} PRs from {{repos}} repositories and found {{n(P.n_cross + P.n_same)}} cases in which two named agents judged the same commit. Almost all were either a Claude and a GPT agent ({{n(fam("claude+gpt"))}} pairs) or two Claude agents ({{n(fam("claude+claude"))}} pairs).

Pairs from different families gave different verdicts {{pct(P.cross_dis)}} of the time and pairs from the same family {{pct(P.same_dis)}}, a difference of {{pts(P.diff_dis)}} points (95% interval {{ptsci(P.diff_dis_ci)}}). Agreement beyond chance was the same (kappa {{k(P.cross_kappa)}} and {{k(P.same_kappa)}}). One agent alone raised a blocking finding that was later acted on in {{pct(P.cross_lone)}} of cross-family pairs and {{pct(P.same_lone)}} of same-family pairs. We therefore did not find that cross-family review caught more. Blocking findings by Claude and GPT agents were acted on at the same rate ({{pct(BF.claude.real)}} and {{pct(BF.gpt.real)}}).

Two results complicate this. Our planned automatic labels, which failed their accuracy check, gave a larger gap of {{pts(RU.diff_dis)}} points ({{ptsci(RU.diff_dis_ci)}}). And among the {{n(L.n_cross + L.n_same)}} pairs with the least sign that the second reviewer had read the first, cross-family pairs disagreed far more often ({{pct(L.cross_dis)}} against {{pct(L.same_dis)}}). Both gaps shrink to a few points when one GPT agent is left out. The study is observational, its reviewers were not blind to each other, and "acted on" does not mean "correct". Claude models labelled the verdicts. A Kimi model that relabelled a sample broadly agreed (kappa {{k(S3.all.weighted.kappa)}}), but compared with it, the Claude labellers were more lenient on GPT's reviews than on Claude's. That difference largely disappears without 11 reviews with split verdicts, for which the two had different instructions.

## 1. Introduction

If two reviewers tend to make the same mistakes, the second adds little. This is the argument for mixing AI models from different vendors: a model trained elsewhere may notice what the first one missed. The argument is plausible, but most of the evidence for it concerns disagreement, and disagreement is not the same as catching real problems.

Larsen (2026) measured disagreement in one organization's AI "juries". Seats on different providers' models disagreed in 41.9% of pairs, against 22.8% for seats on the same provider's model. The paper states its limits plainly: "We measured disagreement, not accuracy". Most roles in those juries also ran mainly on one provider's model, so provider and role could not be separated.

We had access to a different kind of record: public PRs in which AI agents share the role of code reviewer, often judge the same commit, and leave a trail showing what happened next. We asked three questions.

1. **Disagreement.** When two agents review the same commit, how often do their verdicts differ, for pairs from the same model family and pairs from different families?
2. **Real findings.** How many of each family's blocking findings were real, judged by what happened next?
3. **Catches.** When only one of two reviewers raised a blocking finding that proved real, was that reviewer more often from another family than the one who missed it?

## 2. Related work

**Agreement and shared errors between models.** Kim et al. (2025) compared more than 350 language models and found that on one leaderboard, models agree 60% of the time when both are wrong. Sharing a provider was associated with more shared errors, but large, accurate models had highly correlated errors even across providers. Hossain et al. (2026) estimated that ten AI judges carried about as much information as 3.5 independent ones, with stronger dependence among the most accurate judges, including judges from different providers. Vishwarupe et al. (2026) found two judges that agreed closely with each other but poorly with human coders. High agreement is therefore weak evidence of correctness, and a different vendor is no guarantee of different errors.

**Code review.** Stone (2026) is closest to our third question. Using 154 confirmed issues in 18 artifacts from one team, the study found that 56.5% were found by exactly one model, and that adding a second provider raised expected coverage from 33.6% to 57.1%. It advises that a review by the same model adds less, but it gives no measured rate for a second reviewer from the *same* family. Our data has that comparison. Zeng et al. (2025) report that combining several reviews improves automated review on a benchmark of 1,000 PRs. Selvanayagam and Ghaleb (2026) counted 248,641 AI-written GitHub PRs that had also been reviewed by an AI, 45,269 of them by a different product. Sun et al. (2025) studied whether AI review comments lead to code changes across 178 repositories, and found that this varies widely. We use a similar signal.

**Independent versions of software.** Knight and Leveson (1986) had 27 versions of a program written independently and found that they failed together substantially more often than independence predicts. Ron et al. (2026) repeated the idea with 48 versions written by AI agents and again found substantial shared failures, although majority voting still reduced failures.

## 3. Setting

**The record.** The repositories belong to one GitHub account, `dp-web4`, and are public. The work is done by AI agents running in several vendors' tools on several machines. We call each named agent a *seat*. A seat's name usually gives a machine, a tool, or both: `mcnugget-claude` is a Claude agent on a machine called McNugget, and `NOVA` is a GPT agent. Seats post through one shared GitHub account, as the repositories document [P1]. Many of them sign their text, and we relied on those signatures.

**One principal.** All the seats work for one person. They may differ as judges, but they share instructions, goals and an employer. **This study says nothing about independence between organizations.**

**The review rule.** The repositories use the term NOT-SAME for a reviewer who "is not the proposer/actor whose decision is being reviewed" [P2]. The rule is a convention and does not require a different model family. This is why the record contains both kinds of pair.

**Model family.** We grouped seats by the vendor of their model: Claude (Anthropic), GPT (OpenAI), Kimi (Moonshot), and a few small local models. Public documents identify Nova as GPT [P3] and Codex as OpenAI's command-line tool [P4]. One public document also says that "codex and GPT are one entity" [P5], so we never counted a pair made of a seat signed only "GPT" and another GPT seat. For seats named only by machine, we used the model names in commit trailers on their own branches, and assigned a family only when at least 95% agreed. Family was never guessed from writing style.

**"Same family" is not "same model".** Since October 2026, commit trailers on the Claude seats' branches name {{claude_versions}}. Same-family pairs may therefore be two different Claude models. GPT and Kimi seats rarely record a model version, so we cannot say which versions reviewed.

**How far the role is really shared.** Every seat here acts as a code reviewer, which reduces the main confound in Larsen's data. The roles are still not identical. Nova wrote {{AR.nova.authored}} of the PRs in our data and reviewed {{AR.nova.reviewed}}. In December 2026 it described its work as handling reviews and merges only [P6]. It came second in {{n(SF.nova.pairs - SF.nova.first)}} of its {{n(SF.nova.pairs)}} pairs, so it often acted as the last check before a merge. The Claude seats both write and review. Family and position in the queue are therefore partly tangled.

## 4. Method

**The plan came first.** We wrote definitions, measures and wording rules in `analysis-plan.md` and committed the file before computing any result. We had looked at the format of some reviews beforehand, and the plan lists what we saw. Departures are in `deviations.md`. The most important one is described below.

**Data.** On {{fetch}} we fetched every PR in the {{repos}} public, non-fork repositories, with comments, reviews, inline comments, commits and events: {{n(C.prs)}} PRs and {{n(C["items"] + C.items_on_external_prs)}} comments and reviews. We left out {{n(C.items_bot)}} items by bots, and everything on the {{n(C.prs_external_author)}} PRs opened by outside contributors. Of the {{n(C.items_shared)}} remaining items, {{n(R.role.unknown)}} ({{pct(R.role.unknown / C.items_shared)}}) carry no usable signature. They stay "unknown" and were not used.

**Verdicts.** We used the same three classes as Larsen.
- *Approve*: the change may go in as it is. Waiting only for automated checks still counts as approval.
- *Conditional*: approval that depends on a change, an answer, a permission or a merge order.
- *Block*: this commit should not go in, because of something in the change or its state.

**Pairs.** A pair is two different seats that judged the same commit of the same PR. We used each seat's first verdict on that commit, because it is the least affected by later discussion. An author commenting on their own PR does not count as a reviewer. We dropped {{n(R.pair_flow.ambiguous)}} pairs that might have been the same seat under two names, and {{n(R.pair_flow.inferred_head)}} in which the reviewed commit could only be inferred.

**Validation, and the main deviation.** We wrote rules to read the seat, the commit and the verdict from each text, and tested them against labels made by reading. The labellers saw neither the rules nor their output. The plan set pass marks in advance. Seat and commit passed in all three rounds. The three-class verdict did not (Table 1). We therefore stopped using the rules for verdicts, and had every text in the comparison set read instead: {{n(RS.labelled_items)}} labelled texts in all, including the validation samples. We made this decision before computing any result. The rules still chose which texts were read. In the validation samples, {{n(RS.rule_none_but_read.had_verdict)}} of the {{n(RS.rule_none_but_read.n)}} reviewer texts that the rules marked as having no verdict did have one, so some reviews are missing.

**Table 1. Rules against reading, on the items that enter pairs**

| Round | Texts | Seat agrees | Commit agrees | Verdict kappa, three classes | Kappa, block or not |
|---|---|---|---|---|---|
| Pass mark | | 95% | 90% | 0.75 | none set |
| 1 | {{V1.pair.n}} | {{pct(V1.pair.seat.share)}} | {{pct(V1.pair.head.share)}} | {{k(V1.pair.verdict.kappa)}} | {{k(V1.pair.block_vs_not.kappa)}} |
| 2 | {{V2.pair.n}} | {{pct(V2.pair.seat.share)}} | {{pct(V2.pair.head.share)}} | {{k(V2.pair.verdict.kappa)}} | {{k(V2.pair.block_vs_not.kappa)}} |
| 3 | {{V3.pair.n}} | {{pct(V3.pair.seat.share)}} | {{pct(V3.pair.head.share)}} | {{k(V3.pair.verdict.kappa)}} | {{k(V3.pair.block_vs_not.kappa)}} |

When {{RS.repeat_consistency.n}} texts were labelled a second time without the labeller knowing, the two labels matched in {{RS.repeat_consistency.agree}} (kappa {{k(RS.repeat_consistency.kappa)}}). This shows that the labelling is consistent, not that it is right, because all of these labellers were Claude models.

**A second labeller from another family.** A Kimi seat relabelled 100 of the {{n(sum(E.read_verdicts_by_family[f][v] for f in E.read_verdicts_by_family for v in E.read_verdicts_by_family[f]))}} verdicts behind the main comparison, plus 20 blocking reviews with what followed. It worked from masked texts and was told not to look at the first labels or our results until it had finished. We fixed what to report before its labels existed (D11 in `deviations.md`).

The two labels matched in {{S3.all.sample.agree}} of {{S3.all.sample.n}} texts. Weighted to the whole comparison set, agreement was {{pct(S3.all.weighted.share)}} and kappa {{k(S3.all.weighted.kappa)}} ({{kci(S3.all.weighted.kappa_ci)}}). **A labeller from another family broadly agrees.** For block or not, weighted kappa was {{k(S2B.all.weighted.kappa)}} ({{kci(S2B.all.weighted.kappa_ci)}}). Three-class kappa was {{k(S3.claude.weighted.kappa)}} on Claude's reviews ({{S3.claude.sample.agree}} of {{S3.claude.sample.n}} matched) and {{k(S3.gpt.weighted.kappa)}} on GPT's ({{S3.gpt.sample.agree}} of {{S3.gpt.sample.n}}). All {{S3.kimi.sample.n}} Kimi-written texts matched. No text was "approve" to one labeller and "block" to the other: {{SL.confusion_first_second["conditional>block"]}} of the {{S3.all.sample.n - S3.all.sample.agree}} differences were "conditional" to the first and "block" to Kimi.

Those differences were not spread evenly. Counting approve as 0, conditional as 1 and block as 2, Kimi was stricter than the Claude labellers by {{k(SD.gpt_texts.v)}} on GPT's reviews and {{k(SD.claude_texts.v)}} on Claude's. The gap between the two just excludes zero ({{k(SD.difference.v)}}, {{"{:.3f} to {:.3f}".format(*SD.difference.ci).replace("-", "−")}}). So we see no sign that Claude labellers were easier on Claude's reviews. Compared with Kimi, they read GPT's more mildly.

Our own instructions may explain this. Kimi's had a rule for split verdicts, such as "source GO, merge HOLD", which the first guide lacked (D12). Going by Kimi's notes, 11 texts were of that kind, {{SL.split_by_family.gpt.split}} of them by GPT. Without those 11, weighted kappa is {{k(SL.without_split["11"].three_class.weighted.kappa)}} and the gap {{k(SL.without_split["11"].strictness.difference.v)}} ({{kci(SL.without_split["11"].strictness.difference.ci)}}). Without 8 softer cases as well, they are {{k(SL.without_split["19"].three_class.weighted.kappa)}} and {{k(SL.without_split["19"].strictness.difference.v)}} ({{kci(SL.without_split["19"].strictness.difference.ci)}}).

With Kimi's labels in place of the first ones, the disagreement gap in section 5.2 becomes {{pts(SP.diff_dis)}} points ({{ptsci(SP.diff_dis_ci)}}) and the lone-catch gap in section 5.4 becomes {{pts(SP.diff_lone)}} ({{ptsci(SP.diff_lone_ci)}}). Few verdicts can change, so this is a weak test. A rough projection to the whole set gives a disagreement gap of {{pts(SL.projected.gap_median)}} points ({{ptsci(SL.projected.gap_interval)}}). On the 20 blocking reviews, Kimi agreed with the "acted on" proxy described next in {{SL.followup.match}} cases. It accepted all {{SL.followup.by_proxy["acted>acted_on"]}} that the proxy called acted on, and {{SL.followup.by_proxy["changed_unlinked>acted_on"] + SL.followup.by_proxy["rejected>acted_on"]}} of the 8 that it did not, so the proxy may undercount. Masking hid names but not style, so Kimi may have recognised some writers.

**"Real" findings.** We could not check every finding against the code. Instead we counted a blocking review as *acted on* if new commits followed it and either someone acknowledged the finding or the same seat later cleared it. Blocks on PRs that are still open, or that were closed with no further change, are *unresolved* and left out of the rates. This is a proxy, and we checked it in two ways.
- *By reading.* Labellers read {{n(OV.n)}} random blocking reviews and what followed them. Of the {{OV.acted_n}} genuine blocks that the proxy called acted on, {{OV.acted_label_acted}} ({{pct(OV.acted_precision)}}) were labelled the same way. For {{OV.truth_given_acted.confirmed}} of them ({{pct(OV.confirmed_given_acted)}}), someone other than the reviewer had reproduced the problem, agreed it was a defect, or seen a check fail because of it. For {{OV.truth_given_acted.accepted}}, the author had changed the code without saying whether the finding was right.
- *By placebo.* The same test marks {{pct(PL.approve.changed_and_ack / PL.approve.n)}} of *approvals* as "acted on", because PRs keep moving for other reasons. For blocks the figure is {{pct(PL.block.changed_and_ack / PL.block.n)}}. The signal is strong but has a background level.

**Influence.** Later reviewers could read earlier ones. For each pair we recorded the order, the time between the two reviews, and whether the second mentions the first. The "least sign of influence" subset, defined in the plan, has no mention and a gap of at most 60 minutes.

**Statistics.** Intervals are 95% percentile intervals from 4,000 bootstrap resamples of whole PRs, because pairs within a PR are not independent. Kappa is Fleiss' kappa from pooled verdict shares, as in Larsen. "Averaged within repositories" means that we took the difference inside each repository and weighted repositories by how many pairs of both kinds they hold. We recomputed each main measure with each seat left out in turn. By the plan's rule, we call a difference *supported* only if its interval excludes zero both overall and in every leave-one-seat-out run that still has at least 30 pairs of each type.

## 5. Results

### 5.1 The comparison set

There are {{n(P.n_cross)}} cross-family and {{n(P.n_same)}} same-family pairs, on {{n(P.heads)}} commits in {{n(P.prs)}} PRs, dated {{R.dates.first_pair}} to {{R.dates.last_pair}}. The study is mostly a comparison of Claude–GPT pairs with Claude–Claude pairs. Kimi appears in only {{n(fam("gpt+kimi") + fam("claude+kimi"))}} pairs, and there are only {{n(fam("gpt+gpt"))}} GPT–GPT pairs. Because pairs cluster within PRs, the effective sample sizes for disagreement are about {{n(P.neff_cross_dis)}} and {{n(P.neff_same_dis)}}.

The two kinds of pair come from different places. {{pct(repo("hestia", "cross") / P.n_cross)}} of cross-family pairs are in one repository, hestia, against {{pct(repo("hestia", "same") / P.n_same)}} of same-family pairs. Over all their reviews, the families saw similar PRs: the median size was {{n(R.mix.claude.median_size)}} changed lines for Claude and {{n(R.mix.gpt.median_size)}} for GPT, and {{pct(R.mix.claude.docs_share)}} and {{pct(R.mix.gpt.docs_share)}} of the PRs were documentation only.

### 5.2 Question 1: disagreement

Cross-family pairs disagreed in {{P.dis_cross_n}} of {{P.n_cross}} cases ({{pct(P.cross_dis)}}) and same-family pairs in {{P.dis_same_n}} of {{P.n_same}} ({{pct(P.same_dis)}}). The difference is {{pts(P.diff_dis)}} points, with an interval of {{ptsci(P.diff_dis_ci)}}. **We did not find a difference.** The interval includes zero, and it excludes a gap as large as Larsen's 19.1 points.

**Table 2. Cross-family and same-family pairs**

| Measure | Cross-family | Same family | Difference (95% interval) |
|---|---|---|---|
| Different verdicts | {{pct(P.cross_dis)}} | {{pct(P.same_dis)}} | {{pts(P.diff_dis)}} ({{ptsci(P.diff_dis_ci)}}) |
| One blocks, the other does not | {{pct(P.cross_blockdis)}} | {{pct(P.same_blockdis)}} | {{pts(P.diff_blockdis)}} ({{ptsci(P.diff_blockdis_ci)}}) |
| One approves, the other blocks | {{pct(P.cross_clash)}} | {{pct(P.same_clash)}} | {{pts(P.diff_clash)}} ({{ptsci(P.diff_clash_ci)}}) |
| Kappa, three classes | {{k(P.cross_kappa)}} | {{k(P.same_kappa)}} | {{k(P.diff_kappa)}} ({{kci(P.diff_kappa_ci)}}) |
| One seat alone made an acted-on block | {{pct(P.cross_lone)}} | {{pct(P.same_lone)}} | {{pts(P.diff_lone)}} ({{ptsci(P.diff_lone_ci)}}) |
| *For comparison, Larsen (2026):* different verdicts | 41.9% | 22.8% | 19.1 (17 to 22) |
| *Larsen:* kappa | 0.24 | 0.59 | |

Our cross-family rate is close to Larsen's. The difference lies in the same-family pairs, which disagreed much more here than in his data.

Three adjustments point the same way.
- *Repository.* Averaged within repositories, the difference is {{pts(E.repo_stratified.dis.v)}} points ({{ptsci(E.repo_stratified.dis.ci)}}).
- *Same commit.* On the {{R.within_head.heads}} commits that had both kinds of pair, cross-family pairs disagreed in {{pct(R.within_head.cross_dis.v)}} of cases and same-family pairs in {{pct(R.within_head.same_dis.v)}}.
- *Seats' habits.* Some seats block more than others, which produces disagreement by itself. Measured against what each seat's own verdict rates would produce by chance, agreement was {{k(SE.cross_seat_kappa.v)}} for cross-family pairs and {{k(SE.same_seat_kappa.v)}} for same-family pairs. A model with a term for each seat gave an odds ratio for cross-family disagreement of {{k(R.logit_dis.odds_ratio)}} ({{kci(R.logit_dis.or_ci)}}).

![Figure 1. Dot plot. The cross-family and same-family disagreement rates are close in the main result and far apart in the subset with the least sign of influence. That gap closes when the Nova seat is left out.](figures/fig1-disagreement.png)

**Figure 1. Disagreement between two reviewers of the same commit.** Left: share of pairs with different verdicts. Right: the difference with its 95% interval. The dashed line marks the gap reported by Larsen (2026).

**The planned labels give a larger gap.** With the rule-based verdicts we had planned to use, the difference is {{pts(RU.diff_dis)}} points ({{ptsci(RU.diff_dis_ci)}}), which just excludes zero. We give this less weight, because those labels failed their accuracy check. It also fails the leave-one-seat-out rule: without Nova it falls to {{pts(ER.leave_one_seat_out.nova.diff_dis)}} points ({{ptsci(ER.leave_one_seat_out.nova.diff_dis_ci)}}). Averaged within repositories it is {{pts(ER.repo_stratified_dis.v)}} points ({{ptsci(ER.repo_stratified_dis.ci)}}). With the labels read from texts, the interval includes zero whichever seat is left out.

**Other planned checks.** The difference is {{pts(SN.grades_AB.diff_dis)}} points ({{ptsci(SN.grades_AB.diff_dis_ci)}}) without the seats whose family rests on commit trailers, {{pts(SN.last_verdict.diff_dis)}} ({{ptsci(SN.last_verdict.diff_dis_ci)}}) with each seat's last verdict instead of its first, {{pts(SN.ci_wait_as_conditional.diff_dis)}} ({{ptsci(SN.ci_wait_as_conditional.diff_dis_ci)}}) if waiting for automated checks counts as conditional, and {{pts(SN.not_held.diff_dis)}} ({{ptsci(SN.not_held.diff_dis_ci)}}) without draft and held PRs. It is {{pts(SN.repo_hestia.diff_dis)}} points in hestia and {{pts(SN.repo_SAGE.diff_dis)}} in SAGE, and both intervals include zero. One check does exclude zero: adding reviews whose commit had to be inferred gives {{pts(SN.with_inferred_heads.diff_dis)}} points ({{ptsci(SN.with_inferred_heads.diff_dis_ci)}}). That run uses the rule-based verdicts, because those extra texts were not read, and some of its pairs may not concern the same commit.

**Pairs with the least sign of influence look different.** Reviews here were far from blind. The second review mentions the first in {{pct(IN.mention_cross)}} of cross-family and {{pct(IN.mention_same)}} of same-family pairs. The median gap was {{n(IN.gap_median_cross)}} minutes for cross-family pairs and {{n(IN.gap_median_same)}} for same-family pairs. In the subset with no mention and a short gap, cross-family pairs disagreed in {{L.dis_cross_n}} of {{L.n_cross}} cases ({{pct(L.cross_dis)}}) and same-family pairs in {{L.dis_same_n}} of {{L.n_same}} ({{pct(L.same_dis)}}). That is a difference of {{pts(L.diff_dis)}} points ({{ptsci(L.diff_dis_ci)}}), and it remains when averaged within repositories ({{pts(LO.repo_stratified_dis.v)}} points, {{ptsci(LO.repo_stratified_dis.ci)}}).

This is the strongest sign of a family effect in the data, and it is what one would expect if reading an earlier review pulls the second reviewer towards it. It does not meet our rule for a supported difference. Without the McNugget seat it is {{pts(LO.leave_one_seat_out["mcnugget-claude"].diff_dis)}} points ({{ptsci(LO.leave_one_seat_out["mcnugget-claude"].diff_dis_ci)}}). Without Nova, only {{LO.leave_one_seat_out.nova.n_cross}} cross-family pairs are left, and the difference is {{pts(LO.leave_one_seat_out.nova.diff_dis)}} points. Much of the gap is between "approve" and "conditional": for blocking alone it is {{pts(L.diff_blockdis)}} points ({{ptsci(L.diff_blockdis_ci)}}). The result depends on named seats and deserves a direct test.

### 5.3 Question 2: were the findings real?

By the planned measure, {{BA.acted}} of {{n(BA.resolved)}} resolved blocking reviews were acted on ({{pct(BA.real)}}, interval {{pctci(BA.real_ci)}}). Claude and GPT did not differ: {{pct(BF.claude.real)}} and {{pct(BF.gpt.real)}}, a difference of {{pts(R.real_diff["claude-gpt"].v)}} points ({{ptsci(R.real_diff["claude-gpt"].ci)}}).

**Table 3. What happened after a blocking review**

| Family | Blocking reviews | Acted on | Changed, no link shown | Rejected or withdrawn | Merged unchanged | Unresolved | Acted on, of resolved | Range if unresolved count as not real or real |
|---|---|---|---|---|---|---|---|---|
{{t3()}}

Kimi's rate is lower, but this comparison is weak. The rules misread Kimi's reviews more often than the others: of {{RS.block_precision_by_family.kimi.rule_blocks}} Kimi reviews in the comparison set that the rules marked as blocking, only {{RS.block_precision_by_family.kimi.read_blocks}} were blocks when read. Among blocks confirmed by reading, the rates are {{pct(BR.claude.real)}} ({{BR.claude.acted}} of {{BR.claude.resolved}}) for Claude, {{pct(BR.gpt.real)}} ({{BR.gpt.acted}} of {{BR.gpt.resolved}}) for GPT and {{BR.kimi.acted}} of {{BR.kimi.resolved}} for Kimi.

![Figure 2. Dot plot of the acted-on share by family. Claude and GPT are equal under both label sets. Kimi's intervals are wide.](figures/fig2-acted-on.png)

**Figure 2. Share of resolved blocking reviews that were acted on,** with 95% intervals.

It made no visible difference whether reviewer and author came from the same family: {{pct(AU.same.real)}} of same-family blocks were acted on ({{AU.same.acted}} of {{AU.same.resolved}}) and {{pct(AU.cross.real)}} of cross-family blocks ({{AU.cross.acted}} of {{AU.cross.resolved}}).

These rates are high, and they should not be read as accuracy. In the sample we read, **not one blocking finding was clearly refuted** ({{OV.refuted_n}} of {{OV.n_used}}). Either the reviewers were rarely wrong, or AI authors rarely push back. Our data cannot separate the two.

### 5.4 Question 3: who catches what the other missed?

In {{P.lone_cross_n}} of {{P.n_cross}} cross-family pairs ({{pct(P.cross_lone)}}) and {{P.lone_same_n}} of {{P.n_same}} same-family pairs ({{pct(P.same_lone)}}), exactly one seat blocked and its finding was acted on. The difference is {{pts(P.diff_lone)}} points ({{ptsci(P.diff_lone_ci)}}). Put the other way round, {{pct(P.lone_cross_share)}} of these lone catches were in cross-family pairs, and so were {{pct(P.pair_cross_share)}} of all pairs. **A lone catch was no more likely in a cross-family pair.** The interval includes zero whichever seat is left out.

![Figure 3. Stacked bars. Lone catches are equally common in cross-family and same-family pairs. In cross-family pairs most were made by the GPT seat.](figures/fig3-lone-catches.png)

**Figure 3. Lone catches as a share of pairs,** by the family of the seat that made them.

The equal totals hide an imbalance. In Claude–GPT pairs, the GPT seat made {{DI["gpt>claude"].lone_real}} of the lone catches and the Claude seat {{DI["claude>gpt"].lone_real}}. Two things limit what this means. GPT seats blocked more often in general ({{pct(vb("gpt"))}} of their verdicts in the comparison set, against {{pct(vb("claude"))}} for Claude). And the GPT seat was usually the second to review, so it had the chance to catch what the first had missed more often than the reverse.

A check that we added after seeing these results asks a more practical question: if the first reviewer does not block, how often does a second reviewer then block with a finding that is acted on? The answer is {{pct(S2.cross.v)}} when the second is from another family ({{S2.caught_cross}} of {{S2.n_cross}}) and {{pct(S2.same.v)}} when it is from the same family ({{S2.caught_same}} of {{S2.n_same}}), a difference of {{pts(S2.diff.v)}} points ({{ptsci(S2.diff.ci)}}). Within hestia it is {{pct(SH.cross.v)}} and {{pct(SH.same.v)}}. **In this record, a second reviewer of either kind often caught something.**

### 5.5 Exploratory: does it matter who wrote the code?

**This analysis is post hoc.** A second analyst suggested it after the results above were known, when the cross-minus-same gap had already been cut in about {{AF.cuts_before.total}} ways. A search that wide turns up large gaps by chance. Read this section as a lead, not a finding.

Nearly all these PRs were written by a Claude or a Kimi seat, and the gap runs in opposite directions for the two.

**Table 4. Pairs by the family of the PR's author**

| PR written by | Measure | Cross-family | Same family | Gap (95% interval) |
|---|---|---|---|---|
{{t4()}}

The two disagreement gaps differ by {{pts(AD.interaction.v)}} points ({{ptsci(AD.interaction.ci)}}), and the two lone-catch gaps by {{pts(AL.interaction.v)}} ({{ptsci(AL.interaction.ci)}}). Cross-family pairs disagree equally often on both kinds of PR. The change is in the same-family pairs, which are nearly all two Claude seats: they mostly agree about Claude's code and often disagree about Kimi's. This holds when we compare the same two seats with themselves ({{pts(0 - AF.swing_same_seat_pair.same.dis.v)}} points more disagreement on Kimi's PRs, {{ptsci([0 - AF.swing_same_seat_pair.same.dis.ci[1], 0 - AF.swing_same_seat_pair.same.dis.ci[0]])}}).

**What it could mean.** On Claude's PRs, the author and both same-family reviewers share a model family. If they also share blind spots, the reviewers would agree with each other and miss the same things. On Kimi's PRs, neither reviewer shares the author's family. One detail fits this reading: when a Claude and a GPT seat reviewed the same commit, GPT alone made the catch in {{AF.who_catches.claude.gpt_alone}} of {{AF.who_catches.claude.pairs}} pairs on Claude's PRs and {{AF.who_catches.kimi.gpt_alone}} of {{AF.who_catches.kimi.pairs}} on Kimi's. Claude alone made it in {{AF.who_catches.claude.claude_alone}} and {{AF.who_catches.kimi.claude_alone}}. Stone (2026) had a few such cases. A Claude model reviewing Claude's code missed defects that others caught, but also found some that nobody else did.

**We tried to break it.** The difference kept its sign in all {{AF.cut_tally.n}} subsets we tried, but its interval excluded zero in only {{AF.cut_tally.excludes_zero}} (Figure 4).
- *Time.* In the earlier half of the pairs it falls to {{pts(cut("earlier half").interaction.v)}} points ({{ptsci(cut("earlier half").interaction.ci)}}).
- *One batch of PRs.* {{AF.kimi_prs.created_2026_11_21_or_22}} of the {{AF.kimi_prs.prs}} Kimi PRs were opened on two days, 21 and 22 November. Without PRs from those days it is {{pts(cut("without PRs opened 21-22 November").interaction.v)}} points ({{ptsci(cut("without PRs opened 21-22 November").interaction.ci)}}).
- *Few seats.* {{AF.seat_pair_rates["cbp-claude+mcnugget-claude"].kimi[1]}} of the {{AD.n[3]}} same-family pairs on Kimi's PRs are the same two Claude seats. Without one of them, `cbp-claude`, only {{cut("without cbp-claude").n[3]}} remain, and it is {{pts(cut("without cbp-claude").interaction.v)}} points ({{ptsci(cut("without cbp-claude").interaction.ci)}}).
- *Repository.* This can hardly be tested. Every Kimi PR here is in hestia, which has only {{cut("hestia only").n[1]}} same-family pairs on Claude's PRs. Within hestia it is {{pts(cut("hestia only").interaction.v)}} points ({{ptsci(cut("hestia only").interaction.ci)}}).
- *No repeat elsewhere.* In the few hestia reviews outside the comparison set and outside that batch, Claude reviewers were not clearly more lenient than GPT reviewers towards Claude's PRs ({{pts(FB.hestia_outside_set_without_batch.difference.v)}} points, {{ptsci(FB.hestia_outside_set_without_batch.difference.ci)}}).
- *Draft or held PRs, documentation PRs, Kimi reviewers, and Claude's commits on Kimi's PRs* make little difference.
- *Chance.* Shuffling the author label between PRs gives a difference this large with probability {{"{:.3f}".format(AF.permutation.dis.p)}}. That would not survive a correction for {{AF.cuts_before.total}} looks.

**Rival explanations.** Kimi's PRs may differ in kind or quality, and many came from one burst of work that other seats then reviewed in bulk. Most same-family pairs on Claude's PRs come from other repositories. We cannot separate these from a shared-family effect, and we make no causal claim.

![Figure 4. Interval plot. The difference between the two gaps is positive in every subset. Its interval includes zero without the two-day batch, in the earlier half, for smaller PRs and without the cbp-claude seat.](figures/fig4-author-family.png)

**Figure 4. How much the disagreement gap differs between Claude-written and Kimi-written PRs** (gap on Claude's PRs minus gap on Kimi's PRs), with 95% intervals. The right-hand column gives the smallest number of pairs in any of the four cells.

## 6. Limitations

1. **One principal and one organization.** All seats serve one person. Nothing here describes reviewers from different organizations.
2. **Not blind.** Second reviewers could read the first review, and about half of them mention it. That could hide a real difference between families, and the least-influenced pairs hint that it does.
3. **Claude labelled most of the data.** The main labels, the rules and this text were made by Claude models, and most reviews in the comparison set are by Claude. Models can favour their own output (Panickssery et al., 2024). A Kimi seat broadly agreed on a sample of 100 verdicts, and the sample showed no leniency towards Claude's reviews. It did show the Claude labellers reading GPT's reviews more mildly than Kimi did, mostly on split verdicts. The sample leaves out withheld PRs, its labeller had slightly different instructions, and both labellers are AI models. No person has checked the labels. They are shipped with the data so that others can redo them.
4. **"Acted on" is not "correct".** AI authors may accept wrong findings. The proxy also has a background rate, as the placebo shows.
5. **Really a Claude–GPT study.** Same-family pairs are nearly all Claude. We cannot tell "another family helps" from "Nova helps", or say anything about GPT–GPT or Kimi pairs.
6. **Mixed models within a family.** Same-family pairs may be different Claude versions on different machines. That may be why they disagree more than Larsen's.
7. **Reviewers were not assigned at random.** Which seat reviewed, when, and in which repository followed the needs of the work.
8. **Unsigned reviews.** {{pct(R.role.unknown / C.items_shared)}} of items could not be tied to a seat. If unsigned reviews differ from signed ones, our picture is skewed.
9. **Limited power.** The interval for the main difference spans about {{n((P.diff_dis_ci[1] - P.diff_dis_ci[0]) * 100)}} points. A modest family effect of a few points could exist and go unseen.
10. **Several comparisons.** The subset results are not corrected for the number of comparisons. The second-reviewer check, the placebo and the within-repository averages were added after the first results were seen, and section 5.5 is post hoc throughout.

## 7. Discussion

The simple version of the claim, that reviewers from different model families disagree more and therefore catch more, is not supported here. Claude–GPT pairs disagreed about as often as Larsen's cross-provider pairs, but so did pairs of Claude seats. One explanation is that in this setting the family label carries little of the difference between two reviewers. Two Claude seats may run different model versions on different operating systems, and may run different tests. Larsen's same-provider seats shared a single model per provider. We did not test this explanation.

The least-influenced pairs leave a second explanation open: families may differ when they judge separately and converge when the second can read the first. If so, the order of work matters as much as the mix of models, and a team that pays for a second family but lets it read the first review may lose part of what it paid for. Our evidence for this rests on {{L.n_cross}} cross-family pairs and mostly on one GPT seat.

The comparison may also depend on who wrote the code. In our exploratory analysis, two Claude reviewers agreed more about Claude's code than about Kimi's. Shared blind spots between author and reviewers would look like that, and so would one unusual batch of PRs. If the pattern were real, the useful question would be whether at least one reviewer differs from the *author*, not whether the reviewers differ from each other.

For practice, the steadier result is the plain one. After a first reviewer had passed a change, a second reviewer raised a blocking finding that was acted on in {{pct((S2.caught_cross + S2.caught_same) / (S2.n_cross + S2.n_same))}} of cases. We found no evidence that the second reviewer has to come from another vendor. We also did not show that it makes no difference.

A stronger test would vary the author's family as well as the reviewers'. It would have authors from several families do the same kinds of task, assign two reviewers to each commit at random (same model, same family with a different model, or different family), hide each review from the other until both are filed, and have the findings checked by people, or at least by models of several families. It would also plant known defects, because only then can misses be counted.

## 8. Reproducibility

The `scripts/` folder holds all code, with fixed random seeds. The paper, data and figures are licensed under CC BY 4.0 and the scripts under the MIT License. `scripts/run_all.py` rebuilds every table, figure and number in this paper from the files in `data/`. Rebuilding `data/` itself needs the raw GitHub data, which `scripts/01_fetch.py` fetches, and later edits on GitHub may change it slightly. `data/` holds derived rows only: repository, PR number, item URL, time, seat, family, commit, verdict and outcome, with no review text. {{n(C.prs_withheld)}} PRs carry opaque names instead of numbers, links and commits. They include every PR with a blocking review that is unresolved or that was followed by a merge without a later change. This only means that the files do not link straight to them. It is not anonymity: the PRs can be identified from public GitHub data, and most rows can be matched to their PR. Their rows are kept, so all counts still reproduce. The first labels are in `data/labels_*.csv` and the second labeller's in `data/second_labels.csv`. What each was told is in `scripts/label_guide.md` and `scripts/second_labeller_instructions.md`. Scripts fill in every result in the text.

**Use of AI.** Claude Opus 5.5 (Anthropic), working as an agent, designed the analysis, wrote the code, made the main labels through separate instances that did not see the rules, and wrote this text, at the request of Dennis Palatov (dp), who is also the principal of the agents studied. A Kimi seat (Moonshot), one of the agents studied, made the second set of labels. Its model version was not recorded. Other Claude agents recomputed the main numbers, suggested the analysis in section 5.5 and found the difference in instructions described in D12. The organization builds tools for AI agents and has an interest in the subject.

## References

- Hossain, E., Yousefi, N., & Lim, S.-N. (2026). *Agreement Overstates Evidence: Error Dependence in LLM Judge Consensus.* arXiv:2609.22512. https://arxiv.org/abs/2609.22512
- Kim, E., Garg, A., Peng, K., & Garg, N. (2025). *Correlated Errors in Large Language Models.* ICML 2025. arXiv:2506.07962. https://arxiv.org/abs/2506.07962
- Knight, J. C., & Leveson, N. G. (1986). An Experimental Evaluation of the Assumption of Independence in Multiversion Programming. *IEEE Transactions on Software Engineering*, 12(1), 96–109. Consulted through the abstract, as reproduced at https://www.kth.se/social/files/564df871f2765419e306178d/KnightLeveson.pdf
- Larsen, W. (2026, November 8). *Cross-provider AI juries.* ClickChain AI. https://clickchain.ai/research/cross-provider-ai-juries
- Panickssery, A., Bowman, S. R., & Feng, S. (2024). *LLM Evaluators Recognize and Favor Their Own Generations.* arXiv:2404.13076. https://arxiv.org/abs/2404.13076
- Ron, J., Baudry, B., & Monperrus, M. (2026). *N-Version Programming with Coding Agents.* arXiv:2606.20158. https://arxiv.org/abs/2606.20158
- Selvanayagam, N., & Ghaleb, T. A. (2026). *AI-to-AI Code Reviews of GitHub Pull Requests.* ESEM 2026. arXiv:2608.21311. https://arxiv.org/abs/2608.21311
- Stone, T. (2026). *A Single LLM Is an Incomplete Code Reviewer: Evidence that Independent Review by Multiple LLM Families Recovers Code Defects Any One Model Misses.* Zenodo, version 1. https://zenodo.org/records/20519585
- Sun, K., Kuang, H., Baltes, S., Zhou, X., Zhang, H., Ma, X., Rong, G., Shao, D., & Treude, C. (2025). *Does AI Code Review Lead to Code Changes? A Case Study of GitHub Actions.* arXiv:2508.18771. https://arxiv.org/abs/2508.18771
- Vishwarupe, V., Shadbolt, N., & Alwazae, M. M. (2026). *A Second Judge is Not a Second Opinion: Correlated Error and Silent Failure in LLM Verifiers.* NeurIPS 2026 workshop poster. https://neurips.cc/virtual/2026/172889
- Zeng, Z., et al. (2025). *SWR-Bench: Assessing LLM Performance in Real-World Code Review Comment Generation.* arXiv:2509.01494. https://arxiv.org/abs/2509.01494

Public repository documents:

- [P1] web4, `hub/docs/PRD_COLLABORATION_PLANE.md`. https://github.com/dp-web4/web4/blob/main/hub/docs/PRD_COLLABORATION_PLANE.md
- [P2] web4, `hub/docs/PRD_DEVILS_ADVOCATE_ROLE.md`. https://github.com/dp-web4/web4/blob/main/hub/docs/PRD_DEVILS_ADVOCATE_ROLE.md
- [P3] web4, `docs/strategy/cross-model-strategic-review-2026-02.md`. https://github.com/dp-web4/web4/blob/main/docs/strategy/cross-model-strategic-review-2026-02.md
- [P4] hestia, `plugins/codex/README.md`. https://github.com/dp-web4/hestia/blob/main/plugins/codex/README.md
- [P5] hestia, `docs/SPRINTS_APP.md`. https://github.com/dp-web4/hestia/blob/main/docs/SPRINTS_APP.md
- [P6] Nova, comment on hestia PR 1759, 2026-12-03. https://github.com/dp-web4/hestia/pull/1759#issuecomment-7388603582
