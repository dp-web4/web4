//! The sign-in tool (`hub/docs/PRD_CHAPTER_LEADS_ASKS.md` §4.7), and registered clients (§4.6).
//!
//! **This is a way to carry evidence to a client. It is not an identity service.** The hub
//! evaluates identity and never provides it: there is no identity token here for another system
//! to rely on. A session says only "this person showed the hub this evidence, through this
//! client, until then", and the hub weighs it as that on every call.
//!
//! The flow is OAuth 2.1's authorization code with PKCE, for public clients (no client secret):
//!
//! 1. A registered client sends the person's browser to `GET /oauth/authorize`.
//! 2. The hub's own page asks the person to show something: the address the chapter already
//!    holds for them (the hub mails a one-time link there), or their chapter link.
//! 3. The person agrees, on the hub's page, to let that client act for them.
//! 4. The client trades the code and its PKCE verifier at `POST /oauth/token` for an access
//!    token (one hour) and a refresh token (thirty days).
//!
//! What ends a session: its own expiry; the person signing out everywhere (their epoch moves);
//! the operator revoking the client; leaving the chapter (every call re-reads the role); or
//! rotating the link key.
//!
//! In-flight requests and codes live in memory for minutes. A restart drops them, and the person
//! starts again; nothing recorded is lost.

use super::*;
use axum::extract::Query;
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

const SESSION_LABEL: &[u8] = b"web4-hub session v1\n";
const SIGNIN_LABEL: &[u8] = b"web4-hub sign-in v1\n";
const CONSENT_LABEL: &[u8] = b"web4-hub consent v1\n";
pub(crate) const ACCESS_TTL_SECS: i64 = 3600;
const REFRESH_TTL_DAYS: i64 = 30;
const PENDING_TTL_MINS: i64 = 15;
const CODE_TTL_SECS: i64 = 60;
/// Sign-in mails one address may be sent in an hour.
const MAILS_PER_ADDRESS_PER_HOUR: usize = 3;
/// Requests waiting at once. Beyond it, the oldest go: nobody can fill memory by asking.
const MAX_PENDING: usize = 2000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SessionKind {
    Access,
    Refresh,
}

impl SessionKind {
    fn tag(self) -> &'static str {
        match self {
            SessionKind::Access => "a",
            SessionKind::Refresh => "r",
        }
    }
}

/// What the person showed the hub when the session was issued.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SignInBasis {
    /// Their chapter link.
    Link,
    /// A one-time link mailed to the address the chapter holds for them.
    Email,
}

impl SignInBasis {
    fn tag(self) -> &'static str {
        match self {
            SignInBasis::Link => "link",
            SignInBasis::Email => "email",
        }
    }

    fn of(tag: &str) -> Option<Self> {
        match tag {
            "link" => Some(SignInBasis::Link),
            "email" => Some(SignInBasis::Email),
            _ => None,
        }
    }
}

/// A session token, read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Session {
    pub party_id: String,
    pub client_id: String,
    pub basis: SignInBasis,
    pub epoch: u64,
}

impl Session {
    /// How the hub weighs it: a session, ranked as one, unless all the person showed was a link.
    /// A client sits between the person and the hub, so a session never ranks above its class.
    pub(crate) fn evidence(&self) -> Evidence {
        let rank = match self.basis {
            SignInBasis::Link => AckVia::Link.evidence_rank(),
            SignInBasis::Email => AckVia::Session.evidence_rank(),
        };
        Evidence { via: AckVia::Session, rank }
    }
}

fn mint_session(key: &[u8; 32], sess: &Session, kind: SessionKind, now: DateTime<Utc>) -> String {
    let ttl = match kind {
        SessionKind::Access => chrono::Duration::seconds(ACCESS_TTL_SECS),
        SessionKind::Refresh => chrono::Duration::days(REFRESH_TTL_DAYS),
    };
    mint_token(SESSION_LABEL, key, &[&sess.party_id, &sess.client_id, sess.basis.tag(), &sess.epoch.to_string(), kind.tag()],
        now + ttl)
}

/// Read a session token of the wanted kind. A refresh token is not an access token, or the
/// reverse: the kind is under the MAC.
pub(crate) fn read_session(key: &[u8; 32], token: &str, kind: SessionKind, now: DateTime<Utc>) -> Result<Session, LinkError> {
    let (f, _digest) = read_token(SESSION_LABEL, key, token, 5, now)?;
    if f[4] != kind.tag() {
        return Err(LinkError::Invalid);
    }
    Ok(Session {
        party_id: f[0].clone(),
        client_id: f[1].clone(),
        basis: SignInBasis::of(&f[2]).ok_or(LinkError::Invalid)?,
        epoch: f[3].parse().map_err(|_| LinkError::Invalid)?,
    })
}

// ---------------------------------------------------------------------------------------------
// In-memory, short-lived state
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Debug)]
struct Pending {
    client_id: String,
    redirect_uri: String,
    challenge: String,
    state: String,
    expires: DateTime<Utc>,
}

#[derive(Clone, Debug)]
struct Code {
    party_id: String,
    client_id: String,
    redirect_uri: String,
    challenge: String,
    basis: SignInBasis,
    expires: DateTime<Utc>,
}

/// A sign-in mail for the carrier: the notice id, who it goes to, and the link to send.
#[derive(Clone, Debug)]
struct Mail {
    id: String,
    party_id: String,
    token: String,
    client_name: String,
    expires: DateTime<Utc>,
}

static PENDING: LazyLock<Mutex<HashMap<String, Pending>>> = LazyLock::new(Default::default);
static CODES: LazyLock<Mutex<HashMap<String, Code>>> = LazyLock::new(Default::default);
static MAILS: LazyLock<Mutex<Vec<Mail>>> = LazyLock::new(Default::default);
static MAILED: LazyLock<Mutex<HashMap<String, Vec<DateTime<Utc>>>>> = LazyLock::new(Default::default);

fn random_id() -> String {
    let mut b = [0u8; 32];
    rand::RngCore::fill_bytes(&mut rand::rngs::OsRng, &mut b);
    hex::encode(b)
}

/// base64url without padding (RFC 4648 §5), for PKCE's S256.
fn b64url(bytes: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = (u32::from(chunk[0]) << 16) | (u32::from(*chunk.get(1).unwrap_or(&0)) << 8) | u32::from(*chunk.get(2).unwrap_or(&0));
        out.push(A[(n >> 18) as usize & 63] as char);
        out.push(A[(n >> 12) as usize & 63] as char);
        if chunk.len() > 1 {
            out.push(A[(n >> 6) as usize & 63] as char);
        }
        if chunk.len() > 2 {
            out.push(A[n as usize & 63] as char);
        }
    }
    out
}

/// PKCE S256: the challenge is base64url(SHA-256(verifier)).
pub(crate) fn pkce_challenge(verifier: &str) -> String {
    use sha2::Digest;
    b64url(&sha2::Sha256::digest(verifier.as_bytes()))
}

fn valid_challenge(c: &str) -> bool {
    c.len() == 43 && c.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn valid_verifier(v: &str) -> bool {
    (43..=128).contains(&v.len()) && v.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~'))
}

fn signin_page(status: StatusCode, title: &str, body: &str) -> axum::response::Response {
    link_page_response(status, title, body)
}

fn key_of(s: &RestState) -> Result<[u8; 32], ApiError> {
    link_key_or_create(&s.paths.root).map_err(ApiError::internal)
}

// ---------------------------------------------------------------------------------------------
// Clients: the operator's act
// ---------------------------------------------------------------------------------------------

#[derive(Debug, serde::Deserialize)]
pub(crate) struct ClientBody {
    pub name: String,
    pub redirect_uris: Vec<String>,
    #[serde(default)]
    pub origins: Vec<String>,
}

/// Register a client.
///
/// surface: client_registered   act: name a front end that may sign people in and call the contract from a browser
/// S: high/reversible [construct: it widens who can drive the hub from a browser; client_revoked undoes it]
/// R: pass [construct: require_loopback, on the operator plane behind operator_auth_gate]
/// W: pass [construct: the operator plane; ch::check validates every address and origin]
/// O: pass [construct: COMMITMENT_LOCK; ch::check before the append]
/// A: pass [construct: ClientRegistered carries the exact addresses, origins and registered_by]
/// V: present [construct: client_revoked ends every session it holds at once]
/// verdict: PASS
pub(crate) async fn register_client(s: &RestState, body: ClientBody) -> Result<serde_json::Value, ApiError> {
    let client_id = ch::new_id();
    let index = chapter_witness(s, HubEvent::ClientRegistered {
        client_id: client_id.clone(), name: body.name.trim().to_string(), redirect_uris: body.redirect_uris,
        origins: body.origins, registered_by: s.sovereign_lct_id,
    }).await?;
    Ok(serde_json::json!({ "client_id": client_id, "record_index": index }))
}

/// `POST /admin/api/chapter/clients`
pub(crate) async fn admin_client_register(
    State(s): State<RestState>, ConnectInfo(peer): ConnectInfo<SocketAddr>, Json(body): Json<ClientBody>,
) -> Result<Json<serde_json::Value>, ApiError> {
    require_loopback(&peer)?;
    let _serial = COMMITMENT_LOCK.lock().await;
    register_client(&s, body).await.map(Json)
}

/// `POST /admin/api/chapter/clients/:client_id/revoke`
pub(crate) async fn admin_client_revoke(
    State(s): State<RestState>, ConnectInfo(peer): ConnectInfo<SocketAddr>, Path(client_id): Path<String>,
) -> Result<Json<serde_json::Value>, ApiError> {
    require_loopback(&peer)?;
    let _serial = COMMITMENT_LOCK.lock().await;
    let index = chapter_witness(&s, HubEvent::ClientRevoked { client_id, revoked_by: s.sovereign_lct_id }).await?;
    Ok(Json(serde_json::json!({ "revoked": true, "record_index": index })))
}

/// `GET /admin/api/chapter/clients`
pub(crate) async fn admin_clients(
    State(s): State<RestState>, ConnectInfo(peer): ConnectInfo<SocketAddr>,
) -> Result<Json<serde_json::Value>, ApiError> {
    require_loopback(&peer)?;
    let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
    Ok(Json(serde_json::json!({ "clients": state.chapter.clients.values().collect::<Vec<_>>() })))
}

// ---------------------------------------------------------------------------------------------
// Origins: which pages may call the contract from a browser
// ---------------------------------------------------------------------------------------------

/// CORS for the contract and the token route, answered only for a registered client's origin
/// and never with credentials allowed. Every other path, and every request with no `Origin`,
/// passes untouched.
pub(crate) async fn app_cors(
    State(s): State<RestState>, req: axum::extract::Request, next: axum::middleware::Next,
) -> axum::response::Response {
    use axum::http::{header, HeaderValue, Method};
    use axum::response::IntoResponse;
    let path = req.uri().path();
    let governed = path.starts_with("/app/v1/") || path == "/oauth/token" || path == "/mcp";
    let origin = req.headers().get(header::ORIGIN).and_then(|v| v.to_str().ok()).map(str::to_string);
    let Some(origin) = origin.filter(|_| governed) else { return next.run(req).await };
    let allowed = { let ledger = s.ledger.lock().await; s.projected(&ledger).chapter.origin_allowed(&origin) };
    let preflight = req.method() == Method::OPTIONS;
    if !allowed {
        // No CORS answer at all: the browser keeps the page from reading anything.
        return if preflight { StatusCode::FORBIDDEN.into_response() } else { next.run(req).await };
    }
    let mut res = if preflight { StatusCode::NO_CONTENT.into_response() } else { next.run(req).await };
    let h = res.headers_mut();
    if let Ok(v) = HeaderValue::from_str(&origin) {
        h.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, v);
    }
    h.append(header::VARY, HeaderValue::from_static("Origin"));
    if preflight {
        h.insert(header::ACCESS_CONTROL_ALLOW_METHODS, HeaderValue::from_static("GET, POST, PUT, OPTIONS"));
        h.insert(header::ACCESS_CONTROL_ALLOW_HEADERS, HeaderValue::from_static(
            "Authorization, Content-Type, Idempotency-Key, MCP-Protocol-Version, Mcp-Method, Mcp-Name"));
        h.insert(header::ACCESS_CONTROL_MAX_AGE, HeaderValue::from_static("600"));
    }
    res
}

// ---------------------------------------------------------------------------------------------
// The flow
// ---------------------------------------------------------------------------------------------

fn prune<T>(map: &mut HashMap<String, T>, now: DateTime<Utc>, expires: impl Fn(&T) -> DateTime<Utc>) {
    map.retain(|_, v| expires(v) > now);
    if map.len() > MAX_PENDING {
        let mut by_age: Vec<(String, DateTime<Utc>)> = map.iter().map(|(k, v)| (k.clone(), expires(v))).collect();
        by_age.sort_by_key(|x| x.1);
        for (k, _) in by_age.into_iter().take(map.len() - MAX_PENDING) {
            map.remove(&k);
        }
    }
}

/// `GET /oauth/authorize`: a registered client asks to sign a person in. The hub's own page
/// takes it from here.
///
/// surface: oauth_authorize   act: none yet (opens a request that lives for minutes, in memory)
/// S: low/reversible   R: n/a
/// W: pass [construct: the client is registered and live, and the redirect address is one of its own, matched exactly]
/// O: n/a   A: n/a   V: n/a
/// verdict: PASS
pub(crate) async fn oauth_authorize(
    State(s): State<RestState>, Query(q): Query<HashMap<String, String>>,
) -> axum::response::Response {
    let get = |k: &str| q.get(k).map(String::as_str).unwrap_or("");
    let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
    // An unknown client or a redirect address that isn't its own gets a page, never a redirect:
    // the hub must not send a browser somewhere it was only told about.
    let Some(client) = state.chapter.live_client(get("client_id")) else {
        return signin_page(StatusCode::BAD_REQUEST, "Not set up",
            "<h1>That app isn't set up with this chapter</h1><p>Whoever runs it needs to ask the chapter's host.</p>");
    };
    if !client.redirect_uris.iter().any(|u| u == get("redirect_uri")) {
        return signin_page(StatusCode::BAD_REQUEST, "Not set up",
            "<h1>That app asked to send you somewhere it isn't set up for</h1><p>Nothing was done.</p>");
    }
    if get("response_type") != "code" || get("code_challenge_method") != "S256" || !valid_challenge(get("code_challenge")) {
        return signin_page(StatusCode::BAD_REQUEST, "Can't sign in",
            "<h1>That app's sign-in request isn't one this chapter accepts</h1><p>It has to use a code with PKCE (S256).</p>");
    }
    if get("state").len() > 512 {
        return signin_page(StatusCode::BAD_REQUEST, "Can't sign in", "<h1>That app's sign-in request is too long</h1>");
    }
    let now = Utc::now();
    let id = random_id();
    {
        let mut pending = PENDING.lock().expect("pending");
        prune(&mut pending, now, |p| p.expires);
        pending.insert(id.clone(), Pending {
            client_id: client.client_id.clone(), redirect_uri: get("redirect_uri").to_string(),
            challenge: get("code_challenge").to_string(), state: get("state").to_string(),
            expires: now + chrono::Duration::minutes(PENDING_TTL_MINS),
        });
    }
    signin_page(StatusCode::OK, "Sign in", &format!(
        "<p class=\"muted\">{chapter}</p><h1>{app} wants to show you your chapter</h1>\
         <p>First, show {chapter} it's you. Nothing is shared with {app} until you say so on the next page.</p>\
         <form method=\"post\" action=\"/oauth/authorize/{id}/mail\" class=\"stack\">\
         <label>The email address the chapter has for you<input type=\"email\" name=\"address\" required autocomplete=\"email\"></label>\
         <button>Email me a sign-in link</button></form>\
         <details><summary>Or use your chapter link</summary>\
         <form method=\"post\" action=\"/oauth/authorize/{id}/link\" class=\"stack\">\
         <label>Paste the link from your latest chapter email<input name=\"link\" required autocomplete=\"off\"></label>\
         <button>Continue</button>\
         <p class=\"muted\">A link shows less than an email you just opened, so a few things may then need a second lead.</p>\
         </form></details>",
        chapter = esc(&s.hub_name), app = esc(&client.name), id = esc(&id)))
}

fn pending_of(id: &str, now: DateTime<Utc>) -> Option<Pending> {
    PENDING.lock().expect("pending").get(id).filter(|p| p.expires > now).cloned()
}

const EXPIRED_PAGE: &str = "<h1>That sign-in took too long</h1><p>Go back to the app and start again.</p>";
const MAIL_SENT_PAGE: &str = "<h1>Check your email</h1><p>If the chapter has that address, a sign-in link is on its way. \
    It works for 15 minutes. You can close this page.</p>";

/// `POST /oauth/authorize/:id/mail`: mail a one-time sign-in link to an address the chapter
/// already holds. The answer is the same whether or not the address is known.
///
/// surface: signin_mail   act: queue one mail to an address the chapter already holds
/// S: low/reversible [construct: one mail; no state changes]
/// R: n/a   W: pass [construct: only an address in the contact book, of someone on a live committee, is mailed;
///    at most MAILS_PER_ADDRESS_PER_HOUR; the page never says whether the address is known]
/// O: n/a   A: n/a [construct: the carrier reports the send as it does every notice]   V: n/a
/// verdict: PASS
pub(crate) async fn oauth_mail(
    State(s): State<RestState>, Path(id): Path<String>,
    axum::extract::Form(form): axum::extract::Form<HashMap<String, String>>,
) -> axum::response::Response {
    let now = Utc::now();
    let Some(p) = pending_of(&id, now) else { return signin_page(StatusCode::GONE, "Start again", EXPIRED_PAGE) };
    let address = form.get("address").map(|a| a.trim().to_lowercase()).unwrap_or_default();
    let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
    let book = load_book(&s).unwrap_or_default();
    let party = chapter_people(&state).into_iter()
        .find(|p| book.address_of(p).is_some_and(|a| a.trim().eq_ignore_ascii_case(&address)));
    let client_name = state.chapter.live_client(&p.client_id).map(|c| c.name.clone());
    if let (Some(party), Some(client_name), Ok(key)) = (party, client_name, {
        let _serial = COMMITMENT_LOCK.lock().await;
        key_of(&s)
    }) {
        let allowed = {
            let mut mailed = MAILED.lock().expect("mailed");
            let sent = mailed.entry(address.clone()).or_default();
            sent.retain(|t| *t > now - chrono::Duration::hours(1));
            let ok = sent.len() < MAILS_PER_ADDRESS_PER_HOUR;
            if ok {
                sent.push(now);
            }
            ok
        };
        if allowed {
            let expires = now + chrono::Duration::minutes(PENDING_TTL_MINS);
            let token = mint_token(SIGNIN_LABEL, &key, &[&id, &party.party_id], expires);
            let mut mails = MAILS.lock().expect("mails");
            mails.retain(|m| m.expires > now);
            mails.push(Mail { id: format!("signin:{}", random_id()), party_id: party.party_id, token, client_name, expires });
        }
    }
    signin_page(StatusCode::OK, "Check your email", MAIL_SENT_PAGE)
}

/// The sign-in mails the carrier should send now, as `due_notices` rows.
pub(crate) fn signin_notices(base: Option<&str>, now: DateTime<Utc>) -> Vec<(String, String, String, String)> {
    let Some(base) = base else { return Vec::new() };
    MAILS.lock().expect("mails").iter().filter(|m| m.expires > now).map(|m| (
        m.id.clone(), m.party_id.clone(),
        format!("Your sign-in link for {}", m.client_name),
        format!("Someone, probably you, asked to sign in to {} with this address.\n\n\
            Open this link in the same browser to continue:\n\n  {base}/oauth/continue/{}\n\n\
            It works for {PENDING_TTL_MINS} minutes. If it wasn't you, ignore this email: nothing happens without the link.",
            m.client_name, m.token),
    )).collect()
}

fn consent_page(s: &RestState, state: &HubState, book: &ContactBook, p: &Pending, pending_id: &str, party_id: &str, basis: SignInBasis)
    -> axum::response::Response
{
    let Ok(Some(key)) = read_link_key(&s.paths.root) else {
        return signin_page(StatusCode::INTERNAL_SERVER_ERROR, "Something went wrong", "<h1>Something went wrong</h1>");
    };
    let Some(client) = state.chapter.live_client(&p.client_id) else {
        return signin_page(StatusCode::GONE, "Not set up", "<h1>That app is no longer set up with this chapter</h1>");
    };
    let me = state.invites.canonical_id(party_id);
    if !knows(state, &me) {
        return signin_page(StatusCode::FORBIDDEN, "Not on a committee",
            "<h1>You're not on a committee right now</h1><p>Ask a chapter lead to add you, then try again.</p>");
    }
    let token = mint_token(CONSENT_LABEL, &key, &[pending_id, &me, basis.tag()], p.expires);
    signin_page(StatusCode::OK, "Allow this app", &format!(
        "<p class=\"muted\">{chapter}</p><h1>Hi {who}. Let {app} show your chapter and act for you?</h1>\
         <ul><li>It will see what you can see: your jobs, your committees, the chapter's events and people.</li>\
         <li>It can do what you can do from your own chapter page. Everything it does is recorded as done through {app}.</li>\
         <li>It can't see or change anything you can't.</li></ul>\
         <form method=\"post\" action=\"/oauth/consent/{token}/allow\"><button>Allow {app}</button></form>\
         <p class=\"muted\">Not you, or not sure? Close this page. You can sign out of every app from your chapter page.</p>",
        chapter = esc(&s.hub_name), who = esc(&first_name(&name_by_id(state, book, &me))), app = esc(&client.name),
        token = esc(&token)))
}

/// `GET /oauth/continue/:token`: the link from the sign-in mail. Opening it shows the consent
/// page and changes nothing, so a mail scanner that fetches the link signs nobody in.
pub(crate) async fn oauth_continue(State(s): State<RestState>, Path(token): Path<String>) -> axum::response::Response {
    let now = Utc::now();
    let Ok(Some(key)) = read_link_key(&s.paths.root) else { return link_error_page(LinkError::Invalid) };
    let (f, _) = match read_token(SIGNIN_LABEL, &key, &token, 2, now) {
        Ok(v) => v,
        Err(e) => return link_error_page(e),
    };
    let Some(p) = pending_of(&f[0], now) else { return signin_page(StatusCode::GONE, "Start again", EXPIRED_PAGE) };
    let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
    consent_page(&s, &state, &load_book(&s).unwrap_or_default(), &p, &f[0], &f[1], SignInBasis::Email)
}

/// `POST /oauth/authorize/:id/link`: the person shows their chapter link instead.
pub(crate) async fn oauth_link(
    State(s): State<RestState>, Path(id): Path<String>,
    axum::extract::Form(form): axum::extract::Form<HashMap<String, String>>,
) -> axum::response::Response {
    let now = Utc::now();
    let Some(p) = pending_of(&id, now) else { return signin_page(StatusCode::GONE, "Start again", EXPIRED_PAGE) };
    let pasted = form.get("link").map(|l| l.trim()).unwrap_or("");
    let token = pasted.rsplit_once("/h/").map_or(pasted, |(_, t)| t).split(['/', '?', '#']).next().unwrap_or("");
    let Ok(Some(key)) = read_link_key(&s.paths.root) else { return link_error_page(LinkError::Invalid) };
    let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
    let party_id = match read_home_in(&state, &key, token, now) {
        Ok((party_id, _)) => party_id,
        Err(e) => return link_error_page(e),
    };
    consent_page(&s, &state, &load_book(&s).unwrap_or_default(), &p, &id, &party_id, SignInBasis::Link)
}

/// `POST /oauth/consent/:token/allow`: the person agrees. The hub hands the client a one-time
/// code, good for a minute, through the person's browser.
///
/// surface: oauth_consent   act: let a registered client act for this person, on the evidence they showed
/// S: medium/reversible [construct: the person signs out everywhere, or the operator revokes the client]
/// R: n/a   W: pass [construct: the consent token's MAC binds this request, this person and what they showed;
///    it was minted only after a mailed link was opened or a chapter link was shown]
/// O: pass [construct: the request is consumed before the code is made, so a consent is used once]
/// A: n/a here [construct: nothing is recorded until the client acts; each act then carries via=session]
/// V: present [construct: party_credentials_voided, client_revoked]
/// verdict: PASS
pub(crate) async fn oauth_allow(State(s): State<RestState>, Path(token): Path<String>) -> axum::response::Response {
    let now = Utc::now();
    let Ok(Some(key)) = read_link_key(&s.paths.root) else { return link_error_page(LinkError::Invalid) };
    let (f, _) = match read_token(CONSENT_LABEL, &key, &token, 3, now) {
        Ok(v) => v,
        Err(e) => return link_error_page(e),
    };
    let Some(basis) = SignInBasis::of(&f[2]) else { return link_error_page(LinkError::Invalid) };
    // One consent, one code: the request is taken out before anything else.
    let Some(p) = PENDING.lock().expect("pending").remove(&f[0]).filter(|p| p.expires > now) else {
        return signin_page(StatusCode::GONE, "Start again", EXPIRED_PAGE);
    };
    let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
    let Some(client) = state.chapter.live_client(&p.client_id) else {
        return signin_page(StatusCode::GONE, "Not set up", "<h1>That app is no longer set up with this chapter</h1>");
    };
    let code = random_id();
    {
        let mut codes = CODES.lock().expect("codes");
        prune(&mut codes, now, |c| c.expires);
        codes.insert(code.clone(), Code {
            party_id: f[1].clone(), client_id: p.client_id.clone(), redirect_uri: p.redirect_uri.clone(),
            challenge: p.challenge.clone(), basis, expires: now + chrono::Duration::seconds(CODE_TTL_SECS),
        });
    }
    let sep = if p.redirect_uri.contains('?') { '&' } else { '?' };
    let back = format!("{}{sep}code={code}&state={}", p.redirect_uri, urlencode(&p.state));
    // A page with a link, not a redirect: these pages forbid form posts from leaving the hub.
    use axum::response::IntoResponse;
    let page = format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\
         <meta name=\"robots\" content=\"noindex\"><meta http-equiv=\"refresh\" content=\"0;url={url}\"><title>Signed in</title>\
         <link rel=\"stylesheet\" href=\"/c.css\"></head><body><h1>You're signed in</h1>\
         <p><a href=\"{url}\">Continue to {app}</a></p></body></html>", url = esc(&back), app = esc(&client.name));
    (StatusCode::OK, [
        (axum::http::header::CACHE_CONTROL, "no-store"),
        (axum::http::header::REFERRER_POLICY, "no-referrer"),
        (axum::http::header::CONTENT_SECURITY_POLICY, KEY_PAGE_CSP),
    ], axum::response::Html(page)).into_response()
}

fn urlencode(s: &str) -> String {
    s.bytes().map(|b| match b {
        b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => (b as char).to_string(),
        _ => format!("%{b:02X}"),
    }).collect()
}

fn oauth_error(status: StatusCode, code: &str, description: &str) -> axum::response::Response {
    use axum::response::IntoResponse;
    (status, [(axum::http::header::CACHE_CONTROL, "no-store")],
        Json(serde_json::json!({ "error": code, "error_description": description }))).into_response()
}

fn token_answer(key: &[u8; 32], sess: &Session, now: DateTime<Utc>) -> axum::response::Response {
    use axum::response::IntoResponse;
    (StatusCode::OK, [(axum::http::header::CACHE_CONTROL, "no-store")], Json(serde_json::json!({
        "access_token": mint_session(key, sess, SessionKind::Access, now),
        "token_type": "Bearer",
        "expires_in": ACCESS_TTL_SECS,
        "refresh_token": mint_session(key, sess, SessionKind::Refresh, now),
    }))).into_response()
}

/// `POST /oauth/token`: trade a code and its PKCE verifier for a session, or refresh one.
///
/// surface: oauth_token   act: issue a session to a registered client for a person who agreed
/// S: medium/reversible [construct: one hour, renewable for thirty days; voided by epoch or client]
/// R: n/a   W: pass [construct: the code is single-use, a minute old at most, bound to the client, the redirect
///    address and the PKCE challenge; a refresh re-reads the client and the person's epoch]
/// O: pass [construct: the code is removed before it is checked, so a replay finds nothing]
/// A: n/a [construct: a session is evidence, not an act; acts made with it carry via=session]
/// V: present [construct: party_credentials_voided, client_revoked]
/// verdict: PASS
pub(crate) async fn oauth_token(
    State(s): State<RestState>, axum::extract::Form(form): axum::extract::Form<HashMap<String, String>>,
) -> axum::response::Response {
    let get = |k: &str| form.get(k).map(String::as_str).unwrap_or("");
    let now = Utc::now();
    let Ok(Some(key)) = read_link_key(&s.paths.root) else {
        return oauth_error(StatusCode::BAD_REQUEST, "invalid_grant", "nothing to exchange");
    };
    let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
    match get("grant_type") {
        "authorization_code" => {
            let Some(code) = CODES.lock().expect("codes").remove(get("code")) else {
                return oauth_error(StatusCode::BAD_REQUEST, "invalid_grant", "that code isn't good: used, expired or never issued");
            };
            if code.expires <= now || code.client_id != get("client_id") || code.redirect_uri != get("redirect_uri")
                || !valid_verifier(get("code_verifier")) || pkce_challenge(get("code_verifier")) != code.challenge
            {
                return oauth_error(StatusCode::BAD_REQUEST, "invalid_grant", "that code doesn't belong to this request");
            }
            if state.chapter.live_client(&code.client_id).is_none() {
                return oauth_error(StatusCode::BAD_REQUEST, "invalid_client", "that app's access was withdrawn");
            }
            let me = state.invites.canonical_id(&code.party_id);
            let sess = Session { epoch: state.chapter.epoch(&me), party_id: me, client_id: code.client_id, basis: code.basis };
            token_answer(&key, &sess, now)
        }
        "refresh_token" => {
            let sess = match read_session(&key, get("refresh_token"), SessionKind::Refresh, now) {
                Ok(sess) => sess,
                Err(_) => return oauth_error(StatusCode::BAD_REQUEST, "invalid_grant", "that refresh token isn't good"),
            };
            if !get("client_id").is_empty() && get("client_id") != sess.client_id {
                return oauth_error(StatusCode::BAD_REQUEST, "invalid_grant", "that refresh token belongs to another app");
            }
            if state.chapter.live_client(&sess.client_id).is_none() {
                return oauth_error(StatusCode::BAD_REQUEST, "invalid_client", "that app's access was withdrawn");
            }
            let me = state.invites.canonical_id(&sess.party_id);
            if sess.epoch != state.chapter.epoch(&me) || !knows(&state, &me) {
                return oauth_error(StatusCode::BAD_REQUEST, "invalid_grant", "sign in again");
            }
            token_answer(&key, &Session { party_id: me, ..sess }, now)
        }
        _ => oauth_error(StatusCode::BAD_REQUEST, "unsupported_grant_type", "use authorization_code or refresh_token"),
    }
}

/// `GET /.well-known/oauth-authorization-server`: where a client finds the routes above.
pub(crate) async fn oauth_metadata() -> axum::response::Response {
    use axum::response::IntoResponse;
    let base = std::env::var("HUB_PUBLIC_BASE_URL").unwrap_or_default();
    let base = base.trim_end_matches('/');
    Json(serde_json::json!({
        "issuer": base,
        "authorization_endpoint": format!("{base}/oauth/authorize"),
        "token_endpoint": format!("{base}/oauth/token"),
        "response_types_supported": ["code"],
        "grant_types_supported": ["authorization_code", "refresh_token"],
        "code_challenge_methods_supported": ["S256"],
        "token_endpoint_auth_methods_supported": ["none"],
    })).into_response()
}

/// Sign out everywhere: end every session issued for this person. The caller holds
/// [`COMMITMENT_LOCK`].
///
/// surface: party_credentials_voided   act: a person ends every session issued for them
/// S: low/reversible [construct: they sign in again]
/// R: n/a   W: pass [construct: only for oneself; `via` says how the word arrived]
/// O: pass [construct: ch::check: the epoch moves exactly one step]   A: pass [construct: by, via, digest]
/// V: n/a
/// verdict: PASS
pub(crate) async fn void_credentials(s: &RestState, me: &str, via: AckVia, digest: Option<String>) -> Result<u64, ApiError> {
    let epoch = { let ledger = s.ledger.lock().await; s.projected(&ledger).chapter.epoch(me) } + 1;
    chapter_witness(s, HubEvent::PartyCredentialsVoided {
        party_id: me.to_string(), epoch, by: me.to_string(), via, link_digest: digest,
    }).await
}

/// `POST /h/:token/signout`: "Sign out of every app", from a person's own chapter page.
pub(crate) async fn home_signout(State(s): State<RestState>, Path(token): Path<String>) -> axum::response::Response {
    let claim = match verified_home(&s, &token).await {
        Ok(c) => c,
        Err(page) => return page,
    };
    let _serial = COMMITMENT_LOCK.lock().await;
    let me = { let ledger = s.ledger.lock().await; s.projected(&ledger).invites.canonical_id(&claim.party_id) };
    match void_credentials(&s, &me, AckVia::Link, Some(claim.digest.clone())).await {
        Ok(_) => {
            // The link they came in on is over too. Hand them the new one, here and now: the only
            // other copy is in the next email the chapter sends them.
            let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
            let fresh = mint_home_at(&claim.key, &me, state.chapter.epoch(&me), Utc::now());
            link_page_response(StatusCode::OK, "Signed out", &format!(
                "<h1>You're signed out everywhere</h1>\
                 <p>Every app, every assistant's link and every chapter link in your email has stopped working, \
                 including the one you just used.</p>\
                 <p><a href=\"/h/{}\">This is your new chapter page</a>. Bookmark it, or wait for the next email from the chapter.</p>",
                esc(&fresh)))
        }
        Err(e) => api_error_page(&claim.token, e),
    }
}

#[cfg(test)]
pub(crate) mod testing {
    use super::*;

    /// A session for tests, as the token route would issue it.
    pub(crate) fn session_for(key: &[u8; 32], party_id: &str, client_id: &str, basis: SignInBasis, epoch: u64) -> String {
        mint_session(key, &Session { party_id: party_id.into(), client_id: client_id.into(), basis, epoch },
            SessionKind::Access, Utc::now())
    }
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

    async fn body_text(r: axum::response::Response) -> String {
        String::from_utf8(axum::body::to_bytes(r.into_body(), 1 << 20).await.unwrap().to_vec()).unwrap()
    }

    fn form(pairs: &[(&str, &str)]) -> axum::extract::Form<HashMap<String, String>> {
        axum::extract::Form(pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect())
    }

    fn query(pairs: &[(&str, &str)]) -> Query<HashMap<String, String>> {
        Query(pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect())
    }

    fn between<'a>(text: &'a str, before: &str, after: &str) -> &'a str {
        let start = text.find(before).unwrap_or_else(|| panic!("no {before:?} in {text}")) + before.len();
        &text[start..start + text[start..].find(after).expect("end")]
    }

    fn bearer(token: &str) -> axum::http::HeaderMap {
        let mut h = axum::http::HeaderMap::new();
        h.insert(axum::http::header::AUTHORIZATION, format!("Bearer {token}").parse().unwrap());
        h
    }

    const VERIFIER: &str = "a-verifier-that-is-long-enough-to-be-a-real-one-0123456789";
    const REDIRECT: &str = "https://site.example.org/auth/callback";

    #[test]
    fn pkce_s256_matches_the_rfc_s_own_example() {
        // RFC 7636, appendix B.
        assert_eq!(pkce_challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"), "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
        assert_eq!(b64url(b""), "");
        assert_eq!(b64url(b"f"), "Zg");
        assert_eq!(b64url(b"fo"), "Zm8");
        assert_eq!(b64url(b"foo"), "Zm9v");
        assert_eq!(b64url(&[0xfb, 0xff]), "-_8");
    }

    /// Slice 5's done-when, for sign-in: a registered client signs a person in; voiding ends
    /// their sessions; an unregistered client or origin gets nothing.
    #[tokio::test]
    async fn a_registered_client_signs_a_person_in_by_mailed_link_and_voiding_ends_the_session() {
        let (_dir, s) = fresh_rest_state(None).await;
        let (nat, yem) = (contact(&s, "Natalie Lead").await, contact(&s, "Yemaya Co").await);
        committee(&s, "Chapter leads", vec![nat.clone(), yem.clone()], vec![], true).await;
        let client_id = {
            let _serial = COMMITMENT_LOCK.lock().await;
            // A client can't name an address that isn't https (or this machine), and needs one to return to.
            assert!(register_client(&s, ClientBody { name: "Bad".into(), redirect_uris: vec!["http://evil.example/cb".into()], origins: vec![] }).await.is_err());
            register_client(&s, ClientBody { name: "Chapter site".into(), redirect_uris: vec![REDIRECT.into()],
                origins: vec!["https://site.example.org".into()] }).await.expect("register")["client_id"].as_str().unwrap().to_string()
        };
        let challenge = pkce_challenge(VERIFIER);
        let ask = |client: &str, redirect: &str| query(&[("response_type", "code"), ("client_id", client), ("redirect_uri", redirect),
            ("code_challenge", &challenge), ("code_challenge_method", "S256"), ("state", "xyz 1")]);

        // An unknown client, or a redirect address that isn't the client's own, gets a page and no redirect.
        let r = oauth_authorize(State(s.clone()), ask("not-a-client", REDIRECT)).await;
        assert_eq!(r.status(), StatusCode::BAD_REQUEST);
        let r = oauth_authorize(State(s.clone()), ask(&client_id, "https://evil.example/cb")).await;
        assert_eq!(r.status(), StatusCode::BAD_REQUEST);
        assert!(!body_text(r).await.contains("evil.example"));
        // No PKCE, no sign-in.
        let r = oauth_authorize(State(s.clone()), query(&[("response_type", "code"), ("client_id", &client_id), ("redirect_uri", REDIRECT)])).await;
        assert_eq!(r.status(), StatusCode::BAD_REQUEST);

        let page = body_text(oauth_authorize(State(s.clone()), ask(&client_id, REDIRECT)).await).await;
        assert!(page.contains("Chapter site wants to show you your chapter"));
        let pending = between(&page, "/oauth/authorize/", "/mail").to_string();

        // An address the chapter doesn't hold: the same page, and no mail.
        let unknown = body_text(oauth_mail(State(s.clone()), Path(pending.clone()), form(&[("address", "stranger@example.org")])).await).await;
        assert!(unknown.contains("Check your email"));
        assert!(signin_notices(Some("https://hub.example"), Utc::now()).is_empty());
        // The address it does hold: the same page, and one mail for the carrier.
        let known = body_text(oauth_mail(State(s.clone()), Path(pending.clone()), form(&[("address", " Natalie.Lead@example.org ")])).await).await;
        assert_eq!(known, unknown, "the page doesn't say whether the address is known");
        let mails: Vec<_> = signin_notices(Some("https://hub.example"), Utc::now()).into_iter()
            .filter(|m| m.1 == nat.party_id).collect();
        assert_eq!(mails.len(), 1);
        assert!(mails[0].2.contains("Chapter site"));
        let mailed = between(&mails[0].3, "https://hub.example/oauth/continue/", "\n").to_string();
        // At most three an hour to one address.
        for _ in 0..5 {
            oauth_mail(State(s.clone()), Path(pending.clone()), form(&[("address", "natalie.lead@example.org")])).await;
        }
        assert_eq!(signin_notices(Some("https://hub.example"), Utc::now()).iter().filter(|m| m.1 == nat.party_id).count(),
            MAILS_PER_ADDRESS_PER_HOUR);

        // Opening the mailed link shows the consent page and issues nothing.
        let consent = body_text(oauth_continue(State(s.clone()), Path(mailed.clone())).await).await;
        assert!(consent.contains("Hi Natalie") && consent.contains("Allow Chapter site"));
        assert!(CODES.lock().unwrap().values().all(|c| c.party_id != nat.party_id), "a mail scanner signs nobody in");
        let consent_token = between(&consent, "/oauth/consent/", "/allow").to_string();

        // Allowing hands the client a code through the browser, with its state.
        let done = body_text(oauth_allow(State(s.clone()), Path(consent_token.clone())).await).await;
        let back = between(&done, "url=", "\"").replace("&amp;", "&");
        assert!(back.starts_with(&format!("{REDIRECT}?code=")) && back.ends_with("&state=xyz%201"), "{back}");
        let code = between(&back, "code=", "&state").to_string();
        // A consent is used once.
        assert_eq!(oauth_allow(State(s.clone()), Path(consent_token)).await.status(), StatusCode::GONE);

        // The code needs the verifier, the same client and the same redirect address.
        let trade = |code: &str, verifier: &str, client: &str| form(&[("grant_type", "authorization_code"), ("code", code),
            ("code_verifier", verifier), ("client_id", client), ("redirect_uri", REDIRECT)]);
        let wrong = oauth_token(State(s.clone()), trade(&code, "the-wrong-verifier-but-long-enough-to-pass-length-00", &client_id)).await;
        assert_eq!(wrong.status(), StatusCode::BAD_REQUEST);
        // ...and a failed try spends it: the right verifier afterwards finds nothing.
        assert_eq!(oauth_token(State(s.clone()), trade(&code, VERIFIER, &client_id)).await.status(), StatusCode::BAD_REQUEST);

        // Start again, and trade properly.
        let page = body_text(oauth_authorize(State(s.clone()), ask(&client_id, REDIRECT)).await).await;
        let pending = between(&page, "/oauth/authorize/", "/mail").to_string();
        // This time by chapter link.
        let key = { let _serial = COMMITMENT_LOCK.lock().await; key_of(&s).unwrap() };
        let home = format!("https://hub.example/h/{}", mint_home(&key, &yem.party_id, Utc::now()));
        let consent = body_text(oauth_link(State(s.clone()), Path(pending), form(&[("link", &home)])).await).await;
        assert!(consent.contains("Hi Yemaya"));
        let done = body_text(oauth_allow(State(s.clone()), Path(between(&consent, "/oauth/consent/", "/allow").to_string())).await).await;
        let back = between(&done, "url=", "\"").replace("&amp;", "&");
        let code = between(&back, "code=", "&state").to_string();
        let ok = oauth_token(State(s.clone()), trade(&code, VERIFIER, &client_id)).await;
        assert_eq!(ok.status(), StatusCode::OK);
        let tokens: serde_json::Value = serde_json::from_str(&body_text(ok).await).unwrap();
        assert_eq!((tokens["token_type"].as_str(), tokens["expires_in"].as_i64()), (Some("Bearer"), Some(ACCESS_TTL_SECS)));
        let (access, refresh) = (tokens["access_token"].as_str().unwrap().to_string(), tokens["refresh_token"].as_str().unwrap().to_string());
        assert_eq!(oauth_token(State(s.clone()), trade(&code, VERIFIER, &client_id)).await.status(), StatusCode::BAD_REQUEST, "a code is used once");

        // The session reads as Yemaya, as a session through that app; shown only a link, it ranks as a link.
        let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
        let caller = caller_of(&s, &state, &bearer(&access)).expect("caller");
        assert_eq!(caller.viewer.party(), Some(yem.party_id.as_str()));
        assert_eq!(caller.evidence, Some(Evidence { via: AckVia::Session, rank: 1 }));
        assert_eq!(caller.client_id.as_deref(), Some(client_id.as_str()));
        let mailed_session = Session { party_id: nat.party_id.clone(), client_id: client_id.clone(), basis: SignInBasis::Email, epoch: 0 };
        assert_eq!(mailed_session.evidence(), Evidence { via: AckVia::Session, rank: 2 });
        // A refresh token isn't an access token, and the reverse.
        assert_eq!(caller_of(&s, &state, &bearer(&refresh)).err().map(|e| e.status), Some(StatusCode::UNAUTHORIZED));
        assert!(read_session(&key, &access, SessionKind::Refresh, Utc::now()).is_err());
        // A chapter link still reads as a link.
        let link = mint_home(&key, &yem.party_id, Utc::now());
        assert_eq!(caller_of(&s, &state, &bearer(&link)).unwrap().evidence, Some(Evidence::from(AckVia::Link)));

        // Refreshing gives a new session.
        let again = oauth_token(State(s.clone()), form(&[("grant_type", "refresh_token"), ("refresh_token", &refresh)])).await;
        assert_eq!(again.status(), StatusCode::OK);

        // Signing out everywhere ends the session, the refresh and the link they held; a link minted after works.
        { let _serial = COMMITMENT_LOCK.lock().await; void_credentials(&s, &yem.party_id, AckVia::Link, None).await.expect("void"); }
        let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
        assert_eq!(caller_of(&s, &state, &bearer(&access)).err().map(|e| e.status), Some(StatusCode::UNAUTHORIZED));
        assert_eq!(oauth_token(State(s.clone()), form(&[("grant_type", "refresh_token"), ("refresh_token", &refresh)])).await.status(),
            StatusCode::BAD_REQUEST);
        assert_eq!(caller_of(&s, &state, &bearer(&link)).err().map(|e| e.status), Some(StatusCode::UNAUTHORIZED));
        let fresh = mint_home_at(&key, &yem.party_id, state.chapter.epoch(&yem.party_id), Utc::now());
        assert_ne!(fresh, link);
        assert_eq!(caller_of(&s, &state, &bearer(&fresh)).unwrap().evidence, Some(Evidence::from(AckVia::Link)));
        // Someone who never signed out keeps exactly the kind of link they always had.
        assert_eq!(mint_home_at(&key, &nat.party_id, 0, Utc::now()).matches('.').count(), 2);
        assert!(caller_of(&s, &state, &bearer(&mint_home(&key, &nat.party_id, Utc::now()))).is_ok());
        // A link can't claim an epoch it wasn't minted in: the epoch is under the MAC.
        assert!(caller_of(&s, &state, &bearer(&fresh.replacen(".1.", ".2.", 1))).is_err());

        // Revoking the client ends every session it holds.
        let nat_access = testing::session_for(&key, &nat.party_id, &client_id, SignInBasis::Email, 0);
        assert!(caller_of(&s, &state, &bearer(&nat_access)).is_ok());
        { let _serial = COMMITMENT_LOCK.lock().await;
          chapter_witness(&s, HubEvent::ClientRevoked { client_id: client_id.clone(), revoked_by: s.sovereign_lct_id }).await.expect("revoke"); }
        let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
        assert_eq!(caller_of(&s, &state, &bearer(&nat_access)).err().map(|e| e.status), Some(StatusCode::UNAUTHORIZED));
        assert_eq!(oauth_authorize(State(s.clone()), ask(&client_id, REDIRECT)).await.status(), StatusCode::BAD_REQUEST);
    }
}
