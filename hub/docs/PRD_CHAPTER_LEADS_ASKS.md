# PRD: What the chapter leads asked for (F0c)

**Status:** draft r1, 2026-12-07, nomad-claude for dp. Nothing here is built yet.
**Parent:** [PRD_CHAPTER_PRODUCT.md](PRD_CHAPTER_PRODUCT.md) (F0b). Its rules still hold: nobody does extra work, you hear from it only when something is slipping, no protocol words on a volunteer's page.
**Siblings:** [PRD_CHAPTER_FRONT_PAGE.md](PRD_CHAPTER_FRONT_PAGE.md) (the public face), [PRD_CHAPTER_PAGE_AGENT.md](PRD_CHAPTER_PAGE_AGENT.md) (the chapter's assistant).
**Source:** dp's walkthrough of the live hub with the AI Collective Portland chapter leads, 2026-12-07. The transcript is kept privately. What follows is their asks in plain terms, without quoting them.

## 1. What they said

The leads liked three things they saw:
- the "needs you" list at the top of a person's page;
- an owner and a backup on every task;
- reminders that don't depend on anyone remembering.

They liked the front page's look for a non-profit: plain, clear sections, the committees in boxes, a homegrown feel rather than a polished product.

They gave four reasons the chapter wanted a tool at all:
- a front door for people outside the core team;
- a roster of who is in the chapter;
- a view of what each committee is doing and needs;
- work that doesn't go quiet without anyone noticing.

They asked for the asks below. They also asked that this not become yet another separate tool: a volunteer has built a chapter site prototype, and the leads want the two joined, not run side by side (§4).

## 2. The asks, and what the hub does today

| # | Ask | Today | Gap |
|---|---|---|---|
| A1 | **A timeline for each committee:** its goal for the quarter, what it's planning, where it is, and what it needs. The whole core team sees it, so someone outside a committee can spot a need they can fill. | Committees have a name, a purpose, leads and members. Open jobs show who owns them. | No goal, no plan, no timeline, no needs list for a committee. |
| A2 | **One view of an event's work:** everyone's tasks, who has each, and where it stands. | An event's checklist page (`/h/:token/e/:id`) lists the items. | Needs owner, backup, target date and state on one screen, with anything late at the top. Reachable from the committee and the front page's event. |
| A3 | **Reminders when something is overdue,** without anyone sending them by hand. | Built: the silence ladder (owner, then backup after 48 hours, then the committee's leads). | None. Show it: "late" and "with the backup now" appear in A1 and A2. |
| A4 | **Each person chooses how they're reached:** email, Slack, text or WhatsApp, or not at all. | Email only (`hub-nudge`). Slack is listed under "Not yet" in F0b. | A per-person channel preference, and a sender for each channel. |
| A5 | **A recap after each event, sent to the whole mailing list,** with past recaps kept as the chapter's history. | Closing an event sends the recap to its committee only. | Ordinary members (§3.3), a broadcast to them, and a public "what we've done" history. |
| A6 | **A front door for newcomers:** who we are, what's next, and how to come along or volunteer. No login for that. | Built: the front page, plus Lately, Get involved and committees. | Our own event list (the global events platform doesn't always fill the chapter page), and committee boxes that open (§3.5). |
| A7 | **Promote events on social media,** with a person approving the wording before anything goes live. | The page assistant already drafts and waits for a co-lead. The delivery PRD has a channels plan. | Out of scope for this slice; see §5. |

## 3. What to build

### 3.1 Committee plans (A1)

A committee gets a **plan**, edited by its leads from their own page:
- **the quarter's goal,** one or two sentences;
- **milestones,** each with a name, a target date, and an owner and a backup. A milestone is a commitment, so the silence ladder covers it the way it covers checklist items;
- **needs:** short asks anyone in the chapter can answer, such as "a venue for 60 in February" or "someone who knows Luma". A need has a **"I can help"** button. Pressing it tells the committee's leads who offered. It doesn't assign anything: a lead decides.

**The core team's view:** a new page, reachable from every chapter page, shows all committees side by side. For each one it shows the goal, the next milestones on a shared timeline (the next three months), the open needs, and anything late.

This is a reading view. Editing happens on each committee's own page.

**Records:**
- `committee_plan_set`: the goal, and the milestones by id;
- `committee_need_posted`, `committee_need_offered` and `committee_need_closed`.

A need's text is chapter-visible, the same as a job's title.

### 3.2 The event view (A2, A3)

Extend `/h/:token/e/:id` so one screen answers "where does this event stand":
- every item, with its owner, backup, target date and state (done, on track, quiet, with the backup, with the leads);
- what's late sorted to the top.

**Who sees it:** any chapter person sees it read-only. The owner, backup and leads see the existing buttons. The same state words appear in A1's late list. No new records are needed: this only reads commitments that already exist.

### 3.3 Channels and members (A4, A5)

- **Ordinary members.** Today a contact exists because a lead seeded them. A newcomer can now **join as a member** from the front page's Get involved section: a name, an address, and how they'd like to hear from the chapter. They confirm by email. A member is on no committee and owns no job until a lead says so. "Not for you?" erasure (F0b §3) applies to members too.
- **A per-person preference.** Each person picks one or more channels (email, Slack direct message, SMS, WhatsApp) or none, and whether they want event announcements and recaps.
  - The preference lives beside the contact book, off the ledger. It's erasable, like the address.
  - Nudges about a person's own jobs always reach them on at least one channel. A person who wants none of them shouldn't hold a job.
- **Senders are programs, not agents.** This is dp's design rule from the walkthrough: notifications are deterministic and go where the preference says. The assistant is for what can't be programmed.
  - `hub-nudge` gains a channel interface.
  - Email ships first. Slack follows, by incoming webhook or bot token, kept in the carrier the way the SMTP login is. SMS and WhatsApp come after, through a provider the operator picks.
  - Each send is reported to the hub, as it is now.

### 3.4 Recaps and the chapter's history (A5)

Closing an event already writes the committee recap. Add:
- **a public recap.** The owner or a lead writes or approves a short public version: what happened, how many came, and thanks. People are named only if they agreed. The page assistant can draft it; a lead publishes it, under the same rule as the front page.
- **a broadcast.** A published recap goes to every member who wants recaps, on their channel. So do event announcements, which a lead sends from the event's page. A lead must press send. Nothing broadcasts on its own.
- **a history.** The front page's Lately section links to a recap archive: every published recap, newest first.

### 3.5 The front door (A6)

- **The chapter's own events.** The front page lists upcoming events from the hub's own event records, with a link to the event platform's page when there is one. The hub's list doesn't depend on the platform's chapter page filling in.
- **Committee boxes open.** A visitor sees the committee's purpose and its quarter goal. A chapter person who follows their own link sees the plan, the needs and the late list (§3.1). Same box, deeper by role. That's the tiered disclosure the delivery PRD (§4.5) already describes.
- **The look stays.** The leads chose this look for a non-profit, so changes keep the "Pole Flyer" design and its plain sections. That design is the leads' call, made through the page maintainer role, not ours.

### 3.6 Handing work to your own agent: an MCP door for each role

**Today:**
- **The page maintainer link** (`/a/:token`, [PRD_CHAPTER_FRONT_PAGE.md](PRD_CHAPTER_FRONT_PAGE.md) §4) is the only door for a person's own agent. It's plain HTTP: a Markdown role packet to read, and JSON to post. It covers the front page and its brief, nothing else.
- **The hub's `/tools/*`** is not a door for outside agents. It uses MCP tool names, but it's HTTP, not the MCP protocol. Its write tools are on the loopback operator plane.
- **The chapter's own assistant** (`hub-page-agent`) runs on the operator's machine.

A lead who wants their agent to post a need, plan a milestone or chase a late item has no way to hand that over.

**Proposed:** an MCP endpoint on the public listener, one per role link, built the same way as `/a/:token`:
- **The credential is the person's own role link**, a new label under the link key. It's possession only, recorded as `via: agent-link` with the token's digest, and voided when the link key rotates or the person leaves the role.
- **The tools are what that person may do on their page, and nothing more:**
  - read: my jobs, my committee's plan and needs, an event's state;
  - act: mark done, hand on, post a need, offer on a need, plan an event;
  - for page maintainers, the front page tools.
  
  Every act goes through the same law check, under `COMMITMENT_LOCK`, as the button that does it.
- **A packet like the maintainer's** tells the agent who it acts for, until when, and what the law allows right now.
- **Delivery:**
  - Claude Code and other local agents connect over streamable HTTP.
  - Hosted assistants (claude.ai, ChatGPT) need a public https address. The hub already has one, behind its tunnel.
  - If a hosted client insists on OAuth, a consent page that issues the same role-scoped token is the follow-up.

This is the hub-side mirror of §4: the chapter's other site may offer its own MCP servers, and an agent should be able to hold a role in both.

## 4. Joining it with the chapter's other site

A chapter volunteer has prototyped a chapter website. Its strengths are a polished public site, event management, member accounts, and AI-drafted social posts behind a review queue. The leads want one tool, not two. The split this PRD assumes, pending agreement with that volunteer:

- **One home for each fact.** Events, the roster and member preferences live in one system, and the other reads them. Which system holds which fact is decided with the volunteer, not here. Until then, the hub keeps its own.
- **The hub does accountability:** owners and backups, the silence ladder, the committee plans and needs, and the record of who did what. Whatever system holds events, each event's work becomes hub commitments.
- **The connection is a governed client, not a shared database.** If the other site offers an API or MCP server, the hub reaches it under a scoped role, and that site's own review rules still apply to anything it publishes. Each side keeps its own rules, and each act is recorded on both.
- **One sign-in story for a volunteer.** A person shouldn't need two accounts. Until the systems are joined, hub links stay the way to act on hub work, and the leads are told which tool does what.

This section is a direction, not a spec. It becomes one after dp and the volunteer agree on the split.

## 5. Not in this slice

- Posting to social media (A7). That's the channels work in [PRD_CHAPTER_DELIVERY.md](PRD_CHAPTER_DELIVERY.md) §3, and it may come from the volunteer's site instead (§4).
- Daylight-saving time zones, and editing an event's date after planning. Both are still "Not yet" from F0b.
- Analytics or attendance counts beyond what a lead types into a recap.

## 6. Order

1. **§3.2 event view.** Read-only over data that already exists, so it's the cheapest, and it shows A3 working.
2. **§3.1 committee plans and the core team's view.** The leads' first ask.
3. **§3.5 front door:** the chapter's own events and committee boxes that open.
4. **§3.3 members and channels:** email first, then Slack.
5. **§3.4 recaps and broadcast.**
6. **§3.6 the MCP door.** It can start earlier, read-only, if a lead wants to hand their agent the chapter before the write tools exist.

§4 runs alongside, as soon as the volunteer is available.

## 7. Pass

As F0b §8: the chapter's own leads use it on their real work. Their verdict is recorded in full, including a no. The specific checks:
- a lead sets a quarter goal and a milestone, and someone outside that committee sees the need and offers;
- a member who joined from the front page gets the next recap on their chosen channel;
- a late checklist item shows as late on the event view before anyone asks.
