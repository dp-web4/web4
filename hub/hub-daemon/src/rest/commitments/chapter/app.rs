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
use serde::Serialize;

/// Who is asking, as far as the hub can tell.
pub(crate) enum Viewer {
    /// No credential. Sees the public view.
    Visitor,
    /// A person the chapter knows (on a live committee), named by the evidence they showed.
    Person { party_id: String },
}

impl Viewer {
    fn party(&self) -> Option<&str> {
        match self {
            Viewer::Visitor => None,
            Viewer::Person { party_id } => Some(party_id),
        }
    }
}

/// Read the caller from the request. No `Authorization` header is a visitor. A header the hub
/// can't accept is refused, never read as a visitor: a client that thinks it is signed in must
/// not be shown the public view as if it were the person's.
pub(crate) fn viewer_of(s: &RestState, state: &HubState, headers: &axum::http::HeaderMap) -> Result<Viewer, ApiError> {
    let Some(value) = headers.get(axum::http::header::AUTHORIZATION) else {
        return Ok(Viewer::Visitor);
    };
    let token = value.to_str().ok().and_then(|v| v.strip_prefix("Bearer ")).map(str::trim)
        .filter(|t| !t.is_empty())
        .ok_or_else(|| ApiError::unauthorized("send your token as: Authorization: Bearer <token>"))?;
    let key = read_link_key(&s.paths.root).map_err(ApiError::internal)?
        .ok_or_else(|| ApiError::unauthorized("that token isn't accepted here"))?;
    let (party_id, _digest) = read_home(&key, token, Utc::now()).map_err(|e| match e {
        LinkError::Expired => ApiError::unauthorized("that token has expired; use the link in your latest email"),
        _ => ApiError::unauthorized("that token isn't accepted here"),
    })?;
    let me = state.invites.canonical_id(&party_id);
    // A valid link for someone who is no longer on any committee reads as a visitor would: the
    // link proves who they were, and the chapter no longer discloses its work to them.
    if knows(state, &me) { Ok(Viewer::Person { party_id: me }) } else { Ok(Viewer::Visitor) }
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
}

fn item_state(c: &Commitment) -> ItemState {
    match c.resolved.as_ref().map(|r| r.outcome) {
        Some(Outcome::Done) => ItemState::Done,
        Some(Outcome::Withdrawn) => ItemState::Closed,
        Some(Outcome::Missed) => ItemState::Missed,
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
        first_name(&name_by_id(state, book, &e.planned_by))))];
    for c in &jobs {
        let short = c.title.rsplit(": ").next().unwrap_or(&c.title).to_string();
        for (i, _, line) in job_story(state, book, c) {
            record.push((i, format!("{short}: {line}")));
        }
    }
    if let Some(cl) = &e.closed {
        record.push((cl.index, format!("{} closed the event on {}.",
            first_name(&name_by_id(state, book, &cl.by)), local_day(cl.at))));
    }
    record.sort_by_key(|r| r.0);
    let can_close = e.closed.is_none() && (e.owner.party_id == me || e.backup.party_id == me
        || state.chapter.committees.get(&e.committee_id).is_some_and(|k| is_lead_of(state, k, me)));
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
        assert_eq!(v.counts.total, CHECKLIST.len());
        assert_eq!((v.counts.late, v.counts.on_track, v.counts.done), (0, CHECKLIST.len(), 0));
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
        assert_eq!(v["items"].as_array().unwrap().len(), CHECKLIST.len());
        assert_eq!(v["items"][0]["state"], "on_track");
        assert_eq!(v["counts"]["total"], CHECKLIST.len());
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
}
