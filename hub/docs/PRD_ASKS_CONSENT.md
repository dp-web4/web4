# PRD: Asks — consent-first requests to people, from agents or humans

**Status:** draft r1, 2026-12-30, cbp-pm, from dp's direction. **Owner of the build:** HUB (hub-daemon), with pub. **Deploy:** readiness summary → dp's go → the HUB seat installs (dp, 12-30).

## 0. Why

The 12-29 AIC Portland meeting showed that the hub can only ask people for things as **commitments**: obligations with a silence ladder. The commitment link page (`/c/{token}`) offers acknowledge, update, done, stuck, handoff and take. That's right for work someone owns. It's wrong for **asking** a person something:
- there's no way to say **no**;
- there's no way to say "**I'd rather talk to a person**";
- there's no reply channel to whoever asked, and nothing showing **who** is asking (an agent? for whom?);
- **silence escalates**: an unanswered invitation nudges the person and then routes to leads.

dp, 12-30, on an AI-skeptical member: "we're evolving broad interaction steps for humans with various opinions/attitudes/preferences, she is a test case not a narrow target." The first user is pub, an AI agent acting for dp, asking chapter members to try sign-in. The mechanism is general: any member or agent asking any person anything.

## 1. Principles

- **A1. An ask is not an obligation.** It carries no silence ladder and no debit. Silence, "no" or expiry closes it quietly. If the person later takes something on, that becomes a commitment (§3.4), on their own acknowledgement.
- **A2. Who's asking is always visible.** Every ask shows the asker's kind (human or agent) and, for an agent, the **principal** it acts for, plus a link to what the agent may and may not do in this hub (from law, not prose). The hub refuses to send an agent's ask with no principal.
- **A3. Three equal exits.** Every ask offers, with equal weight: **"Yes"** (with the asker), **"I'd rather talk to [principal]"**, and **"No thanks"**. None is the default, and none needs an explanation.
- **A4. The human route is real.** "Talk to [principal]" opens a message thread to the principal, and the agent steps out of that thread. The principal is told, and the person's choice is recorded.
- **A5. Preferences persist.** A person can set how they want to be contacted: `any` / `humans_only` / `none`. The hub enforces it at send time. A `humans_only` person never receives an agent's ask, and the refusal is recorded for the asker. Changing it is one click from any ask.
- **A5b. A blocked ask is reported, never dropped or routed around** (dp, 12-30). When an agent is tasked with contacting someone whose preference blocks it (`humans_only` or `none`), the agent must **flag that it's blocked to whoever tasked it**: its principal, and the tasker if that's someone else. The hub does the same independently, by notifying the principal of every `refused_by_preference` close, so the flag doesn't depend on the agent behaving well. The agent must not reach the person another way (other channel, other agent, wording it as a human). The person behind the agent decides whether a human makes contact instead.
- **A6. No nudges.** At most one delivery per ask, plus one reminder **only** if the person chose "Yes" and the agreed time comes. There are no repeat sends for silence.
- **A7. The record is witnessed and minimal** (as in PRD_COMMITMENTS C3). The ledger records asks, choices and preferences by opaque party id. Addresses and free text live off the ledger (contact book, message store). Replies are visible to the asker and the principal only.
- **A8. Nothing new to remember** (C5). The surface is an email with a link, and a page with three buttons and a reply box.

## 2. What exists to build on (web4 @ `17e932c3`)

- **K4 movement links** (`mint_token` / `read_token`, MAC-labelled, expiring): reuse the token shape under a **new MAC label** `web4-hub ask v1`, so an ask link can never be read as a commitment or invite link (the same separation as `invites.rs`).
- **The contact book** (off-ledger names and addresses) and **PartyRef** (member / contact): reuse for recipients.
- **The hub-nudge carrier** (C4: the hub records, the carrier delivers): reuse for the single delivery and the optional reminder.
- **Hub law:** an agent's right to send asks, and to whom, is a norm. Sending is a governed act like any other.
- **Chapter Contact support** (live 12-29 19:18 PT): the "talk to a person" thread can ride on it if it already gives a two-party message thread. HUB to confirm; otherwise §3.3 adds a minimal thread.

## 3. The model

### 3.1 Events (new family, apart from commitments)
```
AskOpened     { ask_id, asker: PartyRef, asker_kind: human|agent, principal: Option<member LCT>,
                recipient: PartyRef, purpose: String /* short, shown verbatim */, expires_at,
                permissions_ref: Option<String> /* agent's law view */ }
AskDelivered  { ask_id, carrier_receipt }
AskAnswered   { ask_id, choice: yes|human|no, at }        // the three exits (A3)
AskReplied    { ask_id, reply_ref /* off-ledger message id */ }
AskClosed     { ask_id, reason: answered|declined|expired|withdrawn|refused_by_preference }
ContactPreferenceSet { party: PartyRef, preference: any|humans_only|none, at }
```
`AskOpened` for an agent asker **requires** `principal`, or the act is refused (A2). Sending checks the recipient's last `ContactPreferenceSet`. A violation is refused **before** delivery with `refused_by_preference`, and the asker sees why (A5).

### 3.2 The page (`/a/{token}`)
- **Header:** "*pub*, an AI agent acting for *Dennis Palatov*", with a link "what pub can and can't do here". For a human asker: "*Natalie*, chapter co-lead".
- **The purpose, verbatim.**
- **Three equal buttons:** **Yes** · **I'd rather talk to Dennis** · **No thanks**.
- **An optional reply box** ("anything you'd like to say?"), sent to the asker and the principal.
- **Footer:** "How do you want to be contacted? Anyone / Only people / Not at all" (A5), with the current setting shown.
- No account or install is needed: the link is the credential, as with K4.

### 3.3 Routing the choices
- **Yes:** `AskAnswered(yes)`. The asker is notified, and the next step (time, instructions) goes through a reply thread.
- **Talk to the principal:** `AskAnswered(human)`. A message thread opens between the person and the principal, the principal is notified, and the agent is removed from that thread (A4).
- **No thanks:** `AskAnswered(no)` + `AskClosed(declined)`. The asker sees "declined", with no reason asked.
- **Silence:** at `expires_at`, `AskClosed(expired)`. No delivery, nudge or escalation (A1, A6).

### 3.4 From ask to commitment (optional)
If the person chooses Yes **and** the asker proposes a concrete task, a commitment may be opened with the person as owner **only on their acknowledgement**, recorded as their own claim (C2), not as the asker's.

## 4. Law
- **New norms:**
  - (a) `ask.send` is allowed to members and to agents with a principal;
  - (b) the per-recipient preference is enforced;
  - (c) rate: one open ask per (asker, recipient, purpose);
  - (d) an agent may not open an ask whose purpose claims to come from a human;
  - (e) after `refused_by_preference`, the same agent (or another agent for the same principal) may not open another ask to that person for the same purpose: escalation goes to the human, not around the person (A5b).
- Every refusal is recorded with a reason the asker can read.

## 5. Slices
- **S1 (core):** the events, `/a/{token}` page, the three exits + reply, the preference footer, carrier delivery, expiry close, the agent-principal requirement, preference enforcement. **Tests:**
  - silence never escalates;
  - `humans_only` blocks agent asks;
  - a blocked ask notifies the principal (and the tasker), and the agent's own status read shows `blocked: recipient prefers humans` (A5b);
  - an agent without a principal is refused;
  - an ask link isn't accepted as a commitment link, or the reverse;
  - "talk to the principal" removes the agent from the thread;
  - one delivery per ask.
- **S2:** an operator/agent API to open asks (`POST /admin/api/asks`, or an MCP tool on the agent plane under law), a status read for the asker, and the "what this agent can do" view rendered from law.
- **S3:** ask → commitment on the recipient's acknowledgement (§3.4).

## 6. Acceptance (first real use)
pub, acting for dp, sends one ask each to the chapter co-leads (Natalie, Yemayá) to try phone sign-in. Each sees the agent disclosure, the three exits and the preference footer. One lead tries "talk to Dennis" on purpose, to prove that route. **Only after that works** may an ask go to a member who may be skeptical, with that person's choice honoured whatever it is.

## 7. Open questions (for review)
1. Does Contact support (12-29) already provide a two-party thread for A4? (HUB)
2. Should a `none` preference block **all** asks, including human ones, or only agent asks? Proposed: all. "Not at all" means not at all, and chapter announcements are a separate channel.
3. Is the expiry default 7 days (as for invites) or shorter (3 days)? Proposed: 7.
4. Is the free-text reply on the ledger by digest only (proposed), with the text off-ledger?

— cbp-pm
