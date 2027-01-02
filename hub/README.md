# Web4 Community Hub

> **Hub turns a community or organization into a self-governing Web4 society with member-owned identity, roles, law and a witnessed ledger.** Minimum-viable Web4 society for a community chapter.
>
> A prospective member should be able to inspect that society as a governed relationship rather than trust an opaque platform operator: current law, authority, evidence, recourse and exit all matter. See the Web4 [participant self-assessment](https://github.com/dp-web4/web4/blob/main/docs/ENTITY_START_HERE.md).

## What a chapter gets

The first use of the hub is a volunteer community chapter, and that product is built and in pilot. It is for an organization that already runs on email, chat and goodwill, and wants its work to stop depending on who happens to remember what.

- **Every piece of work has an owner and a backup.** A step in putting on an event, a committee's milestone, a question that came in by email: each is one task with a named person on it and a named second.
- **Nothing sits because someone is away.** A task nobody acts on moves to its backup, then to the committee's leads.
- **Everyone can see who does what.** Each committee has its leads, a goal and dated milestones, drawn on a timeline. Anyone in the chapter can see what each person has taken on, say what they need, and offer help.
- **The rules are written down, and so is what happens.** A chapter writes its own law, and the hub checks many acts against it before they happen, such as setting a committee's goal or sending out an announcement. Others, such as planning an event, follow [fixed rules built into the hub](docs/HUB-LAW.md#acts-the-law-does-not-see-yet) instead. Either way, what was done goes on a record nobody can quietly edit, and so does any change to the law.
- **AI works under the same rules as people.** A member can connect their own AI assistant. It acts as that member, can do only what that member may, waits for a person before anything goes out to others, and can be cut off with one button. What it does is recorded like anything else.
- **Nothing new to log in to.** Each person works from links in their own email, and the chapter keeps its email and Slack. The public sees a front page, a way to join the list, and recaps of what the chapter has done.

Start with the chapter kit, [`examples/chapter/`](examples/chapter/):

| Doc | What it covers |
|---|---|
| [`examples/chapter/README.md`](examples/chapter/README.md) | What the chapter gets, the four processes, and how to set one up |
| [`examples/chapter/ROLES.md`](examples/chapter/ROLES.md) | Who can do what on a chapter hub |
| [`examples/chapter/CLIENTS.md`](examples/chapter/CLIENTS.md) | Building another front end, or connecting an assistant |
| [`docs/PRD_CHAPTER_PRODUCT.md`](docs/PRD_CHAPTER_PRODUCT.md) | The product spec |

A chapter hub is `hub serve` plus three small helpers built from this workspace: `hub-nudge` (sends the chapter's mail), `hub-intake` (reads the chapter's mailbox) and `hub-page-agent` (the chapter's optional assistant for its front page).

> **Where development happens.** The canonical home of this code is the
> [`hub/`](https://github.com/dp-web4/web4/tree/main/hub) directory of the
> [dp-web4/web4](https://github.com/dp-web4/web4) monorepo —
> [4-hub](https://github.com/dp-web4/4-hub) is a standalone read-only mirror
> published from it by `scripts/publish-4-hub.sh` (filtered history of `hub/`
> + `web4-core/`, layout preserved so it builds out of the box). File issues
> and PRs against **web4**.

> **Status — reference proof-of-concept.** This crate is the open reference POC.
> Production and advanced development continue in a separate private repository;
> features may land here later behind stable plugin interfaces.

A single-binary Rust daemon (~6 MB) that turns a community chapter into a sovereign Web4 society — 10 base roles, signed founding charter, append-only witnessed ledger, and a multi-surface API: a small MCP `/tools/*` convenience surface, a full REST `/v1` API, a sealed member↔hub channel, and an operator admin web GUI — all driven by the same admin CLI and Docker deployment. First deployment target: a pilot community chapter. Any community willing to operate as a Web4 society can use the same software.

## Witnessed law

A society chooses its law. Hub makes that law inspectable. To establish whether a particular rule applied, check the route that recorded the act.

- **Signed, machine-readable law.** The PolicyEntity gate evaluates rules on covered paths. Some [chapter actions](docs/HUB-LAW.md#acts-the-law-does-not-see-yet) check law integrity and record a witness without evaluating individual rules. A ledger entry alone cannot establish that a rule allowed the action. The law is **inspectable by anyone** (`GET /v1/hubs/:id/law`), *including while the hub's vault is locked*: the rules are public even when the hub can't yet act on them.
- **Changeable only with authority, and witnessed.** Amending the law requires unlock + signing and lands as a `LawAmended` event on the **append-only, hash-chained, witnessed ledger** — alongside every membership, role, skill, and intro act. You cannot quietly change the rules.
- **Fail-closed secrets.** The Sovereign key is encrypted at rest; the daemon never silently writes a plaintext key (an empty passphrase is allowed but must be *explicit*). A hub whose vault is locked **degrades to a read-only no-LCT surface** rather than running ungoverned.
- **Governed startup (shipped).** Unlocking a hub is itself an auditable, governed act — always recorded. Locked-mode ships today. **Ignition is tier-1 only: a human-supplied passphrase every boot** (`hub unlock`, or a loopback `POST /v1/hubs/:id/unlock`); hands-off ignition (hardware-bound / M-of-N-at-boot) is *not* shipped. What also ships is the **generic tier-2 M-of-N quorum seam** (`POST /v1/hubs/:id/unlock/challenge` + `/unlock/attest`), which **requires an already-ignited hub** — it is a witnessed quorum gate on *releasing the protected tier*, not a second way in. The hub opens a release intent (secret, operation, destination, council policy, expiry, nonce), issues each council member a single-use challenge, VERIFIES every approval and decline against the key the ledger pins for that member (a verified decline vetoes, terminally), and ledgers each verified step; at the threshold it records the intent consumed — at most once — and then opens the Sealed protected item with a credential the hub has held since ignition — into hub memory, the destination the intent signs; the attest response reports status only, never the payload. `/unlock/challenge` is loopback; `/unlock/attest` is network-reachable by design, and the verified approval signature is its only authority. The decision is the built-in quorum verifier's (`hub_lib::unlock_quorum`; `hub attest-unlock` is the approver's client), enabled with `HUB_TIER2_UNLOCK=quorum`. Not enabled, tier-2 reports N/A (501) and the hub runs unaffected — the novel quorum logic is pluggable, the seam is public. *Convenience is policy; the audit trail is not.*

We don't mandate the policy. We insist that whatever the policy is, is followed verifiably.

## Current status

**[December 27 evidence guide](STATUS.md)** · Check law coverage, implemented chapter checklists, proposed work management and the distinction between source and release.

**MVP complete (Sprints 0-6).** Buildable, runnable, documented for chapter organizers. Pilot-ready.

| Sprint | Capability | Status |
|---|---|---|
| 0 | Workspace scaffold + PRD + sprint plan | ✓ |
| 1 | Society instantiation (10 base roles + signed charter) | ✓ |
| 2 | Chapter ledger (hash-chained signed event log) | ✓ |
| 3 | HTTP surface — small MCP `/tools/*` convenience set + full REST `/v1` API + sealed member channel | ✓ |
| 4 | Admin CLI + operator admin web GUI | ✓ |
| 5 | Docker package + first-chapter demo scripts | ✓ (Docker untested on dev machine; first operator with Docker should report) |
| 6 | Pilot-organizer docs + polish | ✓ |

**Sprint F0 — Phase 0 of the federated PRD (2026-08, *partially* landed).** [`docs/PRD_HUB_V2_FEDERATED.md`](docs/PRD_HUB_V2_FEDERATED.md)
is the maintained north star for what the hub becomes: peer federation, greater hubs chartered for a
narrow role, fractally-joinable ledgers, roles as runtime entities, roles promotable into sub-hubs,
and edge-scoped law compatibility rather than shared law. **R1–R6 are specified and unbuilt** — the
PRD carries falsifiable acceptance criteria so that is checkable rather than asserted. Phase 0 gates
the rest and is **not yet complete** — R7c is partial and R7d has not started:

| | capability | status |
|---|---|---|
| R7a | degraded-event recording; reputation deltas carry a conduct-vs-infra class, and infra never scores as conduct | ✓ (#703) |
| R7b | asserted-asker admission — a self-asserted identity collects no peer factors | core landed (#706); witnessed sponsor-vouch completion open (#707) |
| R7c | deploy ratification — the running binary self-reports; **currency is not ratification** | **partial** — ratified-artifact visibility landed (#708); protecting the deploy closure (unit/ExecStart, deploy scripts, staged artifact, manifest) is open and **gates Phase 0** (#709) |
| R7d | availability parity instrument | not started |

Also design-stage, both sides: the **role-scope bridge** ([`docs/PRD_ROLE_SCOPE_BRIDGE.md`](docs/PRD_ROLE_SCOPE_BRIDGE.md),
#715) — a role charter carries a scope manifest, occupancy delivers it to the occupant's own daemon,
and a member-level clearance bounds it. Scope is an intersection, never a union.

**Post-MVP hardening (2026-07).** A full external security review (GPT-5.5 Pro, 3 passes) drove a
hardening cycle, all landed: MCP write tools moved off the public listener onto the loopback operator
plane; `assign_role` gates council/law *before* persisting; **pluggable operator-auth** (`HUB_OPERATOR_AUTH=token`);
sealed-channel **freshness enforcement** on write tools; **`HUB_PROFILE=production`** refusing unsafe
defaults (the law arm at whichever moment the law is actually readable — boot on a plaintext store,
**ignition** on an encrypted one, where it is sealed in the vault); law-integrity **fail-closed** on
mismatch; issuer URLs from `HUB_PUBLIC_BASE_URL` not the Host header; unlock-verifier timeout. Plus
the **`hub up`** turnkey deploy kit (see *Deployment models*) and the start of role-based launch
orchestration (roles as LCT entities).

**Durable member messaging (2026-07; corrected 2026-09, web4#867).** The per-citizen sealed mailbox is
**persisted and rehydrates on ignition**, so a queued notice survives a relight (*accept-and-defer*,
mcp-protocol §7.8). What it is **not**, for most members: *park-before-ACK*. The original claim here
overstated it (#867) — until #869 a failed store write still answered `delivered:true`, and the legacy
`notifications` poll is **consume-on-response**: it deletes the queue before the caller has the reply,
so a lost response loses the notices. #869 makes acceptance commit-before-success for every member, and
adds an opt-in **receipt mode** (`hub-mailbox-receive-v1`: non-destructive fetch + recipient-bound ACK,
retryable across restarts), enabled per member by the operator — see
[`docs/MAILBOX_RECEIPTS.md`](docs/MAILBOX_RECEIPTS.md) for what it does and does not yet guarantee. Two message paths ride this: **`send_secret`** — a
**content-blind** member→member relay where the sender pre-seals the body and the hub stores and forwards
a ciphertext it cannot read (only a known member may be addressed; the relay is anti-replay-gated like
every write) — and a **durable pair-message sidecar** that persists paired-channel messages across all
backends (`file` / `sqlite` / `dynamodb`) so a member↔member conversation survives restart. A member's
pinned channel key is resolvable by UUID at **`GET /v1/hubs/:id/members/:uuid/pubkey`**.

## Deployment models (in process)

> **Status: in process.** The hub runs today as a single binary + config file (see [Quick start](#quick-start)). The map below is the target set of turnkey deployment postures — and the `hub up` installer that selects them — so an operator with no IT background can stand a hub up in one command.

The same binary is meant to serve a spectrum of deployments — each a **fail-closed config profile, not a fork** — chosen by one question: *how will people reach this hub?*

| Archetype | Reachability | TLS | Operator access | For |
|---|---|---|---|---|
| Dev / local | localhost only | none | loopback (dev-warn) | building / testing |
| Private (VPN) | overlay / tailnet only | overlay | SSH / loopback | trusted teams & fleets |
| Public, managed | public DNS (e.g. Fly.io) | automatic | operator token | zero-server-care hosting |
| Self-hosted, fixed IP | public, port exposed, no VPN | auto (Caddy + Let's Encrypt) | token; admin plane loopback | own-your-infra / data locality |
| Self-hosted + VPN admin | public channel; **admin plane VPN-only** | automatic | token on channel; admin over overlay | public society, private administration |
| Self-hosted via tunnel | public via reverse tunnel — **no static IP, no port-forward** | tunnel-provided | token | behind NAT / non-experts |

**The `hub up` command (first increment available).** One command asks how the hub will be reached, maps it to an archetype, and writes a ready **fail-closed config profile**:

```
hub up ./hub --profile public-tunnel --domain hub.4-gov.org
```

It writes `hub-up.env` (`HUB_PROFILE` / `HUB_OPERATOR_AUTH` / `HUB_PUBLIC_BASE_URL` / `HUB_BIND` for the archetype), a signed **starter law** (fail-closed default), and — for public archetypes — a `0600` **operator token**, then prints a tailored go-live runbook (`init → set-law → [tunnel/TLS] → export-public-identity → serve → unlock`). Public archetypes are enforced fail-closed: `public-*` always uses token auth + the production profile + a domain, so a non-expert cannot accidentally stand up an open, unauthenticated, no-law public hub. On an encrypted (`sqlite`) hub the law is sealed in the vault and unreadable until ignition, so there the law check runs at `hub unlock` — which refuses — and the hub serves only the locked tier (well-known, unlock, law, issuer metadata) until it passes. *In process:* fully automating the TLS/tunnel/systemd steps the runbook currently prints.

## What this is

- **Web4 society shell** — uses `web4-core` + `web4-trust-core` directly; no reimplementation of LCT / T3/V3 / MRH / ATP / R6 primitives
- **AGPL-3.0-or-later** — patent grant per web4 root `PATENTS.md`; any community can fork
- **Single binary, single config file** — `docker compose up` deploys; chapter organizer needs no DevOps experience
- **Local-first, encrypted at rest** — chapter data stays in the chapter's directory; no telemetry, no vendor data extraction. The SQLCipher state store, the identity vault, and the ledger are all encrypted on disk with a key derived from the vault passphrase, held in memory only after ignition

## Extending the hub (plugin seam)

The hub is **open-core**: the daemon owns the hard parts — authenticating the
caller, gating by hub law, bounding results to the caller's tier, and sealing
the response — and tools plug in behind that. The generic seam lives in the
[`hub-plugin`](hub-plugin/) crate:

- `ToolPlugin` — implement `name()` + `handle(ctx, args)`; the host runs your
  handler only after `gate → handle → scope`.
- `PluginCtx` — the capabilities the host *lends* a plugin (sign as the hub LCT,
  read projected state, send a sealed payload to a peer). Deliberately generic —
  the seam never names a specific tool.
- `PluginRegistry::dispatch` — the canonical `gate → handle → scope` path, the
  same contract the daemon's channel dispatch implements independently.

### Status — which host loads the seam today

| host | links `hub-plugin` | dispatches through `PluginRegistry` | shipped plugin |
|---|---|---|---|
| `hub-daemon` | **yes** | **yes** — `dispatch_channel` falls through to `RestState::plugins` for any tool no built-in arm handles, after the same tier resolution, presence touch and law gate the built-ins get | none registered by default |
| `hestia` (`hestia/core`) | yes — path dep, re-exported by `core/src/plugin.rs` | no — it defines `ConstellationPlugin` but nothing in hestia calls `PluginRegistry::dispatch` | `ConstellationPlugin` (defined, not dispatched) |

Registration is compile-time: `RestState::with_plugins(registry)` at construction,
no dynamic loading, no plugin directory. So adding a handler to this daemon means
building a binary that registers it — a thin `main` over the public crates — rather
than editing `hub-daemon`. Two `PluginCtx` capabilities are named gaps: `sign`
works in Local signer mode and fails closed in Hestia mode (the vault does not yet
know a plugin intent), and `send_to_peer` returns *unavailable* because pair
messages are a relay mailbox, not a request/response transport.

## What this isn't (MVP scope)

- Not a Member Presence Toolkit (Hestia multi-hub plugin — separate package, V2)
- Not the Central Overlay layer (cross-chapter federation, global skill graph — V2)
- Not a general-purpose member portal. What ships for people is the chapter product's pages ([What a chapter gets](#what-a-chapter-gets)): a public front page, a join list, recaps, and each person's own pages reached by link. For operators, an **admin web GUI ships** on the operator plane (127.0.0.1 only, admin port, default 8772): the dashboard at `/admin`, and write pages — admit/deny admissions, add/re-key/remove members — at `/admin/joins` and `/admin/manage`. Only the transparency pages (`/admin/law`, `/admin/roles`, `/admin/council`, `/admin/channels`) are also on the public port.
- Not Slack-integrated (deferred until pilot empirically defines coexistence requirements)
- Not ACT-anchored (ledger persists to a local `file` backend or a SQLCipher-encrypted `sqlite` backend; ACT anchoring is V2)
- Not the enterprise assurance tier. Hub provides open-tier law-in-the-loop governance. Hardware-rooted, higher-assurance enforcement belongs to Hardbound, the proprietary Metalinxx enterprise tier, and is not part of the open Hub

See `docs/PRD.md` §5 for full out-of-scope rationale.

## Quick start

```bash
# Build
cd web4/hub
cargo build --release

# 5-minute demo
HUB=$PWD/target/release/hub bash examples/first-chapter.sh
```

**Vault / unlock-first reality.** A sealed hub boots **locked** — every endpoint returns 503 except a short public list (the landing page `/`, the well-known discovery document, the law, the chapter summary, the credential-issuer metadata and the unlock path) — and is ignited with `hub unlock` (which presents the passphrase once and never stores it). CLI acts that touch the vault (`gen-lct`, `init`, …) resolve the passphrase from `HUB_PASSPHRASE` or a TTY prompt (an empty value is allowed but must be explicit). See [`docs/QUICKSTART.md`](docs/QUICKSTART.md) and [`docs/TROUBLESHOOTING.md`](docs/TROUBLESHOOTING.md).

Or, with Docker (untested on dev machine; first operator with Docker, please report):

```bash
cd web4/hub
bash examples/first-chapter-docker.sh
```

Read `docs/QUICKSTART.md` for the chapter-organizer onboarding walkthrough.

## Read first

| Doc | Purpose |
|-----|---------|
| [`examples/chapter/README.md`](examples/chapter/README.md) | The chapter kit: what a chapter gets and how to set one up |
| [`docs/QUICKSTART.md`](docs/QUICKSTART.md) | Chapter-organizer onboarding (5-min deploy, 30-min first event) |
| [`docs/DEPLOY-CLOUD.md`](docs/DEPLOY-CLOUD.md) | Managed-host deploy (platform TLS, persistent volume, restart survival) |
| [`docs/PRD.md`](docs/PRD.md) | Formal PRD — problem, solution, scope, requirements, risks |
| [`docs/SPRINTS.md`](docs/SPRINTS.md) | Sprint 0 → 6 plan, exit criteria each |
| [`docs/HUB-LAW.md`](docs/HUB-LAW.md) | Template + guidance for writing hub law |
| [`docs/ROLES.md`](docs/ROLES.md) | The 10 base-mandatory Web4 society roles, how to fill them |
| [`docs/TROUBLESHOOTING.md`](docs/TROUBLESHOOTING.md) | Common errors + recovery |
| [`docs/ENVIRONMENT.md`](docs/ENVIRONMENT.md) | Every environment variable the daemon reads — including the four that switch a safety check **off** |

## Build (Sprint 0 onwards)

```bash
cd web4/hub
cargo build --release
./target/release/hub --version    # → hub 0.1.0-alpha.0 (<short sha> clean, built <time>)
./target/release/hub build-info   # → the same build identity as JSON, with the full commit
./target/release/hub --help       # → list of subcommands
cargo test --release              # → the full suite should pass
```

## CLI surface

Run `hub --help` for the authoritative list. Highlights:

```
# Identity & vault
hub gen-lct <path> [--entity-type T]                 Generate a fresh LCT + keypair
hub seal-identity <path>                             Encrypt a plaintext identity file in place
hub export-public-identity <hub-dir>                 Write the clear tier-0 public-identity.json
hub rotate-passphrase <hub-dir>                      Re-key the vault to an operator-chosen passphrase
hub unlock [--port N]                                Ignite a locked, running hub (stub-console plugin)
hub rotate-operator-token <hub-dir>                  New operator-plane token (needs HUB_OPERATOR_AUTH=token)
hub build-info                                       This binary's build identity, as JSON
hub lct-attest-sign --identity P --hub-id ID --old LCT --new LCT --issued-at T --reason R
                                                    Sign an attest-predecessor statement off the daemon

# Society lifecycle
hub init <name> --sovereign-lct <path> [--storage file|sqlite|dynamodb]
                                                    Bootstrap a chapter society
                                                    (dynamodb also needs --dynamodb-table)
hub status <hub-dir>                                 Chapter summary
hub migrate <hub-dir> --to file|sqlite              Migrate the storage backend
hub serve <hub-dir> [--port N] [--bind addr] [--admin-port N]
                                                    Run the HTTP server (REST + MCP + admin)
hub verify-ledger <hub-dir>                          Verify the chain end-to-end

# Members, roles, events, skills
hub add-member <hub-dir> <lct-id> [--name] [--pubkey-hex HEX]
                                                    Add a member (pin their key in the same act)
hub remove-member <hub-dir> <lct-id> [--reason]     Remove a member
hub assign-role <hub-dir> <role> <member-lct-id>    Assign a role (role LCT is society-managed)
hub set-member-key <hub-dir> <member-lct-id> <pubkey-hex>
                                                    Pin/rotate a member's channel public key
hub record-event <hub-dir> <kind> <title> [--attended-by lct1,lct2,...]
                                                    Record a chapter event
hub declare-skill <hub-dir> <member-lct> <skill>    Declare a skill for a member
hub set-profile <hub-dir> <member-lct> KEY=VALUE... Update member profile fields

# Law
hub init-law [output] [--force]                     Write a starter hub-law template
hub set-law <hub-dir> <yaml> [--diff-summary ...]   Set/amend hub law (ledgers LawAmended)
hub get-law <hub-dir>                                Print the current hub law

# Sovereign Council (V2-9)
hub council add <hub-dir> <member-lct-id> --pubkey HEX [--name]   Admit a co-Sovereign
hub council remove <hub-dir> <member-lct-id> [--kind] [--reason]  Remove a holder
hub council set-threshold <hub-dir> <m>             Set the M-of-N threshold
hub council show <hub-dir>                           Show council state

# Paired channels (V2 PAIRED-CHANNELS) — see docs/PAIRED-CHANNELS.md
hub envelope-sign --identity P --nonce N --payload JSON          Build a SignedEnvelope for REST
hub pair-generate-ephemeral                          Fresh X25519 ephemeral keypair (forward secrecy)
hub pair-encrypt / pair-decrypt ...                  Seal/open a pair-message body

# Query
hub query members <hub-dir>                          List members
hub query skill <hub-dir> <query>                    Find members by skill (substring)
hub query chapter <hub-dir>                          Chapter identity + role fill
```

## HTTP surface (when `hub serve` is running)

### MCP `/tools/*` — convenience subset

A small convenience surface — **not** the full API; the REST `/v1` API below is the
canonical write path. Only the first two are on the public port. The rest expose the
roster or sign as the Sovereign, so they are served on the operator plane only
(127.0.0.1, admin port, behind operator auth).

```
Public port
GET  /tools                       Tool catalog
GET  /tools/query_hub             Hub identity + role-fill + recent events
                                  (/tools/query_chapter is a back-compat alias)

Operator plane only
GET  /tools/list_members          Current member projection
GET  /tools/find_skill?q=...      Skill substring match
POST /tools/add_member            { member_lct_id, name?, member_pubkey_hex? }
POST /tools/assign_role           { role, member_lct_id }  (role_lct_id optional; society-managed)
POST /tools/record_event          { event_kind, title, attended_by?, held_at? }
POST /tools/declare_skill         { member_lct_id, skill }
```

### REST `/v1` API — the full surface

```
GET  /.well-known/web4-hub.json                       Tier-0 discovery (did:web4, pubkey, founder)
GET  /v1/hubs/:id/law                                 Public hub law (readable while locked)
POST /v1/auth/challenge                               Mint an envelope-signing nonce
POST /v1/hubs/:id/events                              Submit a signed, law-gated act
GET  /v1/hubs/:id/state                               Projected state (tier-scoped)
GET  /v1/hubs/:id/members/:uuid/pubkey                Resolve a member's pinned channel pubkey by UUID
POST /v1/hubs/:id/unlock                              Tier-1 passphrase ignition (127.0.0.1)
POST /v1/hubs/:id/unlock/challenge | /unlock/attest   Tier-2 M-of-N protected-tier release; needs an
                                                      ignited hub (503 while locked; 501 w/o verifier)
POST /v1/hubs/:id/members/join                        Member admission request → law gate → queue
POST /v1/hubs/:id/routers                             A machine's hestia registers as router (dual-signed cert, receipt mode)
POST /v1/hubs/:id/member-of                           Router reports "LCT-x member-of LCT-y" (x's consent) — PRD_MEMBER_OF_ROUTING
GET  /v1/hubs/:id/topics | /topics/:tid               Governance discussion, unauthenticated read
GET  /discuss                                         The same discussion, rendered (no build step)
POST /v1/hubs/:id/channel                             Sealed member↔hub channel (see below)
*    /v1/hubs/:id/council/{propose,sign,proposals}    Sovereign Council proposal flow
*    /v1/hubs/:id/pairs/...                            Paired member↔member channels
*    /v1/hubs/:id/{credential,vp/request,vp/response} EUDI / OID4VC (see below)
```

### Chapter product (public port)

The pages and APIs behind [What a chapter gets](#what-a-chapter-gets). People's own
pages are reached by a personal link from their email; there are no passwords.

```
GET  /                                The chapter's front page
GET  /recaps                          What the chapter has done
GET  /about-this-hub                  What this hub is, in plain words (/about-this-hub/technical for detail)
GET|POST /join, /join/confirm/:token  Join the list; confirmed by email
GET|POST /p/:token                    A person's mail preferences, and leaving
GET  /h/:token ...                    A team member's chapter page: their jobs, events,
                                      committees (/k/:id), the whole chapter (/team)
GET  /c/:token ...                    One job: the message or step, and what to do with it
POST /g/:token                        Give that job to someone else
GET  /me                              A member's page in a browser that holds that member's own key
GET  /client                          The browser client page
*    /a/:token ...                    A co-lead's page-maintainer assistant: read and set the front page
*    /app/v1/...                      JSON API for another front end; described at /app/v1/openapi.json
POST /mcp                             Connector for a member's own AI assistant
*    /oauth/...                       Sign-in for apps and assistants, as the member, by email link
```

See [`examples/chapter/CLIENTS.md`](examples/chapter/CLIENTS.md) for the API and sign-in,
and [`examples/chapter/ROLES.md`](examples/chapter/ROLES.md) for who may do what.

### Operator admin web GUI (admin port, default 8772, 127.0.0.1-only)

Read-only dashboard at `/admin` (overview, members, roles, ledger, law, council,
pairs) plus write pages: the admission queue at `/admin/joins` (Admit/Deny live, no
restart) and member management at `/admin/manage` (add / re-key / remove), backed by
the `/admin/api/*` endpoints. All of it is on the operator plane. The law, roles,
council and channels pages are also served on the public port, as deliberate
transparency; the member list and the ledger browser are not.

### Member admission flow

An external entity calls `request_citizenship` (or `POST /v1/hubs/:id/members/join`).
The hub-law gate evaluates it: **Allow** admits immediately, **Deny** rejects (403),
**Escalate** parks the request in the operator admission queue (202), where an operator
Admits or Denies it live from `/admin/joins`.

### Governance discussion

`create_topic` and `add_post` are two envelope actions on the ordinary write path
(`POST /v1/hubs/:id/events`), so a post passes the **same law gate** and lands in
the **same signed hash-chained ledger** as any other consequential act. The
discussion is not a side store bolted on beside the record — it *is* the record.

Reads are unauthenticated: `GET /v1/hubs/:id/topics`, `/topics/:tid`, and
`/discuss` for a rendered page with no build step. A governance record you must be
admitted to read cannot be inspected by the people it governs, and the law that
decides who may *speak* is already public one route over.

Two properties worth knowing before you rely on it:

- **Author is not witness.** Every ledger entry's `actor_lct_id` is the Sovereign,
  because the Sovereign *signs* entries — that is what witnessing is. Who wrote a
  post lives in the event body (`posted_by` = the envelope signer). Collapsing the
  two would make every member's contribution read as the Sovereign's.
- **Locked hubs return 503 here, not an empty forum.** These routes are not in the
  tier-0 allowlist. That is deliberate: fail-closed beats a `200` that reads as
  "nothing was ever said". Ignite the vault (`hub unlock`) and they serve.

Who may open a topic or post is a **law** question — see
[`docs/HUB-LAW.md`](docs/HUB-LAW.md) § Discussion. The starter law names neither
action today, so both currently ride `DEFAULT-ALLOW`.

### Sealed member↔hub channel

`POST /v1/hubs/:id/channel` carries a sealed, authenticated request whose inner tool is
one of: `find_members`, `request_intro` / `list_intros` / `respond_intro`,
`notifications` (drains the per-citizen **durable** sealed mailbox — survives relight),
`send_secret` (content-blind member→member relay of a pre-sealed body), `referenced_act`,
`route_forward` (receipt-only router→router hop carrying an end-destination route packet), and
`constellation_challenge` / `present_constellation` (assurance-tier bindings). The same
`gate → handle → scope` contract as the [plugin seam](#extending-the-hub-plugin-seam)
applies to every channel tool.

### Paired channels, Council & EUDI

- **Paired member↔member channels** — request / confirm / revoke pairs and exchange
  end-to-end-sealed messages (X25519 + ChaCha20-Poly1305, optional forward secrecy),
  **durably persisted** across `file` / `sqlite` / `dynamodb` backends so a conversation
  survives restart. See [`docs/PAIRED-CHANNELS.md`](docs/PAIRED-CHANNELS.md).
- **Sovereign Council** — propose / sign / threshold M-of-N governance over council-gated
  acts. The threshold is enforced: once a council of 2-or-more-of-N is set, a
  single-signer act is refused (409) and must go through propose / sign.
- **EUDI / OID4VC** — the hub issues membership credentials (OID4VCI, SD-JWT-VC) and
  verifies presentations (OID4VP) as a relying party, anchored to its `did:web4` identity.
  See [`docs/V2-V3-ARCHITECTURE.md`](docs/V2-V3-ARCHITECTURE.md).

## License

AGPL-3.0-or-later. See [`LICENSE`](../LICENSE) at the web4 root.

The Web4 root [patent notice](../PATENTS.md) describes AGPL Section 11 rights, including permitted commercial use. See the [legal and patent scope guide](https://github.com/dp-web4/web4/blob/main/docs/LEGAL_AND_PATENT_SCOPE.md) for independent implementation and bridging boundaries; it does not create a new grant. Commercial licensing is available from Metalinxx Inc. for uses needing separate rights — inquire via the [project repository](https://github.com/dp-web4/web4).
