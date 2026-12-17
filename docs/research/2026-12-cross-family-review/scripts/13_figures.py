#!/usr/bin/env python3
"""Figures 1-3 (SVG and PNG) from data/results.json and data/explore.json. Identity is carried by shape, position and
label as well as colour, so the figures read in greyscale."""
import json, os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import matplotlib
matplotlib.use("Agg")
import matplotlib.pyplot as plt
from common import DATA, ROOT
R = json.load(open(os.path.join(DATA, "results.json"))); E = json.load(open(os.path.join(DATA, "explore.json")))
F = os.path.join(ROOT, "figures"); os.makedirs(F, exist_ok=True)
INK, INK2, GRID, AXIS = "#191919", "#666666", "#e7e7e7", "#c2c2c2"
plt.rcParams.update({"font.family": ["Inter", "DejaVu Sans"], "font.size": 9, "axes.edgecolor": AXIS, "axes.labelcolor": INK2, "xtick.color": INK2, "ytick.color": INK,
                     "axes.spines.top": False, "axes.spines.right": False, "axes.spines.left": False, "svg.hashsalt": "review-study", "text.color": INK})


def save(fig, n):
    for e in ("svg", "png"):
        fig.savefig(os.path.join(F, n + "." + e), dpi=200, bbox_inches="tight", facecolor="white", metadata={"Date": None} if e == "svg" else {"Software": None})
    plt.close(fig)


# ---------------------------------------------------------------- figure 1
low = E["low"]
rows = [("All pairs (main result)", R["primary"]), ("All pairs, rule-based labels (as planned)", R["sensitivity"]["rule_verdicts"]), None,
        ("hestia only", R["sensitivity"]["repo_hestia"]), ("SAGE only", R["sensitivity"]["repo_SAGE"]), ("All pairs, without the Nova seat", R["leave_one_seat_out"]["nova"]), None,
        ("Least sign of influence", R["least_influence"]), ("  the same, without the Nova seat", low["leave_one_seat_out"]["nova"]), ("  the same, without the McNugget seat", low["leave_one_seat_out"]["mcnugget-claude"])]
y, ys, lab = 0.0, [], []
fig, (a, b) = plt.subplots(1, 2, figsize=(8.6, 4.3), sharey=True, gridspec_kw={"width_ratios": [1, 1.15], "wspace": 0.06})
for r in rows:
    if r is None:
        y -= 0.45; continue
    n, d = r
    a.plot([100 * d["same_dis"], 100 * d["cross_dis"]], [y, y], color=AXIS, lw=2, zorder=1)
    a.scatter(100 * d["cross_dis"], y, s=62, color=INK, edgecolor="white", linewidth=1.5, zorder=3, label="Cross-family" if not ys else None)
    a.scatter(100 * d["same_dis"], y, s=52, marker="s", color="white", edgecolor=INK, linewidth=1.5, zorder=2, label="Same family" if not ys else None)
    lo, hi = (100 * q for q in d["diff_dis_ci"])
    b.plot([lo, hi], [y, y], color=INK, lw=2, solid_capstyle="round", zorder=2)
    b.scatter(100 * d["diff_dis"], y, s=62, marker="D", color=INK, edgecolor="white", linewidth=1.5, zorder=3)
    b.text(60, y, "%d / %d" % (d["n_cross"], d["n_same"]), va="center", ha="left", fontsize=8, color=INK2)
    ys.append(y); lab.append(n); y -= 1
a.set_yticks(ys, lab); a.tick_params(axis="y", length=0); b.tick_params(axis="y", length=0)
a.set_xlim(0, 100); a.set_xticks([0, 25, 50, 75, 100], ["0%", "25%", "50%", "75%", "100%"]); a.set_xlabel("Pairs with different verdicts")
b.axvline(0, color=AXIS, lw=1); b.axvline(19.1, color=INK2, lw=1.5, ls=(0, (6, 4)), zorder=1)
b.set_xlim(-30, 58); b.set_xticks([-20, 0, 20, 40]); b.set_xlabel("Difference, cross minus same (points, 95% interval)")
b.text(19.1, 1.02, "Larsen (2026): 19.1", ha="center", va="bottom", fontsize=8, color=INK2)
b.text(60, 1.02, "Pairs, cross / same", ha="left", va="bottom", fontsize=8, color=INK2)
for x in (a, b):
    x.grid(axis="x", color=GRID, lw=0.8); x.set_axisbelow(True); x.set_ylim(y + 0.4, 1.0)
a.legend(loc="lower left", bbox_to_anchor=(0, 1.0), ncol=2, frameon=False, fontsize=8.5, handletextpad=0.2, columnspacing=1.2, borderaxespad=0)
save(fig, "fig1-disagreement")

# ---------------------------------------------------------------- figure 2
fig, ax = plt.subplots(figsize=(7.2, 2.7))
fam = [("claude", "Claude"), ("gpt", "GPT"), ("kimi", "Kimi")]
for i, (k, n) in enumerate(fam):
    for j, (src, m, fc) in enumerate((("blocks_family", "o", INK), ("blocks_read_family", "s", "white"))):
        d = R[src][k]; yy = -i + (0.17 if j == 0 else -0.17)
        ax.plot([100 * q for q in d["real_ci"]], [yy, yy], color=INK, lw=2, solid_capstyle="round", zorder=2)
        ax.scatter(100 * d["real"], yy, s=62 if m == "o" else 52, marker=m, color=fc, edgecolor="white" if fc == INK else INK, linewidth=1.5, zorder=3,
                   label=("All reviews the rules marked as blocking" if j == 0 else "Blocks confirmed by reading (comparison set)") if i == 0 else None)
        ax.text(102.5, yy, "%d of %d" % (d["acted"], d["resolved"]), va="center", fontsize=8, color=INK2)
ax.set_yticks([0, -1, -2], [n for _, n in fam]); ax.tick_params(axis="y", length=0)
ax.set_xlim(40, 101); ax.set_xticks([40, 60, 80, 100], ["40%", "60%", "80%", "100%"]); ax.set_ylim(-2.5, 0.5)
ax.set_xlabel("Resolved blocking reviews whose finding was acted on (95% interval)")
ax.grid(axis="x", color=GRID, lw=0.8); ax.set_axisbelow(True)
ax.legend(loc="lower left", bbox_to_anchor=(0, 1.0), ncol=2, frameon=False, fontsize=8.5, handletextpad=0.2, columnspacing=1.2, borderaxespad=0)
save(fig, "fig2-acted-on")

# ---------------------------------------------------------------- figure 3
D = R["direction"]; P = R["primary"]
col = {"gpt": ("#f47230", "//", "GPT seat alone"), "claude": ("#257de0", "", "Claude seat alone"), "kimi": ("#00b894", "..", "Kimi seat alone")}
real = lambda f, t: sum(v["lone_real"] for k, v in D.items() if k.split(">")[0] == f and (k.split(">")[1] != f) == t)
fig, ax = plt.subplots(figsize=(7.2, 2.0)); seen = set()
for yy, t, n in ((0, True, P["n_cross"]), (-1, False, P["n_same"])):
    left = 0
    for f in ("gpt", "claude", "kimi"):
        c = real(f, t)
        if not c:
            continue
        w = 100 * c / n
        ax.barh(yy, w, left=left, height=0.46, color=col[f][0], edgecolor="white", linewidth=1.5, hatch=col[f][1], label=None if f in seen else col[f][2]); seen.add(f)
        if w > 2:
            ax.text(left + w / 2, yy, str(c), ha="center", va="center", fontsize=9, color="#0b0b0b" if f == "gpt" else "white", fontweight="bold",
                    bbox=dict(boxstyle="round,pad=0.15", fc=col[f][0], ec="none"))
        left += w
    k = "cross" if t else "same"
    ax.text(left + 0.6, yy, "%.1f%%  (%d of %d pairs)" % (left, P["lone_%s_n" % k], n), va="center", fontsize=8.5, color=INK)
ax.set_yticks([0, -1], ["Cross-family pairs", "Same-family pairs"]); ax.tick_params(axis="y", length=0); ax.set_ylim(-1.5, 0.5)
ax.set_xlim(0, 36); ax.set_xticks([0, 10, 20, 30], ["0%", "10%", "20%", "30%"]); ax.set_xlabel("Pairs where one seat alone blocked and the block was acted on")
ax.grid(axis="x", color=GRID, lw=0.8); ax.set_axisbelow(True)
ax.legend(loc="lower left", bbox_to_anchor=(0, 1.0), ncol=3, frameon=False, fontsize=8.5, handlelength=1.2, columnspacing=1.4, borderaxespad=0)
save(fig, "fig3-lone-catches")
# ---------------------------------------------------------------- figure 4
A = json.load(open(os.path.join(DATA, "author_family.json"))); Q = A["cuts"]
rows = [("All pairs", Q["all"]["dis"]), ("Rule-based labels", A["rule_labels"]["dis"]), None,
        ("hestia only", Q["hestia only"]["dis"]), ("No draft or held PRs", Q["no draft or held PRs"]["dis"]), ("Kimi PRs without commits by Claude", Q["Kimi PRs without commits by Claude"]["dis"]),
        ("Larger PRs", Q["larger PRs"]["dis"]), ("Smaller PRs", Q["smaller PRs"]["dis"]), None,
        ("Later half", Q["later half"]["dis"]), ("Earlier half", Q["earlier half"]["dis"]), ("Without PRs opened 21\u201322 November", Q["without PRs opened 21-22 November"]["dis"]), None,
        ("Without the Nova seat", Q["without Nova"]["dis"]), ("Without the McNugget seat", Q["without McNugget"]["dis"]), ("Without the cbp-claude seat", Q["without cbp-claude"]["dis"])]
fig, ax = plt.subplots(figsize=(7.2, 4.6)); y, ys, lab = 0.0, [], []
for r in rows:
    if r is None:
        y -= 0.45; continue
    n, d = r; lo, hi = (100 * q for q in d["interaction"]["ci"]); z = lo <= 0
    ax.plot([lo, hi], [y, y], color=INK, lw=2, solid_capstyle="round", zorder=2)
    ax.scatter(100 * d["interaction"]["v"], y, s=62, marker="D", color="white" if z else INK, edgecolor=INK if z else "white", linewidth=1.5, zorder=3)
    ax.text(84, y, str(min(d["n"])), va="center", ha="left", fontsize=8, color=INK2); ys.append(y); lab.append(n); y -= 1
ax.axvline(0, color=AXIS, lw=1); ax.set_yticks(ys, lab); ax.tick_params(axis="y", length=0); ax.set_xlim(-20, 82); ax.set_ylim(y + 0.4, 0.7)
ax.set_xticks([0, 20, 40, 60, 80]); ax.set_xlabel("Difference between the two gaps (points, 95% interval)"); ax.grid(axis="x", color=GRID, lw=0.8); ax.set_axisbelow(True)
ax.text(84, 0.8, "Smallest cell", ha="left", va="bottom", fontsize=8, color=INK2)
ax.scatter([], [], s=62, marker="D", color=INK, label="Interval excludes zero"); ax.scatter([], [], s=52, marker="D", color="white", edgecolor=INK, linewidth=1.5, label="Interval includes zero")
ax.legend(loc="lower left", bbox_to_anchor=(0, 1.0), ncol=2, frameon=False, fontsize=8.5, handletextpad=0.2, columnspacing=1.2, borderaxespad=0)
save(fig, "fig4-author-family")
print("figures written")
