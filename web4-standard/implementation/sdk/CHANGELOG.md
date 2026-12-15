# Changelog

All notable changes to the Web4 Python SDK.

## [Unreleased]

### Changed
- **BREAKING: 10 base-mandatory roles** — `SocietyRole.RELATIONS` (`"relations"`,
  `society-roles.md` §2.11: the society's relationships with outside parties) added and included in
  `BASE_MANDATORY_ROLES` (now 10, spec order, Relations last); `bootstrap_society_roles()` returns 10
  assignments and `validate_minimum_viable()` reports a missing Relations. `SocietyRole.MEMBERSHIP`'s
  description narrows to admission, the roster, removals and members' questions. Parity with
  `web4-core`, pinned by exact-wire tests and conformance vectors role-001 / mvs-005
  (`society-roles.json` 0.4.0).
- **BREAKING: 9 base-mandatory roles** — `SocietyRole.MEMBERSHIP` (`"membership"`,
  `society-roles.md` §2.10, the society's front door: admission, outside relationships, and what
  the society exposes) added and included in `BASE_MANDATORY_ROLES` (now 9, spec order,
  Membership last); `bootstrap_society_roles()` returns 9 assignments and
  `validate_minimum_viable()` reports a missing Membership. `SocietyRole.CITIZEN`'s description is
  now "Base standing"; `ADMINISTRATOR`'s is lifecycle after admission. Parity with `web4-core`
  `SocietyRole::base_mandatory()`, pinned by exact-wire tests on both sides and conformance
  vectors role-001 / mvs-004 (`society-roles.json` 0.3.0).
- **BREAKING: 8 base-mandatory roles** — `SocietyRole.MAINTAINER` (`"maintainer"`,
  `society-roles.md` §2.8) added and included in `BASE_MANDATORY_ROLES` (now 8, spec order,
  Maintainer last); `bootstrap_society_roles()` returns 8 assignments and
  `validate_minimum_viable()` reports a missing Maintainer. Parity with `web4-core`
  `SocietyRole::base_mandatory()`, pinned by exact-wire tests on both sides and conformance
  vectors role-001 / mvs-003.

## [0.28.0] - 2026-05-19

Cross-society MCP types, conformance xfail resolution, error taxonomy expansion.

### Added
- **Cross-society MCP types** (PR #195) — implements §7.3–7.6 from `mcp-protocol.md`:
  `CrossSocietyContext` envelope for cross-society MCP calls (§7.4),
  `ReputationEnvelope` for signed R7 action outcomes (§7.3),
  `MCPContextResource` for context resource definitions (§6.3),
  `OutcomeClass`, `PropagationScope`, `CrossSocietyInteractionType` enums.
  7 new exports (369→376).
- **`CrossSocietyError` class** (PR #199) — 7th error category subclass with 6
  `ErrorMeta` registry entries for §7.6 cross-society error codes (24→30 total codes,
  6→7 categories).
- **Cross-society test coverage** (PR #199) — 37 new tests covering enum values,
  construction, defaults, `to_dict`/`from_dict` round-trips, frozen checks, and
  package-level import verification.

### Changed
- **3 conformance xfails resolved** (PR #210) — reconciled test vectors `t3-002`
  (weighted aggregate), `t3-006` (talent decay invariant), and `r7-rep-001` (V3
  valuation scope) with normative spec. Conformance: 34 passed / 5 xfailed
  (was 31/8).

### Summary
376 exports, 2749 tests (2744 passed, 5 xfailed conformance gaps), 23 modules,
mypy --strict clean, ruff clean.

## [0.27.0] - 2026-05-15 (renamed to `web4-sdk` for PyPI release)

### Packaging
- **PyPI distribution name renamed: `web4` → `web4-sdk`.** The unsuffixed `web4`
  name on PyPI is held by an unrelated dormant project (author Sahil Prasad,
  continual.ai, single release 0.0.1). Renaming avoids ambiguity for users who
  `pip install web4`. The **Python import path is unchanged** — `from web4 import T3, V3, LCT, ...`
  continues to work exactly as documented. Only the install command changes:
  `pip install web4-sdk` (or `pip install -e .` from a clone).
- This is the first PyPI release of the SDK under any name. Prior internal version
  bumps (through 0.27.0) reflect development history that did not surface on PyPI.



Sprints 41-42, 50-52: Society roles, constraint alignment, conformance test runner, cleanup.

### Added
- **Society Roles module** (Sprint 50 T1, PR #185) — new `web4/role.py` module (23rd SDK
  module). `SocietyRole` enum (7 base-mandatory + 2 context-mandatory roles), `RoleAssignment`
  dataclass (role-LCT binding, T3/V3 per role, rotation, multi-holder support),
  `bootstrap_society_roles()` (solo-founder genesis per inter-society-protocol.md §2.1).
  4 new exports (368 total at time of merge). 43 new tests.
- **`validate_minimum_viable()` function** (Sprint 51 T1, PR #187) — validates society
  role assignments against inter-society-protocol.md §6.2 requirements: base-mandatory
  completeness, internal differentiation (>=2 fillers when operational), witnessing
  capacity (Witness or Auditor). Cross-language parity with Rust
  `Society::validate_minimum_viable()`. 1 new export.
- **Conformance test runner** (Sprint 52 T1, PR #189) — `tests/test_conformance.py`
  exercising 35 operator-created cross-language conformance vectors from 4 suites:
  tensor ops (8), ATP (11), R6/R7 (8), society/roles (8). 39 new tests (31 pass,
  8 xfailed conformance gaps documenting genuine cross-language divergences).
- **CI quickstart smoke** (Sprint 42 T1) — `examples/quickstart.py` now runs in the
  CI `wheel` job against the installed wheel. API breakage in the quickstart fails CI.

### Changed
- **`Constraint` dataclass aligned with Rust** (Sprint 51 T1, PR #187) — `value: Any`
  replaced with `threshold: float` + `hard: bool = True`. Updated serialization,
  JSON schemas, and test vectors. Cross-language parity with Rust `Constraint`.
- **`role` module added to CLI `info` and `selftest`** — `web4 info` now reports 23
  modules (was 22). `web4 selftest` now verifies `web4.role` import.
- Version bumped from 0.26.0 to 0.27.0.
- 2709 tests (2701 passed, 8 xfailed). 369 exports. 23 modules + MCP server.

### Removed
- **Dead `web4_sdk.py` removed** (Sprint 41 T1) — async HTTP client for nonexistent
  services, not distributed in wheel. Deleted along with its 14 tests.

## [0.26.0] - 2026-04-17

Sprints 35, 37, 38: CI quality gate hardening — strict mypy, ruff lint, ruff format.

### Changed
- **CI workflow hardening** (Sprint 35 T1, PR #158) — `mypy --strict` in CI now
  matches local pyproject.toml config (was `--ignore-missing-imports`). New wheel
  verification job: builds wheel, installs in isolated venv, runs `web4 selftest`
  and `web4 info`. Catches packaging regressions like Sprint 30's 4 bugs automatically.
- **Ruff lint cleanup + CI enforcement** (Sprint 37 T1, PR #161) — fixed 239 lint
  issues (source: 10, tests: 229). CI now enforces `ruff check web4/ tests/test_*.py`
  on every PR. Per-file-ignore E402 for test files.
- **Ruff format codebase-wide + CI enforcement** (Sprint 38 T1, PR #162) — applied
  `ruff format` to 70 files (web4/ + tests/). CI now enforces `ruff format --check`
  on every PR, matching the same path scope as `ruff check`.
- Version bumped from 0.25.0 to 0.26.0.
- 2627 tests passing. 364 exports. 22 modules + MCP server.
- CI now enforces three quality gates on every PR: `mypy --strict`, `ruff check`,
  `ruff format --check`, plus wheel build + selftest verification.

## [0.25.0] - 2026-04-12

Sprint 30 T1a: Trust CLI subcommand. Sprints 32-33: Archive cleanup.

### Added
- **`web4 trust` CLI subcommand** (Sprint 30 T1a, PR #147) — 7th CLI command.
  Wraps `evaluate_trust_query()` for command-line trust evaluation. Two modes:
  CLI flags (`--actor`/`--target`/`--role` + optional `--dimension`/`--disclosure`/
  `--stake`) and `--file` for JSON input. Outputs JSON trust query response. 13 tests.

### Changed
- Version bumped from 0.24.0 to 0.25.0.
- CLI: 7 subcommands (info, list-schemas, validate, roundtrip, generate, selftest, trust).
- 2627 tests passing (up from 2614 in v0.24.0). 364 exports.

### Removed
- **Archive cleanup** (PRs #151, #153) — moved 130+ standalone reference implementation
  files from `implementation/` to `archive/`. No SDK code changes; repository hygiene only.

## [0.24.0] - 2026-04-11

Sprint 32: Deployment verification CLI command.

### Added
- **`web4 selftest` CLI command** (Sprint 32 T1) — automated deployment verification
  that checks: (1) all 22 modules import successfully, (2) schema registry loads with
  expected schema count, (3) all 23 dispatcher types generate and round-trip with
  fidelity. Supports `--verbose`/`-v` for per-phase progress. Exits 0 with summary
  on success, exits 1 with error details on failure. The SDK equivalent of `git fsck`
  — any user can verify their `pip install web4` works correctly.

### Changed
- Version bumped from 0.23.0 to 0.24.0.
- CLI: 6 subcommands (info, list-schemas, validate, roundtrip, generate, selftest).
- 2614 tests passing (up from 2610 in v0.23.0). 364 exports.

## [0.23.0] - 2026-04-11

Sprint 29: CLI test coverage hardening. Sprint 30: Distribution verification and
roundtrip fidelity bug fixes.

### Fixed
- **LCT `to_jsonld()` roundtrip fidelity** (Sprint 30 T1b) — `to_jsonld()` now
  includes `@type: "web4:LinkedContextToken"` so that `from_jsonld()` can dispatch
  correctly. Previously omitted per spec §2.3, but broke roundtrip fidelity.
- **LCT JSON Schema `@type` rejection** (Sprint 30 T1b) — schema now allows
  optional `@type` property instead of rejecting valid documents that include it.
- **DictionaryEntity `from_jsonld()` lct_id loss** (Sprint 30 T1b) — `from_jsonld()`
  now preserves `lct_id` from the original document instead of silently dropping it.
- **`pyproject.toml` license deprecation** (Sprint 30 T1b) — license field updated
  to SPDX format (`"MIT"` string), fixing setuptools deprecation warning.

### Changed
- Version bumped from 0.22.0 to 0.23.0.
- **CLI test coverage** (Sprint 29 T1) — refactored `test_cli.py` from subprocess-only
  to in-process `main(argv)` + `capsys`, making coverage visible to pytest-cov.
  `__main__.py` coverage: 15.8% → 90.6%. Overall SDK coverage: 96.2% → 97.8%.
- 2610 tests passing (up from 2600 in v0.22.0). 364 exports.
- All 23 `generate()` types now pass roundtrip fidelity (generate → from_jsonld →
  to_jsonld = identical). Verified from installed wheel in isolated venv.
- LCT test vectors updated (10 vectors, all with `@type`). `schema_registry.json` rebuilt.

## [0.22.0] - 2026-04-08

Sprint 28: MCP process_action tool and v0.22.0 release housekeeping.

### Added
- **`web4_process_action` MCP tool** (Sprint 28 T1) — 8th MCP server tool. Wraps
  `process_action_outcome()` for MCP clients. Accepts simple parameters (action_type,
  status, actor, role, rules JSON, profile_roles JSON, atp_stake), constructs R7Action +
  ReputationEngine + TrustProfile + ATPAccount internally, returns updated T3/V3 tensors,
  ATP settlement (commit/rollback), and reputation delta. Completes 3-for-3 behavioral
  function coverage in the MCP server. 15 tests.

### Changed
- Version bumped from 0.21.0 to 0.22.0.
- MCP server: 7 → 8 tools (added `web4_process_action`).
- 2600 tests passing (up from 2585 in v0.21.0). 364 exports.
- CHANGELOG v0.21.0 entry updated: corrected PR #137 → #143.

## [0.21.0] - 2026-04-07

Sprint 25: Indirect trust resolution through MRH graphs.

### Added
- **Indirect trust resolution** (Sprint 25 T1) — `resolve_trust()` in `web4/trust.py`.
  Third behavioral function in the SDK: composes `MRHGraph.trust_between()` (scalar path
  trust with decay) with `TrustProfile.get_t3()` (per-role T3 tensors) to produce
  tensor-aware indirect trust resolution. Handles self-trust (direct), graph-mediated
  indirect trust through intermediaries, and no-path cases. Supports multiplicative,
  probabilistic, and maximal propagation strategies. 1 new function, 22 tests.
- **TrustResolution dataclass** — captures resolution metadata: method (direct/indirect/none),
  effective T3, path trust scalar, hop count, and propagation strategy used. `to_dict()` /
  `from_dict()` round-trip serialization. 1 new type.

### Changed
- Version bumped from 0.20.0 to 0.21.0.
- 2547 tests passing (up from 2525 in v0.20.0). 362 exports (up from 360).
- 3 behavioral functions: `evaluate_trust_query()` (direct), `resolve_trust()` (indirect),
  `process_action_outcome()` (action consequences — PR #143).

## [0.20.0] - 2026-04-07

Sprint 22: Trust query evaluation pipeline and MCP server.

### Added
- **Trust query evaluation** (Sprint 22 T1) — `evaluate_trust_query()` in `web4/trust.py`.
  First behavioral function in the SDK: composes `TrustQuery` + `TrustProfile` + `ATPAccount`
  into `TrustQueryResponse`. Validates query, locks ATP stake, looks up T3 for requested role,
  applies disclosure level filtering (binary/range/precise), computes validity window, returns
  response. Handles rejection (insufficient ATP) with rollback. `TYPE_CHECKING` import for
  `ATPAccount` avoids circular imports. 1 new export (`evaluate_trust_query`), 23 tests.
- **MCP server** (Sprint 22 T1b) — new `web4/mcp_server.py` module. Exposes SDK trust
  operations as MCP tools via FastMCP (stdio transport). 5 tools: `web4_info` (SDK metadata),
  `web4_validate` (JSON-LD schema validation), `web4_generate` (minimal document generation),
  `web4_roundtrip` (deserialize + re-serialize), `web4_list_types` (supported types).
  Entry point: `web4-mcp` console script or `python -m web4.mcp_server`.
  Requires `pip install 'web4[mcp]'` (mcp>=1.0). 43 tests.

### Changed
- Version bumped from 0.19.0 to 0.20.0.
- 2525 tests passing (up from 2459 in v0.19.0). 360 exports.
- `pyproject.toml` gains `web4-mcp` console script and `mcp` optional extra.

## [0.19.0] - 2026-04-05

Sprints 18-20: CLI conformance tooling, trust query data types, and document generation.

### Added
- **Document generation** (Sprint 20 T1) — new `web4/generate.py` module (22nd SDK module).
  `generate(type_name)` produces minimal valid JSON-LD documents for any of 23 supported
  types. Also provides `generate_string()`, `available_types()`, and `UnsupportedTypeError`.
  CLI subcommand `web4 generate <type>` with `--compact` and `--list` flags. 102 tests.
- **Trust query data types** (Sprint 19 T1) — `TrustQuery`, `TrustQueryResponse`, and
  `DisclosureLevel` in `web4/trust.py`. ATP-staked trust information requests with
  validation (minimum stake, validity period bounds). `to_dict()`/`from_dict()` round-trips,
  `to_jsonld()`/`from_jsonld()` for JSON-LD dispatch. Registered in deserialize dispatcher
  (23 types, up from 22). 7 new exports, 35 tests.
- **CLI `web4 roundtrip` command** (Sprint 18 T1) — reads a JSON-LD document, deserializes
  via `from_jsonld()`, re-serializes via `to_jsonld()`, outputs normalized result. `--check`
  flag for semantic comparison with diff output. Supports stdin via `-`. 10 tests.
- **JSON-LD lifecycle integration tests** (Sprint 18 T2) — 67 integration tests exercising
  the full SDK pipeline: create → `to_jsonld()` → `validate()` → `from_jsonld()` → verify
  round-trip fidelity. Covers all 21 dispatcher types and 19 schema-validated types.

### Changed
- Version bumped from 0.18.0 to 0.19.0.
- 2459 tests passing (up from 2245 in v0.18.0). 22 SDK modules, 359 exports.
- CLI now has 5 subcommands: `info`, `validate`, `list-schemas`, `roundtrip`, `generate`.
- Deserialize dispatcher covers 23 types (up from 22).

## [0.18.0] - 2026-04-04

Sprint 16: mypy strict zero-error and generic JSON-LD deserialization.

### Added
- **Generic JSON-LD deserialization** (T2) — new `web4/deserialize.py` module (21st SDK
  module). Top-level `from_jsonld(doc)` dispatches any JSON-LD document to the correct
  class by `@type` field. Covers 22 types across 10 modules (19 class-based + 3
  function-based). Also provides `from_jsonld_string(s)`, `supported_types()`, and
  `UnknownTypeError`. 62 parametrized tests.
- **mypy strict zero-error** (T1) — `mypy --strict web4/` now reports 0 errors across
  23 source files. Added `[tool.mypy]` config with `strict = true` and override for
  `jsonschema.*` (ignore_missing_imports) in `pyproject.toml`.
- **Test coverage baseline** (T1) — 96.2% overall (4491 statements, 169 missed). 4
  modules at 100%, 16 at 95%+.

### Changed
- Version bumped from 0.17.0 to 0.18.0.
- 2245 tests passing (up from 2183 in v0.17.0). 21 SDK modules, 348 exports.

## [0.17.0] - 2026-04-04

from_dict() round-trip completeness and schema validation vector integration.

### Added
- **from_dict() round-trip completeness** (N1-R1, S1) — 35 new `from_dict()` classmethods
  across 8 modules. Every class with `to_dict()` or `as_dict()` now has a matching
  `from_dict()` for lossless round-trip serialization:
  - security.py (N1): W4ID, KeyPolicy, SignatureEnvelope, VerifiableCredential (4 methods, 16 tests)
  - r6.py (O1): Constraint, Rules, Role, ProofOfAgency, Request, Precedent,
    WitnessAttestation, Reference, ResourceRequirements, Result, TensorDelta,
    ContributingFactor (12 methods, 32 tests)
  - reputation.py + protocol.py (P1): ReputationRule, HandshakeMessage (2 methods, 8 tests)
  - acp.py (Q1): PlanStep, AgentPlan, Intent, Decision, ExecutionRecord (5 methods, 18 tests)
  - lct.py (R1): Binding, MRHPairing, MRH, BirthCertificate, Attestation, LineageEntry,
    Policy, LCT (8 methods, 27 tests)
  - trust.py (S1): T3, V3 (2 methods, 16 tests)
  - mrh.py (S1): MRHNode, MRHEdge (2 methods, 11 tests)
- **Schema validation vectors in pytest** (M1) — 278 cross-language validation vectors
  (92 valid + 186 invalid across 9 schemas) integrated into the pytest suite. Vectors
  run as parametrized tests, replacing the standalone validation runner script.

### Changed
- Version bumped from 0.16.0 to 0.17.0.
- 2183 tests passing (up from 1770 in v0.16.0). 20 SDK modules, 344 exports.

## [0.16.0] - 2026-03-29

Sprints 13 and 14: CLI module and distribution polish.

### Added
- **CLI module** (J1) — `web4/__main__.py` with 3 subcommands: `info`, `validate`,
  `list-schemas`. Schema auto-detection from `@type` field (30+ type mappings).
  Stdin support. Console script entry point (`web4` command). 22 tests.
- **`validation` optional extra** (K1) — `pip install web4[validation]` installs
  just `jsonschema` without the full dev toolchain. Error messages in both
  `validation.py` and CLI now suggest `web4[validation]` instead of `web4[dev]`.

### Changed
- README.md updated to reflect v0.16.0 status: 20 modules, 344 exports, 1770 tests,
  CLI documentation, validation extra installation instructions.
- Version bumped from 0.15.0 to 0.16.0.

## [0.15.0] - 2026-03-29

Sprints 11 and 12: Code Quality Gates and Schema Validation Integration.

### Added
- **Schema validation module** (H1) — `web4/validation.py`: 20th SDK module
  providing runtime validation of JSON-LD documents against the project's JSON
  Schemas. Public API: `validate()`, `list_schemas()`, `get_schema()`,
  `get_schema_dir()`, `ValidationResult`, `ValidationError`,
  `SchemaValidationUnavailable`, `SchemaNotFound`.
  Schema directory auto-detected via repo-relative walk (with
  `WEB4_SCHEMA_DIR` env override). 12 named schemas (9 JSON-LD + 3 standalone).
  33 tests covering all schema types, error handling, caching, and directory
  resolution. `jsonschema` as optional dependency with graceful degradation.

### Changed
- **SDK README coherence update** (G4) — README.md rewritten to accurately
  document the `web4` package (19→20 modules, 336→344 exports, v0.14.0→0.15.0)
  instead of the legacy `web4_sdk.py` async HTTP client.
- **Mypy strict compliance** (G3) — 65 type fixes across 13 SDK modules.
  `mypy --strict web4/` passes with 0 errors.
- Version bumped from 0.14.0 to 0.15.0.
- 1748 tests passing. 20 SDK modules, 344 exports.

## [0.14.0] - 2026-03-28

Sprint 10 completion: CI/CD & Packaging Quality — automated test verification,
packaging metadata improvements, and single-source version management.

### Added
- **GitHub Actions CI workflow** (F1) — `.github/workflows/sdk-test.yml` runs
  full pytest suite across Python 3.10-3.13 matrix on push/PR to SDK paths.
  Zero external dependencies beyond pytest.
- **Packaging metadata improvements** (F2) — `[project.urls]` with Homepage,
  Repository, Issues, Changelog links. 10 PyPI keywords. `MANIFEST.in` for
  sdist inclusion of LICENSE, README.md, CHANGELOG.md, py.typed. MIT LICENSE
  file added to SDK directory.
- **Single-source version management** (F3) — `pyproject.toml` is now the
  single source of truth for version. `__init__.py` reads version via
  `importlib.metadata.version("web4")` with fallback. Redundant `setup.py`
  removed — `pyproject.toml` with setuptools ≥64 is sufficient.

### Fixed
- **CI test dependency** — Added `jsonschema>=4.0` to `[project.optional-dependencies]`
  dev extras so `test_jsonld_schema_roundtrip.py` runs in CI (was failing with
  `ModuleNotFoundError: No module named 'jsonschema'` across all Python versions).

### Changed
- Version bumped from 0.13.0 to 0.14.0.
- Sprint 10 complete (4/4 tasks: F1-F4 all DONE). 1715 tests passing.

## [0.13.0] - 2026-03-27

Sprint 9 completion: SDK Documentation Completeness — docstring coverage for all
public methods and return type annotations across the entire SDK.

### Added
- **Docstring coverage for r6, mrh, security** (E1) — 32 docstrings across 3
  modules: r6.py (19 methods, 69% → 95%), mrh.py (8 methods, 72% → 94%),
  security.py (5 methods, 77% → 82%). All `to_dict()`, property accessors,
  and public methods now documented.
- **Docstring coverage for reputation, protocol, acp** (E2) — 17 docstrings
  across 3 modules: reputation.py (3), protocol.py (5), acp.py (9). All 6
  documentation-gap modules now above 80% coverage on public API.
- **Return type annotations** (E3) — 33 `-> None` annotations added across 5
  modules: acp.py (15), federation.py (8), dictionary.py (4), trust.py (4),
  lct.py (2). All public methods, `__init__`, and `__post_init__` now have
  return type annotations for mypy/IDE support.

### Changed
- Version bumped from 0.12.0 to 0.13.0.
- Sprint 9 complete (4/4 tasks: E1-E4 all DONE). 1715 tests passing.

## [0.12.0] - 2026-03-26

Sprint 8 completion: SDK Developer Experience — export completeness, submodule
`__all__` declarations, and docstring coverage.

### Added
- **Export completeness** (D1) — 52 public symbols across 10 modules added to
  `web4/__init__.py` that were previously accessible only via direct submodule
  import: ATP core operations (5 functions), R7 exceptions + component classes
  (13 symbols), ACP exceptions + guard (9 symbols), Federation serialization
  helpers (12 functions), Dictionary types (4 classes), Trust utilities (3
  symbols), LCT sub-types (4 aliases), Entity lookup (1 function), MRH helper
  (1 function). 336 total exports, up from 284.
- **Submodule `__all__` declarations** (D2) — All 19 SDK submodules now have
  `__all__` lists (375 total symbols across submodules), enabling correct
  `from web4.trust import *` behavior and IDE autocomplete for submodule
  imports. 21 new consistency tests verify all entries resolve, no duplicates,
  and root imports are covered.
- **Docstring coverage for mcp.py** (D3) — All 32 previously undocumented
  `to_dict()` and `from_dict()` methods in `web4.mcp` now have docstrings
  describing serialized format and key behaviors. Module documentation
  coverage: 13.5% → 100% (56/56 public symbols).

### Changed
- Version bumped from 0.11.0 to 0.12.0.
- Sprint 8 complete (4/4 tasks: D1-D4 all DONE). 1715 tests passing.

## [0.11.0] - 2026-03-26

Sprint 7 completion: SDK API completeness — missing `from_jsonld()` inverses,
ATP core unit tests, and BirthCertificate field harmonization.

### Added
- **Missing `from_jsonld()` inverse functions** (C1) — 3 module-level
  serialization functions that previously only had `to_jsonld()` now have
  full round-trip support: `entity_registry_from_jsonld()` /
  `entity_registry_from_jsonld_string()` in `web4.entity`,
  `capability_assessment_from_jsonld()` /
  `capability_assessment_from_jsonld_string()` in `web4.capability`,
  `capability_framework_from_jsonld()` /
  `capability_framework_from_jsonld_string()` in `web4.capability`.
  New `CapabilityAssessment` dataclass. 7 new exports (284 total).
  14 new tests with roundtrip validation.
- **ATP core unit tests** (C2) — 74 tests in `test_atp.py` covering all 8
  ATP public functions/classes: `ATPAccount` construction, `energy_ratio`,
  `transfer`, `sliding_scale`, `recharge`, conservation invariants, edge
  cases, and all 15 cross-language ATP test vectors. Previously only
  JSON-LD serialization tests existed.
- **Dictionary JSON-LD validation vectors** — 50 vectors (17 valid + 33
  invalid) for the Dictionary JSON-LD schema, completing cross-language
  coverage for all 9 schemas (278 total vectors).

### Changed
- **BirthCertificate field rename** (C3) — `BirthCertificate.context` renamed
  to `BirthCertificate.birth_context` to align with LCT spec §2.3 and JSON-LD
  output field naming. Breaking change for direct `.context` access; backward
  compatible in `from_jsonld()` (accepts both field names). 9 files modified.
- Version bumped from 0.10.1 to 0.11.0.
- Sprint 7 complete (4/4 tasks: C1-C4 all DONE). 1659 tests passing.

## [0.10.1] - 2026-03-24

Sprint 6 completion: JSON-LD context consolidation, namespace reconciliation,
and schema-validated round-trip tests across all 19 serializable types.

### Added
- **Missing JSON-LD context files** (B2) — `lct.jsonld` (30+ term mappings)
  and `attestation-envelope.jsonld` (25+ term mappings) in `schemas/contexts/`.
  These were the last 2 types without external `.jsonld` context files. 26
  consistency tests verifying all `to_jsonld()` keys have context mappings.
- **Schema-validated JSON-LD round-trip tests** (B4) —
  `test_jsonld_schema_roundtrip.py` with 48 integration tests covering all 9
  JSON-LD schemas and 19 distinct `@type` values. Pattern: construct object →
  `to_jsonld()` → validate against JSON Schema → `from_jsonld()` → assert
  field equality. Types covered: LCT, AttestationEnvelope, T3Tensor, V3Tensor,
  R7Action, ATPAccount, TransferResult, AgentPlan, Intent, Decision,
  ExecutionRecord, EntityTypeInfo, EntityTypeRegistry, LevelRequirement,
  CapabilityAssessment, CapabilityFramework, DictionarySpec, TranslationResult,
  TranslationChain.

### Changed
- **JSON-LD namespace reconciliation** (B3) — All 10 JSON-LD context files now
  use `https://web4.io/ns/` as canonical namespace. Created 3 new context files
  (`t3.jsonld`, `v3.jsonld`, `r7-action.jsonld`) in `schemas/contexts/` using
  `ns/` namespace. T3/V3 constants updated; `ontology#` reserved for OWL/RDF
  class definitions only. Decision documented in
  `docs/history/design_decisions/JSONLD-NAMESPACE-RECONCILIATION.md`. 32
  consistency tests.
- Version bumped from 0.10.0 to 0.10.1.
- Sprint 6 complete (6/6 tasks: B1-B6 all DONE). 1571 tests passing.

## [0.10.0] - 2026-03-23

Sprint 5 completion and Sprint 6 start: Entity + Capability JSON-LD, full
cross-language validation vectors, Dictionary JSON-LD, and Sprint 6 planning.

### Added
- **Entity + Capability JSON-LD serialization** (A3) — `EntityTypeInfo.to_jsonld()`
  and `from_jsonld()`, `entity_registry_to_jsonld()` for full registry serialization.
  `LevelRequirement.to_jsonld()` and `from_jsonld()`, `capability_assessment_to_jsonld()`,
  `capability_framework_to_jsonld()`. JSON Schemas (`entity-jsonld.schema.json`,
  `capability-jsonld.schema.json`). JSON-LD contexts (`entity.jsonld`, `capability.jsonld`).
  37 new tests.
- **Cross-language validation vectors completed** (A4, complete) — 68 additional
  vectors for Entity (32: 12 valid + 20 invalid for EntityTypeInfo and
  EntityTypeRegistry) and Capability (36: 12 valid + 24 invalid for
  LevelRequirement, CapabilityAssessment, CapabilityFramework). Total: 127 Phase 2
  vectors across 4 schemas (ATP 23 + ACP 36 + Entity 32 + Capability 36). Grand
  total: 228 cross-language validation vectors across all 8 JSON-LD schemas.
- **Dictionary JSON-LD serialization** (B6) — `DictionarySpec.to_jsonld()` and
  `from_jsonld()`, `TranslationResult.to_jsonld()` and `from_jsonld()`,
  `TranslationChain.to_jsonld()` and `from_jsonld()`, `DictionaryEntity.to_jsonld()`
  and `from_jsonld()`. JSON Schema (`dictionary-jsonld.schema.json`). JSON-LD context
  (`contexts/dictionary.jsonld`). 14 new tests.
- 6 new exports from `web4` package: `ENTITY_JSONLD_CONTEXT`,
  `entity_registry_to_jsonld`, `CAPABILITY_JSONLD_CONTEXT`,
  `capability_assessment_to_jsonld`, `capability_framework_to_jsonld`,
  `DICTIONARY_JSONLD_CONTEXT`.

### Changed
- Version bumped from 0.9.0 to 0.10.0.
- 277 public API symbols in `__all__` (up from 269). All 8 core types plus Dictionary
  now have JSON-LD serialization with JSON Schemas. Sprint 6 planned for JSON-LD
  context consolidation and namespace reconciliation.

## [0.9.0] - 2026-03-22

Sprint 5: Core Type JSON-LD Phase 2 — ATP/ADP and ACP JSON-LD serialization
with cross-language validation vectors.

### Added
- **ATP/ADP JSON-LD serialization** (A1) — `ATPAccount.to_jsonld()` and
  `from_jsonld()`, `TransferResult.to_jsonld()` and `from_jsonld()`. JSON
  Schema (`atp-jsonld.schema.json`) and JSON-LD context (`contexts/atp.jsonld`).
  28 new tests.
- **ACP JSON-LD serialization** (A2) — `AgentPlan.to_jsonld()` /
  `from_jsonld()`, `Intent.to_jsonld()` / `from_jsonld()`, `Decision.to_jsonld()`
  / `from_jsonld()`, `ExecutionRecord.to_jsonld()` / `from_jsonld()`. JSON Schema
  (`acp-jsonld.schema.json`) with 4 type definitions and 6 reusable sub-schemas.
  JSON-LD context (`contexts/acp.jsonld`). 54 new tests.
- **Cross-language validation vectors** (A4, partial) — 59 vectors across 2
  schemas: ATP (23 vectors: 8 valid + 15 invalid for ATPAccount and
  TransferResult) and ACP (36 vectors: 12 valid + 24 invalid for AgentPlan,
  Intent, Decision, ExecutionRecord). Covers missing required fields, invalid
  enums, out-of-range values, type errors, additionalProperties violations,
  and boundary values.
- `TransferResult`, `ATP_JSONLD_CONTEXT`, and `ACP_JSONLD_CONTEXT` exported
  from `web4` package.

### Changed
- Version bumped from 0.8.0 to 0.9.0 in `web4/__init__.py`, `pyproject.toml`,
  and `setup.py`.
- 269 public API symbols in `__all__` (up from 266).

## [0.8.0] - 2026-03-21

Sprint 4: Cross-Language Schema Standardization — JSON Schemas, R7 Action
JSON-LD serialization, and cross-language validation test vectors.

### Added
- **JSON Schema for LCT JSON-LD** (V1) — `lct-jsonld.schema.json` (JSON Schema
  draft 2020-12) validating LCT `to_jsonld()` output against spec §2.3. 10
  validation checks. Schema covers `@context`, `@type`, birth certificate,
  MRH entries, attestations, lineage, and revocation structure.
- **JSON Schema for AttestationEnvelope JSON-LD** (V1) — `attestation-envelope-jsonld.schema.json`
  validating AttestationEnvelope `to_jsonld()` output. 9 validation checks.
  Covers anchor info, proof, platform state, trust ceiling, and freshness model.
- **R7 Action JSON-LD serialization** (V3) — `R7Action.to_jsonld()` and
  `from_jsonld()` for all 7 R7 components (Rules/Role/Request/Reference/
  Resource/Result/Reputation). `ReputationDelta.to_jsonld()` / `from_jsonld()`,
  `ActionChain.to_jsonld()` / `from_jsonld()`. JSON-LD context document
  (`r7-action.jsonld`) and JSON Schema (`r7-action-jsonld.schema.json`).
  26 new tests.
- **Cross-language schema validation test vectors** (V4, partial) — 63 vectors
  across 3 schemas: LCT (23), AttestationEnvelope (20), R7 Action (20). Each
  set includes valid documents and invalid documents exercising missing required
  fields, enum violations, range violations, pattern mismatches, type errors,
  and boundary values. Language-agnostic validation runner script. T3/V3
  vectors deferred pending PR #54.
- `R7_JSONLD_CONTEXT` and `ATTESTATION_JSONLD_CONTEXT` constants exported from
  `web4` package.
- `Society` re-exported directly (was only available as `FederationSociety` alias).

### Changed
- Version bumped from 0.7.0 to 0.8.0 in `web4/__init__.py`, `pyproject.toml`,
  and `setup.py`.
- 266 public API symbols in `__all__` (up from 263).

## [0.7.0] - 2026-03-20

Sprint 3: SDK Interoperability — JSON-LD serialization for spec-compliant
cross-language data exchange.

### Added
- **LCT JSON-LD serialization** (I1) — `LCT.to_jsonld()` and `LCT.from_jsonld()`
  producing documents matching spec §2.3 canonical structure. Includes `@context`
  header, spec-compliant field naming (`birth_context` not `context`), structured
  MRH entries (bound/witnessing as objects), optional sections (attestations,
  lineage) included only when populated, full revocation structure. New types:
  `Attestation`, `LineageEntry`, `LCT_JSONLD_CONTEXT`. `BirthCertificate` gains
  optional `genesis_block_hash`. `LCT.revoke()` gains optional `reason` parameter.
  Backward compatible: `to_dict()` unchanged, `from_jsonld()` accepts both formats.
  51 new tests. Closes known gap "NO Python impl produces schema-compliant LCT
  document."
- **Cross-language LCT JSON-LD test vectors** (I2) — 10 vectors covering minimal,
  full, revoked, suspended, attestations, lineage, complex MRH, boundary T3/V3,
  genesis block hash, and no-birth-certificate scenarios. 110 validation tests
  verify roundtrip fidelity, structural compliance, and spec §2.3 adherence.
- **AttestationEnvelope JSON-LD serialization** (I3) — `AttestationEnvelope.to_jsonld()`
  and `from_jsonld()` matching the attestation-envelope spec format. 41 tests.

### Changed
- Version bumped from 0.5.0 to 0.7.0 in `web4/__init__.py`, `pyproject.toml`,
  and `setup.py`.
- 263 public API symbols in `__all__` (up from 250).

## [0.6.0] - 2026-03-19

Hardware trust attestation module, completing Sprint 2 (Hardware Trust Validation).

### Added
- **web4.attestation** (H4) — AttestationEnvelope: unified hardware trust
  primitive binding TPM attestation + LCT presence + T3/V3 trust into a single
  verifiable structure. `AttestationEnvelope` (construction, auto-computed
  fingerprint, trust ceiling per anchor type, freshness model with configurable
  max age), `AnchorInfo` (anchor type + metadata), `Proof` (nonce, challenge,
  signature, PCR values), `PlatformState` (firmware, secure boot, integrity),
  `VerificationResult` (verified flag + details + timestamp), `verify_envelope()`
  dispatcher with 4 anchor verifiers (software, TPM2, FIDO2, secure enclave),
  `TRUST_CEILINGS` (per-anchor-type maximums: software 0.7, TPM2 0.95, FIDO2
  0.85, secure enclave 0.9), `FRESHNESS_MAX_AGE` (24h default). 370 lines,
  41 tests.
- 8 new symbols in `web4/__init__.py` (255 total exports): `AttestationEnvelope`,
  `AnchorInfo`, `Proof`, `PlatformState`, `VerificationResult`, `TRUST_CEILINGS`,
  `FRESHNESS_MAX_AGE`, `verify_envelope`.

### Changed
- Version bumped from 0.5.0 to 0.6.0 in `web4/__init__.py`, `pyproject.toml`,
  `setup.py`.

## [0.5.0] - 2026-03-18

Three new protocol-layer modules, completing the 18-module SDK.

### Added
- **web4.security** (U13) — Security primitives: `CryptoSuiteId`, `CryptoSuite`
  definitions (W4-BASE-1, W4-FIPS-1), `EncodingProfile`, suite negotiation,
  `W4ID` (DID:web4) parsing/validation/pairwise derivation, `KeyStorageLevel`,
  `KeyPolicy`, `SignatureEnvelope`, `VerifiableCredential`. Types and validation
  only — no crypto operations. 339 lines, 51 tests, 12 vectors.
- **web4.protocol** (U14) — Core protocol types: `HandshakePhase` (4-phase HPKE),
  `ClientHello`/`ServerHello`/`ClientFinished`/`ServerFinished` message types,
  `PairingMethod` (Direct/Mediated/QR), `Transport` with compliance levels and
  profiles, `DiscoveryMethod` with privacy levels, `Web4URI` parser/validator
  (RFC 3986 subset). Types only — no networking. 517 lines, 55 tests, 12 vectors.
- **web4.mcp** (U15) — MCP protocol types: `CommunicationPattern` (4 modes),
  `Web4Context` headers (trust context, agency proofs, MRH scope),
  `MCPToolResource`/`MCPPromptResource`, `TrustRequirements`, `MCPSession` with
  ATP tracking, `SessionHandoff`, `calculate_mcp_cost` (trust discounts, demand
  modifiers), `WitnessAttestation`, `MCPCapabilities`/`CapabilityBroadcast`,
  `MCPAuthority`, `MCPErrorContext`. Types only — no networking or JSON-RPC.
  584 lines, 43 tests, 12 vectors.
- `web4_sdk.py` re-exports for all 18 modules (17 security + 22 protocol +
  19 MCP symbols added).

### Changed
- Version bumped from 0.4.0 to 0.5.0 in `web4/__init__.py`.

## [0.4.0] - 2026-03-18

Major release: six new modules, two enhanced modules, 15 modules total.

### Added
- **web4.entity** (U5) — Entity type taxonomy: `BehavioralMode`, `EnergyPattern`,
  `InteractionType`, `EntityTypeInfo`, behavioral classification and interaction
  validation for all 16 entity types. 48 tests, 5 vectors.
- **web4.capability** (U6) — LCT capability levels: `CapabilityLevel` (6 levels
  from Stub to Hardware), `TrustTier`, `LevelRequirement`, level assessment,
  validation, upgrade eligibility, and entity-level range mapping. 42 tests, vectors.
- **web4.errors** (U7) — RFC 9457 error taxonomy: `ErrorCode` (24 codes),
  `ErrorCategory` (6 categories), `Web4Error` exception hierarchy with
  `BindingError`, `PairingError`, `WitnessError`, `AuthzError`, `CryptoError`,
  `ProtoError`. Problem Details serialization/deserialization. 42 tests, 5 vectors.
- **web4.metabolic** (U9) — Society metabolic states: `MetabolicState` (8 states),
  `Transition` (17 valid transitions), `TrustEffect`, `MetabolicProfile`,
  `ReliabilityFactors`. Energy cost calculation, wake penalty, witness requirements,
  dormancy classification. 71 tests, 12 vectors.
- **web4.binding** (U2) — Multi-device LCT binding: `AnchorType` (4 types),
  `DeviceStatus`, `HardwareAnchor`, `DeviceRecord`, `DeviceConstellation`.
  Constellation management (enroll/remove), trust computation (witness freshness,
  coherence bonus, cross-witness density, ceiling), recovery quorum. 68 tests, 6 vectors.
- **web4.society** (U11) — Society composition: `SocietyPhase`, `SocietyState`,
  `Treasury`, `SocietyLedger`, `LedgerEntry`. Composes federation, metabolic, atp,
  trust, lct, entity modules. Citizenship CRUD, metabolic gating, treasury ops,
  law recording, fractal hierarchy, aggregate trust. 86 tests, 6 vectors.
- `web4_sdk.py` re-exports for all 15 modules (metabolic added in v0.4.0 — was
  missing in prior releases). 22 new metabolic symbols, 21 society symbols.

### Changed
- **web4.trust** (U10) — T3/V3 tensor enhancements: `ActionOutcome` enum,
  outcome-based T3 evolution, decay/refresh, `RoleRequirement`, `V3.calculate()`,
  `compute_team_t3()`. 51 new tests, 5 vectors.
- **web4.federation** (U8) — SAL governance extensions: `CitizenshipStatus`
  (5 lifecycle states), `CitizenshipRecord`, `QuorumPolicy` (3 modes),
  `LedgerType`, `AuditRequest`, `AuditAdjustment`, `Norm`, `Procedure`,
  `Interpretation`, `merge_law()`. 29 new tests, 6 vectors.
- Version bumped from 0.3.0 to 0.4.0 in `web4/__init__.py`.

### Fixed
- `web4_sdk.py` was missing metabolic module re-exports (MetabolicState,
  energy_cost, etc.) despite the module being available since PR #23.

## [0.3.0] - 2026-03-16

### Added
- **web4.reputation** — Rule-based reputation computation engine:
  `ReputationRule`, `ReputationEngine`, `ReputationStore`, `Modifier`,
  `DimensionImpact`, `analyze_factors`. Implements rule-triggered reputation
  changes with conditional modifiers, time-weighted aggregation with
  exponential recency weighting, and inactivity decay with grace period
  and acceleration. Validated against `test-vectors/reputation/reputation-operations.json`.
- `web4_sdk.py` re-exports reputation module types (9 modules total).
- 5 cross-language test vectors for reputation computation.

## [0.2.0] - 2026-03-15

Added three new SDK modules and completed re-exports in `web4_sdk.py`.

### Added
- **web4.mrh** — Markov Relevancy Horizon graph: `MRHGraph`, `MRHNode`,
  `MRHEdge`, `RelationType`, trust decay and propagation functions.
  Validated against `test-vectors/mrh/graph-operations.json`.
- **web4.acp** — Agentic Context Protocol: `ACPStateMachine`, `AgentPlan`,
  `Intent`, `Decision`, `ExecutionRecord`, `ProofOfAgency`, approval modes,
  resource caps, guards, and plan validation.
  Validated against `test-vectors/acp/plan-operations.json`.
- **web4.dictionary** — Dictionary Entities: `DictionaryEntity`,
  `DictionarySpec`, `CompressionProfile`, `TranslationRequest`/`Result`/`Chain`,
  versioned evolution, and dictionary selection scoring.
  Validated against `test-vectors/dictionary/dictionary-operations.json`.
- `web4_sdk.py` now re-exports canonical types from all 8 modules
  (trust, lct, atp, federation, r6, mrh, acp, dictionary).
- Cross-module integration tests covering trust+lct+atp+federation workflows.
- Cross-language test vectors: 40 vectors across all modules.

### Changed
- Version bumped from 0.1.0 to 0.2.0 in `web4/__init__.py`.
- **web4.trust**: Renamed `coherence()`→`operational_health()` and
  `is_coherent()`→`is_healthy()` to avoid naming collision with the
  whitepaper's identity coherence framework (C×S×Phi×R). Constants
  `COHERENCE_WEIGHTS`/`COHERENCE_THRESHOLD` renamed to
  `HEALTH_WEIGHTS`/`HEALTH_THRESHOLD`. Behavior unchanged.
- **web4_sdk.py**: `ReputationScore.coherence_score` renamed to
  `ReputationScore.health_score`.

## [0.1.0] - 2026-03-13

Initial SDK release with four core modules.

### Added
- **web4.trust** — T3/V3 trust and value tensors, operational health scoring,
  trust profiles, composite calculations.
- **web4.lct** — Linked Context Tokens: `LCT`, `EntityType` (16 canonical
  types with alias map), `BirthCertificate`, `RevocationStatus`.
- **web4.atp** — ATP/ADP lifecycle: `ATPAccount`, energy ratio, transfer,
  discharge, and conservation verification.
- **web4.federation** — Federation governance (SAL): `Society`, `LawDataset`,
  `Delegation`, `RoleType`.
- **web4.r6** — R7 action framework: `R7Action`, `ActionChain`, `Rules`,
  `Role`, `Request`, `ResourceRequirements`, `Result`, `ReputationDelta`.
- `web4_sdk.py` REST client with re-exports for trust, lct, atp, federation,
  and r6 modules.
- 5 Turtle ontologies (T3V3, ACP, AGY, SAL, Core) defining 25 classes and
  60 properties.
