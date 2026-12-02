# Web4 and AWS Greenlight: an open standard and a vendor platform

**Status:** comparison note, 2026-12-01. Not a normative specification. It rests on AWS's public product page and user guide as read on that date, while Greenlight was in preview, and on this repository's own [status](../../STATUS.md). Nobody here has run Greenlight. AWS's product will change; re-check before relying on any detail below.

## Short version

AWS Greenlight and Web4 start from the same premise: an agent cannot be governed by instructions it may choose to ignore. Rules have to be explicit and enforced outside the agent's own reasoning.

They differ in what kind of thing they are.

- **Greenlight is a service.** AWS drafts policies with you, checks them with automated reasoning, and hands them to AWS-documented enforcement points.
- **Web4 is a standard.** It defines identity, authority, law and witnessed record in a form that any implementer can build, any operator can host, and any relying party can check without asking the vendor.

The two are not mutually exclusive. A policy checked by Greenlight can govern an agent whose identity, delegated authority and record follow Web4.

## What AWS built

From AWS's documentation:

- **Policy language.** Policies are written in Dogwood, which AWS describes as "an open source policy language for AI agents" that "extends Cedar".
- **Authoring.** Greenlight drafts rules from your documented procedures and from calls your agent has already made. Nothing changes until a person approves a policy set.
- **Verification.** Five checks: validation against the tool schema, simulation against recorded calls, analysis of the whole policy set, property checks "for every possible call", and generated test cases.
- **Enforcement.** "Your gateway's policy engine or your Strands Box enforces the policies." Greenlight "is used only to write and check them, so your agent keeps working even if the AWS Greenlight service is unavailable."
- **Limits AWS states itself.** Some results are "Inconclusive". The analysis reasons about declared schemas and modeled call histories, and AWS notes that it does not know what tools really return or which controls outside the policies apply. Each session is assumed to start with no history.

This is serious work, and the published limits are a model of how to state what a verification does and does not prove.

## Where AWS is ahead

- **Formal verification of policy.** Greenlight reasons about combinations of rules that ordinary tests miss. Web4's policy engine has tests and conformance fixtures; it has no equivalent proof tooling.
- **Drafting policy from what an organization already has.** Turning procedures and traces into proposed rules lowers the cost of starting. Web4 law is written by its operators today.
- **Reach.** AWS can put this in front of a very large number of customers through services they already use.

## What differs

| Question | AWS Greenlight | Web4 |
|---|---|---|
| What is it? | A managed service, in preview, with an open policy language | An open standard with reference code under AGPL-3.0-or-later |
| Who can implement it? | AWS operates the authoring and verification service | Anyone; the specifications and reference implementations are in this repository |
| Where does it run? | Enforcement at an Amazon Bedrock AgentCore gateway or a Strands Box | Wherever the operator chooses, including entirely on their own machines |
| Whose identity system? | AWS credentials and IAM, which Greenlight leaves unchanged | An entity's own persistent identity, with scoped, signed delegation |
| What does a rule decision rest on? | Policy over a session's modeled call history | Identity, role, delegation, applicable law and witnessed history |
| Who can check the record? | The operator, through AWS logs and dashboards | The operator and whoever they choose, from an append-only witnessed ledger in an open format |
| Whose rules, between organizations? | One operator's policies over its own agents | Each society keeps its own law; federation between societies is specified, not yet deployed |
| What happens on refusal? | A person reviews and revises policy | Refusal carries a reason; escalation and appeal are part of the law and are witnessed |

Two cautions on reading this table:

- **Dogwood is open.** The contrast is not open against closed. It is a standard that defines the whole accountability relationship against a platform that implements one part of it very well.
- **Web4 is research-stage.** Core packages are published and the reference deployments run daily on our own systems. Higher-assurance enforcement, conformance and federation are still being built. The current assurance grade of the reference gate is cooperative and tamper-evident, not adversary-proof.

## Why the standard matters

A policy decision answers one question: may this call proceed? An organization that lets agents act for it eventually has to answer others.

- **Who is acting, and who gave it that authority?** In Web4 the identity and the delegation belong to the entity and its society. They are not an account in one provider's directory.
- **What happened, in a form someone else can check?** A witnessed record in an open format can be handed to an auditor, a customer or a counterparty you choose. It does not depend on continued access to the system that produced it.
- **Whose rules apply when two organizations' agents meet?** A vendor platform governs agents inside one operator's boundary. A standard is what lets two operators, on different infrastructure and under different rules, each keep their own law and still establish what was agreed and done.

A standard also leaves the choice of platform open. An AWS customer can adopt Web4 without leaving AWS, and an operator who must keep everything on their own hardware can do that too.

## Working together

Nothing here requires choosing one. Two integrations look worthwhile and are unbuilt:

- **Dogwood or Cedar as a verification backend** for the classes of Web4 law that can be expressed in it. Whether delegation, revocation, precedence and escalation survive that translation is an open question to be tested, not assumed.
- **Importing a gateway's decision evidence** into a Web4 record, with the assurance limits of the source carried along.

## Sources

- [AWS Greenlight product page](https://aws.amazon.com/greenlight/)
- [What is AWS Greenlight for Agents?](https://docs.aws.amazon.com/greenlight/latest/userguide/what-is-greenlight.html)
- [Limitations of AWS Greenlight for Agents](https://docs.aws.amazon.com/greenlight/latest/userguide/limitations.html)
- This repository: [README](../../README.md), [STATUS](../../STATUS.md), [PATENTS](../../PATENTS.md), [governance position](WEB4_GOVERNANCE_POSITION_2026-10-24.md)

The Hestia repository carries a companion note on the same product from the point of view of teams: [Hestia and AWS Greenlight](https://github.com/dp-web4/hestia/blob/main/docs/HESTIA_AND_AWS_GREENLIGHT.md).
