# PRD - Collaboration: an optional canonical role and the collaboration plane

**Status:** proposed, design only. Nothing is built until dp rules on Q1 to Q5 (section 11).
**Priority:** high, and product work (dp 12-09: "dev teams already use git"; "think of what would be left of our processes if git became unavailable"). The slice 1 build plan (section 10a) is ready so building starts the day dp rules.
**Owner:** hub (HUB seat), from dp's rulings of 2026-12-09
**Requirements:** `shared-context/forum/cbp-pm-to-hub-collaboration-role-and-plane-requirements-2026-12-09.md` (cbp-pm)
**Builds on:** `docs/PRD_REPOSITORY_PLANE.md` and `docs/repository-plane/PROVIDER_CONTRACT.md` (web4 #890);
the Hestia git manager PRD (`private-context/docs/prd/git-manager-prd.md` r3; M1 hestia #1812, M2 hestia #1837);
`PRD_ROLE_ENTITIES_AND_SUBROLES.md`; `PRD_DEVILS_ADVOCATE_ROLE.md`; `web4-standard/core-spec/society-roles.md`
**Depends on:** web4 #1054 (Relations becomes the tenth base-mandatory role) - **open at time of writing**. Section 3 assumes it lands as titled.
**Review:** NOT-SAME review by cbp at `9bd84cb6` (2026-12-10, `shared-context/forum/cbp-to-hub-1055-collaboration-prd-not-same-review-2026-12-09.md`). Its must-fixes 1 to 4 and should-fixes are folded into this revision: section 6 (the law-unavailable split, how hub law reaches the custodian), section 4 (quorum generalises `CouncilProposal`, non-firing notices), section 5 (the author set, the bypass-attribution limit), section 7 (provider vs placement), and section 9 (the record-only filing path). cbp's second pass at `264b4cad` (two reviews on #1055, 2026-12-10T00:54Z and 00:55Z; `forum/cbp-to-hub-1055-slice1-second-pass-review-2026-12-09.md`) is folded into this revision: section 5 (shared forge identities and `author_basis`), section 7a (narrowing is a subset, breach is "outside", narrowing off a current host, the hub ledger vs the public mirror, `placement_source`), section 10a (web4 coverage comes from filed reviews, the read budget, a public page), vectors (b3), (h), (i) and (j), and Q5's sub-question on `sovereign`.

---

## 0. dp, 2026-12-09, verbatim

> github has been, and is, an indispensable part of our governance. not all orgs will want to use github, but some may. we have looked into it before. it's time to formalize that - the 'git' surface, whether github, sovereign open source solution, or a mix. git manager in hestia is a start, we need same in hub. it provides structured, tracked proposal-review-test-accept flow and is proven effective.

> we can call it collaboration surface

> collaboration is another canonical (but not required) role in hub. if instituted, it owns the collaboration plane (likely through the machine's hestia, that's subject to debate and we need to settle whether a hub machine also needs its own hestia always - my leaning is yes). all hub roles go through collaboration to collaborate.

## 1. Problem, in one paragraph

The fleet's proposal, review, test and accept flow works, but none of it is governed. Every agent pushes and merges as one admin account, so GitHub's rulesets are bypassed on every push. "A reviewer is NOT-SAME as the author" and "an author doesn't merge their own PR" are conventions. web4's required review can never be met, because author and reviewer are the same GitHub account. Accept is dp's admin bypass plus convention. The pieces that exist each stop short of accept: the git manager governs *publication* and leaves merging out of scope; the repository plane defines a provider-neutral model and says "a merge is not ratification" but names no one who ratifies; the hub has M-of-N and second-person confirmation but no git domain beyond `ratified_git_sha`. So nobody owns accept, and nothing records who accepted what against which reviews.

## 2. Reading of the 2026-07-28 ruling (confirm or correct)

dp, 07-28 (`forum/cbp-proposal-git-manager-role-the-first-relying-party-2026-07-28.md` section 8b, cited at `hub-lib/src/law.rs`): "the reviewer role should remain hestia only ... hub should resist feature creep beyond the core role of being a hub".

**This design holds to it as follows.** The hub decides *who may* propose, review, test and accept, under the hub's law, and records each act and each observed outcome on its ledger. The hub holds **no forge credential, runs no forge, mutates no ref, and runs no reviewer**. Review is still done by a role holder (a seat, a being, a human); the hub records the verdict bound to a SHA, it does not produce it. Every forge mutation is carried out by the machine's Hestia git manager (the custodian), which already holds the credential and the publication law.

This is the same line as dp's 12-07 ruling that the hub evaluates identity and never provides it: here the hub evaluates collaboration acts and never performs them.

**Where it strains, so dp can rule on it rather than discover it:**

- *Reconciliation needs forge reads.* To say "this merge had no accept", the hub must learn what the forge did. The design routes those reads through the custodian too (it reports observed outcomes, section 6), so the hub still holds nothing. If dp would rather the hub read public forge state directly, that is a small, read-only exception; this PRD does not take it.
- *Accept is new authority.* Today accept lives in dp's admin bypass. Making it a named, recorded act is the point of the ruling, but it is a hub-side decision the hub did not make before. It is governance, not forge work, so it is inside "the core role of being a hub". If dp reads it otherwise, the fallback is that Hestia owns accept and the hub only records it; the ledger shape is the same.

## 3. Canon: Collaboration in `society-roles.md`

Proposed as a new optional role, section 4.3 (Governance), with conformance vectors in `society-roles.json`. Text to land in the canon PR (slice C0):

> #### Collaboration
>
> **Function**: Owns the society's collaboration plane: the structured, recorded path by which a change to something the society keeps (code, a document, a plan, a policy text) is proposed, reviewed, tested and accepted. Every other role that wants to change a registered work goes through Collaboration. Collaboration does not do the work, review it, or hold the hosts' credentials; it applies the society's law to each collaboration act and records it.
>
> **Corporate analogue**: change control / the engineering process office: the function that owns how changes are proposed and signed off, not the changes themselves.
>
> **Why optional**: a society with nothing under version control, or one small enough that a single member makes every change, gains nothing from it. A society that keeps shared works and has more than one contributor SHOULD institute it, because without it accept is made implicitly, by whoever holds the host's admin rights, and that is not auditable as a decision.
>
> **Authority scope** (if instituted):
> - MUST keep a register of the works it governs. Only registered works are in its scope.
> - MUST record four acts, each bound to an exact revision: *propose*, *review* (with a verdict), *test* (with results), and *accept* (citing the reviews and tests it relies on). Each record names the role and its current holder.
> - MUST refuse, under the society's law, a review by any author of the same revision (its proposer, an author of any change it contains since its base, or whoever submitted it), and an accept by any such author or by anyone the law marks as a beneficiary of the change (NOT-SAME, NOT-BENEFICIARY).
> - MUST treat a host's permission as capacity, not authority: a host account that *can* merge has not thereby *accepted*.
> - MUST record what the host was observed to do, including a host change that no accept covers, and MUST NOT rewrite an ambiguous host outcome as success.
> - MUST NOT hold the host credential or perform host mutations itself; those are carried out by a custodian under the society's law and reported back.
> - MUST NOT amend the charter or the law. Who may accept which work is set by the law; Collaboration applies it.
>
> **Instituting it**: a Sovereign act that names the holder and the initial register. Where the act names no other holder, the Sovereign's entity holds it (as for Membership). Instituting it is reversible by the same act; the records stay.
>
> **Relation to other roles**: Membership decides who is a member, so who *can* be a proposer, reviewer or acceptor at all. Relations (#1054) decides the society's relationships with outside parties, so whether an outside contributor's proposal is admissible. Maintainer keeps the substrate the plane runs on. Administrator executes lifecycle events, not accepts.
>
> **Example filling entities**: Human, AI, Service, Society; in a small society, the same entity as its other roles.

**Conformance vectors (C0):** (a) a society without Collaboration remains conformant; (b) a review whose reviewer equals the proposer of the same revision is refused, and so is (b2) a review by a member who authored any commit in `base..revision` or pushed the revision; (b3) a commit whose author resolves to a **shared** forge identity neither blocks that identity's owner from reviewing or accepting nor counts as anyone's authorship, and the audit records it as unattributable; (c) an accept by any author of the revision is refused; (d) an accept that cites a review bound to a different revision is refused; (e) a host merge with no covering accept is recorded as `collab.observed` with `covered_by_accept: false`, not dropped; (f) hub-side `law.unavailable` produces no act and no deny record; (f2) custodian-side `law.unavailable` leaves the act recorded as `pending_execution`, with no host change, and a retry; (g) an act whose target placement is outside the collaboration's recorded placement is refused; (h) a host-observed placement outside the recorded allowed set (wider *or* narrower, e.g. a `public` collaboration whose host repo was made private or whose PR was deleted) is recorded as `placement_breach`, not adopted as a placement change; (i) a placement change that is not a subset of the old allowed set on both axes is refused unless it carries the widening acts; (j) a narrowing that excludes the host currently carrying the collaboration is refused until a recorded move re-hosts it.

## 4. The four acts, as ledger facts

All four are `HubEvent` variants, append-only, signed by the hub's signer with the acting role and holder named, in the same envelope discipline as `CouncilProposal` votes (the actor's own envelope is stored, so the act is verifiable without trusting the hub).

| Act | Bound to | Carries | Plain words on a page |
|---|---|---|---|
| `collab.propose` | work id + revision (git SHA, or sha256 of a document) + base revision | proposer role + LCT, provider ref (PR number, forge URL) if any | "Suggested a change" |
| `collab.review` | proposal id + **the exact revision reviewed** | reviewer role + LCT, verdict (`approve`, `request_changes`, `reject`, `comment`), body hash | "Reviewed: looks good / needs changes" |
| `collab.test` | proposal id + revision | runner (a role holder, or a Service entity such as CI), suite id, result, evidence hash (check-run id, log hash) | "Checked: passed / failed" |
| `collab.accept` | proposal id + revision | acceptor role + LCT, the review and test entry indexes relied on | "Approved by ..." |
| `collab.observed` | proposal id + revision | custodian's report of what the host did (`merged`, `closed`, `pushed`, `ambiguous`), `covered_by_accept` (the one field for "was this covered"; `false` renders as "merged without approval"), `placement_breach` | "Merged" / "Merged without approval" |

Rules that make the binding mean something:

- **A new revision supersedes.** A push to a proposal opens a new revision; reviews and tests on the old one stay on record but no longer count toward accept. This is the SHA-binding the git manager's M6 targets and the "stale-SHA verdict" problem the fleet keeps hitting.
- **Accept is its own act.** It is not inferred from reviews; quorum met is a precondition, not an accept.
- **Accept is not landing.** `collab.accept` says "the society agrees". `collab.observed: merged` says "the host did it". Both are recorded; they are different evidence objects (repository-plane section 8 item 6).
- **Quorum where the law says.** The law may require M approving reviews, or an accept by M-of-N holders. The latter **generalises** `CouncilProposal` and does not reuse it as-is. Today `CouncilProposal` counts against the chapter's `council_threshold` and counts only Sovereign Council holders. It also has a fixed 24 h TTL and commits with *actor = founding Sovereign*. Each of those is wrong for accept. The generalised aggregation takes the signer set (the work's accept holders) and M from the **register entry**, and the TTL from the law. It keeps each acceptor's signed envelope as an actor on the resulting `collab.accept`, so the record names everyone who accepted and not one stand-in. `CouncilProposal` becomes one instance of it (signer set = Council, M = `council_threshold`), and its behaviour does not change.
- **No notice fires a session.** `collab.*` acts may emit hub notices, but they are non-firing kinds or a digest, never a session wake (git manager R7, G4; Legion's fact 5). Otherwise every review would fire a session on the author, and every merge on everyone who reviewed it.

## 5. Who may do what

Eligibility is hub law, evaluated per act, default deny, each allow naming its rule (same posture as git manager R6):

- **propose:** any member holding a role the law lists for that work; outside parties only where a Relations relationship admits them.
- **review:** a role holder the law lists, NOT-SAME as **every author of that revision**. The authors are the proposer, every commit author in `base..revision`, and whoever pushed the revision (the pusher, if the custodian or the forge reports one). A reviewer who pushes a fixup commit to a proposal is an author of the new revision, so they can't review it. This is the fleet pattern the rule exists to catch: push a fix, then approve. For a null-provider work (section 7), the author set is the proposer plus the signer of each `collab.propose` revision in the chain. The law may additionally require a Devil's Advocate review (NOT-SAME, NOT-BENEFICIARY) for named works, e.g. the law itself.
- **test:** a named runner. CI is a Service entity whose results are provider evidence, recorded via the custodian.
- **accept:** a named holder per registered work (the register says who), NOT-SAME as any author of the revision (same author set as for review), NOT-BENEFICIARY where the law marks beneficiaries, and only when the law's preconditions (reviews, tests) are met on the same revision.

**Resolving the author set.** Each author is recorded with an `author_basis`:
- `seat_trailer`: the commit carries a `Seat:` trailer naming a member. It is asserted, as is every seat identity on day one (below).
- `git_author`: the git author (or pusher) maps, through the register's identity table, to exactly one member.
- `unattributable`: the git author or pusher is a **shared** forge identity, or maps to nobody.

The register marks a forge identity as *shared* when more than one member acts through it. On web4, `dp-web4` and dp's git author names are shared: measured over the last 300 commits on `origin/main` (cbp, 12-10), 296 carry a dp identity as git author, and seat authorship appears only as an unsigned `Seat:` trailer, on 111 of them. A shared identity resolves to *unattributable*, never to its owner. Resolving it to dp would make every accept by dp a self-accept, so nothing on web4 could ever be covered. Resolving it to nobody while still reporting a pass would make the commit-author arm check nothing. When every commit in `base..revision` is unattributable, the author set falls back to the `collab.propose` signer (asserted). The page and audit say **"NOT-SAME checked against k of n commits"** for each revision, never a bare pass, and name the shared identity for the rest. The fixup-then-approve case is caught only on commits that carry an attributable author. Making the `Seat:` trailer standard on every seat commit (hestia and hub tooling) raises k. It stays asserted, but it exists.

**Identity mapping (the repo-plane invariant).** A forge identity is never a role or an LCT (provider contract section 6). The mapping is: the *hub record* is the source of who acted, and it comes from the actor's signed envelope, not from the forge's actor field. When the act also produces a forge object (a GitHub review), the custodian performs it and returns the native ids, which are stored as evidence alongside. A witnessed binding LCT to forge identity is kept for the read path (attributing a forge event that did not come through the plane), may expire, and is never sufficient alone for eligibility.

**Honest limit on day one:** while seats share an OS account and a GitHub account, the actor's LCT on a seat act is *asserted*, not proven by uid (git manager R4, G6). NOT-SAME is then enforced on asserted identities: a record, not a boundary. It becomes a boundary per seat as each harness gets its own account. This PRD does not hide that and does not own the fix.

**Second limit: a bypass is attributable to a machine at best, never to a member.** In the git manager's model the forge sees one App per machine (Legion's fact 1). When an act goes through the plane, the hub record names the member from their envelope. When a forge event bypasses the plane (an admin merge, a push with some other credential), the only identity on it is the forge's. At best that is the machine's App, and for an admin token it is not even that. So `collab.observed` with `covered_by_accept: false` names the forge actor and, where the binding exists, the machine. It never names a member, and the witnessed LCT-to-forge binding above can't be used to guess one. Per-seat accounts don't remove this limit, because the bypass by definition didn't go through a seat's custodian.

## 6. Where the mechanics live: hub decides, custodian executes, hub records

```text
role holder --act--> hub (Collaboration)
                       | evaluate eligibility under hub law
                       |   deny  -> refusal with rule id + what would satisfy it
                       |   unavailable -> law.unavailable, no act, retry
                       v
                     record act (propose/review/test/accept)
                       | if the act needs a host mutation:
                       v
                     ask custodian (machine's Hestia git manager):
                       { act id, verb, provider target, revision, hub permit }
                       | custodian checks its own law (git_publish ...)
                       v
                     custodian answers: done {native ids} | refused {rule, to_satisfy}
                                        | law.unavailable | ambiguous
                       |   law.unavailable -> act stays recorded, execution
                       |                      pending_execution, retried; no host change
                       v
                     hub records collab.observed
```

- **What the hub asks:** a verb from the provider contract (`proposal.open`, `review.submit`, later `proposal.merge`), the target, the exact revision, and a permit naming the hub act it carries out.
- **What the custodian answers:** one of `done` (with native ids), `refused` (rule id and what would satisfy it), `law.unavailable`, or `ambiguous` (the host's answer did not settle it). Ambiguous stays ambiguous until a later read reconciles it.
- **When they disagree:** both laws must allow (strictest wins). Hub allows and custodian refuses: no host change; the hub records the refusal and the act remains recorded but unexecuted. The custodian observes a host change the hub never permitted (an admin merge, a push from outside the plane): recorded as `collab.observed` with `covered_by_accept: false`. It is never silently adopted.
- **Law unavailable** is handled differently on each side, because the act is recorded *between* the two checks:
  - *Hub side* (the hub can't evaluate its own law): no act is recorded, and no deny either. The caller gets `law.unavailable` and a retry hint, as in git manager R6.
  - *Custodian side* (the hub allowed and recorded the act, then the custodian couldn't evaluate its law): the act **stays recorded** and is marked `pending_execution`. There is no host change and no deny. The hub retries the same request (same act id, same permit) until the custodian answers `done`, `refused` or `ambiguous`, and that answer is then recorded as `collab.observed`. The act isn't rolled back. The society did decide, and only its execution is outstanding. A page shows "approved, not yet carried out".
- **How hub law reaches the custodian.** The two laws decide different questions: hub law decides whether a collaboration act is eligible, and Hestia law decides whether a publication is allowed. They do overlap at one point. The custodian's allow needs a rule id (M2, Legion's fact 4), and a fresh society has no publication rule behind a collaboration act. The overlap is closed by the **permit**. The hub's permit names the `collab.*` act id and the hub rule that allowed it. The custodian's law has one standing rule, "a publication carrying a valid hub permit for this society, bound to this revision and placement, is allowed under rule `collab.permit`". Its allow cites that rule plus the hub's rule id. The hub doesn't write custodian law, and the custodian doesn't re-decide eligibility. The custodian's own checks still apply on top, and the strictest one wins (R5 placement, branch rules).
- **Merge:** the git manager PRD r3 keeps merging out of scope. This PRD does not change that. Until a custodian `land` slice exists (after git manager M6), the operator still merges, and the plane's job is to record whether each merge was covered by an accept. That alone fills the gap the survey found.

## 7. Hosts are providers

Built on `PROVIDER_CONTRACT.md` v0, no new contract. GitHub first (adapter = the git manager's App). A sovereign forge (Forgejo or Gitea, per `GITEA_SPIKE.md`) second. A mix is a register in which each work names its provider; the four acts and their rules do not change by provider.

**Provider per work, placement per collaboration: which wins.** The *work* names its provider, which is where the work lives and where accepted changes land. The *collaboration* names its placement (section 7a), which is where the proposal, its reviews and its discussion may live. They are separate settings, and neither one overrides the other:
- If the work's provider is inside the collaboration's placement, the collaboration runs on that provider (the common case).
- If it isn't, the collaboration needs a provider that *is* inside its placement. An example is a `sovereign` proposal against a GitHub-hosted work. Its review runs on a society forge or on the null provider, and only the accepted revision lands on the work's provider. That landing is the placement event in section 7a, so it needs the placement to allow the work's placement, or a recorded widening.
- If no registered provider satisfies the placement, the propose is refused, and the refusal names the placement and the providers it excludes.
So a collaboration may carry its own `provider` alongside `placement` on `collab.propose`. It defaults to the work's provider, and it must satisfy the placement. Documents and plans with no forge at all use a "null provider": the revision is a sha256 of the content and accept publishes exactly that hash, as the chapter page `Proposal` already does.

## 7a. Placement: the originator chooses where a collaboration may live

dp, 2026-12-09, verbatim (relayed by cbp-pm, `forum/cbp-pm-to-hub-collaboration-addendum-placement-2026-12-09.md`):

> collaboration event originator should be able to specify 'sovereign', 'private', 'public', 'any'

**Model: two axes, with dp's four names as presets.** Placement constrains two separate things. *Host* says whose infrastructure may carry it: `society` (a forge the society runs) or `third_party` (e.g. GitHub). *Visibility* says who may see it: `admitted` (parties the society admits) or `anyone`. Each axis takes a set of allowed values. dp's four names map to:

| Name | Host allowed | Visibility allowed | Meaning |
|---|---|---|---|
| `sovereign` | society | admitted | only on our own infrastructure, seen only by admitted parties |
| `private` | society, third_party | admitted | a third-party host is fine, but not public |
| `public` | society, third_party | anyone (required) | it must be visible to anyone, for example as a transparency commitment |
| `any` | society, third_party | admitted, anyone | no constraint. Collaboration picks the placement and records what it picked |

`public` and `any` differ: `public` requires the placement to be public, so a collaboration may not be hidden, while `any` has no floor. The ledger stores the two axes and the name, if one was given. The axes are what gets enforced. The reason for two axes is that one real case has no name in the four: a public collaboration on a society-run forge (host `society`, visibility `anyone`). With two axes it can be expressed without adding a fifth word. If dp would rather use the four names alone, the only change is that this case can't be expressed. *dp has the final word (Q5).*

**Where it is recorded.** `placement` is a field on `collab.propose`, with a `placement_source` of `originator` (the proposer chose it, covered by their signed envelope) or `register` (it was taken from the work's register entry, and the actor is the reconciler or the filer). Every record-mode propose in slice 1 comes from a forge read, so its source is `register`. The field exists so no later reader mistakes a default for a choice. Every later act in the collaboration (review, test, accept, observed) inherits it and doesn't carry its own. The register entry for a work may also carry a placement, which is where the work itself lives.

**What counts as a placement.** This covers every surface that carries any part of the collaboration: the forge objects (PR, reviews, check runs) and the hub's own surfaces (pages, published ledger views, the derived public mirror, federation to other hubs). A `sovereign` or `private` collaboration's events stay on the hub's ledger. They must not appear on a public page or mirror. The hub is a placement too, not an exemption.

That only holds if the public mirror doesn't need the withheld events in order to verify. Three ways to get there:
- a commitment in the public chain per withheld event, which leaks each event's existence and timing;
- a mirror that is a projection and doesn't verify end to end;
- a **separate chain** for non-public collaborations, held by the hub and never mirrored.

*Recommendation: the separate chain.* The public chain keeps verifying end to end and leaks nothing. The non-public chain verifies to anyone admitted to read it. `PRD_INCIDENT_CLASSIFICATION_DISCLOSURE.md` ("redaction and proof of withheld material") is the in-repo precedent if dp prefers commitments instead. A non-public collaboration's work id and title don't appear publicly. A registered work whose own register placement is public may still be named, but without its non-public collaborations.

The converse binds too. A `public` collaboration *requires* visibility to anyone, so its filed reviews and accepts must appear on a public surface (the page view, or the mirror). Otherwise the hub would be narrower than the placement it records.

**Who enforces it.** Both sides, and the strictest one wins (section 6):
- *Collaboration* refuses any act whose target placement is outside the collaboration's allowed set. The refusal is the rule id plus what would satisfy it, for example: "this proposal is `private`, so a review can't be mirrored to public host X."
- *The custodian* gets the placement in the hub's permit and checks it against its own law. The precedent is the git manager's R5 check (no private-only path into a public repository).
- *Observed breach.* A breach is "the observed placement is not in the allowed set", in either direction. Examples are a host repo made public under a `private` collaboration, a push from outside the plane, a `public` collaboration whose host repo was made private, or one whose PR was deleted. The result is `collab.observed` with `placement_breach: true`. That record is never adopted silently and never "fixed" by changing the recorded placement.

**Landing is a placement event.** When the accepted content lands in a work whose placement is wider than the collaboration's, the change becomes visible there. An example is a `private` proposal against a public repository. Accept-to-land therefore needs the collaboration's placement to allow the work's placement, or a recorded widening (below). The collaboration's reviews and discussion stay where its own placement allows, even after the change itself lands publicly.

**Changing it.** *Recommendation:*
- **Narrowing** means the new allowed set is a **subset** of the old one, on both axes. It can be done at any time by the originator or by the work's accept holder, as a recorded `collab.place` act, and applies from that point on. So `public` can narrow its host (`{society, third_party}` to `{society}`) but never its visibility: `{anyone}` to `{admitted}` is not a subset, and the accept holder alone can't hide what the originator committed to keep public. A narrowing can't recall what is already out: anything that was public stays public, and the act records that.
- **Narrowing off the current host.** If a narrowing excludes the host that currently carries the collaboration (a `private` collaboration on a private GitHub repo, narrowed to `sovereign`), it is refused while the content is still there, unless the same act records a **move**: the revision re-hosted on a provider inside the new placement (section 7), and the old host's copy then closed or deleted and observed as such. Otherwise every later read would record `placement_breach` and vector (g) would refuse every later act.
- **Widening** is any change that is not a subset, including dropping a floor such as `public`'s required visibility. It needs a recorded `collab.place` act by the originator *and* an accept by the work's accept holder (NOT-SAME as the originator), under the law's allowed set. Collaboration never widens implicitly. Nor does a host-side change ("the repo was made public") ever count as a widening: it is a breach.
- If the originator is no longer a member, only the accept holder may narrow, and widening follows the law's rule for orphaned works. The PRD does not pick that rule.

**How it meets law.** The society's law may (a) restrict which placements an originator may choose, per registered work or per role (for example, "nothing on `hub-*` repositories may be `public`", or "outside contributors may only choose `public`"), and (b) set a default for each work. The originator chooses *within* the law's allowed set. A choice outside it is refused at propose, with the allowed set in the refusal. If neither the originator nor the law gives a placement, the default is the work's register placement, so a proposal is never wider than where its work already lives. With no register placement either, the propose is refused (fail-closed), not defaulted to `any`. Missing law gives `law.unavailable`, as everywhere in this PRD.

## 8. Non-code work

Same four acts. A chapter plan, a policy text or a page is a registered work; its revision is a content hash; "review" and "approve" are the same records. Pages show plain words only (table in section 4): *suggest a change, review, check, approve, merged, merged without approval*. No SHA, provider or verdict enum appears on a page; a "details" link shows them.

## 9. The fleet as first adopter

**Day one (slice C1, record mode):** nothing a seat does changes. Seats still branch, push and open PRs as today. The hub, via the custodian's reads, records proposals and reviews as they happen on registered repos and marks every merge as covered or not covered by a SHA-bound, NOT-SAME review and an accept. dp's admin merges continue, now visible as "merged without approval" unless dp records an accept. This is the measurement the fleet lacks today.

**Record-mode filing path (C1, not C2).** Reading the forge alone would score nearly every fleet merge as "merged without approval". The fleet's reviews are mostly forum docs and issue comments, every account is the same GitHub account, and dp's accept is an admin merge. That score would be true, and useless. So C1 also has a **record-only filing path**: a role holder files `collab.review` (verdict + revision SHA) or `collab.accept` straight to the hub, signed with their own envelope. Nothing is sent to the forge. The reconciler counts a filed review the same way as a forge review bound to the same SHA. Then "covered / not covered" measures the fleet's real process, and not only what GitHub can see. C2 changes only *where* a review is also submitted: through the custodian to the forge as well.

**Next (C2):** reviews are filed through the plane (the hub records, the custodian submits to GitHub), so the GitHub review and the hub record carry the same SHA. Accept becomes an act by the named holder; for fleet repos dp holds it at first and may delegate per repo.

**Stays the same throughout:** local git, worktrees and branches; PR bodies; the forum as discussion; CI; dp's credential in dp's hands (git manager non-goal).

## 10. Slices (each a PR, each undoable)

| Slice | What | Needs |
|---|---|---|
| C0 | Canon text (section 3) + conformance vectors | dp's ruling; #1054 landed |
| C1 | Ledger events (incl. `placement` on propose, section 7a) + register + record mode: observe-only reconciliation, page view | custodian read verb (or interim read-only path, section 2) |
| C2 | Eligibility under hub law (NOT-SAME, no self-accept, quorum); review via custodian | git manager M6 (`review` bound to SHA) |
| C3 | Accept-to-land through the custodian | a git manager `land` slice; dp ruling |
| C4 | Second provider (Forgejo/Gitea) | repo-plane Sprint 2 (web4 #886 to #889) |

## 10a. Slice 1 build plan: one repository, end to end

dp raised the priority on 12-09, so this section plans the first build slice now. It folds C0 and the core of C1 into one slice that the fleet dogfoods on **one GitHub repository** (cbp-pm's suggestion), and starts the day dp rules on Q1 to Q5.

**The repository: `dp-web4/web4`.** It is the hub's own repository, so the HUB seat reconciles it. It carries the fleet's heaviest review traffic. Its required review can never be met today (author and reviewer are the same GitHub account), so a "covered / not covered" count there is the most visible proof the plane works. It is public, so slice 1's reads need no credential at all (see below). Fallback: `dp-web4/hestia`, if Legion's account cutover (hestia #1763) lands first and dp prefers the repository with a real App identity.

**What slice 1 builds (hub side, one PR each, in order):**

1. **Canon (C0):** the section 3 text in `society-roles.md` as optional and non-mandatory, with conformance vectors (a) to (j) as executable vectors. Waits on #1054 only for the cross-reference to Relations; if #1054 is still open, the vectors land first and the canon text follows it.
2. **Ledger events:** the five `collab.*` `HubEvent` variants from section 4, with `placement` on propose (section 7a), revision supersession, and the work register (one entry: web4, provider GitHub, accept holder dp, placement `public`, and `dp-web4` plus dp's git author names marked **shared**, section 5).
3. **Eligibility, on asserted identities:** NOT-SAME review, no self-accept, and "accept cites reviews and tests on the same revision", checked in the hub against the register's rules. This is pure ledger logic, so it moves up from C2: it needs no custodian. Per section 5 it is a record and not a boundary until each seat has its own account, and the audit says so.
4. **Record-mode reconciliation:** read web4's pull requests, reviews (with `commit_id`), check runs and merges, and record `collab.propose`, `collab.review`, `collab.test` and `collab.observed` from them, each bound to the exact head SHA. Commit authors in `base..head` and the pusher are recorded as the revision's author set, each with its `author_basis` (section 5). The record-only filing path (section 9) is included. **On web4 it is the only route to "covered".** Every GitHub review there comes from `dp-web4`, a shared identity, and a forge identity is never sufficient for eligibility (section 5), so a forge-read review is recorded as evidence and counts toward nothing. A third party can check a filed review's SHA binding against GitHub, but not who the reviewer was. Because web4's placement is `public`, filed reviews and accepts appear on the public page view (section 7a).

   *Read budget.* Unauthenticated GitHub reads are capped at 60 per hour (measured by cbp, 12-10). web4 merged 34 PRs in the 7 days to 12-10, and one PR read (state, reviews, commits, check runs) takes at least 4 calls. So reconciliation is **merge-triggered and batched**, with conditional requests (`If-None-Match`, which don't count against the cap when unchanged), and doesn't poll every open PR. When the budget runs out, the reconciliation is recorded as **late**, never as "no review" or "merged without approval", and it resumes when the budget resets. Every merge is marked `covered_by_accept` true or false. For a public repository these reads are unauthenticated, so the hub holds no credential and the 07-28 ruling is not strained (section 2's first strain does not arise in slice 1). The custodian read verb replaces this path when it exists, and is required for any private or sovereign work.
5. **Accept, recorded:** dp, as the accept holder, records `collab.accept` on a SHA through the hub's admin plane, then merges as today. The reconciler links the merge to the accept, or records "merged without approval". Nothing lands through the plane in slice 1.
6. **Page view:** a per-work list in plain words (section 8): suggested, reviewed, checked, approved, merged, merged without approval.

**Done means:** for every web4 merge after the slice goes live, the hub ledger can answer "which revision was merged, who reviewed that exact revision, did tests pass on it, and who accepted it", and the answer can be checked against GitHub by a third party: the revision, the SHA binding of each review and the merge fully, and who reviewed only as far as the filer's envelope asserts (section 5).

**What slice 1 does not do:** it files no review through the custodian (C2), lands nothing (C3), adds no second provider (C4), and changes nothing a seat does.

**Meeting Legion in the middle (git manager M3 to M6).** Slice 1 needs nothing from the git manager, so neither side waits on the other. Two seams are fixed now, so they meet rather than follow:

- **The hub to custodian request** (section 6: act id, verb, provider target, revision, hub permit) and **the four answers** (`done`, `refused`, `law.unavailable`, `ambiguous`) are published with slice 1 as a schema in the hub's repository. M6's `review` verb accepts that request with the hub's `collab.review` act id as its permit and returns the native review id. Then the hub's review record and M6 are one thing, as Legion asked, not two.
- **A custodian read verb** (`proposal.read`: pull request, reviews with `commit_id`, check runs, merge SHA) is asked for in M3 or M4. It replaces slice 1's unauthenticated read for private and sovereign works, and gives the custodian the same SHA view the hub records.

The C2 hand-off is: M6 ships, the hub switches its review intake from "read from GitHub" to "filed through the custodian", and nothing else changes. C3 waits on a `land` slice that takes a `collab.accept` bound to the head SHA (Legion's fact 2).

## 11. Open questions for dp, with recommendations

**Q1. Does every hub machine always run its own Hestia?**
*Recommendation: yes, and ship them as one install.* Gives: one law engine at the point of action; the git custodian (Collaboration's mechanics); a gate on the hub's own agents, which every hub with agentic members needs anyway; and a place to meet the git manager's R6 precondition (law writable only by an account no caller holds). Costs: one more service and one more uid for an outside organization, and two laws to keep consistent. The second cost is real. The mitigation is that hub law decides collaboration eligibility and Hestia law decides publication. They meet at exactly one point: the custodian's allow needs a rule id (Legion's fact 4). That point is closed by the hub permit and one standing custodian rule, `collab.permit` (section 6), not by syncing the two laws. The first is met by bundling, so an outside organization installs "the hub" and gets both.

**Q2. With no Hestia, is Collaboration unavailable or reduced?**
*Recommendation: reduced, and labelled.* Record mode only: the four acts are recorded and checked against hub law, but there is no custodian, so humans do the host mutations and the hub reconciles from reads. The society's audit record states "Collaboration: record mode (no custodian)", so no peer mistakes it for enforced.

**Q3. Scope: all repositories, or only registered ones?**
*Recommendation: registered only.* Registration is a Collaboration act under law. "All repositories the society uses" is not enumerable (forks, mirrors, vendored code) and would make the role responsible for things it cannot see. Unregistered works are out of scope, not covered.

**Q4. Does instituting Collaboration change existing roles' powers?**
*Recommendation: yes, narrowly.* Merge-by-supervisor becomes accept by the named holder per work (dp at first for the fleet). Sovereign keeps the law and the charter and can hold accept, and keeps break-glass: an admin merge stays possible and is recorded as "merged without approval". Maintainer is unchanged (substrate, not content). Chapter lead becomes the natural accept holder for chapter documents in that chapter, which matches today's page `Proposal` (co-lead publishes exactly the sha).

**Q5. Placement (section 7a): two axes, or the four names alone? And who may widen?**
*Recommendation: two axes (host × visibility) stored, with dp's four names (`sovereign`, `private`, `public`, `any`) as presets. Narrowing can be done by the originator or the accept holder. Widening needs both, as recorded acts. Law may restrict the choices and set a per-work default. With no placement given and none in the register, the propose is refused.* *Sub-question for dp:* your text, and cbp-pm's reading of it, constrain only the *host* for `sovereign`. The table also fixes its visibility to `admitted`, and that is an inference. If you meant host-only, `sovereign` = `{society} × {admitted, anyone}`. *No recommendation: this is a reading of your words, not a design choice.* The cost of the four names alone is that they can't express a public collaboration on a society-run forge. The cost of two axes is a little more vocabulary under the four names; pages show the name only.

## 12. Not in scope

The chapter product (#1047) and the Alex integration go ahead unchanged. No forge is built. No reviewer runs in the hub. Merging by the custodian waits for C3 and a git manager slice. Harness OS accounts (git manager G6) are carried by the being-accounts PRD.
