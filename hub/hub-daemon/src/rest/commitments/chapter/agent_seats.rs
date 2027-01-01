//! An AI agent in a role (`hub/docs/PRD_CHAPTER_ROLES_INTAKE_MEMBERSHIP.md` §6, Q4, Q5, Q8;
//! `PRD_JOINED_SITE_ROLE_SCOPED_VISIBILITY.md` R2, R7).
//!
//! The rules are `hub_lib::agent_seats`. This file brings the clock, the key the agent signs in
//! with, the routes, and what an agent may reach from its seat.
//!
//! **How an agent gets a role.** Whoever may assign the role (a chapter lead for any role, a
//! committee's lead for that committee's roles) names the agent, a term and a human backup
//! (`POST /app/v1/agent-seats`). That one act is the assignment and its acceptance (Q4). The answer
//! carries the seat's key, once: the agent sends it as `Authorization: Bearer <key>`, to `/app/v1`
//! or to the MCP door (`/mcp`). Anyone who may end the seat can ask for a fresh key later.
//!
//! **How it acts.** A seat's key makes the caller its backup, weighed as an agent (`agent_link`):
//! so every check and every rule a person's assistant meets applies, and the backup's own power is
//! the ceiling. On top of that, a write reaches only what the seat's role reaches ([`Reach`]): a
//! committee seat that committee's work, a lead's acts only from a lead's seat, nothing that is the
//! backup's own (their preferences, addresses, sessions, what waits for them to confirm). After
//! each write the hub records who really did it: `agent_seat_acted`, naming the seat, so the
//! record reads "agent X, in role R, backed by H".
//!
//! **How it ends.** At its term, by the sweep (`agent_seat_ended`, `term_ended`), and the key stops
//! at once because every use reads the seat. Earlier by its backup, by whoever granted it, or by
//! any human chapter lead alone (Q8), or by the agent handing it back.

use super::*;
use hub_lib::agent_seats::{self as seats, AgentRef, AgentSeat, SeatEnd, SeatRole};
use hub_lib::chapter_roles::Term;
use serde::Serialize;

const SEAT_LABEL: &[u8] = b"web4-hub agent seat v1\n";
/// The agent id the hub gives an agent the granter didn't identify.
const HUB_AGENT_PREFIX: &str = "hub-agent:";

fn forbidden(m: impl Into<String>) -> ApiError {
    ApiError { status: StatusCode::FORBIDDEN, message: m.into() }
}

/// The key an agent signs in with: the seat's id, good until the seat's term ends. Nothing
/// records it; ending the seat stops every key minted for it.
pub(crate) fn mint_seat_key(key: &[u8; 32], seat: &AgentSeat) -> String {
    mint_token(SEAT_LABEL, key, &[&seat.seat_id], seat.term.ends_at)
}

/// The seat a key names.
pub(crate) fn read_seat_key(key: &[u8; 32], token: &str, now: DateTime<Utc>) -> Result<String, LinkError> {
    let (f, _) = read_token(SEAT_LABEL, key, token, 1, now)?;
    Ok(f[0].clone())
}

/// The seat behind a key, if it may act at `now`. Read at every use, so an ended seat, or one
/// past its term that the sweep hasn't recorded yet, acts no more.
pub(crate) fn live_seat<'a>(state: &'a HubState, seat_id: &str, now: DateTime<Utc>) -> Result<&'a AgentSeat, ApiError> {
    let seat = state.chapter.agent_seats.get(seat_id)
        .ok_or_else(|| ApiError::unauthorized("that agent's seat isn't here"))?;
    if seat.ended.is_some() || now >= seat.term.ends_at {
        return Err(ApiError::unauthorized("that agent's seat has ended; ask whoever gave it the role for a new one"));
    }
    if seat.pending {
        return Err(ApiError::unauthorized("that agent's seat is waiting for a second chapter lead to confirm it"));
    }
    Ok(seat)
}

// ---------------------------------------------------------------------------------------------
// What a seat reaches
// ---------------------------------------------------------------------------------------------

/// What a write touches, so a seat can be held to its role. A route names its reach; one that
/// names none is [`Reach::Personal`], which no seat reaches.
#[derive(Clone, Debug)]
pub(crate) enum Reach {
    /// The caller's own: preferences, addresses, sessions, confirming what waits for them.
    Personal,
    /// The whole chapter (its checklist, a note to the chapter leads): a Chapter-lead seat.
    Chapter,
    /// A committee's work. `lead`: an act of the committee's leads.
    Committee { id: String, lead: bool },
    Job(String),
    Event { id: String, lead: bool },
    Need { id: String, lead: bool },
    /// The seat routes themselves, which check the seat on their own.
    Seats,
}

/// Whether `seat` reaches `reach`. Refused with a reason that names the role.
pub(crate) fn seat_reaches(state: &HubState, seat: &AgentSeat, reach: &Reach) -> Result<(), ApiError> {
    let out_of_role = || forbidden(format!(
        "an agent in the role \"{}\" can't do that: it is outside the role", seat_role_name(state, &seat.role)));
    let committee = seat.role.committee();
    let leads = matches!(seat.role, SeatRole::CommitteeLead { .. });
    let in_committee = |id: &str, lead: bool| committee == Some(id) && (!lead || leads);
    let ok = match (reach, &seat.role) {
        (Reach::Personal, _) => return Err(forbidden(
            "an agent in a role can't do that: it belongs to its backup, not to the role")),
        (Reach::Seats, _) | (_, SeatRole::ChapterLead) => true,
        (Reach::Chapter, _) => false,
        (Reach::Committee { id, lead }, _) => in_committee(id, *lead),
        (Reach::Job(id), role) => match state.commitments.get(id) {
            None => true, // the route says it isn't there
            Some(c) => match role {
                SeatRole::Intake => is_chapter_email(state, c),
                _ => ch::committee_of_role(&c.leads_role).is_some_and(|k| in_committee(k, false)),
            },
        },
        (Reach::Event { id, lead }, _) => match state.chapter.events.get(id) {
            None => true,
            Some(e) => in_committee(&e.committee_id, *lead),
        },
        (Reach::Need { id, lead }, _) => match state.chapter.needs.get(id) {
            None => true,
            Some(n) => in_committee(&n.committee_id, *lead),
        },
    };
    if ok { Ok(()) } else { Err(out_of_role()) }
}

// ---------------------------------------------------------------------------------------------
// Views
// ---------------------------------------------------------------------------------------------

/// What a role is called, as people read it.
pub(crate) fn seat_role_name(state: &HubState, role: &SeatRole) -> String {
    match role {
        SeatRole::ChapterLead => "Chapter lead".into(),
        SeatRole::Intake => "Intake (the chapter's email)".into(),
        SeatRole::CommitteeMember { committee_id } => committee_name(state, committee_id),
        SeatRole::CommitteeLead { committee_id } => format!("{} lead", committee_name(state, committee_id)),
    }
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct SeatActView {
    pub operation: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub record_index: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub proposal_id: Option<String>,
    pub at: DateTime<Utc>,
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct SeatEndView {
    pub how: SeatEnd,
    pub at: DateTime<Utc>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub by: Option<PersonView>,
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum SeatState {
    Active,
    /// Waiting for a second chapter lead.
    Waiting,
    Ended,
}

/// One agent's seat, as a chapter person reads it.
#[derive(Clone, Debug, Serialize)]
pub(crate) struct SeatView {
    pub seat_id: String,
    pub role: SeatRole,
    pub role_name: String,
    pub agent: AgentRef,
    pub ends_at: DateTime<Utc>,
    /// The same moment in the chapter's own time.
    pub ends_day: String,
    pub backup: PersonView,
    pub granted_by: PersonView,
    /// The agent that granted it, when an agent in a Chapter-lead seat did.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub granted_by_agent: Option<AgentRef>,
    pub granted_at: DateTime<Utc>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub confirmed_by: Option<PersonView>,
    pub state: SeatState,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ended: Option<SeatEndView>,
    /// What the agent did in this seat, latest last.
    pub acts: Vec<SeatActView>,
    /// The caller may end it now.
    pub can_end: bool,
    /// The caller may confirm it (a second chapter lead).
    pub can_confirm: bool,
    /// The caller may ask for a fresh key for the agent.
    pub can_rekey: bool,
}

fn pv(state: &HubState, book: &ContactBook, id: &str) -> PersonView {
    let id = state.invites.canonical_id(id);
    PersonView { name: name_by_id(state, book, &id), id }
}

fn seat_state(seat: &AgentSeat, now: DateTime<Utc>) -> SeatState {
    if seat.ended.is_some() || now >= seat.term.ends_at || (seat.pending && now >= seat.pending_until()) {
        SeatState::Ended
    } else if seat.pending {
        SeatState::Waiting
    } else {
        SeatState::Active
    }
}

/// Who is looking at the seats: a person, or an agent in a seat of its own.
pub(crate) struct Looker<'a> {
    pub me: &'a str,
    pub seat: Option<&'a str>,
}

fn may_end(state: &HubState, seat: &AgentSeat, who: &Looker) -> bool {
    match who.seat {
        Some(mine) => mine == seat.seat_id,
        None => who.me == seat.backup.party_id || who.me == seat.by || is_chapter_lead(state, who.me),
    }
}

pub(crate) fn seat_view(state: &HubState, book: &ContactBook, seat: &AgentSeat, who: &Looker, now: DateTime<Utc>) -> SeatView {
    let st = seat_state(seat, now);
    let open = st != SeatState::Ended;
    let person = who.seat.is_none();
    SeatView {
        seat_id: seat.seat_id.clone(),
        role: seat.role.clone(),
        role_name: seat_role_name(state, &seat.role),
        agent: seat.agent.clone(),
        ends_at: seat.term.ends_at,
        ends_day: seat.term.ends_at.with_timezone(&chapter_offset()).format("%a %b %-d, %-I:%M %p").to_string(),
        backup: pv(state, book, &seat.backup.party_id),
        granted_by: pv(state, book, &seat.by),
        granted_by_agent: seat.by_seat.as_deref().and_then(|g| state.chapter.agent_seats.get(g)).map(|g| g.agent.clone()),
        granted_at: seat.at,
        confirmed_by: seat.confirmed_by.as_deref().map(|c| pv(state, book, c)),
        state: st,
        ended: seat.ended.as_ref().map(|e| SeatEndView { how: e.how, at: e.at, by: e.by.as_deref().map(|b| pv(state, book, b)) }),
        acts: seat.acts.iter().map(|a| SeatActView { operation: a.operation.clone(), record_index: a.record_index,
            proposal_id: a.proposal_id.clone(), at: a.at }).collect(),
        can_end: seat.ended.is_none() && may_end(state, seat, who),
        can_confirm: person && st == SeatState::Waiting && who.me != seat.by && is_chapter_lead(state, who.me),
        can_rekey: person && open && may_end(state, seat, who),
    }
}

/// A role the caller may give an agent, with who could be its backup.
#[derive(Clone, Debug, Serialize)]
pub(crate) struct GrantableRole {
    pub role: SeatRole,
    pub role_name: String,
    /// People who may be the seat's backup: they hold the role, or could. The caller first when
    /// they may.
    pub backups: Vec<PersonView>,
}

/// Every role `who` may give an agent now (R7: only roles in the granter's own scope).
pub(crate) fn grantable(state: &HubState, book: &ContactBook, who: &Looker, now: DateTime<Utc>) -> Vec<GrantableRole> {
    let mut roles: Vec<SeatRole> = Vec::new();
    let leads = match who.seat {
        // An agent in a Chapter-lead seat gives ordinary roles only (Q5).
        Some(id) => live_seat(state, id, now).is_ok_and(|s| s.role == SeatRole::ChapterLead),
        None => is_chapter_lead(state, who.me),
    };
    if leads {
        if who.seat.is_none() {
            roles.push(SeatRole::ChapterLead);
        }
        if state.chapter.roles.contains_key(&hub_lib::chapter_roles::ChapterRole::Intake) {
            roles.push(SeatRole::Intake);
        }
    }
    let mut ks: Vec<&Committee> = state.chapter.live_committees().filter(|k| !k.inbox).collect();
    ks.sort_by_key(|k| k.name.to_lowercase());
    for k in ks {
        if leads || (who.seat.is_none() && is_lead_of(state, k, who.me)) {
            roles.push(SeatRole::CommitteeMember { committee_id: k.committee_id.clone() });
            roles.push(SeatRole::CommitteeLead { committee_id: k.committee_id.clone() });
        }
    }
    let people = chapter_people(state);
    roles.into_iter().map(|role| {
        // An agent's grant is backed by its own backup; nobody else can be named for it.
        let mut backups: Vec<PersonView> = people.iter()
            .filter(|p| if who.seat.is_some() { p.party_id == who.me } else { true })
            .filter(|p| seats::may_back(&state.chapter, &role, &p.party_id))
            .map(|p| pv(state, book, &p.party_id)).collect();
        if let Some(i) = backups.iter().position(|b| b.id == who.me) {
            let me = backups.remove(i);
            backups.insert(0, me);
        }
        GrantableRole { role_name: seat_role_name(state, &role), role, backups }
    }).filter(|g| !g.backups.is_empty()).collect()
}

/// `GET /app/v1/agent-seats`: who is an agent in which role.
#[derive(Clone, Debug, Serialize)]
pub(crate) struct SeatsView {
    pub seats: Vec<SeatView>,
    /// The roles the caller may give an agent, with who could back each.
    pub can_grant: Vec<GrantableRole>,
    pub max_term_days: i64,
    pub default_term_days: i64,
}

#[derive(Debug, Default, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SeatsQuery {
    /// `chapter_lead`, `intake`, `committee_member` or `committee_lead`.
    pub role: Option<String>,
    pub committee_id: Option<String>,
    /// `1`: ended seats too.
    pub all: Option<String>,
}

fn role_kind(role: &SeatRole) -> &'static str {
    match role {
        SeatRole::ChapterLead => "chapter_lead",
        SeatRole::Intake => "intake",
        SeatRole::CommitteeMember { .. } => "committee_member",
        SeatRole::CommitteeLead { .. } => "committee_lead",
    }
}

pub(crate) fn seats_view(state: &HubState, book: &ContactBook, who: &Looker, q: &SeatsQuery, now: DateTime<Utc>) -> SeatsView {
    let all = q.all.as_deref() == Some("1");
    let mut list: Vec<&AgentSeat> = state.chapter.agent_seats.values()
        .filter(|s| all || seat_state(s, now) != SeatState::Ended)
        .filter(|s| q.role.as_deref().is_none_or(|r| r == role_kind(&s.role)))
        .filter(|s| q.committee_id.as_deref().is_none_or(|k| s.role.committee() == Some(k)))
        .collect();
    list.sort_by_key(|s| (s.role.clone(), s.at));
    SeatsView {
        seats: list.into_iter().map(|s| seat_view(state, book, s, who, now)).collect(),
        can_grant: grantable(state, book, who, now),
        max_term_days: seats::MAX_TERM_DAYS,
        default_term_days: seats::DEFAULT_TERM_DAYS,
    }
}

/// `GET /app/v1/agent-seat`: an agent's own answer to "what role am I in".
#[derive(Clone, Debug, Serialize)]
pub(crate) struct MySeatView {
    pub agent_seat: SeatView,
    /// What the seat reaches, in words.
    pub reach: String,
    /// What the agent can never do from it.
    pub limits: Vec<&'static str>,
}

pub(crate) fn my_seat_view(state: &HubState, book: &ContactBook, seat: &AgentSeat, now: DateTime<Utc>) -> MySeatView {
    let who = Looker { me: &seat.backup.party_id, seat: Some(&seat.seat_id) };
    let name = seat_role_name(state, &seat.role);
    let reach = match &seat.role {
        SeatRole::ChapterLead => "The chapter's work, as a chapter lead, within what your backup may do. You may give an agent \
            an ordinary role (not Chapter lead), backed by your own backup.".to_string(),
        SeatRole::Intake => "The chapter's email: the jobs it opens.".to_string(),
        SeatRole::CommitteeMember { .. } => format!("{name}'s work: its jobs, its needs, writing to it."),
        SeatRole::CommitteeLead { .. } => format!("{name}'s work, as its lead: its plan, needs, events and jobs."),
    };
    MySeatView {
        agent_seat: seat_view(state, book, seat, &who, now),
        reach,
        limits: vec![
            "Everything you do is recorded as done by you, in this role, backed by your backup.",
            "You can't send messages to other people on your own, or confirm something waiting for a second person.",
            "You can't name a chapter lead, end another agent's seat, or change who backs you.",
            "You can't touch your backup's own things: their preferences, addresses, sessions or what waits for them.",
            "Your seat ends at its term, or sooner if a person ends it. Your key stops then.",
        ],
    }
}

// ---------------------------------------------------------------------------------------------
// Acts
// ---------------------------------------------------------------------------------------------

#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct AgentBody {
    pub label: String,
    /// The agent's own identifier: its LCT, or any id it is known by. Left out: the hub gives one.
    #[serde(default)]
    pub agent_id: Option<String>,
}

#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct GrantSeatBody {
    pub role: SeatRole,
    pub agent: AgentBody,
    /// `YYYY-MM-DD` (the end of that day, in the chapter's own time) or an RFC 3339 moment.
    pub ends_at: String,
    /// The person who answers for the agent. Left out: the granter.
    #[serde(default)]
    pub backup: Option<String>,
}

/// When a term ends, read from what the granter said. Within [`seats::MAX_TERM_DAYS`].
pub(crate) fn term_end(said: &str, now: DateTime<Utc>) -> Result<DateTime<Utc>, ApiError> {
    let said = said.trim();
    let max = now + chrono::Duration::days(seats::MAX_TERM_DAYS);
    let too_far = || ApiError::bad_request(format!("an agent's term is at most {} days", seats::MAX_TERM_DAYS));
    let at = if let Ok(d) = chrono::NaiveDate::parse_from_str(said, "%Y-%m-%d") {
        let today = now.with_timezone(&chapter_offset()).date_naive();
        if d > today + chrono::Duration::days(seats::MAX_TERM_DAYS) {
            return Err(too_far());
        }
        let end = d.and_hms_opt(23, 59, 59).expect("a time of day")
            .and_local_timezone(chapter_offset()).single().ok_or_else(|| ApiError::bad_request("that date didn't read"))?;
        end.with_timezone(&Utc)
    } else {
        let at = DateTime::parse_from_rfc3339(said)
            .map_err(|_| ApiError::bad_request("give the end date as YYYY-MM-DD"))?.with_timezone(&Utc);
        if at > max {
            return Err(too_far());
        }
        at
    };
    if at <= now {
        return Err(ApiError::bad_request("an agent's term has to end in the future"));
    }
    Ok(at)
}

/// What granting a seat gives back.
pub(crate) struct Granted {
    pub seat_id: String,
    pub index: u64,
    pub pending: bool,
    pub key: String,
}

/// Give an agent a seat in a role. The caller holds [`COMMITMENT_LOCK`].
///
/// surface: agent_seat_grant   act: give an AI agent a role, for a term, with a human backup
/// S: medium/reversible [construct: a term of at most 90 days; any human chapter lead, the backup or the
///    granter ends it at once; the agent acts as its backup's assistant, within the role]
/// R: n/a [construct: the public listener; reachability grants nothing]
/// W: pass [construct: a chapter lead, or a committee's lead for its roles; an agent only from a live
///    Chapter-lead seat, for ordinary roles, backed by its own backup (Q5)]
/// O: pass [construct: COMMITMENT_LOCK; hub_lib::agent_seats::check before witness]
/// A: pass [construct: AgentSeated carries role, agent, term, backup, by, via and by_seat]
/// V: present [construct: a Chapter-lead seat is the person's own act, and waits for a second human lead
///    when there is one (Q1); agent_seat_confirmed]
/// verdict: PASS
pub(crate) async fn grant_seat(
    s: &RestState, body: GrantSeatBody, me: &str, ev: Evidence, acting: Option<&str>, digest: Option<String>,
) -> Result<Granted, ApiError> {
    let now = Utc::now();
    let state = prepare(s, now).await?;
    if let Some(id) = acting {
        let mine = live_seat(&state, id, now)?;
        if mine.role != SeatRole::ChapterLead {
            return Err(forbidden("only an agent in a chapter lead's seat can give an agent a role"));
        }
        if !body.role.is_ordinary() {
            return Err(forbidden("an agent can't name a chapter lead: a person does that"));
        }
    } else {
        let may = is_chapter_lead(&state, me) || body.role.committee()
            .and_then(|k| state.chapter.committees.get(k)).is_some_and(|k| !k.retired && is_lead_of(&state, k, me));
        if !may {
            return Err(forbidden("only a chapter lead, or a lead of the committee for its own roles, can give an agent a role"));
        }
        if body.role == SeatRole::ChapterLead && !ev.via.is_persons_own() {
            return Err(forbidden("naming a chapter lead is something a person does themselves, not their assistant"));
        }
    }
    let ends_at = term_end(&body.ends_at, now)?;
    let backup_id = match (&body.backup, acting) {
        (Some(b), None) => state.invites.canonical_id(b.trim()),
        (Some(b), Some(_)) if state.invites.canonical_id(b.trim()) != me =>
            return Err(forbidden("an agent gives a role backed by its own backup")),
        _ => me.to_string(),
    };
    let backup = known_party(&state, &backup_id, "backup")?;
    let seat_id = ch::new_id();
    let label = body.agent.label.trim().to_string();
    let agent_id = body.agent.agent_id.as_deref().map(str::trim).filter(|a| !a.is_empty())
        .map(str::to_string).unwrap_or_else(|| format!("{HUB_AGENT_PREFIX}{seat_id}"));
    let pending = body.role == SeatRole::ChapterLead && acting.is_none() && seats::needs_second_lead(&state.chapter, me);
    let event = HubEvent::AgentSeated {
        seat_id: seat_id.clone(), role: body.role.clone(), agent: AgentRef { agent_id, label },
        term: Term { ends_at }, backup, by: me.to_string(), via: ev.via, by_seat: acting.map(str::to_string),
        pending, link_digest: digest.clone(),
    };
    let law_role = if is_chapter_lead(&state, me) { LEAD_ROLE } else { PERSON_ROLE };
    let out = governed_act(s, law_role, event, me, ev, digest).await?;
    let index = out.index().ok_or_else(|| ApiError::conflict("that can't wait for someone else"))?;
    let key = {
        let ledger = s.ledger.lock().await;
        let after = s.projected(&ledger);
        let seat = after.chapter.agent_seats.get(&seat_id).ok_or_else(|| ApiError::conflict("the seat wasn't recorded"))?;
        mint_seat_key(&link_key_or_create(&s.paths.root).map_err(ApiError::internal)?, seat)
    };
    Ok(Granted { seat_id, index, pending, key })
}

fn seat_of<'a>(state: &'a HubState, seat_id: &str) -> Result<&'a AgentSeat, ApiError> {
    state.chapter.agent_seats.get(seat_id).ok_or_else(|| ApiError::not_found("there's no such agent seat"))
}

/// End an agent's seat now. The caller holds [`COMMITMENT_LOCK`].
///
/// surface: agent_seat_end   act: end an agent's place in a role early
/// S: low/reversible [construct: the role can be given again; the agent's key stops at its next use]
/// R: n/a   W: pass [construct: its backup, whoever granted it, or any human chapter lead alone (Q8); an agent
///    only its own seat; a Chapter-lead seat on the person's own evidence]
/// O: pass [construct: COMMITMENT_LOCK; hub_lib::agent_seats::check]   A: pass [construct: AgentSeatEnded carries how, by, via]
/// V: n/a (this is the veto)
/// verdict: PASS
pub(crate) async fn end_seat(
    s: &RestState, seat_id: &str, me: &str, via: AckVia, acting: Option<&str>,
) -> Result<u64, ApiError> {
    let state = prepare(s, Utc::now()).await?;
    let seat = seat_of(&state, seat_id)?;
    if seat.ended.is_some() {
        return Err(ApiError::conflict("that agent's seat has already ended"));
    }
    let event = match acting {
        Some(mine) if mine == seat_id => HubEvent::AgentSeatEnded { seat_id: seat_id.to_string(), how: SeatEnd::HandedBack,
            by: Some(me.to_string()), via: Some(via), by_seat: Some(mine.to_string()) },
        Some(_) => return Err(forbidden("an agent can end only its own seat")),
        None => {
            if !may_end(&state, seat, &Looker { me, seat: None }) {
                return Err(forbidden("its backup, whoever gave it the role, or a chapter lead can end an agent's seat"));
            }
            if seat.role == SeatRole::ChapterLead && !via.is_persons_own() {
                return Err(forbidden("ending a chapter lead's seat is something a person does themselves"));
            }
            HubEvent::AgentSeatEnded { seat_id: seat_id.to_string(), how: SeatEnd::Ended, by: Some(me.to_string()),
                via: Some(via), by_seat: None }
        }
    };
    // Ending a seat never waits on the chapter's law: stopping an agent has to work at once.
    chapter_witness(s, event).await
}

/// A second human chapter lead confirms an agent's Chapter-lead seat (Q1). The caller holds
/// [`COMMITMENT_LOCK`].
pub(crate) async fn confirm_seat(s: &RestState, seat_id: &str, me: &str, via: AckVia) -> Result<u64, ApiError> {
    let now = Utc::now();
    let state = prepare(s, now).await?;
    let seat = seat_of(&state, seat_id)?;
    if !seat.pending || seat.ended.is_some() {
        return Err(ApiError::conflict("that seat isn't waiting for anyone to confirm it"));
    }
    if now >= seat.pending_until() {
        return Err(ApiError { status: StatusCode::GONE, message: "that waited too long; give the role again".into() });
    }
    if me == seat.by || !is_chapter_lead(&state, me) {
        return Err(forbidden("a chapter lead other than the one who asked has to confirm it"));
    }
    if !via.is_persons_own() {
        return Err(forbidden("a person confirms a chapter lead themselves, not their assistant"));
    }
    chapter_witness(s, HubEvent::AgentSeatConfirmed { seat_id: seat_id.to_string(), confirmed_by: me.to_string(), confirmed_via: via }).await
}

/// A fresh key for a seat's agent, for whoever may end the seat. Minting writes nothing; every key
/// stops when the seat does.
pub(crate) async fn rekey_seat(s: &RestState, seat_id: &str, me: &str) -> Result<String, ApiError> {
    let now = Utc::now();
    let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
    let seat = seat_of(&state, seat_id)?;
    if seat_state(seat, now) == SeatState::Ended {
        return Err(ApiError::conflict("that agent's seat has ended"));
    }
    if !may_end(&state, seat, &Looker { me, seat: None }) {
        return Err(forbidden("its backup, whoever gave it the role, or a chapter lead can give its agent a key"));
    }
    Ok(mint_seat_key(&link_key_or_create(&s.paths.root).map_err(ApiError::internal)?, seat))
}

/// What the sweep ended: seats whose term ran out, and Chapter-lead seats nobody confirmed. The
/// caller holds [`COMMITMENT_LOCK`].
pub(crate) async fn settle_seats(s: &RestState, state: &HubState, now: DateTime<Utc>) -> Result<u32, ApiError> {
    let mut n = 0;
    for seat in state.chapter.agent_seats.values().filter(|x| x.ended.is_none()) {
        let how = if seat.pending && (now >= seat.pending_until() || now >= seat.term.ends_at) {
            SeatEnd::Lapsed
        } else if !seat.pending && now >= seat.term.ends_at {
            SeatEnd::TermEnded
        } else {
            continue;
        };
        chapter_witness(s, HubEvent::AgentSeatEnded { seat_id: seat.seat_id.clone(), how, by: None, via: None, by_seat: None }).await?;
        n += 1;
    }
    Ok(n)
}

/// What the agent should be told, with its key: where to use it.
pub(crate) fn key_answer(key: &str) -> serde_json::Value {
    let base = std::env::var("HUB_PUBLIC_BASE_URL").unwrap_or_default().trim_end_matches('/').to_string();
    serde_json::json!({
        "agent_key": key,
        "mcp_url": format!("{base}/mcp"),
        "app_url": format!("{base}/app/v1"),
        "how": "Send the key as: Authorization: Bearer <agent_key>. It is shown once; ask for a new one any time.",
    })
}

// ---------------------------------------------------------------------------------------------
// Routes
// ---------------------------------------------------------------------------------------------

/// `GET /app/v1/agent-seats`: the agents in roles, and the roles the caller may give one.
///
/// surface: app_agent_seats   act: none (a read by a chapter person)
/// S: low/reversible [construct: no write]   R: n/a
/// W: pass [construct: signed in; who holds a role is what every chapter person sees on the roster]
/// O: n/a   A: n/a (read)   V: n/a
/// verdict: PASS
pub(crate) async fn app_agent_seats(
    State(s): State<RestState>, axum::extract::Query(q): axum::extract::Query<SeatsQuery>, headers: axum::http::HeaderMap,
) -> Result<axum::response::Response, ApiError> {
    let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
    let caller = caller_of(&s, &state, &headers)?;
    let me = caller.viewer.party().ok_or_else(|| ApiError::unauthorized("sign in to see this"))?;
    let book = load_book(&s).unwrap_or_default();
    let who = Looker { me, seat: caller.seat.as_deref() };
    Ok(super::app_writes::json_answer(StatusCode::OK, &serde_json::to_value(seats_view(&state, &book, &who, &q, Utc::now()))
        .map_err(|e| ApiError::internal(e.into()))?))
}

/// `GET /app/v1/agent-seat`: for an agent, its own seat. Anyone else is told it isn't an agent's.
pub(crate) async fn app_my_seat(State(s): State<RestState>, headers: axum::http::HeaderMap) -> Result<axum::response::Response, ApiError> {
    let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
    let caller = caller_of(&s, &state, &headers)?;
    let id = caller.seat.ok_or_else(|| ApiError::not_found("this is for an agent in a role, signed in with its seat's key"))?;
    let book = load_book(&s).unwrap_or_default();
    let now = Utc::now();
    let seat = live_seat(&state, &id, now)?;
    Ok(super::app_writes::json_answer(StatusCode::OK, &serde_json::to_value(my_seat_view(&state, &book, seat, now))
        .map_err(|e| ApiError::internal(e.into()))?))
}

#[cfg(test)]
mod tests;
