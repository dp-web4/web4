# web4-hub-resource-fixture: governed compute Stage A vectors

**A1 cooperative assurance; synthetic.** Test-only. Nothing here registers a
`HubEvent`, touches `hub-lib`, links into `hub-daemon`, or uses a live key or
real resource. Design: `docs/research/2026-12-governed-compute/hub-grant-settlement-design.md`
(web4 #1080, merged `10b1303a9`), §5. Build plan: shared-context
`forum/cbp-pm-governed-compute-stage-a-build-2026-12-19.md`.

| Step | Owner | State in this crate |
|---|---|---|
| 1 Vectors, red first | legion | `vectors/rows/a0*.json`: 27 vectors, 234 steps. Every vector is red against every stub. |
| 1b Contributed rows | mcnugget, pub, sprout | Open a PR to branch `legion-claude/governed-compute-stage-a-vectors`, adding `vectors/rows/b-<seat>-*.json` |
| 2 Implementation | NOVA | `impl Engine` in this crate, wire `fixture_engine()`, remove the `#[ignore]` on `conformance_against_fixture_engine` |
| 3 Review | hub, legion | NOT-SAME review at the exact head |

## Layout

```
vectors/refusal_codes.v0.json   closed enum: retry class, clears_by_waiting, plain text
vectors/fixtures.json           sample / grant40 / k2 / backing fixtures + per-op defaults
vectors/rows/*.json             the vectors (arrays of {id, rows, fixture, steps})
vectors/matcher_controls.json   negative controls for the harness itself (incl. bare "ATP" label)
vectors/red_log.json            first failing step per vector per stub (generated)
src/lib.rs                      harness: Engine trait, matcher, invariants, stubs (authority)
tools/run_vectors.py            stdlib Python mirror of the harness
tests/vectors.rs                gates (see below)
```

## How a vector runs

For each vector the harness resolves the fixture (`extends` is deep-merged),
calls `engine.reset(fixture)`, and then, for each step:

1. It resolves the op: `fixtures[f].defaults[op.kind]` is deep-merged under the
   op. An op field always wins, and an explicit `null` means "absent / not
   supplied". `petition_digest` with `base_step: N, set: {...}` is rewritten to
   a `raw` that is step N's raw petition with `set` applied. The keys are
   key-sorted and the JSON compact.
2. It calls `engine.apply(op)` and checks the response against `expect`.
3. On every response it also applies the **harness invariants**:
   - A `refused` outcome must carry a `code` from the closed enum (an unknown code fails closed), a `retry_class` equal to the enum's class for that code, and a non-empty `explanation`.
   - Any `state` carrying `charged_total` must be all non-negative integers, with `pool_free + grant_free + held + expired_stranded + discharged_adp == charged_total`. Aggregate ATP+ADP is therefore conserved on every step, not only at pinned points.
   - On a `refused` or `duplicate` outcome, the economic `state` fields must equal those of the previous reported state.

**Matching.** An `expect` object matches if every key in it matches; extra
response keys are allowed. Equality is strict JSON: `1` is not `1.0` and not
`true`. Operators are one-key objects:

| operator | meaning |
|---|---|
| `{"$present": true}` / `{"$absent": true}` | key must exist / must not exist |
| `{"$contains": s}` / `{"$not_in": [..]}` | case-insensitive substring / not one of these whole strings |
| `{"$in": [..]}` | equals one of (used only where the design leaves precedence open) |
| `{"$all": [..]}` | all sub-expectations hold |
| `{"$contains_item": e}` | some list item matches `e` |
| `{"$eq_step": N}` / `{"$ne_step": N}` | equals / differs from the same path in step N's response; `[N, "a.b"]` names another path |
| `{"$eq_prev": true}` | equals the previous reported `state` (replay) |

## Response contract (what step 2 implements)

Every response is a JSON object with `outcome` ∈ `accepted | refused | duplicate | ok | replayed | dispatched | ordinary_allowed | concurrent`.
`accepted` carries `event` ∈ the six Stage A kinds. Economic responses carry
`state` = `{charged_total, pool_free, grant_free, held, expired_stranded, discharged_adp, dead_intervals}`
(integers; intervals are `[start, end)` pairs, merged and sorted).

The op kinds are the six events (`charge`, `reserve`, `claim`, `settle`, `release`, and `allocator_status` → `ReservationUncertain`) plus the harness verbs `advance_clock`, `project`, `replay`, `restart`, `crash`, `concurrent`, `dispatch`, `deliver_notice`, `ack_notice`, `withdraw_consent`, `set_law`, `set_local_lane_config`, `read_refusal`, `reconcile`, `publish_checkpoint`, `corrupt_projection`, `decode_quantity`, `checked_add` and `petition_digest`. The vectors show each verb's fields by example. Proofs are described **semantically** (`signer`, `domain`, `tamper`, `by_reference`, `digest_over`, `wrap`). The engine's fixture signer turns those descriptions into real signatures in the domain-framed preimage. The exact framed bytes are not pinned yet (§3 L58 "to be pinned before code"); byte-level digest vectors are a follow-up that HUB and NOVA pin together. Inventing them here would fix an encoding nobody reviewed.

## The red log (step 1 "done when")

`python3 -I tools/run_vectors.py` prints the table, and `--write` regenerates `vectors/red_log.json`.
The stubs are `null` (always `unimplemented`), `happy_path` (yes to everything,
in the right shape) and `refuse_all:<CODE>` (one per enum code, 19 in all, each
well-formed). A vector is vacuous if any stub passes it, **or** if the happy-path
stub fails it only at step 0 (red at setup proves nothing about a guard). The
last column of the table lists every step at which the happy-path stub fails;
those are where the guards sit.

## Gates (`cargo test` in `hub/`, run by CI's `hub` matrix entry)

- `every_vector_is_red_against_every_stub`
- `red_log_agrees_with_python_mirror`: two independent harness implementations must give the same first-failing step for every (vector, stub) pair.
- `harness_guards_bite_their_controls`: 17 controls. Each harness guard was removed one at a time in the Python mirror, and each removal flipped at least one control. That run found two dead guards, both now covered by their own controls: the bare-ATP control was caught by `$contains` while `$not_in` was never exercised, and the enum check was masked by the retry-class lookup.
- `refusal_enum_is_closed_classed_and_covered`: every code has a class, `clears_by_waiting` is true exactly for `wait_for_state`, and every code is exercised by a vector or listed in `uncovered_in_stage_a` with a reason.
- `no_hub_member_depends_on_the_fixture`: scans `hub/Cargo.lock`. A synthetic lock with the forbidden edge is checked first, so the scan is seen failing.
- `fixture_crate_is_never_published`
- `conformance_against_fixture_engine`: `#[ignore]` until step 2.

## Open points for NOVA / cbp-pm (pinned one way here, easy to flip)

1. **`GRANT_INSUFFICIENT` class:** pinned `needs_authority_or_party_act` (pub P1 primary). cbp listed it under both classes.
2. **`BACKING_CONFLICT` class:** pinned `change_request`, which **deviates** from cbp's draft `wait_for_state`. Stage A has no backing release, so an overlapping commitment never clears by waiting.
3. **`CALENDAR_OVERLAP` vs `SLOT_CAP`:** on the 1-slot fixture an overlap is `CALENDAR_OVERLAP` (L112); on k=2 a full window is `SLOT_CAP` (L97). The vectors follow the design examples. The rule is roughly "SLOT_CAP when k>1 and every slot is taken", and NOVA should state it.
4. **Precedence of a changed proof under a used ID that also overlaps:** pinned `CONFLICTING_DUPLICATE` (idempotency before economics), in A11 step 5.
5. **`REVIEWER_UNAVAILABLE`** is declared uncovered. No Stage A act is specified as refusing for lack of a reviewer.
6. Two steps use `$in` because the design leaves the code open: forged delegation (A38) and the second cause on an already-uncertain reservation (A34).
7. **Uncertain hold scope:** the vectors pin that an uncertain hold blocks its own window, and that capacity outside it stays admissible (A40). They do not pin an epoch-wide freeze. §4 L74 says "freeze affected reservation/epoch"; if the intent is epoch-wide, A40's last step flips.
