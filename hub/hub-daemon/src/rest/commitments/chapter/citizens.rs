//! Citizens, preferences and who hears what (`hub/docs/PRD_CHAPTER_LEADS_ASKS.md` §3.4, §3.5, §4.4).
//!
//! **Joining** from the chapter's front page gives the base role and nothing else. A citizen
//! *receives* what they asked for: event announcements, recaps, news of the committees they
//! named. They cannot act through the hub.
//!
//! The join form is an unauthenticated write on the public listener that sends mail, so:
//!
//! - **nothing is stored until the address confirms.** A request waits in memory for 48 hours
//!   and is then dropped. The contact book and the record learn of a person only when they
//!   press the button in the mail they received;
//! - **one confirmation mail per address while its request waits** (48 hours, or until the
//!   address confirms): asking again for that address sends nothing and spends no limit. A few
//!   per source per hour, and a cap per day, spent only by mails to an address with nothing
//!   waiting;
//! - **the mail carries nothing the asker typed** but the address it goes to: it greets nobody
//!   by name;
//! - **the form answers the same** whether or not the address is already known or waiting. It
//!   says so when the name or address doesn't read, or a limit is reached: neither says anything
//!   about the address.
//!
//! **Preferences** (which messages, and whether by email at all) live in the operator's
//! `chapter-prefs.json` (0600), beside the contact book and off the record. The record holds
//! only that a preference changed.
//!
//! **Every message is a role's act, and the sender never supplies addresses** (§3.5).
//! [`audience`] computes who hears a message from the role's scope and each person's own
//! preferences.

use super::*;
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

const JOIN_LABEL: &[u8] = b"web4-hub join v1\n";
const PREFS_LABEL: &[u8] = b"web4-hub prefs v1\n";
/// A preferences link minted after its person signed out everywhere: it also names their epoch.
const PREFS_EPOCH_LABEL: &[u8] = b"web4-hub prefs v2\n";
// A preferences link rides in every message a citizen gets, so it is long-lived (the law's
// `preferences` lifetime, at least 30 days). It changes only that person's own preferences, and
// can erase only them. Once its person signs out everywhere it does one thing only: stop the
// chapter's email to them ([`PrefsLink::earlier`]).
const DEFAULT_JOINS_PER_SOURCE_PER_HOUR: usize = 5;
const DEFAULT_JOINS_PER_DAY: usize = 50;
const MAX_NAME_LEN: usize = 80;
const MAX_ADDRESS_LEN: usize = 200;

/// How, and about what, one person wants to hear from the chapter.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct Prefs {
    /// Reach me by email. Off: the chapter doesn't write to me at all.
    #[serde(default = "yes")]
    pub email: bool,
    /// Event announcements.
    #[serde(default)]
    pub announcements: bool,
    /// Recaps after events.
    #[serde(default)]
    pub recaps: bool,
    /// Committees whose news I asked for, by id.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub committees: Vec<String>,
}

fn yes() -> bool {
    true
}

impl Default for Prefs {
    /// Someone who never chose: reachable by email about their own jobs, and nothing broadcast.
    /// Nobody hears an announcement they didn't ask for.
    fn default() -> Self {
        Prefs { email: true, announcements: false, recaps: false, committees: Vec::new() }
    }
}

#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub(crate) struct PrefsFile {
    #[serde(default)]
    pub prefs: BTreeMap<String, Prefs>,
}

fn prefs_path(root: &std::path::Path) -> std::path::PathBuf {
    root.join("chapter-prefs.json")
}

pub(crate) fn load_prefs(root: &std::path::Path) -> Result<PrefsFile, ApiError> {
    match std::fs::read(prefs_path(root)) {
        Ok(b) => serde_json::from_slice(&b).map_err(|e| ApiError::internal(anyhow::anyhow!("prefs file: {e}"))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(PrefsFile::default()),
        Err(e) => Err(ApiError::internal(e.into())),
    }
}

fn save_prefs(root: &std::path::Path, f: &PrefsFile) -> Result<(), ApiError> {
    let bytes = serde_json::to_vec_pretty(f).map_err(|e| ApiError::internal(e.into()))?;
    hub_lib::atomic_file::write_atomic_mode(&prefs_path(root), bytes, 0o600).map_err(ApiError::internal)
}

// ---------------------------------------------------------------------------------------------
// Joining
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct JoinBody {
    pub name: String,
    pub address: String,
    #[serde(default)]
    pub announcements: bool,
    #[serde(default)]
    pub recaps: bool,
    #[serde(default)]
    pub committees: Vec<String>,
}

#[derive(Clone, Debug)]
struct PendingJoin {
    name: String,
    address: String,
    prefs: Prefs,
    expires: DateTime<Utc>,
    /// How long its confirmation link works, as the law said when it was asked for (R10).
    lifetime: Lifetime,
}

static JOINS: LazyLock<Mutex<HashMap<String, PendingJoin>>> = LazyLock::new(Default::default);
static JOIN_SOURCES: LazyLock<Mutex<HashMap<String, Vec<DateTime<Utc>>>>> = LazyLock::new(Default::default);
static JOIN_DAY: LazyLock<Mutex<Vec<DateTime<Utc>>>> = LazyLock::new(Default::default);

/// The two limits on join requests that the host sets.
///
/// A source is the address a request came from, so a room of people on one network is one
/// source. A chapter that asks a room to join raises the per-source limit for the evening
/// (`HUB_CHAPTER_JOINS_PER_SOURCE_PER_HOUR`); the daily cap (`HUB_CHAPTER_JOINS_PER_DAY`) still
/// bounds the mail the hub sends. A value that doesn't read as a number leaves the default.
#[derive(Clone, Copy, Debug)]
struct JoinLimits {
    per_source_per_hour: usize,
    per_day: usize,
    /// The law's `join_confirm` lifetime: not the host's to set, but carried here with the limits.
    lifetime: Lifetime,
}

impl JoinLimits {
    fn from_env() -> Self {
        Self::read(|name| std::env::var(name).ok())
    }

    fn read(var: impl Fn(&str) -> Option<String>) -> Self {
        let number = |name: &str, default: usize| var(name).and_then(|v| v.trim().parse().ok()).unwrap_or(default);
        Self {
            per_source_per_hour: number("HUB_CHAPTER_JOINS_PER_SOURCE_PER_HOUR", DEFAULT_JOINS_PER_SOURCE_PER_HOUR),
            per_day: number("HUB_CHAPTER_JOINS_PER_DAY", DEFAULT_JOINS_PER_DAY),
            lifetime: LinkKind::JoinConfirm.default_lifetime(),
        }
    }
}

fn random_join_id() -> String {
    let mut b = [0u8; 16];
    rand::RngCore::fill_bytes(&mut rand::rngs::OsRng, &mut b);
    hex::encode(b)
}

fn plain_line(s: &str, max: usize) -> Option<String> {
    let t = s.trim();
    (!t.is_empty() && t.chars().count() <= max && !t.chars().any(char::is_control)).then(|| t.to_string())
}

fn plausible_address(s: &str) -> Option<String> {
    let t = plain_line(s, MAX_ADDRESS_LEN)?.to_lowercase();
    let (local, domain) = t.split_once('@')?;
    (!local.is_empty() && domain.contains('.') && !domain.starts_with('.') && !domain.ends_with('.')
        && !t.contains(char::is_whitespace) && t.matches('@').count() == 1).then_some(t)
}

/// Why a join request was not taken up. The form shows the same page for all of them: these are
/// for the log and the tests.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum JoinHeld {
    /// The name or the address didn't read.
    Unreadable,
    /// That address already has a request waiting. Nothing more is sent, and no limit is spent.
    AlreadyWaiting,
    /// Too many from one source in the last hour.
    SourceLimit,
    /// The chapter's daily cap is reached.
    DayLimit,
}

/// Take a join request. Nothing is stored anywhere a restart would keep: the request waits in
/// memory until its address confirms.
///
/// surface: join request   act: queue one confirmation mail to an address someone typed
/// S: low/reversible [construct: one mail; nothing on the record or in the contact book]
/// R: n/a [construct: the public listener; anyone may ask]
/// W: n/a [construct: no identity is claimed; the limits are the control: one mail per address while
///    its request waits, a limit per source per hour and a daily cap, both the operator's to set,
///    spent only by a mail actually queued]
/// O: pass [construct: the limits are checked before the request is kept]
/// A: n/a [construct: nothing is recorded until the address confirms]
/// V: present [construct: the daily cap and the per-source limit; the operator can set either to 0]
/// verdict: PASS
///
/// The confirmation works for the law's `join_confirm` lifetime (R10).
fn request_join_ruled(state: &HubState, body: &JoinBody, source: &str, now: DateTime<Utc>, rules: &LinkLifetimesPolicy)
    -> Result<String, JoinHeld>
{
    request_join_within(state, body, source, now, JoinLimits { lifetime: rules.of(LinkKind::JoinConfirm), ..JoinLimits::from_env() })
}

/// [`request_join_ruled`] under the default lifetimes. Tests only.
#[cfg(test)]
pub(crate) fn request_join(state: &HubState, body: &JoinBody, source: &str, now: DateTime<Utc>) -> Result<String, JoinHeld> {
    request_join_ruled(state, body, source, now, &LinkLifetimesPolicy::default())
}

fn request_join_within(state: &HubState, body: &JoinBody, source: &str, now: DateTime<Utc>, limits: JoinLimits)
    -> Result<String, JoinHeld>
{
    let (Some(name), Some(address)) = (plain_line(&body.name, MAX_NAME_LEN), plausible_address(&body.address)) else {
        return Err(JoinHeld::Unreadable);
    };
    let mut joins = JOINS.lock().expect("joins");
    joins.retain(|_, j| j.expires > now);
    // Checked before any limit is spent: a repeat sends nothing, so it costs nothing.
    if joins.values().any(|j| j.address == address) {
        return Err(JoinHeld::AlreadyWaiting);
    }
    {
        let mut sources = JOIN_SOURCES.lock().expect("sources");
        sources.retain(|_, v| { v.retain(|t| *t > now - chrono::Duration::hours(1)); !v.is_empty() });
        let seen = sources.entry(source.to_string()).or_default();
        if seen.len() >= limits.per_source_per_hour {
            return Err(JoinHeld::SourceLimit);
        }
        let mut day = JOIN_DAY.lock().expect("day");
        day.retain(|t| *t > now - chrono::Duration::hours(24));
        if day.len() >= limits.per_day {
            return Err(JoinHeld::DayLimit);
        }
        seen.push(now);
        day.push(now);
    }
    // Only committees the chapter has, and never the one that answers its email.
    let committees: Vec<String> = body.committees.iter()
        .filter(|id| state.chapter.committees.get(*id).is_some_and(|k| !k.retired && !k.inbox))
        .cloned().collect();
    let id = random_join_id();
    joins.insert(id.clone(), PendingJoin { name, address,
        prefs: Prefs { email: true, announcements: body.announcements, recaps: body.recaps, committees },
        // A join confirmation always has a clock: the law cannot set until_used for it.
        expires: now + limits.lifetime.duration().unwrap_or_else(|| chrono::Duration::hours(48)),
        lifetime: limits.lifetime });
    Ok(id)
}

/// The confirmation mails the carrier should send now. They go to an address nobody has
/// confirmed yet, so each is sent for the role that admits people (the chapter's leads), once.
pub(crate) fn join_notices(hub_name: &str, base: Option<&str>, key: Option<&[u8; 32]>, now: DateTime<Utc>) -> Vec<serde_json::Value> {
    let (Some(base), Some(key)) = (base, key) else { return Vec::new() };
    JOINS.lock().expect("joins").iter().filter(|(_, j)| j.expires > now).map(|(id, j)| {
        let token = mint_token(JOIN_LABEL, key, &[id], j.expires);
        serde_json::json!({
            "notice_id": format!("join:{id}"), "address": j.address, "for_role": "chapter_leads",
            "subject": format!("Confirm you want to hear from {hub_name}"),
            // No greeting by name: the name is whatever the asker typed, and this mail goes to an
            // address nobody has confirmed. It carries only the hub's own words and the link.
            "body": format!("Hello,\n\nSomeone, probably you, asked to hear from {hub_name} at this address.\n\n\
                To confirm, open this link and press the button:\n\n  {base}/join/confirm/{token}\n\n\
                If it wasn't you, do nothing. This link works for {}; then the request is dropped and nothing is kept.",
                j.lifetime.spoken()),
        })
    }).collect()
}

const JOIN_THANKS: &str = "<h1>Check your email</h1><p>We've sent a link to confirm. Nothing is kept until you press \
    the button in that email, and the request is dropped after two days.</p>";

/// A page of joining or of a person's preferences, in the front page's look ([`flyer_page`]).
/// These pages carry a link that acts for a party, so they keep the key pages' policy.
fn flyer_response(s: &RestState, status: StatusCode, title: &str, body: &str) -> axum::response::Response {
    use axum::response::IntoResponse;
    let page = flyer_page(&s.hub_name, title, body);
    (status, [(axum::http::header::CACHE_CONTROL, "no-store"), (axum::http::header::REFERRER_POLICY, "no-referrer"),
        (axum::http::header::CONTENT_SECURITY_POLICY, KEY_PAGE_CSP)], axum::response::Html(page)).into_response()
}

/// `GET /join`: the join form.
pub(crate) async fn join_page(State(s): State<RestState>) -> axum::response::Response {
    let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
    let mut committees: Vec<&Committee> = state.chapter.live_committees().filter(|k| !k.inbox).collect();
    committees.sort_by_key(|k| k.name.to_lowercase());
    let mut boxes: String = committees.iter().map(|k| format!(
        "<label class=\"pick\"><input type=\"checkbox\" name=\"committee_{}\"><span>{}</span></label>", esc(&k.committee_id), esc(&k.name))).collect();
    if !boxes.is_empty() {
        boxes.insert_str(0, "<p class=\"picks-sub\">What a committee is up to</p>");
    }
    flyer_response(&s, StatusCode::OK, &format!("Join {}", s.hub_name), &format!(
        "<p class=\"label\">Join the list</p><h1>Hear from <em>{chapter}</em></h1>\
         <p class=\"intro\">Upcoming events and what happened, by email.</p>\
         <form method=\"post\" action=\"/join\" class=\"fields\">\
         <label class=\"field\"><span>Your name</span><input name=\"name\" required maxlength=\"{MAX_NAME_LEN}\" autocomplete=\"name\"></label>\
         <label class=\"field\"><span>Email</span><input type=\"email\" name=\"address\" required maxlength=\"{MAX_ADDRESS_LEN}\" autocomplete=\"email\"></label>\
         <fieldset class=\"picks\"><legend>Tell me about</legend>\
         <label class=\"pick\"><input type=\"checkbox\" name=\"announcements\" checked><span>Upcoming events</span></label>\
         <label class=\"pick\"><input type=\"checkbox\" name=\"recaps\" checked><span>What happened at events</span></label>{boxes}</fieldset>\
         <button>Join</button>\
         <p class=\"note\">We'll email you a link to confirm. You can change this or leave at any time, from a link in every email.</p>\
         </form>", chapter = esc(&s.hub_name)))
}

/// Where a request came from, for the per-source limit: the forwarding header when the hub sits
/// behind its tunnel (every request then arrives from this machine), else the peer.
async fn take_join(s: &RestState, body: JoinBody, source: String) -> Result<(), JoinHeld> {
    let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
    match request_join_ruled(&state, &body, &source, Utc::now(), &link_rules(s).await) {
        Ok(_) => Ok(()),
        // The same answer as a new request: a confirmation for this address is already out.
        Err(JoinHeld::AlreadyWaiting) => Ok(()),
        Err(why) => {
            tracing::info!(?why, "a join request was not taken up");
            Err(why)
        }
    }
}

/// What the asker is told when a request isn't taken up. None of these depends on the address.
fn join_held_answer(why: JoinHeld) -> (StatusCode, &'static str, &'static str) {
    match why {
        JoinHeld::Unreadable => (StatusCode::BAD_REQUEST, "unreadable",
            "That name or email address didn't read. A name is one line of up to 80 characters."),
        JoinHeld::SourceLimit => (StatusCode::TOO_MANY_REQUESTS, "too_many_from_here",
            "Too many join requests have come from this network in the last hour. Please try again in an hour, \
             or ask one of the chapter's leads to add you."),
        JoinHeld::DayLimit => (StatusCode::SERVICE_UNAVAILABLE, "daily_limit",
            "The chapter has sent as many confirmation emails as it can today. Please try again tomorrow."),
        // Not a refusal: [`take_join`] answers it as taken up. Here only so the match is whole.
        JoinHeld::AlreadyWaiting => (StatusCode::ACCEPTED, "check_your_email", "A confirmation email is on its way."),
    }
}

/// `POST /join`: the form. A request taken up and a repeat for a waiting address get the same
/// page; a name or address that doesn't read, or a limit, is said plainly.
pub(crate) async fn join_post(
    State(s): State<RestState>, ConnectInfo(peer): ConnectInfo<SocketAddr>, headers: axum::http::HeaderMap,
    axum::extract::Form(form): axum::extract::Form<HashMap<String, String>>,
) -> axum::response::Response {
    let on = |k: &str| form.get(k).is_some_and(|v| !v.is_empty());
    let body = JoinBody {
        name: form.get("name").cloned().unwrap_or_default(),
        address: form.get("address").cloned().unwrap_or_default(),
        announcements: on("announcements"), recaps: on("recaps"),
        committees: form.keys().filter_map(|k| k.strip_prefix("committee_")).map(str::to_string).collect(),
    };
    match take_join(&s, body, source_of(&headers, &peer)).await {
        Ok(()) => flyer_response(&s, StatusCode::OK, "Check your email", JOIN_THANKS),
        Err(why) => {
            let (status, _, said) = join_held_answer(why);
            flyer_response(&s, status, "Not sent", &format!("<h1>Not sent</h1><p>{}</p><p><a href=\"/join\">Back to the form</a></p>", esc(said)))
        }
    }
}

/// `POST /app/v1/join`: the same, for a client. It needs no session, and answers the same
/// whether or not the address is known or waiting.
pub(crate) async fn app_join(
    State(s): State<RestState>, ConnectInfo(peer): ConnectInfo<SocketAddr>, headers: axum::http::HeaderMap,
    Json(body): Json<JoinBody>,
) -> axum::response::Response {
    use axum::response::IntoResponse;
    let (status, result) = match take_join(&s, body, source_of(&headers, &peer)).await {
        Ok(()) => (StatusCode::ACCEPTED, serde_json::json!({ "result": "check_your_email" })),
        Err(why) => {
            let (status, result, said) = join_held_answer(why);
            (status, serde_json::json!({ "result": result, "message": said }))
        }
    };
    (status, [(axum::http::header::CACHE_CONTROL, "no-store")], Json(result)).into_response()
}

async fn read_join(s: &RestState, token: &str, now: DateTime<Utc>) -> Result<(String, [u8; 32]), axum::response::Response> {
    let Ok(Some(key)) = read_link_key(&s.paths.root) else { return Err(link_error_page(LinkError::Invalid)) };
    match read_token(JOIN_LABEL, &key, token, 1, now) {
        Ok((f, _)) => Ok((f[0].clone(), key)),
        Err(LinkError::Expired) => Err(link_expired_page(LinkKind::JoinConfirm, &link_rules(s).await)),
        Err(e) => Err(link_error_page(e)),
    }
}

/// `GET /join/confirm/:token`: the link in the confirmation mail. Opening it shows a button and
/// changes nothing, so a mail scanner that fetches it joins nobody.
pub(crate) async fn join_confirm_page(State(s): State<RestState>, Path(token): Path<String>) -> axum::response::Response {
    let now = Utc::now();
    let (id, _) = match read_join(&s, &token, now).await {
        Ok(v) => v,
        Err(page) => return page,
    };
    if !JOINS.lock().expect("joins").get(&id).is_some_and(|j| j.expires > now) {
        return flyer_response(&s, StatusCode::GONE, "Ask again", "<h1>That link is used or too old</h1><p><a href=\"/join\">Join again</a></p>");
    }
    flyer_response(&s, StatusCode::OK, "Confirm", &format!(
        "<p class=\"label\">One more step</p><h1>Hear from <em>{chapter}?</em></h1>\
         <form method=\"post\" action=\"/join/confirm/{token}\"><button>Yes, add me</button></form>\
         <p class=\"muted\">Not you? Close this page. Nothing is kept.</p>", chapter = esc(&s.hub_name), token = esc(&token)))
}

/// Confirm a join: the first moment anything is stored. The caller holds [`COMMITMENT_LOCK`].
///
/// surface: chapter_citizen_joined   act: add a person who confirmed their address as someone the chapter writes to
/// S: low/reversible [construct: they leave from any message; leaving erases them]
/// R: n/a   W: pass [construct: the join token's MAC, mailed to the address being confirmed, opened and then
///    posted; it gives the base role only: a citizen is on no committee and holds no job]
/// O: pass [construct: the request is taken out of memory first, so a confirmation is used once]
///    Known state: if the record append fails after the contact book and preferences are saved, the
///    link is already used. The person is then in the book and gets mail, but has no
///    chapter_citizen_joined and can't act. Joining again with the same address repairs it.
/// A: pass [construct: ChapterCitizenJoined carries the opaque id; name and address go to the contact book, off the record]
/// V: n/a
/// verdict: PASS
pub(crate) async fn confirm_join(s: &RestState, id: &str, now: DateTime<Utc>) -> Result<String, ApiError> {
    let Some(j) = JOINS.lock().expect("joins").remove(id).filter(|j| j.expires > now) else {
        return Err(ApiError { status: StatusCode::GONE, message: "that link is used or too old".into() });
    };
    let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
    let mut book = load_book(s)?;
    // Someone the chapter already knows by this address keeps their one entry.
    let known = book.holder_of(&j.address).map(|p| p.party_id);
    let party_id = match known {
        Some(id) => id,
        None => {
            let id = Uuid::new_v4().to_string();
            book.contacts.insert(id.clone(), Contact { name: j.name.clone(), address: j.address.clone(), added_at: now });
            book.save(&book_path(s)).map_err(ApiError::internal)?;
            id
        }
    };
    let me = state.invites.canonical_id(&party_id);
    let mut file = load_prefs(&s.paths.root)?;
    // Someone who already chose keeps every choice: a join can only add to what they hear about.
    let prefs = match file.prefs.get(&me) {
        Some(old) => join_adds_to(old, &j.prefs),
        None => j.prefs,
    };
    file.prefs.insert(me.clone(), prefs);
    save_prefs(&s.paths.root, &file)?;
    // Someone already on a committee is a chapter person: they asked for more mail, nothing else.
    if !knows(&state, &me) && !state.chapter.citizens.contains(&me) {
        chapter_witness(s, HubEvent::ChapterCitizenJoined { party_id: me.clone(), via: AckVia::Link }).await?;
    }
    Ok(me)
}

/// What a person's preferences become when they join again: everything they had, plus what the
/// form asked for. Email stays as they set it: the form can't turn back on what they turned off.
fn join_adds_to(old: &Prefs, asked: &Prefs) -> Prefs {
    let mut committees = old.committees.clone();
    for k in &asked.committees {
        if !committees.contains(k) {
            committees.push(k.clone());
        }
    }
    Prefs { email: old.email, announcements: old.announcements || asked.announcements, recaps: old.recaps || asked.recaps, committees }
}

/// `POST /join/confirm/:token`
pub(crate) async fn join_confirm(State(s): State<RestState>, Path(token): Path<String>) -> axum::response::Response {
    let now = Utc::now();
    let (id, key) = match read_join(&s, &token, now).await {
        Ok(v) => v,
        Err(page) => return page,
    };
    let _serial = COMMITMENT_LOCK.lock().await;
    match confirm_join(&s, &id, now).await {
        Ok(me) => flyer_response(&s, StatusCode::OK, "You're in", &format!(
            "<h1>You're in</h1><p>You'll hear from {} about what you picked.</p>\
             <p><a href=\"/p/{}\">Change what you hear about, or leave</a></p><p><a href=\"/\">Back to the front page</a></p>",
            esc(&s.hub_name), esc(&mint_prefs_for(&key, &me, epoch_now(&s, &me).await, &link_rules(&s).await, now)))),
        Err(e) if e.status == StatusCode::GONE => flyer_response(&s, StatusCode::GONE, "Ask again",
            "<h1>That link is used or too old</h1><p><a href=\"/join\">Join again</a></p>"),
        Err(e) => {
            tracing::warn!("join not confirmed: {}", e.message);
            flyer_response(&s, StatusCode::SERVICE_UNAVAILABLE, "Not saved", "<h1>That didn't save just now. Please try the link again later.</h1>")
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Preferences
// ---------------------------------------------------------------------------------------------

/// A preferences link for someone who has never signed out everywhere (epoch 0). Tests only.
#[cfg(test)]
pub(crate) fn mint_prefs(key: &[u8; 32], party_id: &str, now: DateTime<Utc>) -> String {
    mint_prefs_at(key, party_id, 0, now)
}

/// A person's own preferences link, in their current epoch ([`party_epoch`]). It rides in every
/// broadcast they get.
/// It works for the law's `preferences` lifetime (R10).
pub(crate) fn mint_prefs_for(key: &[u8; 32], party_id: &str, epoch: u64, rules: &LinkLifetimesPolicy, now: DateTime<Utc>) -> String {
    mint_token_at(PREFS_LABEL, PREFS_EPOCH_LABEL, key, &[party_id], epoch, clock_of(rules, LinkKind::Preferences, now))
}

/// [`mint_prefs_for`] under the default lifetimes. Tests only.
#[cfg(test)]
pub(crate) fn mint_prefs_at(key: &[u8; 32], party_id: &str, epoch: u64, now: DateTime<Utc>) -> String {
    mint_prefs_for(key, party_id, epoch, &LinkLifetimesPolicy::default(), now)
}

pub(crate) fn prefs_url(state: &HubState, base: &str, key: &[u8; 32], party_id: &str, rules: &LinkLifetimesPolicy,
    now: DateTime<Utc>) -> String
{
    format!("{base}/p/{}", mint_prefs_for(key, party_id, party_epoch(state, party_id), rules, now))
}

async fn epoch_now(s: &RestState, party_id: &str) -> u64 {
    let ledger = s.ledger.lock().await;
    party_epoch(&s.projected(&ledger), party_id)
}

/// The preferences in force for a person: what they chose, or the default for someone who
/// never did.
pub(crate) fn prefs_of(file: &PrefsFile, party_id: &str) -> Prefs {
    file.prefs.get(party_id).cloned().unwrap_or_default()
}

/// Whether a person holds an open job as its owner or its backup. Such a person has to stay
/// reachable: the silence ladder can't nudge someone the chapter may not write to.
fn holds_open_job(state: &HubState, me: &str) -> bool {
    state.commitments.values().any(|c| c.is_open() && (c.owner.party_id == me || c.backup.party_id == me))
}

/// Change a person's own preferences. The caller holds [`COMMITMENT_LOCK`].
///
/// surface: chapter_prefs_changed   act: a person changes how, and about what, the chapter reaches them
/// S: low/reversible   R: n/a
/// W: pass [construct: only one's own; a person holding an open job can't turn their last channel off]
/// O: pass [construct: the rule is checked before the file is written]
/// A: pass [construct: ChapterPrefsChanged records that it changed, by whom and how; not what it changed to]
/// V: n/a
/// verdict: PASS
pub(crate) async fn set_prefs(s: &RestState, me: &str, mut prefs: Prefs, via: AckVia, digest: Option<String>) -> Result<u64, ApiError> {
    let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
    if !knows(&state, me) && !state.chapter.citizens.contains(me) {
        return Err(ApiError { status: StatusCode::FORBIDDEN, message: "you're not on the chapter's list".into() });
    }
    if !prefs.email && holds_open_job(&state, me) {
        return Err(ApiError::conflict(
            "you hold a job right now, so the chapter has to be able to reach you. Hand your jobs on first, then turn email off."));
    }
    prefs.committees.retain(|id| state.chapter.committees.get(id).is_some_and(|k| !k.retired && !k.inbox));
    prefs.committees.sort();
    prefs.committees.dedup();
    let mut file = load_prefs(&s.paths.root)?;
    file.prefs.insert(me.to_string(), prefs);
    save_prefs(&s.paths.root, &file)?;
    chapter_witness(s, HubEvent::ChapterPrefsChanged { party_id: me.to_string(), via, link_digest: digest }).await
}

/// A citizen leaves: they hear nothing more, and their name and address are erased. The caller
/// holds [`COMMITMENT_LOCK`]. (Someone on a committee leaves from their chapter page instead.)
pub(crate) async fn citizen_leave(s: &RestState, me: &str) -> Result<(), ApiError> {
    let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
    if knows(&state, me) {
        return Err(ApiError::conflict("you're on a committee: leave from your own chapter page, so your jobs are handed on"));
    }
    if state.chapter.citizens.contains(me) {
        chapter_witness(s, HubEvent::ChapterCitizenLeft { party_id: me.to_string(), via: AckVia::Link }).await?;
    }
    let mut file = load_prefs(&s.paths.root)?;
    if file.prefs.remove(me).is_some() {
        save_prefs(&s.paths.root, &file)?;
    }
    let mut book = load_book(s)?;
    let contact_id = state.invites.contact_of(me).map(str::to_string).unwrap_or_else(|| me.to_string());
    let had_extras = book.extra.iter().any(|e| e.party.party_id == contact_id || e.party.party_id == me);
    book.erase_extras(&contact_id);
    book.erase_extras(me);
    if book.contacts.remove(&contact_id).is_some() || had_extras {
        book.save(&book_path(s)).map_err(ApiError::internal)?;
    }
    Ok(())
}

/// A verified preferences link.
struct PrefsLink {
    party_id: String,
    digest: String,
    /// Minted before its person last signed out everywhere. Such a link still stops the
    /// chapter's email (an unsubscribe in an old message keeps working), and does nothing else:
    /// it shows nothing, changes nothing else, and can't erase anyone.
    earlier: bool,
}

async fn read_prefs_token(s: &RestState, token: &str) -> Result<PrefsLink, axum::response::Response> {
    let Ok(Some(key)) = read_link_key(&s.paths.root) else { return Err(link_error_page(LinkError::Invalid)) };
    match read_token_at(PREFS_LABEL, PREFS_EPOCH_LABEL, &key, token, 1, Utc::now()) {
        Ok((mut f, digest, epoch)) => {
            let party_id = f.pop().expect("one field");
            let earlier = epoch != epoch_now(s, &party_id).await;
            Ok(PrefsLink { party_id, digest, earlier })
        }
        Err(LinkError::Expired) => Err(link_expired_page(LinkKind::Preferences, &link_rules(s).await)),
        Err(e) => Err(link_error_page(e)),
    }
}

/// The page an earlier preferences link shows: one button, which stops the email.
fn earlier_prefs_page(s: &RestState, token: &str) -> axum::response::Response {
    flyer_response(s, StatusCode::OK, "Stop the email", &format!(
        "<p class=\"label\">An older link</p><h1>Stop the chapter's email?</h1>\
         <p>This link is from before you signed out everywhere, so it can only stop the chapter's email to you. \
         To change anything else, use the link in your latest email from the chapter.</p>\
         <form method=\"post\" action=\"/p/{t}\"><button>Stop emailing me</button></form>",
        t = esc(token)))
}

/// `GET /p/:token`: a person's own preferences.
pub(crate) async fn prefs_page(State(s): State<RestState>, Path(token): Path<String>) -> axum::response::Response {
    let link = match read_prefs_token(&s, &token).await {
        Ok(v) => v,
        Err(page) => return page,
    };
    if link.earlier {
        return earlier_prefs_page(&s, &token);
    }
    let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
    let me = state.invites.canonical_id(&link.party_id);
    let person = knows(&state, &me);
    if !person && !state.chapter.citizens.contains(&me) {
        return flyer_response(&s, StatusCode::OK, &s.hub_name, "<h1>You're not on the chapter's list</h1><p><a href=\"/join\">Join</a></p>");
    }
    let p = prefs_of(&load_prefs(&s.paths.root).unwrap_or_default(), &me);
    let tick = |on: bool| if on { " checked" } else { "" };
    let mut committees: Vec<&Committee> = state.chapter.live_committees().filter(|k| !k.inbox).collect();
    committees.sort_by_key(|k| k.name.to_lowercase());
    let mut boxes: String = committees.iter().map(|k| format!(
        "<label class=\"pick\"><input type=\"checkbox\" name=\"committee_{}\"{}><span>{}</span></label>",
        esc(&k.committee_id), tick(p.committees.contains(&k.committee_id)), esc(&k.name))).collect();
    if !boxes.is_empty() {
        boxes.insert_str(0, "<p class=\"picks-sub\">What a committee is up to</p>");
    }
    let t = esc(&token);
    let leave = if person {
        "<p class=\"muted\">You're on a committee. To leave the chapter, use \"Not for you?\" on your chapter page, \
         so your jobs are handed on.</p>".to_string()
    } else {
        format!("<p class=\"leave\"><a href=\"/p/{t}/leave\">Stop hearing from us and erase me</a></p>")
    };
    flyer_response(&s, StatusCode::OK, "What you hear about", &format!(
        "<p class=\"label\">Your choices</p><h1>What you hear about</h1>\
         <form method=\"post\" action=\"/p/{t}\" class=\"fields\">\
         <fieldset class=\"picks\"><legend>Tell me about</legend>\
         <label class=\"pick\"><input type=\"checkbox\" name=\"announcements\"{a}><span>Upcoming events</span></label>\
         <label class=\"pick\"><input type=\"checkbox\" name=\"recaps\"{r}><span>What happened at events</span></label>{boxes}</fieldset>\
         <fieldset class=\"picks\"><legend>How</legend>\
         <label class=\"pick\"><input type=\"checkbox\" name=\"email\"{e}><span>By email</span></label>\
         <p class=\"note\">Email is the only way the chapter can write today. Slack and text are planned.</p></fieldset>\
         <button>Save</button></form>{leave}",
        a = tick(p.announcements), r = tick(p.recaps), e = tick(p.email)))
}

/// `POST /p/:token`
pub(crate) async fn prefs_post(
    State(s): State<RestState>, Path(token): Path<String>,
    axum::extract::Form(form): axum::extract::Form<HashMap<String, String>>,
) -> axum::response::Response {
    let link = match read_prefs_token(&s, &token).await {
        Ok(v) => v,
        Err(page) => return page,
    };
    let on = |k: &str| form.get(k).is_some_and(|v| !v.is_empty());
    let _serial = COMMITMENT_LOCK.lock().await;
    let me = { let ledger = s.ledger.lock().await; s.projected(&ledger).invites.canonical_id(&link.party_id) };
    let back = format!("<p><a href=\"/p/{}\">Back</a></p>", esc(&token));
    let prefs = if link.earlier {
        // An earlier link stops the email and nothing else, whatever the form says.
        let old = match load_prefs(&s.paths.root) {
            Ok(f) => prefs_of(&f, &me),
            Err(_) => return flyer_response(&s, StatusCode::SERVICE_UNAVAILABLE, "Not saved",
                &format!("<h1>That didn't save just now. Please try again later.</h1>{back}")),
        };
        Prefs { email: false, ..old }
    } else {
        Prefs { email: on("email"), announcements: on("announcements"), recaps: on("recaps"),
            committees: form.keys().filter_map(|k| k.strip_prefix("committee_")).map(str::to_string).collect() }
    };
    match set_prefs(&s, &me, prefs, AckVia::Link, Some(link.digest)).await {
        Ok(_) => flyer_response(&s, StatusCode::OK, "Saved", &format!("<h1>Saved</h1>{back}")),
        Err(e) if e.status.is_server_error() => flyer_response(&s, StatusCode::SERVICE_UNAVAILABLE, "Not saved",
            &format!("<h1>That didn't save just now. Please try again later.</h1>{back}")),
        Err(e) => flyer_response(&s, e.status, "Not saved", &format!("<h1>Not saved: {}</h1>{back}", esc(&e.message))),
    }
}

/// `GET /p/:token/leave`: ask before erasing. A preferences link rides in every message for a
/// long time, and leaving can't be undone, so it takes a second page and a button.
pub(crate) async fn prefs_leave_page(State(s): State<RestState>, Path(token): Path<String>) -> axum::response::Response {
    match read_prefs_token(&s, &token).await {
        Err(page) => return page,
        Ok(link) if link.earlier => return link_error_page(LinkError::Expired),
        Ok(_) => {}
    }
    let t = esc(&token);
    flyer_response(&s, StatusCode::OK, "Leave?", &format!(
        "<p class=\"label\">Leaving</p><h1>Stop hearing from us and erase you?</h1>\
         <p>We'll delete your name, your address and what you asked to hear about. This can't be undone. \
         You can join again later.</p>\
         <form method=\"post\" action=\"/p/{t}/leave\"><button>Yes, erase me</button></form>\
         <p><a href=\"/p/{t}\">No, take me back</a></p>"))
}

/// `POST /p/:token/leave`
pub(crate) async fn prefs_leave(State(s): State<RestState>, Path(token): Path<String>) -> axum::response::Response {
    let party_id = match read_prefs_token(&s, &token).await {
        Ok(link) if link.earlier => return link_error_page(LinkError::Expired),
        Ok(link) => link.party_id,
        Err(page) => return page,
    };
    let _serial = COMMITMENT_LOCK.lock().await;
    let me = { let ledger = s.ledger.lock().await; s.projected(&ledger).invites.canonical_id(&party_id) };
    match citizen_leave(&s, &me).await {
        Ok(()) => flyer_response(&s, StatusCode::OK, "You've left", "<h1>You've left</h1><p>You won't hear from us again, and your details are erased.</p>"),
        Err(e) if e.status.is_server_error() => flyer_response(&s, StatusCode::SERVICE_UNAVAILABLE, "Not saved",
            "<h1>That didn't save just now. Please try again later.</h1>"),
        Err(e) => flyer_response(&s, e.status, "Not done", &format!("<h1>{}</h1>", esc(&e.message))),
    }
}

/// `GET /app/v1/prefs`: the caller's own preferences.
pub(crate) async fn app_prefs_get(State(s): State<RestState>, headers: axum::http::HeaderMap) -> Result<axum::response::Response, ApiError> {
    use axum::response::IntoResponse;
    let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
    let viewer = viewer_of(&s, &state, &headers)?;
    let me = viewer.party().ok_or_else(|| ApiError::unauthorized("sign in to see this"))?;
    let p = prefs_of(&load_prefs(&s.paths.root)?, me);
    Ok(([(axum::http::header::CACHE_CONTROL, "no-store")], Json(p)).into_response())
}

// ---------------------------------------------------------------------------------------------
// Who hears a message
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MessageKind {
    Announcement,
    Recap,
}

/// Who hears a message of `kind` about `committee_id`'s work: everyone the chapter may write to
/// (chapter people and citizens) who asked for that kind of message, or for that committee's
/// news, and who can be reached. The sender never names a recipient (§3.5).
pub(crate) fn audience(state: &HubState, book: &ContactBook, prefs: &PrefsFile, kind: MessageKind, committee_id: &str)
    -> Vec<(PartyRef, String)>
{
    let mut people: Vec<PartyRef> = chapter_people(state);
    for id in &state.chapter.citizens {
        if !people.iter().any(|p| p.party_id == *id) {
            people.push(PartyRef { party_id: id.clone(), kind: PartyKind::Contact });
        }
    }
    let mut out: Vec<(PartyRef, String)> = people.into_iter().filter_map(|p| {
        let pr = prefs_of(prefs, &p.party_id);
        let asked = match kind {
            MessageKind::Announcement => pr.announcements,
            MessageKind::Recap => pr.recaps,
        } || pr.committees.iter().any(|c| c == committee_id);
        if !pr.email || !asked {
            return None;
        }
        let address = book.address_of(&p)?.to_string();
        Some((p, address))
    }).collect();
    out.sort_by(|a, b| a.0.party_id.cmp(&b.0.party_id));
    out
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

    fn join(name: &str, address: &str) -> JoinBody {
        JoinBody { name: name.into(), address: address.into(), announcements: true, recaps: false, committees: vec![] }
    }

    #[test]
    fn an_address_has_to_look_like_one() {
        assert_eq!(plausible_address(" Ada@Example.ORG ").as_deref(), Some("ada@example.org"));
        for bad in ["", "ada", "ada@", "@example.org", "ada@example", "a b@example.org", "ada@@example.org", "ada@.org", "ada@example."] {
            assert_eq!(plausible_address(bad), None, "{bad:?}");
        }
    }

    /// Slice 7's done-when: a newcomer joins and confirms; nothing was stored before that; the
    /// limits hold.
    #[tokio::test]
    async fn a_newcomer_joins_nothing_is_stored_before_they_confirm_and_the_limits_hold() {
        let (_dir, s) = fresh_rest_state(None).await;
        let (nat, yem, pat, quinn) = (contact(&s, "Natalie Lead").await, contact(&s, "Yemaya Co").await,
            contact(&s, "Pat Partner").await, contact(&s, "Quinn Q").await);
        let leads = committee(&s, "Chapter leads", vec![nat.clone(), yem.clone()], vec![], true).await;
        let partners = committee(&s, "Partnerships", vec![pat.clone()], vec![quinn.clone()], false).await;
        let key = { let _serial = COMMITMENT_LOCK.lock().await; link_key_or_create(&s.paths.root).unwrap() };
        let now = Utc::now();
        let state = state_of(&s);
        let people_before = load_book(&s).unwrap().contacts.len();
        let entries_before = s.ledger.try_lock().unwrap().entries().len();

        // What doesn't read is held, and so is a second request for an address that is waiting.
        assert_eq!(request_join(&state, &join("", "ada@join.example"), "src-a", now), Err(JoinHeld::Unreadable));
        assert_eq!(request_join(&state, &join("Ada", "not-an-address"), "src-a", now), Err(JoinHeld::Unreadable));
        let mut ask = join("Ada Newcomer", "Ada@Join.Example");
        ask.committees = vec![partners.clone(), leads.clone(), "no-such-committee".into()];
        let _id = request_join(&state, &ask, "src-a", now).expect("taken");
        assert_eq!(request_join(&state, &join("Ada Again", "ada@join.example"), "src-b", now), Err(JoinHeld::AlreadyWaiting));

        // Nothing is stored: not in the contact book, not in the preferences, not on the record.
        assert_eq!(load_book(&s).unwrap().contacts.len(), people_before);
        assert!(load_prefs(&s.paths.root).unwrap().prefs.is_empty());
        assert_eq!(s.ledger.try_lock().unwrap().entries().len(), entries_before);
        assert!(state_of(&s).chapter.citizens.is_empty());

        // One source gets a few an hour; an hour later it may ask again.
        for i in 0..DEFAULT_JOINS_PER_SOURCE_PER_HOUR {
            assert!(request_join(&state, &join("Bo", &format!("bo{i}@join.example")), "src-flood", now).is_ok(), "{i}");
        }
        assert_eq!(request_join(&state, &join("Bo", "bo-more@join.example"), "src-flood", now), Err(JoinHeld::SourceLimit));
        assert!(request_join(&state, &join("Bo", "bo-later@join.example"), "src-flood", now + chrono::Duration::minutes(61)).is_ok());

        // The carrier is handed one confirmation for Ada, sent for the chapter's leads.
        let mails = join_notices(&s.hub_name, Some("https://hub.example"), Some(&key), now);
        let mail = mails.iter().find(|m| m["address"] == "ada@join.example").expect("ada's mail");
        assert_eq!(mail["for_role"], "chapter_leads");
        assert!(mail["body"].as_str().unwrap().starts_with("Hello,"));
        assert!(!mail["body"].as_str().unwrap().contains("Ada"), "the mail carries nothing the asker typed");
        let token = mail["body"].as_str().unwrap().split("/join/confirm/").nth(1).unwrap().split_whitespace().next().unwrap().to_string();

        // Opening the link shows a button and joins nobody.
        assert_eq!(join_confirm_page(State(s.clone()), Path(token.clone())).await.status(), StatusCode::OK);
        assert!(state_of(&s).chapter.citizens.is_empty(), "a mail scanner joins nobody");

        // Confirming is the first moment anything is stored.
        assert_eq!(join_confirm(State(s.clone()), Path(token.clone())).await.status(), StatusCode::OK);
        let state = state_of(&s);
        assert_eq!(state.chapter.citizens.len(), 1);
        let ada = state.chapter.citizens.iter().next().unwrap().clone();
        let book = load_book(&s).unwrap();
        assert_eq!((book.contacts[&ada].name.as_str(), book.contacts[&ada].address.as_str()), ("Ada Newcomer", "ada@join.example"));
        let prefs = load_prefs(&s.paths.root).unwrap();
        assert_eq!(prefs.prefs[&ada], Prefs { email: true, announcements: true, recaps: false, committees: vec![partners.clone()] },
            "only real committees, and never the one that answers the chapter's email");
        // The record holds an opaque id: no name, no address.
        let ledger_text = serde_json::to_string(s.ledger.try_lock().unwrap().entries()).unwrap();
        assert!(!ledger_text.contains("Ada") && !ledger_text.contains("join.example"));
        // A confirmation is used once.
        assert_eq!(join_confirm(State(s.clone()), Path(token)).await.status(), StatusCode::GONE);
        assert!(join_notices(&s.hub_name, Some("https://hub.example"), Some(&key), now).iter().all(|m| m["address"] != "ada@join.example"));

        // A citizen is not a chapter person: the contract shows them what a visitor sees.
        assert!(!knows(&state, &ada));
        let mut h = axum::http::HeaderMap::new();
        h.insert(axum::http::header::AUTHORIZATION, format!("Bearer {}", mint_home(&key, &ada, now)).parse().unwrap());
        assert!(matches!(viewer_of(&s, &state, &h).unwrap(), Viewer::Visitor));

        // Who hears what: Ada asked for announcements and Partnerships' news, not recaps in general.
        let hears = |kind, committee: &str| audience(&state, &book, &prefs, kind, committee).into_iter()
            .map(|(_, a)| a).collect::<Vec<_>>();
        assert_eq!(hears(MessageKind::Announcement, &leads), ["ada@join.example"]);
        assert_eq!(hears(MessageKind::Recap, &partners), ["ada@join.example"], "she asked for that committee's news");
        assert!(hears(MessageKind::Recap, &leads).is_empty(), "nobody hears what they didn't ask for");

        // Ada changes her mind from her own link, and it is recorded that she did, not what.
        let _serial = COMMITMENT_LOCK.lock().await;
        set_prefs(&s, &ada, Prefs { email: true, announcements: false, recaps: true, committees: vec![] }, AckVia::Link, None)
            .await.expect("prefs");
        assert!(matches!(s.ledger.try_lock().unwrap().entries().last().unwrap().event, HubEvent::ChapterPrefsChanged { .. }));
        // A stranger can't set preferences, and someone holding a job can't go unreachable.
        assert_eq!(set_prefs(&s, "nobody", Prefs::default(), AckVia::Link, None).await.unwrap_err().status, StatusCode::FORBIDDEN);
        add_milestone(&s, &partners, MilestoneBody { title: "Venue booked".into(),
            date: (now + chrono::Duration::days(20)).with_timezone(&chapter_offset()).format("%Y-%m-%d").to_string(),
            owner: quinn.party_id.clone(), backup: pat.party_id.clone() }, &pat.party_id).await.expect("milestone");
        let off = Prefs { email: false, ..Prefs::default() };
        assert_eq!(set_prefs(&s, &quinn.party_id, off.clone(), AckVia::Link, None).await.unwrap_err().status, StatusCode::CONFLICT);
        assert!(set_prefs(&s, &nat.party_id, off, AckVia::Link, None).await.is_ok(), "someone holding no job may");

        // Leaving erases her: no contact, no preferences, not on the list.
        assert_eq!(citizen_leave(&s, &pat.party_id).await.unwrap_err().status, StatusCode::CONFLICT,
            "someone on a committee leaves from their chapter page");
        citizen_leave(&s, &ada).await.expect("leave");
        assert!(!load_book(&s).unwrap().contacts.contains_key(&ada));
        assert!(!load_prefs(&s.paths.root).unwrap().prefs.contains_key(&ada));
        assert!(state_of(&s).chapter.citizens.is_empty());
    }

    #[tokio::test]
    async fn someone_the_chapter_already_knows_keeps_one_entry_when_they_join() {
        let (_dir, s) = fresh_rest_state(None).await;
        let (nat, yem) = (contact(&s, "Natalie Lead").await, contact(&s, "Yemaya Co").await);
        committee(&s, "Chapter leads", vec![nat.clone(), yem.clone()], vec![], true).await;
        let state = state_of(&s);
        let now = Utc::now();
        let id = request_join(&state, &join("Natalie", "NATALIE.LEAD@example.org"), "src-n", now).expect("taken");
        let before = load_book(&s).unwrap().contacts.len();
        let _serial = COMMITMENT_LOCK.lock().await;
        let me = confirm_join(&s, &id, now).await.expect("confirm");
        assert_eq!(me, nat.party_id);
        assert_eq!(load_book(&s).unwrap().contacts.len(), before, "no second entry for the same address");
        assert!(state_of(&s).chapter.citizens.is_empty(), "a chapter person is not also a citizen");
        assert!(load_prefs(&s.paths.root).unwrap().prefs[&nat.party_id].announcements);

        // Joining again adds to what they chose; it never takes a choice away or turns email back on.
        let partners = { drop(_serial); committee(&s, "Partnerships", vec![yem.clone()], vec![], false).await };
        let _serial = COMMITMENT_LOCK.lock().await;
        set_prefs(&s, &nat.party_id, Prefs { email: true, announcements: false, recaps: true, committees: vec![partners.clone()] },
            AckVia::Link, None).await.expect("their own choices");
        let mut again = join("Natalie", "natalie.lead@example.org");
        again.recaps = false;
        let id = request_join(&state_of(&s), &again, "src-n2", now).expect("taken");
        confirm_join(&s, &id, now).await.expect("confirm");
        let p = load_prefs(&s.paths.root).unwrap().prefs[&nat.party_id].clone();
        assert!(p.recaps && p.committees == vec![partners.clone()], "what they chose is kept: {p:?}");
        assert!(p.announcements, "and what the form asked for is added");
        assert_eq!(join_adds_to(&Prefs { email: false, ..Prefs::default() }, &Prefs { email: true, ..Prefs::default() }).email, false);
    }

    /// Audit SEC-02: after its person signs out everywhere, an old preferences link still stops
    /// the chapter's email (an unsubscribe in an old message keeps working) and does nothing else.
    #[tokio::test]
    async fn an_old_preferences_link_only_stops_the_email_after_signing_out_everywhere() {
        let (_dir, s) = fresh_rest_state(None).await;
        let now = Utc::now();
        let id = request_join(&state_of(&s), &join("Robin Epoch", "robin.epoch@example.org"), "src-epoch", now).expect("taken");
        let me = { let _serial = COMMITMENT_LOCK.lock().await; confirm_join(&s, &id, now).await.expect("confirm") };
        let key = { let _serial = COMMITMENT_LOCK.lock().await; link_key_or_create(&s.paths.root).unwrap() };
        let old = mint_prefs(&key, &me, now);
        let text = |r: axum::response::Response| async move {
            (r.status(), String::from_utf8(axum::body::to_bytes(r.into_body(), 1 << 20).await.unwrap().to_vec()).unwrap())
        };
        let (_, page) = text(prefs_page(State(s.clone()), Path(old.clone())).await).await;
        assert!(page.contains("Upcoming events"), "{page}");

        { let _serial = COMMITMENT_LOCK.lock().await; void_credentials(&s, &me, AckVia::Link, None).await.expect("void"); }

        // The old link shows one button and none of their settings.
        let (status, page) = text(prefs_page(State(s.clone()), Path(old.clone())).await).await;
        assert_eq!(status, StatusCode::OK);
        assert!(page.contains("Stop emailing me") && !page.contains("Upcoming events") && !page.contains("/leave"), "{page}");
        // It can't erase anyone.
        assert_eq!(prefs_leave_page(State(s.clone()), Path(old.clone())).await.status(), StatusCode::GONE);
        assert_eq!(prefs_leave(State(s.clone()), Path(old.clone())).await.status(), StatusCode::GONE);
        assert!(state_of(&s).chapter.citizens.contains(&me), "still on the list");
        // Whatever the form says, it only turns the email off.
        let form = axum::extract::Form(HashMap::from([("email".to_string(), "on".to_string()),
            ("recaps".to_string(), "on".to_string())]));
        let (status, page) = text(prefs_post(State(s.clone()), Path(old.clone()), form).await).await;
        assert_eq!(status, StatusCode::OK, "{page}");
        let p = prefs_of(&load_prefs(&s.paths.root).unwrap(), &me);
        assert!(!p.email && p.announcements && !p.recaps, "{p:?}");

        // A link minted after is the whole page again.
        let fresh = mint_prefs_at(&key, &me, party_epoch(&state_of(&s), &me), now);
        assert_ne!(fresh, old);
        let (_, page) = text(prefs_page(State(s.clone()), Path(fresh.clone())).await).await;
        assert!(page.contains("Upcoming events") && page.contains("/leave"), "{page}");
        // The epoch is under the MAC.
        let (status, _) = text(prefs_page(State(s.clone()), Path(fresh.replacen(".1.", ".2.", 1))).await).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }

    /// The name is one line of at most MAX_NAME_LEN characters; the form says so when it isn't.
    /// A source is a network, so a room of people is one source. The host sets how many may ask
    /// from one source in an hour; the default is unchanged.
    #[tokio::test]
    async fn the_per_source_join_limit_is_the_hosts_to_set() {
        let (_dir, s) = fresh_rest_state(None).await;
        let state = state_of(&s);
        // The waiting requests and the day's count are shared by every test in the process. This
        // test asks three days ago, so what it leaves has already lapsed for all the others, and
        // its own daily cap is far above anything they add.
        let now = Utc::now() - chrono::Duration::days(3);
        let over_default = DEFAULT_JOINS_PER_SOURCE_PER_HOUR + 3;
        let room = JoinLimits { per_source_per_hour: over_default, per_day: 100_000, lifetime: LinkKind::JoinConfirm.default_lifetime() };
        for i in 0..over_default {
            assert!(request_join_within(&state, &join("Guest", &format!("guest{i}@room.example")), "src-room", now, room).is_ok(), "{i}");
        }
        assert_eq!(request_join_within(&state, &join("Guest", "guest-over@room.example"), "src-room", now, room),
            Err(JoinHeld::SourceLimit), "one over the setting");
        // Another network is another source.
        assert!(request_join_within(&state, &join("Guest", "guest@elsewhere.example"), "src-elsewhere", now, room).is_ok());
        // Zero closes joining from anywhere, as the daily cap's zero does.
        assert_eq!(request_join_within(&state, &join("Guest", "shut@room.example"), "src-shut", now,
            JoinLimits { per_source_per_hour: 0, per_day: 100_000, lifetime: LinkKind::JoinConfirm.default_lifetime() }), Err(JoinHeld::SourceLimit));

        // The setting is read from the environment; what doesn't read as a number is the default.
        let env = |pairs: &'static [(&'static str, &'static str)]| move |name: &str|
            pairs.iter().find(|(k, _)| *k == name).map(|(_, v)| v.to_string());
        let l = JoinLimits::read(env(&[]));
        assert_eq!((l.per_source_per_hour, l.per_day), (DEFAULT_JOINS_PER_SOURCE_PER_HOUR, DEFAULT_JOINS_PER_DAY));
        let l = JoinLimits::read(env(&[("HUB_CHAPTER_JOINS_PER_SOURCE_PER_HOUR", " 40 "), ("HUB_CHAPTER_JOINS_PER_DAY", "100")]));
        assert_eq!((l.per_source_per_hour, l.per_day), (40, 100));
        let l = JoinLimits::read(env(&[("HUB_CHAPTER_JOINS_PER_SOURCE_PER_HOUR", "lots")]));
        assert_eq!(l.per_source_per_hour, DEFAULT_JOINS_PER_SOURCE_PER_HOUR);
        // The refusal tells the person what to do next.
        assert!(join_held_answer(JoinHeld::SourceLimit).2.contains("ask one of the chapter's leads"));
    }

    #[tokio::test]
    async fn a_join_name_is_bounded_and_the_form_says_when_it_does_not_read() {
        let (_dir, s) = fresh_rest_state(None).await;
        let state = state_of(&s);
        let now = Utc::now();
        let at_limit = "N".repeat(MAX_NAME_LEN);
        assert!(request_join(&state, &join(&at_limit, "bound-at@join.example"), "src-bound", now).is_ok(), "at the limit");
        assert_eq!(request_join(&state, &join(&"N".repeat(MAX_NAME_LEN + 1), "bound-over@join.example"), "src-bound", now),
            Err(JoinHeld::Unreadable), "one over");
        assert_eq!(request_join(&state, &join("Bo\nBcc: x", "bound-ctl@join.example"), "src-bound", now),
            Err(JoinHeld::Unreadable), "a control character");
        assert!(join_held_answer(JoinHeld::Unreadable).2.contains(&MAX_NAME_LEN.to_string()), "the page states the real limit");

        // The form and the client are told, and nothing waits.
        let peer: SocketAddr = "203.0.113.9:1".parse().unwrap();
        let form: HashMap<String, String> = [("name".to_string(), "N".repeat(MAX_NAME_LEN + 1)),
            ("address".to_string(), "bound-form@join.example".to_string())].into();
        let r = join_post(State(s.clone()), ConnectInfo(peer), axum::http::HeaderMap::new(), axum::extract::Form(form)).await;
        assert_eq!(r.status(), StatusCode::BAD_REQUEST);
        let r = app_join(State(s.clone()), ConnectInfo(peer), axum::http::HeaderMap::new(),
            Json(join(&"N".repeat(MAX_NAME_LEN + 1), "bound-app@join.example"))).await;
        assert_eq!(r.status(), StatusCode::BAD_REQUEST);
        let v: serde_json::Value = serde_json::from_slice(&axum::body::to_bytes(r.into_body(), 1 << 16).await.unwrap()).unwrap();
        assert_eq!(v["result"], "unreadable");
        assert!(JOINS.lock().unwrap().values().all(|j| !j.address.starts_with("bound-form") && !j.address.starts_with("bound-app")));
    }

    /// One confirmation mail per address while its request waits: a repeat sends nothing and
    /// spends no limit; the day cap is answered truthfully.
    #[tokio::test]
    async fn an_address_gets_one_confirmation_while_it_waits_and_repeats_spend_no_limit() {
        let (_dir, s) = fresh_rest_state(None).await;
        let key = { let _serial = COMMITMENT_LOCK.lock().await; link_key_or_create(&s.paths.root).unwrap() };
        let state = state_of(&s);
        let now = Utc::now();
        let mails_to = |addr: &str, at| join_notices(&s.hub_name, Some("https://hub.example"), Some(&key), at)
            .into_iter().filter(|m| m["address"] == addr).count();

        let id = request_join(&state, &join("Dee", "dee@dedupe.example"), "src-dedupe", now).expect("taken");
        assert_eq!(mails_to("dee@dedupe.example", now), 1);
        // A repeat while it waits, from anywhere: nothing more is sent.
        assert_eq!(request_join(&state, &join("Dee", "DEE@dedupe.example"), "src-dedupe-2", now), Err(JoinHeld::AlreadyWaiting));
        assert_eq!(mails_to("dee@dedupe.example", now), 1);
        // Still nothing more a day later, while the first waits.
        let later = now + chrono::Duration::hours(24);
        assert_eq!(request_join(&state, &join("Dee", "dee@dedupe.example"), "src-dedupe-3", later), Err(JoinHeld::AlreadyWaiting));
        assert_eq!(mails_to("dee@dedupe.example", later), 1);

        // A repeat is held before any limit is spent: with the day cap at zero, and from a source
        // that has used its hour, it still answers as a repeat, not as a limit.
        for i in 0..DEFAULT_JOINS_PER_SOURCE_PER_HOUR {
            request_join(&state, &join("Flo", &format!("flo{i}@dedupe.example")), "src-dedupe-full", now).expect("taken");
        }
        assert_eq!(request_join_within(&state, &join("Flo", "flo0@dedupe.example"), "src-dedupe-full", now,
            JoinLimits { per_source_per_hour: DEFAULT_JOINS_PER_SOURCE_PER_HOUR, per_day: 0, lifetime: LinkKind::JoinConfirm.default_lifetime() }),
            Err(JoinHeld::AlreadyWaiting));
        // A new address at the cap is refused, and the answer says why.
        assert_eq!(request_join_within(&state, &join("Gus", "gus@dedupe.example"), "src-dedupe-4", now,
            JoinLimits { per_source_per_hour: DEFAULT_JOINS_PER_SOURCE_PER_HOUR, per_day: 0, lifetime: LinkKind::JoinConfirm.default_lifetime() }), Err(JoinHeld::DayLimit));
        assert_eq!(join_held_answer(JoinHeld::DayLimit).0, StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(join_held_answer(JoinHeld::SourceLimit).0, StatusCode::TOO_MANY_REQUESTS);

        // Once the address confirms, the confirm flow is unchanged and that link is used.
        { let _serial = COMMITMENT_LOCK.lock().await; confirm_join(&s, &id, now).await.expect("confirm"); }
        assert_eq!(mails_to("dee@dedupe.example", now), 0);
    }

    async fn text_of(r: axum::response::Response) -> String {
        String::from_utf8(axum::body::to_bytes(r.into_body(), 1 << 20).await.unwrap().to_vec()).unwrap()
    }

    /// The join pages wear the front page's look, from files, under the key pages' policy; the
    /// form asks for and posts exactly what it did before.
    #[tokio::test]
    async fn the_join_pages_wear_the_front_page_look_and_post_the_same_form() {
        let (_dir, s) = fresh_rest_state(None).await;
        let (pat, nat) = (contact(&s, "Pat Partner").await, contact(&s, "Natalie Lead").await);
        let partners = committee(&s, "Partnerships", vec![pat.clone()], vec![], false).await;
        let leads = committee(&s, "Chapter leads", vec![pat, nat], vec![], true).await;
        let csp = |r: &axum::response::Response| r.headers().get("content-security-policy").and_then(|v| v.to_str().ok()).map(str::to_string);
        let looks_right = |html: &str| {
            for inline in ["<style", "style=", "<script", "onclick"] {
                assert!(!html.contains(inline), "inline {inline}: {html}");
            }
            assert!(html.contains("<link rel=\"stylesheet\" href=\"/flyer.css\">") && html.contains("href=\"/icon.svg\""), "{html}");
            assert!(html.contains("class=\"mark\"") && html.contains("class=\"flyer solo\""), "{html}");
        };

        let r = join_page(State(s.clone())).await;
        assert_eq!((r.status(), csp(&r).as_deref()), (StatusCode::OK, Some(KEY_PAGE_CSP)));
        let html = text_of(r).await;
        looks_right(&html);
        for part in [
            "<form method=\"post\" action=\"/join\"".to_string(),
            format!("<input name=\"name\" required maxlength=\"{MAX_NAME_LEN}\" autocomplete=\"name\">"),
            format!("<input type=\"email\" name=\"address\" required maxlength=\"{MAX_ADDRESS_LEN}\" autocomplete=\"email\">"),
            "<input type=\"checkbox\" name=\"announcements\" checked>".to_string(),
            "<input type=\"checkbox\" name=\"recaps\" checked>".to_string(),
            format!("<input type=\"checkbox\" name=\"committee_{partners}\">"),
            "<button>Join</button>".to_string(),
        ] {
            assert!(html.contains(&part), "{part}: {html}");
        }
        assert!(!html.contains(&format!("committee_{leads}")), "never the committee that answers the chapter's email");

        // What the form posts is taken up as before, and the answer wears the same look.
        let peer: SocketAddr = "203.0.113.20:1".parse().unwrap();
        let mut form: HashMap<String, String> = [("name", "Robin Look"), ("address", "robin@look.example"), ("announcements", "on")]
            .into_iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        form.insert(format!("committee_{partners}"), "on".into());
        let r = join_post(State(s.clone()), ConnectInfo(peer), axum::http::HeaderMap::new(), axum::extract::Form(form)).await;
        assert_eq!((r.status(), csp(&r).as_deref()), (StatusCode::OK, Some(KEY_PAGE_CSP)));
        let html = text_of(r).await;
        looks_right(&html);
        assert!(html.contains("Check your email"));
        let waiting = JOINS.lock().unwrap().values().find(|j| j.address == "robin@look.example").map(|j| j.prefs.clone()).expect("taken up");
        assert_eq!(waiting, Prefs { email: true, announcements: true, recaps: false, committees: vec![partners.clone()] });

        // The files it needs are served.
        let r = crate::rest::commitments::flyer_css().await;
        assert!(r.headers()["content-type"].to_str().unwrap().starts_with("text/css"));
        assert!(text_of(r).await.contains(".solo"));
        let r = crate::rest::commitments::icon_svg().await;
        assert_eq!(r.headers()["content-type"], "image/svg+xml");
        assert!(text_of(r).await.starts_with("<svg"));
    }

    /// A person's preferences and the question before leaving wear the same look under the same
    /// policy; the form shows and saves what it did.
    #[tokio::test]
    async fn the_preferences_pages_wear_the_same_look_and_keep_their_form() {
        let (_dir, s) = fresh_rest_state(None).await;
        let (pat, nat) = (contact(&s, "Pat Partner").await, contact(&s, "Natalie Lead").await);
        let partners = committee(&s, "Partnerships", vec![pat.clone()], vec![], false).await;
        committee(&s, "Chapter leads", vec![pat, nat], vec![], true).await;
        let now = Utc::now();
        let mut ask = join("Casey Look", "casey@look.example");
        ask.committees = vec![partners.clone()];
        let id = request_join(&state_of(&s), &ask, "src-prefs-look", now).expect("taken");
        let me = { let _serial = COMMITMENT_LOCK.lock().await; confirm_join(&s, &id, now).await.expect("confirm") };
        let key = link_key_or_create(&s.paths.root).unwrap();
        let token = mint_prefs(&key, &me, now);
        let flyer = |r: axum::response::Response| async move {
            assert_eq!(r.headers().get("content-security-policy").and_then(|v| v.to_str().ok()), Some(KEY_PAGE_CSP));
            let html = text_of(r).await;
            for inline in ["<style", "style=", "<script", "onclick"] {
                assert!(!html.contains(inline), "inline {inline}: {html}");
            }
            assert!(html.contains("<link rel=\"stylesheet\" href=\"/flyer.css\">") && html.contains("class=\"flyer solo\""), "{html}");
            html
        };

        let page = flyer(prefs_page(State(s.clone()), Path(token.clone())).await).await;
        for part in [
            format!("<form method=\"post\" action=\"/p/{token}\""),
            "<input type=\"checkbox\" name=\"announcements\" checked>".to_string(),
            "<input type=\"checkbox\" name=\"recaps\">".to_string(),
            format!("<input type=\"checkbox\" name=\"committee_{partners}\" checked>"),
            "<input type=\"checkbox\" name=\"email\" checked>".to_string(),
            "<button>Save</button>".to_string(),
            format!("href=\"/p/{token}/leave\""),
        ] {
            assert!(page.contains(&part), "{part}: {page}");
        }
        let ask = flyer(prefs_leave_page(State(s.clone()), Path(token.clone())).await).await;
        assert!(ask.contains(&format!("action=\"/p/{token}/leave\"")) && ask.contains("<button>Yes, erase me</button>"), "{ask}");

        // Saving is unchanged.
        let form: HashMap<String, String> = [("announcements", "on"), ("recaps", "on"), ("email", "on")]
            .into_iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        let r = prefs_post(State(s.clone()), Path(token.clone()), axum::extract::Form(form)).await;
        assert_eq!(r.status(), StatusCode::OK);
        assert!(flyer(r).await.contains("<h1>Saved</h1>"));
        assert_eq!(load_prefs(&s.paths.root).unwrap().prefs[&me],
            Prefs { email: true, announcements: true, recaps: true, committees: vec![] });
    }

    #[tokio::test]
    async fn leaving_from_a_preferences_link_asks_first() {
        let (_dir, s) = fresh_rest_state(None).await;
        let state = state_of(&s);
        let now = Utc::now();
        let id = request_join(&state, &join("Casey Newcomer", "casey@example.org"), "src-leave", now).expect("taken");
        let me = { let _serial = COMMITMENT_LOCK.lock().await; confirm_join(&s, &id, now).await.expect("confirm") };
        let key = link_key_or_create(&s.paths.root).unwrap();
        let token = mint_prefs(&key, &me, now);
        let text = |r: axum::response::Response| async move {
            String::from_utf8(axum::body::to_bytes(r.into_body(), 1 << 20).await.unwrap().to_vec()).unwrap()
        };
        // The preferences page links to the question; it has no button that erases.
        let page = text(prefs_page(State(s.clone()), Path(token.clone())).await).await;
        assert!(page.contains(&format!("href=\"/p/{token}/leave\"")) && !page.contains(&format!("action=\"/p/{token}/leave\"")));
        // The question erases nothing.
        let ask = prefs_leave_page(State(s.clone()), Path(token.clone())).await;
        assert_eq!(ask.status(), StatusCode::OK);
        let ask = text(ask).await;
        assert!(ask.contains("can't be undone") && ask.contains(&format!("action=\"/p/{token}/leave\"")));
        assert!(state_of(&s).chapter.citizens.contains(&me));
        assert!(load_book(&s).unwrap().contacts.values().any(|c| c.address == "casey@example.org"));
        // The button does.
        assert_eq!(prefs_leave(State(s.clone()), Path(token.clone())).await.status(), StatusCode::OK);
        assert!(!state_of(&s).chapter.citizens.contains(&me));
        assert!(!load_book(&s).unwrap().contacts.values().any(|c| c.address == "casey@example.org"));
        assert_eq!(prefs_leave_page(State(s.clone()), Path("not-a-token".into())).await.status(), StatusCode::NOT_FOUND);
    }
}
