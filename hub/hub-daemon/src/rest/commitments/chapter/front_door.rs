//! The front door: listed events, recaps and broadcasts (`hub/docs/PRD_CHAPTER_LEADS_ASKS.md` §4.3, §4.5).
//!
//! - **Listing.** An event is public only once a lead lists it, with a few public details: what
//!   it is in a sentence or two, where, and a link. Until then it is the chapter's own business.
//! - **Recap.** After an event is closed, a public account of it: what happened, how many came,
//!   thanks. `/recaps` is the chapter's history.
//! - **Broadcast.** A lead sends an announcement or a published recap to everyone who asked for
//!   that kind of message. The hub computes who that is ([`audience`]); the sender never names a
//!   recipient. It mails many people and can't be unsent, so it is the one act here with a floor
//!   above a link: from a link or a session it waits for a second lead (§3.3).
//!
//! The words live in the operator's `chapter-front.json` (0600) under their digests; the record
//! holds the digests. As with the front page, what is in force is read from the record, and the
//! file is checked against it.

use super::*;
use hub_lib::chapter::{Broadcast, BroadcastKind, ChapterEvent};
use hub_lib::chapter_page as cp;
use serde::{Deserialize, Serialize};

const MAX_SUMMARY: usize = 400;
const MAX_PLACE: usize = 80;
const MAX_ADDRESS: usize = 160;
const MAX_LINK: usize = 300;
const MAX_RECAP: usize = 2000;
const MAX_ATTENDED: usize = 40;
/// How long after a broadcast the carrier still sends it to someone it hasn't reached.
const BROADCAST_WINDOW_DAYS: i64 = 3;
/// Recaps a public listing carries.
const MAX_RECAPS_LISTED: usize = 30;

/// What the public is told about a listed event.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct EventDetails {
    /// What it is, in a sentence or two.
    #[serde(default)]
    pub summary: String,
    /// The venue, as people call it.
    #[serde(default)]
    pub place: String,
    /// A street address, if the chapter wants one shown.
    #[serde(default)]
    pub address: String,
    /// Where to sign up or read more: an https link.
    #[serde(default)]
    pub url: String,
    /// A picture for a card: an https link.
    #[serde(default)]
    pub image_url: String,
}

/// The public account of an event that is over.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RecapContent {
    pub text: String,
    /// How many came, as the chapter says it: "60+". May be empty.
    #[serde(default)]
    pub attended: String,
}

fn one_line(v: &str, max: usize, what: &str) -> Result<String, ApiError> {
    let t = v.trim();
    if t.chars().count() > max || t.chars().any(char::is_control) {
        return Err(ApiError::bad_request(format!("{what} is at most {max} characters on one line")));
    }
    Ok(t.to_string())
}

fn https_or_empty(v: &str, what: &str) -> Result<String, ApiError> {
    let t = v.trim();
    if t.is_empty() {
        return Ok(String::new());
    }
    if !cp::is_https(t) || t.len() > MAX_LINK || t.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err(ApiError::bad_request(format!("{what} has to be an https link")));
    }
    Ok(t.to_string())
}

impl EventDetails {
    fn checked(&self) -> Result<Self, ApiError> {
        Ok(EventDetails {
            summary: one_line(&self.summary, MAX_SUMMARY, "the summary")?,
            place: one_line(&self.place, MAX_PLACE, "the place")?,
            address: one_line(&self.address, MAX_ADDRESS, "the address")?,
            url: https_or_empty(&self.url, "the link")?,
            image_url: https_or_empty(&self.image_url, "the picture")?,
        })
    }
}

impl RecapContent {
    fn checked(&self) -> Result<Self, ApiError> {
        let text = self.text.trim().to_string();
        if text.is_empty() {
            return Err(ApiError::bad_request("say what happened"));
        }
        // A recap may have paragraphs: newlines are fine, other control characters are not.
        if text.chars().count() > MAX_RECAP || text.chars().any(|c| c.is_control() && c != '\n') {
            return Err(ApiError::bad_request(format!("a recap is at most {MAX_RECAP} characters of plain text")));
        }
        Ok(RecapContent { text, attended: one_line(&self.attended, MAX_ATTENDED, "how many came")? })
    }
}

fn digest_of<T: Serialize>(v: &T) -> String {
    use sha2::Digest;
    format!("sha256:{}", hex::encode(sha2::Sha256::digest(serde_json::to_vec(v).expect("serializes"))))
}

/// The words behind the record's digests.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(crate) struct FrontFile {
    #[serde(default)]
    pub listings: BTreeMap<String, EventDetails>,
    #[serde(default)]
    pub recaps: BTreeMap<String, RecapContent>,
}

fn front_path(root: &std::path::Path) -> std::path::PathBuf {
    root.join("chapter-front.json")
}

pub(crate) fn load_front(root: &std::path::Path) -> Result<FrontFile, ApiError> {
    match std::fs::read(front_path(root)) {
        Ok(b) => serde_json::from_slice(&b).map_err(|e| ApiError::internal(anyhow::anyhow!("front file: {e}"))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(FrontFile::default()),
        Err(e) => Err(ApiError::internal(e.into())),
    }
}

fn save_front(root: &std::path::Path, f: &FrontFile) -> Result<(), ApiError> {
    let bytes = serde_json::to_vec_pretty(f).map_err(|e| ApiError::internal(e.into()))?;
    hub_lib::atomic_file::write_atomic_mode(&front_path(root), bytes, 0o600).map_err(ApiError::internal)
}

/// The listing's details, if the file holds what the record's digest names.
fn listing_of(file: &FrontFile, e: &ChapterEvent) -> Option<EventDetails> {
    let sha = &e.listing.as_ref()?.sha256;
    file.listings.get(sha).filter(|d| digest_of(*d) == *sha).cloned()
}

fn recap_of(file: &FrontFile, e: &ChapterEvent) -> Option<RecapContent> {
    let sha = &e.recap.as_ref()?.sha256;
    file.recaps.get(sha).filter(|r| digest_of(*r) == *sha).cloned()
}

/// Whether `me` runs this event: its owner, its backup, a lead of its committee, or a chapter lead.
pub(crate) fn runs_event(state: &HubState, e: &ChapterEvent, me: &str) -> bool {
    e.owner.party_id == me || e.backup.party_id == me || is_chapter_lead(state, me)
        || state.chapter.committees.get(&e.committee_id).is_some_and(|k| is_lead_of(state, k, me))
}

fn event_run_by<'a>(state: &'a HubState, event_id: &str, me: &str) -> Result<&'a ChapterEvent, ApiError> {
    let e = state.chapter.events.get(event_id).ok_or_else(|| ApiError::not_found("that event isn't here"))?;
    if !runs_event(state, e, me) {
        return Err(ApiError { status: StatusCode::FORBIDDEN,
            message: "only the event's owner, its backup or a lead can do that".into() });
    }
    Ok(e)
}

/// Put an event on the front door with its public details, or change them. The caller holds
/// [`COMMITMENT_LOCK`].
///
/// surface: chapter_event_listed   act: make an event public, with a few public details
/// S: low/reversible [construct: unlisting takes it off; every version stays on the record]
/// R: n/a   W: pass [construct: runs_event, re-read under COMMITMENT_LOCK; details are plain text and https links only]
/// O: pass [construct: the details are filed before the record names their digest; ch::check before the append]
/// A: pass [construct: ChapterEventListed carries the digest, by, via and the link's digest]
/// V: n/a
/// verdict: PASS
pub(crate) async fn list_event(
    s: &RestState, event_id: &str, details: &EventDetails, by: &str, via: AckVia, digest: Option<String>,
) -> Result<u64, ApiError> {
    let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
    event_run_by(&state, event_id, by)?;
    let details = details.checked()?;
    let sha = digest_of(&details);
    let mut file = load_front(&s.paths.root)?;
    if !file.listings.contains_key(&sha) {
        file.listings.insert(sha.clone(), details);
        save_front(&s.paths.root, &file)?;
    }
    chapter_witness(s, HubEvent::ChapterEventListed {
        event_id: event_id.to_string(), listed: true, sha256: Some(sha), by: by.to_string(), via, link_digest: digest,
    }).await
}

/// Take an event off the front door. The caller holds [`COMMITMENT_LOCK`].
pub(crate) async fn unlist_event(s: &RestState, event_id: &str, by: &str, via: AckVia, digest: Option<String>) -> Result<u64, ApiError> {
    let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
    event_run_by(&state, event_id, by)?;
    chapter_witness(s, HubEvent::ChapterEventListed {
        event_id: event_id.to_string(), listed: false, sha256: None, by: by.to_string(), via, link_digest: digest,
    }).await
}

/// Publish an event's public recap, or replace it. The caller holds [`COMMITMENT_LOCK`].
///
/// surface: chapter_recap_published   act: publish the public account of an event that is over
/// S: low/reversible [construct: it can be taken down or replaced]
/// R: n/a   W: pass [construct: runs_event under COMMITMENT_LOCK; the event must be closed]
/// O: pass [construct: the words are filed before the record names their digest; ch::check before the append]
/// A: pass [construct: ChapterRecapPublished carries the digest, by and via]   V: n/a
/// verdict: PASS
pub(crate) async fn publish_recap(
    s: &RestState, event_id: &str, recap: &RecapContent, by: &str, via: AckVia, digest: Option<String>,
) -> Result<u64, ApiError> {
    let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
    event_run_by(&state, event_id, by)?;
    let recap = recap.checked()?;
    let sha = digest_of(&recap);
    let mut file = load_front(&s.paths.root)?;
    if !file.recaps.contains_key(&sha) {
        file.recaps.insert(sha.clone(), recap);
        save_front(&s.paths.root, &file)?;
    }
    chapter_witness(s, HubEvent::ChapterRecapPublished {
        event_id: event_id.to_string(), published: true, sha256: Some(sha), by: by.to_string(), via, link_digest: digest,
    }).await
}

/// Take a recap down. The caller holds [`COMMITMENT_LOCK`].
pub(crate) async fn unpublish_recap(s: &RestState, event_id: &str, by: &str, via: AckVia, digest: Option<String>) -> Result<u64, ApiError> {
    let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
    event_run_by(&state, event_id, by)?;
    chapter_witness(s, HubEvent::ChapterRecapPublished {
        event_id: event_id.to_string(), published: false, sha256: None, by: by.to_string(), via, link_digest: digest,
    }).await
}

fn kind_of(kind: BroadcastKind) -> MessageKind {
    match kind {
        // A correction goes to the people an announcement goes to.
        BroadcastKind::Announcement | BroadcastKind::Correction => MessageKind::Announcement,
        BroadcastKind::Recap => MessageKind::Recap,
    }
}

/// Send an event's announcement, or its published recap, to everyone who asked for that kind of
/// message. The caller holds [`COMMITMENT_LOCK`].
///
/// surface: chapter_broadcast_sent   act: mail many people about an event
/// S: medium/irreversible [construct: mail can't be unsent]
/// R: n/a
/// W: pass [construct: a lead of the event's committee or a chapter lead, re-read under COMMITMENT_LOCK;
///    then evidence_law_says: the built-in floor asks for the person's own key, or a second lead]
/// O: pass [construct: ch::check (listed or recapped, once per kind, and the listing's or recap's digest is the
///    one this act names) before it is recorded or may wait; nothing is mailed until the act is on the record,
///    and the carrier delivers only while the event still shows those words]
/// A: pass [construct: ChapterBroadcastSent carries by, via, the audience count, and the second hand when there was one]
/// V: present [construct: escalate -> waits for a second lead; a waiting one can be discarded]
/// verdict: PASS
pub(crate) async fn send_broadcast(
    s: &RestState, event_id: &str, kind: BroadcastKind, by: &str, via: impl Into<Evidence>, digest: Option<String>,
) -> Result<(String, ActOutcome), ApiError> {
    let ev: Evidence = via.into();
    let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
    let e = state.chapter.events.get(event_id).ok_or_else(|| ApiError::not_found("that event isn't here"))?;
    let leads_it = is_chapter_lead(&state, by)
        || state.chapter.committees.get(&e.committee_id).is_some_and(|k| is_lead_of(&state, k, by));
    if !leads_it {
        return Err(ApiError { status: StatusCode::FORBIDDEN, message: "only a lead can send to the chapter's list".into() });
    }
    if kind != BroadcastKind::Recap && e.starts_at <= Utc::now() {
        return Err(ApiError::conflict(format!("{} has already started: there's nothing left to announce", e.title)));
    }
    let book = load_book(s)?;
    let prefs = load_prefs(&s.paths.root)?;
    let audience_count = audience(&state, &book, &prefs, kind_of(kind), &e.committee_id).len() as u32;
    // The words this sends, by digest. They are part of the act: a second lead confirms these.
    let content_sha256 = match kind {
        BroadcastKind::Announcement | BroadcastKind::Correction => e.listing.as_ref(),
        BroadcastKind::Recap => e.recap.as_ref(),
    }.map(|p| p.sha256.clone()).unwrap_or_default();
    let broadcast_id = ch::new_id();
    let outcome = governed_act(s, LEAD_ROLE, HubEvent::ChapterBroadcastSent {
        broadcast_id: broadcast_id.clone(), broadcast_kind: kind, event_id: event_id.to_string(), content_sha256, audience_count,
        by: by.to_string(), via: ev.via, link_digest: digest.clone(), proposal_id: None, confirmed_by: None, confirmed_via: None,
    }, by, ev, digest).await?;
    Ok((broadcast_id, outcome))
}

/// A mail subject can't carry a line break. Event titles are checked as one plain line when
/// they are recorded; this is the carrier's own guard, so a header never depends on that.
fn header_safe(s: &str) -> String {
    s.chars().map(|c| if c.is_control() { ' ' } else { c }).collect()
}

/// Whether a broadcast would still be going out at `now` if its words were unchanged: inside the
/// delivery window and, for an announcement or a correction, before the event starts. The words test is separate,
/// so the event page can tell "an edit stopped it" from "it had finished anyway".
pub(crate) fn in_flight(b: &Broadcast, e: &ChapterEvent, now: DateTime<Utc>) -> bool {
    b.at > now - chrono::Duration::days(BROADCAST_WINDOW_DAYS)
        && (b.kind == BroadcastKind::Recap || e.starts_at > now)
}

/// The last entry that told the chapter's list when an event is: its announcement or a correction.
pub(crate) fn last_told_list(state: &HubState, event_id: &str) -> Option<u64> {
    state.chapter.broadcasts.values().filter(|b| b.event_id == event_id && b.kind != BroadcastKind::Recap).map(|b| b.index).max()
}

/// The chapter's list was told a date this event no longer has.
pub(crate) fn list_has_old_date(state: &HubState, e: &ChapterEvent) -> bool {
    last_told_list(state, &e.event_id).is_some_and(|i| e.date_at(i) != e.starts_at)
}

/// The event still says what this broadcast was agreed to say: the same words and, for a message
/// that gives the date, the same date. The date isn't among the words its digest names.
fn says_the_same(state: &HubState, b: &Broadcast, e: &ChapterEvent) -> bool {
    let shown = match b.kind {
        BroadcastKind::Announcement | BroadcastKind::Correction => e.listing.as_ref(),
        BroadcastKind::Recap => e.recap.as_ref(),
    }.map(|p| p.sha256.as_str());
    shown == Some(b.content_sha256.as_str()) && (b.kind == BroadcastKind::Recap || state.chapter.date_stands(e, b))
}

/// The broadcast mails the carrier should send now: for each broadcast of the last few days,
/// one message to each person who (still) asked for that kind. A person who left or changed
/// their mind since is not written to.
///
/// **Only the words that were sent.** A broadcast names its listing or recap by digest. If the
/// event shows different words now (re-listed, the recap replaced, taken down), or has a new
/// date, nothing more is delivered for it: nobody agreed to mail the new words. An announcement also stops once
/// the event has started.
pub(crate) fn broadcast_notices(
    s: &RestState, state: &HubState, book: &ContactBook, base: Option<&str>, key: Option<&[u8; 32]>,
    rules: &LinkLifetimesPolicy, now: DateTime<Utc>,
) -> Vec<(String, PartyRef, String, String)> {
    let recent: Vec<_> = state.chapter.broadcasts.values()
        .filter(|b| b.at > now - chrono::Duration::days(BROADCAST_WINDOW_DAYS)).collect();
    if recent.is_empty() {
        return Vec::new();
    }
    let (Ok(file), Ok(prefs)) = (load_front(&s.paths.root), load_prefs(&s.paths.root)) else { return Vec::new() };
    let mut out = Vec::new();
    for b in recent {
        let Some(e) = state.chapter.events.get(&b.event_id) else { continue };
        if !says_the_same(state, b, e) || !in_flight(b, e, now) {
            continue;
        }
        let (subject, text) = match b.kind {
            BroadcastKind::Announcement | BroadcastKind::Correction => {
                let Some(d) = listing_of(&file, e) else { continue };
                let mut t = format!("{}\n{}", e.title, local_time(e.starts_at));
                for line in [&d.place, &d.address] {
                    if !line.is_empty() {
                        t.push_str(&format!("\n{line}"));
                    }
                }
                if !d.summary.is_empty() {
                    t.push_str(&format!("\n\n{}", d.summary));
                }
                if !d.url.is_empty() {
                    t.push_str(&format!("\n\nDetails and sign-up: {}", d.url));
                }
                if b.kind == BroadcastKind::Correction {
                    (format!("{}: new details for {}", s.hub_name, e.title),
                        format!("The details for this event have changed. These are the current ones.\n\n{t}"))
                } else {
                    (format!("{}: {}", s.hub_name, e.title), t)
                }
            }
            BroadcastKind::Recap => {
                let Some(r) = recap_of(&file, e) else { continue };
                let came = if r.attended.is_empty() { String::new() } else { format!(" ({} came)", r.attended) };
                (format!("{}: what happened at {}", s.hub_name, e.title),
                    format!("{} on {}{came}\n\n{}", e.title, local_day(e.starts_at), r.text))
            }
        };
        for (p, _address) in audience(state, book, &prefs, kind_of(b.kind), &e.committee_id) {
            let foot = match (base, key) {
                (Some(base), Some(key)) => format!("\n\n--\nYou asked {} to tell you about this. Change what you hear about, or leave \
                    (the link works for {}): {}",
                    s.hub_name, rules.of(LinkKind::Preferences).spoken(), prefs_url(state, base, key, &p.party_id, rules, now)),
                _ => String::new(),
            };
            out.push((format!("bcast:{}:{}", b.broadcast_id, p.party_id), p, header_safe(&subject), format!("{text}{foot}")));
        }
    }
    out
}

// ---------------------------------------------------------------------------------------------
// Views
// ---------------------------------------------------------------------------------------------

/// A listed event's public details, for anyone.
pub(crate) struct ListedEvent<'a> {
    pub event: &'a ChapterEvent,
    pub details: EventDetails,
}

/// The events on the front door: listed, not closed, not long past. Soonest first.
pub(crate) fn listed_events<'a>(state: &'a HubState, file: &FrontFile, now: DateTime<Utc>) -> Vec<ListedEvent<'a>> {
    let mut v: Vec<ListedEvent> = state.chapter.events.values()
        .filter(|e| e.closed.is_none() && e.starts_at > now - chrono::Duration::hours(12))
        .filter_map(|e| Some(ListedEvent { event: e, details: listing_of(file, e)? }))
        .collect();
    v.sort_by_key(|l| l.event.starts_at);
    v
}

/// A published recap, for anyone.
#[derive(Clone, Debug, Serialize)]
pub(crate) struct RecapView {
    pub event_id: String,
    pub title: String,
    pub starts_at: DateTime<Utc>,
    /// The day it happened, in the chapter's own time.
    pub day: String,
    pub text: String,
    /// How many came, as the chapter says it. May be empty.
    pub attended: String,
    pub published_at: DateTime<Utc>,
}

/// Every published recap, newest event first.
pub(crate) fn recaps_view(state: &HubState, file: &FrontFile) -> Vec<RecapView> {
    let mut v: Vec<RecapView> = state.chapter.events.values().filter_map(|e| {
        let r = recap_of(file, e)?;
        Some(RecapView { event_id: e.event_id.clone(), title: e.title.clone(), starts_at: e.starts_at,
            day: local_day(e.starts_at), text: r.text, attended: r.attended, published_at: e.recap.as_ref()?.at })
    }).collect();
    v.sort_by_key(|r| std::cmp::Reverse(r.starts_at));
    v.truncate(MAX_RECAPS_LISTED);
    v
}

/// `GET /recaps`: the chapter's history, for anyone.
pub(crate) async fn recaps_page(State(s): State<RestState>) -> axum::response::Response {
    use axum::response::IntoResponse;
    let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
    let recaps = recaps_view(&state, &load_front(&s.paths.root).unwrap_or_default());
    let mut body = format!("<p><a href=\"/\">← {}</a></p><h1>What we've done</h1>", esc(&s.hub_name));
    if recaps.is_empty() {
        body.push_str("<p class=\"muted\">Nothing written up yet.</p>");
    }
    for r in &recaps {
        let came = if r.attended.is_empty() { String::new() } else { format!(" · {} came", esc(&r.attended)) };
        body.push_str(&format!("<section><h2>{}</h2><p class=\"muted\">{}{came}</p>", esc(&r.title), esc(&r.day)));
        for para in r.text.split("\n\n").filter(|p| !p.trim().is_empty()) {
            body.push_str(&format!("<p>{}</p>", esc(para.trim())));
        }
        body.push_str("</section>");
    }
    let page = format!("<!doctype html><html><head><meta charset=\"utf-8\">\
        <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\"><title>What we've done</title>\
        <link rel=\"stylesheet\" href=\"/c.css\"></head><body>{body}</body></html>");
    (StatusCode::OK, [(axum::http::header::CACHE_CONTROL, "no-cache"),
        (axum::http::header::CONTENT_SECURITY_POLICY, KEY_PAGE_CSP)], axum::response::Html(page)).into_response()
}

/// What someone who runs an event sees on its page: list it, recap it, tell people.
pub(crate) fn event_controls(state: &HubState, book: &ContactBook, file: &FrontFile, prefs: &PrefsFile, token: &str, event_id: &str, me: &str,
    now: DateTime<Utc>) -> String
{
    let Some(e) = state.chapter.events.get(event_id).filter(|e| runs_event(state, e, me)) else { return String::new() };
    let t = esc(token);
    let id = esc(&e.event_id);
    let leads_it = is_chapter_lead(state, me)
        || state.chapter.committees.get(&e.committee_id).is_some_and(|k| is_lead_of(state, k, me));
    let sent = |kind: BroadcastKind| state.chapter.broadcasts.values().any(|b| b.event_id == e.event_id && b.kind == kind);
    let count = |kind: BroadcastKind| audience(state, book, prefs, kind_of(kind), &e.committee_id).len();
    let tell = |kind: BroadcastKind, what: &str| -> String {
        if sent(kind) {
            // An edit after sending stops the rest of the deliveries (broadcast_notices). Say so:
            // otherwise a lead who fixes a typo never learns the mail stopped. Only while it would
            // otherwise still be going out: a recap fixed after the window, or a listing edited
            // after the start, stopped nothing, and "put the details back" would change nothing.
            // A new date is different: the people who already have the old one need telling,
            // however long ago it was sent.
            let old_date = kind == BroadcastKind::Announcement && list_has_old_date(state, e);
            let stopped = old_date || state.chapter.broadcasts.values()
                .any(|b| b.event_id == e.event_id && b.kind == kind && in_flight(b, e, now) && !says_the_same(state, b, e));
            if stopped {
                // For an announcement there is a way to send the new words: a correction, unless
                // these very details were already sent as one.
                let corrected = kind == BroadcastKind::Announcement && state.chapter.broadcasts.values()
                    .any(|b| b.event_id == e.event_id && b.kind == BroadcastKind::Correction && says_the_same(state, b, e));
                if corrected {
                    return "<p class=\"ok\">The announcement and the new details were sent to the chapter's list.</p>".to_string();
                }
                let again = if kind == BroadcastKind::Announcement && leads_it && e.starts_at > now {
                    let n = count(kind);
                    format!("<form method=\"post\" action=\"/h/{t}/e/{id}/broadcast\"><input type=\"hidden\" name=\"kind\" value=\"correction\">\
                        <button>Send the new details to {n} {}</button></form>\
                        <p class=\"muted\">It says the details changed and gives the current ones. It can't be unsent, \
                        and may need a second lead to confirm it.</p>", if n == 1 { "person" } else { "people" })
                } else {
                    "<p class=\"muted\">Nobody is mailed the new ones: tell people another way, or put the details back as \
                     they were and it carries on.</p>".to_string()
                };
                if old_date {
                    return format!("<p class=\"ok\">The {what} was sent to the chapter's list.</p>\
                        <p class=\"muted\">The date has changed since. People who already got it have the old date, and \
                        nobody else is being mailed it.</p>{again}");
                }
                return format!("<p class=\"ok\">The {what} was sent to the chapter's list.</p>\
                    <p class=\"muted\">It stopped going out when the details changed. People who already got it have the \
                    earlier words.</p>{again}");
            }
            return format!("<p class=\"ok\">The {what} was sent to the chapter's list.</p>");
        }
        if !leads_it {
            return format!("<p class=\"muted\">A lead can send the {what} to the chapter's list.</p>");
        }
        let n = count(kind);
        format!("<form method=\"post\" action=\"/h/{t}/e/{id}/broadcast\"><input type=\"hidden\" name=\"kind\" value=\"{}\">\
            <button>Send the {what} to {n} {}</button></form>\
            <p class=\"muted\">It goes to everyone who asked for this kind of news, and can't be unsent. \
            It may need a second lead to confirm it.</p>",
            if kind == BroadcastKind::Recap { "recap" } else { "announcement" }, if n == 1 { "person" } else { "people" })
    };
    let mut h = String::new();
    if e.closed.is_none() {
        let d = listing_of(file, e).unwrap_or_default();
        h.push_str(&format!("<section><h2>The front page</h2>{}", if e.listing.is_some() {
            "<p class=\"ok\">This event is on the chapter's front page.</p>"
        } else {
            "<p class=\"muted\">This event isn't public yet.</p>"
        }));
        h.push_str(&format!(
            "<details><summary>{}</summary><form method=\"post\" action=\"/h/{t}/e/{id}/list\" class=\"stack\">\
             <label>What it is, in a sentence or two<input name=\"summary\" maxlength=\"{MAX_SUMMARY}\" value=\"{}\"></label>\
             <label>Where<input name=\"place\" maxlength=\"{MAX_PLACE}\" value=\"{}\" placeholder=\"Downtown Portland\"></label>\
             <label>Street address (optional)<input name=\"address\" maxlength=\"{MAX_ADDRESS}\" value=\"{}\"></label>\
             <label>Sign-up link (optional)<input name=\"url\" maxlength=\"{MAX_LINK}\" value=\"{}\" placeholder=\"https://\"></label>\
             <label>Picture link (optional)<input name=\"image_url\" maxlength=\"{MAX_LINK}\" value=\"{}\" placeholder=\"https://\"></label>\
             <button>{}</button></form></details>",
            if e.listing.is_some() { "Change what the front page says" } else { "Show it on the front page" },
            esc(&d.summary), esc(&d.place), esc(&d.address), esc(&d.url), esc(&d.image_url),
            if e.listing.is_some() { "Save" } else { "Show it" }));
        if e.listing.is_some() {
            h.push_str(&format!("<form method=\"post\" action=\"/h/{t}/e/{id}/unlist\"><button>Take it off the front page</button></form>"));
            h.push_str(&tell(BroadcastKind::Announcement, "announcement"));
        }
        h.push_str("</section>");
    } else {
        let r = recap_of(file, e).unwrap_or_default();
        h.push_str(&format!("<section><h2>The public recap</h2>{}", if e.recap.is_some() {
            "<p class=\"ok\">Published. It's on <a href=\"/recaps\">the chapter's history</a>.</p>"
        } else {
            "<p class=\"muted\">Not written up for the public yet.</p>"
        }));
        h.push_str(&format!(
            "<details><summary>{}</summary><form method=\"post\" action=\"/h/{t}/e/{id}/recap\" class=\"stack\">\
             <label>What happened, for the public. Name people only if they agreed.\
             <input name=\"text\" required maxlength=\"{MAX_RECAP}\" value=\"{}\"></label>\
             <label>How many came (optional)<input name=\"attended\" maxlength=\"{MAX_ATTENDED}\" value=\"{}\" placeholder=\"60+\"></label>\
             <button>Publish</button></form></details>",
            if e.recap.is_some() { "Change it" } else { "Write it" }, esc(&r.text), esc(&r.attended)));
        if e.recap.is_some() {
            h.push_str(&format!("<form method=\"post\" action=\"/h/{t}/e/{id}/unrecap\"><button>Take the recap down</button></form>"));
            h.push_str(&tell(BroadcastKind::Recap, "recap"));
        }
        h.push_str("</section>");
    }
    h
}

type Form = axum::extract::Form<std::collections::HashMap<String, String>>;

async fn event_form<F, Fut>(s: RestState, token: String, event_id: String, f: F) -> axum::response::Response
where
    F: FnOnce(RestState, String, String, String) -> Fut,
    Fut: std::future::Future<Output = Result<String, ApiError>>,
{
    let claim = match verified_home(&s, &token).await {
        Ok(c) => c,
        Err(page) => return page,
    };
    let _serial = COMMITMENT_LOCK.lock().await;
    let me = { let ledger = s.ledger.lock().await; s.projected(&ledger).invites.canonical_id(&claim.party_id) };
    let back = format!("<p><a href=\"/h/{}/e/{}\">Back to the event</a></p>", esc(&claim.token), esc(&event_id));
    match f(s.clone(), me, event_id, claim.digest.clone()).await {
        Ok(msg) => link_page_response(StatusCode::OK, "Saved", &format!("<h1>{}</h1>{back}", esc(&msg))),
        Err(e) if e.status.is_server_error() => {
            tracing::warn!("event form not saved: {}", e.message);
            link_page_response(StatusCode::SERVICE_UNAVAILABLE, "Not saved",
                &format!("<h1>That didn't save just now. Please try again later.</h1>{back}"))
        }
        Err(e) => link_page_response(e.status, "Not saved", &format!("<h1>Not saved: {}</h1>{back}", esc(&e.message))),
    }
}

/// `POST /h/:token/e/:event_id/move`
pub(crate) async fn home_event_move(
    State(s): State<RestState>, Path((token, event_id)): Path<(String, String)>, axum::extract::Form(form): Form,
) -> axum::response::Response {
    event_form(s, token, event_id, |s, me, id, digest| async move {
        let f = |k: &str| form.get(k).cloned().unwrap_or_default();
        let m = move_event(&s, &id, &EventMoveBody { date: f("date"), time: f("time") }, &me, AckVia::Link, Some(digest)).await?;
        Ok(format!("Moved to {}. Everyone with a part in it gets an email.{}", local_time(m.starts_at), if m.list_has_old_date {
            " The chapter's list still has the old date: a lead can send the new one from the event's page."
        } else {
            ""
        }))
    }).await
}

/// `POST /h/:token/e/:event_id/list`
pub(crate) async fn home_event_list(
    State(s): State<RestState>, Path((token, event_id)): Path<(String, String)>, axum::extract::Form(form): Form,
) -> axum::response::Response {
    event_form(s, token, event_id, |s, me, id, digest| async move {
        let f = |k: &str| form.get(k).cloned().unwrap_or_default();
        list_event(&s, &id, &EventDetails { summary: f("summary"), place: f("place"), address: f("address"), url: f("url"),
            image_url: f("image_url") }, &me, AckVia::Link, Some(digest)).await?;
        Ok("It's on the front page.".to_string())
    }).await
}

/// `POST /h/:token/e/:event_id/unlist`
pub(crate) async fn home_event_unlist(
    State(s): State<RestState>, Path((token, event_id)): Path<(String, String)>,
) -> axum::response::Response {
    event_form(s, token, event_id, |s, me, id, digest| async move {
        unlist_event(&s, &id, &me, AckVia::Link, Some(digest)).await?;
        Ok("It's off the front page.".to_string())
    }).await
}

/// `POST /h/:token/e/:event_id/recap`
pub(crate) async fn home_event_recap(
    State(s): State<RestState>, Path((token, event_id)): Path<(String, String)>, axum::extract::Form(form): Form,
) -> axum::response::Response {
    event_form(s, token, event_id, |s, me, id, digest| async move {
        let f = |k: &str| form.get(k).cloned().unwrap_or_default();
        publish_recap(&s, &id, &RecapContent { text: f("text"), attended: f("attended") }, &me, AckVia::Link, Some(digest)).await?;
        Ok("Published.".to_string())
    }).await
}

/// `POST /h/:token/e/:event_id/unrecap`
pub(crate) async fn home_event_unrecap(
    State(s): State<RestState>, Path((token, event_id)): Path<(String, String)>,
) -> axum::response::Response {
    event_form(s, token, event_id, |s, me, id, digest| async move {
        unpublish_recap(&s, &id, &me, AckVia::Link, Some(digest)).await?;
        Ok("The recap is down.".to_string())
    }).await
}

/// `POST /h/:token/e/:event_id/broadcast`
pub(crate) async fn home_event_broadcast(
    State(s): State<RestState>, Path((token, event_id)): Path<(String, String)>, axum::extract::Form(form): Form,
) -> axum::response::Response {
    event_form(s, token, event_id, |s, me, id, digest| async move {
        let kind = match form.get("kind").map(String::as_str) {
            Some("recap") => BroadcastKind::Recap,
            Some("correction") => BroadcastKind::Correction,
            _ => BroadcastKind::Announcement,
        };
        let (_, out) = send_broadcast(&s, &id, kind, &me, AckVia::Link, Some(digest)).await?;
        Ok(out.words("Sent. It goes out with the next round of mail."))
    }).await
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

    fn details() -> EventDetails {
        EventDetails { summary: "Five-minute demos from local builders.".into(), place: "Downtown Portland".into(),
            address: "123 SW Main St".into(), url: "https://lu.ma/example".into(), image_url: String::new() }
    }

    /// Slice 8's done-when: a listed event shows on the front page; a citizen who asked for
    /// recaps gets the next one; a broadcast from a link waits for a second lead.
    #[tokio::test]
    async fn a_listed_event_is_public_a_broadcast_from_a_link_waits_and_a_citizen_gets_the_recap() {
        let (_dir, s) = fresh_rest_state(None).await;
        let (nat, yem, pat, quinn) = (contact(&s, "Natalie Lead").await, contact(&s, "Yemaya Co").await,
            contact(&s, "Pat Partner").await, contact(&s, "Quinn Q").await);
        committee(&s, "Chapter leads", vec![nat.clone(), yem.clone()], vec![], true).await;
        let events = committee(&s, "Technical Events", vec![pat.clone()], vec![quinn.clone()], false).await;
        let key = { let _serial = COMMITMENT_LOCK.lock().await; link_key_or_create(&s.paths.root).unwrap() };
        let now = Utc::now();

        // Two people asked to hear from the chapter: Ada wants recaps, Bo wants announcements.
        let join = |name: &str, address: &str, announcements: bool, recaps: bool| JoinBody { name: name.into(),
            address: address.into(), announcements, recaps, committees: vec![] };
        let state = state_of(&s);
        let ada_req = request_join(&state, &join("Ada Newcomer", "ada@front.example", false, true), "fd-1", now).unwrap();
        let bo_req = request_join(&state, &join("Bo Builder", "bo@front.example", true, false), "fd-2", now).unwrap();
        let _serial = COMMITMENT_LOCK.lock().await;
        let ada = confirm_join(&s, &ada_req, now).await.unwrap();
        let bo = confirm_join(&s, &bo_req, now).await.unwrap();

        let date = (now + chrono::Duration::days(40)).with_timezone(&chapter_offset()).format("%Y-%m-%d").to_string();
        let planned = plan_event(&s, PlanBody { title: "Winter demo night".into(), date, time: "18:00".into(),
            committee_id: events.clone(), owner: quinn.party_id.clone(), backup: pat.party_id.clone(), items: None },
            &pat.party_id, AckVia::Link, None, false).await.expect("plan");
        let event_id = planned["event_id"].as_str().unwrap().to_string();

        // Until it is listed, the public sees nothing of it, and there is nothing to announce.
        let view = |s: &RestState| {
            let state = state_of(s);
            let file = read_page_file(&s.paths.root);
            chapter_view(&s.hub_name, &state, &load_book(s).unwrap(), &current_page(&state, file.as_ref()),
                &load_front(&s.paths.root).unwrap(), &Viewer::Visitor, now.with_timezone(&chapter_offset()).date_naive(), now)
        };
        assert!(view(&s).upcoming.is_empty());
        assert_eq!(send_broadcast(&s, &event_id, BroadcastKind::Announcement, &pat.party_id, AckVia::MemberAct, None).await
            .unwrap_err().status, StatusCode::CONFLICT);

        // Someone who doesn't run the event can't list it; details have to be plain and https.
        assert_eq!(list_event(&s, &event_id, &details(), &nat.party_id, AckVia::Link, None).await.map(|_| ()).err().map(|e| e.status),
            None, "a chapter lead may");
        assert_eq!(unlist_event(&s, &event_id, &nat.party_id, AckVia::Link, None).await.map(|_| ()).err().map(|e| e.status), None);
        let outsider = contact_in_lock(&s, "Olu Outside").await;
        assert_eq!(list_event(&s, &event_id, &details(), &outsider, AckVia::Link, None).await.unwrap_err().status, StatusCode::FORBIDDEN);
        let bad = EventDetails { url: "http://insecure.example".into(), ..details() };
        assert_eq!(list_event(&s, &event_id, &bad, &quinn.party_id, AckVia::Link, None).await.unwrap_err().status, StatusCode::BAD_REQUEST);

        // The owner lists it. Now the public sees it, with a real id, a real moment and its details.
        list_event(&s, &event_id, &details(), &quinn.party_id, AckVia::Link, None).await.expect("list");
        let v = view(&s);
        assert_eq!(v.upcoming.len(), 1);
        let up = &v.upcoming[0];
        assert_eq!((up.id.as_str(), up.title.as_str(), up.listed), (event_id.as_str(), "Winter demo night", true));
        assert_eq!((up.place.as_str(), up.address.as_str(), up.link.as_str()), ("Downtown Portland", "123 SW Main St", "https://lu.ma/example"));
        assert_eq!(up.starts_at, Some(state_of(&s).chapter.events[&event_id].starts_at));
        // The hub's own front page reads the same words back as a date.
        let today = now.with_timezone(&chapter_offset()).date_naive();
        let parsed = front_text::parse_when(&up.when, today, front_text::Toward::Ahead).expect("the front page reads the date");
        assert_eq!(Some(parsed.date), up.date);
        // No person is named anywhere in what a visitor gets.
        let text = serde_json::to_string(&v).unwrap();
        for name in ["Natalie", "Yemaya", "Pat Partner", "Quinn", "Ada", "Bo Builder", "front.example"] {
            assert!(!text.contains(name), "the public chapter names {name}");
        }

        // The announcement: only a lead sends it; from a link it waits for a second lead.
        assert_eq!(send_broadcast(&s, &event_id, BroadcastKind::Announcement, &quinn.party_id, AckVia::MemberAct, None).await
            .unwrap_err().status, StatusCode::FORBIDDEN, "the owner isn't a lead");
        let (_, out) = send_broadcast(&s, &event_id, BroadcastKind::Announcement, &pat.party_id, AckVia::Link, None).await.expect("waits");
        let ActOutcome::Waiting { proposal_id, can_step_up, .. } = out else { panic!("a broadcast from a link must wait: {out:?}") };
        assert!(can_step_up, "with their own key the lead could send alone");
        let book = load_book(&s).unwrap();
        let mails = |s: &RestState| broadcast_notices(s, &state_of(s), &book, Some("https://hub.example"), Some(&key), &LinkLifetimesPolicy::default(), Utc::now());
        assert!(mails(&s).is_empty(), "nothing is mailed while it waits");
        // A session waits too; an agent never sends alone.
        // (One waiting announcement is enough: a second ask for the same event is refused once the first is sent.)

        // What waits is these words. If the event is re-listed with other words before the second
        // lead presses confirm, the confirmation is refused: it would mail words they didn't read.
        let moved = EventDetails { place: "Somewhere else entirely".into(), ..details() };
        list_event(&s, &event_id, &moved, &quinn.party_id, AckVia::Link, None).await.expect("re-list");
        let refused = confirm_act(&s, &proposal_id, &nat.party_id, AckVia::Link).await.unwrap_err();
        assert_eq!(refused.status, StatusCode::CONFLICT, "{}", refused.message);
        assert!(refused.message.contains("changed since"), "{}", refused.message);
        assert!(state_of(&s).chapter.broadcasts.is_empty() && mails(&s).is_empty());
        // Put back as it was, the same act can be confirmed.
        list_event(&s, &event_id, &details(), &quinn.party_id, AckVia::Link, None).await.expect("list as before");
        confirm_act(&s, &proposal_id, &nat.party_id, AckVia::Link).await.expect("a second lead confirms");
        let sent = mails(&s);
        assert_eq!(sent.len(), 1, "only Bo asked for announcements: {sent:?}");
        assert_eq!(sent[0].1.party_id, bo);
        assert!(sent[0].3.contains("Winter demo night") && sent[0].3.contains("Downtown Portland") && sent[0].3.contains("https://lu.ma/example"));
        assert!(sent[0].3.contains("https://hub.example/p/"), "every broadcast carries the person's own preferences link");
        assert_eq!(state_of(&s).chapter.broadcasts.values().next().unwrap().audience_count, 1);
        // The record names the words that went out.
        let b = state_of(&s).chapter.broadcasts.values().next().unwrap().clone();
        assert_eq!(Some(b.content_sha256.as_str()), state_of(&s).chapter.events[&event_id].listing.as_ref().map(|p| p.sha256.as_str()));
        // A re-listing after it was sent stops delivery: the new words are nobody's broadcast.
        list_event(&s, &event_id, &moved, &quinn.party_id, AckVia::Link, None).await.expect("re-list");
        assert!(mails(&s).is_empty(), "the changed listing is not mailed under the old confirmation");
        // The event page tells whoever runs it that the mail stopped.
        let controls = |s: &RestState| event_controls(&state_of(s), &book, &load_front(&s.paths.root).unwrap(),
            &load_prefs(&s.paths.root).unwrap(), "tok", &event_id, &pat.party_id, Utc::now());
        assert!(controls(&s).contains("stopped going out when the details changed"));
        assert!(controls(&s).contains("value=\"correction\""), "a lead is offered a way to send the new details");
        // The correction: from a link it waits like any broadcast; with the lead's key it goes, to
        // the people announcements go to, saying the details changed and giving the current ones.
        let (_, out) = send_broadcast(&s, &event_id, BroadcastKind::Correction, &pat.party_id, AckVia::Link, None).await.expect("waits");
        let ActOutcome::Waiting { proposal_id: cp, .. } = out else { panic!("a correction from a link must wait: {out:?}") };
        assert!(mails(&s).is_empty());
        discard_act(&s, &cp, &pat.party_id, AckVia::Link, None).await.expect("discard");
        let (_, out) = send_broadcast(&s, &event_id, BroadcastKind::Correction, &pat.party_id, AckVia::MemberAct, None).await.expect("sent");
        assert!(matches!(out, ActOutcome::Recorded { .. }));
        let fixed = mails(&s);
        assert_eq!(fixed.len(), 1, "{fixed:?}");
        assert_eq!(fixed[0].1.party_id, bo);
        assert!(fixed[0].2.contains("new details for Winter demo night"));
        assert!(fixed[0].3.contains("have changed") && fixed[0].3.contains("Somewhere else entirely"));
        assert!(controls(&s).contains("the new details were sent") && !controls(&s).contains("value=\"correction\""));
        assert_eq!(send_broadcast(&s, &event_id, BroadcastKind::Correction, &pat.party_id, AckVia::MemberAct, None).await
            .unwrap_err().status, StatusCode::CONFLICT, "the same details aren't sent twice");
        list_event(&s, &event_id, &details(), &quinn.party_id, AckVia::Link, None).await.expect("list as before");
        // Put back as first announced: the announcement carries on, the correction stops, and
        // the announced words can't be sent again as a "correction".
        let back = mails(&s);
        assert_eq!(back.len(), 1);
        assert!(back[0].0.starts_with("bcast:") && !back[0].2.contains("new details"));
        assert!(!controls(&s).contains("stopped going out"));
        assert_eq!(send_broadcast(&s, &event_id, BroadcastKind::Correction, &pat.party_id, AckVia::MemberAct, None).await
            .unwrap_err().status, StatusCode::CONFLICT);
        assert_eq!(header_safe("Hub: a\r\nBcc: x"), "Hub: a  Bcc: x");
        // Sent once.
        assert_eq!(send_broadcast(&s, &event_id, BroadcastKind::Announcement, &pat.party_id, AckVia::MemberAct, None).await
            .unwrap_err().status, StatusCode::CONFLICT);

        // The event happens and is closed; then its recap, and the recap goes to Ada.
        assert_eq!(publish_recap(&s, &event_id, &RecapContent { text: "Too early".into(), attended: String::new() }, &quinn.party_id,
            AckVia::Link, None).await.unwrap_err().status, StatusCode::CONFLICT);
        close_event(&s, &event_id, &quinn.party_id, AckVia::Link, None).await.expect("close");
        assert!(view(&s).upcoming.is_empty(), "an event that is over isn't coming up");
        assert_eq!(publish_recap(&s, &event_id, &RecapContent { text: "  ".into(), attended: String::new() }, &quinn.party_id,
            AckVia::Link, None).await.unwrap_err().status, StatusCode::BAD_REQUEST);
        publish_recap(&s, &event_id, &RecapContent { text: "Twelve demos, one room.\n\nThanks to our hosts.".into(), attended: "60+".into() },
            &quinn.party_id, AckVia::Link, None).await.expect("recap");
        let v = view(&s);
        assert_eq!(v.recaps.len(), 1);
        assert_eq!((v.recaps[0].title.as_str(), v.recaps[0].attended.as_str()), ("Winter demo night", "60+"));
        // With the lead's own key, the recap goes out at once, to Ada and not to Bo.
        let (_, out) = send_broadcast(&s, &event_id, BroadcastKind::Recap, &pat.party_id, AckVia::MemberAct, None).await.expect("recap sent");
        assert!(matches!(out, ActOutcome::Recorded { .. }));
        let recap_mail: Vec<_> = mails(&s).into_iter().filter(|m| m.0.starts_with("bcast:") && m.2.contains("what happened")).collect();
        assert_eq!(recap_mail.len(), 1);
        assert_eq!(recap_mail[0].1.party_id, ada);
        assert!(recap_mail[0].3.contains("Twelve demos, one room.") && recap_mail[0].3.contains("60+ came"));
        // Someone who leaves before the carrier runs is not written to.
        citizen_leave(&s, &ada).await.expect("leave");
        let book = load_book(&s).unwrap();
        assert!(broadcast_notices(&s, &state_of(&s), &book, Some("https://hub.example"), Some(&key), &LinkLifetimesPolicy::default(), Utc::now()).iter()
            .all(|m| m.1.party_id != ada));
        // The recap can be taken down, and then the archive is empty.
        unpublish_recap(&s, &event_id, &pat.party_id, AckVia::Link, None).await.expect("down");
        assert!(view(&s).recaps.is_empty());
    }

    /// An announcement stops at the event's start. The event here starts tomorrow, inside the
    /// delivery window, so it is the start that stops it and not the window.
    #[tokio::test]
    async fn an_announcement_is_not_delivered_once_the_event_has_started() {
        let (_dir, s) = fresh_rest_state(None).await;
        let (nat, yem, pat) = (contact(&s, "Natalie Lead").await, contact(&s, "Yemaya Co").await, contact(&s, "Pat Partner").await);
        committee(&s, "Chapter leads", vec![nat.clone(), yem.clone()], vec![], true).await;
        let events = committee(&s, "Events", vec![pat.clone()], vec![], false).await;
        let key = link_key_or_create(&s.paths.root).unwrap();
        let now = Utc::now();
        let _serial = COMMITMENT_LOCK.lock().await;
        let ask = JoinBody { name: "Bo Builder".into(), address: "bo.start@front.example".into(), announcements: true,
            recaps: false, committees: vec![] };
        let req = request_join(&state_of(&s), &ask, "src-start", now).expect("taken");
        let bo = confirm_join(&s, &req, now).await.unwrap();
        let date = (now + chrono::Duration::days(1)).with_timezone(&chapter_offset()).format("%Y-%m-%d").to_string();
        let planned = plan_event(&s, PlanBody { title: "Tomorrow's meetup".into(), date, time: "23:00".into(),
            committee_id: events.clone(), owner: pat.party_id.clone(), backup: nat.party_id.clone(), items: None },
            &pat.party_id, AckVia::Link, None, false).await.expect("plan");
        let event_id = planned["event_id"].as_str().unwrap().to_string();
        list_event(&s, &event_id, &details(), &pat.party_id, AckVia::Link, None).await.expect("list");
        let (_, out) = send_broadcast(&s, &event_id, BroadcastKind::Announcement, &pat.party_id, AckVia::MemberAct, None).await.expect("sent");
        assert!(matches!(out, ActOutcome::Recorded { .. }));
        let book = load_book(&s).unwrap();
        let at = |when: DateTime<Utc>| broadcast_notices(&s, &state_of(&s), &book, Some("https://hub.example"), Some(&key), &LinkLifetimesPolicy::default(), when);
        let starts = state_of(&s).chapter.events[&event_id].starts_at;
        assert!(starts - now < chrono::Duration::days(BROADCAST_WINDOW_DAYS), "the start is inside the delivery window");
        let before = at(starts - chrono::Duration::minutes(1));
        assert_eq!(before.len(), 1);
        assert_eq!(before[0].1.party_id, bo);
        assert!(at(starts + chrono::Duration::minutes(1)).is_empty(), "nothing is announced after it has begun");
        // Re-listed: the page says the edit stopped it only while it would otherwise still go out.
        let moved = EventDetails { place: "Somewhere else entirely".into(), ..details() };
        list_event(&s, &event_id, &moved, &pat.party_id, AckVia::Link, None).await.expect("re-list");
        let controls = |when: DateTime<Utc>| event_controls(&state_of(&s), &book, &load_front(&s.paths.root).unwrap(),
            &load_prefs(&s.paths.root).unwrap(), "tok", &event_id, &pat.party_id, when);
        assert!(controls(starts - chrono::Duration::minutes(1)).contains("stopped going out"));
        let after = controls(starts + chrono::Duration::minutes(1));
        assert!(after.contains("was sent") && !after.contains("stopped going out"), "after the start the edit stopped nothing");
        // The window, apart from the start: an event far off, a broadcast older than the window.
        let b = state_of(&s).chapter.broadcasts.values().next().unwrap().clone();
        // A correction stops at the start as an announcement does; a recap doesn't.
        let ev = state_of(&s).chapter.events[&event_id].clone();
        let (mut fix, mut recap) = (b.clone(), b.clone());
        fix.kind = BroadcastKind::Correction;
        recap.kind = BroadcastKind::Recap;
        assert!(in_flight(&fix, &ev, starts - chrono::Duration::minutes(1)) && !in_flight(&fix, &ev, starts + chrono::Duration::minutes(1)));
        assert!(in_flight(&recap, &ev, starts + chrono::Duration::minutes(1)));
        let mut later = state_of(&s).chapter.events[&event_id].clone();
        later.starts_at = b.at + chrono::Duration::days(30);
        assert!(in_flight(&b, &later, b.at + chrono::Duration::days(BROADCAST_WINDOW_DAYS) - chrono::Duration::minutes(1)));
        assert!(!in_flight(&b, &later, b.at + chrono::Duration::days(BROADCAST_WINDOW_DAYS) + chrono::Duration::minutes(1)));
    }

    /// The date isn't among a listing's words, so nothing about the words says it changed.
    #[tokio::test]
    async fn no_announcement_gives_a_date_nobody_agreed_to_send() {
        let (_dir, s) = fresh_rest_state(None).await;
        let (nat, yem, pat, quinn) = (contact(&s, "Natalie Lead").await, contact(&s, "Yemaya Co").await,
            contact(&s, "Pat Partner").await, contact(&s, "Quinn Q").await);
        committee(&s, "Chapter leads", vec![nat.clone(), yem.clone()], vec![], true).await;
        let events = committee(&s, "Events", vec![pat.clone()], vec![quinn.clone()], false).await;
        let key = link_key_or_create(&s.paths.root).unwrap();
        let now = Utc::now();
        let _serial = COMMITMENT_LOCK.lock().await;
        let ask = JoinBody { name: "Bo Builder".into(), address: "bo.moved@front.example".into(), announcements: true,
            recaps: false, committees: vec![] };
        let req = request_join(&state_of(&s), &ask, "src-moved", now).expect("taken");
        confirm_join(&s, &req, now).await.unwrap();
        let day = |n: i64| (now + chrono::Duration::days(n)).with_timezone(&chapter_offset()).format("%Y-%m-%d").to_string();
        let planned = plan_event(&s, PlanBody { title: "Winter demo night".into(), date: day(40), time: "18:00".into(),
            committee_id: events.clone(), owner: quinn.party_id.clone(), backup: pat.party_id.clone(), items: None },
            &pat.party_id, AckVia::Link, None, false).await.expect("plan");
        let id = planned["event_id"].as_str().unwrap().to_string();
        list_event(&s, &id, &details(), &quinn.party_id, AckVia::Link, None).await.expect("list");
        let book = load_book(&s).unwrap();
        let mails = || broadcast_notices(&s, &state_of(&s), &book, Some("https://hub.example"), Some(&key), &LinkLifetimesPolicy::default(), Utc::now());
        let controls = |when: DateTime<Utc>| event_controls(&state_of(&s), &book, &load_front(&s.paths.root).unwrap(),
            &load_prefs(&s.paths.root).unwrap(), "tok", &id, &pat.party_id, when);
        let to = |n: i64| EventMoveBody { date: day(n), time: String::new() };

        // Waiting for a second lead when the event moves: they would be confirming another date.
        let (_, out) = send_broadcast(&s, &id, BroadcastKind::Announcement, &pat.party_id, AckVia::Link, None).await.expect("waits");
        let ActOutcome::Waiting { proposal_id, .. } = out else { panic!("must wait: {out:?}") };
        assert!(!move_event(&s, &id, &to(47), &quinn.party_id, AckVia::Link, None).await.expect("move").list_has_old_date);
        let refused = confirm_act(&s, &proposal_id, &nat.party_id, AckVia::Link).await.unwrap_err();
        assert!(refused.status == StatusCode::CONFLICT && refused.message.contains("date"), "{}", refused.message);
        assert!(mails().is_empty());

        // Asked again it goes out. Moving the event stops the rest of it, though the words are the same.
        send_broadcast(&s, &id, BroadcastKind::Announcement, &pat.party_id, AckVia::MemberAct, None).await.expect("sent");
        assert_eq!(mails().len(), 1);
        assert_eq!(send_broadcast(&s, &id, BroadcastKind::Correction, &pat.party_id, AckVia::MemberAct, None).await.unwrap_err().status,
            StatusCode::CONFLICT, "nothing has changed yet");
        assert!(move_event(&s, &id, &to(54), &quinn.party_id, AckVia::Link, None).await.expect("move").list_has_old_date);
        assert!(mails().is_empty(), "nothing goes to the list by itself");
        // The committee's lead is told, and offered the correction, however long ago the announcement went.
        let notices = due_notices(&s, &state_of(&s), &book, &NoticeFile::default(), None, None, Utc::now());
        let told = |p: &PartyRef| notices.iter().find(|n| n["notice_id"].as_str().unwrap().starts_with("moved:")
            && n["party_id"] == p.party_id.as_str()).map(|n| n["body"].as_str().unwrap().to_string());
        assert!(told(&pat).expect("the lead hears").contains("told the old date"));
        for when in [Utc::now(), now + chrono::Duration::days(BROADCAST_WINDOW_DAYS + 1)] {
            let c = controls(when);
            assert!(c.contains("The date has changed since") && c.contains("value=\"correction\""), "{c}");
        }

        // The correction carries the new date, once.
        send_broadcast(&s, &id, BroadcastKind::Correction, &pat.party_id, AckVia::MemberAct, None).await.expect("corrected");
        let sent = mails();
        assert_eq!(sent.len(), 1);
        assert!(sent[0].3.contains(&local_time(state_of(&s).chapter.events[&id].starts_at)), "{}", sent[0].3);
        assert!(controls(Utc::now()).contains("the new details were sent"));
        assert_eq!(send_broadcast(&s, &id, BroadcastKind::Correction, &pat.party_id, AckVia::MemberAct, None).await.unwrap_err().status,
            StatusCode::CONFLICT);
        // Moved back to the date first announced: the list has the one in between, so it is corrected again.
        assert!(move_event(&s, &id, &to(47), &quinn.party_id, AckVia::Link, None).await.expect("move").list_has_old_date);
        assert!(mails().is_empty());
        send_broadcast(&s, &id, BroadcastKind::Correction, &pat.party_id, AckVia::MemberAct, None).await.expect("corrected again");
        assert_eq!(mails().len(), 1);
    }

    /// Moved by mistake and moved back, with nothing sent in between: the list has the right date.
    #[tokio::test]
    async fn undoing_a_move_leaves_the_list_alone() {
        let (_dir, s) = fresh_rest_state(None).await;
        let (nat, yem, pat, quinn) = (contact(&s, "Natalie Lead").await, contact(&s, "Yemaya Co").await,
            contact(&s, "Pat Partner").await, contact(&s, "Quinn Q").await);
        committee(&s, "Chapter leads", vec![nat.clone(), yem.clone()], vec![], true).await;
        let events = committee(&s, "Events", vec![pat.clone()], vec![quinn.clone()], false).await;
        let key = link_key_or_create(&s.paths.root).unwrap();
        let now = Utc::now();
        let _serial = COMMITMENT_LOCK.lock().await;
        let ask = JoinBody { name: "Bo Builder".into(), address: "bo.undone@front.example".into(), announcements: true,
            recaps: false, committees: vec![] };
        let req = request_join(&state_of(&s), &ask, "src-undone", now).expect("taken");
        confirm_join(&s, &req, now).await.unwrap();
        let day = |n: i64| (now + chrono::Duration::days(n)).with_timezone(&chapter_offset()).format("%Y-%m-%d").to_string();
        let planned = plan_event(&s, PlanBody { title: "Winter demo night".into(), date: day(40), time: "18:00".into(),
            committee_id: events.clone(), owner: quinn.party_id.clone(), backup: pat.party_id.clone(), items: None },
            &pat.party_id, AckVia::Link, None, false).await.expect("plan");
        let id = planned["event_id"].as_str().unwrap().to_string();
        list_event(&s, &id, &details(), &quinn.party_id, AckVia::Link, None).await.expect("list");
        let book = load_book(&s).unwrap();
        let mails = || broadcast_notices(&s, &state_of(&s), &book, Some("https://hub.example"), Some(&key), &LinkLifetimesPolicy::default(), Utc::now());
        let controls = || event_controls(&state_of(&s), &book, &load_front(&s.paths.root).unwrap(),
            &load_prefs(&s.paths.root).unwrap(), "tok", &id, &pat.party_id, Utc::now());
        let to = |n: i64| EventMoveBody { date: day(n), time: String::new() };
        let told = |p: &PartyRef| due_notices(&s, &state_of(&s), &book, &NoticeFile::default(), None, None, Utc::now()).iter()
            .find(|n| n["notice_id"].as_str().unwrap().starts_with("moved:") && n["party_id"] == p.party_id.as_str())
            .map(|n| n["body"].as_str().unwrap().to_string()).expect("a notice of the move");

        send_broadcast(&s, &id, BroadcastKind::Announcement, &pat.party_id, AckVia::MemberAct, None).await.expect("sent");
        let first = mails();
        assert_eq!(first.len(), 1);
        assert!(move_event(&s, &id, &to(47), &quinn.party_id, AckVia::Link, None).await.expect("move").list_has_old_date);
        assert!(mails().is_empty() && told(&pat).contains("told the old date") && controls().contains("value=\"correction\""));
        // A lead asks for the correction on weak evidence, so it waits for another chapter lead.
        let (_, out) = send_broadcast(&s, &id, BroadcastKind::Correction, &pat.party_id, AckVia::Link, None).await.expect("waits");
        let ActOutcome::Waiting { proposal_id, .. } = out else { panic!("must wait: {out:?}") };

        assert!(!move_event(&s, &id, &to(40), &quinn.party_id, AckVia::Link, None).await.expect("undo").list_has_old_date);
        assert!(!told(&pat).contains("told the old date"), "nothing to put right");
        let page = controls();
        assert!(!page.contains("The date has changed since") && !page.contains("value=\"correction\""), "{page}");
        let again = mails();
        assert_eq!(again.len(), 1, "the rest of the announcement goes out again");
        assert_eq!(again[0].3, first[0].3, "and says what it said");
        for refused in [confirm_act(&s, &proposal_id, &nat.party_id, AckVia::Link).await.map(|_| ()),
            send_broadcast(&s, &id, BroadcastKind::Correction, &pat.party_id, AckVia::MemberAct, None).await.map(|_| ())] {
            assert_eq!(refused.unwrap_err().status, StatusCode::CONFLICT, "there is nothing to correct");
        }
    }

    async fn contact_in_lock(s: &RestState, name: &str) -> String {
        // add_contact takes the lock itself; this is for a test that already holds it.
        let mut book = load_book(s).unwrap();
        let id = Uuid::new_v4().to_string();
        book.contacts.insert(id.clone(), Contact { name: name.into(), address: "olu@example.org".into(), added_at: Utc::now() });
        book.save(&book_path(s)).unwrap();
        id
    }

    #[test]
    fn public_details_are_plain_words_and_https_links() {
        assert!(details().checked().is_ok());
        assert!(EventDetails::default().checked().is_ok(), "every detail is optional");
        for bad in [
            EventDetails { summary: "x".repeat(MAX_SUMMARY + 1), ..Default::default() },
            EventDetails { place: "line\nbreak".into(), ..Default::default() },
            EventDetails { url: "javascript:alert(1)".into(), ..Default::default() },
            EventDetails { image_url: "https://a.example/x y".into(), ..Default::default() },
        ] {
            assert!(bad.checked().is_err(), "{bad:?}");
        }
        assert!(RecapContent { text: "Two paragraphs.\n\nSecond.".into(), attended: String::new() }.checked().is_ok());
        assert!(RecapContent { text: "tab\there".into(), attended: String::new() }.checked().is_err());
        // The digest names the words: change a word and it changes.
        assert_ne!(digest_of(&details()), digest_of(&EventDetails { place: "Elsewhere".into(), ..details() }));
    }
}
