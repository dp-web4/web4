// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Metalinxx Inc.

//! Chapter roles as roles (`hub/docs/PRD_CHAPTER_ROLES_INTAKE_MEMBERSHIP.md`, slice S1): Chapter
//! lead and Intake, who holds them, and the lifecycle every holding goes through (§3a).
//!
//! **A role is assigned, never owned.** It is offered, filled on acceptance, and left by handing
//! it back. Every change of holders is one [`HubEvent::ChapterRoleHeld`] carrying the whole
//! holding after the act, so history reads without a replay.
//!
//! The rules live here, not in the routes, because `chapter::fold` re-runs the checks on replay:
//! an entry a route should have refused changes nothing. They have no clock. Deadlines
//! (`lapses_at`, `effective_at`) are the caller's: the daemon settles what is due before it acts,
//! and reads holders through [`Holding::active`], which never counts a seat past its end.
//!
//! **None of this binds a chapter that has no Chapter-lead role yet.** Until the role is
//! constituted, a lead of the committee flagged `inbox` is a chapter lead, as before.

use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::chapter::{Chapter, Refusal, MAX_LEADS};
use crate::commitments::{AckVia, PartyKind, PartyRef};
use crate::events::HubEvent;

/// An offer nobody answers ends after this long.
pub const OFFER_TTL_DAYS: i64 = 14;
/// The most notice a hand-back can give.
pub const MAX_NOTICE_DAYS: u32 = 30;

/// The roles S1 constitutes. Later slices add to this list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChapterRole {
    ChapterLead,
    Intake,
}

impl ChapterRole {
    pub const ALL: [ChapterRole; 2] = [ChapterRole::ChapterLead, ChapterRole::Intake];

    pub fn as_str(self) -> &'static str {
        match self {
            ChapterRole::ChapterLead => "chapter_lead",
            ChapterRole::Intake => "intake",
        }
    }

    /// The name its role entity carries (`SocietyRole::Custom`), so a restart finds the entity an
    /// interrupted setup already created. Prefixed, so it can't be an operator's own custom role.
    pub fn entity_name(self) -> String {
        format!("chapter_role:{}", self.as_str())
    }

    /// Several equal seats, as opposed to a primary and a backup. Fixed by the role.
    pub fn has_seats(self) -> bool {
        matches!(self, ChapterRole::ChapterLead)
    }

    /// Whether the role must always keep a standing holder (§3a). Keyed to the role, not to its
    /// shape: Relations will have seats too, and may be empty.
    pub fn never_empty(self) -> bool {
        matches!(self, ChapterRole::ChapterLead)
    }
}

/// When a holding ends by itself.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Term {
    pub ends_at: DateTime<Utc>,
}

/// Who fills a place in a role. Terms and agents are in the shape from the start. S1 refuses both
/// in a holding ([`check`]); an agent takes a role through its own seat instead (`agent_seats`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Holder {
    Party {
        party: PartyRef,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        term: Option<Term>,
    },
    Agent { agent: crate::agent_seats::AgentRef, term: Term },
}

impl Holder {
    pub fn person(party: PartyRef) -> Self {
        Holder::Party { party, term: None }
    }

    pub fn party(&self) -> Option<&PartyRef> {
        match self {
            Holder::Party { party, .. } => Some(party),
            Holder::Agent { .. } => None,
        }
    }

    pub fn is_party(&self, id: &str) -> bool {
        self.party().is_some_and(|p| p.party_id == id)
    }

    fn id(&self) -> &str {
        match self {
            Holder::Party { party, .. } => &party.party_id,
            Holder::Agent { agent, .. } => &agent.agent_id,
        }
    }
}

/// Everyone who holds a role.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Holders {
    Pair {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        primary: Option<Holder>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        backup: Option<Holder>,
    },
    Seats { seats: Vec<Holder> },
}

impl Holders {
    /// In order: primary then backup, or the seats.
    pub fn all(&self) -> Vec<&Holder> {
        match self {
            Holders::Pair { primary, backup } => primary.iter().chain(backup.iter()).collect(),
            Holders::Seats { seats } => seats.iter().collect(),
        }
    }

    pub fn holds(&self, party_id: &str) -> bool {
        self.all().iter().any(|h| h.is_party(party_id))
    }

    /// The same holding with one person gone.
    pub fn without(&self, party_id: &str) -> Holders {
        let keep = |h: &Option<Holder>| h.clone().filter(|h| !h.is_party(party_id));
        match self {
            Holders::Pair { primary, backup } => Holders::Pair { primary: keep(primary), backup: keep(backup) },
            Holders::Seats { seats } => Holders::Seats { seats: seats.iter().filter(|h| !h.is_party(party_id)).cloned().collect() },
        }
    }

    fn at(&self, slot: Slot) -> Option<&Holder> {
        match (self, slot) {
            (Holders::Pair { primary, .. }, Slot::Primary) => primary.as_ref(),
            (Holders::Pair { backup, .. }, Slot::Backup) => backup.as_ref(),
            _ => None,
        }
    }

    fn each_mut(&mut self, mut f: impl FnMut(&mut Holder)) {
        match self {
            Holders::Pair { primary, backup } => primary.iter_mut().chain(backup.iter_mut()).for_each(&mut f),
            Holders::Seats { seats } => seats.iter_mut().for_each(f),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Slot {
    Primary,
    Backup,
    Seat,
}

/// Where the slot's current holder goes when the offer is accepted. Fixed by the offer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outgoing {
    /// They leave the role.
    Out,
    /// The primary becomes the backup.
    ToBackup,
    /// Nobody leaves: a seat is added.
    Stays,
    /// The person offering gives up their own seat.
    OffererExits,
}

/// Who changed a holding.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RoleActor {
    Party(String),
    /// The operator's act, the first setup included.
    Sovereign,
}

/// Why a holding changed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HoldBasis {
    /// Set up from the committee flagged `inbox`.
    Migrated,
    Accepted { offer_id: String },
    HandedBack,
    /// The operator changed who leads (§9). It takes effect at once, with no offer.
    SetBySovereign,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OfferAnswer {
    Declined,
    Lapsed,
}

/// A hand-back that hasn't taken effect yet.
#[derive(Clone, Debug, Serialize)]
pub struct Notice {
    pub effective_at: DateTime<Utc>,
    pub via: AckVia,
    pub link_digest: Option<String>,
    pub index: u64,
}

/// A role and who holds it now.
#[derive(Clone, Debug, Serialize)]
pub struct Holding {
    pub role: ChapterRole,
    pub role_lct_id: Uuid,
    pub holders: Holders,
    /// Hand-backs under notice, by party id.
    pub notices: BTreeMap<String, Notice>,
    pub since: DateTime<Utc>,
    pub index: u64,
}

impl Holding {
    /// The people who hold the role at `now`, in order. One whose notice has run out is gone,
    /// whether or not the sweep has recorded it.
    pub fn active(&self, now: DateTime<Utc>) -> Vec<&PartyRef> {
        self.holders.all().into_iter().filter_map(|h| match h {
            Holder::Party { party, term } if term.as_ref().map_or(true, |t| now < t.ends_at)
                && self.notices.get(&party.party_id).map_or(true, |n| now < n.effective_at) => Some(party),
            _ => None,
        }).collect()
    }

    /// The person in one place of a primary-and-backup role at `now`.
    pub fn active_at(&self, slot: Slot, now: DateTime<Utc>) -> Option<&PartyRef> {
        let p = self.holders.at(slot)?.party()?;
        self.active(now).into_iter().find(|a| a.party_id == p.party_id)
    }

    pub fn holds_at(&self, party_id: &str, now: DateTime<Utc>) -> bool {
        self.active(now).iter().any(|p| p.party_id == party_id)
    }

    /// The people who would still hold the role if nobody did anything: no notice, no term (§3a).
    pub fn standing(&self) -> Vec<&PartyRef> {
        standing(&self.holders, &self.notices)
    }
}

/// A human holder with no scheduled exit. An agent never counts.
fn standing<'a>(holders: &'a Holders, notices: &BTreeMap<String, Notice>) -> Vec<&'a PartyRef> {
    holders.all().into_iter().filter_map(|h| match h {
        Holder::Party { party, term: None } if !notices.contains_key(&party.party_id) => Some(party),
        _ => None,
    }).collect()
}

#[derive(Clone, Debug, Serialize)]
pub struct RoleOffer {
    pub offer_id: String,
    pub role: ChapterRole,
    pub slot: Slot,
    pub to: Holder,
    /// Who held the slot when it was offered. If that has changed, the offer no longer fits.
    pub displaces: Option<PartyRef>,
    pub outgoing: Outgoing,
    pub by: String,
    pub lapses_at: DateTime<Utc>,
    /// The second lead who confirmed it, before it went out or after (Q1).
    pub confirmed_by: Option<String>,
    pub at: DateTime<Utc>,
    pub index: u64,
    pub closed: Option<OfferEnd>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum OfferEnd {
    Accepted,
    Declined,
    Lapsed,
}

impl RoleOffer {
    pub fn is_open(&self) -> bool {
        self.closed.is_none()
    }
}

/// Human chapter leads other than `me`, from the recorded holding.
pub fn other_leads<'a>(chapter: &'a Chapter, me: &str) -> Vec<&'a PartyRef> {
    chapter.roles.get(&ChapterRole::ChapterLead).map(|h| h.holders.all().into_iter()
        .filter_map(Holder::party).filter(|p| p.party_id != me).collect()).unwrap_or_default()
}

/// Whether an offer still needs a second lead before it can be accepted: it names a chapter lead,
/// nobody confirmed it, and someone other than the offerer leads now (§3a).
pub fn needs_confirmation(chapter: &Chapter, offer: &RoleOffer) -> bool {
    offer.role == ChapterRole::ChapterLead && offer.confirmed_by.is_none() && !other_leads(chapter, &offer.by).is_empty()
}

fn held(chapter: &Chapter, role: ChapterRole, lct: Uuid) -> Result<&Holding, Refusal> {
    match chapter.roles.get(&role) {
        Some(h) if h.role_lct_id == lct => Ok(h),
        Some(_) => Err(Refusal::Invalid("that isn't this role's id".into())),
        None => Err(Refusal::Unknown("that role isn't set up yet".into())),
    }
}

pub fn open_offer<'a>(chapter: &'a Chapter, offer_id: &str) -> Result<&'a RoleOffer, Refusal> {
    match chapter.role_offers.get(offer_id) {
        None => Err(Refusal::Unknown("there's no such offer".into())),
        Some(o) if !o.is_open() => Err(Refusal::Conflict("that offer has already been answered, or ran out".into())),
        Some(o) => Ok(o),
    }
}

/// The holding once `to` takes the slot, as the offer said it would go.
pub fn holders_after(
    h: &Holding, slot: Slot, to: &Holder, displaces: Option<&PartyRef>, outgoing: Outgoing, by: &str,
) -> Result<Holders, Refusal> {
    match (&h.holders, slot) {
        (Holders::Seats { seats }, Slot::Seat) => {
            if seats.iter().any(|s| s.id() == to.id()) {
                return Err(Refusal::Conflict("they already hold that role".into()));
            }
            let mut next = seats.clone();
            match outgoing {
                Outgoing::Stays => {}
                Outgoing::OffererExits => {
                    if !h.holders.holds(by) {
                        return Err(Refusal::Conflict("whoever offered their place doesn't hold it any more".into()));
                    }
                    next.retain(|s| !s.is_party(by));
                }
                _ => return Err(Refusal::Invalid("a seat is added, or handed on by whoever holds it".into())),
            }
            next.push(to.clone());
            if next.len() > MAX_LEADS {
                return Err(Refusal::Conflict(format!("there can be at most {MAX_LEADS} chapter leads")));
            }
            Ok(Holders::Seats { seats: next })
        }
        (Holders::Pair { primary, backup }, Slot::Primary | Slot::Backup) => {
            let current = h.holders.at(slot);
            if current.and_then(Holder::party).map(|p| &p.party_id) != displaces.map(|p| &p.party_id) {
                return Err(Refusal::Conflict("someone else holds that place now, so this offer no longer fits".into()));
            }
            if current.is_some_and(|c| c.id() == to.id()) {
                return Err(Refusal::Conflict("they already hold that role".into()));
            }
            // Whoever takes one place leaves the other.
            let other = |x: &Option<Holder>| x.clone().filter(|x| x.id() != to.id());
            match (slot, outgoing) {
                (Slot::Primary, Outgoing::Out) => Ok(Holders::Pair { primary: Some(to.clone()), backup: other(backup) }),
                (Slot::Primary, Outgoing::ToBackup) => Ok(Holders::Pair {
                    primary: Some(to.clone()), backup: primary.clone().or_else(|| other(backup)) }),
                (Slot::Backup, Outgoing::Out) => Ok(Holders::Pair { primary: other(primary), backup: Some(to.clone()) }),
                _ => Err(Refusal::Invalid("that isn't a way to hand that place on".into())),
            }
        }
        _ => Err(Refusal::Invalid("that role doesn't have a place like that".into())),
    }
}

fn check_holders(role: ChapterRole, holders: &Holders) -> Result<(), Refusal> {
    if role.has_seats() != matches!(holders, Holders::Seats { .. }) {
        return Err(Refusal::Invalid("that isn't how this role is held".into()));
    }
    let mut ids: Vec<&str> = holders.all().iter().map(|h| h.id()).collect();
    if ids.iter().any(|i| i.is_empty()) {
        return Err(Refusal::Invalid("a holder has an id".into()));
    }
    if ids.len() > MAX_LEADS {
        return Err(Refusal::Invalid(format!("there can be at most {MAX_LEADS} chapter leads")));
    }
    ids.sort();
    if ids.windows(2).any(|w| w[0] == w[1]) {
        return Err(Refusal::Invalid("each person holds a role once".into()));
    }
    // S5 brings terms and agents, and the code that ends them.
    if holders.all().iter().any(|h| !matches!(h, Holder::Party { term: None, .. })) {
        return Err(Refusal::Invalid("only a person, with no end date, can hold a role yet".into()));
    }
    Ok(())
}

fn keeps_a_standing_holder(role: ChapterRole, holders: &Holders, notices: &BTreeMap<String, Notice>) -> Result<(), Refusal> {
    if role.never_empty() && standing(holders, notices).is_empty() {
        return Err(Refusal::Conflict(
            "the chapter needs a lead who isn't leaving: someone has to take a lead's place first".into()));
    }
    Ok(())
}

/// Naming or leaving a chapter lead's seat is the person's own act: never their assistant's, and
/// never the operator's relay (§3a).
fn persons_own(role: ChapterRole, via: AckVia, what: &str) -> Result<(), Refusal> {
    if role == ChapterRole::ChapterLead && !via.is_persons_own() {
        return Err(Refusal::Invalid(format!("{what} is something a person does themselves, from their own page")));
    }
    Ok(())
}

/// The checks a role event must pass against the chapter it would extend. Any other event passes.
pub fn check(chapter: &Chapter, event: &HubEvent) -> Result<(), Refusal> {
    match event {
        HubEvent::ChapterRoleHeld { role, role_lct_id, holders, by, via, basis, prior_index, .. } => {
            check_holders(*role, holders)?;
            if *basis == HoldBasis::Migrated {
                if chapter.roles.contains_key(role) {
                    return Err(Refusal::Conflict("that role is already set up".into()));
                }
                if *by != RoleActor::Sovereign || prior_index.is_some() || holders.all().is_empty() {
                    return Err(Refusal::Invalid("a role is first set up by the hub, with someone in it".into()));
                }
                return keeps_a_standing_holder(*role, holders, &BTreeMap::new());
            }
            let h = held(chapter, *role, *role_lct_id)?;
            if *prior_index != Some(h.index) {
                return Err(Refusal::Conflict("that role changed in the meantime".into()));
            }
            match (basis, by) {
                (HoldBasis::SetBySovereign, RoleActor::Sovereign) if *role == ChapterRole::ChapterLead => {}
                (HoldBasis::Accepted { offer_id }, RoleActor::Party(me)) => {
                    let o = open_offer(chapter, offer_id)?;
                    if o.role != *role || !o.to.is_party(me) {
                        return Err(Refusal::Invalid("only the person it was offered to can accept it".into()));
                    }
                    persons_own(*role, *via, "accepting a chapter lead's place")?;
                    if needs_confirmation(chapter, o) {
                        return Err(Refusal::Conflict(
                            "another chapter lead has joined since this was offered, so one of them has to confirm it first".into()));
                    }
                    if holders_after(h, o.slot, &o.to, o.displaces.as_ref(), o.outgoing, &o.by)? != *holders {
                        return Err(Refusal::Invalid("that isn't what was offered".into()));
                    }
                }
                (HoldBasis::HandedBack, RoleActor::Party(me)) => {
                    if !h.holders.holds(me) || h.holders.without(me) != *holders {
                        return Err(Refusal::Invalid("a person hands back only the place they hold".into()));
                    }
                    persons_own(*role, *via, "giving up a chapter lead's place")?;
                }
                _ => return Err(Refusal::Invalid("that isn't who can make this change".into())),
            }
            keeps_a_standing_holder(*role, holders, &h.notices)
        }
        HubEvent::RoleOffered { offer_id, role, role_lct_id, slot, to, displaces, outgoing, by, via, confirmed_by, .. } => {
            let h = held(chapter, *role, *role_lct_id)?;
            if offer_id.is_empty() || chapter.role_offers.contains_key(offer_id) {
                return Err(Refusal::Conflict("that offer already exists".into()));
            }
            let leads = chapter.roles.get(&ChapterRole::ChapterLead).is_some_and(|l| l.holders.holds(by));
            let own_place = h.holders.at(*slot).is_some_and(|c| c.is_party(by));
            if !leads && (*role == ChapterRole::ChapterLead || !own_place) {
                return Err(Refusal::Invalid("only a chapter lead, or whoever holds the place, can offer it".into()));
            }
            // Moving the primary down pushes an existing backup out, which is a removal.
            if *outgoing == Outgoing::ToBackup && !leads
                && h.holders.at(Slot::Backup).is_some_and(|b| b.id() != to.id()) {
                return Err(Refusal::Invalid("only a chapter lead can do that while someone is the backup".into()));
            }
            if chapter.role_offers.values().any(|o| o.is_open() && o.role == *role && o.slot == *slot && o.to.id() == to.id()) {
                return Err(Refusal::Conflict("they've already been offered that, and haven't answered yet".into()));
            }
            if *outgoing == Outgoing::OffererExits {
                persons_own(*role, *via, "giving up a chapter lead's place")?;
            }
            // With nobody to confirm it, the offer is the sole lead's own act.
            if *role == ChapterRole::ChapterLead && confirmed_by.is_none() && other_leads(chapter, by).is_empty() {
                persons_own(*role, *via, "naming a chapter lead")?;
            }
            // An offer that could never be accepted is refused now.
            let next = holders_after(h, *slot, to, displaces.as_ref(), *outgoing, by)?;
            check_holders(*role, &next)?;
            keeps_a_standing_holder(*role, &next, &h.notices)
        }
        HubEvent::RoleOfferConfirmed { offer_id, confirmed_by, confirmed_via, .. } => {
            let o = open_offer(chapter, offer_id)?;
            if !needs_confirmation(chapter, o) {
                return Err(Refusal::Conflict("that offer isn't waiting for anyone to confirm it".into()));
            }
            if !other_leads(chapter, &o.by).iter().any(|p| p.party_id == *confirmed_by) {
                return Err(Refusal::Invalid("a chapter lead other than the one who offered has to confirm it".into()));
            }
            persons_own(o.role, *confirmed_via, "confirming a chapter lead")
        }
        HubEvent::RoleOfferAnswered { offer_id, answer, by, .. } => {
            let o = open_offer(chapter, offer_id)?;
            match (answer, by) {
                (OfferAnswer::Declined, Some(me)) if o.to.is_party(me) => Ok(()),
                (OfferAnswer::Lapsed, None) => Ok(()),
                _ => Err(Refusal::Invalid("only the person it was offered to can turn it down".into())),
            }
        }
        HubEvent::ChapterRoleNoticeGiven { role, role_lct_id, effective_at, by, via, .. } => {
            let h = held(chapter, *role, *role_lct_id)?;
            if !h.holders.holds(by) {
                return Err(Refusal::Invalid("a person hands back only the place they hold".into()));
            }
            if h.notices.contains_key(by) {
                return Err(Refusal::Conflict("they've already said when they're leaving".into()));
            }
            persons_own(*role, *via, "giving up a chapter lead's place")?;
            // Notice counts as leaving from the moment it is given, so two leads can't both go.
            let mut notices = h.notices.clone();
            notices.insert(by.clone(), Notice { effective_at: *effective_at, via: *via, link_digest: None, index: 0 });
            keeps_a_standing_holder(*role, &h.holders, &notices)
        }
        // Once the Chapter-lead role exists, the committee that answers the chapter's email is led
        // by the people who hold it. Nothing written to the committee changes who leads.
        HubEvent::CommitteeSet { leads, inbox: true, retired: false, .. } => {
            let Some(h) = chapter.roles.get(&ChapterRole::ChapterLead) else { return Ok(()) };
            let mut want: Vec<&str> = h.holders.all().into_iter().filter_map(Holder::party).map(|p| p.party_id.as_str()).collect();
            let mut got: Vec<&str> = leads.iter().map(|p| p.party_id.as_str()).collect();
            want.sort();
            got.sort();
            if want == got { Ok(()) } else {
                Err(Refusal::Conflict("chapter leads are changed by offering someone a lead's place, not on the committee".into()))
            }
        }
        _ => Ok(()),
    }
}

/// Fold one role event that [`check`] has passed.
pub fn fold(chapter: &mut Chapter, event: &HubEvent, ts: DateTime<Utc>, index: u64) {
    match event {
        HubEvent::ChapterRoleHeld { role, role_lct_id, holders, basis, .. } => {
            let mut notices = chapter.roles.get(role).map(|h| h.notices.clone()).unwrap_or_default();
            notices.retain(|id, _| holders.holds(id));
            chapter.roles.insert(*role, Holding {
                role: *role, role_lct_id: *role_lct_id, holders: holders.clone(), notices, since: ts, index,
            });
            if let HoldBasis::Accepted { offer_id } = basis {
                close(chapter, offer_id, OfferEnd::Accepted);
            }
            if *role == ChapterRole::ChapterLead {
                seat_inbox_leads(chapter);
            }
        }
        HubEvent::RoleOffered { offer_id, role, slot, to, displaces, outgoing, by, lapses_at, confirmed_by, .. } => {
            chapter.role_offers.insert(offer_id.clone(), RoleOffer {
                offer_id: offer_id.clone(), role: *role, slot: *slot, to: to.clone(), displaces: displaces.clone(),
                outgoing: *outgoing, by: by.clone(), lapses_at: *lapses_at, confirmed_by: confirmed_by.clone(),
                at: ts, index, closed: None,
            });
        }
        HubEvent::RoleOfferConfirmed { offer_id, confirmed_by, .. } => {
            if let Some(o) = chapter.role_offers.get_mut(offer_id) {
                o.confirmed_by = Some(confirmed_by.clone());
            }
        }
        HubEvent::RoleOfferAnswered { offer_id, answer, .. } => close(chapter, offer_id, match answer {
            OfferAnswer::Declined => OfferEnd::Declined,
            OfferAnswer::Lapsed => OfferEnd::Lapsed,
        }),
        HubEvent::ChapterRoleNoticeGiven { role, effective_at, by, via, link_digest, .. } => {
            if let Some(h) = chapter.roles.get_mut(role) {
                h.notices.insert(by.clone(), Notice {
                    effective_at: *effective_at, via: *via, link_digest: link_digest.clone(), index });
            }
        }
        HubEvent::CommitteeSet { inbox: true, retired: false, .. } => seat_inbox_leads(chapter),
        _ => {}
    }
}

fn close(chapter: &mut Chapter, offer_id: &str, how: OfferEnd) {
    if let Some(o) = chapter.role_offers.get_mut(offer_id) {
        o.closed = Some(how);
    }
}

/// The inbox committee's leads are the Chapter-lead seats, in seat order. Derived in the fold, so
/// the roster can't come to disagree with who leads, even if the hub stops between two writes.
/// Someone who gave up their seat stays on the committee as a member.
fn seat_inbox_leads(chapter: &mut Chapter) {
    let Some(seats) = chapter.roles.get(&ChapterRole::ChapterLead).map(|h| h.holders.all().into_iter()
        .filter_map(Holder::party).cloned().collect::<Vec<PartyRef>>()) else { return };
    let Some(k) = chapter.committees.values_mut().find(|k| k.inbox && !k.retired) else { return };
    let before = std::mem::replace(&mut k.leads, seats);
    for p in before {
        if !k.includes(&p.party_id) {
            k.members.push(p);
        }
    }
    let leads = k.leads.clone();
    k.members.retain(|m| !leads.iter().any(|l| l.party_id == m.party_id));
}

/// A contact became a member: they keep their roles, their notice and their offers (§2.5).
pub fn rebind(chapter: &mut Chapter, party_id: &str, member: &str) {
    let now = PartyRef { party_id: member.to_string(), kind: PartyKind::Member };
    let swap = |h: &mut Holder| if let Holder::Party { party, .. } = h {
        if party.party_id == party_id {
            *party = now.clone();
        }
    };
    for h in chapter.roles.values_mut() {
        let merging = h.holders.holds(party_id) && h.holders.holds(member);
        h.holders.each_mut(swap);
        // Two ids that turn out to be one person hold one place.
        match &mut h.holders {
            Holders::Pair { primary: Some(p), backup } if backup.as_ref().is_some_and(|b| b.id() == p.id()) => *backup = None,
            Holders::Seats { seats } => {
                let mut seen = std::collections::BTreeSet::new();
                seats.retain(|s| seen.insert(s.id().to_string()));
            }
            _ => {}
        }
        // One id moving to another keeps its notice. Two ids merging into one place are under
        // notice only if both gave it: the id with no notice was standing, and the merge must not
        // take that away. Nothing re-checks `keeps_a_standing_holder` on this path.
        let old = h.notices.remove(party_id);
        let kept = h.notices.remove(member);
        let notice = if merging { kept.filter(|_| old.is_some()) } else { kept.or(old) };
        if let Some(n) = notice {
            h.notices.insert(member.to_string(), n);
        }
    }
    for o in chapter.role_offers.values_mut() {
        swap(&mut o.to);
        if let Some(d) = o.displaces.as_mut().filter(|d| d.party_id == party_id) {
            *d = now.clone();
        }
        for id in std::iter::once(&mut o.by).chain(o.confirmed_by.as_mut()) {
            if id == party_id {
                *id = member.to_string();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chapter::{act_digest, check as chapter_check, fold as chapter_fold, with_second_hand};

    fn p(id: &str) -> PartyRef {
        PartyRef { party_id: id.into(), kind: PartyKind::Contact }
    }
    fn h(id: &str) -> Holder {
        Holder::person(p(id))
    }
    fn seats(ids: &[&str]) -> Holders {
        Holders::Seats { seats: ids.iter().map(|i| h(i)).collect() }
    }
    fn pair(a: Option<&str>, b: Option<&str>) -> Holders {
        Holders::Pair { primary: a.map(h), backup: b.map(h) }
    }
    fn lct(role: ChapterRole) -> Uuid {
        Uuid::from_u128(match role { ChapterRole::ChapterLead => 1, ChapterRole::Intake => 2 })
    }

    /// A chapter that writes as the daemon does: check, then fold.
    struct Ch { c: Chapter, next: u64 }

    impl Ch {
        fn new(leads: &[&str], members: &[&str]) -> Ch {
            let mut ch = Ch { c: Chapter::default(), next: 10 };
            ch.ok(committee("k", leads, members, true));
            ch
        }
        fn with_roles(leads: &[&str], members: &[&str]) -> Ch {
            let mut ch = Ch::new(leads, members);
            ch.ok(held_event(ChapterRole::ChapterLead, seats(leads), RoleActor::Sovereign, AckVia::Operator, HoldBasis::Migrated, None));
            let people: Vec<&str> = leads.iter().chain(members).copied().collect();
            ch.ok(held_event(ChapterRole::Intake, pair(people.first().copied(), people.get(1).copied()),
                RoleActor::Sovereign, AckVia::Operator, HoldBasis::Migrated, None));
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
        fn holding(&self, r: ChapterRole) -> &Holding {
            &self.c.roles[&r]
        }
        fn leads(&self) -> Vec<String> {
            self.holding(ChapterRole::ChapterLead).holders.all().iter().map(|h| h.id().to_string()).collect()
        }
        fn offer(&self, id: &str, role: ChapterRole, slot: Slot, to: &str, outgoing: Outgoing, by: &str, via: AckVia) -> HubEvent {
            HubEvent::RoleOffered { offer_id: id.into(), role, role_lct_id: lct(role), slot, to: h(to),
                displaces: self.holding(role).holders.at(slot).and_then(Holder::party).cloned(), outgoing,
                by: by.into(), via, link_digest: None, lapses_at: Utc::now() + chrono::Duration::days(OFFER_TTL_DAYS),
                proposal_id: None, confirmed_by: None, confirmed_via: None }
        }
        fn accept(&self, id: &str, me: &str, via: AckVia) -> HubEvent {
            let o = &self.c.role_offers[id];
            let cur = self.holding(o.role);
            let next = holders_after(cur, o.slot, &o.to, o.displaces.as_ref(), o.outgoing, &o.by).unwrap_or_else(|_| cur.holders.clone());
            held_event(o.role, next, RoleActor::Party(me.into()), via, HoldBasis::Accepted { offer_id: id.into() }, Some(cur.index))
        }
        fn back(&self, role: ChapterRole, me: &str, via: AckVia) -> HubEvent {
            let cur = self.holding(role);
            held_event(role, cur.holders.without(me), RoleActor::Party(me.into()), via, HoldBasis::HandedBack, Some(cur.index))
        }
        fn notice(&self, role: ChapterRole, me: &str, via: AckVia) -> HubEvent {
            HubEvent::ChapterRoleNoticeGiven { role, role_lct_id: lct(role), effective_at: Utc::now() + chrono::Duration::days(30),
                by: me.into(), via, link_digest: None }
        }
    }

    fn held_event(role: ChapterRole, holders: Holders, by: RoleActor, via: AckVia, basis: HoldBasis, prior_index: Option<u64>) -> HubEvent {
        HubEvent::ChapterRoleHeld { role, role_lct_id: lct(role), holders, by, via, basis, prior_index, link_digest: None }
    }
    fn committee(id: &str, leads: &[&str], members: &[&str], inbox: bool) -> HubEvent {
        HubEvent::CommitteeSet { committee_id: id.into(), name: format!("Committee {id}"), purpose: String::new(),
            leads: leads.iter().map(|i| p(i)).collect(), members: members.iter().map(|i| p(i)).collect(),
            inbox, retired: false, set_by: Uuid::nil() }
    }
    fn answered(id: &str, answer: OfferAnswer, by: Option<&str>) -> HubEvent {
        HubEvent::RoleOfferAnswered { offer_id: id.into(), answer, by: by.map(str::to_string), via: by.map(|_| AckVia::Link), link_digest: None }
    }
    fn confirmed(id: &str, by: &str, via: AckVia) -> HubEvent {
        HubEvent::RoleOfferConfirmed { offer_id: id.into(), confirmed_by: by.into(), confirmed_via: via, link_digest: None }
    }
    use ChapterRole::{ChapterLead, Intake};

    /// `fold` re-checks on replay, so a new rule must not touch a ledger written before it.
    #[test]
    fn a_chapter_without_the_role_reads_as_it_always_did() {
        let mut ch = Ch::new(&["a", "b"], &["c"]);
        ch.ok(committee("k", &["c"], &["a"], true));
        assert_eq!(ch.c.inbox().unwrap().leads, vec![p("c")]);
        assert!(ch.c.roles.is_empty());
    }

    #[test]
    fn the_committee_follows_the_seats_and_cannot_change_them() {
        let mut ch = Ch::with_roles(&["a", "b"], &["c"]);
        ch.no(committee("k", &["a", "b", "c"], &[], true));
        ch.no(committee("k", &["a"], &["b", "c"], true));
        ch.ok(committee("k", &["b", "a"], &["c", "d"], true));
        assert_eq!(ch.c.inbox().unwrap().leads, vec![p("a"), p("b")], "seat order, whatever the committee said");
        ch.ok(ch.back(ChapterLead, "b", AckVia::Link));
        let k = ch.c.inbox().unwrap();
        assert_eq!(k.leads, vec![p("a")]);
        assert!(k.members.contains(&p("b")), "they're still on the committee");
        // Another committee can take the chapter's mail only if the chapter leads lead it (§9).
        let mut old = committee("k", &["a"], &["b", "c", "d"], false);
        ch.ok(old.clone());
        ch.no(committee("m", &["c"], &["d"], true));
        ch.ok(committee("m", &["a"], &["d"], true));
        assert_eq!(ch.leads(), ["a"]);
        if let HubEvent::CommitteeSet { leads, .. } = &mut old { *leads = vec![p("d")]; }
        ch.ok(old);
        assert_eq!(ch.leads(), ["a"], "a committee that isn't the inbox says nothing about who leads");
    }

    /// AC6 (a), (b).
    #[test]
    fn declining_changes_nothing_and_accepting_fills_the_role() {
        let mut ch = Ch::with_roles(&["a"], &["b", "c"]);
        ch.ok(ch.offer("o1", Intake, Slot::Primary, "c", Outgoing::Out, "a", AckVia::Link));
        assert!(ch.holding(Intake).holders.holds("a"), "an offer never vacates");
        ch.no(answered("o1", OfferAnswer::Declined, Some("b")));
        ch.ok(answered("o1", OfferAnswer::Declined, Some("c")));
        assert_eq!(ch.holding(Intake).holders, pair(Some("a"), Some("b")));
        // Vacant, offered, declined: still vacant.
        ch.ok(ch.back(Intake, "a", AckVia::Link));
        ch.ok(ch.offer("o2", Intake, Slot::Primary, "c", Outgoing::Out, "a", AckVia::Link));
        ch.ok(answered("o2", OfferAnswer::Declined, Some("c")));
        assert_eq!(ch.holding(Intake).holders, pair(None, Some("b")));
        ch.ok(ch.offer("o3", Intake, Slot::Primary, "c", Outgoing::Out, "a", AckVia::Link));
        ch.no(ch.accept("o3", "b", AckVia::Link));
        ch.ok(ch.accept("o3", "c", AckVia::Link));
        assert_eq!(ch.holding(Intake).holders, pair(Some("c"), Some("b")));
        ch.no(ch.accept("o3", "c", AckVia::Link));
        ch.no(answered("o3", OfferAnswer::Lapsed, None));
    }

    /// AC6 (f), and who may offer what.
    #[test]
    fn the_offer_fixes_where_the_outgoing_holder_goes() {
        let mut ch = Ch::with_roles(&["a"], &["b", "c", "d"]);
        ch.ok(ch.offer("o1", Intake, Slot::Primary, "c", Outgoing::ToBackup, "a", AckVia::Link));
        ch.ok(ch.accept("o1", "c", AckVia::Link));
        assert_eq!(ch.holding(Intake).holders, pair(Some("c"), Some("a")));
        // The holder hands on their own place; someone with no place can't; pushing the backup out takes a lead.
        ch.no(ch.offer("o2", Intake, Slot::Primary, "d", Outgoing::Out, "b", AckVia::Link));
        ch.no(ch.offer("o2", Intake, Slot::Primary, "d", Outgoing::ToBackup, "c", AckVia::Link));
        ch.no(ch.offer("o2", Intake, Slot::Backup, "d", Outgoing::Out, "c", AckVia::Link));
        ch.no(ch.offer("o2", Intake, Slot::Seat, "d", Outgoing::Stays, "a", AckVia::Link));
        ch.ok(ch.offer("o2", Intake, Slot::Primary, "d", Outgoing::Out, "c", AckVia::Link));
        // If someone else takes the place first, the older offer no longer fits.
        ch.ok(ch.offer("o3", Intake, Slot::Primary, "b", Outgoing::Out, "a", AckVia::Link));
        ch.ok(ch.accept("o3", "b", AckVia::Link));
        ch.no(ch.accept("o2", "d", AckVia::Link));
        assert_eq!(ch.holding(Intake).holders, pair(Some("b"), Some("a")));
        // The backup becomes the primary and leaves the backup's place empty.
        ch.ok(ch.offer("o4", Intake, Slot::Primary, "a", Outgoing::Out, "a", AckVia::Link));
        ch.ok(ch.accept("o4", "a", AckVia::Link));
        assert_eq!(ch.holding(Intake).holders, pair(Some("a"), None));
    }

    /// AC6 (d), and (f) for a lead's seat.
    #[test]
    fn the_last_standing_lead_leaves_only_through_a_successor() {
        let mut ch = Ch::with_roles(&["a", "b"], &["c"]);
        ch.ok(ch.notice(ChapterLead, "a", AckVia::Link));
        ch.no(ch.notice(ChapterLead, "a", AckVia::Link));
        ch.no(ch.notice(ChapterLead, "b", AckVia::Link));
        ch.no(ch.back(ChapterLead, "b", AckVia::Link));
        ch.no(held_event(ChapterLead, seats(&["a"]), RoleActor::Sovereign, AckVia::Operator, HoldBasis::SetBySovereign,
            Some(ch.holding(ChapterLead).index)));
        ch.ok(ch.back(ChapterLead, "a", AckVia::Link));
        assert_eq!(ch.leads(), ["b"]);
        ch.no(ch.back(ChapterLead, "b", AckVia::Link));
        ch.ok(ch.offer("o", ChapterLead, Slot::Seat, "c", Outgoing::OffererExits, "b", AckVia::Link));
        ch.ok(ch.accept("o", "c", AckVia::Link));
        assert_eq!(ch.leads(), ["c"]);
        assert_eq!(ch.c.inbox().unwrap().leads, vec![p("c")]);
    }

    /// AC6 (i): what the standing rule counts, terms and agents included, before S5 uses them.
    #[test]
    fn only_a_person_with_no_way_out_is_standing() {
        let ends_at = Utc::now() + chrono::Duration::days(60);
        let termed = Holder::Party { party: p("a"), term: Some(Term { ends_at }) };
        let agent = Holder::Agent { agent: crate::agent_seats::AgentRef { agent_id: "bot".into(), label: "Bot".into() },
            term: Term { ends_at } };
        let none = BTreeMap::new();
        let only = |v: Vec<Holder>| Holders::Seats { seats: v };
        assert!(keeps_a_standing_holder(ChapterLead, &only(vec![termed.clone(), agent.clone()]), &none).is_err());
        assert!(keeps_a_standing_holder(ChapterLead, &only(vec![termed.clone(), h("b")]), &none).is_ok());
        assert!(keeps_a_standing_holder(Intake, &pair(None, None), &none).is_ok());
        // S1 doesn't seat either yet.
        assert!(check_holders(ChapterLead, &only(vec![h("b"), termed])).is_err());
        assert!(check_holders(ChapterLead, &only(vec![h("b"), agent])).is_err());
    }

    /// AC6 (h), second half.
    #[test]
    fn a_sole_lead_names_one_lead_alone_and_the_next_needs_the_new_one() {
        let mut ch = Ch::with_roles(&["a"], &["x", "y"]);
        ch.ok(ch.offer("ox", ChapterLead, Slot::Seat, "x", Outgoing::Stays, "a", AckVia::Link));
        ch.ok(ch.offer("oy", ChapterLead, Slot::Seat, "y", Outgoing::Stays, "a", AckVia::Link));
        ch.no(ch.offer("oz", ChapterLead, Slot::Seat, "y", Outgoing::Stays, "a", AckVia::Link));
        ch.no(confirmed("oy", "x", AckVia::Link));
        ch.ok(ch.accept("ox", "x", AckVia::Link));
        ch.no(ch.accept("oy", "y", AckVia::Link));
        ch.no(confirmed("oy", "a", AckVia::Link));
        ch.no(confirmed("oy", "y", AckVia::Link));
        ch.no(confirmed("oy", "x", AckVia::AgentLink));
        ch.ok(confirmed("oy", "x", AckVia::Link));
        ch.no(confirmed("oy", "x", AckVia::Link));
        ch.ok(ch.accept("oy", "y", AckVia::Link));
        assert_eq!(ch.leads(), ["a", "x", "y"]);
    }

    /// AC6 (j).
    #[test]
    fn an_assistant_cannot_name_accept_or_give_up_a_leads_place() {
        for via in [AckVia::AgentLink, AckVia::Operator] {
            let mut sole = Ch::with_roles(&["a"], &["x"]);
            sole.no(sole.offer("o", ChapterLead, Slot::Seat, "x", Outgoing::Stays, "a", via));
            sole.ok(sole.offer("o", ChapterLead, Slot::Seat, "x", Outgoing::Stays, "a", AckVia::Link));
            sole.no(sole.accept("o", "x", via));
            let mut two = Ch::with_roles(&["a", "b"], &["x"]);
            two.no(two.back(ChapterLead, "a", via));
            two.no(two.notice(ChapterLead, "a", via));
            two.no(two.offer("o", ChapterLead, Slot::Seat, "x", Outgoing::OffererExits, "a", via));
            // With a second lead to confirm, it may propose one that leaves its person's seat alone.
            assert!(check(&two.c, &two.offer("o", ChapterLead, Slot::Seat, "x", Outgoing::Stays, "a", via)).is_ok());
        }
    }

    /// The confirmer is carried, and closes the proposal: `RoleOffered` has its own arm in each of
    /// the second-hand helpers, whose catch-alls would drop it silently.
    #[test]
    fn a_confirmed_offer_carries_its_confirmer_and_closes_the_proposal() {
        let mut ch = Ch::with_roles(&["a", "b"], &["x"]);
        let offer = ch.offer("o", ChapterLead, Slot::Seat, "x", Outgoing::Stays, "a", AckVia::MemberAct);
        ch.ok(HubEvent::ChapterActProposed { proposal_id: "p1".into(), action: offer.kind().into(), sha256: act_digest(&offer),
            role: "chapter_lead".into(), by: "a".into(), via: AckVia::MemberAct, norm: "n".into(), link_digest: None });
        let by = |who: &str, via| with_second_hand(&offer, Some("p1".into()), Some((who.into(), via)));
        ch.no(by("a", AckVia::Link));
        ch.no(by("b", AckVia::AgentLink));
        ch.ok(by("b", AckVia::Link));
        assert_eq!(ch.c.role_offers["o"].confirmed_by.as_deref(), Some("b"));
        assert!(ch.c.act_proposals["p1"].closed.is_some());
        ch.ok(ch.accept("o", "x", AckVia::Link));
        assert_eq!(ch.leads(), ["a", "b", "x"]);
    }

    /// AC6 (g) for a seat under notice, and (l) for the operator.
    #[test]
    fn notice_ends_at_its_date_whether_or_not_it_was_swept() {
        let mut ch = Ch::with_roles(&["a", "b"], &["c"]);
        ch.ok(ch.notice(ChapterLead, "a", AckVia::Link));
        let held = ch.holding(ChapterLead);
        assert!(held.holds_at("a", Utc::now()));
        assert!(!held.holds_at("a", Utc::now() + chrono::Duration::days(31)));
        ch.ok(held_event(ChapterLead, seats(&["b", "c"]), RoleActor::Sovereign, AckVia::Operator, HoldBasis::SetBySovereign,
            Some(ch.holding(ChapterLead).index)));
        assert!(ch.holding(ChapterLead).notices.is_empty());
        ch.no(held_event(ChapterLead, seats(&[]), RoleActor::Sovereign, AckVia::Operator, HoldBasis::SetBySovereign,
            Some(ch.holding(ChapterLead).index)));
        ch.no(held_event(ChapterLead, seats(&["b"]), RoleActor::Party("b".into()), AckVia::Link, HoldBasis::SetBySovereign,
            Some(ch.holding(ChapterLead).index)));
        ch.no(held_event(ChapterLead, seats(&["b"]), RoleActor::Sovereign, AckVia::Operator, HoldBasis::Migrated, None));
    }

    #[test]
    fn a_contact_who_joins_keeps_their_place_their_notice_and_their_offer() {
        let mut ch = Ch::with_roles(&["a", "b"], &["c"]);
        ch.ok(ch.notice(ChapterLead, "a", AckVia::Link));
        ch.ok(ch.offer("o", Intake, Slot::Primary, "c", Outgoing::Out, "a", AckVia::Link));
        crate::chapter::rebind(&mut ch.c, "a", "A");
        crate::chapter::rebind(&mut ch.c, "c", "C");
        assert_eq!(ch.leads(), ["A", "b"]);
        assert!(ch.holding(ChapterLead).notices.contains_key("A"));
        ch.ok(ch.accept("o", "C", AckVia::Link));
        assert!(ch.holding(Intake).holders.holds("C"));
        // Two ids, one person: one seat.
        crate::chapter::rebind(&mut ch.c, "b", "A");
        assert_eq!(ch.leads(), ["A"]);
        // `b` was the standing lead, so the merged person is too: A's notice does not survive.
        assert!(ch.holding(ChapterLead).notices.is_empty());
        assert_eq!(ch.holding(ChapterLead).standing().len(), 1);
    }

    /// The reverse merge: the id under notice is the one that moves onto the standing id.
    #[test]
    fn merging_onto_a_standing_lead_does_not_put_them_under_notice() {
        let mut ch = Ch::with_roles(&["a", "A"], &["c"]);
        ch.ok(ch.notice(ChapterLead, "a", AckVia::Link));
        crate::chapter::rebind(&mut ch.c, "a", "A");
        assert_eq!(ch.leads(), ["A"]);
        assert!(ch.holding(ChapterLead).notices.is_empty());
        assert_eq!(ch.holding(ChapterLead).standing().len(), 1);
    }

    /// Both ids gave notice: the merged person is still leaving, and the third lead still stands.
    #[test]
    fn merging_two_ids_that_both_gave_notice_keeps_the_notice() {
        let mut ch = Ch::with_roles(&["a", "A", "d"], &["c"]);
        ch.ok(ch.notice(ChapterLead, "a", AckVia::Link));
        ch.ok(ch.notice(ChapterLead, "A", AckVia::Link));
        crate::chapter::rebind(&mut ch.c, "a", "A");
        assert_eq!(ch.leads(), ["A", "d"]);
        assert!(ch.holding(ChapterLead).notices.contains_key("A"));
        assert_eq!(ch.holding(ChapterLead).standing().len(), 1);
    }

    #[test]
    fn the_events_survive_the_wire() {
        let ch = Ch::with_roles(&["a", "b"], &["c"]);
        for e in [
            held_event(ChapterLead, seats(&["a"]), RoleActor::Sovereign, AckVia::Operator, HoldBasis::Migrated, None),
            held_event(Intake, pair(Some("a"), None), RoleActor::Party("a".into()), AckVia::Link,
                HoldBasis::Accepted { offer_id: "o".into() }, Some(3)),
            ch.offer("o", Intake, Slot::Primary, "c", Outgoing::ToBackup, "a", AckVia::Session),
            ch.notice(ChapterLead, "a", AckVia::Link), confirmed("o", "b", AckVia::Link), answered("o", OfferAnswer::Lapsed, None),
        ] {
            let json = serde_json::to_string(&e).unwrap();
            let back: HubEvent = serde_json::from_str(&json).unwrap();
            assert_eq!(serde_json::to_string(&back).unwrap(), json);
        }
    }
}
