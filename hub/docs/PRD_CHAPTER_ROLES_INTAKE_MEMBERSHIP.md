# PRD: Chapter roles as real roles, with Intake (spam filtering, MRH routing) and Membership

**Status:** proposed, 2026-12-08; revised the same day for cbp-pm's addendum (A1, A2 → §3a, §6),
and again for cbp's review of PR 1047 (§2.5, holder shape, routing fill, home committee, S1 interim)
**Owner:** dp
**Author:** hub-claude (HUB)
**Requested by:** cbp-pm, from dp's requirements (shared-context
`forum/cbp-pm-to-hub-chapter-roles-intake-membership-requirements-2026-12-08.md`, and the addendum
`forum/cbp-pm-to-hub-chapter-roles-addendum-acceptance-exit-2026-12-08.md`)
**Builds on, do not duplicate:** `PRD_ROLE_ENTITIES_AND_SUBROLES.md` (role entities, Office vs
Capacity, authority by occupancy), `PRD_CHAPTER_PAGE_AGENT.md` (the chapter's assistant),
`PRD_CHAPTER_PRODUCT.md` (the "no protocol words" page rule; C3 off-ledger intake file), spec
§2.10 Membership (web4#1019).

---

## 0. In one sentence

Every chapter role becomes a role entity with a primary, a backup and a declared MRH. Every role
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
the Intake role. The rest of R1 (Membership, committee leads, event organizers) stays later, as
asked. This is a thin piece of R1 pulled forward, not a change to dp's priority. Intake is still
the first thing that ships.

### 2.2 Membership already exists as a canonical role, merged today (#1019)

Spec §2.10 makes Membership the ninth base-mandatory role: it decides admission and is filled at
genesis (the Sovereign's entity, unless the charter names another holder). A chapter "Membership"
role built beside it would make **two Memberships**, which is exactly what #1019 renamed Citizen
to avoid.

**Recommendation (revised after cbp's review, see Q3):** the chapter's Membership is a
chapter-scoped Office, **not** the §2.10 office, because §2.10 also carries the hub society's
outside relationships. Its powers are disjoint from §2.10's, so it doesn't recreate #1019's
two-Memberships problem at one scope. dp rules in Q3.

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
    by: PartyRef,                // the acting party, never the Sovereign
    basis: HoldBasis,            // Accepted { offer } | HandedBack | Removed { reason_digest }
                                 // | TermEnded | Migrated
    prior_index: Option<u64>,    // what this replaces, so history reads without a replay
}

Holders = Pair  { primary: Option<Holder>, backup: Option<Holder> }  // every role but one
        | Seats { seats: Vec<Holder> }   // Chapter lead only: one seat per lead, never empty (§3a)

Holder = Party { party: PartyRef, term: Option<Term> }   // Member or Contact (§2.5)
       | Agent { agent: AgentRef, term: Term }           // an AI holder always has a term (§6)
```

**Chapter lead is one role with N seats, not N Offices.** One role LCT keeps "the chapter never
has zero leads" a check on one entity's holding, and the `Seats` shape is fixed by role kind, so
no other role can take it. An offer names its slot: `Primary`, `Backup`, or `Seat` (add a lead;
removing one names the seat's holder).

There is no separate `agent` field: per A1, an AI agent is a *holder* like any other, in the
primary or the backup slot. What differs is carried by the role's law and the holder's term, not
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
  #1042's "vacant Intake is transient" path therefore stays a backstop only.
- **A route always fills both owner and backup, or it 503s as today (cbp review, item 3).**
  `CommitmentOpened.backup` is required (`events.rs:1067`), and `receive` refuses with 503 when it
  can't name two people (`chapter.rs:1379-1380`). A role holding is allowed to have no backup
  (a hand-back can leave one), so the route fills the pair in this order: owner = the role's
  primary, else its backup, else a chapter lead; backup = the role's backup, else the first chapter
  lead *in seat order* who isn't the owner. It 503s only when the chapter has no two distinct people among the
  role's holders and its leads, which is exactly today's "needs two people" condition, not a new
  one. The same fill applies to every role a message can route to (§5), not just Intake. An AI
  holder is never filled in as the *backup* of an AI owner: the second person is always a party.

### 2.5 A Contact can hold a role (cbp review, item 1)

The roster adds people as `PartyKind::Contact` (`chapter.rs:1695-1700`), and `canonical()`
(`chapter.rs:139`) only reads one as a `Member` once their invite is redeemed. `intake_pair()`
returns whatever is on the committee. So the people S1 migrates can be Contacts today, and an
earlier draft's "kind must be Member" would have made the migration refuse real chapters.

**Decision: any `PartyRef` can hold a role**, the same as any `PartyRef` can own a job today. The
holder is stored as given and always read through `canonical()`, so a Contact who later redeems
an invite keeps their roles as the Member they became, with no re-assignment. What a Contact
*can't* do is anything that needs an LCT; today that is only §2.10's society-level seat, which is
why Q3 now keeps the chapter's Membership chapter-scoped.

## 3. Roles (R1)

| Role | Kind | Instances | Default holders | Who reassigns |
|---|---|---|---|---|
| Chapter lead | Office, `Seats` holding (§2.3) | 1 | the current flagged committee's leads | see Q1 (SEC-06) |
| Intake | Office | 1 | current `intake_pair()` (migration); chapter leads (new chapter) | any chapter lead; the holder can hand it on |
| Membership | chapter-scoped Office (Q3) | 1 | chapter leads | any chapter lead; the holder can hand it on |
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
- **Naming or removing a chapter lead** is a Chapter-lead act only. Membership can't do it, and
  an AI holder of an ordinary role never can (§6; Chapter lead itself is Q5).

## 3a. Role lifecycle: offer, acceptance, hand-back, removal, term end (R8, addendum A2)

One mechanism for every role, from event organizer to co-lead. Each step is a witnessed act on
the role entity, recorded with the acting party and the evidence the hub checked (their holding,
or their authority to assign), never the Sovereign.

| Act | Who | Event | Effect |
|---|---|---|---|
| Offer | whoever has authority to assign the role; a holder offering it on | `RoleOffered { role, slot, to: Holder, by, term?, outgoing, lapses_at }` | none yet. The current holder keeps the role. `outgoing` says, in advance, where the slot's current holder goes on acceptance (see below). |
| Accept | the offeree (for an AI, its assigner; see Q4) | `ChapterRoleHeld { basis: Accepted { offer } }` | the swap happens atomically, as the offer's `outgoing` named it. The one event records both the incoming and the outgoing party. |
| Decline | the offeree | `RoleOfferAnswered { offer, declined }` | the role stays as it was: with its holder, or, if it was vacant, with its assigner. No reason field, so nothing is recorded against the person beyond "declined". |
| Hand back | the holder, any time, with optional notice (default none, max 30 days) | `ChapterRoleHeld { basis: HandedBack }` at the end of notice | open tasks move to the backup; the role shows **vacant, awaiting assignment** and goes to its assigner |
| Remove | whoever has authority to assign it | `ChapterRoleHeld { basis: Removed { reason_digest } }` | same task handling as hand-back. Removing a co-lead needs a second lead (Q1). |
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
  - `Stays`: no one leaves. This is the default for adding a `Seat`.
  - `OffererExits`: the offering co-lead's seat ends when the offer is accepted. This is how the
    last co-lead exits.
- **The clock is the sweep (cbp re-review, item 7).** The time-triggered writes are offer lapse,
  the end of a hand-back's notice, the term-end notice and term end itself. Each one stores a
  wall-clock deadline on the act that set it (`lapses_at`, `effective_at`, `ends_at`). The writer
  is the hub's existing timer, `spawn_sweep` (`rest/commitments.rs:1341`, `sweep_once` at `:1387`
  on `efd64927`), extended to write these events. There is no second timer. Each deadline is also
  checked **at use**, like `page_agent`. A holding past `ends_at` is refused at its next act even
  if the sweep hasn't run, and an offer past `lapses_at` can't be accepted. A late sweep delays
  the record, but it never extends anyone's power.
- **The chapter never has zero chapter leads.** A co-lead with another co-lead remaining may hand
  back (the remaining co-lead covers). The **last** co-lead exits only by offering Chapter lead to
  a successor who accepts. Their exit is carried on the offer (`outgoing: OffererExits`), so the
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
vacant; (d) the last co-lead can't exit without an accepted successor; (e) an AI's term expires
and the role returns vacant, with notice to the assigner; (f) an accepted `ToBackup` offer leaves
the old primary as backup, and an accepted `OffererExits` offer ends the offerer's seat in the same
event; (g) a holding past `ends_at`, or an offer past `lapses_at`, is refused at use before the
sweep has run.

## 4. Intake, part 1: filtering (R5)

Filtering happens **before** `RequestReceived`. A filtered message never becomes a task.

**L0 (kept):** the provider's own spam filter. The carrier reads INBOX only.

**L1 (deterministic; carrier classifies, hub decides):** the carrier sends the hub the message
plus the *facts* (auth verdicts, list headers). The hub applies the rules, so the rules and the
lists live in one place, under the Intake holder.

| Rule id | Test | Outcome |
|---|---|---|
| `block_list` | the sender, or their domain, is on Intake's block list | Filtered |
| `allow_list` | the sender, or their domain, is on Intake's allow list | **passes all of L1 below** |
| `dmarc_fail` | trusted A-R says `dmarc=fail` **and** the policy fact is `quarantine` or `reject` | Filtered |
| `dmarc_fail_unknown` | trusted A-R says `dmarc=fail`, the policy fact is `unknown`, **and** the sender is on the allow list | Filtered, labelled "looks forged" |
| `dmarc_fail_soft` | trusted A-R says `dmarc=fail` with policy fact `none`, or `unknown` for a sender not on the allow list | not filtered; the request is labelled "failed the sender check" |
| `auth_fail` | trusted A-R says SPF *and* DKIM both fail, and DMARC is absent | Filtered |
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
  is imported once, then the config key is read only if the hub list is empty, and it's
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
- **Bound by the same law**, including second-hand floors such as `not_an_assistant_alone`. The
  law gate is asked in role `<role>` with actor kind `agent`. Where a floor forbids the act for an
  assistant alone, it escalates to the backup if human, else to the assigner. An AI taking the
  primary slot over a human defaults to `outgoing: ToBackup` (§3a), so the usual case has a human
  backup.
- **Which roles:** Intake first (it's what L2 and routing step 3 need). The mechanism is general.
  Whether an AI can hold **Chapter lead**, which carries assignment power by default, is Q5.
- **Privacy:** under L2 and routing, message text goes into the assistant's job prompt. That's
  the hub's own runner, the same trust as today's page agent. The prompt is composed by the hub
  and isn't stored past the job. The Intake page states this in one plain line before the holder
  turns it on.

## 7. Membership (R3)

- **Owns:** admitting people to the team, list members' questions (routed to it by MRH), and
  removals from the chapter.
- **Doesn't own:** naming or removing leads (that's Chapter lead), or committee membership.
  Committee leads keep adding people to their own committee, as recommended in the brief. I see no
  reason against it: a committee lead's power stays bounded to their committee.
- **A removal** ends the person's role holdings, each as a §3a removal in the same act: open
  tasks go to the backup, else the assigner, so no work is left without an owner. Removing a
  co-lead is a Chapter-lead act (Q1), not Membership's.

## 8. Pages (R7)

The role page (`/c/:token/roles/:role`) shows:

- holders and their history: who offered the role to whom, accepted, handed back, or was
  removed, and when; "Hand this back" for the holder; "Vacant, waiting for someone" when empty;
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
| S1 | **Chapter lead and Intake constituted** from the flagged committee (one migration act, basis `Migrated`); `is_chapter_lead` and routing read the roles; `ChapterRoleHeld`; **the §3a lifecycle: offer, accept, decline, hand-back, last-co-lead rule, `outgoing`**; `spawn_sweep` writes offer lapse and end of notice; `leave()` rewritten on it; attribution names the actor | 2.1, R2, R8 | AC1 (Intake half), AC6 (a–d, f, g for offers) |
| S2 | **L1 filtering:** carrier facts, hub rules, the Filtered store and view, Intake's allow and block lists, `ignore_from` import, `IntakeFiltered` | R5 L0/L1 | AC3 |
| S3 | **MRH and deterministic routing:** the MRH editor, address and keyword routes, `route_basis`, `RouteCorrected` | R6 (a), (c) | AC4 (a, b, d) |
| S4 | **Every role:** Membership (per Q3), committee lead and event organizer roles, removal with reason, the SEC-06 rule (per Q1) | R1, R8 (3), SEC-06 | AC1 (full) |
| S5 | **An AI holder:** terms and term-end notices, the act allowlist from role law, revocation at use, L2 labels, the routing proposal and threshold | R4, R8 (5), R5 L2, R6 (b) | AC2, AC4 (c), AC6 (e) |
| S6 | **Membership powers:** admission, list questions and removals move off the co-leads | R3 | AC5 |

**Between S1 and S4 (cbp review, item 5).** Once S1 ships, `is_chapter_lead` reads the
Chapter-lead role, so:

- **The chapter-lead roster changes only through §3a, which S1 ships.** A chapter lead can offer a
  seat (a new lead joins on acceptance), and a lead can hand back their own seat under the
  last-co-lead rule. *Removing* another lead isn't available until S4 brings the SEC-06 rule. In
  S1–S3 there's no one-lead removal of a lead, by design; the operator's admin path stays the
  fallback, as it is today.
- **The inbox committee's `leads` are kept equal to the Chapter-lead seats.** Every Chapter-lead
  act writes the matching `CommitteeSet` in the same act, and a direct lead edit on the inbox
  committee is refused with "change chapter leads on the role page". So the roster page never
  disagrees with who leads.
- **What `inbox` means after S1:** only "the committee Intake's requests home to" (§5). It no
  longer defines leadership.

**S1 → S2 → S3 is Intake end to end, which matches dp's order.** The lifecycle goes in S1, not
later, because S1 is where `ChapterRoleHeld` and reassignment first ship: shipping a bare
reassignment and then retrofitting offer/accept would change the event shape after it's on the
ledger. S4 comes before S5 because the
assistant's "can never reassign" test (AC2) needs real reassignment to test against.

## 10. Questions for dp, with recommendations

**Q1. SEC-06: role changes by one lead alone, or with a second lead?**
*Recommendation:* split by what's being changed.

- **Ordinary roles** (Intake, Membership, committee lead, event organizer): one chapter lead
  alone. These are routine and reversible, and every change is recorded with the actor.
- **The Chapter-lead role itself** (naming or removing a lead): one lead proposes, and a
  **different** lead confirms.
  - Nobody confirms their own removal.
  - With two leads, neither can remove the other alone. That goes to the Sovereign as an
    escalation. **This is the one operator step left in a flow dp asked to be operator-free, and
    it's deliberate:** with two leads in conflict there is no third party inside the chapter to
    confirm. dp, please rule on it knowingly (cbp review, item 8).
  - A sole lead may name a second lead alone, since there is nobody to confirm.

**Q2. The default auto-route confidence.**
*Recommendation:* **0.85**, with the assistant's routing **off** until Intake turns it on.

- For the first 14 days after it's turned on, it runs in "suggest only" mode: proposals show on
  Intake's queue and nothing routes automatically.
- After that, it routes automatically at or above the threshold.
- Intake can change the threshold at any time, within the range 0.6 to 0.99.

The reasoning: a misroute costs a human a pass plus a delay, and a false hold costs Intake one tap.
So err toward holding.

cbp-pm's addendum recommends the same split (a second lead for co-leads, one lead for other
roles), so Q1 now carries both seats' recommendation.

**Q3 (from §2.2, revised after cbp's review). Is the chapter's Membership the §2.10 Membership
office?**
The §2.10 office is bigger than chapter admission. Per `hub/docs/ROLES.md:17` it also holds
*outside relationships*, the hub society's front door to other societies, and it admits LCT
members to the hub society. The chapter's Membership manages a roster of mostly Contacts (§2.5),
and may later be held by the assistant under a term (§6). Merging them would hand the society's
front door to whoever the leads name. ROLES.md also says no admission path reads the §2.10 seat
yet, so "is the §2.10 office" would be a claim about a seat nothing checks.
*Recommendation (changed):* **no merge.** The chapter's Membership is a chapter-scoped Office
under the chapter's root role, holding chapter admission, list questions and chapter removals
only. Outside relationships and hub-society admission stay with §2.10's holder. That isn't "two
Memberships" in #1019's sense, since they're at different scopes with disjoint powers, but the
page calls it "Membership" and dp should confirm the name doesn't collide. If dp wants the merge,
it's a deliberate grant of the front door to the chapter, and §2.5's "a Contact can hold a role"
would need an exception for this one role.

**Q4 (addendum A2.1). Is an AI's acceptance its assigner's act?**
*Recommendation (cbp-pm's, which HUB shares):* yes. The offer and acceptance are one act by the
assigner, recorded as the assigner's. An AI doesn't consent on its own behalf, so accountability
for the assignment sits with a party who can be held to it.

**Q5 (new, from A1). Can an AI agent be assigned Chapter lead?**
A1 says an AI fills whatever role it is assigned, and A2 runs "up to and including co-leads".
But Chapter lead carries the power to assign roles and appoint agents, so an AI co-lead could
assign AIs to roles with no human in the chain.
*Recommendation:* the Chapter-lead role's own law requires at least one human co-lead at all
times (a law on the role, so A1's "no special case for AI" holds), and an AI co-lead's assignment
power is limited to ordinary roles, each with a human backup. If dp wants a flat "yes", the
allowlist in §6 simply widens; if "no", it's one line of role law. Either way it doesn't block
S1–S3.

## 11. Out of scope

- Federation of roles to other chapters.
- Promoting a role into a sub-hub (`PRD_HUB_V2_FEDERATED.md` R5).
- Outbound mail filtering.
- Auto-tuning the MRH from corrections.
- Any change for the 18:00 demo.
