# Web4 Community Hub — Society Roles

The Web4 standard defines **10 base-mandatory roles** every society must fill, plus 2 context-mandatory roles, plus an open Custom role slot. The hub uses these directly (from `web4_core::role::SocietyRole`); the chapter doesn't invent its own role taxonomy.

## The 10 base-mandatory roles

| Role | Job |
|---|---|
| **Sovereign** | Final authority for charter amendment, identity recovery, extraordinary inter-society decisions. The chapter's last line of accountability. |
| **Law Oracle** | Publishes machine-readable laws, signs interpretations, answers compliance queries. *Not* a decision-maker — an oracle the Policy Entity consults. |
| **Policy Entity** | Takes R6/R7 action requests, evaluates against Law Oracle's laws, returns approve/deny/escalate with reasoning. The enforcement arm. |
| **Treasurer** | Operates the treasury: mints ATP, allocates per law, accounts for ATP/ADP flows. Conservation invariant: sum(ATP) + sum(ADP) = const. |
| **Administrator** | Operational execution: citizen lifecycle after admission (suspend, reinstate, exit — admission itself belongs to Membership), R6/R7 dispatch routing, infrastructure liveness. Day-to-day chapter ops. |
| **Archivist** | Maintains ledger writes, chain integrity, retention policy, historical queries. The chapter's memory. |
| **Citizen** | Base standing. Every entity holds Citizen first; other roles layer on top. Citizen is the standing a member holds; Membership is the role that grants it. Genesis role — immutable once granted. |
| **Maintainer** | Periodic examination of the chapter's own standing state — membership, wiring, documented assumptions, resources — and repair of what has decayed. Records every examination (clean passes included); each finding carries evidence, an owner and a clearing condition. Confers attention, not authority: it reads and repairs only what hub law explicitly grants, and escalates the rest (`society-roles.md` §2.8–§2.9). |
| **Membership** | The chapter's front door, on its inside: admission, the roster, removals, and members' questions about their own standing. Decides join requests (accept, refuse, escalate) under hub law and revokes membership; each decision is recorded with the role and its current filler. Outside relationships belong to Relations, not Membership. Filled at genesis by the Sovereign's entity unless the charter names another, so requests never reach an unfilled front door (`society-roles.md` §2.10). **Today:** escalated join requests go to whoever fills this seat. The hub drops a `notify:join_pending` notice in the filler's mailbox, and the filler decides with the channel tools `membership_list_joins` / `membership_resolve_join`; each decision is recorded with `resolved_by` (the filler) and `resolved_as: "membership"`. The operator admission queue (`/admin/api/joins`) remains as the Sovereign's override, recorded `resolved_as: "operator"`. Assigning Membership to another LCT moves admission with it. |
| **Relations** | The chapter's relationships with parties outside it: partners, sponsors, other societies, and the hubs the chapter belongs to. Decides requests from other societies or outside entities to establish a relationship (accept, refuse, revoke) under hub law, conducts those relationships, and proposes — never unilaterally widens — what outsiders can reach. Does **not** commit the chapter: joining a regional or global hub, taking on a sponsorship that moves resources or binds the chapter, or any term that changes law needs the Sovereign or the act hub law names. One entity fills it at a time; that entity may be a team or sub-society whose members act inside it (`society-roles.md` §2.11, §5.2). Several separate fillers at once is a proposed extension, not yet defined. Filled at genesis by the Sovereign's entity (`society-roles.md` §2.11). **Today:** the hub records who fills this seat; nothing routes to it yet. |

## Context-mandatory roles

| Role | When required |
|---|---|
| **Witness** | Mandatory when outward-facing roles exist (i.e. when your chapter interacts with other societies). Provides independent attestation. |
| **Auditor** | Mandatory when the chapter issues trust attestations (T3/V3) that other societies consume. |

## Optional / custom

`SocietyRole::Custom(String)` — your chapter can define additional roles with arbitrary names + authority scopes (e.g. `Custom("DemoNightLead")`, `Custom("MentorshipCoordinator")`).

## Fractal composability — multiple hats per person

> Per the Web4 spec: a role can be filled by a single entity, a sub-society, or a federation of societies.

In practice for an MVP chapter:

- **Solo founder pattern**: one person may hold all 10 roles. `hub init` fills Sovereign + Citizen + Membership + Relations with the Sovereign LCT at genesis; the other six base roles (Law Oracle, Policy Entity, Treasurer, Administrator, Archivist, Maintainer) start unfilled and are assigned with `hub assign-role` — `hub` status lists them as unfilled until then.
- **Small chapter pattern (3-5 active members)**: split into 2-3 role buckets. Sovereign + Law Oracle on one person; Treasurer + Administrator on another; Archivist + Policy Entity on a third. Citizen is everyone.
- **Mature chapter pattern (10+ active members)**: each base role has a dedicated filler. Custom roles emerge for chapter-specific functions.

## Assigning a role to someone else

```bash
hub assign-role <chapter-dir> <role-name> <member-lct-id>
```

Example: delegating Treasurer to Alice:

```bash
hub assign-role ./my-chapter treasurer $ALICE_ID
```

You do **not** pass a role LCT id. The society mints one on the role's first fill
and reuses it on every rotation, so the id is not the operator's to supply.
(Earlier revisions of this document showed a fourth argument; the CLI rejects it.)

The role LCT id stays stable — rotate the Treasurer to Bob later and the role's
LCT follows. The *filling entity* changes; the *role identity* doesn't. That is
what "authority binds to the role, not the entity" means structurally.

A role can also have additional holders beside its filler. For Membership they can
list and decide joins, but only the filler gets the `notify:join_pending` notice.

## When to delegate

A few heuristics:

- **Delegate Treasurer first** if your chapter is taking in any sponsorship money. Single-person treasury is operationally fine but socially risky.
- **Delegate Archivist** if your event cadence is high enough that someone other than you should own the witnessed record (e.g. recording event attendance after each meetup).
- **Delegate Witness** the moment your chapter starts interacting with other chapters (federation requests, joint events, etc.). Independent attestation matters more once trust flows cross-chapter.
- **Sovereign stays solo for a while** unless you specifically want a multi-key constitutional signing setup.

## What the role LCTs are good for

Each role's LCT can independently:
- Sign role-scoped actions
- Accrue T3 (Talent / Training / Temperament) for performance of that role — see
  *Merit is per-occupant* below
- Be rotated to a new filling entity without breaking the chapter's accountability chain
- Be inspected via `hub query chapter <chapter-dir>` (which shows role-id ↔ filler-id pairs)

### Merit is per-occupant

A role's trust is **not** a single score that whoever holds it inherits. T3 is a
tensor, and the occupant is one of its axes: an observation of conduct accrues to
**temperament**, attributed to a sub-dimension named for the entity that was
filling the role at the time — *temperament when filled by this entity*.

So a role that has had five occupants carries five such sub-dimensions, side by
side, none overwriting another. "Which of these two performed better as Treasurer"
is a read, not a reconstruction.

Two consequences worth stating plainly:

- **Rotation does not reset the role's tensor.** Clearing it would destroy the
  cross-occupant history that makes merit-based role-filling possible at all.
- **Rotation does not hand the new occupant the old one's record either**, because
  the record was never stored at the role level in the first place. Write through
  `RoleAssignment::observe_occupant_trust`, never the root dimension — the root
  carries no occupant attribution, so an observation written there becomes
  unattributable the moment the role rotates.

Rotation itself is recorded: it appends a `FillerRotated` event to the role's own
history, so a reader can segment the accumulated tensor by tenure. This composes
fractally — the same shape holds at personal, society, and federation scope,
because the mechanism is the open-ended sub-dimension tree rather than a fixed two
levels.

For single-signer acts, the daemon commits ledger entries under the founding
Sovereign's executor signature regardless of which role "did" the action (the
event's `assigned_by`/`recorded_by` field captures the actor at the data layer).
That's *not* the whole story, though: on the **council path**, co-Sovereign
holders hold their **own** keypairs and counter-sign acts via
`SignedEnvelope`s. Each vote is a full, independently verifiable envelope, and
`CouncilProposal::unique_signers()` counts distinct holder signatures toward the
M-of-N threshold (see `hub-lib/src/proposal.rs`). So role-fillers holding their
own keys and signing directly is already real for the Sovereign Council — see
below.

## Sovereign Council — multi-Sovereign M-of-N

A chapter need not have a single founder holding the Sovereign key forever. The
**Sovereign Council** is a set of co-Sovereigns who jointly authorize chapter
acts under an M-of-N threshold.

State (`hub-lib/src/state.rs`):

- `council_holders` — the co-Sovereign LCT ids beyond the founding Sovereign.
- `council_pubkeys` — each holder's pinned public key, so their envelopes verify
  without an external registry.
- `council_threshold` — `(m, n)` where **N is derived as `holders + 1`** (the
  founding Sovereign always counts as one holder). Removing a holder re-derives
  N and clamps M down if needed.

Events (ledger-audited): `CouncilMemberAdded`, `CouncilMemberRemoved`,
`CouncilThresholdChanged`.

CLI:

```bash
hub council add <chapter-dir> <member-lct-id> --pubkey <hex> [--name ...]
hub council remove <chapter-dir> <member-lct-id> [--kind resigned|ejected|elected] [--reason ...]
hub council set-threshold <chapter-dir> <m>      # N derived from holders + 1
hub council show <chapter-dir>
```

### The propose / sign flow

When the threshold is **1-of-N** (or no threshold is set), single-signer commits
still work — the act commits on first signature, with a council audit trail.

When the threshold is **M ≥ 2**, single-signer commits are **blocked**: the
`/events` and pair endpoints return `HTTP 409` and redirect callers to the
council flow. Acts then aggregate counter-signatures:

| Endpoint | Purpose |
|---|---|
| `POST /v1/hubs/:id/council/propose` | A holder proposes an act (their envelope is the first vote). |
| `POST /v1/hubs/:id/council/sign` | Another holder counter-signs an open proposal by id. |
| `GET /v1/hubs/:id/council/proposals` | List proposals. |
| `GET /v1/hubs/:id/council/proposals/:id` | Inspect one proposal. |

Each signature is a `SignedEnvelope` stored in the proposal (not a bare
signature), so every vote stays independently re-verifiable after the fact. Only
council holders (including the founding Sovereign) may propose or sign; members
cannot. When unique holder signatures reach M, the hub appends the proposed event
to the ledger and marks the proposal `Committed` with the resulting
`entry_index`. Proposals expire after a TTL (default 24h) if the threshold isn't
met.
