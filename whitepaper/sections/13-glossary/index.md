# Glossary

Compact definitions for every term this paper relies on. The standard's [GLOSSARY.md](https://github.com/dp-web4/web4/blob/main/web4-standard/GLOSSARY.md) is the authoritative, complete vocabulary.

## The equation elements

**MCP — Model Context Protocol.** The open protocol through which agents discover and invoke tools, read resources, and exchange context. Web4's I/O membrane: every boundary crossing is attributable, contextual, and witnessed.

**RDF — Resource Description Framework.** The W3C standard for typed subject–predicate–object statements. Web4's ontological backbone: every relationship (trust, witnessing, delegation, relevance) is an RDF triple, extensible without central coordination.

**LCT — Linked Context Token.** Web4's presence primitive: a non-transferable, cryptographically anchored record permanently bound to one entity, accumulating witnessed history over its lifecycle (genesis → active → rotation → void/slashed). Every LCT *contains* six required components — identity, binding, MRH, policy, T3, V3 — so each presence carries its own horizon and tensors. The foundation every other mechanism builds on.

**LCT capability levels.** The six-grade ladder of presence maturity: STUB, MINIMAL, BASIC, STANDARD, FULL, HARDWARE. Levels 0–4 accrete with the record; level 5 (hardware anchor) requires re-issuance, since the anchor must sit inside the signed binding from creation.

**Device constellation.** A Root LCT plus its Device LCTs, each bound to one hardware anchor and cross-witnessing the others. Trust is capped by anchor composition (single software key 0.40 → three-plus diverse hardware 0.98); recovery follows a quorum of the constellation. Identity as coherence across witnesses.

**T3 — Trust Tensor.** Capability measured along three root dimensions — **T**alent, **T**raining, **T**emperament — each an open-ended RDF sub-graph of context-specific sub-dimensions. Always bound to an entity-*role* pair, never to an entity alone.

**V3 — Value Tensor.** Contribution measured along three root dimensions — **V**aluation, **V**eracity, **V**alidity — same fractal RDF pattern. The verification side of `T3/V3`: claimed capability checked against delivered value.

**MRH — Markov Relevancy Horizon.** An entity's zone of relevance — what it can perceive, act on, and be affected by — implemented as a typed RDF relationship graph inside the LCT, with three canonical edge kinds (`boundTo`, `pairedWith`, `witnessedBy`) and bounded traversal (default depth 3). The `*` in the equation: all trust is contextualized by horizon.

**ATP/ADP — Allocation Transfer / Discharge Packets.** The value-feedback cycle, modeled on cellular energy metabolism: work discharges ATP into ADP; witnessed, recognized contribution recharges ADP into ATP. Semi-fungible (units equivalent, histories distinct). A feedback layer on the foundation — not a foundation.

## Composed concepts

**Entity.** Anything that can bear presence — human, AI agent, organization, role, task, resource, or device. Defined by having (or being able to have) an LCT.

**R6.** The anatomy of every Web4 action: **R**ules + **R**ole + **R**equest + **R**eference + **R**esource → **R**esult.

**R7.** R6 with **R**eputation as a first-class output: the Request↔Result delta feeds back into the actor's T3/V3 tensors. The mechanism by which trust is computed rather than declared.

**Role (as entity).** A capacity — "Data Analyst," "Citizen," "Witness" — holding its own LCT, permission boundaries, and performance history, independent of whoever currently performs it. Agents pair with roles; both records update.

**Base-mandatory roles.** The ten roles every Web4 society must have filled — Sovereign, Law Oracle, Policy-Entity, Treasurer, Administrator, Archivist, Citizen, Maintainer, Membership, Relations — with one entity free to hold several. **Citizen** is the standing every member holds; **Membership** is the role that grants it — the society's front door for admission, filled at genesis. **Relations** handles the society's relationships with outside parties, also filled at genesis; it conducts them but cannot commit the society on its own. The **Maintainer** examines its entity's own standing state on a declared cadence and records each finding with a clearing condition; its MRH bounds what it examines, its entity's law bounds what it may repair. Any entity with an MRH may define one.

**Witnessing.** The corroboration fabric: entities observing and signing records of other entities' acts, making presence and history tamper-evident through accumulated independent observation rather than central authority.

**Society.** A bounded group of LCT-bearing members with shared law and collective memory — itself an entity with presence. Societies interact through the same MCP membrane as individuals (fractal governance).

**SAL — Society–Authority–Law.** The governance pattern: society as bounded membership, authority as explicitly delegated (never assumed) power, law as inspectable versioned *data* gating actions through the R6 Rules slot.

**AGY — Agency delegation.** The pattern for explicit, revocable grants of authority from one entity to another, every grant an inspectable link in the relationship graph.

**ACP — Agentic Context Protocol.** The extension of MCP for agents that *initiate*: plan → approve → execute → record, keeping autonomous action inside the accountability grammar.

**Dictionary entity.** A living, LCT-bearing translator between domain vocabularies, accumulating its own trust record as it translates — making semantic fidelity witnessed and measurable.

**Compression-trust.** The principle that communication efficiency depends on shared context: dense meaning transfers safely only where trust in shared understanding is high; dictionary entities manage the decompression across boundaries.

**did:web4.** The DID method bridging LCTs to the W3C Decentralized Identifier ecosystem.
