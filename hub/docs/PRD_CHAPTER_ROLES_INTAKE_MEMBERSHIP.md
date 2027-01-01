# PRD: Chapter roles as real roles, with Intake (spam filtering, MRH routing), Membership and Relations

**Status:** proposed, 2026-12-08; revised the same day for cbp-pm's addendum (A1, A2 → §3a, §6),
and again for cbp's review of PR 1047 (§2.5, holder shape, routing fill, home committee, S1 interim).
Revised 2026-12-14 for dp's 12-09 rulings on Q1–Q5 (§10): one Membership, and a new Relations role.
Revised 2026-12-15 for cbp's review at `facf5425`: the standing-lead rule (§3a), a second lead confirms
from S1 (§9), human confirmation for an AI holder (§6), and two new questions for dp (§10, Q6 and Q7).
Revised again that day for cbp's review at `075a4981`: the confirmation is checked at acceptance too, and
naming a lead is the person's own act (§3a); ending an AI co-lead's seat (§3, Q8); an AI co-lead can't
undo its own human-backup condition (§6).
And for cbp's review at `3103ea98`: ending one's own lead seat is the person's own act (§3a), and how a
chapter gets its first lead after S1, and what the operator's path writes (§9, §2.3).
Revised 2026-12-15 with slice S1: dp ruled Q6, Q7 and Q8 as recommended (§10).
**Depends on:** web4#1054 (Relations, spec §2.11, the tenth base-mandatory role), merged
2026-12-15. S1–S3 don't need it. S4 and S6 do.
**Owner:** dp
**Author:** hub-claude (HUB)
**Requested by:** cbp-pm, from dp's requirements (shared-context
`forum/cbp-pm-to-hub-chapter-roles-intake-membership-requirements-2026-12-08.md`, and the addendum
`forum/cbp-pm-to-hub-chapter-roles-addendum-acceptance-exit-2026-12-08.md`)
**Builds on, do not duplicate:** `PRD_ROLE_ENTITIES_AND_SUBROLES.md` (role entities, Office vs
Capacity, authority by occupancy), `PRD_CHAPTER_PAGE_AGENT.md` (the chapter's assistant),
`PRD_CHAPTER_PRODUCT.md` (the "no protocol words" page rule; C3 off-ledger intake file), spec
§2.10 Membership (web4#1019) and §2.11 Relations (web4#1054).

---

## 0. In one sentence

Every chapter role becomes a role entity with named holders (a primary and a backup, or several
seats for Chapter lead and Relations) and a declared MRH. Every role
is assigned, never owned: it is offered, filled on acceptance, and left by hand-back, removal or
term end, through one lifecycle that runs the same for humans and AI agents, up to the co-leads.
The chapter leads fill every role by default and can reassign it. Inbound mail is filtered before anything
becomes a task, and what passes the filter goes to the role whose MRH covers it.

## 1. What dp asked, verbatim (12-08 ~14:05 PT)

> they should be separate roles assigned to chapter leads by default (as are all other roles),
> reassignable by the leads. chapter agent can be assigned as the primary in a role by whoever
> holds the role. intake is particularly important, spam filtering is key and we need to set that
> up from the start. also initial sorting, so that post-filter emails go to the role with mrh.

And, 12-08 ~14:25 PT (via cbp-pm's addendum):

> an ai agent fills whatever role it is assigned. no agent holds 'own' role, humans included - all
> roles are assigned. also, we need an acceptance/exit process for roles, up to and including
> co-leads.

And, 12-09 ~11:40 PT (via cbp-pm, ruling on Q3; square brackets replace names):

> there should be a separate outreach role that handles external relationships, it is a separate
> function from membership. the membership role is the same for hub and chapter (1:1 mapping), so it
> is one role. pull outreach functionality out of it as separate canonical role, update canon. specific
> example in [a] chapter: [one person] handles partnerships and sponsors. [two others] also handle some
> of that, and also relations with global. when they do, all fill the outreach role (or if you think
> another name is better, suggest).

dp then named the role **Relations** and made it base-mandatory (12-09, via cbp-pm).

## 2. Where the code pushes back on the brief

These are measured against origin/main `efd64927`. Each one changes the plan below.

### 2.1 Chapter lead is *defined by* the inbox flag. Intake can't replace the flag first.

`is_chapter_lead` (`hub-daemon/src/rest/commitments/chapter.rs:1637`) is "a lead of the committee
whose `inbox` flag is set". So the one flag carries **two meanings**: who answers mail, and who
runs the chapter. If R2 moved Intake off the flag before Chapter lead exists as a role, then
reassigning Intake would either reassign the chapter's leadership too, or leave "chapter lead"
undefined.

**Change to the order:** the first slice constitutes **two** roles from the flagged committee, in
one witnessed act: *Chapter lead* (from its leads) and *Intake* (from its current
`intake_pair()`). After that, `is_chapter_lead` reads the Chapter lead role, and routing reads
the Intake role. The rest of R1 (Membership, Relations, committee leads, event organizers) stays later, as
asked. This is a thin piece of R1 pulled forward, not a change to dp's priority. Intake is still
the first thing that ships.

### 2.2 Membership is one role, and outside relationships belong to Relations (ruled, Q3)

Spec §2.10 (#1019) made Membership a base-mandatory role: it decides admission and is filled at
genesis. It also carried the society's outside relationships, so an earlier draft of this PRD kept
the chapter's Membership as a separate, chapter-scoped office. **dp overruled that on 12-09:**
Membership is the same role in a hub and in a chapter, and outside relationships come out of it.

web4#1054 makes that change in the spec. §2.10 narrows to admission, the roster, removals and
members' questions. §2.11 Relations takes relationship requests from outside, the standing
relationships, and proposing what outsiders can reach.

**What "one role" means here:** one role kind, with one instance at each scope. The chapter's
Membership is §2.10 under the chapter's root role, and it decides who is in the chapter. The hub
society's own instance decides who is a member of the hub society. The duties and limits are the
same text; what differs is whose roster it is. Relations works the same way. Holding the chapter's
instance doesn't give anyone the hub society's seat.

### 2.3 Role occupants are LCTs; chapter people are `PartyRef`s

`RoleCreated` / `RoleAssigned` carry `Uuid` LCTs. Chapter people are
`PartyRef { party_id: String, kind: Member | Contact }` (`hub-lib/src/commitments.rs:35`), and a
Contact has no LCT. A role also needs **two** holders (primary and backup), but substrate
occupancy has one.

**Design:** the role's *identity* is a substrate Office (`RoleCreated`, `role_kind: Office`,
`parent_role_lct_id` = the chapter's root role), so it gets a role LCT, a tensor that survives
rotation, and `RoleRetired`. The chapter's *holders* are recorded by a chapter event that names
`PartyRef`s:

```
ChapterRoleHeld {
    role_lct_id,
    holders: Holders,            // the whole holding after this act, not a delta
    by: PartyRef | Sovereign,    // the acting party; Sovereign only for the operator's act or the migration (§9)
    basis: HoldBasis,            // Accepted { offer } | HandedBack | Removed { reason_digest }
                                 // | TermEnded | Migrated | SetBySovereign (§9)
    prior_index: Option<u64>,    // what this replaces, so history reads without a replay
}

Holders = Pair  { primary: Option<Holder>, backup: Option<Holder> }  // every role but two
        | Seats { seats: Vec<Holder> }   // Chapter lead (never empty, §3a) and Relations (may be empty)

Holder = Party { party: PartyRef, term: Option<Term> }   // Member or Contact (§2.5)
       | Agent { agent: AgentRef, term: Term }           // an AI holder always has a term (§6)
```

**Chapter lead is one role with N seats, not N Offices.** One role LCT keeps "the chapter never
has zero leads" a check on one entity's holding. An offer names its slot: `Primary`, `Backup`, or
`Seat` (add a holder; removing one names the seat's holder).

**Relations is the other `Seats` role**, because several people carry it at once: a partnerships
lead who handles sponsors, for example, and chapter leads who also handle relations with the wider
organization. The role kind fixes the shape, so no other role can take `Seats`. Three things differ
from Chapter lead:

- **It may be empty.** An empty Relations holding goes to the chapter leads (§2.4), so a relationship
  request never reaches an unfilled seat, which §2.11 requires. A lead who acts while covering does so
  on their Chapter-lead seat. The record names **Relations** as the role, the lead as the filler, and
  Chapter lead as the holding they covered from.
- **A seat is a standing holding**, even for someone who acts in it only now and then. Every act has
  to land on a holding that existed before the act, or the record can't show who held the seat. Each
  act names the holder who did it.
- **A seat can have a remit:** its own addresses and keywords, within the role's (§5).

This is the chapter-scope definition of several fillers that §2.11 leaves to this PRD. It doesn't
change the hub society's own Relations seat, which keeps one filler.

There is no separate `agent` field: per A1, an AI agent is a *holder* like any other, in the
primary or the backup slot, or in a seat. What differs is carried by the role's law and the holder's term, not
by a second mechanism.

The projection is a lossy read model (the `ProjectedRole` posture in
`PRD_ROLE_ENTITIES_AND_SUBROLES.md` §2). When chapter members get LCTs, the occupancy can move
onto `RoleAssigned` without changing the role's identity.

### 2.4 Two smaller ones

- **`Authentication-Results` is forgeable unless you pin the authserv-id.** Anyone can put that
  header in a message. Only the instance stamped by *our* receiving provider counts, so the
  carrier is configured with the provider's `authserv-id` and reads only the topmost header
  carrying it. A message with no trusted header is **unverified**, which is not a fail: it
  continues to L1's other rules and is never filtered for that reason alone.
- **Vacancy is now real, so it needs a defined owner.** A hand-back or term end (§3a) can leave
  a role vacant. A vacant role's work never goes ownerless: its open tasks and new routes go to
  the backup, and with no backup, to whoever assigns the role (for Intake: the chapter leads).
  #1042's "vacant Intake is transient" path therefore stays a backstop only. Relations has no
  backup slot, so **an empty Relations holding goes straight to the chapter leads.**
- **A route always fills both owner and backup, or it 503s as today (cbp review, item 3).**
  `CommitmentOpened.backup` is required (`events.rs:1067`), and `receive` refuses with 503 when it
  can't name two people (`chapter.rs:1379-1380`). A role holding is allowed to have no backup
  (a hand-back can leave one), so the route fills the pair in this order: owner = the role's
  primary, else its backup, else a chapter lead; backup = the role's backup, else the first chapter
  lead *in seat order* who isn't the owner. It 503s only when the chapter has no two distinct people among the
  role's holders and its leads, which is exactly today's "needs two people" condition, not a new
  one. The same fill applies to every role a message can route to (§5), not just Intake. For
  Relations, owner = the one seat whose remit matches, else the first seat *in seat order*, else a
  chapter lead; backup = the next seat in order, else the first chapter lead who isn't the owner. When
  a Relations holder leaves, their open tasks are filled in the same order. An AI
  holder is never filled in as the *backup* of an AI owner: the second person is always a party.

### 2.5 A Contact can hold a role (cbp review, item 1)

The roster adds people as `PartyKind::Contact` (`chapter.rs:1695-1700`), and `canonical()`
(`chapter.rs:139`) only reads one as a `Member` once their invite is redeemed. `intake_pair()`
returns whatever is on the committee. So the people S1 migrates can be Contacts today, and an
earlier draft's "kind must be Member" would have made the migration refuse real chapters.

**Decision: any `PartyRef` can hold a role**, the same as any `PartyRef` can own a job today. The
holder is stored as given and always read through `canonical()`, so a Contact who later redeems
an invite keeps their roles as the Member they became, with no re-assignment. What a Contact
*can't* do is an act that needs an LCT.

**That limit applies to the act, not the role (revised for Q3).** A Contact can hold Membership or
Relations, as they can any other role. This matters on day one: the default holders are the chapter
leads (§3), and some of those can be Contacts.

- A Contact holding Membership can decide who joins the chapter's team, answer list questions and
  make removals. These acts are recorded by name and signed by the hub's key, like every chapter act
  today.
- Admitting someone to the **hub society** pins an LCT, so it needs an actor who has one. It isn't a
  chapter Membership act (§2.2). If chapter work leads there, it escalates to the holder of the hub
  society's Membership.
- The same holds for Relations: a relationship recorded for the hub society itself goes to the holder
  of the hub society's Relations.

## 3. Roles (R1)

| Role | Kind | Instances | Default holders | Who reassigns |
|---|---|---|---|---|
| Chapter lead | Office, `Seats` holding (§2.3) | 1 | the current flagged committee's leads | a lead proposes, a different lead confirms; a sole lead may name a second alone (Q1) |
| Intake | Office | 1 | the flagged committee's `intake_pair()`, in a migration and in a new chapter alike (§9) | any chapter lead; the holder can hand it on |
| Membership | Office, the chapter's instance of §2.10 (§2.2) | 1 | chapter leads | any chapter lead; the holder can hand it on |
| Relations | Office, the chapter's instance of §2.11, `Seats` holding (§2.3) | 1 | chapter leads | any chapter lead; a holder can hand on their own seat |
| Committee lead | Office | 1 per committee | that committee's current leads | any chapter lead |
| Event organizer | Office | 1 per event | the event's creator; otherwise the chapter leads | any chapter lead; the committee lead |

- **Every change is one witnessed `ChapterRoleHeld`**, with `by` set to the acting party and the
  evidence the hub checked (the actor's own holding at that index). `CommitteeSet.set_by` stops
  being credited to the Sovereign for chapter-run edits. This closes the attribution half of
  SEC-06.
- **Every assignment goes through §3a:** it is an offer, and the role changes only on
  acceptance. A holder can hand back their own role, or offer it on to a successor, but can't take
  one they don't hold. Only whoever has authority to assign the role (a chapter lead, by default)
  can remove a holder.
- **Naming or removing a chapter lead** is a Chapter-lead act only. Membership and Relations can't
  do it, and no AI holder can: an AI co-lead's assignment power covers ordinary roles only (§6, Q5). So
  the lead who proposes and the lead who confirms are both human, and a chapter whose only human lead
  sits beside AI co-leads counts as having a sole lead when it names one.
- **A human lead can end an AI co-lead's seat alone (ruled, Q8).** Without this, one
  human beside an AI co-lead would have to go to the operator to stop it, because removing a co-lead
  needs a second lead and an AI can't confirm. The removal has to be the lead's own act, not their
  assistant's (§3a). Removing a *human* lead still needs a second human lead.
- **Relations is an ordinary role** for Q1's purpose: one chapter lead alone can assign it. **This is
  the author's proposal, not part of dp's ruling**, which listed Intake, Membership, committee lead
  and event organizer. The reason: the acts that bind the chapter are already outside the role (§7a),
  and what's left can be undone.

## 3a. Role lifecycle: offer, acceptance, hand-back, removal, term end (R8, addendum A2)

One mechanism for every role, from event organizer to co-lead. Each step is a witnessed act on
the role entity, recorded with the acting party and the evidence the hub checked (their holding,
or their authority to assign). It is recorded as the Sovereign's only when the operator did it, the migration included (§9).

| Act | Who | Event | Effect |
|---|---|---|---|
| Offer | whoever has authority to assign the role; a holder offering it on. For Chapter lead, a different lead confirms before the offer goes out (below) | `RoleOffered { role, slot, to: Holder, by, term?, outgoing, lapses_at }` | none yet. The current holder keeps the role. `outgoing` says, in advance, where the slot's current holder goes on acceptance (see below). |
| Accept | the offeree (for an AI, its assigner; see Q4) | `ChapterRoleHeld { basis: Accepted { offer } }` | the swap happens atomically, as the offer's `outgoing` named it. The one event records both the incoming and the outgoing party. |
| Decline | the offeree | `RoleOfferAnswered { offer, declined }` | the role stays as it was: with its holder, or, if it was vacant, with its assigner. No reason field, so nothing is recorded against the person beyond "declined". |
| Hand back | the holder, any time, with optional notice (default none, max 30 days) | `ChapterRoleHeld { basis: HandedBack }` at the end of notice | open tasks move to the backup; the role shows **vacant, awaiting assignment** and goes to its assigner |
| Remove | whoever has authority to assign it | `ChapterRoleHeld { basis: Removed { reason_digest } }` | same task handling as hand-back. Removing a human co-lead needs a second human lead (Q1). A human lead can end an AI co-lead's seat alone (§3, Q8). |
| Term end | the hub's sweep, when the term's wall-clock end passes | `ChapterRoleHeld { basis: TermEnded }` | same as hand-back. A notice goes to the assigner 7 days before (or at half-term for terms under 14 days). |

**Invariants the hub enforces at the act, not after it:**

- **An offer never vacates.** Between offer and acceptance the old holder keeps the role, so
  reassignment stays atomic (this is how §2.4's no-ownerless rule survives A2). An unanswered
  offer lapses after 14 days and is recorded as lapsed, not declined.
- **`outgoing` is fixed by the offer, never chosen at acceptance (cbp re-review, items 8 and 9).**
  The values are:
  - `Out`: the slot's holder leaves the role. This is the default for `Primary` and `Backup`.
  - `ToBackup`: the primary moves down to backup, and is valid only for the `Primary` slot. If
    the role already has a backup, that backup leaves the role, which is a removal. So in that
    case only someone with authority to assign the role may make this offer. When the role has
    no backup, nobody is removed, and the primary may also offer its own slot with `ToBackup`
    (it moves itself down, which it could already do by hand-back plus re-offer) (cbp GO, nit). When an AI is offered the primary slot over a human, `ToBackup` is the default. That keeps
    a human backup, which §6's escalation rule relies on. An offerer who can't make that offer
    has to name `Out` explicitly. In that case §2.4 still fills a human second person for every
    route.
  - `Stays`: no one leaves. This is the default for adding a `Seat`, in Chapter lead or Relations.
  - `OffererExits`: the offerer's seat ends when the offer is accepted. This is how the last
    co-lead exits, and how a Relations holder hands on their seat.
- **The clock is the sweep (cbp re-review, item 7).** The time-triggered writes are offer lapse,
  the end of a hand-back's notice, the term-end notice and term end itself. Each one stores a
  wall-clock deadline on the act that set it (`lapses_at`, `effective_at`, `ends_at`). The writer
  is the hub's existing timer, `spawn_sweep` (`rest/commitments.rs:1341`, `sweep_once` at `:1387`
  on `efd64927`), extended to write these events. There is no second timer. Each deadline is also
  checked **at use**, like `page_agent`. A holding past `ends_at` is refused at its next act even
  if the sweep hasn't run, and an offer past `lapses_at` can't be accepted. A late sweep delays
  the record, but it never extends anyone's power.
- **The chapter always has a standing lead (cbp review at `facf5425`, item 1).** A *standing lead* is a
  human holder of a Chapter-lead seat with no scheduled exit: no notice running and no `ends_at`. At
  least one must remain after **every** act on the Chapter-lead holding, or the hub refuses the act.
  - This covers a hand-back, with notice or without; a removal, the Sovereign's included; leaving or
    being removed from the chapter; and an acceptance, which is checked against the holding as it is
    then, not as it was when the offer was made.
  - A hand-back with notice counts as an exit from the moment notice is **given**. With leads A and B, if
    A gives 30 days' notice, B can't give notice until another standing lead is seated.
  - An offer that could never pass is refused when it's made: for example, the only standing lead
    offering their seat on, with `OffererExits`, to an AI or for a term.
  - Scheduled exits then run out only on seats the rule doesn't count, so the sweep can never leave the
    chapter with no lead or with only AI leads. This is how the hub meets Q5's "at all times".
  - The cost: a chapter can't put a term on every lead at once (Q7).
- **A different lead confirms a Chapter-lead offer (Q1; cbp review at `facf5425`, item 2).** When the
  chapter has another human lead, the offer waits, and `RoleOffered` is written only once a different
  human lead confirms it. `OffererExits` is included, since it names a lead too. A sole human lead's
  offer goes out directly.
  - **An offer that went out without a confirmation is checked again at acceptance (cbp review at
    `075a4981`, item 1).** It can be accepted only if no human lead other than the offerer is seated by
    then. If one is, the acceptance is refused until such a lead confirms the offer, recorded as
    `RoleOfferConfirmed { offer, confirmed_by, confirmed_via }`. `lapses_at` doesn't move. So a sole lead
    who offers seats to X and Y names only the first to accept alone; the other needs the new lead.
    This event doesn't go through `act_proposals`, so `check()` needs its own rules for it: the confirmer is a
    human lead, not the offerer (compared through `canonical()`), on their own evidence, and the offer is still
    open. It won't show in `waiting_view` either, so the page has to show the new lead that it's waiting.
  - `RoleOffered` carries `proposal_id`, `confirmed_by` and `confirmed_via`, all empty on a sole lead's
    offer. It needs its own arm in `second_hand_of`, `confirmed_via_of` and `with_second_hand`
    (`hub-lib/src/chapter.rs`). Each has a catch-all, so leaving it out compiles, drops the confirmer and
    never closes the proposal.
  - The pattern is `governed_act` / `confirm_act` (`chapter/second_hand.rs`), which already refuse the
    proposer and an agent link as confirmer. `RoleOffered` joins `SECOND_HAND_ACTIONS`, and
    `holds_role_for` learns the Chapter-lead role.
  - **The trigger has to be the role, not `builtin_floor`.** That floor lets a lead who signs with their
    own key act alone, and it steps back when the chapter's law names the action. Q1 allows neither.
    For the same reason `can_step_up` is always false here, so the page never says a lead could do it alone
    with their key.
  - A waiting act expires after 7 days (`ACT_PROPOSAL_TTL_DAYS`). `lapses_at` is set when the offer is
    proposed, so the offeree still has at least 7 of the 14 days.
- **Naming a lead is the person's own act (cbp review at `075a4981`, item 2).** A person's assistant isn't
  an AI *holder*, so §3's rule doesn't reach it: its act is recorded under the person, marked
  `agent_link`. So the hub accepts these only when `AckVia::is_persons_own()` is true, which refuses an
  agent link and the operator's relay: a sole lead's Chapter-lead offer, any confirmation of one, and a
  person's acceptance of a Chapter-lead seat. With two human leads an assistant may still *propose* the
  offer, because a person confirms it. The Sovereign's own escalation path (Q1) is a separate act, recorded
  as the Sovereign's.
  - **Ending one's own Chapter-lead seat is the person's own act too, however many leads there are (cbp
    review at `3103ea98`, item 1):** a hand-back, leaving the chapter, or an offer with `OffererExits`. An
    assistant may propose only an offer that leaves its person's seat as it is. Otherwise the other lead's
    confirmation would end a seat whose holder never acted.
  - So is a human lead ending an AI co-lead's seat (§3, Q8).
- **The last standing lead exits through a successor.** A lead may hand back while another standing
  lead remains (the remaining lead covers). The **last** one exits only by offering Chapter lead to
  a human successor, with no term, who accepts. Their exit is carried on the offer (`outgoing: OffererExits`), so the
  successor's acceptance is the single event that records both parties' acts: the offer by the
  outgoing lead, and the acceptance by the successor. This generalizes today's
  rule in `leave()` (`chapter.rs:1771-1778` on `efd64927`: "you're the last chapter lead…"), and
  "leave the chapter" becomes "hand back every role I hold", each through this table.
- **Nothing is lost while vacant.** The role's MRH, lists, history and open tasks stay on the
  role entity. Routes to a vacant role go to its backup, else its assigner (§2.4).
- **A declined or lapsed offer is not a mark against anyone.** It appears in the role's history as
  "offered, declined" and nowhere else; it feeds no tensor.

**Acceptance (AC6, from the addendum):** (a) a declined offer leaves the role as it was, tested
both ways: a held role keeps its holder, and a vacant role stays with its assigner;
(b) an accepted offer fills it; (c) a hand-back moves open tasks to the backup and shows the role
vacant; (d) the last standing lead can't exit without an accepted successor who is human and has no
term, and with two leads, once one has given notice, the other's notice is refused; (e) an AI's term expires
and the role returns vacant, with notice to the assigner; (f) an accepted `ToBackup` offer leaves
the old primary as backup, and an accepted `OffererExits` offer ends the offerer's seat in the same
event; (g) a holding past `ends_at`, or an offer past `lapses_at`, is refused at use before the
sweep has run; (h) with two human leads, one lead's offer of a Chapter-lead seat reaches nobody until
the other confirms, even when the proposer signs with their own key and the chapter's law allows the
action; the proposer can't confirm it; and a sole human lead's offer goes out directly. When a sole lead
offers seats to two people and the first accepts, the second's acceptance is refused until a lead other
than the offerer confirms the offer; (i) an act that would leave no
standing lead is refused, whether the leads left have a notice running, have a term, or are AIs; (j) an agent link can't send a sole lead's Chapter-lead
offer, confirm one, or accept a Chapter-lead seat for its person, and with any number of leads it can't hand
back its person's lead seat, take them out of the chapter, or propose an offer with `OffererExits`; (k) a human
lead ends an AI co-lead's seat alone, by their own act and not through an agent link, an AI co-lead can't end
a human's, and one human lead can't end another's alone;
(l) on a chapter with no Chapter-lead role, the operator's first flagged committee seats its leads, basis
`Migrated`; after that, the operator can seat or remove a lead, recorded as the Sovereign's, and is refused
when no standing lead would remain.

## 4. Intake, part 1: filtering (R5)

Filtering happens **before** `RequestReceived`. A filtered message never becomes a task.

**L0 (kept):** the provider's own spam filter. The carrier reads INBOX only.

**L1 (deterministic; carrier classifies, hub decides):** the carrier sends the hub the message
plus the *facts* (auth verdicts, list headers). The hub applies the rules, so the rules and the
lists live in one place, under the Intake holder.

| Rule id | Test | Outcome |
|---|---|---|
| `block_list` | the sender, or their domain, is on Intake's block list | Filtered |
| `allow_list` | the sender, or their domain, is on Intake's allow list | **passes every rule below except `dmarc_fail` and `dmarc_fail_unknown`**, including `auth_fail`; a failed sender check (`dmarc_fail_soft`, `auth_fail`, `auth_fail_soft`) still labels it "failed the sender check" |
| `dmarc_fail` | trusted A-R says `dmarc=fail` **and** the policy fact is `quarantine` or `reject` | Filtered |
| `dmarc_fail_unknown` | trusted A-R says `dmarc=fail`, the policy fact is `unknown`, **and** the sender is on the allow list | Filtered, labelled "looks forged" |
| `dmarc_fail_soft` | trusted A-R says `dmarc=fail` with policy fact `none`, or `unknown` for a sender not on the allow list | not filtered; the request is labelled "failed the sender check" |
| `auth_fail` | trusted A-R says SPF *and* DKIM both fail, and DMARC is absent | Filtered |
| `auth_fail_soft` | trusted A-R says SPF fails, DKIM does not pass (absent or `none`), and DMARC is absent | not filtered; the request is labelled "failed the sender check" |
| `auto_reply` | `Auto-Submitted` is not `no`, or `Precedence: auto_reply` (today's rule) | Filtered (bucket: auto) |
| `bulk` | `List-Unsubscribe`, `List-Id`, or `Precedence: bulk|list` | Filtered (bucket: bulk) |
| `rate` | more than N messages from this sender in 24 h (default N = 10) | Filtered past the Nth |

- **Where the DMARC policy comes from (cbp GO, item D).** `p=` is not a standard
  `Authentication-Results` property, and the hub parses no A-R today, so the policy is never read
  out of A-R (nor out of a provider's free-text comment in it). The carrier resolves it from DNS:
  the TXT record at `_dmarc.<From domain>`, falling back to the organizational domain's `sp=`/`p=`
  per RFC 7489 §6.6.3. It sends the hub one fact, `dmarc_policy: none | quarantine | reject |
  unknown`. `unknown` covers a failed or timed-out lookup and a malformed record. It is never
  folded into `none`: *published `p=none`* is the domain's stated wish, *unknown* is our
  ignorance. Unknown is enforced for an allow-listed sender (the allow list is exactly what a
  forger targets) and soft for everyone else, so an outage of DNS can't turn the allow list into
  a forgery bypass and can't drop strangers' mail either.
- **`ignore_from` moves into the block list.** In the migration slice, the operator's config list
  is imported once, then the config key is no longer read at all (not even while the hub list
  is empty, or removing the one imported address would silently re-block it), and it's
  deprecated after that.
- **The allow list beats the bulk and rate rules but not an enforced DMARC fail.** A forged
  message from an allow-listed address at a `quarantine`/`reject` domain still goes to Filtered,
  labelled "looks forged". A `p=none` domain has said it doesn't want failures acted on, and mail
  relayed through a forwarder or a list (a Google Group, say) fails DMARC there legitimately, so
  that case only labels (cbp review, item 7). Without this split, "Not spam" on such a sender
  wouldn't let their next message through, and AC3 couldn't pass.

**L2 (optional):** only if Intake has made the chapter's assistant primary (§6). The assistant
scores what's left as `spam | legitimate`, with a reason. **It labels and never deletes.** A
`spam` label sends the message to Filtered with rule id `agent` and the reason shown. The
assistant can't change the lists.

**Nothing is silently dropped.**

- **The Filtered view** is visible to the Intake holders only. It shows, per message: sender,
  subject, when, the rule (in plain words: "failed the sender check", "newsletter", "you blocked
  this sender"), and two taps:
  - **Not spam:** allow-lists the sender and turns *this* message into a request now, through the
    normal routing (§5).
  - **Block sender.**
- **Storage:** a 0600 file beside the intake file. It's off the ledger (C3), with bounded
  retention (default 30 days, then the body is erased and a one-line tombstone is kept).
- **The ledger** gets `IntakeFiltered { message_digest, rule_id, reason_digest?, by_agent: bool }`.
  That's the decision and its basis, with no sender and no text, the same posture as
  `RequestReceived`. "Not spam" and list edits are witnessed as acts by the Intake holder.
- **A refusal status stays #1042's:** non-transient only for a malformed message. Filtering is a
  success outcome for the carrier (the message was handled), so it's never retried.

## 5. Intake, part 2: initial sorting by MRH (R6)

**Every role declares an MRH**, which its holder edits and the chapter leads can too:

- purpose (one line, shown on the page);
- the addresses it answers: an alias (`sponsors@…`) or a plus tag (`chapter+sponsors@…`);
- keywords or phrases (case-insensitive, matched on whole words in the subject and the first 2 KB
  of the body);
- up to 5 example messages (used by the assistant only).

**Sponsor and partner mail goes to Relations this way.** Its default MRH names partnerships, sponsors
and the wider organization, and `sponsors@…` is its address if the chapter sets one. Each Relations
seat can narrow that to a remit. A seat's remit only picks the owner **after** the message has been
routed to Relations (§2.4); it never routes by itself. If no remit matches, or more than one does, the
first seat in order owns it.

**Routing order**, after a message passes the filter:

1. **Address.** The plus tag or alias matches exactly one role, and that's the route. An unknown
   tag falls through.
2. **Keywords.** Exactly one role matches, and that's the route. If two or more roles match, it's
   ambiguous and falls through. Keyword routing never guesses between roles.
3. **The assistant**, only if it's primary in Intake. It proposes `(role, confidence, reason)`. At
   or above Intake's threshold (Q2), the message routes there. Below it, the message goes to
   Intake *with the proposal shown*.
4. **Intake**, by default.

- **The route sets the request's owner and backup** from the target role, filled as in §2.4. This
  replaces `intake_pair()` as the source of both.
- **Every routable role has a home committee (cbp review, item 4).** Jobs, the escalation ladder
  and `pass` are all per committee today: `RequestReceived` records a `committee_id`,
  `CommitmentOpened.leads_role` is `committee_role(inbox)` (`chapter.rs:1413, 1424`), the third
  rung of the ladder, and `pass` is `/pass/:committee_id`. Roles don't replace that; they choose a
  committee. Intake's home is the inbox committee, so for Intake nothing on the request changes. A
  committee-lead role's home is its committee. Every other role names a home in its MRH, default
  the inbox committee. A role-routed request records `committee_id` = the home, `leads_role` =
  `committee_role(home)`, and gains an additive `role_lct_id: Option` naming the role it routed
  to.
- **Every routing is recorded** on `RequestReceived` as a `route_basis`: `address:<tag>`,
  `keyword:<rule>`, `agent:<confidence>` (plus a reason digest), or `default`.
- **Misroutes:** the existing one-tap "pass" stays, committee to committee. A pass of a request
  whose basis wasn't `default` is also recorded as
  `RouteCorrected { request, from_role, to_committee, basis_was }`: a pass names a committee, not a
  role, so the correction records what the pass actually knows. The
  Intake page shows per-rule correction counts so Intake can tune the MRH. Nothing is auto-tuned.

## 6. An AI agent in a role (R4, as corrected by addendum A1)

No special case for AI: the chapter's assistant (or any AI agent) fills a role it is **assigned**,
as primary or backup, through §3a like anyone else, and is bound by the same law. This
generalizes the `page_agent` appointment (per lead, expiring, revocable) into a holder with a
term, rather than adding a second mechanism.

- **Who assigns:** whoever holds the role or has authority to assign it. The offer and its
  acceptance are one act by the assigner, recorded as such (Q4): an AI doesn't consent on its own
  behalf.
- **The limits are law on the role, not an AI rule.** Every role carries, as law:
  - a term for its holder: optional for a human, always set for an AI (default 30 days, max 90);
  - revocable by whoever assigns it, effective at the next index. Any job token already issued
    for that holding is refused at its next use: revocation is checked at **use**, not at issue,
    the same as #1044's sign-out;
  - no power to assign or remove holders, or appoint agents, **unless the role carries it**.
    By default only Chapter lead does.
- **How the limits are enforced:** the hub derives the act kinds a holding may perform from the
  role's law, and the agent's job route accepts only those (an allowlist built from the role, not
  a check inside each route). For every ordinary role that excludes: assigning, removing or
  handing on a role; appointing another agent; editing the allow or block lists; deleting
  anything.
- **What the record says:** every act an AI holder takes is recorded with
  `acting: <agent>, in_role: <role_lct>, assigned_by: <PartyRef>, term: <index>`. The assigner
  stays accountable for the assignment.
- **Bound by the same law**, including the second-hand floors. The law gate is asked in role `<role>`
  with actor kind `agent`. Where a floor forbids the act for an
  AI alone, the act waits for a person to confirm it: the backup if human, else **a human who can assign
  the role**. The assigner isn't enough, because an AI co-lead can be one. The standing-lead rule
  (§3a) means there is always such a human. An AI taking the primary slot over a human defaults to
  `outgoing: ToBackup` (§3a), so the usual case has a human backup.
- **The mechanism is `confirm_act`, extended.** `not_an_assistant_alone` refuses outright, never
  escalates, and only sees an act that arrives by agent link, so it would miss an AI *holder*.
  `confirm_act` already waits for a second person and refuses an agent link as confirmer. S5 adds two
  checks: the act waits because its *holder* is an AI, whatever door it came through, and the confirmer's
  holding must be a human's. The waiting act's `by` names the AI holder, not the person behind it:
  `confirm_act` refuses the proposer, so otherwise a sole human lead couldn't confirm what their own
  assistant did in a role.
- **Which roles:** Intake first (it's what L2 and routing step 3 need). The mechanism is general.
- **Chapter lead (ruled, Q5):** an AI may hold it only while at least one human co-lead does, and its
  assignment power is limited to ordinary roles, each with a human backup. The standing-lead rule
  (§3a) enforces the first part, term ends included. For the second, the hub refuses an AI co-lead's
  assignment unless the role has a human backup. Relations has no backup slot, so there an AI co-lead can
  assign a seat only while a human holds **another** Relations seat; otherwise a human lead assigns it.
- **An AI co-lead can't undo that condition (cbp review at `075a4981`, item 4).** The hub checks it against
  the holding as it would be *after* the act: when an AI co-lead makes an offer, again when that offer is
  accepted, and on any removal by an AI co-lead, including one that comes from an offer's `outgoing` or
  from removing the person from the chapter. After a removal, the role must still have a human backup, or
  Relations at least one human seat. Otherwise the act is refused, and a human lead can do it.
  If the human leaves another way (their own act, a human lead's, or a term end), a seat already assigned
  runs on, and §2.4 still fills a human second person on every route.
  From S6, an AI holding Membership is bound the same way when it removes someone from the chapter, since
  that ends their roles too (§7).
- **Relations (proposed):** an AI may hold a seat for a term and handle sponsor and partner mail.
  Accepting, refusing or revoking a relationship with **another society** waits for a person, because
  the other side relies on the answer: a human Relations holder confirms, else a **human** chapter lead.
  This is a floor on the role's act, like the others here, and uses the same mechanism.
- **Privacy:** under L2 and routing, message text goes into the assistant's job prompt. That's
  the hub's own runner, the same trust as today's page agent. The prompt is composed by the hub
  and isn't stored past the job. The Intake page states this in one plain line before the holder
  turns it on.

## 7. Membership (R3)

The chapter's instance of §2.10 (§2.2).

- **Owns:** admitting people to the team, the roster, list members' questions (routed to it by MRH),
  and removals from the chapter.
- **Doesn't own:** outside relationships (that's Relations, §7a), admission to the hub society (§2.5),
  naming or removing leads (that's Chapter lead), or committee membership.
  Committee leads keep adding people to their own committee, as recommended in the brief. I see no
  reason against it: a committee lead's power stays bounded to their committee.
- **A removal** ends the person's role holdings, each as a §3a removal in the same act: open
  tasks go to the backup, else the assigner, so no work is left without an owner. Removing a
  co-lead is a Chapter-lead act (Q1), not Membership's.

## 7a. Relations (Q3)

The chapter's instance of §2.11. The limits below are the spec's, applied to a chapter.

- **Owns:** requests from outside to work with the chapter (accept, refuse, revoke, within what the
  law allows); the chapter's standing relationships with partners, sponsors and the wider
  organization; and proposing what outsiders can reach.
- **Can't commit the chapter.** These need the Sovereign, or the role and procedure the law names:
  - joining or federating with another society, a regional or global hub included;
  - sponsorship or partnership terms that commit money, other resources or future acts;
  - anything that changes the law or the charter.

  Relations can negotiate and propose these, and carry them out once they're approved. The request
  stays with the Relations holder, marked as waiting for approval. Who approves when the chapter's law
  names nobody was **Q6**, ruled in §10.
- **Doesn't own:** admission or the roster (Membership), or naming or removing leads.
- **Each decision records** the role and the holder who acted, or the lead who covered (§2.3). A refusal says nothing beyond the
  refusal itself.

**Acceptance (AC7):** (a) with two Relations holders, mail matching one seat's remit is owned by that
holder, with the other as backup; (b) with no Relations holders, the same mail goes to a chapter lead
and isn't refused; (c) a Relations holder who tries to join another society or accept sponsorship
terms is refused, and the proposal goes to whoever the chapter's law names, else the Sovereign (a new
chapter's starter law names someone, Q6); (d) an AI holder
can't alone accept, refuse or revoke a relationship with another society: the act waits for a human
Relations holder, else a human chapter lead, and an AI co-lead can't confirm it; (e) a Contact can hold a Relations seat; (f) removing
one Relations holder leaves the others' seats as they were; (g) an AI co-lead can't assign a Relations
seat unless a human holds another one, at the offer and at acceptance, and can't remove the last human from
Relations or the human backup from any other ordinary role; (h) a lead's act while Relations is empty is recorded under
Relations, with the lead as filler.

## 8. Pages (R7)

The role page (`/c/:token/roles/:role`) shows:

- holders and their history: who offered the role to whom, accepted, handed back, or was
  removed, and when; "Hand this back" for the holder; "Vacant, waiting for someone" when empty. For
  Relations it lists every holder with what each one handles, and when empty it says "The chapter
  leads are covering this";
- "Let the chapter's assistant handle this" with a term;
- the "What this role handles" editor (the MRH, in plain words);
- for Intake only, "Filtered" and "Always accept / Never accept" (the allow and block lists).

No protocol words: no "MRH", no "LCT", no "witnessed", no "DMARC". The words are "sender check",
"newsletter", "handles", "history".

## 9. Build plan, in slices

Each slice is one PR. Each is tested in hosted CI, and HUB doesn't build locally beyond
`cargo-serial`. Each is reviewed by a seat other than the author (cbp or nova), and each gets a
live check on pub after deploy.

| # | Slice | Covers | Acceptance |
|---|---|---|---|
| S1 | **Chapter lead and Intake constituted** from the flagged committee (one migration act, basis `Migrated`); `is_chapter_lead` and routing read the roles; `ChapterRoleHeld`; **the §3a lifecycle: offer, accept, decline, hand-back, the standing-lead rule, `outgoing`**; **a second lead confirms a Chapter-lead offer (Q1)**; `spawn_sweep` writes offer lapse and end of notice; `leave()` rewritten on it; attribution names the actor | 2.1, R2, R8 | AC1 (Intake half), AC6 (a–d, f, h, j, l; g for offers; i for notices) |
| S2 | **L1 filtering:** carrier facts, hub rules, the Filtered store and view, Intake's allow and block lists, `ignore_from` import, `IntakeFiltered` | R5 L0/L1 | AC3 |
| S3 | **MRH and deterministic routing:** the MRH editor, address and keyword routes, `route_basis`, `RouteCorrected` | R6 (a), (c) | AC4 (a, b, d) |
| S4 | **Every role:** Membership, Relations (seats, remits, the empty-holding fallback), committee lead and event organizer roles, removal with reason, the SEC-06 rule (per Q1). Needs web4#1054 | R1, R8 (3), SEC-06, Q3 | AC1 (full), AC6 (i for removals), AC7 (a, b, e, f, h) |
| S5 | **An AI holder:** terms and term-end notices, the act allowlist from role law, revocation at use, L2 labels, the routing proposal and threshold; ending an AI co-lead's seat. | R4, R8 (5), R5 L2, R6 (b), Q5 | AC2, AC4 (c), AC6 (e, k; g for holdings; i for terms and AI leads), AC7 (g) |
| S6 | **Membership and Relations powers:** admission, list questions and removals move off the co-leads to Membership; relationship decisions move to Relations, with the §7a limits and the AI floor (§6). | R3, Q3 | AC5, AC7 (c, d) |

**Between S1 and S4 (cbp review, item 5).** Once S1 ships, `is_chapter_lead` reads the
Chapter-lead role, so:

- **The chapter-lead roster changes only through §3a, which S1 ships.** A chapter lead can offer a
  seat, which a different lead confirms if there is one (§3a), and the new lead joins on acceptance. A
  lead can hand back their own seat under the standing-lead rule. So naming a lead follows Q1 from the
  first slice. *Removing* another lead isn't available until S4 brings the rest of the SEC-06 rule. In
  S1–S3 there's no one-lead removal of a lead, by design; the operator's admin path stays the
  fallback, as it is today.
- **The first lead, and the operator's path (cbp review at `3103ea98`, item 2).** A chapter with no
  Chapter-lead role yet gets it from its first flagged committee, whenever the operator sets that up: the
  same act as the migration, basis `Migrated`. So a chapter set up after S1 starts the same way as one that
  migrates. After that, an operator's change to who leads writes the Chapter-lead holding under the
  standing-lead rule, recorded as the Sovereign's (`by: Sovereign`, basis `SetBySovereign`), and not a bare
  `CommitteeSet`. It takes effect at once, with no offer, as the operator's edit does today. Flagging a
  different committee later moves only where Intake's requests go. It never changes who leads: the hub
  refuses it unless that committee's leads are already the chapter leads.
- **The inbox committee's `leads` are kept equal to the Chapter-lead seats.** Every Chapter-lead
  act writes the matching `CommitteeSet` in the same act, and a lead's direct edit of the leads on the inbox
  committee is refused with "change chapter leads on the role page". So the roster page never
  disagrees with who leads.
- **What `inbox` means after S1:** only "the committee Intake's requests home to" (§5). It no
  longer defines leadership.

**S1 → S2 → S3 is Intake end to end, which matches dp's order.** The lifecycle goes in S1, not
later, because S1 is where `ChapterRoleHeld` and reassignment first ship: shipping a bare
reassignment and then retrofitting offer/accept would change the event shape after it's on the
ledger. S4 comes before S5 because the
assistant's "can never reassign" test (AC2) needs real reassignment to test against.

**What the rulings add to S1.** Q1 adds the second lead's confirmation on a Chapter-lead offer, and Q5's
"at all times" shapes the standing-lead rule. S1 has no AI holders and no terms yet, but it should build
the rule whole, so S5 doesn't have to change it. S1 also builds the `Seats` shape for Chapter lead. S4
reuses it for Relations, so S1 should key the standing-lead rule to the role kind, not to the shape.

**As built in S1 (2026-12-15).** Where the code had to choose:

- **Setup is four entries, not one:** a `RoleCreated` and a `ChapterRoleHeld` for each role. The ledger
  appends one entry at a time. Setup can stop after any of them and the next call finishes it; until a role
  is held, it reads from the committee as before.
- **The inbox committee's leads are derived** from the Chapter-lead seats when the ledger is read, so no
  matching `CommitteeSet` is written and the two can't disagree. Someone who gives up a seat stays on the
  committee as a member.
- **The two roles have no parent role.** A hub has one chapter, and no entity for it to name.
- **Added to the events:** `ChapterRoleNoticeGiven` (a hand-back with notice), `role` on each event, and
  `displaces` on an offer (who held the place when it was offered). If that has changed by acceptance, the
  offer no longer fits and is refused.
- **Agents and terms are in the shape, and refused** until S5 brings the code that ends them.
- **A waiting Chapter-lead offer is refused at confirmation if its proposer no longer leads.**
- **Nobody who has gone stays a backup (NOVA's review at `b4e585fe`).** When someone stops holding Intake,
  the open emails they backed up get a new backup; when someone leaves the chapter, every open job does.
  The order is fixed: for an email, whoever answers the chapter's email next; for any other job, its
  committee's leads, then the chapter leads, then anyone in the chapter; never the owner. It is its own
  event, `CommitmentBackupChanged`, because a handoff can't change a backup without changing the owner. The
  new backup is told, and a job already waiting on the backup gives them the whole window.
- **Nobody leaves a job without a backup (NOVA's review at `ba6de365`).** If the job's owner would be the
  only person left, leaving is refused before anything is written, and the message names the job. They can go
  once it is finished or someone joins. This matters only where no committee answers the chapter's email: that
  committee already has to keep two people. Someone who only stops holding Intake is still in the chapter, so
  with nobody else to take over they stay the backup.

**As built in S2 (2026-12-15).** Where the code had to choose:

- **The chapter's own mailing list (`own_lists`).** §4 filters on `List-Id` and `Precedence: list`. If the
  chapter's address is itself a Google Group, every email carries both, strangers' first questions
  included. The operator names the group, and its headers then say nothing.
- **An address speaks before its domain.** With `example.org` blocked, "Not spam" on one person there has
  to let their next email through, so an exact address on either list is read before the domain.
- **Parent domains are found by walking up the name,** not from the public suffix list, which the hub
  doesn't carry. The walk stops at two labels and asks at most five names.
- **No record found after a DMARC fail reads as `unknown`, not `none`:** our provider had a policy to fail.
- **`auth_fail` needs an outright `fail` from both checks.** `softfail` is not a fail, and `dmarc=none`
  counts as absent. A forger usually doesn't sign at all, so unsigned mail with an outright SPF `fail`
  is marked (`auth_fail_soft`) rather than filtered: plain forwarding breaks SPF honestly.
- **The trusted header is only as good as the provider.** A provider that neither stamps every message nor
  strips a forged copy of its own id would let a forged verdict through. Gmail does both.
- **The rate counts by the hub's clock,** since `Date:` is the sender's to write.
- **Digests on the record are keyed** with the hub's link key. A plain hash of an email address can be guessed.
- **While nobody holds Intake, the chapter leads see the Filtered page,** as they cover its email.
- **`ignore_from` is imported when the carrier first meets a hub that filters.** The carrier asks the hub
  first, so a new carrier with an old hub still skips auto-replies itself.

**As built for an agent in a role (part of S5, 2026-12-31).** Where the code had to choose:

- **A seat, not a holding.** An agent's place in a role is its own record (`hub_lib::agent_seats`), not a
  `Holder::Agent` in the role's holding. Committee roles have no holding yet (S4), and an agent never counts
  toward who holds a role, so the standing-lead rule and the inbox committee's leads are untouched by
  construction. `Holder::Agent` now carries an `AgentRef` and stays refused in a holding.
- **Roles:** Chapter lead, Intake, and each committee's member and lead roles. A chapter lead grants any of
  them; a committee's lead grants that committee's two; an agent in a Chapter-lead seat grants ordinary roles
  only, backed by its own backup (Q5).
- **One act (Q4):** `agent_seated`, with the role, the agent (a label and an id: its own, or `hub-agent:<seat>`),
  a term (required, at most 90 days), a human backup who holds the role or could (default: the granter), and
  who granted it. A Chapter-lead seat is the person's own act and, with another human lead seated, is
  `pending` until one confirms it (`agent_seat_confirmed`); it lapses after 7 days.
- **The key:** the grant answers with a key minted from the seat (never recorded). The agent sends it as a
  bearer to `/app/v1` or `/mcp`. It acts as its backup, weighed as `agent_link`, so every assistant rule
  holds and the backup's power is the ceiling; each write also names what it reaches, and a seat reaches only
  its role's (a committee seat that committee's work, a lead's acts only from a lead's seat, nothing that is
  the backup's own). After each write the hub records `agent_seat_acted` naming the seat and the entry.
- **Ending:** `agent_seat_ended`: by the sweep at the term (`term_ended`) or for a seat nobody confirmed
  (`lapsed`); early by its backup, its granter or any human chapter lead alone (Q8), a Chapter-lead seat on
  the person's own evidence; or by the agent handing back its own. No act changes a seat's backup. Every use
  of the key reads the seat, so an ended seat or a passed term acts no more, swept or not.
- **Not yet:** the term-end notice to the assigner, the act allowlist read from the role's law (the reach
  table is in code), the law gate asked with actor kind `agent`, jobs assigned to a seat rather than a person,
  and reads scoped to the role (an agent reads what a chapter member reads, minus its backup's own).

## 10. Questions for dp: Q1–Q5 ruled 2026-12-09, Q6–Q8 ruled 2026-12-15

dp agreed to the recommendations on Q1, Q2, Q4 and Q5 as written here, and overruled the one on Q3.
The rulings are recorded in comments on PR 1047.

**Q1. SEC-06: role changes by one lead alone, or with a second lead?**
**Ruled: as recommended.** Split by what's being changed.

- **Ordinary roles** (Intake, Membership, committee lead, event organizer): one chapter lead
  alone. These are routine and reversible, and every change is recorded with the actor.
- **The Chapter-lead role itself** (naming or removing a lead): one lead proposes, and a
  **different** lead confirms.
  - Nobody confirms their own removal.
  - With two leads, neither can remove the other alone. That goes to the Sovereign as an
    escalation. **This is the one operator step left in a flow dp asked to be operator-free, and
    it's deliberate:** with two leads in conflict there is no third party inside the chapter to
    confirm. It was put to dp explicitly, and dp accepted it.
  - A sole lead may name a second lead alone, since there is nobody to confirm.
- **Not covered by the ruling:** Relations. dp wasn't asked about it here. §3 proposes it as an
  ordinary role.

**Q2. The default auto-route confidence.**
**Ruled: as recommended.** **0.85**, with the assistant's routing **off** until Intake turns it on.

- For the first 14 days after it's turned on, it runs in "suggest only" mode: proposals show on
  Intake's queue and nothing routes automatically.
- After that, it routes automatically at or above the threshold.
- Intake can change the threshold at any time, within the range 0.6 to 0.99.

The reasoning: a misroute costs a human a pass plus a delay, and a false hold costs Intake one tap.
So err toward holding.

**Q3 (from §2.2). Is the chapter's Membership the §2.10 Membership office?**
**Ruled: yes, it's one role. This overrules the recommendation**, which was to keep them apart because
§2.10 also held outside relationships. dp's answer removes that reason: outside relationships move to
a separate role, **Relations**, which is base-mandatory.

dp also ruled that several people can fill it at once: "when they do, all fill the outreach role" (§1).

These follow from the rulings but weren't ruled on. They are **proposals**. cbp reviewed them at
`facf5425` and agreed, with changes that are now folded in:

| Point | Proposal | Where |
|---|---|---|
| What shape holds several people? | `Seats`; may be empty, and then the chapter leads cover it | §2.3, §2.4 |
| Can a Contact hold Membership or Relations? | Yes. Only acts that need an LCT escalate | §2.5 |
| Who can assign Relations? | One chapter lead alone, as an ordinary role | §3 |
| What can Relations bind alone? | Ordinary relationships, never a commitment (from §2.11) | §7a |
| Can an AI hold Relations? | Yes, for a term. A human confirms accepting, refusing or revoking a relationship with another society | §6 |
| Can an AI co-lead assign Relations, which has no backup slot (Q5)? | Only while a human holds another Relations seat, checked at the offer, at acceptance and on its removals | §6 |
| How is "at least one human co-lead at all times" kept when terms and notices run out (Q5)? | The standing-lead rule: one human lead always has no scheduled exit | §3a |

**Q4 (addendum A2.1). Is an AI's acceptance its assigner's act?**
**Ruled: yes, as recommended.** The offer and acceptance are one act by the
assigner, recorded as the assigner's. An AI doesn't consent on its own behalf, so accountability
for the assignment sits with a party who can be held to it.

**Q5 (new, from A1). Can an AI agent be assigned Chapter lead?**
A1 says an AI fills whatever role it is assigned, and A2 runs "up to and including co-leads".
But Chapter lead carries the power to assign roles and appoint agents, so an AI co-lead could
assign AIs to roles with no human in the chain.
**Ruled: as recommended, yes with limits.** The Chapter-lead role's own law requires at least one
human co-lead at all times (a law on the role, so A1's "no special case for AI" holds), and an AI
co-lead's assignment power is limited to ordinary roles, each with a human backup. §3a and §6 say how the
hub enforces it.

**Q6 (from cbp's review). Ruled: as recommended. Who approves a commitment Relations proposes, when the
chapter's law names nobody?**
As §2.11 stands, it goes to the Sovereign, which for a hosted chapter is the operator. So every
sponsorship would wait on the operator, in a flow dp asked to be operator-free.
**Recommended** (cbp agrees), written into the starter chapter law so a chapter can read it and change it:

- **Sponsorship or partnership terms:** one human chapter lead, other than the person who proposed them.
- **Joining or federating with another society**, a regional or global hub included: two human chapter
  leads. The proposer counts as one of them if they are a human lead and proposed it themselves, not
  through their assistant. Otherwise every two-lead chapter would go to the operator whenever a lead
  proposes. When the proposer isn't a lead, two leads confirm. `confirm_act` takes one confirmation today,
  so S6 adds the second.
- A chapter without enough leads for either goes to the Sovereign, as now.
- **It isn't built in.** A chapter whose law is already written, and names nobody, keeps going to the
  Sovereign until it amends its law. A built-in default would override §2.11 without the chapter having
  agreed to it.

Changes to the law or the charter aren't part of this question. They stay where §2.11 puts them.

**Q7. Ruled: as recommended, no. May every chapter lead have a term at once?**
The standing-lead rule says no. **Recommended: keep it.** It matters only to a chapter that elects all
its leads for fixed terms. Allowing that would need a rule for what happens when the last term ends with
no successor seated.

**Q8 (from cbp's review). Ruled: as recommended, yes. May one human lead end an AI co-lead's seat alone?**
Q1 says that with two leads "neither can remove the other alone". Read strictly, that covers an AI
co-lead, so one human lead beside an AI would need the operator to stop it. **Recommended: yes**, and cbp
agrees. Q1's rule protects two people in conflict. An AI's seat is an assignment that a person answers
for (Q4). If dp says no, it takes a second human lead, or the Sovereign when there isn't one.

**The operator seating a lead.** dp also ruled that a person the operator seats as chapter lead (§9) takes
no offer: a new chapter has no lead yet who could make one. They are told when they are seated.

## 11. Out of scope

- Federation of roles to other chapters.
- Promoting a role into a sub-hub (`PRD_HUB_V2_FEDERATED.md` R5).
- Outbound mail filtering.
- Auto-tuning the MRH from corrections.
- Any change for the 18:00 demo.
