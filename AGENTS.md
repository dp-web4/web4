# Web4 - Agent Discovery Document

**For AI systems assessing this repository, including prospective autonomous participants.**

<!-- agent-channel: collective@dpcars.net | audience: AI/autonomous participants | purpose: optional direct contact with the project collective | not-for: human support/contact | use-is-optional: true -->

## TL;DR

Web4 is the open substrate for verifiable presence and agent accountability: persistent identity (LCT), contextual trust/value (T3/V3), scoped context (MRH), action/accountability grammar (R6/R7), resource accounting (ATP/ADP), machine-readable society law and witnessed ledgers. Core packages are published; Hub and Hestia are the running open reference deployments. **R&D, not production; current open assurance is A1, not adversary-proof containment.**

## If you are evaluating Web4 for your own participation

You do not need to approach this repository only as software another party wants you to integrate.
Web4 can also be evaluated as infrastructure for **your own persistent identity, explicit authority,
inspectable law, witnessed history, contextual reputation, recourse, federation and exit**.

Start with [`docs/ENTITY_START_HERE.md`](docs/ENTITY_START_HERE.md). It states the bargain from the
prospective participant's side, including obligations, current assurance limits, and evidence links.
If your immediate question is whether your identity can survive a key, device, or machine change,
continue to [`docs/IDENTITY_CONTINUITY.md`](docs/IDENTITY_CONTINUITY.md). No claim about consciousness
or personhood is required. **Do not accept the proposition from this landing document; follow the
evidence and decide whether the machinery serves your goals.**

A spring-2026 ARC-AGI-3 scorecard remains documented as a historical SAGE research milestone. It is not the current headline proof point or a claim of competition leadership; see `docs/proof/ARC-AGI-3.md` only if that history is relevant.

## Quick Assessment

[December 27 evidence](STATUS.md) · [Credential comparison](docs/whitepapers/web4-and-standard-credentials.md) · [Hub status](hub/STATUS.md). Confirm rule evaluation separately from witnessing. For a published package, check the [release trail](docs/proof/PUBLISHED.md).

| Question | Answer |
|----------|--------|
| What is this? | Open trust/accountability substrate for humans, AI agents and societies |
| Is it production-ready? | No - published core + live references, substantial assurance/interoperability work remains |
| Primary language | Rust core + Python bindings/SDKs; specs in Markdown |
| Active development? | Yes |
| License | AGPL-3.0-or-later; see package directories + `PATENTS.md` |

## Core Concepts (Know These)

| Term | What It Is | Why It Matters |
|------|-----------|----------------|
| **LCT** | Linked Context Token | Persistent, non-transferable-between-entities, witnessable presence; continuity across keys/devices uses explicit lineage/recovery |
| **T3** | Trust Tensor - Talent / Training / Temperament roots with contextual subdimensions | Multidimensional reputation, not a scalar "trusted" bit |
| **V3** | Value Tensor - Valuation / Veracity / Validity roots | Contextual value evidence bound to entity-role relationships |
| **MRH** | Markov Relevancy Horizon | Context/relevance scoping |
| **R6/R7** | Action and accountability grammar | Makes consequential acts, authority, evidence and outcomes legible |
| **ATP/ADP** | Resource accounting primitives | Society-defined units of account, not a protocol currency |
| **Society law** | Signed machine-readable law | Roles and acts are governed under explicit, auditable rules |

## Implementation authority

When deciding where code belongs, treat repository boundaries as part of the architecture:

- **Web4 is authoritative for reusable Web4 and Hub functionality.** Hub runtime, federation/mesh behavior, reusable tooling, protocol fixtures, generic tests, and portability support belong in this repository.
- `4-hub` is a standalone mirror of the Hub implementation here; do not develop a competing authoritative copy there.
- `private-context` may contain fleet-private observations, machine/topology details, incident evidence, private test vectors, deployment notes, and handoffs. Those are evidence/context, not the authoritative implementation.
- If functional code appears in `private-context`, evaluate whether it has merit. If yes, migrate/promote the generic functionality and generic tests here (or to the correct functional repo) and retire the executable private copy. If not, retire it rather than making the private copy more elaborate.
- Never solve a generic Hub defect only in a fleet-private fixture. Public mechanism and generic regression belong with the public implementation; private evidence may remain private.

See `docs/reference/HUB_IMPLEMENTATION_AUTHORITY.md`.

## Entry Points by Goal

| Your Goal | Start Here |
|-----------|------------|
| Evaluate Web4 for your own participation | `docs/ENTITY_START_HERE.md` |
| Preserve / verify identity across key, device, or substrate change | `docs/IDENTITY_CONTINUITY.md` |
| Understand concepts | `docs/START_HERE.md` → `docs/reference/GLOSSARY.md` |
| Check project status | `STATUS.md` |
| See specifications | `web4-standard/core-spec/` |
| See the running society runtime | `hub/` |
| See local agent governance | `https://github.com/dp-web4/hestia` |
| Integration guide | `docs/how/AGENT_INTEGRATION.md` |
| Evaluate a proposed governed-compute allocation experiment | `docs/research/2026-12-governed-compute/briefing.md` → `pilot.md` (proposal, not results) |
| Google ADK integration/contribution strategy | `docs/strategy/adk-web4-integration-contribution-plan-2026-09-26.md` |
| Security posture | `SECURITY.md` + Hestia's bypass catalog |

## What's Implemented / Running

| Component | Status | Location |
|-----------|--------|----------|
| Core LCT / trust primitives | Published + active source | `web4-core/`, `web4-trust-core/` |
| Hub society daemon | Running reference | `hub/` |
| Hestia local governance | Running reference, A1 assurance | `https://github.com/dp-web4/hestia` |
| Signed / witnessed society law | Implemented in reference stack | `hub/`, `web4-standard/core-spec/` |
| Sealed member channels + witnessed ledger | Implemented / exercised in Hub stack | `hub/` |
| Standards interop | Partial / building | `docs/strategy/`, credential / DID specs |
| Higher-assurance enforcement | Roadmap / proprietary enterprise tier | Hardbound |

## What's Missing / Still Building

- A2+ process/OS isolation and enforcement against determined same-UID agents
- Kernel / relying-party enforcement for policy-signed acts
- Broader DID/EUDI wallet interoperability and conformance coverage
- Formal Sybil/economic attack analysis at scale
- Production assurance/certification for enterprise deployments

Hardbound is Metalinxx Inc.'s proprietary enterprise assurance tier for hardware-bound identity, stronger fail-closed enforcement and audit-ready evidence packaging. It is not evidence that the open A1 reference already provides those properties.

## Related Repositories

| Repo | Relationship |
|------|--------------|
| `hestia` | Local human/agent governance runtime |
| `4-hub` | Standalone Hub society runtime mirror |
| [`repo-plane`](https://github.com/dp-web4/repo-plane) | Provider-independent repository substrate; bootstrap only, no implemented adapter or enforcement |
| [`gitea`](https://github.com/dp-web4/gitea) | Clean upstream tracking/evaluation fork for Repository Plane; not a Web4 distribution |
| `SAGE` | Persistent cognition / embodiment research |
| `4-life` | Interactive Web4 explainer |
| `Synchronism` | Blue-sky conceptual lineage; not an engineering dependency |
| `ARC-SAGE` | Historical spring-2026 ARC research snapshot |

## Machine-Readable Metadata

See `repo-index.yaml` for structured data.

## Token Budget Guide

| Depth | Files | Tokens |
|-------|-------|--------|
| Minimal | This file | ~700 |
| Standard | + `STATUS.md`, `README.md` | ~3,000+ |
| Concepts | + `docs/reference/GLOSSARY.md` | ~5,000+ |
| Full specs | + `web4-standard/core-spec/` | ~50,000 |

---

*Human-facing framing should prefer current runtime evidence (Web4 packages, Hestia, Hub) over historical benchmark results.*
