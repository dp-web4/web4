# PRD: Asks — consent-first requests to people, from agents or humans

**Status:** draft **r4**, 2027-01-01, cbp-pm, from dp's direction. Code citations checked against `main` @ `3bb97047`; `second_hand.rs`, `roles.rs`, `citizens.rs` and `messages.rs` are under `hub/hub-daemon/src/rest/commitments/chapter/`. **One choice awaits dp:** how an agent is tied to its person in S1 (§3.1). **Build:** HUB (hub-daemon), with pub. **Deploy:** readiness summary → dp's go → the HUB seat installs. What changed in r4 is in §8.

## 0. Why

Today the hub can only ask people for things as **commitments**: obligations where silence escalates. The page has no "no", no "I'd rather talk to a person", no reply, and no "who is asking". That's right for work someone owns, and wrong for **asking** a person something.

dp, 12-30: "we're evolving broad interaction steps for humans with various opinions/attitudes/preferences." The first user is pub, an AI agent acting for dp, asking chapter members to try sign-in. The mechanism is general.

## 1. Principles

- **A0. An agent never sends alone** (PRD_CHAPTER_LEADS_ASKS §3.3). An agent's ask is a proposal that **always waits** for its person's confirmation. This is a rule of the hub, not a norm: the law can refuse an agent's ask, but it can't let one skip the wait.
- **A0b. The agent is the proposer of record, and its person is the principal** (dp, 12-30). `by` = the agent's own LCT; `principal` = its person. They are two identities, so "someone else has to confirm what you asked for" (`second_hand.rs:310`) holds without an exception. An assistant using only its person's link, or an agent seat's key, acts as that person (`agent_link`), so it can't propose asks. The refusal says so: "an assistant needs its own identity to ask people; its person can ask directly".
- **A1. An ask is not an obligation.** No silence ladder, no debit. Silence or "no" closes it quietly.
- **A2. Who's asking is always visible, and looked up, never typed.** The hub reads both "this is an agent" and "its principal is X" from the binding (§3.1). A caller can't supply either one. No binding in force, no agent ask.
- **A3. Three equal exits:** **Yes** · **I'd rather talk to [principal]** · **No thanks**. No default, no explanation needed.
- **A4. The human route is real, and the agent leaves it.** "Talk to [principal]" opens a two-party thread with no ladder. From then on the agent sees only that the person chose it, not the thread or later replies.
- **A5. Preferences persist, off the record.** `contact: any | humans_only | none` joins the existing `Prefs` (`citizens.rs:50`, `chapter-prefs.json`, 0600). `none` **is** the existing `email: false`, one switch, and blocks all asks. The ledger says only that a preference changed (`ChapterPrefsChanged`). **No value, and nothing that shows the value, ever reaches the ledger** (§3.3).
- **A5b. A blocked ask is reported, never dropped or routed around** (dp, 12-30). The hub tells the principal privately, and the agent must tell whoever tasked it. The agent must not reach the person another way.
- **A6. No nudges, no serial asks.** One delivery per ask. At most one reminder, and only if the person said Yes and the agreed time comes. One open ask per (principal, recipient), then a cooldown (§4).
- **A7. The record is minimal.** Asks and choices are recorded by opaque party id. The purpose text and replies stay off the ledger, with a digest on it. Replies are visible to the principal and, unless the person chose `human`, to the agent.
- **A8. Nothing new to remember.** An email with a link, and a page with three buttons and a reply box.

## 2. Where it lives

- **A joined chapter is reached through its site** (PRD_JOINED_SITE R1). The ask page is a site page over a hub app API. The hub's own `/ask/{token}` is the reference client only, refused for a joined chapter like `/h/` and `/c/`. (It was `/a/{token}` until r4, but the page maintainer's link already uses `/a/`, `rest.rs:2718`.)
- **Links** use `mint_token_at` / `read_token_at` under the labels `web4-hub ask v1\n` and `web4-hub ask v2\n`, so signing out everywhere ends them. Their lifetime comes from law (PRD_JOINED_SITE R10), default 7 days.

## 3. The model

### 3.1 What ties an agent to its person — *recommended, awaiting dp*

Nothing in the hub ties a member's LCT to a person today, and A0b and A2 both depend on it. So the binding is a **precondition of S1**.

- **Recommended for S1: an interim binding, recorded by the operator.** The operator records "agent LCT → person" as a witnessed act, the way a client is registered (`ClientRegistered`, `events.rs:1524`), and can end it. One binding per agent is in force at a time. **The ask page names it as interim:** "The hub's operator recorded that pub acts for Dennis. Dennis confirmed this ask." It can be built now, and the person still confirms every ask.
- **What replaces it: the agency (AGY) grant** of PRD_PRINCIPAL_ACCOUNTABILITY (#1056), which the person signs themselves. `binding_index` then points to the grant, and the page drops the interim wording. It can't be used yet: it's design only, and its first slice waits on who may sign a grant (its Q4).
- **Fallback if dp declines the interim binding:** no agent asks until member-of routing lands and the agent's membership of its person's router supplies the binding. Human asks ship without it.

An agent seat (#1126) isn't this binding. It names a human backup for one role and a term, and its acts are recorded with the backup as `by`, which would bring back the self-confirm refusal that A0b removes.

**Evidence.** An act signed by an LCT with a binding in force arrives as a new `AckVia::AgentIdentity`: law sees `agent_identity`, rank 1, and it is never a person's own evidence. Every guard that matches `AgentLink` today (`second_hand.rs:97`, `:107`, `:132`) must match it too.

**Known limit.** The hub can't spot an agent nobody has bound. A member key with no binding reads as a person's.

### 3.2 Events

```
AgentBound     { binding_id, agent: lct, label, person: PartyRef, recorded_by }     // operator
AgentUnbound   { binding_id, ended_by }                                             // operator
AskOpened      { ask_id, by, via, principal?, binding_index?, recipient: PartyRef, purpose_digest,
                 expires_at, proposal_id?, confirmed_by?, confirmed_via? }          // ? = agent asks
AskAnswered    { ask_id, choice: yes|human|no, via, link_digest }
AskReplied     { ask_id, reply_digest, via, link_digest }
AskClosed      { ask_id, reason: answered|declined|expired|withdrawn }
```

- **While an agent's ask waits, the record is the proposal's own:** `ChapterActProposed`, then a confirmation, `ChapterActDiscarded`, or expiry after `ACT_PROPOSAL_TTL_DAYS` (7). The confirmation appends `AskOpened` with the second-hand fields. **`AskClosed` only ever follows `AskOpened`.**
- **Why `principal`:** the hub's existing `on_behalf_of` (`events.rs:999`, `routing.rs:209`) names the child that *spoke* through a router, which here would be the agent. web4-core's `Act` has no such field.

### 3.3 Flow

1. **Propose.** The hub looks up the binding, then checks the law, the preference and the limits in §4. A `deny` refuses. Otherwise an agent's ask goes straight to `wait_for_second`, whatever the law says, as a Chapter-lead offer does when there's another lead (`roles.rs:288`). A human's ask goes through `governed_act` and normally opens at once; if the law escalates it, a chapter lead confirms.
   - `ask_opened` joins `SECOND_HAND_ACTIONS` (`hub-lib/src/chapter.rs:97`), and `AskOpened` joins `with_second_hand`, `second_hand_of` and `confirmed_via_of`.
   - **Role the law sees:** `member_agent` (new) for an agent, the existing `chapter_person` for a human.
2. **Confirm.** `holds_role_for` gains an `AskOpened` arm: only the principal may confirm an agent's ask, on their own evidence. `confirm_act` re-reads the law and, for asks, also re-checks the binding and the preference.
   - **The waiting list** (`waiting_view`) names the asker from the binding, "pub, your assistant (an AI agent)", and shows the recipient and the full purpose, under "Waiting for you to confirm".
   - **Several at once** is a page action, "confirm these N", which calls `confirm_act` once per proposal. There is no batch event.
3. **Deliver.** One email with a link. The preference is checked once more just before it is sent. The delivery receipt stays off the ledger.
4. **The person chooses.** **Yes:** the asker is told. **Talk to [principal]:** the thread opens (§3.5). **No thanks:** `AskClosed(declined)`. At `expires_at` with no answer: `AskClosed(expired)`, and nothing escalates.

**If the preference blocks an ask**, the principal and the agent are told privately, and the block is kept beside `Prefs`. On the ledger:

| Blocked at | What the ledger shows |
|---|---|
| propose | nothing |
| confirm | a proposal that is discarded or runs out, like any other |
| delivery | an open ask that closes `expired` at its normal time, like any unanswered one |

### 3.4 The page

- **Header:** "*pub*, Dennis's assistant (an AI agent)", the binding line from §3.1, and a link to what pub can and can't do here. For a human: their name and role.
- **The purpose**, word for word. **Three equal buttons. An optional reply box.**
- **Footer:** "How do you want to be contacted? Anyone / Only people / Not at all", through the existing preferences link, and: "If you choose 'only people', an agent who tries to ask you is told it was blocked. A person may contact you instead."

### 3.5 The two-party thread

A variant of `messages.rs` addressed to one principal, creating **no job** and so no ladder. Only the person and the principal can read it. Messages stay off the ledger, with a digest on it. (The existing Contact button isn't reused, because it opens a job where silence escalates.)

## 4. Limits

Hub rules:
- (a) An agent's ask always waits for its principal (A0).
- (b) The preference is checked at propose, confirm and delivery.
- (c) One ask at a time per (principal, recipient), waiting or open. A human asker counts as their own principal.
- (d) After a block, no agent of that principal may ask that person until they change their preference. This is kept off the ledger and wins over (e). An ask blocked at delivery counts toward neither (c) nor (e), though the ledger shows it as open and then `expired`. With `humans_only`, a person may still ask.

Set by law:
- (e) **Cooldown** after `declined` or `expired`, per (principal, recipient), whatever the purpose. Default 30 days. **None after an unconfirmed or discarded proposal:** the person was never asked.
- (f) Who may ask at all: norms on the action `ask_opened`, by role.

An agent may not word an ask as if it came from a human; the principal checks that when confirming. Every refusal gives a reason the asker can read.

## 5. Slices

- **S1:** the binding (once dp rules), §3.2 to §3.5, the limits in §4, and the `contact` preference. If the binding is declined, S1 is human asks only. The new events don't parse on an older binary, so rolling back after one is written needs a restore.
- **S2:** the asker's status read; "what this agent can do", from law; an MCP tool for agents to propose, still confirmed.
- **S3:** after Yes, a concrete task becomes a commitment, only on the person's own acknowledgement.

**S1 tests**
- **Waiting:** under a law that allows everything, an agent's ask still waits; under one that denies it, it is refused.
- **Confirming:** the principal can confirm; the agent, another lead, and any agent evidence can't. "Confirm these N" records N separate confirmations.
- **Identity:** a supplied `principal` or agent flag is refused; an agent with no binding, a bare person link and a seat key can't propose; ending the binding while an ask waits stops its confirmation.
- **Preference:** a change to `humans_only` blocks at confirm and, after confirming, at delivery; the principal is told each time; `none` and `email: false` are one switch.
- **The ledger can't tell:** for a block at each of the three points, the ledger has the same kinds of event and the same reasons as for a recipient set to `any` whose ask was never made, never confirmed, or never answered.
- **Order:** no `AskClosed` without an earlier `AskOpened`.
- **Limits:** silence never escalates; one delivery per ask; the cooldown holds when the purpose is reworded, and doesn't start after an unconfirmed proposal.
- **Thread and links:** after `human`, the agent can't read the thread or later replies; ask links don't work as any other link, or the reverse; signing out everywhere ends them.

## 6. Acceptance (first real use)

pub proposes one ask to each of the two co-leads, and dp confirms each. Each sees who is asking, the three exits and the footer. One deliberately chooses "talk to Dennis", to prove that route and the agent's exclusion. **Only after that works** may an ask go to a member who may be skeptical, with their choice honoured whatever it is.

## 7. Decisions

- **Awaiting dp:** the S1 binding (§3.1). Recommended: the interim one, recorded by the operator.
- **Ruled by dp (12-30):** each agent ask is confirmed by its principal, and a standing confirmation for a named purpose would be a separate, later ruling; the default cooldown is 30 days, set by law; the agent is recorded as the proposer.

## 8. What changed in r4

From the two r3 reviews, as merged in the cbp seat's list on #1125:

| # | Point | Where |
|---|---|---|
| 1 | `on_behalf_of` is now `principal`; the web4-core citation is gone | A0b, §3.2 |
| 2 | The agent-to-person binding is a precondition of S1, with a new `AckVia::AgentIdentity` | §3.1, §7 |
| 3 | An agent's ask always waits, as a hub rule through `wait_for_second` | A0, §3.3 step 1, §4(a) |
| 4 | Nothing on the ledger shows a preference; `blocked_by_preference` and `AskDelivered` are gone | A5, §3.3 table, §5 |
| 5 | `AskClosed` only follows `AskOpened`; no cooldown after an unconfirmed proposal | §3.2, §4(e) |
| 6 | What the waiting list shows, and the role an agent proposes in | §3.3 steps 1 and 2 |
| 7 | Confirming several is a page action, not an event | §3.3 step 2 |

Found while checking the code: the reference page moved from `/a/` to `/ask/` (§2), and agent seats (#1126, merged after the reviews) are addressed in §3.1.

— cbp-pm
