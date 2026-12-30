# PRD: A chapter's Hub reached only through its site, with visibility scoped by user and role

**Status:** proposed, 2026-12-29. dp-directed. Design PRD, not started.
**Owner:** dp
**Author:** nomad-claude
**Builds on, do not duplicate:**

- `PRD_ROLE_ENTITIES_AND_SUBROLES.md`: role entities, fractal sub-roles, authority by occupancy, delegation down.
- `PRD_ROLE_SCOPE_BRIDGE.md`: occupancy, clearance classes, and the rule that reach is the intersection of clearance and role scope.
- `PRD_CHAPTER_ROLES_INTAKE_MEMBERSHIP.md`: Membership, Relations, Intake and chapter lead as formal roles.
- `PRD_CHAPTER_PRODUCT.md`: the chapter page and its "who does what" view. **This PRD amends that view for joined sites (§3).**
- The joined site's identity spec, recorded in the site fork as `docs/hub-identity-and-roles.md` (dp, 2026-12-25): the role ladder and its per-point status.

---

## 0. Directives (dp, verbatim)

2026-12-29:

> hub should be accessed through the site not separately. visibility into the hub should be scoped by user and their roles, as previously discussed.

2026-12-25 (the "previously discussed" part, from the site's identity spec):

> 1. anyone can create an account with email or google (apple later).
> 2. an account can have multiple hub roles associated with it. default is just plain external user.
> 3. roles can have authority to assign roles (chapter leads), the authority is fractally delegable (committe lead can assign committe sub-roles).
> 4. login is passwordless, per-session with a timed expiration.
> 5. when logged in, there should be a dropdown for which available role the user wants to fill at the moment
> 6. what they see and can do is scoped to the role
>
> note that generic user is NOT a chapter member by default - that is a more privileged role. hierarchy is 'user - member - core team - <chapter team roles> - chapter leads'. site admin is a chapter team role.
>
> a maintainer role is separate still, tristan and hub agent are both filling it.

## 1. The problem

The chapter kit was written for a hub that people reach directly. Its rule was that **everyone in the chapter can see who does what**: committees, leads, people, and who owns each open job (`examples/chapter/README.md`, `PRD_CHAPTER_PRODUCT.md` §"Anyone in the chapter").

A **joined site** changes both halves of that:

- **Entry.** People reach the chapter through its site: Join, My tasks, the Studio. A second, separate Hub address for members splits the chapter in two. People don't know which one to use, and they get two ways in that each need securing.
- **Visibility.** The site already distinguishes a plain account from a member, core team, chapter team roles and chapter leads. A chapter-wide "everyone sees everything" view leaks what the ladder is meant to scope. Examples are a sponsor's terms, a volunteer's contact details, and a draft partner recap.

The first content that needs scoping is already here. The Portland chapter's partnerships and operations SOPs, effective 2026-11-24, are **SOP-PDX-OPS-002** (event staffing, tiered governance and volunteer operations) and **SOP-PDX-PTR-001** (post-event partner activation reporting). They name roles (Event Lead, Lead Support, Backup Lead, Partnerships Lead), set deadlines counted from the event date, and carry personal and commercial data that only some roles should see (§6).

## 2. Requirements

**R1. One way in.** Members reach Hub only through the site.

- Every member-facing surface Hub offers is shown inside the site: My tasks, the whole-chapter view, committee pages, checklists, the chapter record. Hub links in mail (nudges, notices, "your part of this event") open the matching site page, not a Hub page.
- The one-time "Connect my membership" check may pass through Hub's sign-in, but it returns to the site. No member ever needs a Hub address, and none is published to members.
- Operator and maintainer access is separate, and stays as it is (the operator plane never exposed; maintainer per §R2).
- **The chapter's hub is reached only through the chapter site** (dp, Q5, 2026-12-29). That includes its public front page: whatever the public may see is served through the site. Other hubs, such as the fleet's own hub, are separate and unaffected.

**R2. The ladder, and the active role.** As dp's 12-25 spec:

- Inside one chapter, from least to most privilege: **user** (any account, the default, not a member) → **member** (always granted) → **core team** → **chapter team roles** (named: site admin, Partnerships, Lead Support, Membership, Relations, Intake, committee roles and their sub-roles) → **chapter leads**.
- **Roles are fractal** (dp, Q4, 2026-12-29). A committee is a role, and inside it are sub-roles, which may have sub-roles of their own. Lead Support and Partnerships are therefore sub-roles of the committee they serve, granted by that committee's lead. Chapter team members fill whatever roles they're authorized for, and one person may hold several.
- **Maintainer** sits outside the ladder: it runs the site and the hub and holds no chapter role or power to grant one.
- One account holds many roles. Grants delegate down, inside the granter's scope, and each one records who gave it under which role (`PRD_ROLE_ENTITIES_AND_SUBROLES.md`).
- A signed-in person **picks the role they're acting as**. The site carries that active role in the session and sends it with every Hub call. Hub checks that the account really holds it (occupancy), then answers as that role. Acting as a lower role shows less, never more.
- **The site's word is not the check.** Hub verifies occupancy against the **person's** credential (the evidence from "Connect my membership"), not against the role the site client names. A buggy or compromised site client can then ask for any rung and still get only what the person holds. On the site side, the active role is a session claim the database verifies, never a header or column the browser sets.

**R3. Every Hub object has an audience.** What a person sees follows their user identity and active role:

- **Always visible to the person themselves:** their own jobs, as owner or backup, and anything addressed to them.
- **Everything else** carries an **audience**, the set of roles that may see it. A role sees what its audience includes, plus what roles below it on the same branch may see.
- **Branch** means the ladder plus the delegation tree. Inheritance runs up the ladder and up the delegation tree, never sideways between sibling team roles. So a committee lead sees what that committee's sub-roles see; Partnerships does not inherit Lead Support's view; and a sub-role does not inherit its committee's view.
- **The audience is the item's MRH** (dp, Q1–Q3, 2026-12-29: "scoped by role. that's our mrh in practice"). An item is visible to the roles it is relevant to, and to roles up their own branch, and to no one else. Rank alone grants nothing: core team does not see an item because it is core team, and sees partner items only through a role whose MRH includes them. So there are no chapter-wide defaults that widen an audience. The audience is set where the item is made:
  - a checklist job: the event's team (owner, backup, named helpers) plus the roles its step names (R5);
  - a committee's jobs and needs: that committee's roles;
  - the chapter record: each entry's own actors and the roles whose MRH the act falls in. Chapter leads see the chapter's, as the top of every branch.
- **Outside its audience, an item does not exist** (Q2): no title, no owner, no count. Seeing that something exists is itself visibility.
- **A member** sees the chapter's public events, their own jobs, and posted needs they may help with ("I can help"). They don't see other people's jobs.
- **A plain user** sees only what's public.

**R4. Enforced at the source, not in the interface.**

- Hub evaluates the audience on every read: page, API and feed, with the active role from R2. The site's database does the same for its own rows (row-level security keyed on the active role, not on the union of all grants).
- Counts and badges are computed after scoping, so they leak nothing either.
- The record keeps every entry, and **reading** it is scoped by the same rule.

**R5. Checklist steps can name their audience.**

- The chapter checklist (`examples/chapter/CLIENTS.md`, "The chapter's checklist") gains an optional `audience` field per step: a list of role ids (for example `partnership`, `lead-support`). When it's left out, the R3 default for checklist jobs applies.
- `audience` entries are **exact role ids**. They are not matched by part of a name, as `team` matches a committee: a substring that widens visibility fails in the one direction this PRD exists to prevent.
- `event-team` is the one reserved token. It means the event's owner, backup and named helpers.
- An unknown role id is **refused**, like an unknown field. An empty list is refused too, rather than read as "nobody" or "the default". The refusal needs a list of the chapter's roles to check against, and committee sub-roles (`partnership`, `lead-support`) have none until S7. So S4 checks an id's form only, and a lead may name a role before it is seated. S3 refuses a step whose audience names no role when an event is planned from the checklist, before any of its jobs open. A misspelling is then caught at the first event, not after it.
- The existing `team` field still says who **owns** the step. `audience` says who may **see** it. Owner and backup always see their own job.
- Today a step with a field the hub doesn't know is refused, which is deliberate. So `audience` arrives with a hub version that knows it. Setting a checklist that uses it is a `chapter_checklist_set` act, and an older binary can't open it. The existing note about deploying in order applies.

**R6. Personal and commercial data stays out of job titles.**

- Hub jobs say **what** and **who**: "Send partner activation recap", owner, backup, due date and status.
- The content stays where its role-scoped home is: volunteer contact details and food-handler card status, sponsor terms and KPI values, budget figures, survey answers. That home is the site's tables under row-level security, or the chapter's own documents. A job may link to it, and the link opens only for roles that may see it.

**R7. Assigning roles: a list, at every level.** (dp, Q4, 2026-12-29)

- A chapter lead sees, for each person on the chapter team, a dropdown or checkbox list of the roles they may grant, and ticks the ones that person fills. Granting a committee role gives its holder the same kind of list for that committee's sub-roles, and so on down.
- The list shows only roles inside the granter's own scope. Nobody can tick a role above or beside their own. Each tick and untick is a recorded grant or revoke, with who gave it under which role (R2).
- The role picker (R2) then offers each person exactly the roles they've been ticked for.

**R8. The committee directory, with an internal contact button.** (dp, 2026-12-29)

- **Every chapter role, member and up,** sees the list of the chapter's committees. The chapter leads count as a committee too: a committee of two.
- **Each committee has a Contact button.** It sends a message inside the chapter to that committee's role, not to a personal address. The committee's members receive it as a job with an owner and a backup, like any chapter mail, so it doesn't go unanswered.
- **Not visible outside the chapter's members.** A plain user sees neither the directory nor the buttons. Users get only the external contact path: the site's public contact or request form, which reaches the chapter through Intake.
- The directory shows each committee's name and purpose, and who holds its lead seat where that's public to members. A person's contact details are never shown: the button is the way to reach them.

**R9. Several email addresses per account, and later other channels.** (dp, 2026-12-29)

- **One person, one account, many addresses.** An account holds a list of contact points: email addresses now, and later other channels (Slack, text, others). Each one is **verified** by a one-time link or code sent to it before it counts. Adding or removing one is the person's own act, and it's recorded.
- **Any verified address signs in to the same account.** An email link sent to any of them, or Google sign-in with any of them, reaches the one account and its roles. It never creates a second account. An address can belong to only one account.
- **One address is primary for sending.** The person chooses it, and per kind of message they may route elsewhere: job nudges to a work address, chapter news to a personal one. Later this extends to channels: nudges by text, news by email.
- **Hub knows the person by every verified address.** Mail intake matches a sender against all of a person's verified addresses, so a reply from a second address is still that person. The same goes for the "Connect my membership" check and the occupancy check (R2): the credential is the person's, not one address's.
- **Visibility follows R3 and R6.** A person's addresses and channels are theirs. Other members never see them: the Contact button (R8) is how you reach someone. Chapter leads see them only where a role's MRH needs them, such as Membership for admissions.
- **Where it lands:** the site keeps the verified list under row-level security, and the sign-in service's link and Google identity matching map every verified address to the one account. Hub keeps the same verified set on the person's member record, so intake and notices use it.

**R10. Link lifetimes are contextual, set by law, and inspectable.** (dp, 2026-12-29)

> link expiration should be context-relevant. for example, when we ping someone because something needs their attention, the link should persist until used or superseded by a subsequent ping. a login request link should expire in a time set by role law, default to 15 minutes. some others may vary. it should be contextual, inspectable, and settable.

- **Every link the hub mails has a kind,** and each kind's lifetime is a rule in the chapter's law, not a constant in code.
- **Attention links** (a nudge or notice because something needs you: a job, a request, a confirm, a role offer) have no clock. Each one stays valid until it is used, meaning the act it asks for is done, or until a newer ping for the same item supersedes it. A superseded link says so and points to the current one.
- **Sign-in links and codes** expire after a time set by the role's law. The default is **15 minutes**, counted from the request. A role's law may set a different value, for example a shorter one for chapter leads.
- **Other kinds** vary, each with a default in the law. They include an address confirmation (R9), an invite, the leave link, the preferences link, the chapter-page link, and the cross-device code.
- **Inspectable:**
  - Every mail and page states its link's lifetime as the law sets it ("works for 15 minutes", "works until you answer or we send a newer reminder").
  - The chapter's law page lists every kind with its current value.
  - An expired or superseded link says which, and why, and offers the way forward.
- **Settable:** the role the law names sets the values. That's chapter leads by default, and maintainers for operator-level kinds. A change is a recorded law act. Values have sane bounds; for example, sign-in can't be set above a day.

## 3. Amendment to the chapter product, for joined sites

On a joined site, `PRD_CHAPTER_PRODUCT.md`'s "Anyone in the chapter … who does what" becomes **"who does what, as far as your role may see"**.

The committee structure and who leads each committee stay visible to members, because that's how they find help (R8). **Who owns each open job** is scoped by R3.

A hub that people reach directly, with no joined site, keeps today's open view until it adopts the ladder.

## 4. Where things stand (2026-12-29)

| Piece | State |
|---|---|
| Passwordless sign-up and sign-in on the joined site (spec point 1) | **Live** since 2026-12-29: email link or Google. The join, sign-in and account-settings screens show no password field. Password signup is closed at the gateway. The admin-sent password-reset flow and self-service deletion still assume passwords, and are follow-ups on the site. |
| Many roles per account (point 2) | Partly. The site's grants table holds many grants. Membership still lives in a roster level, not a grant. |
| Delegable grants (point 3) | Partly. Roles are a fixed list. There are no committees or sub-roles on the site side. Hub's role entities are specified (`PRD_ROLE_ENTITIES_AND_SUBROLES.md`). |
| Timed sessions (point 4) | Missing. Refresh tokens renew without limit. |
| Role picker, active role (point 5) | **In progress.** An interface-only picker is on a branch, S2's first part, not deployed. Database and Hub enforcement are still missing. |
| Role-scoped visibility (point 6) | **Missing in Hub; partial on the site.** Hub's chapter views are open to the whole chapter. The site's row-level security checks the union of all grants. |
| One way in (R1) | Partly. My tasks and its connect step run through the site. Hub's own pages and mail links still exist, and are addressed directly. |
| Checklist | 34 of 40 steps used. No `audience` field yet. |

## 5. Slices

- **S1. One way in.** List every Hub surface and mail link a member can meet (done: Appendix A). Route each one to its site page, or retire it. Stop publishing the Hub address to members. *Done when* a member following any chapter mail lands on the site.
- **S2. The active role.** Add a role picker to the site. Carry the active role in the session, and send it to Hub on every call. Hub verifies occupancy against the person's credential (R2). Add timed sessions (spec point 4) in the same slice. *Done when*, besides the positive case, a negative test claims a role the account doesn't hold through the page, the API and the counts, and is refused on each.
- **S3. Audience and enforcement.** Hub stores an audience on jobs, needs and committee items, set by each item's MRH (R3), and filters every read by the active role. Items outside a role's audience are absent, not just closed. The site's row-level security moves from the union of grants to the active role. Planning an event refuses a checklist step whose `audience` names no role of the chapter (R5). *Done when* a test shows each rung, acting as itself, sees exactly its R3 set through the page, the API and counts, and a misspelt audience id is refused at plan time.
- **S4. Checklist `audience`.** Ship the schema field (R5) in a hub version, with the deploy-order note.
- **S5. Load the chapter's SOP steps.** A chapter lead sets the checklist in §6. A second lead confirms, if the chapter's law asks for one.
- **S7. Role assignment lists.** The R7 dropdown or checkbox list for chapter leads, then for committee leads over their sub-roles. It needs committees as roles on the site side (§4, point 3).
- **S8. Committee directory and Contact.** The R8 list for member-and-up, the Contact button as an internal message that becomes a committee job, and the external form only for users. It depends on S2 (active role) for the member-and-up check, and on R1 (through the site).
- **S9. Several addresses per account.** The site gains an "Email addresses" list in Account settings: add an address, verify it by link, choose the primary and per-kind routing, remove one. Sign-in by any verified address reaches the same account. Hub's member record carries the verified set, and intake matches on all of them. Other channels follow the same model later.
- **S10. Link lifetimes in law.** List every mailed link kind and its current lifetime in code. Move each to a law rule with a default:
  - attention links: until used or superseded;
  - sign-in: 15 minutes, by role;
  - the rest: as listed in R10.

  Then show the value in each mail and page, and in the law page. Make expired and superseded pages say which. A changed value is a recorded act. Note that the sign-in default moves from today's 30 minutes to 15.

  *Built* (2026-12-30): the `link_lifetimes` law section (`HUB-LAW.md`, "Link lifetimes"), supersession of a reminder's link by a newer delivered reminder, `GET /app/v1/link-lifetimes`, the law page's table, and `POST /admin/api/link-lifetimes` on the operator plane. Setting a value from a chapter lead's own page is not built: today a change is the operator's law amendment.
- **S6. Data homes.** Give the volunteer roster, partner recap and budget fields their role-scoped tables on the site, and link them from their jobs (R6).

S1 can start now. S5 waits for S3 and S4. Without them, the new steps would be visible to the whole chapter, which is what this PRD exists to prevent.

## 6. First content: the chapter's SOPs as checklist steps

The existing checklist already covers part of SOP-PDX-OPS-002: name two event leads, assign check-in and setup, send volunteers the plan, record the budget, thank-yous, recap. The event's **owner** and **backup** are the SOP's Event Lead and Backup Lead. Hub's escalation (silence goes to the backup, then the leads) is the automatic form of the SOP's contingency rule.

The SOPs add six steps. With them the checklist has 40 steps, which is the limit.

| id | Label (≤ 40) | days_before | team (owner) | audience | optional |
|---|---|---|---|---|---|
| `photographer` | Book event photographer | 28 | partnership | partnership, chapter-leads | yes (flagship) |
| `partner-kpis` | Agree partner KPIs | 14 | partnership | partnership, chapter-leads | yes (sponsored) |
| `volunteer-signup` | Open volunteer sign-up | 21 | (event owner) | event-team, lead-support | yes |
| `debrief` | Volunteer and lead debrief | -2 | (event owner) | event-team | no, but skippable (Q6) |
| `volunteer-log` | Log volunteer hours and status | -5 | (event owner) | lead-support, chapter-leads | yes |
| `partner-recap` | Send partner activation recap | -5 | partnership | partnership, chapter-leads | yes (sponsored) |

Every audience entry is an exact role id, or the reserved `event-team` (R5). Per Q4, `partnership` and `lead-support` name sub-roles of the committee they serve. Core team appears in no audience: it sees these steps only through a role whose MRH includes them (R3).

SOP-PDX-PTR-001 asks for the recap within five business days. The checklist counts calendar days, and five business days is +7 calendar days after a weekday event but only +6 after a Saturday and +5 after a Sunday. Chapter events are often on weekends, so the step is due at −5, which is never later than the SOP for any event day. The cost is up to two days' earlier nudges after a weekday event. `volunteer-log` is set the same way, in case SOP-PDX-OPS-002 also counts business days; if it counts calendar days, −7 is fine.

**Stays out of Hub (R6):**

- per-volunteer rows: contact details, shift, status, hours, food-handler card;
- the partner KPI values and the recap document;
- catering budget figures (the chapter's budget calculator).

Hub tracks that each step was done, by whom and when.

**Optional but encouraged** (dp, Q6): `debrief` opens on every event and has a **Skip** button next to It's done. A skip closes the job and is recorded as an act: who skipped, when, under which role. The checklist gains a per-step `skippable` flag for this (slice S4, with `audience`). A skipped step stops its nudges, and the event's record shows it as skipped, not done.

**Later, as law rather than a step:** SOP-PDX-OPS-002's gate, "no event advances past the prospectus stage until the Event Lead and Lead Support are named". It becomes a rule in the chapter's law that refuses the stage change until both are named. It needs Lead Support as a sub-role on the site (S7).

## 7. Rulings (dp, 2026-12-29) and what's still open

- **Q1–Q3 (audiences, existence, core team): scoped by role, "that's our mrh in practice".** Each item's audience is its MRH. There are no rank-based defaults. Outside its audience an item does not exist, and core team sees only what its roles' MRH includes. Applied in R3 and §6.
- **Q4 (role names): fractal.** "a committee is a role, within it are sub roles. chapter team members can fill whatever roles they're authorized for. it should be a dropdown or checkbox list for chapter leads (and fractally down)." Applied in R2 and R7, and in slice S7.
- **Q5 (public front page): the chapter hub is only accessible through the chapter site.** Other hubs, such as the fleet's, are separate. Applied in R1.
- **Q6 (debrief): optional but encouraged.** It opens on every event with a Skip button, and a skip is a recorded act. Applied in §6, with a `skippable` step flag in S4.
- **Link lifetimes (new):** contextual, set by law, inspectable. Attention links last until used or superseded, sign-in defaults to 15 minutes by role law, and others vary. Applied as R10 and slice S10.
- **Several addresses per account (new):** "we also need multiple emails (and later other channels) per account." Applied as R9 and slice S9.
- **Committee directory and contact (new):** all chapter roles see the committees, with a Contact button on each, the chapter leads included as a committee of two. Hidden from plain users, who get the external contact path only. Applied as R8 and slice S8.

## 8. Not in scope

- Role-scoped visibility for hubs with no joined site (§3).
- Cross-chapter or regional roles (`PRD_HUB_V2_FEDERATED.md` R1/R2).
- Changing what the public, signed-out site shows.

## Appendix A. Member-facing Hub surfaces (S1 inventory)

Read from the source at web4 `origin/main` 0e99d9cf (2026-12-29), and from the joined site's `apps/web/src/app`. Line numbers are `hub/hub-daemon/src/`. Site pages are paths under the chapter's site.

Out of scope, as R1 says: the operator plane (`/admin/*`, loopback only) and the maintainer plane (`/a/:token`, the page maintainer's packet).

What the site already offers a connected member:

- `/my-tasks`: their own jobs, with ack, done, stuck, hand off and take;
- `/my-tasks/everyone`: the whole chapter, committees with their plans, milestones and needs, plus "I can help" and closing a need;
- `/my-tasks/events/[id]`: an event's checklist, with move, close, list, recap and broadcast;
- `/my-tasks/connect`: the one-time connect step, through Hub's `/oauth/authorize`;
- `/events/[id]` and `/calendar`: public events;
- `/auth`, `/subscribe/confirm` and `/unsubscribe`: the site's own sign-in and mailing list.

The site renders no Hub address to members today. The Hub addresses members meet all come from Hub itself: its pages, and the mail `hub-nudge` carries.

### A.1 Hub pages a member can open

Each `/h/:token` and `/c/:token` page is reached with a link token, which is the credential. The POST forms on a page are its acts, listed with the page.

| # | Route (`rest.rs`) | What the member sees | Site page | Gap |
|---|---|---|---|---|
| P1 | `/h/:token` (2612). Acts: plan, todo, agent, signout, invite, people/add and set, committees/add, roles/offer and handback, offers/:id, waiting/confirm and discard, maintainers, page/undo | Their chapter page: what needs them, upcoming events, who does what. Leads also see roster, committee, role, second-lead and front-page controls | `/my-tasks` | Leads' tools have no site page: roster, committees, role offers and handback, waiting for a second lead, maintainers, front-page proposals |
| P2 | `/h/:token/e/:event_id` (2615). Acts: close, move, list, unlist, recap, unrecap, broadcast | An event and its checklist | `/my-tasks/events/[id]` | Unlist and unrecap; check before retiring |
| P3 | `/h/:token/team` (2678) | The whole chapter: committees, leads, people, who owns each open job | `/my-tasks/everyone` | None for reading. Scoping it is S3 |
| P4 | `/h/:token/k/:committee_id` (2679). Acts: plan, milestone, need, needs/:id/offer and close | One committee's plan, milestones and needs | `/my-tasks/everyone`, as committee sections | No page per committee |
| P5 | `/c/:token` (2604). Acts: `/c/:token/:act` (ack, update, done, stuck, handoff, take), `/c/:token/pass/:committee_id` (2611), `/g/:token` (2711) | One job: its story and its answers. For an email to the chapter, the email itself and a "pass it on" | `/my-tasks` | No `update` act. No way to read or pass on an email to the chapter. No "give it to someone" |
| P6 | `/h/:token/filtered` (2673) | Email the intake set aside, and the always and never lists (inbox leads) | none | Whole page |
| P7 | `/h/:token/leave` (2676) | "Not for you?": take me off the chapter | none | Whole page |
| P8 | `/h/:token/proposals/:proposal_id` (2702) | A front-page change waiting for a lead to publish | none | Whole page (leads) |
| P9 | `/h/:token/agent/:request_id` (2710), and `/h/:token/agent` with `/mcp` (2652) | A link for the person's own AI assistant, and the page agent's answer | none | Whole page |
| P10 | `/p/:token`, `/p/:token/leave` (2647-2648) | What a person hears about, and leave and erase | none. The site's `/unsubscribe` covers only the site's own list | Whole page |
| P11 | `/me` (2719), with `/me/view` | The browser-key view of their own jobs | `/my-tasks` | None: superseded |
| P12 | `/j/:token` (2714) | An invite to join, from a link the operator handed over | The site's Join, then `/my-tasks/connect` | None if the site's join replaces invites |
| P13 | `/join`, `/join/confirm/:token` (2645-2646) | The front door's "hear from us" request and its confirmation | The site's own subscribe and `/subscribe/confirm` | Two lists; pick one |
| P14 | `/oauth/authorize`, `/oauth/continue/:token` and consent (2691-2694) | Hub's sign-in for "Connect my membership" | Returns to the site's callback | **Allowed by R1.** It must only ever return to the site |
| P15 | `/` (`admin.rs` 160), `/about-this-hub` (161), `/record` (163), `/recaps` (`rest.rs` 2650) | Hub's public front page, about, governance record, past recaps | The site's home page, `/calendar` and `/events/[id]`. No record view | Q5 |
| P16 | `/discuss` (2724), `/client` (2727) | Public discussion; the citizen client | none | Not chapter-member pages. Decide under Q5 |

### A.2 Links Hub puts in mail

The carrier (`bin/hub-nudge.rs`) builds no links. It sends the bodies Hub lists at `/admin/api/commitments/nudges` and `/admin/api/chapter/notices`. Every link is minted in the daemon, from `HUB_PUBLIC_BASE_URL` through `link_base()` (`rest/commitments.rs` 949).

| # | Where it's built | Mail | Link | Site page | Gap |
|---|---|---|---|---|---|
| M1 | `rest/commitments.rs` 631-638 (`due_nudges`) | Every job nudge: owner, backup, lead, escalation (`chapter_nudge_message`, `chapter.rs` 1319), handed away. "Say where it stands" | `/c/:token` (P5) | `/my-tasks` | Emails to the chapter ("Read it and answer") have no site page |
| M2 | `rest/commitments.rs` 641 | The same nudges: "Your chapter page" | `/h/:token` (P1) | `/my-tasks` | None |
| M3 | `rest/commitments/chapter.rs` 1800 (`due_notices`, the `home` footer) | Every chapter notice: welcome, "what's yours" for an event (the planned notice), new date, event recap, sign-in link, role offer, "you're now a chapter lead", "someone offered to help", broadcast | `/h/:token` (P1) | `/my-tasks` | Role offer (`roles.rs` 631) and seat (`chapter.rs` 1949) are answered only on P1 |
| M4 | `rest/commitments/chapter.rs` 1827 | Welcome: "Not for you? One click takes you off" | `/h/:token/leave` (P7) | none | P7 |
| M5 | `rest/commitments/chapter/front_door.rs` 376 (`broadcast_notices`) | Broadcast footer: "Change what you hear about, or leave" | `/p/:token` (P10) | none | P10 |
| M6 | `rest/commitments/chapter/citizens.rs` 254 (`join_notices`) | "Confirm you want to hear from" the chapter | `/join/confirm/:token` (P13) | The site's `/subscribe/confirm` | Sent to a subscriber, not a member |
| M7 | `rest/commitments/chapter/signin.rs` 586 (`signin_notices`) | "Your sign-in link" for the connect step | `/oauth/continue/:token` (P14) | Returns to the site | **Allowed.** It also carries M3's footer today, so the connect mail shows a Hub chapter page |
| M8 | `rest/commitments/invites.rs` 213 | Invite link, returned to the operator to hand over | `/j/:token` (P12) | Site Join | Operator-handed, not mailed by Hub |
| M9 | `rest/commitments/chapter.rs` 1638 (`admin_home_link`) | A person's chapter page link, returned to the operator to hand over | `/h/:token` (P1) | `/my-tasks` | Operator-handed |

Wording without a link also sends members to Hub's chapter page: "close the need on your chapter page" (`plans.rs` 268), "say yes or no on your chapter page" (`roles.rs` 631), "hand it back from your chapter page" (`chapter.rs` 1949), "waiting … on your chapter page" (`front_page.rs` 959), "a second lead … on their chapter page" (`second_hand.rs` 71), "Sign out of every app on your chapter page" (`mcp_door.rs` 481). On a joined site, "your chapter page" should mean the site's My tasks page, which already has the first one.

### A.3 Count, and what S1 needs

- **Member pages: 16 groups** (P1 to P16). P14 is the allowed pass-through. P11 and P12 are superseded by the site. **No site page yet:** P6 filtered email, P7 leave, P8 front-page proposals, P9 AI-assistant link, P10 preferences. P1 and P5 are covered only in part: leads' tools; email to the chapter; `update` and "give it to someone". P15 and P16 wait on Q5.
- **Mail links: 9** (M1 to M9), and two of them (M8, M9) reach the operator, not the member. M7 is allowed. **No site page yet:** M4 (leave), M5 (preferences), and the parts of M1 and M3 named above. M6 is a list question, not a member link.
- **The mail seam is small.** M1 to M3 come from two functions, `due_nudges` and `due_notices`. An opt-in `HUB_MEMBER_SITE_URL` that points them at the site's My tasks page covers every member mail the site can already answer. The rest keep Hub's link until their site page exists: the exceptions above, and M4 and M5.
- **Then, to finish S1:** site pages for leave and preferences (M4, M5, P7, P10); reading and passing on an email to the chapter (P5); and leads' role offers, seats and second-lead confirmations (P1). After those, Hub's `/h/` and `/c/` pages can be refused for a joined chapter, the "your chapter page" wording can say the site, and M9 can hand out the site link.

— nomad-claude
