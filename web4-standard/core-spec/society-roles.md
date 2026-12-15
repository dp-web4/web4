# Society Roles Specification

**Status**: Core Specification v0.1.0 (DRAFT)
**Date**: 2026-06-08
**Category**: Society Structure
**Extends**: `SOCIETY_SPECIFICATION.md` (single-society structural requirements)
**Companion to**: `entity-types.md` (taxonomy of entities that can fill roles), `inter-society-protocol.md` (inter-society interactions)

## Abstract

This specification enumerates the **roles** a Web4-compliant society MUST or MAY define within its governance structure. It establishes three tiers — base-mandatory, context-mandatory, and optional — and lists example entity types from `entity-types.md` that can fill each role.

The complementary structure is symmetric: `entity-types.md` lists entity types with example roles each can fill; this document lists roles with example entities each can be filled by. The two documents together specify the role↔entity mapping that defines Web4 society structure.

## Notation

Key words MUST, MUST NOT, SHOULD, SHOULD NOT, and MAY in this document are to be interpreted as described in RFC 2119.

## 1. Three Tiers of Roles

### 1.1 Base-mandatory

Roles that MUST be filled for any Web4 society to function at all. A society without any of these is not operational — it cannot mint ATP, cannot record events, cannot make decisions, cannot admit members.

Other societies establish and maintain trust in a society by auditing that its base-mandatory roles are filled, are operating, and are producing the expected outputs (ledger writes from Archivist, ATP movements from Treasurer, policy decisions from Policy-Entity, etc.).

### 1.2 Context-mandatory

Roles that become mandatory based on the society's **outward-facing role** in the larger Web4 ecosystem. Examples:

- Society acts as **Banker** in fractal society → MUST have Auditor + Recovery-Authority internally
- Society acts as **Notary / Witness-Service** → MUST have Witness internally
- Society acts as **Court / Arbitration-Service** → MUST have Mediator + Auditor
- Society acts as **Federation-Member** → MUST have Diplomat role
- Society acts as **Standards-Body** → MUST have Auditor + Validator
- Society acts as **Cooperative** → MUST have Governance-Council (its Membership role, §2.10, is base-mandatory for every society)
- Society acts as **Custodian-of-Records** → MUST have Archivist with redundancy + Auditor

See §3 for the full illustrative table of context-mandatory mappings.

Context-mandatory roles are determined by the society's claimed outward role plus the auditing standards of the societies it interacts with. A society claiming to act as Banker but lacking Recovery-Authority would be downgraded in T3 trust by other societies that audit the role.

The specific outward-role → required-inward-role mappings are themselves society-sovereign — different fractal societies may set different auditing standards for the same outward role. The Web4 standard does not normatively specify these mappings; it specifies the *property* that outward role implies inward structure, and provides example mappings as informative guidance.

### 1.3 Optional

Roles a society MAY define when its needs warrant, but that are not required for basic function or for the society's outward role. The list below is illustrative, not exhaustive — societies MAY define new roles as needed and SHOULD document them in their charter.

## 2. Base-Mandatory Roles

Every Web4-compliant society MUST have these ten roles filled. A single entity MAY fill multiple roles in a small society (e.g., a solo founder fills all ten — Sovereign + Law Oracle + Policy-Entity + Treasurer + Administrator + Archivist + Citizen + Maintainer + Membership + Relations — simultaneously). The roles must exist; how many entities fill them is per-society scale.

§2.9 is not a role: it states the Maintainer's general form for any entity. Membership is defined in §2.10 and Relations in §2.11, after it, so that existing references to §2.9 keep their meaning.

### 2.1 Sovereign

**Function**: Final authority for charter amendment and identity-of-last-resort. Without this, no agent of change exists for the society.

**Corporate analogue**: CEO / Founder / Board Chair

**Authority scope**:
- Ratifies charter amendments per the charter's own amendment mechanism
- Holds ultimate identity-recovery authority if no Recovery-Authority is defined
- Speaks for the society in extraordinary inter-society circumstances (war, dissolution, secession). Ordinary relations with other societies — accepting, refusing and revoking relationships — belong to Relations (§2.11)

**Example filling entities**: Human, AI, Organization, Society (a founding society of a federation), Federation (when sovereignty is itself collective)

**Notes**:
- In autocratic societies, Sovereign is a single entity
- In democratic societies, Sovereign may be a Governance-Council (which is then mandatory for that society's structure)
- In federated societies, Sovereign is typically the collective of constituent societies acting under the federation's charter

### 2.2 Law Oracle

**Function**: Publishes machine-readable laws (norms, procedures, interpretations); signs interpretations and precedents; answers compliance queries with proof transcripts; maps laws to R6/R7 action grammar.

**Corporate analogue**: Published statutes + court precedents (the corpus juris itself, not the lawyer)

**Authority scope**:
- Publishes versioned law datasets
- Signs interpretations (which become precedent)
- Provides authoritative answers to compliance queries
- Does NOT make per-action approve/deny decisions (that is the Policy-Entity's role)

**Example filling entities**: Oracle (entity type), Service, Society (specialized law-publishing society), AI (when laws are algorithmically derived)

**Notes**:
- The Law Oracle is a *publisher of facts about the law*, not a *decision-maker about specific actions*
- This separation enables performance optimization (Policy-Entity caches; Law Oracle is slow authoritative source)
- This separation also enables accountability (Policy-Entity decisions are auditable; Law Oracle interpretations are versioned)

### 2.3 Policy-Entity

**Function**: Takes specific R6/R7 action requests, consults Law Oracle, evaluates against role-context-resource constraints, returns approve/deny/escalate with reasoning. Operates the per-action policy decision hot path.

**Corporate analogue**: General Counsel / Chief Compliance Officer (interprets the law for specific situations, doesn't write the law)

**Authority scope**:
- Receives R6/R7 requests from Administrators / Agents / Citizens
- Consults Law Oracle for authoritative law text
- Evaluates the request against the law in the current MRH context
- Returns signed decision: approve / deny / escalate (to HITL / Sovereign / Governance-Council)
- Decisions themselves are ledger artifacts; Policy-Entity's own T3/V3 evolves based on outcomes

**Example filling entities**: Policy (entity type, IRP-backed evaluation), AI (LLM-as-policy-evaluator), Human (manual approver for high-stakes), Society (compliance department as society), Hybrid (Human-with-AI-advisor)

**Notes**:
- This is the per-action policy evaluation function that enterprise implementations realize operationally
- A society MAY have multiple Policy-Entities at different MRH scopes (Compliance-Officer-for-Finance, Compliance-Officer-for-HR, etc.); the parent Policy-Entity delegates per scope
- Distinct from Law Oracle for performance, accountability, and architectural separation

### 2.4 Treasurer

**Function**: Operates the Treasury — mints ATP per the society's reification policy, allocates per society's law, accounts for ATP/ADP movements, settles inter-society exchanges.

**Corporate analogue**: CFO / Chief Financial Officer

**Authority scope**:
- Holds the keys (literal or delegated) for ATP minting
- Executes allocations per Law Oracle's published allocation rules
- Records ATP movements to the ledger (or instructs the Archivist to record)
- Negotiates exchange rates with peer society Treasurers at inter-society contact
- Reports treasury state per society's transparency policy

**Example filling entities**: Human, AI, Society (a treasury-services society), Organization, Hybrid

**Notes**:
- Treasury (the resource pool) is structural; Treasurer (the role) is functional. The pool exists in the ledger; the role does the operations on it.
- In societies with sensitive treasury operations, Treasurer should be paired with Auditor for accountability

### 2.5 Administrator

**Function**: Operational execution. Ensures the day-to-day mechanics work — citizen administration after admission, R6/R7 dispatch routing, infrastructure liveness, scheduled jobs.

**Corporate analogue**: COO / Chief Operations Officer

**Authority scope**:
- Routes incoming R6/R7 requests to appropriate Policy-Entity / executor
- Manages citizen lifecycle events after admission (suspend, reinstate, exit) under Law Oracle constraints. Admission itself, and revocation of membership, belong to Membership (§2.10)
- Operates infrastructure (or supervises it) — ledger writes commit, monitor daemons fire, alerts deliver
- Coordinates scheduled tasks (audit cadence, charter review periods, etc.)

**Example filling entities**: Human, AI, Society, Organization, Hybrid

**Notes**:
- In small societies, Administrator overlaps heavily with Sovereign
- In large societies, Administrator is typically a multi-entity organization
- Administrator does NOT make policy decisions (that's Policy-Entity's role) and does NOT make charter decisions (that's Sovereign's role); Administrator executes

### 2.6 Archivist

**Function**: Maintains ledger writes, history, retention; the role that actually writes to the ledger and ensures records are preserved per society's policy.

**Corporate analogue**: Corporate Secretary / Records Manager / Chief Information Officer (records side)

**Authority scope**:
- Writes entries to the society's ledger (or commits Treasurer/Policy-Entity entries through the Archivist for chain integrity)
- Maintains the cryptographic chain of the ledger
- Enforces retention policy (per society's law and any applicable external compliance)
- Provides historical query capability to authorized requesters
- Coordinates with Auditor (when present) for periodic review access

**Example filling entities**: Human, AI, Accumulator (entity type), Service, Society, Organization

**Notes**:
- The Archivist is the role that operationally writes the ledger that Witness signs and Auditor reviews
- For high-stakes societies, Archivist redundancy (multiple entities filling the role) is typical for availability

### 2.7 Citizen

**Function**: Base standing. Citizen is the standing every member holds; at least one Citizen must exist for the society to have members. The Citizen role is the foundation upon which all other roles are built (a Treasurer is a Citizen first, then additionally a Treasurer). Citizen is the standing a member *holds*; Membership (§2.10) is the role that *grants* it.

**Corporate analogue**: Member / Employee / Participant (depending on society type)

**Authority scope**:
- Rights and obligations as defined by society's charter
- May propose actions, file disputes, vote (if society's governance includes voting)
- May be paired with additional roles (Treasurer, Witness, etc.) through the role-LCT-pairing mechanism

**Example filling entities**: Human, AI, Organization, Society (when one society is citizen of another in fractal nesting), any Agentic or Delegative entity

**Notes**:
- Citizenship is universal across Web4 entities; the citizen-role principle and structure are detailed in `entity-types.md` §3.1, and the pairing mechanics (prerequisite check, permanence, termination) in §3.4
- Every entity in a Web4 society holds Citizen as its base role; additional roles are paired on top

### 2.8 Maintainer

**Function**: Periodic examination of the entity's own state, and repair of what has decayed within it. Where the Archivist records what happened and the Auditor checks conduct against law, the Maintainer asks whether the *standing state* the entity's other roles depend on is still true: which members exist, which wiring is live, which documented assumption still holds, and whether the resources the entity needs to keep its commitments remain available.

**Corporate analogue**: Facilities + IT operations + records retention — the functions that keep an organization able to act, distinct from the functions that decide what it does

**Why base-mandatory**: An entity's governance is only as available as the substrate it runs on. Unmaintained state fails *closed and silently*: exhausted resources make a policy engine unresponsive, so decisions are refused for reasons no participant can see or appeal; stale membership keeps stubs and retired identities in decision pools; miswired artifacts leave enforcement pointing at an artifact nobody attested. Each is indistinguishable, from inside, from the law itself refusing. A society that cannot state when its own state was last examined cannot ground a trust claim about anything else it asserts.

**Authority scope**:
- MUST examine, on a declared cadence, the state of its entity, and record the examination — including examinations that find nothing wrong. The entity's MRH bounds what is *relevant* to examine; it does not itself authorize any read or effect
- MUST record each finding with its evidence, an owner, and a **clearing condition** — the specific, checkable fact that closes it
- MUST record the closing edge as well as the opening one: a finding that can only be re-asserted, never closed, is a level and not an event
- MAY read and repair ONLY within the authority its entity's law explicitly grants it — a role scope manifest, a delegation, or a clearance — intersected with the authority of whatever entity fills the role. Defining the role grants none of this by itself
- MUST escalate, rather than widen its own authority, when the evidence it needs or the repair it has identified lies outside that granted authority OR outside its entity's jurisdiction
- MUST NOT acquire reach by traversing its entity's MRH. Relevance is not permission: the role confers attention, not authority

**Example filling entities**: Human, AI, Service, Society, Device (self-test), Hybrid; for a small entity, the same entity that fills its other roles

**Notes**:
- The Maintainer's findings are inputs to the Auditor, not substitutes for it: maintenance reports decay, audit judges conduct
- "Nothing found" is a first-class result. A maintenance record that accumulates only failures can only ever argue for more alarm, and gives a later finding nothing to be measured against

### 2.9 Maintainer as a Role of Any Entity

§2.8 defines the Maintainer within a society because `society-roles.md` enumerates society roles. The role is **not** society-specific, and this subsection states the general form normatively.

> **Any entity that has an MRH MAY define a Maintainer role for itself, and SHOULD do so where its state is relied upon by others.** A society, a hub, a being, a service, a device, a dictionary — and, because roles are themselves first-class entities (`entity-types.md` §3), **a role** — each MAY hold a Maintainer of its own.

Three properties follow, and they are what make the role safe to run unattended:

1. **Two planes, and the role creates neither.** A Maintainer's *examination horizon* is its entity's MRH — what is relevant for it to consider. Its *authority* to read or repair is whatever the entity's law explicitly grants, intersected with the filling entity's own authority. Defining a Maintainer creates no authority at all, which is why an entity may run one continuously without weakening its own boundary. The invariant:

   > **MRH bounds relevance; law and delegated scope bound authority. Maintenance may discover across the former only as permitted by the latter, and may repair only within explicitly granted authority.**

   This is the distinction the governance corpus already holds elsewhere — reach is not authority, a role carries a scope manifest that occupancy delivers and clearance bounds, and scope is an intersection rather than a union. A Maintainer is not an exception to it, and a broader horizon for *review* is never a broader authority to *act*.
2. **Filling is governed by the entity's own law.** *Who* fills the Maintainer role, on what cadence, and what it may repair unattended are determined by the entity's own law — not by this specification, and not by any enclosing society. An enclosing society MAY require that a member *have* a Maintainer, and MAY audit the resulting record; it does not thereby choose the filling.
3. **Composition, not aggregation.** An entity's maintenance state is the fold of its parts' maintenance states. A society does not sweep its members; its members maintain themselves and their records compose. This is the same fractal property §5 states for every other role, and it is what keeps maintenance from becoming the one role that must see everything.

**Subsidiarity is mechanical here, and it is the AUTHORITY gate that makes it so — not the MRH graph.** A repair outside the Maintainer's granted authority is refused by the same gate that refuses any other unauthorized act, and a finding whose subject lies outside the entity's jurisdiction is not the entity's to repair at all. In both cases the Maintainer's only recourse is to record the finding and escalate it to the role that holds the wider scope. An entity therefore cannot be maintained *into* a wider authority than it was granted, however urgent the repair — and a continuously running Maintainer cannot become an ambient superuser by discovering things.

### 2.10 Membership

**Function**: The society's front door, on its inside. Admits members, keeps the roster, removes members, and answers members' questions about their own admission and standing. Where Citizen is the standing a member holds, Membership is the role that grants it. The society's relationships with parties outside it belong to Relations (§2.11), not to Membership.

**Corporate analogue**: Admissions / membership office — the function that decides who comes in, keeps the list of who is in, and handles a member's leaving

**Why base-mandatory**: Every society that has members has admitted them. When no role owns that decision, it is made implicitly: by whoever controls the infrastructure, by a default left in configuration, or by the Sovereign acting outside its charter function. None of those is auditable as a decision. Making Membership base-mandatory makes admission a role with a scope, a record and an accountable holder, in every society, from genesis.

**Authority scope**:
- MUST decide admission requests (accept, refuse, or escalate) under the society's law, weighing the evidence the law names — invitation, sponsorship, and any identity evidence the applicant presents
- MUST keep the society's roster: who is a member, since when, and on what decision
- MUST record each decision with the role and its current filler, so that the record shows which role decided and who held it
- A refusal SHOULD disclose nothing beyond the refusal itself
- SHOULD answer a member's questions about that member's own admission and standing; MUST NOT disclose another member's record beyond what the society's law allows
- MUST NOT amend the charter, sign the society's law, or decide the society's relationships with outside parties — the first two remain with the Sovereign, the third belongs to Relations (§2.11)
- Revocation of a membership MUST be available to the Membership role at any time under the society's law, and MUST be recorded as an event

**Filling at genesis**: Because a society can receive admission requests from its first moment, Membership MUST be filled at genesis. Where the charter names no other filler, the Sovereign's entity fills it, and MAY hand it on through the ordinary role-LCT pairing procedure. A society MUST NOT be left with requests addressed to an unfilled front door.

**Example filling entities**: Human, AI, Service, Society (a membership-services society), Hybrid; for a small society, the same entity that fills its other roles

**Notes**:
- Membership replaces the optional Membership-Authority of earlier drafts. Admission was previously split between Administrator ("citizen lifecycle") and an optional role; it now has one base-mandatory owner, and Administrator executes lifecycle events after admission
- Until 2026-12-09 this role also decided the society's relationships with outside parties and proposed what outsiders could reach. Those moved to Relations (§2.11): deciding who is inside and dealing with those outside are separate functions, and a society's Membership is then the same role whatever the society's scale — a chapter's and a hub's map 1:1
- The role's decisions are inputs to the society's reputation in inter-society contexts: a society whose admission decisions are recorded and consistent with its law can be audited as such (§6)

### 2.11 Relations

**Function**: The society's relationships with parties outside it. Decides requests from other societies and outside entities to establish a relationship with the society, conducts the society's standing relationships — partners, sponsors, and the society's relations with the societies it belongs to or deals with — and proposes what outside parties may reach.

**Corporate analogue**: Partnerships / external relations — the function that answers when another organization asks to work with this one, keeps those relationships going, and is the organization's contact for them

**Why base-mandatory**: Every society that interacts with others has decided whom it deals with. When no role owns that decision, it is made implicitly, in the same unauditable ways §2.10 lists for admission, and outside parties cannot tell who speaks for the society in an ordinary relationship. Making Relations base-mandatory gives every relationship request an accountable seat to arrive at, from genesis.

**Authority scope**:
- MUST decide requests from other societies or outside entities to establish a relationship with the society (accept, refuse, revoke), within the scope the society's law allows for such relationships
- MAY conduct the society's established relationships within that scope: correspond, coordinate, and carry positions the society's law or Sovereign has already set
- MAY propose what the society exposes to parties outside it (which roles or members may be reached, and for what). What is exposed is set by the society's law; Relations proposes, it does not unilaterally widen exposure
- MUST NOT commit the society. An act that binds the society beyond what its law already authorizes needs the Sovereign, or the role and procedure the society's law names for it. Such acts include: joining, federating with, or accepting membership in another society (a regional or global hub among them); accepting obligations of resources or of future acts (sponsorship or partnership terms that move ATP or other value, or bind the society to do something); and any term that would amend the society's law or charter. Relations MAY negotiate and propose these, and MAY carry them out once they are approved; the approval is not the Relations role's
- MUST record each decision with the role and the filler who acted, so that the record shows which role decided and who held it
- A refusal SHOULD disclose nothing beyond the refusal itself
- MUST NOT amend the charter, sign the society's law, or speak for the society in extraordinary inter-society circumstances — those remain with the Sovereign
- Revocation of a relationship MUST be available to Relations at any time under the society's law, and MUST be recorded as an event

**Filling at genesis**: Because a society can receive relationship requests from its first moment, Relations MUST be filled at genesis. Where the charter names no other filler, the Sovereign's entity fills it, and MAY hand it on through the ordinary role-LCT pairing procedure. A society MUST NOT be left with relationship requests addressed to an unfilled seat.

**Several fillers**: Relations is commonly carried by more than one entity at once — for example, a partnerships lead who handles sponsors, and leads who also handle relations with the societies above them. §5 already supports this through a single holder: the role is filled by one team or sub-society (§5.2), whose own members act inside it under its internal accountability. Several entities each paired directly and concurrently to the one role-LCT is a different arrangement, and §5 does not define it. It is a proposed extension, to be defined at chapter scope (the per-role seats of the chapter-roles PRD, web4 PR 1047); until it is defined, a society holds one filler per role. Once it is defined, each such filler will hold a standing pairing to the role for the term the law sets; a filler who acts in the role only occasionally still holds it while not acting, so that every act lands on a pairing that existed before the act; and each act records which filler performed it.

**Example filling entities**: Human, AI, Service, Society (an external-relations society), Hybrid; for a small society, the same entity that fills its other roles

**Notes**:
- A Diplomat / Federation-Representative (§4.2) represents the society in negotiations and federation formation; Relations decides the society's side of individual relationships and conducts them. A small society's Relations often fills both. A society acting as a Federation-Member still needs a Diplomat (§3)
- The Relations role's decisions about ordinary relationships are reversible (a relationship can be revoked). The irreversible or high-consequence acts above are exactly the ones it does not take alone; a society's law MAY further require that a human, or two fillers, approve any act in the role
- The role's decisions are inputs to the society's reputation in inter-society contexts, as for §2.10 (§6)

## 3. Context-Mandatory Roles

These become mandatory based on the society's outward-facing role. Each row gives an illustrative outward role + the inward roles it typically forces. Specific mappings are society-sovereign; this table is informative.

| Outward role | Context-mandatory inward roles | Why |
|---|---|---|
| **Banker** (holds resources for others) | Auditor, Recovery-Authority | Custodianship requires audit trail + recovery from compromise |
| **Notary / Witness-Service** | Witness | The service IS attestation; can't provide it without the role |
| **Court / Arbitration-Service** | Mediator, Auditor | Decisions must be impartially mediated + auditable |
| **Standards-Body** | Auditor, Validator | Standards conformance requires verification |
| **Cooperative** (member-owned, member-governed) | Governance-Council (Membership is base-mandatory, §2.10) | Member control mechanism must exist |
| **Custodian-of-Records** | Archivist (with redundancy), Auditor | Records must survive single-point failure + be auditable |
| **Federation-Member** (participates in higher-order society) | Diplomat | Inter-society representation required |
| **Public-Service-Provider** | Auditor, Validator | Public accountability requires verification + audit |
| **Recovery-Service** (for other societies' LCT recovery) | Recovery-Authority, Auditor | Recovery operations themselves need oversight |

A society audited by peers will be evaluated against the context-mandatory roles expected for its claimed outward role. Missing required inward roles result in T3 trust downgrade or refused federation.

## 4. Optional Roles

The following are commonly defined when needed. The list is illustrative, not exhaustive — societies MAY define new roles as their needs evolve and SHOULD document them in their charter.

### 4.1 Trust / Accountability

#### Witness

**Function**: Neutral attester for transactions; signs ledger entries to provide independent confirmation.

**Note**: At federation depth, Witness becomes structurally necessary even when optional at single-society level. See `inter-society-protocol.md` §4.6 for inter-society resource-measurement attestation (where the Witness role operates at the resource-attestation layer).

**Example filling entities**: Human, AI, Society (a witness-services society), Oracle (specialized for witnessing)

#### Auditor

**Function**: Periodic compliance / treasury / record review. Distinct from Witness in scope (audits patterns; witnesses attest events) and cadence (audits periodic; witnessing per-transaction).

**Example filling entities**: Human, AI, Society, Organization

#### Mediator

**Function**: Internal dispute resolution between citizens. Different from Auditor (which reviews) and Validator (which gates) — Mediator resolves disagreement after the fact.

**Example filling entities**: Human, AI, Society (an arbitration society), Hybrid

#### Validator

**Function**: Pre-commit action verification — gates an action before it executes/commits to the ledger. Different from Witness (which records after) and Auditor (which reviews periodically).

**Example filling entities**: AI, Service, Society, Oracle

#### Effector

**Function**: Enacts the society's graded responses to witnessed violations — the response vocabulary of `hub-law-schema.md` (`notice | quarantine | correct | rehabilitate` + the parse-don't-enact kinetic class). Second-person and post-recognition: distinct from Validator (gates one's *own* act pre-act), Witness (attests events), and Auditor (reviews and adjusts trust tensors — the Effector's recognition-side sibling). Every enactment is an R7 act whose Reference binds the recognition evidence that licenses it, gated by RWOA+S+V+F. Role shape in `entity-types.md` §4.8; SAL registration in `web4-society-authority-law.md` §5.6. Who fills it, its thresholds, and when it acts are society law.

**Example filling entities**: Human, AI, Society (an enforcement-services society), Hybrid

### 4.2 Inter-Society

#### Diplomat / Federation-Representative

**Function**: Represents society in inter-society negotiations (first-contact protocol, federation formation, ongoing federation participation).

**Example filling entities**: Human, AI, Society (a diplomatic society), Organization

#### Agent (AGY)

**Function**: Specialized role for delegated authority; acts on behalf of a Client entity within scoped constraints. See `entity-types.md` §4.6.

**Example filling entities**: Human, AI, Service, Hybrid

#### Client (AGY)

**Function**: Principal entity in agency delegation. See `entity-types.md` §4.7.

**Example filling entities**: Human, AI, Organization, Society

### 4.3 Governance

#### Authority

**Function**: Scoped delegation powers (finance, safety, membership, etc.). Can create sub-authorities with limited scope. See `entity-types.md` §4.2.

**Example filling entities**: Human, AI, Organization, Society

#### Membership-Authority (promoted)

Promoted to the base-mandatory **Membership** role (§2.10). A society that named a Membership-Authority in its charter fills §2.10 with the same entity. Where that authority also handled the society's outside relationships, those go to Relations (§2.11).

#### Governance-Council

**Function**: Collective body for charter amendments. Distinct from Sovereign when amendments require deliberation rather than unilateral decision.

**Example filling entities**: Society (the council is itself a society of members), Federation, Organization

#### Recovery-Authority

**Function**: Controls re-issuance of compromised LCTs. Essential for high-value societies where LCT compromise is real risk.

**Example filling entities**: Human, Society (a recovery-services society), Hybrid (Human-with-hardware-attestation)

### 4.4 Technical / Operational

#### Architect

**Function**: Technical direction for societies with significant technical surface. Maintains the technical decisions documented in the charter.

**Corporate analogue**: CTO / Chief Architect

**Example filling entities**: Human, AI, Society, Hybrid

#### Oracle (non-Law)

**Function**: External data provider for the society — price feeds, weather data, hardware attestation results, etc. See `entity-types.md` Oracle entity type.

**Example filling entities**: Oracle (entity type), Service, Device, Hybrid

#### Dictionary

**Function**: Living semantic bridges managing compression-trust between vocabularies. See `entity-types.md` Dictionary entity type.

**Example filling entities**: Dictionary (entity type), AI, Society, Hybrid

#### Steward

**Function**: Custodian of resources external to ATP — physical assets, IP rights, equipment that isn't fully reified into ATP. Optional; for societies that hold non-fungible resources.

**Example filling entities**: Human, Organization, Society

## 5. Fractal Composability

A normative property of every role defined in this specification:

> Every role — including the Maintainer of §2.8 — MAY itself define a Maintainer for its own state (§2.9), since roles are first-class entities with their own MRH.
>
> A role MAY be filled by any of:
> - A single entity (Human, AI, Service, Device, etc.)
> - A society (the role's responsibilities are discharged by the filling society's own operations)
> - A federation of societies (the role is discharged by inter-society arrangement)
>
> Role authority binds to the **role LCT**, not to the filling entity's LCT. When the filling entity changes, the role's history and authority continue uninterrupted; only the binding rotates per the role-LCT-rotation procedure.

This matches how corporations actually scale: a small startup's "CFO" is one human; a Fortune 500's "CFO" is supported by an entire Finance department which is itself a structured organization. The position is durable; the filling changes.

For Web4 specifically, this enables:

| Society scale | Role-filling pattern |
|---|---|
| Solo founder | One entity (human) fills all 10 base-mandatory roles (Policy-Entity decisions may be AI-assisted) |
| Small team (~5-20 members) | Each role typically one entity; some entities wear multiple hats |
| Medium organization (~50-500) | Each role is one team / sub-organization |
| Large enterprise (~1000+) | Each role is a sub-society; the society itself is a federation of role-societies |
| Federation | Shared roles (e.g., shared Treasurer for shared currency) are filled by federation-level sub-societies |

### 5.1 Multi-Hat Pattern (small societies)

A single human entity in a solo society can hold:
- Citizen role (base standing)
- Sovereign role (charter authority)
- Law Oracle role (law publishing; possibly minimal — one foundational law per charter)
- Treasurer role (ATP ops)
- Administrator role (execution)
- Archivist role (ledger writes)
- Policy-Entity role (per-action decisions; possibly with AI-assist)
- Maintainer role (examination and repair of standing state)
- Membership role (admission and the roster)
- Relations role (outside relationships)

This is structurally valid. The role-LCT pairing makes each hat-wearing explicit so accountability for actions remains traceable to the specific role even when one entity wears many.

### 5.2 Role-as-Society Pattern (large societies)

In a large enterprise society, the "Treasurer" role's LCT is held by a sub-society (e.g., "Finance Society") that has its own internal structure (its own Sovereign, Law Oracle, etc.). When the role acts, the action is signed by the Finance Society's society-LCT, with internal accountability handled within Finance Society.

### 5.3 Role-as-Federation Pattern (very large societies)

In federation contexts, a single role can be filled by a federation of sub-societies. Example: a multinational corporation's Treasurer might be a federation of regional Finance Societies (US-Finance, EU-Finance, APAC-Finance), each handling its region's ATP operations, federated under a shared charter that handles cross-region transactions.

## 6. Audit Implications

Other societies audit the role structure to establish and maintain trust. The audit attends to:

1. **Are all base-mandatory roles filled?** — A society missing any base-mandatory role is non-operational.
2. **Are the right context-mandatory roles filled for the society's claimed outward role?** — A self-described Banker without Auditor + Recovery-Authority is making claims it can't structurally back.
3. **Are role-LCT pairings current and witnessed?** (per `LCT-linked-context-token.md` witnessing requirements) — Stale pairings (filling entity left but role-LCT still binds to them) are an audit failure.
4. **Are roles' actions consistent with their authority scope?** — A Treasurer making policy decisions, a Policy-Entity making charter amendments, admissions decided by anyone but the Membership role, or relationships with outside parties decided by anyone but the Relations role, indicates role-confusion. So does a Relations act that committed the society (§2.11) without the approval the society's law names.
5. **For societies with optional roles defined**: do the role's operations match the charter's description of the role's authority?

T3 trust scores for the society as a whole (in inter-society contexts) are derived in part from this audit.

## 7. Relationship to Other Specs

| Spec | Relationship |
|---|---|
| `SOCIETY_SPECIFICATION.md` | Specifies structural requirements (Law Oracle, Ledger, Treasury, Society LCT); this spec specifies the roles that operate on those structures |
| `entity-types.md` | Lists entity types with example roles each can fill; this spec lists roles with example entities each can be filled by (the symmetric dual) |
| `inter-society-protocol.md` | Inter-society interactions reference the Diplomat role (`inter-society-protocol.md` §2.2 federation genesis). That spec's §6.2 defines semantic viability criteria that constrain role composition. ATP measurement witnessing (`inter-society-protocol.md` §4.6) involves the Witness role at the resource attestation layer. Bidirectional dependency. |
| `mcp-protocol.md` | MCP actions consume the role taxonomy directly: Policy-Entity signs action decisions (§7.3), Witness co-signs high-consequence actions (§7.3; selection governed by §7.5), Archivist persists audit bundles (§7.3), Treasurer negotiates exchange rates (§7.7, WIP v0.1.0-draft). |
| `web4-society-authority-law.md` | The SAL spec defines Citizen, Authority, Law Oracle, Witness, Auditor, and Effector from the Society–Authority–Law perspective with detailed normative requirements (birth certificates, delegation chains, ledger interfaces, audit transcripts). This spec provides the role taxonomy; SAL provides the operational protocol for a subset of those roles. |
| `r6-framework.md` | R6 actions are dispatched through Administrator, evaluated by Policy-Entity, witnessed by Witness, recorded by Archivist |
| `r7-framework.md` | R7 actions add Reputation back-propagation through the same role chain |
| `LCT-linked-context-token.md` | Each role has its own role-LCT; filling entities are paired with the role-LCT |
| `t3-v3-tensors.md` | Each (entity, role) pair has its own T3/V3 tensors; a single entity has different trust scores for different roles |

## 8. Future Work

The following remain open for v0.2+:

- **Role-LCT pairing protocol** — operational mechanics of pairing an entity to a role-LCT, rotating, suspending, and revoking. Currently implied by LCT spec; deserves explicit treatment.
- **Cross-role conflict resolution** — when a single entity holds multiple roles and their authorities conflict (Treasurer who is also Auditor: can they audit their own treasury operations?). Likely society-policy not protocol, but worth documenting patterns.
- **Role-specific T3/V3 sub-dimensions** — Treasurer-Talent and Witness-Talent are different specialized capabilities; the spec could enumerate sub-dimensions per role.
- **Role-deprecation lifecycle** — when a society removes a role from its charter, what happens to entities currently filling it? Their other roles continue; the deprecated role's authority is wound down.
- **Standardized context-mandatory mappings** — per §3, specific outward-role → required-inward-role mappings are society-sovereign. A future spec MAY establish standard mappings that the fleet collectively endorses, raising auditability.

## 9. Acknowledgments

This specification was substantially shaped by 2026-05-13 dialogue with dp on corporate-structure parallels and the role-of-roles within fractal societies. Particular acknowledgment for the context-mandatory framing: the idea that a society's outward-facing role determines its inward role requirements, and that this constraint is auditable. The Web4 model becomes substantially more concrete when the role taxonomy is made explicit.
