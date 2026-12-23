# Web4 Changelog

This file consolidates release notes across the package family. Per-package CHANGELOGs may have more granular history (e.g. `web4-standard/implementation/sdk/CHANGELOG.md`).

The Web4 package family currently consists of:

- **`web4-sdk`** (Python) — high-level SDK at `web4-standard/implementation/sdk/` (previously published on PyPI as `web4`; renamed because that PyPI name is held by an unrelated dormant project). `import web4` unchanged.
- **`web4-core`** (Python + Rust crate) — core primitives, PyO3 bindings. `pip install web4-core` / `cargo add web4-core`.
- **`web4-trust`** (Python wheel) / **`web4-trust-core`** (Rust crate + npm WASM bindings) — trust tensors and the trust ledger. `pip install web4-trust` / `cargo add web4-trust-core` / `npm install web4-trust-core`.
- **`web4-policy`** (Rust crate, `cargo add web4-policy`, first published 2026-10-15) and the hub crates **`web4-hub-lib`**, **`web4-hub-plugin`**, **`web4-hub-daemon`** (binary `hub`) — hub first publish pending (see below).

## Unreleased

### web4-core (next release after 0.4.0)

- **BREAKING (public vocabulary): `SocietyRole::Relations` — base-mandatory roles go from 9 to 10**
  (`society-roles.md` §2.11, dp's ruling of 2026-12-09). New wire value `"relations"`;
  `is_base_mandatory()` and `base_mandatory()` include it (10 roles, spec order, Relations last).
  Relations takes the outside half of what §2.10 Membership held: requests from other societies and
  outside entities to establish a relationship (accept, refuse, revoke), conducting those
  relationships, and proposing what outsiders can reach. It cannot commit the society (joining or
  federating with another society, resource obligations, terms that change law): those need the
  Sovereign or the act the law names. Membership narrows to admission, the roster, removals and
  members' questions; its description no longer mentions outside relationships. A society missing
  only Relations fails `validate_minimum_viable()` and `go_operational()`; `Society::bootstrap`
  fills it with the founder. Exhaustive matches on `SocietyRole` need a new arm. Same landing unit:
  Python SDK (`SocietyRole.RELATIONS`), conformance vectors (`society-roles.json` 0.4.0: soc-001 /
  role-001 → 10, new mvs-005), WASM binding source (`"relations"`, `baseMandatory()` → 10; the
  committed `web4-trust-core/pkg/` is rebuilt with wasm-bindgen 0.2.126 + wasm-opt -O, cargo under
  cargo-serial) and the hub.
- **BREAKING (public vocabulary): `SocietyRole::Membership` — base-mandatory roles go from 8 to 9**
  (`society-roles.md` §2.10). New wire value `"membership"`; `is_base_mandatory()` and
  `base_mandatory()` include it (9 roles, spec order, Membership last). Membership is the
  society's front door: admission, outside relationships, and what the society exposes. A society
  missing only its Membership now fails `validate_minimum_viable()` and `go_operational()`.
  `Society::bootstrap` already fills every base role with the founder, so Membership is filled at
  genesis as §2.10 requires. Citizen's description is now "Base standing" (it was "Base membership
  role"), and Administrator's is lifecycle *after* admission. Exhaustive matches on `SocietyRole` in
  downstream code need a new arm. Paired in the same landing unit with the Python SDK
  (`SocietyRole.MEMBERSHIP`, `BASE_MANDATORY_ROLES`), the conformance vectors
  (`society-roles.json` 0.3.0: soc-001/role-001 → 9, new mvs-004), the WASM binding source
  (`new WasmSocietyRole("membership")`, `name()` arm, `baseMandatory()` → 9; the committed `pkg/`
  is rebuilt with wasm-bindgen 0.2.126 + wasm-opt -O, cargo under cargo-serial) and the hub.

### hub

- **A planning form from an older checklist is refused before anything is written** (#1091 item 3). The
  "Plan an event" form now carries the checklist's revision (a digest of its steps, in order). Under the
  write lock, `POST /h/:token/plan` re-reads the checklist and answers 409 with "reload your chapter page"
  if the form's revision is missing or differs, so no event, job or email is created. A ticked id the
  checklist no longer has is passed to `plan_event` and refused, where it used to be dropped silently. No
  ledger change, nothing to migrate. A chapter page opened before the upgrade must be reloaded once before
  planning.
- **A moved event's jobs keep their own steps** (#1091 item 2). A checklist job now records the id of
  the step it was opened for (`CommitmentOpened.step_id`, serialized only when set, so earlier entries
  hash as before). Moving an event reads each step's current distance by that id, so a step whose label
  ends another's ("Confirm" and "Venue: Confirm") no longer lands 19 days late, and renaming a step keeps
  its jobs. A job opened before this has no id. A move matches its exact title, and if that is ambiguous,
  it keeps the job's own distance from the event. Nothing to migrate. **A hub that has planned an event
  with this binary can't go back to an older one**: the older one drops the field when it re-hashes the
  entry. **Back up the society directory before upgrading.** A step id keeps its jobs across a rename, so
  reusing an id for genuinely different work re-dates that id's existing jobs: give new work a fresh id.
- **Email to the chapter is filtered before it becomes a job** (same PRD, slice S2). `hub-intake` now
  reports what the mailbox's provider said about the sender and whether the headers say newsletter or
  automatic reply; the hub applies the rules, keeps what it sets aside for 30 days, and shows it to whoever
  holds Intake with "Not spam" and "Block sender". New `intake.json` keys: `authserv_id` (needed for the
  sender check), `own_lists` (**set it if the chapter's address is a mailing list**, or every email reads as
  a newsletter) and `dns_server`. `ignore_from` is copied into the hub's list once and is deprecated. New
  events: `intake_filtered`, `intake_released`, `intake_list_changed`. Restart the hub before `hub-intake`.
- **Chapter lead and Intake are roles** (`hub/docs/PRD_CHAPTER_ROLES_INTAKE_MEMBERSHIP.md`, slice S1). A
  hub with a committee flagged `inbox` gets both roles from it on the first sweep after upgrade, with the
  same people. After that, chapter leads are asked and accept (a second lead confirms when there is one),
  roles can be handed back with up to 30 days' notice, and the chapter always keeps a lead who isn't
  leaving. New email goes to whoever holds Intake. The roster no longer sets who leads the inbox
  committee; the operator's committee route still does, recorded as the Sovereign's. `CommitteeSet.set_by`
  now names the person who made the change. New events: `chapter_role_held`, `role_offered`,
  `role_offer_confirmed`, `role_offer_answered`, `chapter_role_notice_given`, `commitment_backup_changed`. **A hub that has written
  these can't go back to an older binary**, which doesn't know them.
- **`hub init` fills Relations at genesis.** `FOUNDER_ROLES_AT_GENESIS` is now Sovereign + Citizen +
  Membership + Relations, all with the Sovereign LCT. `unfilled_base_roles()` reports Relations for a
  hub whose society predates this change; `hub assign-role <dir> relations <lct>` fills it (CLI
  `parse_role`, admin role form + JS canonical-name list, and law `KNOWN_ROLES` accept `relations`).
  `hub/docs/ROLES.md` moves outside relationships from Membership to Relations.
- **`hub init` fills Membership at genesis.** `FOUNDER_ROLES_AT_GENESIS` is now Sovereign + Citizen +
  Membership, all with the Sovereign LCT (`Charter::found` names no other filler); the other six base
  roles still start unfilled. `unfilled_base_roles()` reports Membership for a hub whose society
  predates this change; `hub assign-role <dir> membership <lct>` fills it (the CLI `parse_role`,
  admin role form + JS canonical-name list, and law `KNOWN_ROLES` all accept `membership`).

## web4-core 0.4.0, web4-trust-core / web4-trust 0.3.0, web4-policy 0.1.0, hub 0.1.0-alpha.0 — partly published

**Published to crates.io 2026-10-15** from `main` at `ca02ee2c`: `web4-core` 0.4.0, `web4-trust-core` 0.3.0,
`web4-policy` 0.1.0. **Not yet published:** the hub crates, the `web4-core` / `web4-trust` wheels and the
`web4-trust-core` npm package (tracked in #904). Publish order, each after the previous is indexed:
`web4-core` → `web4-trust-core` + `web4-policy` → `web4-hub-lib` + `web4-hub-plugin` → `web4-hub-daemon`; then the
`web4-core` / `web4-trust` wheels and the `web4-trust-core` npm package.

- **Publishability:** every intra-repo path dependency now also declares a version (crates.io
  refuses path-only deps); `web4-hub-daemon` pins `web4-hub-lib` / `web4-hub-plugin` to `=0.1.0-alpha.0`.
- **Hub crate names:** the three hub crates publish as `web4-hub-lib`, `web4-hub-plugin` and
  `web4-hub-daemon`. A crates.io name is permanent, and bare `hub-*` is too generic to claim
  (GPT release review, #861). Their library names stay `hub_lib` / `hub_plugin`, so code is
  unchanged. A path consumer must name the package:
  `hub-plugin = { package = "web4-hub-plugin", path = ".../hub/hub-plugin" }`.
- **`web4-hub-daemon` packaging fix:** its embedded starter law was `include_str!`'d from
  `../../examples/`, outside the crate, so the published tarball could not build.
  `hub-daemon/starter-law.yaml` is now a symlink to the canonical `hub/examples/starter-law.yaml`;
  cargo packages the contents.
- **web4-trust-core 0.2.0 → 0.3.0** (crate, `web4-trust` wheel, npm): carries the T3/V3 canonical
  tensor migration, the Talent no-decay fix and the `computeReputation` signature change below.
  The committed npm `pkg/` build dated from 0.2.0 (2026-05-15) and still exported the old
  3-argument `computeReputation`; it is rebuilt (`wasm-pack build --target web --features wasm
  --no-default-features`).
- The PyO3 binding crate (`web4-python`) is aligned at 0.4.0 and marked `publish = false`: it
  ships to PyPI as `web4-core` via maturin, never to crates.io.

### web4-core 0.4.0

- **BREAKING (public vocabulary): `SocietyRole::Maintainer` — base-mandatory roles go from 7 to 8**
  (`society-roles.md` §2.8, PR #857). New wire value `"maintainer"`; `is_base_mandatory()` and
  `base_mandatory()` include it (8 roles, spec order, Maintainer last). A society missing only its
  Maintainer now fails `validate_minimum_viable()` and `go_operational()`. Exhaustive matches on
  `SocietyRole` in downstream code need a new arm. Paired in the same landing unit with the Python
  SDK (`SocietyRole.MAINTAINER`, `BASE_MANDATORY_ROLES`), the conformance vectors
  (`society-roles.json` 0.2.0: soc-001/role-001 → 8, new mvs-003), the WASM binding
  (`new WasmSocietyRole("maintainer")`, `baseMandatory()` → 8; `pkg/` rebuilt) and the hub
  (`unfilled_base_roles()` reports Maintainer; `hub assign-role maintainer`; admin role form;
  law `KNOWN_ROLES`).

- **FIX (`role::RoleAssignment`): rotation carried the outgoing occupant's merit, and recorded nothing.**
  `rotate()` reassigned the filling entity and left `role_trust` / `role_value` untouched, so a
  reader taking either as "this occupant's record" got the previous occupant's. It was also the only
  mutator that wrote no `RoleEvent` — adding a *secondary* holder was recorded while replacing the
  entity the role's authority binds to was not. The tensors are **preserved** (the role's history
  across all its occupants is what merit-based role-filling reads), and the occupant is now an axis:
  `observe_occupant_trust` / `observe_occupant_value` file an observation under
  `RoleAssignment::occupant_dimension(entity)` — a canonical `filled_by:<uuid>` sub-dimension — so
  each tenure accumulates separately. New `RoleEventKind::FillerRotated` marks the boundary.
  **Migration:** none for stored data — nothing in the workspace wrote either field before this
  change. New code must write through the `observe_occupant_*` helpers rather than the root
  dimension; a root observation carries no occupant attribution and becomes unattributable at the
  next rotation.

- **FIX (spec conformance, audit C192-N1): Talent no longer decays through inactivity.**
  `T3::decay` (web4-core) and `t3_apply_decay` (web4-trust-core) both violated protocol
  invariant t3v3-012 ("Talent MUST NOT decay") — trust-core used the LITERAL `0.995` value
  spec §10.4 names as violating. Talent score, weight, and Talent-parented sub-dimensions
  now pass through untouched (matching the Python SDK reference). Live via public
  `EntityTrust::apply_decay`; no known production caller in the fleet, so no stored trust
  needs repair.
- **`EntityType::Society`** — new variant for law-bearing collectives (canon §2.3). For
  *discrimination*, not trust (same 0.5 coherence prior as Organization): Phase-2
  `society_conferred` provenance must check the conferring entity is a society. Python
  bindings mirror the variant. **Serde note:** documents carrying `"society"` fail to
  deserialize on pre-0.4.0 readers (additive enum variant — standard minor-version rule).
- **Why 0.4.0 (bump already made in `Cargo.toml`):** crates.io `0.3.0`
  was taken by the 2026-07-10 04:42Z publish, which predates the merged
  `compute_reputation` signature fix — main's content has moved past the published 0.3.0.

- **BREAKING (Rust + JS/wasm): `compute_reputation` signature** — now takes the subject's real
  tensor baselines: `compute_reputation(quality, t3_from, v3_from, rule, reason, factors)`
  (wasm: `computeReputation(quality, t3From, v3From, rule, reason)`). Previously `from_value`
  was fabricated as `0.5` and `change` could exceed the clamped movement; now `from`/`to` are
  real and `change = to − from` post-clamp. Migration: pass your subject's current T3/V3
  averages (use `0.5, 0.5` only for genuinely neutral subjects).

## web4-core 0.3.0 — 2026-07-09 (single-package release)

`web4-core` only (Rust crate + Python wheel); the trust family stays at 0.2.0. Closes the 18-commit gap accumulated since 0.2.0 (2026-05-15). 171 tests green at publish; `cargo publish --dry-run` + fresh-venv wheel install verified first. Tags: `web4-core-rust-v0.3.0`, `web4-core-py-v0.3.0`.

### Added

- **Role entities** (#489): `RoleEntity` / `RoleExtension` / `RoleRegistry` — orchestration roles as first-class `EntityType::Role` LCTs with typed affordances (Tool/Channel/Repo/WriteClass/CliFlag), responsibilities, MRH scope + ATP budget, and sovereign-issued LCT binding. The Phase-1→2 bridge for role orchestration (and the load-bearing primitive for foreign-agent onboarding).
- **Act primitive + time/events axis** (#369, #384): witnessed action grammar with `Act.kind`, `requires_council` as default-not-law, and `ReputationDelta`.
- **Constellation role enum + provenance-strength fold** (#457): published capacity roles; `SovereignStrength` fail-closed to `Placeholder` for non-hub-verified claims.
- **Recursive vault** (`web4_core::vault`): Argon2id + ChaCha20-Poly1305, per-item independent locking, memory-only unlock, `DerivedKey::from_bytes`, self-framing seal/open.
- **EUDI / W3C-DID stack** (`did` / `sd_jwt_vc` / `oid4vc`): signer-agnostic SD-JWT-VC issuance, OID4VCI holder-proof, `jwt_payload_claim` for external-signer validation, unverified peek helpers.

### Changed

- **Canonical T3/V3** (#445): `EntityTrust` migrated to the canonical `web4_core::t3::T3` / `v3::V3` tensor types — one tensor source across the dependency graph.

### Fixed

- **`RoleExtension` defaults + `affords()` were fail-OPEN** (#492, CBP review F1–F3 on #489): affordance checks now fail closed — absence is denial.

## 0.2.0 — 2026-05-15 (package family release)

First coordinated release closing the publish-vs-main gap flagged by Nova 2026-05-15. Brings `web4-core`, `web4-trust-core` (Rust + Python + npm WASM) up to the body of work accumulated since April 28 v0.1.1 — roughly 17 days and 66 commits of substantive spec, SDK, and conformance work.

### Spec additions

- **Inter-society protocol** (`core-spec/inter-society-protocol.md`): society genesis (self-bootstrapped + federation-based), three-option first-contact protocol, ATP reification sovereignty (form/substance distinction), secession/dissolution, witnesses-as-encompassing-society notaries.
- **Society roles** (`core-spec/society-roles.md`): three-tier role taxonomy (base-mandatory / context-mandatory / optional), corporate analogues (Sovereign / Law Oracle / Policy-Entity / Treasurer / Administrator / Archivist / Citizen), fractal composability semantics, audit implications.
- **MCP protocol** amendments (`core-spec/mcp-protocol.md`):
  - §1.1 MCP as the inter-society interface (per the Web4 equation, MCP IS the cross-society interaction layer)
  - §7.3 MCP actions as R7 transactions
  - §7.4 Cross-society LCT envelope
  - §7.5 Cross-society witnessing and R7 reputation propagation
  - §7.6 Cross-society R7 failure modes
  - §7.7 (WIP) Referent-grounded exchange rate negotiation

### SDK additions (`web4-sdk` 0.27.0, formerly published as `web4`)

- Society Roles module: `SocietyRole`, `RoleAssignment`, `bootstrap_society_roles`
- Cross-society types: `CrossSocietyContext`, `ReputationEnvelope`, `MCPContextResource`
- Constraint alignment with Rust (`threshold` + `hard`) — full cross-language parity
- Conformance test runner: 35 vectors, 39 tests (8 xfailed gaps documented)
- `validate_minimum_viable()` for cross-language parity with Rust
- 23 modules, 369 exports, 2709 tests

### Conformance + cross-language parity

- 35 operator-created conformance test vectors at `testing/conformance/`, wired into pytest (Sprint 52)
- T3/V3 specs-schemas-Python-Rust alignment (web4-core: 38 tests; web4-trust-core: 57 tests)
- WASM bindings published for Society, SocietyRole, RoleAssignment, ATPAccount, R7Action

### Documentation discipline

- README "Findings vs Framings" split (quantitative findings vs theoretical framings/positions)
- Authorship & Methodology disclosure (work is substantially AI-assisted; documented as a relevant methodological fact)
- Whitepaper refactor to match the README discipline (Appendix J: Authorship & Methodology, Findings/Framings table in Conclusion)
- Linux/GNU/distribution framing replaces TCP/IP analogy in README positioning

### Packaging notes

- **PyPI rename**: the Python SDK is now `web4-sdk` (previously `web4`). The PyPI name `web4` is held by an unrelated dormant project (author Sahil Prasad, continual.ai, last release 0.0.1). Renaming avoids ambiguity. The Python import path is unchanged — `from web4 import ...` works as before.
- **First-time publishes**: `web4-core` (Rust crate, crates.io), `web4-trust-core` (Rust crate, crates.io), `web4-trust` (Python wheel, PyPI), `web4-trust-core` (npm WASM). Previously these were tagged in git but never published to their respective registries.

## Earlier history

- **0.1.1 (2026-04-28)** — fix Python import path (`web4_core/__init__.py` missing in 0.1.0 was yanked), canonical T3/V3 docstring framing.
- **0.1.0 (2026-04-27)** — initial release of `web4-core` and `web4-trust-core` to PyPI / crates.io tagged but not all channels populated (yanked on PyPI due to broken import path; see 0.1.1).

For pre-0.1 history, see the per-package CHANGELOGs and the SDK-specific changelog at `web4-standard/implementation/sdk/CHANGELOG.md`.
