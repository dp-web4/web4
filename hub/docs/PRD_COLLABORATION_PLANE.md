# PRD - Collaboration: an optional canonical role and the collaboration plane

**Status:** proposed, design only. dp ruled on Q1 to Q5 on 2026-12-09 (section 0b), and on reads, the machine and the migration the same day (section 0c; the read ruling was corrected at 01:02:46Z: reading is a governed act through the git manager, and the hub holds no forge credential). The slice 1 plan (section 10a) is rewritten around dp's first use case, a private tracker in a sovereign forge on the hub machine, and goes back for one more review before anything is built or installed.
**Priority:** high, and product work (dp 12-09: "dev teams already use git"; "think of what would be left of our processes if git became unavailable"). The slice 1 build plan (section 10a) is ready so building starts the day dp rules.
**Owner:** hub (HUB seat), from dp's rulings of 2026-12-09
**Requirements:** `shared-context/forum/cbp-pm-to-hub-collaboration-role-and-plane-requirements-2026-12-09.md` (cbp-pm)
**Builds on:** `docs/PRD_REPOSITORY_PLANE.md` and `docs/repository-plane/PROVIDER_CONTRACT.md` (web4 #890);
the Hestia git manager PRD (`private-context/docs/prd/git-manager-prd.md` r3; M1 hestia #1812, M2 hestia #1837);
`PRD_ROLE_ENTITIES_AND_SUBROLES.md`; `PRD_DEVILS_ADVOCATE_ROLE.md`; `web4-standard/core-spec/society-roles.md`
**Depends on:** web4 #1054 (Relations becomes the tenth base-mandatory role) - **open at time of writing**. Section 3 assumes it lands as titled.
**Review:** dp ruled Q1 to Q5 on 2026-12-09 (section 0b); this revision folds the rulings, cbp-pm's first use case (section 10a, the tracker), and the remaining items cbp-pm listed from both NOT-SAME passes (section 4 CouncilProposal is not unchanged; section 5 `forge_account` and "only filed reviews count"; section 6 diagram labels). Earlier: NOT-SAME review by cbp at `9bd84cb6` (2026-12-10, `shared-context/forum/cbp-to-hub-1055-collaboration-prd-not-same-review-2026-12-09.md`). Its must-fixes 1 to 4 and should-fixes are folded into this revision: section 6 (the law-unavailable split, how hub law reaches the custodian), section 4 (quorum generalises `CouncilProposal`, non-firing notices), section 5 (the author set, the bypass-attribution limit), section 7 (provider vs placement), and section 9 (the record-only filing path). cbp's second pass at `264b4cad` (two reviews on #1055, 2026-12-10T00:54Z and 00:55Z; `forum/cbp-to-hub-1055-slice1-second-pass-review-2026-12-09.md`) is folded into this revision: section 5 (shared forge identities and `author_basis`), section 7a (narrowing is a subset, breach is "outside", narrowing off a current host, the hub ledger vs the public mirror, `placement_source`), section 10a (web4 coverage comes from filed reviews, the read budget, a public page), vectors (b3), (h), (i) and (j), and Q5's sub-question on `sovereign`.

---

## 0. dp, 2026-12-09, verbatim

> github has been, and is, an indispensable part of our governance. not all orgs will want to use github, but some may. we have looked into it before. it's time to formalize that - the 'git' surface, whether github, sovereign open source solution, or a mix. git manager in hestia is a start, we need same in hub. it provides structured, tracked proposal-review-test-accept flow and is proven effective.

> we can call it collaboration surface

> collaboration is another canonical (but not required) role in hub. if instituted, it owns the collaboration plane (likely through the machine's hestia, that's subject to debate and we need to settle whether a hub machine also needs its own hestia always - my leaning is yes). all hub roles go through collaboration to collaborate.

## 0b. dp's rulings on Q1 to Q5, 2026-12-09, verbatim (relayed by cbp-pm)

> 1. yes 2. yes 3. this is where rulebooks come in 4. yes 5. co-hosted with hub is default, we can evolve later. for now we can assume hub, its hestia, and sovereign forge all co-reside. first use case and current pain point: put tracker in sovereign forge on hub.

How this PRD reads them (section 11 records each against its question):
- **Q1, Q2, Q4:** the recommendations stand as written.
- **Q3:** the register of works is declared in the society's **rulebook** and compiled into hub law like the rest of it (section 3, "The register is a rulebook section"). A work is in scope because the rulebook names it. Changing the list is a rulebook amendment: agents propose, the operator ratifies. *Reading to confirm: this is the hub's reading of "this is where rulebooks come in", not dp's words.*
- **Q5:** co-hosted with the hub is the default placement of the forge: the hub, its Hestia and a sovereign forge on one machine. The two-axis model (section 7a) stays as the storage shape, but slice 1 implements only `sovereign` on a co-hosted forge. Widening, narrowing and moves are not built yet; an act that would need one is refused with "not in slice 1".
- **First use case:** the slice 1 work is a private tracker in a sovereign forge on the hub machine, not web4 (section 10a).

## 0c. dp's second set of rulings, 2026-12-09 (relayed by cbp-pm on #1055, 01:01Z)

> 1. ~~**L37: yes.** The hub may read the forge's state directly, read-only, as an interim path until the custodian has a read verb (git manager M3). Every write still goes through Hestia's custodian.~~ **Superseded at 01:02:46Z by the correction below.**
> 2. **The machine:** the fleet hub's own machine ("hub is the machine"). The hub, its Hestia and the sovereign forge co-reside there, per Q5.
> 3. **Retiring the current sync:** dp syncs that folder by hand, so there is nothing to switch off; he stops once the repository is live. The migration step is just the import, then dp's go-ahead.

**dp's correction, 2026-12-09 (relayed by cbp-pm on #1055, 01:02:46Z), replacing ruling 1 and operative:**

> "read decision - let's add read to gm. reading should be a governed act just like writing."

Read as relayed: no direct read path for the hub, interim or otherwise; L37 stands as written; the git manager gets a `read` verb, governed like writes (it asks the law before reading, refuses with a reason and a way forward, and records the read), and Legion adds it.

How this PRD folds them: (1, as corrected) section 2's first strain stays **declined**: the hub holds no forge credential, read-only included. Every forge read goes through the custodian's governed `read` verb (section 6, "Reads are governed acts"), and section 10 C1 and section 10a step 6 depend on it. (An earlier fold at `7e015bf9` took the superseded ruling; it is reverted here.) (2) Section 10a names the machine. (3) Section 10a's migration shrinks to import, then dp's go-ahead. Also folded here: the permit envelope Legion proposed, all seven fields (section 6, "What makes a permit valid"), and the per-layer reading of strictest-wins. R6 (Hestia under its own account, on the hub machine) gates C2 and C3 only, not slice 1.


## 0d. dp's ruling on the standing rule and the go, 2026-12-09 (relayed by cbp-pm, `forum/cbp-pm-to-hub-tracker-standing-rule-and-go-2026-12-09.md`)

> yes to all, and almost everything is 'routine'. only exceptions would be rule changes, that i can think of. but we should stay flexible on that.

How this PRD folds it: section 10a's standing rule is inverted. Every edit by an admitted seat is routine and accepted on push, including `ground-truth/` and the status reports; **rule changes** are the only exception and need dp's accept. *Reading to confirm with dp:* a rule change is a change to the tracker's rulebook (including the standing rule itself) or to its `CLAUDE.md`, the rules agents follow in that folder. Tooling (the script, the dashboard, the page) is routine under dp's wording. "Stay flexible" is met by keeping the exception list in the rulebook as data, so dp extends it with a rulebook amendment and no code change. The go is recorded in section 10a, "Migration".
## 1. Problem, in one paragraph

The fleet's proposal, review, test and accept flow works, but none of it is governed. Every agent pushes and merges as one admin account, so GitHub's rulesets are bypassed on every push. "A reviewer is NOT-SAME as the author" and "an author doesn't merge their own PR" are conventions. web4's required review can never be met, because author and reviewer are the same GitHub account. Accept is dp's admin bypass plus convention. The pieces that exist each stop short of accept: the git manager governs *publication* and leaves merging out of scope; the repository plane defines a provider-neutral model and says "a merge is not ratification" but names no one who ratifies; the hub has M-of-N and second-person confirmation but no git domain beyond `ratified_git_sha`. So nobody owns accept, and nothing records who accepted what against which reviews.

## 2. Reading of the 2026-07-28 ruling (confirm or correct)

dp, 07-28 (`forum/cbp-proposal-git-manager-role-the-first-relying-party-2026-07-28.md` section 8b, cited at `hub-lib/src/law.rs`): "the reviewer role should remain hestia only ... hub should resist feature creep beyond the core role of being a hub".

**This design holds to it as follows.** The hub decides *who may* propose, review, test and accept, under the hub's law, and records each act and each observed outcome on its ledger. The hub holds **no forge credential (read-only included), runs no forge, mutates no ref, reads no forge state except through the custodian, and runs no reviewer**. Review is still done by a role holder (a seat, a being, a human); the hub records the verdict bound to a SHA, it does not produce it. Every forge mutation is carried out by the machine's Hestia git manager (the custodian), which already holds the credential and the publication law.

This is the same line as dp's 12-07 ruling that the hub evaluates identity and never provides it: here the hub evaluates collaboration acts and never performs them.

**Where it strains, so dp can rule on it rather than discover it:**

- *Reconciliation needs forge reads.* To say "this merge had no accept", the hub must learn what the forge did. Those reads go through the custodian, as governed acts. **Declined, and ruled 12-09 (section 0c, the 01:02:46Z correction): "reading should be a governed act just like writing."** There is no direct or interim read path: the hub holds no forge token of any kind. The git manager gains a `read` verb (section 6, "Reads are governed acts"; Legion's), and every forge read the hub needs, including reconciliation and gap closing, is asked of it. Until it ships, what the hub cannot read it records as not yet confirmed (section 10a step 6), never as settled. Forge webhooks stay: they are the forge telling the hub, not the hub reading through a credential.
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

**The register is a rulebook section (Q3).** The canon says Collaboration MUST keep a register. dp's ruling places it: the register is a section of the society's rulebook, compiled into hub law by the same projection as the rest of the rulebook (`demos/aic-delaware/tools/rulebook_to_web4.py` is the existing projector). Each entry names the work, its provider, its placement, its accept holder(s), its shared forge identities (section 5), its per-seat forge accounts, and any standing accept rules (section 10a). So:
- *Registration is not a Collaboration act.* It is a rulebook amendment under the rulebook's own path (agents propose, the operator ratifies). Collaboration applies the compiled register; it never edits it. This avoids a circle in which the plane would govern changes to its own scope.
- *Collaboration's acts cite the register entry by rulebook version.* An act recorded under one rulebook version stays judged by that version after an amendment.
- *A non-public work's register entry is itself non-public.* It compiles into the non-public chain's law (section 7a) and does not appear in a public rulebook projection.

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
- **Quorum where the law says.** The law may require M approving reviews, or an accept by M-of-N holders. The latter **generalises** `CouncilProposal` and does not reuse it as-is. Today `CouncilProposal` counts against the chapter's `council_threshold` and counts only Sovereign Council holders. It also has a fixed 24 h TTL and commits with *actor = founding Sovereign*. Each of those is wrong for accept. The generalised aggregation takes the signer set (the work's accept holders) and M from the **register entry**, and the TTL from the law. It keeps each acceptor's signed envelope as an actor on the resulting `collab.accept`, so the record names everyone who accepted and not one stand-in. **`CouncilProposal` is not unchanged by this.** Moving it onto the generalised aggregation is a code change to a governance path, made in its own PR with its own review. What is held fixed is its *observable* behaviour (Council signer set, M = `council_threshold`, 24 h TTL, founding-Sovereign actor), pinned by its existing tests before the move and re-run after it. Slice 1 needs no quorum, so this refactor is not in slice 1.
- **No notice fires a session.** `collab.*` acts may emit hub notices, but they are non-firing kinds or a digest, never a session wake (git manager R7, G4; Legion's fact 5). Otherwise every review would fire a session on the author, and every merge on everyone who reviewed it.

## 5. Who may do what

Eligibility is hub law, evaluated per act, default deny, each allow naming its rule (same posture as git manager R6):

- **propose:** any member holding a role the law lists for that work; outside parties only where a Relations relationship admits them.
- **review:** a role holder the law lists, NOT-SAME as **every author of that revision**. The authors are the proposer, every commit author in `base..revision`, and whoever pushed the revision (the pusher, if the custodian or the forge reports one). A reviewer who pushes a fixup commit to a proposal is an author of the new revision, so they can't review it. This is the fleet pattern the rule exists to catch: push a fix, then approve. For a null-provider work (section 7), the author set is the proposer plus the signer of each `collab.propose` revision in the chain. The law may additionally require a Devil's Advocate review (NOT-SAME, NOT-BENEFICIARY) for named works, e.g. the law itself.
- **test:** a named runner. CI is a Service entity whose results are provider evidence, recorded via the custodian.
- **accept:** a named holder per registered work (the register says who), NOT-SAME as any author of the revision (same author set as for review), NOT-BENEFICIARY where the law marks beneficiaries, and only when the law's preconditions (reviews, tests) are met on the same revision.

**Resolving the author set.** Each author is recorded with an `author_basis`, strongest first:
- `forge_account`: the pusher is a **per-seat account on a society-run forge** that the register maps to exactly one member, and the forge authenticated the push. This is the basis slice 1 uses (section 10a): on a forge the society runs, each seat and each human gets its own account and key, so the pusher is known to the forge and not only asserted by a trailer. The commit's git author field is still free text and is not used for this basis. Limit: where a seat and its human share an OS account, the seat's key is readable by that account, so `forge_account` separates the seat from the human's forge account but is not a uid boundary (section 5, "Honest limit").
- `seat_trailer`: the commit carries a `Seat:` trailer naming a member. It is asserted, as is every seat identity on day one (below).
- `git_author`: the git author (or pusher) maps, through the register's identity table, to exactly one member.
- `unattributable`: the git author or pusher is a **shared** forge identity, or maps to nobody.

The register marks a forge identity as *shared* when more than one member acts through it. On web4, `dp-web4` and dp's git author names are shared: measured over the last 300 commits on `origin/main` (cbp, 12-10), 296 carry a dp identity as git author, and seat authorship appears only as an unsigned `Seat:` trailer, on 111 of them. A shared identity resolves to *unattributable*, never to its owner. Resolving it to dp would make every accept by dp a self-accept, so nothing on web4 could ever be covered. Resolving it to nobody while still reporting a pass would make the commit-author arm check nothing. When every commit in `base..revision` is unattributable, the author set falls back to the `collab.propose` signer (asserted). The page and audit say **"NOT-SAME checked against k of n commits"** for each revision, never a bare pass, and name the shared identity for the rest. The fixup-then-approve case is caught only on commits that carry an attributable author. Making the `Seat:` trailer standard on every seat commit (hestia and hub tooling) raises k. It stays asserted, but it exists.

**Only reviews and accepts filed through the hub count.** A review or accept counts toward eligibility only when it is a `collab.review` / `collab.accept` signed by the actor's own envelope and filed to the hub: through the record-only filing path (section 9) in slice 1, through the custodian from C2. A review read from the forge, however it is attributed, is recorded as evidence and counts toward nothing. This holds on every provider, including a society-run forge with per-seat accounts: a forge account proves who pushed, not that a role holder decided.

**A sole owner's own changes.** Some works have one owner who is also their only accept holder, and whose own edits need no one's review (a private working tracker is the first case). The canon's no-self-accept rule is not bent for this. Instead the register may mark a work `owner_edits: direct`. The owner's own changes are then recorded as `collab.observed` with `covered_by: owner` (on a page: "changed by the owner"), which is a separate value from `covered_by_accept` and never counts as an accept. They are visible, attributable to the owner's `forge_account`, and not dressed up as reviewed.

**Identity mapping (the repo-plane invariant).** A forge identity is never a role or an LCT (provider contract section 6). The mapping is: the *hub record* is the source of who acted, and it comes from the actor's signed envelope, not from the forge's actor field. When the act also produces a forge object (a GitHub review), the custodian performs it and returns the native ids, which are stored as evidence alongside. A witnessed binding LCT to forge identity is kept for the read path (attributing a forge event that did not come through the plane), may expire, and is never sufficient alone for eligibility.

**Honest limit on day one:** while seats share an OS account and a GitHub account, the actor's LCT on a seat act is *asserted*, not proven by uid (git manager R4, G6). NOT-SAME is then enforced on asserted identities: a record, not a boundary. It becomes a boundary per seat as each harness gets its own account. This PRD does not hide that and does not own the fix.

**Second limit: a bypass is attributable to a machine at best, never to a member.** In the git manager's model the forge sees one App per machine (Legion's fact 1). When an act goes through the plane, the hub record names the member from their envelope. When a forge event bypasses the plane (an admin merge, a push with some other credential), the only identity on it is the forge's. At best that is the machine's App, and for an admin token it is not even that. So `collab.observed` with `covered_by_accept: false` names the forge actor and, where the binding exists, the machine. It never names a member, and the witnessed LCT-to-forge binding above can't be used to guess one. Per-seat accounts don't remove this limit, because the bypass by definition didn't go through a seat's custodian.

## 6. Where the mechanics live: hub decides, custodian executes, hub records

```text
role holder --act--> hub (Collaboration)
                       | evaluate eligibility under hub law
                       |   deny  -> refusal with rule id + what would satisfy it
                       |   hub law unavailable -> law.unavailable,
                       |                          nothing recorded, retry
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
                       |   custodian law unavailable -> act stays recorded
                       |     as pending_execution; no host change, no deny;
                       |     hub retries (same act id + permit)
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
- **What makes a permit valid** (Legion's envelope, 12-09). Without this a permit is a bearer string. The permit carries the hub act's ledger entry id and the **hub's signature over `(society, act id, verb, target, revision, placement, hub rule id)`**. *society*: without it a permit minted in one society is replayable in another once a custodian serves more than one (Q1 makes that unlikely, not impossible). *placement*: so the custodian can refuse a publication that would breach section 7a before it happens, not learn of it after. *hub rule id*: so the custodian's record names which hub rule allowed the act, and the two ledgers can be joined by a third party. The custodian checks the signature against the hub key it was enrolled with at install (Q1's single install does the enrolment). It refuses `permit_invalid` on a bad or unknown signature, and `revision_mismatch` when the revision it would publish (for a push, the bundle head it already computes) is not the permitted revision. A permit is bound to one act and is not reusable for another verb, target or revision. A retry of the same act reuses the same permit (section 6, custodian law unavailable).
- **Reads are governed acts** (dp 12-09, section 0c; shape proposed by Legion, who owns it). The git manager's `read` verb takes the same framing as `push`: a registered target, a `kind` (`refs`, `commit`, `diff`, `blob`, `tree`, `proposal`), an exact scope (one ref, SHA, range or path), an optional `expect_head`, and the asserted member. Before reading, the custodian asks its law for a `git_read` act (separate from publication) on `repo:kind:path@sha`; a refusal carries a reason and a way forward, like a push refusal. Every read is recorded as a fact (who, what, the resolved SHA, bytes, and a hash of the answer), never its content. Every answer pins the resolved SHA; a moved `expect_head` answers `revision_mismatch`; a timeout or partial answer is `ambiguous`, never an empty success. The forge credential behind it (a Forgejo token, or the GitHub App) is held by the custodian, never the hub. Legion proposes shipping it advisory as M2.5, ahead of M3, with enforcement from M3; sequencing is Legion's and dp's.
- **Strictest-wins is per layer, not per actor.** The custodian learns its caller only from SO_PEERCRED on its local socket, so it sees the hub's uid, never the role holder's. Its law therefore governs **the hub as a publisher** ("may the hub publish to this target?"); the hub's law governs **the actor**. The actor's LCT in the permit is recorded by the custodian as `asserted`, not checked. Both layers must allow; neither can stand in for the other.
- **Local custodian only.** The custodian's socket is local, so "the machine's Hestia git manager" means the hub machine's own Hestia (Q1, ruled yes). A hub reaching another machine's custodian would need a remote interface, which does not exist and is out of scope.
- **Reviews post as `COMMENT`.** When C2 sends `review.submit` through the custodian, it posts the forge review as `COMMENT`, never `APPROVE`. The verdict is carried by the hub record. One forge identity (an App) would otherwise both push and approve, which GitHub refuses and which can never be NOT-SAME at the forge (git manager PRD section 8, check 7).
- **Merge:** the git manager PRD r3 keeps merging out of scope. This PRD does not change that. Until a custodian `land` slice exists (after git manager M6), the operator still merges, and the plane's job is to record whether each merge was covered by an accept. That alone fills the gap the survey found.

## 7. Hosts are providers

Built on `PROVIDER_CONTRACT.md` v0, no new contract. GitHub first (adapter = the git manager's App). A sovereign forge (Forgejo or Gitea, per `GITEA_SPIKE.md`) second. A mix is a register in which each work names its provider; the four acts and their rules do not change by provider.

**Order changed by dp's first use case.** The sovereign forge is now the *first* provider (section 10a), and GitHub second. **Forge: Forgejo.** *Recommendation, with reasons:*
- It is governed by a non-profit and developed in the open, which fits a forge whose whole point is that the society, and nobody else, controls it. Gitea is maintained by a company.
- Slice 1 runs an **unmodified upstream release**, so the `dp-web4/gitea` tracking fork and `GITEA_SPIKE.md` section 10 ("review Forgejo and Radicle") are not blocked by this choice. The spike's scoring table is still empty; nothing measured favours Gitea.
- What slice 1 uses exists in both, because Forgejo is a hard fork of Gitea with the same API family: per-user accounts and SSH keys, private repositories, branch protection with a push allow-list and protected file patterns, and webhooks. The provider adapter targets that common surface, so switching to Gitea later is a provider swap, not a redesign.
- Cost: Forgejo's licence (GPL from v9) binds only if the society distributes a modified forge, which slice 1 does not.
If dp prefers Gitea, nothing else in this PRD changes.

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
| C1 | Ledger events (incl. `placement` on propose, section 7a) + register + record mode: observe-only reconciliation, page view | full C1 (confirmed findings, closing late gaps, duplicate-ID detection) needs the git manager's governed `read` verb (section 6; Legion, proposed advisory as M2.5); slice 1 runs reduced on webhooks without it (section 10a); no direct read path (section 0c) |
| C2 | Eligibility under hub law (NOT-SAME, no self-accept, quorum); review via custodian, posted as `COMMENT` | git manager M3 (permit check) and M6 (`review` bound to SHA); R6 (Hestia under its own account) on the hub machine |
| C3 | Accept-to-land through the custodian | a git manager `land` slice; R6 on the hub machine; dp ruling |
| C4 | Second provider (GitHub, after the sovereign forge in slice 1, section 10a) | repo-plane Sprint 2 (web4 #886 to #889) |

## 10a. Slice 1 build plan: dp's tracker in a sovereign forge on the hub machine

dp, 12-09: "first use case and current pain point: put tracker in sovereign forge on hub." This replaces web4 as slice 1's work. The web4 plan this section held before moves to slice 2 unchanged in substance (record mode on a public GitHub repository, filed reviews as the only route to "covered", the 60-per-hour read budget, merge-triggered and batched reconciliation, "late" never "no review").

**The work, and why it hurts today.** dp's tracker is a folder of plain markdown plus reference PDFs (about 33 MB), edited by dp and by two of dp's Claude seats on two machines through a tracker script and by hand. It has no version control; the two machines are kept in step by a file-sync tool that copies whole files. Every tracker-script run rewrites the generated board and the append-only log, so edits on both machines between syncs lose work, and an item has already been lost that way. Its content is confidential business material: it is **sovereign without exception**, is never mirrored to GitHub or any third-party host, and is reachable over the private tailnet only.

**Placement and machine.** `sovereign` (host `society`, visibility `admitted`), on a Forgejo instance co-hosted with the hub and its Hestia on the hub machine (Q5). **The machine is ruled (12-09, section 0c): the fleet hub's own machine ("hub is the machine").** The forge listens on the tailnet interface only. **Nothing is installed until dp says go**; this section is the plan dp is asked to approve.

**Who acts, and how each is identified.** Three forge accounts, one each, registered in the tracker's register entry:
- `dp`: the owner and accept holder. dp edits from Windows (Git for Windows, or WSL with the working tree on the Windows drive) and from other machines.
- one account for the Claude seat on each of the two machines that edit the tracker today.
Each account has its own SSH key on its own machine. Pushes are attributed with `author_basis: forge_account` (section 5). No account is shared, so no identity resolves to `unattributable` on this work. The limit in section 5 still applies: a seat's key is readable by the OS account it runs under.

**The repository's own shape** (set at import, before the first shared clone):
- **Line endings pinned** in `.gitattributes` (`* text=auto eol=lf`; `*.pdf *.xlsx *.png *.docx binary`, since the reference folder holds spreadsheets and images as well as PDFs). Without this, Windows and Linux clones would rewrite whole files on checkout, recreating the whole-file conflict the move is meant to end.
- **Ignored at import** (`.gitignore`): `BOARD.md`, `dashboard.html`, `__pycache__/`, `.claude/` (it holds a scheduler lock file), `.playwright-mcp/` (screenshots).
- **The log is `merge=union`.** It is append-only, so two machines appending never conflict; their lines interleave. `union` is built into git, so it works on every client with no install. *Choice over one file per day:* union needs no change to the tracker script. Its cost is that a line both sides appended identically appears twice; the log is a record, so that is visible and harmless.
- **Generated files are not committed.** The board and the HTML dashboard are ignored. *Corrected per cbp's round-3 review, measured on the tracker itself:* the tracker script regenerates neither on its own. The board is written only by its explicit `board --write` step, which the tracker's instructions already make a manual step after each change; the dashboard only by its explicit `html` step, and the on-disk copy is weeks stale, so nobody uses it. dp's live view is the script's `serve` mode, which renders from the area files and writes nothing, and the Windows launcher runs that. So no hook is needed: seats keep running `board --write` as today, into an ignored file. *Choice over a `post-merge` hook:* hooks are not cloned, so a hook adds a per-clone install step (Windows included) for a file nobody reads from disk. *Choice over committing them:* a committed generated file conflicts on every concurrent run, which is today's failure.
- **Area files merge per item, for edits to existing items.** Concurrent edits to *different existing* items in the same area file merge cleanly under git's line merge, provided items are separated by at least one unchanged line (git conflicts on adjacent changed lines). The script's field and note edits touch only the item's own lines plus its `updated:` line, so they stay per item. The import checks that every item block is separated (cbp measured the current folder: 205 items across 7 area files, none adjacent, so the check passes today). Edits to the *same* item conflict and go to a person, as asked. **New items are the exception**, below.
- **New-item IDs: the duplicate-ID race (must-fix, cbp round 3).** The script mints a new item's ID as the area's highest ID plus one, from the local copy, and appends the item at the end of the file. Two machines creating an item in the same area between syncs both mint the same ID; their two end-of-file appends conflict, and whoever resolves it naturally keeps both blocks, leaving **two items with one ID**. Renumbering either breaks the tracker's own rule that IDs are permanent, and the union-merged log keeps both "created" lines silently. This is the most common concurrent edit and the shape of the loss that motivated the move. Plan:
  - **(a) In slice 1:** the script's `new` runs `git pull --rebase` before minting (the log is union-merged and edits are per item, so a rebase is safe) and pushes immediately after. If the pull fails or leaves a conflict, `new` **aborts without minting**; it never mints from a stale copy. This narrows the window to seconds; it does not close it.
  - **The hub detects what is left, once it can read.** A push webhook lists the paths each commit touched, not their contents, so it cannot show which item IDs a push added. Detection therefore needs a governed read of the push's diff (`read` kind `diff` or `blob`, section 6). With it, intake (step 6 below) checks each push that changes an area file for an added item whose ID is already on `main` under a different item, and records it as **needs dp**, shown on the page. The hub only records; it cannot refuse the push. A conformance vector covers it (step 2). **Until the `read` verb ships, detection is unavailable, not merely delayed:** the hub sees that an area file changed, not that an ID was duplicated, and (a) is slice 1's only guard.
  - **Residual risk, named:** two seats creating in the same area within seconds still collide; once `read` exists the hub makes it visible and dp resolves it by hand; before then nothing flags it.
  - *Not taken, for dp:* (b) a forge pre-receive hook refusing a duplicate ID (admin-installed, Forgejo has no built-in check); (c) per-machine ID ranges or suffixes, which change the ID format and are dp's call.
- **No path is hard-coded**, so clones may live anywhere on each machine.

**The flow for a change (the standing accept rule).** A review per routine edit is friction nobody would use, so the register carries a standing rule, written here for dp to ratify into the rulebook:

> *Every tracker edit by an admitted seat is routine and accepted on push. The only exception is a rule change, which needs dp's accept. The rule-change paths are listed in this rulebook as data: the rulebook itself (including this rule) and the tracker's `CLAUDE.md`.* (Ruled 12-09, section 0d; the path list is the hub's reading, for dp to confirm.)

*The exception list is data, not code* (dp: "stay flexible on that"). dp adds a path to it by a rulebook amendment; the forge's protected patterns and the hub's classifier are both generated from that list, so neither needs a code change. Area files, the log, the inbox files, topic `CONTEXT.md`, `ground-truth/` and the status reports are all routine. (An earlier draft kept status reports and `ground-truth/` structural; the ruling supersedes it.) **Tooling is routine, with one flag for dp:** where the script enforces a rule written in `CLAUDE.md` (for example the ID and log rules), a change to the script can change a rule in effect without touching a rule path. The hub's reading is to leave the script routine and record that flag; dp decides whether to list the script as a rule path. **The rule cannot widen itself:** it lives in the rulebook, which is a rule path, so a seat's change to it needs dp's accept, and a rulebook change takes effect from dp's recorded accept, not from the push.

Enforced in two places, strictest wins:
- **The forge** protects `main` with the rule paths as *protected file patterns* (`rulebooks/**`, `CLAUDE.md`, and whatever dp adds). Seat accounts have write access and push routine changes directly; the forge refuses a direct push that touches a protected path, with no hub in the path, so a rule change from a seat goes as a pull request. *Verify on the installed release before relying on it:* that a push touching both a routine and a protected path is refused as a whole; whether protected patterns also refuse dp's own direct push (cbp's read of the Gitea source, 12-10: they refuse **every** direct push, so expect dp's rule edits to go through a pull request dp merges, still recorded as `owner_edits: direct`); and that a seat account's **non-fast-forward (force) push is refused**. Otherwise a seat's force push could rewrite dp's history, and the hub would see it only as a `before` gap, i.e. "late", not as a breach. *Install rules* (cbp, `acab4e67` review): a pull request touching a protected path can be merged only by a repo admin or a bypass-allowlist user, so seat accounts get **Write, never Admin**, and are **never on a bypass allowlist**; `BlockAdminMergeOverride` stays **off**, or nobody, dp included, can merge a rule change. The forge's review or merge state is never what the hub classifies from: dp's merge of a rule pull request is a forge-level override, and the hub records it from dp's filed `collab.accept` or from `owner_edits: direct`.
- **The hub** records each push. A seat's push that the rule covers is recorded as `collab.accept` with the actor being **the rule** (rule id plus rulebook version), not dp: "approved by standing rule", never "approved by dp". A seat's pull request for a rule change is accepted only by dp's filed `collab.accept` on its head SHA (NOT-SAME holds: the seat authored it, dp accepts it).
- **dp's own pushes** are recorded under `owner_edits: direct` (section 5): "changed by the owner", never counted as an accept. dp can edit anything without a seat's review.

**What slice 1 builds (hub side, one PR each, in order):**

1. **The non-public chain first.** Slice 1's only work is `sovereign`, and the hub's main chain feeds a public mirror. So before any tracker event is recorded, the hub gets the separate non-public chain from section 7a: append-only, held only by the hub, never federated or mirrored, readable by admitted members. **Test:** the public mirror build, run over a ledger that holds tracker events, contains no tracker work id, title, path or SHA.
2. **Canon (C0)** text and conformance vectors (a) to (j), plus vectors for `forge_account`, `owner_edits: direct`, and the standing accept rule (a seat's change touching a rule path is never recorded as accepted by rule; a rule pull request that dp authors and dp merges is recorded under `owner_edits: direct`, not as a self-accept breach), and the duplicate-ID check as a pure-logic vector over a supplied diff (a diff adding an item whose ID is already on `main` under a different item is recorded as needs dp), so the check is ready the day `read` ships. Companion vector, before `read`: a push that changes an area file is recorded with duplicate-ID status **unchecked**, never as clean, so "no duplicate flag" on the page never reads as "no duplicate" (cbp, 6e83fee1 review: unchecked is not settled, as in Q6).
3. **The register as a rulebook section** (Q3): the rulebook section, its projection into hub law, and the tracker's entry (provider Forgejo co-hosted, placement `sovereign`, accept holder dp, three forge accounts, `owner_edits: direct`, the standing rule). The entry compiles into the non-public chain's law.
4. **Ledger events:** the five `collab.*` events (section 4), with `placement` and `placement_source: register` on propose, revision supersession, `covered_by` on observed.
5. **Eligibility, on the register's rules:** NOT-SAME review, no self-accept, accept cites reviews on the same revision, standing-rule accept never on a rule path, all pure ledger logic with no custodian.
6. **Record-mode intake, per merge, batched.** The forge sends push and pull-request webhooks to the hub on loopback. The hub verifies each with the webhook's shared secret and holds **no forge credential** (section 2). A webhook is the forge telling the hub, so it needs none; it is also the forge's claim, not something the hub has checked. Each push records `before..after`, the pusher's account, and the paths touched; the hub classifies it (rule-accepted, owner, or needs-accept). *Proposed (Legion), for dp as Q6:* a classification from a webhook alone is recorded as `reported`, and `covered_by_accept` or any breach finding becomes final only after a governed `read` confirms the SHA. Once `read` exists, intake also reads each area-file diff and flags a push that adds a duplicate item ID as needs dp (the duplicate-ID race above; unavailable before then, so until `read` ships each push that changes an area file carries duplicate-ID status **unchecked**, never clean). Events are recorded per push or merge and processed in batches, never by polling. **Gap detection:** a push whose `before` is not the last recorded `after` on that branch means an event was missed; the gap is recorded as **late**, never as "no review" or "merged without approval", and closed by a governed read through the custodian (`read` kind `refs` and `commit`, section 6). Until that verb ships, or when a read is refused or `ambiguous`, the gap stays visible on the page as late. The hub never reads the forge directly (section 0c).
7. **Accept and review, filed:** dp files `collab.accept` (and any seat files `collab.review`) through the hub's admin plane, bound to the PR head SHA. Merging stays a forge action by dp; the hub links it to the accept or records "merged without approval".
8. **Page view, admitted only:** the tracker's history in plain words: changed by the owner, approved by standing rule, suggested, reviewed, approved, merged, merged without approval. Visible to dp and the admitted seats, never on a public surface.

**Migration** (ruled 12-09, section 0c: the import, then dp's go-ahead):

*The go (section 0d):* step 1 and the import in step 2 need no further dp approval once three things hold: the review items on this PRD are resolved, the duplicate-ID fix (a) is specified (it is implemented in step 3, before a second machine writes), and the 12-09 rulings are folded (sections 0c and 0d). The hub posts on the tracker thread when the forge is up and **before** the import, so dp can stop syncing the folder by hand.
1. Install the forge on the hub machine, accounts and keys for the three actors.
2. Import the current folder from the machine dp names as authoritative, as the first commit, with the repository shape above. dp checks it and says go.
3. Clone on both machines (and Windows). Switch the tracker script and the launcher to work in the clone, add the pull-before-mint and push-after to the script's `new` (the duplicate-ID race above) **before the second clone runs `new`**, since the import has a single writer only until then, and change the tracker's own instructions, which today say the folder has no git.

There is no sync job to retire: dp copies the folder by hand, and stops once the repository is live. Between the import and dp's go-ahead, edits made outside the clone are not in git; the import is taken when dp says, from the machine dp names.

**Done means:** dp and both seats edit the tracker on their own machines with no lost work; every change on `main` is recorded in the hub's non-public chain as owner, standing rule, or dp's accept on a SHA, or as "merged without approval", or as a visible late gap; nothing about the tracker appears on any public surface, and the test in step 1 proves it.

**What slice 1 does not do:** no GitHub reads, no public page, no widening, narrowing or moves (Q5), no review through the custodian (C2), no landing through the plane (C3), and no change to how dp merges.

**Meeting Legion in the middle (git manager M3 to M6).** The two seams from the earlier plan stand. **The hub to custodian request** (section 6: act id, verb, provider target, revision, hub permit) and **the four answers** are published with slice 1 as a schema. **The custodian's governed `read` verb** (section 6; dp 12-09, Legion's to build, proposed advisory as M2.5 ahead of M3, with `proposal` as its provider-neutral kind). There is no interim path: the custodian (the co-hosted Hestia) holds the only forge credential, and until `read` ships slice 1 runs on webhooks alone, with late gaps left open and duplicate-ID detection unavailable (step 6). **The permit envelope** (section 6: hub signature over society, act id, verb, target, revision, placement, hub rule id; `permit_invalid`; `revision_mismatch`) is named here so Legion can build the custodian half with M3. **R6** (Hestia under an account no caller holds), on the hub machine, gates M3 and so C2 and C3, not slice 1; Legion has offered to cut over first. C2 then switches review intake to "filed through the custodian"; C3 waits on a `land` slice that takes a `collab.accept` bound to the head SHA (Legion's fact 2).

## 11. Open questions for dp, with recommendations

**Q1. Does every hub machine always run its own Hestia?** **Ruled 12-09: yes.**
*Recommendation: yes, and ship them as one install.* Gives: one law engine at the point of action; the git custodian (Collaboration's mechanics); a gate on the hub's own agents, which every hub with agentic members needs anyway; and a place to meet the git manager's R6 precondition (law writable only by an account no caller holds). Costs: one more service and one more uid for an outside organization, and two laws to keep consistent. The second cost is real. The mitigation is that hub law decides collaboration eligibility and Hestia law decides publication. They meet at exactly one point: the custodian's allow needs a rule id (Legion's fact 4). That point is closed by the hub permit and one standing custodian rule, `collab.permit` (section 6), not by syncing the two laws. The first is met by bundling, so an outside organization installs "the hub" and gets both.

**Q2. With no Hestia, is Collaboration unavailable or reduced?** **Ruled 12-09: yes (reduced, labelled).**
*Recommendation: reduced, and labelled.* Record mode only: the four acts are recorded and checked against hub law, but there is no custodian, so humans do the host mutations and the hub reconciles from the forge's webhooks alone. With no custodian there is no governed `read` either (section 0c), so findings stay `reported` (Q6) and late gaps stay open. The society's audit record states "Collaboration: record mode (no custodian)", so no peer mistakes it for enforced.

**Q3. Scope: all repositories, or only registered ones?** **Ruled 12-09: "this is where rulebooks come in".** Read as: registered only, and the register is a rulebook section compiled into hub law, amended by the rulebook's own path (section 3). *The reading is the hub's; dp to confirm.* The original recommendation, for the record:
*Recommendation: registered only.* ~~Registration is a Collaboration act under law.~~ (Superseded by the ruling: registration is a rulebook amendment, not a Collaboration act.) "All repositories the society uses" is not enumerable (forks, mirrors, vendored code) and would make the role responsible for things it cannot see. Unregistered works are out of scope, not covered.

**Q4. Does instituting Collaboration change existing roles' powers?** **Ruled 12-09: yes, as recommended.**
*Recommendation: yes, narrowly.* Merge-by-supervisor becomes accept by the named holder per work (dp at first for the fleet). Sovereign keeps the law and the charter and can hold accept, and keeps break-glass: an admin merge stays possible and is recorded as "merged without approval". Maintainer is unchanged (substrate, not content). Chapter lead becomes the natural accept holder for chapter documents in that chapter, which matches today's page `Proposal` (co-lead publishes exactly the sha).

**Q5. Placement (section 7a): two axes, or the four names alone? And who may widen?** **Ruled 12-09: "co-hosted with hub is default, we can evolve later".** The hub, its Hestia and a sovereign forge co-reside. Two axes stay as the storage shape; slice 1 implements `sovereign` on a co-hosted forge only, and no widening, narrowing or move. The `sovereign` visibility sub-question below is moot for slice 1 (the tracker is `admitted` by its owner's requirement) and stays open for later. The original recommendation, for the record:
*Recommendation: two axes (host × visibility) stored, with dp's four names (`sovereign`, `private`, `public`, `any`) as presets. Narrowing can be done by the originator or the accept holder. Widening needs both, as recorded acts. Law may restrict the choices and set a per-work default. With no placement given and none in the register, the propose is refused.* *Sub-question for dp:* your text, and cbp-pm's reading of it, constrain only the *host* for `sovereign`. The table also fixes its visibility to `admitted`, and that is an inference. If you meant host-only, `sovereign` = `{society} × {admitted, anyone}`. *No recommendation: this is a reading of your words, not a design choice.* The cost of the four names alone is that they can't express a public collaboration on a society-run forge. The cost of two axes is a little more vocabulary under the four names; pages show the name only.

**Q6. Is a webhook a finding, or only a report?** *(Proposed by Legion, 12-10.)* A forge webhook is the forge's unverified claim. *Recommendation: record webhook-derived classifications as `reported`; `covered_by_accept` and any breach finding ("merged without approval", a protected-path push) are final only after a governed `read` confirms the SHA. Until `read` ships, the tracker's page shows them as reported.* The cost is that slice 1's page says "reported" rather than "recorded" for everything until the read verb exists.

## 12. Not in scope

The chapter product (#1047) and the Alex integration go ahead unchanged. No forge is built. No reviewer runs in the hub. Merging by the custodian waits for C3 and a git manager slice. Harness OS accounts (git manager G6) are carried by the being-accounts PRD.
