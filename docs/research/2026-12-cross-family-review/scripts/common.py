#!/usr/bin/env python3
"""Shared loading code: raw PR cache -> a flat, ordered list of discussion items per PR."""
import glob, json, os, re, datetime

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
RAW = os.path.join(ROOT, "raw")
DATA = os.path.join(ROOT, "data")
SHARED = {"dp-web4"}          # the shared account(s) the agent seats post from


def ts(s):
    return datetime.datetime.fromisoformat(s.replace("Z", "+00:00")).timestamp() if s else None


def login(x):
    return ((x or {}).get("author") or {}).get("login") or "ghost"


def is_bot(x):
    a = (x or {}).get("author") or {}
    return a.get("__typename") == "Bot"


def load_prs(include_partial=False):
    """Yield each PR once (deduplicated by number), in repo then number order."""
    files = sorted(glob.glob(os.path.join(RAW, "prs", "*.jsonl")))
    if include_partial:
        files += sorted(glob.glob(os.path.join(RAW, "prs", "*.jsonl.part")))
    for f in files:
        repo = os.path.basename(f).split(".jsonl")[0]
        d = {}
        for line in open(f):
            try:
                p = json.loads(line)
            except ValueError:
                continue
            d[p["number"]] = p
        for n in sorted(d):
            d[n]["repo"] = repo
            yield d[n]


def items_of(p):
    """Comments and reviews of a PR as uniform dicts in time order. Inline review comments are
    appended to their review's text (a review with an empty body often has its finding inline)."""
    out = []
    for c in p["comments"]["nodes"]:
        out.append(dict(kind="comment", id=c["databaseId"], url=c["url"], time=ts(c["createdAt"]), iso=c["createdAt"],
                        login=login(c), bot=is_bot(c), body=c["body"] or "", review_oid=None, state=None, inline=0,
                        edited=bool(c.get("lastEditedAt"))))
    for r in p["reviews"]["nodes"]:
        body = r["body"] or ""
        inl = [x for x in r["comments"]["nodes"]]
        reply_only = bool(inl) and all(x.get("replyTo") for x in inl) and not body.strip()
        txt = body + "".join("\n\n[inline] " + (x["body"] or "") for x in inl)
        t = r["submittedAt"] or r["createdAt"]
        out.append(dict(kind="review", id=r["databaseId"], url=r["url"], time=ts(t), iso=t, login=login(r), bot=is_bot(r),
                        body=txt, main_body=body, review_oid=(r["commit"] or {}).get("oid"), state=r["state"],
                        inline=len(inl), reply_only=reply_only, edited=False))
    out.sort(key=lambda x: (x["time"], x["id"] or 0))
    return out


def commits_of(p):
    """(time, oid, message, trailer text) of the commits now on the PR, plus force-push oids."""
    cs = [dict(oid=c["commit"]["oid"], time=ts(c["commit"]["committedDate"]), headline=c["commit"]["messageHeadline"],
               message=c["commit"]["message"], author=(c["commit"]["author"] or {}).get("name") or "",
               adds=c["commit"]["additions"], dels=c["commit"]["deletions"])
          for c in p["commits"]["nodes"] if c.get("commit")]
    return cs


def events_of(p, kind):
    return [e for e in p["timelineItems"]["nodes"] if e.get("__typename") == kind]


def known_oids(p):
    s = {c["oid"] for c in commits_of(p)}
    s.add(p["headRefOid"])
    for e in events_of(p, "HeadRefForcePushedEvent"):
        for k in ("beforeCommit", "afterCommit"):
            if e.get(k):
                s.add(e[k]["oid"])
    for r in p["reviews"]["nodes"]:
        if r.get("commit"):
            s.add(r["commit"]["oid"])
    return {x for x in s if x}
