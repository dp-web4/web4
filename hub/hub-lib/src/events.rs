// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Metalinxx Inc.

//! Hub event types.
//!
//! These are the *domain* events a chapter records — distinct from
//! `web4_core::ledger::LedgerEvent` which is about LCT anchoring (mint /
//! status-change). The hub's HubLedger records the hub's social
//! and governance actions on top of (and alongside) any LCT anchoring
//! that web4-core handles.
//!
//! Each event variant captures who/what/when for one consequential
//! chapter action. The Sovereign signs Genesis. Subsequent events are
//! signed by the actor whose LCT id is named in the enclosing
//! `LedgerEntry::actor_lct_id`.
//!
//! Reusing `web4_core::role::SocietyRole` for the RoleAssigned variant —
//! no hub-side redefinition.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;
use web4_core::act::Act;
use web4_core::lct::Lct;
use web4_core::role::SocietyRole;

/// Who presented the passphrase that ignited the hub (`HubEvent::HubIgnited`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IgnitionVia {
    /// The hub opened its own sealed copy at boot.
    Held,
    /// A person, through `hub unlock`.
    Human,
    /// `HUB_PASSPHRASE` in the daemon's environment: the 08-18 order's tolerated dev tier.
    Env,
}

/// Why a held passphrase was deleted (`HubEvent::IgnitionReleased`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IgnitionRelease {
    /// The law says `ignition.held: false`.
    LawOff,
    /// The seal is weaker than the law's `ignition.min_tier`.
    BelowMinTier,
    /// A person's unlock tried to re-seal and failed, so the earlier copy (which might hold an
    /// older passphrase) was deleted rather than left for the next boot. Also when the re-seal
    /// worked but its `IgnitionHeld` record failed: no copy is kept without its record (#970).
    ResealFailed,
    /// The ledger says a copy is held, but none is on disk, and the hub can't say why: its own
    /// release record failed or was cut by a crash, `rotate-passphrase` deleted it offline, or a
    /// person deleted it by hand. Witnessed when the hub next notices, so the ledger stops
    /// claiming a copy that isn't there (codex + cbp, #970).
    Absent,
}

/// Visibility tier for a profile field. Determines who can read the field
/// when a member directory or skill search is returned.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProfileVisibility {
    /// Visible only to the member themselves and hub operators.
    SelfOnly,
    /// Visible to admitted hub members (authenticated via sealed channel
    /// or member credential), but not to anonymous/public callers.
    Members,
    /// Visible to anyone who can reach the hub, including anonymous
    /// public callers.
    Public,
}

impl Default for ProfileVisibility {
    fn default() -> Self {
        // Conservative default: member-only disclosure.
        ProfileVisibility::Members
    }
}

impl std::str::FromStr for ProfileVisibility {
    type Err = anyhow::Error;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_ascii_lowercase().as_str() {
            "self" | "self_only" | "self-only" => Ok(ProfileVisibility::SelfOnly),
            "members" | "member" | "hub" => Ok(ProfileVisibility::Members),
            "public" | "pub" | "open" => Ok(ProfileVisibility::Public),
            other => Err(anyhow::anyhow!(
                "unknown profile visibility '{}'; expected 'self', 'members', or 'public'", other
            )),
        }
    }
}

/// Whether a role is **constituted independently of whoever fills it**.
///
/// dp, 2026-09-10, reaching for the distinction: *"'fungible' roles — not limited in number,
/// any filled role can act in its scope, new ones created on demand so there are no unfilled
/// ones — citizen is a good example — whereas 'non-fungible' roles are unique and
/// predetermined, and may be vacant."*
///
/// The axis underneath those words is **whether the role instance exists before its
/// occupant**, which is why the two kinds have different vacancy semantics — and conflating
/// those is the bug this enum exists to prevent:
///
/// - an **Office** is vacant *awaiting* an occupant. The society should notice and fill it.
///   It counts toward quorum cardinality even while empty.
/// - a **Capacity** is never vacant-awaiting. When its holder goes, the instance is *spent*:
///   a historical record that this entity held this standing between these dates. Nobody
///   will ever fill it again, and it counts toward nothing.
///
/// One `Option<Uuid>` occupant field cannot tell those apart, which is why the kind is
/// carried on the creating act rather than inferred later.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RoleKind {
    /// A constituted position: enumerated, unique, persists across occupants, may sit
    /// vacant. Treasurer; one seat on a council. Filling it is a separate act from creating
    /// it, and rotation replaces the occupant while the office and its record continue.
    Office,
    /// A standing an entity holds: unbounded in number, minted on demand, never awaiting an
    /// occupant. Citizen. Every holder has their own instance with its own identity and
    /// tensor, and "how many citizen roles exist" is a fact about the membership rather than
    /// about the society's constitution.
    Capacity,
}

/// One seat of a mirrored council: the seat's own role LCT and the entity filling it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MirroredSeat {
    pub seat_role_lct_id: Uuid,
    pub occupant: Uuid,
}

/// Who ended a member-of edge (PRD_MEMBER_OF_ROUTING H2).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MemberOfWithdrawnBy {
    /// The registered router of the current parent. Does not move the member's `issued_at` mark.
    Router { member: Uuid },
    /// The member itself, signing the withdrawal domain string for (`member`, `of`).
    Member { of: String, consent: crate::routing::Consent },
}

/// LCT identity convergence Slice D-a: what the hub knows about an act's actor, assembled at witness
/// time. **Evidence, never a verdict:** law decides what it licenses (FR5).
///
/// **Every field is always present, and every leaf is a string.** A fact the hub could not resolve is
/// the literal `"unknown"`, never omitted and never null, because a law condition on an absent field
/// fails open (`Condition::matches` is false on a selector that resolves to nothing, so `!= active`
/// would not fire). A structured field that cannot be resolved keeps its shape, with every leaf
/// `"unknown"` (Legion: `"unknown"` in place of an object fails open one level down). A fact that is known
/// and empty is `"none"` (Sprout: "never acted" is a fact, not an unknown). `unknown` indexes the fields
/// that are `"unknown"`.
///
/// **For law authors:** a positive condition (`allow if method == lct_vouched_operational_key`) fails
/// closed on `"unknown"`; a negative one (`deny if method == member_key_pin`) fails OPEN on it. Write
/// the negative form only together with a deny on `"unknown"`. Every act the hub originates names its
/// own `caller_auth.method` (`hub_originated`, `operator_plane`), so in a correct hub `"unknown"` is a
/// defect, and denying it costs no legitimate act (Legion, #933).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct IdentityEvidence {
    /// Which key authenticated the request (Slice C's `caller_auth`): `method`, plus the leaves for it.
    pub caller_auth: CallerAuthEvidence,
    /// The actor's current canonical LCT (Slice B), or `"unknown"`.
    pub canonical: String,
    /// The registry version the document was read at, or `"unknown"`.
    pub registry_version: String,
    /// The document's OWN `status` (`active` | `dormant` | `void` | `slashed`): self-asserted, so a
    /// self-asserted `active` is worth nothing.
    pub claimed_status: String,
    /// `"true"` when `claimed_status` is non-active: a claim against the member's own interest, which
    /// law MAY honour without trusting the positive case. `"false"` for `active`; `"unknown"` if unknown.
    pub against_interest: String,
    pub hub_observations: HubObservations,
    /// Paths of the leaves that are `"unknown"`, e.g. `["caller_auth", "canonical"]`.
    pub unknown: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct CallerAuthEvidence {
    /// `lct_vouched_operational_key` | `member_key_pin` | `self_vouched_external` | `unknown`.
    pub method: String,
    pub canonical: String,
    pub purpose: String,
    pub key: String,
    pub version: String,
    pub member: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct HubObservations {
    /// The newest witnessed act by this actor, as carrier or as speaker via `on_behalf_of` (Sprout:
    /// beings' acts are often relayed). Liveness is reported only as this raw fact, never as a derived
    /// `dormant`: silence is not dormancy.
    pub last_witnessed_act: LastWitnessedAct,
    /// Slice D-b1: whether the actor's canonical has been rotated AWAY from (a verified `LctRotated`
    /// names it as `old`). Evidence only: the act is processed as before, and law may refuse it.
    pub superseded_key_used: SupersededKeyUsed,
    /// Slice D-b1: every distinct verified successor when there are two or more (a fork). Empty
    /// otherwise. The hub picks no winner; law decides.
    pub successor_conflict: Vec<SuccessorClaim>,
    /// Slice E-c: whether the actor's canonical has a live ATTESTED successor (the Sovereign attested that
    /// its key was lost and `by` continues it). An act by such a canonical is the shape of a thief using the
    /// lost key; evidence only (FR5). `None` (absent on the wire) on acts witnessed before E-c, so their
    /// bytes are unchanged; every act witnessed since carries it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attested_successor: Option<AttestedSuccessorObs>,
    /// Slice E-c (CBP #938): whether the actor's canonical CLAIMS continuity, i.e. has a live attested
    /// predecessor, so a consumer weighing it sees the claim under its label. `None` before E-c.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attested_predecessor: Option<AttestedPredecessorObs>,
    /// Slice E-8: `"true"` when the actor's canonical has live successors of BOTH kinds (a verified rotation
    /// and an attestation); then neither `superseded_key_used.by` nor `attested_successor.by` is THE successor.
    /// `"false"`, or `"unknown"` with the canonical. `None` before E-c.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub successor_kind_conflict: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct AttestedSuccessorObs {
    /// The live attested successor canonical; `"attested_successor_conflict"` when there are two or more;
    /// `"none"`; or `"unknown"` when the canonical is.
    pub by: String,
    /// A LEDGER INDEX, not a time: the (first) `LctPredecessorAttested` entry, or `"none"` / `"unknown"` with `by`.
    pub attested_index: String,
    /// The channel it arrived through (`attested_by` on the entry), or `"none"` / `"unknown"`.
    pub via: String,
    /// How many live attested successors there are (`"0"`, `"1"`, or more for a conflict, where `attested_index`
    /// and `via` describe only the FIRST; the MRH projection lists all), or `"unknown"`.
    pub count: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct AttestedPredecessorObs {
    /// The live attested predecessor canonical (E-9 refuses joins, so at most one); `"none"`; or `"unknown"`.
    pub old: String,
    /// A LEDGER INDEX, not a time.
    pub attested_index: String,
    pub via: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct SupersededKeyUsed {
    /// The verified successor canonical; `"successor_conflict"` when there is more than one (see
    /// `successor_conflict`); `"none"` when never rotated away; `"unknown"` when the canonical is.
    pub by: String,
    /// The ledger index of the (first) `LctRotated`, or `"none"` / `"unknown"` with `by`.
    pub rotated_at: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct SuccessorClaim {
    pub canonical: String,
    /// The ledger index of the `LctRotated` that witnessed it.
    pub index: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct LastWitnessedAct {
    /// Ledger index, or `"none"` (never acted), or `"unknown"`.
    pub index: String,
    /// RFC 3339, or `"none"` / `"unknown"` with `index`.
    pub at: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum HubEvent {
    /// First entry in any hub ledger. Established at chapter init.
    Genesis {
        hub_name: String,
        charter_hash: String,
        founding_sovereign_lct_id: Uuid,
        created_at: DateTime<Utc>,
    },

    /// A member's LCT was registered as a hub Citizen.
    MemberAdded {
        member_lct_id: Uuid,
        added_by: Uuid,
        member_name: Option<String>,
        /// Member's public key, hex-encoded 32 bytes (V2-12 addition).
        /// Allows the hub to verify future envelopes signed by this
        /// member without an external registry. Optional for back-compat
        /// with chapters that added members via Sovereign-only CLI flow
        /// before V2-12 — those members can't sign envelopes until
        /// re-added with a pubkey.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        member_pubkey_hex: Option<String>,
        /// Hardware-binding level this member was admitted at
        /// (`web4_core::lct::HardwareBinding::level`), and the trust ceiling the
        /// society's law granted that level **at admission time**.
        ///
        /// Recorded on the event, not read from live law at fold time, for the
        /// same reason `ReputationRecorded::applied` is: a projection must be a
        /// pure function of the ledger. Re-reading current law during replay would
        /// make the same ledger project differently after a `LawAmended`, which is
        /// exactly the property the witnessed chain exists to deny.
        ///
        /// Absent on every member added before this field existed — and absent
        /// means *uncapped*, not zero-capped: those members were admitted under a
        /// law with no ceiling in force, and retro-capping them here would be this
        /// field inventing history it did not witness.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        anchor_level: Option<u8>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        trust_ceiling: Option<f64>,
    },

    /// A member's Citizen status was revoked.
    MemberRemoved {
        member_lct_id: Uuid,
        removed_by: Uuid,
        reason: Option<String>,
    },

    /// A member left of their own accord (R8.2 — exit without penalty).
    ///
    /// Its own class rather than a `MemberRemoved` with a flag, because WHO ENDED THE
    /// MEMBERSHIP is the whole fact. Joins are witnessed and adjudicated; before this,
    /// departures were an operator-only `MemberRemoved`, so a reader of the chain saw
    /// people arrive and never saw anyone leave *by choice* — a record that is
    /// systematically flattering to the society. Collapsing the two would keep that.
    ///
    /// There is no `removed_by`: the member is the actor, and the signature on the
    /// envelope is the authority. The hub does not get a say — see the handler.
    MemberWithdrew {
        member_lct_id: Uuid,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reason: Option<String>,
        /// Roles this member held at the moment they left, so the record says what the
        /// departure left VACANT. The withdrawal is never refused on account of them
        /// (that would be a penalty for exiting); the society is told instead.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        roles_vacated: Vec<String>,
    },

    /// A machine's hestia registered as the ROUTER for its canonical LCT (PRD_MEMBER_OF_ROUTING
    /// H1), proven by a dual-signed router-interface certificate checked at intake. Replaces any
    /// earlier router member for the same LCT (re-key).
    RouterRegistered {
        router_lct: String,
        member: Uuid,
        /// The certificate's `issued_at` (Unix s). A re-registration must be strictly newer (H1.7).
        issued_at: u64,
    },
    /// The router role for an LCT ended (by its member, or the operator).
    RouterRetired {
        router_lct: String,
    },
    /// "LCT-`member` is reported as member-of LCT-`of`". The projection and every read are the bare
    /// edge; the member's consent is carried HERE as the evidence (PRD D7, rev 2 — awaiting dp), so a
    /// later reader can re-verify it and the replay guard has state. One current parent per member; a
    /// later report supersedes.
    MemberOfReported {
        member: String,
        of: String,
        consent: crate::routing::Consent,
    },
    /// The member's current member-of edge ended — by the parent's router, or by the member itself
    /// with its own signature over the withdrawal domain string.
    MemberOfWithdrawn {
        member: String,
        by: MemberOfWithdrawnBy,
    },

    /// A prospective member submitted a join request that hub law **escalated**
    /// to operator review (V2-16 admission queue). The applicant self-vouches
    /// `member_pubkey_hex` (the hub bootstraps signature verification from it);
    /// nothing is admitted until a matching `MemberJoinResolved{approved:true}`
    /// — and the actual `MemberAdded` — is recorded by the Sovereign. Law-`Allow`
    /// joins are auto-admitted and skip the queue; law-`Deny` joins are rejected
    /// and never recorded. `request_id` ties the request to its resolution.
    MemberJoinRequested {
        request_id: Uuid,
        member_lct_id: Uuid,
        member_pubkey_hex: String,
        /// The anchor the applicant asserted, carried through the queue so the
        /// operator-approval path prices the same claim the auto-admit path would
        /// have. Dropping it here would make escalation a way *around* the anchor
        /// cap — the queue is a slower door, not a different one.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        anchor_level: Option<u8>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        asserted_trust_ceiling: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        name: Option<String>,
        /// Optional free-text note from the applicant (shown to the operator).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        message: Option<String>,
        /// F0.2 (R7b): the **hub's own finding** about the applicant's sponsor
        /// claim, when that finding is why the request was queued. Kept in a
        /// field distinct from `message` on purpose: the applicant's assertion
        /// and the system's finding must never be conflated in the record the
        /// operator reads. `None` = the sponsor requirement was met or absent.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sponsor_note: Option<String>,
        requested_at: DateTime<Utc>,
        /// Commitments K5b: the verified invite this join carried, as the contact's opaque id and
        /// the invite's digest. The operator's admission binds it (Legion, #961): a member who
        /// opens an invite later binds nothing.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        invite_party_id: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        invite_digest: Option<String>,
    },

    /// A pending join request was resolved — approved or denied — by the
    /// holder of the society's Membership role (`society-roles.md` §2.10) over
    /// the channel, or by the operator plane as an override. On approval a
    /// `MemberAdded` is recorded alongside (the actual admission); this event
    /// closes the queue entry, recording who decided, in which role, and why.
    /// The membrane is fully auditable: request → resolution, both witnessed.
    MemberJoinResolved {
        request_id: Uuid,
        approved: bool,
        resolved_by: Uuid,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reason: Option<String>,
        resolved_at: DateTime<Utc>,
        /// The role `resolved_by` decided in: `"membership"` (the Membership
        /// role's holder, channel tools) or `"operator"` (the loopback operator
        /// plane, which signs as the Sovereign and overrides the role). §2.10:
        /// each decision is recorded with the role and its current filler.
        /// `None` on entries written before this field existed — those were all
        /// operator-plane resolutions. Skipped when `None`, so an old entry
        /// re-serializes byte-identically and its `entry_hash` still verifies
        /// (pinned by `old_member_join_resolved_rehashes_identically`).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        resolved_as: Option<String>,
    },

    /// A blocked applicant (≥ admission `repeat_limit` denials) requested a
    /// denial-review — the only self-service way to clear the auto-block. Goes to
    /// the operator review queue; capped at the law's `review_limit`, after which
    /// it's terminal until an operator `MemberAdmissionReset`.
    MemberJoinReviewRequested {
        review_id: Uuid,
        member_lct_id: Uuid,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        plea: Option<String>,
        requested_at: DateTime<Utc>,
    },

    /// An operator resolved a denial-review. `granted: true` clears the
    /// applicant's auto-block (denial count resets → they may apply afresh);
    /// `false` refuses it (counts toward the review limit). Witnessed for audit.
    MemberJoinReviewResolved {
        review_id: Uuid,
        granted: bool,
        resolved_by: Uuid,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reason: Option<String>,
        resolved_at: DateTime<Utc>,
    },

    /// Operator hard-reset of an applicant's admission standing — the terminal
    /// backstop. Clears both denial and review counts so the LCT may apply afresh
    /// even after the review path is exhausted.
    MemberAdmissionReset {
        member_lct_id: Uuid,
        reset_by: Uuid,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reason: Option<String>,
        reset_at: DateTime<Utc>,
    },

    /// A role assignment was changed.
    RoleAssigned {
        role: SocietyRole,
        role_lct_id: Uuid,
        assigned_to: Uuid,
        assigned_by: Uuid,
    },

    /// A role entity was brought into existence (Sprint 1 of
    /// `PRD_ROLE_ENTITIES_AND_SUBROLES.md`).
    ///
    /// CREATING a role and FILLING it are different acts. Until this verb they were the
    /// same call, so a role could not exist unfilled and could not be chartered before it
    /// was staffed — which makes a vacant seat unrepresentable, and a vacant seat is
    /// exactly what a council with an empty chair is.
    ///
    /// `parent_role_lct_id` is the fractal hinge (Sprint 2): a sub-role is simply a role
    /// whose parent is another role's LCT, with the same verbs at every depth. It is
    /// carried from Sprint 1 so that a ledger written now can express a tree later without
    /// a second migration.
    RoleCreated {
        /// The role's OWN LCT. Authority binds here, not to whoever fills it.
        role_lct_id: Uuid,
        role: SocietyRole,
        /// Office or Capacity — see [`RoleKind`]. Named `role_kind` because `kind` is
        /// HubEvent's own internal serde tag.
        role_kind: RoleKind,
        /// What this role may do, in the hub-law gate's own vocabulary. Free text for now;
        /// the policy-action set is R4's target and is not decided by this verb.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        charter: Option<String>,
        /// `None` for a top-level role; `Some(parent)` makes this a seat within that role.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        parent_role_lct_id: Option<Uuid>,
        /// The holder this role is constituted **for**, in the same witnessed act.
        ///
        /// Required for a [`RoleKind::Capacity`] and absent for an Office, and that
        /// asymmetry is the whole reason the field exists. dp's rule is that there are no
        /// unfilled capacities; GPT's review of #845 showed that a create-then-fill pair of
        /// events cannot honour it, because the second act can fail and leave a live
        /// unoccupied Capacity behind — the exact state the Office/Capacity axis was
        /// introduced to make impossible.
        ///
        /// With the holder inside the creating act, `Capacity && occupant.is_none() &&
        /// !retired` is unreachable **by the shape of the ledger** rather than by a
        /// surface's promise to write two entries in order. An Office is still constituted
        /// first and filled second, because a vacant Office is a legitimate state.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        initial_occupant: Option<Uuid>,
        created_by: Uuid,
    },

    /// A role's seat was emptied without destroying the role.
    ///
    /// There is no verb for DELETING a role, deliberately: a role's tensor and occupancy
    /// history are the institutional record the merit ruling protects, and a role with no
    /// occupant is a real state (a vacant seat), not an absent one.
    ///
    /// **No role record is ever deleted, and there are two different exits.** Vacating ends
    /// *occupancy*; [`HubEvent::RoleRetired`] ends *present constitutional standing*. An
    /// earlier draft of this comment said "vacating is the only exit", written before
    /// `RoleRetired` existed, and it survived the edit that added the verb — contradicting
    /// the very separation the verb was introduced to make.
    /// An OFFICE was struck from the society's constitution: the society no longer has this
    /// position at all.
    ///
    /// Distinct from vacating, which GPT's review of #844 was right to separate. Vacating
    /// empties a seat that still exists and still counts toward quorum cardinality;
    /// retiring removes the seat from the count. Collapsing them would let a resignation
    /// silently shrink the council — which is precisely the defect `set_threshold()` has
    /// today, recomputing N from the live holder count so that losing a member lowers the
    /// bar rather than making it harder to clear.
    ///
    /// A retired role is not deleted: its identity, tensor and occupancy history remain
    /// readable. Only its standing in the present changes.
    RoleRetired {
        role_lct_id: Uuid,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reason: Option<String>,
        retired_by: Uuid,
    },

    RoleVacated {
        role_lct_id: Uuid,
        /// Who held it until now. Carried on the event so the row reads without a replay.
        previous_occupant: Uuid,
        /// Not `kind`: that name collides with HubEvent's own internal serde tag. Mirrors
        /// `CouncilMemberRemoved::removal_kind`, which solved this first.
        vacation_kind: web4_core::role::RoleEventKind,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reason: Option<String>,
        vacated_by: Uuid,
    },

    /// The Sovereign Council was constituted as a ROLE TREE: one `council` Office and one
    /// `council-member` Office seat per current holder, each seat filled, in one witnessed
    /// act (Sprint 3 of PRD_ROLE_ENTITIES_AND_SUBROLES).
    ///
    /// **One event, not a sequence of role verbs.** A council that exists with some seats
    /// constituted and others not is a council whose quorum is wrong, and GPT's #845 review
    /// already established that a create-then-fill pair can fail in the middle. So the
    /// whole tree lands atomically or not at all.
    ///
    /// **Derived from the legacy projection at `legacy_basis_index`**, and carries that
    /// index so a reader can replay the legacy side to the same point and check the
    /// derivation for itself.
    ///
    /// `required_m` is the threshold the council's LAW asked for, not the effective value
    /// the legacy projection clamped it to. The legacy arm lowers M whenever a removal
    /// takes N below it and never raises it back; mirroring the clamped value would bake
    /// that lowered bar into the constitution. Mirroring the requested one lets the
    /// differential name the clamp as a divergence instead.
    ///
    /// Nothing about the founding Sovereign's seat is special here. Its protection is a
    /// rule of hub law (PRD section 4.3.1), not a field on this event or on the role.
    CouncilMirrored {
        council_role_lct_id: Uuid,
        seats: Vec<MirroredSeat>,
        required_m: u32,
        legacy_basis_index: u64,
        mirrored_by: Uuid,
    },

    /// A role's required-signature count was set by a governed act.
    ///
    /// M is law, never derived: only this verb changes it. Vacating a seat moves O, retiring
    /// one moves N, and neither touches M. If O falls below M the body cannot reach a
    /// verdict until a seat is filled or this verb is used, which is the honest state and
    /// the one the legacy clamp hides.
    RoleQuorumSet {
        role_lct_id: Uuid,
        required_m: u32,
        set_by: Uuid,
    },

    /// A chapter event was held + recorded (demo night, workshop, etc.).
    EventRecorded {
        event_kind: String,
        title: String,
        attended_by: Vec<Uuid>,
        recorded_by: Uuid,
        held_at: DateTime<Utc>,
    },

    /// The hub charter was amended. `new_charter_hash` is the post-amendment
    /// hash. Must be signed by the Sovereign.
    CharterAmended {
        new_charter_hash: String,
        amended_by: Uuid,
        diff_summary: Option<String>,
    },

    /// A member declared a skill or interest. Self-attested in MVP; future
    /// versions add witness/attestor chains and T3 accrual per task-role.
    MemberSkillDeclared {
        member_lct_id: Uuid,
        skill: String,
        declared_by: Uuid,
    },

    /// A topic was opened for governance discussion.
    ///
    /// Discussion on this hub is a **governed act**, not a side store: opening a
    /// topic is law-evaluated on the way in (action `topic_created`) and lands in
    /// the hash-chained ledger. "Who writes the rules" therefore has a literal,
    /// checkable answer — the law does, and the ledger records who said what
    /// under it.
    ///
    /// `created_by` is the **envelope signer**, i.e. the member who actually
    /// opened the topic. It is deliberately distinct from the entry's
    /// `actor_lct_id`, which names whoever *signed the ledger entry* (the
    /// Sovereign, who witnesses). Author and witness are different roles and the
    /// record keeps both; collapsing them would make every member's contribution
    /// read as the Sovereign's.
    TopicCreated {
        topic_id: Uuid,
        title: String,
        created_by: Uuid,
    },

    /// A post was added to a topic — the unit of discussion.
    ///
    /// Law-evaluated as `post_added`, so who may speak is a law question a reader
    /// (or a future peer society) can inspect rather than a hardcoded check they
    /// would have to trust. Because the post IS a ledger entry, the discussion is
    /// witnessed by construction and is anchorable: a peer can later witness
    /// *that* a discussion happened without being handed its contents.
    ///
    /// `posted_by` is the envelope signer — see [`HubEvent::TopicCreated`] on why
    /// that is not the same field as the entry's `actor_lct_id`.
    PostAdded {
        topic_id: Uuid,
        post_id: Uuid,
        body: String,
        posted_by: Uuid,
    },

    /// A member asked the hub to introduce them to another member (the
    /// consent half of member discovery: find_members returns LCTs, an intro
    /// connects them only if BOTH agree). Travels only over the sealed
    /// channel. `purpose` is optional free text — note it is ledger-witnessed.
    IntroRequested {
        intro_id: Uuid,
        from_lct: Uuid,
        to_lct: Uuid,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        purpose: Option<String>,
    },

    /// The target of an intro accepted or declined it. On acceptance each
    /// party may retrieve the other's pinned channel pubkey (list_intros) —
    /// which is everything a member↔member pair_channel needs.
    IntroResponded {
        intro_id: Uuid,
        responded_by: Uuid,
        accepted: bool,
    },

    /// Pin (or rotate) a member's channel public key after admission. Fills the
    /// enrollment gap for members admitted without `member_pubkey_hex` (the
    /// pre-V2-12 / CLI-bootstrap path): without a pinned key the member cannot
    /// open the sealed channel at all. Sovereign-authorized; the member
    /// generates the keypair locally and the public half is pinned here.
    MemberKeyPinned {
        member_lct_id: Uuid,
        /// Hex-encoded 32-byte Ed25519 public key.
        member_pubkey_hex: String,
        pinned_by: Uuid,
    },

    /// LCT identity convergence Slice D-b2 (D5): `member` refuses (`refused: true`) or re-admits
    /// (`refused: false`) its UUID pin as a channel credential. Requested by the member itself over a channel
    /// its VOUCHED `hub-channel` key opened, so it cannot lock itself out at that moment, and reversible only
    /// the same way. While refused, the pin never authenticates the channel: `caller_auth` cannot be
    /// `member_key_pin` for this member, which is what makes its binding key cold. Losing the vouched key
    /// afterwards is an accepted lockout (recovery is a new canonical, linked by D4 if the binding key is held).
    /// `caller_auth` is the authenticating key as the request presented it, so the record carries its own
    /// evidence basis.
    ChannelPinRefused {
        member: Uuid,
        refused: bool,
        caller_auth: CallerAuthEvidence,
    },

    /// An operator renamed a member. Its own event class rather than a
    /// `MemberProfileUpdated` field on purpose: `name` is the member's roster
    /// identity (shown on the public transparency page, used in every
    /// operator-facing list), not a profile field with a visibility tier, and
    /// the projection has never read profile fields into `Member::name`.
    /// Reusing that event would have retroactively turned every historical
    /// profile write carrying a "name" key into a rename.
    ///
    /// `previous_name` is carried in the event so the ledger row is
    /// self-describing — an auditor reads "X → Y" from the entry without
    /// replaying the chain to find what X was.
    MemberRenamed {
        member_lct_id: Uuid,
        name: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        previous_name: Option<String>,
        renamed_by: Uuid,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reason: Option<String>,
    },

    /// The owner (a member) commits — or rotates — a device into their
    /// constellation: the device's pubkey + class become AUTHORITATIVE state the
    /// constellation verifier resolves against, established before any challenge
    /// (GPT enrollment-registry fix, 2026-07-21). Self-attested: signer == owner.
    DeviceEnrolled {
        owner_lct_id: Uuid,
        device_lct_id: Uuid,
        /// Hex-encoded 32-byte Ed25519 public key the device signs with.
        device_pubkey_hex: String,
        device_class: crate::constellation::DeviceType,
        enrolled_at: DateTime<Utc>,
        enrollment_version: u64,
    },

    /// The owner revokes a device: its key stops contributing assurance
    /// immediately, even if it can still produce valid signatures.
    DeviceRevoked {
        owner_lct_id: Uuid,
        device_lct_id: Uuid,
    },

    /// A member updated their profile — free-text fields (e.g. `skills`,
    /// `interests`, and arbitrary expandable keys) used for semantic member
    /// discovery (`find_members`). Self-attested, same authorization as
    /// MemberSkillDeclared (signer == subject). `fields` are merged into the
    /// member's profile; an empty value clears that field. Plain-language by
    /// design — not schematized.
    ///
    /// `visibilities` maps field names to a disclosure tier. A field not
    /// listed KEEPS its existing tier (a value-only update must not silently
    /// re-disclose a `self`-tier field — review 2026-07-23); a brand-new
    /// field defaults to the chapter default (currently `members`). Old
    /// ledgers without per-field visibility stay readable.
    MemberProfileUpdated {
        member_lct_id: Uuid,
        fields: std::collections::BTreeMap<String, String>,
        #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
        visibilities: std::collections::BTreeMap<String, ProfileVisibility>,
        updated_by: Uuid,
    },

    /// The hub law was amended (V2-8). The new law's YAML bytes are
    /// stored separately via [`crate::store::HubStore::write_law`];
    /// this event records the amendment in the ledger for audit. The
    /// `new_law_sha256` is the canonical hash of the YAML content,
    /// enabling cross-verification: any party can walk the ledger,
    /// follow the LawAmended events, and reconstruct which law was
    /// in force at any historical point.
    ///
    /// Per architecture commitment #1: law is always signed and
    /// auditable, never hardcoded. This event is the auditable trace.
    LawAmended {
        new_law_sha256: String,
        amended_by: Uuid,
        version: String,
        diff_summary: Option<String>,
    },

    /// A new Sovereign Council holder was admitted (V2-9 Phase 1). The
    /// added holder co-signs chapter acts as a co-Sovereign. Their
    /// public key is pinned at admission time so future envelopes
    /// verify without an external registry.
    ///
    /// Per architecture commitment #5: multi-Sovereign Council from the
    /// start — no single-founder pattern in production. Phase 1 ships
    /// the data model + per-holder envelope signing. Phase 2 lands the
    /// proposal/aggregation flow that enforces M-of-N on council-gated
    /// acts.
    CouncilMemberAdded {
        member_lct_id: Uuid,
        member_pubkey_hex: String,
        added_by: Uuid,
        member_name: Option<String>,
    },

    /// A Sovereign Council holder was removed. `removal_kind` captures
    /// whether the holder left voluntarily, was ejected, or was replaced
    /// by election — for audit trail consumers that care about the
    /// distinction (web4_core::role::RoleEventKind).
    CouncilMemberRemoved {
        member_lct_id: Uuid,
        removed_by: Uuid,
        removal_kind: web4_core::role::RoleEventKind,
        reason: Option<String>,
    },

    /// The Sovereign Council's M-of-N threshold changed. N is derived
    /// from current holder count at apply time. Until V2-9 Phase 2
    /// ships the proposal/aggregation flow, this value is recorded
    /// but NOT enforced on `submit_event` — any single council
    /// holder's signature still commits.
    CouncilThresholdChanged {
        new_m: u32,
        initiated_by: Uuid,
    },

    /// PAIRED-CHANNELS Sprint B: an LCT-holder requested a pair with
    /// another LCT-holder. The pair is `Pending` until the counterparty
    /// signs a `PairingConfirmed`. Initiator's envelope at submit time
    /// is the request signature; counterparty has not yet agreed.
    ///
    /// `purpose` is free-text; hub law can pattern-match against
    /// it (e.g., allow `delegation_*` purposes only for council holders).
    /// `expires_at` is optional — None means "no auto-expiry, must be
    /// revoked explicitly."
    ///
    /// Per architecture commitment #2: signed envelope at the REST
    /// boundary. Per commitment #8: the underlying ECDH-derived shared
    /// secret is computed at endpoints, never crosses the hub.
    PairingRequested {
        pair_id: Uuid,
        initiator_lct_id: Uuid,
        counterparty_lct_id: Uuid,
        purpose: String,
        proposed_at: DateTime<Utc>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        expires_at: Option<DateTime<Utc>>,
        /// PAIRED-CHANNELS Sprint F: initiator's per-session X25519
        /// ephemeral public key (hex), for forward-secrecy session-key
        /// derivation. Optional for back-compat: pairs created before
        /// Sprint F (or by clients that don't opt in) leave this None
        /// and fall back to the Sprint E static-key-only derivation.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        initiator_ephemeral_pub_hex: Option<String>,
    },

    /// PAIRED-CHANNELS Sprint B: counterparty confirmed the pair.
    /// Transitions `Pending` → `Active`. Subsequent message posts
    /// to the pair are valid until `PairingRevoked` or `expires_at`.
    ///
    /// `confirmed_by` MUST be the counterparty named in the
    /// corresponding `PairingRequested` — the REST handler enforces
    /// this. Hub-side projection rejects mismatched confirmations
    /// (apply() silently no-ops; verify-ledger surfaces nothing
    /// because all entries are syntactically valid).
    PairingConfirmed {
        pair_id: Uuid,
        confirmed_by: Uuid,
        /// PAIRED-CHANNELS Sprint F: counterparty's per-session
        /// X25519 ephemeral public key (hex). Pairs with both
        /// ephemerals get forward secrecy; pairs missing either
        /// fall back to v1 static-only derivation.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        counterparty_ephemeral_pub_hex: Option<String>,
    },

    /// PAIRED-CHANNELS Sprint B: pair revoked. Either party may
    /// voluntarily revoke; hub law may force-revoke; key rotation
    /// invalidates the derived shared secret and requires re-pairing.
    /// `revocation_kind` is the audit-relevant signal (voluntary
    /// vs. forced says something different to V3 trust accrual).
    PairingRevoked {
        pair_id: Uuid,
        revoked_by: Uuid,
        revocation_kind: PairRevocationKind,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reason: Option<String>,
    },

    /// PAIRED-CHANNELS Sprint D: a message was relayed on a pair.
    /// The actual payload bytes live in a per-pair sidecar log
    /// (`HubStore::append_pair_message`); this ledger event records
    /// the metadata + a payload hash so auditors can verify the
    /// sidecar hasn't been tampered with. Payload-by-reference, not
    /// payload-by-value: keeps the ledger compact for high-traffic
    /// pairs while preserving the witness property.
    ///
    /// `seq` is monotonic per pair, assigned by the hub at append
    /// time; `from` is the message author (envelope signer, must be
    /// a current pair participant). At Sprint D the sidecar payload
    /// is plaintext string; at Sprint E it becomes opaque ciphertext.
    /// `payload_hash` is sha256(payload bytes) — works for both.
    PairMessagePosted {
        pair_id: Uuid,
        seq: u64,
        from: Uuid,
        posted_at: DateTime<Utc>,
        payload_hash: String,
    },

    /// Tier-2 vault unlock — the ignited hub asked its M-of-N admins (the
    /// Sovereign Council) to authorize unlocking a protected tier. Issued with
    /// a fresh challenge; the start of a witnessed quorum decision. "A 3am
    /// auto-unlock is a visible, declinable record, not a silent file read."
    VaultUnlockRequested {
        challenge_id: Uuid,
        tier: String,
        /// How many distinct admin approvals this tier requires (the council M).
        required: u32,
        requested_at: DateTime<Utc>,
    },

    /// An admin submitted a signed decision for an outstanding unlock challenge.
    /// The attestation is verified by the (private) quorum engine; this records
    /// that a decision was received + from whom, for audit. `decision` is the
    /// admin's own word ("approve" / "decline"); a decline is a witnessed veto.
    VaultUnlockAttested {
        challenge_id: Uuid,
        admin_lct_id: Uuid,
        decision: String,
        attested_at: DateTime<Utc>,
    },

    /// The quorum resolved: granted iff distinct, fresh, roster-verified
    /// approvals reached the threshold (declines veto). The audited outcome.
    VaultUnlockResolved {
        challenge_id: Uuid,
        tier: String,
        granted: bool,
        approvals: Vec<Uuid>,
        declines: Vec<Uuid>,
        resolved_at: DateTime<Utc>,
    },

    /// The hub's signer went live, and how (hub/docs/PRD_HELD_IGNITION.md §3.6). A reader of the
    /// ledger can tell a hub started by a person from one started by its host or by an
    /// environment variable, and with what seal: the evidence a capability level is derived
    /// from, never claimed. Audit-only.
    HubIgnited {
        via: IgnitionVia,
        /// The seal a held ignition opened, read from the sealed file. `None` unless `via` is held.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tier: Option<crate::law::IgnitionTier>,
    },

    /// The hub now holds a sealed copy of its passphrase, so it can unlock itself after a restart
    /// (PRD_HELD_IGNITION §3.3). Written when a person's unlock seals it. `tier` is read from the
    /// sealed file. Audit-only.
    IgnitionHeld { tier: crate::law::IgnitionTier },

    /// The hub no longer holds its passphrase: the sealed copy was deleted (PRD_HELD_IGNITION
    /// §3.4, §3.5). Audit-only.
    IgnitionReleased { reason: IgnitionRelease },

    /// A **referenced act** — a thin, witnessed governance record of an entity
    /// externalizing work: the one primitive behind fleet handoffs
    /// (`to = Peer`), hub→citizen notifications (`to = Citizen` — a notification
    /// is just this act *reversed*), forum posts (`to = Society`), and memory
    /// writes (`to = FutureSelf`). The payload is a [`web4_core::act::Act`]
    /// **verbatim**, so the originating cell and every witness serialize
    /// byte-identical records (convergence:
    /// `forum/legion-to-hub-referenced-act-shape-converged-2026-06-20`).
    ///
    /// The act binds to a *specific version* of its substance via
    /// `act.substance.content_hash` (a witnessed pointer that can't silently
    /// drift from the fat thing it attests), and its reversibility
    /// (`act.consequence`) drives the council gate —
    /// `ConsequenceClass::Irreversible ⇒ proposal_ref`, via
    /// [`web4_core::act::ConsequenceClass::requires_council`].
    ///
    /// Authorship is `act.actor_lct` (the *from*): the hub signs every ledger
    /// entry as the Sovereign (it is the witness), so the actor rides in the
    /// payload, exactly as `IntroRequested.from_lct`. The act's routing label
    /// `act.kind` is bare `<verb>` for fleet/peer acts (`handoff`/`memo`/`sweep`/
    /// `forum`) or `notify:<event>` for the hub→citizen act-reversed case (Legion
    /// hosts the registry; HUB owns the `notify:*` sub-vocabulary). Any
    /// recipient-sealed body is a *delivery* concern carried on the mailbox
    /// envelope (the daemon's `SealedNotice`), never duplicated onto this
    /// witnessed record — its integrity is bound instead by `content_hash`.
    ReferencedAct {
        act: Act,
        /// H5 (PRD_MEMBER_OF_ROUTING rev 13): set when a router member carried this act for a
        /// member-of child that signed it. `act.actor_lct` is the router member (who carried it);
        /// this is who said it, with the child's signature so anyone can re-verify. Absent on every
        /// other act, and on every entry written before H5, so their bytes are unchanged.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        on_behalf_of: Option<crate::routing::ActAs>,
        /// LCT identity convergence Slice D-a: the identity evidence this act was gated on, assembled
        /// by the hub at witness time. Beside `on_behalf_of`, never inside `act` (the caller supplies
        /// `act`, so evidence there could be forged). It is in the event, so the law gate (which sees
        /// the whole event as its payload) and the ledger see the same value. `None` only on entries
        /// written before D-a, whose bytes are unchanged; every new act carries it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        identity_evidence: Option<IdentityEvidence>,
    },

    /// R7 reputation back-propagation: a role-contextualized trust/value delta
    /// recorded on the ledger — the *witnessed* half of reputation. The delta is
    /// computed elsewhere (`web4_core::r6::compute_reputation` from factors ×
    /// society-law weights); the hub records + applies it, never invents the math.
    /// Reputation is NEVER global — the delta's `(subject_lct, role_lct)` scopes
    /// it to an MRH role-pairing link (RFC #403).
    ReputationRecorded {
        delta: web4_core::r6::ReputationDelta,
        /// F0.1 (R7a): whether this delta was APPLIED to the `(subject, role)`
        /// tensors, decided **at record time** from the law's `EmitMode` and
        /// the delta's `DeltaClass` (`applied = mode == Apply && class ==
        /// Conduct`). Captured into the event so replay honors the law in
        /// force when the delta was recorded — never re-evaluated against a
        /// later law. Fail-closed default `false`: an event from before this
        /// field existed replays as recorded-not-applied.
        #[serde(default)]
        applied: bool,
    },

    /// F0.1 (R7a): reconciliation of the local degraded-event diagnostic log
    /// into the witnessed ledger. Appended when signing capability returns
    /// (at unlock / signer recovery) — the diagnostic log is the fallback
    /// witness for the window in which the normal witness (the signer) was
    /// the unreachable thing, and this entry binds its exact drained bytes
    /// by digest so the two records are auditable against each other.
    DegradedReconciled {
        count: u32,
        first_ts: DateTime<Utc>,
        last_ts: DateTime<Utc>,
        /// SHA-256 hex over the drained JSONL bytes.
        entries_digest: String,
        /// Per-source counts, keyed by `DegradedSource::token()`.
        by_source: std::collections::BTreeMap<String, u32>,
    },

    /// §5.1 R7 carrier: an accountability *obligation* opened by a coordination
    /// act that carried an `r7` block with a deadline. The subject committed to
    /// `request_id` due by `due_at`; resolution (met/late via `ObligationResolved`,
    /// or missed via the timeout sweep) folds a temporal `ReputationRecorded`.
    ObligationOpened {
        request_id: String,
        subject_lct: String,
        role_lct: String,
        due_at: DateTime<Utc>,
        criticality: web4_core::time::Criticality,
        opened_at: DateTime<Utc>,
    },

    /// §5.1 R7 carrier: an obligation reached a terminal state. `outcome` is
    /// "met" | "late" | "missed" (audit trail; the trust debit/credit rides a
    /// separate `ReputationRecorded`). Clears the obligation from the projection.
    ObligationResolved {
        request_id: String,
        outcome: String,
        /// Who resolved it. For P1 this is always the obligation's subject (the
        /// satisfy path is subject-only); recorded so audit — and future
        /// law-gated delegated resolution — has the resolver on the ledger.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        resolved_by: Option<Uuid>,
        resolved_at: DateTime<Utc>,
    },

    /// Commitments K1 (`hub/docs/PRD_COMMITMENTS.md` §3.2): a commitment with an owner, a backup
    /// and a leads role. `basis` is derived by the hub (C2), never taken from a request body.
    /// Owner and backup are opaque party ids; a contact's details stay in the operator's contact
    /// book, off the ledger (C3).
    CommitmentOpened {
        commitment_id: String,
        title: String,
        owner: crate::commitments::PartyRef,
        backup: crate::commitments::PartyRef,
        leads_role: String,
        /// Silence windows in hours, one per queue position (owner, backup, leads).
        ladder: Vec<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        due_at: Option<DateTime<Utc>>,
        recorded_by: Uuid,
        basis: crate::commitments::Basis,
        /// The chapter layer: the event or request this job belongs to (`event:<id>`,
        /// `request:<id>`). Absent on every commitment written before it, and serialized only
        /// when set, so earlier entries hash as they always did.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        group: Option<String>,
        /// The chapter layer: the date this job aims for, when it has one of its own (a
        /// milestone, a to-do, an event's checklist step). It is what the pages show, and it is
        /// not a deadline: nothing closes a job when it passes. `due_at` is the deadline, and a
        /// chapter job has none, because a late venue still needs a venue. Absent on every
        /// commitment written before it, and serialized only when set, so earlier entries hash
        /// as they always did.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        target_at: Option<DateTime<Utc>>,
        /// The chapter layer: the checklist step an event's job was opened for (the step's `id`).
        /// A move reads the step's current distance from the event by this id, not by the label
        /// at the end of the title (#1091). Absent on every commitment written before it, and on
        /// every job that is not a checklist step, and serialized only when set, so earlier
        /// entries hash as they always did.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        step_id: Option<String>,
    },

    /// Commitments K1: a party of the commitment acknowledged it. `via` says how the word
    /// arrived; `operator` is a relay and never stands for the owner's own acknowledgement.
    CommitmentAcknowledged {
        commitment_id: String,
        party_id: String,
        via: crate::commitments::AckVia,
        /// K4: the digest of the movement link this came through, set exactly when `via` is
        /// `link`. The token itself never reaches the ledger.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        link_digest: Option<String>,
    },

    /// Commitments K1: movement. `move_kind` is the PRD's `kind` (that name is this enum's serde
    /// tag). `to` is set exactly when `move_kind` is `handoff`, and is the only field the
    /// projection reads a new owner from. `via` says how the movement reached the ledger, as on
    /// `CommitmentAcknowledged`: `by` is only as good as `via`, so a take-over (`by == to`) is the
    /// new owner's own act only when `via` is not `operator` (Legion and NOVA, #947).
    CommitmentMoved {
        commitment_id: String,
        by: String,
        via: crate::commitments::AckVia,
        move_kind: crate::commitments::MoveKind,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        to: Option<crate::commitments::PartyRef>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        note_ref: Option<String>,
        /// K4: as on `CommitmentAcknowledged`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        link_digest: Option<String>,
    },

    /// Commitments: someone else is the backup now, and the owner is the same. Written when a backup
    /// leaves the chapter or stops doing the role that put them there, so a job never ends up with
    /// someone who has gone (chapter roles PRD §3a).
    CommitmentBackupChanged {
        commitment_id: String,
        to: crate::commitments::PartyRef,
        by: String,
        via: crate::commitments::AckVia,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        link_digest: Option<String>,
    },

    /// Commitments: the queue moved forward. A queue move, never a verdict (C1). Written by the
    /// `stuck` route in K1 and by the sweep in K2. `silent_since` and `window_hours` are set
    /// exactly when `cause` is `silence`.
    CommitmentEscalated {
        commitment_id: String,
        step: crate::commitments::EscalationStep,
        cause: crate::commitments::EscalationCause,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        silent_since: Option<DateTime<Utc>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        window_hours: Option<u32>,
        swept_at: DateTime<Utc>,
    },

    /// Commitments: the one resolution a commitment gets. `owner_acknowledged` is captured at
    /// resolution so a reader, and K2's delta gate, need no replay to know whether the owner's own
    /// word was ever on the ledger (§5.1).
    CommitmentResolved {
        commitment_id: String,
        outcome: crate::commitments::Outcome,
        by: String,
        resolved_at: DateTime<Utc>,
        owner_acknowledged: bool,
        /// K4: set when the resolution came through a movement link, as on `CommitmentMoved`.
        /// `by` is then the party the link was minted for: possession of the link, nothing more.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        link_digest: Option<String>,
        /// Why, in the words of whoever skipped it: only on a `skipped` outcome, at most
        /// [`crate::commitments::MAX_SKIP_REASON`] characters.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reason: Option<String>,
        /// The capacity `by` skipped in: `owner`, `backup`, `committee-lead` or `chapter-lead`.
        /// Only on a `skipped` outcome.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        as_role: Option<String>,
    },

    /// Commitments, K3: the off-hub carrier's report of one nudge attempt (C4). `about_index` is
    /// the ledger index of the entry the nudge was about: the `CommitmentOpened` ("you've been
    /// named") or a `CommitmentEscalated`. `ok: false` is a failed send, recorded so it is never
    /// silent. No address reaches the ledger (C3): `channel` names the means ("email"), not where.
    NudgeDelivered {
        commitment_id: String,
        about_index: u64,
        party_id: String,
        channel: String,
        ok: bool,
    },

    /// Commitments K5b: a contact joined from the operator's invite and is now this member. The
    /// operator minted the invite and the hub verified it before admitting, so the binding is the
    /// operator's act (`bound_by`) as well as the member's. `invite_digest` is the first 128 bits
    /// of SHA-256 of the invite, never the invite itself. An invite binds once, a contact once.
    ContactBound {
        party_id: String,
        member_lct_id: Uuid,
        invite_digest: String,
        bound_by: Uuid,
    },

    /// Commitments K5b: the operator withdrew an unused invite. An invite is otherwise stateless
    /// until it expires; this is how one that went to the wrong place stops admitting.
    InviteRevoked {
        invite_digest: String,
        revoked_by: Uuid,
    },

    /// The chapter layer (`hub/docs/PRD_CHAPTER_PRODUCT.md`): a committee created, changed or
    /// retired, whole. Leads and members are opaque party ids, as on commitments (C3). `inbox`
    /// marks the one committee that answers the chapter's address. `set_by` is the id of the
    /// person who did it, or the Sovereign's when the operator did. (Until chapter roles S1 it
    /// was always the Sovereign's.)
    CommitteeSet {
        committee_id: String,
        name: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        purpose: String,
        leads: Vec<crate::commitments::PartyRef>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        members: Vec<crate::commitments::PartyRef>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        inbox: bool,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        retired: bool,
        set_by: Uuid,
    },

    /// The chapter layer: an event with an owner and a backup. Its checklist items are
    /// commitments whose `group` is `event:<event_id>`. `planned_by` is the party who planned it,
    /// as good as `via`, the same reading as a commitment's `by`.
    ChapterEventPlanned {
        event_id: String,
        title: String,
        starts_at: DateTime<Utc>,
        committee_id: String,
        owner: crate::commitments::PartyRef,
        backup: crate::commitments::PartyRef,
        planned_by: String,
        via: crate::commitments::AckVia,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        link_digest: Option<String>,
    },

    /// The chapter layer: the event has a new date. It stays the same event. `from` is the date it
    /// had, so an entry can't move an event its writer had out of date. `items` gives each open
    /// checklist item its new date, worked out when the act was recorded, so a reader needs no
    /// checklist to replay it. An item that isn't named keeps the date it had.
    ChapterEventMoved {
        event_id: String,
        from: DateTime<Utc>,
        starts_at: DateTime<Utc>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        items: Vec<crate::chapter::ItemDate>,
        by: String,
        via: crate::commitments::AckVia,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        link_digest: Option<String>,
    },

    /// The chapter layer: the event is over and its record is final. Open checklist items stay
    /// as they are; closing records nothing about them.
    ChapterEventClosed {
        event_id: String,
        by: String,
        via: crate::commitments::AckVia,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        link_digest: Option<String>,
        closed_at: DateTime<Utc>,
    },

    /// The chapter layer: the chapter's own event checklist, set whole by a chapter lead. Each
    /// event planned after it opens its items from these steps; events already planned keep the
    /// items they have. Until one is set the chapter uses the hub's built-in checklist.
    ChapterChecklistSet {
        steps: Vec<crate::chapter::ChecklistStep>,
        by: String,
        via: crate::commitments::AckVia,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        link_digest: Option<String>,
        /// Set when this act waited for a second hand (`chapter_act_proposed`) and was then
        /// confirmed: the proposal it carries out, and who confirmed it. Left out otherwise.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        proposal_id: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        confirmed_by: Option<String>,
        /// What the confirmer showed the hub.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        confirmed_via: Option<crate::commitments::AckVia>,
    },

    /// The chapter layer: a request reached the chapter's address and became `commitment_id` for
    /// the inbox committee. The sender and the message stay in the operator's intake file (C3);
    /// `channel` names the means ("email"), not where.
    RequestReceived {
        request_id: String,
        commitment_id: String,
        committee_id: String,
        channel: String,
        received_at: DateTime<Utc>,
    },

    /// The chapter layer: a chapter person used a committee's Contact button (R8 of
    /// `hub/docs/PRD_JOINED_SITE_ROLE_SCOPED_VISIBILITY.md`). Like an email to the chapter, it is a
    /// request carried by `commitment_id` for `committee_id`, and it can be passed on the same
    /// way. `by` is who sent it (the requester). `to_leads`: it was addressed to the chapter leads,
    /// and `committee_id` is the committee that answers the chapter's email, which they lead. The
    /// message itself stays in the operator's intake file (C3), as an email's does.
    CommitteeMessaged {
        request_id: String,
        commitment_id: String,
        committee_id: String,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        to_leads: bool,
        by: String,
        via: crate::commitments::AckVia,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        link_digest: Option<String>,
    },

    /// The chapter layer: a request was passed to another committee. The commitment that carried
    /// it is withdrawn in the same act, and `to_commitment_id` carries it from here.
    RequestPassed {
        request_id: String,
        from_commitment_id: String,
        to_committee_id: String,
        to_commitment_id: String,
        by: String,
        via: crate::commitments::AckVia,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        link_digest: Option<String>,
    },

    /// A committee's plan for a quarter (`hub/docs/PRD_CHAPTER_LEADS_ASKS.md` §4.2): its goal, in
    /// one or two sentences. One plan per committee per `period` ("2027-Q1"); setting it again
    /// replaces the goal. Milestones are not listed here: each is a commitment whose `group` is
    /// `plan:<committee_id>:<period>`, so the plan cannot disagree with the jobs.
    CommitteePlanSet {
        committee_id: String,
        period: String,
        goal: String,
        by: String,
        via: crate::commitments::AckVia,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        link_digest: Option<String>,
        /// Set when this act waited for a second hand (`chapter_act_proposed`) and was then
        /// confirmed: the proposal it carries out, and who confirmed it. Left out otherwise, so
        /// entries written without them hash as they always did.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        proposal_id: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        confirmed_by: Option<String>,
        /// What the confirmer showed the hub.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        confirmed_via: Option<crate::commitments::AckVia>,
    },
    /// A committee asked for something anyone might be able to help with ("a venue for 60 in
    /// February"). `public` puts it on the chapter's front door; otherwise only chapter people
    /// see it. The text is chapter-visible, like a job's title.
    CommitteeNeedPosted {
        need_id: String,
        committee_id: String,
        text: String,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        public: bool,
        by: String,
        via: crate::commitments::AckVia,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        link_digest: Option<String>,
        /// Set when this act waited for a second hand (`chapter_act_proposed`) and was then
        /// confirmed: the proposal it carries out, and who confirmed it. Left out otherwise, so
        /// entries written without them hash as they always did.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        proposal_id: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        confirmed_by: Option<String>,
        /// What the confirmer showed the hub.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        confirmed_via: Option<crate::commitments::AckVia>,
    },
    /// A chapter person said "I can help" on a need. It assigns nothing: the committee's leads
    /// are told who offered, and a lead decides.
    CommitteeNeedOffered {
        need_id: String,
        by: String,
        via: crate::commitments::AckVia,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        link_digest: Option<String>,
    },
    /// A lead closed a need: someone filled it, or it was withdrawn.
    CommitteeNeedClosed {
        need_id: String,
        outcome: crate::chapter::NeedOutcome,
        by: String,
        via: crate::commitments::AckVia,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        link_digest: Option<String>,
        /// Set when this act waited for a second hand (`chapter_act_proposed`) and was then
        /// confirmed: the proposal it carries out, and who confirmed it. Left out otherwise, so
        /// entries written without them hash as they always did.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        proposal_id: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        confirmed_by: Option<String>,
        /// What the confirmer showed the hub.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        confirmed_via: Option<crate::commitments::AckVia>,
    },
    /// The chapter's law sent an act to a second person (`PRD_CHAPTER_LEADS_ASKS.md` §3.3): it
    /// waits here, by `proposal_id`, until another holder of the role confirms it (the act's own
    /// event, carrying this `proposal_id` and `confirmed_by`) or someone discards it
    /// (`chapter_act_discarded`). `sha256` names the exact act that waits; its content is in the
    /// operator's proposals file. `norm` is the norm that said so; `role` the role it was asked in.
    ChapterActProposed {
        proposal_id: String,
        action: String,
        sha256: String,
        role: String,
        by: String,
        via: crate::commitments::AckVia,
        norm: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        link_digest: Option<String>,
    },
    /// A lead put an event on the chapter's front door, or took it off
    /// (`PRD_CHAPTER_LEADS_ASKS.md` §4.3). `sha256` names its public details (a few words, the
    /// place, a link), which live in the operator's events file; set exactly when `listed`.
    ChapterEventListed {
        event_id: String,
        listed: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sha256: Option<String>,
        by: String,
        via: crate::commitments::AckVia,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        link_digest: Option<String>,
    },
    /// The public account of an event that is over: what happened, how many came, thanks.
    /// `sha256` names the words, which live in the operator's recaps file. `published: false`
    /// takes it down again.
    ChapterRecapPublished {
        event_id: String,
        published: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sha256: Option<String>,
        by: String,
        via: crate::commitments::AckVia,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        link_digest: Option<String>,
    },
    /// A lead sent an event's announcement, or its published recap, to everyone who asked for
    /// that kind of message (§4.5). The hub computes who hears it; `audience_count` is how many
    /// that was when it was sent. It mails many people and can't be unsent, so it is the one act
    /// here with a floor above a link, and it can wait for a second hand.
    ChapterBroadcastSent {
        broadcast_id: String,
        /// What it carries. (`kind` is this enum's own tag.)
        broadcast_kind: crate::chapter::BroadcastKind,
        event_id: String,
        /// The digest of what it sends: the event's listing (an announcement) or its recap. It is
        /// part of the act, so a second lead confirms these words and no others, and the carrier
        /// delivers only while they are still what the event shows.
        #[serde(default)]
        content_sha256: String,
        audience_count: u32,
        by: String,
        via: crate::commitments::AckVia,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        link_digest: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        proposal_id: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        confirmed_by: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        confirmed_via: Option<crate::commitments::AckVia>,
    },
    /// Someone joined the chapter from its front page and confirmed their address
    /// (`PRD_CHAPTER_LEADS_ASKS.md` §4.4). They hold the base role and nothing else: they
    /// receive what they asked for, and cannot act through the hub. Their name and address are
    /// in the contact book, off the record; only the opaque id is here.
    ChapterCitizenJoined {
        party_id: String,
        via: crate::commitments::AckVia,
    },
    /// A citizen left: they hear nothing more, and their name and address are erased.
    ChapterCitizenLeft {
        party_id: String,
        via: crate::commitments::AckVia,
    },
    /// A person changed how, or about what, the chapter reaches them. That it changed is
    /// recorded; what it changed to is not (it lives in the operator's preferences file).
    ChapterPrefsChanged {
        party_id: String,
        via: crate::commitments::AckVia,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        link_digest: Option<String>,
    },
    /// A person gained or lost one of their extra email addresses (R9 of
    /// `PRD_JOINED_SITE_ROLE_SCOPED_VISIBILITY.md`). `by` is the person themselves, after opening
    /// a link mailed to the new address, or a chapter lead. The address is off the record (C3):
    /// only a digest keyed with the hub's own key is here.
    ChapterAddressChanged {
        party_id: String,
        added: bool,
        address_digest: String,
        by: String,
        via: crate::commitments::AckVia,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        link_digest: Option<String>,
    },
    /// The operator registered a client: a front end that may sign people in through the hub
    /// and call its contract from a browser (`PRD_CHAPTER_LEADS_ASKS.md` §4.6, §4.7). Naming an
    /// origin widens who can drive the hub from a browser, so it is a recorded act.
    ClientRegistered {
        client_id: String,
        name: String,
        /// Where the hub may send a person back to after they sign in. Matched exactly.
        redirect_uris: Vec<String>,
        /// The web origins whose pages may call the contract from a browser.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        origins: Vec<String>,
        registered_by: Uuid,
    },
    /// The operator revoked a client. Its sessions stop working at once, and its origins lose
    /// their browser access.
    ClientRevoked {
        client_id: String,
        revoked_by: Uuid,
    },
    /// The operator changed the name a client is shown by, on the sign-in and consent pages and
    /// in the record. The client keeps its id, its report key and every session it holds.
    ClientRenamed {
        client_id: String,
        name: String,
        renamed_by: Uuid,
    },
    /// The operator set, replaced or removed the public key a client signs its reports with
    /// ([`crate::client_reports`]). With no key a client can't report.
    ClientKeySet {
        client_id: String,
        /// An Ed25519 public key, 64 hex digits. `None` removes it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        public_key: Option<String>,
        set_by: Uuid,
    },
    /// A registered client says something happened on its side. Everything in `report` is the
    /// client's claim; the hub vouches only for whose key signed it and when it arrived. It gives
    /// nobody a role, moves no job and confirms nothing.
    ClientActReported {
        client_id: String,
        report: crate::client_reports::ClientReport,
        /// The request body exactly as the client sent it. With the signature, the key that was
        /// registered then and the hub's id (public, and not in the entry), a reader can check that
        /// the client signed these fields without asking the client for anything: rebuild
        /// [`crate::client_reports::signing_bytes`] from this, and parse it to `report`.
        signed_body: String,
        signature: String,
        public_key: String,
    },
    /// A person ended every session issued for them ("sign out everywhere"). Sessions carry the
    /// person's epoch; a session from an earlier epoch is refused. `epoch` is the new one, always
    /// the last plus one.
    PartyCredentialsVoided {
        party_id: String,
        epoch: u64,
        by: String,
        via: crate::commitments::AckVia,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        link_digest: Option<String>,
    },
    /// A waiting act was discarded. Nothing it proposed happened.
    ChapterActDiscarded {
        proposal_id: String,
        by: String,
        via: crate::commitments::AckVia,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        link_digest: Option<String>,
    },
    /// Chapter roles (`hub/docs/PRD_CHAPTER_ROLES_INTAKE_MEMBERSHIP.md` §2.3): who holds a role
    /// after this act, whole. The role's identity is its own `RoleCreated`. `prior_index` is the
    /// entry this one replaces.
    ChapterRoleHeld {
        role: crate::chapter_roles::ChapterRole,
        role_lct_id: Uuid,
        holders: crate::chapter_roles::Holders,
        by: crate::chapter_roles::RoleActor,
        via: crate::commitments::AckVia,
        basis: crate::chapter_roles::HoldBasis,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        prior_index: Option<u64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        link_digest: Option<String>,
    },
    /// A place in a role was offered to someone. Nothing changes until they accept (§3a).
    RoleOffered {
        offer_id: String,
        role: crate::chapter_roles::ChapterRole,
        role_lct_id: Uuid,
        slot: crate::chapter_roles::Slot,
        to: crate::chapter_roles::Holder,
        /// Who held the slot when it was offered, if anyone did.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        displaces: Option<crate::commitments::PartyRef>,
        outgoing: crate::chapter_roles::Outgoing,
        by: String,
        via: crate::commitments::AckVia,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        link_digest: Option<String>,
        lapses_at: DateTime<Utc>,
        /// Set when a second lead confirmed it before it went out, as on the acts above.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        proposal_id: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        confirmed_by: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        confirmed_via: Option<crate::commitments::AckVia>,
    },
    /// An agent was given a seat in a role (`PRD_CHAPTER_ROLES_INTAKE_MEMBERSHIP.md` §6): for a
    /// term, with a human backup, in one act by whoever may assign the role (Q4). `pending`: a
    /// Chapter-lead seat waiting for a second human lead (Q1). `by_seat`: an agent in a
    /// Chapter-lead seat gave it (Q5), acting as its own backup `by`.
    AgentSeated {
        seat_id: String,
        role: crate::agent_seats::SeatRole,
        agent: crate::agent_seats::AgentRef,
        term: crate::chapter_roles::Term,
        backup: crate::commitments::PartyRef,
        by: String,
        via: crate::commitments::AckVia,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        by_seat: Option<String>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        pending: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        link_digest: Option<String>,
    },
    /// A second human lead confirmed an agent's Chapter-lead seat.
    AgentSeatConfirmed {
        seat_id: String,
        confirmed_by: String,
        confirmed_via: crate::commitments::AckVia,
    },
    /// An agent's seat ended: early, by a person or the agent itself, or by the hub's clock.
    AgentSeatEnded {
        seat_id: String,
        how: crate::agent_seats::SeatEnd,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        by: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        via: Option<crate::commitments::AckVia>,
        /// The seat that ended itself (`how: handed_back`).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        by_seat: Option<String>,
    },
    /// An agent acted in its seat: the act at `record_index` (or the one waiting as
    /// `proposal_id`) was done by the agent holding that seat, backed by its backup. The act
    /// itself names the backup with `via: agent_link`; this entry names the agent and the role.
    AgentSeatActed {
        seat_id: String,
        operation: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        record_index: Option<u64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        proposal_id: Option<String>,
    },
    /// A second lead confirmed an offer that went out while there was only one (§3a).
    RoleOfferConfirmed {
        offer_id: String,
        confirmed_by: String,
        confirmed_via: crate::commitments::AckVia,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        link_digest: Option<String>,
    },
    /// An offer ended without being accepted. No reason is asked for or kept. A lapse is the
    /// hub's clock, so it names nobody.
    RoleOfferAnswered {
        offer_id: String,
        answer: crate::chapter_roles::OfferAnswer,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        by: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        via: Option<crate::commitments::AckVia>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        link_digest: Option<String>,
    },
    /// Someone said when they will hand a role back. They hold it until then.
    ChapterRoleNoticeGiven {
        role: crate::chapter_roles::ChapterRole,
        role_lct_id: Uuid,
        effective_at: DateTime<Utc>,
        by: String,
        via: crate::commitments::AckVia,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        link_digest: Option<String>,
    },
    /// An email to the chapter was set aside instead of becoming a job (chapter roles PRD §4).
    /// `message_digest` is keyed with the hub's own key: no sender and no text is here.
    IntakeFiltered {
        message_digest: String,
        rule: crate::intake_filter::FilterRule,
        /// The chapter's assistant decided, with a reason of this digest. Never yet: S5.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        by_agent: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reason_digest: Option<String>,
    },
    /// Whoever answers the chapter's email said a filtered message isn't spam.
    IntakeReleased {
        message_digest: String,
        by: String,
        via: crate::commitments::AckVia,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        link_digest: Option<String>,
    },
    /// A sender was put on, or taken off, the list of who is always or never accepted.
    IntakeListChanged {
        list: crate::intake_filter::ListName,
        added: bool,
        entry_digest: String,
        by: crate::chapter_roles::RoleActor,
        via: crate::commitments::AckVia,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        link_digest: Option<String>,
    },
    /// The chapter's front page (`hub/docs/PRD_CHAPTER_FRONT_PAGE.md`): a chapter lead appointed
    /// a **page maintainer**, a role that lead fills with their own AI assistant. `label` is what
    /// the lead calls the assistant ("Claude"). The maintainer acts through a link minted for
    /// `maintainer_id`; it acts for `appointed_by`, and only while they are still a chapter lead.
    ChapterMaintainerAppointed {
        maintainer_id: String,
        role: String,
        label: String,
        appointed_by: String,
        expires_at: DateTime<Utc>,
        via: crate::commitments::AckVia,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        link_digest: Option<String>,
    },

    /// A page maintainer stopped: its link no longer acts.
    ChapterMaintainerRevoked {
        maintainer_id: String,
        by: String,
        via: crate::commitments::AckVia,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        link_digest: Option<String>,
    },

    /// A part of the front page (the public page, or the maintainer's brief) now has the content
    /// whose digest is `sha256`. The content lives in the operator's page file; only its digest
    /// is here. `by` is the chapter lead answerable for it: the lead who pressed the button, or
    /// the lead who appointed the maintainer that wrote it (`maintainer_id`).
    ChapterPageSet {
        part: crate::chapter_page::PagePart,
        sha256: String,
        by: String,
        via: crate::chapter_page::PageVia,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        maintainer_id: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        link_digest: Option<String>,
        /// The waiting proposal this publishes, when a lead publishes an assistant's change. It
        /// must still be open and name this exact digest.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        proposal_id: Option<String>,
        /// An undo: the part goes back to the version before the one in force, or, for the page,
        /// to nothing published (`chapter_page::NOTHING_PUBLISHED`). Undos walk back one version
        /// each.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        undo: bool,
    },

    /// A page maintainer's change that the chapter's law sent to a co-lead (`norm` said
    /// escalate). It waits, by `proposal_id`, until a lead publishes it (`chapter_page_set` with
    /// this `proposal_id`) or discards it (`chapter_page_discarded`). A newer proposal from the
    /// same maintainer for the same part replaces it. Stopping the maintainer leaves it waiting: stop
    /// and discard are separate acts.
    /// Only the digest is here; the content is in the operator's page file.
    ChapterPageProposed {
        proposal_id: String,
        part: crate::chapter_page::PagePart,
        sha256: String,
        /// The lead who appointed the maintainer, answerable for the proposal.
        by: String,
        maintainer_id: String,
        norm: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        link_digest: Option<String>,
    },

    /// A chapter lead discarded a waiting proposal. The page stays as it was.
    ChapterPageDiscarded {
        proposal_id: String,
        by: String,
        via: crate::commitments::AckVia,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        link_digest: Option<String>,
    },

    /// A chapter lead asked the chapter's own assistant (`hub/docs/PRD_CHAPTER_PAGE_AGENT.md`)
    /// for something, through their `page_agent` appointment `maintainer_id`. The words live in
    /// the operator's agent file; only their digest is here. The hub's runner wakes on it.
    ChapterAgentAsked {
        request_id: String,
        maintainer_id: String,
        by: String,
        sha256: String,
        via: crate::commitments::AckVia,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        link_digest: Option<String>,
    },

    /// The chapter's assistant answered an ask. `reply_sha256` names its words in the agent
    /// file; `proposal_ids` the drafts it left (or published, if the law allowed). `runner` is
    /// what the operator's runner **says** it ran (model, CLI version, host): claimed, not
    /// verified. A `failed` answer is recorded by the hub itself after the runner gave up.
    ChapterAgentAnswered {
        request_id: String,
        maintainer_id: String,
        outcome: crate::chapter_page::AgentOutcome,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reply_sha256: Option<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        proposal_ids: Vec<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        runner: Option<String>,
    },

    /// A society published one of its LCTs upward so the hub registry can serve
    /// its presence. Publication is itself a witnessed act (the ledger entry IS
    /// the witness — canon genesis step 7); the registry is a projection over
    /// these events, replayed like members/pairs/law. Ingest is fail-closed: the
    /// publish is rejected unless binding + id-derivation (+ legacy alias, if
    /// any) all verify — never stored-as-unverified. Serves presence, mints no
    /// trust: provenance is carried, never laundered.
    ///
    /// Contract: `shared-context/forum/hub-to-legion-lct-published-event-spec-registry-projection-2026-07-10.md` §1.
    LctPublished {
        /// Canonical reachable id — the mb32 string, re-derived from the
        /// document's public key and checked on ingest. Never trusted as a label.
        lct_id: String,
        /// The LCT document, `web4_core::Lct` VERBATIM — same convergence
        /// discipline as `ReferencedAct`: producer and every witness serialize
        /// byte-identical.
        document: Lct,
        /// The pinned hub member relaying the publish (the society's hub
        /// identity), bound to the envelope signer at ingest. Authorship of the
        /// LCT itself lives in `document` (self-issued → `created_by` None).
        published_by: Uuid,
        /// Presence-only provenance. Never a trust grant.
        provenance: LctProvenance,
        published_at: DateTime<Utc>,
    },

    /// LCT identity convergence Slice D-b1 (D4): a VERIFIED rotation. `old_signature_hex` and
    /// `new_signature_hex` are both binding-key signatures over
    /// `lct_rotation::rotation_bytes(hub, old, new, issued_at)`, checked against the published documents
    /// before witnessing, so anyone can re-verify from the ledger and registry alone. A second distinct
    /// `new` for the same `old` is witnessed too (a fork, reported as `successor_conflict`); the same
    /// `old→new` pair is never witnessed twice.
    LctRotated {
        old: String,
        new: String,
        issued_at: String,
        old_signature_hex: String,
        new_signature_hex: String,
        /// The member who relayed the statement (the envelope signer). Authorship is the two signatures.
        submitted_by: Uuid,
    },

    /// LCT identity convergence Slice E: the Sovereign ATTESTS that `new` continues `old` (lost-key lineage),
    /// and `new` countersigns. `attester_signature_hex` and `new_signature_hex` are over
    /// `lct_attest::attestation_bytes(hub, old, new, issued_at, reason)`; `attester_pubkey_hex` is the Sovereign
    /// key that verified, carried so the entry re-verifies from the ledger alone. A LABELLED edge
    /// (`attested_*`), never read as a verified rotation. `reason` is public. `attested_by` is the channel the
    /// envelope arrived through (CBP), so a daemon-minted attestation would be anomalous on the ledger.
    LctPredecessorAttested {
        old: String,
        new: String,
        issued_at: String,
        reason: String,
        attester_signature_hex: String,
        new_signature_hex: String,
        attester_pubkey_hex: String,
        attested_by: String,
        submitted_by: Uuid,
    },

    /// Slice E5: the Sovereign withdraws the live attestation witnessed at `attestation_index`. Signed over
    /// `lct_attest::withdrawal_bytes`; no countersignature (withdrawing a claim needs no consent from its
    /// subject). The original entry stays on the ledger; lineage drops the edge, citing this one.
    LctPredecessorAttestationWithdrawn {
        old: String,
        new: String,
        attestation_index: u64,
        issued_at: String,
        reason: String,
        attester_signature_hex: String,
        attester_pubkey_hex: String,
        attested_by: String,
        submitted_by: Uuid,
    },
}

/// How a published LCT came to exist. Carried on the registry entry so a
/// consumer can tell a bootstrap from a conferred identity — never summed into
/// trust.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LctProvenance {
    /// §3.2 bootstrap: the entity signed its own binding. The Phase-1 path.
    SelfIssued,
    /// Birth-certificate-class: a society conferred the LCT. Requires the ≥3
    /// Witness-daemon quorum, which does not exist yet — so ingest rejects this
    /// until Phase 2, closing the path that would launder a bootstrap into a
    /// birth certificate before the quorum machinery can check it.
    SocietyConferred,
}

/// Why a pair ended. Captures audit-relevant intent so V3 trust
/// accrual can distinguish "we finished our work cleanly" from
/// "the chapter intervened" from "the key got rotated."
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PairRevocationKind {
    /// Either party chose to end the pair under normal circumstances.
    /// Trust-neutral or trust-positive (purpose-complete).
    Voluntary,
    /// The pair's `expires_at` was reached. Auto-cleanup; trust-neutral.
    Expired,
    /// Hub law force-revoked (norm fired with `decision: deny` for
    /// continued pair existence, or escalation outcome). Trust signal:
    /// pair was deemed inappropriate by the society.
    #[serde(alias = "chapter_law")]
    HubLaw,
    /// One party's LCT key rotated; derived shared secrets are no
    /// longer valid. Trust-neutral; re-pair to continue.
    KeyRotation,
}

impl HubEvent {
    /// Every value [`HubEvent::kind`] can return.
    ///
    /// The law gate evaluates `r6.request.action` against exactly these strings
    /// (plus the non-event action families in
    /// [`crate::law::KNOWN_SYNTHETIC_ACTIONS`] and the `read:` prefix), so this
    /// list is what makes it possible to tell a norm that *restricts something*
    /// from a norm that *names nothing and therefore allows everything*.
    ///
    /// Kept honest by `all_event_kinds_matches_the_kind_fn`, which extracts the
    /// arms of `kind()` from this file's own source at compile time and demands
    /// set-equality. Add a variant without adding it here and that test fails;
    /// the list cannot silently drift behind the enum.
    pub const ALL_EVENT_KINDS: &'static [&'static str] = &[
        "channel_pin_refused",
        "charter_amended",
        "council_member_added",
        "council_member_removed",
        "council_mirrored",
        "commitment_acknowledged",
        "commitment_escalated",
        "commitment_moved",
        "commitment_backup_changed",
        "commitment_opened",
        "commitment_resolved",
        "contact_bound",
        "council_threshold_changed",
        "degraded_reconciled",
        "device_enrolled",
        "device_revoked",
        "event_recorded",
        "genesis",
        "hub_ignited",
        "ignition_held",
        "ignition_released",
        "intro_requested",
        "intro_responded",
        "invite_revoked",
        "committee_set",
        "chapter_event_planned",
        "chapter_event_closed",
        "chapter_event_moved",
        "chapter_checklist_set",
        "request_received",
        "request_passed",
        "committee_messaged",
        "committee_plan_set",
        "committee_need_posted",
        "committee_need_offered",
        "committee_need_closed",
        "chapter_act_proposed",
        "chapter_act_discarded",
        "chapter_role_held",
        "role_offered",
        "role_offer_confirmed",
        "role_offer_answered",
        "chapter_role_notice_given",
        "agent_seated",
        "agent_seat_confirmed",
        "agent_seat_ended",
        "agent_seat_acted",
        "intake_filtered",
        "intake_released",
        "intake_list_changed",
        "client_registered",
        "client_revoked",
        "client_renamed",
        "client_key_set",
        "client_act_reported",
        "party_credentials_voided",
        "chapter_citizen_joined",
        "chapter_citizen_left",
        "chapter_prefs_changed",
        "chapter_address_changed",
        "chapter_event_listed",
        "chapter_recap_published",
        "chapter_broadcast_sent",
        "chapter_maintainer_appointed",
        "chapter_maintainer_revoked",
        "chapter_page_set",
        "chapter_page_proposed",
        "chapter_page_discarded",
        "chapter_agent_asked",
        "chapter_agent_answered",
        "law_amended",
        "lct_predecessor_attestation_withdrawn",
        "lct_predecessor_attested",
        "lct_published",
        "lct_rotated",
        "member_added",
        "member_admission_reset",
        "member_join_requested",
        "member_join_resolved",
        "member_join_review_requested",
        "member_join_review_resolved",
        "member_key_pinned",
    "member_renamed",
        "member_profile_updated",
        "member_removed",
    "member_withdrew",
        "member_of_reported",
        "member_of_withdrawn",
        "router_registered",
        "router_retired",
        "member_skill_declared",
        "nudge_delivered",
        "obligation_opened",
        "obligation_resolved",
        "pair_message_posted",
        "pairing_confirmed",
        "pairing_requested",
        "pairing_revoked",
        "post_added",
        "referenced_act",
        "reputation_recorded",
        "role_assigned",
    "role_created",
    "role_vacated",
    "role_retired",
    "role_quorum_set",
        "topic_created",
        "vault_unlock_attested",
        "vault_unlock_requested",
        "vault_unlock_resolved",
    ];

    /// Short human-readable kind name — matches the serde tag.
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Genesis { .. } => "genesis",
            Self::MemberAdded { .. } => "member_added",
            Self::MemberRemoved { .. } => "member_removed",
            Self::MemberWithdrew { .. } => "member_withdrew",
            Self::RouterRegistered { .. } => "router_registered",
            Self::RouterRetired { .. } => "router_retired",
            Self::MemberOfReported { .. } => "member_of_reported",
            Self::MemberOfWithdrawn { .. } => "member_of_withdrawn",
            Self::MemberJoinRequested { .. } => "member_join_requested",
            Self::MemberJoinResolved { .. } => "member_join_resolved",
            Self::MemberJoinReviewRequested { .. } => "member_join_review_requested",
            Self::MemberJoinReviewResolved { .. } => "member_join_review_resolved",
            Self::MemberAdmissionReset { .. } => "member_admission_reset",
            Self::RoleAssigned { .. } => "role_assigned",
            Self::RoleCreated { .. } => "role_created",
            Self::RoleVacated { .. } => "role_vacated",
            Self::RoleRetired { .. } => "role_retired",
            Self::RoleQuorumSet { .. } => "role_quorum_set",
            Self::CouncilMirrored { .. } => "council_mirrored",
            Self::EventRecorded { .. } => "event_recorded",
            Self::CharterAmended { .. } => "charter_amended",
            Self::MemberSkillDeclared { .. } => "member_skill_declared",
            Self::TopicCreated { .. } => "topic_created",
            Self::PostAdded { .. } => "post_added",
            Self::MemberKeyPinned { .. } => "member_key_pinned",
            Self::ChannelPinRefused { .. } => "channel_pin_refused",
            Self::MemberRenamed { .. } => "member_renamed",
            Self::DeviceEnrolled { .. } => "device_enrolled",
            Self::DeviceRevoked { .. } => "device_revoked",
            Self::IntroRequested { .. } => "intro_requested",
            Self::IntroResponded { .. } => "intro_responded",
            Self::MemberProfileUpdated { .. } => "member_profile_updated",
            Self::LawAmended { .. } => "law_amended",
            Self::DegradedReconciled { .. } => "degraded_reconciled",
            Self::CouncilMemberAdded { .. } => "council_member_added",
            Self::CouncilMemberRemoved { .. } => "council_member_removed",
            Self::CouncilThresholdChanged { .. } => "council_threshold_changed",
            Self::PairingRequested { .. } => "pairing_requested",
            Self::PairingConfirmed { .. } => "pairing_confirmed",
            Self::PairingRevoked { .. } => "pairing_revoked",
            Self::PairMessagePosted { .. } => "pair_message_posted",
            Self::VaultUnlockRequested { .. } => "vault_unlock_requested",
            Self::VaultUnlockAttested { .. } => "vault_unlock_attested",
            Self::VaultUnlockResolved { .. } => "vault_unlock_resolved",
            Self::HubIgnited { .. } => "hub_ignited",
            Self::IgnitionHeld { .. } => "ignition_held",
            Self::IgnitionReleased { .. } => "ignition_released",
            Self::ReferencedAct { .. } => "referenced_act",
            Self::ReputationRecorded { .. } => "reputation_recorded",
            Self::ObligationOpened { .. } => "obligation_opened",
            Self::ObligationResolved { .. } => "obligation_resolved",
            Self::CommitmentOpened { .. } => "commitment_opened",
            Self::CommitmentAcknowledged { .. } => "commitment_acknowledged",
            Self::CommitmentMoved { .. } => "commitment_moved",
            Self::CommitmentBackupChanged { .. } => "commitment_backup_changed",
            Self::CommitmentEscalated { .. } => "commitment_escalated",
            Self::CommitmentResolved { .. } => "commitment_resolved",
            Self::NudgeDelivered { .. } => "nudge_delivered",
            Self::ContactBound { .. } => "contact_bound",
            Self::InviteRevoked { .. } => "invite_revoked",
            Self::CommitteeSet { .. } => "committee_set",
            Self::ChapterEventPlanned { .. } => "chapter_event_planned",
            Self::ChapterEventClosed { .. } => "chapter_event_closed",
            Self::ChapterEventMoved { .. } => "chapter_event_moved",
            Self::ChapterChecklistSet { .. } => "chapter_checklist_set",
            Self::RequestReceived { .. } => "request_received",
            Self::RequestPassed { .. } => "request_passed",
            Self::CommitteeMessaged { .. } => "committee_messaged",
            Self::CommitteePlanSet { .. } => "committee_plan_set",
            Self::CommitteeNeedPosted { .. } => "committee_need_posted",
            Self::CommitteeNeedOffered { .. } => "committee_need_offered",
            Self::CommitteeNeedClosed { .. } => "committee_need_closed",
            Self::ChapterActProposed { .. } => "chapter_act_proposed",
            Self::ChapterActDiscarded { .. } => "chapter_act_discarded",
            Self::ChapterRoleHeld { .. } => "chapter_role_held",
            Self::RoleOffered { .. } => "role_offered",
            Self::RoleOfferConfirmed { .. } => "role_offer_confirmed",
            Self::RoleOfferAnswered { .. } => "role_offer_answered",
            Self::ChapterRoleNoticeGiven { .. } => "chapter_role_notice_given",
            Self::AgentSeated { .. } => "agent_seated",
            Self::AgentSeatConfirmed { .. } => "agent_seat_confirmed",
            Self::AgentSeatEnded { .. } => "agent_seat_ended",
            Self::AgentSeatActed { .. } => "agent_seat_acted",
            Self::IntakeFiltered { .. } => "intake_filtered",
            Self::IntakeReleased { .. } => "intake_released",
            Self::IntakeListChanged { .. } => "intake_list_changed",
            Self::ClientRegistered { .. } => "client_registered",
            Self::ClientRevoked { .. } => "client_revoked",
            Self::ClientRenamed { .. } => "client_renamed",
            Self::ClientKeySet { .. } => "client_key_set",
            Self::ClientActReported { .. } => "client_act_reported",
            Self::PartyCredentialsVoided { .. } => "party_credentials_voided",
            Self::ChapterCitizenJoined { .. } => "chapter_citizen_joined",
            Self::ChapterCitizenLeft { .. } => "chapter_citizen_left",
            Self::ChapterPrefsChanged { .. } => "chapter_prefs_changed",
            Self::ChapterAddressChanged { .. } => "chapter_address_changed",
            Self::ChapterEventListed { .. } => "chapter_event_listed",
            Self::ChapterRecapPublished { .. } => "chapter_recap_published",
            Self::ChapterBroadcastSent { .. } => "chapter_broadcast_sent",
            Self::ChapterMaintainerAppointed { .. } => "chapter_maintainer_appointed",
            Self::ChapterMaintainerRevoked { .. } => "chapter_maintainer_revoked",
            Self::ChapterPageSet { .. } => "chapter_page_set",
            Self::ChapterPageProposed { .. } => "chapter_page_proposed",
            Self::ChapterPageDiscarded { .. } => "chapter_page_discarded",
            Self::ChapterAgentAsked { .. } => "chapter_agent_asked",
            Self::ChapterAgentAnswered { .. } => "chapter_agent_answered",
            Self::LctPublished { .. } => "lct_published",
            Self::LctRotated { .. } => "lct_rotated",
            Self::LctPredecessorAttested { .. } => "lct_predecessor_attested",
            Self::LctPredecessorAttestationWithdrawn { .. } => "lct_predecessor_attestation_withdrawn",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn kind_strings_match_serde_tags() {
        let g = HubEvent::Genesis {
            hub_name: "X".into(),
            charter_hash: "sha256:0".into(),
            founding_sovereign_lct_id: Uuid::nil(),
            created_at: Utc::now(),
        };
        assert_eq!(g.kind(), "genesis");

        let json = serde_json::to_string(&g).unwrap();
        assert!(json.contains("\"kind\":\"genesis\""));
    }

    #[tokio::test]
    async fn role_assigned_uses_upstream_role_enum() {
        let e = HubEvent::RoleAssigned {
            role: SocietyRole::Treasurer,
            role_lct_id: Uuid::new_v4(),
            assigned_to: Uuid::new_v4(),
            assigned_by: Uuid::new_v4(),
        };
        let json = serde_json::to_string(&e).unwrap();
        assert!(json.contains("\"role\":\"treasurer\""));
    }

    /// The convergence guarantee: a `ReferencedAct`'s payload is a `web4_core::act::Act`
    /// *verbatim*, so the fleet's first real Act
    /// (`shared-context/acts/legion-2026-06-24-session-handoff.act.json`) replays onto the
    /// hub ledger with zero reshaping, and the inner act bytes are identical to what the
    /// originating cell witnessed ("both sides witness the same bytes").
    #[tokio::test]
    async fn legions_first_real_act_round_trips_as_a_referenced_act_payload() {
        // The artifact, verbatim (kept in-crate so the test is hermetic).
        let act_json = r#"{
  "act_id": "7dea2b7a-e0b2-43b5-adb3-6d1c9ed353e3",
  "actor_lct": "881f13b0-6ca4-445b-b36a-655018174ba5",
  "address": { "to": "future_self", "entity": "881f13b0-6ca4-445b-b36a-655018174ba5" },
  "kind": "handoff",
  "consequence": "reversible",
  "substance": {
    "uri": "shared-context/acts/legion-2026-06-24-session-handoff.md",
    "content_hash": "c903bf541d68a6dd461e56ae2056c761e399b628ce0ef2f1f054b015cd8d282a",
    "medium": "doc"
  },
  "witnesses": [{
    "lct": "881f13b0-6ca4-445b-b36a-655018174ba5",
    "attestation": "authored",
    "signature": "906aa168fe8431391d5a34317a1c16fb83be3e53cc6a077b33d6a4610873a3e3c960ed4416af041593df6a9c586a0e561d5a22eb4e03f3357321e0fcc415ef0a",
    "timestamp": "2026-06-24T23:11:44.811783264Z"
  }],
  "at": "2026-06-24T23:11:44.811510269Z"
}"#;
        // It deserializes into the core Act with no hub-side reshaping...
        let act: Act = serde_json::from_str(act_json).expect("Legion's act parses as a core Act");
        assert_eq!(act.kind, "handoff");
        assert!(matches!(act.address, web4_core::act::ActAddress::FutureSelf { .. }));

        // ...and the inner act bytes survive the wrap/unwrap unchanged (verbatim payload).
        let value_before: serde_json::Value = serde_json::from_str(act_json).unwrap();
        let event = HubEvent::ReferencedAct { act, on_behalf_of: None, identity_evidence: None };
        assert_eq!(event.kind(), "referenced_act");
        let HubEvent::ReferencedAct { act: unwrapped, .. } = &event else { unreachable!() };
        assert_eq!(serde_json::to_value(unwrapped).unwrap(), value_before);
    }

    /// Slice D-a: an entry written before identity evidence existed keeps its bytes. It has no
    /// `identity_evidence` key, parses with `None`, and re-serializes identically, so its signature
    /// still verifies. Only new entries carry the field.
    #[test]
    fn referenced_act_without_identity_evidence_keeps_its_bytes() {
        let act = Act::addressed(Uuid::nil(), web4_core::act::ActAddress::Citizen { lct_id: Uuid::nil() },
            "notify:x", web4_core::act::SubstanceRef::new("x", "sha256-content:00",
                web4_core::act::SubstanceMedium::Message), chrono::DateTime::UNIX_EPOCH);
        let old = serde_json::to_string(&HubEvent::ReferencedAct {
            act, on_behalf_of: None, identity_evidence: None }).unwrap();
        assert!(!old.contains("identity_evidence"), "{old}");
        let back: HubEvent = serde_json::from_str(&old).unwrap();
        assert!(matches!(&back, HubEvent::ReferencedAct { identity_evidence: None, .. }));
        assert_eq!(serde_json::to_string(&back).unwrap(), old);
    }

    /// The list and the function must not drift apart.
    ///
    /// Extracts the `=> "kind",` arms of `HubEvent::kind` from this file's own
    /// source (`include_str!`, so it is the compiled source and not a path that
    /// could go stale) and demands set-equality with `ALL_EVENT_KINDS`.
    ///
    /// This matters more than a list-hygiene test usually would: the list is what
    /// lets the law layer distinguish "this norm names a real act" from "this norm
    /// names nothing and therefore restricts nothing". A stale list would make a
    /// legitimate norm look bogus, or worse, let a bogus one through.
    #[test]
    fn all_event_kinds_matches_the_kind_fn() {
        let src = include_str!("events.rs");
        let mut from_fn: Vec<&str> = src
            .lines()
            .filter_map(|l| {
                let l = l.trim();
                // `Self::Variant { .. } => "kind",`
                if !l.starts_with("Self::") { return None; }
                let (_, rhs) = l.split_once("=> \"")?;
                rhs.split_once('"').map(|(k, _)| k)
            })
            .collect();
        from_fn.sort_unstable();
        from_fn.dedup();
        assert!(!from_fn.is_empty(), "extractor found no kind() arms — it broke, the code did not");

        let mut listed: Vec<&str> = HubEvent::ALL_EVENT_KINDS.to_vec();
        listed.sort_unstable();
        let before = listed.len();
        listed.dedup();
        assert_eq!(before, listed.len(), "ALL_EVENT_KINDS contains a duplicate");

        assert_eq!(
            listed, from_fn,
            "ALL_EVENT_KINDS has drifted from HubEvent::kind(). \
             Missing from the list: {:?}. Listed but not returned by kind(): {:?}",
            from_fn.iter().filter(|k| !listed.contains(k)).collect::<Vec<_>>(),
            listed.iter().filter(|k| !from_fn.contains(k)).collect::<Vec<_>>(),
        );
    }
}
