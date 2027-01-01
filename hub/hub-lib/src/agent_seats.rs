// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Metalinxx Inc.

//! An AI agent in a role (`hub/docs/PRD_CHAPTER_ROLES_INTAKE_MEMBERSHIP.md` §6, Q4, Q5, Q8).
//!
//! **A seat, not a holding.** An agent's place in a role is its own record, an [`AgentSeat`],
//! rather than a [`crate::chapter_roles::Holder::Agent`] inside the role's holding. Two reasons:
//! committee roles have no holding yet (slice S4), and an agent never counts toward who holds a
//! role anyway (the standing-lead rule counts humans with no scheduled exit). So every seat reads
//! the same way, whichever role it is in, and nothing here can change who leads.
//!
//! **The limits are the seat's shape, not a check somewhere else:**
//!
//! - it always has a term ([`Term`], at most [`MAX_TERM_DAYS`]), and a human backup, who holds the
//!   role or may hold it, and answers for what the agent does there;
//! - it is granted in one act by whoever may assign the role (Q4: an AI doesn't consent for itself):
//!   a chapter lead for any role, a committee's lead for that committee's roles, and an agent in a
//!   Chapter-lead seat for ordinary roles only, with a human backup (Q5);
//! - a Chapter-lead seat is a person naming a lead: their own act, and with another human lead
//!   seated it waits for that lead to confirm it (Q1);
//! - it ends by itself at its term, or earlier by its backup, by whoever granted it, or by any human
//!   chapter lead alone (Q8). An agent can end only its own seat, never anyone else's, and no act
//!   changes a seat's backup: the condition it was granted on can't be undone from inside it.
//!
//! The rules have no clock, like the role rules: the daemon checks terms and deadlines at use, and
//! its sweep records the end of a term.

use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::chapter::{Chapter, Refusal};
use crate::chapter_roles::{ChapterRole, Holder, Term};
use crate::commitments::{AckVia, PartyKind, PartyRef};
use crate::events::HubEvent;

/// The longest term an agent's seat can have (§6).
pub const MAX_TERM_DAYS: i64 = 90;
/// The term a seat gets when the granter names none (§6).
pub const DEFAULT_TERM_DAYS: i64 = 30;
/// How long a Chapter-lead seat waits for a second lead (the same as any waiting act).
pub const PENDING_DAYS: i64 = crate::chapter::ACT_PROPOSAL_TTL_DAYS;
pub const MAX_LABEL_CHARS: usize = 80;
pub const MAX_AGENT_ID_CHARS: usize = 200;
/// How many of a seat's latest acts its record keeps in the projection (the ledger keeps all).
pub const KEPT_ACTS: usize = 50;

/// Which agent: a name people read, and an identifier the agent is known by elsewhere (its LCT,
/// or the hub's own `hub-agent:` id when it has none). Never a secret: the key the agent signs in
/// with is minted from the seat and never recorded.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentRef {
    pub agent_id: String,
    pub label: String,
}

/// The role a seat is in.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SeatRole {
    ChapterLead,
    Intake,
    CommitteeMember { committee_id: String },
    CommitteeLead { committee_id: String },
}

impl SeatRole {
    /// Every role but Chapter lead is ordinary (§3, Q1): one chapter lead alone may assign it, and
    /// so may an agent in a Chapter-lead seat (Q5).
    pub fn is_ordinary(&self) -> bool {
        !matches!(self, SeatRole::ChapterLead)
    }

    pub fn committee(&self) -> Option<&str> {
        match self {
            SeatRole::CommitteeMember { committee_id } | SeatRole::CommitteeLead { committee_id } => Some(committee_id),
            _ => None,
        }
    }

    pub fn as_chapter_role(&self) -> Option<ChapterRole> {
        match self {
            SeatRole::ChapterLead => Some(ChapterRole::ChapterLead),
            SeatRole::Intake => Some(ChapterRole::Intake),
            _ => None,
        }
    }
}

/// How a seat ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SeatEnd {
    /// A person ended it early: its backup, its granter, or a human chapter lead.
    Ended,
    /// The agent gave it back.
    HandedBack,
    /// Its term ran out (the sweep).
    TermEnded,
    /// It waited for a second lead, and nobody confirmed it in time (the sweep).
    Lapsed,
}

#[derive(Clone, Debug, Serialize)]
pub struct SeatEnded {
    pub how: SeatEnd,
    pub by: Option<String>,
    pub at: DateTime<Utc>,
    pub index: u64,
}

/// One act an agent did in its seat: what, and where the record has it.
#[derive(Clone, Debug, Serialize)]
pub struct SeatAct {
    pub operation: String,
    pub record_index: Option<u64>,
    pub proposal_id: Option<String>,
    pub at: DateTime<Utc>,
    pub index: u64,
}

/// An agent's place in a role.
#[derive(Clone, Debug, Serialize)]
pub struct AgentSeat {
    pub seat_id: String,
    pub role: SeatRole,
    pub agent: AgentRef,
    pub term: Term,
    /// The person who answers for the agent in this role. Fixed when the seat is granted.
    pub backup: PartyRef,
    /// Who granted it. With `by_seat`, the backup of the agent that granted it.
    pub by: String,
    pub via: AckVia,
    /// The agent seat that granted it, when an agent did.
    pub by_seat: Option<String>,
    /// Waiting for a second human lead (a Chapter-lead seat only).
    pub pending: bool,
    pub confirmed_by: Option<String>,
    pub at: DateTime<Utc>,
    pub index: u64,
    pub ended: Option<SeatEnded>,
    /// Its latest acts, oldest first, at most [`KEPT_ACTS`].
    pub acts: Vec<SeatAct>,
}

impl AgentSeat {
    /// Granted, confirmed if it had to be, not ended, and inside its term at `now`.
    pub fn is_live(&self, now: DateTime<Utc>) -> bool {
        self.is_open() && !self.pending && now < self.term.ends_at
    }

    /// Not ended on the record (its term may still have run out: see [`AgentSeat::is_live`]).
    pub fn is_open(&self) -> bool {
        self.ended.is_none()
    }

    /// When a waiting seat stops waiting.
    pub fn pending_until(&self) -> DateTime<Utc> {
        self.at + chrono::Duration::days(PENDING_DAYS)
    }
}

/// Whether `id` leads the chapter, as recorded (no clock: a lead under notice still counts here,
/// and the daemon reads the clock before it acts).
pub fn leads_chapter(chapter: &Chapter, id: &str) -> bool {
    match chapter.roles.get(&ChapterRole::ChapterLead) {
        Some(h) => h.holders.holds(id),
        None => chapter.inbox().is_some_and(|k| k.is_lead(id)),
    }
}

/// The human chapter leads, as recorded.
pub fn chapter_lead_ids(chapter: &Chapter) -> Vec<String> {
    match chapter.roles.get(&ChapterRole::ChapterLead) {
        Some(h) => h.holders.all().into_iter().filter_map(Holder::party).map(|p| p.party_id.clone()).collect(),
        None => chapter.inbox().map(|k| k.leads.iter().map(|p| p.party_id.clone()).collect()).unwrap_or_default(),
    }
}

/// Whether a Chapter-lead seat granted by `by` has to wait for another human lead (Q1).
pub fn needs_second_lead(chapter: &Chapter, by: &str) -> bool {
    chapter_lead_ids(chapter).iter().any(|l| l != by)
}

/// Whether `id` may assign `role` as a person (not as an agent): a chapter lead assigns any role,
/// a committee's lead assigns that committee's roles.
pub fn may_assign(chapter: &Chapter, role: &SeatRole, id: &str) -> bool {
    if leads_chapter(chapter, id) {
        return true;
    }
    match role.committee() {
        Some(k) => chapter.committees.get(k).is_some_and(|k| !k.retired && k.is_lead(id)),
        None => false,
    }
}

/// Whether `id` holds `role` or could: the people a seat's backup may be. They answer for the
/// agent there, so each already has every power the role has.
pub fn may_back(chapter: &Chapter, role: &SeatRole, id: &str) -> bool {
    let lead = leads_chapter(chapter, id);
    match role {
        SeatRole::ChapterLead => lead,
        SeatRole::Intake => lead || chapter.roles.get(&ChapterRole::Intake).is_some_and(|h| h.holders.holds(id)),
        SeatRole::CommitteeMember { committee_id } =>
            lead || chapter.committees.get(committee_id).is_some_and(|k| !k.retired && k.includes(id)),
        SeatRole::CommitteeLead { committee_id } =>
            lead || chapter.committees.get(committee_id).is_some_and(|k| !k.retired && k.is_lead(id)),
    }
}

fn seat<'a>(chapter: &'a Chapter, seat_id: &str) -> Result<&'a AgentSeat, Refusal> {
    chapter.agent_seats.get(seat_id).ok_or_else(|| Refusal::Unknown("there's no such agent seat".into()))
}

fn open_seat<'a>(chapter: &'a Chapter, seat_id: &str) -> Result<&'a AgentSeat, Refusal> {
    let s = seat(chapter, seat_id)?;
    if !s.is_open() {
        return Err(Refusal::Conflict("that agent's seat has already ended".into()));
    }
    Ok(s)
}

/// The checks a seat event must pass against the chapter it would extend. Any other event passes.
pub fn check(chapter: &Chapter, event: &HubEvent) -> Result<(), Refusal> {
    match event {
        HubEvent::AgentSeated { seat_id, role, agent, backup, by, via, by_seat, pending, .. } => {
            if seat_id.is_empty() || chapter.agent_seats.contains_key(seat_id) {
                return Err(Refusal::Conflict("that agent seat already exists".into()));
            }
            let label = agent.label.trim();
            if label.is_empty() || label.chars().count() > MAX_LABEL_CHARS {
                return Err(Refusal::Invalid(format!("give the agent a name of up to {MAX_LABEL_CHARS} characters")));
            }
            let id = agent.agent_id.trim();
            if id.is_empty() || id.chars().count() > MAX_AGENT_ID_CHARS || id.chars().any(char::is_control) {
                return Err(Refusal::Invalid(format!("the agent's identifier is up to {MAX_AGENT_ID_CHARS} characters")));
            }
            if let Some(k) = role.committee() {
                match chapter.committees.get(k) {
                    Some(k) if !k.retired => {}
                    Some(k) => return Err(Refusal::Invalid(format!("the {} committee is retired", k.name))),
                    None => return Err(Refusal::Unknown("there's no such committee".into())),
                }
            }
            if let Some(ChapterRole::Intake) = role.as_chapter_role() {
                if !chapter.roles.contains_key(&ChapterRole::Intake) {
                    return Err(Refusal::Unknown("the chapter's roles aren't set up yet".into()));
                }
            }
            // The backup is a person, never an agent: a seat's backup is a PartyRef by its type.
            if backup.party_id.is_empty() || !may_back(chapter, role, &backup.party_id) {
                return Err(Refusal::Invalid("the backup has to be a person who holds that role, or could".into()));
            }
            if chapter.agent_seats.values().any(|s| s.is_open() && s.role == *role && s.agent.agent_id == agent.agent_id) {
                return Err(Refusal::Conflict("that agent already has a seat in that role".into()));
            }
            match by_seat {
                // An agent assigning (Q5): from a live Chapter-lead seat, an ordinary role, acting as
                // its own backup, who has to be the new seat's backup too (it can't name a person
                // who never agreed to answer for it).
                Some(granter) => {
                    let g = open_seat(chapter, granter)?;
                    if g.pending || g.role != SeatRole::ChapterLead {
                        return Err(Refusal::Invalid("only an agent in a chapter lead's seat can give an agent a role".into()));
                    }
                    if !role.is_ordinary() {
                        return Err(Refusal::Invalid("an agent can't name a chapter lead".into()));
                    }
                    if *by != g.backup.party_id || backup.party_id != g.backup.party_id || *via != AckVia::AgentLink {
                        return Err(Refusal::Invalid("an agent gives a role with its own backup as the new seat's backup".into()));
                    }
                    if *pending {
                        return Err(Refusal::Invalid("an ordinary role doesn't wait for a second lead".into()));
                    }
                }
                None => {
                    if !may_assign(chapter, role, by) {
                        return Err(Refusal::Invalid(
                            "only a chapter lead, or a lead of the committee for its own roles, can give an agent a role".into()));
                    }
                    if *role == SeatRole::ChapterLead {
                        // Naming a lead is the person's own act, and waits for another human lead.
                        if !via.is_persons_own() {
                            return Err(Refusal::Invalid("naming a chapter lead is something a person does themselves".into()));
                        }
                        if *pending != needs_second_lead(chapter, by) {
                            return Err(Refusal::Invalid("with another chapter lead seated, a second lead confirms a new one".into()));
                        }
                    } else if *pending {
                        return Err(Refusal::Invalid("an ordinary role doesn't wait for a second lead".into()));
                    }
                }
            }
            Ok(())
        }
        HubEvent::AgentSeatConfirmed { seat_id, confirmed_by, confirmed_via } => {
            let s = open_seat(chapter, seat_id)?;
            if !s.pending {
                return Err(Refusal::Conflict("that seat isn't waiting for anyone to confirm it".into()));
            }
            if *confirmed_by == s.by || !leads_chapter(chapter, confirmed_by) {
                return Err(Refusal::Invalid("a chapter lead other than the one who asked has to confirm it".into()));
            }
            if !confirmed_via.is_persons_own() {
                return Err(Refusal::Invalid("a person has to confirm it themselves".into()));
            }
            Ok(())
        }
        HubEvent::AgentSeatEnded { seat_id, how, by, via, by_seat } => {
            let s = open_seat(chapter, seat_id)?;
            match (how, by, by_seat) {
                (SeatEnd::TermEnded | SeatEnd::Lapsed, None, None) => Ok(()),
                (SeatEnd::HandedBack, Some(b), Some(me)) if me == seat_id && *b == s.backup.party_id => Ok(()),
                (SeatEnd::Ended, Some(b), None) => {
                    let lead = leads_chapter(chapter, b);
                    if *b != s.backup.party_id && *b != s.by && !lead {
                        return Err(Refusal::Invalid(
                            "its backup, whoever gave it the role, or a chapter lead can end an agent's seat".into()));
                    }
                    // Ending a co-lead's seat is the person's own act (Q8, §3a).
                    if s.role == SeatRole::ChapterLead && !via.is_some_and(AckVia::is_persons_own) {
                        return Err(Refusal::Invalid("ending a chapter lead's seat is something a person does themselves".into()));
                    }
                    Ok(())
                }
                _ => Err(Refusal::Invalid("an agent can end only its own seat".into())),
            }
        }
        HubEvent::AgentSeatActed { seat_id, operation, .. } => {
            seat(chapter, seat_id)?;
            if operation.is_empty() {
                return Err(Refusal::Invalid("an agent's act names what it did".into()));
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

/// Fold one seat event that [`check`] has passed.
pub fn fold(chapter: &mut Chapter, event: &HubEvent, ts: DateTime<Utc>, index: u64) {
    match event {
        HubEvent::AgentSeated { seat_id, role, agent, term, backup, by, via, by_seat, pending, .. } => {
            chapter.agent_seats.insert(seat_id.clone(), AgentSeat {
                seat_id: seat_id.clone(), role: role.clone(), agent: agent.clone(), term: term.clone(),
                backup: backup.clone(), by: by.clone(), via: *via, by_seat: by_seat.clone(), pending: *pending,
                confirmed_by: None, at: ts, index, ended: None, acts: Vec::new(),
            });
        }
        HubEvent::AgentSeatConfirmed { seat_id, confirmed_by, .. } => {
            if let Some(s) = chapter.agent_seats.get_mut(seat_id) {
                s.pending = false;
                s.confirmed_by = Some(confirmed_by.clone());
            }
        }
        HubEvent::AgentSeatEnded { seat_id, how, by, .. } => {
            if let Some(s) = chapter.agent_seats.get_mut(seat_id) {
                s.ended = Some(SeatEnded { how: *how, by: by.clone(), at: ts, index });
            }
        }
        HubEvent::AgentSeatActed { seat_id, operation, record_index, proposal_id } => {
            if let Some(s) = chapter.agent_seats.get_mut(seat_id) {
                s.acts.push(SeatAct { operation: operation.clone(), record_index: *record_index,
                    proposal_id: proposal_id.clone(), at: ts, index });
                if s.acts.len() > KEPT_ACTS {
                    s.acts.remove(0);
                }
            }
        }
        _ => {}
    }
}

/// A contact became a member: their seats' backups, grants and confirmations follow them.
pub fn rebind(chapter: &mut Chapter, party_id: &str, member: &str) {
    for s in chapter.agent_seats.values_mut() {
        if s.backup.party_id == party_id {
            s.backup = PartyRef { party_id: member.to_string(), kind: PartyKind::Member };
        }
        for id in std::iter::once(&mut s.by).chain(s.confirmed_by.as_mut()) {
            if id == party_id {
                *id = member.to_string();
            }
        }
    }
}

/// The open seats, by role, for a reader.
pub fn open_by_role(chapter: &Chapter) -> BTreeMap<&SeatRole, Vec<&AgentSeat>> {
    let mut out: BTreeMap<&SeatRole, Vec<&AgentSeat>> = BTreeMap::new();
    for s in chapter.agent_seats.values().filter(|s| s.is_open()) {
        out.entry(&s.role).or_default().push(s);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chapter::{check as chapter_check, fold as chapter_fold};
    use crate::chapter_roles::{HoldBasis, Holders, RoleActor};

    fn p(id: &str) -> PartyRef {
        PartyRef { party_id: id.into(), kind: PartyKind::Contact }
    }

    struct Ch { c: Chapter, next: u64 }

    impl Ch {
        /// Leads `leads` on the chapter-email committee, and committee `k` led by `kl` with `km`.
        fn new(leads: &[&str], kl: &[&str], km: &[&str]) -> Ch {
            let mut ch = Ch { c: Chapter::default(), next: 10 };
            ch.ok(committee("inbox", leads, &["helper"], true));
            ch.ok(committee("k", kl, km, false));
            ch.ok(HubEvent::ChapterRoleHeld { role: ChapterRole::ChapterLead, role_lct_id: uuid::Uuid::from_u128(1),
                holders: Holders::Seats { seats: leads.iter().map(|l| Holder::person(p(l))).collect() },
                by: RoleActor::Sovereign, via: AckVia::Operator, basis: HoldBasis::Migrated, prior_index: None, link_digest: None });
            ch
        }
        fn try_(&mut self, e: HubEvent) -> Result<(), Refusal> {
            chapter_check(&self.c, &e)?;
            self.next += 1;
            chapter_fold(&mut self.c, &e, Utc::now(), self.next);
            Ok(())
        }
        fn ok(&mut self, e: HubEvent) {
            self.try_(e).expect("accepted");
        }
        fn no(&mut self, e: HubEvent) {
            assert!(self.try_(e.clone()).is_err(), "should be refused: {e:?}");
        }
    }

    fn committee(id: &str, leads: &[&str], members: &[&str], inbox: bool) -> HubEvent {
        HubEvent::CommitteeSet { committee_id: id.into(), name: format!("Committee {id}"), purpose: String::new(),
            leads: leads.iter().map(|i| p(i)).collect(), members: members.iter().map(|i| p(i)).collect(),
            inbox, retired: false, set_by: uuid::Uuid::nil() }
    }

    fn member_of_k() -> SeatRole {
        SeatRole::CommitteeMember { committee_id: "k".into() }
    }

    fn seated(id: &str, role: SeatRole, agent: &str, backup: &str, by: &str, via: AckVia, by_seat: Option<&str>, pending: bool) -> HubEvent {
        HubEvent::AgentSeated { seat_id: id.into(), role, agent: AgentRef { agent_id: agent.into(), label: format!("Agent {agent}") },
            term: Term { ends_at: Utc::now() + chrono::Duration::days(30) }, backup: p(backup), by: by.into(), via,
            by_seat: by_seat.map(str::to_string), pending, link_digest: None }
    }

    fn ended(id: &str, how: SeatEnd, by: Option<&str>, via: Option<AckVia>, by_seat: Option<&str>) -> HubEvent {
        HubEvent::AgentSeatEnded { seat_id: id.into(), how, by: by.map(str::to_string), via, by_seat: by_seat.map(str::to_string) }
    }

    #[test]
    fn who_may_give_an_agent_a_role() {
        let mut ch = Ch::new(&["lead"], &["kl"], &["km"]);
        // A committee member can't; its lead can, for its own roles only.
        ch.no(seated("s1", member_of_k(), "bot", "km", "km", AckVia::Session, None, false));
        ch.no(seated("s1", SeatRole::Intake, "bot", "kl", "kl", AckVia::Session, None, false));
        ch.ok(seated("s1", member_of_k(), "bot", "km", "kl", AckVia::Session, None, false));
        // The backup holds the role or could: not someone off the committee.
        ch.no(seated("s2", SeatRole::CommitteeLead { committee_id: "k".into() }, "bot2", "km", "kl", AckVia::Session, None, false));
        ch.no(seated("s2", member_of_k(), "bot2", "stranger", "lead", AckVia::Session, None, false));
        // One open seat per agent per role.
        ch.no(seated("s2", member_of_k(), "bot", "kl", "lead", AckVia::Session, None, false));
        ch.ok(seated("s2", SeatRole::CommitteeLead { committee_id: "k".into() }, "bot", "kl", "lead", AckVia::Session, None, false));
        assert_eq!(open_by_role(&ch.c).len(), 2);
    }

    /// Q1, Q5: naming an agent co-lead is a person's own act; with two human leads it waits.
    #[test]
    fn a_chapter_lead_seat_is_a_persons_own_act_and_a_second_lead_confirms_it() {
        let mut ch = Ch::new(&["a"], &["kl"], &[]);
        ch.no(seated("s1", SeatRole::ChapterLead, "bot", "a", "a", AckVia::AgentLink, None, false));
        ch.no(seated("s1", SeatRole::ChapterLead, "bot", "a", "a", AckVia::Session, None, true));
        ch.no(seated("s1", SeatRole::ChapterLead, "bot", "kl", "a", AckVia::Session, None, false));
        ch.ok(seated("s1", SeatRole::ChapterLead, "bot", "a", "a", AckVia::Session, None, false));
        assert!(!ch.c.agent_seats["s1"].pending, "a sole lead names alone");

        let mut two = Ch::new(&["a", "b"], &["kl"], &[]);
        two.no(seated("s1", SeatRole::ChapterLead, "bot", "a", "a", AckVia::Session, None, false));
        two.ok(seated("s1", SeatRole::ChapterLead, "bot", "a", "a", AckVia::Session, None, true));
        let confirm = |by: &str, via| HubEvent::AgentSeatConfirmed { seat_id: "s1".into(), confirmed_by: by.into(), confirmed_via: via };
        two.no(confirm("a", AckVia::Session));
        two.no(confirm("kl", AckVia::Session));
        two.no(confirm("b", AckVia::AgentLink));
        two.ok(confirm("b", AckVia::Link));
        assert!(two.c.agent_seats["s1"].is_live(Utc::now()));
        two.no(confirm("b", AckVia::Link));
    }

    /// Q5 and §6: an agent co-lead assigns ordinary roles only, with its own human backup.
    #[test]
    fn an_agent_co_lead_gives_ordinary_roles_only_with_a_human_backup() {
        let mut ch = Ch::new(&["a"], &["kl"], &["km"]);
        ch.ok(seated("lead-seat", SeatRole::ChapterLead, "bot", "a", "a", AckVia::Session, None, false));
        ch.ok(seated("k-seat", member_of_k(), "bot", "km", "kl", AckVia::Session, None, false));
        // Not a chapter lead's seat, not from a seat that isn't its own backup's, not another backup.
        ch.no(seated("s2", SeatRole::ChapterLead, "bot2", "a", "a", AckVia::AgentLink, Some("lead-seat"), false));
        ch.no(seated("s2", member_of_k(), "bot2", "km", "km", AckVia::AgentLink, Some("k-seat"), false));
        ch.no(seated("s2", member_of_k(), "bot2", "km", "a", AckVia::AgentLink, Some("lead-seat"), false));
        ch.no(seated("s2", member_of_k(), "bot2", "a", "a", AckVia::Session, Some("lead-seat"), false));
        ch.ok(seated("s2", member_of_k(), "bot2", "a", "a", AckVia::AgentLink, Some("lead-seat"), false));
    }

    /// Q8, §3a: who ends a seat, and that an agent ends only its own.
    #[test]
    fn a_human_ends_an_agents_seat_and_an_agent_ends_only_its_own() {
        let mut ch = Ch::new(&["a", "b"], &["kl"], &["km"]);
        ch.ok(seated("k-seat", member_of_k(), "bot", "km", "kl", AckVia::Session, None, false));
        ch.no(ended("k-seat", SeatEnd::Ended, Some("stranger"), Some(AckVia::Session), None));
        ch.no(ended("k-seat", SeatEnd::HandedBack, Some("km"), Some(AckVia::AgentLink), Some("other-seat")));
        ch.no(ended("k-seat", SeatEnd::TermEnded, Some("a"), None, None));
        ch.ok(ended("k-seat", SeatEnd::Ended, Some("km"), Some(AckVia::Session), None));
        ch.no(ended("k-seat", SeatEnd::Ended, Some("km"), Some(AckVia::Session), None));

        // One human lead ends an agent co-lead alone, by their own act.
        ch.ok(seated("lead-seat", SeatRole::ChapterLead, "bot", "a", "a", AckVia::Session, None, true));
        ch.ok(HubEvent::AgentSeatConfirmed { seat_id: "lead-seat".into(), confirmed_by: "b".into(), confirmed_via: AckVia::Session });
        ch.no(ended("lead-seat", SeatEnd::Ended, Some("b"), Some(AckVia::AgentLink), None));
        ch.ok(ended("lead-seat", SeatEnd::Ended, Some("b"), Some(AckVia::Session), None));

        ch.ok(seated("own", member_of_k(), "bot", "km", "kl", AckVia::Session, None, false));
        ch.ok(ended("own", SeatEnd::HandedBack, Some("km"), Some(AckVia::AgentLink), Some("own")));
        assert_eq!(ch.c.agent_seats["own"].ended.as_ref().map(|e| e.how), Some(SeatEnd::HandedBack));
    }

    /// An agent seat never counts as a lead: the inbox committee's leads stay the humans.
    #[test]
    fn an_agent_seat_changes_nobody_s_holding() {
        let mut ch = Ch::new(&["a"], &["kl"], &[]);
        let before = ch.c.roles[&ChapterRole::ChapterLead].holders.clone();
        ch.ok(seated("s", SeatRole::ChapterLead, "bot", "a", "a", AckVia::Session, None, false));
        assert_eq!(ch.c.roles[&ChapterRole::ChapterLead].holders, before);
        assert_eq!(ch.c.inbox().unwrap().leads, vec![p("a")]);
        assert_eq!(chapter_lead_ids(&ch.c), vec!["a".to_string()]);
    }

    #[test]
    fn a_seat_follows_a_contact_who_becomes_a_member() {
        let mut ch = Ch::new(&["a"], &["kl"], &["km"]);
        ch.ok(seated("s", member_of_k(), "bot", "km", "kl", AckVia::Session, None, false));
        rebind(&mut ch.c, "km", "member-km");
        assert_eq!(ch.c.agent_seats["s"].backup.party_id, "member-km");
    }
}
