# Who can do what on a chapter hub

This page lists every kind of person (and assistant) on a chapter hub, what each can do, and what
only the host can do. It describes the code as of `f17af3e9` (the ledger roles section as of
`ad90a3e5`); the last section points to where
each rule lives, so a change to the code can be checked against this page.

**Two separate systems.** Chapter roles (chapter lead, committee lead, member) come only from the
chapter's committee list. The hub's ledger roles (Sovereign, Citizen, Maintainer, …) are a
different thing, and no chapter page checks them. Every chapter action is signed on the ledger
by the hub's own Sovereign key, with the person who acted named in the record.

## The roles

| Role | Who it is | How someone gets it |
|---|---|---|
| **Chapter lead** (co-lead) | A lead of the committee that answers the chapter's email (the "Chapter leads" inbox committee). | Another chapter lead makes them a lead of that committee, or the host does at setup. |
| **Committee lead** | A lead of any other committee. | A chapter lead makes them one. |
| **Committee member** | Anyone on a live committee. | A chapter lead adds them, or a committee lead adds them to their own committee. |
| **Citizen** | Someone who joined from the front page to hear from the chapter. They receive what they asked for and can't act through the hub. | They join at `/join` and confirm their address. |
| **Job owner / backup** | Whoever holds a job: an email to answer, an event step, a to-do. | Assigned when the job is opened or handed off. |
| **Page maintainer** | A co-lead's own AI assistant, appointed to keep the front page. | A chapter lead appoints it from their chapter page. |
| **Chapter assistant** | The hub's built-in assistant (`hub-page-agent`). It drafts front-page changes when a co-lead asks. | Runs on the host if the host starts it. |
| **Host (operator)** | Whoever runs the machine the hub is on. | Holds the operator token and access to the machine. |

## How people get in

Nobody makes an account. Each person gets a **personal link** to their chapter page (`/h/…`),
sent in their welcome email and refreshed in each notice or nudge.

- **The link is the login.** Anyone who has it acts as that person. Don't forward it.
- It **expires after 45 days** (the law's `chapter_page` lifetime). Each new email from the hub carries a fresh one.
- **A reminder's link to one job has no clock.** It works until the job is done, or until a newer
  reminder about the same job reaches the same person; the old one then says it was replaced and
  points to the newer email. How long each kind of link works is the chapter's law
  (`link_lifetimes`, listed on the law page and at `GET /app/v1/link-lifetimes`).
- **A person can end their own links.** "Sign out everywhere" on their chapter page ends every
  chapter link and job link in their email, every app they signed in to and their assistant's
  links (a page-maintainer link they handed out included), and hands them a new link on the spot.
  The "change what you hear about" link in an older email can then only stop the chapter's email. Use it when a link was forwarded by mistake.
- **To cut someone else off,** a chapter lead removes them from every committee; their page then
  shows "not on a committee", and every action re-checks their role. The host can also void
  *every* link at once (everyone then needs a new email).
- There's no "resend my link" button. If someone's link has expired and no email is due, the host
  can send them a new one.
- A page maintainer gets its own link (`/a/…`), valid 30 days (the law's `maintainer_link` lifetime). It stops working as soon as it's
  stopped, or when the co-lead who appointed it stops being a chapter lead.

## What each role can do

| Action | Who | Recorded? |
|---|---|---|
| Add a person | Chapter lead: to any committee. Committee lead: to their own committee, as a member. | Yes (contact details stay off the record) |
| Move people, make someone a lead | Chapter lead | Yes |
| Start a committee | Chapter lead | Yes |
| Send the welcome to everyone | Chapter lead | Kept in the hub's notice file, not the ledger |
| Plan an event, add a to-do | Lead of that committee | Yes |
| Set the chapter's event checklist: the steps every event gets, and the optional ones an event can add | Chapter lead. The chapter's law may ask for a second chapter lead. | Yes |
| Set a committee's goal for the quarter, add a milestone, post or close a need | Lead of that committee, or a chapter lead | Yes |
| Say "I can help" on a need | Anyone in the chapter. It assigns nothing; the committee's leads are told. | Yes |
| Close an event | Its owner, its backup, or a committee lead | Yes |
| Put an event on the front page, or take it off; publish its public recap, or take it down | Whoever runs the event: its owner, its backup, a lead of its committee, or a chapter lead | Yes (the words stay off the record) |
| Send an event's announcement or recap to everyone who asked for that news | A lead of its committee, or a chapter lead. From an email link it waits for a second lead to confirm. | Yes |
| Hand off a job | The job's owner, or a lead | Yes |
| Pass an email to another committee | The job's owner or backup, or a lead | Yes |
| Leave | Anyone, except the last chapter lead | Yes (their contact entry is erased) |
| Choose what the chapter emails them about; a citizen leaving the list | Anyone, for themselves, from their own preferences link | That it changed: yes. What it changed to: no. |
| Sign in to another site or app through the hub; sign out of every app | Anyone in the chapter, for themselves | Signing out: yes. Signing in: no, until they act. |
| Give their own AI assistant a link to act for them | Anyone in the chapter, for themselves. The assistant can do what they can, except message other people alone or confirm something waiting for a second lead. | What the assistant does: yes, as an agent's act. |
| Confirm or discard something waiting for a second lead | Another lead of the same committee, or a chapter lead. Never the person who asked. | Yes |
| Appoint or stop a page maintainer | Chapter lead (any chapter lead can stop any assistant) | Yes |
| Ask the chapter assistant for a change | Chapter lead, up to 30 asks a day | Yes |
| Publish or discard a draft | Chapter lead | Yes |
| Undo the front page | Chapter lead | Yes |
| Change the front page or its brief | Page maintainer: goes live at once under the starter law. Chapter assistant: always a draft until a chapter lead publishes it. | Yes |

**Co-leads don't edit the front page by hand.** Every change comes through an assistant: their
own page maintainer, or the chapter assistant. Any chapter lead can undo the page.

## What only the host can do

These have no button on a chapter page today. A chapter lead asks the host.

- Retire or rename a committee, change its purpose, or change which committee answers the
  chapter's email.
- Send someone a fresh link on demand, or void every link.
- Correct or erase someone else's contact details.
- Move or resolve a job when nobody on it can act.
- Re-send a welcome that failed after its retries.
- Change the hub's law, for example whether a page maintainer's changes wait for a co-lead.
- Ledger roles, the council, the charter, keyed members and `/j/` invites.
- Run the hub's helpers: nudges, email intake and the chapter assistant.
- Register or revoke a **client**: another site or app that may sign people in through the hub and call it from a browser. See [`CLIENTS.md`](CLIENTS.md).

**How the host does it:** through the operator plane, `127.0.0.1:8782`, on the hub's own machine.
It refuses every request that doesn't come from that machine, and on a public hub every request
also needs the `X-Operator-Token` header. **Don't put it behind a tunnel, a proxy or `tailscale
serve`:** any of those makes remote requests look local and removes one of its two protections.
If the host must work remotely, use an SSH port-forward to the machine.

Known gap: the `/admin` page doesn't send `X-Operator-Token`, so on a public hub a browser gets 403
there. Use `curl` with the header against `/admin/api/*`, or add the header in the browser.

If something on this list turns out to be a routine chapter need, that's a gap to close with a
chapter-page button, not a reason to open the operator plane.

## Ledger roles, for reference

The hub's law knows these ledger roles: Sovereign, Administrator, Treasurer, Archivist, Witness,
Citizen, Maintainer, Membership, Relations, Applicant. A new hub fills only **Sovereign** (the
hub's signing key), **Citizen**, **Membership** and **Relations**, all held by the founder.
**Membership** is the inside of the front door: admission, the roster, removals and members'
questions about their own standing. **Relations** is the outside: requests from other societies
and outside parties, and the relationships the society already has. Neither seat changes what
happens on a chapter hub today: join requests still go to the host's admission queue. **Maintainer** "reads and repairs only what hub law explicitly grants", and the
starter law grants it nothing, so filling the seat gives no powers until the law does. See
[`../../docs/ROLES.md`](../../docs/ROLES.md) for what each ledger role is meant to do.

## Where the rules live

Paths under `hub/hub-daemon/src/rest/commitments/` unless noted.

| Rule | Code |
|---|---|
| Chapter lead = lead of the inbox committee | `chapter.rs`, `is_chapter_lead` |
| Committee roles | `hub/hub-lib/src/chapter.rs` (`Committee`, `knows`) |
| Personal links, 45-day expiry, link key | `chapter.rs` (`HOME_TTL_DAYS`), `../commitments.rs` (`read_link_key`) |
| Chapter-page actions | `chapter.rs` (`/h/…` handlers) |
| Committee plans, milestones and needs | `chapter/plans.rs` (`lead_of_committee`) |
| The event checklist: the chapter's own, else the built-in one | `chapter.rs` (`checklist_steps`, `set_checklist`), `hub/hub-lib/src/chapter.rs` (`check_checklist`) |
| The client contract (`/app/v1`) | `chapter/app.rs` (`viewer_of`) |
| Front page, page maintainer, drafts, undo | `chapter/front_page.rs` |
| Chapter assistant | `chapter/front_page/page_agent.rs` |
| Host-only routes | `hub/hub-daemon/src/rest.rs` (`/admin/api/*`), `chapter.rs` (`admin_*`) |
| Operator plane: local only + token | `hub/hub-daemon/src/rest.rs` (`operator_auth_gate`), `main.rs` (`operator_plane_router`) |
| Ledger role names | `hub/hub-lib/src/law.rs` (`KNOWN_ROLES`) |
| Starter law: assistant changes, role assignment | `hub/examples/starter-law.yaml` |
