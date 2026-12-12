// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Metalinxx Inc.

//! HubSession — the operator-facing API for a chapter.
//!
//! Opens a chapter (config + Sovereign identity + ledger) and exposes ops:
//! add_member, remove_member, assign_role, record_event, declare_skill,
//! list_members, find_skill, query_chapter. Used by both the admin CLI
//! and the MCP server handlers — single code path for the actual work.
//!
//! Sprint 4 abstraction: keeps CLI and MCP from drifting apart.

use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use std::path::{Path, PathBuf};
use uuid::Uuid;
use web4_core::crypto::KeyPair;
use web4_core::role::SocietyRole;
use web4_core::society::Society;

use crate::hub::{HubConfig, HubPaths};
use crate::events::HubEvent;
use crate::identity::IdentityFile;
use crate::init::load_society;
use crate::ledger::{HubLedger, LedgerEntry};
use crate::state::{HubState, Member};
use crate::store::open_hub_store_async;

/// One open chapter, ready for ops. Drop to close.
pub struct HubSession {
    pub paths: HubPaths,
    pub config: HubConfig,
    pub sovereign_lct_id: Uuid,
    pub sovereign_keypair: KeyPair,
    pub ledger: HubLedger,
}

impl HubSession {
    pub async fn open(hub_dir: impl AsRef<Path>) -> Result<Self> {
        let hub_dir = hub_dir.as_ref();
        let paths = HubPaths::new(hub_dir.to_path_buf());
        let config = HubConfig::load(paths.config())
            .with_context(|| format!("loading config at {}", paths.config().display()))?;

        // HubSession is the operator-facing CLI surface (add-member CLI,
        // record-event CLI, etc.). It needs the Sovereign keypair in-process
        // to sign ledger entries from the CLI. That's a Local-mode-only
        // capability. Hestia-mode chapters must drive acts through the
        // REST API (`POST /v1/hubs/{id}/events`) where the signer
        // abstraction handles the Hestia callback roundtrip.
        let lct_path = match config.sovereign.mode()? {
            crate::hub::SovereignMode::Local { lct_path } => lct_path,
            crate::hub::SovereignMode::Hestia { .. } => {
                anyhow::bail!(
                    "this chapter is Hestia-mode; CLI acts \
                     are not supported. Use the REST API at \
                     POST /v1/hubs/{{hub_id}}/events with a SignedEnvelope \
                     instead. For read-only queries, use the equivalent GET endpoints."
                );
            }
        };
        let sovereign = IdentityFile::load_auto(&lct_path)
            .with_context(|| format!(
                "loading Sovereign identity from {}", lct_path.display()
            ))?;
        let keypair = sovereign.keypair()?;
        let store = open_hub_store_async(hub_dir).await
            .context("opening hub store for session")?;
        let ledger = HubLedger::open(store).await
            .context("opening ledger via hub store")?;
        Ok(Self {
            paths,
            config,
            sovereign_lct_id: sovereign.lct.id,
            sovereign_keypair: keypair,
            ledger,
        })
    }

    pub fn hub_dir(&self) -> &Path { &self.paths.root }

    // ---------- acts ----------

    /// Add a member to the chapter, pinning `pubkey_hex` in the same act when
    /// one is supplied — **key-at-mint**.
    ///
    /// Passing `None` is still legal (chapters bootstrapped before V2-12, and
    /// operator flows that genuinely have no key yet) but it is a one-way door
    /// *for the member*: a keyless row cannot open a sealed channel and cannot
    /// self-repair, because both self-service paths (`/members/join` and
    /// `request_citizenship`) short-circuit on `already_member` before pinning
    /// anything. Clearing it costs an operator re-key (`hub set-member-key`, or
    /// the no-restart REST equivalent) or a re-join under a fresh LCT. So the
    /// keyless branch warns rather than minting the trap silently.
    pub async fn add_member(
        &mut self,
        member_lct_id: Uuid,
        name: Option<String>,
        pubkey_hex: Option<String>,
    ) -> Result<&LedgerEntry> {
        // The built `Lct` is only useful to a caller with a live resolver in
        // hand; the CLI has none (it exits before anything verifies), so the
        // value is deliberately discarded here and the call is kept purely for
        // its validate-and-warn effect.
        let _ = crate::hub::validate_member_pubkey_hex(member_lct_id, pubkey_hex.as_deref())?;
        // Anchor cap — the same gate the three daemon admission paths run, so the
        // operator CLI cannot mint the one member class law never priced. The CLI
        // holds no law snapshot, but it does not need one threaded in: the law
        // text is persisted in the store beside the ledger, so it is *loaded*
        // here, one read, immediately before the act it governs.
        //
        // A stored law that does not parse fails the admission rather than being
        // read as "no law". Those are different states and collapsing them is the
        // #659 defect: the no-law case admits uncapped, so silently taking that
        // branch on unparseable bytes would let a corrupt law do what no valid
        // law can say.
        let anchor = {
            let law = match self.get_law().await? {
                Some(yaml) => Some(crate::law::Law::parse_and_validate(&yaml).context(
                    "parsing the stored hub law to price this admission's anchor \
                     (a law that does not parse is not the no-law case — inspect it \
                     with `hub get-law`)"
                )?),
                None => None,
            };
            crate::law::resolve_anchor_verdict(law.as_ref(), None, None)
        };
        if !anchor.may_admit() {
            anyhow::bail!(
                "{}",
                anchor.reason().unwrap_or_else(|| "anchor ceiling refused by hub law".to_string())
            );
        }
        let event = HubEvent::MemberAdded {
            member_lct_id,
            added_by: self.sovereign_lct_id,
            member_name: name,
            member_pubkey_hex: pubkey_hex,
            anchor_level: anchor.level(),
            trust_ceiling: anchor.ceiling(),
        };
        self.append(event).await
    }

    pub async fn remove_member(&mut self, member_lct_id: Uuid, reason: Option<String>) -> Result<&LedgerEntry> {
        // PRD_MEMBER_OF_ROUTING rev 7: a router never disappears without `RouterRetired`. The
        // offline path witnesses it too, before the removal, like the daemon paths.
        let held: Vec<String> = crate::state::HubState::project(&self.ledger).routers.iter()
            .filter(|(_, r)| r.member.as_uuid() == member_lct_id)
            .map(|(lct, _)| lct.to_string()).collect();
        for router_lct in held {
            eprintln!("warning: retiring router {router_lct} held by the removed member; its member-of children now have no router");
            self.append(HubEvent::RouterRetired { router_lct }).await?;
        }
        let event = HubEvent::MemberRemoved {
            member_lct_id,
            removed_by: self.sovereign_lct_id,
            reason,
        };
        self.append(event).await
    }

    /// Assign `role` to `member_lct_id`. Updates the persisted society
    /// role-fill (web4-core enforces Sovereign/Administrator authority and
    /// owns the role LCT — created on first fill, reused on rotation) AND
    /// witnesses the act in the ledger. The role LCT id is society-managed,
    /// not caller-supplied: previously the act was only appended to the
    /// ledger and never folded into the society, so assigned roles never
    /// showed as filled in query_chapter / MCP / the admin dashboard.
    /// **Conjunction tool** (lct-mcp-as-smart-contract proposal §6.3): mutates
    /// separately-persisted state (`society` file) AND appends a ledger event.
    /// Both side effects must be observable after the call. Tested by
    /// `assign_role_fills_role_in_society`. PR #292 fixed the inverse bug
    /// (event-only, state forgotten).
    pub async fn assign_role(&mut self, role: SocietyRole, member_lct_id: Uuid) -> Result<&LedgerEntry> {
        let mut store = open_hub_store_async(&self.paths.root).await
            .context("opening hub store to update role-fill")?;
        let mut society = store.read_society().await
            .context("reading society state")?
            .ok_or_else(|| anyhow::anyhow!("society state missing for hub"))?;
        // W/O preflight: web4-core enforces Sovereign/Administrator authority
        // in-memory here, BEFORE any persisted side effect. A rejected assignment
        // returns now, leaving the persisted society file bit-identical.
        let role_lct_id = society
            .assign_role(role.clone(), member_lct_id, self.sovereign_lct_id)
            .map_err(|e| anyhow::anyhow!("role assignment rejected: {e}"))?;

        // A (RWOA accountability ratchet): append the authorizing witnessed record
        // FIRST, then persist the derived society projection. Record-before-
        // projection means there is no reachable path where the role-fill persists
        // without its ledger record — if the append fails we return before
        // write_society, leaving society bit-identical. (Previously persisted-then-
        // appended: a failed append left an act with no authorizing record — the
        // O/A gap the ratchet flags. A write_society failure after the record is
        // the safe direction: the ledger is authoritative and the projection
        // re-materializes from it.)
        //
        // Do NOT generalize this order to every conjunction tool. It is correct
        // here *because* the society is a projection the ledger can rebuild.
        // `set_law` is the counter-example a few lines below: the ledger holds
        // only the law's sha256, never its text, so appending first and failing
        // to write would witness an amendment whose content no longer exists
        // anywhere. It orders sign → write → append instead. The discriminator
        // is re-derivability from the ledger, not the tools' shared shape.
        let event = HubEvent::RoleAssigned {
            role,
            role_lct_id,
            assigned_to: member_lct_id,
            assigned_by: self.sovereign_lct_id,
        };
        let entry = self.append(event).await?;
        store.write_society(&society).await
            .context("persisting role-fill projection after its ledger record")?;
        Ok(entry)
    }

    pub async fn record_event(
        &mut self,
        event_kind: String,
        title: String,
        attended_by: Vec<Uuid>,
        held_at: Option<DateTime<Utc>>,
    ) -> Result<&LedgerEntry> {
        let event = HubEvent::EventRecorded {
            event_kind,
            title,
            attended_by,
            recorded_by: self.sovereign_lct_id,
            held_at: held_at.unwrap_or_else(Utc::now),
        };
        self.append(event).await
    }

    /// **Conjunction tool** (lct-mcp-as-smart-contract proposal §6.3): mutates
    /// separately-persisted state (law text in the store) AND appends a ledger
    /// event. Both side effects must be observable after the call. Tested by
    /// `set_law_writes_both_ledger_and_law_store`. The proposal makes this
    /// conjunction a spec-level rule for state-mutating tools — neither half
    /// of the pair is "the contract" alone.
    ///
    /// ## The conjunction has an order, and a half-applied one is not benign
    ///
    /// "Both side effects must be observable after the call" leaves open what
    /// happens when the second one fails. Here it is not a lost amendment: a
    /// store holding a law that no `LawAmended` witnesses is the divergence the
    /// daemon's H-009/HUB-001 gate refuses **every governed write** on, hub-wide
    /// (`law_integrity_write_gate`) — and `hub set-law` is the operator's only
    /// documented way out of it, so a half-applied recovery deepens the very
    /// state it was run to clear.
    ///
    /// So the signature is taken *before* the store is touched (RWOA O: a denied
    /// act leaves state bit-identical), and a failure of the append that follows
    /// restores the prior law text. This actor signs with a local keypair, so the
    /// signing step is not the realistic failure here the way it is on the daemon
    /// path — the ordering is the same because the property is the same one, not
    /// because the risk is. Restoring is compensation, not atomicity: if it also
    /// fails the caller is told both errors rather than one.
    ///
    /// ## Why this is not `assign_role`'s order
    ///
    /// [`Self::assign_role`], the other conjunction tool, appends the witnessed
    /// record *before* it persists — and that is right there, because the society
    /// is a projection the ledger can rebuild, so a write that fails after the
    /// append re-materializes. The ledger holds only this law's **sha256**, never
    /// its text. Appending first and failing to write would witness an amendment
    /// whose content exists nowhere, and no replay could recover it. Same
    /// principle, opposite order; the discriminator is re-derivability from the
    /// ledger, not the two tools' shared shape.
    pub async fn set_law(
        &mut self,
        yaml: &str,
        version: String,
        diff_summary: Option<String>,
    ) -> Result<&LedgerEntry> {
        let event = HubEvent::LawAmended {
            new_law_sha256: crate::law::Law::sha256_hex_of(yaml),
            amended_by: self.sovereign_lct_id,
            version,
            diff_summary,
        };
        let unsigned = self.ledger.build_entry(self.sovereign_lct_id, event, Utc::now())?;
        let sig = self.sovereign_keypair.sign(&unsigned.signing_bytes);
        let signature = web4_core::crypto::SignatureBytes::from_bytes(sig.bytes);

        let prev = self.ledger.store().read_law().await.ok().flatten();
        self.ledger.store_mut()
            .write_law(yaml).await
            .context("writing law to hub store")?;
        match self.ledger.append_signed(unsigned, signature).await {
            Ok(_) => Ok(self.ledger.entries().last().expect("just appended")),
            Err(append_err) => {
                let restore = match &prev {
                    Some(prev_yaml) => self.ledger.store_mut().write_law(prev_yaml).await,
                    // No prior law → nothing to restore, and nothing to diverge
                    // from either (no witnessed LawAmended ⇒ verdict is
                    // "unverifiable", which does not gate writes).
                    None => Ok(()),
                };
                Err(match restore {
                    Ok(()) => append_err.context("witnessing LawAmended (prior law restored)"),
                    Err(restore_err) => append_err.context(format!(
                        "witnessing LawAmended, AND the prior law could not be restored ({restore_err}) \
                         — the served law now diverges from the witnessed head; governed writes will \
                         be refused until re-witnessed"
                    )),
                })
            }
        }
    }

    /// Delete the hub's held passphrase and witness why (PRD_HELD_IGNITION §3.4). The delete
    /// comes first: a law that says "don't hold" must not leave a copy for the next boot, even if
    /// the record then fails (the next reconcile owes it, as `absent`). The release is witnessed
    /// only while the ledger says held, so it is never witnessed twice. `None`: nothing to record.
    pub async fn release_held_ignition(&mut self, reason: crate::events::IgnitionRelease) -> Result<Option<&LedgerEntry>> {
        let path = crate::ignition::ignition_path(&self.paths.root);
        match std::fs::remove_file(&path) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(anyhow::Error::from(e).context(format!("deleting {}", path.display()))),
        }
        self.witness_ignition_release(reason).await
    }

    /// The ledger says held but nothing is on disk: witness `absent`, once. `None` otherwise.
    pub async fn reconcile_absent_ignition(&mut self) -> Result<Option<&LedgerEntry>> {
        if crate::ignition::ignition_path(&self.paths.root).exists() {
            return Ok(None);
        }
        self.witness_ignition_release(crate::events::IgnitionRelease::Absent).await
    }

    async fn witness_ignition_release(&mut self, reason: crate::events::IgnitionRelease) -> Result<Option<&LedgerEntry>> {
        if !crate::ignition::ledger_holds(self.ledger.entries().iter().map(|e| &e.event)) {
            return Ok(None);
        }
        let unsigned = self.ledger.build_entry(self.sovereign_lct_id, HubEvent::IgnitionReleased { reason }, Utc::now())?;
        let sig = self.sovereign_keypair.sign(&unsigned.signing_bytes);
        self.ledger.append_signed(unsigned, web4_core::crypto::SignatureBytes::from_bytes(sig.bytes)).await?;
        Ok(self.ledger.entries().last())
    }

    pub async fn get_law(&self) -> Result<Option<String>> {
        self.ledger.store().read_law().await
    }

    pub async fn declare_skill(&mut self, member_lct_id: Uuid, skill: String) -> Result<&LedgerEntry> {
        let event = HubEvent::MemberSkillDeclared {
            member_lct_id,
            skill,
            declared_by: self.sovereign_lct_id,
        };
        self.append(event).await
    }

    /// Pin (or rotate) an existing member's channel public key — the member
    /// key-enrollment step for members admitted without `member_pubkey_hex`
    /// (CLI-bootstrap path). Without a pinned key a member cannot open the
    /// sealed channel. Validates the hex is a real 32-byte Ed25519 key and
    /// that the member exists before witnessing the pin.
    pub async fn set_member_key(&mut self, member_lct_id: Uuid, pubkey_hex: String) -> Result<&LedgerEntry> {
        // Validate the key parses (reconstructing an Lct exercises the same
        // path the daemon's resolver uses at startup).
        crate::hub::hestia_sovereign_lct(member_lct_id, &pubkey_hex)
            .map_err(|e| anyhow::anyhow!("invalid pubkey hex: {e}"))?;
        let state = HubState::project(&self.ledger);
        if !state.members.contains_key(&member_lct_id) {
            anyhow::bail!("LCT {member_lct_id} is not a member of this hub — add the member first");
        }
        let event = HubEvent::MemberKeyPinned {
            member_lct_id,
            member_pubkey_hex: pubkey_hex,
            pinned_by: self.sovereign_lct_id,
        };
        self.append(event).await
    }

    /// Update a member's free-text profile fields (skills, interests, +
    /// expandable keys) — the inputs to semantic member discovery. Fields
    /// merge into the existing profile; an empty value clears that field.
    /// `visibilities` sets the disclosure tier per field; omitted fields keep
    /// their previous tier or default to `members`.
    pub async fn update_profile(
        &mut self,
        member_lct_id: Uuid,
        fields: std::collections::BTreeMap<String, String>,
        visibilities: std::collections::BTreeMap<String, crate::events::ProfileVisibility>,
    ) -> Result<&LedgerEntry> {
        let event = HubEvent::MemberProfileUpdated {
            member_lct_id,
            fields,
            visibilities,
            updated_by: self.sovereign_lct_id,
        };
        self.append(event).await
    }

    pub async fn add_council_member(
        &mut self,
        member_lct_id: Uuid,
        pubkey_hex: String,
        name: Option<String>,
    ) -> Result<&LedgerEntry> {
        let event = HubEvent::CouncilMemberAdded {
            member_lct_id,
            member_pubkey_hex: pubkey_hex,
            added_by: self.sovereign_lct_id,
            member_name: name,
        };
        self.append_council_change(event).await
    }

    pub async fn remove_council_member(
        &mut self,
        member_lct_id: Uuid,
        kind: web4_core::role::RoleEventKind,
        reason: Option<String>,
    ) -> Result<&LedgerEntry> {
        let event = HubEvent::CouncilMemberRemoved {
            member_lct_id,
            removed_by: self.sovereign_lct_id,
            removal_kind: kind,
            reason,
        };
        self.append_council_change(event).await
    }

    pub async fn set_council_threshold(&mut self, new_m: u32) -> Result<&LedgerEntry> {
        // The operator route has always refused 0; the CLI did not, and a zero written here is
        // a "no signatures required" council on the chain forever. Refused at the boundary;
        // replay still normalises any historical zero (see `normalize_required_m`).
        if new_m == 0 {
            anyhow::bail!("threshold m must be at least 1: a council that requires no signatures is not a council");
        }
        let event = HubEvent::CouncilThresholdChanged {
            new_m,
            initiated_by: self.sovereign_lct_id,
        };
        self.append_council_change(event).await
    }

    /// PAIRED-CHANNELS Sprint B: operator-facing helper for creating a
    /// pair request from the CLI. Hestia-mode hubs / REST flows will
    /// construct PairingRequested events directly from signed envelopes;
    /// this is the CLI-convenience shortcut where the Sovereign is the
    /// initiator. Returns the freshly-minted pair_id.
    pub async fn request_pair(
        &mut self,
        counterparty_lct_id: Uuid,
        purpose: String,
        expires_at: Option<DateTime<Utc>>,
    ) -> Result<(Uuid, &LedgerEntry)> {
        let pair_id = Uuid::new_v4();
        let event = HubEvent::PairingRequested {
            pair_id,
            initiator_lct_id: self.sovereign_lct_id,
            counterparty_lct_id,
            purpose,
            proposed_at: Utc::now(),
            expires_at,
        initiator_ephemeral_pub_hex: None,
        };
        let entry = self.append(event).await?;
        Ok((pair_id, entry))
    }

    /// PAIRED-CHANNELS Sprint B: confirm a pair. In CLI mode the
    /// Sovereign confirms (typically used for testing or when the
    /// counterparty is local). Real counterparty-signed confirmations
    /// come through the REST flow with the counterparty's envelope.
    pub async fn confirm_pair(&mut self, pair_id: Uuid) -> Result<&LedgerEntry> {
        let event = HubEvent::PairingConfirmed {
            pair_id,
            confirmed_by: self.sovereign_lct_id,
        counterparty_ephemeral_pub_hex: None,
        };
        self.append(event).await
    }

    /// PAIRED-CHANNELS Sprint B: revoke a pair.
    pub async fn revoke_pair(
        &mut self,
        pair_id: Uuid,
        revocation_kind: crate::events::PairRevocationKind,
        reason: Option<String>,
    ) -> Result<&LedgerEntry> {
        let event = HubEvent::PairingRevoked {
            pair_id,
            revoked_by: self.sovereign_lct_id,
            revocation_kind,
            reason,
        };
        self.append(event).await
    }

    // ---------- queries ----------

    pub fn state(&self) -> HubState {
        HubState::project(&self.ledger)
    }

    pub fn list_members(&self) -> Vec<Member> {
        self.state().members.into_values().collect()
    }

    pub fn find_skill(&self, query: &str) -> Vec<Member> {
        self.state().find_skill(query).into_iter().cloned().collect()
    }

    pub async fn society(&self) -> Result<Society> {
        load_society(self.hub_dir()).await
    }

    pub async fn unfilled_base_roles(&self) -> Result<Vec<SocietyRole>> {
        let society = self.society().await?;
        let mut unfilled = Vec::new();
        for role in SocietyRole::base_mandatory() {
            let key = match serde_json::to_value(&role).ok().and_then(|v| v.as_str().map(|s| s.to_string())) {
                Some(k) => k,
                None => continue,
            };
            if !society.roles.contains_key(&key) {
                unfilled.push(role);
            }
        }
        Ok(unfilled)
    }

    // ---------- internal ----------

    async fn append(&mut self, event: HubEvent) -> Result<&LedgerEntry> {
        self.ledger.append(self.sovereign_lct_id, &self.sovereign_keypair, event).await
    }

    /// A legacy council change from the offline CLI, followed by its role-side counterparts
    /// once the council is mirrored (PRD Sprint 3b) — the same pairing every daemon emitter
    /// performs, so a council managed from the command line does not drift from its role tree.
    ///
    /// No law gate runs here, for the counterparts or the legacy act: this is the Local-mode
    /// operator session holding the Sovereign key in-process, which has never consulted hub
    /// law. That is a property of this surface, recorded rather than changed here.
    ///
    /// Returns the LEGACY entry, which is what the CLI reports.
    async fn append_council_change(&mut self, legacy: HubEvent) -> Result<&LedgerEntry> {
        let parts = crate::council_mirror::counterparts(&self.state(), &legacy);
        let index = self.append(legacy).await?.index;
        for part in parts {
            self.append(part).await?;
        }
        self.ledger
            .entries()
            .iter()
            .find(|e| e.index == index)
            .ok_or_else(|| anyhow::anyhow!("legacy council entry {index} vanished after its counterparts"))
    }
}

/// Status snapshot for CLI / API consumption.
#[derive(Debug)]
pub struct HubStatus {
    pub hub_dir: PathBuf,
    pub hub_name: String,
    pub member_count: usize,
    pub ledger_entries: u64,
    pub head_hash: String,
    pub mcp_port: u16,
}

impl HubSession {
    pub fn status(&self) -> HubStatus {
        let state = self.state();
        let member_count = state.member_count();
        HubStatus {
            hub_dir: self.hub_dir().to_path_buf(),
            hub_name: state.hub_name,
            member_count,
            ledger_entries: self.ledger.len() as u64,
            head_hash: self.ledger.head_hash().to_string(),
            mcp_port: self.config.daemon.mcp_port,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::init::{init_hub, InitArgs};
    use tempfile::tempdir;
    use web4_core::lct::EntityType;

    async fn fresh_hub() -> (tempfile::TempDir, PathBuf) {
        let tmp = tempdir().unwrap();
        let sovereign_path = tmp.path().join("sovereign.json");
        IdentityFile::generate(EntityType::Human).save(&sovereign_path).unwrap();
        let hub_dir = tmp.path().join("test-chapter");
        init_hub(InitArgs {
            hub_name: "Test Chapter".into(),
            hub_dir: hub_dir.clone(),
            sovereign_lct_path: sovereign_path,
            storage: None,
            dynamodb: None,
        }).await.unwrap();
        (tmp, hub_dir)
    }

    #[tokio::test]
    async fn open_and_status_after_init() {
        let (_tmp, dir) = fresh_hub().await;
        let session = HubSession::open(&dir).await.unwrap();
        let st = session.status();
        assert_eq!(st.hub_name, "Test Chapter");
        assert_eq!(st.ledger_entries, 1); // Genesis
        assert_eq!(st.member_count, 1);   // Sovereign
    }

    #[tokio::test]
    async fn end_to_end_session_ops() {
        let (_tmp, dir) = fresh_hub().await;
        let mut session = HubSession::open(&dir).await.unwrap();

        let alice = Uuid::new_v4();
        let bob = Uuid::new_v4();

        session.add_member(alice, Some("Alice".into()), None).await.unwrap();
        session.add_member(bob, Some("Bob".into()), None).await.unwrap();
        session.declare_skill(alice, "Medical Imaging RAG".into()).await.unwrap();
        session.declare_skill(bob, "Distributed Systems".into()).await.unwrap();

        let st = session.status();
        assert_eq!(st.member_count, 3); // Sovereign + Alice + Bob
        assert_eq!(st.ledger_entries, 5); // Genesis + 4 ops

        let matches = session.find_skill("imaging");
        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0].lct_id, alice);

        // Remove Alice; her skill should drop from the index
        session.remove_member(alice, Some("test removal".into())).await.unwrap();
        let matches = session.find_skill("imaging");
        assert!(matches.is_empty(), "skill index should drop with member");

        let st = session.status();
        assert_eq!(st.member_count, 2); // Sovereign + Bob
    }

    // --- Conjunction-invariant tests (lct-mcp-as-smart-contract proposal §6.3) ---
    //
    // Some state-mutating tools touch BOTH the ledger AND separately-persisted
    // state. For those — flagged as "Conjunction tools" in their rustdoc — the
    // standard requires that both side effects happen as a unit: a ledger event
    // alone is not the contract; a state mutation without the corresponding
    // event is invisible to auditors. PR #292 (be3f8e6) fixed exactly this
    // class of bug on `assign_role`. These tests are the regression net.
    //
    // Current Conjunction tools: `assign_role`, `set_law`. When a new tool
    // joins the category (mutates separately-persisted state alongside its
    // ledger append), add the `Conjunction tool` rustdoc marker AND a parallel
    // `<tool>_writes_both_ledger_and_<state>` test here.

    #[tokio::test]
    async fn assign_role_fills_role_in_society() {
        // Regression: assign_role used to only append a RoleAssigned ledger
        // event without updating the persisted society, so the role never
        // showed as filled in query_chapter / MCP / admin. It must now fold
        // into the society role-fill.
        let (_tmp, dir) = fresh_hub().await;
        let alice = Uuid::new_v4();
        {
            let mut session = HubSession::open(&dir).await.unwrap();
            session.add_member(alice, Some("Alice".into()), None).await.unwrap();
            session.assign_role(SocietyRole::Administrator, alice).await.unwrap();
        }
        // Re-read society from the store (what query_chapter / admin read).
        let society = load_society(&dir).await.unwrap();
        let admin = society
            .get_role(&SocietyRole::Administrator)
            .expect("Administrator role should be filled after assign_role");
        assert_eq!(
            admin.filling_entity_lct_id, alice,
            "Administrator should be filled by the assigned member"
        );
    }

    /// The 7 -> 8 base-mandatory cutover (`society-roles.md` §2.8), at the hub
    /// consumer. Genesis fills Sovereign + Citizen + Membership + Relations, so exactly the other six
    /// base roles — Maintainer among them — are reported unfilled. Filling the
    /// other five leaves Maintainer as the ONLY unfilled role: a hub missing
    /// just its Maintainer is not complete. Before the cutover that hub would
    /// have reported nothing unfilled.
    #[tokio::test]
    async fn unfilled_base_roles_includes_maintainer() {
        let (_tmp, dir) = fresh_hub().await;
        let alice = Uuid::new_v4();
        let mut session = HubSession::open(&dir).await.unwrap();
        session.add_member(alice, Some("Alice".into()), None).await.unwrap();

        let unfilled = session.unfilled_base_roles().await.unwrap();
        assert_eq!(
            unfilled,
            vec![
                SocietyRole::LawOracle,
                SocietyRole::PolicyEntity,
                SocietyRole::Treasurer,
                SocietyRole::Administrator,
                SocietyRole::Archivist,
                SocietyRole::Maintainer,
            ]
        );

        for role in [
            SocietyRole::LawOracle,
            SocietyRole::PolicyEntity,
            SocietyRole::Treasurer,
            SocietyRole::Administrator,
            SocietyRole::Archivist,
        ] {
            session.assign_role(role, alice).await.unwrap();
        }
        assert_eq!(
            session.unfilled_base_roles().await.unwrap(),
            vec![SocietyRole::Maintainer],
            "a hub missing only its Maintainer must still report it unfilled"
        );

        session.assign_role(SocietyRole::Maintainer, alice).await.unwrap();
        assert!(session.unfilled_base_roles().await.unwrap().is_empty());
    }

    /// The 8 -> 9 base-mandatory cutover (`society-roles.md` §2.10), at the hub
    /// consumer. Genesis fills Membership with the Sovereign LCT, so a fresh hub
    /// never reports it unfilled. A hub whose society predates the cutover (no
    /// `membership` key in its role map) — modelled here by removing the key —
    /// with every other base role filled reports Membership as its ONLY
    /// unfilled role, and `assign_role(Membership, ..)` clears it. Before the
    /// cutover that hub would have reported nothing unfilled.
    #[tokio::test]
    async fn unfilled_base_roles_includes_membership() {
        let (_tmp, dir) = fresh_hub().await;
        let alice = Uuid::new_v4();
        let mut session = HubSession::open(&dir).await.unwrap();
        session.add_member(alice, Some("Alice".into()), None).await.unwrap();

        let society = load_society(&dir).await.unwrap();
        let door = society.get_role(&SocietyRole::Membership)
            .expect("genesis fills Membership (§2.10)");
        assert_eq!(door.filling_entity_lct_id, society.founder_lct_id);
        assert!(!session.unfilled_base_roles().await.unwrap().contains(&SocietyRole::Membership));

        for role in [
            SocietyRole::LawOracle,
            SocietyRole::PolicyEntity,
            SocietyRole::Treasurer,
            SocietyRole::Administrator,
            SocietyRole::Archivist,
            SocietyRole::Maintainer,
        ] {
            session.assign_role(role, alice).await.unwrap();
        }
        assert!(session.unfilled_base_roles().await.unwrap().is_empty());

        // A pre-cutover society: every role but Membership.
        {
            let mut store = open_hub_store_async(&dir).await.unwrap();
            let mut society = store.read_society().await.unwrap().expect("society state");
            assert!(society.roles.remove("membership").is_some());
            store.write_society(&society).await.unwrap();
        }
        assert_eq!(
            session.unfilled_base_roles().await.unwrap(),
            vec![SocietyRole::Membership],
            "a hub missing only its Membership must still report it unfilled"
        );

        session.assign_role(SocietyRole::Membership, alice).await.unwrap();
        assert!(session.unfilled_base_roles().await.unwrap().is_empty());
    }

    /// The 9 -> 10 base-mandatory cutover (`society-roles.md` §2.11), at the hub
    /// consumer. Genesis fills Relations with the Sovereign LCT, so a fresh hub
    /// never reports it unfilled. A hub whose society predates the cutover (no
    /// `relations` key in its role map) with every other base role filled
    /// reports Relations as its ONLY unfilled role, and `assign_role(Relations,
    /// ..)` clears it. Before the cutover that hub would have reported nothing
    /// unfilled.
    #[tokio::test]
    async fn unfilled_base_roles_includes_relations() {
        let (_tmp, dir) = fresh_hub().await;
        let alice = Uuid::new_v4();
        let mut session = HubSession::open(&dir).await.unwrap();
        session.add_member(alice, Some("Alice".into()), None).await.unwrap();

        let society = load_society(&dir).await.unwrap();
        let seat = society.get_role(&SocietyRole::Relations)
            .expect("genesis fills Relations (§2.11)");
        assert_eq!(seat.filling_entity_lct_id, society.founder_lct_id);
        assert!(!session.unfilled_base_roles().await.unwrap().contains(&SocietyRole::Relations));

        for role in [
            SocietyRole::LawOracle,
            SocietyRole::PolicyEntity,
            SocietyRole::Treasurer,
            SocietyRole::Administrator,
            SocietyRole::Archivist,
            SocietyRole::Maintainer,
        ] {
            session.assign_role(role, alice).await.unwrap();
        }
        assert!(session.unfilled_base_roles().await.unwrap().is_empty());

        // A pre-cutover society: every role but Relations.
        {
            let mut store = open_hub_store_async(&dir).await.unwrap();
            let mut society = store.read_society().await.unwrap().expect("society state");
            assert!(society.roles.remove("relations").is_some());
            store.write_society(&society).await.unwrap();
        }
        assert_eq!(
            session.unfilled_base_roles().await.unwrap(),
            vec![SocietyRole::Relations],
            "a hub missing only its Relations must still report it unfilled"
        );

        session.assign_role(SocietyRole::Relations, alice).await.unwrap();
        assert!(session.unfilled_base_roles().await.unwrap().is_empty());
    }

    /// The conjunction's *failure* half. `set_law_writes_both_ledger_and_law_store`
    /// pins that both side effects land on the happy path; this pins that neither
    /// is left standing alone when the second one can't.
    ///
    /// Induced, not asserted: the ledger file is made read-only while the law
    /// file stays writable, so `write_law` succeeds and `append_signed` fails —
    /// the one ordering in which a law can end up persisted with no `LawAmended`
    /// witnessing it. That is the state the daemon refuses every governed write
    /// on, and `hub set-law` — this function — is the only way out of it, so a
    /// half-applied `set_law` deepens what it was run to clear.
    #[tokio::test]
    async fn a_law_amendment_that_cannot_be_witnessed_restores_the_prior_law() {
        let (_tmp, dir) = fresh_hub().await;
        let first = "version: 1.0.0\nnorms: []\n";
        {
            let mut session = HubSession::open(&dir).await.unwrap();
            session.set_law(first, "1.0.0".into(), None).await.unwrap();
        }
        let ledger_file = dir.join("ledger.jsonl");
        let law_file = dir.join("hub-law.yaml");
        let before = std::fs::read_to_string(&law_file).unwrap();
        assert_eq!(before, first, "the first amendment is what's on disk");

        // The induction: ledger unwritable, law writable.
        let mut perms = std::fs::metadata(&ledger_file).unwrap().permissions();
        perms.set_readonly(true);
        std::fs::set_permissions(&ledger_file, perms).unwrap();

        let err = {
            let mut session = HubSession::open(&dir).await.unwrap();
            session
                .set_law("version: 2.0.0\nnorms: []\n", "2.0.0".into(), None)
                .await
                // If this ever returns Ok the induction stopped working and every
                // assertion below would pass vacuously.
                .expect_err("append must fail against a read-only ledger")
        };
        assert!(
            format!("{err:#}").contains("prior law restored"),
            "the error must say the store was put back, got: {err:#}"
        );
        assert_eq!(
            std::fs::read_to_string(&law_file).unwrap(),
            before,
            "an amendment that could not be witnessed was left in the store"
        );

        let mut perms = std::fs::metadata(&ledger_file).unwrap().permissions();
        #[allow(clippy::permissions_set_readonly_false)]
        perms.set_readonly(false);
        std::fs::set_permissions(&ledger_file, perms).unwrap();
    }

    #[tokio::test]
    async fn set_law_writes_both_ledger_and_law_store() {
        // Conjunction test (proposal §6.3): set_law is a Category-2 tool — it
        // writes the law text into the store AND appends a LawAmended event.
        // A symmetric regression to the assign_role bug PR #292 fixed would
        // be: amend the law, get a ledger event, but get_law still returns
        // the old text (or None). This test pins both halves.
        let (_tmp, dir) = fresh_hub().await;
        let new_law = "version: 1.0.0\nrules: []\n";
        let entries_after_amend;
        {
            let mut session = HubSession::open(&dir).await.unwrap();
            let entries_before = session.status().ledger_entries;
            session
                .set_law(new_law, "1.0.0".into(), Some("smoke amend".into()))
                .await
                .unwrap();
            entries_after_amend = session.status().ledger_entries;
            assert_eq!(
                entries_after_amend,
                entries_before + 1,
                "set_law must append exactly one ledger entry (the LawAmended event)"
            );
        }
        // Re-open to confirm BOTH halves persist independently of in-memory state.
        let session = HubSession::open(&dir).await.unwrap();
        let stored = session
            .get_law()
            .await
            .unwrap()
            .expect("law store must hold the amended text after set_law");
        assert_eq!(
            stored, new_law,
            "law store must reflect the amended text (the queryable half of the conjunction)"
        );
        assert_eq!(
            session.status().ledger_entries,
            entries_after_amend,
            "ledger half of the conjunction must persist across reopen"
        );
    }

    #[tokio::test]
    async fn update_profile_merges_into_member_profile() {
        let (_tmp, dir) = fresh_hub().await;
        let alice = Uuid::new_v4();
        {
            let mut session = HubSession::open(&dir).await.unwrap();
            session.add_member(alice, Some("Alice".into()), None).await.unwrap();
            let mut f = std::collections::BTreeMap::new();
            f.insert("skills".to_string(), "diffusion fine-tuning, eval harness design".to_string());
            f.insert("interests".to_string(), "mechanistic interpretability".to_string());
            session.update_profile(alice, f, std::collections::BTreeMap::new()).await.unwrap();
            // Second update merges + clears: change interests, drop skills.
            let mut f2 = std::collections::BTreeMap::new();
            f2.insert("interests".to_string(), "lowering inference cost".to_string());
            f2.insert("skills".to_string(), String::new()); // empty clears
            session.update_profile(alice, f2, std::collections::BTreeMap::new()).await.unwrap();
        }
        let st = HubState::project(&HubSession::open(&dir).await.unwrap().ledger);
        let m = st.members.get(&alice).expect("alice present");
        assert_eq!(m.profile.get("interests").map(|f| f.value.as_str()), Some("lowering inference cost"));
        assert!(!m.profile.contains_key("skills"), "empty value should clear the field");
    }

    #[tokio::test]
    async fn session_writes_persist_across_reopen() {
        let (_tmp, dir) = fresh_hub().await;
        {
            let mut session = HubSession::open(&dir).await.unwrap();
            session.add_member(Uuid::new_v4(), Some("Alice".into()), None).await.unwrap();
            session.add_member(Uuid::new_v4(), Some("Bob".into()), None).await.unwrap();
        }
        let session = HubSession::open(&dir).await.unwrap();
        let st = session.status();
        assert_eq!(st.member_count, 3);
        assert_eq!(st.ledger_entries, 3);
    }

    #[tokio::test]
    async fn set_member_key_pins_rotates_and_rejects_bad_input() {
        use web4_core::crypto::KeyPair;
        let (_tmp, dir) = fresh_hub().await;
        let mut session = HubSession::open(&dir).await.unwrap();
        let alice = Uuid::new_v4();
        session.add_member(alice, Some("Alice".into()), None).await.unwrap();

        // Pin: key lands in member_pubkeys (what the daemon resolver seeds from).
        let k1 = KeyPair::generate().verifying_key().to_hex();
        session.set_member_key(alice, k1.clone()).await.unwrap();
        let state = HubState::project(&session.ledger);
        assert_eq!(state.member_pubkeys.get(&alice), Some(&k1));

        // Rotate: last write wins.
        let k2 = KeyPair::generate().verifying_key().to_hex();
        session.set_member_key(alice, k2.clone()).await.unwrap();
        let state = HubState::project(&session.ledger);
        assert_eq!(state.member_pubkeys.get(&alice), Some(&k2));

        // Reject: non-member LCT, and garbage hex.
        assert!(session.set_member_key(Uuid::new_v4(), k2.clone()).await.is_err());
        assert!(session.set_member_key(alice, "zz".into()).await.is_err());
    }

    /// `set_member_key` is the *repair*; this is the thing that makes the repair
    /// unnecessary. Before key-at-mint the only way to get a key onto a member
    /// through this API was add-then-pin — two acts, and a window in between
    /// during which the member is the inert row the admin page warns about.
    #[tokio::test]
    async fn add_member_pins_the_key_in_the_same_act_and_refuses_a_bad_one() {
        use web4_core::crypto::KeyPair;
        let (_tmp, dir) = fresh_hub().await;
        let mut session = HubSession::open(&dir).await.unwrap();

        let alice = Uuid::new_v4();
        let pk = KeyPair::generate().verifying_key().to_hex();
        session.add_member(alice, Some("Alice".into()), Some(pk.clone())).await.unwrap();
        let state = HubState::project(&session.ledger);
        assert_eq!(
            state.member_pubkeys.get(&alice), Some(&pk),
            "one act, not two: the key is pinned by the same MemberAdded"
        );
        assert_eq!(session.ledger.len(), 2, "and it cost exactly one entry");

        // A malformed key is refused, and refusing it must not admit the member
        // either — a half-applied mint would be the trap wearing a different hat.
        let bob = Uuid::new_v4();
        assert!(session.add_member(bob, None, Some("zz".into())).await.is_err());
        let state = HubState::project(&session.ledger);
        assert!(!state.members.contains_key(&bob), "a refused mint admits nobody");
    }

    // ---- anchor cap: the CLI is an admission path too ----

    const ANCHOR_LAW: &str =
        "version: \"1.0.0\"\nadmission:\n  anchor_ceilings:\n    4: 0.4\n    5: 1.0\n";

    /// The gate's whole point, pinned where it was missing longest. Before this,
    /// `hub add-member` wrote `trust_ceiling: None` unconditionally — and `None`
    /// is **uncapped**, not zero-capped, so the operator's own admission path
    /// minted the one member class the accrual clamp can never bind. The CLI has
    /// no law snapshot threaded in; it loads law from the store, which is why
    /// this test's law arrives via `set_law` rather than via a constructor.
    #[tokio::test]
    async fn a_cli_admitted_member_carries_the_ceiling_law_grants_its_anchor() {
        let (_tmp, dir) = fresh_hub().await;
        let mut session = HubSession::open(&dir).await.unwrap();
        session.set_law(ANCHOR_LAW, "1.0.0".into(), None).await.unwrap();

        let alice = Uuid::new_v4();
        session.add_member(alice, Some("Alice".into()), None).await.unwrap();

        let state = HubState::project(&session.ledger);
        assert_eq!(
            state.member_ceilings.get(&alice), Some(&0.4),
            "a member admitted from the CLI asserts no anchor, so it is priced at \
             the default level and takes this society's grant for it — the same \
             number the sealed-channel join would have recorded"
        );
    }

    /// Fail-closed, from the CLI as from everywhere else: law that prices no
    /// ceiling for the applicant's level refuses rather than admitting uncapped.
    /// The refusal must also be a true preflight — nothing appended.
    #[tokio::test]
    async fn the_cli_refuses_an_unpriced_anchor_rather_than_minting_it_uncapped() {
        let (_tmp, dir) = fresh_hub().await;
        let mut session = HubSession::open(&dir).await.unwrap();
        // Prices level 5 only; a CLI admission is priced at level 4.
        session
            .set_law("version: \"1.0.0\"\nadmission:\n  anchor_ceilings:\n    5: 1.0\n",
                     "1.0.0".into(), None)
            .await
            .unwrap();
        let before = session.ledger.len();

        let bob = Uuid::new_v4();
        let err = session
            .add_member(bob, Some("Bob".into()), None)
            .await
            .expect_err("an unpriced anchor must fail closed");
        let msg = format!("{err:#}");
        assert!(msg.contains("level 4"), "the refusal names the level it priced: {msg}");

        assert_eq!(session.ledger.len(), before, "a refused admission appends nothing");
        let state = HubState::project(&session.ledger);
        assert!(!state.members.contains_key(&bob), "and admits nobody");
    }

    /// Bytes that do not parse are not the no-law case. The no-law case admits
    /// uncapped, so reading a corrupt law as "no law" would let corruption do
    /// what no valid law can say. `set_law` validates, so the corrupt bytes are
    /// written under it — which is also the only way this state arises in the
    /// field (edited file, partial write, downgrade).
    #[tokio::test]
    async fn an_unparseable_stored_law_fails_the_admission_rather_than_reading_as_no_law() {
        let (_tmp, dir) = fresh_hub().await;
        {
            let mut session = HubSession::open(&dir).await.unwrap();
            session.ledger.store_mut()
                .write_law("version: \"1.0.0\"\nnorms: [ this is not a law")
                .await
                .unwrap();
        }
        let mut session = HubSession::open(&dir).await.unwrap();
        let before = session.ledger.len();
        let err = session
            .add_member(Uuid::new_v4(), None, None)
            .await
            .expect_err("unparseable law must not be read as the absence of law");
        let msg = format!("{err:#}");
        assert!(
            msg.contains("hub get-law"),
            "the operator is told how to look at the bytes that stopped them: {msg}"
        );
        assert_eq!(session.ledger.len(), before, "and nothing was appended");
    }

    /// The CLI refuses a zero threshold at the boundary, as the operator route always has.
    #[tokio::test]
    async fn the_cli_refuses_a_zero_council_threshold() {
        let (_tmp, dir) = fresh_hub().await;
        let mut session = HubSession::open(&dir).await.unwrap();
        let before = session.ledger.len();
        let err = session.set_council_threshold(0).await.err().expect("refused");
        assert!(err.to_string().contains("at least 1"), "{err}");
        assert_eq!(session.ledger.len(), before, "nothing appended");
        session.set_council_threshold(1).await.expect("one is fine");
    }

    /// The offline CLI is the fifth emitter of legacy council events, and it keeps a mirrored
    /// council in step like the other four. Without this, a council managed from the command
    /// line would silently drift from its role tree and Sprint 4 could never be permitted.
    #[tokio::test]
    async fn cli_council_changes_carry_their_counterparts_once_mirrored() {
        let (_tmp, dir) = fresh_hub().await;
        let mut session = HubSession::open(&dir).await.unwrap();
        let sov = session.sovereign_lct_id;
        let a = Uuid::new_v4();
        session.add_council_member(a, "00".repeat(32), None).await.unwrap();

        let before_mirror = session.ledger.len();
        session.add_council_member(Uuid::new_v4(), "00".repeat(32), None).await.unwrap();
        assert_eq!(session.ledger.len(), before_mirror + 1, "before mirroring: the legacy act alone");

        let mirror = crate::council_mirror::build_mirror(&session.state(), sov, sov).unwrap();
        let kp = session.sovereign_keypair.clone();
        session.ledger.append(sov, &kp, mirror).await.unwrap();

        let b = Uuid::new_v4();
        let before = session.ledger.len();
        let entry = session.add_council_member(b, "00".repeat(32), None).await.unwrap();
        assert_eq!(entry.event.kind(), "council_member_added", "the CLI still reports the legacy entry");
        assert_eq!(session.ledger.len(), before + 3, "legacy act, then a seat constituted and filled");

        session.remove_council_member(a, web4_core::role::RoleEventKind::FillerResigned, None).await.unwrap();
        session.set_council_threshold(2).await.unwrap();
        let d = crate::council_mirror::council_differential(&session.state(), sov);
        assert!(d.agrees(), "{:?}", d.divergences);
    }
}
