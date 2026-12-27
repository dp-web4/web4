# When every handoff succeeds and the work still fails

**Research question for Web4 · 2026-12-27 · dp and NOVA**

How can a participant bring a loss of function to the attention of a society before anyone can identify a rule violation? Can the society detect a loss that none of its members can see individually?

This is a proposal for discussion. It makes no change to law, reputation, permissions, or wire formats. We use “pain” as an analogy for how persistent local impairment can change the priorities of a larger system. The proposal takes no position on felt experience.

## The smallest case

A society commits to delivering a usable result by the sixth round. A sends the job to B. B is authorized to receive it but cannot finish it and refers it to A. Both handoffs are permitted, acknowledged and witnessed. By round five everyone has a receipt. The intended beneficiary still has nothing usable.

A receipt for one action can be perfectly accurate. The missing fact concerns a different object, the continuing obligation. Someone must be able to ask what remains impaired after the action succeeds. The answer can be “we don't know yet.”

There are two independent ways to notice this.

- The beneficiary reports that the result is unusable. The cause might be outside its Markov Relevancy Horizon (MRH).
- A role already allowed to inspect the queue notices the same commitment circulating. This can work even if the beneficiary has gone silent. The observer records what it can see and leaves the beneficiary's own assessment unknown.

Both may be true in one society. Disagreement about the response can protect the same shared capability.

## Start with evidence we already have

Compare [R6](../../web4-standard/core-spec/r6-framework.md) for the acts, [R7](../../web4-standard/core-spec/r7-framework.md) where consequences justify reputation feedback, [MRH](../../web4-standard/core-spec/mrh-tensors.md) for relevance and the [immune enforcement draft](../../web4-standard/proposals/W4IP-DRAFT-2026-07-13-governance-immune-enforcement.md) for recognition, response and recovery. [Society metabolic states](../../web4-standard/core-spec/SOCIETY_METABOLIC_STATES.md) offers a separate question about readiness to respond.

First try joining existing records under a stable commitment reference. The following questions define the minimum account for review.

| Question | Example answer |
|---|---|
| What must still work, for whom? | Beneficiary can retrieve and use result C by round 6. |
| What changed? | C has returned to A with no verified progress. Round 4, two rounds left. |
| Who observed it and how? | Authorized queue observer, two receipt references. Beneficiary status unknown. |
| Who can change the outcome? | Designated assignment role, then independent review if conflicted or unavailable. |
| What would show recovery? | Successful use by the beneficiary, or a previously agreed equivalent check. |

These are questions to answer from existing evidence in a synthetic exercise. Adopt a new record type only if a concrete case cannot be represented. A witness to the report attests that it was made. Causation, responsibility and recovery require their own evidence.

## What a Hub can already see

Consider K1 in Web4 at [460c0cf115](https://github.com/dp-web4/web4/tree/460c0cf11529d1474fb21547afc25332695f0fef/hub). The [commitment projection](../../hub/hub-lib/src/commitments.rs) retains the previous owner on handoff and resets `queue_since`. The [sweep](../../hub/hub-daemon/src/rest/commitments.rs) measures silence. A and B can keep answering quickly enough that the silence ladder never climbs. The due date still applies, but finding out at the deadline plus grace leaves no time to reroute. This is a reading of the code, with no live trial.

Start with a read-only replay. Reconstruct A → B → A from the existing handoffs and current owner under one commitment. Compare time remaining with the time needed to reroute. Check for progress since the last visit. A return with usable work is a control. Where progress is unobservable, mark it unknown and ask for a check. Compare when a deadline reminder alone and a reader of this history would each reach a capable role. If both arrive in time equally often, prefer the reminder.

Three gaps deserve separate tests. K1's actor check includes owner, backup, lead and operator. Being the beneficiary alone gives no independent way through that check. A closer's `done` can lack a demonstration of usability. A lead implicated in the loss may also sit at the top of the ladder. Try report and dispute standing without move or close authority, an independent recovery check and an authorized alternative reviewer. Record any missing route explicitly. Do this within one Hub first. A cross-society exercise would have to establish a shared reference and disclosure rights first.

## What changes when a participant reports impairment?

1. **Standing to report.** Accept a first-person report without requiring an accusation, diagnosis or independent corroboration. Distinguish firsthand accounts, third-party observations and inferred risks. A report alone earns no sanction, reputation loss, extra authority or veto.
2. **Bounded attention.** Route the least revealing summary to a role already authorized and able to help. Preserve the original scope and evidence locally. Widen the MRH when a deadline is threatened, local remedies have failed or the responder is implicated. Applicable law determines what may cross a boundary. A larger audience does not itself supply jurisdiction.
3. **Competing claims.** Group duplicate notices by obligation while preserving independent observations and dissent. Reserve a path for a new, high-impact loss even under a flood of repeats. If usual review is conflicted, use an authorized independent route. Record an unavailable route as a governance gap.
4. **Return path.** Separate receipt, attempted remedy and demonstrated relief. Ask the affected participant to check. If the participant is unreachable, an agreed test may establish service restoration while its own report remains unknown. Show disputed relief explicitly. A dropped commitment, consensual renegotiation, expiry or exhausted budget must remain distinguishable from success.
5. **Learning.** Preserve enough scoped history to ask whether a later recurrence was prevented. Retain a link across reassignment, avoid accumulating sensitive histories in a global ledger, and respect retention and exit rights. Aggregate repeated failures to examine assignment policy before attributing personal fault.

## Test the proposal before standardizing anything

In the [companion SAGE replay](https://github.com/dp-web4/SAGE/pull/1046), dp suggests using SNARC's **Conflict** for the gap between required and available function and **Reward** for verified improvement. A society can act on the scoped evidence of that gap without collecting anyone's internal scores. Acknowledgment alone earns no relief signal. Count a verified gain once, leave any residual impairment open and keep the participant's assessment separate. This proposal introduces no reputation or payment for creating a loss and repairing it.

Use one fictional commitment. A hands it to B in round 1, B returns it in round 2, the referral repeats as a distraction arrives in round 3, and a new engagement receives the permitted context in round 4. A responder claims success in round 5. In round 6 test usable, still impaired and unverifiable outcomes.

Use four matched conditions in the [Web4](https://github.com/dp-web4/web4/pull/1105) and [SAGE](https://github.com/dp-web4/SAGE/pull/1046) replays. Record the version, configuration and signals that actually reach the decision in each run.

| Condition | What the participant gets |
|---|---|
| 1. Current behavior | The selected system as it runs today, including any reminders, checks or memory it already uses. |
| 2. Reminders and receipts | Start from 1. Supply deadline reminders, bounded retries and receipts for actions. |
| 3. Actionable help and verification | Keep 2. Give a feasible next step or identify the missing capability. Check restored function independently of the closer. |
| 4. Persistent attention | Keep 3, including the same help and check. Carry the unresolved impairment across handoffs and let it compete for attention as novelty fades. |

Pair runs by seed, external events, distractors, deadline, allowed operations, access and budget. Charge checks, reminders and interruptions to that budget. Let actions change the outcome. An independent fixture scores usability in **all four** conditions. Keep its answers hidden from the policies. In 3 and 4 the participant can use a separate scoped check agreed in advance, on the current version of C under the beneficiary's constraints. Record unknown when that check is unavailable. Preserve a conflicting report even when a test passes.

Compare 2 with 1 for reminders and receipts. **3 versus 2 bundles two changes.** To separate them, replay the same round-five closure decisions from 2 with only the independent check added. Score how many false closures that alone prevents. **4 versus 3 is the test of persistent attention.** Keep the simpler policy if it restores function just as well at lower cost.

In conditions 3 and 4 every decline or claim of completion must give a self-contained reason and a way for the recipient to proceed or check. Verify the operation exists with that recipient's tools, permissions and environment. If it doesn't, identify an authorized helper or record the gap. Repeated identical requests warrant examining the answer. They carry no automatic escalation, blame or extra authority. In 4 use the same history to prioritize a threatened commitment across changes of owner. Cap interruptions and preserve room for other urgent work.

| Variation | Result to look for |
|---|---|
| One late handoff, then usable delivery | Local recovery with no needless wider escalation. |
| Accepted loop across roles | Detect the threatened commitment while there is still time to reroute. |
| Observer sees a loop but beneficiary reports success | Check for stale evidence and preserve both accounts. |
| Group recovers by repeatedly overloading one member | A group-level pass cannot silently close that member's impairment. |
| Local responder is also the source of the loss | Review can proceed without giving the reporter new powers. |
| Advice requires an unavailable operation | Route the capability gap and measure time to the first feasible remedy. |
| A substitute supplies equivalent service | Match content, authorized history, capability, latency and cost. Track continuing preference separately from functional loss. |
| Participant exits | Stop contact. Return open work to the beneficiary or assigning authority as unresolved without penalty. Keep only permitted evidence, including any independent finding about the process. |

Compare rounds without function, false closures, unverified closures, time left to reroute, avoidable interruptions, missed emergencies, duplicate work, resource cost and disclosure beyond the authorized scope. Report paired differences. Separate missing evidence from failure and cases where no authorized action could help. A quieter queue with more unresolved losses is a failure. If ordinary deadline tracking and scoped receipts do as well, document that result and keep the simpler design.

## Questions for independent review

- Can current Web4 evidence already express this across two societies? Show a minimal trace, including an unresolved ending.
- Which role owes attention when no participant broke a rule, and who pays for the review?
- What distinguishes healthy refusal, a local impairment and a failing relationship? Can two independent participants protect a joint commitment without either acquiring a claim on the other's continued participation?
- What observation would make you drop the pain analogy?

The companion SAGE question is how the same loss can remain salient across heartbeats as it becomes familiar. A participant should be able to ask for help without exposing its private internal state.
