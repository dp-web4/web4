#!/usr/bin/env python3
"""Rebuild the paper's numbers, figures and text.
  run_all.py          analysis only: uses data/ as shipped, needs no raw cache
  run_all.py --raw    first rebuilds data/ from the raw cache written by 01_fetch.py
In the authors' working copy, --raw also makes the release copy and runs the analysis there, so that the published
numbers come from the published data."""
import glob, os, shutil, subprocess, sys
D = os.path.dirname(os.path.abspath(__file__)); ROOT = os.path.dirname(D)
NEEDS_RAW = [["02_parse.py"], ["02b_commits.py"], ["seat_model_check.py"], ["03_pairs.py"], ["11_apply_labels.py"], ["03_pairs.py", "--read"], ["03b_periods.py"]]
ANALYSIS = [["06_validate.py", "1", "--frozen"], ["06_validate.py", "2", "--frozen"], ["06_validate.py", "3", "--frozen"], ["07_outcome_error.py"], ["11_apply_labels.py"], ["05_stats.py"],
            ["09_label_pairs.py"], ["12_explore.py"], ["15_author.py"], ["16_second_labeller.py"], ["13_figures.py"], ["14_render_paper.py"]]


def go(steps, d):
    for s in steps:
        r = subprocess.run([sys.executable, "-B"] + ([] if s[0].startswith("13") else ["-I"]) + [os.path.join(d, s[0])] + s[1:], capture_output=True, text=True)
        print(" ".join(s), "ok" if r.returncode == 0 else "FAILED\n" + r.stdout[-600:] + r.stderr[-1500:])
        if r.returncode:
            sys.exit(1)


mk = os.path.join(D, "make_release.py")
if "--raw" in sys.argv:
    go(NEEDS_RAW, D)
    if os.path.exists(mk):
        go([["make_release.py"]], D)
if os.path.exists(mk):
    rel = os.path.join(ROOT, "release")
    go(ANALYSIS, os.path.join(rel, "scripts"))
    for f in glob.glob(os.path.join(rel, "data", "*.json")):
        shutil.copy(f, os.path.join(ROOT, "data"))
    for f in glob.glob(os.path.join(rel, "figures", "*")):
        shutil.copy(f, os.path.join(ROOT, "figures"))
    shutil.copy(os.path.join(rel, "paper.md"), ROOT)
else:
    go(ANALYSIS, D)
