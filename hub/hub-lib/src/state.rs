// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Metalinxx Inc.

//! Event-sourced chapter state projection.
//!
//! The ledger is the source of truth. This module folds the ledger's events
//! into current state (member list, skill index, role-fill snapshot, etc.)
//! for query-time access by MCP tools and the admin CLI.
//!
//! Rebuilt from scratch on each query in MVP; future sprints may cache and
//! incrementally update.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use uuid::Uuid;

use crate::events::{HubEvent, PairRevocationKind, ProfileVisibility};
use crate::ledger::HubLedger;

/// One profile field with its disclosure tier. Stored inside
/// [`Member::profile`] so each field carries its own visibility.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileField {
    pub value: String,
    #[serde(default)]
    pub visibility: ProfileVisibility,
}

impl ProfileField {
    pub fn new(value: impl Into<String>, visibility: ProfileVisibility) -> Self {
        Self { value: value.into(), visibility }
    }
}

/// Backward-compatible deserialization for `Member::profile`. Older ledgers
/// stored the profile as `{"key": "value"}`; we load those as
/// `ProfileVisibility::Members` (the pre-visibility behavior).
fn deserialize_profile_legacy<'de, D>(deserializer: D) -> Result<BTreeMap<String, ProfileField>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    use serde::de::Error;
    let raw: serde_json::Value = Deserialize::deserialize(deserializer)?;
    let mut out = BTreeMap::new();
    let obj = raw.as_object().ok_or_else(|| D::Error::custom("profile must be an object"))?;
    for (k, v) in obj {
        let field = match v {
            serde_json::Value::Object(m) => {
                serde_json::from_value(serde_json::Value::Object(m.clone()))
                    .map_err(D::Error::custom)?
            }
            serde_json::Value::String(s) => ProfileField {
                value: s.clone(),
                visibility: ProfileVisibility::default(),
            },
            _ => return Err(D::Error::custom("profile value must be a string or object")),
        };
        out.insert(k.clone(), field);
    }
    Ok(out)
}

/// The only normalisation M ever receives: **the lower bound, and nothing else.**
///
/// A body that needs zero signatures is not a body, so M < 1 never enters the role substrate
/// — from a threshold event, a mirror, or a quorum-set, whether written by this daemon or
/// found on an older chain. The UPPER value is preserved exactly: an M above the seats that
/// currently exist is the law asking for more than is present, which is precisely what must
/// survive a vacancy rather than be clamped down by it. Two different bounds, two different
/// meanings, and only this one is a normalisation.
pub fn normalize_required_m(m: u32) -> u32 {
    m.max(1)
}

/// Role name of the body a mirrored Sovereign Council is constituted as.
pub const COUNCIL_ROLE_NAME: &str = "council";
/// Role name of each seat within it.
pub const COUNCIL_SEAT_NAME: &str = "council-member";

/// A role as the LEDGER sees it — **a read projection, not the semantic object**.
///
/// GPT's review of #844 was right to insist this be named: the society document holds roles,
/// `web4_core::role::RoleAssignment` holds roles, and this holds roles. Three shapes for one
/// concept is what the council migration exists to REDUCE, so this one declares its status.
/// It is a lossy read model rebuilt from the chain — it deliberately omits the core object's
/// T3/V3, `multi_holder`, `additional_holders` and threshold machinery, and it is not where
/// those should end up. Promoting the canonical entity in `web4-core` is the resolution
/// (PRD §4.1); until that lands, nothing may treat this as authoritative for anything the
/// society document already answers.
///
/// What it IS authoritative for is the thing the core object cannot express at all:
/// **a role that exists while vacant.** `RoleAssignment::filling_entity_lct_id` is a bare
/// `Uuid`, so vacancy is unrepresentable there, and `set_threshold()` recomputes N from the
/// live holder count — meaning a resignation silently lowers the bar. Those two facts are
/// why this projection exists rather than the Hub simply reading the core type.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectedRole {
    /// The role's own identity. Stable across every occupant it ever has.
    pub role_lct_id: Uuid,
    pub role: web4_core::role::SocietyRole,
    /// Office or Capacity. Decides what a vacancy MEANS — see [`crate::events::RoleKind`].
    pub role_kind: crate::events::RoleKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub charter: Option<String>,
    /// `Some` makes this a SEAT within another role — the fractal hinge.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_role_lct_id: Option<Uuid>,
    /// `None` is unoccupied. For an Office that means VACANT — awaiting a fill, still
    /// counted. For a Capacity it means SPENT — its holder is gone and nobody will fill it.
    /// Read it with `role_kind`; the two vacancies are not the same fact.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub occupant: Option<Uuid>,
    /// A retired office is struck from the constitution: still readable, no longer counted.
    /// Distinct from unoccupied, which GPT's review separated correctly.
    #[serde(default)]
    pub retired: bool,
    /// Every occupancy change, oldest first. The role's institutional memory: rotation
    /// appends here and never rewrites, because the merit ruling makes this the thing that
    /// must survive an occupant leaving.
    #[serde(default)]
    pub occupancy_log: Vec<RoleOccupancyChange>,
    /// Required signatures for a body whose seats are this role's Office sub-roles.
    ///
    /// Set only by governed acts (`CouncilMirrored`, `RoleQuorumSet`) and **never derived**
    /// from how many seats exist or how many are filled. `None` means this role has not
    /// been constituted as a deciding body.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quorum_m: Option<u32>,
}

/// What a role's upward walk actually found — the three outcomes, named.
///
/// GPT's review of #846: `role_lineage` already distinguished a dangling parent from a
/// ring, and then every consumer collapsed it back to one boolean, so a role whose
/// parent is missing rendered as an ordinary top-level role. Modelling a distinction and
/// then discarding it at every read is worse than not modelling it: the code claims a
/// property the operator can never see.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case", tag = "state")]
pub enum Lineage {
    /// No parent: a root of the forest. The ordinary case for a top-level role.
    Root,
    /// Reached a root through parents that all exist.
    Rooted,
    /// A parent is named that this hub does not hold. **Partial, not corrupt** — the
    /// creating act may be on a chapter not replayed here. Carries the missing id so an
    /// operator can go and find it.
    Dangling { missing_parent: Uuid },
    /// The walk re-entered a role it had already visited. **Corrupt**: no well-formed
    /// ledger written by these surfaces can contain this.
    Circular,
}

/// Quorum arithmetic over a role's seats, with **N, O and M kept apart**.
///
/// GPT's review of #844: *"Vacating a seat should change O, not silently N or M. Otherwise
/// resignation/removal can become an implicit quorum-reduction mechanism."* That is not
/// hypothetical — `RoleAssignment::set_threshold()` recomputes N from the live holder count
/// and clamps M to it, so losing a member LOWERS the bar today. This type exists so the Hub
/// never inherits that.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct SeatQuorum {
    /// **N** — established seat cardinality: sub-role Offices that exist and are not
    /// retired. Unchanged by anyone resigning.
    pub established: usize,
    /// **O** — seats with an occupant right now.
    pub occupied: usize,
    /// **M** — signatures required, from the parent role's law. Never derived from O.
    pub required: u32,
}

impl SeatQuorum {
    /// Whether the body could reach a verdict *at all* as currently staffed.
    ///
    /// `false` is a real and reportable state, not an error: too many empty chairs. The
    /// honest response is "this body cannot act until a seat is filled", never a quietly
    /// lowered threshold.
    pub fn reachable(&self) -> bool {
        self.occupied as u32 >= self.required
    }
}

impl ProjectedRole {
    /// **Can this role act?** dp, 2026-09-10: *"an unfilled/vacant role cannot act, the only
    /// action available to it is 'be filled' by pairing or binding."*
    ///
    /// This is the whole authority rule in one predicate, and it is fractal by construction:
    /// it asks nothing about depth, parentage or kind, only whether someone is in the chair.
    pub fn can_act(&self) -> bool {
        !self.retired && self.occupant.is_some()
    }

    /// A Capacity whose holder is done with it. Terminal, and never refilled.
    ///
    /// The two kinds end differently and the difference is the point. An Office is
    /// *vacated* — emptied, still constituted, awaiting the next occupant. A Capacity is
    /// *spent* — its whole existence was one entity's standing, so when that ends the
    /// instance ends with it and a new holder gets a new instance. Retirement is what
    /// records that, which is why the retire surface refuses an occupied Office and
    /// requires an occupied Capacity.
    pub fn is_spent(&self) -> bool {
        self.retired && self.role_kind == crate::events::RoleKind::Capacity
    }

    /// `true` for a Capacity that is alive with nobody in it — a state dp's rule says
    /// cannot exist and the well-formed verbs cannot produce.
    ///
    /// Checked rather than assumed, because a ledger is not only written by this daemon's
    /// surfaces. `initial_occupant` puts the holder inside the creating act and the write
    /// paths refuse to vacate a Capacity, so this is unreachable from anything this code
    /// writes; a hand-written or foreign chain can still contain it, and a projection that
    /// silently normalised it away would hide the corruption rather than show it. Such a
    /// role is already inert — `can_act()` is false — so this reports, it does not repair.
    pub fn is_incoherent_capacity(&self) -> bool {
        self.role_kind == crate::events::RoleKind::Capacity
            && self.occupant.is_none()
            && !self.retired
    }
}

/// One change of occupancy on a role, as witnessed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoleOccupancyChange {
    pub entry_index: u64,
    pub at: DateTime<Utc>,
    /// `Some` for a fill or rotation, `None` for a vacating.
    pub occupant: Option<Uuid>,
    pub by: Uuid,
}


/// Projected current state of a chapter, derived from ledger events.
#[derive(Clone, Debug, Default, Serialize)]pub struct HubState {
    pub hub_name: String,
    /// Role entities, keyed by the ROLE's own LCT (not by role name, and not by occupant).
    /// Keying by role LCT is what lets several seats share a role kind — nine
    /// `council-member` sub-roles are nine distinct entities, which a name-keyed map cannot
    /// represent.
    #[serde(default)]
    pub roles: BTreeMap<Uuid, ProjectedRole>,
    pub founding_sovereign_lct_id: Option<Uuid>,
    pub charter_hash: Option<String>,

    /// LCT id → Member record. Members removed via MemberRemoved are dropped.
    pub members: BTreeMap<Uuid, Member>,

    /// Skill index: skill (lowercase) → set of member LCT ids who declared it.
    pub skill_index: BTreeMap<String, BTreeSet<Uuid>>,

    /// Member LCT id → hex-encoded public key (V2-12). Populated from
    /// MemberAdded events that carry a pubkey. Used to seed the envelope
    /// resolver at hub serve startup so member-signed envelopes verify
    /// without an external registry. Members added pre-V2-12 (no pubkey
    /// in their MemberAdded event) are absent here and can't sign
    /// envelopes until re-added with a pubkey.
    pub member_pubkeys: BTreeMap<Uuid, String>,

    /// Every key ever pinned to a member, in ledger order — the history `member_pubkeys`
    /// overwrites (last write wins there). Read by [`crate::lct_resolve`] so a member's earlier
    /// presence stays resolvable after a re-key. Covers all three pin sources the daemon's
    /// resolver merges (member pins, re-keys, council admission). Not serialized: it is an
    /// index over facts already on the chain, and the state dump plugins receive is unchanged.
    #[serde(skip)]
    pub member_key_pins: BTreeMap<Uuid, Vec<crate::lct_resolve::KeyPin>>,

    /// Slice D-b2 (D5): members that refused their UUID pin as a channel credential
    /// (`ChannelPinRefused`). For these, only a vouched `hub-channel` key opens the channel. Cleared when the
    /// member leaves, so a later re-admission under the same id starts from the default.
    #[serde(skip)]
    pub pin_refused: std::collections::BTreeSet<Uuid>,

    /// Slice D-c (FR6): the ledger index that first witnessed each current member, pair and intro, so the
    /// MRH projection's `ledger` edges cite an entry a reader can check. Indexes over facts already on the
    /// chain; not serialized.
    #[serde(skip)]
    pub member_since: BTreeMap<Uuid, u64>,
    #[serde(skip)]
    pub pair_since: BTreeMap<Uuid, u64>,
    #[serde(skip)]
    pub intro_since: BTreeMap<Uuid, u64>,

    /// Router LCT -> its router interface member and certificate `issued_at` (PRD_MEMBER_OF_ROUTING
    /// H1). The member_of* maps below are the same story. None is serialized: machine topology,
    /// readable through the members-only `member_of` tool and the operator plane.
    #[serde(skip)]
    pub routers: BTreeMap<crate::ids::CanonicalLctId, RouterEntry>,
    /// Router LCT -> the newest certificate `issued_at` ever registered for it (H1.7). Unlike
    /// `routers`, `RouterRetired` does not clear it, so a retire cannot reopen the door to an
    /// older certificate (Legion, #899 re-review).
    #[serde(skip)]
    pub router_mark: BTreeMap<crate::ids::CanonicalLctId, u64>,
    /// Every witnessed `ReferencedAct`'s `act_id` -> its FIRST ledger index. H5 step 0: an act-as may
    /// not reuse any witnessed `act_id`, and a retried act-as returns its existing entry. Ordinary
    /// acts are NOT checked against it (refusing would let an act-as squat a sender's predictable
    /// `op_act_id`), so an id is unique among act-as entries only; `send_secret`'s crash recovery
    /// keys on sender + ordinary act instead (`find_act`).
    #[serde(skip)]
    pub act_index: BTreeMap<uuid::Uuid, u64>,
    /// Slice D-a: the newest witnessed `ReferencedAct` per actor member (`act.actor_lct`) and per canonical
    /// LCT spoken for via `on_behalf_of` (Sprout: relayed acts count), as `(index, at)`. The raw liveness
    /// fact behind `IdentityEvidence.hub_observations`; never turned into a derived `dormant`.
    #[serde(skip)]
    pub last_act_by_member: BTreeMap<uuid::Uuid, (u64, DateTime<Utc>)>,
    #[serde(skip)]
    pub last_act_by_lct: BTreeMap<String, (u64, DateTime<Utc>)>,
    /// Member LCT -> its current member-of parent (H2). One level, one parent per member.
    #[serde(skip)]
    pub member_of: BTreeMap<crate::ids::CanonicalLctId, crate::ids::CanonicalLctId>,
    /// Member LCT -> the ledger index that witnessed its current edge (H4 `witnessed_at`).
    #[serde(skip)]
    pub member_of_at: BTreeMap<crate::ids::CanonicalLctId, u64>,
    /// Member LCT -> the key of its current edge's consent (H4 `pubkey_hex`; sealing to a pure-LCT
    /// member in Hub B1).
    #[serde(skip)]
    pub member_of_consent_key: BTreeMap<crate::ids::CanonicalLctId, String>,
    /// Member LCT -> the last accepted consent `issued_at` (report or self-withdrawal). A new consent
    /// must be strictly later, so a former parent cannot replay an old one (H2). Survives withdrawal.
    #[serde(skip)]
    pub member_of_mark: BTreeMap<crate::ids::CanonicalLctId, DateTime<Utc>>,

    /// **Anchor ceilings in force per member** — the accrual half of the anchor
    /// cap. Folded from `MemberAdded`'s `trust_ceiling` (the grant this society's
    /// law made for the member's hardware-binding level, decided at admission and
    /// carried on the event so replay is law-independent), consumed by the
    /// `ReputationRecorded` fold to saturate stored T3 dimensions.
    ///
    /// Absence means **uncapped**, not zero: members admitted before the gate was
    /// in force were never priced, and a projection may not invent a price the
    /// ledger never witnessed.
    pub member_ceilings: BTreeMap<Uuid, f64>,

    /// Authoritative constellation enrollment: `owner_lct → device_lct →`
    /// [`EnrolledDevice`]. The record (pubkey, class, status) the constellation
    /// verifier resolves against — established by owner-signed `DeviceEnrolled`
    /// before any challenge, so a presented attestation can't self-authenticate
    /// its device facts (GPT enrollment-registry fix, 2026-07-21). Nested (not a
    /// `(Uuid,Uuid)` tuple key) so it serializes as a JSON object.
    pub enrolled_devices: BTreeMap<Uuid, BTreeMap<Uuid, crate::constellation::EnrolledDevice>>,

    /// Member↔member introductions (the consent half of discovery).
    /// Projected from IntroRequested/IntroResponded.
    pub intros: BTreeMap<Uuid, Intro>,

    /// Governance discussion, projected from `TopicCreated` / `PostAdded`.
    ///
    /// This is a projection, not a store — the discussion lives in the ledger
    /// and this map is rebuilt from it. That is the point rather than an
    /// implementation detail: a post that is a ledger entry is witnessed by
    /// construction and can later be anchored by a peer society, whereas a post
    /// in a side table can only ever be asserted.
    pub topics: BTreeMap<Uuid, Topic>,

    /// V2-9 Phase 1: Sovereign Council holders beyond the founding
    /// Sovereign. Empty for single-Sovereign chapters. Each holder
    /// can sign chapter acts as a co-Sovereign; their pubkey is in
    /// `council_pubkeys`.
    pub council_holders: BTreeSet<Uuid>,

    /// V2-9 Phase 1: pubkeys of council holders. Resolver bootstrap
    /// merges these with `member_pubkeys` at hub serve startup so any
    /// council holder's envelope verifies.
    pub council_pubkeys: BTreeMap<Uuid, String>,

    /// V2-9 Phase 1: current M-of-N threshold for council-gated acts.
    /// `None` means single-signer mode. The N component is recomputed
    /// from `council_holders.len() + 1` (the founding Sovereign counts)
    /// at apply time. **Not yet enforced** — informational until
    /// V2-9 Phase 2 ships the proposal/aggregation flow.
    pub council_threshold: Option<(u32, u32)>,

    /// The M the last `CouncilThresholdChanged` ASKED for, before any clamping.
    ///
    /// `council_threshold` stores the effective value, and the removal arm lowers it
    /// whenever N drops below M — and nothing ever raises it back. Keeping the request
    /// beside it is what lets the Sprint 3 differential tell "the law says 3" apart from
    /// "a resignation quietly made it 2". Without it the clamp is invisible.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub council_threshold_requested: Option<u32>,

    /// The council's role LCT once `CouncilMirrored` has constituted it as a role tree.
    /// At most one per hub; a second mirror event is ignored by the projection (and
    /// refused at every write site), so replay cannot fork the council.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mirrored_council: Option<Uuid>,

    /// PAIRED-CHANNELS Sprint B: pair_id → PairState. Tracks the
    /// lifecycle of every LCT-to-LCT pair the chapter has hosted.
    /// Cleared on hub recovery via projection from the ledger.
    pub pairs: BTreeMap<Uuid, PairState>,

    /// V2-16 admission queue: `request_id` → join request (pending or resolved).
    /// Built from `MemberJoinRequested`/`MemberJoinResolved`. The operator GUI
    /// lists `Pending` entries and approves/denies them; law-`Allow` joins are
    /// auto-admitted and never appear here.
    pub pending_joins: BTreeMap<Uuid, JoinRequest>,

    /// Repair path: `review_id` → denial-review request (the only self-service
    /// way to clear an auto-block). Built from `MemberJoinReviewRequested`/
    /// `MemberJoinReviewResolved`.
    pub join_reviews: BTreeMap<Uuid, JoinReview>,

    /// Admission standing per applicant LCT — the abuse-resistance counters.
    /// `denials` resets on a granted review or an operator reset; `reviews`
    /// resets only on an operator reset. Thresholds live in hub law
    /// (`admission_repeat_limit`/`admission_review_limit`), not here.
    pub admission: BTreeMap<Uuid, AdmissionStanding>,

    /// Role-contextualized reputation, keyed by `(subject_lct, role_lct)` — the
    /// projected side of R7 back-propagation. Reputation is NEVER global; it lives
    /// on the MRH role-pairing link (RFC #403). Folded from `ReputationRecorded`.
    ///
    /// Serialized as a JSON **array** of entries, not a map: JSON object keys
    /// must be strings, and a tuple key would make `serde_json::to_string(&state)`
    /// fail at runtime. The array form (`{subject_lct, role_lct, …}`) keeps the
    /// whole `HubState` safely serializable.
    #[serde(serialize_with = "serialize_reputation")]
    pub reputation: BTreeMap<(String, String), RoleReputation>,

    /// F0.1 (R7a): ingest accounting for the reputation seam — how many deltas
    /// were applied vs recorded-only, by why. The observation-window review
    /// (staged seam opening) reads these before `EmitMode::Apply` is ratified.
    pub reputation_ingest: ReputationIngest,

    /// F0.1 (R7a): degraded-window accounting folded from `DegradedReconciled`
    /// events — the witnessed summary of the local diagnostic log.
    pub degraded: DegradedCounters,

    /// §5.1 R7 carrier: open accountability obligations, keyed by `request_id`.
    /// An `ObligationOpened` inserts; `ObligationResolved` removes. String-keyed,
    /// so serialization-safe. The K2 sweep (`rest/commitments.rs`) resolves misses from it.
    pub obligations: BTreeMap<String, Obligation>,
    /// §4.1: how each resolved obligation ended (`outcome`, `resolved_at`), so a satisfy that loses
    /// the race to the sweep is answered with what won instead of "unknown obligation".
    pub obligations_resolved: BTreeMap<String, (String, DateTime<Utc>)>,

    /// Commitments K1: every commitment by id, open or resolved (a resolved one stays, so a late
    /// writer is told what resolved it). Folded by [`crate::commitments::fold`].
    pub commitments: BTreeMap<String, crate::commitments::Commitment>,

    /// Commitments K5b: which invites have been used or withdrawn, and which contact became which
    /// member. Folded by [`crate::commitments::Invites::fold`].
    pub invites: crate::commitments::Invites,

    /// The chapter layer: committees, events and requests. Folded by [`crate::chapter::fold`].
    pub chapter: crate::chapter::Chapter,

    /// The LCT registry: published presence, keyed by canonical (pubkey-derived)
    /// `lct_id`. Folded from `LctPublished`, which ingest has already verified —
    /// an entry here means binding + id-derivation checked out at the door, so
    /// the projection stores rather than re-verifies. Serves presence, mints no
    /// trust. Absence is the closed pole: an unknown id resolves 404, never a
    /// fabricated stub.
    /// Keyed by [`CanonicalLctId`](crate::ids::CanonicalLctId) (serialized as the same string),
    /// and still looked up by `&str` through `Borrow<str>`.
    pub registry: BTreeMap<crate::ids::CanonicalLctId, RegistryEntry>,

    /// LCT identity convergence Slice C, C7 (rollback guard): per canonical LCT, every
    /// `(purpose, pubkey_hex)` its accepted documents have validly vouched. Derived from `LctPublished`,
    /// not witnessed, so an old ledger replays to the same set.
    #[serde(skip)]
    pub seen_opkeys: BTreeMap<crate::ids::CanonicalLctId, BTreeSet<(String, String)>>,
    /// C7: the vouched keys a later accepted document superseded, by introducing a key for the same
    /// purpose this LCT had never carried. The publish route refuses a document that carries one
    /// (`opkey_rollback`), so replaying an old document cannot restore a rotated-away key.
    #[serde(skip)]
    pub superseded_opkeys: BTreeMap<crate::ids::CanonicalLctId, BTreeSet<(String, String)>>,
    /// Slice D-b1: verified rotations (`LctRotated`), old → every distinct successor with the index
    /// that witnessed it, in ledger order. More than one is a fork (`successor_conflict`).
    #[serde(skip)]
    pub lct_successors: BTreeMap<crate::ids::CanonicalLctId, Vec<(crate::ids::CanonicalLctId, u64)>>,
    /// The reverse of `lct_successors`: new → its verified predecessors.
    #[serde(skip)]
    pub lct_predecessors: BTreeMap<crate::ids::CanonicalLctId, Vec<(crate::ids::CanonicalLctId, u64)>>,
    /// Slice E: LIVE attested edges (`LctPredecessorAttested` not withdrawn), old → every distinct attested
    /// successor with its index and `attested_by`, in ledger order. More than one is
    /// `attested_successor_conflict`. Kept apart from `lct_successors` so a claim never reads as verified.
    #[serde(skip)]
    pub lct_attested_successors: BTreeMap<crate::ids::CanonicalLctId, Vec<(crate::ids::CanonicalLctId, u64, String)>>,
    /// The reverse of `lct_attested_successors`.
    #[serde(skip)]
    pub lct_attested_predecessors: BTreeMap<crate::ids::CanonicalLctId, Vec<(crate::ids::CanonicalLctId, u64, String)>>,
    /// Slice E5: withdrawn attestations, in ledger order.
    #[serde(skip)]
    pub lct_attestations_withdrawn: Vec<crate::lct_attest::WithdrawnAttestation>,
    /// Slice E: each folded attestation's signed `issued_at`, by its ledger index. A withdrawal records it, so a
    /// later statement for the pair must be issued after both (no replay of a withdrawn envelope; CBP #940).
    #[serde(skip)]
    pub lct_attestation_issued_at: BTreeMap<u64, String>,

    /// Last seen index from the ledger (for cache invalidation in future).
    pub last_index: u64,
}

/// One published LCT as the registry serves it. `version` counts republishes of
/// the *same* key (updated MRH edges, status change) — the latest document is
/// served, and full history stays reachable by ledger replay. A key rotation is
/// NOT a version bump: the id is pubkey-derived, so it moves, and the new entry
/// carries an MRH `rotated_from` edge to its predecessor. Identity is never
/// mutated in place.
#[derive(Clone, Debug, Serialize)]
pub struct RegistryEntry {
    pub document: web4_core::lct::Lct,
    pub provenance: crate::events::LctProvenance,
    /// The hub member that relayed the publish — membership evidence, not the published
    /// presence (that is the registry key). Serialized as the bare UUID, as before.
    pub published_by: crate::ids::HubMemberId,
    pub published_at: DateTime<Utc>,
    pub version: u32,
}

/// A registered router (PRD_MEMBER_OF_ROUTING H1): its interface member and certificate time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RouterEntry {
    pub member: crate::ids::HubMemberId,
    pub issued_at: u64,
    /// The ledger index of the `RouterRegistered` in force: H5's `router_epoch`. It moves on every
    /// re-registration, a same-member re-key included (PRD rev 11, Sprout).
    pub registered_at: u64,
}

/// An open R7 obligation: the subject committed to `request_id` due by `due_at`,
/// in the `role_lct` context. Folded from `ObligationOpened`; removed on
/// `ObligationResolved`. Retains `criticality` + `opened_at` so a met/late/missed
/// evaluation can reconstruct the `Deadline` + `Timing`.
#[derive(Clone, Debug, Serialize)]
pub struct Obligation {
    pub subject_lct: String,
    pub role_lct: String,
    pub due_at: DateTime<Utc>,
    pub criticality: web4_core::time::Criticality,
    pub opened_at: DateTime<Utc>,
}

/// F0.1 (R7a): reputation-seam ingest counters. `applied` folded into tensors;
/// the three `held_*` buckets were witnessed to the ledger but applied to
/// nothing — split by why, so the observation window can distinguish "law says
/// classify-only" from "the delta itself was infra/unclassified".
#[derive(Clone, Debug, Default, Serialize)]
pub struct ReputationIngest {
    pub applied: u64,
    /// Conduct-class deltas recorded while the law's mode was `classify_only`.
    pub held_classify_only: u64,
    /// Infra-class deltas — never applied in any mode.
    pub held_infra: u64,
    /// Unclassified deltas — held for review, never applied in any mode.
    pub held_unclassified: u64,
}

/// F0.1 (R7a): counters folded from witnessed `DegradedReconciled` events.
#[derive(Clone, Debug, Default, Serialize)]
pub struct DegradedCounters {
    /// Reconciliation events witnessed.
    pub reconciliations: u64,
    /// Total degraded entries those reconciliations summarized.
    pub entries: u64,
    /// Per-source totals, keyed by `DegradedSource::token()`.
    pub by_source: BTreeMap<String, u64>,
    pub last_reconciled: Option<DateTime<Utc>>,
}

/// Accumulated role-contextualized reputation for one `(subject, role)` pairing.
/// Folded from `ReputationRecorded` deltas via `T3/V3::apply_delta` — the hub
/// applies the math but never invents it (weights are a society-law hook).
#[derive(Clone, Debug, Serialize)]
pub struct RoleReputation {
    pub t3: web4_core::t3::T3,
    pub v3: web4_core::v3::V3,
    pub observations: u32,
    pub last_updated: DateTime<Utc>,
    /// Attestation strength of this folded `(subject, role)` bucket — the
    /// **weakest** sovereign strength of any delta that fed it (HUB Concern 1,
    /// thread `identity-p1-cospec`). `placeholder` ⇒ member-attested, not
    /// hub-verified: the subject's `instance_lct` derives from a placeholder
    /// sovereign and cannot be cryptographically bound. Only a bucket fed
    /// **exclusively** by hardware-sovereign deltas reports `hardware`.
    pub sovereign_strength: web4_core::r6::SovereignStrength,
    /// The anchor ceiling in force the last time this bucket was folded, and how
    /// many folds it saturated — the *"and says so"* half of the accrual clamp.
    ///
    /// A saturation is a measured finding about the subject's identity-evidence
    /// situation ("earned conduct reached the limit of what a copyable key can be
    /// staked on"), not a silent truncation, so it is surfaced rather than merely
    /// applied. `ceiling: None` ⇒ this subject was admitted with no ceiling in
    /// force and nothing was clamped.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ceiling: Option<f64>,
    pub saturations: u32,
}

impl RoleReputation {
    fn new(ts: DateTime<Utc>) -> Self {
        Self {
            t3: web4_core::t3::T3::default(),
            v3: web4_core::v3::V3::default(),
            observations: 0,
            last_updated: ts,
            ceiling: None,
            saturations: 0,
            // Neutral bucket, no deltas folded yet → strongest possible; the
            // first (and every) delta can only weaken it via `min` below.
            sovereign_strength: web4_core::r6::SovereignStrength::Hardware,
        }
    }
}

/// Serialize the tuple-keyed reputation map as a JSON array of flattened
/// entries. JSON object keys must be strings, so a `(String, String)`-keyed map
/// can't serialize as an object — emitting a sequence keeps the whole
/// [`HubState`] serializable (and is friendlier to consumers than a joined
/// string key).
fn serialize_reputation<S>(
    map: &BTreeMap<(String, String), RoleReputation>,
    serializer: S,
) -> Result<S::Ok, S::Error>
where
    S: serde::Serializer,
{
    use serde::ser::SerializeSeq;
    #[derive(Serialize)]
    struct Entry<'a> {
        subject_lct: &'a str,
        role_lct: &'a str,
        #[serde(flatten)]
        reputation: &'a RoleReputation,
    }
    let mut seq = serializer.serialize_seq(Some(map.len()))?;
    for ((subject_lct, role_lct), reputation) in map {
        seq.serialize_element(&Entry {
            subject_lct,
            role_lct,
            reputation,
        })?;
    }
    seq.end()
}

/// Map a `ReputationDelta` dimension name to the typed T3 dimension.
fn trust_dim(s: &str) -> Option<web4_core::t3::TrustDimension> {
    use web4_core::t3::TrustDimension::*;
    match s {
        "talent" => Some(Talent),
        "training" => Some(Training),
        "temperament" => Some(Temperament),
        _ => None,
    }
}
/// Map a `ReputationDelta` dimension name to the typed V3 dimension.
fn value_dim(s: &str) -> Option<web4_core::v3::ValueDimension> {
    use web4_core::v3::ValueDimension::*;
    match s {
        "valuation" => Some(Valuation),
        "veracity" => Some(Veracity),
        "validity" => Some(Validity),
        _ => None,
    }
}

/// Abuse-resistance counters for one applicant LCT (see [`HubState::admission`]).
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub struct AdmissionStanding {
    /// Denials since the last clear (granted review or operator reset).
    pub denials: u32,
    /// Denial-review requests since the last operator reset.
    pub reviews: u32,
}

/// Repair path: one denial-review request, projected from
/// `MemberJoinReviewRequested` / `MemberJoinReviewResolved`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct JoinReview {
    pub review_id: Uuid,
    pub member_lct_id: Uuid,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plea: Option<String>,
    pub requested_at: DateTime<Utc>,
    pub status: ReviewStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolved_by: Option<Uuid>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolved_at: Option<DateTime<Utc>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewStatus {
    /// Awaiting operator Grant/Refuse.
    Pending,
    /// Operator granted — the applicant's auto-block is cleared.
    Granted,
    /// Operator refused — counts toward the review limit.
    Refused,
}

/// V2-16: one entry in the admission queue, projected from
/// `MemberJoinRequested` (creates it `Pending`) and `MemberJoinResolved`
/// (transitions to `Approved`/`Denied`). The applicant's self-vouched
/// `member_pubkey_hex` is what the Sovereign pins on approval.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct JoinRequest {
    pub request_id: Uuid,
    pub member_lct_id: Uuid,
    pub member_pubkey_hex: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    /// F0.2 (R7b): the hub's finding about the sponsor claim, when that is why
    /// this request was queued. Distinct from `message` (the applicant's own
    /// words) by design.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sponsor_note: Option<String>,
    /// The anchor the applicant asserted (see `HubEvent::MemberJoinRequested`).
    /// Re-priced against the law in force **at approval**, not at request time:
    /// the grant that binds is the one the society holds when it actually admits.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anchor_level: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asserted_trust_ceiling: Option<f64>,
    pub requested_at: DateTime<Utc>,
    pub status: JoinStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolved_by: Option<Uuid>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolved_at: Option<DateTime<Utc>>,
    /// The role the resolver decided in (`"membership"` / `"operator"`); `None`
    /// while pending, and on resolutions recorded before the field existed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolved_as: Option<String>,
    /// The invite the join carried (commitments K5b), bound when the operator admits.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub invite_party_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub invite_digest: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JoinStatus {
    /// Awaiting operator Admit/Deny (law escalated it).
    Pending,
    /// Operator approved; a `MemberAdded` was recorded.
    Approved,
    /// Operator denied; no admission recorded.
    Denied,
}

/// PAIRED-CHANNELS Sprint B: projected state of a single pair.
/// Built from PairingRequested / PairingConfirmed / PairingRevoked
/// events. Status transitions are strictly monotonic:
/// `Pending` → `Active` → `Revoked`; or `Pending` → `Revoked`
/// (request cancelled before confirm).
///
/// Note: `Expired` is a derived state computed against current time
/// (see [`PairState::effective_status`]); the stored `status` only
/// transitions on explicit events. This keeps projection deterministic
/// (no time-dependent rebuilds) while still surfacing expiry to
/// queries.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PairState {
    pub id: Uuid,
    pub initiator: Uuid,
    pub counterparty: Uuid,
    pub purpose: String,
    pub status: PairStatus,
    pub proposed_at: DateTime<Utc>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<DateTime<Utc>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confirmed_at: Option<DateTime<Utc>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revoked_at: Option<DateTime<Utc>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revocation_kind: Option<PairRevocationKind>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revocation_reason: Option<String>,
    /// PAIRED-CHANNELS Sprint D will increment this per relayed message.
    /// Used as a trust-accrual signal in Sprint G. Sprint B leaves it at 0.
    #[serde(default)]
    pub message_count: u64,
    /// PAIRED-CHANNELS Sprint F: initiator's per-session ephemeral
    /// X25519 public key (hex), surfaced from PairingRequested. The
    /// counterparty reads this from the pair detail + uses it (with
    /// their own ephemeral secret) to derive the v2 session key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub initiator_ephemeral_pub_hex: Option<String>,
    /// PAIRED-CHANNELS Sprint F: counterparty's per-session ephemeral
    /// X25519 public key (hex), surfaced from PairingConfirmed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub counterparty_ephemeral_pub_hex: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PairStatus {
    /// Initiator requested; counterparty hasn't confirmed yet.
    Pending,
    /// Both parties have signed; the pair is live.
    Active,
    /// Explicitly revoked (any `PairRevocationKind`).
    Revoked,
}

impl PairState {
    /// True iff either initiator or counterparty matches `lct_id`.
    /// Used by queries like "show me my pairs".
    pub fn includes(&self, lct_id: Uuid) -> bool {
        self.initiator == lct_id || self.counterparty == lct_id
    }

    /// Status taking expiry into account. If `status == Active` and
    /// we're past `expires_at`, returns Expired. Otherwise returns
    /// the stored status as a corresponding effective string.
    ///
    /// String-typed so callers don't need to handle the synthetic
    /// `Expired` value vs. the projected `Revoked` value — both
    /// mean "no longer usable."
    pub fn effective_status(&self, now: DateTime<Utc>) -> &'static str {
        match self.status {
            PairStatus::Active => {
                if let Some(exp) = self.expires_at {
                    if now >= exp { return "expired"; }
                }
                "active"
            }
            PairStatus::Pending => "pending",
            PairStatus::Revoked => "revoked",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Member {
    pub lct_id: Uuid,
    pub name: Option<String>,
    pub skills: BTreeSet<String>,
    /// Free-text profile fields (skills, interests, + expandable keys) for
    /// semantic member discovery. Populated by MemberProfileUpdated events.
    /// Each field carries a visibility tier; old ledgers without tiers load
    /// as the default `Members` visibility.
    #[serde(default, deserialize_with = "deserialize_profile_legacy")]
    pub profile: BTreeMap<String, ProfileField>,
}

impl Member {
    /// Profile fields visible to a given viewer category.
    /// - `viewer == member.lct_id` → self, members, public fields.
    /// - `viewer_is_operator == true` → all fields.
    /// - `viewer_is_member == true` → members + public fields.
    /// - otherwise → public fields only.
    pub fn visible_profile(
        &self,
        viewer: Option<Uuid>,
        viewer_is_member: bool,
        viewer_is_operator: bool,
    ) -> BTreeMap<String, String> {
        self.profile
            .iter()
            .filter(|(_, f)| match f.visibility {
                ProfileVisibility::Public => true,
                ProfileVisibility::Members => viewer_is_member || viewer_is_operator,
                ProfileVisibility::SelfOnly => {
                    viewer.map(|v| v == self.lct_id).unwrap_or(false) || viewer_is_operator
                }
            })
            .map(|(k, f)| (k.clone(), f.value.clone()))
            .collect()
    }

    /// A serializable view of this member with the profile filtered to what the
    /// viewer is allowed to see. Used by REST/MCP read paths so we never leak
    /// `ProfileField` internals (visibility tiers or self-only values) to callers.
    pub fn to_view(
        &self,
        viewer: Option<Uuid>,
        viewer_is_member: bool,
        viewer_is_operator: bool,
    ) -> MemberView {
        MemberView {
            lct_id: self.lct_id,
            name: self.name.clone(),
            skills: self.skills.clone(),
            profile: self.visible_profile(viewer, viewer_is_member, viewer_is_operator),
        }
    }
}

/// A filtered, serialization-ready view of a [`Member`]. The `profile` here is
/// the already-resolved `key → value` map the viewer is allowed to see; the
/// underlying visibility tier is not exposed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemberView {
    pub lct_id: Uuid,
    pub name: Option<String>,
    pub skills: BTreeSet<String>,
    pub profile: BTreeMap<String, String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IntroStatus {
    Pending,
    Accepted,
    Declined,
}

/// A member↔member introduction. Created by `request_intro` over the sealed
/// channel; resolved by the target via `respond_intro`. On acceptance, each
/// party can retrieve the other's pinned pubkey — all a direct member↔member
/// pair_channel needs.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Intro {
    pub id: Uuid,
    pub from_lct: Uuid,
    pub to_lct: Uuid,
    pub purpose: Option<String>,
    pub status: IntroStatus,
}

/// A governance discussion topic and its posts, in ledger order.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Topic {
    pub topic_id: Uuid,
    pub title: String,
    /// The member who opened it (the envelope signer), NOT the entry's
    /// `actor_lct_id` — the Sovereign witnesses every entry, so that field
    /// cannot answer "who said this".
    pub created_by: Uuid,
    pub created_at: DateTime<Utc>,
    /// Posts in ledger order. Ordering is the chain's, not a sort key's, so it
    /// is witnessed rather than asserted.
    pub posts: Vec<Post>,
}

/// One post in a topic.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Post {
    pub post_id: Uuid,
    pub body: String,
    pub posted_by: Uuid,
    pub posted_at: DateTime<Utc>,
    /// Ledger index of the entry that witnessed this post — the handle a reader
    /// uses to verify it independently (`/admin/ledger/:index`, `verify-ledger`).
    pub entry_index: u64,
}

impl HubState {
    /// What counts as a SEAT of `parent`, stated once.
    ///
    /// Extracted the moment `capacities_are_not_seats_and_do_not_count_toward_quorum`
    /// caught the two callers disagreeing: `seat_quorum` filtered by Office and
    /// `seat_occupants` did not, so a citizenship holder would have counted as a council
    /// signer. One rule expressed in two places is one rule that will drift.
    ///
    /// A seat is a sub-role of `parent` that is an **Office** and is **not retired**. A
    /// Capacity under the same parent is fractal and legitimate — it is simply not a chair
    /// anyone sits in on the body's behalf.
    fn seats_of(&self, parent: Uuid) -> impl Iterator<Item = &ProjectedRole> {
        self.roles.values().filter(move |r| {
            r.parent_role_lct_id == Some(parent)
                && !r.retired
                && r.role_kind == crate::events::RoleKind::Office
        })
    }

    /// The seats of `parent`, counted with N, O and M kept apart.
    ///
    /// Only sub-role **Offices** are seats. A Capacity sub-role is not a chair anyone can
    /// sit in on the body's behalf — it is a standing its holder carries — so it is not
    /// counted, and a retired Office is not counted either.
    pub fn seat_quorum(&self, parent: Uuid, required: u32) -> SeatQuorum {
        let (mut established, mut occupied) = (0usize, 0usize);
        for s in self.seats_of(parent) {
            established += 1;
            if s.occupant.is_some() { occupied += 1; }
        }
        SeatQuorum { established, occupied, required }
    }

    /// The entities that may sign for `parent` right now: the occupants of its seats.
    ///
    /// dp, 2026-09-10: *"the multi-sign can then only be done by entities paired with
    /// (filling) the council-member roles."* This is that sentence as a function — and it
    /// reads occupancy, never a list, which is the whole point of the migration.
    pub fn seat_occupants(&self, parent: Uuid) -> std::collections::BTreeSet<Uuid> {
        self.seats_of(parent).filter(|r| r.can_act()).filter_map(|r| r.occupant).collect()
    }

    /// The deepest role tree the hub will constitute, roots counted as 1.
    ///
    /// Roles are fractal in principle and bounded in practice: every traversal here is
    /// cycle-safe, but a tree that can grow without limit still turns rendering and
    /// quorum arithmetic into unbounded work driven by an operator's typing. Eight is
    /// generous — council → seat is two — and the number is named in the refusal so an
    /// operator who hits it learns the bound rather than the failure.
    pub const MAX_ROLE_DEPTH: usize = 8;

    /// The immediate sub-roles of `parent`, of either kind, retired included.
    ///
    /// Broader than [`Self::seats_of`] on purpose: rendering the structure must show what
    /// is there, and quorum arithmetic must count only chairs. Two questions, two
    /// functions, so neither answer can be borrowed for the other.
    pub fn children_of(&self, parent: Uuid) -> impl Iterator<Item = &ProjectedRole> {
        self.roles.values().filter(move |r| r.parent_role_lct_id == Some(parent))
    }

    /// The roles with no parent, in id order — the roots of the forest.
    pub fn root_roles(&self) -> impl Iterator<Item = &ProjectedRole> {
        self.roles.values().filter(|r| r.parent_role_lct_id.is_none())
    }

    /// `role`'s ancestors, nearest first, stopping at a root — **or at a cycle**.
    ///
    /// The cycle stop is not defensive decoration. Nothing in the ledger format prevents
    /// two `RoleCreated` entries from naming each other as parent: the ids are minted
    /// before the events are written, so a buggy or hostile writer can produce a ring, and
    /// a hub that cannot replay its own history is a hub that cannot boot. Every traversal
    /// in this file goes through this function for that reason.
    ///
    /// A cycle truncates the walk; it does not panic and does not loop. Callers that need
    /// to know *whether* they were truncated use [`Self::role_lineage`].
    pub fn role_ancestors(&self, role: Uuid) -> Vec<Uuid> {
        self.role_lineage(role).0
    }

    /// Ancestors nearest-first, plus whether the walk ended in a **cycle** rather than at
    /// a root. `true` means this role's lineage is unusable, which is a fact a renderer
    /// and a quorum both need and must not each rediscover.
    pub fn role_lineage(&self, role: Uuid) -> (Vec<Uuid>, bool) {
        let mut seen = std::collections::BTreeSet::new();
        seen.insert(role);
        let mut out = Vec::new();
        let mut cur = role;
        loop {
            let parent = match self.roles.get(&cur).and_then(|r| r.parent_role_lct_id) {
                None => return (out, false),
                Some(p) => p,
            };
            if !seen.insert(parent) {
                return (out, true);
            }
            out.push(parent);
            // A parent that names a role we do not have is a dangling edge, not a cycle:
            // the walk simply ends. Distinguishing the two matters — a dangling edge is a
            // partial ledger, a cycle is a corrupt one.
            if !self.roles.contains_key(&parent) {
                return (out, false);
            }
            cur = parent;
        }
    }

    /// The lineage outcome for one role, as the three-way fact the model already knows.
    ///
    /// Every consumer reads this rather than re-deriving from `role_lineage`'s boolean.
    /// The renderer, the API and any future quorum check must agree about what a missing
    /// parent means, and they will only agree if they ask the same function.
    pub fn lineage_of(&self, role: Uuid) -> Lineage {
        let parent = match self.roles.get(&role).and_then(|r| r.parent_role_lct_id) {
            None => return Lineage::Root,
            Some(p) => p,
        };
        let (walk, cyclic) = self.role_lineage(role);
        if cyclic {
            return Lineage::Circular;
        }
        // The walk stops at the first parent it does not hold; that id is the break.
        match walk.last() {
            Some(last) if !self.roles.contains_key(last) => {
                Lineage::Dangling { missing_parent: *last }
            }
            // A one-hop walk that found nothing is the same break, named directly.
            None => Lineage::Dangling { missing_parent: parent },
            _ => Lineage::Rooted,
        }
    }

    /// How deep `role` sits: a root is 1. A role in a cycle reports the length of the walk
    /// before the ring closed, so the number is always finite.
    pub fn role_depth(&self, role: Uuid) -> usize {
        self.role_ancestors(role).len() + 1
    }
    /// Build the projection from a ledger.
    pub fn project(ledger: &HubLedger) -> Self {
        let mut state = HubState::default();
        state.advance(ledger, 0);
        state
    }

    /// Fold ledger entries at position `from..` into this state and return the
    /// next unfolded position. The ledger is append-only (entries are never
    /// rewritten and `index == position`), so folding only the tail is exact —
    /// this is the primitive behind an incremental projection cache: keep a
    /// state plus its high-water position and re-fold only what's new, turning
    /// per-query projection from O(ledger) into O(appended).
    pub fn advance(&mut self, ledger: &HubLedger, from: usize) -> usize {
        let entries = ledger.entries();
        let start = from.min(entries.len());
        for entry in &entries[start..] {
            self.apply(&entry.event, entry.timestamp, entry.index);
            self.last_index = entry.index;
        }
        entries.len()
    }

    /// Append a pin to [`HubState::member_key_pins`]. The hex is kept as witnessed; the
    /// resolver compares decoded key bytes, never spellings (C10).
    fn record_pin(&mut self, member: Uuid, pubkey_hex: &str, source: crate::lct_resolve::PinSource, index: u64) {
        self.member_key_pins.entry(member).or_default().push(crate::lct_resolve::KeyPin {
            pubkey_hex: pubkey_hex.to_string(),
            source,
            ledger_index: index,
        });
    }

    pub(crate) fn apply(&mut self, event: &HubEvent, ts: DateTime<Utc>, index: u64) {
        match event {
            HubEvent::Genesis { hub_name, charter_hash, founding_sovereign_lct_id, .. } => {
                self.hub_name = hub_name.clone();
                self.charter_hash = Some(charter_hash.clone());
                self.founding_sovereign_lct_id = Some(*founding_sovereign_lct_id);
                // Sovereign is implicitly a member.
                self.member_since.entry(*founding_sovereign_lct_id).or_insert(index);
                self.members.entry(*founding_sovereign_lct_id)
                    .or_insert_with(|| Member {
                        lct_id: *founding_sovereign_lct_id,
                        name: Some("Sovereign".into()),
                        skills: BTreeSet::new(),
                        profile: std::collections::BTreeMap::new(),
                    });
            }
            HubEvent::MemberAdded {
                member_lct_id, member_name, member_pubkey_hex, trust_ceiling, ..
            } => {
                self.member_since.entry(*member_lct_id).or_insert(index);
                self.members.entry(*member_lct_id).or_insert_with(|| Member {
                    lct_id: *member_lct_id,
                    name: member_name.clone(),
                    skills: BTreeSet::new(),
                    profile: std::collections::BTreeMap::new(),
                });
                if let Some(pk) = member_pubkey_hex {
                    self.member_pubkeys.insert(*member_lct_id, pk.clone());
                    self.record_pin(*member_lct_id, pk, crate::lct_resolve::PinSource::MemberAdded, index);
                }
                if let Some(ceiling) = trust_ceiling {
                    self.member_ceilings.insert(*member_lct_id, *ceiling);
                }
            }
            // A withdrawal ends membership exactly as a removal does: same projection
            // consequences, different actor. Anything that treated them differently here
            // would leave a withdrawn member half-present — still keyed in the resolver on
            // the next restart, still counted in the skill index.
            HubEvent::MemberWithdrew { member_lct_id, .. }
            | HubEvent::MemberRemoved { member_lct_id, .. } => {
                if let Some(removed) = self.members.remove(member_lct_id) {
                    // Also drop from skill index.
                    for skill in &removed.skills {
                        if let Some(set) = self.skill_index.get_mut(skill) {
                            set.remove(member_lct_id);
                            if set.is_empty() {
                                self.skill_index.remove(skill);
                            }
                        }
                    }
                }
                // Drop the pinned channel key too — otherwise a removed member's
                // key lingers in the projection and gets re-seeded into the
                // resolver on the next serve restart (they'd still verify).
                self.member_pubkeys.remove(member_lct_id);
                self.member_ceilings.remove(member_lct_id);
                self.pin_refused.remove(member_lct_id);
                self.member_since.remove(member_lct_id);
            }
            HubEvent::MemberJoinRequested {
                request_id, member_lct_id, member_pubkey_hex, name, message,
                sponsor_note, requested_at, anchor_level, asserted_trust_ceiling,
                invite_party_id, invite_digest,
            } => {
                self.pending_joins.insert(*request_id, JoinRequest {
                    request_id: *request_id,
                    member_lct_id: *member_lct_id,
                    member_pubkey_hex: member_pubkey_hex.clone(),
                    name: name.clone(),
                    message: message.clone(),
                    sponsor_note: sponsor_note.clone(),
                    anchor_level: *anchor_level,
                    asserted_trust_ceiling: *asserted_trust_ceiling,
                    requested_at: *requested_at,
                    status: JoinStatus::Pending,
                    resolved_by: None,
                    reason: None,
                    resolved_at: None,
                    resolved_as: None,
                    invite_party_id: invite_party_id.clone(),
                    invite_digest: invite_digest.clone(),
                });
            }
            HubEvent::MemberJoinResolved {
                request_id, approved, resolved_by, reason, resolved_at, resolved_as,
            } => {
                let member_lct = self.pending_joins.get(request_id).map(|jr| jr.member_lct_id);
                if let Some(jr) = self.pending_joins.get_mut(request_id) {
                    jr.status = if *approved { JoinStatus::Approved } else { JoinStatus::Denied };
                    jr.resolved_by = Some(*resolved_by);
                    jr.reason = reason.clone();
                    jr.resolved_at = Some(*resolved_at);
                    jr.resolved_as = resolved_as.clone();
                }
                // Admission standing: a denial increments the repeat counter; an
                // approval (now a member) clears it.
                if let Some(lct) = member_lct {
                    if *approved {
                        self.admission.remove(&lct);
                    } else {
                        self.admission.entry(lct).or_default().denials += 1;
                    }
                }
            }
            HubEvent::MemberJoinReviewRequested {
                review_id, member_lct_id, plea, requested_at,
            } => {
                self.join_reviews.insert(*review_id, JoinReview {
                    review_id: *review_id,
                    member_lct_id: *member_lct_id,
                    plea: plea.clone(),
                    requested_at: *requested_at,
                    status: ReviewStatus::Pending,
                    resolved_by: None,
                    reason: None,
                    resolved_at: None,
                });
                self.admission.entry(*member_lct_id).or_default().reviews += 1;
            }
            HubEvent::MemberJoinReviewResolved {
                review_id, granted, resolved_by, reason, resolved_at,
            } => {
                let member_lct = self.join_reviews.get(review_id).map(|rv| rv.member_lct_id);
                if let Some(rv) = self.join_reviews.get_mut(review_id) {
                    rv.status = if *granted { ReviewStatus::Granted } else { ReviewStatus::Refused };
                    rv.resolved_by = Some(*resolved_by);
                    rv.reason = reason.clone();
                    rv.resolved_at = Some(*resolved_at);
                }
                // A granted review clears the auto-block: reset denials. The review
                // count keeps accumulating toward the cap until an operator reset.
                if *granted {
                    if let Some(lct) = member_lct {
                        if let Some(st) = self.admission.get_mut(&lct) { st.denials = 0; }
                    }
                }
            }
            HubEvent::MemberAdmissionReset { member_lct_id, .. } => {
                // Terminal backstop: full clear (denials + reviews).
                self.admission.remove(member_lct_id);
            }
            HubEvent::MemberSkillDeclared { member_lct_id, skill, .. } => {
                let key = skill.to_lowercase();
                if let Some(member) = self.members.get_mut(member_lct_id) {
                    member.skills.insert(key.clone());
                    self.skill_index.entry(key).or_default().insert(*member_lct_id);
                }
                // If member doesn't exist, silently ignore — event predates
                // their MemberAdded. (Real impl would error or queue.)
            }
            HubEvent::ChannelPinRefused { member, refused, .. } => {
                // The channel tool witnessed it only over the member's vouched key. A refusal for a
                // non-member is ignored, as the pin arm below ignores one.
                if *refused && self.members.contains_key(member) {
                    self.pin_refused.insert(*member);
                } else if !*refused {
                    self.pin_refused.remove(member);
                }
            }
            HubEvent::MemberKeyPinned { member_lct_id, member_pubkey_hex, .. } => {
                // Pin (or rotate — last write wins) the member's channel key.
                // Only for existing members: a pin for an unknown LCT is
                // ignored, same stance as the skill arm above.
                if self.members.contains_key(member_lct_id) {
                    self.member_pubkeys.insert(*member_lct_id, member_pubkey_hex.clone());
                    self.record_pin(*member_lct_id, member_pubkey_hex, crate::lct_resolve::PinSource::MemberKeyPinned, index);
                }
            }
            HubEvent::DeviceEnrolled {
                owner_lct_id, device_lct_id, device_pubkey_hex, device_class,
                enrolled_at, enrollment_version,
            } => {
                // Only an admitted member may enroll devices into a constellation.
                // Insert or rotate — last write wins; a re-enroll reactivates.
                if self.members.contains_key(owner_lct_id) {
                    self.enrolled_devices
                        .entry(*owner_lct_id)
                        .or_default()
                        .insert(*device_lct_id, crate::constellation::EnrolledDevice {
                            owner_lct_id: *owner_lct_id,
                            device_lct_id: *device_lct_id,
                            pubkey_hex: device_pubkey_hex.clone(),
                            device_class: device_class.clone(),
                            status: crate::constellation::DeviceStatus::Active,
                            enrolled_at: *enrolled_at,
                            enrollment_version: *enrollment_version,
                        });
                }
            }
            HubEvent::DeviceRevoked { owner_lct_id, device_lct_id } => {
                if let Some(devs) = self.enrolled_devices.get_mut(owner_lct_id) {
                    if let Some(d) = devs.get_mut(device_lct_id) {
                        d.status = crate::constellation::DeviceStatus::Revoked;
                    }
                }
            }
            HubEvent::IntroRequested { intro_id, from_lct, to_lct, purpose } => {
                self.intro_since.entry(*intro_id).or_insert(index);
                self.intros.entry(*intro_id).or_insert(Intro {
                    id: *intro_id,
                    from_lct: *from_lct,
                    to_lct: *to_lct,
                    purpose: purpose.clone(),
                    status: IntroStatus::Pending,
                });
            }
            HubEvent::IntroResponded { intro_id, responded_by, accepted } => {
                // Only the target may resolve, and only once (first response
                // wins; dispatch enforces this too — projection is defensive).
                if let Some(intro) = self.intros.get_mut(intro_id) {
                    if intro.status == IntroStatus::Pending && *responded_by == intro.to_lct {
                        intro.status = if *accepted { IntroStatus::Accepted } else { IntroStatus::Declined };
                    }
                }
            }
            HubEvent::MemberRenamed { member_lct_id, name, .. } => {
                // Renaming a member who has since been removed is a no-op on
                // projection, same as every other per-member event: the ledger
                // keeps the act, the roster does not resurrect the member.
                if let Some(member) = self.members.get_mut(member_lct_id) {
                    member.name = Some(name.clone());
                }
            }
            HubEvent::MemberProfileUpdated { member_lct_id, fields, visibilities, .. } => {
                if let Some(member) = self.members.get_mut(member_lct_id) {
                    for (k, v) in fields {
                        if v.is_empty() {
                            member.profile.remove(k);
                        } else {
                            // A value-only update PRESERVES the field's existing
                            // tier (the documented contract) — defaulting an
                            // omitted tier to Members silently disclosed a
                            // SelfOnly field to all members (review 2026-07-23).
                            // Only a brand-new field defaults to Members.
                            let visibility = visibilities.get(k).copied().unwrap_or_else(|| {
                                member
                                    .profile
                                    .get(k)
                                    .map(|f| f.visibility)
                                    .unwrap_or_default()
                            });
                            member.profile.insert(k.clone(), ProfileField {
                                value: v.clone(),
                                visibility,
                            });
                        }
                    }
                }
            }
            HubEvent::TopicCreated { topic_id, title, created_by } => {
                // Idempotent on replay and stable under re-projection: a repeated
                // topic_id keeps the FIRST creation rather than resetting posts.
                self.topics.entry(*topic_id).or_insert_with(|| Topic {
                    topic_id: *topic_id,
                    title: title.clone(),
                    created_by: *created_by,
                    created_at: ts,
                    posts: Vec::new(),
                });
            }
            HubEvent::PostAdded { topic_id, post_id, body, posted_by } => {
                // A post to an unknown topic is DROPPED rather than creating a
                // ghost topic with no title or author. The write path refuses it
                // (see rest.rs `AddPost`), so reaching here means either a
                // hand-crafted ledger or a future event we do not understand —
                // and inventing a topic to hold it would put state ahead of what
                // was actually witnessed.
                if let Some(topic) = self.topics.get_mut(topic_id) {
                    if !topic.posts.iter().any(|p| p.post_id == *post_id) {
                        topic.posts.push(Post {
                            post_id: *post_id,
                            body: body.clone(),
                            posted_by: *posted_by,
                            posted_at: ts,
                            entry_index: index,
                        });
                    }
                }
            }
            // ── Role entities (PRD_ROLE_ENTITIES_AND_SUBROLES Sprint 1) ──────────────
            HubEvent::RoleCreated {
                role_lct_id, role, role_kind, charter, parent_role_lct_id, initial_occupant, created_by,
            } => {
                // Idempotent on replay: a second create for the same LCT must not wipe an
                // occupancy log the later events already built. A ledger is replayed from
                // zero on every boot, so "insert only if absent" is the difference between
                // rebuilding state and destroying it.
                //
                // `initial_occupant` makes a Capacity's founding fill part of the CREATING
                // act rather than a second entry that might never be written. That is what
                // makes `Capacity && occupant.is_none() && !retired` unreachable from a
                // well-formed ledger — see `RoleCreated::initial_occupant`.
                self.roles.entry(*role_lct_id).or_insert_with(|| ProjectedRole {
                    role_lct_id: *role_lct_id,
                    role: role.clone(),
                    role_kind: role_kind.clone(),
                    charter: charter.clone(),
                    parent_role_lct_id: *parent_role_lct_id,
                    occupant: *initial_occupant,
                    retired: false,
                    occupancy_log: match initial_occupant {
                        None => Vec::new(),
                        // The founding fill is a real occupancy change and belongs in the
                        // log: "held from creation" must be readable, or a capacity's record
                        // would start with its END.
                        Some(who) => vec![RoleOccupancyChange {
                            entry_index: index, at: ts, occupant: Some(*who), by: *created_by,
                        }],
                    },
                    quorum_m: None,
                });
            }
            HubEvent::RoleAssigned { role, role_lct_id, assigned_to, assigned_by } => {
                // Fill OR rotate. A ledger written before RoleCreated existed carries
                // RoleAssigned with no preceding create, so the role is materialised here
                // rather than dropped — otherwise every historical assignment on the live
                // fleet hub would project to nothing.
                let e = self.roles.entry(*role_lct_id).or_insert_with(|| ProjectedRole {
                    role_lct_id: *role_lct_id,
                    role: role.clone(),
                    // A pre-RoleCreated ledger says nothing about kind. Office is the
                    // conservative default: it keeps the role COUNTED, where guessing
                    // Capacity would quietly drop it out of any future quorum cardinality.
                    role_kind: crate::events::RoleKind::Office,
                    charter: None,
                    parent_role_lct_id: None,
                    occupant: None,
                    retired: false,
                    occupancy_log: Vec::new(),
                    quorum_m: None,
                });
                e.occupant = Some(*assigned_to);
                e.occupancy_log.push(RoleOccupancyChange {
                    entry_index: index, at: ts, occupant: Some(*assigned_to), by: *assigned_by,
                });
            }
            HubEvent::RoleRetired { role_lct_id, .. } => {
                // Struck from the constitution, not deleted: identity, tensor and history
                // stay readable. Only its standing in the present changes, which is what
                // keeps N honest when a seat is genuinely abolished rather than emptied.
                if let Some(e) = self.roles.get_mut(role_lct_id) {
                    e.retired = true;
                }
            }
            HubEvent::RoleVacated { role_lct_id, vacated_by, .. } => {
                // The role SURVIVES: only the seat empties. Nothing is removed from the map,
                // which is what keeps the tensor and the history that the merit ruling
                // protects.
                if let Some(e) = self.roles.get_mut(role_lct_id) {
                    e.occupant = None;
                    e.occupancy_log.push(RoleOccupancyChange {
                        entry_index: index, at: ts, occupant: None, by: *vacated_by,
                    });
                }
            }
            HubEvent::CouncilMirrored { council_role_lct_id, seats, required_m, mirrored_by, .. } => {
                // At most one council tree per hub. A second mirror on the chain is a write
                // path that skipped its refusal; the projection keeps the first rather than
                // letting replay fork the council into two bodies.
                if self.mirrored_council.is_none() {
                self.mirrored_council = Some(*council_role_lct_id);
                let entry = |occupant: Option<Uuid>| match occupant {
                    None => Vec::new(),
                    Some(who) => vec![RoleOccupancyChange {
                        entry_index: index, at: ts, occupant: Some(who), by: *mirrored_by,
                    }],
                };
                self.roles.entry(*council_role_lct_id).or_insert_with(|| ProjectedRole {
                    role_lct_id: *council_role_lct_id,
                    role: web4_core::role::SocietyRole::Custom(COUNCIL_ROLE_NAME.into()),
                    role_kind: crate::events::RoleKind::Office,
                    charter: None,
                    parent_role_lct_id: None,
                    // The council itself is a body, not a chair anyone sits in.
                    occupant: None,
                    retired: false,
                    occupancy_log: Vec::new(),
                    quorum_m: Some(normalize_required_m(*required_m)),
                });
                for seat in seats {
                    self.roles.entry(seat.seat_role_lct_id).or_insert_with(|| ProjectedRole {
                        role_lct_id: seat.seat_role_lct_id,
                        role: web4_core::role::SocietyRole::Custom(COUNCIL_SEAT_NAME.into()),
                        role_kind: crate::events::RoleKind::Office,
                        charter: None,
                        parent_role_lct_id: Some(*council_role_lct_id),
                        occupant: Some(seat.occupant),
                        retired: false,
                        occupancy_log: entry(Some(seat.occupant)),
                        quorum_m: None,
                    });
                }
                } // else: a second mirror on the chain is ignored (see above)
            }
            HubEvent::RoleQuorumSet { role_lct_id, required_m, .. } => {
                // M changes ONLY here. A retired body keeps its last M on the record but a
                // retired role decides nothing, so this does not resurrect it.
                if let Some(e) = self.roles.get_mut(role_lct_id) {
                    if !e.retired {
                        e.quorum_m = Some(normalize_required_m(*required_m));
                    }
                }
            }
            HubEvent::EventRecorded { .. }
            | HubEvent::CharterAmended { .. }
            | HubEvent::LawAmended { .. }
            // Vault-unlock events are audit-only: the witnessed record of a
            // tier-2 M-of-N decision. They don't change member/role/pair state.
            | HubEvent::VaultUnlockRequested { .. }
            | HubEvent::VaultUnlockAttested { .. }
            | HubEvent::VaultUnlockResolved { .. }
            // How the hub was ignited: audit-only, like the vault-unlock records.
            | HubEvent::HubIgnited { .. }
            | HubEvent::IgnitionHeld { .. }
            | HubEvent::IgnitionReleased { .. }
            // Referenced acts are thin witnessed records; the substance lives at
            // pointer_uri, not in HubState (their act_id is indexed below).
            => {
                // Not projected into HubState yet — these affect society.json /
                // charter.json / hub-law.yaml instead. Future sprints surface
                // them here too.
            }
            // R7 reputation: fold the delta into the (subject, role) tensors. The
            // hub applies the delta (via T3/V3::apply_delta); the *weights* that
            // produced it are a society-law hook, computed by the recorder.
            HubEvent::ReputationRecorded { delta, applied } => {
                use web4_core::r6::DeltaClass;
                // F0.1 (R7a): the class gate. `applied` was decided at record
                // time (law mode × class) and is honored on replay — but the
                // fold re-checks the class as a belt-and-braces invariant: an
                // event claiming `applied` for a non-Conduct delta (corrupt or
                // adversarial) folds NOTHING. Infra never scores as conduct.
                if *applied && delta.class == DeltaClass::Conduct {
                    // Anchor cap, site 2 of 2: the ceiling this member was admitted
                    // under (site 1 is the admission-time validation in
                    // `law::evaluate_anchor_ceiling`). Read BEFORE the entry()
                    // borrow, and read from the projection — never from live law —
                    // so replay of the same ledger projects the same tensors.
                    //
                    // Members are keyed by Uuid; reputation subjects are the same
                    // ids stringified (see `resolve_sponsor_verdict`). A subject
                    // that is not a member of this hub parses to no Uuid and is
                    // uncapped, which is correct: this society priced no anchor for
                    // an entity it never admitted.
                    let ceiling = Uuid::parse_str(&delta.subject_lct)
                        .ok()
                        .and_then(|id| self.member_ceilings.get(&id).copied());
                    let rep = self
                        .reputation
                        .entry((delta.subject_lct.clone(), delta.role_lct.clone()))
                        .or_insert_with(|| RoleReputation::new(ts));
                    for (dim, td) in &delta.t3_delta {
                        if let Some(d) = trust_dim(dim) {
                            rep.t3.apply_delta(d, td.change);
                        }
                    }
                    for (dim, td) in &delta.v3_delta {
                        if let Some(d) = value_dim(dim) {
                            rep.v3.apply_delta(d, td.change);
                        }
                    }
                    // Fail-closed provenance: the bucket is only as strong as the
                    // weakest delta that fed it. A placeholder-attested delta pins the
                    // bucket to `placeholder` and no later hardware delta can upgrade
                    // the placeholder-era observations back to `hardware`.
                    // Clamp AFTER the fold, and say so when it bites. T3 only:
                    // the ceiling prices identity-evidence certainty ("how sure are
                    // we these acts came from this entity and not a copy"), which is
                    // a property of trust. V3 records value actually delivered and
                    // is not bounded by how the deliverer is anchored.
                    rep.ceiling = ceiling;
                    if let Some(c) = ceiling {
                        if rep.t3.clamp_to(c) {
                            rep.saturations += 1;
                        }
                    }
                    rep.sovereign_strength = rep.sovereign_strength.min(delta.sovereign_strength);
                    rep.observations += 1;
                    rep.last_updated = ts;
                    self.reputation_ingest.applied += 1;
                } else {
                    match delta.class {
                        DeltaClass::Conduct => self.reputation_ingest.held_classify_only += 1,
                        DeltaClass::Infra => self.reputation_ingest.held_infra += 1,
                        DeltaClass::Unclassified => self.reputation_ingest.held_unclassified += 1,
                    }
                }
            }
            HubEvent::DegradedReconciled { count, last_ts, by_source, .. } => {
                self.degraded.reconciliations += 1;
                self.degraded.entries += u64::from(*count);
                for (src, n) in by_source {
                    *self.degraded.by_source.entry(src.clone()).or_insert(0) += u64::from(*n);
                }
                self.degraded.last_reconciled = Some(*last_ts);
            }
            HubEvent::ObligationOpened {
                request_id,
                subject_lct,
                role_lct,
                due_at,
                criticality,
                opened_at,
            } => {
                // Keep-first: a duplicate ObligationOpened for a live request_id
                // must NOT overwrite (that would let a subject reset its own
                // deadline clock). The channel handler already rejects re-opens
                // deny+warn; this is the projection-level backstop so any that
                // slip through (e.g. a concurrent-witness race) can't reset the
                // clock — the original opened_at/due_at stand.
                self.obligations.entry(request_id.clone()).or_insert_with(|| Obligation {
                    subject_lct: subject_lct.clone(),
                    role_lct: role_lct.clone(),
                    due_at: *due_at,
                    criticality: *criticality,
                    opened_at: *opened_at,
                });
            }
            HubEvent::ObligationResolved { request_id, outcome, resolved_at, .. } => {
                // First resolution wins, as on the commitments side.
                if self.obligations.remove(request_id).is_some() {
                    self.obligations_resolved.insert(request_id.clone(), (outcome.clone(), *resolved_at));
                }
            }
            HubEvent::CommitmentOpened { .. }
            | HubEvent::CommitmentAcknowledged { .. }
            | HubEvent::CommitmentMoved { .. }
            | HubEvent::CommitmentBackupChanged { .. }
            | HubEvent::CommitmentEscalated { .. }
            | HubEvent::CommitmentResolved { .. }
            | HubEvent::NudgeDelivered { .. } => {
                // A contact who joined is folded as the member they became (K5b2).
                let event = self.invites.canonical_event(event);
                crate::commitments::fold(&mut self.commitments, &event, ts, index);
            }
            HubEvent::ContactBound { party_id, member_lct_id, .. } => {
                let member = member_lct_id.to_string();
                if self.invites.check(event).is_ok()
                    && crate::commitments::bind_conflict(&self.commitments, party_id, &member).is_none()
                {
                    self.invites.fold(event);
                    crate::commitments::rebind(&mut self.commitments, party_id, &member);
                    crate::chapter::rebind(&mut self.chapter, party_id, &member);
                }
            }
            // One entry moves the event and its open items, so both follow it or neither does.
            HubEvent::ChapterEventMoved { .. } => {
                if crate::chapter::check(&self.chapter, event).is_ok() {
                    crate::commitments::fold(&mut self.commitments, event, ts, index);
                    crate::chapter::fold(&mut self.chapter, event, ts, index);
                }
            }
            HubEvent::CommitteeSet { .. }
            | HubEvent::ChapterEventPlanned { .. }
            | HubEvent::ChapterEventClosed { .. }
            | HubEvent::ChapterChecklistSet { .. }
            | HubEvent::RequestReceived { .. }
            | HubEvent::RequestPassed { .. }
            | HubEvent::CommitteeMessaged { .. }
            | HubEvent::CommitteePlanSet { .. }
            | HubEvent::CommitteeNeedPosted { .. }
            | HubEvent::CommitteeNeedOffered { .. }
            | HubEvent::CommitteeNeedClosed { .. }
            | HubEvent::ChapterActProposed { .. }
            | HubEvent::ChapterActDiscarded { .. }
            | HubEvent::ChapterRoleHeld { .. }
            | HubEvent::RoleOffered { .. }
            | HubEvent::RoleOfferConfirmed { .. }
            | HubEvent::RoleOfferAnswered { .. }
            | HubEvent::ChapterRoleNoticeGiven { .. }
            | HubEvent::AgentSeated { .. }
            | HubEvent::AgentSeatConfirmed { .. }
            | HubEvent::AgentSeatEnded { .. }
            | HubEvent::AgentSeatActed { .. }
            | HubEvent::IntakeFiltered { .. }
            | HubEvent::IntakeReleased { .. }
            | HubEvent::IntakeListChanged { .. }
            | HubEvent::ClientRegistered { .. }
            | HubEvent::ClientRevoked { .. }
            | HubEvent::ClientRenamed { .. }
            | HubEvent::ClientKeySet { .. }
            | HubEvent::ClientActReported { .. }
            | HubEvent::PartyCredentialsVoided { .. }
            | HubEvent::ChapterCitizenJoined { .. }
            | HubEvent::ChapterCitizenLeft { .. }
            | HubEvent::ChapterPrefsChanged { .. }
            | HubEvent::ChapterAddressChanged { .. }
            | HubEvent::ChapterEventListed { .. }
            | HubEvent::ChapterRecapPublished { .. }
            | HubEvent::ChapterBroadcastSent { .. }
            | HubEvent::ChapterMaintainerAppointed { .. }
            | HubEvent::ChapterMaintainerRevoked { .. }
            | HubEvent::ChapterPageSet { .. }
            | HubEvent::ChapterPageProposed { .. }
            | HubEvent::ChapterPageDiscarded { .. }
            | HubEvent::ChapterAgentAsked { .. }
            | HubEvent::ChapterAgentAnswered { .. } => {
                crate::chapter::fold(&mut self.chapter, event, ts, index);
            }
            HubEvent::InviteRevoked { .. } => self.invites.fold(event),
            // Member-of routing (PRD_MEMBER_OF_ROUTING). Ids arrive as strings, already validated
            // at intake; one that is not canonical is not routable and is not projected (same
            // stance as the LctPublished arm below).
            HubEvent::RouterRegistered { router_lct, member, issued_at } => {
                if let Ok(r) = crate::ids::CanonicalLctId::parse(router_lct) {
                    // One router LCT per member is enforced at intake (rev 7: a different LCT is
                    // refused, retire first), and a router only ever leaves by `RouterRetired` — never
                    // dropped here, so its children are never orphaned without an alarm.
                    let m = crate::ids::HubMemberId::from_uuid(*member);
                    let mark = self.router_mark.entry(r.clone()).or_insert(*issued_at);
                    *mark = (*mark).max(*issued_at);
                    self.routers.insert(r, RouterEntry { member: m, issued_at: *issued_at, registered_at: index });
                }
            }
            HubEvent::ReferencedAct { act, on_behalf_of, .. } => {
                // First witness wins: a later act-as cannot claim an act_id (the daemon refuses it at
                // intake); a later ordinary act with the same id is not indexed. Deterministic on replay.
                self.act_index.entry(act.act_id).or_insert(index);
                self.last_act_by_member.insert(act.actor_lct, (index, ts));
                if let Some(a) = on_behalf_of {
                    self.last_act_by_lct.insert(a.lct.clone(), (index, ts));
                }
            }
            HubEvent::RouterRetired { router_lct } => {
                self.routers.remove(router_lct.as_str());
            }
            HubEvent::MemberOfReported { member, of, consent } => {
                if let (Ok(x), Ok(y)) = (crate::ids::CanonicalLctId::parse(member), crate::ids::CanonicalLctId::parse(of)) {
                    self.member_of_at.insert(x.clone(), index);
                    self.member_of_consent_key.insert(x.clone(), consent.pubkey_hex.clone());
                    if let Ok(at) = DateTime::parse_from_rfc3339(&consent.issued_at) {
                        self.member_of_mark.insert(x.clone(), at.with_timezone(&Utc));
                    }
                    self.member_of.insert(x, y);
                }
            }
            HubEvent::MemberOfWithdrawn { member, by } => {
                self.member_of.remove(member.as_str());
                self.member_of_at.remove(member.as_str());
                self.member_of_consent_key.remove(member.as_str());
                // Only the member's own withdrawal carries its `issued_at`; a router's does not move
                // the mark (rev 5) — every consent a replay could use is already at or below it.
                if let crate::events::MemberOfWithdrawnBy::Member { consent, .. } = by {
                    if let (Ok(x), Ok(at)) = (crate::ids::CanonicalLctId::parse(member), DateTime::parse_from_rfc3339(&consent.issued_at)) {
                        self.member_of_mark.insert(x, at.with_timezone(&Utc));
                    }
                }
            }
            HubEvent::LctPublished { lct_id, document, published_by, provenance, published_at } => {
                // Republish of the same key overwrites in place and bumps
                // version; the id is pubkey-derived, so "same id" IS "same key".
                // The ledger carries the id as a string; the publish route re-derived it from the
                // document's binding key before witnessing, so it has the canonical shape. One that
                // does not would have been unreachable as presence anyway, so it is not registered
                // (measured on HUB 2026-10-03: 58 of 58 live entries canonical).
                let Ok(key) = crate::ids::CanonicalLctId::parse(lct_id) else { return; };
                // A terminal status is terminal (CBP #934): a document that would move a Void or Slashed
                // LCT back to Active or Dormant is never registered, whatever order the ledger landed in.
                // The publish route refuses it first; this holds on replay and against a race.
                if self.lct_status_regression(&key, document).is_some() { return; }
                let version = self.registry.get(&key).map_or(1, |e| e.version + 1);
                self.fold_opkeys(&key, document);
                self.registry.insert(key, RegistryEntry {
                    document: document.clone(),
                    provenance: *provenance,
                    published_by: crate::ids::HubMemberId::from_uuid(*published_by),
                    published_at: *published_at,
                    version,
                });
            }
            HubEvent::LctRotated { old, new, .. } => {
                // The route verified both signatures and both documents before witnessing. A pair
                // already folded is never folded twice (the route answers with the first index).
                let (Ok(old), Ok(new)) = (crate::ids::CanonicalLctId::parse(old),
                    crate::ids::CanonicalLctId::parse(new)) else { return; };
                if self.rotation_index(&old, &new).is_none() {
                    self.lct_successors.entry(old.clone()).or_default().push((new.clone(), index));
                    self.lct_predecessors.entry(new).or_default().push((old, index));
                }
            }
            HubEvent::LctPredecessorAttested { old, new, attested_by, issued_at, .. } => {
                // The route verified before witnessing. E4: the same pair is folded into the first LIVE entry;
                // after a withdrawal, a fresh attestation of the pair is a new edge (CBP).
                let (Ok(old), Ok(new)) = (crate::ids::CanonicalLctId::parse(old),
                    crate::ids::CanonicalLctId::parse(new)) else { return; };
                if self.attestation_index(&old, &new).is_none() {
                    self.lct_attested_successors.entry(old.clone()).or_default()
                        .push((new.clone(), index, attested_by.clone()));
                    self.lct_attested_predecessors.entry(new).or_default().push((old, index, attested_by.clone()));
                    self.lct_attestation_issued_at.insert(index, issued_at.clone());
                }
            }
            HubEvent::LctPredecessorAttestationWithdrawn { old, new, attestation_index, issued_at, .. } => {
                let (Ok(old), Ok(new)) = (crate::ids::CanonicalLctId::parse(old),
                    crate::ids::CanonicalLctId::parse(new)) else { return; };
                // Only the live entry it names; a stale or repeated withdrawal changes nothing.
                if self.attestation_index(&old, &new) == Some(*attestation_index) {
                    let drop = |m: &mut BTreeMap<crate::ids::CanonicalLctId, Vec<(crate::ids::CanonicalLctId, u64, String)>>,
                                k: &crate::ids::CanonicalLctId| {
                        if let Some(v) = m.get_mut(k) {
                            v.retain(|(_, i, _)| i != attestation_index);
                            if v.is_empty() { m.remove(k); }
                        }
                    };
                    drop(&mut self.lct_attested_successors, &old);
                    drop(&mut self.lct_attested_predecessors, &new);
                    let attested_issued_at = self.lct_attestation_issued_at.get(attestation_index).cloned()
                        .unwrap_or_default();
                    self.lct_attestations_withdrawn.push(crate::lct_attest::WithdrawnAttestation { old, new,
                        index: *attestation_index, withdrawn_at: index, attested_issued_at,
                        withdrawal_issued_at: issued_at.clone() });
                }
            }
            HubEvent::CouncilMemberAdded { member_lct_id, member_pubkey_hex, member_name, .. } => {
                self.council_holders.insert(*member_lct_id);
                self.council_pubkeys.insert(*member_lct_id, member_pubkey_hex.clone());
                self.record_pin(*member_lct_id, member_pubkey_hex, crate::lct_resolve::PinSource::CouncilMemberAdded, index);
                // Council holders are also members (co-Sovereigns participate
                // in chapter life). Auto-add them to the member registry if
                // not already present, so /admin/members shows them.
                self.member_since.entry(*member_lct_id).or_insert(index);
                self.members.entry(*member_lct_id).or_insert_with(|| Member {
                    lct_id: *member_lct_id,
                    name: member_name.clone(),
                    skills: BTreeSet::new(),
                    profile: std::collections::BTreeMap::new(),
                });
                // Rebalance N component of threshold if set.
                if let Some((m, _)) = self.council_threshold {
                    let n = (self.council_holders.len() + 1) as u32;
                    self.council_threshold = Some((m, n));
                }
            }
            HubEvent::CouncilMemberRemoved { member_lct_id, .. } => {
                self.council_holders.remove(member_lct_id);
                self.council_pubkeys.remove(member_lct_id);
                if let Some((m, _)) = self.council_threshold {
                    let n = (self.council_holders.len() + 1) as u32;
                    // If removing a holder drops N below M, clamp M to N.
                    let m_clamped = m.min(n.max(1));
                    self.council_threshold = Some((m_clamped, n));
                }
            }
            HubEvent::CouncilThresholdChanged { new_m, .. } => {
                let n = (self.council_holders.len() + 1) as u32;
                let m = (*new_m).clamp(1, n.max(1));
                self.council_threshold = Some((m, n));
                self.council_threshold_requested = Some(normalize_required_m(*new_m));
            }
            HubEvent::PairingRequested {
                pair_id, initiator_lct_id, counterparty_lct_id,
                purpose, proposed_at, expires_at,
                initiator_ephemeral_pub_hex,
            } => {
                // Idempotent: if a pair with this id already exists
                // (replay scenario), keep the original — the ledger's
                // chain integrity says the first occurrence wins.
                self.pair_since.entry(*pair_id).or_insert(index);
                self.pairs.entry(*pair_id).or_insert_with(|| PairState {
                    id: *pair_id,
                    initiator: *initiator_lct_id,
                    counterparty: *counterparty_lct_id,
                    purpose: purpose.clone(),
                    status: PairStatus::Pending,
                    proposed_at: *proposed_at,
                    expires_at: *expires_at,
                    confirmed_at: None,
                    revoked_at: None,
                    revocation_kind: None,
                    revocation_reason: None,
                    message_count: 0,
                    initiator_ephemeral_pub_hex: initiator_ephemeral_pub_hex.clone(),
                    counterparty_ephemeral_pub_hex: None,
                });
            }
            HubEvent::PairingConfirmed { pair_id, confirmed_by, counterparty_ephemeral_pub_hex } => {
                // Confirmation is only valid from the counterparty
                // (REST layer enforces this; here we defensively
                // re-check so a hand-crafted ledger entry can't
                // sneak through projection).
                if let Some(p) = self.pairs.get_mut(pair_id) {
                    if p.status == PairStatus::Pending
                        && *confirmed_by == p.counterparty
                    {
                        p.status = PairStatus::Active;
                        p.confirmed_at = Some(ts);
                        // Sprint F: record counterparty's ephemeral if supplied.
                        if counterparty_ephemeral_pub_hex.is_some() {
                            p.counterparty_ephemeral_pub_hex =
                                counterparty_ephemeral_pub_hex.clone();
                        }
                    }
                    // Else: confirmation from non-counterparty, or
                    // already-active/revoked — silent no-op. The
                    // REST layer should have prevented this; not
                    // worth crashing projection if it slips through.
                }
            }
            HubEvent::PairingRevoked {
                pair_id, revoked_by: _, revocation_kind, reason,
            } => {
                if let Some(p) = self.pairs.get_mut(pair_id) {
                    // Revocation is allowed from either party; chapter
                    // law / V2-9 council enforcement is the only way to
                    // restrict who can revoke. Once revoked, stays
                    // revoked (subsequent revoke events are no-ops).
                    if p.status != PairStatus::Revoked {
                        p.status = PairStatus::Revoked;
                        p.revoked_at = Some(ts);
                        p.revocation_kind = Some(revocation_kind.clone());
                        p.revocation_reason = reason.clone();
                    }
                }
            }
            HubEvent::PairMessagePosted { pair_id, .. } => {
                // Sprint D: bump per-pair message_count. The actual
                // payload lives in the sidecar (HubStore::append_pair_message);
                // projection just counts that a message happened. This
                // is what feeds V3 trust accrual in Sprint G.
                if let Some(p) = self.pairs.get_mut(pair_id) {
                    p.message_count = p.message_count.saturating_add(1);
                }
            }
        }
    }

    /// Members who declared a skill matching the query (case-insensitive substring).
    pub fn find_skill(&self, query: &str) -> Vec<&Member> {
        let q = query.to_lowercase();
        let mut out = Vec::new();
        let mut seen: BTreeSet<Uuid> = BTreeSet::new();
        for (skill, lct_ids) in &self.skill_index {
            if skill.contains(&q) {
                for id in lct_ids {
                    if seen.insert(*id) {
                        if let Some(m) = self.members.get(id) {
                            out.push(m);
                        }
                    }
                }
            }
        }
        out
    }

    pub fn member_count(&self) -> usize { self.members.len() }
}

/// The `(purpose, pubkey_hex)` pairs a document vouches validly.
fn valid_opkeys(doc: &web4_core::lct::Lct) -> BTreeSet<(String, String)> {
    doc.valid_operational_keys().into_iter().map(|(p, k)| (p, k.to_hex())).collect()
}

impl HubState {
    /// LCT identity convergence Slice C, C7. Per purpose P, with `seen(P)` = every key this LCT has
    /// validly carried for P: when the incoming document vouches a P key this LCT has never carried, it
    /// supersedes every previously carried P key it does not itself carry. Only the binding-key holder
    /// can mint a never-carried key, so only the subject can cause a supersession (a relayer can only
    /// reassemble old vouches). A key still carried is never superseded, so `{K0}` → `{K0, K1}`
    /// supersedes nothing. A removal that introduces nothing supersedes nothing either (stated cost:
    /// to revoke, rotate in one publish). Record-only: it never refuses a historical event on replay.
    fn fold_opkeys(&mut self, id: &crate::ids::CanonicalLctId, doc: &web4_core::lct::Lct) {
        let incoming = valid_opkeys(doc);
        let seen = self.seen_opkeys.entry(id.clone()).or_default();
        let purposes: BTreeSet<&String> = incoming.iter().map(|(p, _)| p).collect();
        let mut superseded = Vec::new();
        for p in purposes {
            let inc_p: BTreeSet<&(String, String)> = incoming.iter().filter(|(q, _)| q == p).collect();
            let seen_p: BTreeSet<&(String, String)> = seen.iter().filter(|(q, _)| q == p).collect();
            if inc_p.difference(&seen_p).next().is_some() {
                superseded.extend(seen_p.difference(&inc_p).map(|k| (*k).clone()));
            }
        }
        seen.extend(incoming);
        if !superseded.is_empty() {
            self.superseded_opkeys.entry(id.clone()).or_default().extend(superseded);
        }
    }

    /// Slice E: the index of the LIVE `LctPredecessorAttested` for `old ⇢ new`, if there is one.
    pub fn attestation_index(&self, old: &crate::ids::CanonicalLctId, new: &crate::ids::CanonicalLctId) -> Option<u64> {
        self.lct_attested_successors.get(old)?.iter().find(|(n, _, _)| n == new).map(|(_, i, _)| *i)
    }

    /// Slice E's ONE "live" predicate (Legion): `c` has a live successor of either kind. A verified D4 edge is
    /// always live; an attested one is live until withdrawn. Used by E3 and by the D-b1 cycle guard (E3a).
    pub fn lct_has_live_successor(&self, c: &crate::ids::CanonicalLctId) -> bool {
        self.lct_successors.get(c).is_some_and(|v| !v.is_empty())
            || self.lct_attested_successors.get(c).is_some_and(|v| !v.is_empty())
    }

    /// The same predicate for predecessors (E3's join rule, E-9).
    pub fn lct_has_live_predecessor(&self, c: &crate::ids::CanonicalLctId) -> bool {
        self.lct_predecessors.get(c).is_some_and(|v| !v.is_empty())
            || self.lct_attested_predecessors.get(c).is_some_and(|v| !v.is_empty())
    }

    /// Slice D-b1: the index of the `LctRotated` that witnessed `old → new`, if that pair was folded.
    pub fn rotation_index(&self, old: &crate::ids::CanonicalLctId, new: &crate::ids::CanonicalLctId) -> Option<u64> {
        self.lct_successors.get(old)?.iter().find(|(n, _)| n == new).map(|(_, i)| *i)
    }

    /// The first refusal reason for publishing `doc` over `id`'s current document on status grounds:
    /// `(current, incoming)` when the current status is terminal (`Void`, `Slashed`) and the incoming one
    /// is not. A leaked binding key could otherwise republish a revoked LCT as `Active` and act or rotate
    /// with it again, so revocation would last only until the next publish. Terminal → terminal
    /// (Void ↔ Slashed) and every move out of `Active` / `Dormant` stay allowed.
    pub fn lct_status_regression(&self, id: &crate::ids::CanonicalLctId, doc: &web4_core::lct::Lct)
        -> Option<(web4_core::lct::LctStatus, web4_core::lct::LctStatus)> {
        use web4_core::lct::LctStatus::{Slashed, Void};
        let current = &self.registry.get(id)?.document.status;
        let terminal = |s: &web4_core::lct::LctStatus| matches!(s, Void | Slashed);
        (terminal(current) && !terminal(&doc.status)).then(|| (current.clone(), doc.status.clone()))
    }

    /// C7, the publish-route check: the first validly vouched `(purpose, pubkey_hex)` in `doc` that
    /// this LCT has already superseded, if any. Such a document is refused before it is witnessed.
    pub fn opkey_rollback(&self, id: &crate::ids::CanonicalLctId, doc: &web4_core::lct::Lct)
        -> Option<(String, String)> {
        let superseded = self.superseded_opkeys.get(id)?;
        valid_opkeys(doc).into_iter().find(|k| superseded.contains(k))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hub::HubPaths;
    use crate::identity::IdentityFile;
    use crate::ledger::HubLedger;
    use crate::store::FileBackend;
    use chrono::Utc;
    use tempfile::tempdir;
    use web4_core::lct::EntityType;

    async fn make_ledger_with(events: Vec<(Uuid, &web4_core::crypto::KeyPair, HubEvent)>)
        -> (tempfile::TempDir, HubLedger)
    {
        let tmp = tempdir().unwrap();
        let chap = tmp.path().join("chap");
        std::fs::create_dir_all(&chap).unwrap();
        let store: Box<dyn crate::store::HubStore> =
            Box::new(FileBackend::new(HubPaths::new(chap)));
        let mut ledger = HubLedger::open(store).await.unwrap();
        for (actor, kp, event) in events {
            // First event must be Genesis; for tests we treat all as plain entries
            // but use write_genesis for the first.
            if ledger.is_empty() {
                if let HubEvent::Genesis { hub_name, charter_hash, founding_sovereign_lct_id, .. } = &event {
                    ledger.write_genesis(
                        *founding_sovereign_lct_id, kp,
                        hub_name.clone(),
                        charter_hash.clone(),
                    ).await.unwrap();
                    continue;
                } else {
                    panic!("first event in test fixture must be Genesis");
                }
            }
            ledger.append(actor, kp, event).await.unwrap();
        }
        (tmp, ledger)
    }

    /// SPRINT 1's ACCEPTANCE: role state is re-derivable from the chain.
    ///
    /// Before this, `RoleAssigned` was projected as a NO-OP — roles lived only in the
    /// society document, so a ledger containing every assignment could not rebuild them.
    /// Members were re-derivable and roles were not. This drives the full lifecycle
    /// (create -> assign -> rotate -> vacate) and asserts the projection is the record.
    #[tokio::test]
    async fn a_roles_whole_lifecycle_is_rebuilt_from_the_ledger_alone() {
        use web4_core::role::{RoleEventKind, SocietyRole};
        let sov = IdentityFile::generate(EntityType::Human);
        let kp = sov.keypair().unwrap();
        let role = Uuid::new_v4();
        let (alice, bob) = (Uuid::new_v4(), Uuid::new_v4());
        let (_tmp, ledger) = make_ledger_with(vec![
            (sov.lct.id, &kp, HubEvent::Genesis {
                hub_name: "Test".into(), charter_hash: "sha256:0".into(),
                founding_sovereign_lct_id: sov.lct.id, created_at: Utc::now(),
            }),
            (sov.lct.id, &kp, HubEvent::RoleCreated {
                role_lct_id: role, role: SocietyRole::Custom("council-member".into()),
                role_kind: crate::events::RoleKind::Office,
                charter: Some("one seat on the council".into()),
                parent_role_lct_id: None, created_by: sov.lct.id, initial_occupant: None,
            }),
            (sov.lct.id, &kp, HubEvent::RoleAssigned {
                role: SocietyRole::Custom("council-member".into()), role_lct_id: role,
                assigned_to: alice, assigned_by: sov.lct.id,
            }),
            // Rotation: same role, new occupant. The ROLE must not change identity.
            (sov.lct.id, &kp, HubEvent::RoleAssigned {
                role: SocietyRole::Custom("council-member".into()), role_lct_id: role,
                assigned_to: bob, assigned_by: sov.lct.id,
            }),
            (sov.lct.id, &kp, HubEvent::RoleVacated {
                role_lct_id: role, previous_occupant: bob,
                vacation_kind: RoleEventKind::FillerResigned,
                reason: Some("stepped down".into()), vacated_by: sov.lct.id,
            }),
        ]).await;

        let state = HubState::project(&ledger);
        let e = state.roles.get(&role).expect("the role is rebuilt from the chain alone");
        assert_eq!(e.role_lct_id, role, "identity is the ROLE's, stable across occupants");
        assert_eq!(e.charter.as_deref(), Some("one seat on the council"));
        assert_eq!(e.occupant, None, "vacated: an empty SEAT, and the role still exists");
        assert!(state.roles.contains_key(&role),
            "vacating must never delete the role — its history is the institutional record");
        assert_eq!(
            e.occupancy_log.iter().map(|c| c.occupant).collect::<Vec<_>>(),
            vec![Some(alice), Some(bob), None],
            "every occupancy change survives, oldest first: fill, rotate, vacate"
        );
    }

    /// A ledger written BEFORE `RoleCreated` existed carries `RoleAssigned` with no
    /// preceding create. The live fleet hub's ledger is exactly that. Such a role must
    /// still project, or every historical assignment would rebuild to nothing.
    #[tokio::test]
    async fn a_legacy_assignment_with_no_create_still_projects_the_role() {
        use web4_core::role::SocietyRole;
        let sov = IdentityFile::generate(EntityType::Human);
        let kp = sov.keypair().unwrap();
        let role = Uuid::new_v4();
        let holder = Uuid::new_v4();
        let (_tmp, ledger) = make_ledger_with(vec![
            (sov.lct.id, &kp, HubEvent::Genesis {
                hub_name: "Test".into(), charter_hash: "sha256:0".into(),
                founding_sovereign_lct_id: sov.lct.id, created_at: Utc::now(),
            }),
            (sov.lct.id, &kp, HubEvent::RoleAssigned {
                role: SocietyRole::Archivist, role_lct_id: role,
                assigned_to: holder, assigned_by: sov.lct.id,
            }),
        ]).await;
        let state = HubState::project(&ledger);
        let e = state.roles.get(&role).expect("materialised from the assignment itself");
        assert_eq!(e.occupant, Some(holder));
        assert_eq!(e.charter, None, "no charter is honest — none was ever witnessed");
    }

    /// Replay is idempotent: a duplicated `RoleCreated` must not wipe an occupancy log the
    /// later events already built. A ledger is replayed from zero on every boot, so this is
    /// the difference between rebuilding state and destroying it.
    #[tokio::test]
    async fn a_repeated_create_does_not_erase_occupancy_already_projected() {
        use web4_core::role::SocietyRole;
        let sov = IdentityFile::generate(EntityType::Human);
        let kp = sov.keypair().unwrap();
        let role = Uuid::new_v4();
        let holder = Uuid::new_v4();
        let mk = |r: SocietyRole| HubEvent::RoleCreated {
            role_lct_id: role, role: r, role_kind: crate::events::RoleKind::Office,
            charter: None, parent_role_lct_id: None, created_by: sov.lct.id, initial_occupant: None,
        };
        let (_tmp, ledger) = make_ledger_with(vec![
            (sov.lct.id, &kp, HubEvent::Genesis {
                hub_name: "Test".into(), charter_hash: "sha256:0".into(),
                founding_sovereign_lct_id: sov.lct.id, created_at: Utc::now(),
            }),
            (sov.lct.id, &kp, mk(SocietyRole::Auditor)),
            (sov.lct.id, &kp, HubEvent::RoleAssigned {
                role: SocietyRole::Auditor, role_lct_id: role,
                assigned_to: holder, assigned_by: sov.lct.id,
            }),
            (sov.lct.id, &kp, mk(SocietyRole::Auditor)),
        ]).await;
        let e = HubState::project(&ledger).roles.remove(&role).expect("role present");
        assert_eq!(e.occupant, Some(holder), "the later create did not vacate the seat");
        assert_eq!(e.occupancy_log.len(), 1, "…nor erase its history");
    }

    /// dp, 2026-09-10: *"an unfilled/vacant role cannot act, the only action available to it
    /// is 'be filled'."* The whole authority rule, and it asks nothing about depth or kind —
    /// which is what makes it fractal.
    #[tokio::test]
    async fn a_role_can_act_only_while_someone_is_in_the_chair() {
        use crate::events::RoleKind;
        use web4_core::role::{RoleEventKind, SocietyRole};
        let sov = IdentityFile::generate(EntityType::Human);
        let kp = sov.keypair().unwrap();
        let (seat, holder) = (Uuid::new_v4(), Uuid::new_v4());
        let ev = |e| (sov.lct.id, &kp, e);
        let (_tmp, ledger) = make_ledger_with(vec![
            ev(HubEvent::Genesis { hub_name: "T".into(), charter_hash: "sha256:0".into(),
                founding_sovereign_lct_id: sov.lct.id, created_at: Utc::now() }),
            ev(HubEvent::RoleCreated { role_lct_id: seat, role: SocietyRole::Treasurer,
                role_kind: RoleKind::Office, charter: None, parent_role_lct_id: None,
                created_by: sov.lct.id, initial_occupant: None }),
        ]).await;
        assert!(!HubState::project(&ledger).roles[&seat].can_act(),
            "an office exists on creation and CANNOT act until filled");

        let (_tmp, ledger) = make_ledger_with(vec![
            ev(HubEvent::Genesis { hub_name: "T".into(), charter_hash: "sha256:0".into(),
                founding_sovereign_lct_id: sov.lct.id, created_at: Utc::now() }),
            ev(HubEvent::RoleCreated { role_lct_id: seat, role: SocietyRole::Treasurer,
                role_kind: RoleKind::Office, charter: None, parent_role_lct_id: None,
                created_by: sov.lct.id, initial_occupant: None }),
            ev(HubEvent::RoleAssigned { role: SocietyRole::Treasurer, role_lct_id: seat,
                assigned_to: holder, assigned_by: sov.lct.id }),
        ]).await;
        assert!(HubState::project(&ledger).roles[&seat].can_act(), "filled: it can act");

        let (_tmp, ledger) = make_ledger_with(vec![
            ev(HubEvent::Genesis { hub_name: "T".into(), charter_hash: "sha256:0".into(),
                founding_sovereign_lct_id: sov.lct.id, created_at: Utc::now() }),
            ev(HubEvent::RoleCreated { role_lct_id: seat, role: SocietyRole::Treasurer,
                role_kind: RoleKind::Office, charter: None, parent_role_lct_id: None,
                created_by: sov.lct.id, initial_occupant: None }),
            ev(HubEvent::RoleAssigned { role: SocietyRole::Treasurer, role_lct_id: seat,
                assigned_to: holder, assigned_by: sov.lct.id }),
            ev(HubEvent::RoleVacated { role_lct_id: seat, previous_occupant: holder,
                vacation_kind: RoleEventKind::FillerResigned, reason: None,
                vacated_by: sov.lct.id }),
        ]).await;
        let st = HubState::project(&ledger);
        assert!(!st.roles[&seat].can_act(), "vacated: it cannot act again until refilled");
        assert!(st.roles.contains_key(&seat), "…but the office itself still exists");
    }

    /// THE QUORUM SAFETY PROPERTY GPT's review asked for: **vacating changes O, never N or
    /// M.** Otherwise resignation becomes an implicit quorum-reduction mechanism — a body
    /// could lower its own bar by losing members, which is the behaviour
    /// `RoleAssignment::set_threshold()` has today (it recomputes N from the live holder
    /// count and clamps M to it).
    #[tokio::test]
    async fn resigning_a_seat_lowers_occupancy_and_never_the_bar() {
        use crate::events::RoleKind;
        use web4_core::role::{RoleEventKind, SocietyRole};
        let sov = IdentityFile::generate(EntityType::Human);
        let kp = sov.keypair().unwrap();
        let council = Uuid::new_v4();
        let seats: Vec<Uuid> = (0..3).map(|_| Uuid::new_v4()).collect();
        let holders: Vec<Uuid> = (0..3).map(|_| Uuid::new_v4()).collect();
        let mut evs = vec![
            (sov.lct.id, &kp, HubEvent::Genesis { hub_name: "T".into(),
                charter_hash: "sha256:0".into(), founding_sovereign_lct_id: sov.lct.id,
                created_at: Utc::now() }),
            (sov.lct.id, &kp, HubEvent::RoleCreated { role_lct_id: council,
                role: SocietyRole::Custom("council".into()), role_kind: RoleKind::Office,
                charter: None, parent_role_lct_id: None, created_by: sov.lct.id, initial_occupant: None }),
        ];
        for (i, seat) in seats.iter().enumerate() {
            evs.push((sov.lct.id, &kp, HubEvent::RoleCreated { role_lct_id: *seat,
                role: SocietyRole::Custom("council-member".into()), role_kind: RoleKind::Office,
                charter: None, parent_role_lct_id: Some(council), created_by: sov.lct.id, initial_occupant: None }));
            evs.push((sov.lct.id, &kp, HubEvent::RoleAssigned {
                role: SocietyRole::Custom("council-member".into()), role_lct_id: *seat,
                assigned_to: holders[i], assigned_by: sov.lct.id }));
        }
        evs.push((sov.lct.id, &kp, HubEvent::RoleVacated { role_lct_id: seats[0],
            previous_occupant: holders[0], vacation_kind: RoleEventKind::FillerResigned,
            reason: None, vacated_by: sov.lct.id }));
        let (_tmp, ledger) = make_ledger_with(evs).await;
        let st = HubState::project(&ledger);

        let q = st.seat_quorum(council, 3);
        assert_eq!(q.established, 3, "N is unchanged by a resignation — the seat still exists");
        assert_eq!(q.occupied, 2, "O fell by one");
        assert_eq!(q.required, 3, "M is law, never recomputed from who happens to be present");
        assert!(!q.reachable(),
            "3-of-3 with one empty chair CANNOT act — and that is the honest answer, not a \
             silently relaxed 2-of-2");
        assert_eq!(st.seat_occupants(council).len(), 2,
            "only occupied seats may sign; the vacant one confers nothing");
        assert!(!st.seat_occupants(council).contains(&holders[0]),
            "a resigned holder is not a signer, even though their seat remains");
    }

    /// Retiring a seat is NOT vacating it: retirement is the only thing that may change N.
    /// Keeping them apart is what stops "abolish the seat" and "the seat is empty" from
    /// being the same act.
    #[tokio::test]
    async fn retiring_a_seat_is_the_only_thing_that_changes_established_cardinality() {
        use crate::events::RoleKind;
        use web4_core::role::SocietyRole;
        let sov = IdentityFile::generate(EntityType::Human);
        let kp = sov.keypair().unwrap();
        let council = Uuid::new_v4();
        let (a, b) = (Uuid::new_v4(), Uuid::new_v4());
        let mk = |seat: Uuid| HubEvent::RoleCreated { role_lct_id: seat,
            role: SocietyRole::Custom("council-member".into()), role_kind: RoleKind::Office,
            charter: None, parent_role_lct_id: Some(council), created_by: sov.lct.id, initial_occupant: None };
        let (_tmp, ledger) = make_ledger_with(vec![
            (sov.lct.id, &kp, HubEvent::Genesis { hub_name: "T".into(),
                charter_hash: "sha256:0".into(), founding_sovereign_lct_id: sov.lct.id,
                created_at: Utc::now() }),
            (sov.lct.id, &kp, HubEvent::RoleCreated { role_lct_id: council,
                role: SocietyRole::Custom("council".into()), role_kind: RoleKind::Office,
                charter: None, parent_role_lct_id: None, created_by: sov.lct.id, initial_occupant: None }),
            (sov.lct.id, &kp, mk(a)),
            (sov.lct.id, &kp, mk(b)),
            (sov.lct.id, &kp, HubEvent::RoleRetired { role_lct_id: b,
                reason: Some("council shrunk by governed act".into()), retired_by: sov.lct.id }),
        ]).await;
        let st = HubState::project(&ledger);
        assert_eq!(st.seat_quorum(council, 1).established, 1, "the retired seat leaves N");
        assert!(st.roles.contains_key(&b), "…but is not deleted: its record stays readable");
        assert!(st.roles[&b].retired);
    }

    /// A Capacity is not a seat. Citizen roles are unbounded and minted per holder, so
    /// counting them toward a body's quorum would make N a fact about the membership rather
    /// than about the constitution.
    #[tokio::test]
    async fn capacities_are_not_seats_and_do_not_count_toward_quorum() {
        use crate::events::RoleKind;
        use web4_core::role::SocietyRole;
        let sov = IdentityFile::generate(EntityType::Human);
        let kp = sov.keypair().unwrap();
        let council = Uuid::new_v4();
        let (seat, citizenship) = (Uuid::new_v4(), Uuid::new_v4());
        let holder = Uuid::new_v4();
        let (_tmp, ledger) = make_ledger_with(vec![
            (sov.lct.id, &kp, HubEvent::Genesis { hub_name: "T".into(),
                charter_hash: "sha256:0".into(), founding_sovereign_lct_id: sov.lct.id,
                created_at: Utc::now() }),
            (sov.lct.id, &kp, HubEvent::RoleCreated { role_lct_id: council,
                role: SocietyRole::Custom("council".into()), role_kind: RoleKind::Office,
                charter: None, parent_role_lct_id: None, created_by: sov.lct.id, initial_occupant: None }),
            (sov.lct.id, &kp, HubEvent::RoleCreated { role_lct_id: seat,
                role: SocietyRole::Custom("council-member".into()), role_kind: RoleKind::Office,
                charter: None, parent_role_lct_id: Some(council), created_by: sov.lct.id, initial_occupant: None }),
            // A citizenship minted under the same parent: fractal, but not a chair.
            (sov.lct.id, &kp, HubEvent::RoleCreated { role_lct_id: citizenship,
                role: SocietyRole::Citizen, role_kind: RoleKind::Capacity,
                charter: None, parent_role_lct_id: Some(council), created_by: sov.lct.id, initial_occupant: None }),
            (sov.lct.id, &kp, HubEvent::RoleAssigned { role: SocietyRole::Citizen,
                role_lct_id: citizenship, assigned_to: holder, assigned_by: sov.lct.id }),
        ]).await;
        let st = HubState::project(&ledger);
        assert_eq!(st.seat_quorum(council, 1).established, 1,
            "only the Office is a seat — the Capacity is a standing its holder carries");
        assert!(!st.seat_occupants(council).contains(&holder),
            "and holding a capacity confers no signature on the body");
        assert!(st.roles[&citizenship].can_act(), "the capacity itself can still act in ITS scope");
    }

    /// A Capacity is born occupied, in ONE witnessed act.
    ///
    /// GPT's review of #845: create-then-fill is two events, the second can fail, and what
    /// survives is a live unoccupied Capacity — precisely the state the Office/Capacity axis
    /// exists to make impossible. With the holder inside `RoleCreated`, there is no window
    /// between the two facts, because there are no longer two acts.
    #[tokio::test]
    async fn a_capacity_is_occupied_by_the_act_that_creates_it() {
        use crate::events::RoleKind;
        use web4_core::role::SocietyRole;
        let sov = IdentityFile::generate(EntityType::Human);
        let kp = sov.keypair().unwrap();
        let (citizenship, holder) = (Uuid::new_v4(), Uuid::new_v4());
        let (_tmp, ledger) = make_ledger_with(vec![
            (sov.lct.id, &kp, HubEvent::Genesis { hub_name: "T".into(),
                charter_hash: "sha256:0".into(), founding_sovereign_lct_id: sov.lct.id,
                created_at: Utc::now() }),
            (sov.lct.id, &kp, HubEvent::RoleCreated { role_lct_id: citizenship,
                role: SocietyRole::Citizen, role_kind: RoleKind::Capacity, charter: None,
                parent_role_lct_id: None, created_by: sov.lct.id,
                initial_occupant: Some(holder) }),
        ]).await;
        let st = HubState::project(&ledger);
        let r = &st.roles[&citizenship];
        assert_eq!(r.occupant, Some(holder), "no gap between existing and being held");
        assert!(r.can_act());
        assert!(!r.is_incoherent_capacity());
        assert!(!r.is_spent());
        assert_eq!(r.occupancy_log.len(), 1,
            "the founding fill is a real occupancy change — a capacity's record must not \
             begin with its end");
        assert_eq!(r.occupancy_log[0].occupant, Some(holder));

        // An Office is NOT created this way: it is constituted first and filled second,
        // because a vacant Office is a legitimate state and a vacant Capacity is not.
        let office = Uuid::new_v4();
        let (_tmp2, l2) = make_ledger_with(vec![
            (sov.lct.id, &kp, HubEvent::Genesis { hub_name: "T".into(),
                charter_hash: "sha256:0".into(), founding_sovereign_lct_id: sov.lct.id,
                created_at: Utc::now() }),
            (sov.lct.id, &kp, HubEvent::RoleCreated { role_lct_id: office,
                role: SocietyRole::Custom("chair".into()), role_kind: RoleKind::Office,
                charter: None, parent_role_lct_id: None, created_by: sov.lct.id,
                initial_occupant: None }),
        ]).await;
        let st2 = HubState::project(&l2);
        assert_eq!(st2.roles[&office].occupant, None);
        assert!(st2.roles[&office].occupancy_log.is_empty(), "nothing has happened to it yet");
    }

    /// The two kinds END differently, and `spent` is not `vacant`.
    ///
    /// An Office is emptied and awaits its next occupant. A Capacity is finished: its whole
    /// existence was one entity's standing. Retiring is what records that, and the occupant
    /// stays on the record so the chain says WHO spent it.
    #[tokio::test]
    async fn a_spent_capacity_keeps_its_holder_on_the_record_and_a_vacated_office_does_not() {
        use crate::events::RoleKind;
        use web4_core::role::SocietyRole;
        let sov = IdentityFile::generate(EntityType::Human);
        let kp = sov.keypair().unwrap();
        use web4_core::role::RoleEventKind;
        let (citizenship, office) = (Uuid::new_v4(), Uuid::new_v4());
        let holder = Uuid::new_v4();
        let (_tmp, ledger) = make_ledger_with(vec![
            (sov.lct.id, &kp, HubEvent::Genesis { hub_name: "T".into(),
                charter_hash: "sha256:0".into(), founding_sovereign_lct_id: sov.lct.id,
                created_at: Utc::now() }),
            (sov.lct.id, &kp, HubEvent::RoleCreated { role_lct_id: citizenship,
                role: SocietyRole::Citizen, role_kind: RoleKind::Capacity, charter: None,
                parent_role_lct_id: None, created_by: sov.lct.id,
                initial_occupant: Some(holder) }),
            (sov.lct.id, &kp, HubEvent::RoleRetired { role_lct_id: citizenship,
                reason: Some("holder left the society".into()), retired_by: sov.lct.id }),
            (sov.lct.id, &kp, HubEvent::RoleCreated { role_lct_id: office,
                role: SocietyRole::Custom("chair".into()), role_kind: RoleKind::Office,
                charter: None, parent_role_lct_id: None, created_by: sov.lct.id,
                initial_occupant: None }),
            (sov.lct.id, &kp, HubEvent::RoleAssigned { role: SocietyRole::Custom("chair".into()),
                role_lct_id: office, assigned_to: holder, assigned_by: sov.lct.id }),
            (sov.lct.id, &kp, HubEvent::RoleVacated { role_lct_id: office,
                previous_occupant: holder, vacation_kind: RoleEventKind::FillerResigned,
                reason: None, vacated_by: sov.lct.id }),
        ]).await;
        let st = HubState::project(&ledger);

        let spent = &st.roles[&citizenship];
        assert!(spent.is_spent(), "a retired capacity is spent");
        assert!(!spent.can_act(), "and confers nothing");
        assert_eq!(spent.occupant, Some(holder),
            "the holder stays on the record: the chain must say who spent it");
        assert!(!spent.is_incoherent_capacity(), "retired accounts for the state");

        let vacant = &st.roles[&office];
        assert!(!vacant.is_spent(), "an Office is never spent, whatever happens to it");
        assert!(!vacant.can_act());
        assert_eq!(vacant.occupant, None, "vacating empties the chair");
        assert!(!vacant.retired, "…and does not abolish it");
    }

    /// The state dp's rule forbids is REPORTED rather than normalised away.
    ///
    /// `initial_occupant` and the write-path refusals mean this daemon cannot produce a
    /// live unoccupied Capacity. A ledger is not only written by this daemon, so the read
    /// model checks instead of assuming — and a projection that quietly repaired it would
    /// hide corruption rather than show it.
    #[tokio::test]
    async fn a_live_unoccupied_capacity_is_inert_and_flagged_rather_than_repaired() {
        use crate::events::RoleKind;
        use web4_core::role::SocietyRole;
        let sov = IdentityFile::generate(EntityType::Human);
        let kp = sov.keypair().unwrap();
        use web4_core::role::RoleEventKind;
        let (bad, holder) = (Uuid::new_v4(), Uuid::new_v4());
        let (_tmp, ledger) = make_ledger_with(vec![
            (sov.lct.id, &kp, HubEvent::Genesis { hub_name: "T".into(),
                charter_hash: "sha256:0".into(), founding_sovereign_lct_id: sov.lct.id,
                created_at: Utc::now() }),
            // Two ways a foreign writer gets here: a create with no holder, and a vacate
            // aimed at a capacity. Both are refused by this daemon's surfaces.
            (sov.lct.id, &kp, HubEvent::RoleCreated { role_lct_id: bad,
                role: SocietyRole::Citizen, role_kind: RoleKind::Capacity, charter: None,
                parent_role_lct_id: None, created_by: sov.lct.id,
                initial_occupant: Some(holder) }),
            (sov.lct.id, &kp, HubEvent::RoleVacated { role_lct_id: bad,
                previous_occupant: holder, vacation_kind: RoleEventKind::FillerResigned,
                reason: None, vacated_by: sov.lct.id }),
        ]).await;
        let st = HubState::project(&ledger);
        let r = &st.roles[&bad];
        assert!(r.is_incoherent_capacity(), "the read model names the state it cannot produce");
        assert!(!r.can_act(), "and it is already inert, so reporting is enough — no repair");
        assert!(!r.is_spent(), "not spent either: spent is retired, this is neither");
        assert_eq!(r.occupant, None, "the projection records what the chain says, unaltered");
    }

    /// Sprint 2. A three-level tree projects, and depth is measured from the chain rather
    /// than from where the renderer happens to start walking.
    #[tokio::test]
    async fn a_three_level_tree_projects_with_depth_measured_from_the_root() {
        use crate::events::RoleKind;
        use web4_core::role::SocietyRole;
        let sov = IdentityFile::generate(EntityType::Human);
        let kp = sov.keypair().unwrap();
        let (society, council, seat) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
        let mk = |id: Uuid, name: &str, parent: Option<Uuid>| HubEvent::RoleCreated {
            role_lct_id: id, role: SocietyRole::Custom(name.into()), role_kind: RoleKind::Office,
            charter: None, parent_role_lct_id: parent, created_by: sov.lct.id , initial_occupant: None};
        let (_tmp, ledger) = make_ledger_with(vec![
            (sov.lct.id, &kp, HubEvent::Genesis { hub_name: "T".into(),
                charter_hash: "sha256:0".into(), founding_sovereign_lct_id: sov.lct.id,
                created_at: Utc::now() }),
            (sov.lct.id, &kp, mk(society, "society", None)),
            (sov.lct.id, &kp, mk(council, "council", Some(society))),
            (sov.lct.id, &kp, mk(seat, "council-member", Some(council))),
        ]).await;
        let st = HubState::project(&ledger);

        assert_eq!(st.role_depth(society), 1, "a root is depth 1");
        assert_eq!(st.role_depth(council), 2);
        assert_eq!(st.role_depth(seat), 3);
        assert_eq!(st.role_ancestors(seat), vec![council, society],
            "nearest first — the seat's council, then the council's society");
        assert_eq!(st.root_roles().count(), 1, "one root in this forest");
        assert_eq!(st.children_of(council).count(), 1);
        assert_eq!(st.children_of(seat).count(), 0);
        // The fractal claim, stated as an equality rather than as prose: the council is a
        // body with seats, and so is the society.
        assert_eq!(st.seat_quorum(society, 1).established, 1, "the council is the society's seat");
        assert_eq!(st.seat_quorum(council, 1).established, 1, "and the member seat is the council's");
    }

    /// A ring in the ledger must truncate the walk, not hang the daemon.
    ///
    /// This is constructible: role ids are minted before their events are written, so a
    /// buggy or hostile writer can append two `RoleCreated` entries naming each other as
    /// parent. The operator surface refuses to *create* one (the parent must already
    /// exist), but a projection that trusted that guarantee would loop forever on a ledger
    /// written by anything else — and a hub that cannot replay its own history cannot boot.
    #[tokio::test]
    async fn a_cycle_in_the_ledger_truncates_the_walk_instead_of_looping() {
        use crate::events::RoleKind;
        use web4_core::role::SocietyRole;
        let sov = IdentityFile::generate(EntityType::Human);
        let kp = sov.keypair().unwrap();
        let (a, b) = (Uuid::new_v4(), Uuid::new_v4());
        let mk = |id: Uuid, parent: Option<Uuid>| HubEvent::RoleCreated {
            role_lct_id: id, role: SocietyRole::Custom("ring".into()), role_kind: RoleKind::Office,
            charter: None, parent_role_lct_id: parent, created_by: sov.lct.id , initial_occupant: None};
        let (_tmp, ledger) = make_ledger_with(vec![
            (sov.lct.id, &kp, HubEvent::Genesis { hub_name: "T".into(),
                charter_hash: "sha256:0".into(), founding_sovereign_lct_id: sov.lct.id,
                created_at: Utc::now() }),
            (sov.lct.id, &kp, mk(a, Some(b))),
            (sov.lct.id, &kp, mk(b, Some(a))),
        ]).await;
        let st = HubState::project(&ledger);

        // Terminates, and says so. Without the `seen` set this call does not return.
        let (line, cyclic) = st.role_lineage(a);
        assert!(cyclic, "the walk must REPORT the ring, not just survive it");
        assert_eq!(line, vec![b], "b was reached; a closed the ring and stopped the walk");
        assert!(st.role_depth(a) <= HubState::MAX_ROLE_DEPTH + 1, "finite");
        let (_, cyclic_b) = st.role_lineage(b);
        assert!(cyclic_b, "both ends of a ring are in it");
        // And neither is a root, so a renderer that walks roots downward never enters it.
        assert_eq!(st.root_roles().count(), 0,
            "a ring has no root — which is exactly how a tree renderer stays out of it");
    }

    /// A parent naming a role the ledger does not contain is a DANGLING edge, not a ring.
    /// The two need different answers: dangling is a partial ledger (a sub-role whose
    /// parent's creation is on a chapter this hub has not replayed), a ring is a corrupt
    /// one. Reporting dangling as cyclic would make a normal partial read look like
    /// corruption.
    #[tokio::test]
    async fn a_dangling_parent_ends_the_walk_without_claiming_a_cycle() {
        use crate::events::RoleKind;
        use web4_core::role::SocietyRole;
        let sov = IdentityFile::generate(EntityType::Human);
        let kp = sov.keypair().unwrap();
        let (child, absent_parent) = (Uuid::new_v4(), Uuid::new_v4());
        let (_tmp, ledger) = make_ledger_with(vec![
            (sov.lct.id, &kp, HubEvent::Genesis { hub_name: "T".into(),
                charter_hash: "sha256:0".into(), founding_sovereign_lct_id: sov.lct.id,
                created_at: Utc::now() }),
            (sov.lct.id, &kp, HubEvent::RoleCreated { role_lct_id: child,
                role: SocietyRole::Custom("orphan".into()), role_kind: RoleKind::Office,
                charter: None, parent_role_lct_id: Some(absent_parent), created_by: sov.lct.id , initial_occupant: None}),
        ]).await;
        let st = HubState::project(&ledger);
        let (line, cyclic) = st.role_lineage(child);
        assert!(!cyclic, "an absent parent is missing, not circular");
        assert_eq!(line, vec![absent_parent], "the edge is reported even though its target is not held");
        assert_eq!(st.role_depth(child), 2);
    }
    /// The three lineage outcomes are three ANSWERS, not one boolean and a shrug.
    ///
    /// GPT's #846 point: the projection distinguished dangling from circular and then every
    /// consumer collapsed it, so a role with a missing parent rendered exactly like an
    /// ordinary root. All four states are driven here, including the two that used to be
    /// indistinguishable.
    #[tokio::test]
    async fn a_missing_parent_and_a_ring_and_a_root_are_three_different_answers() {
        use crate::events::RoleKind;
        use web4_core::role::SocietyRole;
        let sov = IdentityFile::generate(EntityType::Human);
        let kp = sov.keypair().unwrap();
        let (root, child, orphan, absent) =
            (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
        let (a, b) = (Uuid::new_v4(), Uuid::new_v4());
        let mk = |id: Uuid, parent: Option<Uuid>| HubEvent::RoleCreated {
            role_lct_id: id, role: SocietyRole::Custom("r".into()), role_kind: RoleKind::Office,
            charter: None, parent_role_lct_id: parent, created_by: sov.lct.id,
            initial_occupant: None };
        let (_tmp, ledger) = make_ledger_with(vec![
            (sov.lct.id, &kp, HubEvent::Genesis { hub_name: "T".into(),
                charter_hash: "sha256:0".into(), founding_sovereign_lct_id: sov.lct.id,
                created_at: Utc::now() }),
            (sov.lct.id, &kp, mk(root, None)),
            (sov.lct.id, &kp, mk(child, Some(root))),
            (sov.lct.id, &kp, mk(orphan, Some(absent))),
            (sov.lct.id, &kp, mk(a, Some(b))),
            (sov.lct.id, &kp, mk(b, Some(a))),
        ]).await;
        let st = HubState::project(&ledger);

        assert_eq!(st.lineage_of(root), Lineage::Root, "no parent at all");
        assert_eq!(st.lineage_of(child), Lineage::Rooted, "a parent, and it is held");
        assert_eq!(st.lineage_of(orphan), Lineage::Dangling { missing_parent: absent },
            "PARTIAL: the id is carried so an operator can go and find it");
        assert_eq!(st.lineage_of(a), Lineage::Circular, "CORRUPT");
        assert_eq!(st.lineage_of(b), Lineage::Circular);

        // The distinction that was being thrown away: an orphan is NOT a root, even though
        // the tree walk reaches neither of them from the roots.
        assert_ne!(st.lineage_of(orphan), Lineage::Root,
            "a missing parent must never masquerade as a top-level role");
        assert_ne!(st.lineage_of(orphan), st.lineage_of(a),
            "partial and corrupt are different diagnoses and must not share an answer");

        // And it serialises as a tagged state, so an API consumer reads a word, not a flag.
        let j = serde_json::to_value(st.lineage_of(orphan)).unwrap();
        assert_eq!(j["state"], "dangling");
        assert_eq!(j["missing_parent"], serde_json::json!(absent));
        assert_eq!(serde_json::to_value(st.lineage_of(a)).unwrap()["state"], "circular");
        assert_eq!(serde_json::to_value(st.lineage_of(root)).unwrap()["state"], "root");
    }

    #[tokio::test]
    async fn project_genesis_seeds_sovereign_as_member() {
        let sov = IdentityFile::generate(EntityType::Human);
        let kp = sov.keypair().unwrap();
        let (_tmp, ledger) = make_ledger_with(vec![
            (sov.lct.id, &kp, HubEvent::Genesis {
                hub_name: "Test".into(),
                charter_hash: "sha256:0".into(),
                founding_sovereign_lct_id: sov.lct.id,
                created_at: Utc::now(),
            }),
        ]).await;
        let state = HubState::project(&ledger);
        assert_eq!(state.member_count(), 1);
        assert!(state.members.contains_key(&sov.lct.id));
    }

    #[tokio::test]
    async fn discussion_projects_with_the_member_as_author_not_the_witness() {
        let sov = IdentityFile::generate(EntityType::Human);
        let kp = sov.keypair().unwrap();
        let member = Uuid::new_v4();
        let topic = Uuid::new_v4();
        let post = Uuid::new_v4();

        let (_tmp, ledger) = make_ledger_with(vec![
            (sov.lct.id, &kp, HubEvent::Genesis {
                hub_name: "Test".into(),
                charter_hash: "sha256:0".into(),
                founding_sovereign_lct_id: sov.lct.id,
                created_at: Utc::now(),
            }),
            (sov.lct.id, &kp, HubEvent::TopicCreated {
                topic_id: topic,
                title: "Who writes the rules?".into(),
                created_by: member,
            }),
            (sov.lct.id, &kp, HubEvent::PostAdded {
                topic_id: topic,
                post_id: post,
                body: "The law does, and you can read it.".into(),
                posted_by: member,
            }),
        ]).await;

        let state = HubState::project(&ledger);
        let t = state.topics.get(&topic).expect("topic projected");
        assert_eq!(t.title, "Who writes the rules?");
        assert_eq!(t.posts.len(), 1);

        // The load-bearing assertion. EVERY ledger entry here is signed by the
        // Sovereign — that is what witnessing means — so if authorship were read
        // from the entry's `actor_lct_id` the whole discussion would read as the
        // Sovereign talking to themselves. Author and witness are distinct, and
        // the projection must surface the author.
        assert_ne!(member, sov.lct.id, "fixture must distinguish author from witness");
        assert_eq!(t.created_by, member, "topic author must be the member, not the witness");
        assert_eq!(t.posts[0].posted_by, member, "post author must be the member, not the witness");

        // The post carries the ledger index that witnessed it, so a reader can
        // go verify the claim rather than trust the render.
        assert_eq!(t.posts[0].entry_index, 2);
    }

    #[tokio::test]
    async fn a_post_to_an_unknown_topic_is_dropped_not_ghosted() {
        let sov = IdentityFile::generate(EntityType::Human);
        let kp = sov.keypair().unwrap();
        let (_tmp, ledger) = make_ledger_with(vec![
            (sov.lct.id, &kp, HubEvent::Genesis {
                hub_name: "Test".into(),
                charter_hash: "sha256:0".into(),
                founding_sovereign_lct_id: sov.lct.id,
                created_at: Utc::now(),
            }),
            (sov.lct.id, &kp, HubEvent::PostAdded {
                topic_id: Uuid::new_v4(),           // never created
                post_id: Uuid::new_v4(),
                body: "orphan".into(),
                posted_by: Uuid::new_v4(),
            }),
        ]).await;
        let state = HubState::project(&ledger);
        assert!(
            state.topics.is_empty(),
            "an orphan post invented a topic with no title and no author",
        );
    }

    #[tokio::test]
    async fn re_projection_is_stable_and_does_not_duplicate_posts() {
        // The projection is rebuilt from the ledger on every read, and `advance`
        // exists so it can be rebuilt incrementally. Both paths must agree, or a
        // topic's post count depends on how often someone looked at it.
        let sov = IdentityFile::generate(EntityType::Human);
        let kp = sov.keypair().unwrap();
        let topic = Uuid::new_v4();
        let (_tmp, ledger) = make_ledger_with(vec![
            (sov.lct.id, &kp, HubEvent::Genesis {
                hub_name: "T".into(), charter_hash: "sha256:0".into(),
                founding_sovereign_lct_id: sov.lct.id, created_at: Utc::now(),
            }),
            (sov.lct.id, &kp, HubEvent::TopicCreated {
                topic_id: topic, title: "t".into(), created_by: Uuid::new_v4(),
            }),
            (sov.lct.id, &kp, HubEvent::PostAdded {
                topic_id: topic, post_id: Uuid::new_v4(), body: "a".into(),
                posted_by: Uuid::new_v4(),
            }),
        ]).await;

        let full = HubState::project(&ledger);
        // Incremental: fold everything, then fold from 0 again over the same
        // state — the idempotence guards in the fold arms must absorb it.
        let mut inc = HubState::default();
        let pos = inc.advance(&ledger, 0);
        inc.advance(&ledger, 0);
        assert_eq!(pos, 3);
        assert_eq!(
            inc.topics.get(&topic).unwrap().posts.len(),
            full.topics.get(&topic).unwrap().posts.len(),
            "re-folding duplicated posts",
        );
        assert_eq!(inc.topics.get(&topic).unwrap().posts.len(), 1);
    }

    #[tokio::test]
    async fn device_enrollment_projects_and_revoke_flips_status() {
        use crate::constellation::{DeviceStatus, DeviceType};
        let sov = IdentityFile::generate(EntityType::Human);
        let kp = sov.keypair().unwrap();
        let owner = sov.lct.id;
        let dev = Uuid::new_v4();
        let pk_hex = "aa".repeat(32); // 32-byte hex; projection stores verbatim
        let genesis = HubEvent::Genesis {
            hub_name: "Test".into(), charter_hash: "sha256:0".into(),
            founding_sovereign_lct_id: owner, created_at: Utc::now(),
        };
        let enroll = HubEvent::DeviceEnrolled {
            owner_lct_id: owner, device_lct_id: dev, device_pubkey_hex: pk_hex.clone(),
            device_class: DeviceType::Hardware, enrolled_at: Utc::now(), enrollment_version: 1,
        };

        // Enrolled → Active, class from the record.
        let (_t, ledger) = make_ledger_with(vec![
            (owner, &kp, genesis.clone()), (owner, &kp, enroll.clone()),
        ]).await;
        let state = HubState::project(&ledger);
        let rec = state.enrolled_devices.get(&owner).and_then(|d| d.get(&dev)).unwrap();
        assert_eq!(rec.device_class, DeviceType::Hardware);
        assert_eq!(rec.status, DeviceStatus::Active);
        assert_eq!(rec.pubkey_hex, pk_hex);

        // Revoke flips status; the record stays (auditable), just doesn't count.
        let (_t2, ledger2) = make_ledger_with(vec![
            (owner, &kp, genesis), (owner, &kp, enroll),
            (owner, &kp, HubEvent::DeviceRevoked { owner_lct_id: owner, device_lct_id: dev }),
        ]).await;
        let state2 = HubState::project(&ledger2);
        assert_eq!(
            state2.enrolled_devices[&owner][&dev].status, DeviceStatus::Revoked);
    }

    #[tokio::test]
    async fn the_anchor_ceiling_clamps_the_fold_and_says_that_it_did() {
        // Site 2 of the anchor cap. Validating only at the door is not enough:
        // the hub FOLDS conduct deltas into a stored tensor, so a being admitted
        // under a 0.4 ceiling would otherwise accrue straight past it.
        use std::collections::HashMap;
        use web4_core::t3::TrustDimension;
        let sov = IdentityFile::generate(EntityType::Human);
        let kp = sov.keypair().unwrap();
        let member = Uuid::new_v4();
        let mk_delta = |change: f64| {
            let mut t3_delta = HashMap::new();
            t3_delta.insert("temperament".to_string(),
                web4_core::r6::TensorDelta { change, from_value: 0.0, to_value: change });
            web4_core::r6::ReputationDelta {
                subject_lct: member.to_string(),
                role_lct: "citizen".to_string(),
                sovereign_strength: web4_core::r6::SovereignStrength::Hardware,
                class: web4_core::r6::DeltaClass::Conduct,
                action_type: "handoff".into(),
                action_target: "hub".into(),
                action_id: "act".into(),
                rule_triggered: "on_time".into(),
                reason: "flawless conduct".into(),
                t3_delta,
                v3_delta: HashMap::new(),
                contributing_factors: vec![],
                witnesses: vec![],
                timestamp: Utc::now(),
            }
        };
        let (_tmp, ledger) = make_ledger_with(vec![
            (sov.lct.id, &kp, HubEvent::Genesis {
                hub_name: "Test".into(), charter_hash: "sha256:0".into(),
                founding_sovereign_lct_id: sov.lct.id, created_at: Utc::now(),
            }),
            (sov.lct.id, &kp, HubEvent::MemberAdded {
                member_lct_id: member,
                added_by: sov.lct.id,
                member_name: Some("Software-anchored being".into()),
                member_pubkey_hex: None,
                anchor_level: Some(4),
                trust_ceiling: Some(0.4),
            }),
            // Conduct that would take temperament from the 0.5 neutral prior to
            // 0.9 — well past what a copyable software key can be staked on.
            (sov.lct.id, &kp, HubEvent::ReputationRecorded { delta: mk_delta(0.4), applied: true }),
        ]).await;
        let state = HubState::project(&ledger);
        assert_eq!(state.member_ceilings.get(&member), Some(&0.4),
            "the ceiling law granted at admission is projected onto the member");
        let rep = state.reputation.get(&(member.to_string(), "citizen".to_string()))
            .expect("reputation projected");
        assert!(rep.t3.score(TrustDimension::Temperament) <= 0.4,
            "earned conduct is bounded by anchor certainty, not by character");
        assert_eq!(rep.ceiling, Some(0.4), "the bucket carries the ceiling in force");
        assert_eq!(rep.saturations, 1, "a saturation is a finding, and it is counted");
        assert_eq!(rep.observations, 1, "the observation still happened — only the stake is bounded");
    }

    #[tokio::test]
    async fn a_member_admitted_with_no_ceiling_is_uncapped_not_zero_capped() {
        // Absence of a recorded ceiling means the gate was not in force when this
        // member joined. Retro-capping here would be the projection inventing
        // history the ledger never witnessed.
        use std::collections::HashMap;
        use web4_core::t3::TrustDimension;
        let sov = IdentityFile::generate(EntityType::Human);
        let kp = sov.keypair().unwrap();
        let member = Uuid::new_v4();
        let mut t3_delta = HashMap::new();
        t3_delta.insert("temperament".to_string(),
            web4_core::r6::TensorDelta { change: 0.4, from_value: 0.0, to_value: 0.4 });
        let delta = web4_core::r6::ReputationDelta {
            subject_lct: member.to_string(),
            role_lct: "citizen".to_string(),
            sovereign_strength: web4_core::r6::SovereignStrength::Hardware,
            class: web4_core::r6::DeltaClass::Conduct,
            action_type: "handoff".into(), action_target: "hub".into(), action_id: "act".into(),
            rule_triggered: "on_time".into(), reason: "conduct".into(),
            t3_delta, v3_delta: HashMap::new(),
            contributing_factors: vec![], witnesses: vec![], timestamp: Utc::now(),
        };
        let (_tmp, ledger) = make_ledger_with(vec![
            (sov.lct.id, &kp, HubEvent::Genesis {
                hub_name: "Test".into(), charter_hash: "sha256:0".into(),
                founding_sovereign_lct_id: sov.lct.id, created_at: Utc::now(),
            }),
            (sov.lct.id, &kp, HubEvent::MemberAdded {
                member_lct_id: member, added_by: sov.lct.id,
                member_name: Some("Pre-gate member".into()), member_pubkey_hex: None,
                anchor_level: None, trust_ceiling: None,
            }),
            (sov.lct.id, &kp, HubEvent::ReputationRecorded { delta, applied: true }),
        ]).await;
        let state = HubState::project(&ledger);
        assert!(state.member_ceilings.is_empty());
        let rep = state.reputation.get(&(member.to_string(), "citizen".to_string())).unwrap();
        assert!(rep.t3.score(TrustDimension::Temperament) > 0.4, "nothing was clamped");
        assert_eq!(rep.ceiling, None);
        assert_eq!(rep.saturations, 0);
    }

    #[tokio::test]
    async fn removing_a_member_drops_its_recorded_ceiling() {
        let sov = IdentityFile::generate(EntityType::Human);
        let kp = sov.keypair().unwrap();
        let member = Uuid::new_v4();
        let (_tmp, ledger) = make_ledger_with(vec![
            (sov.lct.id, &kp, HubEvent::Genesis {
                hub_name: "Test".into(), charter_hash: "sha256:0".into(),
                founding_sovereign_lct_id: sov.lct.id, created_at: Utc::now(),
            }),
            (sov.lct.id, &kp, HubEvent::MemberAdded {
                member_lct_id: member, added_by: sov.lct.id, member_name: None,
                member_pubkey_hex: None, anchor_level: Some(4), trust_ceiling: Some(0.4),
            }),
            (sov.lct.id, &kp, HubEvent::MemberRemoved {
                member_lct_id: member, removed_by: sov.lct.id, reason: None,
            }),
        ]).await;
        let state = HubState::project(&ledger);
        assert!(state.member_ceilings.get(&member).is_none(),
            "a removed member's ceiling must not linger — re-admission re-prices");
    }

    #[tokio::test]
    async fn reputation_recorded_folds_into_role_pairing() {
        use std::collections::HashMap;
        use web4_core::t3::{T3, TrustDimension};
        let sov = IdentityFile::generate(EntityType::Human);
        let kp = sov.keypair().unwrap();
        let subject = Uuid::new_v4().to_string();
        let mut t3_delta = HashMap::new();
        t3_delta.insert("temperament".to_string(),
            web4_core::r6::TensorDelta { change: 0.2, from_value: 0.0, to_value: 0.2 });
        let delta = web4_core::r6::ReputationDelta {
            subject_lct: subject.clone(),
            role_lct: "citizen".to_string(),
            sovereign_strength: web4_core::r6::SovereignStrength::Hardware,
            class: web4_core::r6::DeltaClass::Conduct,
            action_type: "handoff".into(),
            action_target: "hub".into(),
            action_id: "act-1".into(),
            rule_triggered: "on_time".into(),
            reason: "delivered on time".into(),
            t3_delta,
            v3_delta: HashMap::new(),
            contributing_factors: vec![],
            witnesses: vec![],
            timestamp: Utc::now(),
        };
        let (_tmp, ledger) = make_ledger_with(vec![
            (sov.lct.id, &kp, HubEvent::Genesis {
                hub_name: "Test".into(), charter_hash: "sha256:0".into(),
                founding_sovereign_lct_id: sov.lct.id, created_at: Utc::now(),
            }),
            (sov.lct.id, &kp, HubEvent::ReputationRecorded { delta, applied: true }),
        ]).await;
        let state = HubState::project(&ledger);
        let rep = state.reputation.get(&(subject.clone(), "citizen".to_string()))
            .expect("reputation projected for the (subject, citizen) role-pairing");
        assert_eq!(rep.observations, 1);
        let before = T3::default().score(TrustDimension::Temperament);
        assert!(rep.t3.score(TrustDimension::Temperament) >= before, "temperament folded up");
        // Role-contextualized: a different role for the SAME subject is a distinct
        // pairing (no global reputation) — nothing there.
        assert!(state.reputation.get(&(subject, "treasurer".to_string())).is_none());
        // Single hardware-attested delta → the bucket reports `hardware`.
        assert_eq!(rep.sovereign_strength, web4_core::r6::SovereignStrength::Hardware);
    }

    #[tokio::test]
    async fn fold_pins_bucket_to_weakest_sovereign_strength() {
        // HUB Concern 2 (identity-p1-cospec): a placeholder-attested delta pins the
        // (subject, role) bucket to `placeholder`, and a later hardware delta must
        // NOT upgrade the placeholder-era observations back to `hardware`.
        use std::collections::HashMap;
        use web4_core::r6::{ReputationDelta, SovereignStrength, TensorDelta};
        let sov = IdentityFile::generate(EntityType::Human);
        let kp = sov.keypair().unwrap();
        let subject = Uuid::new_v4().to_string();
        let mk = |strength: SovereignStrength, id: &str| {
            let mut t3 = HashMap::new();
            t3.insert("temperament".to_string(),
                TensorDelta { change: 0.1, from_value: 0.0, to_value: 0.1 });
            ReputationDelta {
                subject_lct: subject.clone(),
                role_lct: "role:constellation:mesh-worker".to_string(),
                sovereign_strength: strength,
            class: web4_core::r6::DeltaClass::Conduct,
                action_type: "act".into(), action_target: "hub".into(), action_id: id.into(),
                rule_triggered: "r".into(), reason: "x".into(),
                t3_delta: t3, v3_delta: HashMap::new(),
                contributing_factors: vec![], witnesses: vec![], timestamp: Utc::now(),
            }
        };
        let (_tmp, ledger) = make_ledger_with(vec![
            (sov.lct.id, &kp, HubEvent::Genesis {
                hub_name: "Test".into(), charter_hash: "sha256:0".into(),
                founding_sovereign_lct_id: sov.lct.id, created_at: Utc::now(),
            }),
            // hardware first, then a placeholder delta, then hardware again.
            (sov.lct.id, &kp, HubEvent::ReputationRecorded { applied: true, delta: mk(SovereignStrength::Hardware, "a1") }),
            (sov.lct.id, &kp, HubEvent::ReputationRecorded { applied: true, delta: mk(SovereignStrength::Placeholder, "a2") }),
            (sov.lct.id, &kp, HubEvent::ReputationRecorded { applied: true, delta: mk(SovereignStrength::Hardware, "a3") }),
        ]).await;
        let state = HubState::project(&ledger);
        let rep = state.reputation
            .get(&(subject, "role:constellation:mesh-worker".to_string()))
            .expect("bucket projected");
        assert_eq!(rep.observations, 3);
        assert_eq!(rep.sovereign_strength, SovereignStrength::Placeholder,
            "one placeholder delta must pin the whole bucket to placeholder (fail-closed)");
    }

    #[tokio::test]
    async fn hub_state_with_reputation_serializes_as_array() {
        // Guards the tuple-key landmine: a `(String, String)`-keyed map can't be a
        // JSON object, so without the custom serializer `to_string(&state)` would
        // fail at runtime. It must succeed and emit reputation as an array.
        use std::collections::HashMap;
        let sov = IdentityFile::generate(EntityType::Human);
        let kp = sov.keypair().unwrap();
        let subject = Uuid::new_v4().to_string();
        let mut t3_delta = HashMap::new();
        t3_delta.insert("talent".to_string(),
            web4_core::r6::TensorDelta { change: 0.1, from_value: 0.0, to_value: 0.1 });
        let delta = web4_core::r6::ReputationDelta {
            subject_lct: subject.clone(),
            role_lct: "citizen".to_string(),
            sovereign_strength: Default::default(),
            class: web4_core::r6::DeltaClass::Conduct,
            action_type: "handoff".into(), action_target: "hub".into(), action_id: "a".into(),
            rule_triggered: "r".into(), reason: "x".into(),
            t3_delta, v3_delta: HashMap::new(),
            contributing_factors: vec![], witnesses: vec![], timestamp: Utc::now(),
        };
        let (_tmp, ledger) = make_ledger_with(vec![
            (sov.lct.id, &kp, HubEvent::Genesis {
                hub_name: "Test".into(), charter_hash: "sha256:0".into(),
                founding_sovereign_lct_id: sov.lct.id, created_at: Utc::now(),
            }),
            (sov.lct.id, &kp, HubEvent::ReputationRecorded { delta, applied: true }),
        ]).await;
        let state = HubState::project(&ledger);
        let json = serde_json::to_value(&state).expect("HubState must serialize");
        let arr = json["reputation"].as_array().expect("reputation is a JSON array");
        assert_eq!(arr.len(), 1);
        assert_eq!(arr[0]["subject_lct"], serde_json::json!(subject));
        assert_eq!(arr[0]["role_lct"], serde_json::json!("citizen"));
        assert_eq!(arr[0]["observations"], serde_json::json!(1));
    }

    #[tokio::test]
    async fn class_gate_holds_everything_but_applied_conduct() {
        // F0.1 (R7a) criterion 7, fold form: of four witnessed deltas, ONLY
        // the applied Conduct delta reaches the tensors. The classify-only
        // Conduct, the Infra (even adversarially marked applied), and the
        // Unclassified are each recorded, counted, and folded into NOTHING.
        use std::collections::HashMap;
        use web4_core::r6::DeltaClass;
        let sov = IdentityFile::generate(EntityType::Human);
        let kp = sov.keypair().unwrap();
        let subject = Uuid::new_v4().to_string();
        let mk = |class: DeltaClass, id: &str| {
            let mut t3_delta = HashMap::new();
            t3_delta.insert("talent".to_string(),
                web4_core::r6::TensorDelta { change: 0.1, from_value: 0.0, to_value: 0.1 });
            web4_core::r6::ReputationDelta {
                subject_lct: subject.clone(),
                role_lct: "citizen".to_string(),
                sovereign_strength: Default::default(),
                class,
                action_type: "act".into(), action_target: "hub".into(), action_id: id.into(),
                rule_triggered: "r".into(), reason: "t".into(),
                t3_delta, v3_delta: HashMap::new(),
                contributing_factors: vec![], witnesses: vec![], timestamp: Utc::now(),
            }
        };
        let (_tmp, ledger) = make_ledger_with(vec![
            (sov.lct.id, &kp, HubEvent::Genesis {
                hub_name: "Test".into(), charter_hash: "sha256:0".into(),
                founding_sovereign_lct_id: sov.lct.id, created_at: Utc::now(),
            }),
            // applied Conduct — the only one that may fold
            (sov.lct.id, &kp, HubEvent::ReputationRecorded {
                delta: mk(DeltaClass::Conduct, "a1"), applied: true }),
            // Conduct held by classify-only mode
            (sov.lct.id, &kp, HubEvent::ReputationRecorded {
                delta: mk(DeltaClass::Conduct, "a2"), applied: false }),
            // Infra ADVERSARIALLY marked applied — the belt-and-braces gate
            (sov.lct.id, &kp, HubEvent::ReputationRecorded {
                delta: mk(DeltaClass::Infra, "a3"), applied: true }),
            // Unclassified (pre-F0.1 emitter) — held
            (sov.lct.id, &kp, HubEvent::ReputationRecorded {
                delta: mk(DeltaClass::Unclassified, "a4"), applied: false }),
        ]).await;
        let state = HubState::project(&ledger);
        let rep = state.reputation.get(&(subject.clone(), "citizen".to_string()))
            .expect("the applied Conduct delta folded");
        assert_eq!(rep.observations, 1, "exactly ONE delta reached the tensors");
        assert_eq!(state.reputation_ingest.applied, 1);
        assert_eq!(state.reputation_ingest.held_classify_only, 1);
        assert_eq!(state.reputation_ingest.held_infra, 1,
            "infra never scores as conduct, even marked applied");
        assert_eq!(state.reputation_ingest.held_unclassified, 1);
    }

    #[tokio::test]
    async fn degraded_reconciled_folds_counters_only() {
        let sov = IdentityFile::generate(EntityType::Human);
        let kp = sov.keypair().unwrap();
        let mut by_source = std::collections::BTreeMap::new();
        by_source.insert("signer_unreachable".to_string(), 2u32);
        by_source.insert("locked_refusal".to_string(), 1u32);
        let now = Utc::now();
        let (_tmp, ledger) = make_ledger_with(vec![
            (sov.lct.id, &kp, HubEvent::Genesis {
                hub_name: "Test".into(), charter_hash: "sha256:0".into(),
                founding_sovereign_lct_id: sov.lct.id, created_at: Utc::now(),
            }),
            (sov.lct.id, &kp, HubEvent::DegradedReconciled {
                count: 3, first_ts: now, last_ts: now,
                entries_digest: "d".repeat(64), by_source,
            }),
        ]).await;
        let state = HubState::project(&ledger);
        assert_eq!(state.degraded.reconciliations, 1);
        assert_eq!(state.degraded.entries, 3);
        assert_eq!(state.degraded.by_source.get("signer_unreachable"), Some(&2));
        assert!(state.reputation.is_empty(), "degraded windows touch no tensor");
    }

    #[tokio::test]
    async fn member_added_and_removed_round_trip() {
        let sov = IdentityFile::generate(EntityType::Human);
        let kp = sov.keypair().unwrap();
        let alice = Uuid::new_v4();
        let (_tmp, ledger) = make_ledger_with(vec![
            (sov.lct.id, &kp, HubEvent::Genesis {
                hub_name: "Test".into(),
                charter_hash: "sha256:0".into(),
                founding_sovereign_lct_id: sov.lct.id,
                created_at: Utc::now(),
            }),
            (sov.lct.id, &kp, HubEvent::MemberAdded {
                member_lct_id: alice,
                added_by: sov.lct.id,
                member_name: Some("Alice".into()),
                member_pubkey_hex: None,
                anchor_level: None,
                trust_ceiling: None,
            }),
            (sov.lct.id, &kp, HubEvent::MemberSkillDeclared {
                member_lct_id: alice,
                skill: "Rust".into(),
                declared_by: sov.lct.id,
            }),
            (sov.lct.id, &kp, HubEvent::MemberRemoved {
                member_lct_id: alice,
                removed_by: sov.lct.id,
                reason: Some("left chapter".into()),
            }),
        ]).await;
        let state = HubState::project(&ledger);
        assert_eq!(state.member_count(), 1); // just Sovereign
        assert!(!state.members.contains_key(&alice));
        // Skill index should also drop the orphaned skill entry.
        assert!(state.find_skill("rust").is_empty());
    }

    #[tokio::test]
    async fn advance_folds_only_the_tail_and_matches_full_projection() {
        let sov = IdentityFile::generate(EntityType::Human);
        let kp = sov.keypair().unwrap();
        let alice = Uuid::new_v4();
        let (_tmp, ledger) = make_ledger_with(vec![
            (sov.lct.id, &kp, HubEvent::Genesis {
                hub_name: "Test".into(), charter_hash: "sha256:0".into(),
                founding_sovereign_lct_id: sov.lct.id, created_at: Utc::now(),
            }),
            (sov.lct.id, &kp, HubEvent::MemberAdded {
                member_lct_id: alice, added_by: sov.lct.id,
                member_name: Some("Alice".into()), member_pubkey_hex: None,
                anchor_level: None,
                trust_ceiling: None,
            }),
        ]).await;
        let full = HubState::project(&ledger);

        // Folding from 0 reproduces the full projection and reports the tail.
        let mut inc = HubState::default();
        let next = inc.advance(&ledger, 0);
        assert_eq!(next, ledger.entries().len());
        assert_eq!(inc.member_count(), full.member_count());
        assert_eq!(inc.last_index, full.last_index);
        assert!(inc.members.contains_key(&alice));

        // Advancing again from the high-water mark folds nothing (idempotent).
        let members_before = inc.member_count();
        let next2 = inc.advance(&ledger, next);
        assert_eq!(next2, next);
        assert_eq!(inc.member_count(), members_before);
    }

    #[tokio::test]
    async fn find_skill_is_case_insensitive_substring() {
        let sov = IdentityFile::generate(EntityType::Human);
        let kp = sov.keypair().unwrap();
        let alice = Uuid::new_v4();
        let bob = Uuid::new_v4();
        let (_tmp, ledger) = make_ledger_with(vec![
            (sov.lct.id, &kp, HubEvent::Genesis {
                hub_name: "Test".into(),
                charter_hash: "sha256:0".into(),
                founding_sovereign_lct_id: sov.lct.id,
                created_at: Utc::now(),
            }),
            (sov.lct.id, &kp, HubEvent::MemberAdded { member_lct_id: alice, added_by: sov.lct.id, member_name: Some("Alice".into()), member_pubkey_hex: None,
            anchor_level: None,
            trust_ceiling: None,
        }),
            (sov.lct.id, &kp, HubEvent::MemberAdded { member_lct_id: bob, added_by: sov.lct.id, member_name: Some("Bob".into()), member_pubkey_hex: None,
            anchor_level: None,
            trust_ceiling: None,
        }),
            (sov.lct.id, &kp, HubEvent::MemberSkillDeclared { member_lct_id: alice, skill: "Medical Imaging RAG".into(), declared_by: sov.lct.id }),
            (sov.lct.id, &kp, HubEvent::MemberSkillDeclared { member_lct_id: bob, skill: "Distributed Systems".into(), declared_by: sov.lct.id }),
        ]).await;
        let state = HubState::project(&ledger);
        let matches = state.find_skill("RAG");
        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0].lct_id, alice);

        let matches = state.find_skill("imaging");
        assert_eq!(matches.len(), 1);

        let matches = state.find_skill("nothing");
        assert_eq!(matches.len(), 0);
    }

    // ---------- PAIRED-CHANNELS Sprint B ----------

    /// Happy path: request → confirm → projection shows Active pair
    /// with correct initiator/counterparty/purpose; the entry's
    /// timestamp from the ledger is the `confirmed_at`.
    #[tokio::test]
    async fn pair_request_then_confirm_projects_active() {
        let sov = IdentityFile::generate(EntityType::Human);
        let kp = sov.keypair().unwrap();
        let alice = Uuid::new_v4();
        let bob = Uuid::new_v4();
        let pair_id = Uuid::new_v4();
        let t0 = Utc::now();

        let (_tmp, ledger) = make_ledger_with(vec![
            (sov.lct.id, &kp, HubEvent::Genesis {
                hub_name: "Pairs Test".into(),
                charter_hash: "sha256:0".into(),
                founding_sovereign_lct_id: sov.lct.id,
                created_at: t0,
            }),
            (alice, &kp, HubEvent::PairingRequested {
                pair_id,
                initiator_lct_id: alice,
                counterparty_lct_id: bob,
                purpose: "code review collab".into(),
                proposed_at: t0,
                expires_at: None,
            initiator_ephemeral_pub_hex: None,
            }),
            (bob, &kp, HubEvent::PairingConfirmed {
                pair_id,
                confirmed_by: bob,
            counterparty_ephemeral_pub_hex: None,
            }),
        ]).await;

        let state = HubState::project(&ledger);
        let pair = state.pairs.get(&pair_id).expect("pair projected");
        assert_eq!(pair.id, pair_id);
        assert_eq!(pair.initiator, alice);
        assert_eq!(pair.counterparty, bob);
        assert_eq!(pair.purpose, "code review collab");
        assert_eq!(pair.status, PairStatus::Active);
        assert!(pair.confirmed_at.is_some());
        assert!(pair.includes(alice));
        assert!(pair.includes(bob));
        assert!(!pair.includes(Uuid::new_v4()));
    }

    /// Confirmation from someone OTHER than the named counterparty
    /// must be a no-op at projection level (REST layer should have
    /// rejected; this is defense in depth).
    #[tokio::test]
    async fn pair_confirmation_from_wrong_signer_is_ignored() {
        let sov = IdentityFile::generate(EntityType::Human);
        let kp = sov.keypair().unwrap();
        let alice = Uuid::new_v4();
        let bob = Uuid::new_v4();
        let mallory = Uuid::new_v4();
        let pair_id = Uuid::new_v4();
        let t0 = Utc::now();

        let (_tmp, ledger) = make_ledger_with(vec![
            (sov.lct.id, &kp, HubEvent::Genesis {
                hub_name: "Pairs Test".into(),
                charter_hash: "sha256:0".into(),
                founding_sovereign_lct_id: sov.lct.id,
                created_at: t0,
            }),
            (alice, &kp, HubEvent::PairingRequested {
                pair_id,
                initiator_lct_id: alice,
                counterparty_lct_id: bob,
                purpose: "p".into(),
                proposed_at: t0,
                expires_at: None,
            initiator_ephemeral_pub_hex: None,
            }),
            // Mallory (not the counterparty) confirms — must be rejected.
            (mallory, &kp, HubEvent::PairingConfirmed {
                pair_id,
                confirmed_by: mallory,
            counterparty_ephemeral_pub_hex: None,
            }),
        ]).await;

        let state = HubState::project(&ledger);
        let pair = state.pairs.get(&pair_id).expect("pair exists");
        assert_eq!(pair.status, PairStatus::Pending,
            "confirmation from non-counterparty must not activate the pair");
        assert!(pair.confirmed_at.is_none());
    }

    /// Revoke-before-confirm cancels the pending pair. Status moves
    /// straight to Revoked without ever becoming Active.
    #[tokio::test]
    async fn pair_revoke_before_confirm_cancels() {
        let sov = IdentityFile::generate(EntityType::Human);
        let kp = sov.keypair().unwrap();
        let alice = Uuid::new_v4();
        let bob = Uuid::new_v4();
        let pair_id = Uuid::new_v4();
        let t0 = Utc::now();

        let (_tmp, ledger) = make_ledger_with(vec![
            (sov.lct.id, &kp, HubEvent::Genesis {
                hub_name: "Pairs Test".into(),
                charter_hash: "sha256:0".into(),
                founding_sovereign_lct_id: sov.lct.id,
                created_at: t0,
            }),
            (alice, &kp, HubEvent::PairingRequested {
                pair_id,
                initiator_lct_id: alice,
                counterparty_lct_id: bob,
                purpose: "p".into(),
                proposed_at: t0,
                expires_at: None,
            initiator_ephemeral_pub_hex: None,
            }),
            (alice, &kp, HubEvent::PairingRevoked {
                pair_id,
                revoked_by: alice,
                revocation_kind: PairRevocationKind::Voluntary,
                reason: Some("changed my mind".into()),
            }),
        ]).await;

        let state = HubState::project(&ledger);
        let pair = state.pairs.get(&pair_id).unwrap();
        assert_eq!(pair.status, PairStatus::Revoked);
        assert!(pair.confirmed_at.is_none(), "never reached Active");
        assert!(pair.revoked_at.is_some());
        assert_eq!(pair.revocation_kind, Some(PairRevocationKind::Voluntary));
        assert_eq!(pair.revocation_reason.as_deref(), Some("changed my mind"));
    }

    /// Once revoked, subsequent revoke events don't bump the revocation
    /// timestamp / kind. First revocation is canonical.
    #[tokio::test]
    async fn pair_revoke_is_idempotent() {
        let sov = IdentityFile::generate(EntityType::Human);
        let kp = sov.keypair().unwrap();
        let alice = Uuid::new_v4();
        let bob = Uuid::new_v4();
        let pair_id = Uuid::new_v4();
        let t0 = Utc::now();

        let (_tmp, ledger) = make_ledger_with(vec![
            (sov.lct.id, &kp, HubEvent::Genesis {
                hub_name: "Pairs Test".into(),
                charter_hash: "sha256:0".into(),
                founding_sovereign_lct_id: sov.lct.id,
                created_at: t0,
            }),
            (alice, &kp, HubEvent::PairingRequested {
                pair_id, initiator_lct_id: alice, counterparty_lct_id: bob,
                purpose: "p".into(), proposed_at: t0, expires_at: None,
            initiator_ephemeral_pub_hex: None,
            }),
            (alice, &kp, HubEvent::PairingRevoked {
                pair_id, revoked_by: alice,
                revocation_kind: PairRevocationKind::Voluntary,
                reason: Some("first".into()),
            }),
            (alice, &kp, HubEvent::PairingRevoked {
                pair_id, revoked_by: alice,
                revocation_kind: PairRevocationKind::HubLaw,
                reason: Some("second — should be ignored".into()),
            }),
        ]).await;

        let state = HubState::project(&ledger);
        let pair = state.pairs.get(&pair_id).unwrap();
        assert_eq!(pair.revocation_kind, Some(PairRevocationKind::Voluntary),
            "first revocation wins; second is no-op");
        assert_eq!(pair.revocation_reason.as_deref(), Some("first"));
    }

    /// Multiple distinct pairs coexist without interference.
    #[tokio::test]
    async fn multiple_pairs_project_independently() {
        let sov = IdentityFile::generate(EntityType::Human);
        let kp = sov.keypair().unwrap();
        let alice = Uuid::new_v4();
        let bob = Uuid::new_v4();
        let carol = Uuid::new_v4();
        let p1 = Uuid::new_v4();
        let p2 = Uuid::new_v4();
        let t0 = Utc::now();

        let (_tmp, ledger) = make_ledger_with(vec![
            (sov.lct.id, &kp, HubEvent::Genesis {
                hub_name: "T".into(), charter_hash: "0".into(),
                founding_sovereign_lct_id: sov.lct.id, created_at: t0,
            }),
            // alice-bob: confirmed
            (alice, &kp, HubEvent::PairingRequested {
                pair_id: p1, initiator_lct_id: alice, counterparty_lct_id: bob,
                purpose: "p1".into(), proposed_at: t0, expires_at: None,
            initiator_ephemeral_pub_hex: None,
            }),
            (bob, &kp, HubEvent::PairingConfirmed { pair_id: p1, confirmed_by: bob, counterparty_ephemeral_pub_hex: None }),
            // alice-carol: still pending
            (alice, &kp, HubEvent::PairingRequested {
                pair_id: p2, initiator_lct_id: alice, counterparty_lct_id: carol,
                purpose: "p2".into(), proposed_at: t0, expires_at: None,
            initiator_ephemeral_pub_hex: None,
            }),
        ]).await;

        let state = HubState::project(&ledger);
        assert_eq!(state.pairs.len(), 2);
        assert_eq!(state.pairs[&p1].status, PairStatus::Active);
        assert_eq!(state.pairs[&p2].status, PairStatus::Pending);
        // Alice is in both; bob in only p1; carol in only p2.
        let alices_pairs: Vec<_> = state.pairs.values()
            .filter(|p| p.includes(alice)).collect();
        assert_eq!(alices_pairs.len(), 2);
    }

    /// `effective_status` returns "expired" when past `expires_at`
    /// even though the stored status is still Active.
    #[tokio::test]
    async fn pair_effective_status_handles_expiry() {
        let sov = IdentityFile::generate(EntityType::Human);
        let kp = sov.keypair().unwrap();
        let alice = Uuid::new_v4();
        let bob = Uuid::new_v4();
        let pair_id = Uuid::new_v4();
        let t0 = Utc::now();
        let expires = t0 + chrono::Duration::seconds(60);

        let (_tmp, ledger) = make_ledger_with(vec![
            (sov.lct.id, &kp, HubEvent::Genesis {
                hub_name: "T".into(), charter_hash: "0".into(),
                founding_sovereign_lct_id: sov.lct.id, created_at: t0,
            }),
            (alice, &kp, HubEvent::PairingRequested {
                pair_id, initiator_lct_id: alice, counterparty_lct_id: bob,
                purpose: "p".into(), proposed_at: t0,
                expires_at: Some(expires),
            initiator_ephemeral_pub_hex: None,
            }),
            (bob, &kp, HubEvent::PairingConfirmed { pair_id, confirmed_by: bob, counterparty_ephemeral_pub_hex: None }),
        ]).await;

        let state = HubState::project(&ledger);
        let pair = state.pairs.get(&pair_id).unwrap();
        assert_eq!(pair.effective_status(t0 + chrono::Duration::seconds(30)), "active");
        assert_eq!(pair.effective_status(t0 + chrono::Duration::seconds(120)), "expired");
    }

    /// Serde round-trip for the new event types via the existing
    /// HubEvent kind-tag machinery. Catches schema-level breakage.
    #[tokio::test]
    async fn pair_events_serde_round_trip() {
        let pair_id = Uuid::new_v4();
        let alice = Uuid::new_v4();
        let bob = Uuid::new_v4();
        let t0 = Utc::now();

        let req = HubEvent::PairingRequested {
            pair_id, initiator_lct_id: alice, counterparty_lct_id: bob,
            purpose: "x".into(), proposed_at: t0, expires_at: None,
        initiator_ephemeral_pub_hex: None,
        };
        let req_json = serde_json::to_string(&req).unwrap();
        assert!(req_json.contains("\"kind\":\"pairing_requested\""));
        let back: HubEvent = serde_json::from_str(&req_json).unwrap();
        assert_eq!(back.kind(), "pairing_requested");

        let conf = HubEvent::PairingConfirmed { pair_id, confirmed_by: bob, counterparty_ephemeral_pub_hex: None };
        let conf_json = serde_json::to_string(&conf).unwrap();
        assert!(conf_json.contains("\"kind\":\"pairing_confirmed\""));

        let rev = HubEvent::PairingRevoked {
            pair_id, revoked_by: alice,
            revocation_kind: PairRevocationKind::HubLaw,
            reason: None,
        };
        let rev_json = serde_json::to_string(&rev).unwrap();
        assert!(rev_json.contains("\"kind\":\"pairing_revoked\""));
        // Canonical form after the chapter→hub rename.
        assert!(rev_json.contains("\"revocation_kind\":\"hub_law\""));
        // No reason -> field skipped
        assert!(!rev_json.contains("\"reason\""));

        // Back-compat: pre-rename ledgers serialized this as "chapter_law";
        // the serde alias must still deserialize them.
        let legacy = rev_json.replace("\"hub_law\"", "\"chapter_law\"");
        let back: HubEvent = serde_json::from_str(&legacy).unwrap();
        match back {
            HubEvent::PairingRevoked { revocation_kind, .. } => {
                assert_eq!(revocation_kind, PairRevocationKind::HubLaw);
            }
            _ => panic!("expected PairingRevoked"),
        }
    }

    #[tokio::test]
    async fn value_only_profile_update_preserves_visibility_tier() {
        // Review 2026-07-23: a value update that omits the tier used to reset
        // a SelfOnly field to Members — silent re-disclosure. The contract:
        // omitted tier on an EXISTING field preserves it; a NEW field
        // defaults to Members.
        let sov = IdentityFile::generate(EntityType::Human);
        let kp = sov.keypair().unwrap();
        let owner = sov.lct.id;
        let genesis = HubEvent::Genesis {
            hub_name: "Test".into(), charter_hash: "sha256:0".into(),
            founding_sovereign_lct_id: owner, created_at: Utc::now(),
        };
        let mut set_secret = BTreeMap::new();
        set_secret.insert("phone".to_string(), "555-0100".to_string());
        let mut set_secret_vis = BTreeMap::new();
        set_secret_vis.insert("phone".to_string(), ProfileVisibility::SelfOnly);
        let create = HubEvent::MemberProfileUpdated {
            member_lct_id: owner,
            fields: set_secret,
            visibilities: set_secret_vis,
            updated_by: owner,
        };
        // Value-only update: NO visibilities map (what a client that doesn't
        // resend tiers produces).
        let mut new_value = BTreeMap::new();
        new_value.insert("phone".to_string(), "555-0199".to_string());
        let mut brand_new = new_value.clone();
        brand_new.insert("website".to_string(), "example.org".to_string());
        let update = HubEvent::MemberProfileUpdated {
            member_lct_id: owner,
            fields: brand_new,
            visibilities: BTreeMap::new(),
            updated_by: owner,
        };
        let (_t, ledger) = make_ledger_with(vec![
            (owner, &kp, genesis), (owner, &kp, create), (owner, &kp, update),
        ]).await;
        let state = HubState::project(&ledger);
        let member = state.members.get(&owner).unwrap();
        let phone = member.profile.get("phone").unwrap();
        assert_eq!(phone.value, "555-0199", "value updated");
        assert_eq!(
            phone.visibility,
            ProfileVisibility::SelfOnly,
            "omitted tier PRESERVES the existing SelfOnly — no silent re-disclosure"
        );
        assert_eq!(
            member.profile.get("website").unwrap().visibility,
            ProfileVisibility::Members,
            "brand-new field defaults to Members"
        );
    }

    #[test]
    fn visible_profile_respects_tiers() {
        let alice = Uuid::new_v4();
        let bob = Uuid::new_v4();
        let mut profile = BTreeMap::new();
        profile.insert("public".into(), ProfileField::new("pub", ProfileVisibility::Public));
        profile.insert("members".into(), ProfileField::new("mem", ProfileVisibility::Members));
        profile.insert("self".into(), ProfileField::new("secret", ProfileVisibility::SelfOnly));
        let member = Member {
            lct_id: alice,
            name: Some("Alice".into()),
            skills: BTreeSet::new(),
            profile,
        };

        // Self sees all three.
        let self_view = member.visible_profile(Some(alice), true, false);
        assert_eq!(self_view.len(), 3);
        assert_eq!(self_view.get("self"), Some(&"secret".to_string()));

        // Another member sees public + members, not self.
        let member_view = member.visible_profile(Some(bob), true, false);
        assert_eq!(member_view.len(), 2);
        assert!(member_view.contains_key("public"));
        assert!(member_view.contains_key("members"));
        assert!(!member_view.contains_key("self"));

        // Operator sees everything.
        let op_view = member.visible_profile(None, true, true);
        assert_eq!(op_view.len(), 3);

        // Anonymous/external sees only public.
        let anon_view = member.visible_profile(None, false, false);
        assert_eq!(anon_view.len(), 1);
        assert_eq!(anon_view.get("public"), Some(&"pub".to_string()));
    }

    #[test]
    fn to_view_serializes_filtered_profile_only() {
        let alice = Uuid::new_v4();
        let mut profile = BTreeMap::new();
        profile.insert("bio".into(), ProfileField::new("hi", ProfileVisibility::Public));
        profile.insert("phone".into(), ProfileField::new("555", ProfileVisibility::SelfOnly));
        let member = Member {
            lct_id: alice,
            name: Some("Alice".into()),
            skills: BTreeSet::from(["rust".into()]),
            profile,
        };
        let view = member.to_view(Some(alice), true, false);
        assert_eq!(view.lct_id, alice);
        assert_eq!(view.profile.len(), 2);
        assert!(!serde_json::to_string(&view).unwrap().contains("\"visibility\""),
            "MemberView must not expose the visibility tier metadata");
    }

    /// **The precondition behind issue 707's optimistic "Today" paragraph.**
    /// `resolve_sponsor_verdict` computes `sponsor_is_resolved_member` as
    /// `members ∧ member_pubkeys`. This fold shows the two most authoritative
    /// identities on any hub satisfy the first conjunct and not the second:
    /// `Genesis` seeds the founding Sovereign into `members` with no pin, and
    /// `CouncilMemberAdded` writes `council_pubkeys` — never `member_pubkeys`.
    /// So naming either as a sponsor is *Refuted(NotResolved)*, one clause
    /// earlier than the *Undecidable(VouchNotAttested)* the law docs predict,
    /// and the operator's note says they are "not a key-bound member of this
    /// society" — which is false about both.
    #[tokio::test]
    async fn sovereign_and_council_are_members_without_member_pubkeys() {
        let sov = IdentityFile::generate(EntityType::Human);
        let kp = sov.keypair().unwrap();
        let council = Uuid::new_v4();
        let ordinary = Uuid::new_v4();
        let council_kp = web4_core::crypto::KeyPair::generate();
        let ordinary_kp = web4_core::crypto::KeyPair::generate();
        let (_tmp, ledger) = make_ledger_with(vec![
            (sov.lct.id, &kp, HubEvent::Genesis {
                hub_name: "Test".into(),
                charter_hash: "sha256:0".into(),
                founding_sovereign_lct_id: sov.lct.id,
                created_at: Utc::now(),
            }),
            (sov.lct.id, &kp, HubEvent::CouncilMemberAdded {
                member_lct_id: council,
                member_pubkey_hex: council_kp.verifying_key().to_hex(),
                added_by: sov.lct.id,
                member_name: Some("Co-Sovereign".into()),
            }),
            // The control: an ordinary admission, pinned the ordinary way.
            (sov.lct.id, &kp, HubEvent::MemberAdded {
                member_lct_id: ordinary,
                added_by: sov.lct.id,
                member_name: Some("Citizen".into()),
                member_pubkey_hex: Some(ordinary_kp.verifying_key().to_hex()),
                anchor_level: None, trust_ceiling: None,
            }),
        ]).await;
        let state = HubState::project(&ledger);

        // All three are members...
        for m in [sov.lct.id, council, ordinary] {
            assert!(state.members.contains_key(&m), "{m} is a member");
        }
        // ...but the sponsor predicate's second conjunct holds for one of them.
        assert!(!state.member_pubkeys.contains_key(&sov.lct.id),
            "Genesis pins no member key for the founding Sovereign");
        assert!(!state.member_pubkeys.contains_key(&council),
            "CouncilMemberAdded pins into council_pubkeys, not member_pubkeys");
        assert!(state.member_pubkeys.contains_key(&ordinary),
            "control: an ordinary MemberAdded DOES pin — so the two misses above \
             are the event shape, not a broken fixture");

        // The council key is not lost, merely elsewhere: the hub's resolver
        // merges three sources at startup, and only one of them is the map the
        // sponsor predicate reads.
        assert!(state.council_pubkeys.contains_key(&council),
            "the co-Sovereign's key IS projected — into the map nobody consults here");
    }

    // ------------------------------------------------------------------
    // Characterization: Sprout's "the id bridge is already in HubState"
    // resolver (forum 74f8559f, 2026-08-21), transcribed VERBATIM from its
    // §2 and measured against this projection. These tests assert what the
    // shape DOES, not what it should do — the same discipline as web4#758.
    // ------------------------------------------------------------------

    /// Sprout's proposed resolver, exactly as written:
    ///   registry[witness].document.id → member_pubkeys[uuid] → equality on the key.
    /// Signature matches `CitizenshipRecord::verify_quorum`'s `Fn(&str) -> Option<PublicKey>`.
    fn sprout_bridge(state: &HubState, witness: &str) -> Option<web4_core::crypto::PublicKey> {
        let doc = &state.registry.get(witness)?.document;
        let pinned = state.member_pubkeys.get(&doc.id)?;
        (pinned == &doc.public_key.to_hex()).then(|| doc.public_key.clone())
    }

    /// Publish `lct` into the registry under its canonical pubkey-derived id,
    /// returning that id (what an `Attestation.witness` would carry).
    fn publish(state: &mut HubState, lct: &web4_core::lct::Lct) -> String {
        let lct_id = web4_core::lct::derive_lct_id(&lct.public_key);
        state.apply(&HubEvent::LctPublished {
            lct_id: lct_id.clone(),
            document: lct.clone(),
            published_by: lct.id,
            provenance: crate::events::LctProvenance::SelfIssued,
            published_at: Utc::now(),
        }, Utc::now(), 1);
        lct_id
    }

    fn keyed_lct(id: Uuid) -> (web4_core::lct::Lct, String) {
        let kp = web4_core::crypto::KeyPair::generate();
        let hex = kp.verifying_key().to_hex();
        (crate::hub::hestia_sovereign_lct(id, &hex).unwrap(), hex)
    }

    /// POSITIVE CONTROL. Where all three of Sprout's preconditions hold — the
    /// member is pinned via `MemberAdded`, the pin is lowercase hex, and the
    /// published document's `id` equals the membership uuid — the walk resolves.
    /// The shape is sound; the four tests below are about what it MISSES.
    #[tokio::test]
    async fn sprout_bridge_resolves_an_ordinary_pinned_member() {
        let mut state = HubState::default();
        let member = Uuid::new_v4();
        let (lct, hex) = keyed_lct(member);
        state.apply(&HubEvent::MemberAdded {
            member_lct_id: member, added_by: Uuid::nil(),
            member_name: Some("Alice".into()), member_pubkey_hex: Some(hex.clone()),
            anchor_level: None, trust_ceiling: None,
        }, Utc::now(), 1);
        let witness = publish(&mut state, &lct);
        assert_eq!(sprout_bridge(&state, &witness).map(|k| k.to_hex()), Some(hex),
            "the bridge must resolve where the pin, the case, and the uuid all line up");
    }

    /// C8 — the founding Sovereign is UNRESOLVABLE by the bridge.
    /// `Genesis` seeds a `members` row and NEVER a `member_pubkeys` entry
    /// (state.rs `Genesis` arm), and `HubState` carries only
    /// `founding_sovereign_lct_id` — a Uuid, no key. The Sovereign's key is
    /// loaded from the identity store/vault into the resolver at
    /// `RestState::new` (rest.rs ~336-356), OUTSIDE this projection. So the
    /// bridge-as-a-HubState-method structurally cannot resolve the one
    /// identity that signs every ledger entry.
    #[tokio::test]
    async fn sprout_bridge_cannot_resolve_the_founding_sovereign() {
        let mut state = HubState::default();
        let sov = Uuid::new_v4();
        let (lct, _hex) = keyed_lct(sov);
        state.apply(&HubEvent::Genesis {
            hub_name: "Fleet".into(), charter_hash: "sha256:0".into(),
            founding_sovereign_lct_id: sov, created_at: Utc::now(),
        }, Utc::now(), 0);
        let witness = publish(&mut state, &lct);

        assert!(state.members.contains_key(&sov), "the Sovereign IS a member");
        assert!(state.registry.contains_key(witness.as_str()), "and its LCT IS published");
        assert!(!state.member_pubkeys.contains_key(&sov),
            "but Genesis pins no key — the gap the /admin pill was rewritten for");
        assert_eq!(state.founding_sovereign_lct_id, Some(sov));
        assert_eq!(sprout_bridge(&state, &witness), None,
            "C8: the Sovereign resolves to None — a keyed, admission-gated identity \
             the bridge silently cannot see");
    }

    /// C9 — every council holder (co-Sovereign) is UNRESOLVABLE.
    /// `CouncilMemberAdded` writes `council_pubkeys` and adds a `members` row
    /// in the same arm (state.rs ~961-972); it never touches `member_pubkeys`.
    /// `RestState::new` seeds the daemon resolver from `council_pubkeys`
    /// separately, so their envelopes verify — the bridge's would not.
    #[tokio::test]
    async fn sprout_bridge_cannot_resolve_a_council_holder() {
        let mut state = HubState::default();
        let holder = Uuid::new_v4();
        let (lct, hex) = keyed_lct(holder);
        state.apply(&HubEvent::CouncilMemberAdded {
            member_lct_id: holder, member_pubkey_hex: hex.clone(),
            added_by: Uuid::nil(), member_name: Some("Holder".into()),
        }, Utc::now(), 1);
        let witness = publish(&mut state, &lct);

        assert!(state.members.contains_key(&holder), "a council holder IS a member");
        assert_eq!(state.council_pubkeys.get(&holder), Some(&hex), "and IS keyed");
        assert!(!state.member_pubkeys.contains_key(&holder),
            "in the other map — the third resolver source");
        assert_eq!(sprout_bridge(&state, &witness), None,
            "C9: co-Sovereigns resolve to None — the bridge reads one of three sources");
    }

    /// C10 — a mixed-case pin is unresolvable by an equality the daemon's own
    /// path tolerates. `member_pubkey_hex` is stored VERBATIM as the applicant
    /// supplied it (state.rs MemberAdded arm; rest.rs `request_citizenship`
    /// passes `caller_pubkey_hex` through with no normalization), while
    /// `PublicKey::to_hex` is `hex::encode` — always lowercase. `hex::decode`
    /// is case-insensitive, so `hestia_sovereign_lct` reconstructs the SAME key
    /// and the envelope resolver works. Only the string comparison fails.
    #[tokio::test]
    async fn sprout_bridge_fails_on_a_mixed_case_pin_the_daemon_accepts() {
        let mut state = HubState::default();
        let member = Uuid::new_v4();
        let (lct, hex) = keyed_lct(member);
        let upper = hex.to_uppercase();
        assert_ne!(upper, hex, "fixture must actually differ in case");
        state.apply(&HubEvent::MemberAdded {
            member_lct_id: member, added_by: Uuid::nil(),
            member_name: Some("Bob".into()), member_pubkey_hex: Some(upper.clone()),
            anchor_level: None, trust_ceiling: None,
        }, Utc::now(), 1);
        let witness = publish(&mut state, &lct);

        assert_eq!(state.member_pubkeys.get(&member), Some(&upper),
            "the fold stores the applicant's spelling verbatim");
        let reconstructed = crate::hub::hestia_sovereign_lct(member, &upper).unwrap();
        assert_eq!(reconstructed.public_key.to_hex(), hex,
            "the daemon's own path decodes it to the identical key");
        assert_eq!(sprout_bridge(&state, &witness), None,
            "C10: same key, same member, silently unresolvable — compare bytes, not strings");
    }

    /// C11 — the `document.id → member_lct_id` hop is a CONVENTION, not an
    /// invariant. `request_citizenship` pins `member_lct_id: caller_lct_id`
    /// with a caller-supplied `pubkey_hex` and binds neither to any published
    /// document (rest.rs ~4915). A member who joined under a different uuid
    /// than the one in its published LCT is unresolvable, with no signal.
    #[tokio::test]
    async fn sprout_bridge_returns_none_when_the_membership_uuid_is_not_the_document_id() {
        let mut state = HubState::default();
        let membership_uuid = Uuid::new_v4();
        let document_uuid = Uuid::new_v4();
        let (lct, hex) = keyed_lct(document_uuid);
        state.apply(&HubEvent::MemberAdded {
            member_lct_id: membership_uuid, added_by: Uuid::nil(),
            member_name: Some("Carol".into()), member_pubkey_hex: Some(hex.clone()),
            anchor_level: None, trust_ceiling: None,
        }, Utc::now(), 1);
        let witness = publish(&mut state, &lct);

        assert_eq!(state.member_pubkeys.get(&membership_uuid), Some(&hex),
            "the very same key is pinned, under the joiner's chosen uuid");
        assert_eq!(sprout_bridge(&state, &witness), None,
            "C11: the walk indexes on document.id, which nothing binds to the pin");
    }

    // ------------------------------------------------------------------
    // R6' — Legion, 2026-08-21. HUB's roster clause says: where a key
    // resolves, the check is `derive_lct_id(pk) == id`. Taken as a VERIFIER
    // that is a second step after the bridge. Taken as a CONSTRUCTOR it
    // replaces the bridge: map the keyed union FORWARD through the same
    // derivation instead of walking the registry BACKWARD to a uuid.
    //
    // Same inputs, same trust source (only pinned keys), one hop instead of
    // three — and the hops it drops are exactly the ones C10 and C11 fail on.
    // These arms measure that against the identical fixtures above rather
    // than asserting it. C8 is measured as still-failing HERE, deliberately:
    // the inversion does not rescue the Sovereign *from this projection*,
    // because its key is not in it at any depth. HUB then showed that this is
    // an artifact of the address rather than of the inversion — sited at
    // `MapResolver`, where `RestState::new` has already assembled all three
    // sources, C8 dissolves with the rest. The `hub-daemon` arms in
    // `rest.rs` measure that, and HUB's #759 §3 conclusion is what both
    // halves land on: the roster belongs beside the resolver, over the
    // three-source union.
    // ------------------------------------------------------------------

    /// The inverted resolver, over the keyed union `HubState` actually holds.
    /// Signature matches `CitizenshipRecord::verify_quorum`'s
    /// `Fn(&str) -> Option<PublicKey>`, same as `sprout_bridge`.
    fn derived_resolver(state: &HubState, witness: &str) -> Option<web4_core::crypto::PublicKey> {
        state
            .member_pubkeys
            .iter()
            .chain(state.council_pubkeys.iter())
            .filter_map(|(uuid, hex)| crate::hub::hestia_sovereign_lct(*uuid, hex).ok())
            .map(|lct| lct.public_key)
            .find(|pk| web4_core::lct::derive_lct_id(pk) == witness)
    }

    /// POSITIVE CONTROL, matching `sprout_bridge_resolves_an_ordinary_pinned_member`.
    #[tokio::test]
    async fn derived_resolver_resolves_an_ordinary_pinned_member() {
        let mut state = HubState::default();
        let member = Uuid::new_v4();
        let (lct, hex) = keyed_lct(member);
        state.apply(&HubEvent::MemberAdded {
            member_lct_id: member, added_by: Uuid::nil(),
            member_name: Some("Alice".into()), member_pubkey_hex: Some(hex.clone()),
            anchor_level: None, trust_ceiling: None,
        }, Utc::now(), 1);
        let witness = publish(&mut state, &lct);
        assert_eq!(derived_resolver(&state, &witness).map(|k| k.to_hex()), Some(hex));
    }

    /// NEGATIVE CONTROL — the property the bridge was chosen for must survive
    /// the inversion. Trust still comes only from a pin: an unpinned key that
    /// publishes itself resolves to `None`, so three self-issued publishes buy
    /// nothing and a quorum still costs three admissions.
    #[tokio::test]
    async fn derived_resolver_refuses_a_self_published_unpinned_key() {
        let mut state = HubState::default();
        let (lct, _hex) = keyed_lct(Uuid::new_v4());
        let witness = publish(&mut state, &lct);
        assert!(state.registry.contains_key(witness.as_str()), "it IS published");
        assert_eq!(derived_resolver(&state, &witness), None,
            "publishing is not admission — the map is built from pins, not from the registry");
    }

    /// NEGATIVE CONTROL — a witness string in the membership space resolves to
    /// `None`, the same answer Sprout's bridge gives it. The inversion does not
    /// reopen the namespace ("one resolver, one answer"), and it cannot: it only
    /// ever produces `lct:web4:mb32:…` keys.
    #[tokio::test]
    async fn derived_resolver_refuses_a_membership_space_witness_string() {
        let mut state = HubState::default();
        let member = Uuid::new_v4();
        let (lct, hex) = keyed_lct(member);
        state.apply(&HubEvent::MemberAdded {
            member_lct_id: member, added_by: Uuid::nil(),
            member_name: Some("Alice".into()), member_pubkey_hex: Some(hex),
            anchor_level: None, trust_ceiling: None,
        }, Utc::now(), 1);
        let _ = publish(&mut state, &lct);
        assert_eq!(derived_resolver(&state, &format!("lct:web4:member:{member}")), None,
            "the legacy witness-id form has no key under either resolver");
    }

    /// C8 fails AT THIS ADDRESS, and this arm exists to keep that visible —
    /// but the headline it was first written under ("C8 does not dissolve")
    /// was wrong, and HUB falsified it. `Genesis` puts no key anywhere in
    /// `HubState`, so no *projection-local* resolver of any shape can see the
    /// Sovereign. That is a fact about `HubState`, not about resolvers: the
    /// Sovereign's key reaches `RestState::new` from the `IdentityFile` or the
    /// Hestia config (rest.rs:334-345) and is inserted into the resolver one
    /// line later, so sited at `MapResolver` the identical witness string DOES
    /// resolve. Measured in `hub-daemon`:
    /// `c8_dissolves_at_the_resolver_and_survives_only_in_the_projection`.
    ///
    /// So C8 is an artifact of the ADDRESS, and the inversion belongs beside
    /// the resolver — which is where HUB's #759 §3 put the roster to begin
    /// with. Read this arm as "the projection is the wrong address", not as
    /// "the Sovereign is unreachable".
    /// (forum `hub-r6-prime-taken-but-resited-…-2026-08-21.md` §2.)
    #[tokio::test]
    async fn derived_resolver_cannot_resolve_the_founding_sovereign_at_this_address() {
        let mut state = HubState::default();
        let sov = Uuid::new_v4();
        let (lct, _hex) = keyed_lct(sov);
        state.apply(&HubEvent::Genesis {
            hub_name: "Fleet".into(), charter_hash: "sha256:0".into(),
            founding_sovereign_lct_id: sov, created_at: Utc::now(),
        }, Utc::now(), 0);
        let witness = publish(&mut state, &lct);
        assert_eq!(sprout_bridge(&state, &witness), None, "C8 under the bridge");
        assert_eq!(derived_resolver(&state, &witness), None,
            "C8 under the inversion too, SITED HERE — the key is absent from this \
             projection, not merely misindexed by it. It is present one layer up, \
             and that is where the roster goes");
    }

    /// C9 IS DISSOLVED — for free, because the union is one `.chain()` and the
    /// council map is already in this projection. Contrast
    /// `sprout_bridge_cannot_resolve_a_council_holder`, same fixture.
    #[tokio::test]
    async fn derived_resolver_resolves_a_council_holder_the_bridge_misses() {
        let mut state = HubState::default();
        let holder = Uuid::new_v4();
        let (lct, hex) = keyed_lct(holder);
        state.apply(&HubEvent::CouncilMemberAdded {
            member_lct_id: holder, member_pubkey_hex: hex.clone(),
            added_by: Uuid::nil(), member_name: Some("Holder".into()),
        }, Utc::now(), 1);
        let witness = publish(&mut state, &lct);
        assert_eq!(sprout_bridge(&state, &witness), None, "C9 under the bridge");
        assert_eq!(derived_resolver(&state, &witness).map(|k| k.to_hex()), Some(hex),
            "C9 dissolved: a co-Sovereign is keyed, and the union sees it");
    }

    /// C10 IS DISSOLVED — structurally, not by adding a normalization step.
    /// The inversion never compares hex strings; it compares derived ids, and
    /// `derive_lct_id` takes a `PublicKey` that `hex::decode` already
    /// normalized. The class of bug cannot recur here.
    #[tokio::test]
    async fn derived_resolver_resolves_a_mixed_case_pin_the_bridge_drops() {
        let mut state = HubState::default();
        let member = Uuid::new_v4();
        let (lct, hex) = keyed_lct(member);
        let upper = hex.to_uppercase();
        assert_ne!(upper, hex, "fixture must actually differ in case");
        state.apply(&HubEvent::MemberAdded {
            member_lct_id: member, added_by: Uuid::nil(),
            member_name: Some("Bob".into()), member_pubkey_hex: Some(upper),
            anchor_level: None, trust_ceiling: None,
        }, Utc::now(), 1);
        let witness = publish(&mut state, &lct);
        assert_eq!(sprout_bridge(&state, &witness), None, "C10 under the bridge");
        assert_eq!(derived_resolver(&state, &witness).map(|k| k.to_hex()), Some(hex),
            "C10 dissolved: no string comparison survives to fail");
    }

    /// C11 IS DISSOLVED — and this is the one that changes what the roster IS.
    /// `document.id` is never read, so the convention it depends on cannot be
    /// violated. The stronger form of the same fact is the next arm.
    #[tokio::test]
    async fn derived_resolver_ignores_the_document_id_hop_entirely() {
        let mut state = HubState::default();
        let membership_uuid = Uuid::new_v4();
        let document_uuid = Uuid::new_v4();
        let (lct, hex) = keyed_lct(document_uuid);
        state.apply(&HubEvent::MemberAdded {
            member_lct_id: membership_uuid, added_by: Uuid::nil(),
            member_name: Some("Carol".into()), member_pubkey_hex: Some(hex.clone()),
            anchor_level: None, trust_ceiling: None,
        }, Utc::now(), 1);
        let witness = publish(&mut state, &lct);
        assert_eq!(sprout_bridge(&state, &witness), None, "C11 under the bridge");
        assert_eq!(derived_resolver(&state, &witness).map(|k| k.to_hex()), Some(hex),
            "C11 dissolved: the uuid the joiner chose is not on the path");
    }

    /// The registry is not on the path AT ALL. A pinned member resolves as a
    /// witness with NOTHING published — which is the reachability question for
    /// the pilot, not a cosmetic difference: `hestia_sovereign_lct` synthesises
    /// an Lct with `binding_proof: None`, and registry ingest is fail-closed on
    /// exactly that absence, so a member keyed only through the hub's own
    /// synthesis has no route into `registry` to be bridged from.
    #[tokio::test]
    async fn derived_resolver_needs_no_registry_entry() {
        let mut state = HubState::default();
        let member = Uuid::new_v4();
        let (lct, hex) = keyed_lct(member);
        state.apply(&HubEvent::MemberAdded {
            member_lct_id: member, added_by: Uuid::nil(),
            member_name: Some("Dave".into()), member_pubkey_hex: Some(hex.clone()),
            anchor_level: None, trust_ceiling: None,
        }, Utc::now(), 1);
        let witness = web4_core::lct::derive_lct_id(&lct.public_key);

        assert!(state.registry.is_empty(), "nothing published");
        assert_eq!(sprout_bridge(&state, &witness), None,
            "the bridge's first hop is registry.get — no entry, no key");
        assert_eq!(derived_resolver(&state, &witness).map(|k| k.to_hex()), Some(hex),
            "the inversion resolves an unpublished but ADMITTED member");
    }

    // ------------------------------------------------------------------
    // LCT identity convergence Slice C, C7: the opkey rollback guard.
    // ------------------------------------------------------------------

    mod c7 {
        use super::super::*;
        use web4_core::crypto::{KeyPair, PublicKey};
        use web4_core::lct::{EntityType, Lct, HUB_CHANNEL_PURPOSE as P};

        /// A document from `base` whose `hub-channel` vouches are exactly `keys`, each signed by `binding`.
        fn with_keys(base: &Lct, binding: &KeyPair, keys: &[&PublicKey]) -> Lct {
            let mut doc = base.clone();
            doc.operational_keys.clear();
            for k in keys {
                let mut one = base.clone();
                one.authorize_operational_key(P, (*k).clone(), binding);
                doc.operational_keys.extend(one.operational_keys.into_iter().filter(|o| o.purpose == P));
            }
            doc
        }

        fn publish(state: &mut HubState, doc: &Lct) {
            state.apply(&HubEvent::LctPublished {
                lct_id: web4_core::lct::derive_lct_id(&doc.public_key),
                document: doc.clone(),
                published_by: doc.id,
                provenance: crate::events::LctProvenance::SelfIssued,
                published_at: Utc::now(),
            }, Utc::now(), 1);
        }

        fn setup() -> (Lct, KeyPair, crate::ids::CanonicalLctId, [PublicKey; 3]) {
            let (lct, binding) = Lct::new(EntityType::Human, None);
            let id = crate::ids::CanonicalLctId::derive(&lct.public_key);
            let ks = [0, 1, 2].map(|_| KeyPair::generate().verifying_key());
            (lct, binding, id, ks)
        }

        /// A rotation in one publish supersedes the old key: replaying the old document is refused,
        /// whoever relays it. The current key stays publishable.
        #[test]
        fn rotation_supersedes_and_replay_is_refused() {
            let (lct, b, id, [k0, k1, _]) = setup();
            let mut s = HubState::default();
            let old = with_keys(&lct, &b, &[&k0]);
            publish(&mut s, &old);
            publish(&mut s, &with_keys(&lct, &b, &[&k1]));
            assert_eq!(s.opkey_rollback(&id, &old), Some((P.to_string(), k0.to_hex())));
            assert_eq!(s.opkey_rollback(&id, &with_keys(&lct, &b, &[&k1])), None);
        }

        /// A key still carried is never superseded: `{K0}` → `{K0, K1}` supersedes nothing, and K0 can
        /// still be published (the set difference).
        #[test]
        fn adding_a_key_supersedes_nothing() {
            let (lct, b, id, [k0, k1, _]) = setup();
            let mut s = HubState::default();
            publish(&mut s, &with_keys(&lct, &b, &[&k0]));
            publish(&mut s, &with_keys(&lct, &b, &[&k0, &k1]));
            assert!(s.superseded_opkeys.get(&id).is_none_or(|x| x.is_empty()));
            assert_eq!(s.opkey_rollback(&id, &with_keys(&lct, &b, &[&k0])), None);
        }

        /// CBP's overlap case: with `{K0, K1}` stored, a non-subject's `{K0}` introduces nothing, so it
        /// supersedes nothing, and the subject can still republish `{K1}`.
        #[test]
        fn a_relayed_subset_supersedes_nothing() {
            let (lct, b, id, [k0, k1, _]) = setup();
            let mut s = HubState::default();
            publish(&mut s, &with_keys(&lct, &b, &[&k0, &k1]));
            publish(&mut s, &with_keys(&lct, &b, &[&k0]));
            assert_eq!(s.opkey_rollback(&id, &with_keys(&lct, &b, &[&k1])), None);
        }

        /// CBP's removal remnant: after `{K_r, K1}` → `{K1}`, a relayer's `{K_r}` supersedes nothing and
        /// the subject can still republish `{K1}`.
        #[test]
        fn a_removal_remnant_supersedes_nothing() {
            let (lct, b, id, [kr, k1, _]) = setup();
            let mut s = HubState::default();
            publish(&mut s, &with_keys(&lct, &b, &[&kr, &k1]));
            publish(&mut s, &with_keys(&lct, &b, &[&k1]));
            publish(&mut s, &with_keys(&lct, &b, &[&kr]));
            assert_eq!(s.opkey_rollback(&id, &with_keys(&lct, &b, &[&k1])), None);
        }

        /// DOCUMENTED GAP (not covered by C; `opkey:v2` should flip this): an overlapped rotation
        /// `{K0}` → `{K0, K1}` → `{K1}` drops K0 without introducing anything at the drop, so a replay of
        /// `{K0}` is NOT refused. To revoke, rotate in one publish.
        #[test]
        fn gap_overlapped_rotation_leaves_the_old_key_restorable() {
            let (lct, b, id, [k0, k1, _]) = setup();
            let mut s = HubState::default();
            publish(&mut s, &with_keys(&lct, &b, &[&k0]));
            publish(&mut s, &with_keys(&lct, &b, &[&k0, &k1]));
            publish(&mut s, &with_keys(&lct, &b, &[&k1]));
            assert_eq!(s.opkey_rollback(&id, &with_keys(&lct, &b, &[&k0])), None,
                "pinned gap: a removal-only drop is not a revocation in C");
        }

        /// A tampered vouch is not a valid key: it is never recorded as seen, and it supersedes nothing.
        #[test]
        fn an_invalid_vouch_is_ignored() {
            let (lct, b, id, [k0, k1, _]) = setup();
            let mut s = HubState::default();
            publish(&mut s, &with_keys(&lct, &b, &[&k0]));
            let mut forged = with_keys(&lct, &b, &[&k1]);
            forged.operational_keys[0].proof = with_keys(&lct, &b, &[&k0]).operational_keys[0].proof.clone();
            publish(&mut s, &forged);
            assert!(s.superseded_opkeys.get(&id).is_none_or(|x| x.is_empty()), "a forged K1 supersedes nothing");
            assert!(!s.seen_opkeys[&id].contains(&(P.to_string(), k1.to_hex())));
        }

        /// The sets are derived: replaying the same events into a fresh projection gives the same sets.
        #[test]
        fn replay_rebuilds_the_same_sets() {
            let (lct, b, id, [k0, k1, k2]) = setup();
            let docs = [with_keys(&lct, &b, &[&k0]), with_keys(&lct, &b, &[&k0, &k1]),
                        with_keys(&lct, &b, &[&k2])];
            let (mut a, mut c) = (HubState::default(), HubState::default());
            for d in &docs { publish(&mut a, d); }
            for d in &docs { publish(&mut c, d); }
            assert_eq!(a.seen_opkeys, c.seen_opkeys);
            assert_eq!(a.superseded_opkeys, c.superseded_opkeys);
            assert_eq!(a.superseded_opkeys[&id].len(), 2, "k2 supersedes both k0 and k1");
        }
    }
}
