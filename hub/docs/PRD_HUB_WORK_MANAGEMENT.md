# PRD: Work management in Hub (projects, tasks, approvals, files, forge), governed by roles

**Status:** draft, revision 3 (2026-12-19). Design only; nothing here is built. Revision 2 folds in HUB's REQUEST_CHANGES on W0 (PR #1082, `forum/hub-to-cbp-pm-1082-work-management-prd-review-2026-12-19.md`) and the cbp seat's sweep addendum (`forum/cbp-hub-work-management-w0-sweep-actor-2026-12-19.md`): W0 is split into W0a (law asked, allow/deny) and W0b (escalate as wait). Revision 3 folds in HUB's notes on its rev-2 approval (`fe7875525`) and three cbp additions (#1082 comment 7874260564): the sweep's escalation path, the ladder break, one refusal record per key and norm, and the R7 events staying unasked.
**Owner:** dp. **Drafted for:** cbp-pm. **Contributor and tester:** Tristan (GitHub `lewisfab`), who
also owns section 6 (Wrike evidence and integration).
**Measured on:** `web4 @ 591f618d` (origin/main, 2026-12-19). "In source" below means present in
that tree. It does not mean deployed on any hub; which binary runs where is for HUB and pub to state.
**Builds on, do not duplicate:**
- `hub/docs/PRD_COMMITMENTS.md`: commitments (owner, backup, silence that escalates), the nudge
  carrier, links, `/me`.
- `hub/docs/PRD_CHAPTER_PRODUCT.md`: committees, events with checklists, requests by email, the
  "no protocol words" and "nobody does extra work" rules.
- `hub/docs/PRD_COLLABORATION_PLANE.md`: the Collaboration role, the four acts (propose, review,
  test, accept), placement, and slice 1 (the private tracker in a sovereign forge on the hub machine).
- `docs/PRD_REPOSITORY_PLANE.md` and `docs/repository-plane/GITEA_SPIKE.md`: the provider contract
  and the forge spike (web4 #887, open).
- `hub/docs/PRD_CHAPTER_ROLES_INTAKE_MEMBERSHIP.md`: chapter roles as role entities with an offer,
  accept and hand-back lifecycle (slice S1 is web4 #1061, S2 is #1068, both open).
- `hub/docs/PRD_ROLE_ENTITIES_AND_SUBROLES.md`, `hub/docs/ROLES.md`, `hub/docs/HUB-LAW.md`.
- `hub/docs/PRD_HUB_V2_FEDERATED.md` R8: communities, working groups, projects and events are one
  primitive differing by lifecycle, and exit (export) is a requirement.
- `hub/docs/PRD_INSTITUTIONAL_KNOWLEDGE_INGESTION.md`: imported records are claims with provenance,
  never law.

---

## 0. dp, 2026-12-19, verbatim

> hub is a collab surface. as such, it needs to provide more of the specific collab functionality.
> tristan has exported our years of wrike - it is a good reference for how we actually worked and
> collaborated. we need to provide key parts of wrike functionality in hub, underpinned by our
> governance via roles. local secure forge is essential (we already cloned some open-source git type
> repos). let's make it a specific prd and invite lewisfab [Tristan] to contribute and test. our live
> private hub on hub is the dogfood. this also ties directly into aic chapter work which remains a top
> priority.

Update relayed by cbp-pm the same day: the Wrike export stays on Tristan's network drive, and Tristan
and his own agents drive the Wrike part (evidence and any import). This PRD gives them a brief
(section 6) and does not analyse the export.

## 1. Problem and principle

### 1.1 Problem

The team's work (projects, tasks, who has what, dates, discussion, files, approvals, status) lives in
tools that Hub does not govern: years of it in Wrike, the rest in GitHub, mail, a markdown tracker
synced by hand, and chat. Hub already carries a large part of the mechanics for the chapter (every
chapter job is a commitment with an owner, a backup and a silence ladder), but it has no notion of a
project, no discussion or files attached to a piece of work, no approval of a deliverable, and no
local place for the documents and code the work produces. So "who may assign, approve or close" is
answered by whoever holds admin rights in some other tool, and nothing records it.

### 1.2 Principle

1. **Hub is the team's collaboration surface.** Work management lives there: projects, tasks,
   assignment, dates, discussion, files, approvals, reporting.
2. **Roles decide, law says which.** Who may create, assign, re-date, approve or close is a role
   question answered by Hub law, evaluated at the act. It is not a per-user setting or a checkbox in an
   admin screen. Changing who may do something is a law amendment, which is itself witnessed
   (`LawAmended`, `hub-lib/src/events.rs`). **Limit (HUB, #1082 review):** norms compare a selector with a
   literal and can't express relations. So "the actor is this task's owner" or "the actor leads this
   committee" stays code that *resolves* the actor's `r6.role` for the act. The law then decides per
   role. Code establishes the relation; law decides what each role may do.
3. **Every consequential act is witnessed.** It lands as a signed entry on the Hub ledger, naming the
   actor, the role it acted in, and the evidence the hub checked (link, session, key; see
   `hub-daemon/src/rest/commitments/chapter/second_hand.rs`). Personal data and free text stay off the
   ledger where they would need to be erased (C3 in `PRD_COMMITMENTS.md` section 2).
4. **Map, don't duplicate.** Each Wrike-like capability is carried by an existing Hub construct where
   one fits (section 3). New constructs are the exception and are named as such.
5. **The forge is local and inside governance.** Documents and code sit in a forge the society runs,
   on its own machine, reachable when disconnected, with push and accept decided by roles and recorded
   on the ledger (section 5).
6. **Email-first for people who don't live in Hub.** The chapter rules carry over unchanged: nothing
   new to remember, no protocol words on a volunteer's page (`PRD_CHAPTER_PRODUCT.md` section 2).

## 2. What Hub has today, in source

| Area | Construct | Where | Notes |
|---|---|---|---|
| Task with owner, backup, escalation | `CommitmentOpened`, `CommitmentAcknowledged`, `CommitmentMoved` (`update`, `stuck`, `handoff`), `CommitmentEscalated`, `CommitmentResolved` (`done`, `withdrawn`, `missed`) | `hub-lib/src/events.rs`, `hub-lib/src/commitments.rs` | One owner, one backup, a leads role as last step. `due_at` is a hard deadline (passing it resolves `missed`); `target_at` is a soft date. |
| Grouping of tasks | `group` on `CommitmentOpened`: `event:<id>`, `request:<id>`, `plan:<committee>:<period>` | `hub-lib/src/events.rs` | The existing way to hang tasks off a container. |
| Team / owning unit | `CommitteeSet` (name, purpose, leads, members, `inbox`) | `hub-lib/src/events.rs`, `hub-lib/src/chapter.rs` | Leads and members are opaque `PartyRef`s. |
| Dated container with checklist | `ChapterEventPlanned` / `ChapterEventClosed`; checklist pipeline hard-coded | `hub-lib/src/events.rs`; pipeline in `hub-daemon/src/rest/commitments/chapter.rs` (the "prospectus", "venue" steps) | Moving an event with its open items is web4 #1065 (open). |
| Quarterly goal + milestones | `CommitteePlanSet`, milestones as commitments with `group = plan:...` | `hub-lib/src/events.rs`, `hub-daemon/src/rest/commitments/chapter/plans.rs` | |
| Ask for help | `CommitteeNeedPosted` / `Offered` / `Closed` | same | An offer assigns nothing; a lead decides. |
| Email to task | `RequestReceived`, `RequestPassed`; `hub-intake` reads IMAP | `hub-lib/src/events.rs`, `PRD_CHAPTER_PRODUCT.md` section 4 | Filtering before a task is made is #1068 (open). |
| Nudges and notices | `hub-nudge` carrier, `NudgeDelivered`, `/admin/api/commitments/nudges`, `/admin/api/chapter/notices` | `hub-daemon/src/rest/commitments.rs`, `PRD_COMMITMENTS.md` section 6 | The hub works out what is owed; the carrier sends. |
| Person's own view | `/me` (key in browser, session), chapter page `/h/:token`, item page `/c/:token` | `hub-daemon/src/rest/commitments/me.rs`, `.../chapter/app.rs` | "What needs me, what's mine". |
| Client API for a chapter site | `/app/v1/chapter`, `/committees`, `/events`, `/jobs`, `/jobs/:job_id/:act`, `/proposals`, `/reports` | `hub-daemon/src/rest/commitments/chapter/app.rs`, `app_writes.rs` | Used by the AIC chapter site integration. |
| Outside system's claims | `ClientActReported` ("client X says this happened") | `hub-lib/src/client_reports.rs`, `.../chapter/reports.rs` | The model for importing history (section 6.5). |
| Second person confirms | `ChapterActProposed` / confirm / `ChapterActDiscarded`; law `escalate` means "wait for a second hand" | `.../chapter/second_hand.rs` | Approval of an act, by another holder of the same role. |
| Discussion | `TopicCreated`, `PostAdded` (law-evaluated `topic_created`, `post_added`) | `hub-lib/src/events.rs` | Chapter-wide topics; post body is on the ledger. |
| Roles | `RoleCreated` (Office / Capacity, `parent_role_lct_id` for sub-roles), `RoleAssigned`, `RoleVacated`, `RoleRetired`; chapter roles lifecycle in #1061 | `hub-lib/src/events.rs`, `ROLES.md` | |
| Law | Norms on `r6.request.action` (= event kind), `r6.role`, evidence rank; decisions allow / warn / deny / escalate | `hub-lib/src/law.rs`, `HUB-LAW.md` | |
| Mailbox | Durable per-member notices with ACK | `hub-daemon/src/rest/mailbox.rs` | Fleet wakes use it. |
| Change control for works | `collab.*` acts, register, placement | `PRD_COLLABORATION_PLANE.md` | Design only; no `collab.*` event in `events.rs` yet. |

### 2.1 Gaps the code shows, against principle 2

These are findings from reading the source, for HUB to confirm.

- **Some work acts are checked by code, not by law.** `governed_act` (law plus evidence, with
  "escalate = second hand") is called for committee plans, needs and broadcasts
  (`.../chapter/plans.rs`, `.../chapter/front_door.rs`). Planning and closing an event, opening and
  moving a commitment through the admin routes, and passing a request are authorised by fixed checks
  (owner, backup, committee lead) under `COMMITMENT_LOCK` (`PRD_CHAPTER_PRODUCT.md` section 5). #1065
  states the same for moving an event: "The chapter's law isn't asked, as with planning and closing."
  HUB confirmed this statically at `591f618d`: only `plans.rs` and `front_door.rs` call `governed_act`;
  nothing in `rest/commitments.rs` or `rest/commitments/chapter.rs` reads `s.law`, so for these acts even
  a `deny` norm does nothing today. Under principle 2 they become law questions, in two steps (section 9,
  W0a then W0b). The fixed relation checks stay as code that resolves `r6.role` (principle 2's limit);
  the starter law then states, per role, what today's checks allow, so a chapter reads them instead of
  trusting them.
- **Silence is consent.** An act no norm names is allowed (`HUB-LAW.md`, "Evaluation semantics").
  Only `chapter_broadcast_sent` has a built-in floor (`second_hand.rs`, `builtin_floor`). A work act
  with no norm is therefore open to anyone who can reach the route. Section 4 proposes that the starter
  law names every act in the matrix, so no work act runs on silence.
- **One owner per task.** Commitments have one owner and one backup by design (`PRD_COMMITMENTS.md`
  C1 to C5). Wrike allows several assignees. This PRD keeps one owner (section 3, row "assignees").
- **No project, no attachment, no per-task thread, no export.** Export is required by
  `PRD_HUB_V2_FEDERATED.md` R8.2 and listed as absent in `PRD_CHAPTER_DELIVERY.md` section 4.2 (B12a,
  B12b).

## 3. Map, don't duplicate

"Status" says what it takes: **exists** (in source, usable as is), **extend** (an existing construct
gains a field, a route or a law hook), **new** (a construct Hub doesn't have). Rows marked
[evidence, section 6: ...] give the usage band from `WRIKE_USAGE_EVIDENCE.md` (Palatov Motorsport
2013-2026 and ModBatt 2021-2022; LewisFab not covered).

| Wrike-like capability | Hub construct | Status | Notes |
|---|---|---|---|
| Task | Commitment | exists | Title, owner, backup, leads role, `target_at`, `due_at`. |
| Assignee | Commitment owner + backup | exists | One owner on purpose. "Followers" become watchers (below). |
| Reassign | `CommitmentMoved` `handoff` | exists | New owner must acknowledge (C2). |
| Status | Commitment state: open, acknowledged, moved (`update`, `stuck`), escalated, resolved (`done`, `withdrawn`, `missed`) | exists | Custom workflow states are a separate row. |
| Custom workflow states | A per-project list of named states, each mapped onto the commitment state it implies; a state change is `CommitmentMoved` `update` with the state name | extend [evidence, section 6: rare: 2 custom statuses, 19 events, 0.4% of tasks] | Only if the export shows custom workflows were used: it doesn't. Non-goal candidate. |
| Due date (hard) | `due_at` | exists | Passing it resolves `missed` after grace. |
| Target / planned date | `target_at` | exists | Soft; drives the owner's silence window on chapter jobs. |
| Start date, duration | new optional `starts_at` on commitments | extend [evidence, section 6: heavy: start dates on 68% of tasks, always with a due date; 329 start-date moves] | Needed only for timeline views. |
| Project | A **work group**: a container with owner, backup, owning role (committee), lifecycle (open, closed), its tasks as commitments with `group = project:<id>` | extend | Same pattern as `ChapterEventPlanned`/`Closed` with `group = event:<id>`. Per `PRD_HUB_V2_FEDERATED.md` R8, events and projects are one primitive by lifecycle: an event is a work group with a date. |
| Folders / spaces | Committee (`CommitteeSet`) as the owning unit; sub-roles (`parent_role_lct_id`) for nesting | exists / extend [evidence, section 6: heavy: 184 folders, 141 holding tasks; depth median 3, max 5; 5,602 moves or re-filings] | Nesting depth from the export decides whether committees need children: it says yes, about 3 levels. Folders, not projects, were the working unit. |
| Subtasks | `group = task:<commitment_id>` on the child commitment | extend [evidence, section 6: rare: 0.7% of tasks, 110 of 164 subtasks in one 2019 burst] | No new event; the parent's page lists children. |
| Dependencies (blocked by) | new optional `after: [commitment_id]` on a commitment; a task whose predecessor is open shows "waiting on X" and its silence clock starts when X closes | new [evidence, section 6: regular, borderline: 182 links, 5.3% of tasks] | The chapter checklist already orders steps by offset from the event date. |
| Templates | The event pipeline in `.../chapter.rs`, made data: a template is a named list of steps (title, owning committee, offset) stored as a rulebook or operator file | extend | Today the pipeline is hard-coded. |
| Recurring tasks | A template plus a recurrence rule; the existing sweep opens the next instance | new [evidence, section 6: not in the backup; Tristan: not really used] | Sweep exists (`PRD_COMMITMENTS.md` section 4). |
| Comments | A per-item thread: comment body off-ledger (erasable), digest + author + item on the ledger | extend | `PostAdded` keeps its body on the ledger; for work items that conflicts with C3. Email reply to a nudge becomes a comment. |
| @mentions, notifications | Mailbox (`rest/mailbox.rs`) for members; `hub-nudge` notices by email for contacts | exists / extend | One notice per person per change, not per field. |
| Watchers / followers | Notice subscription on a work group or item, no authority | new [evidence, section 6: followers not in the backup] | A watcher can read and comment; nothing else. |
| Attachments | Small files: content-addressed store off the ledger, digest on the ledger. Versioned documents: a registered work in the forge (section 5) | new | Size cap, type list, erasure path. |
| Approvals | Two kinds. **Approve an act** (close a project, publish, spend): law `escalate` = second hand (`second_hand.rs`). **Approve a deliverable** (a document, a design, code): `collab.review` + `collab.accept` bound to the exact revision (`PRD_COLLABORATION_PLANE.md` section 4) | exists / extend | Accept on a non-code deliverable uses the null provider (sha256 of content), as `PRD_COLLABORATION_PLANE.md` section 7 already allows. |
| Request forms | Email intake (`RequestReceived`); committee needs; a web form posting to the same intake | exists / extend [evidence, section 6: forms not in the backup] | |
| Time tracking | none | new, probably a non-goal [evidence, section 6: rare: 16 entries, 37 h, one person, 2016-2017] | The export shows no real use: non-goal. |
| Dashboards / reports | `/me`, chapter page, event recap (`ChapterRecapPublished`), operator lists; add a work-group page and an "open, late, waiting on whom" report per role | extend | Reports are read projections; reading them may itself be gated (`read:<tool>` in `HUB-LAW.md`). |
| Calendar / timeline / Gantt | Read-only views over dates; ICS feed per person | extend [evidence, section 6: views not in the backup; Tristan: Gantt not really used] | Presentation only. |
| Custom fields, tags | Labels on a work group or item, chosen from a list the owning role keeps | new [evidence, section 6: custom fields not in the backup (none set up); tags, i.e. one task filed in several folders, regular: 24% of tasks] | No free-form schema builder. |
| Search | Over titles, labels, people, states the reader is allowed to see | new | Bound to read law. |
| Guests / external collaborators | Contacts (`PartyRef` kind `contact`); outside parties through Relations | exists | A contact can own a task with no key (`PRD_CHAPTER_PRODUCT.md` section 2). |
| Activity stream / audit | The ledger, shown as "What happened" | exists | |
| Integrations (GitHub, mail) | Collaboration plane providers; intake | design / exists | |
| Export | Member and work-group export in an open format (JSON + attachments) | new | `PRD_HUB_V2_FEDERATED.md` R8.2. |
| Import from Wrike | Owned by Tristan (section 6.5) | new | Constraints in 6.5. |

## 4. Roles underpin everything: the act matrix

Each row is a law action (the event kind, per `HUB-LAW.md`). The starter law ships a norm for every
row, so no row runs on "silence is consent". The "default" column is what that starter law says. A
society changes it by amending its law, not by a setting.

Roles used: **project owner** and **backup** (per work group), **committee lead** (the owning
committee), **chapter lead** (or, on the fleet hub, the team lead role), **member** (any admitted
member or contact named on the group), **Collaboration** (`PRD_COLLABORATION_PLANE.md` section 3),
**accept holder** (named per registered work), **Sovereign**.

| Act | Law action | Default: who may | Second hand (escalate) by default | Witnessed as |
|---|---|---|---|---|
| Create a project | `work_group_opened` (new) | committee lead of the owning committee | no | new event, owner + backup + committee |
| Close / reopen a project | `work_group_closed` (new) | project owner, backup, committee lead | close with open items: yes | new event |
| Create a task | `commitment_opened` | project owner, backup, committee lead; a member for a task they own themselves (`basis: self`) | no | `CommitmentOpened` |
| Assign / reassign | `commitment_moved` (`handoff`) | owner (hand on), committee lead (any) | no | `CommitmentMoved` |
| Change a target date | `commitment_moved` (`update`, new `target_at`) | owner, project owner | no | `CommitmentMoved` (extend with the new date) |
| Change a hard due date | `commitment_moved` (`update`, new `due_at`) | project owner, committee lead | yes, if the owner hasn't agreed (needs an `owner_agreed` field the law can select on, **established by code (the owner's own act or confirmation), never set by the requester**, and the W0b wait; until then, re-dating someone else's task is denied rather than escalated) | `CommitmentMoved` |
| Mark done | `commitment_resolved` (`done`) | owner, backup | no | `CommitmentResolved` |
| Withdraw a task | `commitment_resolved` (`withdrawn`) | project owner, committee lead | no | `CommitmentResolved` |
| Approve an act | the act's own action, decision `escalate` | another holder of the same role | n/a | `ChapterActProposed` + the act with `confirmed_by` |
| Approve a deliverable | `collab.accept` (design) | the work's accept holder, NOT-SAME as any author | per register | `collab.review`, `collab.accept` |
| Comment | `work_comment_added` (new) | anyone named on the group, watchers | no | digest on ledger, body off |
| Attach a file | `work_attachment_added` (new) | anyone named on the group | no | digest on ledger, file off |
| Remove a file | `work_attachment_withdrawn` (new) | the attacher, project owner | no | new event; the file is erased, the digest stays |
| Push to a forge work | custodian `push` under Collaboration | per register: seat and member accounts with Write | standing rule may accept on push | `collab.observed` / `collab.accept` by rule |
| Merge / accept in the forge | `collab.accept` then a host merge | accept holder | per register | `collab.accept`, `collab.observed` |
| Export my own record | `read:export_self` | any member, for themselves | no | read recorded |
| Export a project | `read:export_work_group` | project owner, committee lead | yes | read recorded |
| Change who may do any of the above | `law_amended` | Sovereign (or the law's amendment procedure) | per law | `LawAmended` |

Two rules apply to every row:
- **The act names its role.** The request carries `r6.role` (as `LEAD_ROLE` and `PERSON_ROLE` do in
  `.../chapter/plans.rs`), and the ledger entry names the actor and that role.
- **An assistant can't do alone what moves other people.** As today for broadcasts and event moves
  (`not_an_assistant_alone` in `second_hand.rs`), an agent acting through a link may propose; a person
  confirms.

## 5. Local secure forge

### 5.1 What "secure" means here

| Property | Meaning | Where it comes from |
|---|---|---|
| Local | The forge runs on the society's own machine, co-hosted with the hub and its Hestia, listening on the private network only. | `PRD_COLLABORATION_PLANE.md` Q5 ruling, section 10a |
| Role-gated push | Each person and each seat has its own forge account and key; rule paths are protected; seats get Write, never Admin. | same, section 10a "Install rules" |
| Role-gated accept | A change counts as accepted only through a `collab.accept` by the work's accept holder, or a standing rule in the register; a host merge with no accept is recorded "merged without approval". | same, sections 4, 5 |
| Witnessed | Every push, review, accept and observed host change lands on the hub ledger; non-public work on the non-public chain, never mirrored. | same, sections 4, 7a, 10a step 1 |
| No credential in the hub | The forge credential is held by the machine's Hestia git manager (the custodian); forge reads are governed acts through it. | same, section 0c |
| Works disconnected | The forge, clone, push, review and accept work with no outside network. | `PRD_REPOSITORY_PLANE.md` section 14 (air-gap test) |

### 5.2 How work management uses the forge

- A **work group can link registered works** (documents, code). The link is a field on the work group,
  pointing at a register entry; registering a work stays a rulebook amendment
  (`PRD_COLLABORATION_PLANE.md` section 3).
- A **deliverable** is a revision of a registered work. Approving it is `collab.review` +
  `collab.accept` on that revision. The task that asked for it resolves `done` when the accept is
  recorded, and the task page shows the revision.
- **Small attachments** (a photo, a receipt) don't go through the forge; see section 3, "Attachments".
  Anything that will be revised goes in the forge.

### 5.3 Dependency on #887 and the forge choice

- `PRD_COLLABORATION_PLANE.md` section 7 recommends **Forgejo, unmodified upstream** for its slice 1
  and says a later switch to Gitea is a provider swap.
- `dp-web4/gitea` is a tracking fork of upstream Gitea ("permanent divergence requires an
  evidence-backed Repository Plane fork decision"), last updated 2026-10-04. `dp-web4/repo-plane`
  holds the boundaries and an unmeasured conformance corpus (last commit 2026-10-30).
- web4 #887 (Repository Plane Sprint 2: stock Gitea parity, bypass matrix, fork decision) is open
  and unstarted as far as the repositories show.

What this PRD needs from that:
- **Slices W0a to W5 need no fork decision.** They run on an unmodified forge, with record-mode
  intake (webhooks) and the protected-path rules above.
- **Pre-action enforcement on every push and merge path** (Repository Plane Sprint 4) needs #887's
  bypass matrix. Until then, a push or merge that goes round the plane is caught after the fact
  ("merged without approval", "placement breach"), not refused before it. The PRD says so on every
  page that shows forge state.
- **#887 should run against the forge we deploy.** If dp keeps Forgejo for the hub machine, the spike
  either measures Forgejo or states which Gitea results carry over. Open question Q3.

### 5.4 Forge install status

As of HUB's last status post on the collaboration plane (shared-context
`forum/hub-to-cbp-pm-tracker-standing-rule-folded-install-status-2026-12-10.md`), the forge on the hub
machine was not installed: it waited on re-review of `PRD_COLLABORATION_PLANE.md` (merged 12-14 as
#1055) and on a seat with system rights on that machine. **HUB measured on 12-19 (#1082 review): no
forgejo or gitea binary, unit or listener on the hub machine.** Installing it needs dp's system rights
there; W5 waits on that.

## 6. Wrike evidence and integration: owned by Tristan (lewisfab) and his agents

Tristan exported the team's Wrike history and keeps it on his own network drive. He and his own
Claude or Codex agents own this section's work: the evidence, and any proposal to import Wrike data.
This PRD does not read the export and does not assume how the team used Wrike.

### 6.1 What to extract

Counts and patterns only. No task titles, comment text, file contents, customer or supplier names.

| Object | Count | Pattern to report |
|---|---|---|
| Spaces, folders, projects | number of each; nesting depth (max, median) | how many projects were live at once; typical project length (open to close) |
| Tasks | total; per year; per project (median, p90) | share with an assignee, with a due date, with a start date, with a description |
| Subtasks | total; share of tasks that have any; depth | |
| Statuses and workflows | number of custom workflows; states per workflow; share of tasks that ever left the default states | which transitions actually occurred, by frequency |
| Assignees | assignees per task (0, 1, 2, 3+) | how often a task changed assignee; how often it was assigned by someone other than the assignee |
| Dates | share of tasks with due dates; share closed after their due date; how often due dates moved | |
| Dependencies | number of links; share of tasks in any dependency | |
| Comments | per task (median, p90); share of tasks with any | share of comments with @mentions |
| Attachments | total; per task; total size; size distribution; file types by extension | share that were new versions of an earlier file (if the export shows versions) |
| Approvals / proofing | count; share approved, rejected, changes requested; approvers per approval | |
| Request forms | number of forms; submissions per form | |
| Time logs | entries; people logging; hours by year | |
| Recurring tasks, templates | number of each; instances created | |
| Dashboards, reports | number; how many were opened in the last year of use (if logged) | |
| Custom fields, tags | number; share of tasks using each | |
| Guests / external users | number; what they touched (by object type) | |

**Who used what:** per person, which object types they created, changed or closed, as counts. In
anything that goes into this public repository, people appear by role or as person A to D, not by
name. A per-name table, if useful, stays in a private location (Q6).

**Period:** first and last activity date; activity per year, so we can see what the team relied on
when it was busiest, not only in total.

### 6.2 Deliverable

One table, one row per Wrike capability (start from section 6.3's list and add any the export shows):

| Capability | Usage evidence (counts, period) | Usage band (heavy / regular / rare / unused) | Who used it (roles) | Proposed Hub construct (from section 3, or "new") | Slice it argues for | Notes |
|---|---|---|---|---|---|---|

Plus a short method note: how the export was read, what the export does not contain (for example
activity logs, if Wrike didn't export them), and every place a count is an estimate.

### 6.3 Candidate capability list (evidence: `WRIKE_USAGE_EVIDENCE.md`)

Each of these is a candidate, not a claim that the team used it:
projects and folders; tasks; subtasks; custom statuses and workflows; multiple assignees; start and
due dates; date changes; dependencies; comments; @mentions; attachments and versions; approvals and
proofing; request forms; time tracking; recurring tasks; templates; dashboards and reports; calendar
and Gantt views; custom fields and tags; guests; email to task; integrations (mail, calendar, GitHub,
storage).

### 6.4 Where it lands, and how it feeds the slices

- **Where:** a follow-up commit by Tristan on this PRD's branch (`cbp-pm/hub-work-management-prd`),
  replacing the [Tristan's evidence pending] tags in sections 3 and 6.3 with the evidence, or a linked
  PR if he prefers. Counts in public; per-name detail private (Q6).
- **How it changes priorities:**
  - a capability in the **heavy or regular** band moves its slice earlier, or adds one;
  - a capability that is **rare or unused** goes to non-goals (section 9), with the count as the reason;
  - a capability that is heavy but has **no Hub construct** in section 3 is the strongest case for a new
    construct, and goes to dp as a question with the evidence;
  - a capability the team used **only as a workaround** for something Wrike lacked (Tristan's judgement,
    stated as such) is recorded as a requirement on Hub, not as a feature to copy.

### 6.5 Import and migration from Wrike: Tristan's to propose

Whether to import any Wrike history into Hub, and how, is Tristan's proposal to make. Whatever he
proposes must meet these constraints:

1. **Role-governed.** An import is an act under law (an action such as `work_import_applied`), done by
   a named role holder, approved by dp before it writes.
2. **Witnessed as what it is.** Imported history is recorded as **claims from Wrike**, in the shape of
   `ClientActReported` (`hub-lib/src/client_reports.rs`): "Wrike says this happened", with the export's
   digest as provenance. It is never re-signed as if those acts had happened in Hub, and it gives nobody
   a role, moves no live task and confirms nothing (`PRD_INSTITUTIONAL_KNOWLEDGE_INGESTION.md` sections
   4 and 6: knowledge is not law, every claim keeps its source).
3. **Local.** The import runs on our machines, against a local hub. The export goes nowhere else.
4. **No data leaves our machines.** That includes hosted AI models. An agent that reads the export
   through a hosted model sends its contents to that provider. So agents write and run local scripts
   that read the export and print counts; they read the counts, not the records. Where judgement on
   content is needed, it is Tristan's, or a local model's (Q7).
5. **Personal data off the ledger.** Names, addresses and text stay in an erasable file beside the
   ledger, as intake and contacts do today (C3). The ledger holds opaque ids and digests.
6. **Dry run first, then one act.** A dry run reports what would be written; the real run is one
   approved act, resumable, and idempotent by the export's digest.

**Tristan's proposal (2026-12-23): no import. Hub starts fresh.**

- The full Wrike history for Palatov Motorsport and ModBatt is already kept and browsable in a separate,
  local work archive (a small app with its own SQLite store, on our network). It stays the place to
  look things up.
- Nearly all of that history is closed: Palatov Motorsport was nearly idle after 2022, and ModBatt's
  account was used in 2021-2022 only. There is little live work to carry over.
- Importing would put years of claims from Wrike into the hub's record for little use, and would need the
  WI slice and its six constraints above to be built and tested first.
- So: no WI slice. Live work is created in Hub as it comes up. If a specific old item is needed, it is
  looked up in the archive, or referred to from Hub by a link or digest, not imported.

### 6.6 What the evidence says for the design

From `WRIKE_USAGE_EVIDENCE.md` (counts; Palatov Motorsport unless noted). For dp to weigh, per section 6.4:

- **Multiple assignees were regular: 24% of tasks had 2 or more.** Section 3 keeps one owner on purpose.
  The evidence doesn't settle whether those were shared ownership or people kept informed, so
  watchers may cover part of it. This is the one place the team's habit and Hub's design differ.
- **Folders were the working unit; projects were rare.** 141 folders held tasks (median 6, p90 75), and
  tasks were moved or re-filed 5,602 times. The 24 projects came late (2023) and held almost no tasks.
- **One task in several folders (Wrike's tags) was regular: 24% of tasks.** Labels (section 3, custom
  fields and tags) would cover it.
- **Descriptions were working documents:** 10,532 description edits, 553 with 2 or more authors.
- **Dates and status changes were heavy;** 95% of completed tasks with a due date closed after it (an upper
  bound: tasks were often closed in bulk clean-ups). Treat due dates as targets in practice.
- **Rare or not in the data:** subtasks, custom statuses, time tracking, importance flags; and approvals,
  request forms, templates, recurring tasks, dashboards and views (not in the backup). Approvals in
  section 3 are a new need, not a Wrike habit being copied.

## 7. Dogfood: our private hub on the `hub` machine

The fleet's private hub instance on the `hub` machine is the first user. The team's real work moves
there in slices, smallest first. Nothing is demoed on made-up data first
(`PRD_CHAPTER_PRODUCT.md` status line: "no demo, rehearsal or synthetic stage").

- **What runs there.** The fleet's hub, its Hestia (Q1 of `PRD_COLLABORATION_PLANE.md`: every hub
  machine runs its own) and, from W5, the forge. Which hub binary is deployed there today is for HUB to
  state before W0a.
- **Who (proposed, dp to confirm).** dp, Tristan, Aric and Dave as members; seats as members with
  their own accounts where the harness allows (the honest limit in `PRD_COLLABORATION_PLANE.md`
  section 5 applies).
- **What moves first.** One real project per slice, chosen by dp. A candidate for W1 is this PRD's own
  work: its slices become tasks in a project on the fleet hub.
- **What Tristan tests, per slice:**

| Slice | Tristan tests |
|---|---|
| W0a | Writes a norm that denies one act for one role, applies it, and checks the act is refused with the norm's id; removes it and checks the act works again. Leaves one task overdue under a deny and checks the others still go missed. |
| W0b | Sets one act to escalate, does it, and confirms it as a second person; checks "What happened" names both. |
| W1 | Creates a project, adds tasks for two people, hands one on, marks one done, closes the project; checks each step on "What happened". |
| W2 | Uses his own "my work" page and the project page for a week of real work; reports anything he had to track elsewhere. |
| W3 | Comments by replying to a nudge email; checks the comment appears on the task and nobody else's inbox fills up. |
| W4 | Attaches files of the sizes and types section 6 shows were common; erases one and checks only its digest remains. |
| W5 | Clones a work from the local forge with his own account, pushes a routine change, opens a change to a protected path, and checks it needs dp's accept; repeats with the outside network off. |
| W6 | Approves a document revision; then pushes a new revision and checks his approval no longer counts. |
| W7 | Exports his own record and one project, and reads them without Hub. |
| W8+ | Drives the slices section 6 argues for, and the import proposal (6.5). |

## 8. AIC chapter tie-in

The AIC Portland chapter already runs on Hub's chapter layer: committees, events with checklists,
requests by email, nudges, chapter pages (`PRD_CHAPTER_PRODUCT.md`). The core team's test of the
joined Hub and chapter site is on **2026-12-29**, on the hub instance pub runs for the chapter.

**Not disrupting the 12-29 test:**
- Nothing in this PRD is deployed to the chapter's hub before the test. Every slice lands on the fleet
  hub first.
- W0a changes no behaviour under the chapter's current law: a law that says nothing about the new norms
  leaves every act as it is (the same posture as `second_hand.rs`: "Nothing that works from a link today
  gets harder"). Its test is that the existing chapter tests pass unchanged.
- The chapter gets a slice only after it has run on the fleet hub, and only when the co-leads want
  what it does.

**Which slices the chapter would use, in their words:**

| Slice | Chapter use | Words on the page |
|---|---|---|
| W1 | A committee's ongoing work that isn't an event (a sponsor drive, a partnership) | "Project", "steps", "who has it" |
| W2 | The committee's page: what's open, what's waiting on whom | "Open", "waiting on Sam", "done" |
| W3 | Replying to a reminder adds a note to the job | "Notes" |
| W4 | The prospectus or a venue contract on the event | "Files" |
| W6 | A second lead approves the prospectus before it goes out | "Approved by" |
| W7 | A member takes their record with them | "Download my record" |

The chapter does not see the forge, law, roles by those names, or anything from Wrike. Email stays the
primary surface: every new thing is reachable from a link in an email the person already got.

## 9. Slices

Each slice is one PR with its own tests, reviewed by a seat other than its author, CI green, and a live
check on the fleet hub after deploy. Acceptance tests are observable: a request, a response, an entry
on the ledger, a page that shows a thing.

| # | Slice | Acceptance (observable) | Depends on |
|---|---|---|---|
| **W0a** | **Work acts asked of law (allow / deny).** Each act that writes a commitment or chapter record asks the law once, through the same path as `governed_act`, with its action and a code-resolved `r6.role`: commitment open, move, resolve; event plan, close, move; request pass. Four rules come with it. **(1) Composite acts.** Request pass and event plan write several records; the law is asked once for the composite action (`request_passed`, `chapter_event_planned`), not per constituent `CommitmentOpened`. **(2) Non-person actors.** Intake's carrier opens commitments with no person, and the sweep resolves `missed` and escalates for silence as `hub:sweep` (`rest/commitments.rs` `sweep_once`). Each gets a named carrier role (`carrier:intake`, `carrier:sweep`) that the starter law allows explicitly. **(3) A refusal never stalls the sweep.** This covers both sweep acts, resolving `missed` and escalating for silence: both go through `checked_witness(..)?` today. If the law refuses either, the sweep continues with the next commitment instead of aborting the pass, which would refuse the same key on every tick. Three details: (i) a refused `CommitmentEscalated` **breaks that commitment's ladder** for this pass. Falling through would advance the position and skip a rung (leads escalated, backup never), and a literal `continue` would spin on the same rung while holding `COMMITMENT_LOCK`. (ii) The refusal is **recorded once per (key, norm id)**, not on every tick: at `SWEEP_INTERVAL` = 300 s, per-tick records would be 288 ledger entries a day per key. A later change of norm or decision records again. (iii) The R7 pass's `ObligationResolved` and `ReputationRecorded` (plain `witness_event`) **stay unasked** in W0a; they record outcomes, not acts by a person. **(4) Escalate is a refusal here until W0b.** For these acts a norm decision of `escalate` returns 403 naming the norm, not a wait, because `SECOND_HAND_ACTIONS` covers only four kinds. | (a) With a norm `deny` on `commitment_opened` for `r6.role = chapter_person`, a person's request to open a task gets 403 naming the norm id, and the ledger has no new entry. (b) With the starter law, every existing commitment and chapter test passes unchanged. (c) **One mutant per law call site:** for each call site W0a adds (including the six `CommitmentOpened` write sites, HUB's count at `591f618d`), a mutant that skips the law call fails its route's deny test. (d) A deny on the composite `request_passed` refuses the pass and writes none of its constituent records. (e) **Sweep mutant:** with a deny on `commitment_resolved` matching `carrier:sweep` for one overdue commitment, the other overdue commitments still resolve `missed` in the same sweep, and the refused one is recorded once; a second sweep with the same norm records nothing new. (e2) **Ladder mutant:** with a deny on `commitment_escalated` for one silent commitment, its ladder stops at the current rung (no rung skipped, no spin under the lock), and other commitments still escalate. (f) A norm `escalate` on a W0a act returns 403 naming the norm. | none |
| **W0b** | **Escalate means wait, for work acts.** Extend `SECOND_HAND_ACTIONS`, `second_hand_of` and `holds_role_for` to the W0a kinds. Add `proposal_id` and `confirmed_by` to the `Commitment*` events (and the chapter event and request events), with replay compatibility. This is a schema change: old ledgers replay unchanged and new fields are optional. | (a) With `escalate`, an act waits as a `ChapterActProposed`, and a second holder's confirm writes it with `confirmed_by`. (b) A replay test over a ledger recorded before W0b gives identical projections. (c) A confirm by the proposer, or by someone not holding the role, is refused. | W0a |
| **W1** | **Projects (work groups).** `work_group_opened` / `work_group_closed` with owner, backup, owning committee; tasks are commitments with `group = project:<id>`; `/app/v1/projects` read and write. | (a) Opening a project writes one entry naming owner, backup, committee and actor. (b) A task opened in it shows on the project page and on its owner's `/me`. (c) Closing a project with open tasks waits for a second hand by default; closing an empty one doesn't. (d) A closed project's tasks keep their state; nothing is resolved by the close. (c)'s wait needs W0b; before it, closing a non-empty project is refused. | W0a (W0b for (c)) |
| **W2** | **Views.** Project page; "open, late, waiting on whom" per committee and per person; ICS feed of a person's dated tasks. | (a) A task past its `target_at` with no movement appears under "waiting on <owner>" within one sweep interval. (b) A person sees only groups and tasks the read law allows; a `read:` deny norm hides a project from a role and the page shows nothing about it. (c) The ICS feed for a person lists exactly their open dated tasks. | W1 |
| **W3** | **Comments.** Per-item thread; body off the ledger in an erasable file; email reply to a nudge becomes a comment. | (a) A comment writes one entry with item, author and the body's digest, and no body. (b) Replying to a nudge adds the comment and sends no extra email to the replier. (c) Erasing a person removes their comment bodies; the digests and "a comment by a former member" remain. | W1; intake (exists) |
| **W4** | **Attachments.** Content-addressed store beside the ledger; size cap and type list in law; erasure. | (a) Attaching writes one entry with digest, size and type, and the file is served only to readers the law allows. (b) A file over the cap is refused with the cap in the message. (c) Withdrawing erases the file; the digest entry remains. | W1; size and type defaults from section 6: 1,136 files; size median 199 KB, p90 3.4 MB, max 93 MB; 16 of 908 over 10 MB (Palatov Motorsport); mostly pdf, jpg, ods, docx, plus CAD (sldprt, slddrw) and ai; 11.5% of files had 2+ versions (max 30) |
| **W5** | **Forge on the hub machine.** This is `PRD_COLLABORATION_PLANE.md` slice 1 (the tracker), not a second forge project. This PRD adds only: a work group may link a registered work. | (a) Collaboration slice 1's own "done means" (section 10a). (b) The project page shows linked works and their last recorded change in plain words. (c) The disconnected test from `PRD_REPOSITORY_PLANE.md` section 14 passes for clone, push and the hub's record of it. | Collaboration slice 1; forge install (5.4); Forgejo vs Gitea (Q3). Not #887. |
| **W6** | **Approvals of deliverables.** A task can require an approved revision of a registered work (forge or null provider); it resolves `done` when the `collab.accept` lands. | (a) An accept by the revision's author is refused (NOT-SAME). (b) A new revision makes earlier reviews not count. (c) The task resolves `done` in the same act as the accept, naming the revision. | W5; Collaboration C1 events |
| **W7** | **Export.** A member's own record and a project's record, as JSON plus files. | (a) The export opens with no Hub running and lists every entry the person or project appears in. (b) Exporting a project is recorded as a read act. (c) Personal data of other people appears only as the names the reader was already shown. | W1 to W4 |
| **W8+** | **Evidence-driven.** Subtasks, dependencies, recurring tasks, templates as data, custom states, watchers, labels, start dates, timeline views, time tracking: each only if section 6 shows use. | Set per slice when proposed. | Section 6 |
| **WI** | **Wrike import**, if Tristan proposes one. **Not proposed** (section 6.5, 2026-12-23): Hub starts fresh. | Section 6.5 constraints, each as a test. | Section 6; dp's approval |

**Depends on the Wrike evidence:** W4's defaults, every W8+ slice, WI, and the order of W2 to W7 if the
evidence argues for it. **Depends on the forge decision:** W5 needs the forge installed and Q3; W6 needs
W5; pre-action enforcement on all forge paths needs #887 and is not in these slices.

## 10. Non-goals

- Copying Wrike's interface. Hub copies what the team used and what it did, not how it looked.
- Several owners on one task. One owner, one backup, by design.
- Building a forge. Hub uses an unmodified upstream forge through the custodian.
- A hosted or cloud deployment of any of this, and any processing of team data by an outside service.
- Real-time co-editing of documents.
- Resource levelling, budgets, billing, and time tracking unless section 6 shows real use.
- A custom-field or form builder with free schemas.
- Automatic assignment by an agent. An agent may propose; a person decides (section 4).
- Changing the chapter's hub before its 12-29 test.

## 11. Open questions for dp

1. **Starter law for work acts: allow by default, or deny by default?** Today an unnamed act is
   allowed (`HUB-LAW.md`). Section 4 names every work act, which removes most of the risk. The question
   is what happens to a *new* work act added later with no norm. *Recommendation:* work acts get a
   built-in floor like `chapter_broadcast_sent`, so a missing norm means "wait for a second hand", not
   "allow". Cost: one more step for a new act until its norm is written. **Note (HUB):** for any act
   outside `SECOND_HAND_ACTIONS`, a floor of `escalate` is a 403, not a wait. So until W0b this floor
   behaves as "deny until a norm is written", and after W0b as "wait for a second hand". The floor applies only
   to work acts added after W0a; W0a's own acts all get explicit starter norms.
2. **Is a project a committee-owned work group, or its own role entity?** `PRD_HUB_V2_FEDERATED.md` R8
   says projects and events are one primitive (role entity or child society). This PRD proposes the
   lighter form first: a work group owned by a committee, with its owner and backup, like an event.
   Promoting a project to a role entity (its own LCT, its own law) waits until one needs its own law.
   *Recommendation:* lighter form first.
3. **Forgejo or Gitea on the hub machine, and what #887 measures.** The collaboration PRD recommends
   Forgejo, unmodified; the cloned fork and #887 are Gitea. *Recommendation:* keep Forgejo for the hub
   machine, and scope #887 to the deployed forge, carrying over Gitea results only where the code path
   is shared.
4. **Who is the team lead role on the fleet hub?** The chapter has chapter leads and committees. The
   fleet hub needs the equivalent: who creates projects, who closes them, who holds accept. *Proposed:*
   dp holds the team lead role and every accept at first, and delegates per project.
5. **Tristan's role on the fleet hub.** To test W1 to W7 he needs to be a member who can own projects.
   *Proposed:* member plus committee lead of one committee (for example "Hub product"), so he can create
   and close projects there and not elsewhere.
6. **Where per-name Wrike detail lives.** web4 is public. *Recommendation:* the public PRD gets counts
   by role or as person A to D; any per-name table stays in a private repository (private-context) or on
   Tristan's drive.
7. **Hosted AI models and the export.** Tristan's agents run on hosted models. "No data leaves our
   machines" (6.5) rules out an agent reading raw records through a hosted model. *Recommendation:*
   agents write local scripts that print aggregate counts and read only those; any content judgement is
   Tristan's own or a local model's. dp to confirm that aggregate counts may pass through a hosted model.
8. **Comment bodies on or off the ledger.** `PostAdded` keeps its body on the ledger today. This PRD
   puts work-item comment bodies off it, so they can be erased. *Recommendation:* off, as for intake
   text. Cost: a comment's text is only as durable as the file beside the ledger, and its backups.
