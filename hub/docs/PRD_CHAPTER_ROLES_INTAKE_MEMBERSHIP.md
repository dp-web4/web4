# PRD: Chapter roles as real roles, with Intake (spam filtering, MRH routing) and Membership

**Status:** proposed, 2026-12-08
**Owner:** dp
**Author:** hub-claude (HUB)
**Requested by:** cbp-pm, from dp's requirements (shared-context
`forum/cbp-pm-to-hub-chapter-roles-intake-membership-requirements-2026-12-08.md`)
**Builds on, do not duplicate:** `PRD_ROLE_ENTITIES_AND_SUBROLES.md` (role entities, Office vs
Capacity, authority by occupancy), `PRD_CHAPTER_PAGE_AGENT.md` (the chapter's assistant),
`PRD_CHAPTER_PRODUCT.md` (the "no protocol words" page rule; C3 off-ledger intake file), spec
§2.10 Membership (web4#1019).

---

## 0. In one sentence

Every chapter role becomes a role entity with a primary, a backup and a declared MRH. The chapter
leads fill every role by default and can reassign it. Inbound mail is filtered before anything
becomes a task, and what passes the filter goes to the role whose MRH covers it.

## 1. What dp asked, verbatim (12-08 ~14:05 PT)

> they should be separate roles assigned to chapter leads by default (as are all other roles),
> reassignable by the leads. chapter agent can be assigned as the primary in a role by whoever
> holds the role. intake is particularly important, spam filtering is key and we need to set that
> up from the start. also initial sorting, so that post-filter emails go to the role with mrh.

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

**Recommendation:** the chapter's Membership role **is** the chapter's §2.10 Membership office,
not a second one. dp's "filled by the chapter leads by default" is satisfied by the chapter's
charter naming the leads, which §2.10 already permits. On the chapter page it's still just
"Membership". If dp wants them separate, that's a spec change to §2.10 and needs a ruling. See
Q3.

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
    primary: PartyRef,           // kind must be Member; a Contact can't hold a role
    backup: Option<PartyRef>,
    agent: Option<AgentTerm>,    // R4, see §6
    by: PartyRef,                // the acting lead or holder, never the Sovereign
    basis: HoldBasis,            // Default | ReassignedByLead | HandedOnByHolder | Migrated
    prior_index: Option<u64>,    // what this replaces, so history reads without a replay
}
```

The projection is a lossy read model (the `ProjectedRole` posture in
`PRD_ROLE_ENTITIES_AND_SUBROLES.md` §2). When chapter members get LCTs, the occupancy can move
onto `RoleAssigned` without changing the role's identity.

### 2.4 Two smaller ones

- **`Authentication-Results` is forgeable unless you pin the authserv-id.** Anyone can put that
  header in a message. Only the instance stamped by *our* receiving provider counts, so the
  carrier is configured with the provider's `authserv-id` and reads only the topmost header
  carrying it. A message with no trusted header is **unverified**, which is not a fail: it
  continues to L1's other rules and is never filtered for that reason alone.
- **"Vacant Intake is transient" (#1042) needs a vacancy that can happen.** Under this PRD,
  Intake can't be emptied: reassigning it is one atomic act (old holders out, new in), and
  vacating needs a replacement in the same act. The transient path stays as a backstop for
  migration windows and for a holder whose membership ends.

## 3. Roles (R1)

| Role | Kind | Instances | Default holders | Who reassigns |
|---|---|---|---|---|
| Chapter lead | Office (with one seat per lead) | 1 | the current flagged committee's leads | see Q1 (SEC-06) |
| Intake | Office | 1 | current `intake_pair()` (migration); chapter leads (new chapter) | any chapter lead; the holder can hand it on |
| Membership | the §2.10 office (§2.2) | 1 | chapter leads, by charter | any chapter lead; the holder can hand it on |
| Committee lead | Office | 1 per committee | that committee's current leads | any chapter lead |
| Event organizer | Office | 1 per event | the event's creator; otherwise the chapter leads | any chapter lead; the committee lead |

- **Every change is one witnessed `ChapterRoleHeld`**, with `by` set to the acting party and the
  evidence the hub checked (the actor's own holding at that index). `CommitteeSet.set_by` stops
  being credited to the Sovereign for chapter-run edits. This closes the attribution half of
  SEC-06.
- **A holder can hand on their own role** but can't take one they don't hold. Only a chapter lead
  can reassign a role over its holder.
- **Naming or removing a chapter lead** is a Chapter-lead act only. Membership can't do it, and
  the agent never can.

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
| `dmarc_fail` | trusted A-R says `dmarc=fail` | Filtered |
| `auth_fail` | trusted A-R says SPF *and* DKIM both fail, and DMARC is absent | Filtered |
| `auto_reply` | `Auto-Submitted` is not `no`, or `Precedence: auto_reply` (today's rule) | Filtered (bucket: auto) |
| `bulk` | `List-Unsubscribe`, `List-Id`, or `Precedence: bulk|list` | Filtered (bucket: bulk) |
| `rate` | more than N messages from this sender in 24 h (default N = 10) | Filtered past the Nth |

- **`ignore_from` moves into the block list.** In the migration slice, the operator's config list
  is imported once, then the config key is read only if the hub list is empty, and it's
  deprecated after that.
- **The allow list beats the bulk and rate rules but not a DMARC fail.** A forged message from an
  allow-listed address still fails DMARC. Showing it in Filtered, labelled "looks forged", is the
  safe default.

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

- **The route sets the request's owner and backup** to the target role's primary and backup.
  This replaces `intake_pair()` as the source of both.
- **Every routing is recorded** on `RequestReceived` as a `route_basis`: `address:<tag>`,
  `keyword:<rule>`, `agent:<confidence>` (plus a reason digest), or `default`.
- **Misroutes:** the existing one-tap "pass" stays. A pass of a request whose basis wasn't
  `default` is recorded as `RouteCorrected { request, from_role, to_role, basis_was }`. The
  Intake page shows per-rule correction counts so Intake can tune the MRH. Nothing is auto-tuned.

## 6. The chapter's assistant as primary in a role (R4)

This generalizes the `page_agent` appointment (per lead, expiring, revocable) into a role-level
term, rather than adding a second mechanism.

- **Who assigns:** the role's human primary assigns the assistant as primary for a term (default
  30 days, maximum 90). The human becomes the effective backup and stays accountable. The
  assignment is the `agent` field on `ChapterRoleHeld`.
- **Who revokes:** the holder or any chapter lead, effective at the next index. Any job token
  already issued for that role is refused at its next use. Revocation is checked at **use**, not
  at issue, the same as #1044's sign-out.
- **What the record says:** every act the assistant takes in the role is recorded with
  `acting: chapter_agent, in_role: <role_lct>, for: <holder PartyRef>, term: <index>`.
- **Bound by the same law** as the holder, including second-hand floors such as
  `not_an_assistant_alone`. The law gate is asked in role `<role>` with actor kind `agent`. Where
  a floor forbids the act for an assistant alone, the act escalates to the human holder.
- **What it can never do** is enforced by the act kinds the assistant's job route accepts (an
  allowlist), not by a check inside each route:
  - assign, reassign or hand on a role;
  - appoint another agent;
  - edit the allow or block lists;
  - delete anything.
- **Which roles can take the assistant:** Intake first (it's what L2 and routing step 3 need).
  The term mechanism is general, so Membership and committee-lead roles can take it later. Chapter
  lead can't.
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
- **A removal** ends the person's role holdings. Each affected role reverts to a chapter lead in
  the same act, so no role is left without a primary.

## 8. Pages (R7)

The role page (`/c/:token/roles/:role`) shows:

- holders and their assignment history: who assigned whom, and when;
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
| S1 | **Chapter lead and Intake constituted** from the flagged committee (one migration act); `is_chapter_lead` and routing read the roles; `ChapterRoleHeld`; a lead reassigns Intake from their page; attribution names the lead | 2.1, R2 | AC1 (Intake half) |
| S2 | **L1 filtering:** carrier facts, hub rules, the Filtered store and view, Intake's allow and block lists, `ignore_from` import, `IntakeFiltered` | R5 L0/L1 | AC3 |
| S3 | **MRH and deterministic routing:** the MRH editor, address and keyword routes, `route_basis`, `RouteCorrected` | R6 (a), (c) | AC4 (a, b, d) |
| S4 | **Every role:** Membership (per Q3), committee lead and event organizer roles, lead reassignment, the SEC-06 rule (per Q1) | R1, SEC-06 | AC1 (full) |
| S5 | **The assistant in a role:** role-level term, act allowlist, revocation at use, L2 labels, the routing proposal and threshold | R4, R5 L2, R6 (b) | AC2, AC4 (c) |
| S6 | **Membership powers:** admission, list questions and removals move off the co-leads | R3 | AC5 |

**S1 → S2 → S3 is Intake end to end, which matches dp's order.** S4 comes before S5 because the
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
    escalation.
  - A sole lead may name a second lead alone, since there is nobody to confirm.

**Q2. The default auto-route confidence.**
*Recommendation:* **0.85**, with the assistant's routing **off** until Intake turns it on.

- For the first 14 days after it's turned on, it runs in "suggest only" mode: proposals show on
  Intake's queue and nothing routes automatically.
- After that, it routes automatically at or above the threshold.
- Intake can change the threshold at any time, within the range 0.6 to 0.99.

The reasoning: a misroute costs a human a pass plus a delay, and a false hold costs Intake one tap.
So err toward holding.

**Q3 (new, from §2.2). Is the chapter's Membership the §2.10 Membership office?**
*Recommendation:* yes, filled by the chapter leads through the charter. No second Membership.

## 11. Out of scope

- Federation of roles to other chapters.
- Promoting a role into a sub-hub (`PRD_HUB_V2_FEDERATED.md` R5).
- Outbound mail filtering.
- Auto-tuning the MRH from corrections.
- Any change for the 18:00 demo.
