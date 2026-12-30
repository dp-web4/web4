# Web4 Community Hub — Hub Law

Two distinct documents govern a chapter, and it's worth keeping them straight:

- The **charter** (`<chapter-dir>/charter.json`) is the constitutional preamble
  the Sovereign signs at founding. It's plain-text-with-structure (JSON) and its
  sha256 is pinned in `society.json`'s `charter_hash` field — tamper-evident, but
  prose. It says *who the chapter is*.
- **Hub law** is a separate, signed **YAML** document with a typed schema. It
  says *what the hub will and won't do*. Unlike the charter, hub law is
  **machine-readable and enforced**: the PolicyEntity gate evaluates acts and
  gated reads against it before anything commits. Not every act asks it yet:
  the chapter acts listed under "Acts the law does not see yet"
  are checked by fixed code, and a norm naming them has no effect today.

This doc is about hub law — the enforced half.

## The law document

Hub law is a single YAML file matching `web4-standard/core-spec/hub-law-schema.md`,
parsed into the typed `Law` struct in `hub-lib/src/law.rs`. Top-level sections:

| Section | Shape | Purpose |
|---|---|---|
| `version` | semver string (required) | e.g. `"1.0.0"`. |
| `norms` | list | The atomic rules. Each is `selector`/`operator`/`value` → `decision`. |
| `procedures` | list | `requires_witnesses` / `requires_quorum` / `applies_to`. |
| `delegation` | object | `max_depth` (≥ 0), `requires_approval`, `allowed_roles`. |
| `escalation` | list | `condition` (an R6 expression) + `escalate_to` (a role). |
| `admission` | object | `open`, `requires_sponsor`, `sponsor_role`, `min_trust_score` (0–1). |
| `atp_issuance` | object | `mint_authority` (a role), `max_mint_per_cycle` (≥ 0), `distribution`. |
| `custom_predicates` | list | Community-defined predicates (reserved; not yet evaluated). |
| `link_lifetimes` | object | How long each kind of link the hub mails or shows works, with a sign-in setting per role. See "Link lifetimes" below. |

### Norms

A norm is the atomic unit of law:

```yaml
norms:
  - id: ATP-LIMIT                 # unique within the file
    selector: r6.resource.atp     # what to look at on the request
    operator: ">"                 # how to compare
    value: 100                    # what to compare against
    decision: deny                # allow | warn | deny | escalate
    priority: 10                  # higher wins on conflict (default 0)
    description: "No single action may spend more than 100 ATP"
```

**Selectors** address the R6 request being evaluated:
`r6.role`, `r6.request.action`, `r6.request.payload.<field>` (dot-path into the
event payload), and `r6.resource.<key>` (quantifiable costs like `atp`,
`witness_count`). A selector that doesn't resolve means the norm simply doesn't
fire.

> **A norm that never fires is not an error — it is an allow.** Nothing in the
> stack distinguishes a norm that names something the gate never produces from a
> norm nobody wrote. Both leave the act on whatever the default is. This is why
> `r6.request.action` values must come from the table below rather than from
> intuition — and why `hub set-law` now **refuses** a law whose norms name an
> action the gate cannot emit (the daemon's load path warns instead, so an
> existing hub is never bricked by a law that predates the check).

### What `r6.request.action` can be

The action is the **HubEvent kind** — the past-tense name of the act that was
performed, not the imperative of the command that performed it. `role_assigned`,
not `assign_role`. `member_removed`, not `remove_member`. The CLI verb and the
event kind are different vocabularies and only the second one reaches law.

Canonical list: `HubEvent::ALL_EVENT_KINDS` (`hub-lib/src/events.rs`), kept in
lockstep with `HubEvent::kind()` by a test that reads the function's own source.

| group | actions |
|---|---|
| founding | `genesis`, `charter_amended`, `law_amended` |
| membership | `member_added`, `member_removed`, `member_withdrew`, `member_renamed`, `member_admission_reset`, `member_key_pinned`, `channel_pin_refused`, `member_profile_updated`, `member_skill_declared` |
| admission queue | `member_join_requested`, `member_join_resolved`, `member_join_review_requested`, `member_join_review_resolved` |
| roles | `role_created`, `role_assigned`, `role_vacated`, `role_retired`, `role_quorum_set` |
| council | `council_member_added`, `council_member_removed`, `council_threshold_changed`, `council_mirrored` |
| discussion | `topic_created`, `post_added` |
| pairing + channels | `pairing_requested`, `pairing_confirmed`, `pairing_revoked`, `pair_message_posted`, `intro_requested`, `intro_responded` |
| devices | `device_enrolled`, `device_revoked` |
| routing (member-of) | `router_registered`, `router_retired`, `member_of_reported`, `member_of_withdrawn` (PRD_MEMBER_OF_ROUTING: which member is a machine's router, and which LCTs are witnessed member-of it) |
| obligations + trust | `obligation_opened`, `obligation_resolved`, `reputation_recorded` |
| commitments | `commitment_opened`, `commitment_acknowledged`, `commitment_moved`, `commitment_backup_changed`, `commitment_escalated`, `commitment_resolved`, `nudge_delivered`, `contact_bound`, `invite_revoked` (PRD_COMMITMENTS: owner, backup, leads; silence moves the queue and never records a verdict; the off-hub carrier reports each nudge it sends; a contact joins from the operator's invite, which binds once and can be withdrawn unused) |
| chapter | `committee_set`, `chapter_event_planned`, `chapter_event_closed`, `chapter_event_moved`, `chapter_checklist_set`, `request_received`, `request_passed`, `committee_messaged`, `committee_plan_set`, `committee_need_posted`, `committee_need_offered`, `committee_need_closed`, `chapter_act_proposed`, `chapter_act_discarded`, `client_registered`, `client_revoked`, `client_key_set`, `client_act_reported`, `party_credentials_voided`, `chapter_citizen_joined`, `chapter_citizen_left`, `chapter_prefs_changed`, `chapter_address_changed`, `chapter_event_listed`, `chapter_recap_published`, `chapter_broadcast_sent`, `chapter_role_held`, `role_offered`, `role_offer_confirmed`, `role_offer_answered`, `chapter_role_notice_given`, `intake_filtered`, `intake_released`, `intake_list_changed` (PRD_CHAPTER_PRODUCT: committees with leads and members, one of which answers the chapter's address; events whose checklist items are commitments; a request that arrived by email and moved between committees. Every job is still a commitment) |
| chapter front page | `chapter_maintainer_appointed`, `chapter_maintainer_revoked`, `chapter_page_set`, `chapter_page_proposed`, `chapter_page_discarded` (PRD_CHAPTER_FRONT_PAGE: a chapter lead appoints their own AI assistant as **page maintainer**, or any lead stops one; a part of the front page (page or brief) gets new content, or an undo takes it back one version; a change the law held waits as a proposal, which a lead publishes or discards by its id. Evaluated with r6.role = page_maintainer (the assistant, through its link) or chapter_lead (a lead, from their page), so a norm on r6.role is the role's law: allow publishes, escalate holds the change for a lead's Publish, deny refuses it) |
| chapter's own assistant | `chapter_agent_asked`, `chapter_agent_answered` (PRD_CHAPTER_PAGE_AGENT: a chapter lead asks the hub's own assistant for a page change, and the assistant answers. The ask is evaluated with r6.role = chapter_lead, so a deny norm on this action switches the assistant off. The drafts it writes are `chapter_page_proposed` / `chapter_page_set` with r6.role = page_agent: escalate (the starter law's CHAPTER-PAGE-AGENT) holds every change for a lead's Publish. With no law, or when only a catch-all norm that isn't about page_agent allows it, it escalates.) |
| degraded-window audit | `degraded_reconciled` (F0.1: the witnessed summary of infrastructure-failure windows — recorded by the hub at ignition, never member conduct) |
| vault unlock (audit) | `vault_unlock_requested`, `vault_unlock_attested`, `vault_unlock_resolved`, `hub_ignited` (PRD_HELD_IGNITION: who presented the passphrase, held / human / env, and the seal a held one opened), `ignition_held`, `ignition_released` (the hub began or stopped holding a sealed copy of its passphrase) |
| records | `event_recorded`, `lct_published`, `lct_rotated`, `lct_predecessor_attested`, `lct_predecessor_attestation_withdrawn`, `referenced_act` |

**Two action families that are not event kinds**, and both are load-bearing:

- **`member_join_request`** — the join gate prices a request *before* any event
  exists, so it synthesises this action. Note it is **not** `member_join_requested`
  (which is the event written *after* the decision). The starter law's
  `ESCALATE-MEMBER-JOIN` norm uses this one.
- **`read:<tool>`** — read gating is namespaced so read norms cannot collide with
  act norms: `read:list_members`, `read:find_skill`, and so on.

**The nine operators** (schema §2): `<=`, `>=`, `==`, `!=`, `<`, `>`, `in`,
`not_in`, `matches`. The four comparison operators require both sides numeric.
`==`/`!=` use deep value equality. `in`/`not_in` expect a list. `matches`
takes a regular expression (Rust `regex` syntax) and searches the actual value
**unanchored**, so write `^…$` to match the whole value. A string, number or
bool is matched as its text; a list, mapping or null never matches. A pattern
that is not a string or does not compile is rejected when the law loads.
(Before web4#988/#989, 2026-11-10, `matches` loaded but never fired, so a
`deny` written with it failed open. A daemon built before that commit still
behaves that way: check `query_hub`'s `build.git_sha` before relying on a
`matches` norm.)

**Decisions**: `allow`, `warn`, `deny`, `escalate`. `allow` and `warn` are
non-blocking (the action proceeds; `warn` flags it as noteworthy — a
flagged-allow whose advisory text rides the winning norm's `description`);
`deny` and `escalate` block.

### Evaluation semantics

`Law::evaluate_outcome()` (the function the gate calls) works like this:

1. Every norm whose selector resolves and whose operator matches **fires**.
2. Among firing norms, the **highest `priority` wins** (ties broken by
   first-defined).
3. **`Deny` is terminal** — a winning Deny short-circuits; no escalation can
   override it. (A winning `Warn` is NOT terminal — it proceeds, like `Allow`.)
4. Otherwise, any matching `escalation` trigger produces `Escalate` (with its
   `escalate_to` role). A norm that resolves to `Escalate` but has no explicit
   target defaults to `sovereign`.
5. **Silence is consent**: if no norm and no trigger fires, the default is
   `Allow`. An empty law (just a `version`) allows everything — open by default.

## The CLI

There is a full law CLI (in `hub-daemon/src/main.rs`). It is *not* a hand-edit
workflow:

```bash
# 1. Write the starter template (embedded in the binary; validated on write)
hub init-law ./hub-law.yaml

# 2. Edit it, then apply it to a chapter. set-law parses + validates,
#    writes the signed YAML to chapter storage, and appends a witnessed
#    LawAmended event to the ledger.
hub set-law ./my-chapter ./hub-law.yaml --diff-summary "raise ATP ceiling"

# 3. Read back the law currently in force
hub get-law ./my-chapter

# If `hub serve` is running, reload the live law slot without a restart.
# This is an operator act: it is served on the operator plane only
# (127.0.0.1, --admin-port, default 8772), not the public port.
curl -X POST http://127.0.0.1:8772/v1/admin/reload-law
# With HUB_OPERATOR_AUTH=token, add: -H "X-Operator-Token: <token>"
# -> {"reloaded":true,"version":"1.0.0","law_integrity":"ok"}
```

**Check `law_integrity` in that reply, not just `reloaded`.** `reloaded: true`
only says the file parsed. `law_integrity` is the HUB-001 verdict — `ok`,
`mismatch`, or `unverifiable` — and `mismatch` means the hub is refusing every
governed write with a 409 because the law it serves diverges from the last
witnessed `LawAmended`. Without that field the first symptom is your *next* act
failing for reasons the response never mentioned.

> **`set-law` overwrites `<chapter-dir>/hub-law.yaml`.** The applied law is
> written into the chapter directory, so the copy that was there before is gone.
> Keep amendment files (and your pristine starter law) **outside** the chapter
> directory, or `hub init-law` a fresh template when you need the baseline back.

`hub init-law` ships a starter template (from `examples/starter-law.yaml`),
sanity-validated against the schema before it's written. `hub set-law` rejects
the file loudly on the first validation error — operators get one clear message
per fix (bad semver, duplicate norm id, unknown role, out-of-range trust score,
etc.), so malformed law never reaches the ledger.

## The PolicyEntity gate is live

The Law Oracle publishes the law; the **PolicyEntity** enforces it. This is not a
V2 aspiration — the gate runs today.

### On writes

A governed act, before it commits, is turned into an `R6Request` and run through
`Law::evaluate_outcome()`. This happens in both transports:

- REST: `hub-daemon/src/rest.rs` (~L1697), and on the pair endpoints too.
- MCP: `hub-daemon/src/mcp.rs` (~L384).

The decision maps directly to HTTP status:

| Decision | Result |
|---|---|
| **Allow** | The act proceeds and commits to the ledger. |
| **Deny** | `HTTP 403` — the act is rejected (response names the winning norm). |
| **Escalate** | `HTTP 202` — held for review by the `escalate_to` role; not committed. |

If no law is loaded, acts proceed (open-by-default) — the same behavior as before
a chapter sets law.

### Acts the law does not see yet

The commitment and event routes record through `checked_witness`
(`hub-daemon/src/rest/commitments.rs`) and `chapter_witness`
(`rest/commitments/chapter.rs`), which both end in `witness_event` (`rest.rs`). They
check the projection and the law's **hash** (`ensure_law_integrity_for_write`); none
of them evaluates a norm. A `deny` or `escalate` norm naming one of the acts below
does nothing today.

**Scope of this list.** It covers every production call to `checked_witness` and
`chapter_witness` under `hub-daemon/src/rest/commitments/` (test modules excluded), read
at this doc's base commit. It makes no claim about the society-level acts recorded
elsewhere in `rest.rs`, `rest/routing.rs`, `rest/mailbox.rs` or `rest/unlock.rs`
(members, LCTs, roles, law amendments, routers, vault unlock). Those are not chapter
acts, and this section neither lists them nor says they are governed.

The list also leaves out the few paths under `commitments/` that call `witness_event`
directly instead of going through either helper: binding and revoking a contact
invite (`ContactBound`, `InviteRevoked`, in `commitments/invites.rs`), the sweep's
`ObligationResolved` and `ReputationRecorded` (`commitments.rs`), and creating a
chapter role's office the first time it is filled (`RoleCreated`, `chapter/roles.rs`).
None of them evaluates a norm either. They are named here so the list is not read as
the whole set.

*Acts a person takes, authorised by fixed checks* (owner, backup, committee lead,
chapter lead, or the person themselves), under `COMMITMENT_LOCK`:

- opening, acknowledging, moving, escalating and resolving a commitment
  (`CommitmentOpened`, `CommitmentAcknowledged`, `CommitmentMoved`,
  `CommitmentEscalated`, `CommitmentResolved`), and changing its backup
  (`CommitmentBackupChanged`);
- planning, moving and closing a chapter event (`ChapterEventPlanned`,
  `ChapterEventMoved`, `ChapterEventClosed`), and listing an event or publishing its
  recap on the front door (`ChapterEventListed`, `ChapterRecapPublished`);
- passing a request on (`RequestPassed`);
- creating a committee, adding or removing a member, and leaving the chapter: all
  recorded as `CommitteeSet`. This is committee **membership and creation**, and it is
  not the same as committee **plans and needs** (`CommitteePlanSet`,
  `CommitteeNeedPosted`, `CommitteeNeedOffered`, `CommitteeNeedClosed`), which do ask
  the law;
- declining a role offer (`RoleOfferAnswered` with answer `Declined`). Accepting an
  offer and giving notice do ask the law;
- discarding an act that is waiting for a second hand (`ChapterActDiscarded`,
  `discard_act` in `chapter/second_hand.rs`). Whoever asked for it, anyone who could
  have confirmed it, or a chapter lead may discard it, and no norm is read. Confirming
  the same act does re-read the law;
- leaving the chapter as a whole (`chapter.rs`). The leave plan hands back every role
  the person holds (`ChapterRoleHeld` with basis `HandedBack`), declines their open
  offers (`RoleOfferAnswered`, `Declined`) and rewrites their committees
  (`CommitteeSet`), each step checked only against the chapter's own state. That
  hand-back is person-triggered and not law-checked, unlike handing back one role
  directly (`chapter/roles.rs`, through `governed_act`) and unlike the hand-back that
  `settle` writes when a notice comes due (below);
- joining or leaving the chapter as a citizen, and changing one's preferences
  (`ChapterCitizenJoined`, `ChapterCitizenLeft`, `ChapterPrefsChanged`);
- a person's extra email addresses, added by themselves from a link mailed to the new
  address or by a chapter lead from the roster, and removed the same ways
  (`ChapterAddressChanged`; the address is off the record, only a keyed digest).

*Acts the operator takes* (the sovereign, on the operator surfaces): setting a
committee by operator (`CommitteeSet` with an operator `set_by`), registering,
revoking and re-keying a client (`ClientRegistered`, `ClientRevoked`,
`ClientKeySet`), voiding a party's credentials (`PartyCredentialsVoided`), appointing
the page maintainer (`ChapterMaintainerAppointed`), carrying a role holding over
(`ChapterRoleHeld` with basis `Migrated`), and carrying the operator's old sender block
over to the chapter's list (`IntakeListChanged`, in `chapter/filtered.rs`).

*Events the hub generates itself*, where no person acts:

- the sweep marking an overdue commitment missed or escalating it
  (`CommitmentResolved` and `CommitmentEscalated` with `by: SWEEP_ACTOR`,
  `rest/commitments.rs`);
- delivering a nudge (`NudgeDelivered`);
- an unanswered role offer lapsing (`RoleOfferAnswered` with answer `Lapsed`), and a
  role passing back when its notice period ends (`ChapterRoleHeld` with basis
  `HandedBack`, via `settle` → `write_hand_back` in `chapter/roles.rs`). The notice
  itself was given through the law; the hand-back when it comes due is not
  re-checked;
- receiving a request by email (`RequestReceived`) and filtering incoming mail
  (`IntakeFiltered`);
- the page agent's answers (`ChapterAgentAnswered`).

A norm cannot sensibly *escalate* a generated event, because there is no person to
wait on. When W0a and W0b bring these acts under the law, the generated events need
their own answer to that.

**What does ask the law.** These chapter paths evaluate a norm before they witness:

- `governed_act` (`rest/commitments/chapter/second_hand.rs`): the checklist,
  committee plans and needs, broadcasts, role offers other than a Chapter-lead offer,
  accepting an offer, giving notice, confirming an offer, and changing the
  chapter's own intake lists and releasing filtered mail (`IntakeListChanged`,
  `IntakeReleased`). When the law escalates, `wait_for_second` witnesses
  `ChapterActProposed` directly: that record is the law's answer, not an act the law
  missed;
- a Chapter-lead offer (`chapter/roles.rs`), which reads `evidence_law_says` itself
  so that a lone lead is refused rather than left waiting;
- `governed_witness` (`chapter/front_page.rs`) for front-page parts;
- `report_law` (`chapter/reports.rs`) for a client's signed act reports
  (`ClientActReported`), under the role `client`.

`PRD_HUB_WORK_MANAGEMENT.md` §2.1 records this gap, and its section 9 (W0a, W0b)
plans to move the remaining acts under the law. Until then, read a law's silence about
one of the acts above as "the code decides", not as "allow".

### On the council path

Acts committed through the Sovereign Council — `POST /v1/hubs/{id}/council/propose` and
`/sign` — are evaluated against the same norms, twice: when the proposal is opened, so a
proposal the law forbids is never put to a vote, and again at commit, because the law can be
amended while a proposal gathers signatures.

| Decision | On the council path |
|---|---|
| **Allow** | Commits at threshold. |
| **Deny** | `HTTP 403`, and binding: a council may not commit what the law forbids. To do it, amend the law first — itself a governed act. |
| **Escalate** | `HTTP 202` — held, not opened or committed, exactly as on the single-signer path. A council vote does **not** discharge an escalation: `escalate_to` names who must review, and a default 1-of-N council's "vote" is the proposer alone. When a council may discharge an escalation is a mapping hub law will have to state; until it does, escalated acts wait. |
| **Warn** | Commits, and is logged. |

Until 2026-09-14 the council path checked only who signed and the law's hash, never its
norms, so at the default threshold a single holder could commit an act this section's
single-signer gate refused.

### On reads (gated queries)

The PolicyEntity gates queries the same way it gates writes (schema §8). Channel
read tools run through `gate_read()` (rest.rs), which evaluates a request with
`action = "read:<tool>"` — e.g. `read:find_members`. Read actions are namespaced
with the `read:` prefix so a read norm can never collide with an act (event-kind)
norm. Same Allow/Deny/Escalate → proceed/403/202 mapping. This is how a chapter
restricts *who can run member discovery*, scoped per tier.

### Admission via law

Joining is admission-by-law. A join request (the encrypted
`request_citizenship` path, and the plaintext `/members/join`) is evaluated with
`action = member_join_request`, `role = applicant`:

- **Allow** → the applicant is auto-admitted (the Sovereign signs a `MemberAdded`
  pinning their pubkey; they're added to the resolver so their next channel is as
  a citizen).
- **Deny** → `HTTP 403`, rejected.
- **Escalate** → a `MemberJoinRequested` event is **witnessed** with status
  `pending_review`, and the applicant gets a `request_id` to poll. That witnessed
  pending event *is* the admission queue — nothing is silently dropped. The queue
  belongs to whoever fills the **Membership** role (`society-roles.md` §2.10): the
  hub drops a `notify:join_pending` notice in their mailbox, and they decide with
  the channel tools `membership_list_joins` / `membership_resolve_join` (gated like
  any channel tool, as `read:membership_list_joins` / `read:membership_resolve_join`,
  then refused to anyone not holding Membership). The loopback operator plane
  (`/admin/api/joins`) remains the Sovereign's override; each `MemberJoinResolved`
  records `resolved_by` and `resolved_as` (`"membership"` or `"operator"`).

The `admission` section of the law (`open`, `requires_sponsor`, `sponsor_role`,
`min_trust_score`) is the natural place to express this, but any norm matching
`r6.request.action == "member_join_request"` participates.

**An operator's invite is evidence, not a bypass (commitments K5b).** A join that carries a
verified invite (its MAC and date checked, not yet used or withdrawn, its contact still in the
book) is evaluated with `r6.resource.invite == "verified"`. No other join, and no other action, ever
carries that resource, so a norm on it can only ever speak about invited joins. What it is worth
is the law's to say. The pilot law lets it outrank the queue:

```yaml
  - id: INVITED-JOIN-ADMITS
    selector: r6.resource.invite
    operator: "=="
    value: verified
    decision: allow
    priority: 200   # above the escalate norm that queues every other join
```

Without such a norm, an invited join queues like any other. The operator admits it, and the
invite binds the contact when it is next opened.

### Sponsorship is evidence, not a claim (F0.2 / R7b)

`requires_sponsor` and `min_trust_score` are **enforced** on every admission
surface — the sealed channel and the plaintext `/members/join` alike, through one
shared predicate. The applicant names a sponsor (`sponsor_lct_id`); the hub then
resolves that name against its own authoritative record and evaluates it:

- **Satisfied** — the sponsor is a current member with a **pinned public key**,
  meets `min_trust_score` where law sets one, **and the hub witnessed them
  actually vouch for this applicant**. Admission proceeds normally.
  *Not reachable yet:* the hub projects no vouch event today, so no admission
  auto-passes on a sponsor claim — see the note below.
- **Refuted** — checked and definitely unmet: no sponsor named, a sponsor who is
  **the applicant itself**, a name that resolves to no key-bound member, or a
  real trust score below the bar.
- **Undecidable** — not establishable from what the hub projects:
  - **the sponsoring act is unwitnessed** — the named party is a real key-bound
    member, but that proves the member *exists*, not that they *sponsored
    anyone*. The relation is a field the applicant typed, and member ids are not
    secret (the public identity file publishes the founding sovereign's, the
    presence roster returns every member's, and members already know each
    other's). Crediting resolvability alone would hand out a peer factor the
    named member never granted;
  - a `sponsor_role` other than `citizen` (role assignments are witnessed but not
    yet projected);
  - a sponsor with no trust observations at all. *Absence of a record is not a
    low score.*

Neither Refuted nor Undecidable auto-admits, and neither is a terminal
exclusion — both route the applicant to the **operator queue**, carrying which
exit fired and why, rendered on the admission page as the hub's finding
(labelled separately from the applicant's own message). The composition is
strictest-wins: the sponsor check can only tighten an auto-admit into review; it
never rescues a law-denied applicant and never downgrades an escalation.

The governing rule — *an identity that merely asserts itself collects no peer
factors* — is why self-sponsorship is refused before any other clause is
consulted, and why it is refused even for an already-key-bound applicant.

> **Today, `requires_sponsor: true` means "every applicant goes to operator
> review."** That is the honest state until the hub witnesses a vouch act: a
> human confirms the sponsorship the hub cannot yet verify. It is strictly
> better than the alternative it replaced, which auto-admitted anyone who could
> type a member's id. When the vouch event lands, `Satisfied` becomes reachable
> and genuine sponsor-gated auto-admission starts working — the predicate is
> already correct for that world.

### Evidence: what the caller showed the hub

The hub evaluates identity; it never provides it (`PRD_CHAPTER_LEADS_ASKS.md` §3.2). Every chapter
act that goes through the evidence gate reaches law with two more selectors:

| Selector | Values |
|---|---|
| `r6.resource.evidence` | `link`, `agent_link`, `session`, `member_act` (the key in the person's own browser), `operator` |
| `r6.resource.evidence_rank` | `0` operator relay, `1` link or agent link, `2` session, `3` member_act |

The rank is a default reading so a norm can say `<`; law may weigh the classes any way it likes
by naming them. `r6.role` is `committee_lead` for a committee's plan and needs (a chapter lead
acting on a committee acts in that role too) and `chapter_person` for an offer to help.

What the decision means for these acts:

| Decision | What happens |
|---|---|
| `allow`, `warn` | The act is recorded. For a client's report (`client_act_reported`), `warn` is also logged, with the norm and the entry's index. |
| `escalate` | The act **waits for a second hand**: `chapter_act_proposed` records that it waits, under which norm. Another holder of the role confirms it (the act's own event, carrying `proposal_id`, `confirmed_by` and `confirmed_via`), or someone discards it (`chapter_act_discarded`). The proposer can't confirm their own, and neither can an agent link or an operator relay. It waits at most 7 days. |
| `deny` | Refused. Nothing is stored. |

Acts that can wait today: `committee_plan_set`, `committee_need_posted`, `committee_need_closed`, `chapter_broadcast_sent`, `role_offered`.

One act waits whatever the law says: a `role_offered` for **chapter lead**, when the chapter has another lead. A different
lead confirms it, even if the first signed with their own key and even if law allows the action (chapter roles PRD §3a,
Q1). Law can still deny it.

Any other act that law escalates on evidence is refused, with the norm named.

```yaml
norms:
  # Below the person's own key, posting a need to the public waits for a second lead.
  - id: PUBLIC-NEED-NEEDS-A-SECOND-LEAD
    selector: r6.resource.evidence_rank
    operator: "<"
    value: 3
    decision: escalate
    priority: 50
  # An agent may read, but never posts a need.
  - id: NO-NEEDS-FROM-AGENTS
    selector: r6.resource.evidence
    operator: "=="
    value: agent_link
    decision: deny
    priority: 90
```

A norm on evidence fires for **every** act that reaches the evidence gate unless another norm
narrows it, because norms don't combine with "and". Scope one by pairing it with a
higher-priority `allow` on `r6.request.action != <the act>`, as the tests in
`hub-daemon/src/rest/commitments/chapter/second_hand.rs` do.

**Nothing that works from a link today gets harder.** A law that says nothing about evidence
leaves every act as it was. The exception is a short list of **built-in floors** for acts where
"silence is allow" would be wrong. When the law doesn't name such an act
(`r6.request.action == <act>` or `in [...]`), the floor applies: below it, the act waits for a
second hand, and an agent link never does it alone. A law that names the act decides alone.

| Act | One person alone, from |
|---|---|
| `chapter_broadcast_sent` (mail to many people; PRD §4.5) | `member_act` (rank 3) |

## Link lifetimes

How long a link works is law, not a constant in code (PRD_JOINED_SITE_ROLE_SCOPED_VISIBILITY
R10; `hub-lib/src/link_lifetimes.rs`). The `link_lifetimes` section names a lifetime per kind of
link; a kind it leaves out, or a law with no section, has the default below. A lifetime is
written with its unit (`15m`, `24h`, `7d`), or `until_used` where the kind allows it.

| kind | what | default | bounds |
|---|---|---|---|
| `attention` | A reminder's link to one job (`/c/…`) | `until_used`: until the job is done, or a newer reminder about the same job is delivered to the same person | `until_used`, or 1d to 400d |
| `sign_in` | The mailed sign-in link and its six-digit code, counted from the start | `15m` | 1m to 1d |
| `chapter_page` | A chapter page link (`/h/…`), its leave link, and the job links the page shows | `45d` | 1d to 400d |
| `address_confirm` | Confirming another address for an account | `24h` | 15m to 7d |
| `invite` | An invite the operator hands over (`/j/…`) | `7d` | 1h to 30d |
| `join_confirm` | Confirming a request to hear from the chapter | `48h` | 1h to 14d |
| `preferences` | The preferences and leave link in every broadcast (`/p/…`) | `400d` | 30d to 800d (it is the unsubscribe link) |
| `agent_link` | The key a person gives their own AI assistant | `30d` | 1h to 90d |
| `maintainer_link` | The page maintainer's link, and how long an appointment lasts | `30d` | 1d to 90d |

```yaml
link_lifetimes:
  sign_in: 15m
  by_role:
    chapter_lead:
      sign_in: 10m
```

- **Per role.** `by_role` sets a kind for one role: `member`, `committee_lead`, `intake` or
  `chapter_lead`. Only `sign_in` reads roles today. The strictest role a person holds wins.
  Until the hub knows who is signing in, the page says the longest ("up to"); the mail says the
  person's own.
- **Refused, not inert.** A value outside its kind's bounds, `until_used` for a kind other than
  `attention`, an unknown kind or role, or a role setting for a kind that reads no role, fails
  validation, so `hub set-law` refuses it.
- **Changing one** is a law amendment like any other: `hub set-law`, or on the operator plane
  `POST /admin/api/link-lifetimes` with `{"kind": "sign_in", "role": "chapter_lead", "lifetime": "10m"}`
  (`"lifetime": null` takes the setting out). That route is gated by the current law on
  `law_amended` and witnessed as a `LawAmended` whose summary names the kind, role, old and new
  values.
- **Reading them:** the law page (`/admin/law`) has a table, and `GET /app/v1/link-lifetimes`
  answers every kind with its value now, default and bounds.
- **A new value applies to links minted after it.** A link already sent keeps the date it was
  minted with; a reminder's link minted with no clock stays clockless.

## Audit trail

Law is always signed and auditable — the hub binary contains no hardcoded policy;
it's a law interpreter. Every `hub set-law` appends a `LawAmended` ledger event
carrying `new_law_sha256` (the canonical sha256 of the YAML), `version`,
`amended_by`, and an optional `diff_summary`. Because every amendment is on the
chain with its hash, any party can walk the ledger, follow the `LawAmended`
events, and reconstruct exactly which law was in force at any historical point.

## What hub law should cover (suggested topics)

The schema gives you the mechanism; the policy is yours. A practical starter set
of topics to encode:

### Member admission

- Who can become a Citizen? (`admission.open`, `requires_sponsor`.)
- What's the gate? Auto-admit, sponsor-required, or queue-for-review (Escalate)?
- What minimum trust, if any? (`admission.min_trust_score`.)

### Member departure + removal

- Involuntary removal: under what conditions, and who decides? Encode as a norm
  on `r6.request.action == "member_removed"` — Deny outright, or Escalate to
  Sovereign.

### Role rotation

- Who can assign roles? A common pattern: `r6.request.action == "role_assigned"` →
  `escalate` to Sovereign or Administrator. Past tense — see the action table
  above; `assign_role` is the CLI verb and matches nothing. (The assignee LCT
  still signs acceptance — enforced by `hub assign-role` independent of law.)

### Treasury policy

- Who mints ATP and how much per cycle? (`atp_issuance.mint_authority`,
  `max_mint_per_cycle`.)
- Cap single-action spend with a norm on `r6.resource.atp`.

### Events + consequential actions

- Require independent witnesses or a quorum for weighty acts
  (`procedures.requires_witnesses` / `requires_quorum`, scoped by `applies_to`).

### Discussion

The hub carries a governed discussion surface (`/discuss`, `/v1/hubs/:id/topics`).
Opening a topic and posting to one are ordinary law-gated acts — `topic_created`
and `post_added`.

**The starter law names neither**, so today both fall to `DEFAULT-ALLOW`: anyone
who can sign an envelope can open a topic. That is a default nobody chose, and
the starter law's own comment asks the next author to extend the list as new
consequential kinds land. Worth deciding explicitly, e.g.:

```yaml
  - id: ALLOW-POSTING
    selector: r6.request.action
    operator: "=="
    value: post_added
    decision: allow
    priority: 60
    description: "Speaking in an existing topic is a right of membership."

  - id: ESCALATE-TOPIC-OPEN
    selector: r6.request.action
    operator: "=="
    value: topic_created
    decision: escalate
    priority: 60
    description: "Opening a topic sets the agenda — Sovereign review."
```

Posts are ledger entries, so a law change here is visible in the record: the
refusal names the norm that produced it.

### Escalation + delegation

- Which conditions always go to a human? (`escalation` triggers, e.g.
  `"r6.resource.atp > 50" → escalate_to: sovereign`.)
- How deep may authority be delegated, and to which roles?
  (`delegation.max_depth`, `allowed_roles`.)

### Federation

- Posture toward other chapters, and how imported reputation is weighted. The
  schema's `custom_predicates` slot is reserved for chapter-specific predicates
  the cross-chapter exchange will exercise.

## What hub law is NOT

- Not a binding legal document outside the chapter's own membership.
- Not a substitute for actual law (employment, finance, etc.) where applicable.
- Not the charter. The charter is signed prose; hub law is the enforced,
  machine-readable rules. They reference each other but are distinct documents.

## Template

`hub init-law` writes a validated starter. A community chapter's law might look
like:

```yaml
version: "1.0.0"

norms:
  - id: ATP-CEILING
    selector: r6.resource.atp
    operator: ">"
    value: 100
    decision: deny
    priority: 10
    description: "No single action may spend more than 100 ATP"

  - id: ROLE-ASSIGNMENT-REVIEW
    selector: r6.request.action
    operator: "=="
    value: role_assigned
    decision: escalate
    priority: 20
    description: "Role assignment is reviewed by the Sovereign"

procedures:
  - id: WITNESS-3
    requires_witnesses: 3
    applies_to: "consequential_actions"

escalation:
  - condition: "r6.resource.atp > 50"
    escalate_to: sovereign
    description: "High-ATP actions escalate to Sovereign"
  - condition: "r6.request.action == 'amend_charter'"
    escalate_to: sovereign

admission:
  open: false
  requires_sponsor: true
  sponsor_role: citizen
  min_trust_score: 0.3
  description: "Closed admission — an existing citizen must sponsor"

atp_issuance:
  mint_authority: treasurer
  max_mint_per_cycle: 1000
  distribution: proportional_to_contribution
```

Adapt it to your chapter, then `hub set-law` it. The hub witnesses the amendment
and enforces the result; the deciding is yours.
