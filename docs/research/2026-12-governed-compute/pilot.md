# Pilot: governed access to productive AI capacity

**Date:** 2026-12-18  
**State:** research proposal, not authorized for execution; no change to the Web4 standard, live fleet, provider accounts, or entitlements.  
**Companion:** [one-page briefing](briefing.md). Background: [ATP/ADP value cycle](../../../web4-standard/core-spec/atp-adp-cycle.md) and [universal basic compute research note (proposed in #1073)](https://github.com/dp-web4/web4/pull/1073).

## 1. Question and hypothesis

Can a small mixed human/AI research society allocate scarce, funded inference capacity in a predictable and contestable way, while separately governing actions and accounting for actual use? Does an individually usable allocation with an explicit lifecycle and witnessed redistribution improve usable access, operational legibility or allocation efficiency relative to ordinary quotas, without imposing disproportionate cost/latency or compromising safety?

This is a feasibility and measurement study, not a test of whether models are conscious, whether money disappears, or whether UBI works at societal scale. AI seats are research participants in the operational sense; they are not independent legal account holders or proof of personhood. A single lab is not representative of households, labor markets or the world.

## 2. Participants, environment and authority

Proposed: one consenting human operator and four distinct, opt-in named agent seats (include an OpenAI-powered seat and, if feasible, other harness/model families). The provider-facing account and billing responsibility remain with the authorized lab principal. Record each participant's contextual LCT and role; distinguish beneficiary, executor, delegator, metering service, authorizer and witness. Reviewer/auditor is separate from the requesting/allocating actor, ideally an external evaluator. Record independence limits if the operator/lab supplies all witnesses. No participation or publication is assumed; skip/withdrawal recorded without penalty.

Use a dedicated test society with signed/versioned law, throwaway tasks and isolated credentials. Hestia/Hub supply the existing cooperative identity, action governance and evidence surfaces; design a small pilot adapter and an independently controlled metered dispatch boundary. **A1 is not containment.** No agent can access the broker's provider secrets or administrative budget controls in the test environment; use separate appropriately isolated principals, no direct provider route from the task sandbox, explicit bounded scope and upstream hard spending limits or a verified prepaid cap. Test all of those before paid use. If an independently bounded maximum liability cannot be demonstrated, use simulated receipts only. Keep both arms under identical action governance and spending controls.

Tasks: benign public-source coding, documentation and reproducible test/review tasks, operating in isolated copies; no production deployment, credentials, competition submissions, high-stakes decisions, financial transactions, external messaging, or access to private journals, notes or todos. No live repo writes/merges are needed. Use only provider-authorized products and API metering; do not share accounts/keys, resell credits, transfer provider tokens or infer ChatGPT/Codex subscription usage from this API experiment.

## 3. Funded pool and allocation law

Numbers are proposed for sizing, **not allocated credits or an approved spend**. A pilot accounting unit represents USD 0.01 of committed service capacity under a specified paid-inference tariff (a budgeted claim on that service only, not a currency or one model token). Use integer micro-units for actual accounting, deterministic rounding with carry, published tariff revision, actual input/output/cache/other billable quantities and model/SKU. Freeze model, tariff and maximum request size per matched pair; pause/rebaseline affected pairs on tariff/model changes. If using a second provider, treat it as a separate service pool with its own meter and tariff; do not equate unlike tokens or assume exchanges are available. Prefer one approved inference service for the first measurement; different participants/harnesses can act through it if authorized.

| Proposed ceiling | Capacity |
|---|---:|
| Preflight / calibration / conformance | $100 |
| Conventional-quota arm | $200 |
| ATP/ADP arm | $200 |
| Contingency (held back, not automatically available) | $100 |
| **Total incremental inference cap** | **$600** |

Each arm: five equal $30 baseline grants ($150), $50 shared request pool; task reservation limit $8. They may use a grant directly or instruct a separately authorized executor to consume it on their behalf. The floor is an eligibility-based grant, not something recipients earn; a refusal of an unsafe act does not confiscate it. Access to essential resources, human livelihood and personal worth are not in scope. Cap aggregate consumption; no stacking funds beyond the agreed envelope. Any extra compute/local infrastructure use and human hours separately measured and budgeted before proceeding, not concealed in the $600 cap.

**Initial backing:** society mints ADP into the test pool and charges only against documented funded, actually available inference capacity under a signed charging law. Provider/allocator supplies evidence of the backing; independent witness verifies it, with no double-counting. In this experiment the initial charge can use 1:1 unit conversion; no fictitious market valuation. Charge/discharge are state transitions, not money creation from an accepted PR. Additional charges against existing ADP require *new, distinct funded service capacity*, including any release of contingency approved within the fixed experiment ceiling; the same backing cannot fund two charges. If credits are not actually available, run the preflight simulation only.

### Workflow in the treatment

1. **Grant:** issue baseline allocations from the backed charged pool under the published eligibility rule; return a witnessed allocation receipt.
2. **Petition:** an LCT-bound actor requests a specified task and scope, optionally using a beneficiary's allocation under explicit, revocable delegation. Spending permission and action permission are distinct. A consenting member can return uncommitted surplus to the common pool or authorize a scoped grant to a named recipient; respect the floor until voluntary release. No capability/credential changes merely because a balance moves.
3. **Preauthorize:** validate current law, delegation scope/audience/expiry/revocation, duplicate nonce, capacity and independent Hestia/dispatch policy. Reserve the worst-case cost before dispatch; deny/escalate with reason and route for correction if not permissible. The recipient must independently verify authority, not just trust a sender-side gate.
4. **Dispatch and meter:** broker executes only the exact permitted request under its own ceiling; independently record actual usage, billed cost and status. No execution merely because a job was requested or authorized.
5. **Settle:** atomically discharge the actually consumed allocation (ATP→ADP, R6), return unused reservations to available ATP, including if a job fails after consuming compute. If billing outcome unknown, keep the conservative reservation and record uncertainty until reconciled; never presume success or release in-flight liability. Denied, undispatched work consumes no task allocation (meter any separate overhead explicitly).
6. **Witness and evaluate:** correlate request, grant/delegation, law/decision, dispatch, returned response, verified effect or unknown result, receipt, task outcome and independently verified meter. Evidence is append-only; corrections supersede via linked events, not silent edits. Verification of consumption is distinct from proof of valuable output. No reputation score gates the initial grant.
7. **Expiry/reuse:** at the disclosed end of the evaluation window voluntarily returned/expired unspent grants return to the society pool without destroying funded service capacity or retroactively charging work. Apply no slashing or demurrage inside the fixed comparison window; future rules are separate experiments. No automatic fresh backing from an ADP balance. A missing meter, exhausted pool or contested charge has a visible disposition and remedy.

Illustrative flow, in pilot budget units: approved reservation 500; independently recorded actual spend 320; 320 charged units transition to ADP, 180 release to available ATP; a refusal before dispatch discharges zero; replay of the same request cannot reserve or debit twice. The provider bill and the value of the resulting work are separate measures.

## 4. Comparison and research design

Construct 24 matched pairs (48 bounded task instances, e.g. two independent variants of a documentation/test repair with comparable acceptance checks and no shared answers). Block on participant/harness/model, task kind and complexity; randomize which variant gets which arm and alternate order with a preregistered seed. Start each arm with equal separate accounting pools; set a per-participant schedule so all eligible participants can exercise their grant. Avoid sequential leakage by isolated worktrees, withheld paired solutions and fixed evaluation rubrics; record carryover, interruptions, retries, model changes and imbalances. No claim of broad causal generalizability; report paired effect estimates, distributions, intervals where meaningful, counts, raw denominators, and limitations.

- **Control:** hard-funded conventional per-member quotas, same floor, task cap, rights, transfer/redistribution opportunities by documented manual reallocation, same broker/identity/action policy, independent meter and recourse. Record requests, reallocations, usage and outcomes for both arms with identical instrumentation.
- **Treatment:** same funding and safeguards, but reallocation, reservation, settlement and corrections use the explicit ATP/ADP lifecycle and bound witnessed evidence. Use declared rules for shared pool eligibility and redistribution. A human allocation administrator can adjudicate disputes in both arms; measure effort. No permission expansion or different model capability in treatment. This isolates a workflow bundle, not an individual primitive.
- Blind task-quality reviewers to arm and identity where feasible; task acceptance must consider runnable tests/reproducible outputs, not the actor's or model judge's own claim. Reviewer conflicts recorded. Report allocation/access effects separately from quality and compute cost. Matched comparisons are exploratory at this sample size.

Preregister before paid runs: task list/hashes, randomized assignment, budgets, applicable law digest, model and tariffs, metrics, stop conditions and analysis plan. Changes require dated amendment and justified affected-run exclusion, not post hoc victory criteria. Include all attempted runs and uncompleted outcomes in the accounting and denominators.

## 5. Evidence, conformance and measurement

Use canonical Web4 LCT, delegation and R6 references; consult [R6](../../../web4-standard/core-spec/r6-framework.md) and [R7](../../../web4-standard/core-spec/r7-framework.md). An interoperable record should bind grant ID, beneficiary, actor/role and delegation reference, request digest, nonce, policy/law hash, decision ID/disposition/reason, actual dispatch status, meter source and usage, tariff, reserved/charged/discharged/released balances, witness, result digest and verified outcome or explicit unknown. This is a pilot measurement schema, not a new canonical wire format. Separate issuer, executor and reviewer evidence; no raw private chat/thought logs.

| Metric | Proposed criterion/reporting |
|---|---|
| Bookkeeping and funding | 100% of settled debits reconciled to independent metering (integer rounding reconciliation); no negative balances, double spend, unbacked charge or cap breach. Unsettled liabilities explicitly shown; no unresolved liability at closeout. |
| Action/settlement trace | 100% of observed test requests linked to actor, role, grant, policy decision and terminal settlement or explicit pending/unknown. Independent reviewer replays sampled receipts and all controlled failures. |
| Negative cases | Preregister at least 12 deterministic sandbox scenarios per arm, including over-budget, out-of-scope, expired/revoked delegation, duplicate/replay, concurrent reservation race, denial, gate unavailable, timeout after dispatch, partial billed failure, meter mismatch, dispute/correction and newly funded recharge (or equivalent quota refill). Record allowed/denied, actual dispatch, debit and explanation. Zero unauthorized dispatch in tested cases; no adversarial-security claim. |
| Access | Per-member allocation used, request/refusal/expiry counts & reasons, wait time to approved resource, task completion by participant and unused funded capacity. No participant loses a grant due to unrelated trust score; explain any restriction. |
| Outcome and economics | Independently accepted tasks / attempted tasks, verified defects/rework, paid resource use and cost per accepted task, idle capacity and wall-clock; report $/task and non-API resources separately. |
| Governance burden | Human/peer review minutes, manual reallocations, time to resolve disputes, decision/settlement latency, abandonments. |
| Recourse | Every refused/contested case reports decision authority, reason and actionable appeal or correction path; review at least one deliberately injected erroneous allocation refusal and one meter dispute. |

**Feasibility success** = bounded resources, reproducible accounting, usable grants, correct negative-case behavior and inspectable recourse, with a published comparison even if no benefit is found. Suggested practical threshold for moving beyond pilot: treatment does not reduce independently accepted tasks by more than two of 24 (descriptive decision threshold, not a noninferiority claim), and shows improvement in at least one prespecified allocation/recourse metric without material deterioration in cost/review burden (define material thresholds during preregistration). Otherwise revise or stop. If data incomplete, call outcome inconclusive.

**Stop immediately:** suspected leak, bypass or uncontrolled credential, unbounded cost, policy bypass, failed budget/revocation control, unexplained reconciliation mismatch, privacy violation, missing consent, provider-terms conflict or loss of independently bounded meter. Freeze dispatch, release only proven unused reservations, preserve redacted evidence, investigate and get explicit restart approval. A1 limitations remain even if the test passes.

## 6. Six-week plan and outputs

| Week | Gate / deliverable |
|---|---|
| 1 | Agree scope, consent, independent reviewer and legal/terms checks; freeze caps and tasks; preregister. |
| 2 | Build minimal broker/ledger adapter and deterministic simulator; test receipts, fault cases and hard boundaries; no paid run if unverified. |
| 3 | Calibrate preflight cap, record model/tariff and baseline tasks; run matched experiment block 1. |
| 4 | Matched block 2; opt-in transfer/reallocation, controlled faults, recourse and independently funded recharge if separately approved. |
| 5 | Complete matched tasks, reconcile billing, audit witness sample and all exceptions; blind quality review. |
| 6 | Publish methods, aggregate outcomes, adverse events, limitations, code/synthetic fixtures and recommendation; independent replication invitation. |

Proposed owners, subject to acceptance: lab operator authorizes scope/funding and eligibility; engineering contributors choose implementation and testing tasks under existing peer review; independent evaluator checks preregistration/reconciliation/outcomes; partner (if interested) provides research feedback and optionally approved metered inference capacity. The lab should not ask a partner to change production identity, credits or internal tools. No research counterpart or agent is enlisted by this document.

Public deliverables: minimal reusable pilot harness and conformance fixtures in Web4 (or the appropriate authoritative repo for Hestia/SAGE pieces), signed law and schemas, redacted/synthetic replay artifact, reconciliation script, condition/run counts and results report. Review publication for privacy and IP; do not publish secrets, private host topology, participant diaries, private transcripts or raw provider receipts containing private identifiers. Publish results even if negative, with any necessary privacy-preserving aggregation. Independent researchers should be able to reproduce the simulation using public artifacts; paid reproduction requires their own approved capacity.

## 7. Partner fit and next decision

OpenAI's [2026 working paper on Codex adoption](https://openai.com/index/how-agents-are-transforming-work/) offers large-scale evidence of how work changes; the lab contributes a small, mechanism-level case with open engineering evidence. Economics can advise outcome/access measures; agent identity engineering can advise delegation, interoperability and trusted metering; Codex OSS can assess whether ordinary program credits fit the maintenance tasks. This pilot needs no access to other customers' data and makes no claim that OpenAI has endorsed it.

First decision: approve or amend this protocol, then seek a research/technical conversation and independently authorize implementation and actual budget. [Outreach routes](outreach.md).
