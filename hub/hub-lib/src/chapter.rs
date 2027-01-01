// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Metalinxx Inc.

//! The chapter layer (`hub/docs/PRD_CHAPTER_PRODUCT.md`, from PRD_MEMBER_WEBSITE_FIRST_USER §5b):
//! committees, events with a checklist, and requests that arrived at the chapter's address.
//!
//! It adds no new kind of obligation. Every job is a commitment (K1–K5), so owner, backup,
//! silence that escalates, nudges and answer links all work unchanged. This layer adds the three
//! things a volunteer group needs on top:
//!
//! - **committees**: who leads, who is in, which one watches the chapter inbox. Leads may be
//!   contacts (people with no key), so a co-lead who never installs anything still receives the
//!   last step of every escalation.
//! - **events**: a name, a date, an owner and a backup, with checklist items as commitments in the
//!   event's group.
//! - **requests**: an inbound email became a commitment for the inbox committee; passing it to
//!   another committee ends that commitment (`withdrawn`) and opens one there, so the record reads
//!   as what happened.
//!
//! As in K1, no contact detail reaches the ledger (C3): parties are opaque ids, and the sender of
//! an inbound email lives in the operator's intake file beside the contact book, erasable.

use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::chapter_page::{is_digest, AgentOutcome, PagePart, PageVia, NOTHING_PUBLISHED, PAGE_AGENT, PAGE_MAINTAINER};
use crate::commitments::{AckVia, PartyRef};
use crate::events::HubEvent;

pub const MAX_COMMITTEE_NAME_LEN: usize = 48;
pub const MAX_PURPOSE_LEN: usize = 200;
pub const MAX_LEADS: usize = 4;
pub const MAX_MEMBERS: usize = 60;
pub const MAX_EVENT_TITLE_LEN: usize = 80;
/// What a lead calls the assistant they appointed ("Claude", "my ChatGPT").
pub const MAX_MAINTAINER_LABEL_LEN: usize = 40;
/// A chapter's own event checklist: how many steps, and how long each part of one may be.
pub const MAX_CHECKLIST_STEPS: usize = 40;
pub const MAX_STEP_ID_LEN: usize = 32;
pub const MAX_STEP_LABEL_LEN: usize = 40;
pub const MAX_STEP_TEAM_LEN: usize = 40;
/// A step's `audience` names 1 to this many roles.
pub const MAX_STEP_AUDIENCE: usize = 8;
/// The longest role id an `audience` may name.
pub const MAX_AUDIENCE_ROLE_LEN: usize = 32;
/// How far from its event a step may be due: up to a year before, or up to 60 days after.
pub const STEP_DAYS_BEFORE: std::ops::RangeInclusive<i64> = -60..=365;
/// The `leads_role` a chapter commitment carries: its committee's leads are the last step.
pub const COMMITTEE_PREFIX: &str = "committee:";
/// `group` values on `CommitmentOpened`.
pub const EVENT_GROUP_PREFIX: &str = "event:";
pub const REQUEST_GROUP_PREFIX: &str = "request:";
/// A committee plan's milestones: commitments whose `group` is `plan:<committee_id>:<period>`.
pub const PLAN_GROUP_PREFIX: &str = "plan:";
pub const MAX_GOAL_LEN: usize = 280;
pub const MAX_NEED_LEN: usize = 200;
/// Open needs a committee may have at once. A list longer than this stops being read.
pub const MAX_OPEN_NEEDS: usize = 12;
pub const MAX_CLIENT_NAME_LEN: usize = 60;
pub const MAX_CLIENT_URLS: usize = 5;

/// A web origin: a scheme, a host and an optional port, and nothing after. `https` anywhere;
/// `http` only for this machine, so a front end can be built locally.
pub fn valid_origin(origin: &str) -> bool {
    let (scheme, rest) = match origin.split_once("://") {
        Some(p) => p,
        None => return false,
    };
    if rest.is_empty() || rest.len() > 200 || rest.contains(['/', '?', '#', '@', ' ']) || rest.chars().any(char::is_control) {
        return false;
    }
    let host = rest.rsplit_once(':').filter(|(_, port)| !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()))
        .map_or(rest, |(h, _)| h);
    match scheme {
        "https" => !host.is_empty(),
        "http" => host == "localhost" || host == "127.0.0.1",
        _ => false,
    }
}

/// A redirect address: an origin plus a path, with no fragment. Matched exactly when used.
pub fn valid_redirect(uri: &str) -> bool {
    if uri.len() > 300 || uri.contains(['#', ' ']) || uri.chars().any(char::is_control) {
        return false;
    }
    let Some((scheme, rest)) = uri.split_once("://") else { return false };
    let authority = rest.split(['/', '?']).next().unwrap_or("");
    valid_origin(&format!("{scheme}://{authority}"))
}

/// How long an act waits for a second hand before it can no longer be confirmed.
pub const ACT_PROPOSAL_TTL_DAYS: i64 = 7;
/// The acts that can wait for a second hand: each carries `proposal_id` and `confirmed_by`.
pub const SECOND_HAND_ACTIONS: [&str; 6] = ["committee_plan_set", "committee_need_posted", "committee_need_closed",
    "chapter_broadcast_sent", "role_offered", "chapter_checklist_set"];

/// The proposal an act carries out, and who confirmed it, when it waited for a second hand.
pub fn second_hand_of(event: &HubEvent) -> Option<(&Option<String>, &Option<String>)> {
    match event {
        HubEvent::CommitteePlanSet { proposal_id, confirmed_by, .. }
        | HubEvent::CommitteeNeedPosted { proposal_id, confirmed_by, .. }
        | HubEvent::CommitteeNeedClosed { proposal_id, confirmed_by, .. }
        | HubEvent::RoleOffered { proposal_id, confirmed_by, .. }
        | HubEvent::ChapterBroadcastSent { proposal_id, confirmed_by, .. }
        | HubEvent::ChapterChecklistSet { proposal_id, confirmed_by, .. } => Some((proposal_id, confirmed_by)),
        _ => None,
    }
}

fn confirmed_via_of(event: &HubEvent) -> Option<AckVia> {
    match event {
        HubEvent::CommitteePlanSet { confirmed_via, .. }
        | HubEvent::CommitteeNeedPosted { confirmed_via, .. }
        | HubEvent::CommitteeNeedClosed { confirmed_via, .. }
        | HubEvent::RoleOffered { confirmed_via, .. }
        | HubEvent::ChapterBroadcastSent { confirmed_via, .. }
        | HubEvent::ChapterChecklistSet { confirmed_via, .. } => *confirmed_via,
        _ => None,
    }
}

/// `event` with its second-hand fields set (to confirm it: the proposal, who confirms, and
/// what they showed) or cleared (to name what waits).
pub fn with_second_hand(event: &HubEvent, proposal: Option<String>, confirmer: Option<(String, AckVia)>) -> HubEvent {
    let mut e = event.clone();
    match &mut e {
        HubEvent::CommitteePlanSet { proposal_id, confirmed_by, confirmed_via, .. }
        | HubEvent::CommitteeNeedPosted { proposal_id, confirmed_by, confirmed_via, .. }
        | HubEvent::CommitteeNeedClosed { proposal_id, confirmed_by, confirmed_via, .. }
        | HubEvent::RoleOffered { proposal_id, confirmed_by, confirmed_via, .. }
        | HubEvent::ChapterBroadcastSent { proposal_id, confirmed_by, confirmed_via, .. }
        | HubEvent::ChapterChecklistSet { proposal_id, confirmed_by, confirmed_via, .. } => {
            *proposal_id = proposal;
            *confirmed_via = confirmer.as_ref().map(|c| c.1);
            *confirmed_by = confirmer.map(|c| c.0);
        }
        _ => {}
    }
    e
}

/// The digest that names an act while it waits: SHA-256 of the act as it would be recorded
/// with no second hand. A confirmation must carry out exactly that act.
pub fn act_digest(event: &HubEvent) -> String {
    let bare = with_second_hand(event, None, None);
    let bytes = serde_json::to_vec(&bare).expect("an event serializes");
    format!("sha256:{}", web4_core::crypto::sha256_hex(&bytes))
}

pub fn committee_role(committee_id: &str) -> String {
    format!("{COMMITTEE_PREFIX}{committee_id}")
}

pub fn committee_of_role(leads_role: &str) -> Option<&str> {
    leads_role.strip_prefix(COMMITTEE_PREFIX)
}

pub fn event_group(event_id: &str) -> String {
    format!("{EVENT_GROUP_PREFIX}{event_id}")
}

pub fn plan_group(committee_id: &str, period: &str) -> String {
    format!("{PLAN_GROUP_PREFIX}{committee_id}:{period}")
}

/// The committee and period a milestone's group names.
pub fn plan_of_group(group: &str) -> Option<(&str, &str)> {
    group.strip_prefix(PLAN_GROUP_PREFIX)?.rsplit_once(':')
}

/// A period reads as a year and a quarter: "2027-Q1".
pub fn valid_period(period: &str) -> bool {
    let b = period.as_bytes();
    b.len() == 7 && b[..4].iter().all(u8::is_ascii_digit) && &b[4..6] == b"-Q" && (b'1'..=b'4').contains(&b[6])
}

/// The quarter a date falls in, as a period.
pub fn period_of(date: chrono::NaiveDate) -> String {
    use chrono::Datelike;
    format!("{}-Q{}", date.year(), (date.month0() / 3) + 1)
}

/// The period after this one.
pub fn next_period(period: &str) -> Option<String> {
    if !valid_period(period) {
        return None;
    }
    let (year, q) = (period[..4].parse::<i32>().ok()?, period[6..].parse::<u32>().ok()?);
    Some(if q == 4 { format!("{}-Q1", year + 1) } else { format!("{year}-Q{}", q + 1) })
}

/// The channel of a request a chapter person sent with a committee's Contact button (R8).
pub const MESSAGE_CHANNEL: &str = "member";

pub fn request_group(request_id: &str) -> String {
    format!("{REQUEST_GROUP_PREFIX}{request_id}")
}

#[derive(Clone, Debug, Serialize)]
pub struct Committee {
    pub committee_id: String,
    pub name: String,
    pub purpose: String,
    pub leads: Vec<PartyRef>,
    pub members: Vec<PartyRef>,
    /// This committee answers the chapter's address: new requests start here.
    pub inbox: bool,
    pub retired: bool,
    pub set_at: DateTime<Utc>,
    pub index: u64,
}

impl Committee {
    /// Leads first, then members, each once.
    pub fn people(&self) -> Vec<PartyRef> {
        let mut out: Vec<PartyRef> = Vec::new();
        for p in self.leads.iter().chain(self.members.iter()) {
            if !out.iter().any(|q| q.party_id == p.party_id) {
                out.push(p.clone());
            }
        }
        out
    }

    pub fn is_lead(&self, party_id: &str) -> bool {
        self.leads.iter().any(|p| p.party_id == party_id)
    }

    pub fn includes(&self, party_id: &str) -> bool {
        self.is_lead(party_id) || self.members.iter().any(|p| p.party_id == party_id)
    }

    /// Who a new request or a passed one goes to: the first two people, leads first. A committee
    /// with one person has no backup, and cannot take requests until it has two.
    pub fn intake_pair(&self) -> Option<(PartyRef, PartyRef)> {
        let people = self.people();
        match people.as_slice() {
            [a, b, ..] => Some((a.clone(), b.clone())),
            _ => None,
        }
    }
}

/// A committee's plan for one quarter.
#[derive(Clone, Debug, Serialize)]
pub struct Plan {
    pub committee_id: String,
    pub period: String,
    pub goal: String,
    pub by: String,
    pub via: AckVia,
    pub set_at: DateTime<Utc>,
    pub index: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NeedOutcome {
    Filled,
    Withdrawn,
}

#[derive(Clone, Debug, Serialize)]
pub struct Offer {
    pub by: String,
    pub via: AckVia,
    pub at: DateTime<Utc>,
    pub index: u64,
}

#[derive(Clone, Debug, Serialize)]
pub struct NeedClosed {
    pub outcome: NeedOutcome,
    pub by: String,
    pub at: DateTime<Utc>,
    pub index: u64,
}

/// Something a committee asked for.
#[derive(Clone, Debug, Serialize)]
pub struct Need {
    pub need_id: String,
    pub committee_id: String,
    pub text: String,
    pub public: bool,
    pub by: String,
    pub via: AckVia,
    pub posted_at: DateTime<Utc>,
    pub index: u64,
    pub offers: Vec<Offer>,
    pub closed: Option<NeedClosed>,
}

impl Need {
    pub fn is_open(&self) -> bool {
        self.closed.is_none()
    }
}

/// A front end the operator registered.
#[derive(Clone, Debug, Serialize)]
pub struct Client {
    pub client_id: String,
    pub name: String,
    pub redirect_uris: Vec<String>,
    pub origins: Vec<String>,
    /// The public key it signs its reports with, if the operator gave it one.
    pub report_key: Option<String>,
    pub revoked: bool,
    pub at: DateTime<Utc>,
    pub index: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ActProposalEnd {
    Confirmed,
    Discarded,
}

#[derive(Clone, Debug, Serialize)]
pub struct ActProposalClosed {
    pub how: ActProposalEnd,
    pub by: String,
    pub at: DateTime<Utc>,
    pub index: u64,
}

/// An act the chapter's law sent to a second person.
#[derive(Clone, Debug, Serialize)]
pub struct ActProposal {
    pub proposal_id: String,
    pub action: String,
    pub sha256: String,
    pub role: String,
    pub by: String,
    pub via: AckVia,
    pub norm: String,
    pub at: DateTime<Utc>,
    pub index: u64,
    pub closed: Option<ActProposalClosed>,
}

impl ActProposal {
    /// Still waiting, and young enough to be confirmed.
    pub fn is_waiting(&self, now: DateTime<Utc>) -> bool {
        self.closed.is_none() && now < self.at + chrono::Duration::days(ACT_PROPOSAL_TTL_DAYS)
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct ClosedBy {
    pub by: String,
    pub via: AckVia,
    pub at: DateTime<Utc>,
    pub index: u64,
}

/// What a broadcast carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BroadcastKind {
    /// An upcoming event, to people who asked to hear about events.
    Announcement,
    /// A published recap, to people who asked for recaps.
    Recap,
    /// New details for an event that was already announced, to the people announcements go to.
    Correction,
}

/// A public part of an event, by the digest of its words: its listing, or its recap.
#[derive(Clone, Debug, Serialize)]
pub struct PublicPart {
    pub sha256: String,
    pub by: String,
    pub at: DateTime<Utc>,
    pub index: u64,
}

#[derive(Clone, Debug, Serialize)]
pub struct Broadcast {
    pub broadcast_id: String,
    pub kind: BroadcastKind,
    pub event_id: String,
    /// The digest of the listing or recap it sends.
    pub content_sha256: String,
    pub audience_count: u32,
    pub by: String,
    pub at: DateTime<Utc>,
    pub index: u64,
}

#[derive(Clone, Debug, Serialize)]
pub struct ChapterEvent {
    pub event_id: String,
    pub title: String,
    pub starts_at: DateTime<Utc>,
    pub committee_id: String,
    pub owner: PartyRef,
    pub backup: PartyRef,
    pub planned_by: String,
    pub via: AckVia,
    pub planned_at: DateTime<Utc>,
    pub index: u64,
    pub closed: Option<ClosedBy>,
    /// Every change of date, oldest first. `starts_at` is already the last one's.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub moves: Vec<EventMove>,
    /// On the chapter's front door, with these public details.
    pub listing: Option<PublicPart>,
    /// Its published recap.
    pub recap: Option<PublicPart>,
}

impl ChapterEvent {
    /// Whether the event was moved after entry `index`, even if it was moved back. An agreement to
    /// send its date that was still waiting then has to be asked for again.
    pub fn moved_since(&self, index: u64) -> bool {
        self.moves.last().is_some_and(|m| m.index > index)
    }

    /// The date it had at entry `index`: what a message sent then said.
    pub fn date_at(&self, index: u64) -> DateTime<Utc> {
        self.moves.iter().find(|m| m.index > index).map_or(self.starts_at, |m| m.from)
    }
}

/// One step of a chapter's event checklist. Planning an event opens one commitment per step it
/// includes, due `days_before` days before the event (a negative number is after it). `team`
/// names the committee that owns the step by part of its name ("marketing"); absent, the step
/// stays with the event's owner and backup. An `optional` step is included only when the person
/// planning the event asks for it. `audience`, when present, names the roles that may see the
/// step's jobs, by exact role id (never by part of a name, as `team` is: a match that widens who
/// may see fails the wrong way). It is stored and returned; enforcing it comes with role-scoped
/// visibility (PRD_JOINED_SITE_ROLE_SCOPED_VISIBILITY R5, S3). Absent, the default applies.
/// An id is checked for its form here, not against the chapter's roles: the roles a step names
/// (`partnership`, `lead-support`) are committee sub-roles, and no registry of them exists until
/// S7. A lead may set the checklist before seating those roles. Refusing an id that names no role
/// is S3's job, when an event is planned from the checklist, before any job opens (R5).
/// `skippable` marks a step whose job may be skipped, as a recorded act, rather than done. It is
/// stored and returned; the Skip action itself comes in a later slice.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChecklistStep {
    pub id: String,
    pub label: String,
    pub days_before: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub team: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub optional: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audience: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub skippable: bool,
}

/// The checklist a chapter lead set, as the ledger left it.
#[derive(Clone, Debug, Serialize)]
pub struct Checklist {
    pub steps: Vec<ChecklistStep>,
    pub by: String,
    pub via: AckVia,
    pub set_at: DateTime<Utc>,
    pub index: u64,
}

fn valid_step_id(id: &str) -> bool {
    (1..=MAX_STEP_ID_LEN).contains(&id.len())
        && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

fn valid_audience_role(role: &str) -> bool {
    (1..=MAX_AUDIENCE_ROLE_LEN).contains(&role.len())
        && role.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// A step's audience: 1 to [`MAX_STEP_AUDIENCE`] role ids, each named once. An empty list is
/// refused rather than read as "nobody" or "the default".
fn check_audience(step_id: &str, audience: &[String]) -> Result<(), Refusal> {
    if audience.is_empty() || audience.len() > MAX_STEP_AUDIENCE {
        return Err(Refusal::Invalid(format!("the audience of step {step_id} names 1 to {MAX_STEP_AUDIENCE} roles")));
    }
    let mut seen = std::collections::BTreeSet::new();
    for role in audience {
        if !valid_audience_role(role) {
            return Err(Refusal::Invalid(format!(
                "step {step_id}: audience role \"{}\" must be 1 to {MAX_AUDIENCE_ROLE_LEN} of a-z, 0-9 and -",
                role.chars().take(40).collect::<String>())));
        }
        if !seen.insert(role.as_str()) {
            return Err(Refusal::Invalid(format!("step {step_id}: audience role \"{role}\" is named twice")));
        }
    }
    Ok(())
}

/// The checks a checklist must pass, whoever sets it.
pub fn check_checklist(steps: &[ChecklistStep]) -> Result<(), Refusal> {
    if steps.is_empty() || steps.len() > MAX_CHECKLIST_STEPS {
        return Err(Refusal::Invalid(format!("a checklist has 1 to {MAX_CHECKLIST_STEPS} steps")));
    }
    let mut seen = std::collections::BTreeSet::new();
    let mut labels = std::collections::BTreeSet::new();
    for st in steps {
        if !valid_step_id(&st.id) {
            return Err(Refusal::Invalid(format!(
                "step id \"{}\" must be 1 to {MAX_STEP_ID_LEN} of a-z, 0-9 and -", st.id.chars().take(40).collect::<String>())));
        }
        if !seen.insert(st.id.as_str()) {
            return Err(Refusal::Invalid(format!("step id \"{}\" is used twice", st.id)));
        }
        plain(&st.label, MAX_STEP_LABEL_LEN, &format!("the label of step {}", st.id))?;
        if st.label.trim() != st.label {
            return Err(Refusal::Invalid(format!("the label of step {} has spaces at its ends", st.id)));
        }
        // The label is how a move finds the step again (the item title ends with it), so two steps
        // with one label would both be re-aimed by the first one's days_before.
        if !labels.insert(st.label.to_lowercase()) {
            return Err(Refusal::Invalid(format!("the label of step {} is used by another step", st.id)));
        }
        if !STEP_DAYS_BEFORE.contains(&st.days_before) {
            return Err(Refusal::Invalid(format!("step {}: days_before is {} to {}", st.id,
                STEP_DAYS_BEFORE.start(), STEP_DAYS_BEFORE.end())));
        }
        if let Some(team) = &st.team {
            plain(team, MAX_STEP_TEAM_LEN, &format!("the team of step {}", st.id))?;
        }
        if let Some(audience) = &st.audience {
            check_audience(&st.id, audience)?;
        }
    }
    if steps.iter().all(|st| st.optional) {
        return Err(Refusal::Invalid("a checklist needs at least one step that isn't optional".into()));
    }
    Ok(())
}

/// One change of an event's date.
#[derive(Clone, Debug, Serialize)]
pub struct EventMove {
    pub from: DateTime<Utc>,
    pub to: DateTime<Utc>,
    pub by: String,
    pub via: AckVia,
    pub at: DateTime<Utc>,
    pub index: u64,
}

/// The date an open checklist item aims for once its event has moved, and how long its owner has
/// before silence sends it to the backup.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemDate {
    pub commitment_id: String,
    pub target_at: DateTime<Utc>,
    pub window_hours: u32,
}

#[derive(Clone, Debug, Serialize)]
pub struct Pass {
    pub index: u64,
    pub from_committee_id: String,
    pub to_committee_id: String,
    pub to_commitment_id: String,
    pub by: String,
    pub via: AckVia,
    pub at: DateTime<Utc>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Request {
    pub request_id: String,
    /// Where it is now: the committee and the commitment that currently carry it.
    pub committee_id: String,
    pub commitment_id: String,
    pub channel: String,
    pub received_at: DateTime<Utc>,
    pub index: u64,
    pub passes: Vec<Pass>,
    /// Who sent it, when a chapter person did, with a committee's Contact button: the requester.
    /// `None` for an email, whose sender stays in the intake file (C3).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    /// It was addressed to the chapter leads, not to a committee.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub to_leads: bool,
}

/// A page maintainer: a role a chapter lead filled with their own AI assistant
/// (`hub/docs/PRD_CHAPTER_FRONT_PAGE.md`).
#[derive(Clone, Debug, Serialize)]
pub struct Maintainer {
    pub maintainer_id: String,
    pub role: String,
    pub label: String,
    pub appointed_by: String,
    pub expires_at: DateTime<Utc>,
    pub appointed_at: DateTime<Utc>,
    pub index: u64,
    pub revoked: Option<ClosedBy>,
}

/// One version of a front-page part, as the ledger records it.
#[derive(Clone, Debug, Serialize)]
pub struct PageVersion {
    pub part: PagePart,
    pub sha256: String,
    pub by: String,
    pub via: PageVia,
    pub maintainer_id: Option<String>,
    /// The proposal this published, if a lead published an assistant's waiting change.
    pub proposal_id: Option<String>,
    /// An undo: it takes the version before it off the stack instead of adding one.
    pub undo: bool,
    pub at: DateTime<Utc>,
    pub index: u64,
}

/// An assistant's change the chapter's law sent to a co-lead. A lead publishes or discards it by
/// its id, so what they approve is exactly what they saw.
#[derive(Clone, Debug, Serialize)]
pub struct Proposal {
    pub proposal_id: String,
    pub part: PagePart,
    pub sha256: String,
    pub by: String,
    pub maintainer_id: String,
    pub norm: String,
    pub at: DateTime<Utc>,
    pub index: u64,
    pub closed: Option<ProposalClosed>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ProposalEnd {
    /// A lead published it (or the page came to say the same thing another way).
    Published,
    /// A lead discarded it.
    Discarded,
    /// The same assistant proposed something newer for the same part.
    Replaced,
}

/// One ask to the chapter's own assistant (`hub/docs/PRD_CHAPTER_PAGE_AGENT.md`), and its answer
/// once it has one. The words are off the ledger, by digest.
#[derive(Clone, Debug, Serialize)]
pub struct AgentAsk {
    pub request_id: String,
    pub maintainer_id: String,
    /// The lead who asked, answerable for what comes of it.
    pub by: String,
    pub sha256: String,
    pub at: DateTime<Utc>,
    pub index: u64,
    pub answer: Option<AgentAnswer>,
}

#[derive(Clone, Debug, Serialize)]
pub struct AgentAnswer {
    pub outcome: AgentOutcome,
    pub reply_sha256: Option<String>,
    pub proposal_ids: Vec<String>,
    /// What the runner said it ran. Claimed, not verified.
    pub runner: Option<String>,
    pub at: DateTime<Utc>,
    pub index: u64,
}

#[derive(Clone, Debug, Serialize)]
pub struct ProposalClosed {
    pub how: ProposalEnd,
    pub at: DateTime<Utc>,
    pub index: u64,
}

/// The chapter as the ledger leaves it. Folded by [`fold`] from `HubState::apply`.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Chapter {
    pub committees: BTreeMap<String, Committee>,
    pub events: BTreeMap<String, ChapterEvent>,
    pub requests: BTreeMap<String, Request>,
    pub maintainers: BTreeMap<String, Maintainer>,
    /// Every version of the front page and of the brief, oldest first, undos included.
    pub page_versions: Vec<PageVersion>,
    /// Every proposal ever made, open or closed, by id.
    pub proposals: BTreeMap<String, Proposal>,
    /// Every ask to the chapter's own assistant, answered or not, by request id.
    pub asks: BTreeMap<String, AgentAsk>,
    /// Committee plans, keyed `<committee_id>:<period>` (the plan's group without its prefix).
    pub plans: BTreeMap<String, Plan>,
    /// Every need ever posted, open or closed, by id.
    pub needs: BTreeMap<String, Need>,
    /// Every act that waited for a second hand, by proposal id.
    pub act_proposals: BTreeMap<String, ActProposal>,
    /// Every client ever registered, live or revoked, by id.
    pub clients: BTreeMap<String, Client>,
    /// What clients say happened on their side. Shared, because every request clones the
    /// projection and this is the one part of it that grows with a client's traffic. Left out of
    /// the serialized state: it is the clients' claims, read from its own operator route.
    #[serde(skip)]
    pub reports: std::sync::Arc<crate::client_reports::Reports>,
    /// Each person's credential epoch. Absent is zero.
    pub epochs: BTreeMap<String, u64>,
    /// People who joined from the front page: they receive, and cannot act.
    pub citizens: std::collections::BTreeSet<String>,
    /// Every broadcast sent, by id.
    pub broadcasts: BTreeMap<String, Broadcast>,
    /// Who holds each chapter role. Empty until the roles are set up (`chapter_roles`).
    pub roles: BTreeMap<crate::chapter_roles::ChapterRole, crate::chapter_roles::Holding>,
    /// Every place ever offered, open or answered, by offer id.
    pub role_offers: BTreeMap<String, crate::chapter_roles::RoleOffer>,
    /// Every agent ever given a seat in a role, open or ended, by seat id (`agent_seats`).
    pub agent_seats: BTreeMap<String, crate::agent_seats::AgentSeat>,
    /// Every email that was set aside, by its digest (`intake_filter`).
    pub filtered: BTreeMap<String, crate::intake_filter::FilteredRecord>,
    /// The chapter's own event checklist, the last one a chapter lead set. `None`: never set, and
    /// the hub's built-in checklist applies.
    pub checklist: Option<Checklist>,
}

impl Chapter {
    pub fn live_committees(&self) -> impl Iterator<Item = &Committee> {
        self.committees.values().filter(|c| !c.retired)
    }

    pub fn inbox(&self) -> Option<&Committee> {
        self.live_committees().find(|c| c.inbox)
    }

    /// The date this broadcast gave its event is the event's date now, and nothing sent to the
    /// list since gave another. A move that was undone before the list heard of it changes nothing.
    pub fn date_stands(&self, e: &ChapterEvent, b: &Broadcast) -> bool {
        self.broadcasts.values()
            .filter(|x| x.event_id == e.event_id && x.kind != BroadcastKind::Recap && x.index >= b.index)
            .all(|x| e.date_at(x.index) == e.starts_at)
    }

    /// A registered client that hasn't been revoked.
    pub fn live_client(&self, client_id: &str) -> Option<&Client> {
        self.clients.get(client_id).filter(|c| !c.revoked)
    }

    /// The report a client already sent under this id, if it did.
    pub fn report(&self, client_id: &str, external_id: &str) -> Option<&crate::client_reports::ReportRecord> {
        self.reports.get(client_id)?.get(external_id)
    }

    /// Whether pages on `origin` may call the contract from a browser: a live client names it.
    pub fn origin_allowed(&self, origin: &str) -> bool {
        self.clients.values().any(|c| !c.revoked && c.origins.iter().any(|o| o == origin))
    }

    /// A person's credential epoch: the number of times they have signed out everywhere.
    pub fn epoch(&self, party_id: &str) -> u64 {
        self.epochs.get(party_id).copied().unwrap_or(0)
    }

    /// A committee's plan for a period, if it has set one.
    pub fn plan(&self, committee_id: &str, period: &str) -> Option<&Plan> {
        self.plans.get(&format!("{committee_id}:{period}"))
    }

    /// A committee's open needs, oldest first.
    pub fn open_needs<'a>(&'a self, committee_id: &'a str) -> impl Iterator<Item = &'a Need> + 'a {
        let mut v: Vec<&Need> = self.needs.values()
            .filter(move |n| n.committee_id == committee_id && n.is_open()).collect();
        v.sort_by_key(|n| n.index);
        v.into_iter()
    }

    /// The request a commitment currently carries, if any.
    pub fn request_of_commitment(&self, commitment_id: &str) -> Option<&Request> {
        self.requests.values().find(|r| r.commitment_id == commitment_id)
    }

    /// Every committee this party leads.
    pub fn led_by<'a>(&'a self, party_id: &'a str) -> impl Iterator<Item = &'a Committee> + 'a {
        self.live_committees().filter(move |c| c.is_lead(party_id))
    }

    /// Whether this party is in the chapter at all: on a live committee, or holding a role.
    pub fn knows(&self, party_id: &str) -> bool {
        self.live_committees().any(|c| c.includes(party_id)) || self.roles.values().any(|h| h.holders.holds(party_id))
    }

    /// The versions of one front-page part, oldest first.
    pub fn versions(&self, part: PagePart) -> impl Iterator<Item = &PageVersion> {
        self.page_versions.iter().filter(move |v| v.part == part)
    }

    /// The versions of a part still standing, oldest first: each set adds one, each undo takes
    /// the top one off. The top is the version in force.
    pub fn stack(&self, part: PagePart) -> Vec<&PageVersion> {
        let mut stack = Vec::new();
        for v in self.versions(part) {
            if v.undo {
                stack.pop();
            } else {
                stack.push(v);
            }
        }
        stack
    }

    /// The version of a part in force now. `None` when nothing was ever published, or an undo
    /// took the page back to before the first one.
    pub fn current(&self, part: PagePart) -> Option<&PageVersion> {
        self.stack(part).last().copied()
    }

    /// Where an undo of `part` would go: `None` when there's nothing to undo, `Some(None)` back
    /// to nothing published, `Some(Some(v))` back to version `v`.
    pub fn undo_target(&self, part: PagePart) -> Option<Option<&PageVersion>> {
        let stack = self.stack(part);
        match stack.len() {
            0 => None,
            n => Some(n.checked_sub(2).map(|i| stack[i])),
        }
    }

    /// Proposals still waiting for a lead, oldest first.
    pub fn open_proposals(&self) -> Vec<&Proposal> {
        let mut v: Vec<&Proposal> = self.proposals.values().filter(|p| p.closed.is_none()).collect();
        v.sort_by_key(|p| p.index);
        v
    }

    /// A maintainer that has not been stopped. Expiry and whether its lead still leads are the
    /// caller's checks, at the time of the act.
    /// Asks the chapter's assistant hasn't answered yet, oldest first.
    pub fn open_asks(&self) -> Vec<&AgentAsk> {
        let mut v: Vec<&AgentAsk> = self.asks.values().filter(|a| a.answer.is_none()).collect();
        v.sort_by_key(|a| a.index);
        v
    }

    /// Asks, newest first.
    pub fn recent_asks(&self) -> Vec<&AgentAsk> {
        let mut v: Vec<&AgentAsk> = self.asks.values().collect();
        v.sort_by_key(|a| std::cmp::Reverse(a.index));
        v
    }

    pub fn live_maintainer(&self, maintainer_id: &str) -> Option<&Maintainer> {
        self.maintainers.get(maintainer_id).filter(|m| m.revoked.is_none())
    }
}

/// Why a chapter write was refused. Checked before anything is witnessed, under the same lock as
/// commitments.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    Unknown(String),
    Invalid(String),
    Conflict(String),
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Refusal::Unknown(m) | Refusal::Invalid(m) | Refusal::Conflict(m) => f.write_str(m),
        }
    }
}

fn plain(s: &str, max: usize, field: &str) -> Result<(), Refusal> {
    let t = s.trim();
    if t.is_empty() {
        return Err(Refusal::Invalid(format!("{field} is empty")));
    }
    if t.chars().count() > max || t.chars().any(char::is_control) {
        return Err(Refusal::Invalid(format!("{field} is at most {max} characters on one line")));
    }
    Ok(())
}

fn distinct(parties: &[PartyRef]) -> bool {
    // Within one list. A lead who is also listed as a member is fine: `people()` dedups.
    let mut ids: Vec<&str> = parties.iter().map(|p| p.party_id.as_str()).collect();
    ids.sort();
    let n = ids.len();
    ids.dedup();
    ids.len() == n
}

fn live_committee<'a>(chapter: &'a Chapter, id: &str) -> Result<&'a Committee, Refusal> {
    match chapter.committees.get(id) {
        Some(c) if !c.retired => Ok(c),
        Some(c) => Err(Refusal::Invalid(format!("the {} committee is retired", c.name))),
        None => Err(Refusal::Unknown(format!("no committee {id}"))),
    }
}

/// The checks a chapter event must pass against the projection it would extend. Whether a party
/// exists (member or contact) is the caller's check, as in K1.
pub fn check(chapter: &Chapter, event: &HubEvent) -> Result<(), Refusal> {
    // An act that carries out a proposal: it must be that proposal's exact act, still open, and
    // confirmed by someone other than whoever proposed it.
    if let Some((Some(pid), confirmer)) = second_hand_of(event) {
        let p = chapter.act_proposals.get(pid).ok_or_else(|| Refusal::Unknown(format!("no waiting act {pid}")))?;
        if p.closed.is_some() {
            return Err(Refusal::Conflict("that isn't waiting any more".into()));
        }
        if p.action != event.kind() || p.sha256 != act_digest(event) {
            return Err(Refusal::Invalid("that isn't the act that was waiting".into()));
        }
        match confirmer {
            Some(c) if !c.is_empty() && *c != p.by => {}
            _ => return Err(Refusal::Invalid("someone other than the person who asked has to confirm it".into())),
        }
        // A person confirms, on evidence of their own: never an agent, never a relay.
        if !confirmed_via_of(event).is_some_and(AckVia::is_persons_own) {
            return Err(Refusal::Invalid("a person has to confirm it themselves".into()));
        }
    } else if let Some((None, Some(_))) = second_hand_of(event) {
        return Err(Refusal::Invalid("a confirmation names the waiting act it confirms".into()));
    }
    crate::chapter_roles::check(chapter, event)?;
    crate::agent_seats::check(chapter, event)?;
    crate::intake_filter::check(chapter, event)?;
    match event {
        HubEvent::ChapterEventListed { event_id, listed, sha256, by, .. } => {
            let e = chapter.events.get(event_id).ok_or_else(|| Refusal::Unknown(format!("no event {event_id}")))?;
            if by.is_empty() {
                return Err(Refusal::Invalid("listing an event names who did it".into()));
            }
            match (listed, sha256) {
                (true, Some(sha)) if is_digest(sha) => {
                    if e.closed.is_some() {
                        return Err(Refusal::Conflict(format!("{} is over; publish its recap instead", e.title)));
                    }
                    Ok(())
                }
                (true, _) => Err(Refusal::Invalid("a listing is named by the digest of its public details".into())),
                (false, None) if e.listing.is_some() => Ok(()),
                (false, None) => Err(Refusal::Conflict(format!("{} isn't listed", e.title))),
                (false, Some(_)) => Err(Refusal::Invalid("taking an event off the list names no details".into())),
            }
        }
        HubEvent::ChapterRecapPublished { event_id, published, sha256, by, .. } => {
            let e = chapter.events.get(event_id).ok_or_else(|| Refusal::Unknown(format!("no event {event_id}")))?;
            if by.is_empty() {
                return Err(Refusal::Invalid("a recap names who published it".into()));
            }
            match (published, sha256) {
                (true, Some(sha)) if is_digest(sha) => {
                    if e.closed.is_none() {
                        return Err(Refusal::Conflict(format!("{} isn't over yet: close it first", e.title)));
                    }
                    Ok(())
                }
                (true, _) => Err(Refusal::Invalid("a recap is named by the digest of its words".into())),
                (false, None) if e.recap.is_some() => Ok(()),
                (false, None) => Err(Refusal::Conflict(format!("{} has no published recap", e.title))),
                (false, Some(_)) => Err(Refusal::Invalid("taking a recap down names no words".into())),
            }
        }
        HubEvent::ChapterBroadcastSent { broadcast_id, broadcast_kind: kind, event_id, content_sha256, by, .. } => {
            let e = chapter.events.get(event_id).ok_or_else(|| Refusal::Unknown(format!("no event {event_id}")))?;
            // An announcement gives the date, which isn't among the listing's words. One that was
            // waiting for a second lead when the event moved isn't what either of them agreed to.
            let asked_at = second_hand_of(event).and_then(|(pid, _)| pid.as_ref())
                .and_then(|pid| chapter.act_proposals.get(pid)).map(|p| p.index);
            if *kind != BroadcastKind::Recap && asked_at.is_some_and(|i| e.moved_since(i)) {
                return Err(Refusal::Conflict(format!("the date of {} has changed since this was asked; send it again", e.title)));
            }
            let current = match kind {
                BroadcastKind::Announcement | BroadcastKind::Correction => e.listing.as_ref(),
                BroadcastKind::Recap => e.recap.as_ref(),
            }.map(|p| p.sha256.as_str());
            if *kind == BroadcastKind::Correction {
                // A correction follows an announcement, and says something the list hasn't been sent.
                let sent: Vec<&Broadcast> = chapter.broadcasts.values()
                    .filter(|b| b.event_id == *event_id && b.kind != BroadcastKind::Recap).collect();
                if !sent.iter().any(|b| b.kind == BroadcastKind::Announcement) {
                    return Err(Refusal::Conflict(format!("{} hasn't been announced, so there is nothing to correct", e.title)));
                }
                if e.listing.is_none() || e.closed.is_some() {
                    return Err(Refusal::Conflict(format!("{} isn't on the front page", e.title)));
                }
                // The same words with a new date are new to the list.
                if sent.iter().any(|b| b.content_sha256 == *content_sha256 && chapter.date_stands(e, b)) {
                    return Err(Refusal::Conflict(format!("those details for {} were already sent", e.title)));
                }
                return if current == Some(content_sha256.as_str()) { Ok(()) } else {
                    Err(Refusal::Conflict(format!("what {} shows has changed since this was asked; send it again", e.title)))
                };
            }
            if broadcast_id.is_empty() || by.is_empty() {
                return Err(Refusal::Invalid("a broadcast has an id and names who sent it".into()));
            }
            if chapter.broadcasts.contains_key(broadcast_id) {
                return Err(Refusal::Conflict(format!("broadcast {broadcast_id} already exists")));
            }
            // One of each kind per event: a second would be the same news twice in many inboxes.
            if chapter.broadcasts.values().any(|b| b.event_id == *event_id && b.kind == *kind) {
                return Err(Refusal::Conflict(format!("that was already sent for {}", e.title)));
            }
            match kind {
                BroadcastKind::Announcement if e.listing.is_none() =>
                    Err(Refusal::Conflict(format!("{} isn't on the front page yet: list it first", e.title))),
                BroadcastKind::Announcement if e.closed.is_some() =>
                    Err(Refusal::Conflict(format!("{} is over", e.title))),
                BroadcastKind::Recap if e.recap.is_none() =>
                    Err(Refusal::Conflict(format!("{} has no published recap yet", e.title))),
                // What goes out is what was asked for, and confirmed: if the words have changed
                // since, this broadcast is not one anyone agreed to.
                _ if current != Some(content_sha256.as_str()) =>
                    Err(Refusal::Conflict(format!("what {} shows has changed since this was asked; send it again", e.title))),
                _ => Ok(()),
            }
        }
        HubEvent::ChapterCitizenJoined { party_id, .. } => {
            if party_id.is_empty() {
                return Err(Refusal::Invalid("a joiner has an id".into()));
            }
            if chapter.citizens.contains(party_id) {
                return Err(Refusal::Conflict("they already joined".into()));
            }
            Ok(())
        }
        HubEvent::ChapterCitizenLeft { party_id, .. } => {
            if !chapter.citizens.contains(party_id) {
                return Err(Refusal::Unknown("they aren't on the list".into()));
            }
            Ok(())
        }
        HubEvent::ChapterPrefsChanged { party_id, .. } => {
            if party_id.is_empty() {
                return Err(Refusal::Invalid("a preference change names whose it is".into()));
            }
            Ok(())
        }
        HubEvent::ChapterAddressChanged { party_id, address_digest, by, .. } => {
            if party_id.is_empty() || by.is_empty() {
                return Err(Refusal::Invalid("an address change names whose it is and who made it".into()));
            }
            if !crate::intake_filter::is_keyed_digest(address_digest) {
                return Err(Refusal::Invalid("that isn't a digest the hub writes".into()));
            }
            Ok(())
        }
        HubEvent::ClientRegistered { client_id, name, redirect_uris, origins, .. } => {
            if client_id.is_empty() {
                return Err(Refusal::Invalid("a client has an id".into()));
            }
            if chapter.clients.contains_key(client_id) {
                return Err(Refusal::Conflict(format!("client {client_id} already exists")));
            }
            plain(name, MAX_CLIENT_NAME_LEN, "the client's name")?;
            if redirect_uris.is_empty() || redirect_uris.len() > MAX_CLIENT_URLS || origins.len() > MAX_CLIENT_URLS {
                return Err(Refusal::Invalid(format!("a client has 1 to {MAX_CLIENT_URLS} redirect addresses and at most {MAX_CLIENT_URLS} origins")));
            }
            if let Some(bad) = redirect_uris.iter().find(|u| !valid_redirect(u)) {
                return Err(Refusal::Invalid(format!("{bad} isn't a redirect address: https, or http on this machine, with no fragment")));
            }
            if let Some(bad) = origins.iter().find(|o| !valid_origin(o)) {
                return Err(Refusal::Invalid(format!("{bad} isn't an origin: a scheme, a host and an optional port, nothing after")));
            }
            Ok(())
        }
        HubEvent::ClientRevoked { client_id, .. } => match chapter.clients.get(client_id) {
            None => Err(Refusal::Unknown(format!("no client {client_id}"))),
            Some(c) if c.revoked => Err(Refusal::Conflict("that client is already revoked".into())),
            Some(_) => Ok(()),
        },
        HubEvent::ClientRenamed { client_id, name, .. } => {
            let c = chapter.clients.get(client_id).ok_or_else(|| Refusal::Unknown(format!("no client {client_id}")))?;
            if c.revoked {
                return Err(Refusal::Conflict("that client is revoked".into()));
            }
            plain(name, MAX_CLIENT_NAME_LEN, "the client's name")?;
            if c.name == name.trim() {
                return Err(Refusal::Conflict("that is already its name".into()));
            }
            Ok(())
        }
        HubEvent::ClientKeySet { client_id, public_key, .. } => {
            let c = chapter.clients.get(client_id).ok_or_else(|| Refusal::Unknown(format!("no client {client_id}")))?;
            if c.revoked {
                return Err(Refusal::Conflict("that client is revoked".into()));
            }
            if let Some(k) = public_key {
                crate::client_reports::parse_client_key(k)?;
            }
            if c.report_key == *public_key {
                return Err(Refusal::Conflict("that is already so".into()));
            }
            Ok(())
        }
        HubEvent::ClientActReported { client_id, report, signed_body, public_key, .. } => {
            let c = chapter.live_client(client_id).ok_or_else(|| Refusal::Unknown(format!("no client {client_id}")))?;
            if c.report_key.as_deref() != Some(public_key.as_str()) {
                return Err(Refusal::Invalid("that isn't the client's key".into()));
            }
            report.check()?;
            // The fields everyone reads are the ones that were signed.
            if serde_json::from_str::<crate::client_reports::ClientReport>(signed_body).ok().as_ref() != Some(report) {
                return Err(Refusal::Invalid("the signed body isn't this report".into()));
            }
            if chapter.report(client_id, &report.external_id).is_some() {
                return Err(Refusal::Conflict(format!("{} was already reported", report.external_id)));
            }
            match &report.hub_event_id {
                Some(e) if !chapter.events.contains_key(e) => Err(Refusal::Invalid(format!("hub_event_id: no event {e} here"))),
                _ => Ok(()),
            }
        }
        HubEvent::PartyCredentialsVoided { party_id, epoch, by, .. } => {
            if party_id.is_empty() || by.is_empty() {
                return Err(Refusal::Invalid("signing out everywhere names the person and who asked".into()));
            }
            if *epoch != chapter.epoch(party_id) + 1 {
                return Err(Refusal::Conflict("that was already done; try again".into()));
            }
            Ok(())
        }
        HubEvent::ChapterActProposed { proposal_id, action, sha256, role, by, norm, .. } => {
            if proposal_id.is_empty() || by.is_empty() || role.is_empty() || norm.is_empty() {
                return Err(Refusal::Invalid("a waiting act names its id, who asked, in what role, and the norm".into()));
            }
            if chapter.act_proposals.contains_key(proposal_id) {
                return Err(Refusal::Conflict(format!("waiting act {proposal_id} already exists")));
            }
            if !SECOND_HAND_ACTIONS.contains(&action.as_str()) {
                return Err(Refusal::Invalid(format!("{action} can't wait for a second hand")));
            }
            if !is_digest(sha256) {
                return Err(Refusal::Invalid("a waiting act is named by its digest".into()));
            }
            Ok(())
        }
        HubEvent::ChapterActDiscarded { proposal_id, by, .. } => {
            if by.is_empty() {
                return Err(Refusal::Invalid("a discard names who did it".into()));
            }
            match chapter.act_proposals.get(proposal_id) {
                None => Err(Refusal::Unknown(format!("no waiting act {proposal_id}"))),
                Some(p) if p.closed.is_some() => Err(Refusal::Conflict("that isn't waiting any more".into())),
                Some(_) => Ok(()),
            }
        }
        HubEvent::ChapterMaintainerAppointed { maintainer_id, role, label, appointed_by, via, link_digest, .. } => {
            if maintainer_id.is_empty() || appointed_by.is_empty() {
                return Err(Refusal::Invalid("a maintainer needs an id and the lead who appointed it".into()));
            }
            if chapter.maintainers.contains_key(maintainer_id) {
                return Err(Refusal::Conflict(format!("maintainer {maintainer_id} already exists")));
            }
            if role != PAGE_MAINTAINER && role != PAGE_AGENT {
                return Err(Refusal::Invalid(format!("unknown maintainer role {role}")));
            }
            plain(label, MAX_MAINTAINER_LABEL_LEN, "the assistant's name")?;
            if *via == AckVia::Link && link_digest.is_none() {
                return Err(Refusal::Invalid("an appointment from a chapter page carries its link digest".into()));
            }
            Ok(())
        }
        HubEvent::ChapterMaintainerRevoked { maintainer_id, .. } => match chapter.maintainers.get(maintainer_id) {
            None => Err(Refusal::Unknown(format!("no maintainer {maintainer_id}"))),
            Some(m) if m.revoked.is_some() => Err(Refusal::Conflict("that assistant was already stopped".into())),
            Some(_) => Ok(()),
        },
        HubEvent::ChapterPageSet { part, sha256, by, via, maintainer_id, proposal_id, undo, .. } => {
            if !is_digest(sha256) {
                return Err(Refusal::Invalid("a page version is named by its sha256: digest".into()));
            }
            if by.is_empty() {
                return Err(Refusal::Invalid("a page version names the lead answerable for it".into()));
            }
            if *undo {
                if *via == PageVia::Maintainer || proposal_id.is_some() {
                    return Err(Refusal::Invalid("only a co-lead undoes a change".into()));
                }
                // An undo names exactly where it goes, so the record can't say one thing and do another.
                let expected = match chapter.undo_target(*part) {
                    None => return Err(Refusal::Conflict(format!("the {} has nothing to undo", part.as_str()))),
                    Some(None) => NOTHING_PUBLISHED.to_string(),
                    Some(Some(v)) => v.sha256.clone(),
                };
                if *sha256 != expected {
                    return Err(Refusal::Conflict("the page changed since that undo was offered".into()));
                }
            } else if sha256 == NOTHING_PUBLISHED {
                return Err(Refusal::Invalid("only an undo goes back to nothing published".into()));
            }
            if let Some(pid) = proposal_id {
                match chapter.proposals.get(pid) {
                    None => return Err(Refusal::Unknown(format!("no proposal {pid}"))),
                    Some(p) if p.closed.is_some() => {
                        return Err(Refusal::Conflict("that proposal isn't waiting any more".into()))
                    }
                    Some(p) if p.part != *part || p.sha256 != *sha256 || Some(&p.maintainer_id) != maintainer_id.as_ref() => {
                        return Err(Refusal::Invalid("a publish names the proposal's own part, digest and assistant".into()))
                    }
                    Some(_) if *via == PageVia::Maintainer => {
                        return Err(Refusal::Invalid("a co-lead publishes a proposal, not the assistant".into()))
                    }
                    Some(_) => {}
                }
            }
            match (via, maintainer_id) {
                (PageVia::Maintainer, None) => Err(Refusal::Invalid("a maintainer's change names the maintainer".into())),
                (PageVia::Maintainer, Some(id)) => match chapter.live_maintainer(id) {
                    None => Err(Refusal::Unknown(format!("no working maintainer {id}"))),
                    Some(m) if m.appointed_by != *by => {
                        Err(Refusal::Invalid("a maintainer acts for the lead who appointed it".into()))
                    }
                    Some(_) => Ok(()),
                },
                // A lead publishing a maintainer's proposal credits it; the maintainer may since
                // have been stopped, so it need only have existed.
                (_, Some(id)) if !chapter.maintainers.contains_key(id) => {
                    Err(Refusal::Unknown(format!("no maintainer {id}")))
                }
                _ => Ok(()),
            }
        }
        HubEvent::ChapterPageProposed { proposal_id, sha256, by, maintainer_id, norm, .. } => {
            if proposal_id.is_empty() || chapter.proposals.contains_key(proposal_id) {
                return Err(Refusal::Conflict("a proposal needs a new id".into()));
            }
            if !is_digest(sha256) || sha256 == NOTHING_PUBLISHED {
                return Err(Refusal::Invalid("a proposal is named by its content's sha256: digest".into()));
            }
            plain(norm, 200, "the norm that sent it to a co-lead")?;
            match chapter.live_maintainer(maintainer_id) {
                None => Err(Refusal::Unknown(format!("no working maintainer {maintainer_id}"))),
                Some(m) if m.appointed_by != *by => {
                    Err(Refusal::Invalid("a maintainer proposes for the lead who appointed it".into()))
                }
                Some(_) => Ok(()),
            }
        }
        HubEvent::ChapterAgentAsked { request_id, maintainer_id, by, sha256, via, link_digest } => {
            if request_id.is_empty() || chapter.asks.contains_key(request_id) {
                return Err(Refusal::Conflict("an ask needs a new id".into()));
            }
            if !is_digest(sha256) || sha256 == NOTHING_PUBLISHED {
                return Err(Refusal::Invalid("an ask is named by its words' sha256: digest".into()));
            }
            if *via == AckVia::Link && link_digest.is_none() {
                return Err(Refusal::Invalid("an ask from a chapter page carries its link digest".into()));
            }
            match chapter.live_maintainer(maintainer_id) {
                None => Err(Refusal::Unknown(format!("no working assistant {maintainer_id}"))),
                Some(m) if m.role != PAGE_AGENT => {
                    Err(Refusal::Invalid("asks go to the chapter's own assistant, not a guest assistant".into()))
                }
                Some(m) if m.appointed_by != *by => {
                    Err(Refusal::Invalid("a lead asks through their own appointment".into()))
                }
                Some(_) => Ok(()),
            }
        }
        HubEvent::ChapterAgentAnswered { request_id, maintainer_id, reply_sha256, proposal_ids, runner, .. } => {
            let Some(a) = chapter.asks.get(request_id) else {
                return Err(Refusal::Unknown(format!("no ask {request_id}")));
            };
            if a.answer.is_some() {
                return Err(Refusal::Conflict("that ask was already answered".into()));
            }
            if a.maintainer_id != *maintainer_id {
                return Err(Refusal::Invalid("an answer comes through the appointment that was asked".into()));
            }
            if reply_sha256.as_ref().is_some_and(|d| !is_digest(d)) {
                return Err(Refusal::Invalid("a reply is named by its words' sha256: digest".into()));
            }
            if let Some(r) = runner {
                plain(r, 200, "the runner's description")?;
            }
            for pid in proposal_ids {
                match chapter.proposals.get(pid) {
                    Some(p) if p.maintainer_id == *maintainer_id => {}
                    _ => return Err(Refusal::Invalid(format!("proposal {pid} isn't this assistant's"))),
                }
            }
            Ok(())
        }
        HubEvent::ChapterPageDiscarded { proposal_id, by, .. } => {
            if by.is_empty() {
                return Err(Refusal::Invalid("a discard names the lead who did it".into()));
            }
            match chapter.proposals.get(proposal_id) {
                None => Err(Refusal::Unknown(format!("no proposal {proposal_id}"))),
                Some(p) if p.closed.is_some() => Err(Refusal::Conflict("that proposal isn't waiting any more".into())),
                Some(_) => Ok(()),
            }
        }
        HubEvent::CommitteePlanSet { committee_id, period, goal, by, .. } => {
            live_committee(chapter, committee_id)?;
            if !valid_period(period) {
                return Err(Refusal::Invalid("a plan is for a quarter, written like 2027-Q1".into()));
            }
            if by.is_empty() {
                return Err(Refusal::Invalid("a plan names the lead who set it".into()));
            }
            plain(goal, MAX_GOAL_LEN, "the goal")
        }
        HubEvent::CommitteeNeedPosted { need_id, committee_id, text, by, .. } => {
            live_committee(chapter, committee_id)?;
            if need_id.is_empty() || by.is_empty() {
                return Err(Refusal::Invalid("a need has an id and names the lead who posted it".into()));
            }
            if chapter.needs.contains_key(need_id) {
                return Err(Refusal::Conflict(format!("need {need_id} already exists")));
            }
            if chapter.open_needs(committee_id).count() >= MAX_OPEN_NEEDS {
                return Err(Refusal::Conflict(format!(
                    "a committee has at most {MAX_OPEN_NEEDS} open needs: close one first")));
            }
            plain(text, MAX_NEED_LEN, "the need")
        }
        HubEvent::CommitteeNeedOffered { need_id, by, .. } => {
            if by.is_empty() {
                return Err(Refusal::Invalid("an offer names who offered".into()));
            }
            match chapter.needs.get(need_id) {
                None => Err(Refusal::Unknown(format!("no need {need_id}"))),
                Some(n) if !n.is_open() => Err(Refusal::Conflict("that need is closed".into())),
                Some(n) if n.offers.iter().any(|o| o.by == *by) => Err(Refusal::Conflict("you already offered".into())),
                // A retired committee has no leads to hear an offer: refuse it, so nobody is thanked
                // for an offer that reaches no one (review of web4 PR 1030).
                Some(n) => live_committee(chapter, &n.committee_id).map(|_| ())
                    .map_err(|_| Refusal::Conflict("that committee has been retired, so nobody would hear the offer".into())),
            }
        }
        HubEvent::CommitteeNeedClosed { need_id, by, .. } => {
            if by.is_empty() {
                return Err(Refusal::Invalid("closing a need names the lead who closed it".into()));
            }
            match chapter.needs.get(need_id) {
                None => Err(Refusal::Unknown(format!("no need {need_id}"))),
                Some(n) if !n.is_open() => Err(Refusal::Conflict("that need is already closed".into())),
                Some(_) => Ok(()),
            }
        }
        HubEvent::CommitteeSet { committee_id, name, purpose, leads, members, inbox, retired, .. } => {
            plain(name, MAX_COMMITTEE_NAME_LEN, "the committee name")?;
            if purpose.chars().count() > MAX_PURPOSE_LEN || purpose.chars().any(char::is_control) {
                return Err(Refusal::Invalid(format!("the purpose is at most {MAX_PURPOSE_LEN} characters on one line")));
            }
            if !*retired && (leads.is_empty() || leads.len() > MAX_LEADS) {
                return Err(Refusal::Invalid(format!("a committee has 1 to {MAX_LEADS} leads")));
            }
            if members.len() > MAX_MEMBERS {
                return Err(Refusal::Invalid(format!("a committee has at most {MAX_MEMBERS} members")));
            }
            if !distinct(leads) || !distinct(members) {
                return Err(Refusal::Invalid("each person is listed once".into()));
            }
            let taken = chapter.live_committees()
                .any(|c| c.committee_id != *committee_id && c.name.eq_ignore_ascii_case(name.trim()));
            if taken && !*retired {
                return Err(Refusal::Conflict(format!("there is already a committee called {}", name.trim())));
            }
            if *inbox && !*retired {
                if let Some(other) = chapter.inbox().filter(|c| c.committee_id != *committee_id) {
                    return Err(Refusal::Conflict(format!(
                        "{} already answers the chapter's address; one committee does", other.name)));
                }
                let mut ids: Vec<&str> = leads.iter().chain(members.iter()).map(|p| p.party_id.as_str()).collect();
                ids.sort();
                ids.dedup();
                if ids.len() < 2 {
                    return Err(Refusal::Invalid(
                        "the committee that answers the chapter's address needs two people, so every request has a backup".into()));
                }
            }
            Ok(())
        }
        HubEvent::ChapterEventPlanned { event_id, title, committee_id, owner, backup, .. } => {
            if chapter.events.contains_key(event_id) {
                return Err(Refusal::Conflict(format!("event {event_id} already exists")));
            }
            plain(title, MAX_EVENT_TITLE_LEN, "the event name")?;
            live_committee(chapter, committee_id)?;
            if owner.party_id == backup.party_id {
                return Err(Refusal::Invalid("the backup must be someone other than the owner".into()));
            }
            Ok(())
        }
        HubEvent::ChapterChecklistSet { steps, by, .. } => {
            if by.is_empty() {
                return Err(Refusal::Invalid("a checklist names the chapter lead who set it".into()));
            }
            check_checklist(steps)
        }
        HubEvent::ChapterEventClosed { event_id, .. } => match chapter.events.get(event_id) {
            None => Err(Refusal::Unknown(format!("no event {event_id}"))),
            Some(e) if e.closed.is_some() => Err(Refusal::Conflict(format!("{} is already closed", e.title))),
            Some(_) => Ok(()),
        },
        HubEvent::ChapterEventMoved { event_id, from, starts_at, items, by, .. } => {
            let e = chapter.events.get(event_id).ok_or_else(|| Refusal::Unknown(format!("no event {event_id}")))?;
            if by.is_empty() {
                return Err(Refusal::Invalid("moving an event names who did it".into()));
            }
            if e.closed.is_some() {
                return Err(Refusal::Conflict(format!("{} is over, so its date can't change", e.title)));
            }
            if *from != e.starts_at {
                return Err(Refusal::Conflict(format!("{} has been moved since; look at its date again", e.title)));
            }
            if *starts_at == e.starts_at {
                return Err(Refusal::Conflict(format!("{} is already at that time", e.title)));
            }
            let mut ids: Vec<&str> = items.iter().map(|i| i.commitment_id.as_str()).collect();
            ids.sort();
            ids.dedup();
            if ids.len() != items.len() {
                return Err(Refusal::Invalid("each checklist item is given one date".into()));
            }
            let max = crate::commitments::MAX_WINDOW_HOURS;
            if items.iter().any(|i| i.window_hours == 0 || i.window_hours > max) {
                return Err(Refusal::Invalid(format!("each silence window is 1 to {max} hours")));
            }
            Ok(())
        }
        HubEvent::RequestReceived { request_id, committee_id, .. } => {
            if chapter.requests.contains_key(request_id) {
                return Err(Refusal::Conflict(format!("request {request_id} already exists")));
            }
            live_committee(chapter, committee_id).map(|_| ())
        }
        HubEvent::CommitteeMessaged { request_id, committee_id, to_leads, .. } => {
            if chapter.requests.contains_key(request_id) {
                return Err(Refusal::Conflict(format!("request {request_id} already exists")));
            }
            let k = live_committee(chapter, committee_id)?;
            if *to_leads && !k.inbox {
                return Err(Refusal::Invalid("a message to the chapter leads goes to the committee that answers the chapter's email".into()));
            }
            Ok(())
        }
        HubEvent::RequestPassed { request_id, from_commitment_id, to_committee_id, .. } => {
            let r = chapter.requests.get(request_id)
                .ok_or_else(|| Refusal::Unknown(format!("no request {request_id}")))?;
            if r.commitment_id != *from_commitment_id {
                return Err(Refusal::Conflict("this request has already moved on".into()));
            }
            let to = live_committee(chapter, to_committee_id)?;
            if to.committee_id == r.committee_id {
                return Err(Refusal::Invalid(format!("it's already with {}", to.name)));
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

/// Fold one chapter event. Events the routes would have refused change nothing on replay.
pub fn fold(chapter: &mut Chapter, event: &HubEvent, ts: DateTime<Utc>, index: u64) {
    if check(chapter, event).is_err() {
        return;
    }
    if let Some((Some(pid), Some(confirmer))) = second_hand_of(event) {
        if let Some(p) = chapter.act_proposals.get_mut(pid) {
            p.closed = Some(ActProposalClosed { how: ActProposalEnd::Confirmed, by: confirmer.clone(), at: ts, index });
        }
    }
    match event {
        HubEvent::ChapterEventListed { event_id, listed, sha256, by, .. } => {
            if let Some(e) = chapter.events.get_mut(event_id) {
                e.listing = sha256.clone().filter(|_| *listed)
                    .map(|sha256| PublicPart { sha256, by: by.clone(), at: ts, index });
            }
        }
        HubEvent::ChapterRecapPublished { event_id, published, sha256, by, .. } => {
            if let Some(e) = chapter.events.get_mut(event_id) {
                e.recap = sha256.clone().filter(|_| *published)
                    .map(|sha256| PublicPart { sha256, by: by.clone(), at: ts, index });
            }
        }
        HubEvent::ChapterBroadcastSent { broadcast_id, broadcast_kind: kind, event_id, content_sha256, audience_count, by, .. } => {
            chapter.broadcasts.insert(broadcast_id.clone(), Broadcast {
                broadcast_id: broadcast_id.clone(), kind: *kind, event_id: event_id.clone(), content_sha256: content_sha256.clone(),
                audience_count: *audience_count, by: by.clone(), at: ts, index,
            });
        }
        HubEvent::ChapterCitizenJoined { party_id, .. } => {
            chapter.citizens.insert(party_id.clone());
        }
        HubEvent::ChapterCitizenLeft { party_id, .. } => {
            chapter.citizens.remove(party_id);
        }
        HubEvent::ClientRegistered { client_id, name, redirect_uris, origins, .. } => {
            chapter.clients.insert(client_id.clone(), Client {
                client_id: client_id.clone(), name: name.trim().to_string(), redirect_uris: redirect_uris.clone(),
                origins: origins.clone(), report_key: None, revoked: false, at: ts, index,
            });
        }
        HubEvent::ClientRevoked { client_id, .. } => {
            if let Some(c) = chapter.clients.get_mut(client_id) {
                c.revoked = true;
            }
        }
        HubEvent::ClientRenamed { client_id, name, .. } => {
            if let Some(c) = chapter.clients.get_mut(client_id) {
                c.name = name.trim().to_string();
            }
        }
        HubEvent::ClientKeySet { client_id, public_key, .. } => {
            if let Some(c) = chapter.clients.get_mut(client_id) {
                c.report_key = public_key.clone();
            }
        }
        HubEvent::ClientActReported { client_id, report, .. } => {
            std::sync::Arc::make_mut(&mut chapter.reports).entry(client_id.clone()).or_default()
                .insert(report.external_id.clone(),
                    crate::client_reports::ReportRecord { report: report.clone(), at: ts, index });
        }
        HubEvent::PartyCredentialsVoided { party_id, epoch, .. } => {
            chapter.epochs.insert(party_id.clone(), *epoch);
        }
        HubEvent::ChapterActProposed { proposal_id, action, sha256, role, by, via, norm, .. } => {
            chapter.act_proposals.insert(proposal_id.clone(), ActProposal {
                proposal_id: proposal_id.clone(), action: action.clone(), sha256: sha256.clone(), role: role.clone(),
                by: by.clone(), via: *via, norm: norm.clone(), at: ts, index, closed: None,
            });
        }
        HubEvent::ChapterActDiscarded { proposal_id, by, .. } => {
            if let Some(p) = chapter.act_proposals.get_mut(proposal_id) {
                p.closed = Some(ActProposalClosed { how: ActProposalEnd::Discarded, by: by.clone(), at: ts, index });
            }
        }
        HubEvent::CommitteePlanSet { committee_id, period, goal, by, via, .. } => {
            chapter.plans.insert(format!("{committee_id}:{period}"), Plan {
                committee_id: committee_id.clone(),
                period: period.clone(),
                goal: goal.trim().to_string(),
                by: by.clone(),
                via: *via,
                set_at: ts,
                index,
            });
        }
        HubEvent::CommitteeNeedPosted { need_id, committee_id, text, public, by, via, .. } => {
            chapter.needs.insert(need_id.clone(), Need {
                need_id: need_id.clone(),
                committee_id: committee_id.clone(),
                text: text.trim().to_string(),
                public: *public,
                by: by.clone(),
                via: *via,
                posted_at: ts,
                index,
                offers: Vec::new(),
                closed: None,
            });
        }
        HubEvent::CommitteeNeedOffered { need_id, by, via, .. } => {
            if let Some(n) = chapter.needs.get_mut(need_id) {
                n.offers.push(Offer { by: by.clone(), via: *via, at: ts, index });
            }
        }
        HubEvent::CommitteeNeedClosed { need_id, outcome, by, .. } => {
            if let Some(n) = chapter.needs.get_mut(need_id) {
                n.closed = Some(NeedClosed { outcome: *outcome, by: by.clone(), at: ts, index });
            }
        }
        HubEvent::CommitteeSet { committee_id, name, purpose, leads, members, inbox, retired, .. } => {
            chapter.committees.insert(committee_id.clone(), Committee {
                committee_id: committee_id.clone(),
                name: name.trim().to_string(),
                purpose: purpose.trim().to_string(),
                leads: leads.clone(),
                members: members.clone(),
                inbox: *inbox && !*retired,
                retired: *retired,
                set_at: ts,
                index,
            });
        }
        HubEvent::ChapterEventPlanned { event_id, title, starts_at, committee_id, owner, backup, planned_by, via, .. } => {
            chapter.events.insert(event_id.clone(), ChapterEvent {
                event_id: event_id.clone(),
                title: title.trim().to_string(),
                starts_at: *starts_at,
                committee_id: committee_id.clone(),
                owner: owner.clone(),
                backup: backup.clone(),
                planned_by: planned_by.clone(),
                via: *via,
                planned_at: ts,
                index,
                closed: None,
                moves: Vec::new(),
                listing: None,
                recap: None,
            });
        }
        HubEvent::ChapterChecklistSet { steps, by, via, .. } => {
            chapter.checklist = Some(Checklist { steps: steps.clone(), by: by.clone(), via: *via, set_at: ts, index });
        }
        HubEvent::ChapterEventClosed { event_id, by, via, closed_at, .. } => {
            if let Some(e) = chapter.events.get_mut(event_id) {
                e.closed = Some(ClosedBy { by: by.clone(), via: *via, at: *closed_at, index });
            }
        }
        HubEvent::ChapterEventMoved { event_id, from, starts_at, by, via, .. } => {
            if let Some(e) = chapter.events.get_mut(event_id) {
                e.starts_at = *starts_at;
                e.moves.push(EventMove { from: *from, to: *starts_at, by: by.clone(), via: *via, at: ts, index });
            }
        }
        HubEvent::RequestReceived { request_id, commitment_id, committee_id, channel, received_at } => {
            chapter.requests.insert(request_id.clone(), Request {
                request_id: request_id.clone(),
                committee_id: committee_id.clone(),
                commitment_id: commitment_id.clone(),
                channel: channel.clone(),
                received_at: *received_at,
                index,
                passes: Vec::new(),
                from: None,
                to_leads: false,
            });
        }
        HubEvent::CommitteeMessaged { request_id, commitment_id, committee_id, to_leads, by, .. } => {
            chapter.requests.insert(request_id.clone(), Request {
                request_id: request_id.clone(),
                committee_id: committee_id.clone(),
                commitment_id: commitment_id.clone(),
                channel: MESSAGE_CHANNEL.to_string(),
                received_at: ts,
                index,
                passes: Vec::new(),
                from: Some(by.clone()),
                to_leads: *to_leads,
            });
        }
        HubEvent::ChapterMaintainerAppointed { maintainer_id, role, label, appointed_by, expires_at, .. } => {
            chapter.maintainers.insert(maintainer_id.clone(), Maintainer {
                maintainer_id: maintainer_id.clone(),
                role: role.clone(),
                label: label.trim().to_string(),
                appointed_by: appointed_by.clone(),
                expires_at: *expires_at,
                appointed_at: ts,
                index,
                revoked: None,
            });
        }
        HubEvent::ChapterMaintainerRevoked { maintainer_id, by, via, .. } => {
            if let Some(m) = chapter.maintainers.get_mut(maintainer_id) {
                m.revoked = Some(ClosedBy { by: by.clone(), via: *via, at: ts, index });
            }
            // Stopping an assistant is not discarding its work (dp, 11-25): what it left waiting
            // stays waiting, for a lead to publish or discard as separate acts.
        }
        HubEvent::ChapterPageSet { part, sha256, by, via, maintainer_id, proposal_id, undo, .. } => {
            chapter.page_versions.push(PageVersion {
                part: *part,
                sha256: sha256.clone(),
                by: by.clone(),
                via: *via,
                maintainer_id: maintainer_id.clone(),
                proposal_id: proposal_id.clone(),
                undo: *undo,
                at: ts,
                index,
            });
            // The proposal it publishes, and any other that now says what the page says.
            close_proposals(chapter, ProposalEnd::Published, ts, index,
                |p| Some(&p.proposal_id) == proposal_id.as_ref() || (p.part == *part && p.sha256 == *sha256));
        }
        HubEvent::ChapterPageProposed { proposal_id, part, sha256, by, maintainer_id, norm, .. } => {
            close_proposals(chapter, ProposalEnd::Replaced, ts, index,
                |p| p.part == *part && p.maintainer_id == *maintainer_id);
            chapter.proposals.insert(proposal_id.clone(), Proposal {
                proposal_id: proposal_id.clone(),
                part: *part,
                sha256: sha256.clone(),
                by: by.clone(),
                maintainer_id: maintainer_id.clone(),
                norm: norm.clone(),
                at: ts,
                index,
                closed: None,
            });
        }
        HubEvent::ChapterPageDiscarded { proposal_id, .. } => {
            close_proposals(chapter, ProposalEnd::Discarded, ts, index, |p| p.proposal_id == *proposal_id);
        }
        HubEvent::ChapterAgentAsked { request_id, maintainer_id, by, sha256, .. } => {
            chapter.asks.insert(request_id.clone(), AgentAsk {
                request_id: request_id.clone(),
                maintainer_id: maintainer_id.clone(),
                by: by.clone(),
                sha256: sha256.clone(),
                at: ts,
                index,
                answer: None,
            });
        }
        HubEvent::ChapterAgentAnswered { request_id, outcome, reply_sha256, proposal_ids, runner, .. } => {
            if let Some(a) = chapter.asks.get_mut(request_id) {
                a.answer = Some(AgentAnswer {
                    outcome: *outcome,
                    reply_sha256: reply_sha256.clone(),
                    proposal_ids: proposal_ids.clone(),
                    runner: runner.clone(),
                    at: ts,
                    index,
                });
            }
        }
        HubEvent::RequestPassed { request_id, to_committee_id, to_commitment_id, by, via, .. } => {
            if let Some(r) = chapter.requests.get_mut(request_id) {
                r.passes.push(Pass {
                    index,
                    from_committee_id: r.committee_id.clone(),
                    to_committee_id: to_committee_id.clone(),
                    to_commitment_id: to_commitment_id.clone(),
                    by: by.clone(),
                    via: *via,
                    at: ts,
                });
                r.committee_id = to_committee_id.clone();
                r.commitment_id = to_commitment_id.clone();
            }
        }
        _ => {}
    }
    crate::chapter_roles::fold(chapter, event, ts, index);
    crate::agent_seats::fold(chapter, event, ts, index);
    crate::intake_filter::fold(chapter, event, index);
}

fn close_proposals(chapter: &mut Chapter, how: ProposalEnd, at: DateTime<Utc>, index: u64, which: impl Fn(&Proposal) -> bool) {
    for p in chapter.proposals.values_mut().filter(|p| p.closed.is_none()) {
        if which(p) {
            p.closed = Some(ProposalClosed { how, at, index });
        }
    }
}

/// Rewrite a contact's id to the member it became (K5b2) wherever the chapter names it, so a
/// co-lead who joins keeps leading.
pub fn rebind(chapter: &mut Chapter, party_id: &str, member: &str) {
    crate::chapter_roles::rebind(chapter, party_id, member);
    crate::agent_seats::rebind(chapter, party_id, member);
    let swap = |p: &mut PartyRef| {
        if p.party_id == party_id {
            *p = PartyRef { party_id: member.to_string(), kind: crate::commitments::PartyKind::Member };
        }
    };
    for c in chapter.committees.values_mut() {
        c.leads.iter_mut().for_each(swap);
        c.members.iter_mut().for_each(swap);
    }
    for e in chapter.events.values_mut() {
        swap(&mut e.owner);
        swap(&mut e.backup);
        if e.planned_by == party_id {
            e.planned_by = member.to_string();
        }
        for m in e.moves.iter_mut().filter(|m| m.by == party_id) {
            m.by = member.to_string();
        }
        for part in [e.listing.as_mut(), e.recap.as_mut()].into_iter().flatten() {
            if part.by == party_id {
                part.by = member.to_string();
            }
        }
    }
    for b in chapter.broadcasts.values_mut() {
        if b.by == party_id {
            b.by = member.to_string();
        }
    }
    // A co-lead who joins keeps the assistant they appointed, and their page history.
    for m in chapter.maintainers.values_mut() {
        if m.appointed_by == party_id {
            m.appointed_by = member.to_string();
        }
    }
    for v in chapter.page_versions.iter_mut() {
        if v.by == party_id {
            v.by = member.to_string();
        }
    }
    for p in chapter.proposals.values_mut() {
        if p.by == party_id {
            p.by = member.to_string();
        }
    }
    for a in chapter.asks.values_mut() {
        if a.by == party_id {
            a.by = member.to_string();
        }
    }
    for p in chapter.plans.values_mut() {
        if p.by == party_id {
            p.by = member.to_string();
        }
    }
    if chapter.citizens.remove(party_id) {
        chapter.citizens.insert(member.to_string());
    }
    // A contact who joins keeps their epoch: sessions issued to the contact stay as they were.
    if let Some(e) = chapter.epochs.remove(party_id) {
        let m = chapter.epochs.entry(member.to_string()).or_insert(0);
        *m = (*m).max(e);
    }
    for p in chapter.act_proposals.values_mut() {
        if p.by == party_id {
            p.by = member.to_string();
        }
        if let Some(c) = p.closed.as_mut() {
            if c.by == party_id {
                c.by = member.to_string();
            }
        }
    }
    for n in chapter.needs.values_mut() {
        if n.by == party_id {
            n.by = member.to_string();
        }
        for o in n.offers.iter_mut() {
            if o.by == party_id {
                o.by = member.to_string();
            }
        }
        if let Some(c) = n.closed.as_mut() {
            if c.by == party_id {
                c.by = member.to_string();
            }
        }
    }
}

/// A fresh id for a committee, event or request.
pub fn new_id() -> String {
    Uuid::new_v4().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commitments::PartyKind;

    fn contact(id: &str) -> PartyRef {
        PartyRef { party_id: id.into(), kind: PartyKind::Contact }
    }

    fn set(id: &str, name: &str, leads: &[&str], members: &[&str], inbox: bool) -> HubEvent {
        HubEvent::CommitteeSet {
            committee_id: id.into(),
            name: name.into(),
            purpose: String::new(),
            leads: leads.iter().map(|l| contact(l)).collect(),
            members: members.iter().map(|m| contact(m)).collect(),
            inbox,
            retired: false,
            set_by: Uuid::nil(),
        }
    }

    fn folded(events: &[HubEvent]) -> Chapter {
        let mut ch = Chapter::default();
        for (i, e) in events.iter().enumerate() {
            fold(&mut ch, e, Utc::now(), i as u64);
        }
        ch
    }

    #[test]
    fn one_committee_answers_the_chapter_address() {
        let ch = folded(&[set("a", "Leads", &["n", "y"], &[], true)]);
        assert_eq!(ch.inbox().map(|c| c.name.as_str()), Some("Leads"));
        let second = set("b", "Marketing", &["m"], &["k"], true);
        assert!(matches!(check(&ch, &second), Err(Refusal::Conflict(_))));
    }

    #[test]
    fn the_inbox_committee_needs_a_backup() {
        let ch = Chapter::default();
        assert!(check(&ch, &set("a", "Leads", &["n"], &[], true)).is_err());
        assert!(check(&ch, &set("a", "Leads", &["n"], &["m"], true)).is_ok());
    }

    #[test]
    fn names_are_unique_and_people_listed_once() {
        let ch = folded(&[set("a", "Marketing", &["m"], &[], false)]);
        assert!(check(&ch, &set("b", "marketing", &["k"], &[], false)).is_err());
        assert!(check(&ch, &set("b", "Events", &["k", "k"], &[], false)).is_err());
        // Updating the same committee under its own name is fine.
        assert!(check(&ch, &set("a", "Marketing", &["m", "k"], &[], false)).is_ok());
    }

    #[test]
    fn intake_pair_is_leads_first() {
        let ch = folded(&[set("a", "Leads", &["n"], &["y", "z"], true)]);
        let (o, b) = ch.inbox().unwrap().intake_pair().unwrap();
        assert_eq!((o.party_id.as_str(), b.party_id.as_str()), ("n", "y"));
    }

    #[test]
    fn a_request_passes_once_from_where_it_is() {
        let ch = folded(&[
            set("a", "Leads", &["n", "y"], &[], true),
            set("b", "Partnerships", &["p", "q"], &[], false),
            HubEvent::RequestReceived { request_id: "r".into(), commitment_id: "c1".into(),
                committee_id: "a".into(), channel: "email".into(), received_at: Utc::now() },
        ]);
        let pass = |from: &str, to: &str| HubEvent::RequestPassed {
            request_id: "r".into(), from_commitment_id: from.into(), to_committee_id: to.into(),
            to_commitment_id: "c2".into(), by: "n".into(), via: AckVia::Link, link_digest: None };
        assert!(check(&ch, &pass("c1", "a")).is_err(), "already there");
        assert!(check(&ch, &pass("c0", "b")).is_err(), "stale commitment");
        let mut ch = ch;
        fold(&mut ch, &pass("c1", "b"), Utc::now(), 9);
        let r = &ch.requests["r"];
        assert_eq!((r.committee_id.as_str(), r.commitment_id.as_str(), r.passes.len()), ("b", "c2", 1));
        assert!(check(&ch, &pass("c1", "a")).is_err(), "the old commitment no longer carries it");
    }

    #[test]
    fn an_event_closes_once() {
        let mut ch = folded(&[set("a", "Events", &["e", "f"], &[], false)]);
        let plan = HubEvent::ChapterEventPlanned {
            event_id: "ev".into(), title: "December social".into(), starts_at: Utc::now(),
            committee_id: "a".into(), owner: contact("e"), backup: contact("f"),
            planned_by: "e".into(), via: AckVia::Link, link_digest: None };
        fold(&mut ch, &plan, Utc::now(), 3);
        assert!(check(&ch, &plan).is_err(), "same id twice");
        let close = HubEvent::ChapterEventClosed { event_id: "ev".into(), by: "e".into(), via: AckVia::Link,
            link_digest: None, closed_at: Utc::now() };
        fold(&mut ch, &close, Utc::now(), 4);
        assert!(ch.events["ev"].closed.is_some());
        assert!(check(&ch, &close).is_err());
    }

    #[test]
    fn a_contact_who_joins_keeps_leading() {
        let mut ch = folded(&[set("a", "Leads", &["n", "y"], &[], true)]);
        rebind(&mut ch, "n", "member-n");
        assert!(ch.committees["a"].is_lead("member-n"));
        assert!(!ch.committees["a"].is_lead("n"));
    }
    fn party(id: &str) -> PartyRef {
        PartyRef { party_id: id.into(), kind: crate::commitments::PartyKind::Contact }
    }

    fn with_committee() -> Chapter {
        let mut c = Chapter::default();
        fold(&mut c, &HubEvent::CommitteeSet { committee_id: "k1".into(), name: "Events".into(), purpose: String::new(),
            leads: vec![party("lead")], members: vec![party("mem")], inbox: false, retired: false,
            set_by: Uuid::nil() }, Utc::now(), 1);
        c
    }

    #[test]
    fn a_plan_is_one_goal_per_committee_per_quarter() {
        let mut c = with_committee();
        let set = |period: &str, goal: &str| HubEvent::CommitteePlanSet { committee_id: "k1".into(), period: period.into(),
            goal: goal.into(), by: "lead".into(), via: AckVia::Link, link_digest: None, proposal_id: None, confirmed_by: None, confirmed_via: None };
        assert!(check(&c, &set("2027-Q1", "Run four demo nights")).is_ok());
        for bad in ["2027", "2027-Q5", "2027-q1", "27-Q1", "2027-Q1 "] {
            assert!(check(&c, &set(bad, "x")).is_err(), "{bad:?} is not a quarter");
        }
        assert!(check(&c, &set("2027-Q1", "  ")).is_err());
        assert!(check(&c, &set("2027-Q1", &"x".repeat(MAX_GOAL_LEN + 1))).is_err());
        assert!(check(&c, &HubEvent::CommitteePlanSet { committee_id: "nope".into(), period: "2027-Q1".into(),
            goal: "x".into(), by: "lead".into(), via: AckVia::Link, link_digest: None, proposal_id: None,
            confirmed_by: None, confirmed_via: None }).is_err());
        fold(&mut c, &set("2027-Q1", "Run four demo nights"), Utc::now(), 2);
        fold(&mut c, &set("2027-Q2", "Find a home venue"), Utc::now(), 3);
        fold(&mut c, &set("2027-Q1", " Run six demo nights "), Utc::now(), 4);
        assert_eq!(c.plans.len(), 2);
        assert_eq!(c.plan("k1", "2027-Q1").map(|p| p.goal.as_str()), Some("Run six demo nights"));
        // The projection serializes: its keys are strings.
        assert!(serde_json::to_string(&c).is_ok());
    }

    #[test]
    fn periods_read_and_step() {
        let d = |y, m, day| chrono::NaiveDate::from_ymd_opt(y, m, day).unwrap();
        assert_eq!(period_of(d(2027, 1, 1)), "2027-Q1");
        assert_eq!(period_of(d(2027, 3, 31)), "2027-Q1");
        assert_eq!(period_of(d(2027, 4, 1)), "2027-Q2");
        assert_eq!(period_of(d(2026, 12, 7)), "2026-Q4");
        assert_eq!(next_period("2026-Q4").as_deref(), Some("2027-Q1"));
        assert_eq!(next_period("2027-Q1").as_deref(), Some("2027-Q2"));
        assert_eq!(next_period("soon"), None);
        assert_eq!(plan_of_group(&plan_group("k1", "2027-Q1")), Some(("k1", "2027-Q1")));
        assert_eq!(plan_of_group("event:e1"), None);
    }

    #[test]
    fn a_need_is_posted_offered_on_once_each_and_closed_once() {
        let mut c = with_committee();
        let post = |id: &str, text: &str| HubEvent::CommitteeNeedPosted { need_id: id.into(), committee_id: "k1".into(),
            text: text.into(), public: true, by: "lead".into(), via: AckVia::Link, link_digest: None, proposal_id: None,
            confirmed_by: None, confirmed_via: None };
        let offer = |id: &str, by: &str| HubEvent::CommitteeNeedOffered { need_id: id.into(), by: by.into(),
            via: AckVia::Link, link_digest: None };
        let close = |id: &str| HubEvent::CommitteeNeedClosed { need_id: id.into(), outcome: NeedOutcome::Filled,
            by: "lead".into(), via: AckVia::Link, link_digest: None, proposal_id: None, confirmed_by: None, confirmed_via: None };
        assert!(check(&c, &post("n1", "")).is_err());
        assert!(check(&c, &post("n1", &"x".repeat(MAX_NEED_LEN + 1))).is_err());
        assert!(check(&c, &offer("n1", "mem")).is_err(), "no such need yet");
        fold(&mut c, &post("n1", "A venue for 60 in February"), Utc::now(), 2);
        assert!(check(&c, &post("n1", "again")).is_err(), "an id is used once");
        fold(&mut c, &offer("n1", "mem"), Utc::now(), 3);
        assert!(check(&c, &offer("n1", "mem")).is_err(), "one offer per person");
        fold(&mut c, &offer("n1", "other"), Utc::now(), 4);
        assert_eq!(c.needs["n1"].offers.len(), 2);
        // Once the committee is retired, an offer would reach nobody, so it is refused.
        let mut retired = c.clone();
        fold(&mut retired, &HubEvent::CommitteeSet { committee_id: "k1".into(), name: "Events".into(), purpose: String::new(),
            leads: vec![party("lead")], members: vec![], inbox: false, retired: true, set_by: Uuid::nil() }, Utc::now(), 9);
        assert!(check(&retired, &offer("n1", "third")).is_err());
        assert_eq!(c.open_needs("k1").count(), 1);
        fold(&mut c, &close("n1"), Utc::now(), 5);
        assert!(check(&c, &close("n1")).is_err());
        assert!(check(&c, &offer("n1", "third")).is_err(), "a closed need takes no offers");
        assert_eq!(c.open_needs("k1").count(), 0);
        // A committee can't pile up open needs.
        for i in 0..MAX_OPEN_NEEDS {
            fold(&mut c, &post(&format!("m{i}"), "something"), Utc::now(), 10 + i as u64);
        }
        assert!(check(&c, &post("one-more", "something")).is_err());
        // A contact who joins keeps what they posted and offered.
        rebind(&mut c, "mem", "member-id");
        assert_eq!(c.needs["n1"].offers[0].by, "member-id");
    }

    #[test]
    fn an_act_that_waits_is_confirmed_exactly_by_someone_else_or_discarded() {
        let mut c = with_committee();
        let plan = HubEvent::CommitteePlanSet { committee_id: "k1".into(), period: "2027-Q1".into(), goal: "Six demo nights".into(),
            by: "lead".into(), via: AckVia::Link, link_digest: None, proposal_id: None, confirmed_by: None, confirmed_via: None };
        let sha = act_digest(&plan);
        let propose = |id: &str, action: &str, sha: &str| HubEvent::ChapterActProposed { proposal_id: id.into(), action: action.into(),
            sha256: sha.into(), role: "committee_lead".into(), by: "lead".into(), via: AckVia::Link, norm: "N".into(), link_digest: None };
        assert!(check(&c, &propose("p1", "member_removed", &sha)).is_err(), "only listed acts can wait");
        assert!(check(&c, &propose("p1", "committee_plan_set", "not-a-digest")).is_err());
        fold(&mut c, &propose("p1", "committee_plan_set", &sha), Utc::now(), 2);
        assert!(check(&c, &propose("p1", "committee_plan_set", &sha)).is_err(), "an id is used once");
        // Nothing happened yet.
        assert!(c.plan("k1", "2027-Q1").is_none());
        assert!(c.act_proposals["p1"].is_waiting(Utc::now()));
        assert!(!c.act_proposals["p1"].is_waiting(Utc::now() + chrono::Duration::days(ACT_PROPOSAL_TTL_DAYS + 1)));

        // The digest names the act with no second hand, so confirming doesn't change it.
        let confirmed = with_second_hand(&plan, Some("p1".into()), Some(("other".into(), AckVia::Link)));
        assert_eq!(act_digest(&confirmed), sha);
        // The proposer can't confirm their own; a different act can't ride the proposal; a
        // confirmation must name the proposal.
        assert!(check(&c, &with_second_hand(&plan, Some("p1".into()), Some(("lead".into(), AckVia::Link)))).is_err());
        assert!(check(&c, &with_second_hand(&plan, Some("p1".into()), None)).is_err());
        assert!(check(&c, &with_second_hand(&plan, Some("p1".into()), Some(("other".into(), AckVia::AgentLink)))).is_err(),
            "an agent can't be the second hand");
        assert!(check(&c, &with_second_hand(&plan, Some("p1".into()), Some(("other".into(), AckVia::Operator)))).is_err());
        assert!(check(&c, &with_second_hand(&plan, None, Some(("other".into(), AckVia::Link)))).is_err());
        let other_goal = HubEvent::CommitteePlanSet { committee_id: "k1".into(), period: "2027-Q1".into(), goal: "Something else".into(),
            by: "lead".into(), via: AckVia::Link, link_digest: None, proposal_id: Some("p1".into()), confirmed_by: Some("other".into()), confirmed_via: Some(AckVia::Link) };
        assert!(check(&c, &other_goal).is_err(), "a confirmation carries out exactly what waited");
        assert!(check(&c, &with_second_hand(&plan, Some("nope".into()), Some(("other".into(), AckVia::Link)))).is_err());

        fold(&mut c, &confirmed, Utc::now(), 3);
        assert_eq!(c.plan("k1", "2027-Q1").map(|p| p.goal.as_str()), Some("Six demo nights"));
        assert_eq!(c.act_proposals["p1"].closed.as_ref().map(|x| (x.how, x.by.as_str())), Some((ActProposalEnd::Confirmed, "other")));
        assert!(check(&c, &confirmed).is_err(), "a proposal is carried out once");

        // A discarded one can't be confirmed.
        let need = HubEvent::CommitteeNeedPosted { need_id: "n9".into(), committee_id: "k1".into(), text: "A van".into(),
            public: false, by: "lead".into(), via: AckVia::Link, link_digest: None, proposal_id: None, confirmed_by: None, confirmed_via: None };
        fold(&mut c, &propose("p2", "committee_need_posted", &act_digest(&need)), Utc::now(), 4);
        let discard = HubEvent::ChapterActDiscarded { proposal_id: "p2".into(), by: "lead".into(), via: AckVia::Link, link_digest: None };
        fold(&mut c, &discard, Utc::now(), 5);
        assert!(check(&c, &discard).is_err());
        assert!(check(&c, &with_second_hand(&need, Some("p2".into()), Some(("other".into(), AckVia::Link)))).is_err());
        assert!(c.needs.is_empty());
    }

    #[test]
    fn evidence_classes_rank_as_the_prd_says() {
        use AckVia::*;
        assert_eq!([Link, AgentLink, Session, MemberAct].map(AckVia::evidence_rank), [1, 1, 2, 3]);
        assert_eq!([Link, AgentLink, Session, MemberAct, Operator].map(AckVia::evidence),
            ["link", "agent_link", "session", "member_act", "operator"]);
        assert!(!AgentLink.is_persons_own() && !Operator.is_persons_own());
        assert_eq!(serde_json::to_string(&AgentLink).unwrap(), "\"agent_link\"");
        assert_eq!(serde_json::to_string(&Session).unwrap(), "\"session\"");
    }

    #[test]
    fn a_client_is_registered_with_exact_addresses_and_revoked_once() {
        let mut c = Chapter::default();
        let reg = |id: &str, redirects: &[&str], origins: &[&str]| HubEvent::ClientRegistered { client_id: id.into(),
            name: "Chapter site".into(), redirect_uris: redirects.iter().map(|s| s.to_string()).collect(),
            origins: origins.iter().map(|s| s.to_string()).collect(), registered_by: Uuid::nil() };
        for ok in ["https://site.example.org", "https://site.example.org:8443", "http://localhost:3000", "http://127.0.0.1:13000"] {
            assert!(valid_origin(ok), "{ok}");
        }
        for bad in ["http://site.example.org", "https://site.example.org/", "https://a.example/path", "site.example.org",
            "https://", "ftp://a.example", "https://user@a.example", "https://a.example?x", "*", "null"] {
            assert!(!valid_origin(bad), "{bad}");
        }
        assert!(valid_redirect("https://site.example.org/auth/callback?x=1"));
        assert!(valid_redirect("http://localhost:3000/cb"));
        assert!(!valid_redirect("https://site.example.org/cb#frag"));
        assert!(!valid_redirect("http://evil.example/cb"));
        assert!(!valid_redirect("javascript:alert(1)"));

        assert!(check(&c, &reg("c1", &[], &[])).is_err(), "a client needs somewhere to send people back to");
        assert!(check(&c, &reg("c1", &["https://a.example/cb"], &["https://a.example/"])).is_err());
        fold(&mut c, &reg("c1", &["https://a.example/cb"], &["https://a.example"]), Utc::now(), 1);
        assert!(check(&c, &reg("c1", &["https://a.example/cb"], &[])).is_err(), "an id is used once");
        assert!(c.live_client("c1").is_some() && c.origin_allowed("https://a.example"));
        assert!(!c.origin_allowed("https://b.example") && !c.origin_allowed("https://a.example:444"));
        let revoke = HubEvent::ClientRevoked { client_id: "c1".into(), revoked_by: Uuid::nil() };
        fold(&mut c, &revoke, Utc::now(), 2);
        assert!(c.live_client("c1").is_none() && !c.origin_allowed("https://a.example"));
        assert!(check(&c, &revoke).is_err());
    }

    #[test]
    fn a_client_is_renamed_in_place_and_keeps_its_id_and_key() {
        let mut c = Chapter::default();
        let rename = |id: &str, name: &str| HubEvent::ClientRenamed { client_id: id.into(), name: name.into(), renamed_by: Uuid::nil() };
        assert!(matches!(check(&c, &rename("c1", "Chapter")), Err(Refusal::Unknown(_))), "no such client");
        fold(&mut c, &HubEvent::ClientRegistered { client_id: "c1".into(), name: "Old site name".into(),
            redirect_uris: vec!["https://a.example/cb".into()], origins: vec![], registered_by: Uuid::nil() }, Utc::now(), 1);
        let key = web4_core::crypto::KeyPair::generate().verifying_key().to_hex();
        fold(&mut c, &HubEvent::ClientKeySet { client_id: "c1".into(), public_key: Some(key.clone()), set_by: Uuid::nil() }, Utc::now(), 2);
        assert!(check(&c, &rename("c1", "  ")).is_err(), "empty");
        assert!(check(&c, &rename("c1", "two\nlines")).is_err(), "one line");
        assert!(check(&c, &rename("c1", &"x".repeat(MAX_CLIENT_NAME_LEN + 1))).is_err(), "too long");
        assert!(check(&c, &rename("c1", "Old site name")).is_err(), "no change");
        assert!(check(&c, &rename("c1", " Portland chapter ")).is_ok());
        fold(&mut c, &rename("c1", " Portland chapter "), Utc::now(), 3);
        let live = c.live_client("c1").expect("still live");
        assert_eq!(live.name, "Portland chapter");
        assert_eq!((live.client_id.as_str(), live.report_key.as_deref(), live.index), ("c1", Some(key.as_str()), 1));
        fold(&mut c, &HubEvent::ClientRevoked { client_id: "c1".into(), revoked_by: Uuid::nil() }, Utc::now(), 4);
        assert!(check(&c, &rename("c1", "Another")).is_err(), "a revoked client isn't renamed");
    }

    #[test]
    fn a_client_reports_only_with_its_key_and_each_act_once() {
        let mut c = Chapter::default();
        let key = web4_core::crypto::KeyPair::generate().verifying_key().to_hex();
        let set = |k: Option<&str>| HubEvent::ClientKeySet { client_id: "c1".into(), public_key: k.map(str::to_string), set_by: Uuid::nil() };
        let said = |id: &str, key: &str, hub_event: Option<&str>| {
            let body = serde_json::json!({ "external_id": id, "act": "event.publish", "actor_kind": "system",
                "occurred_at": "2026-12-15T18:00:00Z", "ref": { "type": "event" }, "hub_event_id": hub_event,
                "content_sha256": format!("sha256:{}", "a".repeat(64)) });
            HubEvent::ClientActReported { client_id: "c1".into(), signed_body: body.to_string(),
                report: serde_json::from_value(body).unwrap(), signature: String::new(), public_key: key.into() }
        };
        assert!(check(&c, &set(Some(&key))).is_err(), "no such client");
        fold(&mut c, &HubEvent::ClientRegistered { client_id: "c1".into(), name: "Chapter site".into(),
            redirect_uris: vec!["https://a.example/cb".into()], origins: vec![], registered_by: Uuid::nil() }, Utc::now(), 1);
        assert!(check(&c, &said("a1", &key, None)).is_err(), "no key yet");
        assert!(check(&c, &set(Some("nope"))).is_err() && check(&c, &set(None)).is_err());
        fold(&mut c, &set(Some(&key)), Utc::now(), 2);
        assert!(check(&c, &set(Some(&key))).is_err(), "the same key again is no change");
        assert!(check(&c, &said("a1", &key, None)).is_ok());
        assert!(check(&c, &said("a1", &"b".repeat(64), None)).is_err(), "another key");
        assert!(check(&c, &said("a1", &key, Some("nowhere"))).is_err(), "an event the hub doesn't have");
        let mut other_body = said("a1", &key, None);
        let HubEvent::ClientActReported { signed_body, .. } = &mut other_body else { unreachable!() };
        *signed_body = signed_body.replace("event.publish", "event.sign_off");
        assert!(check(&c, &other_body).is_err(), "fields that aren't the ones signed");
        let before = c.clone();
        fold(&mut c, &said("a1", &key, None), Utc::now(), 3);
        assert_eq!(c.report("c1", "a1").map(|r| r.index), Some(3));
        assert!(before.report("c1", "a1").is_none(), "a projection read earlier doesn't change underneath its reader");
        assert!(check(&c, &said("a1", &key, None)).is_err() && check(&c, &said("a2", &key, None)).is_ok());
        fold(&mut c, &HubEvent::ClientRevoked { client_id: "c1".into(), revoked_by: Uuid::nil() }, Utc::now(), 4);
        assert!(check(&c, &said("a2", &key, None)).is_err(), "a revoked client reports nothing");
        assert!(check(&c, &set(None)).is_err());
        assert!(c.report("c1", "a1").is_some(), "what it said before stays");
    }

    #[test]
    fn signing_out_everywhere_moves_a_person_s_epoch_one_step() {
        let mut c = Chapter::default();
        let void = |epoch: u64| HubEvent::PartyCredentialsVoided { party_id: "p".into(), epoch, by: "p".into(),
            via: AckVia::Link, link_digest: None };
        assert_eq!(c.epoch("p"), 0);
        assert!(check(&c, &void(2)).is_err() && check(&c, &void(0)).is_err());
        fold(&mut c, &void(1), Utc::now(), 1);
        assert_eq!(c.epoch("p"), 1);
        assert!(check(&c, &void(1)).is_err(), "the same step twice is refused, so two clicks are one sign-out");
        fold(&mut c, &void(2), Utc::now(), 2);
        assert_eq!((c.epoch("p"), c.epoch("someone-else")), (2, 0));
        rebind(&mut c, "p", "member");
        assert_eq!((c.epoch("member"), c.epoch("p")), (2, 0));
    }

    #[test]
    fn a_citizen_joins_once_and_leaves_once() {
        let mut c = Chapter::default();
        let join = HubEvent::ChapterCitizenJoined { party_id: "p".into(), via: AckVia::Link };
        let left = HubEvent::ChapterCitizenLeft { party_id: "p".into(), via: AckVia::Link };
        assert!(check(&c, &left).is_err());
        fold(&mut c, &join, Utc::now(), 1);
        assert!(c.citizens.contains("p") && check(&c, &join).is_err());
        // Joining gives no committee, so the chapter doesn't count them among its people.
        assert!(!c.knows("p"));
        rebind(&mut c, "p", "member");
        assert!(c.citizens.contains("member") && !c.citizens.contains("p"));
        fold(&mut c, &HubEvent::ChapterCitizenLeft { party_id: "member".into(), via: AckVia::Link }, Utc::now(), 2);
        assert!(c.citizens.is_empty());
    }

    #[test]
    fn an_event_is_listed_recapped_and_broadcast_once_of_each_kind() {
        let mut c = with_committee();
        fold(&mut c, &HubEvent::ChapterEventPlanned { event_id: "e1".into(), title: "Demo night".into(), starts_at: Utc::now(),
            committee_id: "k1".into(), owner: party("lead"), backup: party("mem"), planned_by: "lead".into(), via: AckVia::Link,
            link_digest: None }, Utc::now(), 2);
        let sha = format!("sha256:{}", "a".repeat(64));
        let list = |listed: bool, sha: Option<&str>| HubEvent::ChapterEventListed { event_id: "e1".into(), listed,
            sha256: sha.map(str::to_string), by: "lead".into(), via: AckVia::Link, link_digest: None };
        let recap = |published: bool, sha: Option<&str>| HubEvent::ChapterRecapPublished { event_id: "e1".into(), published,
            sha256: sha.map(str::to_string), by: "lead".into(), via: AckVia::Link, link_digest: None };
        let cast = |id: &str, kind: BroadcastKind| HubEvent::ChapterBroadcastSent { broadcast_id: id.into(), broadcast_kind: kind, event_id: "e1".into(),
            content_sha256: sha.clone(), audience_count: 3, by: "lead".into(), via: AckVia::MemberAct, link_digest: None, proposal_id: None, confirmed_by: None,
            confirmed_via: None };

        // Nothing to announce until it is listed; nothing to take off a list it isn't on.
        assert!(check(&c, &cast("b1", BroadcastKind::Announcement)).is_err());
        assert!(check(&c, &list(false, None)).is_err());
        assert!(check(&c, &list(true, None)).is_err() && check(&c, &list(true, Some("nope"))).is_err());
        assert!(check(&c, &recap(true, Some(&sha))).is_err(), "no recap before it is over");
        fold(&mut c, &list(true, Some(&sha)), Utc::now(), 3);
        assert!(c.events["e1"].listing.is_some());

        // A broadcast names the words it sends. One that names other words than the listing's is refused.
        let other = HubEvent::ChapterBroadcastSent { broadcast_id: "bx".into(), broadcast_kind: BroadcastKind::Announcement,
            event_id: "e1".into(), content_sha256: format!("sha256:{}", "b".repeat(64)), audience_count: 3, by: "lead".into(),
            via: AckVia::MemberAct, link_digest: None, proposal_id: None, confirmed_by: None, confirmed_via: None };
        assert!(check(&c, &other).is_err(), "not the listing's words");
        assert_ne!(act_digest(&other), act_digest(&cast("bx", BroadcastKind::Announcement)), "the words are inside the act a second lead confirms");
        fold(&mut c, &cast("b1", BroadcastKind::Announcement), Utc::now(), 4);
        assert_eq!(c.broadcasts["b1"].content_sha256, sha);
        assert_eq!(c.broadcasts["b1"].audience_count, 3);
        assert!(check(&c, &cast("b2", BroadcastKind::Announcement)).is_err(), "an announcement is sent once");
        assert!(check(&c, &cast("b2", BroadcastKind::Recap)).is_err(), "no recap to send yet");

        // A correction: only after an announcement, only for words the list hasn't been sent.
        let correct = |id: &str, sha: &str| HubEvent::ChapterBroadcastSent { broadcast_id: id.into(), broadcast_kind: BroadcastKind::Correction,
            event_id: "e1".into(), content_sha256: sha.into(), audience_count: 3, by: "lead".into(), via: AckVia::MemberAct,
            link_digest: None, proposal_id: None, confirmed_by: None, confirmed_via: None };
        let sha2 = format!("sha256:{}", "c".repeat(64));
        assert!(check(&c, &correct("c1", &sha)).is_err(), "the announced words are not a correction");
        assert!(check(&c, &correct("c1", &sha2)).is_err(), "not what the event shows");
        fold(&mut c, &list(true, Some(&sha2)), Utc::now(), 40);
        assert!(check(&c, &correct("c1", &sha2)).is_ok());
        fold(&mut c, &correct("c1", &sha2), Utc::now(), 41);
        assert!(check(&c, &correct("c2", &sha2)).is_err(), "the same correction isn't sent twice");
        fold(&mut c, &list(true, Some(&sha)), Utc::now(), 42);
        assert!(check(&c, &correct("c3", &sha)).is_err(), "back to the announced words: they were sent");
        fold(&mut c, &list(false, None), Utc::now(), 5);
        assert!(c.events["e1"].listing.is_none());
        fold(&mut c, &HubEvent::ChapterEventClosed { event_id: "e1".into(), by: "lead".into(), via: AckVia::Link, link_digest: None,
            closed_at: Utc::now() }, Utc::now(), 6);
        assert!(check(&c, &list(true, Some(&sha))).is_err(), "an event that is over isn't listed as coming");
        fold(&mut c, &recap(true, Some(&sha)), Utc::now(), 7);
        fold(&mut c, &cast("b2", BroadcastKind::Recap), Utc::now(), 8);
        assert_eq!(c.broadcasts.len(), 3, "the announcement, its correction and the recap");
        fold(&mut c, &recap(false, None), Utc::now(), 9);
        assert!(c.events["e1"].recap.is_none());
        // A broadcast can wait for a second hand.
        assert!(SECOND_HAND_ACTIONS.contains(&"chapter_broadcast_sent"));
        assert!(second_hand_of(&cast("b3", BroadcastKind::Recap)).is_some());
    }

    #[test]
    fn an_event_moves_once_per_look_and_never_after_it_is_over() {
        let mut c = with_committee();
        let (t0, hour) = (Utc::now(), chrono::Duration::hours(1));
        fold(&mut c, &HubEvent::ChapterEventPlanned { event_id: "e1".into(), title: "Demo night".into(), starts_at: t0,
            committee_id: "k1".into(), owner: party("lead"), backup: party("mem"), planned_by: "lead".into(), via: AckVia::Link,
            link_digest: None }, t0, 2);
        let item = |id: &str, window_hours: u32| ItemDate { commitment_id: id.into(), target_at: t0, window_hours };
        let moved = |from: DateTime<Utc>, to: DateTime<Utc>, items: Vec<ItemDate>| HubEvent::ChapterEventMoved { event_id: "e1".into(),
            from, starts_at: to, items, by: "lead".into(), via: AckVia::Link, link_digest: None };
        assert!(check(&c, &moved(t0, t0, vec![])).is_err(), "the same time is no move");
        assert!(check(&c, &moved(t0 + hour, t0 + hour * 2, vec![])).is_err(), "not the date it has");
        assert!(check(&c, &moved(t0, t0 + hour, vec![item("i", 5), item("i", 6)])).is_err(), "one date per item");
        assert!(check(&c, &moved(t0, t0 + hour, vec![item("i", 0)])).is_err(), "a window is at least an hour");
        let first = moved(t0, t0 + hour, vec![item("i", 5)]);
        fold(&mut c, &first, t0, 5);
        assert_eq!(c.events["e1"].starts_at, t0 + hour);
        assert!(c.events["e1"].moved_since(4) && !c.events["e1"].moved_since(5));
        assert_eq!((c.events["e1"].date_at(4), c.events["e1"].date_at(5)), (t0, t0 + hour));
        assert!(check(&c, &first).is_err(), "the same entry again was written against the old date");
        // Whoever moved it is known by one id once they join.
        rebind(&mut c, "lead", "member");
        assert_eq!(c.events["e1"].moves[0].by, "member");
        fold(&mut c, &HubEvent::ChapterEventClosed { event_id: "e1".into(), by: "member".into(), via: AckVia::Link,
            link_digest: None, closed_at: t0 }, t0, 6);
        assert!(check(&c, &moved(t0 + hour, t0 + hour * 3, vec![])).is_err(), "over");
    }

    fn step(id: &str, label: &str, days_before: i64, optional: bool) -> ChecklistStep {
        ChecklistStep { id: id.into(), label: label.into(), days_before, team: None, optional, audience: None, skippable: false }
    }

    fn checklist_set(steps: Vec<ChecklistStep>) -> HubEvent {
        HubEvent::ChapterChecklistSet { steps, by: "lead".into(), via: AckVia::Link, link_digest: None,
            proposal_id: None, confirmed_by: None, confirmed_via: None }
    }

    #[test]
    fn a_checklist_step_reads_as_a_chapter_writes_it() {
        let st: ChecklistStep = serde_json::from_str(r#"{ "id": "sponsors", "label": "Confirm sponsors", "days_before": 28, "team": "partnership" }"#).unwrap();
        assert_eq!((st.team.as_deref(), st.optional), (Some("partnership"), false));
        let st: ChecklistStep = serde_json::from_str(r#"{ "id": "swag", "label": "Order swag", "days_before": -2, "optional": true }"#).unwrap();
        assert_eq!((st.team, st.optional, st.days_before), (None, true, -2));
        // What isn't there isn't written: a step with no team and not optional is three fields.
        let plain = serde_json::to_value(step("a", "A", 1, false)).unwrap();
        assert_eq!(plain, serde_json::json!({ "id": "a", "label": "A", "days_before": 1 }));
        // An audience reads and writes as the list it is; absent, it isn't written.
        let st: ChecklistStep = serde_json::from_str(r#"{ "id": "recap", "label": "Send recap", "days_before": -5, "team": "partnership", "audience": ["partnership", "chapter-leads"] }"#).unwrap();
        assert_eq!(st.audience.as_deref(), Some(&["partnership".to_string(), "chapter-leads".to_string()][..]));
        assert_eq!(serde_json::to_value(&st).unwrap()["audience"], serde_json::json!(["partnership", "chapter-leads"]));
        assert!(!serde_json::to_value(step("a", "A", 1, false)).unwrap().as_object().unwrap().contains_key("audience"));
        // Skippable reads as written and is written only when true.
        let st: ChecklistStep = serde_json::from_str(r#"{ "id": "photos", "label": "Book photographer", "days_before": 28, "skippable": true }"#).unwrap();
        assert!(st.skippable && !st.optional);
        assert_eq!(serde_json::to_value(&st).unwrap()["skippable"], serde_json::json!(true));
        assert!(!serde_json::to_value(step("a", "A", 1, false)).unwrap().as_object().unwrap().contains_key("skippable"));
    }

    #[test]
    fn a_checklist_is_checked_before_it_is_the_chapter_s() {
        let c = Chapter::default();
        let ok = vec![step("leads", "Name two event leads", 56, false), step("swag", "Order swag", 14, true)];
        assert!(check(&c, &checklist_set(ok.clone())).is_ok());
        let refused = |steps: Vec<ChecklistStep>| check(&c, &checklist_set(steps)).unwrap_err().to_string();
        assert!(refused(vec![]).contains("1 to 40 steps"));
        assert!(refused((0..41).map(|i| step(&format!("s{i}"), "Step", 1, false)).collect()).contains("1 to 40 steps"));
        assert!(check(&c, &checklist_set((0..40).map(|i| step(&format!("s{i}"), &format!("Step {i}"), 1, false)).collect())).is_ok());
        for bad in ["", "Leads", "lead_s", "lead s", "é", &"a".repeat(33)] {
            assert!(refused(vec![step(bad, "Step", 1, false)]).contains("must be 1 to 32"), "{bad:?}");
        }
        assert!(check(&c, &checklist_set(vec![step(&"a".repeat(32), "Step", 1, false)])).is_ok());
        assert!(refused(vec![step("a", "A", 1, false), step("a", "B", 2, false)]).contains("used twice"));
        assert!(refused(vec![step("a", "Book room", 1, false), step("b", "book Room", 2, false)])
            .contains("used by another step"), "labels are unique, ignoring case");
        assert!(refused(vec![step("a", "", 1, false)]).contains("is empty"));
        assert!(refused(vec![step("a", "   ", 1, false)]).contains("is empty"));
        assert!(refused(vec![step("a", &"x".repeat(41), 1, false)]).contains("at most 40"));
        assert!(check(&c, &checklist_set(vec![step("a", &"é".repeat(40), 1, false)])).is_ok(), "characters, not bytes");
        assert!(refused(vec![step("a", "Two\nlines", 1, false)]).contains("one line"));
        assert!(refused(vec![step("a", " padded", 1, false)]).contains("spaces at its ends"));
        assert!(refused(vec![step("a", "A", 366, false)]).contains("-60 to 365"));
        assert!(refused(vec![step("a", "A", -61, false)]).contains("-60 to 365"));
        assert!(check(&c, &checklist_set(vec![step("a", "A", 365, false), step("b", "B", -60, false)])).is_ok());
        let teamed = |team: &str| ChecklistStep { team: Some(team.into()), ..step("a", "A", 1, false) };
        assert!(check(&c, &checklist_set(vec![teamed(&"m".repeat(40))])).is_ok());
        assert!(refused(vec![teamed(&"m".repeat(41))]).contains("at most 40"));
        assert!(refused(vec![step("a", "A", 1, true), step("b", "B", 1, true)]).contains("isn't optional"));
        let seen_by = |roles: &[&str]| ChecklistStep { audience: Some(roles.iter().map(|r| r.to_string()).collect()), ..step("a", "A", 1, false) };
        assert!(check(&c, &checklist_set(vec![seen_by(&["partnership", "chapter-leads"])])).is_ok());
        assert!(check(&c, &checklist_set(vec![seen_by(&["event-team"])])).is_ok());
        assert!(check(&c, &checklist_set(vec![seen_by(&[&"r".repeat(32)])])).is_ok());
        let eight: Vec<String> = (0..8).map(|i| format!("r{i}")).collect();
        assert!(check(&c, &checklist_set(vec![seen_by(&eight.iter().map(String::as_str).collect::<Vec<_>>())])).is_ok());
        let nine: Vec<String> = (0..9).map(|i| format!("r{i}")).collect();
        assert!(refused(vec![seen_by(&nine.iter().map(String::as_str).collect::<Vec<_>>())]).contains("1 to 8 roles"));
        assert!(refused(vec![seen_by(&[])]).contains("1 to 8 roles"), "an empty audience is refused, not read as nobody");
        for bad in ["", "Partnership", "lead_support", "lead support", "é", &"r".repeat(33)] {
            assert!(refused(vec![seen_by(&[bad])]).contains("must be 1 to 32"), "{bad:?}");
        }
        assert!(refused(vec![seen_by(&["partnership", "partnership"])]).contains("named twice"));
        // A well-formed id that names no role this chapter has is accepted, on purpose: no role
        // registry exists yet, so a misspelling can't be told from a role not yet seated (R5:
        // S3 refuses it at plan time). This pins that it's accepted, not refused.
        assert!(c.roles.is_empty());
        let unseated = checklist_set(vec![seen_by(&["partnershp"])]);
        assert!(check(&c, &unseated).is_ok(), "an unknown role id is S3's refusal, not this slice's");
        // A skippable step still counts as one every event gets; it is the job that may be skipped.
        let skippable = ChecklistStep { skippable: true, ..step("a", "A", 1, false) };
        assert!(check(&c, &checklist_set(vec![skippable])).is_ok());
        let unsigned = HubEvent::ChapterChecklistSet { steps: ok, by: String::new(), via: AckVia::Link, link_digest: None,
            proposal_id: None, confirmed_by: None, confirmed_via: None };
        assert!(check(&c, &unsigned).is_err());
    }

    #[test]
    fn the_last_checklist_set_is_the_chapter_s() {
        let mut c = Chapter::default();
        assert!(c.checklist.is_none());
        let t0 = Utc::now();
        fold(&mut c, &checklist_set(vec![step("a", "A", 1, false)]), t0, 1);
        fold(&mut c, &checklist_set(vec![step("b", "B", 2, false), step("c", "C", -3, true)]), t0, 2);
        // One that would be refused changes nothing on replay.
        fold(&mut c, &checklist_set(vec![step("d", "D", 1, true)]), t0, 3);
        let set = c.checklist.as_ref().unwrap();
        assert_eq!((set.index, set.steps.len(), set.steps[1].days_before), (2, 2, -3));
        // It can wait for a second hand like the other acts that can.
        assert!(SECOND_HAND_ACTIONS.contains(&checklist_set(vec![]).kind()));
    }

}
