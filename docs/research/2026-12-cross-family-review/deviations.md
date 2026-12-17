# Deviations from analysis-plan.md

Entries in the order they were made. The plan itself is not edited.

## D1. Verdicts in the comparison set are read, not assigned by rule
Decided 2026-12-15, after three validation rounds and before any result (disagreement, outcome by family, or catches) had been computed.

The plan set a pass mark of kappa 0.75 for the verdict rule in the pair half of the validation sample. Seat, family and head passed in every round. The three-class verdict did not: about 0.56 in round 1, 0.70 in round 2 and 0.55 in round 3 (exact figures in `data/validation_r*.json`). Two further rounds of rule changes on development PRs did not fix it. The main errors were conditions stated late in an otherwise approving review, and posts by integrators that mention another seat's hold.

Rather than keep tuning or use labels that had failed, every item that could enter a pair (an item by an identified seat of known family, with a stated or recorded head, marked by the rules as carrying some verdict, on a head where at least two seats were so marked) was read by a blind labeller using the same written guide. The rules therefore only choose which texts are read.

- Primary results use the read verdicts.
- The planned rule-based version is also reported.
- Items the rules marked as having no verdict were not read. The validation rounds show how often that loses a real verdict.
- The labellers are Claude models, as the plan already says for the validation sample. That limitation now applies to the main result as well.

## D2. Round 3 of the validation sampled whole pairs
The plan describes samples of single items. Round 3 drew whole pairs from the validation PRs (60 cross-family and all 60 eligible same-family pairs), so that disagreement could also be estimated from labels alone. It contains no "all items" half.

## D3. PRs by outside contributors are left out of the dataset
The plan excluded items by outside accounts. The PRs themselves are also left out (count in `data/counts.json`), because their rows would point to named people.

## D4. Checks added after the first results were seen
Marked as added later in the paper: the second-reviewer check (how often a second reviewer blocks after the first did not), the placebo for the outcome proxy, averages within repositories, leave-one-seat-out inside the least-influence subset, and the robustness checks of the rule-based version.

## D5. Sensitivity run with inferred commits uses rule-based verdicts
Texts whose commit had to be inferred were not read, so this planned run could only be done with the rule-based verdicts.

## D6. Question 2 keeps the planned rule-based blocks
The planned measure covers every review the rules marked as blocking, in all repositories. Reading covered only the comparison set. The paper gives both. The outcome sample of 120 blocking reviews was drawn from the first version of the rules, from all PRs including development PRs. The outcome rule itself was never tuned. Three sampled reviews were on PRs by outside contributors and were dropped (D3).

## D7. Fewer bootstrap resamples for two secondary analyses
The comparison with each seat's own verdict rates uses 1,000 resamples and the logistic model 500, not 4,000, to keep run time modest. The main measures use 4,000.

## D8. Labellers' notes are not shipped
The labellers could add a short free-text note. Those notes were removed from the shipped files because a few hint at open weaknesses.

## D9. Post hoc analysis by the PR author's family
After the results were known and the paper was drafted, a second analyst (another Claude agent) recomputed the main numbers with separate code and suggested splitting the pairs by the family of the PR's author. It is exploratory. We reproduced it with our own code before reading theirs, then tried to break it. Section 5.5 of the paper reports both. It is not in the abstract, because its interval includes zero once one two-day batch of PRs is removed, and because it would not survive a correction for the number of ways the data had already been cut.

## D10. Published numbers are computed from the release data
To publish the data without a ready list of open objections, some PRs carry opaque names, and all rows are shuffled. Intervals depend slightly on row order, because the order decides which random draw each PR gets. To keep one set of numbers, the paper is now computed from the release data. Counts, percentages and kappas did not change. Interval ends moved by up to about two points.

## D11. A second labeller from another model family: what will be reported
Written 2026-12-15, after the main results were known and **before any label by the second labeller existed**. It answers the main weakness of D1: every verdict was read by Claude models.

**Sample.** A Kimi seat labels 120 texts from a written guide with the same definitions the first labellers used. *(Not quite true: see the correction in D12.)* It does not see the first labels or the results.
- *100 verdict texts*, drawn at random within nine groups (family of the writer: Claude, GPT, Kimi; first verdict: approve, conditional, block) from the 879 texts whose verdicts make up the main comparison. Only 9 are by Kimi, because few are available.
- *20 blocking reviews with what followed*, drawn from the blocks confirmed by reading: 12 the proxy called acted on, and 8 it did not.
- Texts on PRs whose identifiers are withheld are left out. Those PRs hold every unresolved block and every block that was merged unchanged, so the sample says nothing about those two outcomes.
- Every text carries a weight (group size in the whole comparison set over number sampled), so that results can be stated for the whole set. This assumes that texts on withheld PRs would be labelled like the others in their group.
- *Masking.* Names of agents, machines, models and vendors, and all links, are masked. Style is not. On the comparison set, a simple word-based classifier still guesses Claude or GPT correctly in 89% of texts after masking, against 91% before (50% is chance). The second labeller may therefore recognise writers, including itself.

**What will be reported, whatever the outcome**
1. Three-class agreement: raw share and Cohen's kappa, with 95% intervals from resampling PRs, for the sample and weighted to the whole set. "No verdict" counts as a disagreement. A version without those texts is also given.
2. The same for block or not.
3. Both, split by the family of the writer. The Kimi-written group is reported as counts only in the text.
4. Whether the second labeller is stricter than the first (approve 0, conditional 1, block 2), separately for Claude's and GPT's texts, with the difference between the two. This is the direct test of whether Claude labellers favoured Claude's reviews.
5. For the 20 blocks, how often the second labeller and the proxy agree, as counts.
6. Questions 1 to 3 with the second labels in place of the first ones where they exist. At most 100 of 879 verdicts can change, so this can only move the results a little, and the paper will say so.
7. A projection: the question 1 gap if the second labeller had read everything, drawing its verdicts from the error pattern in the sample. Random error pulls the two groups together, so this is reported as a rough guide.
8. The number of missing or invalid labels. They are dropped, not repaired.

**How it will be worded, decided now**
- The main results keep the first labels. They will not be swapped for whichever set looks better.
- Weighted three-class kappa of 0.60 or more: the paper says a labeller from another family broadly agrees. From 0.40 to 0.60: it says agreement is moderate, and the abstract says that the result depends on who labels. Below 0.40: the abstract says that the verdict labels are not reliable enough to support the main comparison.
- If the interval for the Claude-GPT difference in strictness (item 4) excludes zero, the abstract says so, with its direction.
- If the sign of the question 1 gap changes, or its interval stops including zero, in item 6, the abstract says so.
- The sample is too small to settle the question of real findings. Item 5 is described as a check, not a validation.

Code: `scripts/16_second_labeller.py`, tested on made-up labels only.

## D12. Correction to D11, and one sensitivity check
Written 2026-12-15, **after the second labeller's labels existed and before they were compared with anything**. Another agent seat noticed the gap, and the coordinating seat confirmed it. At this point the labels and their notes had been read, but they had not been joined to the key or to the first labels.

**Correction.** D11 says that the second labeller used the same definitions as the first. The definitions of approve, conditional and block are the same. The two tasks differed in other ways:
- *A rule for split verdicts.* The second labeller's instructions say that when a review gives a go-ahead on one part and a hold on another, the label should describe whether this version may go in now. The first labellers' guide has no such rule, although both guides list "source GO, do not merge before #N" as conditional. Several first labellers named split verdicts as hard, and said they used conditional when the hold was about order or permission and block when it rested on a finding.
- *What was shown.* The first labellers saw unmasked text, the PR's branch name and the end of its description. The second saw masked text and the title only.

The second labeller also named split verdicts as the main difficulty. It may therefore look stricter for a reason that has nothing to do with model family. If split verdicts are commoner in one family's reviews, that also biases D11 item 4.

**Nothing in D11 changes.** Its figures, cut-offs and wording rules apply to all 100 verdict texts.

**Added check.** D11 items 1, 2 and 4 are repeated twice: without 11 texts that Kimi's notes describe as a go-ahead on one part with a hold on another (T016 T023 T027 T035 T040 T049 T093 T101 T105 T114 T116, all labelled block), and without those and 8 softer cases (T006 T032 T038 T050 T051 T074 T094 T118). The list comes from Kimi's own notes. It was drawn up by another seat after the labels existed, without sight of the first labels or the key, and we checked it against the notes. Because the list was made from the second labels, removing these texts can shift agreement in either direction. The check is reported beside the D11 figures and **cannot be used to choose a better band or wording**.

**Already known from label counts alone.** Kimi marked 18 of the 20 follow-up texts as acted on, and the sample holds 12 that the proxy called acted on. Item 5 can therefore match on at most 14 of 20.

## D13. One sentence of context added to the abstract
Written 2026-12-15, after the second labeller's results were known, by the coordinating seat.

D11 requires the abstract to state the Claude-GPT difference in strictness, because its interval excludes zero. D12 says that its added check cannot be used to choose a better band or wording. The abstract still states the D11 result in full and in the same words. We added one sentence after it, saying that the difference largely disappears without the 11 split-verdict texts. Without it, a reader of the abstract alone would not learn that the two labellers had different instructions for those texts. No band, figure or other wording changed.

## D14. Correction: withheld PRs can be identified
Written 2026-12-15, after the first public version (web4 pull request 1062, commit ec21733c).

That version said that PRs with open objections carry opaque names "so that the data is not a ready list of open objections", and that their exact dates are removed. Both statements were wrong. A disclosure check by the `mcnugget-claude` seat found that the day codes can be turned back into dates and that 172 of the 177 withheld rows are unique on repository, size and month. A second check by another Claude seat found the simpler route: GitHub's list of PRs, minus the PRs named in `data/prs.csv`, leaves exactly the withheld ones. The coordinating seat had checked only that the codes themselves cannot be reversed.

The data is unchanged, because coarser fields would not hide which PRs were withheld and would alter some results. The README and section 8 now say plainly what the opaque names do and do not do. The same correction applies to D10. No result changed.
