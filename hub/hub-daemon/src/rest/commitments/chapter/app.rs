//! The client contract (`hub/docs/PRD_CHAPTER_LEADS_ASKS.md` §4.6): `/app/v1/…`.
//!
//! Any front end builds against these routes: the hub's own pages, a forked site, one made by an
//! app builder, an agent. The shapes are plain app data. No field here is a protocol word, and no
//! caller needs to know what a ledger is.
//!
//! **One function per view.** Each view is built once, as a serializable struct, by a function
//! that takes the projected state and the viewer. The JSON route returns it, and the hub's own
//! page renders it. So the page and the contract cannot disagree.
//!
//! **What a caller gets depends on who they are** (§3.4), never on a parameter. A call with no
//! credential is a visitor's. A call that presents evidence is that person's.
//!
//! Evidence this slice accepts: a person's chapter link token, sent as
//! `Authorization: Bearer <token>`. It is weighed as what it is, possession of a link (§3.2). The
//! sign-in tool's sessions (§4.7) arrive later and are read at this same place.

use super::*;
use axum::extract::Query;
use hub_lib::chapter_page as cp;
use serde::Serialize;

/// Who is asking, as far as the hub can tell.
pub(crate) enum Viewer {
    /// No credential. Sees the public view.
    Visitor,
    /// A person the chapter knows (on a live committee), named by the evidence they showed.
    Person { party_id: String },
}

impl Viewer {
    pub(crate) fn party(&self) -> Option<&str> {
        match self {
            Viewer::Visitor => None,
            Viewer::Person { party_id } => Some(party_id),
        }
    }
}

/// Who is behind a request, and what they showed the hub.
pub(crate) struct Caller {
    pub viewer: Viewer,
    /// What the caller showed. `None` for a visitor.
    pub evidence: Option<Evidence>,
    /// The registered client a session was issued to.
    pub client_id: Option<String>,
    /// An agent signed in with its seat's key (`agent_seats`): the viewer is the seat's backup,
    /// weighed as an agent, and its writes are held to the seat's role.
    pub seat: Option<String>,
}

impl Caller {
    fn visitor() -> Self {
        Caller { viewer: Viewer::Visitor, evidence: None, client_id: None, seat: None }
    }
}

/// Read the caller's view from the request: see [`caller_of`].
pub(crate) fn viewer_of(s: &RestState, state: &HubState, headers: &axum::http::HeaderMap) -> Result<Viewer, ApiError> {
    caller_of(s, state, headers).map(|c| c.viewer)
}

/// Set by the MCP door on the calls it makes in-process, and removed from every request that
/// arrives from outside (`request_digest`). It is never a client's to send.
pub(crate) const AGENT_DOOR: &str = "x-hub-agent-door";

/// Read the caller from the request. No `Authorization` header is a visitor. A header the hub
/// can't accept is refused, never read as a visitor: a client that thinks it is signed in must
/// not be shown the public view as if it were the person's.
///
/// Four kinds of bearer are accepted, and each is weighed as what it is (§3.2): a person's
/// chapter link token (`link`), a session from the sign-in tool (`session`), a link a person
/// gave their own agent (`agent_link`), and an agent seat's key, which acts as the seat's backup,
/// weighed as an agent (`agent_link`), within the seat's role (`agent_seats`).
///
/// **At the MCP door the caller is an agent, whatever it holds.** The door marks its in-process
/// calls with [`AGENT_DOOR`]; evidence that arrives so is weighed as an agent's (`agent_link`),
/// be it a session a hosted assistant signed in for or a person's own link pasted into one.
pub(crate) fn caller_of(s: &RestState, state: &HubState, headers: &axum::http::HeaderMap) -> Result<Caller, ApiError> {
    let Some(value) = headers.get(axum::http::header::AUTHORIZATION) else {
        return Ok(Caller::visitor());
    };
    let token = value.to_str().ok().and_then(|v| v.strip_prefix("Bearer ")).map(str::trim)
        .filter(|t| !t.is_empty())
        .ok_or_else(|| ApiError::unauthorized("send your token as: Authorization: Bearer <token>"))?;
    let key = read_link_key(&s.paths.root).map_err(ApiError::internal)?
        .ok_or_else(|| ApiError::unauthorized("that token isn't accepted here"))?;
    let now = Utc::now();
    let (party_id, evidence, client_id, seat) = match read_home_in(state, &key, token, now) {
        Ok((party_id, _digest)) => (party_id, Evidence::from(AckVia::Link), None, None),
        Err(LinkError::Expired) =>
            return Err(ApiError::unauthorized("that link has expired or was signed out; use the link in your latest email")),
        // Not a chapter link: a session, or nothing this hub made.
        Err(LinkError::Invalid) => match read_session(&key, token, SessionKind::Access, now) {
            Ok(sess) => {
                // A session is good only while its client is registered and the person hasn't
                // signed out everywhere since it was issued.
                if state.chapter.live_client(&sess.client_id).is_none() {
                    return Err(ApiError::unauthorized("that app's access was withdrawn"));
                }
                let me = state.invites.canonical_id(&sess.party_id);
                if sess.epoch != state.chapter.epoch(&me).max(state.chapter.epoch(&sess.party_id)) {
                    return Err(ApiError::unauthorized("you signed out everywhere; sign in again"));
                }
                // A refresh token used twice ends its whole family, access tokens included.
                if super::signin::family_revoked(&s.paths.root, &sess.family) {
                    return Err(ApiError::unauthorized("that session was ended; sign in again"));
                }
                (sess.party_id.clone(), sess.evidence(), Some(sess.client_id.clone()), None)
            }
            Err(LinkError::Expired) => return Err(ApiError::unauthorized("that session has expired; refresh it or sign in again")),
            // Not a session either: an agent link a person gave their own agent (§4.8), or nothing this hub made.
            Err(LinkError::Invalid) => match read_agent_link(&key, token, now) {
                Ok((party_id, epoch)) => {
                    let me = state.invites.canonical_id(&party_id);
                    if epoch != state.chapter.epoch(&me).max(state.chapter.epoch(&party_id)) {
                        return Err(ApiError::unauthorized("that agent link was cut off; ask for a new one"));
                    }
                    (party_id, Evidence::from(AckVia::AgentLink), None, None)
                }
                Err(LinkError::Expired) => return Err(ApiError::unauthorized("that agent link has expired; ask for a new one")),
                // Not an agent link: an agent seat's key, or nothing this hub made.
                Err(LinkError::Invalid) => match read_seat_key(&key, token, now) {
                    Ok(seat_id) => {
                        let seat = live_seat(state, &seat_id, now)?;
                        (seat.backup.party_id.clone(), Evidence::from(AckVia::AgentLink), None, Some(seat_id))
                    }
                    Err(LinkError::Expired) => return Err(ApiError::unauthorized("that agent's seat has ended")),
                    Err(LinkError::Invalid) => return Err(ApiError::unauthorized("that token isn't accepted here")),
                },
            },
        },
    };
    let evidence = if headers.contains_key(AGENT_DOOR) { Evidence::from(AckVia::AgentLink) } else { evidence };
    let me = state.invites.canonical_id(&party_id);
    // Valid evidence for someone who is no longer on any committee reads as a visitor would: it
    // proves who they were, and the chapter no longer discloses its work to them.
    if knows(state, &me) {
        Ok(Caller { viewer: Viewer::Person { party_id: me }, evidence: Some(evidence), client_id, seat })
    } else if seat.is_some() {
        // An agent acts only with a person behind it.
        Err(ApiError::unauthorized("this agent's backup is no longer in the chapter; a chapter lead can give it a new seat"))
    } else {
        Ok(Caller::visitor())
    }
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub(crate) struct PersonView {
    pub id: String,
    pub name: String,
}

fn person(state: &HubState, book: &ContactBook, p: &PartyRef) -> PersonView {
    let p = canonical(state, p);
    PersonView { name: name_of(state, book, &p), id: p.party_id }
}

/// Where one item stands (§4.1). The first three are the silence ladder's positions.
#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ItemState {
    WithLeads,
    WithBackup,
    OnTrack,
    Done,
    /// Closed without doing it.
    Closed,
    /// Its date passed with nobody on it, and the job ended that way.
    Missed,
    /// A skippable step, closed without doing it by someone who could (a recorded act).
    Skipped,
}

impl ItemState {
    /// The words a volunteer reads.
    pub(crate) fn words(self) -> &'static str {
        match self {
            ItemState::WithLeads => "with the leads",
            ItemState::WithBackup => "with the backup",
            ItemState::OnTrack => "on track",
            ItemState::Done => "done",
            ItemState::Closed => "closed",
            ItemState::Missed => "missed",
            ItemState::Skipped => "skipped",
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct ItemView {
    pub job_id: String,
    pub title: String,
    pub owner: PersonView,
    pub backup: PersonView,
    /// The date the item aims for, if it has one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target_at: Option<DateTime<Utc>>,
    /// The same date in the chapter's own time, as a volunteer reads it ("Thu Nov 26").
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target_day: Option<String>,
    pub state: ItemState,
    /// Past its target date and not done.
    pub late: bool,
    /// The owner changed since the item was opened.
    pub handed_on: bool,
    /// The viewer is this item's owner, backup, or a lead of its committee.
    pub mine: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub done_at: Option<DateTime<Utc>>,
    /// Open, and opened from a checklist step marked skippable: it may be skipped
    /// (`POST /app/v1/jobs/{job_id}/skip`).
    pub skippable: bool,
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct CommitteeRef {
    pub id: String,
    pub name: String,
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct EventCounts {
    pub late: usize,
    pub on_track: usize,
    pub done: usize,
    pub total: usize,
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct EventView {
    pub event_id: String,
    pub title: String,
    pub starts_at: DateTime<Utc>,
    /// In the chapter's own time ("Thu Nov 26, 6:00 PM").
    pub starts_local: String,
    pub committee: CommitteeRef,
    pub owner: PersonView,
    pub backup: PersonView,
    pub closed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub closed_at: Option<DateTime<Utc>>,
    pub counts: EventCounts,
    /// Late items first (with the leads, then with the backup), then by date; finished ones last.
    pub items: Vec<ItemView>,
    /// What happened, in order, in plain words.
    pub record: Vec<String>,
    /// The viewer may close this event: its owner, its backup, or a lead of its committee.
    pub can_close: bool,
    /// The caller may move it to another date.
    pub can_move: bool,
    /// It is on the chapter's front door.
    pub listed: bool,
    /// Its public recap is published.
    pub recap_published: bool,
    /// The viewer runs this event: they may list it and write its recap.
    pub can_run: bool,
}

fn item_state(c: &Commitment) -> ItemState {
    match c.resolved.as_ref().map(|r| r.outcome) {
        Some(Outcome::Done) => ItemState::Done,
        Some(Outcome::Withdrawn) => ItemState::Closed,
        Some(Outcome::Missed) => ItemState::Missed,
        Some(Outcome::Skipped) => ItemState::Skipped,
        None => match c.queue {
            commitments::QueuePos::Owner => ItemState::OnTrack,
            commitments::QueuePos::Backup => ItemState::WithBackup,
            commitments::QueuePos::Leads => ItemState::WithLeads,
        },
    }
}

fn item_view(state: &HubState, book: &ContactBook, c: &Commitment, me: Option<&str>, now: DateTime<Utc>) -> ItemView {
    let target_at = target_of(c);
    let mine = me.is_some_and(|me| c.owner.party_id == me || c.backup.party_id == me
        || lead_parties(state, c).iter().any(|p| p.party_id == me));
    ItemView {
        job_id: c.commitment_id.clone(),
        // "December social: Venue and sponsors confirmed" reads as its last part under the event.
        title: c.title.rsplit(": ").next().unwrap_or(&c.title).to_string(),
        owner: person(state, book, &c.owner),
        backup: person(state, book, &c.backup),
        target_at,
        target_day: target_at.map(local_day),
        state: item_state(c),
        late: c.is_open() && target_at.is_some_and(|t| t <= now),
        handed_on: !c.handoffs.is_empty(),
        mine,
        done_at: c.resolved.as_ref().map(|r| r.at),
        skippable: job_skippable(state, c),
    }
}

/// "Where does this event stand" (§4.1), for one viewer. `None` when the viewer may not see it:
/// today that is every visitor, because no event is public until a lead lists it (§4.3).
pub(crate) fn event_view(
    state: &HubState, book: &ContactBook, event_id: &str, viewer: &Viewer, now: DateTime<Utc>,
) -> Option<EventView> {
    let me = viewer.party()?;
    let e = state.chapter.events.get(event_id)?;
    let jobs = items_of_event(state, &e.event_id);
    let mut items: Vec<ItemView> = jobs.iter().map(|c| item_view(state, book, c, Some(me), now)).collect();
    // Late first, by how far up the ladder; then open items by date; then finished ones. The
    // sort is stable, so items with the same key keep the checklist's own order.
    items.sort_by_key(|i| (!i.late, i.state, i.target_at));
    let counts = EventCounts {
        late: items.iter().filter(|i| i.late).count(),
        on_track: items.iter().filter(|i| i.state == ItemState::OnTrack && !i.late).count(),
        done: items.iter().filter(|i| i.state == ItemState::Done).count(),
        total: items.len(),
    };
    let mut record: Vec<(u64, String)> = vec![(e.index, format!("{} planned it.",
        acted_as(&first_name(&name_by_id(state, book, &e.planned_by)), e.via)))];
    for c in &jobs {
        let short = c.title.rsplit(": ").next().unwrap_or(&c.title).to_string();
        for (i, _, line) in job_story(state, book, c) {
            record.push((i, format!("{short}: {line}")));
        }
    }
    for m in &e.moves {
        record.push((m.index, format!("{} moved it from {} to {}.",
            acted_as(&first_name(&name_by_id(state, book, &m.by)), m.via), local_time(m.from), local_time(m.to))));
    }
    if let Some(cl) = &e.closed {
        record.push((cl.index, format!("{} closed the event on {}.",
            first_name(&name_by_id(state, book, &cl.by)), local_day(cl.at))));
    }
    record.sort_by_key(|r| r.0);
    let can_close = e.closed.is_none() && can_close_event(state, e, me);
    Some(EventView {
        event_id: e.event_id.clone(),
        title: e.title.clone(),
        starts_at: e.starts_at,
        starts_local: local_time(e.starts_at),
        committee: CommitteeRef { id: e.committee_id.clone(), name: committee_name(state, &e.committee_id) },
        owner: person(state, book, &e.owner),
        backup: person(state, book, &e.backup),
        closed: e.closed.is_some(),
        closed_at: e.closed.as_ref().map(|c| c.at),
        counts,
        items,
        record: record.into_iter().map(|r| r.1).collect(),
        can_close,
        can_move: can_close,
        listed: e.listing.is_some(),
        recap_published: e.recap.is_some(),
        can_run: runs_event(state, e, me),
    })
}

/// A contract answer: JSON that no cache keeps, because what it says depends on who asked.
fn app_json<T: Serialize>(v: &T) -> axum::response::Response {
    use axum::response::IntoResponse;
    ([(axum::http::header::CACHE_CONTROL, "no-store")], Json(v)).into_response()
}

/// `GET /app/v1/events/:event_id`: where one event stands, for the person asking.
///
/// surface: app_event   act: none (a read of one event by a chapter person)
/// S: low/reversible [construct: no write]
/// R: n/a (the public listener; reachability grants nothing)
/// W: pass [construct: viewer_of (the link's HMAC), then `knows` re-read on this call]. Discloses
///    what F0b §5 says every chapter person may read: the items, who holds each, and where each
///    stands. A visitor gets 404, the same answer as for an event that doesn't exist.
/// O: n/a   A: n/a (read)   V: n/a
/// verdict: PASS
pub(crate) async fn app_event(
    State(s): State<RestState>, Path(event_id): Path<String>, headers: axum::http::HeaderMap,
) -> Result<axum::response::Response, ApiError> {
    let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
    let viewer = viewer_of(&s, &state, &headers)?;
    let book = load_book(&s).unwrap_or_default();
    event_view(&state, &book, &event_id, &viewer, Utc::now())
        .map(|v| app_json(&v))
        .ok_or_else(|| ApiError::not_found("that event isn't here"))
}

// ---------------------------------------------------------------------------------------------
// The public chapter: what a visitor reads. No person is named anywhere in it.
// ---------------------------------------------------------------------------------------------

/// One event as the front page tells it. `when` and `where` are the chapter's own words;
/// `date` and `starts_at` are set when those words read as one date (and a start time).
#[derive(Clone, Debug, Serialize)]
pub(crate) struct PublicEvent {
    /// A name for this entry that stays the same while its title and date do, so a client can
    /// link to it. It names the entry's words, not a record: change the words and it changes.
    pub id: String,
    pub title: String,
    pub when: String,
    #[serde(rename = "where")]
    pub place: String,
    pub note: String,
    pub link: String,
    /// A street address, when the chapter gave one.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub address: String,
    /// A picture for a card, when the chapter gave one.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub image_url: String,
    /// One of the chapter's own events that a lead put on the front door: its `id` is the
    /// event's own and stays the same, and its moment is exact. Otherwise it is an entry the
    /// front page's maintainer wrote, in words.
    pub listed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub date: Option<chrono::NaiveDate>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub starts_at: Option<DateTime<Utc>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ends_at: Option<DateTime<Utc>>,
}

fn public_event(e: &cp::PageEvent, today: chrono::NaiveDate, toward: front_text::Toward) -> PublicEvent {
    let when = front_text::parse_when(&e.when, today, toward);
    let at = |t: Option<chrono::NaiveTime>| {
        use chrono::TimeZone;
        let w = when?;
        chapter_offset().from_local_datetime(&w.date.and_time(t?)).single().map(|d| d.with_timezone(&Utc))
    };
    let id = {
        use sha2::Digest;
        let mut h = sha2::Sha256::new();
        h.update(e.title.as_bytes());
        h.update([0]);
        h.update(e.when.as_bytes());
        hex::encode(&h.finalize()[..8])
    };
    PublicEvent {
        id,
        title: e.title.clone(), when: e.when.clone(), place: e.place.clone(), note: e.note.clone(),
        link: e.link.clone(),
        address: String::new(),
        image_url: String::new(),
        listed: false,
        date: when.map(|w| w.date),
        starts_at: at(when.and_then(|w| w.start)),
        ends_at: at(when.and_then(|w| w.end)),
    }
}

/// One of the chapter's own listed events, as a public entry. Its `when` is written the way the
/// front page reads dates, so the hub's own page and any other client show the same moment.
fn listed_public_event(l: &ListedEvent) -> PublicEvent {
    let local = l.event.starts_at.with_timezone(&chapter_offset());
    PublicEvent {
        id: l.event.event_id.clone(),
        title: l.event.title.clone(),
        when: local.format("%B %-d %Y at %H:%M").to_string(),
        place: l.details.place.clone(),
        note: l.details.summary.clone(),
        link: l.details.url.clone(),
        address: l.details.address.clone(),
        image_url: l.details.image_url.clone(),
        listed: true,
        date: Some(local.date_naive()),
        starts_at: Some(l.event.starts_at),
        ends_at: None,
    }
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct PublicWay {
    pub title: String,
    pub text: String,
    pub link: String,
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct PublicLink {
    pub label: String,
    pub url: String,
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum PageState {
    Published,
    NotPublished,
    /// The published words can't be read right now. Show "being updated", never placeholders.
    BeingUpdated,
}

/// What anyone may read about the chapter (§4.6 `GET /app/v1/chapter`).
#[derive(Clone, Debug, Serialize)]
pub(crate) struct ChapterView {
    pub name: String,
    /// The hub's time offset from UTC, as "+00:00": the zone every local date here is in.
    pub utc_offset: String,
    pub page: PageState,
    pub headline: String,
    pub story: String,
    /// How many people are in this chapter, as the chapter says it ("2,500+"). May be empty.
    pub members: String,
    pub upcoming: Vec<PublicEvent>,
    pub recent: Vec<PublicEvent>,
    pub ways_in: Vec<PublicWay>,
    /// An email address or an https link. May be empty.
    pub contact: String,
    pub links: Vec<PublicLink>,
    /// What the chapter has written up about past events, newest first.
    pub recaps: Vec<RecapView>,
    /// Whether the chapter wants its committees listed on its front page.
    pub show_committees: bool,
    pub committees: Vec<CommitteeView>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<DateTime<Utc>>,
    /// Who last changed the page: a co-lead, a co-lead's assistant, or the host. Never whose.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub updated_by: Option<UpdatedBy>,
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum UpdatedBy {
    CoLead,
    Assistant,
    Host,
}

impl UpdatedBy {
    fn of(via: cp::PageVia) -> Self {
        match via {
            cp::PageVia::Link => UpdatedBy::CoLead,
            cp::PageVia::Maintainer => UpdatedBy::Assistant,
            cp::PageVia::Operator => UpdatedBy::Host,
        }
    }

    pub(crate) fn via(self) -> cp::PageVia {
        match self {
            UpdatedBy::CoLead => cp::PageVia::Link,
            UpdatedBy::Assistant => cp::PageVia::Maintainer,
            UpdatedBy::Host => cp::PageVia::Operator,
        }
    }
}

impl ChapterView {
    /// The front page's content, as this view carries it. The hub's own front page renders from
    /// this, so everything its look needs is in the contract, and nothing else is.
    pub(crate) fn page_content(&self) -> cp::PageContent {
        let ev = |e: &PublicEvent| cp::PageEvent { title: e.title.clone(), when: e.when.clone(),
            place: e.place.clone(), note: e.note.clone(), link: e.link.clone() };
        cp::PageContent {
            headline: self.headline.clone(),
            story: self.story.clone(),
            next: self.upcoming.iter().map(ev).collect(),
            recent: self.recent.iter().map(ev).collect(),
            ways_in: self.ways_in.iter().map(|w| cp::PageWay { title: w.title.clone(), text: w.text.clone(), link: w.link.clone() }).collect(),
            contact: self.contact.clone(),
            links: self.links.iter().map(|l| cp::PageLink { label: l.label.clone(), url: l.url.clone() }).collect(),
            show_committees: self.show_committees,
            members: self.members.clone(),
        }
    }

    /// Committee names and purposes, as the front page lists them.
    pub(crate) fn committee_lines(&self) -> Vec<(String, String)> {
        self.committees.iter().map(|k| (k.name.clone(), k.purpose.clone())).collect()
    }
}

pub(crate) fn chapter_view(
    hub_name: &str, state: &HubState, book: &ContactBook, page: &InForce<cp::PageContent>, front: &FrontFile,
    viewer: &Viewer, today: chrono::NaiveDate, now: DateTime<Utc>,
) -> ChapterView {
    let p = page.live().cloned().unwrap_or_default();
    let show_committees = page.live().map_or(true, |p| p.show_committees);
    ChapterView {
        name: hub_name.to_string(),
        utc_offset: chapter_offset().to_string(),
        page: match page {
            InForce::Live(..) => PageState::Published,
            InForce::Nothing => PageState::NotPublished,
            InForce::Damaged(_) => PageState::BeingUpdated,
        },
        headline: p.headline,
        story: p.story,
        members: p.members,
        // The chapter's own listed events first, then what the page's maintainer wrote.
        upcoming: listed_events(state, front, now).iter().map(listed_public_event)
            .chain(p.next.iter().map(|e| public_event(e, today, front_text::Toward::Ahead))).collect(),
        recaps: recaps_view(state, front),
        recent: p.recent.iter().map(|e| public_event(e, today, front_text::Toward::Behind)).collect(),
        ways_in: p.ways_in.into_iter().map(|w| PublicWay { title: w.title, text: w.text, link: w.link }).collect(),
        contact: p.contact,
        links: p.links.into_iter().map(|l| PublicLink { label: l.label, url: l.url }).collect(),
        show_committees,
        committees: committees_view(state, book, viewer, now),
        updated_at: page.version().map(|v| v.at),
        updated_by: page.version().map(|v| UpdatedBy::of(v.via)),
    }
}

// ---------------------------------------------------------------------------------------------
// Jobs
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum JobKind {
    /// A step on an event's checklist.
    EventItem,
    /// An email to the chapter that someone has to answer.
    Request,
    /// A to-do a lead added.
    Todo,
    /// A dated commitment in a committee's plan.
    Milestone,
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct EventRef {
    pub id: String,
    pub title: String,
}

/// A job, wherever it is listed: an item's fields, plus what it belongs to.
#[derive(Clone, Debug, Serialize)]
pub(crate) struct JobView {
    #[serde(flatten)]
    pub item: ItemView,
    pub kind: JobKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub event: Option<EventRef>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub committee: Option<CommitteeRef>,
    pub opened_at: DateTime<Utc>,
    /// The job is waiting on the viewer right now.
    pub needs_me: bool,
}

fn job_kind(c: &Commitment) -> JobKind {
    match c.group.as_deref() {
        Some(g) if g.starts_with(ch::EVENT_GROUP_PREFIX) => JobKind::EventItem,
        Some(g) if g.starts_with(ch::REQUEST_GROUP_PREFIX) => JobKind::Request,
        Some(g) if g.starts_with(ch::PLAN_GROUP_PREFIX) => JobKind::Milestone,
        _ => JobKind::Todo,
    }
}

fn job_view(state: &HubState, book: &ContactBook, c: &Commitment, me: &str, now: DateTime<Utc>) -> JobView {
    let kind = job_kind(c);
    let mut item = item_view(state, book, c, Some(me), now);
    // An email's first window is how long its owner has to pick it up, not a date it aims for.
    if kind == JobKind::Request {
        item.target_at = None;
        item.target_day = None;
        item.late = false;
    }
    if kind != JobKind::EventItem {
        item.title = c.title.clone();
    }
    let event = c.group.as_deref().and_then(|g| g.strip_prefix(ch::EVENT_GROUP_PREFIX))
        .and_then(|id| state.chapter.events.get(id))
        .map(|e| EventRef { id: e.event_id.clone(), title: e.title.clone() });
    let committee = ch::committee_of_role(&c.leads_role)
        .map(|id| CommitteeRef { id: id.to_string(), name: committee_name(state, id) });
    JobView { item, kind, event, committee, opened_at: c.opened_at, needs_me: c.is_open() && needs(state, c, me, now) }
}

/// What `GET /app/v1/jobs` may be narrowed by. Every field is optional; with none, the answer is
/// every open job in the chapter.
#[derive(Debug, Default, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct JobsQuery {
    /// `1`: only jobs the viewer owns, backs up, or leads.
    pub mine: Option<String>,
    pub committee: Option<String>,
    pub event: Option<String>,
    /// `1`: finished jobs too.
    pub all: Option<String>,
    /// Only jobs whose date (or, with none, whose opening) is on or after this moment.
    pub from: Option<DateTime<Utc>>,
    /// …and before this one.
    pub to: Option<DateTime<Utc>>,
}

fn flag(v: &Option<String>) -> bool {
    matches!(v.as_deref(), Some("1" | "true" | "yes"))
}

pub(crate) fn jobs_view(state: &HubState, book: &ContactBook, me: &str, q: &JobsQuery, now: DateTime<Utc>) -> Vec<JobView> {
    let role = q.committee.as_deref().map(ch::committee_role);
    let group = q.event.as_deref().map(ch::event_group);
    let mut jobs: Vec<JobView> = state.commitments.values()
        .filter(|c| flag(&q.all) || c.is_open())
        .filter(|c| role.as_deref().map_or(true, |r| c.leads_role == r))
        .filter(|c| group.as_deref().map_or(true, |g| c.group.as_deref() == Some(g)))
        .map(|c| job_view(state, book, c, me, now))
        .filter(|j| !flag(&q.mine) || j.item.mine)
        .filter(|j| {
            let at = j.item.target_at.unwrap_or(j.opened_at);
            q.from.map_or(true, |f| at >= f) && q.to.map_or(true, |t| at < t)
        })
        .collect();
    jobs.sort_by_key(|j| (!j.item.late, j.item.state, j.item.target_at.unwrap_or(j.opened_at)));
    jobs
}

// ---------------------------------------------------------------------------------------------
// Me
// ---------------------------------------------------------------------------------------------

/// Who the hub takes the caller to be, and what needs them (`GET /app/v1/me`).
#[derive(Clone, Debug, Serialize)]
pub(crate) struct MeView {
    pub signed_in: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub person: Option<PersonView>,
    /// What the caller showed the hub (§3.2): `link`, or `session` through a registered app.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub evidence: Option<&'static str>,
    /// The registered app the session was issued to, by the name the operator gave it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub app: Option<String>,
    pub chapter_lead: bool,
    /// Committees the caller leads.
    pub leads: Vec<CommitteeRef>,
    /// Committees the caller is on, led or not.
    pub member_of: Vec<CommitteeRef>,
    /// Waiting on the caller right now.
    pub needs_me: Vec<JobView>,
    /// The caller's other open jobs.
    pub mine: Vec<JobView>,
    /// Open jobs the caller backs up.
    pub backing: Vec<JobView>,
}

pub(crate) fn me_view(state: &HubState, book: &ContactBook, viewer: &Viewer, now: DateTime<Utc>) -> MeView {
    let Some(me) = viewer.party() else {
        return MeView { signed_in: false, person: None, evidence: None, app: None, chapter_lead: false, leads: vec![],
            member_of: vec![], needs_me: vec![], mine: vec![], backing: vec![] };
    };
    let refs = |lead_only: bool| -> Vec<CommitteeRef> {
        let mut v: Vec<CommitteeRef> = state.chapter.live_committees()
            .filter(|k| if lead_only { is_lead_of(state, k, me) } else { committee_people(state, k).iter().any(|p| p.party_id == me) })
            .map(|k| CommitteeRef { id: k.committee_id.clone(), name: k.name.clone() }).collect();
        v.sort_by_key(|c| c.name.to_lowercase());
        v
    };
    let open: Vec<JobView> = open_by_queue(state).into_iter().map(|c| job_view(state, book, c, me, now)).collect();
    let (needs_me, rest): (Vec<JobView>, Vec<JobView>) = open.into_iter().partition(|j| j.needs_me);
    MeView {
        signed_in: true,
        person: Some(PersonView { id: me.to_string(), name: name_by_id(state, book, me) }),
        evidence: Some("link"),
        app: None,
        chapter_lead: is_chapter_lead(state, me),
        leads: refs(true),
        member_of: refs(false),
        needs_me,
        mine: rest.iter().filter(|j| j.item.owner.id == me).cloned().collect(),
        backing: rest.iter().filter(|j| j.item.backup.id == me && j.item.owner.id != me).cloned().collect(),
    }
}

// ---------------------------------------------------------------------------------------------
// Committees, events, people
// ---------------------------------------------------------------------------------------------

/// A committee. A visitor gets its name and purpose. A chapter person also gets who is on it and
/// where its work stands (F0b §5).
#[derive(Clone, Debug, Serialize)]
pub(crate) struct CommitteeView {
    pub id: String,
    pub name: String,
    pub purpose: String,
    /// The quarter the goal is for, like "2027-Q1": the current one.
    pub period: String,
    /// The committee's goal for this quarter, if it has set one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub goal: Option<String>,
    /// What the committee is asking for. A visitor sees the public ones.
    pub needs: Vec<NeedView>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub people: Option<CommitteePeople>,
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct CommitteePeople {
    /// This committee answers the chapter's email.
    pub answers_email: bool,
    pub leads: Vec<PersonView>,
    /// Everyone else on it.
    pub members: Vec<PersonView>,
    pub open_jobs: usize,
    /// Open jobs past their date.
    pub late: Vec<JobView>,
    /// The plan's open milestones, soonest first.
    pub milestones: Vec<JobView>,
    /// The caller leads this committee (or the chapter) and may change its plan and needs.
    pub can_edit: bool,
}

pub(crate) fn committee_view(state: &HubState, book: &ContactBook, k: &Committee, viewer: &Viewer, now: DateTime<Utc>) -> CommitteeView {
    let people = viewer.party().map(|me| {
        let jobs = jobs_view(state, book, me, &JobsQuery { committee: Some(k.committee_id.clone()), ..Default::default() }, now);
        CommitteePeople {
            answers_email: k.inbox,
            leads: k.leads.iter().map(|p| person(state, book, p)).collect(),
            members: k.members.iter().map(|p| canonical(state, p))
                .filter(|p| !is_lead_of(state, k, &p.party_id)).map(|p| person(state, book, &p)).collect(),
            open_jobs: jobs.len(),
            late: jobs.into_iter().filter(|j| j.item.late).collect(),
            milestones: open_milestones(state, &k.committee_id).into_iter().map(|c| job_view(state, book, c, me, now)).collect(),
            can_edit: is_lead_of(state, k, me) || is_chapter_lead(state, me),
        }
    });
    let period = current_period(now);
    CommitteeView {
        id: k.committee_id.clone(), name: k.name.clone(), purpose: k.purpose.clone(),
        goal: plan_view(state, &k.committee_id, &period).map(|p| p.goal),
        period,
        needs: needs_view(state, book, k, viewer),
        people,
    }
}

/// Live committees by name. A visitor doesn't see the committee that answers the chapter's
/// email: it is how the chapter works, not a team to join (front page PRD §6).
pub(crate) fn committees_view(state: &HubState, book: &ContactBook, viewer: &Viewer, now: DateTime<Utc>) -> Vec<CommitteeView> {
    let mut v: Vec<&Committee> = state.chapter.live_committees()
        .filter(|k| viewer.party().is_some() || !k.inbox).collect();
    v.sort_by_key(|k| k.name.to_lowercase());
    v.into_iter().map(|k| committee_view(state, book, k, viewer, now)).collect()
}

/// One event in a list: what it is and how far along.
#[derive(Clone, Debug, Serialize)]
pub(crate) struct EventSummary {
    pub event_id: String,
    pub title: String,
    pub starts_at: DateTime<Utc>,
    pub starts_local: String,
    pub committee: CommitteeRef,
    pub owner: PersonView,
    pub backup: PersonView,
    pub closed: bool,
    pub counts: EventCounts,
}

/// Open events soonest first, then those closed in the last 30 days. A visitor gets none: no
/// event is public until a lead lists it (§4.3).
pub(crate) fn events_view(state: &HubState, book: &ContactBook, viewer: &Viewer, now: DateTime<Utc>) -> Vec<EventSummary> {
    if viewer.party().is_none() {
        return Vec::new();
    }
    let mut events: Vec<&ch::ChapterEvent> = state.chapter.events.values()
        .filter(|e| e.closed.is_none() || e.starts_at > now - chrono::Duration::days(30)).collect();
    events.sort_by_key(|e| (e.closed.is_some(), e.starts_at));
    events.into_iter().filter_map(|e| event_view(state, book, &e.event_id, viewer, now)).map(|v| EventSummary {
        event_id: v.event_id, title: v.title, starts_at: v.starts_at, starts_local: v.starts_local,
        committee: v.committee, owner: v.owner, backup: v.backup, closed: v.closed, counts: v.counts,
    }).collect()
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct Membership {
    pub id: String,
    pub name: String,
    pub lead: bool,
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct PersonRow {
    pub id: String,
    pub name: String,
    pub committees: Vec<Membership>,
}

/// The roster F0b §5 discloses to every chapter person: who is in the chapter and on what.
pub(crate) fn people_view(state: &HubState, book: &ContactBook) -> Vec<PersonRow> {
    let mut rows: Vec<PersonRow> = chapter_people(state).into_iter().map(|p| {
        let mut committees: Vec<Membership> = state.chapter.live_committees()
            .filter(|k| committee_people(state, k).iter().any(|q| q.party_id == p.party_id))
            .map(|k| Membership { id: k.committee_id.clone(), name: k.name.clone(), lead: is_lead_of(state, k, &p.party_id) })
            .collect();
        committees.sort_by_key(|m| m.name.to_lowercase());
        PersonRow { name: name_of(state, book, &p), id: p.party_id, committees }
    }).collect();
    rows.sort_by_key(|r| r.name.to_lowercase());
    rows
}

// ---------------------------------------------------------------------------------------------
// Routes
// ---------------------------------------------------------------------------------------------

/// What every read route needs: the projected state, the contact book, and who is asking.
async fn asking(s: &RestState, headers: &axum::http::HeaderMap) -> Result<(HubState, ContactBook, Viewer), ApiError> {
    let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
    let viewer = viewer_of(s, &state, headers)?;
    Ok((state, load_book(s).unwrap_or_default(), viewer))
}

/// A read that is the caller's own business (their addresses, preferences, what waits for them):
/// never an agent's in a seat, which acts for the role and not for its backup.
pub(crate) async fn not_in_a_seat(s: &RestState, headers: &axum::http::HeaderMap) -> Result<(), ApiError> {
    let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
    if caller_of(s, &state, headers)?.seat.is_some() {
        return Err(ApiError { status: StatusCode::FORBIDDEN,
            message: "an agent in a role can't read that: it belongs to its backup, not to the role".into() });
    }
    Ok(())
}

/// A route only a chapter person may read. A visitor is told to sign in; nothing is disclosed.
fn signed_in(viewer: &Viewer) -> Result<&str, ApiError> {
    viewer.party().ok_or_else(|| ApiError::unauthorized("sign in to see this"))
}

/// `GET /app/v1/chapter`: the public chapter. With a chapter person's credential the committees
/// carry their people too.
///
/// surface: app_chapter   act: none (a read)
/// S: low/reversible [construct: no write]   R: n/a
/// W: pass [construct: chapter_view; a visitor's answer is the published front page's own
///    content plus committee names and purposes, and names no person]
/// O: n/a   A: n/a (read)   V: n/a
/// verdict: PASS
pub(crate) async fn app_chapter(State(s): State<RestState>, headers: axum::http::HeaderMap) -> Result<axum::response::Response, ApiError> {
    let (state, book, viewer) = asking(&s, &headers).await?;
    let file = read_page_file(&s.paths.root);
    let page = current_page(&state, file.as_ref());
    let now = Utc::now();
    Ok(app_json(&chapter_view(&s.hub_name, &state, &book, &page, &load_front(&s.paths.root)?, &viewer,
        now.with_timezone(&chapter_offset()).date_naive(), now)))
}

/// `GET /app/v1/me`: who the hub takes the caller to be, and what needs them. A visitor gets
/// `signed_in: false`, so a client can ask this first without handling an error.
pub(crate) async fn app_me(State(s): State<RestState>, headers: axum::http::HeaderMap) -> Result<axum::response::Response, ApiError> {
    let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
    let caller = caller_of(&s, &state, &headers)?;
    let book = load_book(&s).unwrap_or_default();
    // An agent in a seat is told its seat, not its backup's own business.
    if let Some(id) = &caller.seat {
        let now = Utc::now();
        return Ok(app_json(&my_seat_view(&state, &book, live_seat(&state, id, now)?, now)));
    }
    let mut me = me_view(&state, &book, &caller.viewer, Utc::now());
    me.evidence = caller.evidence.map(|e| e.via.evidence());
    me.app = caller.client_id.as_deref().and_then(|id| state.chapter.live_client(id)).map(|c| c.name.clone());
    Ok(app_json(&me))
}

/// `GET /app/v1/committees`: by role, as [`CommitteeView`].
pub(crate) async fn app_committees(State(s): State<RestState>, headers: axum::http::HeaderMap) -> Result<axum::response::Response, ApiError> {
    let (state, book, viewer) = asking(&s, &headers).await?;
    Ok(app_json(&committees_view(&state, &book, &viewer, Utc::now())))
}

/// `GET /app/v1/committees/:id`. The committee that answers the chapter's email is not there for
/// a visitor, the same answer as for one that doesn't exist.
pub(crate) async fn app_committee(
    State(s): State<RestState>, Path(id): Path<String>, headers: axum::http::HeaderMap,
) -> Result<axum::response::Response, ApiError> {
    let (state, book, viewer) = asking(&s, &headers).await?;
    state.chapter.committees.get(&id)
        .filter(|k| !k.retired && (viewer.party().is_some() || !k.inbox))
        .map(|k| app_json(&committee_view(&state, &book, k, &viewer, Utc::now())))
        .ok_or_else(|| ApiError::not_found("that committee isn't here"))
}

/// `GET /app/v1/events`: the chapter's events, for a chapter person. A visitor gets an empty list.
pub(crate) async fn app_events(State(s): State<RestState>, headers: axum::http::HeaderMap) -> Result<axum::response::Response, ApiError> {
    let (state, book, viewer) = asking(&s, &headers).await?;
    Ok(app_json(&events_view(&state, &book, &viewer, Utc::now())))
}

/// `GET /app/v1/jobs`: jobs with their people, dates and state. This is a timeline's data.
///
/// surface: app_jobs   act: none (a read by a chapter person)
/// S: low/reversible [construct: no write]   R: n/a
/// W: pass [construct: signed_in; discloses job titles and holders, which F0b §5 gives every
///    chapter person. An email's sender, address and text are not in a job and are not here.]
/// O: n/a   A: n/a (read)   V: n/a
/// verdict: PASS
pub(crate) async fn app_jobs(
    State(s): State<RestState>, Query(q): Query<JobsQuery>, headers: axum::http::HeaderMap,
) -> Result<axum::response::Response, ApiError> {
    let (state, book, viewer) = asking(&s, &headers).await?;
    let me = signed_in(&viewer)?;
    Ok(app_json(&jobs_view(&state, &book, me, &q, Utc::now())))
}

/// `GET /app/v1/people`: the roster, for a chapter person. Names only: no address is in any
/// answer of this contract.
pub(crate) async fn app_people(State(s): State<RestState>, headers: axum::http::HeaderMap) -> Result<axum::response::Response, ApiError> {
    let (state, book, viewer) = asking(&s, &headers).await?;
    signed_in(&viewer)?;
    Ok(app_json(&people_view(&state, &book)))
}

/// `GET /app/v1/me/addresses`: the caller's own addresses (R9). Never anyone else's: a person's
/// addresses are theirs (R3), and chapter leads see them only in the roster admin.
pub(crate) async fn app_addresses(State(s): State<RestState>, headers: axum::http::HeaderMap) -> Result<axum::response::Response, ApiError> {
    not_in_a_seat(&s, &headers).await?;
    let (state, book, viewer) = asking(&s, &headers).await?;
    let me = signed_in(&viewer)?;
    Ok(app_json(&my_addresses(&state, &book, me)))
}

/// `GET /app/v1/checklist`: the chapter's event checklist, for a chapter person. `custom` says
/// whether the chapter's leads set it or it is the hub's built-in one.
pub(crate) async fn app_checklist(State(s): State<RestState>, headers: axum::http::HeaderMap) -> Result<axum::response::Response, ApiError> {
    let (state, _book, viewer) = asking(&s, &headers).await?;
    signed_in(&viewer)?;
    Ok(app_json(&serde_json::json!({ "steps": checklist_steps(&state), "custom": state.chapter.checklist.is_some() })))
}

/// `GET /app/v1/openapi.json`: the contract, for a generator or an agent to read.
pub(crate) async fn app_openapi() -> axum::response::Response {
    use axum::response::IntoResponse;
    ([(axum::http::header::CACHE_CONTROL, "public, max-age=300")], Json(openapi())).into_response()
}

/// The routes of the contract, as OpenAPI names them. The router and the description are both
/// checked against this list (see the tests), so a route can't ship undescribed.
pub(crate) const APP_ROUTES: [(&str, &str, &str); 15] = [
    ("/app/v1/openapi.json", "Contract", "This description."),
    ("/app/v1/chapter", "Chapter", "The public chapter: front page content, events, committees."),
    ("/app/v1/me", "Me", "Who the hub takes the caller to be, their roles, and what needs them."),
    ("/app/v1/committees", "Committees", "Committees. Chapter people also get who is on each and what is late."),
    ("/app/v1/committees/{id}", "Committee", "One committee."),
    ("/app/v1/events", "Events", "The chapter's events and how far along each is. Chapter people only; a visitor gets none."),
    ("/app/v1/events/{event_id}", "Event", "Where one event stands: every item with its owner, backup, date and state."),
    ("/app/v1/jobs", "Jobs", "Jobs with people, dates and state. Chapter people only."),
    ("/app/v1/people", "People", "The roster. Chapter people only."),
    ("/app/v1/proposals", "Proposals", "What is waiting for a second person: what the caller asked for, and what they can confirm."),
    ("/app/v1/prefs", "Prefs", "How, and about what, the chapter reaches the caller."),
    ("/app/v1/checklist", "Checklist", "The chapter's event checklist: the one its leads set, or the built-in one. Chapter people only."),
    ("/app/v1/me/addresses", "MyAddresses", "The caller's own email addresses: the primary, where mail goes, and the extra ones \
        that also sign them in. Only ever the caller's."),
    ("/app/v1/agent-seats", "AgentSeats", "AI agents in roles: each seat's role, agent, term, human backup and what it did, \
        and the roles the caller may give an agent (GrantAgentSeat). Narrow with role, committee_id; all=1 for ended seats. \
        Chapter people only."),
    ("/app/v1/agent-seat", "MyAgentSeat", "For an agent signed in with its seat's key: what role it is in, what that \
        reaches, and what it can never do. Anyone else: 404."),
];

fn openapi() -> serde_json::Value {
    use serde_json::json;
    let r = |name: &str| json!({ "$ref": format!("#/components/schemas/{name}") });
    let list = |name: &str| json!({ "type": "array", "items": r(name) });
    let s = || json!({ "type": "string" });
    let b = || json!({ "type": "boolean" });
    let n = || json!({ "type": "integer", "minimum": 0 });
    let t = || json!({ "type": "string", "format": "date-time" });
    let obj = |required: &[&str], props: serde_json::Value| json!({ "type": "object", "required": required, "properties": props });
    let answers: std::collections::BTreeMap<&str, serde_json::Value> = [
        ("/app/v1/openapi.json", json!({ "type": "object" })),
        ("/app/v1/chapter", r("Chapter")),
        ("/app/v1/me", r("Me")),
        ("/app/v1/committees", list("Committee")),
        ("/app/v1/committees/{id}", r("Committee")),
        ("/app/v1/events", list("EventSummary")),
        ("/app/v1/events/{event_id}", r("Event")),
        ("/app/v1/jobs", list("Job")),
        ("/app/v1/people", list("PersonRow")),
        ("/app/v1/proposals", list("Waiting")),
        ("/app/v1/prefs", r("Prefs")),
        ("/app/v1/checklist", r("Checklist")),
        ("/app/v1/me/addresses", r("Addresses")),
        ("/app/v1/agent-seats", r("AgentSeats")),
        ("/app/v1/agent-seat", r("MyAgentSeat")),
    ].into_iter().collect();
    let refusal = |what: &str| json!({ "description": what,
        "content": { "application/json": { "schema": r("Refusal") } } });
    let mut paths = serde_json::Map::new();
    for (path, id, summary) in APP_ROUTES {
        let mut params: Vec<serde_json::Value> = path.split('/').filter_map(|seg| seg.strip_prefix('{')?.strip_suffix('}'))
            .map(|p| json!({ "name": p, "in": "path", "required": true, "schema": s() })).collect();
        if path == "/app/v1/jobs" {
            for (p, what, schema) in [
                ("mine", "1: only jobs the caller owns, backs up or leads", s()),
                ("committee", "only this committee's jobs", s()),
                ("event", "only this event's items", s()),
                ("all", "1: finished jobs too", s()),
                ("from", "only jobs dated on or after this moment", t()),
                ("to", "only jobs dated before this moment", t()),
            ] {
                params.push(json!({ "name": p, "in": "query", "required": false, "description": what, "schema": schema }));
            }
        }
        if path == "/app/v1/agent-seats" {
            for (p, what) in [
                ("role", "only seats in this kind of role: chapter_lead, intake, committee_member, committee_lead"),
                ("committee_id", "only seats in this committee's roles"),
                ("all", "1: ended seats too"),
            ] {
                params.push(json!({ "name": p, "in": "query", "required": false, "description": what, "schema": s() }));
            }
        }
        let mut responses = serde_json::Map::new();
        responses.insert("200".into(), json!({ "description": "OK",
            "content": { "application/json": { "schema": answers[path] } } }));
        if path != "/app/v1/openapi.json" {
            responses.insert("401".into(), refusal("The credential sent isn't accepted, or this needs a signed-in chapter person."));
        }
        if path.contains('{') {
            responses.insert("404".into(), refusal("Not there, or not there for this caller."));
        }
        paths.insert(path.to_string(), json!({ "get": {
            "operationId": format!("get{id}"), "summary": summary, "parameters": params, "responses": responses,
            "security": [{}, { "bearer": [] }],
        } }));
    }
    // The writes: each takes a body (or none) and answers recorded, waiting or refused.
    for (path, id, summary, body) in APP_WRITES {
        let params: Vec<serde_json::Value> = path.split('/').filter_map(|seg| seg.strip_prefix('{')?.strip_suffix('}'))
            .map(|p| json!({ "name": p, "in": "path", "required": true, "schema": s() })).collect();
        let answer = |what: &str| json!({ "description": what, "content": { "application/json": { "schema": r("WriteAnswer") } } });
        let mut op = json!({
            "operationId": format!("post{id}"), "summary": summary, "parameters": params,
            "security": [{ "bearer": [] }],
            "responses": {
                "200": answer("Recorded."),
                "202": answer("Waiting for a second person."),
                "401": answer("Refused: sign in, or the credential isn't accepted."),
                "403": answer("Refused: not yours to do, or the chapter's rules don't allow it."),
                "409": answer("Refused: it can't be done now (already done, closed, or changed)."),
            },
        });
        if !body.is_empty() {
            op["requestBody"] = json!({ "required": body != "SkipBody", "content": { "application/json": { "schema": r(body) } } });
        }
        op["parameters"].as_array_mut().expect("parameters").push(json!({ "name": "Idempotency-Key", "in": "header",
            "required": false, "schema": s(), "description": "A repeat with the same key returns the first answer and records nothing new." }));
        if path == REPORTS_PATH {
            describe_report_route(&mut op, &answer);
        }
        let entry = paths.entry(path.to_string()).or_insert_with(|| json!({}));
        entry["post"] = op;
    }
    let person = obj(&["id", "name"], json!({ "id": s(), "name": s() }));
    let committee_ref = obj(&["id", "name"], json!({ "id": s(), "name": s() }));
    let counts = obj(&["late", "on_track", "done", "total"], json!({ "late": n(), "on_track": n(), "done": n(), "total": n() }));
    let state = json!({ "type": "string", "enum": ["with_leads", "with_backup", "on_track", "done", "closed", "missed", "skipped"],
        "description": "Where the job stands. with_backup and with_leads mean the people before went quiet. skipped: a \
        skippable step, closed without doing it." });
    let item_props = json!({
        "job_id": s(), "title": s(), "owner": r("Person"), "backup": r("Person"),
        "target_at": t(), "target_day": { "type": "string", "description": "target_at in the chapter's own time, as people read it" },
        "state": r("JobState"), "late": { "type": "boolean", "description": "Past its date and not done." },
        "handed_on": b(), "mine": { "type": "boolean", "description": "The caller is its owner, its backup, or a lead of its committee." },
        "done_at": t(),
        "skippable": { "type": "boolean", "description": "Open, and its checklist step may be skipped: POST /app/v1/jobs/{job_id}/skip." },
    });
    let item_required = ["job_id", "title", "owner", "backup", "state", "late", "handed_on", "mine"];
    let mut job_props = item_props.clone();
    for (k, v) in [
        ("kind", json!({ "type": "string", "enum": ["event_item", "request", "todo", "milestone"] })),
        ("event", obj(&["id", "title"], json!({ "id": s(), "title": s() }))),
        ("committee", r("CommitteeRef")), ("opened_at", t()),
        ("needs_me", json!({ "type": "boolean", "description": "Waiting on the caller right now." })),
    ] {
        job_props[k] = v;
    }
    let mut job_required = item_required.to_vec();
    job_required.extend(["kind", "opened_at", "needs_me"]);
    let public_event = obj(&["id", "title", "when", "where", "note", "link", "listed"], json!({
        "address": s(), "image_url": s(),
        "listed": { "type": "boolean", "description": "One of the chapter's own events: its id and moment are exact." },
        "id": { "type": "string", "description": "Stable while the entry's title and date are." }, "title": s(), "when": { "type": "string", "description": "The chapter's own words." }, "where": s(), "note": s(),
        "link": s(), "date": { "type": "string", "format": "date" }, "starts_at": t(), "ends_at": t(),
    }));
    let event_summary_props = json!({
        "event_id": s(), "title": s(), "starts_at": t(), "starts_local": s(), "committee": r("CommitteeRef"),
        "owner": r("Person"), "backup": r("Person"), "closed": b(), "counts": r("EventCounts"),
    });
    let event_summary_required = ["event_id", "title", "starts_at", "starts_local", "committee", "owner", "backup", "closed", "counts"];
    let mut event_props = event_summary_props.clone();
    for (k, v) in [
        ("closed_at", t()), ("items", list("Item")),
        ("record", json!({ "type": "array", "items": s(), "description": "What happened, in order, in plain words." })),
        ("can_close", b()), ("can_move", b()), ("listed", b()), ("recap_published", b()),
        ("can_run", json!({ "type": "boolean", "description": "The caller may list it and write its recap." })),
    ] {
        event_props[k] = v;
    }
    let mut event_required = event_summary_required.to_vec();
    event_required.extend(["items", "record", "can_close", "can_move", "listed", "recap_published", "can_run"]);
    let mut doc = json!({
        "openapi": "3.1.0",
        "info": {
            "title": "Chapter hub: client contract",
            "version": "1.0.0",
            "description": "Plain app data for any front end. What a call returns depends on who is asking: \
                with no credential, the public view; with a person's credential, that person's view. \
                There is no parameter that asks for more.",
        },
        "paths": paths,
        "components": {
            "securitySchemes": { "bearer": { "type": "http", "scheme": "bearer",
                "description": "A session from the hub's sign-in tool (/.well-known/oauth-authorization-server), \
                    or a person's chapter link token. Leave it out to read as a visitor." },
                "clientId": { "type": "apiKey", "in": "header", "name": CLIENT_ID_HEADER,
                    "description": "Reports only: the client_id the operator registered." },
                "clientSignature": { "type": "apiKey", "in": "header", "name": CLIENT_SIGNATURE_HEADER,
                    "description": "Reports only: the client's Ed25519 signature, 128 hex digits, over four lines each ended by a \
                        newline: 'web4-hub client report v1', the hub's id, the client_id, and the SHA-256 of the request body \
                        exactly as sent (64 lowercase hex digits)." } },
            "schemas": {
                "Refusal": obj(&["error"], json!({ "error": { "type": "string", "description": "Why, in plain words." } })),
                "Person": person, "CommitteeRef": committee_ref, "EventCounts": counts, "JobState": state,
                "Item": obj(&item_required, item_props),
                "Job": obj(&job_required, job_props),
                "PublicEvent": public_event,
                "Chapter": obj(&["name", "utc_offset", "page", "headline", "story", "members", "upcoming", "recent", "ways_in", "contact", "links", "recaps", "show_committees", "committees"], json!({
                    "recaps": list("Recap"),
                    "name": s(), "utc_offset": s(),
                    "page": { "type": "string", "enum": ["published", "not_published", "being_updated"] },
                    "headline": s(), "story": s(), "members": s(),
                    "upcoming": list("PublicEvent"), "recent": list("PublicEvent"),
                    "ways_in": { "type": "array", "items": obj(&["title", "text", "link"], json!({ "title": s(), "text": s(), "link": s() })) },
                    "contact": s(),
                    "links": { "type": "array", "items": obj(&["label", "url"], json!({ "label": s(), "url": s() })) },
                    "show_committees": b(), "committees": list("Committee"), "updated_at": t(),
                    "updated_by": { "type": "string", "enum": ["co_lead", "assistant", "host"] },
                })),
                "Committee": obj(&["id", "name", "purpose", "period", "needs"], json!({
                    "id": s(), "name": s(), "purpose": s(),
                    "period": { "type": "string", "description": "The quarter the goal is for, like 2027-Q1." },
                    "goal": { "type": "string", "description": "The committee's goal for this quarter, if set." },
                    "needs": list("Need"),
                    "people": obj(&["answers_email", "leads", "members", "open_jobs", "late", "milestones", "can_edit"], json!({
                        "answers_email": b(), "leads": list("Person"), "members": list("Person"),
                        "open_jobs": n(), "late": list("Job"), "milestones": list("Job"),
                        "can_edit": { "type": "boolean", "description": "The caller may change this committee's plan and needs." },
                    })),
                })),
                "Recap": obj(&["event_id", "title", "starts_at", "day", "text", "attended", "published_at"], json!({
                    "event_id": s(), "title": s(), "starts_at": t(),
                    "day": { "type": "string", "description": "The day it happened, in the chapter's own time." },
                    "text": s(), "attended": { "type": "string", "description": "How many came, as the chapter says it. May be empty." },
                    "published_at": t(),
                })),
                "Need": obj(&["need_id", "text", "public", "posted_at", "offered", "can_close"], json!({
                    "need_id": s(), "text": s(), "public": b(), "posted_at": t(),
                    "offered": { "type": "boolean", "description": "The caller has offered to help." },
                    "offers": { "type": "array", "items": r("Person"), "description": "Who offered. Only the committee's leads are told." },
                    "can_close": b(),
                })),
                "EventSummary": obj(&event_summary_required, event_summary_props),
                "Event": obj(&event_required, event_props),
                "Me": obj(&["signed_in", "chapter_lead", "leads", "member_of", "needs_me", "mine", "backing"], json!({
                    "signed_in": b(), "person": r("Person"),
                    "evidence": { "type": "string", "enum": ["link", "agent_link", "session", "member_act"],
                        "description": "What the caller showed the hub." },
                    "app": { "type": "string", "description": "The registered app a session was issued to." },
                    "chapter_lead": b(), "leads": list("CommitteeRef"), "member_of": list("CommitteeRef"),
                    "needs_me": list("Job"), "mine": list("Job"), "backing": list("Job"),
                })),
                "Waiting": obj(&["proposal_id", "summary", "asked_by", "waiting_since", "expires_at", "mine", "can_confirm", "can_discard"], json!({
                    "proposal_id": s(),
                    "summary": { "type": "string", "description": "What would happen, in plain words." },
                    "asked_by": r("Person"), "waiting_since": t(), "expires_at": t(),
                    "mine": { "type": "boolean", "description": "The caller asked for it." },
                    "can_confirm": b(), "can_discard": b(),
                    "checklist": { "type": "array", "items": r("ChecklistStep"),
                        "description": "For a waiting checklist: every step it would set, in order, exactly as it would be recorded." },
                })),
                "PersonRow": obj(&["id", "name", "committees"], json!({
                    "id": s(), "name": s(),
                    "committees": { "type": "array", "items": obj(&["id", "name", "lead"], json!({ "id": s(), "name": s(), "lead": b() })) },
                })),
            },
        },
    });
    let schemas = doc["components"]["schemas"].as_object_mut().expect("schemas");
    for (name, schema) in write_schemas().as_object().expect("write schemas") {
        schemas.insert(name.clone(), schema.clone());
    }
    for (name, schema) in seat_schemas().as_object().expect("seat schemas") {
        schemas.insert(name.clone(), schema.clone());
    }
    doc
}

/// The schemas of the seat reads (`agent_seats`).
fn seat_schemas() -> serde_json::Value {
    use serde_json::json;
    let r = |name: &str| json!({ "$ref": format!("#/components/schemas/{name}") });
    let s = || json!({ "type": "string" });
    let b = || json!({ "type": "boolean" });
    let t = || json!({ "type": "string", "format": "date-time" });
    let agent = json!({ "type": "object", "required": ["agent_id", "label"], "properties": { "agent_id": s(), "label": s() } });
    json!({
        "AgentSeat": { "type": "object", "required": ["seat_id", "role", "role_name", "agent", "ends_at", "ends_day", "backup",
            "granted_by", "granted_at", "state", "acts", "can_end", "can_confirm", "can_rekey"], "properties": {
            "seat_id": s(), "role": r("SeatRole"), "role_name": s(), "agent": agent,
            "ends_at": t(), "ends_day": { "type": "string", "description": "ends_at in the chapter's own time." },
            "backup": r("Person"), "granted_by": r("Person"),
            "granted_by_agent": { "type": "object", "description": "The agent that granted it, when one did.",
                "properties": { "agent_id": s(), "label": s() } },
            "granted_at": t(), "confirmed_by": r("Person"),
            "state": { "type": "string", "enum": ["active", "waiting", "ended"],
                "description": "waiting: a chapter lead's seat that a second human lead hasn't confirmed." },
            "ended": { "type": "object", "properties": {
                "how": { "type": "string", "enum": ["ended", "handed_back", "term_ended", "lapsed"] },
                "at": t(), "by": r("Person") } },
            "acts": { "type": "array", "description": "What the agent did in this seat, latest last.",
                "items": { "type": "object", "required": ["operation", "at"], "properties": {
                    "operation": s(), "record_index": { "type": "integer" }, "proposal_id": s(), "at": t() } } },
            "can_end": b(), "can_confirm": b(), "can_rekey": b(),
        } },
        "AgentSeats": { "type": "object", "required": ["seats", "can_grant", "max_term_days", "default_term_days"], "properties": {
            "seats": { "type": "array", "items": r("AgentSeat") },
            "can_grant": { "type": "array", "description": "Roles the caller may give an agent, with who could back each.",
                "items": { "type": "object", "required": ["role", "role_name", "backups"], "properties": {
                    "role": r("SeatRole"), "role_name": s(),
                    "backups": { "type": "array", "items": r("Person"), "description": "The caller first, when they may." } } } },
            "max_term_days": { "type": "integer" }, "default_term_days": { "type": "integer" },
        } },
        "MyAgentSeat": { "type": "object", "required": ["agent_seat", "reach", "limits"], "properties": {
            "agent_seat": r("AgentSeat"), "reach": s(), "limits": { "type": "array", "items": s() },
        } },
    })
}


#[cfg(test)]
mod tests {
    use super::*;
    use crate::rest::channel_e2e_tests::fresh_rest_state;

    async fn contact(s: &RestState, name: &str) -> PartyRef {
        let v = add_contact(s, ContactBody { name: name.into(),
            address: format!("{}@example.org", name.to_lowercase().replace(' ', ".")) }).await.expect("contact");
        PartyRef { party_id: v["party"]["party_id"].as_str().unwrap().into(), kind: PartyKind::Contact }
    }

    async fn committee(s: &RestState, name: &str, leads: Vec<PartyRef>, members: Vec<PartyRef>) -> String {
        let _serial = COMMITMENT_LOCK.lock().await;
        let id = ch::new_id();
        chapter_witness(s, HubEvent::CommitteeSet { committee_id: id.clone(), name: name.into(), purpose: String::new(),
            leads, members, inbox: false, retired: false, set_by: s.sovereign_lct_id }).await.expect("committee");
        id
    }

    fn state_of(s: &RestState) -> HubState {
        let ledger = s.ledger.try_lock().expect("ledger");
        s.projected(&ledger)
    }

    fn bearer(token: &str) -> axum::http::HeaderMap {
        let mut h = axum::http::HeaderMap::new();
        h.insert(axum::http::header::AUTHORIZATION, format!("Bearer {token}").parse().unwrap());
        h
    }

    async fn body_json(r: axum::response::Response) -> serde_json::Value {
        let bytes = axum::body::to_bytes(r.into_body(), 1 << 20).await.unwrap();
        serde_json::from_slice(&bytes).unwrap()
    }

    /// An event 60 days out with the standard checklist, led by Eve, owned by Al, backed by Sam.
    async fn planned(s: &RestState) -> (String, PartyRef, PartyRef, PartyRef, PartyRef) {
        let (ev, al, sam, out) = (contact(s, "Eve Events").await, contact(s, "Al Owner").await,
            contact(s, "Sam Backup").await, contact(s, "Olu Outside").await);
        let events = committee(s, "Technical Events", vec![ev.clone()], vec![al.clone(), sam.clone()]).await;
        committee(s, "Finance", vec![out.clone()], vec![]).await;
        let date = (Utc::now() + chrono::Duration::days(60)).with_timezone(&chapter_offset()).format("%Y-%m-%d").to_string();
        let _serial = COMMITMENT_LOCK.lock().await;
        let p = plan_event(s, PlanBody { title: "December social".into(), date, time: "18:00".into(),
            committee_id: events, owner: al.party_id.clone(), backup: sam.party_id.clone(), items: None },
            &ev.party_id, AckVia::Link, None, false).await.expect("plan");
        (p["event_id"].as_str().unwrap().to_string(), ev, al, sam, out)
    }

    #[tokio::test]
    async fn a_late_item_shows_as_late_and_sorts_first_before_anyone_asks() {
        let (_dir, s) = fresh_rest_state(None).await;
        let (event_id, _ev, al, _sam, _out) = planned(&s).await;
        let state = state_of(&s);
        let book = load_book(&s).unwrap();
        let viewer = Viewer::Person { party_id: al.party_id.clone() };

        // Today nothing is late: every item is on track, in the checklist's own date order.
        let now = Utc::now();
        let v = event_view(&state, &book, &event_id, &viewer, now).expect("view");
        assert_eq!(v.counts.total, DEFAULT_CHECKLIST.len());
        assert_eq!((v.counts.late, v.counts.on_track, v.counts.done), (0, DEFAULT_CHECKLIST.len(), 0));
        assert!(v.items.iter().all(|i| i.state == ItemState::OnTrack && !i.late));
        assert!(v.items.windows(2).all(|w| w[0].target_at <= w[1].target_at), "open items are in date order");
        assert!(v.can_close, "the owner may close");

        // The same record read after the first item's date: that item is late, and it is first.
        // Nobody did anything in between, so "late" is a reading of the dates, not a new entry.
        let first = v.items[0].target_at.expect("a target date");
        let later = event_view(&state, &book, &event_id, &viewer, first + chrono::Duration::hours(1)).expect("view");
        let at = first + chrono::Duration::hours(1);
        assert_eq!(later.counts.late, v.items.iter().filter(|i| i.target_at.is_some_and(|t| t <= at)).count());
        assert!(later.counts.late >= 1);
        assert!(later.items[0].late && later.items[0].target_at == Some(first));
        assert!(later.items.iter().skip(later.counts.late).all(|i| !i.late), "late items come first");
    }

    #[tokio::test]
    async fn the_view_names_each_item_s_people_and_marks_what_is_the_viewer_s() {
        let (_dir, s) = fresh_rest_state(None).await;
        let (event_id, ev, al, sam, out) = planned(&s).await;
        let state = state_of(&s);
        let book = load_book(&s).unwrap();
        let as_seen_by = |p: &PartyRef| event_view(&state, &book, &event_id,
            &Viewer::Person { party_id: p.party_id.clone() }, Utc::now()).expect("view");

        let v = as_seen_by(&al);
        assert_eq!((v.owner.name.as_str(), v.backup.name.as_str()), ("Al Owner", "Sam Backup"));
        assert_eq!(v.committee.name, "Technical Events");
        assert_eq!(v.record.first().map(String::as_str), Some("Eve planned it."));
        // Every item names an owner and a backup, and its title is the item's own words.
        assert!(v.items.iter().all(|i| !i.owner.name.is_empty() && !i.backup.name.is_empty()));
        assert!(v.items.iter().all(|i| !i.title.contains("December social")), "{:?}", v.items);
        assert!(v.items.iter().any(|i| i.mine), "Al owns some of the checklist");

        // The committee's lead has a part in every item (the last step of each ladder).
        assert!(as_seen_by(&ev).items.iter().all(|i| i.mine));
        assert!(as_seen_by(&ev).can_close);
        // Someone on another committee reads the same items, with none of them theirs to act on.
        let other = as_seen_by(&out);
        assert_eq!(other.items.len(), v.items.len());
        assert!(other.items.iter().all(|i| !i.mine) && !other.can_close);
        // The backup may close too.
        assert!(as_seen_by(&sam).can_close);
    }

    #[tokio::test]
    async fn the_route_answers_a_chapter_person_and_gives_a_visitor_nothing() {
        let (_dir, s) = fresh_rest_state(None).await;
        let (event_id, _ev, al, _sam, _out) = planned(&s).await;
        let key = { let _serial = COMMITMENT_LOCK.lock().await; link_key_or_create(&s.paths.root).expect("key") };
        let token = mint_home(&key, &al.party_id, Utc::now());

        // A chapter person: the event, as plain app data.
        let ok = app_event(State(s.clone()), Path(event_id.clone()), bearer(&token)).await.expect("ok");
        assert_eq!(ok.headers().get(axum::http::header::CACHE_CONTROL).unwrap(), "no-store");
        let v = body_json(ok).await;
        assert_eq!(v["title"], "December social");
        assert_eq!(v["items"].as_array().unwrap().len(), DEFAULT_CHECKLIST.len());
        assert_eq!(v["items"][0]["state"], "on_track");
        assert_eq!(v["counts"]["total"], DEFAULT_CHECKLIST.len());
        // No protocol word is a field name or a value anywhere in the answer.
        let text = v.to_string().to_lowercase();
        for word in ["ledger", "lct", "commitment", "party_id", "sovereign", "law"] {
            assert!(!text.contains(word), "the contract leaked {word:?}: {text}");
        }

        // A visitor: the same answer as for an event that doesn't exist, and no name in it.
        let visitor = app_event(State(s.clone()), Path(event_id.clone()), axum::http::HeaderMap::new()).await.unwrap_err();
        let missing = app_event(State(s.clone()), Path("no-such-event".into()), bearer(&token)).await.unwrap_err();
        assert_eq!(visitor.status, StatusCode::NOT_FOUND);
        assert_eq!((visitor.status, visitor.message.clone()), (missing.status, missing.message.clone()));
        assert!(!visitor.message.contains("Al"));

        // A credential the hub can't accept is refused, not treated as a visitor.
        let bad = app_event(State(s.clone()), Path(event_id.clone()), bearer("not-a-token")).await.unwrap_err();
        assert_eq!(bad.status, StatusCode::UNAUTHORIZED);
        let mut odd = axum::http::HeaderMap::new();
        odd.insert(axum::http::header::AUTHORIZATION, "Basic abc".parse().unwrap());
        assert_eq!(app_event(State(s.clone()), Path(event_id.clone()), odd).await.unwrap_err().status, StatusCode::UNAUTHORIZED);
        // A job link is a different kind of token: it doesn't open the chapter.
        let job = state_of(&s).commitments.values().next().unwrap().commitment_id.clone();
        let job_link = mint_link(&key, &job, &al.party_id, Utc::now() + chrono::Duration::days(1));
        assert_eq!(app_event(State(s.clone()), Path(event_id.clone()), bearer(&job_link)).await.unwrap_err().status,
            StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn someone_who_left_the_chapter_reads_as_a_visitor() {
        let (_dir, s) = fresh_rest_state(None).await;
        let (event_id, _ev, _al, _sam, out) = planned(&s).await;
        let key = { let _serial = COMMITMENT_LOCK.lock().await; link_key_or_create(&s.paths.root).expect("key") };
        let token = mint_home(&key, &out.party_id, Utc::now());
        assert!(app_event(State(s.clone()), Path(event_id.clone()), bearer(&token)).await.is_ok());
        // Their one committee is retired: the link is still a good link, for nobody the chapter knows.
        let marketing = state_of(&s).chapter.live_committees().find(|k| k.name == "Finance").unwrap().clone();
        {
            let _serial = COMMITMENT_LOCK.lock().await;
            chapter_witness(&s, HubEvent::CommitteeSet { committee_id: marketing.committee_id.clone(), name: marketing.name.clone(),
                purpose: String::new(), leads: marketing.leads.clone(), members: vec![], inbox: false, retired: true,
                set_by: s.sovereign_lct_id }).await.expect("retire");
        }
        let gone = app_event(State(s.clone()), Path(event_id), bearer(&token)).await.unwrap_err();
        assert_eq!(gone.status, StatusCode::NOT_FOUND);
    }

    /// A chapter: Natalie and Yemaya lead it (the committee that answers its email), and the
    /// event from `planned` sits with Technical Events.
    async fn chapter_with_event(s: &RestState) -> (String, PartyRef, PartyRef, PartyRef) {
        let (nat, yem) = (contact(s, "Natalie Lead").await, contact(s, "Yemaya Co").await);
        {
            let _serial = COMMITMENT_LOCK.lock().await;
            chapter_witness(s, HubEvent::CommitteeSet { committee_id: ch::new_id(), name: "Chapter leads".into(),
                purpose: String::new(), leads: vec![nat.clone(), yem.clone()], members: vec![], inbox: true, retired: false,
                set_by: s.sovereign_lct_id }).await.expect("leads");
        }
        let (event_id, _ev, al, _sam, _out) = planned(s).await;
        (event_id, nat, yem, al)
    }

    async fn token_for(s: &RestState, p: &PartyRef) -> String {
        let _serial = COMMITMENT_LOCK.lock().await;
        mint_home(&link_key_or_create(&s.paths.root).expect("key"), &p.party_id, Utc::now())
    }

    async fn get_json(r: Result<axum::response::Response, ApiError>) -> serde_json::Value {
        body_json(r.expect("ok")).await
    }

    /// The people in these tests, as a visitor must never see them.
    const NAMES: [&str; 7] = ["Natalie", "Yemaya", "Eve Events", "Sam Backup", "Olu", "Al Owner", "example.org"];

    #[tokio::test]
    async fn a_visitor_and_a_chapter_person_get_different_answers_and_a_visitor_s_names_nobody() {
        let (_dir, s) = fresh_rest_state(None).await;
        let (event_id, nat, _yem, al) = chapter_with_event(&s).await;
        // The chapter leads publish a front page through an assistant.
        {
            let _serial = COMMITMENT_LOCK.lock().await;
            let id = appoint_maintainer(&s, &nat.party_id, "Claude", None).await.expect("appoint");
            let page = cp::PageContent {
                headline: "Portland builds with AI".into(), story: "We meet monthly.".into(),
                next: vec![cp::PageEvent { title: "December social".into(), when: "Dec 11, 6pm".into(),
                    place: "Downtown".into(), note: String::new(), link: "https://example.com/e".into() }],
                show_committees: true, ..Default::default()
            };
            set_part(&s, PartContent::Page(page), &nat.party_id, cp::PageVia::Maintainer, Some(id), None, None)
                .await.expect("publish");
        }
        let none = axum::http::HeaderMap::new;
        let me = bearer(&token_for(&s, &al).await);

        // The same call, two answers.
        let pub_committees = get_json(app_committees(State(s.clone()), none()).await).await;
        let my_committees = get_json(app_committees(State(s.clone()), me.clone()).await).await;
        assert_ne!(pub_committees, my_committees);
        let names = |v: &serde_json::Value| -> Vec<String> {
            v.as_array().unwrap().iter().map(|k| k["name"].as_str().unwrap().to_string()).collect()
        };
        assert_eq!(names(&pub_committees), ["Finance", "Technical Events"], "no inbox committee for a visitor");
        assert_eq!(names(&my_committees), ["Chapter leads", "Finance", "Technical Events"]);
        assert!(pub_committees[0].get("people").is_none());
        let tech = &my_committees[2];
        assert_eq!(tech["people"]["leads"][0]["name"], "Eve Events");
        assert_eq!(tech["people"]["open_jobs"], DEFAULT_CHECKLIST.len());

        // Everything a visitor can read, in one string: no person's name and no address.
        let chapter = get_json(app_chapter(State(s.clone()), none()).await).await;
        assert_eq!(chapter["page"], "published");
        assert_eq!(chapter["headline"], "Portland builds with AI");
        assert_eq!(chapter["upcoming"][0]["title"], "December social");
        assert!(chapter["upcoming"][0]["starts_at"].is_string(), "a readable date becomes a moment: {chapter}");
        assert_eq!(chapter["upcoming"][0]["id"].as_str().map(str::len), Some(16));
        assert_eq!(chapter["updated_by"], "assistant");
        let doc = openapi();
        for key in chapter["upcoming"][0].as_object().unwrap().keys() {
            assert!(doc["components"]["schemas"]["PublicEvent"]["properties"].get(key).is_some(), "undescribed {key}");
        }

        // The hub's own front page is a client of this same view: rendered from the view, it is
        // byte for byte the page rendered from the stored content.
        let state = state_of(&s);
        let file = read_page_file(&s.paths.root);
        let page = current_page(&state, file.as_ref());
        let today = Utc::now().with_timezone(&chapter_offset()).date_naive();
        let view = chapter_view(&s.hub_name, &state, &load_book(&s).unwrap(), &page, &FrontFile::default(), &Viewer::Visitor,
            today, Utc::now());
        let stored = page.live().expect("published").clone();
        assert_eq!(view.page_content(), stored, "the view carries the whole page");
        let look = || FrontLook { bridge: 0, today };
        let v = page.version().unwrap();
        assert_eq!(
            render_front_page_as(&s.hub_name, Some(&view.page_content()), &view.committee_lines(),
                view.updated_at.zip(view.updated_by.map(UpdatedBy::via)), false, look()),
            render_front_page_as(&s.hub_name, Some(&stored), &committee_lines(&state), Some((v.at, v.via)), false, look()));
        let mut seen = chapter.to_string();
        seen.push_str(&pub_committees.to_string());
        seen.push_str(&get_json(app_me(State(s.clone()), none()).await).await.to_string());
        seen.push_str(&get_json(app_events(State(s.clone()), none()).await).await.to_string());
        let tech_id = tech["id"].as_str().unwrap().to_string();
        seen.push_str(&get_json(app_committee(State(s.clone()), Path(tech_id), none()).await).await.to_string());
        for name in NAMES {
            assert!(!seen.contains(name), "a visitor's answer names {name:?}: {seen}");
        }
        // What a visitor may not read at all.
        for refused in [
            app_jobs(State(s.clone()), Query(JobsQuery::default()), none()).await.unwrap_err(),
            app_people(State(s.clone()), none()).await.unwrap_err(),
        ] {
            assert_eq!(refused.status, StatusCode::UNAUTHORIZED);
            assert!(!NAMES.iter().any(|n| refused.message.contains(n)));
        }
        let inbox_id = my_committees[0]["id"].as_str().unwrap().to_string();
        assert_eq!(app_committee(State(s.clone()), Path(inbox_id.clone()), none()).await.unwrap_err().status, StatusCode::NOT_FOUND);
        assert!(app_committee(State(s.clone()), Path(inbox_id), me.clone()).await.is_ok());
        assert_eq!(get_json(app_events(State(s.clone()), none()).await).await, serde_json::json!([]));

        // The person's side of the same calls.
        let events = get_json(app_events(State(s.clone()), me.clone()).await).await;
        assert_eq!(events[0]["event_id"], event_id.as_str());
        assert_eq!(events[0]["counts"]["total"], DEFAULT_CHECKLIST.len());
        let people = get_json(app_people(State(s.clone()), me.clone()).await).await;
        assert_eq!(people.as_array().unwrap().len(), 6);
        assert!(!people.to_string().contains("example.org"), "names only: no address in the roster");
        let mine = get_json(app_chapter(State(s.clone()), me).await).await;
        assert_eq!(mine["committees"].as_array().unwrap().len(), 3);
    }

    #[tokio::test]
    async fn me_says_who_i_am_and_what_needs_me_and_jobs_narrow() {
        let (_dir, s) = fresh_rest_state(None).await;
        let (event_id, nat, _yem, al) = chapter_with_event(&s).await;
        let state = state_of(&s);
        let book = load_book(&s).unwrap();
        let now = Utc::now();

        let visitor = me_view(&state, &book, &Viewer::Visitor, now);
        assert!(!visitor.signed_in && visitor.person.is_none() && visitor.needs_me.is_empty());

        let al_view = me_view(&state, &book, &Viewer::Person { party_id: al.party_id.clone() }, now);
        assert_eq!(al_view.person.as_ref().map(|p| p.name.as_str()), Some("Al Owner"));
        assert_eq!(al_view.evidence, Some("link"));
        assert!(!al_view.chapter_lead && al_view.leads.is_empty());
        assert_eq!(al_view.member_of.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["Technical Events"]);
        // Nothing asks for Al yet (every date is weeks out); the checklist sits under "mine".
        assert!(al_view.needs_me.is_empty());
        assert_eq!(al_view.mine.len(), DEFAULT_CHECKLIST.len());
        assert!(al_view.mine.iter().all(|j| j.kind == JobKind::EventItem && j.event.as_ref().is_some_and(|e| e.id == event_id)));
        // Read three days before the first date, that item needs him, and is no longer under "mine".
        let first = al_view.mine.iter().filter_map(|j| j.item.target_at).min().unwrap();
        let soon = me_view(&state, &book, &Viewer::Person { party_id: al.party_id.clone() }, first - chrono::Duration::days(2));
        assert!(!soon.needs_me.is_empty());
        assert_eq!(soon.needs_me.len() + soon.mine.len(), DEFAULT_CHECKLIST.len());

        let nat_view = me_view(&state, &book, &Viewer::Person { party_id: nat.party_id.clone() }, now);
        assert!(nat_view.chapter_lead);
        assert_eq!(nat_view.leads.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["Chapter leads"]);
        assert!(nat_view.mine.is_empty() && nat_view.backing.is_empty());

        // Jobs: everything open; narrowed to mine; narrowed by event and by dates.
        let all = jobs_view(&state, &book, &nat.party_id, &JobsQuery::default(), now);
        assert_eq!(all.len(), DEFAULT_CHECKLIST.len());
        assert!(all.iter().all(|j| !j.item.mine));
        let q = |f: fn(&mut JobsQuery)| { let mut q = JobsQuery::default(); f(&mut q); q };
        assert!(jobs_view(&state, &book, &nat.party_id, &q(|q| q.mine = Some("1".into())), now).is_empty());
        assert_eq!(jobs_view(&state, &book, &al.party_id, &q(|q| q.mine = Some("1".into())), now).len(), DEFAULT_CHECKLIST.len());
        let by_event = JobsQuery { event: Some(event_id.clone()), ..Default::default() };
        assert_eq!(jobs_view(&state, &book, &nat.party_id, &by_event, now).len(), DEFAULT_CHECKLIST.len());
        let other_event = JobsQuery { event: Some("another".into()), ..Default::default() };
        assert!(jobs_view(&state, &book, &nat.party_id, &other_event, now).is_empty());
        let window = JobsQuery { to: Some(first + chrono::Duration::hours(1)), ..Default::default() };
        let early = jobs_view(&state, &book, &nat.party_id, &window, now);
        assert!(!early.is_empty() && early.len() < DEFAULT_CHECKLIST.len());
        assert!(early.iter().all(|j| j.item.target_at.unwrap() <= first + chrono::Duration::hours(1)));
        // A timeline needs each job's people, date and state: all present.
        let v = serde_json::to_value(&all[0]).unwrap();
        for field in ["job_id", "title", "owner", "backup", "target_at", "state", "late", "kind", "event", "committee", "opened_at"] {
            assert!(v.get(field).is_some(), "a job is missing {field}: {v}");
        }
    }

    #[test]
    fn every_contract_route_is_described_and_every_described_route_is_served() {
        let doc = openapi();
        let described: std::collections::BTreeSet<String> = doc["paths"].as_object().unwrap().keys().cloned().collect();
        // The router's own source: each `/app/v1/…` route, with axum's `:name` read as `{name}`.
        let router = include_str!("../../../rest.rs");
        let served: std::collections::BTreeSet<String> = router.lines()
            .filter_map(|l| l.trim().strip_prefix(".route(\"/app/v1/"))
            .map(|rest| format!("/app/v1/{}", rest.split('"').next().unwrap()))
            .map(|p| p.split('/').map(|seg| match seg.strip_prefix(':') {
                Some(name) => format!("{{{name}}}"),
                None => seg.to_string(),
            }).collect::<Vec<_>>().join("/"))
            .collect();
        assert_eq!(described, served, "the contract's description and the router disagree");
        let named: std::collections::BTreeSet<&str> = APP_ROUTES.iter().map(|r| r.0).chain(APP_WRITES.iter().map(|w| w.0)).collect();
        assert_eq!(described.len(), named.len());
        // Every write names a body schema that exists, and answers with the write answer.
        for (path, _, _, body) in APP_WRITES {
            let op = &doc["paths"][path]["post"];
            assert!(op.is_object(), "{path} has no post");
            if !body.is_empty() {
                assert!(doc["components"]["schemas"].get(body).is_some(), "{path} names a body that isn't defined: {body}");
            }
        }
        // Every schema a route or another schema points at exists.
        let text = doc.to_string();
        let schemas = doc["components"]["schemas"].as_object().unwrap();
        for part in text.split("#/components/schemas/").skip(1) {
            let name = part.split('"').next().unwrap();
            assert!(schemas.contains_key(name), "the description points at a schema it doesn't define: {name}");
        }
        // The description holds to the contract's own rule: no protocol words.
        let lower = text.to_lowercase();
        for word in ["ledger", "lct", "commitment", "sovereign"] {
            assert!(!lower.contains(word), "the description says {word:?}");
        }
    }

    /// What the description says a job, an event and the chapter look like is what the hub sends:
    /// every required field is present, and no field is sent that the description doesn't name.
    #[tokio::test]
    async fn answers_match_their_description() {
        let (_dir, s) = fresh_rest_state(None).await;
        let (event_id, _nat, _yem, al) = chapter_with_event(&s).await;
        let me = bearer(&token_for(&s, &al).await);
        let doc = openapi();
        let schemas = &doc["components"]["schemas"];
        let check = |name: &str, v: &serde_json::Value| {
            let schema = &schemas[name];
            let obj = v.as_object().unwrap_or_else(|| panic!("{name} is not an object: {v}"));
            for req in schema["required"].as_array().unwrap() {
                assert!(obj.contains_key(req.as_str().unwrap()), "{name} lacks required {req}: {v}");
            }
            for key in obj.keys() {
                assert!(schema["properties"].get(key).is_some(), "{name} sends {key:?}, which its description doesn't name");
            }
        };
        let event = get_json(app_event(State(s.clone()), Path(event_id), me.clone()).await).await;
        check("Event", &event);
        check("Item", &event["items"][0]);
        check("EventSummary", &get_json(app_events(State(s.clone()), me.clone()).await).await[0]);
        check("Job", &get_json(app_jobs(State(s.clone()), Query(JobsQuery::default()), me.clone()).await).await[0]);
        check("Me", &get_json(app_me(State(s.clone()), me.clone()).await).await);
        check("Me", &get_json(app_me(State(s.clone()), axum::http::HeaderMap::new()).await).await);
        check("Chapter", &get_json(app_chapter(State(s.clone()), me.clone()).await).await);
        let committees = get_json(app_committees(State(s.clone()), me.clone()).await).await;
        check("Committee", &committees[0]);
        let none = axum::http::HeaderMap::new();
        check("Committee", &get_json(app_committees(State(s.clone()), none).await).await[0]);
        check("PersonRow", &get_json(app_people(State(s.clone()), me).await).await[0]);
    }
}
