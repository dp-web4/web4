#!/usr/bin/env python3
"""Fetch every PR, with discussion and events, from the public non-fork dp-web4 repos.

Read-only GraphQL via the `gh` CLI (which supplies its own sign-in).
Writes raw/prs/<repo>.jsonl (one PR per line) and raw/repos.json, raw/fetch_meta.json.
Stops and waits whenever fewer than FLOOR points remain in the hour.
"""
import json, os, subprocess, sys, time, datetime

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
RAW = os.path.join(ROOT, "raw")
OWNER = "dp-web4"
FLOOR = 2300
PAGE = 15

COMMENT = "id databaseId url createdAt updatedAt lastEditedAt author{login __typename} authorAssociation body"
RCOMMENT = "id databaseId url createdAt author{login __typename} body path line originalCommit{oid} replyTo{id}"
REVIEW = ("id databaseId url submittedAt createdAt state author{login __typename} authorAssociation body commit{oid} "
          "comments(first:30){totalCount pageInfo{hasNextPage endCursor} nodes{%s}}" % RCOMMENT)
COMMIT = "commit{oid committedDate authoredDate messageHeadline message additions deletions author{name email user{login}}}"
EVENT = """__typename
 ... on MergedEvent{createdAt actor{login} commit{oid}}
 ... on ClosedEvent{createdAt actor{login}}
 ... on ReopenedEvent{createdAt actor{login}}
 ... on HeadRefForcePushedEvent{createdAt actor{login} beforeCommit{oid} afterCommit{oid}}"""
CONN = {
    "comments": (50, COMMENT),
    "reviews": (30, REVIEW),
    "commits": (50, COMMIT),
    "files": (60, "path additions deletions"),
    "timelineItems": (30, EVENT),
}
ARGS = {"timelineItems": ", itemTypes:[MERGED_EVENT,CLOSED_EVENT,REOPENED_EVENT,HEAD_REF_FORCE_PUSHED_EVENT]"}


def conn(name, after=None, first=None):
    n, sel = CONN[name]
    a = ', after:"%s"' % after if after else ""
    return "%s(first:%d%s%s){totalCount pageInfo{hasNextPage endCursor} nodes{%s}}" % (
        name, first or n, a, ARGS.get(name, ""), sel)


PR_SEL = ("number title url state isDraft createdAt closedAt mergedAt author{login __typename} authorAssociation body "
          "baseRefName headRefName headRefOid additions deletions changedFiles isCrossRepository "
          "mergeCommit{oid} mergedBy{login} labels(first:20){nodes{name}} " + " ".join(conn(c) for c in CONN))

spent = 0


def gql(q):
    global spent
    for attempt in range(7):
        p = subprocess.run(["gh", "api", "graphql", "-f", "query=" + q], capture_output=True, text=True)
        try:
            d = json.loads(p.stdout)
        except Exception:
            d = None
        if d and d.get("data") and not d.get("errors"):
            rl = d["data"].pop("rateLimit")
            spent += rl["cost"]
            if rl["remaining"] < FLOOR:
                reset = datetime.datetime.fromisoformat(rl["resetAt"].replace("Z", "+00:00"))
                w = (reset - datetime.datetime.now(datetime.timezone.utc)).total_seconds() + 15
                print("rate floor reached; waiting %.0fs" % w, flush=True)
                time.sleep(max(w, 15))
            return d["data"]
        msg = (p.stderr or "")[:200] + (json.dumps(d.get("errors"))[:300] if d else "")
        print("retry", attempt, msg, flush=True)
        time.sleep(8 * (attempt + 1))
    raise RuntimeError("query failed")


RL = " rateLimit{cost remaining resetAt}"


def fill(pr_id, pr):
    for c in CONN:
        while pr[c]["pageInfo"]["hasNextPage"]:
            d = gql('{node(id:"%s"){... on PullRequest{%s}}%s}' % (pr_id, conn(c, pr[c]["pageInfo"]["endCursor"]), RL))
            new = d["node"][c]
            pr[c]["nodes"] += new["nodes"]
            pr[c]["pageInfo"] = new["pageInfo"]
    for r in pr["reviews"]["nodes"]:
        while r["comments"]["pageInfo"]["hasNextPage"]:
            d = gql('{node(id:"%s"){... on PullRequestReview{comments(first:50, after:"%s"){totalCount pageInfo{hasNextPage endCursor} nodes{%s}}}}%s}'
                    % (r["id"], r["comments"]["pageInfo"]["endCursor"], RCOMMENT, RL))
            new = d["node"]["comments"]
            r["comments"]["nodes"] += new["nodes"]
            r["comments"]["pageInfo"] = new["pageInfo"]


def fetch_repo(name):
    final = os.path.join(RAW, "prs", name + ".jsonl")
    if os.path.exists(final):
        print(name, "cached", flush=True)
        return
    part = final + ".part"
    cur, n, size = None, 0, PAGE
    state = final + ".state"
    if os.path.exists(state) and os.path.exists(part):
        s = json.load(open(state)); cur, n = s["cursor"], s["n"]
    while True:
        a = ', after:"%s"' % cur if cur else ""
        q = '{repository(owner:"%s",name:"%s"){pullRequests(first:%d%s,orderBy:{field:CREATED_AT,direction:ASC}){totalCount pageInfo{hasNextPage endCursor} nodes{id %s}}}%s}' % (
            OWNER, name, PAGE, a, PR_SEL, RL)
        d = gql(q)["repository"]["pullRequests"]
        with open(part, "a") as f:
            for pr in d["nodes"]:
                fill(pr["id"], pr)
                f.write(json.dumps(pr) + "\n")
                n += 1
        cur = d["pageInfo"]["endCursor"]
        json.dump({"cursor": cur, "n": n}, open(state, "w"))
        print(name, n, "/", d["totalCount"], "spent", spent, flush=True)
        if not d["pageInfo"]["hasNextPage"]:
            break
        time.sleep(0.7)
    if os.path.exists(part):
        os.rename(part, final)
    if os.path.exists(state):
        os.remove(state)


def main():
    os.makedirs(os.path.join(RAW, "prs"), exist_ok=True)
    start = datetime.datetime.now(datetime.timezone.utc).isoformat()
    rp = os.path.join(RAW, "repos.json")
    if not os.path.exists(rp):
        out = subprocess.run(["gh", "repo", "list", OWNER, "--limit", "300", "--json", "name,visibility,isFork,url"],
                             capture_output=True, text=True, check=True).stdout
        repos = [r for r in json.loads(out) if r["visibility"] == "PUBLIC" and not r["isFork"]]
        json.dump(repos, open(rp, "w"), indent=1)
    repos = sorted(r["name"] for r in json.load(open(rp)))
    print(len(repos), "public non-fork repos", flush=True)
    only = sys.argv[1].split(",") if len(sys.argv) > 1 else None
    if only and only[0].startswith("-"):
        only = [r for r in repos if r not in only[0][1:].split("+")]
    tag = "" if not only else "_" + only[0]
    for r in repos:
        if not only or r in only:
            fetch_repo(r)
    json.dump({"started": start, "finished": datetime.datetime.now(datetime.timezone.utc).isoformat(), "points": spent},
              open(os.path.join(RAW, "fetch_meta%s.json" % tag), "w"))
    print("DONE", spent, flush=True)


if __name__ == "__main__":
    main()
