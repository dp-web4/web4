---
acting_on: 19dc1c64-b421-49e0-86b5-39662128381e
asked_by: cbp-pm (forum/cbp-pm-to-hub-principal-on-member-records-2026-12-10.md, quoting dp 12-09/10)
status: design only. rev 3 addresses cbp rev 2 re-read (replaces by own client only; standing is Q4, blocks P1)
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
| **per act** | `authority: { grant_index }` beside `on_behalf_of` | under which grant was this act done? | cited by the agent inside its signed act; the hub verifies it and refuses a mismatch |

- **One hop:** an act's `authority.grant_index` is the ledger index of an `AgencyGranted` event,
  and that event names the `client`. No history is replayed.
- **Joins with #1047:** when the agent holds a role, `assigned_by` (the office) and the grant (the
  agency) are different facts, and both get recorded. Usually the assigner *is* the principal,
  for example dp assigning a fleet seat. If they differ (a chapter lead assigns Intake to Andy's
  assistant), the lead answers for **the assignment** and Andy answers for **the acts**. That's
  #1047's "the assigner stays accountable for the assignment", made precise.
- **Cited, then verified (rev 2).** The agent puts `authority.grant_index` inside the payload it
  signs, so the citation is covered by its signature (§4.6 proof-of-agency, §3.1.1 digest
  coverage). At witness time the hub checks that the cited index is the grant in force for that
  agent and refuses a mismatch with `agency.grant_mismatch`. The hub never fills it in or
  rewrites it. Rev 1 had the hub set it from "the grant in force at witness time", which
  misattributes across a replace: an act signed under grant A and witnessed after B replaced A
  would have landed on B's client. Under rev 2 that act is refused, and the agent re-signs
  under B if B's client accepts it.

## 4. Events (the subset of `Web4AgencyGrant` taken now)

```text
AgencyGranted { client: lct, agent: lct, office: Option<role_lct>, law_hash, scope_digest,
                scope_summary, not_before, expires_at: Option, replaces: Option<grant_index> }
AgencyRevoked { grant_index, by: lct, reason_digest: Option }  // by = client, agent, or Sovereign
```

- **The client is the entry's actor.** A ledger entry carries one event and is signed by that
  entry's actor (`ledger.rs` `build_entry`/`append_signed`). So `AgencyGranted` is an entry whose
  actor is the client, and the client's signature *is* the entry signature. There is no separate
  `client_sig` field, and the hub never writes an agency event in anyone else's name. The hub
  witnesses the entry, so it's on the ledger and not just asserted. Under #1047 Q4 an AI's
  acceptance is its assigner's act, so the agent doesn't counter-sign.
- **Only one grant per (agent, society) is in force.** A second `AgencyGranted` for an agent
  that already has a grant in force is refused unless it names that grant in `replaces`.
- **`replaces` is accepted only from the replaced grant's own client (rev 3).** It amends that
  client's grant (new office, scope or term) in one event the client signs. Rev 1 had the hub
  write `AgencyRevoked { by: client }` "in the same index", which a one-event, actor-signed
  ledger can't hold honestly, because it would be the hub speaking for the client. Rev 2 let a
  *different* client sign the replacement "if it has standing", and §5 never defined standing.
  That made a cross-client `replaces` a hijack: a third party C2 signs
  `{client: C2, agent: A, replaces: <A's grant>}`, the roster flips to C2, and under P2 every
  act A cites under its real grant is refused with `agency.grant_mismatch` (cbp's rev 2
  re-read). So **a change of client is two acts:** the old client's (or the agent's, or the
  Sovereign's) `AgencyRevoked`, then a fresh `AgencyGranted` by the new client. Who may sign
  that fresh grant is standing, which is still open (§5, Q4).
- **`AgencyRevoked` is signed by its `by`:** the client withdrawing, the **agent renouncing**
  (a human agent can quit; an AI agent's renunciation is its assigner's act under #1047 Q4), or
  the Sovereign as society remedy.
- **`law_hash`** (the spec's `lawHash`) pins the society law the grant was issued under, so a
  later law change can't silently redefine what the grant authorized.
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
- **`self` is a recorded act, never inferred (rev 2).** An entity that answers for itself records
  `AgencyGranted { client: X, agent: X }`, signed by X. **Every member without a grant reads
  `principal: unrecorded`, whatever its entity type** (fail-closed, with a warning). Rev 1
  inferred `self` from entity type human, which fails open: `hub gen-lct` defaults to
  `--entity-type human` (`hub-daemon/src/main.rs`), and `hestia_sovereign_lct` synthesizes a
  Human `Lct` (`hub-lib/src/hub.rs`), so entity type is not evidence that a person is present.
- **Standing is TBD (rev 3, Q4).** This PRD doesn't yet say who may sign an `AgencyGranted`.
  That leaves two holes, and P1 code must not land until Q4 closes them:
  1. **Self-grant.** As written, any member can record `{client: X, agent: X}`. That includes
     an AI seat, or a `gen-lct` LCT that defaults to human. This is rev 1's fail-open, now
     signed. Signing a grant proves X holds the key. It doesn't prove X can bear liability.
  2. **First grant onto a stranger.** The agent doesn't counter-sign (#1047 Q4), so a client
     with no relationship to an unrecorded agent could record itself as that agent's principal.
     This is the same hijack as rev 2's cross-client `replaces`, just aimed at a member that
     has no grant yet.

## 6. Acting outside the grant

- **Refused at the gate:** law sees the event, and `authority` with it. An act outside the grant's
  office or scope, or after `expires_at`, is denied with `agency.out_of_grant`.
- **If one lands anyway** (for example, an act witnessed before the gate checked agency, or a
  scope added after the slice), the act carries
  `authority: { grant_index, exceeded: <which bound> }`. The record then names the grant and the
  bound that was crossed. The agent's own T3/V3 carries it. How liability splits is Q3 (§11),
  and rev 2 doesn't presume an answer: the spec's Client line "Shares reduced/indirect liability
  per law policy" (`entity-types.md` §4.7) is a *general* line about the Client, not a rule for
  out-of-grant acts.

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
on the principal axis. **Today every fleet seat has client = dp, so no two fleet seats are
principal-independent.** Only a seat with a different client (e.g. `leng-claude`, Andy) is.

## 10. Slices

- **P1:** `AgencyGranted`/`AgencyRevoked` events, the roster `principal` projection, and the
  fleet's grants, which dp signs as client (an authority act, so dp signs, not the hub).
  **Blocked on Q4 (standing).** AC: grant, replace (via `replaces`) and revoke each show on the
  roster; revoke by the agent is accepted; a second grant for an agent with one in force that
  doesn't name it in `replaces` is refused; a `replaces` signed by anyone but the replaced grant's
  client is refused; a grant whose signer lacks standing under Q4 is refused; an
  agency entry whose actor isn't the `client` (or the revoke's `by`) is refused; a replaced or
  revoked grant's earlier index still resolves to its client; any member with no grant, including
  one with entity type human, reads `unrecorded`; a self-grant reads `self`.
- **P2:** per-act `authority.grant_index`, cited inside the agent's signed act and verified by the
  hub, plus the gate denies `agency.out_of_grant` and `agency.grant_mismatch`. AC: an act citing
  grant A, witnessed after B replaced A, is refused rather than attributed to B's client; an act
  with no citation from a member who has a grant is refused; an act after `expires_at` is refused
  before the sweep runs; an `on_behalf_of` act keeps both fields distinct.
- **Canon (with P1):** one paragraph in `society-roles.md` §4.2 Agent/Client saying a society
  records the AGY grant as a witnessed act, and the principal is the Client, an entity and never a
  role. No new role.

## 11. Questions for dp

- **Q1.** Is the principal an entity, never a role, with the Sovereign's holder at grant time
  standing in (§5)? *Recommend yes.*
- **Q2.** Should every member without a grant read `unrecorded`, with `self` only as a recorded
  self-grant (§5), and fleet seats backfilled by dp's signature in P1? *Recommend yes.*
- **Q3 (re-asked, rev 2).** dp said "human is liable for the bill" and "a grant of agency is
  acceptance of responsibility for the acts". The spec's Client role says both "maintains
  ultimate responsibility for delegated actions" and "shares reduced/indirect liability per law
  policy" (`entity-types.md` §4.7). Read literally, the second line contradicts dp's for
  *in-grant* acts. Proposed split: **responsibility** (who answers) is always the client, for
  every act cited to its grant; **liability share** (how much of the cost lands on the client) is
  set by law policy, and the default is full liability for in-grant acts. Is that the reading?
  And for an out-of-grant act that lands anyway (§6), what's the client's share? *Recommend:
  responsibility still the client, liability share reduced by law policy*, since an out-of-scope
  act is the agent's own conduct, like a purchase the agent wasn't authorized to make.
- **Q4 (new, rev 3): standing.** Who may sign an `AgencyGranted` (§5)? cbp offered two options:
  (a) **a law-named attester**, the Sovereign by default. A grant, self-grants included, takes
  effect only once the attester witnesses it. (b) **Refuse a self-grant from any member whose
  admission was an assignment** (#1047 `RoleOffered.by` ≠ X), so an assigned AI seat can never
  answer for itself. Option (b) doesn't cover a first grant onto a stranger. Option (a) covers
  both. *Recommend (a), with the attester named in society law so it can change without a code
  change.* P1 waits on this answer. The design-only merge doesn't.

## 12. Out of scope

Sub-delegation (`delegatable`), ATP and resource caps, MRH selectors, and cross-society grants.
