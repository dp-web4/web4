//! The chapter layer's routes (`hub/docs/PRD_CHAPTER_PRODUCT.md`): what a volunteer sees.
//!
//! The rule for every surface here: **nobody does extra work.** Officers live in their email, so
//! everything is reachable from a link in an email they already got:
//!
//! - `/h/:token` is a person's chapter page: what needs them now, what they own and back up, the
//!   chapter's events, and who does what. The token is minted for one party, like a K4 movement
//!   link, and rides along in every nudge and notice. No login, nothing to install.
//! - `/h/:token/plan` (a lead) plans an event: name, date, owner, backup. The standard checklist
//!   becomes commitments in the event's group. Owner and backup each get ONE email for the whole
//!   event, not one per item.
//! - `/h/:token/e/:event_id` is the event's checklist and its record, in plain words, and where
//!   the owner or a lead closes it. Closing emails the recap to the committee.
//! - `/c/:token/pass/:committee_id` passes an inbound request to the committee it belongs with.
//! - `POST /admin/api/chapter/intake` is where the intake carrier hands over one email.
//! - `/admin/api/chapter/notices` is what the carrier should send besides nudges: a welcome with
//!   each person's chapter page, "you're on this event", and recaps.
//!
//! No page here uses a protocol word. The person reading is a volunteer, not an operator.

use super::*;
use std::collections::{BTreeMap, BTreeSet};
use hub_lib::chapter::{self as ch, Committee};
use hub_lib::commitments::Basis;

mod front_page;
mod front_text;
pub(crate) use front_page::*;
mod app;
pub(crate) use app::*;
mod plans;
pub(crate) use plans::*;
mod second_hand;
pub(crate) use second_hand::*;
mod signin;
pub(crate) use signin::*;
mod app_writes;
pub(crate) use app_writes::*;
mod citizens;
pub(crate) use citizens::*;
mod front_door;
pub(crate) use front_door::*;
mod mcp_door;
pub(crate) use mcp_door::*;
mod roles;
pub(crate) use roles::*;
mod reports;
pub(crate) use reports::*;
mod filtered;
pub(crate) use filtered::*;
mod messages;
pub(crate) use messages::*;
mod addresses;
pub(crate) use addresses::*;

const HOME_LABEL: &[u8] = b"web4-hub chapter home v1\n";
/// A chapter link minted after its person signed out everywhere: it also names their epoch.
const HOME_EPOCH_LABEL: &[u8] = b"web4-hub chapter home v2\n";
/// Inbound requests move fast: a day for the owner, a day for the backup, then the leads.
/// `HUB_CHAPTER_REQUEST_HOURS` changes the day (1 to 720), e.g. to rehearse within an hour.
fn request_ladder() -> Vec<u32> {
    let h = std::env::var("HUB_CHAPTER_REQUEST_HOURS").ok().and_then(|v| v.trim().parse::<u32>().ok())
        .filter(|h| (1..=commitments::MAX_WINDOW_HOURS).contains(h)).unwrap_or(24);
    vec![h, h]
}
/// After an item's target date passes in silence, the backup gets two days before the leads.
const BACKUP_WINDOW_HOURS: u32 = 48;
const MAX_EXCERPT_CHARS: usize = 4000;
const MAX_SUBJECT_CHARS: usize = 200;
const NOTICE_MAX_ATTEMPTS: u32 = 3;

/// The built-in checklist: what a chapter event needs, and how many days before the event each
/// should be done by. A lead unticks what doesn't apply. It applies until the chapter's leads set
/// the chapter's own ([`checklist_steps`], `POST /app/v1/checklist`).
///
/// It follows the chapter's own pipeline (core meeting 2026-10-27): the two people running the event
/// write the prospectus; Partnerships resources it (venue, sponsors); Marketing does the plan and the
/// Luma page; then speakers and the day-of. The fourth field names the committee that owns a step,
/// matched by name ("partnership", "marketing"); `None`, or no such committee with two people, means
/// the event's own owner and backup.
pub(crate) const DEFAULT_CHECKLIST: [(&str, &str, i64, Option<&str>); 5] = [
    ("prospectus", "Prospectus written", 35, None),
    ("venue", "Venue and sponsors confirmed", 21, Some("partnership")),
    ("marketing", "Marketing plan and Luma page live", 14, Some("marketing")),
    ("speakers", "Speakers confirmed", 10, None),
    ("dayof", "Day-of roles and run of show", 2, None),
];

/// The built-in checklist, as steps.
pub(crate) fn default_steps() -> Vec<ch::ChecklistStep> {
    DEFAULT_CHECKLIST.iter().map(|(id, label, days, team)| ch::ChecklistStep {
        id: id.to_string(), label: label.to_string(), days_before: *days, team: team.map(str::to_string), optional: false, audience: None, skippable: false,
    }).collect()
}

/// The chapter's event checklist: the one its leads set, else the built-in one. Every use of the
/// checklist reads it from here.
pub(crate) fn checklist_steps(state: &HubState) -> Vec<ch::ChecklistStep> {
    state.chapter.checklist.as_ref().map(|c| c.steps.clone()).unwrap_or_else(default_steps)
}

/// The checklist's revision as a planning form carries it: a digest of every step, in order, as
/// stored. A step removed, added, reordered or repurposed under the same id (new label, date, team
/// or optional flag) changes it, so a form rendered from an older checklist is known to be stale.
pub(crate) fn checklist_rev(steps: &[ch::ChecklistStep]) -> String {
    use sha2::Digest;
    let bytes = serde_json::to_vec(steps).unwrap_or_default();
    hex::encode(sha2::Sha256::digest(&bytes))[..16].to_string()
}

/// How a step's date reads next to it: "21 days before", "on the day", "2 days after".
pub(crate) fn step_when(days_before: i64) -> String {
    match days_before {
        0 => "on the day".to_string(),
        1 => "1 day before".to_string(),
        -1 => "1 day after".to_string(),
        d if d > 0 => format!("{d} days before"),
        d => format!("{} days after", -d),
    }
}

/// The committee a checklist step goes to, if the chapter has one that can take it.
fn team_for<'a>(state: &'a HubState, hint: Option<&str>, event_committee: &str) -> Option<&'a Committee> {
    let hint = hint?.trim().to_lowercase();
    if hint.is_empty() {
        return None;
    }
    state.chapter.live_committees()
        .find(|k| k.name.to_lowercase().contains(&hint) && k.committee_id != event_committee && k.intake_pair().is_some())
}

// ---------------------------------------------------------------------------------------------
// Time: the chapter's local time, from HUB_CHAPTER_UTC_OFFSET ("-08:00"). Unset is UTC.
// ---------------------------------------------------------------------------------------------

pub(crate) fn chapter_offset() -> chrono::FixedOffset {
    let utc = chrono::FixedOffset::east_opt(0).expect("zero offset");
    let Ok(v) = std::env::var("HUB_CHAPTER_UTC_OFFSET") else { return utc };
    let v = v.trim();
    let (sign, rest) = match v.chars().next() {
        Some('-') => (-1, &v[1..]),
        Some('+') => (1, &v[1..]),
        _ => (1, v),
    };
    let mut parts = rest.split(':');
    let h: i32 = parts.next().and_then(|h| h.parse().ok()).unwrap_or(0);
    let m: i32 = parts.next().and_then(|m| m.parse().ok()).unwrap_or(0);
    chrono::FixedOffset::east_opt(sign * (h * 3600 + m * 60)).unwrap_or(utc)
}

pub(crate) fn local_day(t: DateTime<Utc>) -> String {
    t.with_timezone(&chapter_offset()).format("%a %b %-d").to_string()
}

pub(crate) fn local_time(t: DateTime<Utc>) -> String {
    t.with_timezone(&chapter_offset()).format("%a %b %-d, %-I:%M %p").to_string()
}

fn parse_local(date: &str, time: &str) -> Option<DateTime<Utc>> {
    let d = chrono::NaiveDate::parse_from_str(date.trim(), "%Y-%m-%d").ok()?;
    let t = if time.trim().is_empty() {
        chrono::NaiveTime::from_hms_opt(18, 0, 0)?
    } else {
        chrono::NaiveTime::parse_from_str(time.trim(), "%H:%M").ok()?
    };
    d.and_time(t).and_local_timezone(chapter_offset()).single().map(|t| t.with_timezone(&Utc))
}

// ---------------------------------------------------------------------------------------------
// Who leads a commitment, and naming
// ---------------------------------------------------------------------------------------------

/// The parties at the end of a commitment's ladder. A chapter commitment names its committee
/// (`committee:<id>`), whose leads may be contacts. Anything else is a role entity, as in K1.
pub(crate) fn lead_parties(state: &HubState, c: &Commitment) -> Vec<PartyRef> {
    if let Some(id) = ch::committee_of_role(&c.leads_role) {
        return state.chapter.committees.get(id).filter(|k| !k.retired)
            .map(|k| k.leads.iter().map(|p| canonical(state, p)).collect())
            .unwrap_or_default();
    }
    role_leads(state, c).into_iter().map(|id| PartyRef { party_id: id, kind: PartyKind::Member }).collect()
}

/// A party as who they are now: a contact who joined reads as the member they became.
pub(crate) fn canonical(state: &HubState, p: &PartyRef) -> PartyRef {
    let id = state.invites.canonical_id(&p.party_id);
    if id == p.party_id {
        p.clone()
    } else {
        PartyRef { party_id: id, kind: PartyKind::Member }
    }
}

fn name_of(state: &HubState, book: &ContactBook, p: &PartyRef) -> String {
    party_view(state, book, p)["name"].as_str().map(str::to_string).unwrap_or_else(|| "someone".to_string())
}

fn first_name(full: &str) -> String {
    full.split_whitespace().next().unwrap_or(full).to_string()
}

fn name_by_id(state: &HubState, book: &ContactBook, id: &str) -> String {
    if book.contacts.contains_key(id) {
        return name_of(state, book, &PartyRef { party_id: id.to_string(), kind: PartyKind::Contact });
    }
    if id == SWEEP_ACTOR {
        return "the reminder system".to_string();
    }
    name_of(state, book, &PartyRef { party_id: id.to_string(), kind: PartyKind::Member })
}

/// Every person the chapter knows, canonical, each once, in committee order.
fn chapter_people(state: &HubState) -> Vec<PartyRef> {
    let mut out: Vec<PartyRef> = Vec::new();
    for k in state.chapter.live_committees() {
        for p in k.people() {
            let p = canonical(state, &p);
            if !out.iter().any(|q| q.party_id == p.party_id) {
                out.push(p);
            }
        }
    }
    // Someone who holds a chapter role is in the chapter, on a committee or not.
    for p in role_holders(state) {
        if !out.iter().any(|q| q.party_id == p.party_id) {
            out.push(p);
        }
    }
    out
}

fn knows(state: &HubState, party_id: &str) -> bool {
    chapter_people(state).iter().any(|p| p.party_id == party_id)
}

fn is_lead_of(state: &HubState, k: &Committee, party_id: &str) -> bool {
    // The committee that answers the chapter's email is led by the chapter leads, read at this
    // moment: a seat whose notice has run out carries nothing, swept or not.
    if k.inbox {
        return is_chapter_lead(state, party_id);
    }
    k.leads.iter().any(|p| canonical(state, p).party_id == party_id)
}

fn committee_people(state: &HubState, k: &Committee) -> Vec<PartyRef> {
    k.people().iter().map(|p| canonical(state, p)).collect()
}

fn committee_name(state: &HubState, id: &str) -> String {
    state.chapter.committees.get(id).map(|k| k.name.clone()).unwrap_or_else(|| "a committee".to_string())
}

fn ch_refused(r: ch::Refusal) -> ApiError {
    let status = match r {
        ch::Refusal::Unknown(_) => StatusCode::NOT_FOUND,
        ch::Refusal::Conflict(_) => StatusCode::CONFLICT,
        ch::Refusal::Invalid(_) => StatusCode::BAD_REQUEST,
    };
    ApiError { status, message: r.to_string() }
}

/// Check a chapter event against the projection, then witness it. The caller holds
/// [`COMMITMENT_LOCK`].
async fn chapter_witness(s: &RestState, event: HubEvent) -> Result<u64, ApiError> {
    {
        let ledger = s.ledger.lock().await;
        let state = s.projected(&ledger);
        ch::check(&state.chapter, &event).map_err(ch_refused)?;
    }
    witness_event(s, event).await
}

// ---------------------------------------------------------------------------------------------
// Off-ledger files: the intake file (who wrote, what they said) and the notices sent
// ---------------------------------------------------------------------------------------------

/// One inbound email as the intake carrier read it. Off the ledger (C3), 0600, erasable.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct IntakeMessage {
    pub message_id: String,
    pub from_name: String,
    pub from_address: String,
    pub subject: String,
    pub excerpt: String,
    pub received_at: DateTime<Utc>,
    /// When the hub took it, by its own clock: `received_at` is whatever the sender wrote.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub taken_at: Option<DateTime<Utc>>,
    /// It failed the sender check, in a way that doesn't set it aside.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub failed_check: bool,
    /// The chapter person the sender's address belongs to, by any of their addresses (R9), when
    /// it is one. Off the ledger with the rest of the message (C3).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from_party: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(crate) struct IntakeFile {
    /// request_id → the message.
    pub requests: BTreeMap<String, IntakeMessage>,
}

fn intake_path(root: &std::path::Path) -> std::path::PathBuf {
    root.join("chapter-intake.json")
}

pub(crate) fn load_intake(root: &std::path::Path) -> Result<IntakeFile, ApiError> {
    match std::fs::read(intake_path(root)) {
        Ok(b) => serde_json::from_slice(&b).map_err(|e| ApiError::internal(anyhow::anyhow!("intake file: {e}"))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(IntakeFile::default()),
        Err(e) => Err(ApiError::internal(e.into())),
    }
}

fn save_intake(root: &std::path::Path, f: &IntakeFile) -> Result<(), ApiError> {
    let bytes = serde_json::to_vec_pretty(f).map_err(|e| ApiError::internal(e.into()))?;
    hub_lib::atomic_file::write_atomic_mode(&intake_path(root), bytes, 0o600).map_err(ApiError::internal)
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(crate) struct NoticeFile {
    pub sent: BTreeSet<String>,
    pub failures: BTreeMap<String, u32>,
    /// Who a chapter lead has invited: only they get the welcome. Seeding someone into a committee
    /// is not inviting them; nobody hears from a tool before a co-lead has decided they should.
    #[serde(default)]
    pub invited: BTreeSet<String>,
    /// Who the operator made a chapter lead, and the entry that did it. They took no offer, so
    /// they are told.
    #[serde(default)]
    pub seated: BTreeMap<String, u64>,
}

fn notices_path(root: &std::path::Path) -> std::path::PathBuf {
    root.join("chapter-notices.json")
}

fn load_notices(root: &std::path::Path) -> Result<NoticeFile, ApiError> {
    match std::fs::read(notices_path(root)) {
        Ok(b) => serde_json::from_slice(&b).map_err(|e| ApiError::internal(anyhow::anyhow!("notices file: {e}"))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(NoticeFile::default()),
        Err(e) => Err(ApiError::internal(e.into())),
    }
}

fn save_notices(root: &std::path::Path, f: &NoticeFile) -> Result<(), ApiError> {
    let bytes = serde_json::to_vec_pretty(f).map_err(|e| ApiError::internal(e.into()))?;
    hub_lib::atomic_file::write_atomic_mode(&notices_path(root), bytes, 0o600).map_err(ApiError::internal)
}

// ---------------------------------------------------------------------------------------------
// Home links
// ---------------------------------------------------------------------------------------------

/// A person's chapter page link, for someone who has never signed out everywhere (epoch 0).
/// This is the link's original form, and what every link mailed before epochs existed is.
///
/// Tests only. A handler must mint in the person's current epoch (`home_url`, `mint_home_at`):
/// a link from this function is dead for anyone who has signed out everywhere.
#[cfg(test)]
pub(crate) fn mint_home(key: &[u8; 32], party_id: &str, now: DateTime<Utc>) -> String {
    mint_home_at(key, party_id, 0, now)
}

/// [`mint_home_for`] under the default lifetimes. Tests only: a handler mints under the
/// chapter's law ([`link_rules`]).
#[cfg(test)]
pub(crate) fn mint_home_at(key: &[u8; 32], party_id: &str, epoch: u64, now: DateTime<Utc>) -> String {
    mint_home_for(key, party_id, epoch, &LinkLifetimesPolicy::default(), now)
}

/// A person's chapter page link in their current epoch (`PRD_CHAPTER_LEADS_ASKS.md` §4.7). A
/// link is good only in the epoch it was minted in, so "sign out of every app" ends the links
/// in a person's email too. Epoch 0 keeps the original one-field form: a person who has never
/// signed out everywhere has exactly the links they always had.
///
/// It works for the chapter's `chapter_page` lifetime (R10).
pub(crate) fn mint_home_for(key: &[u8; 32], party_id: &str, epoch: u64, rules: &LinkLifetimesPolicy, now: DateTime<Utc>) -> String {
    let expires = clock_of(rules, LinkKind::ChapterPage, now);
    if epoch == 0 {
        mint_token(HOME_LABEL, key, &[party_id], expires)
    } else {
        mint_token(HOME_EPOCH_LABEL, key, &[party_id, &epoch.to_string()], expires)
    }
}

/// Read a chapter link: the person, the link's digest, and the epoch it was minted in.
fn read_home_at(key: &[u8; 32], token: &str, now: DateTime<Utc>) -> Result<(String, String, u64), LinkError> {
    match read_token(HOME_LABEL, key, token, 1, now) {
        Ok((mut fields, digest)) => Ok((fields.pop().expect("one field"), digest, 0)),
        Err(LinkError::Expired) => Err(LinkError::Expired),
        Err(LinkError::Invalid) => {
            let (f, digest) = read_token(HOME_EPOCH_LABEL, key, token, 2, now)?;
            let epoch = f[1].parse().map_err(|_| LinkError::Invalid)?;
            // Epoch 0 has one spelling, the original one.
            if epoch == 0 {
                return Err(LinkError::Invalid);
            }
            Ok((f[0].clone(), digest, epoch))
        }
    }
}

/// Read a chapter link and check it against the person's current epoch. A link from before the
/// person last signed out everywhere reads as expired: it was theirs, and it is over.
pub(crate) fn read_home_in(state: &HubState, key: &[u8; 32], token: &str, now: DateTime<Utc>) -> Result<(String, String), LinkError> {
    let (party_id, digest, epoch) = read_home_at(key, token, now)?;
    let me = state.invites.canonical_id(&party_id);
    if epoch != state.chapter.epoch(&me).max(state.chapter.epoch(&party_id)) {
        return Err(LinkError::Expired);
    }
    Ok((party_id, digest))
}

/// Read a chapter link without checking its epoch. For tests of the token itself.
#[cfg(test)]
fn read_home(key: &[u8; 32], token: &str, now: DateTime<Utc>) -> Result<(String, String), LinkError> {
    read_home_at(key, token, now).map(|(p, d, _)| (p, d))
}

/// The chapter page link for a party in their current epoch, if the hub has a public address.
pub(crate) fn home_url_for(state: &HubState, base: &str, key: &[u8; 32], party_id: &str, rules: &LinkLifetimesPolicy,
    now: DateTime<Utc>) -> String
{
    format!("{base}/h/{}", mint_home_for(key, party_id, state.chapter.epoch(&state.invites.canonical_id(party_id)), rules, now))
}

/// [`home_url_for`] under the default lifetimes. Tests only.
#[cfg(test)]
pub(crate) fn home_url(state: &HubState, base: &str, key: &[u8; 32], party_id: &str, now: DateTime<Utc>) -> String {
    home_url_for(state, base, key, party_id, &LinkLifetimesPolicy::default(), now)
}

/// A home token, verified, with its party read as who they are now.
struct HomeClaim {
    token: String,
    party_id: String,
    digest: String,
    key: [u8; 32],
    /// The chapter's link lifetimes when the page was asked for (R10).
    rules: LinkLifetimesPolicy,
}

async fn verified_home(s: &RestState, token: &str) -> Result<HomeClaim, axum::response::Response> {
    let key = match read_link_key(&s.paths.root) {
        Ok(Some(key)) => key,
        Ok(None) => return Err(link_error_page(LinkError::Invalid)),
        Err(e) => {
            tracing::warn!("chapter link key unreadable: {e:#}");
            return Err(link_page_response(StatusCode::INTERNAL_SERVER_ERROR, "Something went wrong",
                "<h1>Something went wrong</h1><p>Please try again later.</p>"));
        }
    };
    let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
    let rules = link_rules(s).await;
    let (party_id, digest) = read_home_in(&state, &key, token, Utc::now()).map_err(|e| match e {
        // Past its date, not ended by a sign-out everywhere: say how long these work (R10).
        LinkError::Expired if read_home_at(&key, token, Utc::now()).is_err() => link_expired_page(LinkKind::ChapterPage, &rules),
        e => link_error_page(e),
    })?;
    Ok(HomeClaim { token: token.to_string(), party_id, digest, key, rules })
}

// ---------------------------------------------------------------------------------------------
// Plain-language record of a job: the minutes
// ---------------------------------------------------------------------------------------------

/// What happened to one job, in order, in plain words.
pub(crate) fn job_story(state: &HubState, book: &ContactBook, c: &Commitment) -> Vec<(u64, DateTime<Utc>, String)> {
    let n = |p: &PartyRef| first_name(&name_of(state, book, p));
    let by = |id: &str| first_name(&name_by_id(state, book, id));
    let mut lines: Vec<(u64, DateTime<Utc>, String)> = Vec::new();
    lines.push((c.opened_index, c.opened_at, match c.basis {
        Basis::TakenBySelf => format!("{} took it on, with {} as backup.", n(&c.owner), n(&c.backup)),
        Basis::NamedByOther => format!("Given to {}, with {} as backup.", n(&c.owner), n(&c.backup)),
    }));
    for h in &c.handoffs {
        lines.push((h.index, c.opened_at, format!("{} handed it on.", by(&h.previous_owner.party_id))));
    }
    for b in &c.backup_changes {
        lines.push((b.index, c.opened_at, format!("{} stopped being the backup.", by(&b.previous.party_id))));
    }
    for e in &c.escalations {
        let what = match (e.cause, e.step) {
            (commitments::EscalationCause::Stuck, _) => "Someone asked for help, so it moved up.".to_string(),
            (_, commitments::EscalationStep::Backup) => "It went quiet, so it went to the backup.".to_string(),
            (_, commitments::EscalationStep::Leads) => "It stayed quiet, so it reached the committee leads.".to_string(),
        };
        lines.push((e.index, c.opened_at, what));
    }
    if let Some(r) = &c.resolved {
        let what = match r.outcome {
            Outcome::Done => format!("Done, marked by {}.", by(&r.by)),
            Outcome::Withdrawn => format!("Closed without doing it, by {}.", by(&r.by)),
            Outcome::Missed => "The date passed with nobody on it.".to_string(),
            Outcome::Skipped => match &r.reason {
                Some(why) => format!("Skipped by {}: {why}", by(&r.by)),
                None => format!("Skipped by {}.", by(&r.by)),
            },
        };
        lines.push((r.index, r.at, what));
    }
    lines.sort_by_key(|l| l.0);
    lines
}

/// One line on where a job stands, for lists.
fn job_status(state: &HubState, book: &ContactBook, c: &Commitment) -> String {
    if let Some(r) = &c.resolved {
        return match r.outcome {
            Outcome::Done => format!("done ({})", local_day(r.at)),
            Outcome::Withdrawn => "closed".to_string(),
            Outcome::Missed => "missed".to_string(),
            Outcome::Skipped => "skipped".to_string(),
        };
    }
    let owner = first_name(&name_of(state, book, &c.owner));
    if is_event_item(c) && c.queue == commitments::QueuePos::Owner {
        return match target_of(c) {
            Some(t) => format!("{owner}, by {}", local_day(t)),
            None => owner,
        };
    }
    match c.queue {
        commitments::QueuePos::Owner if c.owner_acknowledged() => format!("{owner} is on it"),
        commitments::QueuePos::Owner => format!("waiting for {owner} to say yes"),
        commitments::QueuePos::Backup => format!("with the backup, {}", first_name(&name_of(state, book, &c.backup))),
        commitments::QueuePos::Leads => "needs a lead".to_string(),
    }
}

/// The date an item aims for: the one recorded on it (`target_at`). A silence window is capped
/// at [`commitments::MAX_WINDOW_HOURS`], so a date further off than that can't be read back from
/// the window; a job recorded without one (an email's job, and every job opened before the date
/// was recorded) aims for the end of its owner's first window, as before.
///
/// This is never `due_at`. A due date means "missed" when it passes, and the sweep closes the
/// job; a chapter job has none, so a late one stays open and climbs its ladder
/// (`PRD_CHAPTER_PRODUCT.md` §4).
fn target_of(c: &Commitment) -> Option<DateTime<Utc>> {
    c.target_at.or_else(|| c.ladder.first().map(|h| c.opened_at + chrono::Duration::hours(i64::from(*h))))
}

pub(crate) fn is_event_item(c: &Commitment) -> bool {
    c.group.as_deref().is_some_and(|g| g.starts_with(ch::EVENT_GROUP_PREFIX))
}

/// "Aim to have it done by Thu Nov 26", for a checklist item's own page.
pub(crate) fn item_target_line(c: &Commitment) -> Option<String> {
    if !is_event_item(c) || !c.is_open() {
        return None;
    }
    target_of(c).map(|t| format!("Aim to have it done by {}. You'll only hear about it again if that date passes \
        and it isn't marked done.", local_day(t)))
}

/// Whether a job needs this person now. An event's checklist item doesn't need its owner until its
/// date is close; until then it sits under "Yours" without asking for anything.
fn needs(state: &HubState, c: &Commitment, me: &str, now: DateTime<Utc>) -> bool {
    match c.queue {
        commitments::QueuePos::Owner => c.owner.party_id == me && if is_event_item(c) {
            target_of(c).is_some_and(|t| t - now < chrono::Duration::days(3))
        } else {
            !c.owner_acknowledged()
        },
        commitments::QueuePos::Backup => c.backup.party_id == me,
        commitments::QueuePos::Leads => lead_parties(state, c).iter().any(|p| p.party_id == me),
    }
}

fn items_of_event<'a>(state: &'a HubState, event_id: &str) -> Vec<&'a Commitment> {
    let group = ch::event_group(event_id);
    let mut items: Vec<&Commitment> = state.commitments.values()
        .filter(|c| c.group.as_deref() == Some(group.as_str())).collect();
    items.sort_by_key(|c| c.opened_index);
    items
}

// ---------------------------------------------------------------------------------------------
// Pages
// ---------------------------------------------------------------------------------------------

fn options(state: &HubState, book: &ContactBook, people: &[PartyRef], selected: Option<&str>) -> String {
    people.iter().map(|p| {
        let sel = if Some(p.party_id.as_str()) == selected { " selected" } else { "" };
        format!("<option value=\"{}\"{sel}>{}</option>", esc(&p.party_id), esc(&name_of(state, book, p)))
    }).collect()
}

fn job_row(state: &HubState, book: &ContactBook, key: &[u8; 32], rules: &LinkLifetimesPolicy, party_id: &str, c: &Commitment,
    now: DateTime<Utc>) -> String
{
    let link = page_job_link(key, state, rules, &c.commitment_id, party_id, now);
    // On your own page, your own checklist item reads "by Thu Nov 26", not "Ines, by Thu Nov 26".
    let status = match target_of(c) {
        Some(d) if is_event_item(c) && c.owner.party_id == party_id && c.queue == commitments::QueuePos::Owner =>
            format!("by {}", local_day(d)),
        _ => job_status(state, book, c),
    };
    format!("<li><a href=\"/c/{}\">{}</a> <span class=\"muted\">{}</span></li>",
        esc(&link), esc(&c.title), esc(&status))
}

/// `GET /h/:token` — a person's chapter page.
///
/// surface: chapter_home   act: none (a read of the chapter by one of its people)
/// S: low/reversible [construct: no write]   R: pass [construct: read_home, HMAC over party + expiry]
/// W: n/a (read) — discloses to one chapter person what PRD §5b says every member may read: committees,
///    leads, members, and who owns each open job. Nothing from the intake file appears here.
/// O: n/a   A: n/a (read)   V: n/a
/// verdict: PASS
pub(crate) async fn home_page(State(s): State<RestState>, Path(token): Path<String>) -> axum::response::Response {
    let claim = match verified_home(&s, &token).await {
        Ok(c) => c,
        Err(page) => return page,
    };
    let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
    let book = load_book(&s).unwrap_or_default();
    let me = state.invites.canonical_id(&claim.party_id);
    if !knows(&state, &me) {
        return link_page_response(StatusCode::OK, &s.hub_name,
            "<h1>You're not on a committee right now</h1><p>Ask a chapter lead to add you.</p>");
    }
    let now = Utc::now();
    let my_name = first_name(&name_by_id(&state, &book, &me));
    let mut html = format!("<p class=\"muted\">{}</p><h1>Hi {}</h1>", esc(&s.hub_name), esc(&my_name));

    // What needs this person now: the queue stands at them.
    let open: Vec<&Commitment> = open_by_queue(&state);
    let waiting_on_me: Vec<&Commitment> = open.iter().copied().filter(|c| needs(&state, c, &me, now)).collect();
    let needed = |c: &&Commitment| waiting_on_me.iter().any(|w| w.commitment_id == c.commitment_id);
    html.push_str("<section><h2>Needs you</h2>");
    let offers = offers_for(&state, &book, &claim.token, &me, now);
    html.push_str(&offers);
    if waiting_on_me.is_empty() && !offers.is_empty() {
        // The offer is what needs them; "nothing right now" under it would be wrong.
    } else if waiting_on_me.is_empty() {
        html.push_str("<p class=\"ok\">Nothing right now.</p>");
    } else {
        html.push_str("<ul>");
        for c in &waiting_on_me {
            html.push_str(&job_row(&state, &book, &claim.key, &claim.rules, &me, c, now));
        }
        html.push_str("</ul>");
    }
    html.push_str("</section>");

    let mine: Vec<&Commitment> = open.iter().copied().filter(|c| c.owner.party_id == me && !needed(c)).collect();
    let backing: Vec<&Commitment> = open.iter().copied().filter(|c| c.backup.party_id == me && !needed(c)).collect();
    if !mine.is_empty() || !backing.is_empty() {
        html.push_str("<section><h2>Yours</h2>");
        if mine.is_empty() {
            html.push_str("<p class=\"muted\">Nothing else in your name.</p>");
        } else {
            html.push_str("<ul>");
            for c in &mine {
                html.push_str(&job_row(&state, &book, &claim.key, &claim.rules, &me, c, now));
            }
            html.push_str("</ul>");
        }
        if !backing.is_empty() {
            html.push_str("<h3>You're the backup</h3><ul>");
            for c in &backing {
                html.push_str(&job_row(&state, &book, &claim.key, &claim.rules, &me, c, now));
            }
            html.push_str("</ul>");
        }
        html.push_str("</section>");
    }

    // Acts the chapter's rules sent to a second lead: what I asked for, and what I can confirm.
    if let Ok(file) = load_waiting(&s.paths.root) {
        html.push_str(&waiting_section(&claim.token, &waiting_view(&state, &book, &file, &me, now)));
    }

    // The front page, for a chapter lead: hand it to their own assistant, and see what changed.
    // Near the top, because what members see first is the co-leads' to shape.
    html.push_str(&front_page_section(&s, &state, &book, &claim.key, &claim.token, &me).await);

    // Events, soonest first; closed ones from the last month after. The list is the contract's
    // own (`GET /app/v1/events`), so this page and any other client read the same thing.
    let events = events_view(&state, &book, &Viewer::Person { party_id: me.clone() }, now);
    html.push_str("<section><h2>Events</h2>");
    if events.is_empty() {
        html.push_str("<p class=\"muted\">No events planned yet.</p>");
    } else {
        html.push_str("<ul>");
        for e in &events {
            let status = if e.closed {
                "finished".to_string()
            } else if e.counts.late > 0 {
                format!("{} of {} ready, {} late", e.counts.done, e.counts.total, e.counts.late)
            } else {
                format!("{} of {} ready", e.counts.done, e.counts.total)
            };
            html.push_str(&format!("<li><a href=\"/h/{}/e/{}\">{}</a> <span class=\"muted\">{} · {} · owner {}</span></li>",
                esc(&claim.token), esc(&e.event_id), esc(&e.title), esc(&local_day(e.starts_at)), esc(&status),
                esc(&first_name(&e.owner.name))));
        }
        html.push_str("</ul>");
    }
    html.push_str("</section>");

    // Who does what: every committee, its leads and people, and its open jobs with their owners.
    html.push_str(&format!("<section><h2>Who does what</h2><p><a href=\"/h/{}/team\">The whole chapter: \
        goals, what's coming, and what each committee needs</a></p>", esc(&claim.token)));
    let mut committees: Vec<&Committee> = state.chapter.live_committees().collect();
    committees.sort_by_key(|k| (!k.inbox, k.name.to_lowercase()));
    for k in committees {
        let leads: Vec<String> = k.leads.iter().map(|p| name_of(&state, &book, &canonical(&state, p))).collect();
        let others: Vec<String> = k.members.iter().map(|p| canonical(&state, p))
            .filter(|p| !is_lead_of(&state, k, &p.party_id))
            .map(|p| name_of(&state, &book, &p)).collect();
        html.push_str(&format!("<h3><a href=\"/h/{}/k/{}\">{}</a>{}</h3>", esc(&claim.token), esc(&k.committee_id), esc(&k.name),
            if k.inbox { " <span class=\"tag\">answers the chapter's email</span>" } else { "" }));
        if !k.purpose.is_empty() {
            html.push_str(&format!("<p class=\"muted\">{}</p>", esc(&k.purpose)));
        }
        html.push_str(&format!("<p>Led by {}{}</p>", esc(&leads.join(" and ")),
            if others.is_empty() { String::new() } else { format!(". With {}.", esc(&others.join(", "))) }));
        let role = ch::committee_role(&k.committee_id);
        let jobs: Vec<&&Commitment> = open.iter().filter(|c| c.leads_role == role && !is_event_item(c)).collect();
        for e in state.chapter.events.values().filter(|e| e.committee_id == k.committee_id && e.closed.is_none()) {
            let items = items_of_event(&state, &e.event_id);
            let done = items.iter().filter(|c| matches!(&c.resolved, Some(r) if r.outcome == Outcome::Done)).count();
            html.push_str(&format!("<p class=\"muted\">{}: {} of {} ready, owner {}, backup {}</p>", esc(&e.title), done,
                items.len(), esc(&first_name(&name_of(&state, &book, &e.owner))),
                esc(&first_name(&name_of(&state, &book, &e.backup)))));
        }
        if !jobs.is_empty() {
            html.push_str("<ul class=\"compact\">");
            for c in jobs {
                html.push_str(&format!("<li>{} <span class=\"muted\">{} · backup {}</span></li>", esc(&c.title),
                    esc(&job_status(&state, &book, c)), esc(&first_name(&name_of(&state, &book, &c.backup)))));
            }
            html.push_str("</ul>");
        }
    }
    html.push_str("</section>");

    html.push_str(&roles_section(&state, &book, &claim.token, &me, now));
    html.push_str(&filtered_link(&s, &state, &claim.token, &me, now));

    // The roster: chapter leads run it; a committee lead adds to their own committee.
    let invited = load_notices(&s.paths.root).map(|f| f.invited).unwrap_or_default();
    let roster = roster_html(&state, &book, &claim.token, &me, &invited);
    if !roster.is_empty() {
        html.push_str("<section><h2>People</h2>");
        html.push_str(&roster);
        html.push_str("</section>");
    }


    // A lead can plan an event or add a to-do for a committee they lead.
    let led: Vec<&Committee> = state.chapter.live_committees().filter(|k| is_lead_of(&state, k, &me)).collect();
    if !led.is_empty() {
        let people = chapter_people(&state);
        let committees: String = led.iter()
            .map(|k| format!("<option value=\"{}\">{}</option>", esc(&k.committee_id), esc(&k.name))).collect();
        // The chapter's checklist: its usual steps ticked, its optional ones there to add.
        // The form carries the revision it was drawn from; `home_plan` refuses it once that has changed.
        let shown = checklist_steps(&state);
        let rev = checklist_rev(&shown);
        let checks: String = shown.iter().map(|st| {
            let who = team_for(&state, st.team.as_deref(), "").map(|k| format!(", {}", k.name)).unwrap_or_default();
            format!("<label class=\"check\"><input type=\"checkbox\" name=\"item_{id}\"{checked}> {label} \
                <span class=\"muted\">({when}{who}{opt})</span></label>", id = esc(&st.id),
                checked = if st.optional { "" } else { " checked" }, label = esc(&st.label), when = step_when(st.days_before),
                who = esc(&who), opt = if st.optional { ", optional" } else { "" })
        }).collect();
        html.push_str(&format!(
            "<details><summary>Plan an event</summary>\
             <form method=\"post\" action=\"/h/{tok}/plan\" class=\"stack\">\
             <label>What is it<input name=\"title\" required maxlength=\"60\" placeholder=\"December social\"></label>\
             <label>Date<input type=\"date\" name=\"date\" required></label>\
             <label>Start time<input type=\"time\" name=\"time\" value=\"18:00\"></label>\
             <label>Committee<select name=\"committee_id\">{committees}</select></label>\
             <label>Owner<select name=\"owner\">{owners}</select></label>\
             <label>Backup<select name=\"backup\">{backups}</select></label>\
             <fieldset><legend>Checklist</legend>{checks}</fieldset>\
             <input type=\"hidden\" name=\"checklist_rev\" value=\"{rev}\">\
             <button>Plan it</button>\
             <p class=\"muted\">The owner and backup each get one email. After that you'll only hear about \
             an item if its date passes with nobody on it.</p></form></details>\
             <details><summary>Add a to-do</summary>\
             <form method=\"post\" action=\"/h/{tok}/todo\" class=\"stack\">\
             <label>What needs doing<input name=\"title\" required maxlength=\"80\"></label>\
             <label>By<input type=\"date\" name=\"date\" required></label>\
             <label>Committee<select name=\"committee_id\">{committees}</select></label>\
             <label>Owner<select name=\"owner\">{owners}</select></label>\
             <label>Backup<select name=\"backup\">{backups}</select></label>\
             <button>Add it</button></form></details>",
            tok = esc(&claim.token), rev = esc(&rev),
            owners = options(&state, &book, &people, Some(&me)),
            backups = options(&state, &book, &people, people.iter().map(|p| p.party_id.as_str()).find(|p| *p != me)),
        ));
    }
    html.push_str(&format!("<p><a href=\"/p/{}\">What the chapter emails you about</a></p>",
        esc(&mint_prefs_for(&claim.key, &me, party_epoch(&state, &me), &claim.rules, now))));
    html.push_str(&format!("<form method=\"post\" action=\"/h/{}/agent\" class=\"row\"><span class=\"muted\">Want your own \
        AI assistant to read the chapter and do your part?</span><button>Give it a link</button></form>", esc(&claim.token)));
    html.push_str(&format!("<form method=\"post\" action=\"/h/{}/signout\" class=\"row\"><span class=\"muted\">Link forwarded by \
        mistake, or signed in somewhere you shouldn't be? This ends every app, every assistant's link and every chapter \
        and job link in your email, and gives you a new one.</span><button>Sign out everywhere</button></form>", esc(&claim.token)));
    html.push_str(&format!("<p class=\"muted\">This page is yours: it comes from your own link, so please don't forward it. \
        Links to it work for {}, so every email from the chapter brings a fresh one. \
        <a href=\"/h/{}/leave\">Not for you?</a></p>", esc(&claim.rules.of(LinkKind::ChapterPage).spoken()), esc(&claim.token)));
    link_page_response(StatusCode::OK, &s.hub_name, &html)
}

/// `GET /h/:token/e/:event_id`: where an event stands, and its record.
///
/// The page renders [`event_view`], the same view `GET /app/v1/events/:event_id` returns
/// (`PRD_CHAPTER_LEADS_ASKS.md` §4.1), so the page and the contract cannot disagree.
pub(crate) async fn event_page(
    State(s): State<RestState>, Path((token, event_id)): Path<(String, String)>,
) -> axum::response::Response {
    let claim = match verified_home(&s, &token).await {
        Ok(c) => c,
        Err(page) => return page,
    };
    let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
    let book = load_book(&s).unwrap_or_default();
    let me = state.invites.canonical_id(&claim.party_id);
    let now = Utc::now();
    let viewer = if knows(&state, &me) { Viewer::Person { party_id: me.clone() } } else { Viewer::Visitor };
    let Some(v) = event_view(&state, &book, &event_id, &viewer, now) else {
        return link_page_response(StatusCode::NOT_FOUND, "Not found", "<h1>That event isn't here</h1>");
    };
    let mut html = format!("<p><a href=\"/h/{}\">← Your chapter page</a></p><h1>{}</h1><p>{} · {}</p>\
        <p>Owner {}, backup {}.</p>",
        esc(&claim.token), esc(&v.title), esc(&v.starts_local), esc(&v.committee.name),
        esc(&v.owner.name), esc(&v.backup.name));
    html.push_str(&format!("<p class=\"standing\">{}</p>", esc(&event_standing(&v))));
    html.push_str("<section><h2>Checklist</h2><ul class=\"items\">");
    for i in &v.items {
        html.push_str(&event_item_row(&claim.key, &me, party_epoch(&state, &me), &claim.rules, i, now));
    }
    html.push_str("</ul></section>");
    // For whoever runs the event: put it on the front page, write it up, tell people.
    html.push_str(&event_controls(&state, &book, &load_front(&s.paths.root).unwrap_or_default(),
        &load_prefs(&s.paths.root).unwrap_or_default(), &claim.token, &v.event_id, &me, now));
    html.push_str("<section><h2>What happened</h2><ol class=\"record\">");
    for line in &v.record {
        html.push_str(&format!("<li>{}</li>", esc(line)));
    }
    html.push_str("</ol></section>");
    if v.can_move {
        let at = v.starts_at.with_timezone(&chapter_offset());
        html.push_str(&format!("<details><summary>Change the date</summary>\
            <form method=\"post\" action=\"/h/{}/e/{}/move\" class=\"stack\">\
            <label>New date<input type=\"date\" name=\"date\" value=\"{}\" required></label>\
            <label>Start time<input type=\"time\" name=\"time\" value=\"{}\"></label><button>Move it</button>\
            <p class=\"muted\">Every open step on the checklist gets a new date too, and the people on it each get \
            one email.</p></form></details>",
            esc(&claim.token), esc(&v.event_id), at.format("%Y-%m-%d"), at.format("%H:%M")));
    }
    if v.can_close {
        html.push_str(&format!("<form method=\"post\" action=\"/h/{}/e/{}/close\"><button>The event is over: \
            close it and send the recap</button></form>", esc(&claim.token), esc(&v.event_id)));
    }
    link_page_response(StatusCode::OK, &v.title, &html)
}

/// One line on the whole event: "2 late · 3 on track · 1 done".
fn event_standing(v: &EventView) -> String {
    if v.counts.total == 0 {
        return "Nothing on the checklist.".to_string();
    }
    let mut parts: Vec<String> = Vec::new();
    if v.counts.late > 0 {
        parts.push(format!("{} late", v.counts.late));
    }
    if v.counts.on_track > 0 {
        parts.push(format!("{} on track", v.counts.on_track));
    }
    if v.counts.done > 0 {
        parts.push(format!("{} done", v.counts.done));
    }
    if parts.is_empty() { "Nothing open.".to_string() } else { parts.join(" · ") }
}

/// One checklist item: what it is, who has it, who backs it up, by when, and where it stands.
/// The title is a link to the job only for someone named on it, while it is open.
/// `epoch` is `me`'s current one ([`party_epoch`]): the link is good only until they sign out everywhere.
fn event_item_row(key: &[u8; 32], me: &str, epoch: u64, rules: &LinkLifetimesPolicy, i: &ItemView, now: DateTime<Utc>) -> String {
    let open = !matches!(i.state, ItemState::Done | ItemState::Closed | ItemState::Missed);
    let title = if i.mine && open {
        let link = mint_job_link(key, &i.job_id, me, epoch, LinkPing::Page, Some(clock_of(rules, LinkKind::ChapterPage, now)));
        format!("<a href=\"/c/{}\">{}</a>", esc(&link), esc(&i.title))
    } else {
        esc(&i.title)
    };
    let mut who = format!("{}, backup {}", esc(&i.owner.name), esc(&i.backup.name));
    if i.handed_on {
        who.push_str(" (handed on)");
    }
    let by = i.target_day.as_deref().filter(|_| open).map(|d| format!(" · by {}", esc(d))).unwrap_or_default();
    let (class, words) = if i.late {
        ("tag late", format!("late: {}", i.state.words()))
    } else {
        ("tag", i.state.words().to_string())
    };
    format!("<li>{title} <span class=\"{class}\">{}</span><br><span class=\"muted\">{who}{by}</span></li>", esc(&words))
}

fn form_page(status: StatusCode, title: &str, token: &str, msg: &str) -> axum::response::Response {
    link_page_response(status, title, &format!("<h1>{}</h1><p><a href=\"/h/{}\">Back to your chapter page</a></p>",
        esc(msg), esc(token)))
}

fn api_error_page(token: &str, e: ApiError) -> axum::response::Response {
    if e.status.is_server_error() {
        tracing::warn!("chapter form not saved: {}", e.message);
        return form_page(StatusCode::SERVICE_UNAVAILABLE, "Not saved", token,
            "That didn't save just now. Please try again later.");
    }
    form_page(e.status, "Not saved", token, &format!("Not saved: {}", e.message))
}

/// The parties a form names, checked: each must be someone the chapter knows.
fn known_party(state: &HubState, id: &str, field: &str) -> Result<PartyRef, ApiError> {
    chapter_people(state).into_iter().find(|p| p.party_id == id)
        .ok_or_else(|| ApiError::bad_request(format!("pick the {field} from the list")))
}

fn led_committee<'a>(state: &'a HubState, id: &str, me: &str, operator: bool) -> Result<&'a Committee, ApiError> {
    let k = state.chapter.committees.get(id).filter(|k| !k.retired)
        .ok_or_else(|| ApiError::bad_request("pick a committee from the list"))?;
    if !operator && !is_lead_of(state, k, me) {
        return Err(ApiError { status: StatusCode::FORBIDDEN, message: format!("only a lead of {} can do that", k.name) });
    }
    Ok(k)
}

/// What planning an event needs, from a form or the operator's JSON.
#[derive(Clone, Debug, Deserialize)]
pub(crate) struct PlanBody {
    pub title: String,
    pub date: String,
    #[serde(default)]
    pub time: String,
    pub committee_id: String,
    pub owner: String,
    pub backup: String,
    /// Step ids from the chapter's checklist ([`checklist_steps`]), optional ones included.
    /// Absent means every step that isn't optional. An id the checklist doesn't have is refused.
    #[serde(default)]
    pub items: Option<Vec<String>>,
}

/// The date a checklist step aims for, and how long its owner has before silence sends it to the
/// backup: two days from now at the least, and never a window longer than the hub allows.
fn step_window(aim: DateTime<Utc>, now: DateTime<Utc>) -> (DateTime<Utc>, u32) {
    let target = aim.max(now + chrono::Duration::hours(48));
    (target, ((target - now).num_hours().max(48) as u32).min(commitments::MAX_WINDOW_HOURS))
}

/// Where an event is moved to.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct EventMoveBody {
    pub date: String,
    /// Left out: the time of day it has now.
    #[serde(default)]
    pub time: String,
}

/// What moving an event did.
#[derive(Debug)]
pub(crate) struct Moved {
    pub index: u64,
    pub starts_at: DateTime<Utc>,
    /// The last date the chapter's list was sent isn't this one.
    pub list_has_old_date: bool,
}

/// Move an event to another date, and its open checklist items with it: its owner, its backup, or
/// a lead of its committee, as for closing it. The caller holds [`COMMITMENT_LOCK`].
///
/// A step the hub knows keeps its distance from the event (the venue, 21 days before). Any other
/// keeps the distance it had.
///
/// surface: chapter_event_moved   act: change an event's date and its open items' dates
/// S: low/reversible [construct: the same act with the old date; every date stays in `moves`]
/// R: weak from a page link, as for closing [construct: read_home]
/// W: pass [construct: can_close_event, re-read under COMMITMENT_LOCK; not_an_assistant_alone, because
///    the people on its items are emailed]
/// O: pass [construct: ch::check, which refuses a closed event or a stale `from`, before the append]
/// A: pass [construct: one ChapterEventMoved carries by, via, both dates and every item's new date]
/// V: n/a (reversible). Nothing is sent to the chapter's list: an announcement still going out stops
///    [construct: broadcast_notices, date_stands], and a lead decides whether to send the new date
/// verdict: PASS
pub(crate) async fn move_event(
    s: &RestState, event_id: &str, body: &EventMoveBody, me: &str, via: AckVia, digest: Option<String>,
) -> Result<Moved, ApiError> {
    not_an_assistant_alone(via, "move an event")?;
    let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
    let e = state.chapter.events.get(event_id).ok_or_else(|| ApiError::not_found("that event isn't here"))?;
    if !can_close_event(&state, e, me) {
        return Err(ApiError { status: StatusCode::FORBIDDEN,
            message: "only the event's owner, its backup or a committee lead can move it".into() });
    }
    let time = if body.time.trim().is_empty() {
        e.starts_at.with_timezone(&chapter_offset()).format("%H:%M").to_string()
    } else {
        body.time.clone()
    };
    let starts_at = parse_local(&body.date, &time)
        .ok_or_else(|| ApiError::bad_request("the date or time didn't read; use the date picker"))?;
    let now = Utc::now();
    if starts_at < now {
        return Err(ApiError::bad_request("that date has already passed"));
    }
    let tiers = [checklist_steps(&state), default_steps()];
    let items = items_of_event(&state, event_id).into_iter().filter(|c| c.is_open()).map(|c| {
        let days = step_days(c, &e.title, &tiers);
        let aim = match (days, target_of(c)) {
            (Some(days), _) => starts_at - chrono::Duration::days(days),
            (None, Some(had)) => had + (starts_at - e.starts_at),
            (None, None) => starts_at,
        };
        let (target_at, window_hours) = step_window(aim, now);
        ch::ItemDate { commitment_id: c.commitment_id.clone(), target_at, window_hours }
    }).collect();
    let index = chapter_witness(s, HubEvent::ChapterEventMoved {
        event_id: event_id.to_string(), from: e.starts_at, starts_at, items, by: me.to_string(), via, link_digest: digest,
    }).await?;
    Ok(Moved { index, starts_at, list_has_old_date: last_told_list(&state, event_id).is_some_and(|i| e.date_at(i) != starts_at) })
}

/// How many days before its event a job's step falls now, if that can be told; `None` keeps the
/// job's own distance from the event (a move then shifts it by as much as the event moved).
///
/// `tiers` is the chapter's checklist, then the built-in one (an event planned before the chapter
/// set its own). A job opened since #1091 names its step by id, and the step's current distance is
/// read by that id, so renaming a step's label doesn't lose it. A job opened before then is known
/// only by its title, "<event>: <label>":
/// - a title that is exactly the event's title and a step's label is that step;
/// - failing that, a label the title merely ends with is used only if every such label in the
///   tier agrees on the distance. "Social: Venue: Confirm" ends with both "Confirm" and
///   "Venue: Confirm", which used to be decided by the checklist's order, and could land the job
///   19 days late (#1091). Where they disagree, the job keeps its own distance.
///
/// An id that names no step any more also keeps its own distance: the step it was opened for is
/// gone, and a label match is not evidence of which step it was.
fn step_days(c: &Commitment, event_title: &str, tiers: &[Vec<ch::ChecklistStep>]) -> Option<i64> {
    if let Some(id) = &c.step_id {
        return tiers.iter().find_map(|t| t.iter().find(|st| st.id == *id)).map(|st| st.days_before);
    }
    let agreed = |matches: Vec<i64>| -> Option<Option<i64>> {
        let first = *matches.first()?;
        Some(matches.iter().all(|d| *d == first).then_some(first))
    };
    let exact = |t: &Vec<ch::ChecklistStep>| agreed(t.iter()
        .filter(|st| c.title == item_title(event_title, &st.label)).map(|st| st.days_before).collect());
    let suffix = |t: &Vec<ch::ChecklistStep>| agreed(t.iter()
        .filter(|st| c.title.ends_with(&format!(": {}", st.label))).map(|st| st.days_before).collect());
    tiers.iter().find_map(exact).or_else(|| tiers.iter().find_map(suffix)).flatten()
}

/// Plan an event and open its checklist. `by` is the planner (a party, or the operator's id).
/// The caller holds [`COMMITMENT_LOCK`].
pub(crate) async fn plan_event(
    s: &RestState, body: PlanBody, by: &str, via: AckVia, digest: Option<String>, operator: bool,
) -> Result<serde_json::Value, ApiError> {
    let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
    let k = led_committee(&state, &body.committee_id, by, operator)?;
    let owner = known_party(&state, &body.owner, "owner")?;
    let backup = known_party(&state, &body.backup, "backup")?;
    let starts_at = parse_local(&body.date, &body.time)
        .ok_or_else(|| ApiError::bad_request("the date or time didn't read; use the date picker"))?;
    let now = Utc::now();
    if starts_at < now {
        return Err(ApiError::bad_request("that date has already passed"));
    }
    let title = body.title.trim().to_string();
    // The steps it gets, worked out before anything is recorded, so an unknown id records nothing.
    let steps = checklist_steps(&state);
    let chosen: Vec<ch::ChecklistStep> = match &body.items {
        None => steps.into_iter().filter(|st| !st.optional).collect(),
        Some(ids) => {
            if let Some(bad) = ids.iter().find(|id| !steps.iter().any(|st| st.id == **id)) {
                return Err(ApiError::bad_request(format!("the chapter's checklist has no step \"{}\"",
                    bad.chars().take(40).collect::<String>())));
            }
            steps.into_iter().filter(|st| ids.contains(&st.id)).collect()
        }
    };
    let event_id = ch::new_id();
    let entry = chapter_witness(s, HubEvent::ChapterEventPlanned {
        event_id: event_id.clone(),
        title: title.clone(),
        starts_at,
        committee_id: k.committee_id.clone(),
        owner: owner.clone(),
        backup: backup.clone(),
        planned_by: by.to_string(),
        via,
        link_digest: digest,
    }).await?;
    let mut opened = Vec::new();
    for st in &chosen {
        let label = st.label.as_str();
        let (target, hours) = step_window(starts_at - chrono::Duration::days(st.days_before), now);
        let commitment_id = Uuid::new_v4().to_string();
        // A step another committee owns goes to that committee's first two people, and its leads
        // are the last stop; the rest stay with the event's owner and backup.
        let (item_owner, item_backup, item_committee) = match team_for(&state, st.team.as_deref(), &k.committee_id) {
            Some(team) => {
                let (o, b) = team.intake_pair().expect("team_for requires two people");
                (canonical(&state, &o), canonical(&state, &b), team.committee_id.clone())
            }
            None => (owner.clone(), backup.clone(), k.committee_id.clone()),
        };
        let basis = if item_owner.party_id == by { Basis::TakenBySelf } else { Basis::NamedByOther };
        let index = checked_witness(s, HubEvent::CommitmentOpened {
            commitment_id: commitment_id.clone(),
            title: item_title(&title, label),
            owner: item_owner,
            backup: item_backup,
            leads_role: ch::committee_role(&item_committee),
            ladder: vec![hours, BACKUP_WINDOW_HOURS],
            due_at: None,
            recorded_by: s.sovereign_lct_id,
            basis,
            group: Some(ch::event_group(&event_id)),
            // The step's own date. The window above is capped, so for an event far off it ends first.
            target_at: Some(target),
            step_id: Some(st.id.clone()),
        }).await?;
        opened.push(serde_json::json!({ "commitment_id": commitment_id, "title": label, "entry_index": index }));
    }
    Ok(serde_json::json!({ "planned": true, "event_id": event_id, "entry_index": entry, "items": opened }))
}

/// One step of a checklist as a chapter lead sends it. A field this doesn't know is refused, so a
/// misspelt `optional` can't quietly make a step part of every event.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct StepBody {
    pub id: String,
    pub label: String,
    pub days_before: i64,
    #[serde(default)]
    pub team: Option<String>,
    #[serde(default)]
    pub optional: bool,
    /// Role ids that may see the step's jobs. Stored and returned; enforced with S3.
    #[serde(default)]
    pub audience: Option<Vec<String>>,
    /// The step's job may be skipped as a recorded act. Stored and returned; the Skip action
    /// comes later.
    #[serde(default)]
    pub skippable: bool,
}

/// The chapter's checklist, whole. Other top-level fields (a note on where it came from) are
/// ignored, so a checklist file can carry its own notes.
#[derive(Clone, Debug, Deserialize)]
pub(crate) struct ChecklistBody {
    pub steps: Vec<StepBody>,
}

/// Set the chapter's own event checklist: a chapter lead, as the chapter's law decides. Events
/// planned from now on use it; events already planned keep their items. The caller holds
/// [`COMMITMENT_LOCK`].
///
/// surface: chapter_checklist_set   act: replace the chapter's event checklist
/// S: low/reversible [construct: setting it again replaces it; no job, date or person changes]
/// R: n/a [construct: the public listener; reachability grants nothing]
/// W: pass [construct: is_chapter_lead, re-read under COMMITMENT_LOCK; then governed_act, so the
///    chapter's law sees the act with the caller's evidence]
/// O: pass [construct: ch::check (check_checklist) before it may be recorded or wait]
/// A: pass [construct: ChapterChecklistSet carries the steps, by, via and digest]
/// V: present [construct: a law that escalates it sends it to a second chapter lead]
/// verdict: PASS
pub(crate) async fn set_checklist(
    s: &RestState, body: ChecklistBody, me: &str, ev: impl Into<Evidence>, digest: Option<String>,
) -> Result<ActOutcome, ApiError> {
    let ev: Evidence = ev.into();
    let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
    if !is_chapter_lead(&state, me) {
        return Err(ApiError { status: StatusCode::FORBIDDEN, message: "only a chapter lead can set the chapter's checklist".into() });
    }
    let steps = body.steps.into_iter().map(|b| ch::ChecklistStep {
        id: b.id,
        label: b.label.trim().to_string(),
        days_before: b.days_before,
        team: b.team.map(|t| t.trim().to_string()).filter(|t| !t.is_empty()),
        optional: b.optional,
        audience: b.audience,
        skippable: b.skippable,
    }).collect();
    let event = HubEvent::ChapterChecklistSet { steps, by: me.to_string(), via: ev.via,
        link_digest: digest.clone(), proposal_id: None, confirmed_by: None, confirmed_via: None };
    ch::check(&state.chapter, &event).map_err(ch_refused)?;
    governed_act(s, LEAD_ROLE, event, me, ev, digest).await
}

/// A checklist item's title, "<event>: <step>", within a commitment's limit: the event's name is
/// cut, the step's label never is (it is how a move finds the step again).
pub(crate) fn item_title(event_title: &str, label: &str) -> String {
    let room = commitments::MAX_TITLE_LEN.saturating_sub(2 + label.chars().count());
    let short: String = event_title.chars().take(room).collect();
    format!("{}: {label}", short.trim_end())
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct TodoBody {
    pub title: String,
    pub date: String,
    pub committee_id: String,
    pub owner: String,
    pub backup: String,
}

pub(crate) async fn add_todo(
    s: &RestState, body: TodoBody, by: &str, operator: bool,
) -> Result<serde_json::Value, ApiError> {
    let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
    let k = led_committee(&state, &body.committee_id, by, operator)?;
    let owner = known_party(&state, &body.owner, "owner")?;
    let backup = known_party(&state, &body.backup, "backup")?;
    let by_when = parse_local(&body.date, "17:00").ok_or_else(|| ApiError::bad_request("the date didn't read"))?;
    let now = Utc::now();
    let hours = (((by_when - now).num_hours()).max(24) as u32).min(commitments::MAX_WINDOW_HOURS);
    let title: String = body.title.trim().chars().take(commitments::MAX_TITLE_LEN).collect();
    let commitment_id = Uuid::new_v4().to_string();
    let index = checked_witness(s, HubEvent::CommitmentOpened {
        commitment_id: commitment_id.clone(),
        title,
        owner: owner.clone(),
        backup,
        leads_role: ch::committee_role(&k.committee_id),
        ladder: vec![hours, BACKUP_WINDOW_HOURS],
        due_at: None,
        recorded_by: s.sovereign_lct_id,
        basis: if owner.party_id == by { Basis::TakenBySelf } else { Basis::NamedByOther },
        group: None,
        target_at: Some(by_when),
        step_id: None,
    }).await?;
    Ok(serde_json::json!({ "opened": true, "commitment_id": commitment_id, "entry_index": index }))
}

/// The steps a planning form ticked: the checklist's own in its order, then any id it no longer
/// has. Those are passed on, not dropped, so `plan_event` refuses the form instead of planning
/// the event without a step the lead asked for.
fn form_items(form: &std::collections::HashMap<String, String>, steps: &[ch::ChecklistStep]) -> Vec<String> {
    let mut ids: Vec<String> = steps.iter().filter(|st| form.contains_key(&format!("item_{}", st.id))).map(|st| st.id.clone()).collect();
    let mut unknown: Vec<String> = form.keys().filter_map(|k| k.strip_prefix("item_"))
        .filter(|id| !steps.iter().any(|st| st.id == *id)).map(str::to_string).collect();
    unknown.sort();
    ids.extend(unknown);
    ids
}

fn form_field(form: &std::collections::HashMap<String, String>, k: &str) -> String {
    form.get(k).cloned().unwrap_or_default()
}

/// `POST /h/:token/plan` — a lead plans an event from their chapter page.
///
/// surface: chapter_plan_event   act: record an event and open its checklist, as a lead of its committee
/// S: low/reversible [construct: each item is a commitment; withdrawn ends one]
/// R: weak (possession of the lead's home link) [construct: read_home]
/// W: pass [construct: the party must lead the committee, re-checked under COMMITMENT_LOCK]
/// O: pass [construct: chapter::check and commitments::check before each witness]
/// A: pass [construct: ChapterEventPlanned names planned_by, via=link and the token's digest]
/// V: n/a (reversible)
/// verdict: PASS, read as possession-only like every link act
pub(crate) async fn home_plan(
    State(s): State<RestState>, Path(token): Path<String>,
    axum::extract::Form(form): axum::extract::Form<std::collections::HashMap<String, String>>,
) -> axum::response::Response {
    let claim = match verified_home(&s, &token).await {
        Ok(c) => c,
        Err(page) => return page,
    };
    let _serial = COMMITMENT_LOCK.lock().await;
    let (me, steps) = {
        let ledger = s.ledger.lock().await;
        let state = s.projected(&ledger);
        (state.invites.canonical_id(&claim.party_id), checklist_steps(&state))
    };
    // The form must be drawn from the checklist as it stands now, read under the write lock. A
    // form from before a checklist change (or from a page too old to carry a revision) is refused
    // before anything is recorded: its ticked ids may now name other steps, or none.
    if form.get("checklist_rev").map(String::as_str) != Some(checklist_rev(&steps).as_str()) {
        return form_page(StatusCode::CONFLICT, "Not saved", &claim.token,
            "Not saved: the chapter's checklist changed after this page was opened, so nothing was planned. \
             Please reload your chapter page and plan the event again.");
    }
    let body = PlanBody {
        title: form_field(&form, "title"), date: form_field(&form, "date"), time: form_field(&form, "time"),
        committee_id: form_field(&form, "committee_id"), owner: form_field(&form, "owner"),
        backup: form_field(&form, "backup"), items: Some(form_items(&form, &steps)),
    };
    match plan_event(&s, body, &me, AckVia::Link, Some(claim.digest.clone()), false).await {
        Ok(v) => {
            let id = v["event_id"].as_str().unwrap_or_default().to_string();
            link_page_response(StatusCode::OK, "Planned", &format!(
                "<h1>Planned.</h1><p>The owner and backup will each get an email.</p>\
                 <p><a href=\"/h/{t}/e/{id}\">See the checklist</a> · <a href=\"/h/{t}\">Your chapter page</a></p>",
                t = esc(&claim.token), id = esc(&id)))
        }
        Err(e) => api_error_page(&claim.token, e),
    }
}

/// `POST /h/:token/todo` — a lead adds a to-do for their committee. Same reading as plan.
pub(crate) async fn home_todo(
    State(s): State<RestState>, Path(token): Path<String>,
    axum::extract::Form(form): axum::extract::Form<std::collections::HashMap<String, String>>,
) -> axum::response::Response {
    let claim = match verified_home(&s, &token).await {
        Ok(c) => c,
        Err(page) => return page,
    };
    let _serial = COMMITMENT_LOCK.lock().await;
    let me = { let ledger = s.ledger.lock().await; s.projected(&ledger).invites.canonical_id(&claim.party_id) };
    let body = TodoBody {
        title: form_field(&form, "title"), date: form_field(&form, "date"),
        committee_id: form_field(&form, "committee_id"), owner: form_field(&form, "owner"),
        backup: form_field(&form, "backup"),
    };
    match add_todo(&s, body, &me, false).await {
        Ok(_) => form_page(StatusCode::OK, "Added", &claim.token, "Added. The owner and backup will hear about it."),
        Err(e) => api_error_page(&claim.token, e),
    }
}

/// `POST /h/:token/e/:event_id/close` — the owner, backup or a lead closes the event.
pub(crate) async fn home_close_event(
    State(s): State<RestState>, Path((token, event_id)): Path<(String, String)>,
) -> axum::response::Response {
    let claim = match verified_home(&s, &token).await {
        Ok(c) => c,
        Err(page) => return page,
    };
    let _serial = COMMITMENT_LOCK.lock().await;
    let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
    let me = state.invites.canonical_id(&claim.party_id);
    let Some(e) = state.chapter.events.get(&event_id) else {
        return form_page(StatusCode::NOT_FOUND, "Not found", &claim.token, "That event isn't here.");
    };
    if !can_close_event(&state, e, &me) {
        return form_page(StatusCode::FORBIDDEN, "Not yours", &claim.token,
            "Only the event's owner, its backup or a committee lead can close it.");
    }
    let r = chapter_witness(&s, HubEvent::ChapterEventClosed {
        event_id: event_id.clone(), by: me, via: AckVia::Link, link_digest: Some(claim.digest.clone()),
        closed_at: Utc::now(),
    }).await;
    match r {
        Ok(_) => link_page_response(StatusCode::OK, "Closed", &format!(
            "<h1>Closed. The recap is on its way to the committee.</h1><p><a href=\"/h/{t}/e/{id}\">See the record</a></p>",
            t = esc(&claim.token), id = esc(&event_id))),
        Err(e) => api_error_page(&claim.token, e),
    }
}

/// Chapter wording for a nudge about an email to the chapter or a checklist item. `None` for
/// anything else, which keeps the commitments wording.
pub(crate) fn chapter_nudge_message(
    state: &HubState, c: &Commitment, t: &commitments::NudgeTarget, name: &dyn Fn(&PartyRef) -> String,
) -> Option<(String, String)> {
    use commitments::{EscalationStep, NudgeAbout};
    let owner = first_name(&name(&c.owner));
    let backup = first_name(&name(&c.backup));
    if let Some(r) = state.chapter.request_of_commitment(&c.commitment_id).filter(|r| r.from.is_some()) {
        let team = if r.to_leads { "the chapter leads".to_string() } else { committee_name(state, &r.committee_id) };
        let subject = c.title.clone();
        return Some(match t.about {
            NudgeAbout::NamedOwner | NudgeAbout::HandedOwner => (subject.clone(),
                format!("A chapter member wrote to {team}, and it's yours to answer. {backup} is your backup.")),
            NudgeAbout::NamedBackup | NudgeAbout::HandedBackup => (format!("You're backup on: {subject}"),
                format!("{owner} is answering a member's message to {team}. If it goes unanswered, it comes to you. \
                    Nothing to do now.")),
            NudgeAbout::HandedAway => (format!("Off your list: {subject}"), format!("{owner} has it now.")),
            NudgeAbout::Escalated => (format!("Still unanswered: {subject}"),
                format!("A member's message to {team} hasn't been answered yet, so it's with you now.")),
        });
    }
    if let Some(r) = state.chapter.request_of_commitment(&c.commitment_id) {
        let subject = c.title.trim_start_matches("Email: ").to_string();
        let team = committee_name(state, &r.committee_id);
        return Some(match t.about {
            NudgeAbout::NamedOwner | NudgeAbout::HandedOwner => (format!("New email to the chapter: {subject}"),
                format!("An email came in to the chapter, and it's yours to answer ({team}). {backup} is your backup.")),
            NudgeAbout::NamedBackup | NudgeAbout::HandedBackup => (format!("You're backup on: {subject}"),
                format!("{owner} is answering an email to the chapter. If it goes unanswered, it comes to you. \
                    Nothing to do now.")),
            NudgeAbout::HandedAway => (format!("Off your list: {subject}"), format!("{owner} has it now.")),
            NudgeAbout::Escalated => {
                let step = c.escalations.iter().find(|e| e.index == t.about_index).map(|e| e.step);
                match step {
                    Some(EscalationStep::Leads) => (format!("Nobody has answered: {subject}"), format!(
                        "An email to the chapter has gone unanswered by {owner} and then {backup}. It's with the \
                         leads now: one of you, please take it or pass it on.")),
                    _ => (format!("Still unanswered: {subject}"), format!(
                        "{owner} hasn't answered this email to the chapter yet, so as backup it's with you now.")),
                }
            }
        });
    }
    if is_event_item(c) {
        let (event, item) = c.title.split_once(": ").map(|(e, i)| (e.to_string(), i.to_string()))
            .unwrap_or((String::new(), c.title.clone()));
        let when = target_of(c).map(|d| format!(" It was due {}.", local_day(d))).unwrap_or_default();
        if let NudgeAbout::Escalated = t.about {
            let step = c.escalations.iter().find(|e| e.index == t.about_index).map(|e| (e.step, e.cause));
            return Some(match step {
                Some((_, commitments::EscalationCause::Stuck)) => (format!("{event}: help needed on {item}"),
                    format!("{owner} asked for help with {item} for {event}. It's with you now.")),
                Some((EscalationStep::Leads, _)) => (format!("{event}: {item} still isn't done"), format!(
                    "{item} for {event} isn't marked done, and neither {owner} nor {backup} has picked it up.{when} \
                     It's with the committee leads now.")),
                _ => (format!("{event}: {item} isn't done yet"), format!(
                    "{item} for {event} isn't marked done.{when} {owner} owns it; as backup, it's with you now.")),
            });
        }
    }
    None
}

// ---------------------------------------------------------------------------------------------
// Requests: the inbound email on its job page, and passing it on
// ---------------------------------------------------------------------------------------------

fn mailto(to: &str, subject: &str) -> String {
    let enc = |s: &str| s.bytes().map(|b| match b {
        b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => (b as char).to_string(),
        _ => format!("%{b:02X}"),
    }).collect::<String>();
    let subj = if subject.to_ascii_lowercase().starts_with("re:") { subject.to_string() } else { format!("Re: {subject}") };
    format!("mailto:{}?subject={}", enc(to), enc(&subj))
}

/// The top of a job page for an email to the chapter: who wrote, what they said, and a reply
/// button that opens the person's own mail program. The answers follow it.
pub(crate) fn request_head(s: &RestState, state: &HubState, c: &Commitment, owner_view: bool, owner: &str, backup: &str) -> String {
    let Some(r) = state.chapter.request_of_commitment(&c.commitment_id) else { return String::new() };
    let intake = load_intake(&s.paths.root).unwrap_or_default();
    let who = if owner_view {
        format!("It's yours to answer. {} is your backup.", first_name(backup))
    } else {
        format!("{} has it. You're named on it too.", first_name(owner))
    };
    // A chapter person's message (R8): no address to show or reply to. The button is how people
    // reach each other, so the answer goes back through the chapter, not to a personal address.
    if r.from.is_some() {
        let to = if r.to_leads { "the chapter leads".to_string() } else { committee_name(state, &r.committee_id) };
        let mut html = format!("<p class=\"kicker\">A message from a chapter member · to {}</p>", esc(&to));
        match intake.requests.get(&r.request_id) {
            Some(m) => html.push_str(&format!("<h1>{}</h1><p><b>{}</b><br><span class=\"muted\">{}</span></p><pre>{}</pre>",
                esc(&m.subject), esc(&m.from_name), esc(&local_time(m.received_at)), esc(&m.excerpt))),
            None => html.push_str(&format!("<h1>{}</h1><p class=\"muted\">The message has been erased.</p>", esc(&c.title))),
        }
        html.push_str(&format!("<p>{}</p>", esc(&who)));
        return html;
    }
    let mut html = format!("<p class=\"kicker\">An email to the chapter · {}</p>", esc(&committee_name(state, &r.committee_id)));
    match intake.requests.get(&r.request_id) {
        Some(m) => {
            html.push_str(&format!("<h1>{}</h1><p><b>{}</b> &lt;{}&gt;<br><span class=\"muted\">{}</span></p><pre>{}</pre>",
                esc(&m.subject), esc(&m.from_name), esc(&m.from_address), esc(&local_time(m.received_at)), esc(&m.excerpt)));
            if let Some(p) = m.from_party.as_deref().filter(|p| knows(state, p)) {
                html.push_str(&format!("<p class=\"muted\">From {}, who is in the chapter.</p>",
                    esc(&name_by_id(state, &load_book(s).unwrap_or_default(), p))));
            }
            if m.failed_check {
                html.push_str("<p class=\"standing\">This failed the sender check, so it may not be from who it says. Forwarded mail \
                    can fail it too. Be careful with links and requests for money.</p>");
            }
            html.push_str(&format!("<p>{}</p>", esc(&who)));
            html.push_str(&format!("<p><a class=\"button\" href=\"{}\">Reply from your email</a></p>",
                esc(&mailto(&m.from_address, &m.subject))));
            html.push_str("<p class=\"muted\">Reply as you normally would, then press \"I've answered it\" below.</p>");
        }
        None => html.push_str(&format!("<h1>{}</h1><p class=\"muted\">The original message has been erased.</p><p>{}</p>",
            esc(c.title.trim_start_matches("Email: ")), esc(&who))),
    }
    html
}

pub(crate) fn request_act_label(act: LinkAct, backup: &str) -> String {
    match act {
        LinkAct::Ack => "I'll answer it".to_string(),
        LinkAct::Done => "I've answered it".to_string(),
        LinkAct::Handoff => format!("Hand it to {}", first_name(backup)),
        LinkAct::Take => "I'll answer it instead".to_string(),
        LinkAct::Update => "Still on it".to_string(),
        LinkAct::Stuck => "I need help".to_string(),
        LinkAct::Skip => "Skip it".to_string(),
    }
}

/// The rest of a request's page: where else it could go, and where it has been.
pub(crate) fn request_panel(s: &RestState, state: &HubState, c: &Commitment, token: &str) -> String {
    let Some(r) = state.chapter.request_of_commitment(&c.commitment_id) else { return String::new() };
    let mut html = String::from("<section class=\"request\">");
    if c.is_open() {
        let mut others: Vec<&Committee> = state.chapter.live_committees()
            .filter(|k| k.committee_id != r.committee_id && request_pair(state, k).is_some()).collect();
        others.sort_by_key(|k| k.name.to_lowercase());
        if !others.is_empty() {
            html.push_str("<details><summary>Belongs with another committee?</summary><div class=\"chips\">");
            for k in others {
                html.push_str(&format!("<form method=\"post\" action=\"/c/{}/pass/{}\"><button>{}</button></form>",
                    esc(token), esc(&k.committee_id), esc(&k.name)));
            }
            html.push_str("</div><p class=\"muted\">Their lead gets it, with a backup, and it leaves your list.</p></details>");
        }
    }
    if !r.passes.is_empty() {
        let book = load_book(s).unwrap_or_default();
        html.push_str("<p class=\"muted\">");
        for p in &r.passes {
            html.push_str(&format!("{} passed it from {} to {}. ", esc(&first_name(&name_by_id(state, &book, &p.by))),
                esc(&committee_name(state, &p.from_committee_id)), esc(&committee_name(state, &p.to_committee_id))));
        }
        html.push_str("</p>");
    }
    html.push_str("</section>");
    html
}

/// Pass a request to another committee: the job that carried it is withdrawn, and a new one opens
/// for that committee's first two people. The caller holds [`COMMITMENT_LOCK`].
pub(crate) async fn pass_request(
    s: &RestState, commitment_id: &str, party_id: &str, to_committee_id: &str, via: AckVia, digest: Option<String>,
) -> Result<serde_json::Value, ApiError> {
    let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
    let party_id = state.invites.canonical_id(party_id);
    let c = projected_commitment(&state, commitment_id)?;
    let named = c.owner.party_id == party_id || c.backup.party_id == party_id
        || lead_parties(&state, &c).iter().any(|p| p.party_id == party_id) || party_id == s.sovereign_lct_id.to_string();
    if !named {
        return Err(ApiError { status: StatusCode::FORBIDDEN, message: "you're no longer named on this".into() });
    }
    let r = state.chapter.request_of_commitment(&c.commitment_id)
        .ok_or_else(|| ApiError::bad_request("this isn't an inbound request"))?.clone();
    let to = state.chapter.committees.get(to_committee_id).filter(|k| !k.retired)
        .ok_or_else(|| ApiError::bad_request("no such committee"))?;
    let (owner, backup) = request_pair(&state, to)
        .ok_or_else(|| ApiError::bad_request(format!("{} needs two people before it can take requests", to.name)))?;
    let new_id = Uuid::new_v4().to_string();
    let passed = HubEvent::RequestPassed {
        request_id: r.request_id.clone(), from_commitment_id: c.commitment_id.clone(),
        to_committee_id: to.committee_id.clone(), to_commitment_id: new_id.clone(),
        by: party_id.clone(), via, link_digest: digest.clone(),
    };
    // Check the pass before writing anything, so a refused pass leaves the job where it was.
    ch::check(&state.chapter, &passed).map_err(ch_refused)?;
    witness_resolution(s, &c, ResolveBody { outcome: Outcome::Withdrawn, by: party_id.clone() }, digest).await?;
    checked_witness(s, HubEvent::CommitmentOpened {
        commitment_id: new_id.clone(),
        title: c.title.clone(),
        owner,
        backup,
        leads_role: ch::committee_role(&to.committee_id),
        ladder: request_ladder(),
        due_at: None,
        recorded_by: s.sovereign_lct_id,
        basis: Basis::NamedByOther,
        group: Some(ch::request_group(&r.request_id)),
        target_at: None,
        step_id: None,
    }).await?;
    let index = chapter_witness(s, passed).await?;
    Ok(serde_json::json!({ "passed": true, "to": to.name, "commitment_id": new_id, "entry_index": index }))
}

/// `POST /c/:token/pass/:committee_id` — pass an inbound request on, from its job link.
///
/// surface: chapter_pass_request   act: move a request to another committee
/// S: low/reversible [construct: the new committee can pass it back]
/// R: weak (possession of the job link) [construct: read_link]
/// W: pass [construct: owner, backup or a lead of the job, re-derived under COMMITMENT_LOCK]
/// O: pass [construct: the pass is checked before the withdrawal is written]
/// A: pass [construct: RequestPassed and the withdrawal both carry the link's digest]
/// V: n/a (reversible)
/// verdict: PASS
pub(crate) async fn link_pass(
    State(s): State<RestState>, Path((token, committee_id)): Path<(String, String)>,
) -> axum::response::Response {
    let claim = match verified_link(&s, &token).await {
        Ok(claim) => claim,
        Err(page) => return page,
    };
    let _serial = COMMITMENT_LOCK.lock().await;
    match pass_request(&s, &claim.commitment_id, &claim.party_id, &committee_id, AckVia::Link, Some(claim.digest.clone())).await {
        Ok(v) => link_page_response(StatusCode::OK, "Passed", &format!(
            "<h1>Passed to {}. They'll get an email.</h1>", esc(v["to"].as_str().unwrap_or("them")))),
        Err(e) => {
            let msg = if e.status.is_server_error() { "That didn't save just now. Please try again later.".to_string() } else { e.message };
            link_page_response(StatusCode::CONFLICT, "Not passed", &format!("<h1>Not passed</h1><p>{}</p>", esc(&msg)))
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Operator routes: committees, intake, planning, notices
// ---------------------------------------------------------------------------------------------

#[derive(Deserialize)]
pub(crate) struct CommitteeBody {
    #[serde(default)]
    committee_id: Option<String>,
    name: String,
    #[serde(default)]
    purpose: String,
    leads: Vec<PartyRef>,
    #[serde(default)]
    members: Vec<PartyRef>,
    #[serde(default)]
    inbox: bool,
    #[serde(default)]
    retired: bool,
}

/// `POST /admin/api/chapter/committees` — create a committee, or replace one whole (with its id).
///
/// surface: admin_committee_set   act: record a committee's name, leads and members
/// S: low/reversible [construct: the next set replaces it; retired ends it]
/// R: pass [construct: require_loopback]   W: pass [construct: operator plane; every party checked]
/// O: pass [construct: COMMITMENT_LOCK; chapter::check before witness_event]
/// A: pass [construct: CommitteeSet carries set_by; a change to who leads the chapter is its own
///    ChapterRoleHeld, by sovereign]
/// V: n/a (reversible)
/// verdict: PASS
///
/// The first committee flagged `inbox` sets up the chapter's roles from its people. After that,
/// changing that committee's leads here changes who holds the Chapter-lead role, at once and in
/// the Sovereign's name (chapter roles PRD §9). Whoever that newly seats is told.
pub(crate) async fn admin_committee_set(
    State(s): State<RestState>, ConnectInfo(peer): ConnectInfo<SocketAddr>, Json(body): Json<CommitteeBody>,
) -> Result<Json<serde_json::Value>, ApiError> {
    require_loopback(&peer)?;
    let _serial = COMMITMENT_LOCK.lock().await;
    let now = Utc::now();
    let state = prepare(&s, now).await?;
    let before = chapter_leads(&state, now);
    let book = load_book(&s)?;
    for p in body.leads.iter().chain(body.members.iter()) {
        check_party(&state, &book, p, "committee")?;
    }
    let who = |list: &[PartyRef]| -> Vec<PartyRef> { list.iter().map(|p| canonical(&state, p)).collect() };
    let (leads, members) = (who(&body.leads), who(&body.members));
    let committee_id = body.committee_id.unwrap_or_else(ch::new_id);
    let is_inbox = body.inbox && !body.retired;
    let mut writes = Vec::new();
    if is_inbox && state.chapter.inbox().is_some_and(|k| k.committee_id == committee_id) {
        writes.extend(sovereign_seats(&state, &leads));
    }
    writes.push(HubEvent::CommitteeSet {
        committee_id: committee_id.clone(),
        name: body.name.trim().to_string(),
        purpose: body.purpose.trim().to_string(),
        leads,
        members,
        inbox: body.inbox,
        retired: body.retired,
        set_by: s.sovereign_lct_id,
    });
    dry_run(&state.chapter, &writes)?;
    let mut index = 0;
    for e in writes {
        index = chapter_witness(&s, e).await?;
    }
    if is_inbox {
        let state = prepare(&s, now).await?;
        let seated: Vec<String> = chapter_leads(&state, now).into_iter().map(|p| p.party_id)
            .filter(|id| !before.iter().any(|b| b.party_id == *id)).collect();
        if !seated.is_empty() {
            let mut file = load_notices(&s.paths.root)?;
            file.seated.extend(seated.into_iter().map(|id| (id, index)));
            save_notices(&s.paths.root, &file)?;
        }
    }
    Ok(Json(serde_json::json!({ "set": true, "committee_id": committee_id, "entry_index": index })))
}

/// `GET /admin/api/chapter` — committees, events and requests, with names, for the operator.
pub(crate) async fn admin_chapter(
    State(s): State<RestState>, ConnectInfo(peer): ConnectInfo<SocketAddr>,
) -> Result<Json<serde_json::Value>, ApiError> {
    require_loopback(&peer)?;
    let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
    let book = load_book(&s)?;
    let pv = |p: &PartyRef| party_view(&state, &book, &canonical(&state, p));
    let committees: Vec<serde_json::Value> = state.chapter.committees.values().map(|k| serde_json::json!({
        "committee_id": k.committee_id, "name": k.name, "purpose": k.purpose, "inbox": k.inbox, "retired": k.retired,
        "leads": k.leads.iter().map(pv).collect::<Vec<_>>(), "members": k.members.iter().map(pv).collect::<Vec<_>>(),
    })).collect();
    let events: Vec<serde_json::Value> = state.chapter.events.values().map(|e| serde_json::json!({
        "event_id": e.event_id, "title": e.title, "starts_at": e.starts_at, "committee_id": e.committee_id,
        "owner": pv(&e.owner), "backup": pv(&e.backup), "closed": e.closed.is_some(),
        "items": items_of_event(&state, &e.event_id).iter().map(|c| serde_json::json!({
            "commitment_id": c.commitment_id, "title": c.title, "status": job_status(&state, &book, c) })).collect::<Vec<_>>(),
    })).collect();
    let requests: Vec<serde_json::Value> = state.chapter.requests.values().map(|r| serde_json::json!({
        "request_id": r.request_id, "committee_id": r.committee_id, "commitment_id": r.commitment_id,
        "received_at": r.received_at, "passes": r.passes.len(),
    })).collect();
    Ok(Json(serde_json::json!({ "committees": committees, "events": events, "requests": requests })))
}

/// `GET /admin/api/chapter/home-link/:party_id` — the operator's copy of one person's chapter page
/// link, to hand over in person or paste into a first email.
pub(crate) async fn admin_home_link(
    State(s): State<RestState>, ConnectInfo(peer): ConnectInfo<SocketAddr>, Path(party_id): Path<String>,
) -> Result<Json<serde_json::Value>, ApiError> {
    require_loopback(&peer)?;
    let base = link_base().ok_or_else(|| ApiError::bad_request("set HUB_PUBLIC_BASE_URL first"))?;
    let _serial = COMMITMENT_LOCK.lock().await;
    let key = link_key_or_create(&s.paths.root).map_err(ApiError::internal)?;
    let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
    let rules = link_rules(&s).await;
    Ok(Json(serde_json::json!({ "link": home_url_for(&state, &base, &key, &party_id, &rules, Utc::now()),
        "works_for": rules.of(LinkKind::ChapterPage).spoken() })))
}

#[derive(Deserialize)]
pub(crate) struct IntakeBody {
    pub message_id: String,
    #[serde(default)]
    pub from_name: String,
    pub from_address: String,
    #[serde(default)]
    pub subject: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub received_at: Option<DateTime<Utc>>,
    /// What the carrier saw about the sender and the kind of mail. An older carrier sends none.
    #[serde(default)]
    pub facts: Option<hub_lib::intake_filter::MailFacts>,
}

/// `POST /admin/api/chapter/intake` — one inbound email, from the intake carrier. It becomes a
/// job for whoever holds the Intake role, with its backup or a chapter lead behind them, and the
/// chapter leads are the last step. The same message twice opens one job.
///
/// surface: admin_chapter_intake   act: turn an inbound email into a job
/// S: low/reversible [construct: a commitment; the owner can close it or pass it on]
/// R: pass [construct: require_loopback; the carrier runs as the operator]
/// W: pass [construct: operator plane]
/// O: pass [construct: COMMITMENT_LOCK; dedup by Message-ID in the intake file before any witness]
/// A: pass [construct: RequestReceived; the sender and text stay in the 0600 intake file (C3)]
/// V: present [construct: the intake file entry is erasable; the ledger keeps the subject line only]
/// verdict: PASS
pub(crate) async fn admin_intake(
    State(s): State<RestState>, ConnectInfo(peer): ConnectInfo<SocketAddr>, Json(body): Json<IntakeBody>,
) -> Result<Json<serde_json::Value>, ApiError> {
    require_loopback(&peer)?;
    intake(&s, body).await.map(Json)
}

fn clip(s: &str, n: usize) -> String {
    let t: String = s.chars().filter(|c| !c.is_control() || *c == '\n').take(n).collect();
    t.trim().to_string()
}

pub(crate) async fn intake(s: &RestState, body: IntakeBody) -> Result<serde_json::Value, ApiError> {
    let message_id = body.message_id.trim().to_string();
    if message_id.is_empty() || message_id.len() > 300 {
        return Err(ApiError::bad_request("message_id is required"));
    }
    let from_address = check_address(&body.from_address)?;
    let subject = clip(body.subject.lines().next().unwrap_or(""), MAX_SUBJECT_CHARS);
    let now = Utc::now();
    let mut mail = IntakeMessage {
        message_id,
        from_name: clip(&body.from_name, 80),
        from_address,
        subject: if subject.is_empty() { "(no subject)".to_string() } else { subject },
        excerpt: clip(&body.text, MAX_EXCERPT_CHARS),
        received_at: body.received_at.unwrap_or(now),
        taken_at: Some(now),
        failed_check: false,
        from_party: None,
    };
    let _serial = COMMITMENT_LOCK.lock().await;
    {
        // Known by any of their addresses: a reply from a second address is still that person.
        let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
        mail.from_party = person_by_address(&state, &load_book(s).unwrap_or_default(), &mail.from_address).map(|p| p.party_id);
    }
    let requests = load_intake(&s.paths.root)?;
    // A message already on its way to being a request was let through once. It isn't judged again.
    if !requests.requests.values().any(|m| m.message_id == mail.message_id) {
        let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
        mail_route(&state)?;
        if let Some(set_aside) = filter_mail(s, &state, &requests, &mut mail, &body.facts.unwrap_or_default(), now).await? {
            return Ok(set_aside);
        }
    }
    open_request(s, mail).await
}

/// The committee that answers the chapter's email, and who a new one goes to.
///
/// The chapter not being set up to take mail yet is the hub's state, not the message's fault:
/// 503, so the carrier keeps the message and tries again. A 4xx here would tell it to quarantine
/// every message that arrives until someone sets the inbox committee up.
fn mail_route(state: &HubState) -> Result<(&Committee, PartyRef, PartyRef), ApiError> {
    let not_ready = |m: &str| ApiError { status: StatusCode::SERVICE_UNAVAILABLE, message: m.to_string() };
    let inbox = state.chapter.inbox().ok_or_else(|| not_ready("no committee answers the chapter's address yet"))?;
    let (owner, backup) = request_pair(state, inbox).ok_or_else(|| not_ready("answering the chapter's email needs two people"))?;
    Ok((inbox, owner, backup))
}

/// Make one email a job for whoever answers the chapter's email. The same message twice opens one
/// job. The caller holds [`COMMITMENT_LOCK`].
pub(crate) async fn open_request(s: &RestState, mail: IntakeMessage) -> Result<serde_json::Value, ApiError> {
    let mut file = load_intake(&s.paths.root)?;
    let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
    // A message is a duplicate once its request is on the record. The message is stored before
    // its job is opened, so one whose job was never recorded (the write after the save failed) is
    // still in the file: the retry finishes it under the same request, and is not a duplicate.
    let stored = file.requests.iter().find(|(_, m)| m.message_id == mail.message_id).map(|(rid, _)| rid.clone());
    if let Some(rid) = stored.as_ref().filter(|rid| state.chapter.requests.contains_key(*rid)) {
        return Ok(serde_json::json!({ "received": true, "duplicate": true, "request_id": rid }));
    }
    let (inbox, owner, backup) = mail_route(&state)?;
    let resumed = stored.is_some();
    let request_id = stored.unwrap_or_else(ch::new_id);
    // The job an earlier try opened for this request, if that write landed and the next didn't.
    let group = ch::request_group(&request_id);
    let opened = state.commitments.values().find(|c| c.group.as_deref() == Some(group.as_str()))
        .map(|c| c.commitment_id.clone());
    let commitment_id = opened.clone().unwrap_or_else(|| Uuid::new_v4().to_string());
    let title: String = format!("Email: {}", mail.subject).chars().take(commitments::MAX_TITLE_LEN).collect();
    // A request finished on a retry keeps the time its message was stored with.
    let received_at = file.requests.get(&request_id).map(|m| m.received_at).unwrap_or(mail.received_at);
    // The message goes to the intake file first: a job whose message is missing is worse than a
    // stored message whose job failed to open (the carrier retries, and the retry finishes it).
    let from_party = file.requests.get(&request_id).map_or_else(|| mail.from_party.clone(), |m| m.from_party.clone());
    if !resumed {
        file.requests.insert(request_id.clone(), mail);
        save_intake(&s.paths.root, &file)?;
    }
    if opened.is_none() {
        checked_witness(s, HubEvent::CommitmentOpened {
            commitment_id: commitment_id.clone(),
            title,
            owner,
            backup,
            leads_role: ch::committee_role(&inbox.committee_id),
            ladder: request_ladder(),
            due_at: None,
            recorded_by: s.sovereign_lct_id,
            basis: Basis::NamedByOther,
            group: Some(group),
            target_at: None,
            step_id: None,
        }).await?;
    }
    let index = chapter_witness(s, HubEvent::RequestReceived {
        request_id: request_id.clone(), commitment_id: commitment_id.clone(),
        committee_id: inbox.committee_id.clone(), channel: "email".into(), received_at,
    }).await?;
    Ok(serde_json::json!({ "received": true, "request_id": request_id, "commitment_id": commitment_id, "entry_index": index,
        "from_party": from_party }))
}

/// `POST /admin/api/chapter/events` — the operator plans an event on a lead's behalf.
pub(crate) async fn admin_plan_event(
    State(s): State<RestState>, ConnectInfo(peer): ConnectInfo<SocketAddr>, Json(body): Json<PlanBody>,
) -> Result<Json<serde_json::Value>, ApiError> {
    require_loopback(&peer)?;
    let _serial = COMMITMENT_LOCK.lock().await;
    let by = s.sovereign_lct_id.to_string();
    plan_event(&s, body, &by, AckVia::Operator, None, true).await.map(Json)
}

/// The notices owed now: one welcome per chapter person, one "you're on this event" per owner and
/// backup the planner didn't name themselves, and one recap per committee person when an event
/// closes. Each is sent once; a failure is retried up to [`NOTICE_MAX_ATTEMPTS`] times.
/// Tests only, under the default lifetimes: the carrier's listing is [`due_notices_to`].
#[cfg(test)]
pub(crate) fn due_notices(
    s: &RestState, state: &HubState, book: &ContactBook, file: &NoticeFile, base: Option<&str>, key: Option<&[u8; 32]>,
    now: DateTime<Utc>,
) -> Vec<serde_json::Value> {
    due_notices_to(s, state, book, file, base, key, None, &LinkLifetimesPolicy::default(), now)
}

/// Notices whose answer is given only on the hub's chapter page: the site has no page for a role
/// offer or a lead's seat yet, so on a joined site these keep the hub's link.
fn answered_on_hub_page(notice_id: &str) -> bool {
    notice_id.starts_with("role_offer:") || notice_id.starts_with("seated:")
}

/// [`due_notices`], with the joined site's page for members ([`member_site_url`]). When `site` is
/// set, a notice's "your chapter page" points there instead of the hub, except where
/// [`answered_on_hub_page`]. The welcome's one-click leave link stays the hub's.
#[allow(clippy::too_many_arguments)]
pub(crate) fn due_notices_to(
    s: &RestState, state: &HubState, book: &ContactBook, file: &NoticeFile, base: Option<&str>, key: Option<&[u8; 32]>,
    site: Option<&str>, rules: &LinkLifetimesPolicy, now: DateTime<Utc>,
) -> Vec<serde_json::Value> {
    let mut out = Vec::new();
    let page_life = rules.of(LinkKind::ChapterPage).spoken();
    let home = |id: &str, party: &str| match (site.filter(|_| !answered_on_hub_page(id)), base, key) {
        // Links are on only with a public base, as for nudges: the site doesn't switch them on alone.
        (Some(site), Some(_), Some(_)) => format!("\n\nYour chapter page: {site}"),
        (None, Some(b), Some(k)) => format!("\n\nYour chapter page: {} (it works for {page_life})",
            home_url_for(state, b, k, party, rules, now)),
        _ => String::new(),
    };
    let mut push = |id: String, p: &PartyRef, subject: String, body: String| {
        if file.sent.contains(&id) || file.failures.get(&id).copied().unwrap_or(0) >= NOTICE_MAX_ATTEMPTS {
            return;
        }
        let Some(address) = book.address_of(p) else { return };
        let home = home(&id, &p.party_id);
        out.push(serde_json::json!({ "notice_id": id, "party_id": p.party_id, "address": address,
            "subject": subject, "body": format!("{body}{home}") }));
    };
    let chapter = &s.hub_name;
    for p in chapter_people(state) {
        if !file.invited.contains(&p.party_id) {
            continue;
        }
        let who = first_name(&name_of(state, book, &p));
        let roles: Vec<String> = state.chapter.live_committees().filter(|k| committee_people(state, k).iter().any(|q| q.party_id == p.party_id))
            .map(|k| if is_lead_of(state, k, &p.party_id) { format!("{} (lead)", k.name) } else { k.name.clone() }).collect();
        push(format!("welcome:{}", p.party_id), &p, format!("{chapter}: who owns what, from now on"), format!(
            "Hi {who},\n\n{chapter} now keeps track of who owns what, so nothing gets dropped. You're on: {}.\n\n\
             How it works: when something is yours, you get one email with a link where you can say yes, mark it \
             done, or hand it to your backup. Every job has a backup. If something goes quiet, it goes to the backup, then to the committee \
             leads. You don't need to log in or install anything; keep using email and Slack as you do now.\n\n\
             Your chapter page shows what needs you, upcoming events, and who does what.{}",
            roles.join(", "),
            match (base, key) {
                (Some(b), Some(k)) => format!("\n\nNot for you? One click takes you off: {}/leave (the link works for {page_life})",
                    home_url_for(state, b, k, &p.party_id, rules, now)),
                _ => String::new(),
            }));
    }
    for e in state.chapter.events.values() {
        let planner = state.invites.canonical_id(&e.planned_by);
        let items: Vec<String> = items_of_event(state, &e.event_id).iter()
            .map(|c| c.title.rsplit(": ").next().unwrap_or(&c.title).to_string()).collect();
        let by = acted_as(&first_name(&name_by_id(state, book, &planner)), e.via);
        let owner = canonical(state, &e.owner);
        let backup = canonical(state, &e.backup);
        let _ = &items;
        // One email per person per event, listing every step they own or back up.
        let event_items = items_of_event(state, &e.event_id);
        let mut people: Vec<PartyRef> = vec![owner.clone(), backup.clone()];
        for c in &event_items {
            for p in [&c.owner, &c.backup] {
                if !people.iter().any(|q| q.party_id == p.party_id) {
                    people.push(p.clone());
                }
            }
        }
        for p in people {
            if p.party_id == planner {
                continue;
            }
            let short = |c: &&Commitment| c.title.rsplit(": ").next().unwrap_or(&c.title).to_string();
            let owns: Vec<String> = event_items.iter().filter(|c| c.owner.party_id == p.party_id)
                .map(|c| match target_of(c) { Some(d) => format!("{} (by {})", short(c), local_day(d)), None => short(c) }).collect();
            let backs: Vec<String> = event_items.iter().filter(|c| c.backup.party_id == p.party_id).map(short).collect();
            let role = if p.party_id == owner.party_id {
                format!("and put you down as the event's owner, with {} as backup", first_name(&name_of(state, book, &backup)))
            } else if p.party_id == backup.party_id {
                format!("with {} as owner and you as backup", first_name(&name_of(state, book, &owner)))
            } else {
                format!("run by {}", first_name(&name_of(state, book, &owner)))
            };
            let mut body = format!("{by} planned {} for {}, {role}.\n", e.title, local_time(e.starts_at));
            if !owns.is_empty() {
                body.push_str(&format!("\nYours: {}.\n", owns.join(", ")));
            }
            if !backs.is_empty() {
                body.push_str(&format!("\nYou're the backup on: {}.\n", backs.join(", ")));
            }
            body.push_str("\nThere's nothing to answer now. You'll get a reminder only if a date passes and the step isn't \
                marked done.");
            let subject = if owns.is_empty() { format!("{}: you're a backup", e.title) } else { format!("{}: what's yours", e.title) };
            push(format!("planned:{}:{}", e.event_id, p.party_id), &p, subject, body);
        }
        // The event has a new date: one email to each person with a part in it, for the latest move
        // only. If the chapter's list was told the old date, the committee's leads hear that too.
        if let Some(m) = e.moves.last().filter(|_| e.closed.is_none() && e.starts_at > now) {
            let mover = state.invites.canonical_id(&m.by);
            let stale = list_has_old_date(state, e);
            let leads: Vec<PartyRef> = state.chapter.committees.get(&e.committee_id)
                .map(|k| k.leads.iter().map(|p| canonical(state, p)).collect()).unwrap_or_default();
            let open: Vec<&&Commitment> = event_items.iter().filter(|c| c.is_open()).collect();
            let mut to: Vec<PartyRef> = Vec::new();
            for p in [&owner, &backup].into_iter().chain(open.iter().flat_map(|c| [&c.owner, &c.backup]))
                .chain(leads.iter().filter(|_| stale)) {
                if p.party_id != mover && !to.iter().any(|q| q.party_id == p.party_id) {
                    to.push(p.clone());
                }
            }
            for p in to {
                let short = |c: &Commitment| c.title.rsplit(": ").next().unwrap_or(&c.title).to_string();
                let owns: Vec<String> = open.iter().filter(|c| c.owner.party_id == p.party_id)
                    .map(|c| match target_of(c) { Some(d) => format!("{} (by {})", short(c), local_day(d)), None => short(c) }).collect();
                let backs: Vec<String> = open.iter().filter(|c| c.backup.party_id == p.party_id).map(|c| short(c)).collect();
                let mut body = format!("{} moved {} to {}.\n", acted_as(&first_name(&name_by_id(state, book, &mover)), m.via),
                    e.title, local_time(e.starts_at));
                if !owns.is_empty() {
                    body.push_str(&format!("\nYours, with the new dates: {}.\n", owns.join(", ")));
                }
                if !backs.is_empty() {
                    body.push_str(&format!("\nYou're the backup on: {}.\n", backs.join(", ")));
                }
                if stale && leads.iter().any(|l| l.party_id == p.party_id) {
                    body.push_str("\nThe chapter's list was told the old date. Nobody on it hears the new one until a lead \
                        sends it, from the event's page.\n");
                }
                body.push_str("\nThere's nothing to answer.");
                push(format!("moved:{}:{}:{}", e.event_id, m.index, p.party_id), &p, format!("{}: new date", e.title), body);
            }
        }
        if let Some(cl) = &e.closed {
            let mut lines = Vec::new();
            for c in items_of_event(state, &e.event_id) {
                let short = c.title.rsplit(": ").next().unwrap_or(&c.title).to_string();
                let story: Vec<String> = job_story(state, book, c).into_iter().map(|(_, _, l)| l).collect();
                lines.push(format!("- {short}: {}", story.join(" ")));
            }
            let closer = first_name(&name_by_id(state, book, &cl.by));
            let mut to = state.chapter.committees.get(&e.committee_id).map(|k| committee_people(state, k)).unwrap_or_default();
            for p in [owner.clone(), backup.clone()] {
                if !to.iter().any(|q| q.party_id == p.party_id) {
                    to.push(p);
                }
            }
            for p in to {
                push(format!("recap:{}:{}", e.event_id, p.party_id), &p, format!("{}: what happened", e.title), format!(
                    "{} on {} is finished; {closer} closed it.\n\nWhat happened:\n{}", e.title, local_day(e.starts_at),
                    lines.join("\n")));
            }
        }
    }
    // A sign-in link someone asked for, to the address the chapter already holds for them.
    for (id, party_id, subject, body) in signin_notices(base, now) {
        if let Some(p) = chapter_people(state).into_iter().find(|p| p.party_id == state.invites.canonical_id(&party_id)) {
            push(id, &p, subject, body);
        }
    }
    // A place in a chapter role, offered; and a lead's place the operator gave directly.
    for (id, p, subject, body) in role_offer_notices(state, book, chapter, now) {
        push(id, &p, subject, body);
    }
    for (party_id, index) in &file.seated {
        let id = state.invites.canonical_id(party_id);
        if let Some(p) = chapter_leads(state, now).into_iter().find(|p| p.party_id == id) {
            push(format!("seated:{party_id}:{index}"), &p, format!("{chapter}: you're now a chapter lead"), format!(
                "Hi {},\n\nYou've been set up as a lead of {chapter}. Chapter leads run the roster, plan events, and are the last \
                 step when something goes quiet.\n\nIf that isn't right, tell whoever set it up, or hand it back from your \
                 chapter page.", first_name(&name_of(state, book, &p))));
        }
    }
    // Someone offered to help with a need: the committee's leads hear once each.
    for (id, lead, subject, body) in offer_notices(state, book) {
        push(id, &lead, subject, body);
    }
    // A broadcast a lead sent: one message to each person who asked for that kind of news.
    for (id, p, subject, body) in broadcast_notices(s, state, book, base, key, rules, now) {
        push(id, &p, subject, body);
    }
    // Someone asked to join: one confirmation, to the address they typed. Nothing about them is
    // in the contact book yet, so these rows carry the address themselves.
    for row in join_notices(chapter, base, key, now).into_iter().chain(address_notices(chapter, base, key, now)) {
        let id = row["notice_id"].as_str().unwrap_or_default();
        if !file.sent.contains(id) && file.failures.get(id).copied().unwrap_or(0) < NOTICE_MAX_ATTEMPTS {
            out.push(row);
        }
    }
    out
}

#[derive(Deserialize)]
pub(crate) struct InviteBody {
    party_ids: Vec<String>,
}

/// `POST /admin/api/chapter/invite` — the operator invites people (at setup: the chapter leads),
/// so their welcome goes out. Everyone else is invited by a chapter lead from their own page.
pub(crate) async fn admin_invite(
    State(s): State<RestState>, ConnectInfo(peer): ConnectInfo<SocketAddr>, Json(body): Json<InviteBody>,
) -> Result<Json<serde_json::Value>, ApiError> {
    require_loopback(&peer)?;
    let _serial = COMMITMENT_LOCK.lock().await;
    invite(&s, &body.party_ids)?;
    Ok(Json(serde_json::json!({ "invited": body.party_ids.len() })))
}

/// `GET /admin/api/chapter/notices` — what the carrier should send besides nudges.
pub(crate) async fn admin_notices_due(
    State(s): State<RestState>, ConnectInfo(peer): ConnectInfo<SocketAddr>,
) -> Result<Json<serde_json::Value>, ApiError> {
    require_loopback(&peer)?;
    let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
    let book = load_book(&s)?;
    let file = load_notices(&s.paths.root)?;
    let base = link_base();
    let key = if base.is_some() {
        let _serial = COMMITMENT_LOCK.lock().await;
        Some(link_key_or_create(&s.paths.root).map_err(ApiError::internal)?)
    } else {
        None
    };
    let site = member_site_url();
    let rules = link_rules(&s).await;
    let rows = due_notices_to(&s, &state, &book, &file, base.as_deref(), key.as_ref(), site.as_deref(), &rules, Utc::now());
    Ok(Json(serde_json::json!({ "notices": rows })))
}

#[derive(Deserialize)]
pub(crate) struct NoticeSentBody {
    notice_id: String,
    ok: bool,
}

/// `POST /admin/api/chapter/notices/sent` — the carrier's report of one notice. Off the ledger: a
/// notice moves no job, and its id names the party only as the opaque id it already is.
pub(crate) async fn admin_notice_sent(
    State(s): State<RestState>, ConnectInfo(peer): ConnectInfo<SocketAddr>, Json(body): Json<NoticeSentBody>,
) -> Result<Json<serde_json::Value>, ApiError> {
    require_loopback(&peer)?;
    let _serial = COMMITMENT_LOCK.lock().await;
    let mut file = load_notices(&s.paths.root)?;
    if body.ok {
        file.sent.insert(body.notice_id.clone());
        file.failures.remove(&body.notice_id);
    } else {
        *file.failures.entry(body.notice_id.clone()).or_insert(0) += 1;
    }
    save_notices(&s.paths.root, &file)?;
    Ok(Json(serde_json::json!({ "recorded": true })))
}


// ---------------------------------------------------------------------------------------------
// The roster, run by the chapter itself: chapter leads add, move and invite people; a committee
// lead adds people to their own committee; anyone can leave. No operator in the loop.
// ---------------------------------------------------------------------------------------------

/// Whether a job may be skipped, as a recorded act, rather than done: it was opened for a step
/// of the chapter's checklist that is marked `skippable` (PRD_JOINED_SITE_ROLE_SCOPED_VISIBILITY
/// §6, §7 Q6). The step is read by the id the job names, in the checklist as it stands now, so a
/// lead who unmarks a step closes the door on its open jobs too. A job opened before steps had
/// ids, or for no step at all, is never skippable.
pub(crate) fn job_skippable(state: &HubState, c: &Commitment) -> bool {
    c.is_open() && c.step_id.as_ref().is_some_and(|id| checklist_steps(state).iter().any(|st| st.id == *id && st.skippable))
}

/// Whether someone holds the Chapter-lead role now (`roles.rs`).
pub(crate) fn is_chapter_lead(state: &HubState, party_id: &str) -> bool {
    chapter_leads(state, Utc::now()).iter().any(|p| p.party_id == party_id)
}

/// The roles a link lifetime can be set for (`link_lifetimes.by_role`, R10) that this person
/// holds now: one of [`hub_lib::link_lifetimes::LINK_ROLES`] each.
pub(crate) fn link_roles_of(state: &HubState, party_id: &str, now: DateTime<Utc>) -> Vec<&'static str> {
    let mut roles = Vec::new();
    if state.chapter.knows(party_id) {
        roles.push("member");
    }
    if state.chapter.led_by(party_id).next().is_some() {
        roles.push("committee_lead");
    }
    if state.chapter.roles.get(&hub_lib::chapter_roles::ChapterRole::Intake).is_some_and(|h| h.holds_at(party_id, now)) {
        roles.push("intake");
    }
    if chapter_leads(state, now).iter().any(|p| p.party_id == party_id) {
        roles.push("chapter_lead");
    }
    roles
}

/// Who the record says changed a committee: the person, or the Sovereign for the operator.
fn set_by(s: &RestState, me: &str, operator: bool) -> Result<Uuid, ApiError> {
    if operator {
        return Ok(s.sovereign_lct_id);
    }
    Uuid::parse_str(me).map_err(|_| ApiError::internal(anyhow::anyhow!("party id {me} is not a UUID")))
}

/// A committee with new people, keeping its name, purpose and inbox mark.
fn committee_with(k: &Committee, leads: Vec<PartyRef>, members: Vec<PartyRef>, set_by: Uuid) -> HubEvent {
    HubEvent::CommitteeSet {
        committee_id: k.committee_id.clone(),
        name: k.name.clone(),
        purpose: k.purpose.clone(),
        leads,
        members,
        inbox: k.inbox,
        retired: false,
        set_by,
    }
}

const LEADS_ARE_ASKED: &str =
    "chapter leads are asked, not set: use \"Who runs the chapter\" on your chapter page, and they can say yes or no";

fn without(list: &[PartyRef], state: &HubState, party_id: &str) -> Vec<PartyRef> {
    list.iter().map(|p| canonical(state, p)).filter(|p| p.party_id != party_id).collect()
}

/// Invite people: their welcome goes out on the carrier's next pass. The caller holds the lock.
fn invite(s: &RestState, ids: &[String]) -> Result<(), ApiError> {
    let mut file = load_notices(&s.paths.root)?;
    for id in ids {
        file.invited.insert(id.clone());
    }
    save_notices(&s.paths.root, &file)
}

/// Add someone to a committee: a new contact, or the one already in the book at that address.
/// Returns their party.
pub(crate) async fn add_person(
    s: &RestState, me: &str, name: &str, email: &str, committee_id: &str, as_lead: bool, operator: bool,
) -> Result<PartyRef, ApiError> {
    let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
    let k = state.chapter.committees.get(committee_id).filter(|k| !k.retired)
        .ok_or_else(|| ApiError::bad_request("pick a committee from the list"))?.clone();
    let chapter_lead = operator || is_chapter_lead(&state, me);
    if !chapter_lead && !is_lead_of(&state, &k, me) {
        return Err(ApiError { status: StatusCode::FORBIDDEN, message: format!("only a lead of {} can add people to it", k.name) });
    }
    if as_lead && !chapter_lead {
        return Err(ApiError { status: StatusCode::FORBIDDEN, message: "only a chapter lead can make someone a lead".into() });
    }
    if as_lead && k.inbox {
        return Err(ApiError::bad_request(format!("add them as a member first: {LEADS_ARE_ASKED}")));
    }
    let address = check_address(email)?;
    let name = name.trim();
    if name.is_empty() || name.chars().count() > MAX_CONTACT_NAME_LEN || name.chars().any(char::is_control) {
        return Err(ApiError::bad_request("give their name (up to 64 characters)"));
    }
    let mut book = load_book(s)?;
    // Known by any of their addresses (R9): one person, one entry.
    let existing = book.holder_of(&address);
    let party = match existing {
        Some(p) => p,
        None => {
            let id = Uuid::new_v4().to_string();
            book.contacts.insert(id.clone(), Contact { name: name.to_string(), address, added_at: Utc::now() });
            book.save(&book_path(s)).map_err(ApiError::internal)?;
            PartyRef { party_id: id, kind: PartyKind::Contact }
        }
    };
    let person = canonical(&state, &party);
    let mut leads = without(&k.leads, &state, &person.party_id);
    let mut members = without(&k.members, &state, &person.party_id);
    let was_lead = is_lead_of(&state, &k, &person.party_id);
    if as_lead || was_lead {
        leads.push(person.clone());
    } else {
        members.push(person.clone());
    }
    chapter_witness(s, committee_with(&k, leads, members, set_by(s, me, operator)?)).await?;
    invite(s, &[person.party_id.clone()])?;
    Ok(person)
}

/// A chapter lead sets someone's place on one committee: lead, member, or not on it.
///
/// Taking someone off their last committee, when they hold no role either, takes them out of the
/// chapter, which is the other way of leaving: every open job they were the backup on gets another
/// backup in the same act, and with nobody left to take one over the move is refused before
/// anything is written, as [`leave`] does. Someone who stays on another committee keeps their jobs.
/// `via` and `digest` say how the lead acted, for the record of a backup that changes.
pub(crate) async fn set_place(
    s: &RestState, me: &str, party_id: &str, committee_id: &str, place: &str, operator: bool,
    via: AckVia, digest: Option<String>,
) -> Result<(), ApiError> {
    let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
    if !operator && !is_chapter_lead(&state, me) {
        return Err(ApiError { status: StatusCode::FORBIDDEN, message: "only a chapter lead can move people".into() });
    }
    let person = known_party(&state, party_id, "person")?;
    let k = state.chapter.committees.get(committee_id).filter(|k| !k.retired)
        .ok_or_else(|| ApiError::bad_request("pick a committee from the list"))?.clone();
    if k.inbox && (place == "lead") != is_lead_of(&state, &k, &person.party_id) {
        return Err(ApiError::bad_request(LEADS_ARE_ASKED));
    }
    let person_id = person.party_id.clone();
    let mut leads = without(&k.leads, &state, &person_id);
    let mut members = without(&k.members, &state, &person_id);
    match place {
        "lead" => leads.push(person),
        "member" => members.push(person),
        "out" => {}
        _ => return Err(ApiError::bad_request("choose lead, member or off")),
    }
    if leads.is_empty() {
        return Err(ApiError::bad_request(format!("{} needs a lead: make someone else lead first", k.name)));
    }
    let set = committee_with(&k, leads, members, set_by(s, me, operator)?);
    // The chapter as this would leave it: are they still in it?
    let mut after = state;
    ch::check(&after.chapter, &set).map_err(ch_refused)?;
    ch::fold(&mut after.chapter, &set, Utc::now(), u64::MAX);
    let gone = !chapter_people(&after).iter().any(|p| p.party_id == person_id);
    if gone {
        let stranded = left_without_a_backup(&after, &person_id);
        if let Some(first) = stranded.first() {
            let what = match stranded.len() {
                1 => format!("\u{201c}{}\u{201d}", first.title),
                n => format!("\u{201c}{}\u{201d} and {} more", first.title, n - 1),
            };
            return Err(ApiError::bad_request(format!(
                "this is the last committee they're on, and with them off it nobody is left to back up {what}. \
                 Add someone else to the chapter first, or leave them on. Nothing was changed.")));
        }
    }
    chapter_witness(s, set).await?;
    if gone {
        let (by, via, digest) = if operator {
            (s.sovereign_lct_id.to_string(), AckVia::Operator, None)
        } else {
            (me.to_string(), via, digest)
        };
        replace_backup(s, &person_id, &by, via, digest, true).await?;
    }
    Ok(())
}

/// A chapter lead starts a committee, with its first lead.
pub(crate) async fn add_committee(
    s: &RestState, me: &str, name: &str, purpose: &str, lead: &str, operator: bool,
) -> Result<String, ApiError> {
    let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
    if !operator && !is_chapter_lead(&state, me) {
        return Err(ApiError { status: StatusCode::FORBIDDEN, message: "only a chapter lead can start a committee".into() });
    }
    let name = name.trim();
    if name.is_empty() || name.chars().count() > ch::MAX_COMMITTEE_NAME_LEN || name.chars().any(char::is_control) {
        return Err(ApiError::bad_request(format!(
            "give the committee a name (up to {} characters)", ch::MAX_COMMITTEE_NAME_LEN)));
    }
    let purpose = purpose.trim();
    if purpose.chars().count() > ch::MAX_PURPOSE_LEN || purpose.chars().any(char::is_control) {
        return Err(ApiError::bad_request(format!("keep the purpose to one line (up to {} characters)", ch::MAX_PURPOSE_LEN)));
    }
    let lead = known_party(&state, lead, "lead")?;
    let committee_id = ch::new_id();
    chapter_witness(s, HubEvent::CommitteeSet {
        committee_id: committee_id.clone(), name: name.to_string(), purpose: purpose.to_string(),
        leads: vec![lead], members: Vec::new(), inbox: false, retired: false, set_by: set_by(s, me, operator)?,
    }).await?;
    Ok(committee_id)
}

/// Someone leaves: off every committee, and their name and address erased. A committee they led
/// alone falls to the chapter leads until someone takes it. They hand back every role they hold,
/// and turn down any they were offered. Emails to the chapter they were answering go to whoever
/// answers next; other jobs in their name stay, and go to their backups when they go quiet. Every
/// open job they were the backup on gets another; if nobody is left to be one, they can't leave
/// until the job is finished or someone joins.
///
/// Every refusal is decided before anything is written: either the person comes off everything,
/// or nothing changes and the page says why. A chapter lead leaves by their own act, never their
/// assistant's (chapter roles PRD §3a).
pub(crate) async fn leave(s: &RestState, me: &str, via: AckVia, digest: Option<String>) -> Result<(), ApiError> {
    use hub_lib::chapter_roles::{ChapterRole, OfferAnswer};
    let now = Utc::now();
    let unchanged = |e: ApiError| ApiError { status: e.status, message: format!("{}. Nothing was changed.", e.message.trim_end_matches('.')) };
    let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
    if is_chapter_lead(&state, me) {
        let staying = match state.chapter.roles.get(&ChapterRole::ChapterLead) {
            Some(h) => h.standing().into_iter().any(|p| canonical(&state, p).party_id != me),
            None => chapter_leads(&state, now).iter().any(|p| p.party_id != me),
        };
        if !staying {
            return Err(ApiError::bad_request(
                "you're the last chapter lead: hand your place to someone else first, so the chapter's email still has an owner. Nothing was changed."));
        }
    }
    // The plan, run against a copy of the chapter: each step is checked as the ones before leave it.
    let mut state = prepare(s, now).await?;
    let by = set_by(s, me, false)?;
    let mut plan: Vec<HubEvent> = Vec::new();
    for h in state.chapter.roles.values().filter(|h| h.holders.holds(me)) {
        plan.push(hand_back_event(h, me, via, digest.clone()));
    }
    for o in state.chapter.role_offers.values().filter(|o| o.is_open() && o.to.is_party(me)) {
        plan.push(HubEvent::RoleOfferAnswered { offer_id: o.offer_id.clone(), answer: OfferAnswer::Declined,
            by: Some(me.to_string()), via: Some(via), link_digest: digest.clone() });
    }
    for e in &plan {
        ch::check(&state.chapter, e).map_err(|r| unchanged(ch_refused(r)))?;
        ch::fold(&mut state.chapter, e, now, u64::MAX);
    }
    let other_chapter_leads: Vec<PartyRef> = chapter_leads(&state, now).into_iter().filter(|p| p.party_id != me).collect();
    let mut committees: Vec<HubEvent> = Vec::new();
    for k in state.chapter.live_committees().filter(|k| committee_people(&state, k).iter().any(|p| p.party_id == me)) {
        let mut leads = without(&k.leads, &state, me);
        let mut members = without(&k.members, &state, me);
        if leads.is_empty() {
            // A committee they led alone falls to the chapter leads (as leads, not twice over).
            leads = other_chapter_leads.clone();
            members.retain(|m| !leads.iter().any(|l| l.party_id == m.party_id));
        }
        if leads.is_empty() {
            return Err(ApiError::bad_request(format!(
                "{} needs a lead: make someone else lead first. Nothing was changed.", k.name)));
        }
        committees.push(committee_with(k, leads, members, by));
    }
    dry_run(&state.chapter, &committees).map_err(unchanged)?;
    for e in &committees {
        ch::fold(&mut state.chapter, e, now, u64::MAX);
    }
    // Nobody who has gone stays a backup, so with nobody to take over they can't go yet.
    let stranded = left_without_a_backup(&state, me);
    if let Some(first) = stranded.first() {
        let (what, them) = match stranded.len() {
            1 => (format!("\u{201c}{}\u{201d}", first.title), "it"),
            n => (format!("\u{201c}{}\u{201d} and {} more", first.title, n - 1), "them"),
        };
        return Err(ApiError::bad_request(format!(
            "if you leave now, nobody is left to back up {what}. Finish {them} first, or have someone else added to the chapter. Nothing was changed.")));
    }
    for e in plan.into_iter().chain(committees) {
        chapter_witness(s, e).await?;
    }
    move_intake_jobs(s, me, me, via, digest.clone()).await?;
    replace_backup(s, me, me, via, digest, true).await?;
    let mut book = load_book(s)?;
    let contact_id = state.invites.contact_of(me).map(str::to_string).unwrap_or_else(|| me.to_string());
    let had_extras = book.extra.iter().any(|e| e.party.party_id == contact_id || e.party.party_id == me);
    book.erase_extras(&contact_id);
    book.erase_extras(me);
    if book.contacts.remove(&contact_id).is_some() || had_extras {
        book.save(&book_path(s)).map_err(ApiError::internal)?;
    }
    let mut file = load_notices(&s.paths.root)?;
    file.invited.remove(me);
    save_notices(&s.paths.root, &file)
}

/// The "Give it to someone else" control on a job page, for its owner or a lead.
pub(crate) fn give_form(state: &HubState, book: &ContactBook, c: &Commitment, token: &str) -> String {
    let people: Vec<PartyRef> = chapter_people(state).into_iter().filter(|p| p.party_id != c.owner.party_id).collect();
    if people.is_empty() || !c.is_open() {
        return String::new();
    }
    format!("<details><summary>Give it to someone else</summary><form method=\"post\" action=\"/g/{}\" class=\"stack\">\
        <label>Who<select name=\"to\">{}</select></label><button>Give it to them</button>\
        <p class=\"muted\">They get an email, and {} stays the backup.</p></form></details>",
        esc(token), options(state, book, &people, None), esc(&first_name(&name_of(state, book, &c.backup))))
}

/// `POST /g/:token` — the owner or a lead gives the job to anyone in the chapter.
///
/// surface: chapter_give   act: hand a job to a named person, from its link
/// S: low/reversible [construct: a handoff; the new owner can hand it on]
/// R: weak (possession of the job link) [construct: read_link]
/// W: pass [construct: owner or a lead only, re-derived under COMMITMENT_LOCK; the recipient must be in the chapter]
/// O: pass [construct: commitments::check before witness]   A: pass [construct: via=link + digest]
/// V: n/a (reversible)
/// verdict: PASS
pub(crate) async fn link_give(
    State(s): State<RestState>, Path(token): Path<String>,
    axum::extract::Form(form): axum::extract::Form<std::collections::HashMap<String, String>>,
) -> axum::response::Response {
    let claim = match verified_link(&s, &token).await {
        Ok(claim) => claim,
        Err(page) => return page,
    };
    let _serial = COMMITMENT_LOCK.lock().await;
    let r: Result<String, ApiError> = async {
        let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
        let me = state.invites.canonical_id(&claim.party_id);
        let c = projected_commitment(&state, &claim.commitment_id)?;
        if !matches!(role_of(&state, &c, &me), Some(LinkRole::Owner | LinkRole::Lead)) {
            return Err(ApiError { status: StatusCode::FORBIDDEN, message: "only its owner or a lead can give it away".into() });
        }
        let to = known_party(&state, &form_field(&form, "to"), "person")?;
        if to.party_id == c.owner.party_id {
            return Err(ApiError::bad_request("it's already theirs"));
        }
        let name = name_of(&state, &load_book(&s).unwrap_or_default(), &to);
        witness_move(&s, &c, MoveBody { by: me, move_kind: MoveKind::Handoff, to: Some(to), note_ref: None },
            AckVia::Link, Some(claim.digest.clone())).await?;
        Ok(name)
    }.await;
    let back = format!("<p><a href=\"/c/{}\">Back to the job</a></p>", esc(&token));
    match r {
        Ok(name) => link_page_response(StatusCode::OK, "Given", &format!("<h1>It's {}'s now. They'll get an email.</h1>{back}",
            esc(&first_name(&name)))),
        Err(e) => {
            let msg = if e.status.is_server_error() { "That didn't save just now. Please try again later.".to_string() } else { e.message };
            link_page_response(StatusCode::CONFLICT, "Not given", &format!("<h1>Not given</h1><p>{}</p>{back}", esc(&msg)))
        }
    }
}

async fn home_form<F, Fut>(s: RestState, token: String, f: F) -> axum::response::Response
where
    F: FnOnce(RestState, String) -> Fut,
    Fut: std::future::Future<Output = Result<String, ApiError>>,
{
    let claim = match verified_home(&s, &token).await {
        Ok(c) => c,
        Err(page) => return page,
    };
    let _serial = COMMITMENT_LOCK.lock().await;
    let me = { let ledger = s.ledger.lock().await; s.projected(&ledger).invites.canonical_id(&claim.party_id) };
    match f(s.clone(), me).await {
        Ok(msg) => form_page(StatusCode::OK, "Saved", &claim.token, &msg),
        Err(e) => api_error_page(&claim.token, e),
    }
}

/// `POST /h/:token/people/add` — add someone (a chapter lead: to any committee, as lead or member;
/// a committee lead: to their own committee). They're invited, so their welcome goes out.
pub(crate) async fn home_people_add(
    State(s): State<RestState>, Path(token): Path<String>,
    axum::extract::Form(form): axum::extract::Form<std::collections::HashMap<String, String>>,
) -> axum::response::Response {
    home_form(s, token, |s, me| async move {
        let p = add_person(&s, &me, &form_field(&form, "name"), &form_field(&form, "email"),
            &form_field(&form, "committee_id"), form.contains_key("lead"), false).await?;
        let _ = p;
        Ok(format!("Added {}. They'll get a welcome email with their own chapter page.", form_field(&form, "name").trim()))
    }).await
}

/// `POST /h/:token/people/set` — a chapter lead sets someone's place on a committee.
pub(crate) async fn home_people_set(
    State(s): State<RestState>, Path(token): Path<String>,
    axum::extract::Form(form): axum::extract::Form<std::collections::HashMap<String, String>>,
) -> axum::response::Response {
    let claim = match verified_home(&s, &token).await {
        Ok(c) => c,
        Err(page) => return page,
    };
    let _serial = COMMITMENT_LOCK.lock().await;
    let me = { let ledger = s.ledger.lock().await; s.projected(&ledger).invites.canonical_id(&claim.party_id) };
    match set_place(&s, &me, &form_field(&form, "party_id"), &form_field(&form, "committee_id"),
        &form_field(&form, "place"), false, AckVia::Link, Some(claim.digest.clone())).await {
        Ok(()) => form_page(StatusCode::OK, "Saved", &claim.token, "Saved."),
        Err(e) => api_error_page(&claim.token, e),
    }
}

/// `POST /h/:token/committees/add` — a chapter lead starts a committee.
pub(crate) async fn home_committee_add(
    State(s): State<RestState>, Path(token): Path<String>,
    axum::extract::Form(form): axum::extract::Form<std::collections::HashMap<String, String>>,
) -> axum::response::Response {
    home_form(s, token, |s, me| async move {
        add_committee(&s, &me, &form_field(&form, "name"), &form_field(&form, "purpose"), &form_field(&form, "lead"), false).await?;
        Ok(format!("{} is set up.", form_field(&form, "name").trim()))
    }).await
}

/// `POST /h/:token/invite` — a chapter lead sends the welcome to everyone not yet invited.
pub(crate) async fn home_invite_all(State(s): State<RestState>, Path(token): Path<String>) -> axum::response::Response {
    home_form(s, token, |s, me| async move {
        let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
        if !is_chapter_lead(&state, &me) {
            return Err(ApiError { status: StatusCode::FORBIDDEN, message: "only a chapter lead can invite everyone".into() });
        }
        let file = load_notices(&s.paths.root)?;
        let ids: Vec<String> = chapter_people(&state).into_iter().map(|p| p.party_id).filter(|id| !file.invited.contains(id)).collect();
        invite(&s, &ids)?;
        Ok(format!("Invited {}. Their welcome emails go out within a few minutes.", ids.len()))
    }).await
}

/// `GET /h/:token/leave` — the confirm page a welcome links to.
pub(crate) async fn leave_page(State(s): State<RestState>, Path(token): Path<String>) -> axum::response::Response {
    if let Err(page) = verified_home(&s, &token).await {
        return page;
    }
    link_page_response(StatusCode::OK, "Leave", &format!(
        "<h1>Take yourself off?</h1><p>You'll be removed from every committee and your name and email erased here. \
         You won't get more email from it.</p><form method=\"post\" action=\"/h/{}/leave\"><button>Yes, take me off</button></form>\
         <p><a href=\"/h/{}\">No, keep me on</a></p>", esc(&token), esc(&token)))
}

/// `POST /h/:token/leave` — leave the chapter's tool.
pub(crate) async fn leave_act(State(s): State<RestState>, Path(token): Path<String>) -> axum::response::Response {
    let claim = match verified_home(&s, &token).await {
        Ok(c) => c,
        Err(page) => return page,
    };
    let _serial = COMMITMENT_LOCK.lock().await;
    let me = { let ledger = s.ledger.lock().await; s.projected(&ledger).invites.canonical_id(&claim.party_id) };
    match leave(&s, &me, AckVia::Link, Some(claim.digest.clone())).await {
        Ok(()) => link_page_response(StatusCode::OK, "Done", "<h1>Done. You're off, and you won't hear from it again.</h1>"),
        Err(e) => api_error_page(&claim.token, e),
    }
}

/// The roster controls on a chapter page: what a chapter lead or a committee lead can change.
fn roster_html(state: &HubState, book: &ContactBook, token: &str, me: &str, invited: &BTreeSet<String>) -> String {
    let chapter_lead = is_chapter_lead(state, me);
    let mut committees: Vec<&Committee> = state.chapter.live_committees()
        .filter(|k| chapter_lead || is_lead_of(state, k, me)).collect();
    if committees.is_empty() {
        return String::new();
    }
    committees.sort_by_key(|k| (!k.inbox, k.name.to_lowercase()));
    let tok = esc(token);
    let committee_opts: String = committees.iter()
        .map(|k| format!("<option value=\"{}\">{}</option>", esc(&k.committee_id), esc(&k.name))).collect();
    let mut html = format!("<details><summary>Add someone</summary><form method=\"post\" action=\"/h/{tok}/people/add\" class=\"stack\">\
        <label>Name<input name=\"name\" required maxlength=\"64\"></label>\
        <label>Email<input type=\"email\" name=\"email\" required></label>\
        <label>Committee<select name=\"committee_id\">{committee_opts}</select></label>{}\
        <button>Add</button><p class=\"muted\">They get a welcome email with their own page. Nothing else to do.</p>\
        </form></details>",
        if chapter_lead { "<label class=\"check\"><input type=\"checkbox\" name=\"lead\"> as a lead of that committee</label>" } else { "" });
    if !chapter_lead {
        return html;
    }
    let people = chapter_people(state);
    let waiting = people.iter().filter(|p| !invited.contains(&p.party_id)).count();
    if waiting > 0 {
        html.push_str(&format!("<form method=\"post\" action=\"/h/{tok}/invite\"><button class=\"secondary\">Send the welcome to the \
            {waiting} people who haven't had it</button></form>"));
    }
    html.push_str("<details><summary>Move people between committees</summary>");
    for k in &committees {
        html.push_str(&format!("<h3>{}</h3>", esc(&k.name)));
        for p in committee_people(state, k) {
            let place = if is_lead_of(state, k, &p.party_id) { "lead" } else { "member" };
            let opt = |v: &str, label: &str| format!("<option value=\"{v}\"{}>{label}</option>", if v == place { " selected" } else { "" });
            html.push_str(&format!("<form method=\"post\" action=\"/h/{tok}/people/set\" class=\"row\">\
                <input type=\"hidden\" name=\"party_id\" value=\"{}\"><input type=\"hidden\" name=\"committee_id\" value=\"{}\">\
                <span>{}</span><select name=\"place\">{}{}{}</select><button class=\"secondary\">Save</button></form>",
                esc(&p.party_id), esc(&k.committee_id), esc(&name_of(state, book, &p)),
                // Chapter leads are asked, in "Who runs the chapter": here their place is only shown.
                if !k.inbox || place == "lead" { opt("lead", "lead") } else { String::new() },
                if !k.inbox || place == "member" { opt("member", "member") } else { String::new() },
                if !k.inbox || place == "member" { opt("out", "off this committee") } else { String::new() }));
        }
        let others: Vec<PartyRef> = people.iter().filter(|p| !committee_people(state, k).iter().any(|q| q.party_id == p.party_id))
            .cloned().collect();
        if !others.is_empty() {
            html.push_str(&format!("<form method=\"post\" action=\"/h/{tok}/people/set\" class=\"row\">\
                <input type=\"hidden\" name=\"committee_id\" value=\"{}\"><input type=\"hidden\" name=\"place\" value=\"member\">\
                <select name=\"party_id\">{}</select><button class=\"secondary\">Add to {}</button></form>",
                esc(&k.committee_id), options(state, book, &others, None), esc(&k.name)));
        }
    }
    html.push_str("</details>");
    html.push_str(&roster_addresses_html(state, book, &tok, &people));
    html.push_str(&format!("<details><summary>Start a committee</summary><form method=\"post\" action=\"/h/{tok}/committees/add\" class=\"stack\">\
        <label>Name<input name=\"name\" required maxlength=\"48\"></label>\
        <label>What it does<input name=\"purpose\" maxlength=\"200\"></label>\
        <label>Lead<select name=\"lead\">{}</select></label><button>Start it</button></form></details>",
        options(state, book, &people, Some(me))));
    html
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rest::channel_e2e_tests::fresh_rest_state;

    async fn contact(s: &RestState, name: &str) -> PartyRef {
        let v = add_contact(s, ContactBody { name: name.into(), address: format!("{}@example.org", name.to_lowercase().replace(' ', ".")) })
            .await.expect("contact");
        PartyRef { party_id: v["party"]["party_id"].as_str().unwrap().into(), kind: PartyKind::Contact }
    }

    async fn committee(s: &RestState, name: &str, leads: Vec<PartyRef>, members: Vec<PartyRef>, inbox: bool) -> String {
        let _serial = COMMITMENT_LOCK.lock().await;
        let id = ch::new_id();
        chapter_witness(s, HubEvent::CommitteeSet { committee_id: id.clone(), name: name.into(), purpose: String::new(),
            leads, members, inbox, retired: false, set_by: s.sovereign_lct_id }).await.expect("committee");
        id
    }

    fn state_of(s: &RestState) -> HubState {
        let ledger = s.ledger.try_lock().expect("ledger");
        s.projected(&ledger)
    }

    /// The intake carrier quarantines a message on a 4xx and retries on a 5xx. A malformed message
    /// is a 4xx; a chapter that cannot take mail yet is a 503, so no mail is set aside for it.
    #[tokio::test]
    async fn intake_says_which_refusals_are_the_message_and_which_are_the_hub() {
        let (_dir, s) = fresh_rest_state(None).await;
        let body = |id: &str, from: &str| IntakeBody { message_id: id.into(), from_name: String::new(),
            from_address: from.into(), subject: "Hi".into(), text: String::new(), received_at: None, facts: None };
        let status = |r: Result<serde_json::Value, ApiError>| r.unwrap_err().status;
        assert_eq!(status(intake(&s, body(&"x".repeat(301), "v@example.org")).await), StatusCode::BAD_REQUEST);
        assert_eq!(status(intake(&s, body("<a@example.org>", "not an address")).await), StatusCode::BAD_REQUEST);
        // No inbox committee yet. (A one-person inbox committee is refused at `committee_set`, so
        // the "needs two people" arm is defensive and answers 503 the same way.)
        assert_eq!(status(intake(&s, body("<a@example.org>", "v@example.org")).await), StatusCode::SERVICE_UNAVAILABLE);
    }

    /// The message is stored before its job is opened. If the job was never recorded, the
    /// carrier's retry used to be answered "duplicate" and the email never became a job. Now a
    /// message is a duplicate only once its request is on the record, and the retry finishes it.
    #[tokio::test]
    async fn a_stored_message_with_no_job_is_finished_on_the_retry_not_called_a_duplicate() {
        let (_dir, s) = fresh_rest_state(None).await;
        let (nat, yem) = (contact(&s, "Natalie Lead").await, contact(&s, "Yemaya Co").await);
        committee(&s, "Chapter leads", vec![nat.clone(), yem.clone()], vec![], true).await;
        let body = || IntakeBody { message_id: "<half@example.org>".into(), from_name: "Venue Person".into(),
            from_address: "venue@example.org".into(), subject: "Hosting?".into(), text: "We'd love to.".into(), received_at: None, facts: None };
        // The state a failed job write leaves: the message in the intake file, nothing on the record.
        let rid = ch::new_id();
        {
            let _serial = COMMITMENT_LOCK.lock().await;
            let mut file = load_intake(&s.paths.root).unwrap();
            file.requests.insert(rid.clone(), IntakeMessage { message_id: "<half@example.org>".into(),
                from_name: "Venue Person".into(), from_address: "venue@example.org".into(), subject: "Hosting?".into(),
                excerpt: "We'd love to.".into(), received_at: Utc::now(), taken_at: None, failed_check: false, from_party: None });
            save_intake(&s.paths.root, &file).unwrap();
        }
        assert!(state_of(&s).chapter.requests.is_empty() && state_of(&s).commitments.is_empty());

        // The retry opens the job under the stored request, once.
        let v = intake(&s, body()).await.expect("the retry is taken up");
        assert_eq!(v["received"], true);
        assert!(v.get("duplicate").is_none(), "{v}");
        assert_eq!(v["request_id"], rid.as_str());
        let state = state_of(&s);
        assert_eq!(state.chapter.requests.len(), 1);
        assert_eq!(state.chapter.requests[&rid].commitment_id, v["commitment_id"].as_str().unwrap());
        assert_eq!(state.commitments.len(), 1);
        assert_eq!(load_intake(&s.paths.root).unwrap().requests.len(), 1, "the message is stored once");

        // And from then on it is a duplicate: nothing more is written.
        let before = s.ledger.lock().await.len();
        let again = intake(&s, body()).await.expect("duplicate");
        assert_eq!((again["duplicate"].as_bool(), again["request_id"].as_str()), (Some(true), Some(rid.as_str())));
        assert_eq!(s.ledger.lock().await.len(), before);
        assert_eq!(state_of(&s).commitments.len(), 1);
    }

    async fn get_or_post(s: &RestState, method: &str, path: &str) -> (StatusCode, String) {
        use tower::ServiceExt;
        let req = axum::http::Request::builder().method(method).uri(path).body(axum::body::Body::empty()).unwrap();
        let resp = crate::rest::router(s.clone()).oneshot(req).await.unwrap();
        let status = resp.status();
        let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX).await.unwrap();
        (status, String::from_utf8_lossy(&bytes).into_owned())
    }

    /// NOVA's #1091 item 3: a planning form drawn from an older checklist is refused before
    /// anything is written. A removed id, a repurposed id and a form with no revision are each
    /// refused with no event, no job and no ledger entry (so nothing is mailed); a fresh form plans.
    #[tokio::test]
    async fn a_planning_form_from_an_older_checklist_is_refused_before_any_write() {
        use tower::ServiceExt;
        let (_dir, s) = fresh_rest_state(None).await;
        let (nat, yem) = (contact(&s, "Natalie Lead").await, contact(&s, "Yemaya Co").await);
        let leads = committee(&s, "Chapter leads", vec![nat.clone(), yem.clone()], vec![], true).await;
        let key = { let _serial = COMMITMENT_LOCK.lock().await; link_key_or_create(&s.paths.root).unwrap() };
        let home = mint_home(&key, &nat.party_id, Utc::now());
        let rev_on_page = |page: &str| {
            let at = page.find("name=\"checklist_rev\" value=\"").expect("the plan form carries the checklist's revision")
                + "name=\"checklist_rev\" value=\"".len();
            page[at..at + 16].to_string()
        };
        let date = (Utc::now() + chrono::Duration::days(60)).with_timezone(&chapter_offset()).format("%Y-%m-%d").to_string();
        let post = |rev: Option<String>, ticked: Vec<&'static str>| {
            let mut f = vec![("title", "Spring social".to_string()), ("date", date.clone()), ("time", "18:00".to_string()),
                ("committee_id", leads.clone()), ("owner", nat.party_id.clone()), ("backup", yem.party_id.clone())];
            if let Some(r) = rev { f.push(("checklist_rev", r)); }
            let mut body: Vec<String> = f.iter().map(|(k, v)| format!("{k}={}", v.replace(' ', "+"))).collect();
            body.extend(ticked.iter().map(|id| format!("item_{id}=on")));
            let req = axum::http::Request::builder().method("POST").uri(format!("/h/{home}/plan"))
                .header(axum::http::header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                .body(axum::body::Body::from(body.join("&"))).unwrap();
            let s = s.clone();
            async move {
                let resp = crate::rest::router(s).oneshot(req).await.unwrap();
                let status = resp.status();
                let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX).await.unwrap();
                (status, String::from_utf8_lossy(&bytes).into_owned())
            }
        };
        let set = |steps: Vec<(&'static str, &'static str, i64)>| {
            let s = s.clone();
            let by = nat.party_id.clone();
            async move {
                let _serial = COMMITMENT_LOCK.lock().await;
                let body = ChecklistBody { steps: steps.into_iter().map(|(id, label, d)| StepBody {
                    id: id.into(), label: label.into(), days_before: d, team: None, optional: false, audience: None, skippable: false }).collect() };
                assert!(matches!(set_checklist(&s, body, &by, AckVia::Link, None).await, Ok(ActOutcome::Recorded { .. })));
            }
        };
        // What a refusal must leave: nothing recorded, so no event, no job and nothing to mail.
        let untouched = |before: usize| {
            let state = state_of(&s);
            assert_eq!(s.ledger.try_lock().unwrap().len(), before, "a stale form records nothing");
            assert!(state.chapter.events.is_empty(), "no event");
            assert!(state.commitments.is_empty(), "no jobs");
        };

        // The page Natalie opened shows the built-in checklist.
        let (st, page) = get_or_post(&s, "GET", &format!("/h/{home}")).await;
        assert_eq!(st, StatusCode::OK, "{page}");
        let old = rev_on_page(&page);
        assert_eq!(old, checklist_rev(&default_steps()));

        // Removed: the venue step is gone by the time she submits.
        set(vec![("prospectus", "Prospectus written", 35), ("speakers", "Speakers confirmed", 10)]).await;
        let before = s.ledger.try_lock().unwrap().len();
        let (st, page) = post(Some(old.clone()), vec!["prospectus", "venue", "speakers"]).await;
        assert_eq!(st, StatusCode::CONFLICT, "{page}");
        assert!(page.contains("reload your chapter page"), "{page}");
        untouched(before);

        // Repurposed: the same ids, now naming other work on other dates.
        let (_, page) = get_or_post(&s, "GET", &format!("/h/{home}")).await;
        let shown = rev_on_page(&page);
        set(vec![("prospectus", "Catering ordered", 3), ("speakers", "Room booked", 40)]).await;
        let before = s.ledger.try_lock().unwrap().len();
        let (st, page) = post(Some(shown), vec!["prospectus", "speakers"]).await;
        assert_eq!(st, StatusCode::CONFLICT, "{page}");
        untouched(before);

        // A page too old to carry a revision at all.
        let (st, _) = post(None, vec!["prospectus"]).await;
        assert_eq!(st, StatusCode::CONFLICT);
        untouched(before);

        // A form drawn from the checklist as it stands plans exactly the steps it ticked.
        let (_, page) = get_or_post(&s, "GET", &format!("/h/{home}")).await;
        let (st, page) = post(Some(rev_on_page(&page)), vec!["speakers"]).await;
        assert_eq!(st, StatusCode::OK, "{page}");
        let state = state_of(&s);
        assert_eq!(state.chapter.events.len(), 1);
        let titles: Vec<String> = state.commitments.values().map(|c| c.title.clone()).collect();
        assert_eq!(titles, vec!["Spring social: Room booked".to_string()]);

        // An id the checklist doesn't have is refused even with a current revision, not dropped.
        let (_, page) = get_or_post(&s, "GET", &format!("/h/{home}")).await;
        let before = s.ledger.try_lock().unwrap().len();
        let (st, page) = post(Some(rev_on_page(&page)), vec!["speakers", "venue"]).await;
        assert_eq!(st, StatusCode::BAD_REQUEST, "{page}");
        assert_eq!(s.ledger.try_lock().unwrap().len(), before);
    }

    /// Audit SEC-02: a job link mailed before its person signed out everywhere opens nothing
    /// after, and above all doesn't hand out a fresh chapter page link.
    #[tokio::test]
    async fn signing_out_everywhere_ends_job_links_and_the_chapter_link_they_carry() {
        let (_dir, s) = fresh_rest_state(None).await;
        let (nat, yem) = (contact(&s, "Natalie Lead").await, contact(&s, "Yemaya Co").await);
        committee(&s, "Chapter leads", vec![nat.clone(), yem.clone()], vec![], true).await;
        let v = intake(&s, IntakeBody { message_id: "<signout@example.org>".into(), from_name: "Venue Person".into(),
            from_address: "venue@example.org".into(), subject: "Hosting?".into(), text: "We'd love to.".into(), received_at: None, facts: None })
            .await.expect("intake");
        let job = v["commitment_id"].as_str().unwrap().to_string();
        let key = { let _serial = COMMITMENT_LOCK.lock().await; link_key_or_create(&s.paths.root).unwrap() };
        let later = Utc::now() + chrono::Duration::days(LINK_TTL_DAYS);
        let state = state_of(&s);
        let (nat_old, yem_old) = (mint_link_at(&key, &job, &nat.party_id, party_epoch(&state, &nat.party_id), later),
            mint_link_at(&key, &job, &yem.party_id, party_epoch(&state, &yem.party_id), later));
        let (status, page) = get_or_post(&s, "GET", &format!("/c/{nat_old}")).await;
        assert_eq!(status, StatusCode::OK, "{page}");
        assert!(page.contains("href=\"/h/"), "before signing out, the job page links to the chapter page: {page}");

        // Natalie signs out everywhere from her chapter page.
        let home = mint_home(&key, &nat.party_id, Utc::now());
        assert_eq!(home_signout(State(s.clone()), Path(home)).await.status(), StatusCode::OK);
        let state = state_of(&s);
        assert_eq!(party_epoch(&state, &nat.party_id), 1);

        // Her old job link reads as expired, carries no chapter link, and answers nothing.
        let (status, page) = get_or_post(&s, "GET", &format!("/c/{nat_old}")).await;
        assert_eq!(status, StatusCode::GONE, "{page}");
        assert!(!page.contains("/h/"), "a job link from before signing out minted a chapter link: {page}");
        let before = s.ledger.lock().await.len();
        for act in ["acknowledge", "update", "handoff"] {
            assert_eq!(get_or_post(&s, "POST", &format!("/c/{nat_old}/{act}")).await.0, StatusCode::GONE, "{act}");
        }
        assert_eq!(get_or_post(&s, "POST", &format!("/c/{nat_old}/pass/{}", ch::new_id())).await.0, StatusCode::GONE);
        assert_eq!(s.ledger.lock().await.len(), before, "an old job link wrote something");

        // Yemaya didn't sign out: her link is as it was.
        assert_eq!(get_or_post(&s, "GET", &format!("/c/{yem_old}")).await.0, StatusCode::OK);

        // A job link minted after works, and the chapter link on its page is a good one.
        let fresh = mint_link_at(&key, &job, &nat.party_id, party_epoch(&state, &nat.party_id), later);
        assert_ne!(fresh, nat_old);
        let (status, page) = get_or_post(&s, "GET", &format!("/c/{fresh}")).await;
        assert_eq!(status, StatusCode::OK, "{page}");
        let home = page.split("href=\"/h/").nth(1).and_then(|r| r.split('"').next()).expect("a chapter link");
        assert!(read_home_in(&state, &key, home, Utc::now()).is_ok(), "the job page's chapter link is in the current epoch");
        // The epoch is under the MAC: a link can't claim a later one.
        let (status, _) = get_or_post(&s, "GET", &format!("/c/{}", fresh.replacen(".1.", ".2.", 1))).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        // An epoch-0 link spelled the new way is not a link.
        assert_eq!(read_link(&key, &mint_token(LINK_EPOCH_LABEL_FOR_TESTS, &key, &[&job, &nat.party_id, "0"], later), Utc::now()),
            Err(LinkError::Invalid));

        // The nudges and the chapter page mint in the current epoch.
        let rules = LinkLifetimesPolicy::default();
        let minter = LinkMinter { base: "https://hub.example.org", key: &key, site: None, rules: &rules };
        let rows = due_nudges(&state, &load_book(&s).unwrap(), Utc::now(), Some(&minter));
        let nat_links: Vec<LinkClaim> = rows.iter().filter_map(|r| r["link"].as_str())
            .filter_map(|l| read_link(&key, l.rsplit('/').next().unwrap(), Utc::now()).ok())
            .filter(|c| c.party_id == nat.party_id).collect();
        assert!(!nat_links.is_empty(), "{rows:?}");
        assert!(nat_links.iter().all(|c| c.epoch == 1));
        let home = mint_home_at(&key, &nat.party_id, 1, Utc::now());
        let (status, page) = get_or_post(&s, "GET", &format!("/h/{home}")).await;
        assert_eq!(status, StatusCode::OK, "{page}");
        for job_link in page.split("href=\"/c/").skip(1).filter_map(|r| r.split('"').next()) {
            assert_eq!(read_link(&key, job_link, Utc::now()).unwrap().epoch, 1);
            assert_eq!(get_or_post(&s, "GET", &format!("/c/{job_link}")).await.0, StatusCode::OK);
        }
    }

    #[tokio::test]
    async fn an_email_becomes_a_job_for_the_inbox_committee_and_twice_is_once() {
        let (_dir, s) = fresh_rest_state(None).await;
        let (nat, yem, pat, quinn) = (contact(&s, "Natalie Lead").await, contact(&s, "Yemaya Co").await,
            contact(&s, "Pat Partner").await, contact(&s, "Quinn Q").await);
        committee(&s, "Chapter leads", vec![nat.clone(), yem.clone()], vec![], true).await;
        let partners = committee(&s, "Partnerships", vec![pat.clone()], vec![quinn.clone()], false).await;
        let body = || IntakeBody { message_id: "<abc@example.org>".into(), from_name: "Venue Person".into(),
            from_address: "venue@example.org".into(), subject: "Hosting your January event?".into(),
            text: "We'd love to host.".into(), received_at: None, facts: None };
        let first = intake(&s, body()).await.expect("intake");
        let again = intake(&s, body()).await.expect("intake again");
        assert_eq!(again["duplicate"], true);
        let state = state_of(&s);
        let c = &state.commitments[first["commitment_id"].as_str().unwrap()];
        assert_eq!((c.owner.party_id.as_str(), c.backup.party_id.as_str()), (nat.party_id.as_str(), yem.party_id.as_str()));
        assert_eq!(c.title, "Email: Hosting your January event?");
        let book = load_book(&s).unwrap();
        let rows = due_nudges(&state, &book, Utc::now(), None);
        assert!(rows.iter().any(|r| r["subject"] == "New email to the chapter: Hosting your January event?"), "{rows:?}");
        assert!(rows.iter().any(|r| r["subject"] == "You're backup on: Hosting your January event?"));
        // The sender is not on the ledger.
        let ledger_text = serde_json::to_string(&state.commitments).unwrap();
        assert!(!ledger_text.contains("venue@example.org"));

        // Natalie passes it to Partnerships: her job is withdrawn, Pat owns a new one, Quinn backs it up.
        let rid = first["request_id"].as_str().unwrap();
        let _serial = COMMITMENT_LOCK.lock().await;
        let passed = pass_request(&s, &c.commitment_id, &nat.party_id, &partners, AckVia::Link, None).await.expect("pass");
        drop(_serial);
        let state = state_of(&s);
        let old = &state.commitments[&c.commitment_id];
        assert_eq!(old.resolved.as_ref().map(|r| r.outcome), Some(Outcome::Withdrawn));
        let new = &state.commitments[passed["commitment_id"].as_str().unwrap()];
        assert_eq!((new.owner.party_id.as_str(), new.backup.party_id.as_str()), (pat.party_id.as_str(), quinn.party_id.as_str()));
        assert_eq!(state.chapter.requests[rid].commitment_id, new.commitment_id);
        // Escalation from Pat's job ends at Partnerships' lead, a contact.
        assert_eq!(lead_parties(&state, new).iter().map(|p| p.party_id.clone()).collect::<Vec<_>>(), vec![pat.party_id.clone()]);
    }

    /// An event four months off: each checklist step keeps its own date, though no silence window
    /// is longer than a month. The date used to be read back from the window, so every step of a
    /// far-off event showed as due a month from the day it was planned.
    #[tokio::test]
    async fn a_checklist_step_keeps_its_date_when_the_event_is_far_off() {
        let (_dir, s) = fresh_rest_state(None).await;
        let (ev, al, sam) = (contact(&s, "Eve Events").await, contact(&s, "Alex Owner").await, contact(&s, "Sam Backup").await);
        let events = committee(&s, "Technical Events", vec![ev.clone()], vec![al.clone(), sam.clone()], false).await;
        let far = (Utc::now() + chrono::Duration::days(120)).with_timezone(&chapter_offset()).format("%Y-%m-%d").to_string();
        let planned_far = {
            let _serial = COMMITMENT_LOCK.lock().await;
            plan_event(&s, PlanBody { title: "Spring summit".into(), date: far, time: "18:00".into(),
                committee_id: events.clone(), owner: al.party_id.clone(), backup: sam.party_id.clone(), items: None },
                &ev.party_id, AckVia::Link, None, false).await.expect("plan")
        };
        let state_far = state_of(&s);
        let far_items = items_of_event(&state_far, planned_far["event_id"].as_str().unwrap());
        let far_venue = far_items.iter().find(|c| c.title.ends_with("Venue and sponsors confirmed")).unwrap();
        assert_eq!(far_venue.ladder[0], commitments::MAX_WINDOW_HOURS, "the silence window is still capped");
        let days = (target_of(far_venue).expect("dated") - Utc::now()).num_days();
        assert!((97..=100).contains(&days), "the venue step aims 21 days before the event, not a month from now: {days}");
    }

    /// The checklist the AI Collective chapter's leads start from (34 steps, 17 optional).
    const STARTER: &str = include_str!("../../../../examples/chapter/checklist-starter.json");

    /// A chapter with a chapter lead (Cleo, a lead of the committee that answers its email) and
    /// an events committee she leads, with Al and Sam on it. Returns (cleo, al, sam, events).
    async fn chapter_with_a_lead(s: &RestState) -> (PartyRef, PartyRef, PartyRef, String) {
        let (cleo, al, sam) = (contact(s, "Cleo Chapter").await, contact(s, "Al Owner").await, contact(s, "Sam Backup").await);
        committee(s, "Chapter", vec![cleo.clone()], vec![al.clone()], true).await;
        let events = committee(s, "Technical Events", vec![cleo.clone()], vec![al.clone(), sam.clone()], false).await;
        (cleo, al, sam, events)
    }

    fn in_days(n: i64) -> String {
        (Utc::now() + chrono::Duration::days(n)).with_timezone(&chapter_offset()).format("%Y-%m-%d").to_string()
    }

    async fn plan_with(s: &RestState, by: &PartyRef, events: &str, al: &PartyRef, sam: &PartyRef, title: &str,
        days: i64, items: Option<Vec<&str>>) -> Result<serde_json::Value, ApiError> {
        let _serial = COMMITMENT_LOCK.lock().await;
        plan_event(s, PlanBody { title: title.into(), date: in_days(days), time: "18:00".into(), committee_id: events.into(),
            owner: al.party_id.clone(), backup: sam.party_id.clone(), items: items.map(|v| v.into_iter().map(String::from).collect()) },
            &by.party_id, AckVia::Link, None, false).await
    }

    async fn set_steps(s: &RestState, by: &PartyRef, body: ChecklistBody) -> Result<ActOutcome, ApiError> {
        let _serial = COMMITMENT_LOCK.lock().await;
        set_checklist(s, body, &by.party_id, AckVia::Link, None).await
    }

    /// dp, 2026-12-22: the checklist is the chapter's own rule, not the hub's. A chapter lead sets
    /// it; events planned after use it, its optional steps only when asked for.
    #[tokio::test]
    async fn the_chapter_sets_its_own_checklist_and_its_events_use_it() {
        let (_dir, s) = fresh_rest_state(None).await;
        let (cleo, al, sam, events) = chapter_with_a_lead(&s).await;
        assert_eq!(checklist_steps(&state_of(&s)), default_steps(), "until it's set, the built-in one");
        assert!(state_of(&s).chapter.checklist.is_none());

        // Only a chapter lead sets it.
        let starter: ChecklistBody = serde_json::from_str(STARTER).expect("the starter checklist reads");
        assert_eq!(starter.steps.len(), 34);
        assert_eq!(starter.steps.iter().filter(|st| st.optional).count(), 17);
        assert_eq!(set_steps(&s, &al, starter.clone()).await.unwrap_err().status, StatusCode::FORBIDDEN);
        assert!(state_of(&s).chapter.checklist.is_none());
        let out = set_steps(&s, &cleo, starter).await.expect("a chapter lead sets it");
        assert!(matches!(out, ActOutcome::Recorded { .. }), "{out:?}");
        let state = state_of(&s);
        let set = state.chapter.checklist.as_ref().expect("the chapter's own");
        assert_eq!((set.steps.len(), set.by.as_str(), set.via), (34, cleo.party_id.as_str(), AckVia::Link));
        assert_eq!(checklist_steps(&state).len(), 34);
        let recap = checklist_steps(&state).into_iter().find(|st| st.id == "recap").unwrap();
        assert_eq!((recap.days_before, recap.team, recap.optional), (-7, None, false));

        // Left to itself, an event gets every step that isn't optional.
        let all = plan_with(&s, &cleo, &events, &al, &sam, "January meetup", 90, None).await.expect("plan");
        let st = state_of(&s);
        let items = items_of_event(&st, all["event_id"].as_str().unwrap());
        assert_eq!(items.len(), 17);
        assert!(items.iter().any(|c| c.title == "January meetup: Name two event leads"));
        assert!(!items.iter().any(|c| c.title.ends_with("Order swag")), "optional steps wait to be asked for");
        // A step after the event is due after it: seven days after, for the recap.
        let recap_item = items.iter().find(|c| c.title.ends_with(": Post a recap and photos")).unwrap();
        let starts = state_of(&s).chapter.events[all["event_id"].as_str().unwrap()].starts_at;
        assert_eq!((target_of(recap_item).unwrap() - starts).num_days(), 7);

        // Asked for by id, exactly those, optional ones included.
        let three = plan_with(&s, &cleo, &events, &al, &sam, "February social", 90, Some(vec!["leads", "post", "av-check"]))
            .await.expect("plan");
        let st = state_of(&s);
        let items = items_of_event(&st, three["event_id"].as_str().unwrap());
        let mut titles: Vec<&str> = items.iter().map(|c| c.title.as_str()).collect();
        titles.sort();
        assert_eq!(titles, ["February social: Confirm projector and microphone", "February social: Final approval and post",
            "February social: Name two event leads"]);

        // An id the checklist doesn't have is refused by name, and nothing is recorded.
        let before = state_of(&s).chapter.events.len();
        let e = plan_with(&s, &cleo, &events, &al, &sam, "March", 90, Some(vec!["leads", "prospectus"])).await.unwrap_err();
        assert_eq!(e.status, StatusCode::BAD_REQUEST);
        assert!(e.message.contains("\"prospectus\""), "{}", e.message);
        assert_eq!(state_of(&s).chapter.events.len(), before);

        // Setting it again replaces it; events already planned keep the items they have.
        let one = ChecklistBody { steps: vec![StepBody { id: "only".into(), label: "  The one thing  ".into(), days_before: 3,
            team: Some("  ".into()), optional: false, audience: None, skippable: false }] };
        set_steps(&s, &cleo, one).await.expect("set again");
        let steps = checklist_steps(&state_of(&s));
        assert_eq!(steps, vec![ch::ChecklistStep { id: "only".into(), label: "The one thing".into(), days_before: 3,
            team: None, optional: false, audience: None, skippable: false }], "labels trimmed, an empty team is no team");
        assert_eq!(items_of_event(&state_of(&s), all["event_id"].as_str().unwrap()).len(), 17);

        // A checklist the chapter can't use is refused, and the one it has stays.
        let all_optional = ChecklistBody { steps: vec![StepBody { id: "x".into(), label: "X".into(), days_before: 1,
            team: None, optional: true, audience: None, skippable: false }] };
        assert_eq!(set_steps(&s, &cleo, all_optional).await.unwrap_err().status, StatusCode::BAD_REQUEST);
        assert_eq!(checklist_steps(&state_of(&s)), steps);
    }

    /// An item's title is "<event>: <step>" and never longer than a commitment's title may be:
    /// the event's name is cut, never the step's label.
    #[tokio::test]
    async fn a_long_event_name_and_a_long_label_still_make_an_item() {
        let (_dir, s) = fresh_rest_state(None).await;
        let (cleo, al, sam, events) = chapter_with_a_lead(&s).await;
        let label = "Confirm the venue's access and its door";
        assert_eq!(label.chars().count(), 39);
        set_steps(&s, &cleo, ChecklistBody { steps: vec![StepBody { id: "doors".into(), label: label.into(), days_before: 7,
            team: None, optional: false, audience: None, skippable: false }] }).await.expect("set");
        let title = "Portland AI Collective winter showcase and community demo ni";
        assert_eq!(title.chars().count(), 60);
        let planned = plan_with(&s, &cleo, &events, &al, &sam, title, 30, None).await.expect("the item fits");
        let st = state_of(&s);
        let items = items_of_event(&st, planned["event_id"].as_str().unwrap());
        assert_eq!(items.len(), 1);
        let t = &items[0].title;
        assert!(t.chars().count() <= commitments::MAX_TITLE_LEN, "{t}");
        assert!(t.ends_with(&format!(": {label}")) && t.starts_with("Portland AI Collective"), "{t}");
        // Character counts, not bytes.
        let wide = item_title(&"é".repeat(70), &"ü".repeat(40));
        assert_eq!(wide.chars().count(), commitments::MAX_TITLE_LEN);
        assert_eq!(item_title("Demo night", "Speakers confirmed"), "Demo night: Speakers confirmed");
    }

    /// A move finds each step's distance from the event in the chapter's checklist, and in the
    /// built-in one for an event planned before the chapter set its own.
    #[tokio::test]
    async fn a_move_reads_the_chapter_s_steps_and_the_built_in_ones() {
        let (_dir, s) = fresh_rest_state(None).await;
        let (cleo, al, sam, events) = chapter_with_a_lead(&s).await;
        let old = plan_with(&s, &cleo, &events, &al, &sam, "Old style", 60, None).await.expect("plan");
        let starter: ChecklistBody = serde_json::from_str(STARTER).unwrap();
        set_steps(&s, &cleo, starter).await.expect("set");
        let new = plan_with(&s, &cleo, &events, &al, &sam, "New style", 60, Some(vec!["leads", "recap"])).await.expect("plan");
        for planned in [&old, &new] {
            let _serial = COMMITMENT_LOCK.lock().await;
            move_event(&s, planned["event_id"].as_str().unwrap(), &EventMoveBody { date: in_days(100), time: String::new() },
                &cleo.party_id, AckVia::Link, None).await.expect("move");
        }
        for (planned, label, days) in [(&old, "Venue and sponsors confirmed", 21), (&new, "Name two event leads", 56),
            (&new, "Post a recap and photos", -7)] {
            let id = planned["event_id"].as_str().unwrap().to_string();
            let starts = state_of(&s).chapter.events[&id].starts_at;
            let item = items_of_event(&state_of(&s), &id).into_iter().find(|c| c.title.ends_with(label)).unwrap().clone();
            assert_eq!((starts - target_of(&item).unwrap()).num_days(), days, "{label}");
        }
    }

    fn step(id: &str, label: &str, days_before: i64) -> StepBody {
        StepBody { id: id.into(), label: label.into(), days_before, team: None, optional: false, audience: None, skippable: false }
    }

    async fn move_to(s: &RestState, event_id: &str, days: i64, by: &PartyRef) {
        let _serial = COMMITMENT_LOCK.lock().await;
        move_event(s, event_id, &EventMoveBody { date: in_days(days), time: String::new() }, &by.party_id, AckVia::Link, None)
            .await.expect("move");
    }

    /// Each open job of an event, by `key`, with how many days before the event it now aims.
    fn offsets(s: &RestState, event_id: &str, key: impl Fn(&Commitment) -> String) -> Vec<(String, i64)> {
        let st = state_of(s);
        let starts = st.chapter.events[event_id].starts_at;
        let mut v: Vec<(String, i64)> = items_of_event(&st, event_id).into_iter()
            .map(|c| (key(c), (starts - target_of(c).unwrap()).num_days())).collect();
        v.sort();
        v
    }

    /// #1091 (NOVA): "Social: Venue: Confirm" ends with both "Confirm" and "Venue: Confirm". A move
    /// took whichever the checklist listed first, so with "Confirm" first the venue job landed 2
    /// days out instead of 21. A job now names its step by id: either order, and after the step's
    /// label is renamed, a move applies the step's current distance.
    #[tokio::test]
    async fn a_move_finds_each_step_by_its_id_in_either_order_and_after_a_rename() {
        for flip in [false, true] {
            let (_dir, s) = fresh_rest_state(None).await;
            let (cleo, al, sam, events) = chapter_with_a_lead(&s).await;
            let ordered = |mut v: Vec<StepBody>| { if flip { v.reverse(); } ChecklistBody { steps: v } };
            set_steps(&s, &cleo, ordered(vec![step("confirm", "Confirm", 2), step("venue", "Venue: Confirm", 21)]))
                .await.expect("set");
            let planned = plan_with(&s, &cleo, &events, &al, &sam, "Social", 60, None).await.expect("plan");
            let id = planned["event_id"].as_str().unwrap().to_string();
            let by_step = |c: &Commitment| c.step_id.clone().expect("a planned job names its step");
            assert_eq!(offsets(&s, &id, by_step), vec![("confirm".into(), 2), ("venue".into(), 21)], "planned, flip={flip}");
            move_to(&s, &id, 100, &cleo).await;
            assert_eq!(offsets(&s, &id, by_step), vec![("confirm".into(), 2), ("venue".into(), 21)], "moved, flip={flip}");
            // The venue step renamed and re-dated: its jobs keep their old titles, and still follow it.
            set_steps(&s, &cleo, ordered(vec![step("confirm", "Confirm", 3), step("venue", "Venue booked", 25)]))
                .await.expect("set again");
            move_to(&s, &id, 90, &cleo).await;
            assert_eq!(offsets(&s, &id, by_step), vec![("confirm".into(), 3), ("venue".into(), 25)], "renamed, flip={flip}");
            assert!(items_of_event(&state_of(&s), &id).iter().any(|c| c.title == "Social: Venue: Confirm"));
        }
    }

    /// #1091, a job opened before jobs named their step: its title is all a move has. A title that
    /// is exactly the event's and a step's label is that step, whichever order the checklist lists
    /// them in. One that only ends with labels that disagree, or with no label at all, keeps its
    /// own distance from the event. Replayed from the ledger, which is what `state_of` reads.
    #[tokio::test]
    async fn a_legacy_job_is_found_by_its_exact_title_and_an_ambiguous_one_keeps_its_distance() {
        for flip in [false, true] {
            let (_dir, s) = fresh_rest_state(None).await;
            let (cleo, al, sam, events) = chapter_with_a_lead(&s).await;
            let mut steps = vec![step("confirm", "Confirm", 2), step("venue", "Venue: Confirm", 21)];
            if flip { steps.reverse(); }
            set_steps(&s, &cleo, ChecklistBody { steps }).await.expect("set");
            let planned = plan_with(&s, &cleo, &events, &al, &sam, "Social", 60, Some(vec![])).await.expect("plan");
            let id = planned["event_id"].as_str().unwrap().to_string();
            let starts = state_of(&s).chapter.events[&id].starts_at;
            let legacy = |title: &str, days: i64| HubEvent::CommitmentOpened {
                commitment_id: Uuid::new_v4().to_string(), title: title.into(), owner: al.clone(), backup: sam.clone(),
                leads_role: ch::committee_role(&events), ladder: vec![48, BACKUP_WINDOW_HOURS], due_at: None,
                recorded_by: s.sovereign_lct_id, basis: Basis::NamedByOther, group: Some(ch::event_group(&id)),
                target_at: Some(starts - chrono::Duration::days(days)), step_id: None,
            };
            {
                let _serial = COMMITMENT_LOCK.lock().await;
                for (title, days) in [("Social: Confirm", 2), ("Social: Venue: Confirm", 21),
                    ("Social: Old: Venue: Confirm", 30), ("Social: Doors open", 9)] {
                    let ev = legacy(title, days);
                    // Ledger compatibility: a job with no step serializes as it always did.
                    let text = serde_json::to_string(&ev).unwrap();
                    assert!(!text.contains("step_id"), "{text}");
                    assert!(matches!(serde_json::from_str::<HubEvent>(&text).unwrap(),
                        HubEvent::CommitmentOpened { step_id: None, .. }));
                    checked_witness(&s, ev).await.expect("legacy job");
                }
            }
            move_to(&s, &id, 100, &cleo).await;
            assert_eq!(offsets(&s, &id, |c| c.title.clone()), vec![
                ("Social: Confirm".into(), 2),
                ("Social: Doors open".into(), 9),         // no step has that label: its own distance
                ("Social: Old: Venue: Confirm".into(), 30), // ends with both labels: its own distance
                ("Social: Venue: Confirm".into(), 21),
            ], "flip={flip}");
        }
        // And a job that names its step says so on the ledger.
        let named = HubEvent::CommitmentOpened { commitment_id: "j".into(), title: "t".into(),
            owner: PartyRef { party_id: "a".into(), kind: PartyKind::Contact },
            backup: PartyRef { party_id: "b".into(), kind: PartyKind::Contact }, leads_role: "r".into(), ladder: vec![1],
            due_at: None, recorded_by: Uuid::nil(), basis: Basis::NamedByOther, group: None, target_at: None,
            step_id: Some("venue".into()) };
        assert!(serde_json::to_string(&named).unwrap().contains("\"step_id\":\"venue\""));
    }

    #[test]
    fn a_step_says_when_it_is_due() {
        assert_eq!(step_when(21), "21 days before");
        assert_eq!(step_when(1), "1 day before");
        assert_eq!(step_when(0), "on the day");
        assert_eq!(step_when(-1), "1 day after");
        assert_eq!(step_when(-7), "7 days after");
    }

    #[tokio::test]
    async fn a_planned_event_opens_its_checklist_and_mails_owner_and_backup_once() {
        let (_dir, s) = fresh_rest_state(None).await;
        let (ev, al, sam) = (contact(&s, "Eve Events").await, contact(&s, "Alex Owner").await, contact(&s, "Sam Backup").await);
        let events = committee(&s, "Technical Events", vec![ev.clone()], vec![al.clone(), sam.clone()], false).await;
        let date = (Utc::now() + chrono::Duration::days(30)).with_timezone(&chapter_offset()).format("%Y-%m-%d").to_string();
        let _serial = COMMITMENT_LOCK.lock().await;
        let planned = plan_event(&s, PlanBody { title: "December social".into(), date, time: "18:00".into(),
            committee_id: events.clone(), owner: al.party_id.clone(), backup: sam.party_id.clone(), items: None },
            &ev.party_id, AckVia::Link, None, false).await.expect("plan");
        // Someone who doesn't lead the committee can't plan for it.
        let refused = plan_event(&s, PlanBody { title: "Not mine".into(), date: "2099-01-01".into(), time: String::new(),
            committee_id: events.clone(), owner: al.party_id.clone(), backup: sam.party_id.clone(), items: None },
            &al.party_id, AckVia::Link, None, false).await;
        drop(_serial);
        assert_eq!(refused.unwrap_err().status, StatusCode::FORBIDDEN);
        let state = state_of(&s);
        let event_id = planned["event_id"].as_str().unwrap();
        let items = items_of_event(&state, event_id);
        assert_eq!(items.len(), DEFAULT_CHECKLIST.len());
        // The venue item aims 21 days out: its owner window is about 9 days from now.
        let venue = items.iter().find(|c| c.title.ends_with("Venue and sponsors confirmed")).unwrap();
        assert!((200..=240).contains(&venue.ladder[0]), "venue window {:?}", venue.ladder);
        // Its date is the end of that window, and is recorded on the job as what it aims for,
        // never as a deadline: a due date would have the sweep close a late step as missed.
        let aims = target_of(venue).expect("dated");
        assert_eq!((venue.target_at, venue.due_at), (Some(aims), None));
        assert!(items.iter().all(|c| c.due_at.is_none() && c.target_at.is_some()));
        assert!((aims - (venue.opened_at + chrono::Duration::hours(i64::from(venue.ladder[0])))).num_minutes().abs() <= 60);


        // Per-item "you're named" nudges are folded into one notice each for owner and backup.
        let book = load_book(&s).unwrap();
        assert!(due_nudges(&state, &book, Utc::now(), None).iter()
            .all(|n| n["commitment_id"].as_str().map_or(true, |id| !items.iter().any(|c| c.commitment_id == id))));
        let everyone = NoticeFile { invited: chapter_people(&state).into_iter().map(|p| p.party_id).collect(),
            ..Default::default() };
        assert!(due_notices(&s, &state, &book, &NoticeFile::default(), None, None, Utc::now()).iter()
            .all(|n| !n["notice_id"].as_str().unwrap().starts_with("welcome:")), "nobody is welcomed before they're invited");
        let notices = due_notices(&s, &state, &book, &everyone, None, None, Utc::now());
        let ids: Vec<&str> = notices.iter().filter_map(|n| n["notice_id"].as_str()).collect();
        assert!(ids.contains(&format!("planned:{event_id}:{}", al.party_id).as_str()));
        assert!(ids.contains(&format!("planned:{event_id}:{}", sam.party_id).as_str()));
        assert_eq!(ids.iter().filter(|i| i.starts_with("welcome:")).count(), 3);

        // On a joined site (HUB_MEMBER_SITE_URL), the chapter page these notices link to is the
        // site's. The welcome's one-click leave link stays the hub's: the site has no such page.
        let key = { let _serial = COMMITMENT_LOCK.lock().await; link_key_or_create(&s.paths.root).unwrap() };
        let site = "https://site.example.org/my-tasks";
        let joined = due_notices_to(&s, &state, &book, &everyone, Some("https://hub.example.org"), Some(&key), Some(site),
            &LinkLifetimesPolicy::default(), Utc::now());
        // Sign-in and join mails live in shared statics other tests touch, so compare this test's own.
        let own = |rows: &[serde_json::Value]| rows.iter().filter_map(|n| n["notice_id"].as_str())
            .filter(|i| i.starts_with("welcome:") || i.starts_with("planned:")).map(str::to_string).collect::<BTreeSet<_>>();
        assert_eq!(own(&joined), own(&notices), "the site changes links, not who is told");
        let body_of = |prefix: &str| joined.iter().find(|n| n["notice_id"].as_str().unwrap().starts_with(prefix))
            .map(|n| n["body"].as_str().unwrap().to_string()).expect(prefix);
        let planned_body = body_of("planned:");
        assert!(planned_body.ends_with(&format!("Your chapter page: {site}")) && !planned_body.contains("/h/"), "{planned_body}");
        let welcome = body_of("welcome:");
        assert!(welcome.ends_with(&format!("Your chapter page: {site}")), "{welcome}");
        let leave = welcome.split("One click takes you off: ").nth(1).expect("a leave link");
        assert!(leave.starts_with("https://hub.example.org/h/") && leave.contains("/leave"), "{welcome}");
        // Unset, nothing changes.
        let today = due_notices_to(&s, &state, &book, &everyone, Some("https://hub.example.org"), Some(&key), None, &LinkLifetimesPolicy::default(), Utc::now());
        assert!(today.iter().filter(|n| own(std::slice::from_ref(n)).len() == 1)
            .all(|n| n["body"].as_str().unwrap().contains("Your chapter page: https://hub.example.org/h/")));

        // Closing sends the recap to the committee.
        let _serial = COMMITMENT_LOCK.lock().await;
        chapter_witness(&s, HubEvent::ChapterEventClosed { event_id: event_id.into(), by: ev.party_id.clone(),
            via: AckVia::Link, link_digest: None, closed_at: Utc::now() }).await.expect("close");
        drop(_serial);
        let state = state_of(&s);
        let notices = due_notices(&s, &state, &book, &NoticeFile::default(), None, None, Utc::now());
        assert_eq!(notices.iter().filter(|n| n["notice_id"].as_str().unwrap().starts_with("recap:")).count(), 3);
        let recap = notices.iter().find(|n| n["notice_id"].as_str().unwrap().starts_with("recap:")).unwrap();
        assert!(recap["body"].as_str().unwrap().contains("Venue and sponsors confirmed: Given to Alex"));
    }

    /// The same event on a later date: its open steps follow it, silence about the old dates is
    /// forgotten, and a call for help isn't.
    #[tokio::test]
    async fn a_moved_event_takes_its_open_steps_with_it() {
        let (_dir, s) = fresh_rest_state(None).await;
        let (ev, al, sam) = (contact(&s, "Eve Events").await, contact(&s, "Alex Owner").await, contact(&s, "Sam Backup").await);
        let events = committee(&s, "Technical Events", vec![ev.clone()], vec![al.clone(), sam.clone()], false).await;
        let day = |n: i64| (Utc::now() + chrono::Duration::days(n)).with_timezone(&chapter_offset()).format("%Y-%m-%d").to_string();
        let planned = {
            let _serial = COMMITMENT_LOCK.lock().await;
            plan_event(&s, PlanBody { title: "December social".into(), date: day(30), time: "17:30".into(),
                committee_id: events.clone(), owner: al.party_id.clone(), backup: sam.party_id.clone(), items: None },
                &ev.party_id, AckVia::Link, None, false).await.expect("plan")
        };
        let id = planned["event_id"].as_str().unwrap().to_string();
        let step = |label: &str| items_of_event(&state_of(&s), &id).into_iter().find(|c| c.title.ends_with(label)).unwrap().clone();
        let (venue, speakers, dayof) = ("Venue and sponsors confirmed", "Speakers confirmed", "Day-of roles and run of show");
        act_as(&s, &step(speakers).commitment_id, &al.party_id, LinkAct::Done, AckVia::Link, Some("0".repeat(32))).await.expect("done");
        act_as(&s, &step(dayof).commitment_id, &al.party_id, LinkAct::Stuck, AckVia::Link, Some("1".repeat(32))).await.expect("stuck");
        // Thirteen days of silence: the venue's old date has passed, and it has climbed.
        let later = Utc::now() + chrono::Duration::days(13);
        sweep_once(&s, later).await.expect("sweep");
        assert_ne!(step(venue).queue, commitments::QueuePos::Owner);
        let before = state_of(&s);
        let was = before.chapter.events[&id].starts_at;

        let to = |date: String, time: &str| EventMoveBody { date, time: time.into() };
        let _serial = COMMITMENT_LOCK.lock().await;
        // Refused, with nothing written: someone with no say, an assistant, the past, no change.
        let olu = add_person(&s, &ev.party_id, "Olu Other", "olu@example.org", &events, false, false).await.expect("add").party_id;
        let entries = s.ledger.try_lock().expect("ledger").len();
        for (who, via, body, status) in [
            (&olu, AckVia::Link, to(day(60), ""), StatusCode::FORBIDDEN),
            (&al.party_id, AckVia::AgentLink, to(day(60), ""), StatusCode::FORBIDDEN),
            (&al.party_id, AckVia::Link, to(day(-2), ""), StatusCode::BAD_REQUEST),
            (&al.party_id, AckVia::Link, to("soon".into(), ""), StatusCode::BAD_REQUEST),
            (&al.party_id, AckVia::Link, to(day(30), "17:30"), StatusCode::CONFLICT),
        ] {
            assert_eq!(move_event(&s, &id, &body, who, via, None).await.unwrap_err().status, status, "{body:?}");
        }
        assert_eq!(s.ledger.try_lock().expect("ledger").len(), entries);

        let m = move_event(&s, &id, &to(day(60), ""), &al.party_id, AckVia::Link, None).await.expect("the owner may");
        drop(_serial);
        assert!(!m.list_has_old_date, "it was never announced");
        assert_eq!(s.ledger.try_lock().expect("ledger").len(), entries + 1, "one entry moves the event and its steps");
        let state = state_of(&s);
        let e = &state.chapter.events[&id];
        assert_eq!(e.starts_at, was + chrono::Duration::days(30), "left out, the time of day stays");
        assert_eq!((e.moves.len(), e.moves[0].from, e.moves[0].to), (1, was, e.starts_at));
        // The venue aims 21 days before the new date and is its owner's again, for as long as it takes.
        let v = step(venue);
        assert_eq!(v.target_at, Some(e.starts_at - chrono::Duration::days(21)));
        assert_eq!((v.queue, v.ladder[0]), (commitments::QueuePos::Owner, commitments::MAX_WINDOW_HOURS));
        assert!(v.nudge_targets_to(&[]).is_empty(), "nobody is nudged about the old date");
        // A finished step is history. One somebody asked for help with has its new date and still waits for the help.
        assert_eq!(step(speakers).target_at, before.commitments[&step(speakers).commitment_id].target_at);
        let d = step(dayof);
        assert_eq!(d.target_at, Some(e.starts_at - chrono::Duration::days(2)));
        assert_eq!(d.queue, commitments::QueuePos::of_step(d.escalations.last().unwrap().step));
        assert_ne!(d.queue, commitments::QueuePos::Owner);
        sweep_once(&s, later).await.expect("sweep");
        assert_eq!(step(venue).queue, commitments::QueuePos::Owner, "silence is counted to the new date");

        // Sam hears once, with the new date; Alex moved it and doesn't. The record says what happened.
        let book = load_book(&s).unwrap();
        let state = state_of(&s);
        let notices = due_notices(&s, &state, &book, &NoticeFile::default(), None, None, Utc::now());
        let moved: Vec<_> = notices.iter().filter(|n| n["notice_id"].as_str().unwrap().starts_with("moved:")).collect();
        assert_eq!(moved.len(), 1, "{moved:?}");
        assert_eq!(moved[0]["party_id"], sam.party_id.as_str());
        let body = moved[0]["body"].as_str().unwrap();
        assert!(body.contains(&format!("Alex moved December social to {}", local_time(e.starts_at))), "{body}");
        assert!(body.contains(venue) && !body.contains(speakers) && !body.contains("list"), "{body}");
        let view = event_view(&state, &book, &id, &Viewer::Person { party_id: sam.party_id.clone() }, Utc::now()).unwrap();
        assert!(view.can_move && view.record.iter().any(|l| l.starts_with("Alex moved it from")), "{:?}", view.record);

        // Once it is over it can't move, and nobody is written to about a date any more.
        let _serial = COMMITMENT_LOCK.lock().await;
        close_event(&s, &id, &ev.party_id, AckVia::Link, None).await.expect("close");
        assert_eq!(move_event(&s, &id, &to(day(70), ""), &al.party_id, AckVia::Link, None).await.unwrap_err().status, StatusCode::CONFLICT);
        assert!(due_notices(&s, &state_of(&s), &book, &NoticeFile::default(), None, None, Utc::now()).iter()
            .all(|n| !n["notice_id"].as_str().unwrap().starts_with("moved:")));
    }

    #[tokio::test]
    async fn the_chapter_runs_its_own_roster() {
        let (_dir, s) = fresh_rest_state(None).await;
        let (nat, yem, aug) = (contact(&s, "Natalie Co").await, contact(&s, "Yemaya Co").await, contact(&s, "Augustina P").await);
        committee(&s, "Chapter leads", vec![nat.clone(), yem.clone()], vec![], true).await;
        let partners = committee(&s, "Partnerships", vec![aug.clone()], vec![], false).await;
        let _serial = COMMITMENT_LOCK.lock().await;
        // A committee lead adds a member to their own committee, and that person is invited.
        let arne = add_person(&s, &aug.party_id, "Arne W", "arne@example.org", &partners, false, false).await.expect("add");
        assert!(load_notices(&s.paths.root).unwrap().invited.contains(&arne.party_id));
        // ...but can't make anyone a lead; a chapter lead can.
        assert_eq!(add_person(&s, &aug.party_id, "X Y", "xy@example.org", &partners, true, false).await.unwrap_err().status,
            StatusCode::FORBIDDEN);
        set_place(&s, &nat.party_id, &arne.party_id, &partners, "lead", false, AckVia::Link, Some("d".repeat(32))).await.expect("make lead");
        // The last lead can't be moved off.
        set_place(&s, &nat.party_id, &aug.party_id, &partners, "out", false, AckVia::Link, Some("d".repeat(32))).await.expect("aug off");
        assert!(set_place(&s, &nat.party_id, &arne.party_id, &partners, "out", false, AckVia::Link, Some("d".repeat(32))).await.is_err());
        // Arne leaves: off the committee (which falls to the chapter leads), his address erased.
        leave(&s, &arne.party_id, AckVia::Link, Some("d".repeat(32))).await.expect("leave");
        drop(_serial);
        let state = state_of(&s);
        let k = &state.chapter.committees[&partners];
        assert!(!k.includes(&arne.party_id));
        assert!(k.is_lead(&nat.party_id) && k.is_lead(&yem.party_id));
        assert!(!load_book(&s).unwrap().contacts.contains_key(&arne.party_id));
    }

    #[tokio::test]
    async fn the_last_chapter_lead_cannot_leave_and_nothing_is_written() {
        let (_dir, s) = fresh_rest_state(None).await;
        let (nat, yem, aug) = (contact(&s, "Natalie Solo").await, contact(&s, "Yemaya Member").await, contact(&s, "Augustina P").await);
        // Natalie is the only chapter lead, leads Partnerships alone, and is a member elsewhere.
        committee(&s, "Chapter leads", vec![nat.clone()], vec![yem.clone()], true).await;
        let partners = committee(&s, "Partnerships", vec![nat.clone()], vec![], false).await;
        let wellness = committee(&s, "Wellness", vec![aug.clone()], vec![nat.clone()], false).await;
        let before = s.ledger.try_lock().expect("ledger").len();
        let _serial = COMMITMENT_LOCK.lock().await;
        let e = leave(&s, &nat.party_id, AckVia::Link, None).await.unwrap_err();
        assert_eq!(e.status, StatusCode::BAD_REQUEST);
        assert!(e.message.contains("last chapter lead") && e.message.contains("Nothing was changed"));
        drop(_serial);
        assert_eq!(s.ledger.try_lock().expect("ledger").len(), before, "a refused leave writes nothing");
        let state = state_of(&s);
        assert!(state.chapter.committees[&partners].is_lead(&nat.party_id));
        assert!(state.chapter.committees[&wellness].includes(&nat.party_id));
        assert!(load_book(&s).unwrap().contacts.contains_key(&nat.party_id));
    }

    #[tokio::test]
    async fn a_committee_needs_a_real_name() {
        let (_dir, s) = fresh_rest_state(None).await;
        let (nat, yem) = (contact(&s, "Natalie Co").await, contact(&s, "Yemaya Co").await);
        committee(&s, "Chapter leads", vec![nat.clone(), yem.clone()], vec![], true).await;
        let _serial = COMMITMENT_LOCK.lock().await;
        let before = s.ledger.try_lock().expect("ledger").len();
        for name in ["", "   ", &"x".repeat(49)] {
            let e = add_committee(&s, &nat.party_id, name, "", &yem.party_id, false).await.unwrap_err();
            assert_eq!(e.status, StatusCode::BAD_REQUEST, "name {name:?}");
        }
        assert_eq!(s.ledger.try_lock().expect("ledger").len(), before);
        add_committee(&s, &nat.party_id, &"x".repeat(48), "", &yem.party_id, false).await.expect("48 is fine");
    }

    #[test]
    fn local_dates_read_in_the_chapter_offset() {
        let t = parse_local("2026-12-08", "18:30").unwrap();
        assert_eq!(t.with_timezone(&chapter_offset()).format("%H:%M").to_string(), "18:30");
        assert!(parse_local("12/08/2026", "").is_none());
        assert!(mailto("a b@example.org", "Hi & bye").starts_with("mailto:a%20b%40example.org?subject=Re%3A%20Hi%20%26%20bye"));
    }
}
