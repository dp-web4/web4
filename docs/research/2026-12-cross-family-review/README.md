# Data and code for "Do AI reviewers from different model families catch more?"

By Dennis Palatov. **Preprint, not peer reviewed.**

**License:** the paper, data and figures are under CC BY 4.0 (`LICENSE`). Everything in `scripts/` is under the MIT License (`scripts/LICENSE`).

- `paper.md`: the paper. It is generated from `paper_template.md.tmpl`, and every result in it is filled in by script.
- `analysis-plan.md`: the plan, fixed before any result was computed.
- `deviations.md`: every departure from the plan, including one analysis added after the results were known.
- `data/`: derived rows. No review text. The first labels were made by Claude models (`labels_*.csv`). A seat running Kimi (Moonshot) relabelled a sample of 120 texts (`second_labels.csv`).
- `scripts/`: code, the first labellers' guide (`label_guide.md`) and the second labeller's instructions (`second_labeller_instructions.md`).
- `figures/`

## Reproduce the paper

```
python3 scripts/run_all.py
```

This needs Python 3 with numpy and matplotlib. It uses only `data/` and rebuilds the validation tables, all results, the figures and `paper.md`.

## What needs the raw GitHub data

These steps need the raw cache, which is not included. `scripts/01_fetch.py` downloads it through the `gh` command-line tool.

- `02_parse.py`, `02b_commits.py`, `seat_model_check.py`, `03_pairs.py` and `03b_periods.py` build the tables in `data/`. `run_all.py --raw` runs them first.
- `04_sample.py` and `10_readset.py` write texts for labelling. The script that drew and masked the second labeller's texts is not included, because it reads the list of withheld PRs. `16_second_labeller.py` runs from `data/`; only its `--join` step needs the private key.
- `explore_format.py`, `peek.py`, `devcheck.py`, `devcond.py` and `devhits.py` were used to develop the rules.

Run `--raw` in a separate copy, because it overwrites `data/`. A rebuild will differ slightly: GitHub text may have been edited since, labels of withheld PRs cannot be matched, and intervals depend a little on row order.

## Withheld identifiers

Some PRs appear as `withheld-pr-NNN`. For these, the PR number, links, item ids, commit hashes and text lengths are removed in every file, and times are cut to the month. They include every PR with a blocking review whose outcome is *unresolved* or *merged unchanged* (merged with no later change). The rows are kept, and the same opaque name is used everywhere, so every count still reproduces.

**This is not anonymity.** It only means that the files do not link straight to these PRs. They can be identified from public information: they are the PRs that GitHub lists and `data/prs.csv` does not name. Most rows can also be matched to one PR by repository, size and month, and the day codes in `data/` can be turned back into dates. The reviews themselves are public on GitHub.

## Also left out

- Pull requests opened by outside contributors, and comments by other accounts. Only their totals are given, in `data/counts.json`.
- Free-text notes written by the labellers, including the second labeller's, and the masked texts it read.
