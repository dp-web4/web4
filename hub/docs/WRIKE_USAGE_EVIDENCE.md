# Wrike usage evidence (PRD_HUB_WORK_MANAGEMENT.md, section 6)

Generated 2026-12-23 from the Wrike backups (exported 2026-12-16) and the Wrike archive (archive.sqlite). Counts and patterns only: no task, folder, project, file, customer or supplier names, and no people names. People are Person A, B, C... ranked by total activity across both accounts. Numbers marked **(est.)** are estimates; the method note at the end says how each was derived.

**Accounts covered:** Palatov Motorsport (main account, 2013 to 2026) and ModBatt (2021 to 2022). **LewisFab: no backup was available, so it is not covered.**

## Summary

- Palatov Motorsport was used heavily from 2013 to 2019 (180 to 963 new tasks a year, 4 to 13 active people a year), tapered from 2020 and was nearly idle after 2022. ModBatt was a short 2021 setup (41 tasks, 33 folders and projects) used mostly as a document store: 228 attachments against 41 tasks.
- The core pattern is a folder tree with tasks that have an assignee, start and due dates and a description, closed by a status change. Comments, @mentions, moving tasks between folders and putting one task in several folders were common. Multiple assignees were regular (24% of tasks).
- Rarely used: subtasks (0.7% of tasks), custom statuses (19 events ever), time tracking (16 entries, one person), dependencies (5% of tasks) and projects as a distinct object (the 24 Palatov Motorsport projects were created in 2023 and hold almost no tasks; folders did the work of projects).
- Not in the data at all: approvals and proofing, request forms, recurring tasks, templates (blueprints), dashboards and reports, views (calendar, Gantt), custom fields and spaces. For dashboards, Gantt and recurring tasks, the requester confirms they were not used; that is a statement, not data.

## 1. Spaces, folders and projects

| Measure | Palatov Motorsport | ModBatt |
| --- | --- | --- |
| Spaces | not in data (the backup flattens spaces into top-level folders; the account settings showed 1 space, archived) | not in data |
| Folders (all, incl. projects) | 184 | 33 |
| Regular folders | 160 | 10 |
| Projects | 24 | 23 |
| Top-level folders | 13 | 9 |
| Nesting depth, max (top level = 1) | 5 | 5 |
| Nesting depth, median | 3 | 2 |
| Folders with 2+ parent folders | 1 | 0 |
| Projects created, by year | 2023: 24 | 2021: 23 |
| Project status (current) | all 24 at the standard "Green" status | all 23 at the standard "Green" status |
| Projects with a completion date / start-end dates set | 1 / 1 | 0 / 0 |
| Projects live at once, max (est.) | 11 (in 2023) | 23 (in 2021) |
| Project length, open to last activity, median / p90 (est.) | 0 / 259 days | 2 / 325 days |
| Tasks per project, median / p90 | 0 / 3 | 0 / 7 |
| Tasks outside any project | 3,778 of 3,806 | 22 of 41 |
| Folders holding tasks; tasks per such folder, median / p90 | 141; 6 / 75 | 12; 1 / 8 |

Folders created per year, Palatov Motorsport: 2013: 75, 2014: 25, 2015: 30, 2016: 9, 2017: 3, 2018: 4, 2019: 2, 2021: 2, 2023: 34. ModBatt: 2021: 33.

Reading: in Palatov Motorsport, folders were the working unit: 141 folders hold tasks, median 6 and p90 75 tasks each. The 24 projects came later, in 2023, and stayed nearly empty. No project was ever closed through its status (all at "Green", one completion date set), so project length is estimated from first to last activity on the project and its tasks.

## 2. Tasks

| Measure | Palatov Motorsport | ModBatt |
| --- | --- | --- |
| Tasks, total | 3,806 | 41 |
| Share with an assignee | 85.6% | 63.4% |
| Share with a due date | 70.9% | 22% |
| Share with a start date | 67.7% | 22% |
| Share with a description | 78.5% | 48.8% |
| Share filed in 2+ folders (Wrike "tags") | 23.9% | 12.2% |
| Current status: Active / Completed / Deferred / Cancelled | 321 / 3,360 / 15 / 110 | 37 / 2 / 1 / 1 |
| Importance: tasks marked High; importance changes | 80; 93 | 0; 0 |

Tasks created per year:

| Year | 2013 | 2014 | 2015 | 2016 | 2017 | 2018 | 2019 | 2020 | 2021 | 2022 | 2023 | 2024 | 2025 | 2026 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Palatov Motorsport | 682 | 963 | 588 | 328 | 449 | 180 | 303 | 90 | 128 | 28 | 54 | 9 | 3 | 1 |
| ModBatt | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 41 | 0 | 0 | 0 | 0 | 0 |

Tasks per project: see section 1. Most tasks were not in projects, so tasks per folder is the better measure there.

## 3. Subtasks

| Measure | Palatov Motorsport | ModBatt |
| --- | --- | --- |
| Subtasks, total | 164 | 8 |
| Tasks that have any subtasks | 27 (0.7%) | 1 (2.4%) |
| Subtasks per parent, median | 4 | 8 |
| Max depth (levels below a top task) | 3 | 1 |
| Subtasks created, by year | 2014: 18, 2015: 19, 2018: 17, 2019: 110 | 2021: 8 |

In Palatov Motorsport, 110 of the 164 subtasks were created in 2019, so this is a burst, not a habit.

## 4. Statuses and workflows

| Measure | Palatov Motorsport | ModBatt |
| --- | --- | --- |
| Custom workflows (definitions) | not in data (the backup has no workflow definitions) | not in data |
| Folder "default workflow" settings recorded | 8 events, 1 distinct workflow reference | 32 events, 1 distinct workflow reference |
| States per workflow | not in data (the account UI showed one workflow, the default, with 7 states: 4 standard plus 3 standard project-health states) | not in data |
| Status changes, total | 3,620 | 14 |
| Custom statuses seen in history | 2 (custom status 1, custom status 2; names not in data) | 0 |
| Events into a custom status | 19 | 0 |
| Tasks that ever left the 4 standard states | 14 (0.4%) | 0 (0%) |
| Reopens (Completed or Cancelled back to Active) | 83 | 0 |

Status transitions by frequency (the starting state of each task is assumed to be Active, the Wrike default; **est.** for the first transition of each task):

| From | To | Palatov Motorsport | ModBatt |
| --- | --- | --- | --- |
| Active | Completed | 3,005 | 2 |
| Active | Cancelled | 116 | 1 |
| Completed | Active | 79 | 0 |
| Active | Deferred | 16 | 1 |
| Active | custom status 2 | 10 | 0 |
| Cancelled | Completed | 8 | 0 |
| Completed | Cancelled | 7 | 0 |
| Active | custom status 1 | 7 | 0 |
| custom status 1 | Active | 7 | 0 |
| custom status 2 | Active | 6 | 0 |
| Cancelled | Active | 4 | 0 |
| Deferred | Active | 3 | 0 |
| custom status 2 | Completed | 3 | 0 |
| Cancelled | Deferred | 1 | 0 |
| Completed | Deferred | 1 | 0 |
| Deferred | custom status 1 | 1 | 0 |
| custom status 2 | custom status 1 | 1 | 0 |
| custom status 1 | Completed | 1 | 0 |

Status changes per year, Palatov Motorsport: 2013: 122, 2014: 788, 2015: 726, 2016: 352, 2017: 615, 2018: 293, 2019: 409, 2020: 111, 2021: 157, 2022: 31, 2023: 9, 2024: 6, 2026: 1. ModBatt: 2021: 13, 2022: 1.

## 5. Assignees

| Measure | Palatov Motorsport | ModBatt |
| --- | --- | --- |
| Tasks with 0 / 1 / 2 / 3+ assignees (current) | 548 / 2,343 / 581 / 334 | 15 / 21 / 3 / 2 |
| Share with 2+ assignees | 24% | 12.2% |
| Assignment events (one person added or removed per event) | 4,737 | 25 |
| Assignment events after the task was created | 1,402 | 1 |
| Tasks whose assignees changed after creation | 791 (20.8%) | 1 (2.4%) |
| Tasks where someone was later unassigned | 204 | 0 |
| Assignment events made by someone other than the assignee | 3,642 of 4,757 (76.6%) | 16 of 30 (53.3%) |
| Assignments to invited non-users (email invitations) | 1 | 5 |

## 6. Dates

| Measure | Palatov Motorsport | ModBatt |
| --- | --- | --- |
| Share with a due date / start date / both | 70.9% / 67.7% / 67.7% | 22% / 22% / 22% |
| Completed tasks with a due date and a known completion time | 2,349 | 1 |
| Share closed after their due date (est.) | 94.8% | 100% (1 task) |
| Share closed more than 7 days late; median days late (est.) | 74.7%; 33 days | n/a (1 task) |
| Completions on the 3 busiest closing days | 410 | 2 |
| Due-date moves (changed to a different date) | 606 | 7 |
| Tasks whose due date moved | 439 (16.3% of tasks with a due date) | 2 (22.2%) |
| Due dates cleared | 89 | 0 |
| Start-date moves | 329 | 7 |
| Duration changes | 3,591 | 10 |
| Tasks with a scheduling constraint on the start date | 12 | 0 |

Caution on lateness: completion time is the last status change to Completed. Tasks were often closed in bulk clean-ups (410 completions on three days in Palatov Motorsport), so "closed after due" overstates real lateness. Treat it as an upper bound.

## 7. Dependencies

| Measure | Palatov Motorsport | ModBatt |
| --- | --- | --- |
| Dependency links | 182 | 0 |
| Tasks in any dependency | 201 (5.3%) | 0 (0%) |
| When links were made | not in data (no dependency history) | not in data |

## 8. Comments

| Measure | Palatov Motorsport | ModBatt |
| --- | --- | --- |
| Comments, total (on tasks / on folders) | 2,306 (2,280 / 26) | 146 (139 / 7) |
| Comments per task, median / p90 (all tasks) | 0 / 2 | 0 / 10 |
| Comments per commented task, median / p90 | 1 / 3 | 6.5 / 19 |
| Share of tasks with any comment | 32.4% | 39% |
| Comments with an @mention | 818 (35.5%) | 2 (1.4%) |
| Comments with no text (file-only posts) | 57 | 119 |
| Comments in the email-reply format (est.) | 178, all in 2013 | 0 |
| Emoji reactions | 1 | 0 |
| Comments per year | 2013: 378, 2014: 435, 2015: 469, 2016: 192, 2017: 380, 2018: 117, 2019: 139, 2020: 43, 2021: 99, 2022: 21, 2023: 23, 2024: 7, 2025: 3 | 2021: 123, 2022: 23 |

## 9. Attachments

| Measure | Palatov Motorsport | ModBatt |
| --- | --- | --- |
| Attachments (files), total (on tasks / on folders) | 908 (799 / 109) | 228 (59 / 169) |
| Share of tasks with any attachment | 6.8% | 22% |
| Attachments per task that has any, median / p90 | 1 / 6 | 3 / 13 |
| Total size (latest version of each file) | 1.17 GB | 115 MB |
| File size, median / p90 / max | 199 KB / 3.4 MB / 93 MB | 141 KB / 1.3 MB / 5.8 MB |
| Size bands: <100 KB / 100 KB-1 MB / 1-10 MB / 10-50 MB / >50 MB | 376 / 334 / 182 / 14 / 2 | 100 / 93 / 35 / 0 / 0 |
| Files with 2+ versions | 104 (11.5%); max 30 versions | 0 |
| Versions uploaded in total; share that were new versions of an earlier file | 1,787; 49.2% | 228; 0% |
| Upload events in history; of which posted with a comment | 1,102; 90 | 430; 127 |
| Linked cloud documents | 2 | 2 |
| Uploads per year (by upload date of latest version) | 2013: 12, 2014: 91, 2015: 201, 2016: 188, 2017: 78, 2018: 140, 2019: 35, 2020: 8, 2021: 75, 2022: 12, 2023: 54, 2024: 12, 2025: 2 | 2021: 208, 2022: 20 |

File types by extension (count). Palatov Motorsport: pdf 328, jpg 245, ods 117, png 45, xlsx 38, docx 32, (none) 20, zip 16, xls 12, bin 8, doc 7, gif 6, other 34. ModBatt: pdf 129, docx 53, jpg 9, pptx 6, ppsx 6, slddrw 6, png 5, doc 5, ai 4, sldprt 2, zip 1, xlsx 1, other 1.

Only the latest version of each file is in the backup, so sizes cover latest versions only. Older versions are counted but were not exported.

## 10. Other capabilities

| Capability | Palatov Motorsport | ModBatt | In the data? |
| --- | --- | --- | --- |
| Approvals and proofing | - | - | NOT IN DATA (no approval or proofing objects in the backup) |
| Request forms | - | - | NOT IN DATA (form submissions are not distinguishable from ordinary tasks) |
| Time logs | 16 entries, 37 h, 8 tasks (0.2%), 1 person, 2016: 5, 2017: 11 | 0 | in data |
| Timer starts | 2 | 0 | in data |
| Recurring tasks | - | - | NOT IN DATA (no recurrence rules in the backup) |
| Templates (blueprints) | - | - | NOT IN DATA (Wrike excludes blueprints from backups) |
| Dashboards and reports | - | - | NOT IN DATA |
| Custom fields | - | - | NOT IN DATA (no custom-field values in the backup; the account settings showed no custom-field setup) |
| Tags (one task filed in several folders) | 908 tasks (23.9%) | 5 tasks (12.2%) | in data |
| Users in export (all the same user type) | 18 | 5 | partly: guests vs members NOT IN DATA |
| Sharing invitations to non-users / assignment invitations | 24 / 12 | 12 / 5 | in data (events only) |
| Sharing changes on items | 228 | 15 | in data |
| Integration and bot accounts | 4 (3 Wrike system bots, 1 third-party sync integration) | 2 (Wrike system bots) | in data |
| Actions by bot accounts | 4 (reminder comments) | 0 | in data |
| Description edits / by 2+ authors together | 10,532 / 553 | 65 / 0 | in data |
| Title changes after creation | 1,538 | 12 | in data |
| Moves or re-filing between folders | 5,602 | 60 | in data |
| Items deleted (to recycle bin) | 4 | 0 | partly: items still in the recycle bin are NOT IN DATA |
| Unidentified event type ("xdays") | 22 | 0 | in data, meaning unknown |

## 11. Who used what

Counts of actions per person across both accounts, from the change history. Roles are from account status and the requester's knowledge. Former users' job roles are not recorded and can be added from the private key.

| Person | Role | Account | Tasks created | Projects created | Status changes | Completions | Assignment events | Date changes | Comments | Uploads | Time entries | Edits | Total |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Person A | owner | PM + MB | 1,739 | 23 | 1,777 | 1,411 | 2,237 | 3,142 | 626 | 861 | 0 | 12,741 | 24,557 |
| Person B | core user (requester) | PM + MB | 999 | 0 | 461 | 356 | 1,613 | 2,765 | 647 | 216 | 0 | 9,027 | 16,084 |
| Person C | former user (Wrike account deleted) | PM | 605 | 0 | 902 | 877 | 286 | 115 | 829 | 94 | 0 | 3,537 | 7,245 |
| Person D | former user (Wrike account deleted) | PM | 308 | 0 | 234 | 210 | 442 | 260 | 110 | 31 | 16 | 2,178 | 3,789 |
| Person E | former user (Wrike account deleted) | PM | 27 | 0 | 0 | 0 | 53 | 0 | 8 | 85 | 0 | 508 | 681 |
| Person F | former user (Wrike account deleted) | PM | 42 | 0 | 46 | 46 | 22 | 37 | 28 | 58 | 0 | 239 | 518 |
| Person G | user | PM | 24 | 0 | 134 | 85 | 31 | 12 | 70 | 3 | 0 | 92 | 451 |
| Person H | user | PM | 40 | 24 | 0 | 0 | 2 | 0 | 13 | 46 | 0 | 287 | 412 |
| Person I | user | PM | 23 | 0 | 53 | 27 | 17 | 18 | 7 | 42 | 0 | 62 | 249 |
| Person J | former user (Wrike account deleted) | PM | 11 | 0 | 7 | 5 | 30 | 6 | 2 | 0 | 0 | 97 | 158 |
| Person K | former user (Wrike account deleted) | PM | 9 | 0 | 2 | 2 | 18 | 4 | 8 | 0 | 0 | 59 | 102 |
| Person L | former user (Wrike account deleted) | MB | 9 | 0 | 11 | 2 | 9 | 2 | 17 | 2 | 0 | 28 | 80 |
| Person M | former user (Wrike account deleted) | MB | 2 | 0 | 2 | 0 | 2 | 16 | 9 | 20 | 0 | 18 | 69 |
| Person N | user | MB | 6 | 0 | 0 | 0 | 0 | 0 | 15 | 22 | 0 | 16 | 59 |
| Person O | user | PM | 0 | 0 | 0 | 0 | 0 | 2 | 33 | 4 | 0 | 0 | 39 |
| Person P | former user (Wrike account deleted) | PM | 0 | 0 | 0 | 0 | 0 | 0 | 5 | 23 | 0 | 2 | 30 |
| Person Q | former user (Wrike account deleted) | PM | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 22 | 0 | 0 | 22 |
| Person R | former user (Wrike account deleted) | PM | 1 | 0 | 1 | 0 | 0 | 0 | 3 | 2 | 0 | 6 | 13 |
| Person S | former user (Wrike account deleted) | PM | 1 | 0 | 0 | 0 | 0 | 0 | 1 | 0 | 0 | 5 | 7 |
| Person T | user | PM | 0 | 0 | 0 | 0 | 0 | 0 | 5 | 0 | 0 | 0 | 5 |
| Person U | former user (Wrike account deleted) | PM | 1 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 3 | 4 |
| Person V | user | PM | 0 | 0 | 0 | 0 | 0 | 0 | 4 | 0 | 0 | 0 | 4 |
| Person W | former user (Wrike account deleted) | PM | 0 | 0 | 0 | 0 | 0 | 0 | 3 | 1 | 0 | 0 | 4 |
| Person X | former user (Wrike account deleted) | PM | 0 | 0 | 2 | 1 | 0 | 0 | 0 | 0 | 0 | 0 | 3 |
| Person Y | user | PM | 0 | 0 | 2 | 1 | 0 | 0 | 0 | 0 | 0 | 0 | 3 |
| Person Z | former user (Wrike account deleted) | PM | 0 | 0 | 0 | 0 | 0 | 0 | 3 | 0 | 0 | 0 | 3 |
| Person AA | former user (Wrike account deleted) | PM | 0 | 0 | 0 | 0 | 0 | 0 | 1 | 0 | 0 | 0 | 1 |
| Person AB | user | PM | 0 | 0 | 0 | 0 | 0 | 0 | 1 | 0 | 0 | 0 | 1 |

PM = Palatov Motorsport, MB = ModBatt. Folder authorship is not in the backup (only project creators are), so folder creation is not counted per person. "Edits" covers title, description, folder-placement, importance and duration changes. Persons A and B account for 74% of all recorded actions.

## 12. Period and activity per year

**Palatov Motorsport:** first activity 2013-11-09, last activity 2026-12-12, 61,593 recorded events.

| Year | Tasks created | Completions | Status changes | Assignment events | Due-date events | Comments | Attachment uploads | Folders/projects created | Time entries | Active people |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 2013 | 682 | 104 | 122 | 292 | 136 | 378 | 17 | 75 | 0 | 4 |
| 2014 | 963 | 720 | 788 | 1,214 | 657 | 435 | 115 | 25 | 0 | 7 |
| 2015 | 588 | 687 | 726 | 951 | 657 | 469 | 267 | 30 | 0 | 12 |
| 2016 | 328 | 333 | 352 | 500 | 373 | 192 | 214 | 9 | 4 | 13 |
| 2017 | 449 | 491 | 616 | 665 | 492 | 380 | 105 | 3 | 12 | 9 |
| 2018 | 180 | 170 | 297 | 229 | 191 | 117 | 148 | 4 | 0 | 10 |
| 2019 | 303 | 262 | 411 | 411 | 533 | 139 | 39 | 2 | 0 | 8 |
| 2020 | 90 | 96 | 111 | 151 | 91 | 43 | 13 | 0 | 0 | 5 |
| 2021 | 128 | 116 | 157 | 256 | 123 | 99 | 89 | 2 | 0 | 7 |
| 2022 | 28 | 27 | 31 | 44 | 37 | 21 | 14 | 0 | 0 | 3 |
| 2023 | 54 | 10 | 10 | 21 | 16 | 23 | 67 | 34 | 0 | 5 |
| 2024 | 9 | 6 | 6 | 2 | 7 | 7 | 12 | 0 | 0 | 3 |
| 2025 | 3 | 0 | 0 | 3 | 3 | 3 | 2 | 0 | 0 | 2 |
| 2026 | 1 | 0 | 1 | 0 | 1 | 0 | 0 | 0 | 0 | 2 |

**ModBatt:** first activity 2021-03-21, last activity 2022-04-08, 1,162 recorded events.

| Year | Tasks created | Completions | Status changes | Assignment events | Due-date events | Comments | Attachment uploads | Folders/projects created | Time entries | Active people |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 2021 | 41 | 2 | 13 | 48 | 17 | 123 | 384 | 33 | 0 | 5 |
| 2022 | 0 | 0 | 1 | 0 | 1 | 23 | 46 | 0 | 0 | 3 |

"Active people" counts anyone with at least one recorded action that year (bots excluded).

## Deliverable: capability usage

Bands: **heavy** = on a quarter or more of tasks, or a daily part of the workflow over several years; **regular** = 5 to 25% of tasks, or steady use across years; **rare** = under 5% of tasks or a handful of events; **unused** = zero in data that would show it. Capabilities the data cannot show are marked NOT IN DATA, not unused.

| Capability | Usage evidence (counts, period) | Usage band | Who used it (roles) | Notes |
| --- | --- | --- | --- | --- |
| Folders | 184 folders, depth up to 5; 141 folders hold tasks (median 6, p90 75 tasks); 5,602 moves or re-filings; 2013 to 2023 | heavy | not attributable (folder authors not in the backup) | Folders were the working unit, in place of projects |
| Projects | PM: 24 projects, all created 2023, median 0 tasks, all at "Green"; MB: 23 projects (2021), median 0 tasks | rare | H (PM), A (MB) | No project ever closed by status; project length is an estimate |
| Tasks | PM 3,806 (2013 to 2026, peak 963 in 2014); MB 41 (2021) | heavy | All active people; A and B created 71% |  |
| Subtasks | PM 164 subtasks under 27 tasks (0.7%), 110 of them in 2019; depth up to 3. MB 8 under 1 task | rare | not split out by person | Burst use, not habitual |
| Custom statuses and workflows | 2 custom statuses; 19 events into them on 14 tasks (0.4%), in 2019 (2) and 2021 (17); workflow definitions NOT IN DATA | rare | not split out by person | Everything else used the 4 standard states; 83 reopens |
| Status changes (standard) | PM 3,620 changes; 3,005 Active to Completed | heavy | A, C, B, D | Bulk clean-up closings: 410 completions on 3 days |
| Multiple assignees | PM 24% of tasks have 2+ (915 tasks); MB 12% | regular | A and B made 81% of assignment events | 77% of PM assignment events were made by someone other than the assignee |
| Assignee changes | PM 21% of tasks changed assignees after creation (1,402 events) | regular | A, B |  |
| Start and due dates | PM due 71%, start 68% (start only ever set with a due date); MB 22% | heavy | A and B made 93% of date changes |  |
| Date changes | PM 606 due-date moves on 439 tasks (16% of dated tasks), 329 start moves, 3,591 duration changes | regular | A, B (see above) | Closed after due: 95% upper bound (est.), inflated by bulk closing |
| Dependencies | PM 182 links, 201 tasks (5.3%); MB 0 | regular (borderline) | Not attributable (no history) | Dates and dependencies point to timeline planning |
| Comments | PM 2,306 (32% of tasks have any; p90 3 per commented task), 2013 to 2025; MB 146 | heavy | C, B, A, D | MB comments are mostly file-only posts (119 of 146) |
| @mentions | PM 818 comments (35%); MB 2 (1.4%) | regular | not split out by person |  |
| Attachments | PM 908 files, 1.17 GB, 6.8% of tasks; MB 228 files, 115 MB, mostly on folders | regular | A, B, C, E (top uploaders) | PDF and photos dominate; some CAD and video files |
| File versions | PM 104 files with 2+ versions (max 30); 49% of all uploaded versions were new versions | regular (few files, many versions) | not split out by person | Only latest versions are in the backup |
| Approvals and proofing | none in data | NOT IN DATA | - | Backup does not capture approvals |
| Request forms | none in data | NOT IN DATA | - |  |
| Time tracking | PM 16 entries, 37 h, 8 tasks, 2016 to 2017; 2 timer starts; MB 0 | rare | D only (former user) |  |
| Recurring tasks | none in data | NOT IN DATA | - | Requester: "not really used" |
| Templates | none in data | NOT IN DATA | - | Blueprints are excluded from Wrike backups |
| Dashboards and reports | none in data | NOT IN DATA | - | Requester: not used |
| Calendar and Gantt views | views not in data; 68% of PM tasks have start and due dates, 12 tasks have start-date constraints | NOT IN DATA | - | Requester: Gantt "not really used" |
| Custom fields | none in data | NOT IN DATA | - | Account settings showed no custom-field setup (likely unused, unproven) |
| Tags (task in several folders) | PM 908 tasks (24%); MB 5 (12%) | regular | not split out by person | Wrike's way of tagging |
| Importance flag | PM 80 tasks High, 93 changes | rare | not split out by person |  |
| Guests and external users | 36 sharing or assignment invitations to non-users (PM), 17 (MB); guest vs member type NOT IN DATA | rare (invitations) | not split out by person |  |
| Email to task | 178 comments in the email-reply format, all 2013 (est.); tasks created by email NOT IN DATA | rare | Early users | Estimate from comment format only |
| Integrations | 6 bot accounts (Wrike system bots, 1 third-party sync); 4 bot actions in total (reminders); 4 linked cloud documents | rare | System | The sync integration recorded no actions |
| Spaces | NOT IN DATA (account settings showed 1 space, archived) | NOT IN DATA | - |  |
| Collaborative description editing | PM 10,532 description edits, 553 by 2+ authors together | heavy | A, B, C, D (most edits overall) | Descriptions were edited, not only written once |

Who used it refers to the Person letters in section 11: A = owner, B = core user (requester), C to F = former users with high activity.

## Method note

**What was read, and from where**

- **Raw backup files (primary source):** for each account, the Wrike backup (users.json, folders.json, tasks.json, teams.json). These hold the full change history (status, assignee, date, title, description, folder-placement, attachment and invitation events), attachment version numbers, time logs and dependencies. The archive does not keep most of this.
- **Archive (archive.sqlite, live copy from the NAS, 2026-12-23):** used only to resolve identities: merged duplicates and names given to deleted users, which feed the Person ranking and the private key. Records created in the archive after import (70 tasks, 34 folders) are not Wrike usage and were excluded. No other archive data was used, because it is a subset of the backup.
- **Attachment files on the requester's computer:** only file sizes and extensions were read, matched to attachment records by ID. All 1136 files were present.
- **Statements from the requester (not data):** account settings showed one archived space, no custom-field or custom-workflow setup, and the default workflow with 7 states. Dashboards were not used; Gantt charts, recurring tasks and email notifications were "not really used".
- All numbers come from local scripts that print aggregates only. No record contents were read to produce this report.

**NOT IN DATA vs UNUSED**

- **NOT IN DATA** (the backup or archive did not capture it, so usage is unknown): spaces; workflow definitions and state names (only 2 custom status IDs appear in history); approvals and proofing; request forms; recurring tasks; templates (blueprints); dashboards and reports; calendar and Gantt views; custom fields; guest vs member user types; tasks created by email; dependency creation dates; the recycle bin; older attachment file versions (counted but not exported); LewisFab (no backup).
- **UNUSED** (zero in data that would have shown use): dependencies, time tracking, custom statuses, file versions and importance changes in ModBatt; actions by the third-party sync integration in both accounts.
- **Rare but present** (not unused): everything else marked "rare" in the deliverable table.

**Estimates (marked est. above)**

- **Status transitions:** every task is assumed to start as Active (the Wrike default). The first transition of each task depends on this.
- **Closed after due date and days late:** completion time is the last change to Completed, compared with the final due date. Bulk clean-up closing makes this an upper bound.
- **Project length and projects live at once:** projects were never closed by status, so each project's span runs from its creation to the last activity on it or its tasks.
- **Email to task:** comments are counted when they start in the format Wrike uses for email replies. No other email signal exists in the backup.
- **Roles:** from account status (active or deleted) and the requester's knowledge, not from records.
- **People:** deleted Wrike users appear under up to two IDs. They were combined using the merges made in the archive. One low-activity ID (Person X, 3 actions) could not be matched and is counted on its own.

**Other caveats**

- "Assignment event" means one person added to or removed from a task (99.7% of events name one person). The backup does not say which, so removals are inferred from people no longer assigned at the end.
- Per-year figures use event dates in UTC.
- Wrike's change history only goes back to each account's start. Palatov Motorsport's first recorded event is 2013-11-09.
