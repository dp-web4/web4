# Web4 Community Hub — Troubleshooting

Common stumbles + recovery. If your issue isn't here, run the failing command with `RUST_LOG=debug` for more detail.

## Build

### `cargo build` fails with "could not find Cargo.toml"

You're in the wrong directory. The hub workspace is at `web4/hub/`, not at `web4/` itself. `cd web4/hub` before building.

### `cargo build` fails with OpenSSL / pkg-config errors

The hub depends on web4-trust-core which links against system OpenSSL. On Debian/Ubuntu:

```bash
sudo apt install pkg-config libssl-dev
```

On macOS:

```bash
brew install openssl pkg-config
```

Then `cargo build --release` again.

---

## Vault & passphrase

The hub follows a **vault doctrine**: private keys are never written in the clear,
and hub state is encrypted at rest. Most of the "why won't this run?" surprises
trace back to `HUB_PASSPHRASE` not being set. See [`QUICKSTART.md`](QUICKSTART.md)
Step 0 for the full model.

### `hub gen-lct` / `hub init` fail: "refusing to write a plaintext private key"

The full message is *"HUB_PASSPHRASE is not set and there is no terminal to prompt
— refusing to write a plaintext private key (vault doctrine)."* You hit this in a
script, CI job, or container where there's no TTY to prompt. Set the passphrase:

```bash
export HUB_PASSPHRASE='your-passphrase'
hub gen-lct ./sovereign.json
```

An empty passphrase is allowed but must be **explicit** — `HUB_PASSPHRASE=`
(empty value) is a deliberate NULL choice (encrypted, but openable by anyone).
Leaving the variable *unset* is what triggers the error. At an interactive shell
the command will instead prompt you rather than erroring.

### "identity at X is an encrypted vault — set HUB_PASSPHRASE to unlock it"

A command tried to load your `sovereign.json` (or another identity file) and found
an encrypted vault (it starts with the `W4VT` magic) but no passphrase to open it.
Set `HUB_PASSPHRASE` (an empty value `HUB_PASSPHRASE=` is accepted if the vault was
sealed with a NULL passphrase):

```bash
export HUB_PASSPHRASE='your-passphrase'
```

### "hub state at X is encrypted but no HUB_PASSPHRASE is set"

Seen from `hub verify-ledger` (and other commands that open the state store) on an
encrypted hub. **This is expected, not corruption** — the SQLCipher state store
needs tier-1 ignition (the passphrase) to open. Set `HUB_PASSPHRASE` and re-run:

```bash
export HUB_PASSPHRASE='your-passphrase'
hub verify-ledger ./your-chapter-name
```

(Note: `hub serve` reads it too. With `HUB_PASSPHRASE` in its environment an
encrypted hub boots **unlocked**; without it, the hub boots a locked shell and waits
for `hub unlock`. Keeping the passphrase out of the serving environment is what makes
a hub boot locked. See "Locked hub" below.)

### Rotating or recovering the passphrase

To change the vault passphrase to a new operator-chosen one:

```bash
# Stop the hub first.
pkill -f 'target/release/hub serve'

# Re-keys the Sovereign identity + the SQLCipher state store + the protected tier.
# Prompts for the current passphrase, then the new one (twice).
hub rotate-passphrase ./your-chapter-name

# Start the hub again — it boots LOCKED. Ignite with the NEW phrase:
hub serve ./your-chapter-name
hub unlock     # in another terminal; enter the new passphrase
```

**There is no passphrase recovery.** The passphrase is never stored anywhere. If
you lose it, the encrypted identity and state store are **unrecoverable** — there
is no backdoor and no reset that preserves the data. Back up the passphrase the
way you'd back up a root key.

---

## Locked hub / `hub unlock`

### `hub serve` came up but *most* requests return 503

Your hub state is encrypted, so on boot/restart the daemon comes up in a
**degraded locked shell**. The error body reads:

> `hub vault is locked — ignite it first (run hub unlock); while locked the hub serves only its tier-0 paths: the landing page (/), the discovery doc, the signed law, the OID4VCI issuer metadata, and unlock`

While locked, only a tiny tier-0 allowlist answers — **six** paths (the message above names five; the chapter profile was added later):

| path | note |
|---|---|
| **`/`** | **the landing page. It answers `200` while locked** — it renders the 🔒 from `is_locked()` and never touches the store |
| `/.well-known/web4-hub.json` | discovery |
| `/v1/hubs/{id}/law` | the public law, from the clear in-memory projection |
| `/v1/hubs/{id}/chapter` | the chapter profile: the landing page's facts as JSON, including `locked: true` |
| `/v1/hubs/{id}/.well-known/openid-credential-issuer` | OID4VCI issuer metadata |
| `/v1/hubs/{id}/unlock` | the unlock slot itself |

Everything else is `503` by design.

**Do not diagnose this with `/`.** A locked hub and an ignited one both answer `200`
there, so the two states are indistinguishable to a status check on the root — which
is how an unattended locked hub gets monitored as healthy. Use a **non-tier-0** public
path such as `/tools`: `503` means locked, `200` means ignited.

Ignite it from the hub host:

```bash
hub unlock      # defaults to port 8770; prompts for the passphrase (or reads HUB_PASSPHRASE)
```

The unlock slot is loopback-only (127.0.0.1) and rate-limited; the passphrase is
used once and never stored.

### `hub unlock` can't identify the hub / no `public-identity.json`

A locked shell needs a clear `public-identity.json` to self-identify on
`/.well-known` and accept the unlock. If you never exported it, run once (with
`HUB_PASSPHRASE` set):

```bash
hub export-public-identity ./your-chapter-name
```

Then restart `hub serve` and try `hub unlock` again.

### Every governed write returns 409 "law integrity mismatch"

```
law integrity mismatch — the served law does not match the last witnessed
LawAmended (possible rollback or store tampering); governed writes are refused
```

The hub is serving, reads work, and **every** write fails. This is HUB-001 doing
its job: the law the hub serves and the last `LawAmended` on its ledger disagree,
so rather than enforce a law it cannot vouch for, it refuses.

**First, the boring cause.** Before hub 0.1.0-alpha, running `hub set-law` against
a **running** hub and then `POST /v1/admin/reload-law` produced this every time.
`set-law` writes both halves — the law into the store, a `LawAmended` onto the
ledger — but the reload re-read only the law, leaving the daemon's in-memory
ledger one entry behind. Fixed: the reload now re-reads both and reports the
verdict.

```bash
# operator plane (loopback, --admin-port, default 8772) -- not the public 8770
curl -X POST http://127.0.0.1:8772/v1/admin/reload-law
# with HUB_OPERATOR_AUTH=token, add: -H "X-Operator-Token: <token>"
# {"reloaded":true,"version":"1.0.0","law_integrity":"ok"}
```

Reload-law answers only on the operator plane. On the public port it is a 404.

**Read `law_integrity`, not `reloaded`.** `reloaded: true` only means the file
parsed. If it says `mismatch`, the hub is still refusing writes.

**If it persists after a reload**, restart the daemon (`hub serve` again, then
`hub unlock`). A restart re-reads the ledger from the store unconditionally.

**If it survives a restart**, stop treating it as an artifact — the served law and
the witnessed head genuinely differ, which is what this check exists to catch.
Compare them:

```bash
hub get-law ./my-chapter | sha256sum          # what is served
hub verify-ledger ./my-chapter                # walk to the last LawAmended
```

Re-witness the law you intend to be in force with `hub set-law`, which appends a
fresh `LawAmended` and makes the two agree again. `HUB_ALLOW_LAW_MISMATCH=1`
overrides the gate; it is a diagnostic, not a fix, and it means acts are being
governed by a law nobody witnessed.

### Operator plane (port 8772) is unreachable

`hub serve` starts a second listener — the **operator plane** — at
`127.0.0.1:8772` (admit/deny/remove/re-key + write GUI at `/admin`). Common
reasons it's not reachable:

- **It's loopback-only by design.** It is *never* bound to the network, even with
  `--bind 0.0.0.0`. To reach it on a remote host, tunnel: `ssh -L 8772:127.0.0.1:8772 user@host`.
- **It was disabled.** `--admin-port 0` turns the operator plane off entirely.
  Pick a port (default 8772) with `--admin-port`. (8771 is taken by the membox
  sidecar, hence the 8772 default.)
- **The hub is still locked.** The operator plane is behind the same lock-gate —
  it also returns 503 until you `hub unlock`.

### tier-2 M-of-N is refused on a **locked** hub (503) — it is not an ignition path

**Tier-2 cannot unlock a locked hub, whether or not the verifier plugin is
installed.** `/unlock/challenge` and `/unlock/attest` are deliberately outside the
locked-shell tier-0 allowlist (`locked_tier0_allows`, pinned by
`the_tier2_unlock_flow_stays_refused_while_locked`), and `unlock_challenge` carries
its own guard on top of it: *"ignite tier-1 first (passphrase / hardware) before a
tier-2 M-of-N unlock"*. So on a locked hub you get the lock-gate **503**, and the
501 below is unreachable.

Tier-2 is a **quorum gate on releasing the protected tier of an already-ignited
hub** — on a grant, `open_protected_tier` decrypts the Sealed item using a sealing
credential the hub has held *since ignition*. The quorum authorizes; it does not
supply key material. Enabling tier-2 (`HUB_TIER2_UNLOCK=quorum`) therefore does **not**
give you hands-off boot: every boot still needs the tier-1 passphrase.

### tier-2 M-of-N unlock returns 501 (on an ignited hub)

`POST .../unlock/challenge` returns *"tier-2 M-of-N unlock is not enabled on this hub
(set HUB_TIER2_UNLOCK=quorum …)"*. **This is expected, not a bug** — tier-2 is off unless
the operator enables it. The quorum is decided by the hub's built-in verifier
(`hub_lib::unlock_quorum`): council members approve or veto with `hub attest-unlock`,
each approval verified against the key the ledger pins for them. Ignite with the tier-1
passphrase path (`hub unlock`) first regardless.

`HUB_UNLOCK_VERIFIER` (the external verifier subprocess) is **retired**. A hub that still
sets it and not `HUB_TIER2_UNLOCK=quorum` logs a warning at start and has tier-2 **off** —
the verifier is not switched silently.

---

## `hub init`

### "Sovereign LCT path / No such file or directory"

You passed `--sovereign-lct path/to/file.json` but the file doesn't exist. Generate one first (with `HUB_PASSPHRASE` set — see "Vault & passphrase" above):

```bash
export HUB_PASSPHRASE='your-passphrase'
hub gen-lct ./sovereign.json
hub init "Chapter Name" --sovereign-lct ./sovereign.json
```

### "Chapter already initialized — no changes made"

This is the idempotency report, not an error. The chapter dir already contains a `society.json`. Either:

- You're rerunning `hub init` and seeing the friendly no-op message — that's the intended behavior, exit code 0
- Or you want a different chapter in a new dir — pass `--hub-dir ./new-chapter-dir`

The hub refuses to overwrite an existing chapter to prevent accidental data loss. If you genuinely want to reset, delete the chapter directory manually and re-init.

---

## `hub serve`

### "Address already in use (os error 98)"

Port 8770 (or your configured port) is already bound. Either:

- A leftover `hub serve` from a previous run is still alive. Find + kill it:

  ```bash
  ss -ltnp | grep 8770
  pkill -f 'target/release/hub serve'
  ```

- Something else is using the port. Use a different port:

  ```bash
  hub serve <chapter-dir> --port 18770
  ```

### MCP requests work but state changes don't persist

You may have been hitting a different `hub serve` instance than you intended (e.g. one from a prior dir). Check `ss -ltnp | grep 8770` to confirm only one daemon is bound. The smoke scripts in `examples/` use randomized high ports to avoid this class of issue.

### MCP request returns "Failed to deserialize the JSON body"

The request payload doesn't match the expected schema. Check the `Content-Type: application/json` header is set, and that the JSON matches the field names the endpoint expects. Endpoint shapes are in [`README.md`](../README.md) under "MCP `/tools/*` — convenience subset" — or call `GET /tools` for the live catalog.

---

## `hub verify-ledger`

### "entry N entry_hash mismatch"

The ledger file was tampered with after the entry was originally written. The chain's tamper-evidence is doing its job. Investigate:

- Did someone hand-edit `<chapter-dir>/ledger.jsonl`? (Should never happen in normal use — all acts go through CLI / MCP.)
- Was the file corrupted by a crash mid-write? Unlikely with the `OpenOptions::append` pattern but possible on power loss.

Recovery: restore from a backup of `ledger.jsonl`. If no backup, the entries from the bad index forward are unrecoverable (the chain is broken). Future versions may add periodic ACT mainnet anchoring (V2) which would let you re-anchor a clean prefix.

### "entry N signature verification failed"

Same root cause class as hash mismatch — content was edited (signature now mismatches the underlying bytes), or the actor LCT changed. Same recovery path.

### "entry N actor LCT not found by lookup"

The verifier needs to look up the actor LCT to validate signatures. The resolver
is seeded from the ledger itself, so it now knows more than just the founding
Sovereign:

- the **founding Sovereign** (from `config.toml`'s `sovereign.lct_path`),
- every **Sovereign-Council holder** (their pubkey is pinned into the ledger when
  you run `hub council add`), and
- every **admitted member** whose pubkey was pinned at admission — both those
  added via `hub add-member`/`hub set-member-key` with a pinned key and those who
  self-joined via `POST /v1/hubs/<id>/members/join`.

So this error now means a ledger entry's actor genuinely isn't in any of those
sets — e.g. a member who signed an action but whose pubkey was never pinned. Fix
the gap by pinning that member's channel key (`hub set-member-key <dir> <lct-id>
<pubkey-hex>`) so future verification can resolve them; entries signed before a key
was pinned can't be retroactively resolved.

### A member was minted with no key and can't open a sealed channel

The members page shows `no (operator re-key needed)` for them, and their channel
requests fail. **A keyless member cannot fix itself.** Both self-service paths —
`POST /v1/hubs/<id>/members/join` and the `request_citizenship` channel action —
short-circuit on `already_member` before pinning anything, so re-joining under
the *same* LCT changes nothing no matter how many times it is tried.

Two exits, in cost order:

1. **Operator re-key** — `hub set-member-key <dir> <lct-id> <pubkey-hex>` (writes
   the store; the running daemon's resolver stays stale until restart), or the
   no-restart operator-plane equivalent on `127.0.0.1:8772`. Costs an operator
   with the vault passphrase on an encrypted chapter.
2. **Re-join under a fresh LCT** — the applicant mints a new LCT and joins with
   its pubkey in the envelope, where admission pins it. No operator needed. The
   old row stays as a stub; remove it if it matters.

**Prevention: key at mint.** Every minting path takes the pubkey now, and the
one that skips it says so on stdout and in the log:

```bash
hub add-member <dir> <lct-id> --name Alice --pubkey-hex <64-hex>
# POST /tools/add_member  { member_lct_id, name?, member_pubkey_hex? }
# envelope action         { "action": "add_member", ..., "member_pubkey_hex": "…" }
```

Key-at-join works; key-after-membership does not. A member keyed at mint through
either **running-daemon** path — the Sovereign envelope action or
`POST /tools/add_member` — is also inserted into the *live* resolver, so it can
sign without waiting for a `serve` restart.

`hub add-member` is the exception: it is a one-shot process with no resolver of
its own, so the key is picked up by whichever `serve` reads that store next. If a
daemon is **already** serving the same chapter, it will not see the new member
until it is restarted — that is a property of writing the store out from under a
live process and applies to the whole entry, key or no key, not something
key-at-mint introduces. Prefer one of the two daemon paths above on a live hub.

### Sovereign LCT path resolution errors after moving the chapter dir

`hub init` stores an **absolute** Sovereign LCT path in `config.toml`. If you move `sovereign.json` after init, edit `config.toml`'s `[sovereign].lct_path` to the new absolute path. Then `hub verify-ledger` will find it.

---

## CLI

### "unknown role 'xyz'"

`hub assign-role` expects one of: `sovereign`, `law_oracle`, `policy_entity`, `treasurer`, `administrator`, `archivist`, `citizen`, `maintainer`, `membership`, `witness`, `auditor`. The matcher is case-insensitive and accepts hyphens (`law-oracle` ≡ `law_oracle`). Custom roles aren't exposed via this CLI in MVP.

### `--attended-by` parsing error in `hub record-event`

Multiple UUIDs are comma-separated, no spaces:

```bash
hub record-event ./chapter demo_night "Title" --attended-by "uuid1,uuid2,uuid3"
```

---

## Docker

### `docker compose build` fails to find sibling crates

Build context must be the **web4 repo root**, not `web4/hub/`. The `docker-compose.yml` ships with `context: ..` (one level up from hub/) for this reason. If you've copied just the hub/ directory somewhere else, the build needs web4-core, web4-trust-core **and web4-policy** present as siblings — all three are path dependencies in `hub/Cargo.toml`, and a missing one fails the build with an unhelpful cargo path-resolution error rather than a named missing crate.

### Container starts but port 8770 isn't reachable

Inside the container, `hub serve --bind 127.0.0.1` would only be reachable inside the container. The compose file uses `--bind 0.0.0.0` so the port maps to the host. If you've overridden the command, ensure `--bind 0.0.0.0` is still there.

### Chapter state lost on container restart

Check `docker-compose.yml`'s volume mount: it should map `./chapter-data` to `/chapter` (or whatever your config points at). If the chapter dir isn't a mounted volume, state lives inside the container's writable layer and dies with the container.

---

## Reset to clean slate

If something is wedged beyond troubleshooting and you want to start over:

```bash
# Stop any running daemons
pkill -f 'target/release/hub serve'

# Remove chapter dir (this destroys all chapter state — irreversible).
# This also removes the encrypted state store, the clear public-identity.json,
# and the protected.hvlt tier that live inside it. For a partial reset that
# keeps the dir, at minimum remove these two:
#   rm -f ./your-chapter-name/public-identity.json ./your-chapter-name/protected.hvlt
rm -rf ./your-chapter-name/

# Remove or regenerate the Sovereign LCT (this orphans any prior chapters
# signed by it — only do this if you're fully resetting)
rm ./sovereign.json

# HUB_PASSPHRASE must be set — gen-lct and init both need it (vault doctrine).
export HUB_PASSPHRASE='your-passphrase'
hub gen-lct ./sovereign.json

# Re-init (still needs HUB_PASSPHRASE)
hub init "Your Chapter Name" --sovereign-lct ./sovereign.json
```

If you want to keep your chapter dir but start with a fresh ledger, that's not directly supported — the ledger IS the chapter's history; clearing it discards the chapter's identity for verification purposes. Better to start a fresh chapter than to clear a ledger.
