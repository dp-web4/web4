# Analysis plan

Written 2026-12-15, before any result was computed. This file is not edited after its first commit. Every departure goes in `deviations.md` and is reported in the paper.

## 0. What was looked at before writing this plan

Format only, no tallies of verdicts by family and no outcomes:

- the first 350 and last 160 characters of every comment and review on the 14 most recent merged hestia PRs;
- 45 random items (seed 1) from the part of hestia cached so far (PRs 1 to about 330), shown in part;
- counts of signature strings, commit trailers, branch prefixes and first lines over the cached parts of hestia, 4-life, 4-lab and 4-hub;
- public documents in hestia, web4 and 4-life, searched for statements tying a seat name to a model vendor;
- the published summary of Larsen (2026-11-08), whose result is the hypothesis being carried over to a new setting.

I therefore know the general look of reviews by some seats (for example, that one seat writes "GO" and "HOLD" headings). I have not counted how often any seat or family blocks, disagrees, or is right.

## 1. Data

Every PR (open, closed, merged) in the public, non-fork repositories of `github.com/dp-web4` on the fetch date, with comments, reviews, inline review comments, commits, files, and merge, close, reopen and force-push events. Nothing from private repositories.

- **Item**: one PR comment, or one PR review with its inline comments appended.
- **Seat item**: an item posted from the shared `dp-web4` account. Items from bots and from other accounts are left out of the seat analysis and reported only as totals.

## 2. Definitions

**Seat.** The named agent that signed the item. Taken, in order, from: a trailing signature; a `Web4-Member:` line; a self-identification in the opening lines (such as "NOT-SAME review (X)", "X review of ...", "X:"). A mention of another seat is not a signature. Machine and tool are combined when both are stated. If there is no such evidence the seat is `unknown`. Style of writing is never used.

**Family.** The vendor lineage of the seat's model: Claude (Anthropic), GPT (OpenAI), Kimi (Moonshot), Gemini (Google), other, or unknown. Evidence grades:
- **A**: the signature itself names the model or the vendor's tool;
- **B**: a public document in the repos states the vendor for that seat name;
- **C**: the seat name alone does not say, but commits on that seat's own branches carry model trailers of one family in at least 95% of trailer-bearing commits, with at least 5 such commits;
- otherwise **unknown**. Never guessed.

Primary analyses use grades A, B and C. A sensitivity analysis uses A and B only.

**Author seat.** The seat that wrote the PR, from the PR body's signature, else the branch prefix, else commit trailers. Items by the author seat are replies, not reviews, and are excluded. If the author's family is known but the machine is not, an item by a seat of that family is kept only if the text itself says it is a review.

**Review.** A seat item, not by the author seat, that carries a verdict (below).

**Head.** The commit reviewed: (1) a commit hash in the text that matches a known commit of the PR, preferring one introduced by words such as "head" or "at"; else (2) for GitHub reviews, the commit GitHub recorded; else (3) for comments, the last commit dated before the comment (`inferred`). Primary analyses use (1) and (2). A sensitivity analysis adds (3).

**Verdict.**
- **approve**: the change may go in as it is. Includes "correct", "no findings", "concur", "GO once CI is green", and approval with notes marked non-blocking. Waiting only for automated checks to finish is flagged (`ci_wait`) but counted as approve. A sensitivity analysis counts it as conditional.
- **conditional**: approval that depends on a change, an answer, or an ordering step other than automated checks ("approve with changes", "GO after X is fixed", "source GO, do not merge before #N", "two items I'd want addressed before merge").
- **block**: the reviewer says this head should not go in because of something in the change ("HOLD" on a finding, "changes requested", "do not merge", "one blocking defect").
- **none**: no verdict can be read. Such items are excluded from pairs.

**One verdict per seat, PR and head.** The first verdict a seat gives at a head is primary, because it is the least affected by the thread. The last is used in a sensitivity analysis.

**Pair.** Two different seats with a verdict on the same head of the same PR. `same` if the families are equal, `cross` if not. If two items could be from the same seat (same family, and at least one does not state the machine), the pair is excluded from the primary analysis and counted.

**Influence.** For each pair: which came first, the gap in minutes, and whether the later item mentions the earlier one (names the seat or family, links to it, or uses wording such as "concur with", "prior review"). The **least-influence subset** is: no mention, and a gap of 60 minutes or less. A second subset uses no mention, any gap.

**Blocking review.** A review with the verdict `block`. This is the unit for questions 2 and 3, not the individual finding, because reviews list findings in too many forms to split reliably by rule.

**Outcome of a blocking review** (a proxy for "real"), from events after it:
- `acted`: a new commit arrived on the PR after the review, and either a later item or commit message acknowledges the finding (fixed, addressed, accepted, taken, and similar), or the same seat later says it is resolved or gives a non-blocking verdict on a later head;
- `changed_unlinked`: a new commit arrived but nothing ties it to the finding;
- `rejected`: the reviewer withdrew the finding, or it was rebutted with no later change;
- `merged_unchanged`: the PR was merged with no new commit after the review;
- `unresolved`: none of these (still open, or closed without merge or change).

"Real" in the paper means `acted`. This shows that a finding was acted on, not that it was correct.

## 3. Primary measures

1. **Disagreement.** Share of pairs with different verdicts (three classes: approve, conditional, block), cross minus same, over all primary pairs. Chance-corrected agreement as Fleiss' kappa from pooled verdict proportions, computed the same way as Larsen so that the two can be set side by side.
2. **Real findings.** For each family, `acted` / (`acted` + `changed_unlinked` + `rejected` + `merged_unchanged`). `unresolved` is excluded, and bounds are given with all of it counted as real and none of it counted as real.
3. **Catches.** A *lone real catch* is a pair in which exactly one seat blocks and that block's outcome is `acted`. Measure: lone real catches per pair, cross minus same; and the cross share of lone real catches compared with the cross share of all pairs.

Secondary: block versus not-block disagreement; approve-versus-block clashes; block rate by seat and family; by direction (which family found, which family passed).

## 4. Statistics

- Percentages always with counts. 95% intervals from 4,000 bootstrap resamples of whole PRs (seed 20261215), percentile method.
- Effective sample size: n divided by the design effect (bootstrap variance over simple binomial variance), plus the number of distinct PRs and heads.
- **Seat adjustment**, because a few seats may carry everything: (a) leave-one-seat-out for each primary measure; (b) observed disagreement against the disagreement expected if each seat kept its own verdict rates and judged independently, for same and cross; (c) a logistic model of disagreement with a term for each seat and one term for cross, lightly penalized, with a PR-clustered bootstrap interval.
- **Within-head comparison**: heads that have at least one same pair and one cross pair, comparing the two on the same head.
- PR mix: repo, size, documentation-only or code, and draft or hold, by family; and the primary measure within strata.
- No causal wording.

**How results will be worded.** A difference is called supported only if its interval excludes zero *and* it keeps its sign with an interval excluding zero in every leave-one-seat-out run that still has at least 30 pairs of each type. If it holds overall but fails that test, the paper says it depends on the named seat. If the interval includes zero, the paper says the study did not find a difference. Families with fewer than 20 resolved blocking reviews get counts and an interval but no ranking. Fewer than 50 pairs of either type is called underpowered in the text.

## 5. Labels and validation

- Rules are written in `scripts/`, tuned on a development sample of PRs, and then frozen in a commit.
- **Validation sample**: at least 200 items from PRs not in the development sample: half drawn at random from all seat items, half drawn at random from items that enter pairs. The labeller reads the text and is not shown the rules or their output. Reported for each half: agreement and Cohen's kappa for seat, family, head and verdict.
- Pass marks, set now: seat 95% agreement, head 90%, verdict kappa 0.75, in the pair half. If a mark is missed, the rules are improved on fresh development items and validated again on fresh validation items. All rounds are reported.
- **Outcome sample**: at least 100 blocking reviews drawn at random, labelled by reading what followed: was the finding confirmed, refuted, or not determinable. The proxy's error is reported.
- The labeller is an AI model of one of the families studied (Claude). Samples are shipped so others can relabel.

## 6. Ambiguity

When a rule cannot decide, the item gets `unknown` or `none` and leaves the analysis. Counts at each exclusion step are reported. No item is reassigned by hand after validation.

## 7. What would count against the hypothesis

- Cross-family pairs disagree no more than same-family pairs, or only because one seat blocks often.
- Families differ little in how often their blocks are acted on.
- Lone real catches are no more common in cross-family pairs than in same-family pairs.

Each of these would be reported in the abstract.
