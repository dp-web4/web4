"""
Web4 Society Roles — the role taxonomy per society-roles.md.

Every Web4 society MUST fill 10 base-mandatory roles:
Sovereign, LawOracle, PolicyEntity, Treasurer, Administrator, Archivist, Citizen,
Maintainer, Membership, Outreach.

A role:
- Has its own LCT (authority binds to role, not filling entity)
- Can be filled by a single entity, a sub-society, or a federation
- Carries its own T3/V3 trust metrics (performance of the role)
- Can be rotated without breaking accountability chains

The role taxonomy has three tiers:
- **Base-mandatory** (10): Must exist in every society
- **Context-mandatory**: Required when certain conditions hold
  (e.g., Witness is mandatory when outward roles exist)
- **Optional**: Societies may define additional roles

Reference: web4-standard/core-spec/society-roles.md
Cross-language parity: web4-core/src/role.rs
"""

from __future__ import annotations

from dataclasses import dataclass, field
from enum import Enum
from typing import Any, Dict, List, Optional

from web4.trust import T3, V3

__all__ = [
    # Classes
    "SocietyRole",
    "RoleAssignment",
    # Functions
    "bootstrap_society_roles",
    "validate_minimum_viable",
    # Constants
    "BASE_MANDATORY_ROLES",
]


class SocietyRole(str, Enum):
    """Society roles per society-roles.md §2-§4.

    The 10 base-mandatory roles that every Web4 society must fill,
    plus context-mandatory and optional roles.

    Uses str mixin for JSON-friendly serialization (value is the string key).
    """

    # ── Base-mandatory (10) ─────────────────────────────────────

    SOVEREIGN = "sovereign"
    """Final authority for charter amendment, identity recovery,
    and extraordinary inter-society decisions."""

    LAW_ORACLE = "law_oracle"
    """Publishes machine-readable laws, signs interpretations,
    answers compliance queries, maps laws to R6/R7 action grammar.
    NOT a decision-maker — an oracle that the PolicyEntity consults."""

    POLICY_ENTITY = "policy_entity"
    """Takes R6/R7 action requests, evaluates against Law Oracle's laws,
    returns approve/deny/escalate with reasoning. The enforcement arm."""

    TREASURER = "treasurer"
    """Operates Treasury: mints ATP, allocates per law, accounts for
    ATP/ADP movements. Conservation invariant: sum(ATP) + sum(ADP) = const."""

    ADMINISTRATOR = "administrator"
    """Operational execution: citizen lifecycle after admission (suspend,
    reinstate, exit — admission itself belongs to Membership), R6/R7 dispatch
    routing, infrastructure liveness, day-to-day society operations."""

    ARCHIVIST = "archivist"
    """Maintains ledger writes, cryptographic chain integrity, retention
    policy enforcement, historical queries. The society's memory."""

    CITIZEN = "citizen"
    """Base standing. Every entity holds Citizen first; additional roles
    layer on top. Citizen is the standing a member holds; Membership is the
    role that grants it. Citizen is the genesis role — immutable once granted."""

    MAINTAINER = "maintainer"
    """Periodic examination of the entity's own standing state, and repair of
    what has decayed within it (society-roles.md §2.8). Records every
    examination, including clean passes; each finding carries evidence, an
    owner and a clearing condition. MRH bounds what is relevant to examine;
    law and delegated scope bound what it may read or repair — the role
    confers attention, not authority (§2.9)."""

    MEMBERSHIP = "membership"
    """The society's front door, inside half (society-roles.md §2.10):
    admission, the roster, removals, and members' questions. Decides
    admission requests (accept, refuse, escalate) and revokes membership
    under the society's law. Outside relationships belong to Outreach.
    Filled at genesis by the Sovereign's entity unless the charter names
    another, so requests never reach an unfilled front door."""

    OUTREACH = "outreach"
    """The society's relationships with parties outside it
    (society-roles.md §2.11): decides requests from other societies and
    outside entities to establish a relationship (accept, refuse, revoke)
    within the scope the society's law allows, conducts those relationships,
    and proposes — does not unilaterally widen — what outsiders can reach.
    Does NOT commit the society (federation, joining another hub, resource
    obligations): those need the Sovereign or the act the law names.
    Filled at genesis by the Sovereign's entity unless the charter names
    another, so an outside request never reaches an unfilled seat."""

    # ── Context-mandatory ───────────────────────────────────────

    WITNESS = "witness"
    """Independent attestation of other roles' actions. Mandatory when
    outward-facing roles exist (inter-society interactions)."""

    AUDITOR = "auditor"
    """T3/V3 validation and trust auditing. Mandatory when the society
    issues trust attestations consumed by other societies."""

    @property
    def is_base_mandatory(self) -> bool:
        """Returns True if this is one of the 10 base-mandatory roles."""
        return self in _BASE_MANDATORY_SET

    @property
    def description(self) -> str:
        """Human-readable description of the role's responsibility."""
        return _ROLE_DESCRIPTIONS[self]


# Frozen set for O(1) lookup
_BASE_MANDATORY_SET = frozenset(
    {
        SocietyRole.SOVEREIGN,
        SocietyRole.LAW_ORACLE,
        SocietyRole.POLICY_ENTITY,
        SocietyRole.TREASURER,
        SocietyRole.ADMINISTRATOR,
        SocietyRole.ARCHIVIST,
        SocietyRole.CITIZEN,
        SocietyRole.MAINTAINER,
        SocietyRole.MEMBERSHIP,
        SocietyRole.OUTREACH,
    }
)

#: Ordered list of the 10 base-mandatory roles (society-roles.md §2.1–§2.8, §2.10, §2.11).
#: Order and wire values match ``web4-core/src/role.rs::SocietyRole::base_mandatory()``.
BASE_MANDATORY_ROLES: List[SocietyRole] = [
    SocietyRole.SOVEREIGN,
    SocietyRole.LAW_ORACLE,
    SocietyRole.POLICY_ENTITY,
    SocietyRole.TREASURER,
    SocietyRole.ADMINISTRATOR,
    SocietyRole.ARCHIVIST,
    SocietyRole.CITIZEN,
    SocietyRole.MAINTAINER,
    SocietyRole.MEMBERSHIP,
    SocietyRole.OUTREACH,
]

_ROLE_DESCRIPTIONS: Dict[SocietyRole, str] = {
    SocietyRole.SOVEREIGN: "Final authority for charter amendment and identity recovery",
    SocietyRole.LAW_ORACLE: "Publishes and interprets machine-readable laws",
    SocietyRole.POLICY_ENTITY: "Evaluates action requests against law, returns signed decisions",
    SocietyRole.TREASURER: "Operates treasury, mints ATP, enforces conservation",
    SocietyRole.ADMINISTRATOR: "Citizen lifecycle after admission, dispatch routing, operations",
    SocietyRole.ARCHIVIST: "Ledger integrity, chain maintenance, historical queries",
    SocietyRole.CITIZEN: "Base standing — genesis role, immutable once granted",
    SocietyRole.MAINTAINER: "Periodic examination and repair of the entity's standing state",
    SocietyRole.MEMBERSHIP: (
        "The society's front door: admission, the roster, removals, "
        "and members' questions (society-roles.md §2.10)"
    ),
    SocietyRole.OUTREACH: (
        "The society's outside relationships: requests from other societies "
        "and outside entities, and what outsiders can reach (society-roles.md §2.11)"
    ),
    SocietyRole.WITNESS: "Independent attestation of other roles' actions",
    SocietyRole.AUDITOR: "T3/V3 validation and trust auditing",
}


@dataclass
class RoleAssignment:
    """A role assignment — binds a role to its own LCT and tracks the filling entity.

    Key principle from society-roles.md §5: authority binds to ``role_lct_id``,
    not ``filling_entity_lct_id``. When the filling entity rotates, accountability
    chains remain intact because the role's LCT (and its signature history)
    doesn't change.

    Cross-language parity with ``web4-core/src/role.rs::RoleAssignment``.
    """

    role: SocietyRole
    """The role being assigned."""

    role_lct_id: str
    """The role's own LCT — authority binds here."""

    filling_entity_lct_id: str
    """The entity currently filling this role."""

    assigned_by: str
    """Who assigned this role (typically Sovereign or Administrator LCT ID)."""

    assigned_at: str = ""
    """ISO timestamp of when this assignment was made."""

    role_trust: T3 = field(default_factory=T3)
    """Trust metrics for this role's performance."""

    role_value: V3 = field(default_factory=V3)
    """Value metrics for this role's contributions."""

    multi_holder: bool = False
    """Whether the role is filled by multiple entities simultaneously
    (e.g., a committee of Witnesses)."""

    additional_holders: List[str] = field(default_factory=list)
    """Additional entities filling this role (for committee/federation patterns)."""

    def rotate(self, new_entity_lct_id: str, rotated_by: str, timestamp: str = "") -> None:
        """Rotate the entity filling this role. The role-LCT stays the same.

        This is the core principle: authority binds to the role, not the person.
        When a Treasurer is replaced, the Treasury's signature chain continues
        uninterrupted under the same role-LCT.

        Args:
            new_entity_lct_id: LCT ID of the entity now filling the role.
            rotated_by: LCT ID of the entity authorizing the rotation
                        (typically Sovereign or Administrator).
            timestamp: ISO timestamp of the rotation.
        """
        self.filling_entity_lct_id = new_entity_lct_id
        self.assigned_by = rotated_by
        if timestamp:
            self.assigned_at = timestamp

    def add_holder(self, entity_lct_id: str) -> bool:
        """Add an additional holder (committee/federation pattern).

        For roles like Witness where multiple entities may need to act
        in the same role simultaneously.

        Returns False if the entity is already a holder or is the primary filler.
        """
        if entity_lct_id == self.filling_entity_lct_id:
            return False
        if entity_lct_id in self.additional_holders:
            return False
        self.additional_holders.append(entity_lct_id)
        self.multi_holder = True
        return True

    def remove_holder(self, entity_lct_id: str) -> bool:
        """Remove an additional holder.

        Returns False if the entity is not an additional holder.
        Cannot remove the primary filling entity — use rotate() for that.
        """
        if entity_lct_id not in self.additional_holders:
            return False
        self.additional_holders.remove(entity_lct_id)
        if not self.additional_holders:
            self.multi_holder = False
        return True

    def is_authorized(self, entity_lct_id: str) -> bool:
        """Check if an entity is authorized to act in this role.

        Returns True if the entity is the primary filler or an additional holder.
        """
        return entity_lct_id == self.filling_entity_lct_id or entity_lct_id in self.additional_holders

    @property
    def all_holders(self) -> List[str]:
        """All entities authorized for this role (primary + additional)."""
        return [self.filling_entity_lct_id] + list(self.additional_holders)

    def to_dict(self) -> Dict[str, Any]:
        """Serialize to dictionary."""
        return {
            "role": self.role.value,
            "role_lct_id": self.role_lct_id,
            "filling_entity_lct_id": self.filling_entity_lct_id,
            "assigned_by": self.assigned_by,
            "assigned_at": self.assigned_at,
            "role_trust": {
                "talent": self.role_trust.talent,
                "training": self.role_trust.training,
                "temperament": self.role_trust.temperament,
            },
            "role_value": {
                "valuation": self.role_value.valuation,
                "veracity": self.role_value.veracity,
                "validity": self.role_value.validity,
            },
            "multi_holder": self.multi_holder,
            "additional_holders": list(self.additional_holders),
        }

    @classmethod
    def from_dict(cls, data: Dict[str, Any]) -> RoleAssignment:
        """Deserialize from dictionary."""
        rt = data.get("role_trust", {})
        rv = data.get("role_value", {})
        return cls(
            role=SocietyRole(data["role"]),
            role_lct_id=data["role_lct_id"],
            filling_entity_lct_id=data["filling_entity_lct_id"],
            assigned_by=data["assigned_by"],
            assigned_at=data.get("assigned_at", ""),
            role_trust=T3(
                talent=rt.get("talent", 0.5),
                training=rt.get("training", 0.5),
                temperament=rt.get("temperament", 0.5),
            ),
            role_value=V3(
                valuation=rv.get("valuation", 0.5),
                veracity=rv.get("veracity", 0.5),
                validity=rv.get("validity", 0.5),
            ),
            multi_holder=data.get("multi_holder", False),
            additional_holders=list(data.get("additional_holders", [])),
        )


# ── Bootstrap (solo-founder genesis) ─────────────────────────


def bootstrap_society_roles(
    founder_lct_id: str,
    timestamp: str = "",
    role_lct_factory: Optional[Any] = None,
) -> List[RoleAssignment]:
    """Create role assignments for solo-founder genesis.

    Per inter-society-protocol.md §2.1: a single entity MAY found a society.
    "Solo founder wears many hats." The founder fills all 10 base-mandatory
    roles. Each role gets its own LCT ID (supplied by ``role_lct_factory``
    or generated as deterministic strings).

    This resolves the cross-language gap where the Python SDK's
    ``create_society()`` required ``len(founders) >= 2`` while the spec
    and Rust SDK support solo-founder genesis.

    Args:
        founder_lct_id: LCT ID of the founding entity.
        timestamp: ISO timestamp of the bootstrap.
        role_lct_factory: Optional callable that returns a new LCT ID string.
            If None, generates deterministic IDs as ``{founder_lct_id}:role:{role_value}``.

    Returns:
        List of 10 RoleAssignment objects, one per base-mandatory role,
        all with the founder as both assigner and filler.
    """
    assignments: List[RoleAssignment] = []

    for role in BASE_MANDATORY_ROLES:
        if role_lct_factory is not None:
            role_lct_id = str(role_lct_factory())
        else:
            role_lct_id = f"{founder_lct_id}:role:{role.value}"

        assignments.append(
            RoleAssignment(
                role=role,
                role_lct_id=role_lct_id,
                filling_entity_lct_id=founder_lct_id,
                assigned_by=founder_lct_id,
                assigned_at=timestamp,
            )
        )

    return assignments


# ── Validation ────────────────────────────────────────────────


def validate_minimum_viable(
    roles: List[RoleAssignment],
    *,
    is_operational: bool = False,
) -> List[str]:
    """Validate minimum viable society requirements.

    Per ``inter-society-protocol.md`` §6.2, a society is semantically viable
    when it has internal differentiation, witnessing capacity, and externally-
    grounded ATP reification. This function checks the role-structural
    requirements (items 1 and 2 from §6.2); ATP reification (item 3) is
    outside the role module's scope.

    Cross-language parity with ``web4-core/src/society.rs::validate_minimum_viable()``.

    The Rust implementation gates differentiation and witnessing checks on
    ``MetabolicState::Operational``.  Since the Python SDK's MetabolicState
    model is pending reconciliation (audit P4), we accept a simple boolean
    ``is_operational`` flag instead of importing MetabolicState directly.

    Args:
        roles: The society's current role assignments.
        is_operational: Whether the society has reached operational state.
            When False (genesis/bootstrap), only base-mandatory completeness
            is checked.  When True, differentiation and witnessing capacity
            are also required.

    Returns:
        List of error strings.  Empty list means the society passes all
        checked viability requirements.
    """
    errors: List[str] = []

    # 1. All 10 base-mandatory roles must be filled
    assigned_roles = {ra.role for ra in roles}
    for role in BASE_MANDATORY_ROLES:
        if role not in assigned_roles:
            errors.append(f"Base-mandatory role {role.value!r} not assigned")

    if is_operational:
        # 2. Internal differentiation — at least 2 distinct role-filling entities
        unique_fillers = {ra.filling_entity_lct_id for ra in roles}
        if len(unique_fillers) < 2:
            errors.append("Minimum viable society requires at least 2 distinct role-filling entities")

        # 3. Witnessing capacity — Witness or Auditor role must be assigned
        has_witness = SocietyRole.WITNESS in assigned_roles
        has_auditor = SocietyRole.AUDITOR in assigned_roles
        if not has_witness and not has_auditor:
            errors.append("Minimum viable society requires witnessing capacity (Witness or Auditor role)")

    return errors
