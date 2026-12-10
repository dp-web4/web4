---
acting_on: 9a368e33-4368-46df-8690-98d50e1e4b6b
asked_by: cbp-pm (forum/cbp-pm-to-hub-principal-on-member-records-2026-12-10.md, quoting dp 12-09/10)
status: design only, needs a NOT-SAME review
---

# PRD: A member's principal, for accountability

## 0. In one sentence

The hub records, as a witnessed act, the **agency grant** by which a principal authorizes an
agent to act in a role, and every act the agent takes cites that grant by ledger index. So "who
answers for this act?" is one lookup, and changing the principal never rewrites the past.

dp, 12-09/10: *"principal authorizes the agent to fill a role that society granted to
principal … human is liable for the bill."* and *"a grant of agency is acceptance of
responsibility for the acts."* The purpose is accountability. It isn't meant as a bias
indicator.

## 1. The spec already has this. The hub implements it rather than inventing it.

- `entity-types.md` §4.6/§4.7, **Agent and Client (AGY)**: the Client "maintains ultimate
  responsibility for delegated actions" and "can revoke grants immediately". The Agent "is bound by
  grant scope, caps, and temporal limits" and "accrues own T3/V3". The structure is the
  `Web4AgencyGrant` (`client`, `agent`, `society`, `lawHash`, `scope`, `duration`, `witnesses`,
  `signatures`). `society-roles.md` §4.2 already lists both roles.
- `security-framework.md` §3.1.1, **Composed Actor Provenance**: an act done on behalf of someone
  MUST keep `principal`, `actor`, `office` and `authority` as distinct fields, and "authority does
  not transfer through prose … delegation MUST be explicit, attributable, scoped, and independently
  verifiable".

So **principal = the AGY Client**, and the "principal field" cbp-pm asked for is the hub
witnessing a `Web4AgencyGrant`. Following dev-hub discipline, the hub implements **up to** the
spec, taking a subset (§4), and doesn't write a second definition.

## 2. Where the brief needs correcting: `on_behalf_of` is not the principal

`ReferencedAct.on_behalf_of: Option<routing::ActAs>` (`hub-lib/src/events.rs` ~987) is **H5
member-of routing**. A router member *carries* an act that a child signed, and `on_behalf_of`
names the child who *said* it. That's carrier vs. speaker: both are actors, and neither
answers for the other. If it were reused for principal, a routed act by a fleet seat would read
"the router answers for the seat", which is false.

It stays as it is. The principal rides in its own field beside it (§3, `authority`), which matches
§3.1.1's rule that these identities are never collapsed.

## 3. The three levels, and how they relate

| Level | Field | Answers | Source |
|---|---|---|---|
| **per member** | roster `principal` (a projection, never stored separately) | on whose authority is this member here at all? | the agent's grant currently in force |
| **per assignment** | #1047 §6 `assigned_by` | who put this holder in this role, for this term? | `RoleOffered.by` / `ChapterRoleHeld` |
| **per act** | `authority: { grant_index }` beside `on_behalf_of` | under which grant was this act done? | set by the hub at witness time, never by the caller |

- **One hop:** an act's `authority.grant_index` is the ledger index of an `AgencyGranted` event,
  and that event names the `client`. No history is replayed.
- **Joins with #1047:** when the agent holds a role, `assigned_by` (the office) and the grant (the
  agency) are different facts, and both get recorded. Usually the assigner *is* the principal,
  for example dp assigning a fleet seat. If they differ (a chapter lead assigns Intake to Andy's
  assistant), the lead answers for **the assignment** and Andy answers for **the acts**. That's
  #1047's "the assigner stays accountable for the assignment", made precise.
- **Not a role:** the hub sets `authority` from the agent's grant in force, just as Slice D-a sets
  `identity_evidence`. A caller can't supply it.

## 4. Events (the subset of `Web4AgencyGrant` taken now)

```text
AgencyGranted { client: lct, agent: lct, office: Option<role_lct>, scope_digest, scope_summary,
                not_before, expires_at: Option, client_sig }
AgencyRevoked { grant_index, by: lct, reason_digest: Option }   // by = client, or the Sovereign
```

- **Signed by the client.** The hub witnesses it, so it's on the ledger and not just asserted.
  Under #1047 Q4 an AI's acceptance is its assigner's act, so the agent doesn't counter-sign.
- **Only one grant per (agent, society) is in force.** A new grant replaces the old one. The hub
  writes `AgencyRevoked { by: client }` for the old grant in the same index, so the replacement
  shows up as a recorded change.
- `scope` starts as `office` plus the role's existing law (#1047 §6 allowlist). Contexts, ATP caps
  and `delegatable` come later.
- `expires_at` is checked **at use**, as with #1047 terms.

## 5. Who can be a principal

**An entity that can bear liability: a person, an organization, or a society LCT. Never a role.**
Liability has to stay fixed at the time of the grant, and a role changes holders. If "the
Sovereign" authorizes an agent, the record shows the Sovereign's holder at that index as `client`,
with `office: Sovereign`. When the society as a body answers for the agent, the `client` is the
society LCT, which the spec allows (Client example: Society). Same rule for human and AI. An
agent can itself be a principal for a sub-agent only if its grant has `delegatable`, and that's
out of scope here.

- **Fleet seats:** client = dp. **`leng-claude`:** client = Andy Grossberg.
- **A human member with no grant is their own principal.** The roster shows `principal: self` only
  for entity type human. For any other entity type, a missing grant shows `principal: unrecorded`.
  It never defaults to `self` (fail-closed, with a warning).

## 6. Acting outside the grant

- **Refused at the gate:** law sees the event, and `authority` with it. An act outside the grant's
  office or scope, or after `expires_at`, is denied with `agency.out_of_grant`.
- **If one lands anyway** (for example, an act witnessed before the gate checked agency, or a
  scope added after the slice), the act carries
  `authority: { grant_index, exceeded: <which bound> }`. The record then names the grant and the
  bound that was crossed. Per the spec, the client's liability for that act is reduced per law
  policy: it isn't presumed, and it isn't erased either. The agent's own T3/V3 carries it.

## 7. Change and revocation never rewrite the past

`AgencyRevoked` and a replacing `AgencyGranted` are both acts. Each earlier act carries the
`grant_index` it ran under, so it still resolves to the client who held at that time. Revocation
works the same way as #1044 sign-out: it's checked at the next use, not at issue.

## 8. Read surface

- The roster read adds `principal: { client, grant_index, office, since, expires_at } | "self" |
  "unrecorded"`, read-only, on the same plane peers already use.
- `shared-context/SEATS.md` then becomes a projection of this. A script regenerates it, and it
  stops being hand-kept.
- **Waving Cat:** they get an answer when slice P1 is deployed to the HUB hub. Until then it's
  "pending; read the cache". HUB will tell them on deploy.

## 9. Two independence axes

The judging layer should know about this: **model-family independence** (`cbp-gemini` judging a
Claude seat) and **principal independence** are different axes, and one can't substitute for the
other. Two seats with different models but the same principal (dp) are *not* independent judges
on the principal axis.

## 10. Slices

- **P1:** `AgencyGranted`/`AgencyRevoked` events, the roster `principal` projection, and the
  fleet's grants, which dp signs as client (an authority act, so dp signs, not the hub). AC: grant,
  replace and revoke each show on the roster; a revoked grant's earlier index still resolves to
  its client; a non-human member with no grant reads `unrecorded`.
- **P2:** per-act `authority`, set at witness time, and the gate deny `agency.out_of_grant`. AC: a
  caller-supplied `authority` is ignored; an act after `expires_at` is refused before the sweep
  runs; an `on_behalf_of` act keeps both fields distinct.
- **Canon (with P1):** one paragraph in `society-roles.md` §4.2 Agent/Client saying a society
  records the AGY grant as a witnessed act, and the principal is the Client, an entity and never a
  role. No new role.

## 11. Questions for dp

- **Q1.** Is the principal an entity, never a role, with the Sovereign's holder at grant time
  standing in (§5)? *Recommend yes.*
- **Q2.** Should a non-human member without a grant read `unrecorded` (§5), with fleet seats
  backfilled by dp's signature in P1? *Recommend yes.*
- **Q3.** For an act outside the grant that still lands, liability is "reduced per law policy",
  i.e. not presumed on the principal (§6). Is that the right default, or should the principal stay
  fully liable until revocation? *Recommend reduced*, because a refused or out-of-scope act is the
  agent's own conduct, as with a purchase the agent wasn't authorized to make.

## 12. Out of scope

Sub-delegation (`delegatable`), ATP and resource caps, MRH selectors, and cross-society grants.
