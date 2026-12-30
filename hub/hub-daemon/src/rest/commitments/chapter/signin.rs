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
// How long a sign-in works is the chapter's law (`link_lifetimes.sign_in`, 15 minutes by
// default, and per role under `by_role`: PRD_JOINED_SITE_ROLE_SCOPED_VISIBILITY R10), counted
// from `GET /oauth/authorize`, not from the mail. Until the hub knows who is signing in, a started
// sign-in lives for the longest any role may have; the mailed link, the code and the consent all
// stop at the person's own.
/// Sign-ins one source may have started and not finished. Without it, a loop of requests would
/// push everyone else's started sign-ins out of the table.
const MAX_PENDING_PER_SOURCE: usize = 20;
const CODE_TTL_SECS: i64 = 60;
/// Sign-in mails one address may be sent in an hour.
const MAILS_PER_ADDRESS_PER_HOUR: usize = 5;
/// Wrong codes one started sign-in may be shown before its codes stop working. Six digits and
/// five tries: one chance in two hundred thousand of guessing.
const MAX_CODE_TRIES: u32 = 5;
/// The file the hub touches when a sign-in mail is waiting, so the carrier can send it now
/// instead of at its next timed pass. In the hub's directory; see `examples/chapter/README.md`.
pub(crate) const CARRIER_WAKE_FILE: &str = "carrier.wake";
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
    /// The sign-in this token descends from. Every refresh stays in its family.
    pub family: String,
    /// Which refresh in the family this is. A refresh token is good once, at the family's current number.
    pub seq: u64,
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
    mint_token(SESSION_LABEL, key, &[&sess.party_id, &sess.client_id, sess.basis.tag(), &sess.epoch.to_string(), kind.tag(),
        &sess.family, &sess.seq.to_string()], now + ttl)
}

/// Read a session token of the wanted kind. A refresh token is not an access token, or the
/// reverse: the kind is under the MAC.
pub(crate) fn read_session(key: &[u8; 32], token: &str, kind: SessionKind, now: DateTime<Utc>) -> Result<Session, LinkError> {
    let (f, _digest) = read_token(SESSION_LABEL, key, token, 7, now)?;
    if f[4] != kind.tag() {
        return Err(LinkError::Invalid);
    }
    Ok(Session {
        party_id: f[0].clone(),
        client_id: f[1].clone(),
        basis: SignInBasis::of(&f[2]).ok_or(LinkError::Invalid)?,
        epoch: f[3].parse().map_err(|_| LinkError::Invalid)?,
        family: f[5].clone(),
        seq: f[6].parse().map_err(|_| LinkError::Invalid)?,
    })
}

// ---------------------------------------------------------------------------------------------
// Session families: a refresh token is used once
// ---------------------------------------------------------------------------------------------
//
// Every client here is public, so a refresh token is rotated on use and a reused one ends its
// whole family (OAuth 2.1 §4.3.1, RFC 9700 §4.14.2). A stolen refresh token is then good until
// either holder next refreshes, and the second to try ends the session for both.

/// One sign-in and the refreshes that descend from it.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
struct Family {
    party_id: String,
    client_id: String,
    /// The number the one good refresh token carries.
    seq: u64,
    expires: DateTime<Utc>,
    #[serde(default)]
    revoked: bool,
}

#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
struct Families {
    families: std::collections::BTreeMap<String, Family>,
}

/// What became of a refresh.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Rotation {
    /// The token was the family's current one. The next carries this number.
    Rotated(u64),
    /// The token had been used already. The family is ended.
    Reused,
    /// No such family, or it has ended or run out.
    Gone,
}

static FAMILIES: LazyLock<Mutex<HashMap<std::path::PathBuf, Families>>> = LazyLock::new(Default::default);

fn families_path(root: &std::path::Path) -> std::path::PathBuf {
    root.join("chapter-sessions.json")
}

/// Read or change the hub's session families. The file (0600, beside the contact book) is read
/// once and written through on every change, with families past their time dropped.
fn with_families<T>(root: &std::path::Path, now: DateTime<Utc>, f: impl FnOnce(&mut Families) -> (T, bool)) -> Result<T, ApiError> {
    let mut all = FAMILIES.lock().expect("families");
    if !all.contains_key(root) {
        let loaded = match std::fs::read(families_path(root)) {
            Ok(b) => serde_json::from_slice(&b).map_err(|e| ApiError::internal(anyhow::anyhow!("sessions file: {e}")))?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Families::default(),
            Err(e) => return Err(ApiError::internal(e.into())),
        };
        all.insert(root.to_path_buf(), loaded);
    }
    let fams = all.get_mut(root).expect("just inserted");
    let (out, changed) = f(fams);
    if changed {
        fams.families.retain(|_, v| v.expires > now);
        let bytes = serde_json::to_vec_pretty(fams).map_err(|e| ApiError::internal(e.into()))?;
        hub_lib::atomic_file::write_atomic_mode(&families_path(root), bytes, 0o600).map_err(ApiError::internal)?;
    }
    Ok(out)
}

/// Start a family for a new sign-in.
fn open_family(root: &std::path::Path, party_id: &str, client_id: &str, now: DateTime<Utc>) -> Result<String, ApiError> {
    let id = random_id();
    with_families(root, now, |f| {
        f.families.insert(id.clone(), Family { party_id: party_id.into(), client_id: client_id.into(), seq: 0,
            expires: now + chrono::Duration::days(REFRESH_TTL_DAYS), revoked: false });
        ((), true)
    })?;
    Ok(id)
}

/// Use a refresh token: it must be its family's current one. Anything else ends the family.
fn rotate_family(root: &std::path::Path, family: &str, seq: u64, now: DateTime<Utc>) -> Result<Rotation, ApiError> {
    with_families(root, now, |f| match f.families.get_mut(family) {
        None => (Rotation::Gone, false),
        Some(fam) if fam.revoked || fam.expires <= now => (Rotation::Gone, false),
        Some(fam) if fam.seq == seq => {
            fam.seq += 1;
            fam.expires = now + chrono::Duration::days(REFRESH_TTL_DAYS);
            (Rotation::Rotated(fam.seq), true)
        }
        Some(fam) => {
            fam.revoked = true;
            (Rotation::Reused, true)
        }
    })
}

/// Whether a session's family was ended by a reused refresh token. Its access tokens end with it.
/// A family the hub has no note of is not "ended": the token's own MAC, epoch and hour stand.
pub(crate) fn family_revoked(root: &std::path::Path, family: &str) -> bool {
    !family.is_empty()
        && with_families(root, Utc::now(), |f| (f.families.get(family).is_some_and(|x| x.revoked), false)).unwrap_or(false)
}

/// Who a request came from, for per-source limits.
///
/// A peer that isn't loopback is the source: its headers are its own to write. Behind a local
/// proxy or tunnel (a loopback peer), the source is read from a header:
/// - the one the host names in `HUB_CLIENT_IP_HEADER` (for example `cf-connecting-ip`), or
/// - failing that, the **last** `x-forwarded-for` hop: the one the nearest proxy appended. The
///   first hop is whatever the client wrote, so it is never used.
///
/// A value that isn't an address falls back to the peer.
pub(crate) fn source_from(headers: &axum::http::HeaderMap, peer: &SocketAddr, named: Option<&str>) -> String {
    if !peer.ip().is_loopback() {
        return peer.ip().to_string();
    }
    let header = named.map(str::trim).filter(|n| !n.is_empty()).unwrap_or("x-forwarded-for");
    headers.get(header).and_then(|v| v.to_str().ok())
        .and_then(|v| v.rsplit(',').next())
        .and_then(|v| v.trim().parse::<std::net::IpAddr>().ok())
        .map(|ip| ip.to_string())
        .unwrap_or_else(|| peer.ip().to_string())
}

pub(crate) fn source_of(headers: &axum::http::HeaderMap, peer: &SocketAddr) -> String {
    source_from(headers, peer, std::env::var("HUB_CLIENT_IP_HEADER").ok().as_deref())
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
    source: String,
    /// When `GET /oauth/authorize` started it: every lifetime is counted from here.
    started: DateTime<Utc>,
    /// `started` plus the longest sign-in any role may have ([`LinkLifetimesPolicy::widest`]).
    expires: DateTime<Utc>,
    /// Wrong codes shown so far.
    tries: u32,
}

/// When a started sign-in ends for this person: its start plus their own sign-in lifetime (the
/// strictest of their roles), never later than the started sign-in itself.
fn deadline_for(p: &Pending, state: &HubState, rules: &LinkLifetimesPolicy, party_id: &str) -> (DateTime<Utc>, Lifetime) {
    let life = rules.for_roles(LinkKind::SignIn, &link_roles_of(state, party_id, p.started));
    let end = life.duration().map_or(p.expires, |d| (p.started + d).min(p.expires));
    (end, life)
}

/// "for 15 minutes from when you started", as a page says it before the hub knows who is asking:
/// with role settings in law, the longest, said as "up to".
fn signin_rule_words(rules: &LinkLifetimesPolicy) -> String {
    if rules.varies_by_role(LinkKind::SignIn) {
        format!("for up to {} from when you started (less for some roles; the email says exactly)",
            rules.widest(LinkKind::SignIn).spoken())
    } else {
        format!("for {} from when you started", rules.of(LinkKind::SignIn).spoken())
    }
}

/// The page a sign-in that ran out of time shows: what ran out, the rule, and the way on (R10).
fn signin_expired(rules: &LinkLifetimesPolicy) -> axum::response::Response {
    signin_page(StatusCode::GONE, "Start again", &format!(
        "<h1>That sign-in took too long</h1><p>Sign-in links and codes work {}, as the chapter's rules set.</p>\
         <p>Go back to the app and start signing in again.</p>", esc(&signin_rule_words(rules))))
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
    pending_id: String,
    party_id: String,
    token: String,
    /// The six digits for the page where the sign-in started, for a mail read on another
    /// device. Emptied once used.
    code: String,
    client_name: String,
    /// When the link and the code stop: the sign-in's start plus this person's lifetime.
    expires: DateTime<Utc>,
    /// That lifetime, for the mail to state (R10).
    lifetime: Lifetime,
}

static PENDING: LazyLock<Mutex<HashMap<String, Pending>>> = LazyLock::new(Default::default);
static CODES: LazyLock<Mutex<HashMap<String, Code>>> = LazyLock::new(Default::default);
static MAILS: LazyLock<Mutex<Vec<Mail>>> = LazyLock::new(Default::default);
static MAILED: LazyLock<Mutex<HashMap<String, Vec<DateTime<Utc>>>>> = LazyLock::new(Default::default);

fn six_digits() -> String {
    let n = rand::RngCore::next_u64(&mut rand::rngs::OsRng) % 1_000_000;
    format!("{n:06}")
}

/// Tell the carrier a mail is waiting: touch `<hub dir>/carrier.wake`. Best effort; without it
/// the mail leaves at the carrier's next timed pass.
fn wake_carrier(root: &std::path::Path) {
    if let Err(e) = std::fs::write(root.join(CARRIER_WAKE_FILE), Utc::now().to_rfc3339()) {
        tracing::debug!("couldn't touch {CARRIER_WAKE_FILE}: {e}");
    }
}

/// A plausible email address, for prefilling a form. It proves nothing: the mailed link does.
fn plausible_address(a: &str) -> bool {
    let Some((local, domain)) = a.split_once('@') else { return false };
    a.len() <= 254 && !local.is_empty() && local.len() <= 64 && domain.contains('.')
        && !domain.starts_with('.') && !domain.ends_with('.') && !domain.contains('@')
        && a.chars().all(|c| c.is_ascii_graphic() && !matches!(c, '<' | '>' | '"' | '\'' | '(' | ')' | ',' | ';' | ':' | '[' | ']' | '\\'))
}

/// The cookie that marks the browser a sign-in started in. Named per sign-in, so two started
/// in one browser don't clobber each other. It holds nothing secret: it only tells the hub
/// whether a mailed link was opened where the app can finish.
fn started_here_cookie(pending_id: &str) -> String {
    format!("w4signin_{}", &pending_id[..pending_id.len().min(16)])
}

fn started_here(headers: &axum::http::HeaderMap, pending_id: &str) -> bool {
    let name = started_here_cookie(pending_id);
    headers.get_all(axum::http::header::COOKIE).iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .any(|c| c.trim().split_once('=').is_some_and(|(k, _)| k == name))
}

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
/// W: pass [construct: the client is registered and live, and the redirect address is one of its own, matched exactly;
///    one source may hold MAX_PENDING_PER_SOURCE started sign-ins]
/// O: n/a   A: n/a   V: n/a
/// verdict: PASS
pub(crate) async fn oauth_authorize(
    State(s): State<RestState>, ConnectInfo(peer): ConnectInfo<SocketAddr>, headers: axum::http::HeaderMap,
    q: Query<HashMap<String, String>>,
) -> axum::response::Response {
    authorize_as(&source_of(&headers, &peer), State(s), q).await
}

async fn authorize_as(
    source: &str, State(s): State<RestState>, Query(q): Query<HashMap<String, String>>,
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
    let rules = link_rules(&s).await;
    let widest = rules.widest(LinkKind::SignIn).duration().unwrap_or_else(|| chrono::Duration::minutes(15));
    {
        let mut pending = PENDING.lock().expect("pending");
        prune(&mut pending, now, |p| p.expires);
        if pending.values().filter(|p| p.source == source).count() >= MAX_PENDING_PER_SOURCE {
            return signin_page(StatusCode::TOO_MANY_REQUESTS, "Too many sign-ins",
                "<h1>Too many sign-ins were started from here</h1><p>Finish one of them, or wait half an hour and try again.</p>");
        }
        pending.insert(id.clone(), Pending {
            client_id: client.client_id.clone(), redirect_uri: get("redirect_uri").to_string(),
            challenge: get("code_challenge").to_string(), state: get("state").to_string(), source: source.to_string(),
            started: now, expires: now + widest, tries: 0,
        });
    }
    // A hint from the app (OpenID's `login_hint`): the address it knows the person by. It only
    // fills the field; the mailed link is still the proof.
    let hint = q.get("login_hint").map(|h| h.trim().to_lowercase()).filter(|h| plausible_address(h)).unwrap_or_default();
    let mut page = signin_page(StatusCode::OK, "Sign in", &format!(
        "<p class=\"muted\">{chapter}</p><h1>{app} wants to show you your chapter</h1>\
         <p>First, show {chapter} it's you. Nothing is shared with {app} until you say so on the next page.</p>{forms}",
        chapter = esc(&s.hub_name), app = esc(&client.name), forms = signin_forms(&id, &hint, "Email me a sign-in link")));
    let secure = if link_base().is_some_and(|b| b.starts_with("https://")) { "; Secure" } else { "" };
    if let Ok(v) = format!("{}=1; Path=/oauth; Max-Age={}; HttpOnly; SameSite=Lax{secure}",
        started_here_cookie(&id), widest.num_seconds()).parse() {
        page.headers_mut().append(axum::http::header::SET_COOKIE, v);
    }
    page
}

/// The two ways to show who you are: an address to mail, or a chapter link.
fn signin_forms(id: &str, address: &str, button: &str) -> String {
    format!(
        "<form method=\"post\" action=\"/oauth/authorize/{id}/mail\" class=\"stack\">\
         <label>The email address the chapter has for you\
         <input type=\"email\" name=\"address\" required autocomplete=\"email\" value=\"{address}\"></label>\
         <button>{button}</button></form>\
         <details><summary>Or use your chapter link</summary>\
         <form method=\"post\" action=\"/oauth/authorize/{id}/link\" class=\"stack\">\
         <label>Paste the link from your latest chapter email<input name=\"link\" required autocomplete=\"off\"></label>\
         <button>Continue</button>\
         <p class=\"muted\">A link shows less than an email you just opened, so a few things may then need a second lead.</p>\
         </form></details>",
        id = esc(id), address = esc(address), button = esc(button))
}

/// The form for the six digits in the sign-in mail.
fn code_form(id: &str) -> String {
    format!(
        "<form method=\"post\" action=\"/oauth/authorize/{id}/code\" class=\"stack\">\
         <label>Got the email on another device? Enter the code from it\
         <input name=\"code\" required inputmode=\"numeric\" pattern=\"[0-9]{{6}}\" maxlength=\"6\" autocomplete=\"one-time-code\"></label>\
         <button>Continue with the code</button></form>", id = esc(id))
}

fn pending_of(id: &str, now: DateTime<Utc>) -> Option<Pending> {
    PENDING.lock().expect("pending").get(id).filter(|p| p.expires > now).cloned()
}

/// What anyone sees after asking for a mail, known address or not: it never says which, and so
/// never whose role's lifetime applies.
fn mail_sent_page(id: &str, rules: &LinkLifetimesPolicy) -> axum::response::Response {
    signin_page(StatusCode::OK, "Check your email", &format!(
        "<h1>Check your email</h1>\
         <p>If this is the address the chapter has for you, the link arrives within a minute or two. \
         It works {rule}. Check spam too.</p>\
         <p>Not there? Try the address the chapter's emails come to, or use your chapter link. \
         If you've asked several times, wait a few minutes: we limit how many links we send.</p>\
         {code}{forms}", rule = esc(&signin_rule_words(rules)), code = code_form(id),
         forms = signin_forms(id, "", "Email me a link at this address")))
}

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
    let rules = link_rules(&s).await;
    let Some(p) = pending_of(&id, now) else { return signin_expired(&rules) };
    let address = form.get("address").map(|a| a.trim().to_lowercase()).unwrap_or_default();
    let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
    let book = load_book(&s).unwrap_or_default();
    // Any of the person's addresses (R9), not only the one mail goes to.
    let party = person_by_address(&state, &book, &address);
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
        // The person's own lifetime, by their roles, counted from the start (R10). A sign-in already
        // past it for them sends nothing: the page still reads the same.
        let (expires, lifetime) = deadline_for(&p, &state, &rules, &state.invites.canonical_id(&party.party_id));
        if allowed && expires > now {
            let token = mint_token(SIGNIN_LABEL, &key, &[&id, &party.party_id], expires);
            {
                let mut mails = MAILS.lock().expect("mails");
                mails.retain(|m| m.expires > now);
                mails.push(Mail { id: format!("signin:{}", random_id()), pending_id: id.clone(), party_id: party.party_id,
                    token, code: six_digits(), client_name, expires, lifetime });
            }
            wake_carrier(&s.paths.root);
        }
    }
    mail_sent_page(&id, &rules)
}

/// `POST /oauth/authorize/:id/code`: the six digits from the sign-in mail, typed on the page
/// where the sign-in started, for a mail read on another device.
///
/// surface: signin_code   act: none (shows the consent page, as opening the mailed link does)
/// S: low/reversible   R: n/a
/// W: pass [construct: the code was mailed only to an address the chapter holds, for this started sign-in;
///    it is used once; MAX_CODE_TRIES wrong codes end every code for the sign-in]
/// O: n/a   A: n/a   V: n/a
/// verdict: PASS
pub(crate) async fn oauth_code(
    State(s): State<RestState>, Path(id): Path<String>,
    axum::extract::Form(form): axum::extract::Form<HashMap<String, String>>,
) -> axum::response::Response {
    let now = Utc::now();
    let Some(p) = pending_of(&id, now) else { return signin_expired(&link_rules(&s).await) };
    let typed: String = form.get("code").map(|c| c.chars().filter(|c| !c.is_whitespace()).collect()).unwrap_or_default();
    let too_many = || signin_page(StatusCode::TOO_MANY_REQUESTS, "Start again",
        "<h1>Too many wrong codes</h1><p>Go back to the app and start again.</p>");
    if p.tries >= MAX_CODE_TRIES {
        return too_many();
    }
    let party = (typed.len() == 6).then(|| {
        let mut mails = MAILS.lock().expect("mails");
        mails.iter_mut().find(|m| m.pending_id == id && m.expires > now && !m.code.is_empty() && m.code == typed)
            .map(|m| { m.code.clear(); m.party_id.clone() })
    }).flatten();
    let Some(party_id) = party else {
        let tries = {
            let mut pending = PENDING.lock().expect("pending");
            pending.get_mut(&id).map(|p| { p.tries += 1; p.tries }).unwrap_or(MAX_CODE_TRIES)
        };
        if tries >= MAX_CODE_TRIES {
            return too_many();
        }
        return signin_page(StatusCode::BAD_REQUEST, "Check the code", &format!(
            "<h1>That code doesn't match</h1><p>Use the six digits from the newest sign-in email.</p>{}", code_form(&id)));
    };
    let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
    let rules = link_rules(&s).await;
    consent_page(&s, &state, &load_book(&s).unwrap_or_default(), &rules, &p, &id, &party_id, SignInBasis::Email)
}

/// The sign-in mails the carrier should send now, as `due_notices` rows.
pub(crate) fn signin_notices(base: Option<&str>, now: DateTime<Utc>) -> Vec<(String, String, String, String)> {
    let Some(base) = base else { return Vec::new() };
    MAILS.lock().expect("mails").iter().filter(|m| m.expires > now).map(|m| (
        m.id.clone(), m.party_id.clone(),
        format!("Your sign-in link for {}", m.client_name),
        format!("Someone, probably you, asked to sign in to {} with this address.\n\n\
            Open this link in the browser where you asked for it:\n\n  {base}/oauth/continue/{}\n\n\
            Reading this on another device? Enter this code on the page where you asked instead: {}\n\n\
            Both work for {} from when you started signing in, until {}. If it wasn't you, ignore this email: \
            nothing happens without the link or the code.",
            m.client_name, m.token, m.code, m.lifetime.spoken(), m.expires.format("%H:%M UTC")),
    )).collect()
}

#[allow(clippy::too_many_arguments)]
fn consent_page(s: &RestState, state: &HubState, book: &ContactBook, rules: &LinkLifetimesPolicy, p: &Pending, pending_id: &str,
    party_id: &str, basis: SignInBasis) -> axum::response::Response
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
    // The consent ends with the person's own sign-in lifetime, not the widest one.
    let (deadline, _) = deadline_for(p, state, rules, &me);
    if deadline <= Utc::now() {
        return signin_expired(rules);
    }
    let token = mint_token(CONSENT_LABEL, &key, &[pending_id, &me, basis.tag()], deadline);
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
///
/// Opened in a browser other than the one that started the sign-in, the app couldn't finish
/// there (its PKCE verifier is in the first browser), so the page says so and shows the code to
/// type there instead. "This is the device I started on" goes on, for a browser that drops cookies.
pub(crate) async fn oauth_continue(
    State(s): State<RestState>, Path(token): Path<String>, headers: axum::http::HeaderMap,
    Query(q): Query<HashMap<String, String>>,
) -> axum::response::Response {
    let now = Utc::now();
    let rules = link_rules(&s).await;
    let Ok(Some(key)) = read_link_key(&s.paths.root) else { return link_error_page(LinkError::Invalid) };
    let (f, _) = match read_token(SIGNIN_LABEL, &key, &token, 2, now) {
        Ok(v) => v,
        Err(LinkError::Expired) => return signin_expired(&rules),
        Err(e) => return link_error_page(e),
    };
    let Some(p) = pending_of(&f[0], now) else { return signin_expired(&rules) };
    if !started_here(&headers, &f[0]) && !q.contains_key("here") {
        let code = MAILS.lock().expect("mails").iter().find(|m| m.token == token && !m.code.is_empty())
            .map(|m| (m.code.clone(), m.lifetime));
        if let Some((code, lifetime)) = code {
            return signin_page(StatusCode::OK, "Finish where you started", &format!(
                "<h1>Finish on the device where you started</h1>\
                 <p>The app is waiting in the browser where you asked for this email, and it can only finish there. \
                 On that page, enter this code:</p><p class=\"code\"><strong>{code}</strong></p>\
                 <p class=\"muted\">It works for {life} from when you started signing in.</p>\
                 <p class=\"muted\"><a href=\"/oauth/continue/{token}?here=1\">This is the device I started on</a></p>",
                code = esc(&code), token = esc(&token), life = esc(&lifetime.spoken())));
        }
    }
    let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
    consent_page(&s, &state, &load_book(&s).unwrap_or_default(), &rules, &p, &f[0], &f[1], SignInBasis::Email)
}

/// `POST /oauth/authorize/:id/link`: the person shows their chapter link instead.
pub(crate) async fn oauth_link(
    State(s): State<RestState>, Path(id): Path<String>,
    axum::extract::Form(form): axum::extract::Form<HashMap<String, String>>,
) -> axum::response::Response {
    let now = Utc::now();
    let rules = link_rules(&s).await;
    let Some(p) = pending_of(&id, now) else { return signin_expired(&rules) };
    let pasted = form.get("link").map(|l| l.trim()).unwrap_or("");
    let token = pasted.rsplit_once("/h/").map_or(pasted, |(_, t)| t).split(['/', '?', '#']).next().unwrap_or("");
    let Ok(Some(key)) = read_link_key(&s.paths.root) else { return link_error_page(LinkError::Invalid) };
    let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
    let party_id = match read_home_in(&state, &key, token, now) {
        Ok((party_id, _)) => party_id,
        Err(e) => return link_error_page(e),
    };
    consent_page(&s, &state, &load_book(&s).unwrap_or_default(), &rules, &p, &id, &party_id, SignInBasis::Link)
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
        Err(LinkError::Expired) => return signin_expired(&link_rules(&s).await),
        Err(e) => return link_error_page(e),
    };
    let Some(basis) = SignInBasis::of(&f[2]) else { return link_error_page(LinkError::Invalid) };
    // One consent, one code: the request is taken out before anything else.
    let Some(p) = PENDING.lock().expect("pending").remove(&f[0]).filter(|p| p.expires > now) else {
        return signin_expired(&link_rules(&s).await);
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
///    address and the PKCE challenge; a refresh re-reads the client and the person's epoch, is good once,
///    and a reused one ends its family (rotate_family)]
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
            let Ok(family) = open_family(&s.paths.root, &me, &code.client_id, now) else {
                return oauth_error(StatusCode::INTERNAL_SERVER_ERROR, "server_error", "the session couldn't be started; try again");
            };
            let sess = Session { epoch: state.chapter.epoch(&me), party_id: me, client_id: code.client_id, basis: code.basis,
                family, seq: 0 };
            token_answer(&key, &sess, now)
        }
        "refresh_token" => {
            let sess = match read_session(&key, get("refresh_token"), SessionKind::Refresh, now) {
                Ok(sess) => sess,
                Err(_) => return oauth_error(StatusCode::BAD_REQUEST, "invalid_grant", "that refresh token isn't good"),
            };
            if get("client_id") != sess.client_id {
                return oauth_error(StatusCode::BAD_REQUEST, "invalid_grant", "that refresh token belongs to another app");
            }
            if state.chapter.live_client(&sess.client_id).is_none() {
                return oauth_error(StatusCode::BAD_REQUEST, "invalid_client", "that app's access was withdrawn");
            }
            let me = state.invites.canonical_id(&sess.party_id);
            if sess.epoch != state.chapter.epoch(&me) || !knows(&state, &me) {
                return oauth_error(StatusCode::BAD_REQUEST, "invalid_grant", "sign in again");
            }
            // Good once. A second use means two holders, so the family ends for both.
            match rotate_family(&s.paths.root, &sess.family, sess.seq, now) {
                Ok(Rotation::Rotated(seq)) => token_answer(&key, &Session { party_id: me, seq, ..sess }, now),
                Ok(Rotation::Reused) =>
                    oauth_error(StatusCode::BAD_REQUEST, "invalid_grant", "that refresh token was already used, so the session was ended; sign in again"),
                Ok(Rotation::Gone) => oauth_error(StatusCode::BAD_REQUEST, "invalid_grant", "sign in again"),
                Err(_) => oauth_error(StatusCode::INTERNAL_SERVER_ERROR, "server_error", "the session couldn't be refreshed; try again"),
            }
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
            let fresh = mint_home_for(&claim.key, &me, state.chapter.epoch(&me), &claim.rules, Utc::now());
            link_page_response(StatusCode::OK, "Signed out", &format!(
                "<h1>You're signed out everywhere</h1>\
                 <p>Every app you signed in to, every assistant's link (a page-maintainer link you handed out \
                 included), and every chapter page link and job link in your email has stopped working, \
                 including the one you just used.</p>\
                 <p>The \"change what you hear about\" link in an older email now does one thing only: \
                 it stops the chapter's email to you.</p>\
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
        mint_session(key, &Session { party_id: party_id.into(), client_id: client_id.into(), basis, epoch,
            family: String::new(), seq: 0 },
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

    /// The browser the sign-in started in: it carries the cookie the authorize page set.
    fn started_in(pending: &str) -> axum::http::HeaderMap {
        let mut h = axum::http::HeaderMap::new();
        h.insert(axum::http::header::COOKIE, format!("other=1; {}=1", started_here_cookie(pending)).parse().unwrap());
        h
    }

    const VERIFIER: &str = "a-verifier-that-is-long-enough-to-be-a-real-one-0123456789";
    const REDIRECT: &str = "https://site.example.org/auth/callback";

    #[tokio::test]
    async fn a_refresh_token_is_used_once_and_a_reused_one_ends_the_session_for_both_holders() {
        let (_dir, s) = fresh_rest_state(None).await;
        let (nat, yem) = (contact(&s, "Natalie Lead").await, contact(&s, "Yemaya Co").await);
        committee(&s, "Chapter leads", vec![nat.clone(), yem.clone()], vec![], true).await;
        let client_id = { let _serial = COMMITMENT_LOCK.lock().await;
            register_client(&s, ClientBody { name: "Chapter app".into(), redirect_uris: vec!["https://app.example/cb".into()], origins: vec![] })
                .await.unwrap()["client_id"].as_str().unwrap().to_string() };
        let key = link_key_or_create(&s.paths.root).unwrap();
        let now = Utc::now();
        let family = open_family(&s.paths.root, &yem.party_id, &client_id, now).unwrap();
        let sess = Session { party_id: yem.party_id.clone(), client_id: client_id.clone(), basis: SignInBasis::Email, epoch: 0,
            family: family.clone(), seq: 0 };
        let first = mint_session(&key, &sess, SessionKind::Refresh, now);
        let refresh = |t: &str| oauth_token(State(s.clone()),
            form(&[("grant_type", "refresh_token"), ("refresh_token", t), ("client_id", &client_id)]));
        let tokens = |r: axum::response::Response| async move {
            let v: serde_json::Value = serde_json::from_str(&body_text(r).await).unwrap();
            (v["access_token"].as_str().unwrap().to_string(), v["refresh_token"].as_str().unwrap().to_string())
        };

        // The holder refreshes twice: each token works once and hands on the next.
        let r = refresh(&first).await;
        assert_eq!(r.status(), StatusCode::OK);
        let (_, second) = tokens(r).await;
        assert_ne!(second, first);
        let r = refresh(&second).await;
        assert_eq!(r.status(), StatusCode::OK);
        let (access, third) = tokens(r).await;
        let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
        assert!(caller_of(&s, &state, &bearer(&access)).is_ok());

        // Someone presents the first token again (a thief, or the holder after a theft). The hub
        // can't tell which, so the session ends for both: the newest refresh and the access token too.
        let r = refresh(&first).await;
        assert_eq!(r.status(), StatusCode::BAD_REQUEST);
        assert!(body_text(r).await.contains("already used"));
        assert_eq!(refresh(&third).await.status(), StatusCode::BAD_REQUEST, "the family is ended");
        assert_eq!(caller_of(&s, &state, &bearer(&access)).err().map(|e| e.status), Some(StatusCode::UNAUTHORIZED));
        assert!(family_revoked(&s.paths.root, &family));

        // It is on disk, 0600, so a restart doesn't forget which tokens were used.
        let on_disk: Families = serde_json::from_slice(&std::fs::read(families_path(&s.paths.root)).unwrap()).unwrap();
        assert!(on_disk.families[&family].revoked);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(families_path(&s.paths.root)).unwrap().permissions().mode() & 0o777, 0o600);
        }
        // A token from a family the hub never opened is refused.
        let stray = mint_session(&key, &Session { family: "nope".into(), ..sess }, SessionKind::Refresh, now);
        assert_eq!(refresh(&stray).await.status(), StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn one_source_can_only_start_so_many_sign_ins_and_a_forged_first_hop_is_not_a_source() {
        let (_dir, s) = fresh_rest_state(None).await;
        let client_id = { let _serial = COMMITMENT_LOCK.lock().await;
            register_client(&s, ClientBody { name: "Chapter app".into(), redirect_uris: vec!["https://app.example/cb".into()], origins: vec![] })
                .await.unwrap()["client_id"].as_str().unwrap().to_string() };
        let ask = || query(&[("response_type", "code"), ("client_id", &client_id), ("redirect_uri", "https://app.example/cb"),
            ("code_challenge", "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"), ("code_challenge_method", "S256"), ("state", "x")]);
        for _ in 0..MAX_PENDING_PER_SOURCE {
            assert_eq!(authorize_as("203.0.113.7", State(s.clone()), ask()).await.status(), StatusCode::OK);
        }
        assert_eq!(authorize_as("203.0.113.7", State(s.clone()), ask()).await.status(), StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(authorize_as("203.0.113.8", State(s.clone()), ask()).await.status(), StatusCode::OK, "someone else still can");

        // Behind a local proxy, the source is the hop the proxy appended, never the one the client wrote.
        let local: SocketAddr = "127.0.0.1:5000".parse().unwrap();
        let far: SocketAddr = "198.51.100.9:5000".parse().unwrap();
        let mut h = axum::http::HeaderMap::new();
        h.insert("x-forwarded-for", "10.9.9.9, 203.0.113.50".parse().unwrap());
        h.insert("cf-connecting-ip", "192.0.2.77".parse().unwrap());
        assert_eq!(source_from(&h, &local, None), "203.0.113.50");
        assert_eq!(source_from(&h, &local, Some("cf-connecting-ip")), "192.0.2.77", "only when the host names it");
        assert_eq!(source_from(&h, &far, Some("cf-connecting-ip")), "198.51.100.9", "a direct peer's headers are its own");
        h.insert("x-forwarded-for", "not an address".parse().unwrap());
        assert_eq!(source_from(&h, &local, None), "127.0.0.1");
        assert_eq!(source_from(&axum::http::HeaderMap::new(), &local, None), "127.0.0.1");
    }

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
        let r = authorize_as("t", State(s.clone()), ask("not-a-client", REDIRECT)).await;
        assert_eq!(r.status(), StatusCode::BAD_REQUEST);
        let r = authorize_as("t", State(s.clone()), ask(&client_id, "https://evil.example/cb")).await;
        assert_eq!(r.status(), StatusCode::BAD_REQUEST);
        assert!(!body_text(r).await.contains("evil.example"));
        // No PKCE, no sign-in.
        let r = authorize_as("t", State(s.clone()), query(&[("response_type", "code"), ("client_id", &client_id), ("redirect_uri", REDIRECT)])).await;
        assert_eq!(r.status(), StatusCode::BAD_REQUEST);

        let page = body_text(authorize_as("t", State(s.clone()), ask(&client_id, REDIRECT)).await).await;
        assert!(page.contains("Chapter site wants to show you your chapter"));
        let pending = between(&page, "/oauth/authorize/", "/mail").to_string();

        // An address the chapter doesn't hold: the same page, and no mail.
        let unknown = body_text(oauth_mail(State(s.clone()), Path(pending.clone()), form(&[("address", "stranger@example.org")])).await).await;
        assert!(unknown.contains("Check your email"));
        // (Other tests share the in-memory queue, so look only at this chapter's people.)
        assert!(signin_notices(Some("https://hub.example"), Utc::now()).iter().all(|m| m.1 != nat.party_id && m.1 != yem.party_id));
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
        let consent = body_text(oauth_continue(State(s.clone()), Path(mailed.clone()), started_in(&pending), query(&[])).await).await;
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
        let page = body_text(authorize_as("t", State(s.clone()), ask(&client_id, REDIRECT)).await).await;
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
        let mailed_session = Session { party_id: nat.party_id.clone(), client_id: client_id.clone(), basis: SignInBasis::Email, epoch: 0,
            family: String::new(), seq: 0 };
        assert_eq!(mailed_session.evidence(), Evidence { via: AckVia::Session, rank: 2 });
        // A refresh token isn't an access token, and the reverse.
        assert_eq!(caller_of(&s, &state, &bearer(&refresh)).err().map(|e| e.status), Some(StatusCode::UNAUTHORIZED));
        assert!(read_session(&key, &access, SessionKind::Refresh, Utc::now()).is_err());
        // A chapter link still reads as a link.
        let link = mint_home(&key, &yem.party_id, Utc::now());
        assert_eq!(caller_of(&s, &state, &bearer(&link)).unwrap().evidence, Some(Evidence::from(AckVia::Link)));

        // Refreshing gives a new session and a new refresh token. It has to name its client.
        assert_eq!(oauth_token(State(s.clone()), form(&[("grant_type", "refresh_token"), ("refresh_token", &refresh)])).await.status(),
            StatusCode::BAD_REQUEST, "a refresh names its client");
        let again = oauth_token(State(s.clone()), form(&[("grant_type", "refresh_token"), ("refresh_token", &refresh), ("client_id", &client_id)])).await;
        assert_eq!(again.status(), StatusCode::OK);
        let again: serde_json::Value = serde_json::from_str(&body_text(again).await).unwrap();
        let (access, refresh) = (again["access_token"].as_str().unwrap().to_string(), again["refresh_token"].as_str().unwrap().to_string());
        assert!(caller_of(&s, &state, &bearer(&access)).is_ok());

        // Signing out everywhere ends the session, the refresh and the link they held; a link minted after works.
        { let _serial = COMMITMENT_LOCK.lock().await; void_credentials(&s, &yem.party_id, AckVia::Link, None).await.expect("void"); }
        let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
        assert_eq!(caller_of(&s, &state, &bearer(&access)).err().map(|e| e.status), Some(StatusCode::UNAUTHORIZED));
        assert_eq!(oauth_token(State(s.clone()), form(&[("grant_type", "refresh_token"), ("refresh_token", &refresh), ("client_id", &client_id)])).await.status(),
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
        assert_eq!(authorize_as("t", State(s.clone()), ask(&client_id, REDIRECT)).await.status(), StatusCode::BAD_REQUEST);
    }

    /// Tonight's connect fixes: the app's hint fills the address; the carrier is woken at once;
    /// a mail read on another device gets a code to type where the sign-in started.
    #[tokio::test]
    async fn a_hinted_address_is_prefilled_the_carrier_is_woken_and_a_code_finishes_on_the_first_device() {
        let (_dir, s) = fresh_rest_state(None).await;
        let rae = contact(&s, "Rae Member").await;
        committee(&s, "Outreach", vec![rae.clone()], vec![], false).await;
        let client_id = { let _serial = COMMITMENT_LOCK.lock().await;
            register_client(&s, ClientBody { name: "Chapter site".into(), redirect_uris: vec![REDIRECT.into()], origins: vec![] })
                .await.unwrap()["client_id"].as_str().unwrap().to_string() };
        let challenge = pkce_challenge(VERIFIER);
        let ask = |hint: &str| query(&[("response_type", "code"), ("client_id", &client_id), ("redirect_uri", REDIRECT),
            ("code_challenge", &challenge), ("code_challenge_method", "S256"), ("state", "s"), ("login_hint", hint)]);

        // The hint fills the field, lowercased; it is escaped, and anything not an address is dropped.
        let r = authorize_as("hint", State(s.clone()), ask(" Rae.Member@Example.org ")).await;
        let cookie = r.headers().get(axum::http::header::SET_COOKIE).expect("a started-here cookie").to_str().unwrap().to_string();
        assert!(cookie.contains("HttpOnly") && cookie.contains("SameSite=Lax") && cookie.contains("Path=/oauth"), "{cookie}");
        let page = body_text(r).await;
        assert!(page.contains("value=\"rae.member@example.org\""), "{page}");
        let pending = between(&page, "/oauth/authorize/", "/mail").to_string();
        assert!(cookie.starts_with(&format!("{}=1", started_here_cookie(&pending))));
        for bad in ["\"><script>x</script>@e.org", "not-an-address", "a@b", "a b@example.org"] {
            let page = body_text(authorize_as("hint", State(s.clone()), ask(bad)).await).await;
            assert!(page.contains("value=\"\"") && !page.contains("<script>x"), "{bad}: {page}");
        }

        // Asking touches the carrier's wake file, and only when a mail is really queued.
        let wake = s.paths.root.join(CARRIER_WAKE_FILE);
        let unknown = body_text(oauth_mail(State(s.clone()), Path(pending.clone()), form(&[("address", "nobody@example.org")])).await).await;
        assert!(!wake.exists(), "no mail, no wake");
        let known = body_text(oauth_mail(State(s.clone()), Path(pending.clone()), form(&[("address", "rae.member@example.org")])).await).await;
        assert!(wake.exists(), "a sign-in mail wakes the carrier");
        // The page is the same either way, says the real lifetime, and says why a mail may not come.
        assert_eq!(known, unknown);
        assert!(known.contains("arrives within a minute or two") && known.contains("15 minutes"));
        assert!(!known.contains("30 minutes") && known.contains("we limit how many links we send"), "the old half hour is gone");
        assert!(known.contains(&format!("/oauth/authorize/{pending}/code")));

        let mail = signin_notices(Some("https://hub.example"), Utc::now()).into_iter().find(|m| m.1 == rae.party_id).expect("mail");
        let code = between(&mail.3, "where you asked instead: ", "\n").to_string();
        assert_eq!(code.len(), 6);
        assert!(code.bytes().all(|b| b.is_ascii_digit()));
        let link = between(&mail.3, "https://hub.example/oauth/continue/", "\n").to_string();

        // Opened on a phone, the link says where to finish and shows the code; it changes nothing.
        let phone = body_text(oauth_continue(State(s.clone()), Path(link.clone()), axum::http::HeaderMap::new(), query(&[])).await).await;
        assert!(phone.contains("Finish on the device where you started") && phone.contains(&code), "{phone}");
        assert!(phone.contains("?here=1"));
        // "This is the device I started on" goes on to the consent page, as does the first browser.
        let here = body_text(oauth_continue(State(s.clone()), Path(link.clone()), axum::http::HeaderMap::new(), query(&[("here", "1")])).await).await;
        assert!(here.contains("Allow Chapter site"));
        let first = body_text(oauth_continue(State(s.clone()), Path(link.clone()), started_in(&pending), query(&[])).await).await;
        assert!(first.contains("Allow Chapter site"));

        // On the first device, the code goes to the consent page, once.
        let wrong = if code == "000000" { "111111" } else { "000000" };
        let r = oauth_code(State(s.clone()), Path(pending.clone()), form(&[("code", wrong)])).await;
        assert_eq!(r.status(), StatusCode::BAD_REQUEST);
        let consent = body_text(oauth_code(State(s.clone()), Path(pending.clone()), form(&[("code", &format!(" {code} "))])).await).await;
        assert!(consent.contains("Hi Rae") && consent.contains("Allow Chapter site"), "{consent}");
        assert_eq!(oauth_code(State(s.clone()), Path(pending.clone()), form(&[("code", &code)])).await.status(), StatusCode::BAD_REQUEST,
            "a code is used once");
        // Allowing from there hands the code back to the browser that holds the verifier.
        let done = body_text(oauth_allow(State(s.clone()), Path(between(&consent, "/oauth/consent/", "/allow").to_string())).await).await;
        assert!(done.contains(REDIRECT));

        // Guessing: a few wrong codes end every code for that sign-in, even the right one.
        let page = body_text(authorize_as("guess", State(s.clone()), ask("")).await).await;
        let pending = between(&page, "/oauth/authorize/", "/mail").to_string();
        oauth_mail(State(s.clone()), Path(pending.clone()), form(&[("address", "rae.member@example.org")])).await;
        let code = signin_notices(Some("https://hub.example"), Utc::now()).into_iter()
            .filter(|m| m.1 == rae.party_id).map(|m| between(&m.3, "where you asked instead: ", "\n").to_string())
            .find(|c| !c.is_empty()).expect("a fresh code");
        let wrong = if code == "000000" { "111111" } else { "000000" };
        for _ in 0..MAX_CODE_TRIES {
            oauth_code(State(s.clone()), Path(pending.clone()), form(&[("code", wrong)])).await;
        }
        assert_eq!(oauth_code(State(s.clone()), Path(pending), form(&[("code", &code)])).await.status(), StatusCode::TOO_MANY_REQUESTS);
    }

    /// PRD_JOINED_SITE_ROLE_SCOPED_VISIBILITY R10, through the real routers: a sign-in works for
    /// 15 minutes by default, counted from the start; a role's law can set its own (here, shorter
    /// for chapter leads), and the strictest role a person holds wins. The page before the hub
    /// knows who is asking never says whose rule applies. Changing a value is a recorded law
    /// amendment, and a value out of bounds, or one that could never apply, is refused unrecorded.
    #[tokio::test]
    async fn a_sign_in_lasts_fifteen_minutes_unless_the_roles_law_says_otherwise() {
        use axum::http::{header, Method, Request};
        use tower::ServiceExt;
        let (_dir, s) = fresh_rest_state(Some("version: \"1.0.0\"\n")).await;
        // Names of their own: the sign-in mail limit is per address, across every test in the process.
        let (nat, yem, mo) = (contact(&s, "Lena Lifetime").await, contact(&s, "Yuri Lifetime").await, contact(&s, "Moss Lifetime").await);
        committee(&s, "Chapter leads", vec![nat.clone(), yem.clone()], vec![], true).await;
        committee(&s, "Volunteers", vec![yem.clone()], vec![mo.clone()], false).await;
        let client_id = { let _serial = COMMITMENT_LOCK.lock().await;
            register_client(&s, ClientBody { name: "Chapter site".into(), redirect_uris: vec![REDIRECT.into()], origins: vec![] })
                .await.unwrap()["client_id"].as_str().unwrap().to_string() };
        let (app, admin) = (crate::rest::router(s.clone()), crate::rest::admin_api_router(s.clone()));
        let send = |router: &axum::Router, req: Request<axum::body::Body>, peer: &str| {
            let (router, mut req) = (router.clone(), req);
            req.extensions_mut().insert(axum::extract::ConnectInfo::<SocketAddr>(peer.parse().unwrap()));
            async move {
                let r = router.oneshot(req).await.unwrap();
                (r.status(), body_text(r).await)
            }
        };
        let challenge = pkce_challenge(VERIFIER);
        // Start a sign-in and ask for the mail, as a browser does: the authorize page, then its form.
        let sign_in = |address: &'static str| {
            let (app, client_id, challenge) = (app.clone(), client_id.clone(), challenge.clone());
            async move {
                let q = [("response_type", "code"), ("client_id", client_id.as_str()), ("redirect_uri", REDIRECT),
                    ("code_challenge", challenge.as_str()), ("code_challenge_method", "S256"), ("state", "s")]
                    .iter().map(|(k, v)| format!("{k}={}", urlencode(v))).collect::<Vec<_>>().join("&");
                let started = Utc::now();
                let (st, page) = send(&app, Request::get(format!("/oauth/authorize?{q}")).body(axum::body::Body::empty()).unwrap(),
                    "203.0.113.20:4000").await;
                assert_eq!(st, StatusCode::OK, "{page}");
                let pending = between(&page, "/oauth/authorize/", "/mail").to_string();
                let (st, page) = send(&app, Request::builder().method(Method::POST).uri(format!("/oauth/authorize/{pending}/mail"))
                    .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                    .body(axum::body::Body::from(format!("address={}", urlencode(address)))).unwrap(), "203.0.113.20:4000").await;
                assert_eq!(st, StatusCode::OK, "{page}");
                (started, page.replace(&pending, "PENDING"))
            }
        };
        // The newest mail for a person: its words, and how long after `started` its link stops.
        let mail_for = |p: &PartyRef, started: DateTime<Utc>| {
            let m = signin_notices(Some("https://hub.example"), Utc::now()).into_iter().filter(|m| m.1 == p.party_id).last()
                .expect("a sign-in mail");
            let token = between(&m.3, "https://hub.example/oauth/continue/", "\n").to_string();
            let expires: i64 = token.split('.').nth(2).unwrap().parse().unwrap();
            (m.3, expires - started.timestamp(), token)
        };
        let near = |secs: i64, mins: i64| (secs - mins * 60).abs() <= 5;
        let amend = |body: serde_json::Value| {
            let admin = admin.clone();
            async move {
                send(&admin, Request::builder().method(Method::POST).uri("/admin/api/link-lifetimes")
                    .header(header::CONTENT_TYPE, "application/json").body(axum::body::Body::from(body.to_string())).unwrap(),
                    "127.0.0.1:4000").await
            }
        };

        // The default: 15 minutes, for a member and a chapter lead alike, said in the mail and on the page.
        let (started, page) = sign_in("moss.lifetime@example.org").await;
        assert!(page.contains("It works for 15 minutes from when you started."), "{page}");
        let (mail, secs, _) = mail_for(&mo, started);
        assert!(mail.contains("Both work for 15 minutes from when you started signing in"), "{mail}");
        assert!(near(secs, 15), "the link stops 15 minutes after the start, not {secs}s");
        let (started, _) = sign_in("lena.lifetime@example.org").await;
        assert!(near(mail_for(&nat, started).1, 15));

        // A chapter lead's law: 5 minutes. A recorded amendment, through the operator plane.
        let before = s.ledger.lock().await.len();
        let (st, answer) = amend(serde_json::json!({ "kind": "sign_in", "role": "chapter_lead", "lifetime": "5m" })).await;
        assert_eq!(st, StatusCode::OK, "{answer}");
        assert_eq!(s.ledger.lock().await.len(), before + 1);
        match s.ledger.lock().await.entries().last().map(|e| e.event.clone()) {
            Some(HubEvent::LawAmended { diff_summary: Some(d), version, .. }) => {
                assert_eq!(d, "link_lifetimes.by_role.chapter_lead.sign_in: default (15m) -> 5m");
                assert_eq!(version, "1.0.1");
            }
            other => panic!("not a law amendment: {other:?}"),
        }

        // A lead's sign-in now lasts 5 minutes; a member's still 15. Natalie also leads no other
        // role with a longer setting, and the shorter one would win if she did.
        let (started, lead_page) = sign_in("lena.lifetime@example.org").await;
        let (mail, secs, token) = mail_for(&nat, started);
        assert!(mail.contains("Both work for 5 minutes from when you started signing in"), "{mail}");
        assert!(near(secs, 5), "{secs}s");
        let key = read_link_key(&s.paths.root).unwrap().unwrap();
        assert_eq!(read_token(SIGNIN_LABEL, &key, &token, 2, started + chrono::Duration::minutes(6)).err(), Some(LinkError::Expired));
        let (started, member_page) = sign_in("moss.lifetime@example.org").await;
        let (mail, secs, token) = mail_for(&mo, started);
        assert!(mail.contains("Both work for 15 minutes") && near(secs, 15), "{mail}");
        assert!(read_token(SIGNIN_LABEL, &key, &token, 2, started + chrono::Duration::minutes(6)).is_ok());
        // The page is the same for both, and says the rule without saying whose.
        assert_eq!(lead_page, member_page);
        assert!(lead_page.contains("for up to 15 minutes from when you started (less for some roles; the email says exactly)")
            && !lead_page.contains(" 5 minutes"), "{lead_page}");
        // Opened on another device, the link says the person's own lifetime.
        let (_, phone) = send(&app, Request::get(format!("/oauth/continue/{}", mail_for(&nat, Utc::now()).2))
            .body(axum::body::Body::empty()).unwrap(), "203.0.113.21:4000").await;
        assert!(phone.contains("It works for 5 minutes from when you started signing in."), "{phone}");

        // Inspectable: the site can read every kind and its value now.
        let (st, body) = send(&app, Request::get("/app/v1/link-lifetimes").body(axum::body::Body::empty()).unwrap(),
            "203.0.113.20:4000").await;
        assert_eq!(st, StatusCode::OK);
        let v: serde_json::Value = serde_json::from_str(&body).unwrap();
        let kind = |k: &str| v["kinds"].as_array().unwrap().iter().find(|r| r["kind"] == k).cloned().unwrap_or_else(|| panic!("no {k}: {v}"));
        assert_eq!((kind("sign_in")["lifetime"].as_str(), kind("sign_in")["by_role"]["chapter_lead"].as_str()), (Some("15m"), Some("5m")));
        assert_eq!((kind("sign_in")["min"].as_str(), kind("sign_in")["max"].as_str()), (Some("1m"), Some("1d")));
        assert_eq!(kind("attention")["lifetime"], "until_used");
        assert_eq!(v["kinds"].as_array().unwrap().len(), LinkKind::ALL.len());

        // Bounded: above a day, no clock, a role setting for a kind that reads no role, an unknown
        // kind or role. Each refused, and nothing recorded.
        let before = s.ledger.lock().await.len();
        for (body, why) in [
            (serde_json::json!({ "kind": "sign_in", "lifetime": "25h" }), "outside its bounds"),
            (serde_json::json!({ "kind": "sign_in", "role": "chapter_lead", "lifetime": "2d" }), "outside its bounds"),
            (serde_json::json!({ "kind": "sign_in", "lifetime": "until_used" }), "only for attention"),
            (serde_json::json!({ "kind": "invite", "role": "chapter_lead", "lifetime": "2d" }), "never apply"),
            (serde_json::json!({ "kind": "sign_inn", "lifetime": "5m" }), "unknown link kind"),
            (serde_json::json!({ "kind": "sign_in", "role": "president", "lifetime": "5m" }), "unknown role"),
            (serde_json::json!({ "kind": "sign_in", "lifetime": "15" }), "unit"),
        ] {
            let (st, answer) = amend(body.clone()).await;
            assert_eq!(st, StatusCode::BAD_REQUEST, "{body}: {answer}");
            assert!(answer.contains(why), "{body}: {answer}");
        }
        assert_eq!(s.ledger.lock().await.len(), before, "a refused change records nothing");

        // A sign-in that ran out says so, with the rule and the way on.
        let id = random_id();
        PENDING.lock().unwrap().insert(id.clone(), Pending { client_id: client_id.clone(), redirect_uri: REDIRECT.into(),
            challenge: challenge.clone(), state: "s".into(), source: "old".into(), started: Utc::now() - chrono::Duration::minutes(20),
            expires: Utc::now() - chrono::Duration::minutes(5), tries: 0 });
        let (st, page) = send(&app, Request::builder().method(Method::POST).uri(format!("/oauth/authorize/{id}/mail"))
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(axum::body::Body::from("address=moss.lifetime%40example.org")).unwrap(), "203.0.113.20:4000").await;
        assert_eq!(st, StatusCode::GONE);
        assert!(page.contains("That sign-in took too long") && page.contains("Sign-in links and codes work for up to 15 minutes")
            && page.contains("start signing in again"), "{page}");

        // Taking the setting out is an amendment too, back to the default.
        let (st, answer) = amend(serde_json::json!({ "kind": "sign_in", "role": "chapter_lead", "lifetime": null })).await;
        assert_eq!(st, StatusCode::OK, "{answer}");
        assert!(answer.contains("5m -> default (15m)"), "{answer}");
        use hub_lib::law::HubLawExt;
        assert_eq!(s.law.read().await.as_ref().unwrap().link_lifetimes(), LinkLifetimesPolicy::default());
    }
}
