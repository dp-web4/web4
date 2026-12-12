// Copyright (c) 2026 MetaLINXX Inc.
// SPDX-License-Identifier: AGPL-3.0-or-later
//
// This software is covered by US Patents 11,477,027 and 12,278,913,
// and pending application 19/178,619. See PATENTS.md for details.

//! Society Roles — the 10 base-mandatory roles per `society-roles.md`.
//!
//! Every Web4 society MUST fill these ten roles. A role:
//! - Has its own LCT (authority binds to role, not filling entity)
//! - Can be filled by a single entity, a sub-society, or a federation
//! - Carries its own T3/V3 trust metrics (performance of the role)
//! - Can be rotated without breaking accountability chains
//!
//! The role taxonomy is:
//! - **Base-mandatory** (10): Must exist in every society
//! - **Context-mandatory**: Required when certain conditions hold
//!   (e.g., Witness is mandatory when outward roles exist)
//! - **Optional**: Societies may define additional roles
//!
//! Reference: `web4-standard/core-spec/society-roles.md`

use crate::t3::T3;
use crate::v3::V3;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// The 10 base-mandatory roles that every Web4 society must fill.
/// Plus context-mandatory and optional roles.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SocietyRole {
    // ── Base-mandatory (10) ───────────────────────────────────────

    /// Final authority for charter amendment, identity recovery,
    /// and extraordinary inter-society decisions.
    Sovereign,

    /// Publishes machine-readable laws, signs interpretations,
    /// answers compliance queries, maps laws to R6/R7 action grammar.
    /// NOT a decision-maker — an oracle that the PolicyEntity consults.
    LawOracle,

    /// Takes R6/R7 action requests, evaluates against Law Oracle's laws,
    /// returns approve/deny/escalate with reasoning. The enforcement arm.
    PolicyEntity,

    /// Operates Treasury: mints ATP, allocates per law, accounts for
    /// ATP/ADP movements. Conservation invariant: sum(ATP) + sum(ADP) = const.
    Treasurer,

    /// Operational execution: citizen lifecycle after admission (suspend,
    /// reinstate, exit — admission itself belongs to Membership), R6/R7 dispatch
    /// routing, infrastructure liveness, day-to-day society operations.
    Administrator,

    /// Maintains ledger writes, cryptographic chain integrity, retention
    /// policy enforcement, historical queries. The society's memory.
    Archivist,

    /// Base standing. Every entity holds Citizen first; additional roles
    /// layer on top. Citizen is the standing a member holds; Membership is the
    /// role that grants it. Citizen is the genesis role — immutable once granted.
    Citizen,

    /// Periodic examination of the entity's own standing state, and repair of
    /// what has decayed within it (`society-roles.md` §2.8). Records every
    /// examination, including clean passes; each finding carries evidence, an
    /// owner and a clearing condition. MRH bounds what is relevant to examine;
    /// law and delegated scope bound what it may read or repair — the role
    /// confers attention, not authority (§2.9).
    Maintainer,

    /// The society's front door, inside half (`society-roles.md` §2.10):
    /// admission, the roster, removals, and members' questions. Decides
    /// admission requests (accept, refuse, escalate) and revokes membership
    /// under the society's law. Outside relationships belong to Relations.
    /// Filled at genesis by the Sovereign's entity unless the charter names
    /// another, so requests never reach an unfilled front door.
    Membership,

    /// The society's relationships with parties outside it
    /// (`society-roles.md` §2.11): decides requests from other societies and
    /// outside entities to establish a relationship (accept, refuse, revoke)
    /// within the scope the society's law allows, conducts those relationships,
    /// and proposes — does not unilaterally widen — what outsiders can reach.
    /// Does NOT commit the society (federation, joining another hub, resource
    /// obligations): those need the Sovereign or the act the law names.
    /// Filled at genesis by the Sovereign's entity unless the charter names
    /// another, so an outside request never reaches an unfilled seat.
    Relations,

    // ── Context-mandatory ─────────────────────────────────────────

    /// Independent attestation of other roles' actions. Mandatory when
    /// outward-facing roles exist (inter-society interactions).
    Witness,

    /// T3/V3 validation and trust auditing. Mandatory when the society
    /// issues trust attestations consumed by other societies.
    Auditor,

    // ── Optional / custom ─────────────────────────────────────────

    /// Society-defined role with custom authority scope.
    Custom(String),
}

impl SocietyRole {
    /// Returns true if this is one of the 10 base-mandatory roles.
    pub fn is_base_mandatory(&self) -> bool {
        matches!(
            self,
            SocietyRole::Sovereign
                | SocietyRole::LawOracle
                | SocietyRole::PolicyEntity
                | SocietyRole::Treasurer
                | SocietyRole::Administrator
                | SocietyRole::Archivist
                | SocietyRole::Citizen
                | SocietyRole::Maintainer
                | SocietyRole::Membership
                | SocietyRole::Relations
        )
    }

    /// All 10 base-mandatory roles, in spec order (`society-roles.md` §2.1–§2.8, §2.10, §2.11).
    pub fn base_mandatory() -> Vec<SocietyRole> {
        vec![
            SocietyRole::Sovereign,
            SocietyRole::LawOracle,
            SocietyRole::PolicyEntity,
            SocietyRole::Treasurer,
            SocietyRole::Administrator,
            SocietyRole::Archivist,
            SocietyRole::Citizen,
            SocietyRole::Maintainer,
            SocietyRole::Membership,
            SocietyRole::Relations,
        ]
    }

    /// Human-readable description of the role's responsibility.
    pub fn description(&self) -> &str {
        match self {
            SocietyRole::Sovereign => "Final authority for charter amendment and identity recovery",
            SocietyRole::LawOracle => "Publishes and interprets machine-readable laws",
            SocietyRole::PolicyEntity => "Evaluates action requests against law, returns signed decisions",
            SocietyRole::Treasurer => "Operates treasury, mints ATP, enforces conservation",
            SocietyRole::Administrator => "Citizen lifecycle after admission, dispatch routing, operations",
            SocietyRole::Archivist => "Ledger integrity, chain maintenance, historical queries",
            SocietyRole::Citizen => "Base standing — genesis role, immutable once granted",
            SocietyRole::Maintainer => "Periodic examination and repair of the entity's standing state",
            SocietyRole::Membership => "The society's front door: admission, the roster, removals, and members' questions (society-roles.md §2.10)",
            SocietyRole::Relations => "The society's outside relationships: requests from other societies and outside entities, and what outsiders can reach (society-roles.md §2.11)",
            SocietyRole::Witness => "Independent attestation of other roles' actions",
            SocietyRole::Auditor => "T3/V3 validation and trust auditing",
            SocietyRole::Custom(name) => Box::leak(format!("Custom role: {name}").into_boxed_str()),
        }
    }
}

/// A role assignment — binds a role to its own LCT and tracks the entity filling it.
///
/// Key principle: authority binds to `role_lct`, not `filling_entity_lct`.
/// When the filling entity rotates, accountability chains remain intact
/// because the role's LCT (and its signature history) doesn't change.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RoleAssignment {
    /// The role being assigned
    pub role: SocietyRole,

    /// The role's own LCT — authority binds here
    pub role_lct_id: Uuid,

    /// The entity currently filling this role
    pub filling_entity_lct_id: Uuid,

    /// When this assignment was made
    pub assigned_at: DateTime<Utc>,

    /// Who assigned (typically Sovereign or Administrator)
    pub assigned_by: Uuid,

    /// Trust metrics for this role's performance
    pub role_trust: T3,

    /// Value metrics for this role's contributions
    pub role_value: V3,

    /// Whether the role can be filled by multiple entities simultaneously
    /// (e.g., a committee of Witnesses)
    pub multi_holder: bool,

    /// Additional entities filling this role (for committee/federation patterns)
    pub additional_holders: Vec<Uuid>,

    /// M-of-N threshold for consequential actions. None = single-signer (M=1).
    /// When set, at least `threshold.0` of the current `threshold.1` holders
    /// must sign for a consequential action to be valid.
    pub threshold: Option<(u32, u32)>,

    /// Lifecycle events on this role assignment (filler-added, removed, elected, etc.)
    #[serde(default)]
    pub events: Vec<RoleEvent>,
}

/// Lifecycle event on a role assignment — tracks filler additions, removals,
/// elections, and ejections for audit trail.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RoleEvent {
    pub timestamp: DateTime<Utc>,
    pub kind: RoleEventKind,
    pub entity_lct_id: Uuid,
    pub initiated_by: Uuid,
}

/// Kind of role lifecycle event.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RoleEventKind {
    FillerAdded,
    FillerRemoved,
    FillerResigned,
    FillerEjected,
    FillerElected,
    ThresholdChanged,
    /// The PRIMARY filler changed (`rotate`). Added because rotation was the one
    /// mutator that recorded nothing: adding a *secondary* holder pushed a
    /// `FillerAdded`, while replacing the entity the role's authority actually
    /// binds to left no trace in `events` at all. The most consequential role
    /// event was the only unrecorded one.
    FillerRotated,
}

impl RoleAssignment {
    /// Create a new role assignment with a fresh role-LCT.
    pub fn new(
        role: SocietyRole,
        role_lct_id: Uuid,
        filling_entity_lct_id: Uuid,
        assigned_by: Uuid,
    ) -> Self {
        Self {
            role,
            role_lct_id,
            filling_entity_lct_id,
            assigned_at: Utc::now(),
            assigned_by,
            role_trust: T3::new(),
            role_value: V3::new(),
            multi_holder: false,
            additional_holders: Vec::new(),
            threshold: None,
            events: Vec::new(),
        }
    }

    /// Rotate the entity filling this role. The role-LCT stays the same.
    /// Rotating **preserves** `role_trust` / `role_value`. The role entity has
    /// its own trust, accumulated across every entity that has ever filled it;
    /// clearing it on rotation would destroy the one record that makes "how has
    /// this role been performed, and by whom" answerable at all.
    ///
    /// The occupant is not lost inside that accumulation, because T3 is a
    /// **tensor and not a scalar**. An observation of an occupant's conduct
    /// accrues to `Temperament`, attributed to a sub-dimension named for that
    /// occupant ([`RoleAssignment::occupant_dimension`]) — temperament *when
    /// filled by* this entity. A role that has had five occupants carries five
    /// such sub-dimensions side by side, none overwriting another. That is why
    /// the answer to "which of these two entities performed better as Treasurer"
    /// is a read, not a reconstruction.
    ///
    /// It composes fractally: the same shape holds at the personal MRH, the
    /// society MRH, and a federation of societies, because the mechanism is the
    /// open-ended sub-dimension tree (`web4:subDimensionOf`, "anyone can extend
    /// the dimension tree without modifying the core") and not a fixed pair of
    /// levels.
    ///
    /// Write through [`RoleAssignment::observe_occupant_trust`] rather than
    /// touching the root dimension directly — the root carries no occupant
    /// attribution, so an observation written there is unattributable the moment
    /// the role rotates.
    ///
    /// What rotation *does* record is the boundary: a `FillerRotated` event, so
    /// a reader can segment the accumulated tensor in time and tell which tenure
    /// an observation window belongs to.
    pub fn rotate(&mut self, new_entity_lct_id: Uuid, rotated_by: Uuid) {
        self.filling_entity_lct_id = new_entity_lct_id;
        self.assigned_at = Utc::now();
        self.assigned_by = rotated_by;
        self.events.push(RoleEvent {
            timestamp: Utc::now(),
            kind: RoleEventKind::FillerRotated,
            entity_lct_id: new_entity_lct_id,
            initiated_by: rotated_by,
        });
    }

    /// The canonical sub-dimension name for an entity's conduct while filling
    /// this role — "when filled by `entity_lct_id`".
    ///
    /// Canonical because **the key is the join**. Every implementer recording
    /// occupant-attributed trust must spell it identically or the folds
    /// fragment across members — the same failure mode the pinned role
    /// vocabulary and its cross-repo drift guard exist to prevent. Deriving it
    /// from one function means the spelling cannot drift without this function
    /// changing.
    pub fn occupant_dimension(entity_lct_id: Uuid) -> String {
        format!("filled_by:{entity_lct_id}")
    }

    /// Record a trust observation about the entity **currently** filling this
    /// role, attributed to that occupant.
    ///
    /// `parent` is normally [`crate::t3::TrustDimension::Temperament`] —
    /// behavioural consistency and reliability is what a role occupant is
    /// observed on. The role's tensor gains evidence without any previous
    /// occupant's record being touched, and without a later reader having to
    /// infer who earned what.
    pub fn observe_occupant_trust(
        &mut self,
        parent: crate::t3::TrustDimension,
        observed_score: f64,
    ) -> crate::error::Result<()> {
        let key = Self::occupant_dimension(self.filling_entity_lct_id);
        self.role_trust.observe_sub_dimension(&key, parent, observed_score)
    }

    /// Value-side mirror of [`RoleAssignment::observe_occupant_trust`].
    pub fn observe_occupant_value(
        &mut self,
        parent: crate::v3::ValueDimension,
        observed_score: f64,
    ) -> crate::error::Result<()> {
        let key = Self::occupant_dimension(self.filling_entity_lct_id);
        self.role_value.observe_sub_dimension(&key, parent, observed_score)
    }

    /// Add an additional holder (committee/federation pattern).
    pub fn add_holder(&mut self, entity_lct_id: Uuid) {
        self.add_holder_by(entity_lct_id, Uuid::nil());
    }

    /// Add an additional holder with initiator tracking.
    pub fn add_holder_by(&mut self, entity_lct_id: Uuid, initiated_by: Uuid) {
        if !self.additional_holders.contains(&entity_lct_id)
            && entity_lct_id != self.filling_entity_lct_id
        {
            self.additional_holders.push(entity_lct_id);
            self.multi_holder = true;
            self.events.push(RoleEvent {
                timestamp: Utc::now(),
                kind: RoleEventKind::FillerAdded,
                entity_lct_id,
                initiated_by,
            });
        }
    }

    /// Remove a holder. Cannot remove the primary filler — use `rotate()` for that.
    pub fn remove_holder(&mut self, entity_lct_id: Uuid, initiated_by: Uuid, kind: RoleEventKind) {
        if let Some(pos) = self.additional_holders.iter().position(|id| *id == entity_lct_id) {
            self.additional_holders.remove(pos);
            if self.additional_holders.is_empty() {
                self.multi_holder = false;
            }
            self.events.push(RoleEvent {
                timestamp: Utc::now(),
                kind,
                entity_lct_id,
                initiated_by,
            });
        }
    }

    /// Set M-of-N threshold for consequential actions.
    /// `m` must be >= 1 and <= total holder count.
    pub fn set_threshold(&mut self, m: u32, initiated_by: Uuid) {
        let n = self.holder_count() as u32;
        let m = m.min(n).max(1);
        self.threshold = Some((m, n));
        self.events.push(RoleEvent {
            timestamp: Utc::now(),
            kind: RoleEventKind::ThresholdChanged,
            entity_lct_id: Uuid::nil(),
            initiated_by,
        });
    }

    /// Total number of entities filling this role (primary + additional).
    pub fn holder_count(&self) -> usize {
        1 + self.additional_holders.len()
    }

    /// All holder IDs (primary first, then additional).
    pub fn all_holders(&self) -> Vec<Uuid> {
        let mut holders = vec![self.filling_entity_lct_id];
        holders.extend_from_slice(&self.additional_holders);
        holders
    }

    /// Check if an entity is authorized to act in this role.
    pub fn is_authorized(&self, entity_lct_id: Uuid) -> bool {
        self.filling_entity_lct_id == entity_lct_id
            || self.additional_holders.contains(&entity_lct_id)
    }

    /// Check whether a set of signers meets the M-of-N threshold.
    /// Returns true if no threshold is set (single-signer mode) and the
    /// signer is a holder, or if enough valid holders signed.
    pub fn meets_threshold(&self, signers: &[Uuid]) -> bool {
        match self.threshold {
            None => signers.iter().any(|s| self.is_authorized(*s)),
            Some((m, _)) => {
                let valid = signers.iter().filter(|s| self.is_authorized(**s)).count();
                valid >= m as usize
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::t3::TrustDimension;
    use crate::v3::ValueDimension;

    #[test]
    fn test_base_mandatory_roles() {
        let roles = SocietyRole::base_mandatory();
        assert_eq!(roles.len(), 10);
        for role in &roles {
            assert!(role.is_base_mandatory());
        }
        assert!(SocietyRole::Maintainer.is_base_mandatory());
        assert!(SocietyRole::Membership.is_base_mandatory());
        assert!(SocietyRole::Relations.is_base_mandatory());
        assert!(!SocietyRole::Witness.is_base_mandatory());
        assert!(!SocietyRole::Auditor.is_base_mandatory());
        assert!(!SocietyRole::Custom("foo".into()).is_base_mandatory());
    }

    /// Exact-set, exact-order, exact-wire check. This is the cross-language
    /// parity anchor: the Python SDK (`web4/role.py`) and the conformance
    /// vectors (`testing/conformance/society-roles.json`) assert the same ten
    /// wire values in the same order (`society-roles.md` §2.1–§2.8, §2.10, §2.11).
    #[test]
    fn test_base_mandatory_exact_wire_values() {
        let wire: Vec<String> = SocietyRole::base_mandatory()
            .iter()
            .map(|r| serde_json::to_value(r).unwrap().as_str().unwrap().to_string())
            .collect();
        assert_eq!(
            wire,
            vec![
                "sovereign",
                "law_oracle",
                "policy_entity",
                "treasurer",
                "administrator",
                "archivist",
                "citizen",
                "maintainer",
                "membership",
                "relations",
            ]
        );
        let back: SocietyRole = serde_json::from_str("\"maintainer\"").unwrap();
        assert_eq!(back, SocietyRole::Maintainer);
        let back: SocietyRole = serde_json::from_str("\"membership\"").unwrap();
        assert_eq!(back, SocietyRole::Membership);
        assert!(SocietyRole::Membership.description().contains("front door"));
        assert!(!SocietyRole::Membership.description().contains("outside"));
        let back: SocietyRole = serde_json::from_str("\"relations\"").unwrap();
        assert_eq!(back, SocietyRole::Relations);
        assert!(SocietyRole::Relations.description().contains("outside relationships"));
        assert!(SocietyRole::Citizen.description().starts_with("Base standing"));
    }

    /// Rust side of conformance vector role-001: the shared JSON is read at
    /// test time, so the Rust enum and the vector cannot drift apart silently.
    /// Read at runtime (not `include_str!`) because the vectors live outside
    /// this crate; a packaged copy of the crate skips rather than failing to build.
    #[test]
    fn test_base_mandatory_matches_conformance_vector() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../web4-standard/testing/conformance/society-roles.json");
        let Ok(text) = std::fs::read_to_string(&path) else {
            eprintln!("skipping: conformance vectors not present at {}", path.display());
            return;
        };
        let suite: serde_json::Value = serde_json::from_str(&text).unwrap();
        let role001 = suite["role_vectors"]
            .as_array()
            .unwrap()
            .iter()
            .find(|v| v["id"] == "role-001")
            .expect("role-001 vector");
        let expected: Vec<String> = role001["expected"]["roles"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap().to_string())
            .collect();
        let actual: Vec<String> = SocietyRole::base_mandatory()
            .iter()
            .map(|r| serde_json::to_value(r).unwrap().as_str().unwrap().to_string())
            .collect();
        assert_eq!(actual, expected);
        assert_eq!(actual.len() as u64, role001["expected"]["count"].as_u64().unwrap());
        for name in role001["expected"]["not_base_mandatory"].as_array().unwrap() {
            let r: SocietyRole = serde_json::from_value(name.clone()).unwrap();
            assert!(!r.is_base_mandatory(), "{name} must not be base-mandatory");
        }
    }

    #[test]
    fn test_role_assignment_rotation() {
        let sovereign_id = Uuid::new_v4();
        let role_lct = Uuid::new_v4();
        let entity_a = Uuid::new_v4();
        let entity_b = Uuid::new_v4();

        let mut assignment = RoleAssignment::new(
            SocietyRole::PolicyEntity,
            role_lct,
            entity_a,
            sovereign_id,
        );

        assert!(assignment.is_authorized(entity_a));
        assert!(!assignment.is_authorized(entity_b));

        // Rotate to entity_b — role-LCT stays the same
        assignment.rotate(entity_b, sovereign_id);
        assert!(!assignment.is_authorized(entity_a));
        assert!(assignment.is_authorized(entity_b));
        assert_eq!(assignment.role_lct_id, role_lct); // unchanged
    }

    #[test]
    fn each_occupants_conduct_accrues_to_its_own_sub_dimension_and_survives_rotation() {
        let sovereign_id = Uuid::new_v4();
        let entity_a = Uuid::new_v4();
        let entity_b = Uuid::new_v4();

        let mut assignment = RoleAssignment::new(
            SocietyRole::Treasurer,
            Uuid::new_v4(),
            entity_a,
            sovereign_id,
        );

        // entity_a's tenure: consistently good conduct.
        for _ in 0..5 {
            assignment.observe_occupant_trust(TrustDimension::Temperament, 0.95).unwrap();
        }
        let key_a = RoleAssignment::occupant_dimension(entity_a);
        assert!(assignment.role_trust.sub_dimensions()[&key_a].score > 0.5);

        assignment.rotate(entity_b, sovereign_id);

        // entity_b's tenure: poor conduct, recorded against entity_b.
        for _ in 0..5 {
            assignment.observe_occupant_trust(TrustDimension::Temperament, 0.1).unwrap();
        }
        let key_b = RoleAssignment::occupant_dimension(entity_b);

        let subs = assignment.role_trust.sub_dimensions();
        assert_eq!(subs.len(), 2, "the role must carry one sub-dimension per occupant");

        // The role remembers BOTH tenures, separately. This is the read that
        // makes discovery-by-merit possible: not "how is this role doing" but
        // "how did each entity do while filling it".
        assert!(
            subs[&key_a].score > subs[&key_b].score,
            "entity_a's record ({}) must survive entity_b's tenure ({})",
            subs[&key_a].score, subs[&key_b].score,
        );
        assert_eq!(subs[&key_a].observation_count, 5);
        assert_eq!(subs[&key_b].observation_count, 5);

        // And rotation did not wipe the accumulation.
        assert!(
            !assignment.role_trust.sub_dimensions().is_empty(),
            "rotation cleared the role's accumulated trust",
        );
    }

    #[test]
    fn the_occupant_key_is_derived_not_spelled() {
        // The key is the join across implementers; a drifting spelling
        // fragments every fold that reads it.
        let e = Uuid::new_v4();
        assert_eq!(RoleAssignment::occupant_dimension(e), format!("filled_by:{e}"));

        let mut a = RoleAssignment::new(SocietyRole::Witness, Uuid::new_v4(), e, Uuid::new_v4());
        a.observe_occupant_value(ValueDimension::Validity, 0.8).unwrap();
        assert!(
            a.role_value.sub_dimensions().contains_key(&RoleAssignment::occupant_dimension(e)),
            "observe_occupant_value must file under the canonical key",
        );
    }

    #[test]
    fn rotation_is_recorded_in_the_roles_own_event_history() {
        let sovereign_id = Uuid::new_v4();
        let entity_a = Uuid::new_v4();
        let entity_b = Uuid::new_v4();

        let mut assignment = RoleAssignment::new(
            SocietyRole::Witness,
            Uuid::new_v4(),
            entity_a,
            sovereign_id,
        );
        assert!(assignment.events.is_empty());

        assignment.rotate(entity_b, sovereign_id);

        // Adding a *secondary* holder was already recorded; replacing the
        // primary one — the entity the role's authority binds to — was not.
        assert_eq!(assignment.events.len(), 1, "rotation left no trace in events");
        let ev = &assignment.events[0];
        assert_eq!(ev.kind, RoleEventKind::FillerRotated);
        assert_eq!(ev.entity_lct_id, entity_b, "the event must name the incoming occupant");
        assert_eq!(ev.initiated_by, sovereign_id);
    }

    #[test]
    fn test_multi_holder_committee() {
        let sovereign_id = Uuid::new_v4();
        let role_lct = Uuid::new_v4();
        let witness_a = Uuid::new_v4();
        let witness_b = Uuid::new_v4();
        let witness_c = Uuid::new_v4();

        let mut assignment = RoleAssignment::new(
            SocietyRole::Witness,
            role_lct,
            witness_a,
            sovereign_id,
        );

        assignment.add_holder(witness_b);
        assignment.add_holder(witness_c);

        assert!(assignment.multi_holder);
        assert!(assignment.is_authorized(witness_a));
        assert!(assignment.is_authorized(witness_b));
        assert!(assignment.is_authorized(witness_c));
        assert_eq!(assignment.additional_holders.len(), 2);
    }

    #[test]
    fn test_threshold_2_of_3() {
        let sovereign_id = Uuid::new_v4();
        let role_lct = Uuid::new_v4();
        let member_a = Uuid::new_v4();
        let member_b = Uuid::new_v4();
        let member_c = Uuid::new_v4();
        let outsider = Uuid::new_v4();

        let mut council = RoleAssignment::new(
            SocietyRole::Sovereign,
            role_lct,
            member_a,
            sovereign_id,
        );
        council.add_holder_by(member_b, sovereign_id);
        council.add_holder_by(member_c, sovereign_id);
        council.set_threshold(2, sovereign_id);

        assert_eq!(council.holder_count(), 3);
        assert_eq!(council.threshold, Some((2, 3)));

        // Single signer insufficient
        assert!(!council.meets_threshold(&[member_a]));
        // Two valid signers sufficient
        assert!(council.meets_threshold(&[member_a, member_b]));
        assert!(council.meets_threshold(&[member_b, member_c]));
        // Three is fine too
        assert!(council.meets_threshold(&[member_a, member_b, member_c]));
        // One valid + one outsider insufficient
        assert!(!council.meets_threshold(&[member_a, outsider]));
    }

    #[test]
    fn test_single_sovereign_is_threshold_1_of_1() {
        let sovereign_id = Uuid::new_v4();
        let role_lct = Uuid::new_v4();
        let entity = Uuid::new_v4();
        let outsider = Uuid::new_v4();

        let assignment = RoleAssignment::new(
            SocietyRole::Sovereign,
            role_lct,
            entity,
            sovereign_id,
        );

        // No threshold set — single-signer mode
        assert!(assignment.meets_threshold(&[entity]));
        assert!(!assignment.meets_threshold(&[outsider]));
        assert!(!assignment.meets_threshold(&[]));
    }

    #[test]
    fn test_remove_holder() {
        let sovereign_id = Uuid::new_v4();
        let role_lct = Uuid::new_v4();
        let a = Uuid::new_v4();
        let b = Uuid::new_v4();
        let c = Uuid::new_v4();

        let mut assignment = RoleAssignment::new(
            SocietyRole::Witness,
            role_lct,
            a,
            sovereign_id,
        );
        assignment.add_holder_by(b, sovereign_id);
        assignment.add_holder_by(c, sovereign_id);
        assert_eq!(assignment.holder_count(), 3);

        assignment.remove_holder(b, sovereign_id, RoleEventKind::FillerEjected);
        assert_eq!(assignment.holder_count(), 2);
        assert!(!assignment.is_authorized(b));
        assert!(assignment.is_authorized(a));
        assert!(assignment.is_authorized(c));
    }

    #[test]
    fn test_lifecycle_events_tracked() {
        let sovereign_id = Uuid::new_v4();
        let role_lct = Uuid::new_v4();
        let a = Uuid::new_v4();
        let b = Uuid::new_v4();

        let mut assignment = RoleAssignment::new(
            SocietyRole::Administrator,
            role_lct,
            a,
            sovereign_id,
        );

        assignment.add_holder_by(b, sovereign_id);
        assignment.set_threshold(2, sovereign_id);
        assignment.remove_holder(b, sovereign_id, RoleEventKind::FillerResigned);

        assert_eq!(assignment.events.len(), 3);
        assert_eq!(assignment.events[0].kind, RoleEventKind::FillerAdded);
        assert_eq!(assignment.events[1].kind, RoleEventKind::ThresholdChanged);
        assert_eq!(assignment.events[2].kind, RoleEventKind::FillerResigned);
    }

    #[test]
    fn test_all_holders() {
        let sovereign_id = Uuid::new_v4();
        let a = Uuid::new_v4();
        let b = Uuid::new_v4();

        let mut assignment = RoleAssignment::new(
            SocietyRole::Witness,
            Uuid::new_v4(),
            a,
            sovereign_id,
        );
        assignment.add_holder(b);

        let holders = assignment.all_holders();
        assert_eq!(holders.len(), 2);
        assert_eq!(holders[0], a);
        assert_eq!(holders[1], b);
    }
}
