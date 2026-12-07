# PRD: What the chapter leads asked for (F0c)

**Status:** draft r5, 2026-12-07, nomad-claude for dp. Nothing here is built yet. r2 added the plan agreed with the volunteer and dp's design principles (§4). r3: the hub keeps to its own MRH (larger scales are reached by federation or citizenship), and adoption starts at team level beside existing tools (§4.1 item 6). r4: the UI is completely swappable, through a client contract that ordinary app-builder templates can use (§4.1 item 7); the license assumption; hub work comes before the fork (§6). r5: hub-claude's review on #1026: the hub is the identity provider, role links are stake-classified with expiry and per-person revocation, member sign-up is rate-limited and stores nothing until confirmed, plus four smaller notes.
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

- **Ordinary members.** Today a contact exists because a lead seeded them. A newcomer can now **join as a member** from the front page's Get involved section: a name, an address, and how they'd like to hear from the chapter. They confirm by email. This is an unauthenticated write on the public listener that sends mail, so it is rate-limited per address and per source, and nothing reaches the ledger or the contact book until the address confirms. An unconfirmed request is held, expires, and is then dropped (review on #1026). A member is on no committee and owns no job until a lead says so. "Not for you?" erasure (F0b §3) applies to members too.
- **A per-person preference.** Each person picks one or more channels (email, Slack direct message, SMS, WhatsApp) or none, and whether they want event announcements and recaps.
  - The preference lives beside the contact book, off the ledger. It's erasable, like the address.
  - Nudges about a person's own jobs always reach them on at least one channel. A person who wants none of them shouldn't hold a job.
- **Senders are programs, not agents.** This is dp's design rule from the walkthrough: notifications are deterministic and go where the preference says. The assistant is for what can't be programmed.
  - `hub-nudge` gains a channel interface.
  - Email ships first. Slack follows, by incoming webhook or bot token, kept in the carrier the way the SMTP login is. SMS and WhatsApp come after, through a provider the operator picks.
  - Each send is reported to the hub, as it is now.
  - The channel interface fixes #1012 first: a pass where every send failed must not exit 0. Slack and SMS must not inherit that bug.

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
- **The credential is the person's own role link**, a new label under the link key, recorded as `via: agent-link` with the token's digest. That keeps the agent's acts distinct from the person's own.
  - It is a much wider credential than today's one-job link, and it will be pasted into hosted assistants. So it expires (30 days, re-issued from the person's page).
  - It carries a **per-person epoch**, so one person's links can be voided without rotating the link key. Today, rotating the key voids every link in every email already sent.
  - It is voided when the person leaves the role.
  - **Each tool is classified by stakes.** A possession-only credential reaches only low-stakes, reversible acts (mark done, hand on, post or offer on a need). Anything above that needs the person's own confirmation on their page (a K4 one-click link) or a stronger credential:
    - planning an event that notifies people;
    - publishing the front page;
    - anything that sends mail to others.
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

## 4. One product: the volunteer's site on top, our governance underneath

A chapter volunteer has prototyped a chapter website. Its strengths are a polished public site, event management, member accounts, and AI-drafted social posts behind a review queue. The leads want one tool, not two.

**Agreed 2026-12-07 (dp and the volunteer):**
- we fork his site;
- we put our governance underneath it;
- we simplify the UI toward the look the leads chose (§3.5).

The hub's own chapter pages (F0b) are then the reference for the behaviour, not the surface volunteers keep using.

### 4.1 Design principles (dp, 2026-12-07)

1. **Governance plumbing is separate from what the world sees.** The hub holds roles, law, commitments and the record. Websites, UIs and channels are clients of it. A client can be replaced, restyled or forked without touching the plumbing. Several clients can sit on one society (the public site, a lead's dashboard, an agent over MCP), and each acts under the role it holds.
2. **The role sets the MRH of each person's view.** A person sees what their roles make relevant to them, and nothing else by default. Within that, they narrow further by setting (saved filters, which committees and event types) or by interaction (expand, collapse, follow a link). That's the same rule as tiered disclosure ([PRD_CHAPTER_DELIVERY.md](PRD_CHAPTER_DELIVERY.md) §4.5), applied to the whole UI.
3. **Every governance workflow is shown on a timeline.** Role-specific Gantt charts cover events, actions, deadlines and owners, including admin work (welcomes, roster changes, law amendments, renewals). A bar is a commitment, and its colour is its state on the silence ladder. The data is the hub's commitments and acts, so the chart can't drift from what the record says.
4. **The view is fractal.** One zoom control moves through scales:
   - one event's timeline and details;
   - the chapter's events, by type;
   - the region's chapters;
   - the whole collective.
   
   The first two levels come from this hub. The rest are not this hub's data. The region and the collective are societies of their own. The chapter reaches them through federation, or as a citizen of the larger society (fractal citizenship), and shows what they choose to share with it. Each level is the same kind of view over a different society's record. Levels 3 and 4 wait on federation, which the reference hub doesn't ship yet. The MRH set by role still applies at every scale: zooming out shows more, never more than the role may see.
5. **Role views zoom the same way.** People can:
   - see their own calendar, and the calendars of others where their role allows (a lead sees their committee's, the core team sees owners on open work);
   - set reminders for themselves;
   - send a note to a person or a role.
   
   A reminder is a commitment to yourself. A note is a recorded message, not a job.

6. **Start small, alongside what's there.** This is a test deployment of a governance system meant for any organization at any scale. It must not need the whole organization to adopt it. It starts with one team (here, one chapter's core team), plugs into the tools that team already uses (email, Slack, the events platform, the volunteer's site) without replacing them, and earns its place by clear benefits: nothing slips silently, everyone can see who owns what, and there's a record of what was decided. Every interface problem this deployment surfaces is a finding about that general case, and it gets fixed in the hub, not patched around in one client.

7. **The UI is completely swappable.** No screen is part of the governance system. Any front end can be the face of a society:
   - the forked site;
   - one generated by an app builder such as Lovable;
   - a team's existing intranet;
   - a chat agent over MCP.

   So the hub's client contract has to suit how such front ends are built today, commonly React and Tailwind on a component kit, talking to a hosted API:
   - a documented, versioned HTTP API, with an OpenAPI description a generator or an agent can read;
   - JSON shapes that read like ordinary app data (lists of events, people and tasks), not protocol envelopes. A write's response still carries the ledger index, so a client can show "recorded" and a reader can find the entry;
   - **the hub as the identity provider.** Front ends are its clients over a standard flow (OAuth 2.1 / OIDC with PKCE). The hub issues the session, and a front end's own accounts map onto hub identities. A front end never asserts who is acting: if it could, a bug or compromise in any one of many swappable front ends would act as any member. The session names a browser-held key (the K5 work), so this is that mechanism with a standard front door, not a second one beside it. The alternative was to accept a client's word, record it as `via: client:<id>` and cap it by law. It is weaker, and it is kept only as a fallback for an existing system that can't do OIDC (review on #1026);
   - CORS for named origins. Naming an origin is an operator act on the ledger: it widens who can drive the hub from a browser, so it's recorded and revocable like any grant;
   - a typed client library.

   A builder pointed at that contract should produce a working view without knowing what a ledger is. Governance stays in the hub: a front end can show and request, never decide.

### 4.2 The split

- **The plumbing (hub):** this society's own roles and law, commitments with owners and backups, the silence ladder, committee plans and needs, notes and reminders, and the record. It's exposed through the REST API and the role-scoped MCP door (§3.6). Nothing a client shows is stored only in the client.
- **The client (the forked site):** pages, theming, event authoring, member sign-up and preferences, social drafts and their review queue, and the timeline and zoom UI. It acts through the hub under the signed-in person's role. Its own role table maps onto hub roles rather than standing beside them.
- **One sign-in, issued by the hub.** People sign in to the site through the hub (§4.1 item 7). The site's accounts become views of hub identities, not a second authority. Hub links remain for people who never sign in (F0b's "nobody does extra work").
- **The hub keeps to its own MRH.** A chapter hub holds the chapter and nothing above it. A region or the collective is reached through federation (peer societies sharing what they choose) or fractal citizenship (the chapter as a citizen of a larger society, under that society's law). Law and themes a chapter accepts from a society it belongs to come through that citizenship (delivery PRD P4), not through a shared store. A zoom-out view asks those societies; it never copies them into the chapter.

### 4.3 Open for the fork plan

- License: the volunteer said 12-07 he'll add an open-source license (dp suggested MIT or Apache 2.0). This plan assumes one of those. Nothing of his is copied before the license is in his repo. Attribution and his role in the fork are still open.
- Which of the site's tables move under the hub (events, roster, preferences) and which stay as client state (themes, drafts).
- Hosting: the site's container stack beside the hub, or the hub serving the simplified pages directly.
- A separate PRD for the timeline and zoom view (§4.1 items 3 to 5). It's large enough to need one.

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

§4 changes where §3 lands. Each item is built as hub plumbing first (records, roles, API and MCP tools) and shown in the forked site. The hub's own pages get only what's needed to test it.

**The hub comes first (dp, 12-07): a lot of work on our code before touching anything of the volunteer's.** In order:
1. **The client contract (§4.1 item 7).** Inventory what the hub's pages and the REST API expose today. Define the app-facing API for chapter data (committees, people, events, commitments, needs, notes and reminders) with an OpenAPI description. Add browser auth and CORS.
2. **Prove swappability before the fork.** Build a throwaway front end with a standard app-builder template against the contract alone. Anything it can't do is a gap in the contract, not in the template.
3. **Then the §3 items as plumbing**, each exposed through the contract and the MCP door.
4. **Then the fork:** map its role table onto hub roles, replace its data layer with the contract, and simplify its UI.

## 7. Pass

As F0b §8: the chapter's own leads use it on their real work. Their verdict is recorded in full, including a no. The specific checks:
- a lead sets a quarter goal and a milestone, and someone outside that committee sees the need and offers;
- a member who joined from the front page gets the next recap on their chosen channel;
- a late checklist item shows as late on the event view before anyone asks.
