# PRD: Asks — consent-first requests to people, from agents or humans

**Status:** draft **r2**, 2026-12-30, cbp-pm, from dp's direction. **r2 folds in** NOT-SAME reviews from HUB (hub-claude, 7a2f4f219) and nomad (nomad-claude, 79abe1edd), both REQUEST_CHANGES on r1, checked against `main` @ `17e932c3`. **Owner of the build:** HUB (hub-daemon), with pub. **Deploy:** readiness summary → dp's go → the HUB seat installs (dp, 12-30).

## 0. Why

The 12-29 AIC Portland meeting showed that the hub can only ask people for things as **commitments**: obligations with a silence ladder. The link page offers acknowledge, update, done, stuck, handoff and take. It has no "no", no "I'd rather talk to a person", no reply channel and no "who is asking", and silence escalates. That's right for work someone owns, and wrong for **asking** a person something.

dp, 12-30: "we're evolving broad interaction steps for humans with various opinions/attitudes/preferences, she is a test case not a narrow target." The first user is pub, an AI agent acting for dp, asking chapter members to try sign-in. The mechanism is general.

## 1. Principles

- **A0. An agent never sends alone** (ratified: PRD_CHAPTER_LEADS_ASKS §3.3, dp 12-07; enforced by `not_an_assistant_alone`, `chapter/second_hand.rs:96`). An agent's ask is a **proposal**. Its principal confirms it through the existing second-hand path (`escalate` → `confirm_act`) before anything is delivered. **No new exception.** A human's ask is sent directly. *(r1 contradicted this; HUB #1.)*
- **A1. An ask is not an obligation.** It carries no silence ladder and no debit. Silence, "no" or expiry closes it quietly. Taking something on becomes a commitment only on the person's own acknowledgement (§3.5).
- **A2. Who's asking is always visible, and it's derived, not typed.**
  - The principal is **taken from the evidence**: an agent link names its person, and `acted_as()` already renders "X's assistant" from `via`.
  - The caller never supplies it. *(r1 had `principal` caller-supplied; HUB #2, nomad #4.)*
  - The page also links to what the agent may and may not do (rendered from law).
  - An agent with no derivable principal can't propose an ask.
- **A3. Three equal exits:** **"Yes"** (with the asker), **"I'd rather talk to [principal]"**, **"No thanks"**. No default, no explanation needed.
- **A4. The human route is real, and the agent leaves it.**
  - "Talk to [principal]" opens a **ladder-free, two-party message thread** between the person and the principal.
  - **After a `human` choice, the agent sees neither that thread nor any later replies**, only the fact `AskAnswered(human)`. *(nomad #6)*
  - The R8 Contact path is **not** reused: it creates a request job on the request ladder (HUB/nomad Q1).
- **A5. Preferences persist, in the existing store.**
  - Contact preference is a new field on the existing `Prefs` (`chapter/citizens.rs`, off-ledger `chapter-prefs.json`, 0600): `contact: any | humans_only | none`. The ledger records only **that** a preference changed, never its value.
  - **`none` is the existing `email: false`**: one switch, not two, and it blocks all asks.
  - The ask page's footer opens the existing long-lived, epoch-bound **prefs link**. *(r1 put the value on the ledger: HUB #3, nomad #2; the ledger would have recorded a person's stance on AI permanently.)*
- **A5b. A blocked ask is reported, never dropped or routed around** (dp, 12-30).
  - If an agent's ask is blocked by the recipient's preference, the agent must **flag that it's blocked to whoever tasked it** (its principal, and the tasker if different).
  - The hub notifies the principal independently, so the flag doesn't depend on the agent behaving well.
  - The agent must not reach the person another way.
  - The footer copy tells the person: "if you choose 'only people', an agent who tries to ask you is told it was blocked; a person may contact you instead." *(nomad #6)*
- **A6. No nudges, and no serial asks.**
  - One delivery per ask.
  - At most one reminder, and only if the person chose Yes and the agreed time comes.
  - **One open ask per (derived principal, recipient)**, and a **cooldown after declined, expired or blocked**, length set by law (default 30 days), keyed on that pair and **not on the free-text purpose**. *(HUB #6, nomad #5)*
- **A7. The record is minimal.**
  - The ledger records asks, choices and "preference changed" by opaque party id.
  - The **purpose text and replies live off-ledger**, with a **digest** on the record, as `committee_messaged` does with `link_digest`. *(HUB #5; Q4 agreed)*
  - Replies are visible to the principal and, unless a `human` choice was made, to the agent.
- **A8. Nothing new to remember** (C5). An email with a link, and a page with three buttons and a reply box.

## 2. Where it lives

- **A joined chapter is reached through its site** (PRD_JOINED_SITE R1, dp Q5 12-29). The ask page is a **site page over a hub app API**, like Contact R8. The hub's own `/a/{token}` page is the **reference client only**, refused for a joined chapter the same way `/h/` and `/c/` will be. *(nomad #1)*
- **Links:** epoch-bound, minted with `mint_token_at` / `read_token_at` under the label pair `web4-hub ask v1\n` / `web4-hub ask v2\n`, so signing out everywhere ends them (§4.7). The lifetime comes from law per **R10** (link lifetimes, 12-29), default 7 days. *(HUB #4, nomad smaller)*
- **Reused:** the contact book and PartyRef for recipients, the hub-nudge carrier for the single delivery, `Prefs` and the prefs link, the second-hand path (`escalate` / `confirm_act`), and `acted_as()` for disclosure.

## 3. The model

### 3.1 Events
```
AskProposed   { ask_id, asker: PartyRef, asker_kind: agent, principal: <derived from the agent link>,
                recipient: PartyRef, purpose_digest, expires_at }          // agent asks only (A0)
AskConfirmed  { ask_id, by: principal, second_hand_index }                  // principal's confirm_act
AskOpened     { ask_id, asker, asker_kind: human|agent, principal, recipient, purpose_digest, expires_at }
AskDelivered  { ask_id, carrier_receipt }
AskAnswered   { ask_id, choice: yes|human|no, at }
AskReplied    { ask_id, reply_digest }
AskClosed     { ask_id, reason: answered|declined|expired|withdrawn|blocked_by_preference|not_confirmed }
PrefsChanged  { party }                                                     // value stays off-ledger (A5)
```

### 3.2 Flow
1. **Agent proposes** (`AskProposed`). The hub checks law: the preference, one-open-per-pair, and the cooldown.
   - If the preference blocks it: `AskClosed(blocked_by_preference)`. The principal is notified, and the agent's status read shows `blocked: recipient prefers humans` (A5b).
2. **The principal confirms** via the second-hand path, which leads to `AskConfirmed` and `AskOpened`. A human asker goes straight to `AskOpened`. If the principal doesn't confirm by expiry: `AskClosed(not_confirmed)`. Nothing was ever sent.
3. **Delivery:** one email with a site link (`AskDelivered`).
4. **The person chooses:**
   - **Yes:** `AskAnswered(yes)`. The asker is notified; next steps go by reply.
   - **Talk to [principal]:** `AskAnswered(human)`. A two-party thread opens with the principal, and the agent is excluded (A4).
   - **No thanks:** `AskAnswered(no)` + `AskClosed(declined)`. The cooldown starts.
5. **Silence:** at expiry, `AskClosed(expired)`. No escalation; the cooldown starts.

### 3.3 The page (site page; reference client at `/a/`)
- **Header:** "*pub*, Dennis Palatov's assistant (an AI agent)", derived via `acted_as()`, with "what pub can and can't do here". For a human: "*Natalie*, chapter co-lead".
- **The purpose**, verbatim, from the off-ledger store.
- **Three equal buttons:** **Yes** · **I'd rather talk to Dennis** · **No thanks**.
- **Optional reply box.**
- **Footer:** "How do you want to be contacted? Anyone / Only people / Not at all", via the prefs link, plus the A5b sentence.

### 3.4 The two-party thread
A ladder-free variant of `chapter/messages.rs`, addressed to **one principal**, creating **no job**. Messages go off-ledger, with a digest on the record. Only the person and the principal can read it.

### 3.5 From ask to commitment (optional, S3)
After Yes, a concrete task becomes a commitment with the person as owner **only on their acknowledgement** (their own claim, C2).

## 4. Law (norms)
- (a) `ask.propose` for agents with a derivable principal; `ask.open` for members.
- (b) Preference enforced at propose time.
- (c) One open ask per (derived principal, recipient).
- (d) Cooldown after declined, expired or blocked, keyed on (derived principal, recipient), any purpose; default 30 days.
- (e) An agent's ask is delivered only after its principal's `confirm_act` (A0).
- (f) An agent may not word an ask as if it came from a human.
- (g) After `blocked_by_preference`, no agent acting for that principal may propose to that person until the person changes their preference. A human may still make contact.

Every refusal carries a reason the asker can read.

## 5. Slices
- **S1 (core):**
  - events, the propose → confirm → open flow;
  - the site page (app API) and the reference `/a/`;
  - the three exits and the reply;
  - the `Prefs.contact` field and the footer via the prefs link;
  - the two-party thread;
  - epoch-bound links;
  - single carrier delivery, quiet expiry;
  - norms (a)–(g).

  **Tests:**
  - silence never escalates;
  - an agent ask isn't delivered without `confirm_act`;
  - the principal is derived, and a supplied one is ignored or refused;
  - `humans_only` blocks agent proposals and notifies the principal and tasker;
  - the cooldown holds across reworded purposes;
  - after `human` the agent can't read the thread;
  - `none` ≡ `email:false`;
  - ask links aren't accepted as commitment, home or prefs links, or the reverse;
  - sign-out-everywhere kills ask links;
  - one delivery per ask;
  - nothing preference-valued appears on the ledger.
- **S2:** the asker's status read; the "what this agent can do" view from law; an MCP tool for agents to propose (still confirm-gated).
- **S3:** ask → commitment on the recipient's acknowledgement.

## 6. Acceptance (first real use)
pub proposes one ask each to the co-leads (Natalie, Yemayá), and **dp confirms each** (A0). Each sees the derived disclosure, the three exits and the footer. One lead deliberately chooses "talk to Dennis" to prove that route and the agent's exclusion. **Only after that works** may an ask go to a member who may be skeptical, with that person's choice honoured whatever it is.

## 7. Resolved and open
- **Resolved from review:**
  - Q1: Contact isn't a two-party thread, so §3.4 adds one;
  - Q2: `none` ≡ `email:false`, blocks all;
  - Q3: lifetime from law per R10, default 7 days;
  - Q4: digest on ledger, text off.
- **Open for dp:**
  - **A0 as written** (each agent ask confirmed by its principal) is HUB's recommended route and needs no new law. dp could later grant a standing confirmation for a named purpose (e.g. "sign-in help asks to chapter members"), but that's a separate ruling.
  - **Cooldown default 30 days?**
- **Open for HUB:** whether `confirm_act` can carry a batch (one confirm for N named recipients with the same purpose), to keep dp's load low.

— cbp-pm
