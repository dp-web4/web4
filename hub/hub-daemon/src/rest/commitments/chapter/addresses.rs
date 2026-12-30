//! A chapter person's several email addresses (R9 and slice S9 of
//! `hub/docs/PRD_JOINED_SITE_ROLE_SCOPED_VISIBILITY.md`, hub side).
//!
//! A person has one **primary** address, where the chapter's mail goes, and any number of
//! **extra** addresses. Every place the hub knows a person by an address knows them by any of
//! theirs: the sign-in mail ("the address the chapter has for you"), mail intake's sender, and
//! the duplicate check when a lead adds someone or someone joins. An address belongs to one
//! person at most.
//!
//! **How an address is added.** A chapter lead adds or removes one from the roster on their
//! chapter page. A signed-in person adds one themselves through `/app/v1/me/addresses`: the hub
//! mails a link to the new address, and the address counts only once that link is opened and
//! its button pressed. Nothing is stored before then: the request waits in memory, as a join
//! does. A person removes one of their own extra addresses with one call.
//!
//! **Visibility.** The addresses are the person's (R3, R6): they see their own through
//! `/app/v1/me/addresses`, and chapter leads see them in the roster admin. No member-facing page
//! or read shows them. The addresses stay in the contact book, off the record (C3): the record
//! holds `ChapterAddressChanged`, with a digest keyed with the hub's own key.

use super::*;
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

const VERIFY_LABEL: &[u8] = b"web4-hub address verify v1\n";
const ADDRESS_DIGEST_LABEL: &[u8] = b"web4-hub address digest v1\n";
/// Waiting checks per person at once: a signed-in person can't use the hub to mail strangers.
const MAX_WAITING_PER_PERSON: usize = 3;
/// Extra addresses per person.
const MAX_EXTRA_PER_PERSON: usize = 10;

struct PendingAddress {
    party_id: String,
    address: String,
    expires: DateTime<Utc>,
    /// How long its link works, as the law said when it was asked for (R10).
    lifetime: Lifetime,
}

static PENDING: LazyLock<Mutex<HashMap<String, PendingAddress>>> = LazyLock::new(Default::default);

/// The chapter person an address belongs to, by any of their addresses, as a chapter person
/// (canonical). `None`: nobody in the chapter has it.
pub(crate) fn person_by_address(state: &HubState, book: &ContactBook, address: &str) -> Option<PartyRef> {
    let people = chapter_people(state);
    if let Some(holder) = book.holder_of(address).map(|h| canonical(state, &h)) {
        if let Some(p) = people.iter().find(|p| p.party_id == holder.party_id) {
            return Some(p.clone());
        }
    }
    // A book written before addresses were one person's each may hold an address twice: the
    // chapter person among them, as the hub always matched.
    people.into_iter().find(|p| book.address_of(p).is_some_and(|a| a.trim().eq_ignore_ascii_case(address.trim())))
}

/// The ids a person may be held under in the book: their own, and the contact they were before
/// they joined.
fn ids_of(state: &HubState, party_id: &str) -> Vec<String> {
    let mut ids = vec![party_id.to_string()];
    if let Some(c) = state.invites.contact_of(party_id) {
        ids.push(c.to_string());
    }
    ids
}

/// A person's addresses: the primary, and the extras, in the order they were added.
pub(crate) fn addresses_of(state: &HubState, book: &ContactBook, person: &PartyRef) -> (Option<String>, Vec<String>) {
    let ids = ids_of(state, &person.party_id);
    let refs: Vec<&str> = ids.iter().map(String::as_str).collect();
    let primary = book.address_of(person).map(str::to_string).or_else(|| {
        // A member whose address is still the contact's they were before joining.
        state.invites.contact_of(&person.party_id)
            .and_then(|c| book.contacts.get(c)).map(|c| c.address.clone())
    });
    (primary, book.extras_of(&refs).map(|e| e.address.clone()).collect())
}

fn address_digest(s: &RestState, address: &str) -> Result<String, ApiError> {
    use hmac::Mac;
    let key = link_key_or_create(&s.paths.root).map_err(ApiError::internal)?;
    Ok(hex::encode(token_mac(ADDRESS_DIGEST_LABEL, &key, &address.trim().to_lowercase()).finalize().into_bytes()))
}

/// Give a person one more address. The caller holds [`COMMITMENT_LOCK`].
///
/// surface: chapter_address_add   act: one more address identifies a chapter person
/// S: med/reversible [construct: whoever holds the address can sign in as the person; removing it ends that]
/// R: n/a   W: pass [construct: a chapter lead (by_lead), or the person after opening the link mailed to the address]
/// O: pass [construct: refused if any person already has the address, checked under the lock before the book is written]
/// A: pass [construct: ChapterAddressChanged with a keyed digest; the address stays in the book (C3)]
/// V: present [construct: remove_address]
/// verdict: PASS
pub(crate) async fn add_address(
    s: &RestState, person: &PartyRef, address: &str, by: &str, via: AckVia, digest: Option<String>,
) -> Result<u64, ApiError> {
    let address = check_address(address)?;
    let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
    let mut book = load_book(s)?;
    if let Some(holder) = book.holder_of(&address) {
        let holder = canonical(&state, &holder);
        return Err(if holder.party_id == person.party_id {
            ApiError::conflict("that address is already theirs")
        } else {
            ApiError::conflict("that address belongs to someone else in the chapter: an address can be one person's only")
        });
    }
    let ids = ids_of(&state, &person.party_id);
    let refs: Vec<&str> = ids.iter().map(String::as_str).collect();
    if book.extras_of(&refs).count() >= MAX_EXTRA_PER_PERSON {
        return Err(ApiError::conflict(format!("a person can have at most {MAX_EXTRA_PER_PERSON} extra addresses")));
    }
    book.extra.push(ExtraAddress { party: person.clone(), address: address.clone(), added_at: Utc::now() });
    book.save(&book_path(s)).map_err(ApiError::internal)?;
    chapter_witness(s, HubEvent::ChapterAddressChanged {
        party_id: person.party_id.clone(), added: true, address_digest: address_digest(s, &address)?,
        by: by.to_string(), via, link_digest: digest,
    }).await
}

/// Take one of a person's extra addresses away: it no longer identifies them. The primary can't
/// be removed here (mail goes there). The caller holds [`COMMITMENT_LOCK`].
///
/// surface: chapter_address_remove   act: an address stops identifying a chapter person
/// S: low/reversible [construct: it can be added again]
/// R: n/a   W: pass [construct: a chapter lead, or the person themselves; only that person's extra address]
/// O: pass [construct: under the lock, the book is written before the record]
/// A: pass [construct: ChapterAddressChanged with a keyed digest]
/// V: present [construct: add_address]
/// verdict: PASS
pub(crate) async fn remove_address(
    s: &RestState, person: &PartyRef, address: &str, by: &str, via: AckVia, digest: Option<String>,
) -> Result<u64, ApiError> {
    let address = address.trim().to_string();
    let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
    let mut book = load_book(s)?;
    let (primary, extras) = addresses_of(&state, &book, person);
    if primary.as_deref().is_some_and(|p| p.trim().eq_ignore_ascii_case(&address)) {
        return Err(ApiError::conflict("that's the address the chapter's mail goes to, so it stays"));
    }
    if !extras.iter().any(|e| e.trim().eq_ignore_ascii_case(&address)) {
        return Err(ApiError::not_found("that isn't one of their addresses"));
    }
    book.remove_extra(&address);
    book.save(&book_path(s)).map_err(ApiError::internal)?;
    chapter_witness(s, HubEvent::ChapterAddressChanged {
        party_id: person.party_id.clone(), added: false, address_digest: address_digest(s, &address)?,
        by: by.to_string(), via, link_digest: digest,
    }).await
}

/// A person, as a chapter lead acting on the roster names them.
fn roster_person(state: &HubState, me: &str, party_id: &str) -> Result<PartyRef, ApiError> {
    if !is_chapter_lead(state, me) {
        return Err(ApiError { status: StatusCode::FORBIDDEN, message: "only a chapter lead can change someone's addresses".into() });
    }
    chapter_people(state).into_iter().find(|p| p.party_id == party_id)
        .ok_or_else(|| ApiError::bad_request("pick the person from the list"))
}

/// `POST /h/:token/people/address` — a chapter lead adds (`what=add`) or removes
/// (`what=remove`) one of someone's extra addresses.
pub(crate) async fn home_people_address(
    State(s): State<RestState>, Path(token): Path<String>,
    axum::extract::Form(form): axum::extract::Form<HashMap<String, String>>,
) -> axum::response::Response {
    let claim = match verified_home(&s, &token).await {
        Ok(c) => c,
        Err(page) => return page,
    };
    let _serial = COMMITMENT_LOCK.lock().await;
    let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
    let me = state.invites.canonical_id(&claim.party_id);
    let address = form_field(&form, "address");
    let r = match roster_person(&state, &me, &form_field(&form, "party_id")) {
        Err(e) => Err(e),
        Ok(person) => match form_field(&form, "what").as_str() {
            "add" => add_address(&s, &person, &address, &me, AckVia::Link, Some(claim.digest.clone())).await
                .map(|_| "Added. They can sign in with it now; mail still goes to their main address."),
            "remove" => remove_address(&s, &person, &address, &me, AckVia::Link, Some(claim.digest.clone())).await
                .map(|_| "Removed. That address no longer signs them in."),
            _ => Err(ApiError::bad_request("add or remove an address")),
        },
    };
    match r {
        Ok(msg) => form_page(StatusCode::OK, "Saved", &claim.token, msg),
        Err(e) => api_error_page(&claim.token, e),
    }
}

/// The address controls a chapter lead sees on the roster: each person's addresses, a remove
/// button per extra one, and a form to add one. Chapter leads only (R3): the caller checks.
pub(crate) fn roster_addresses_html(state: &HubState, book: &ContactBook, tok: &str, people: &[PartyRef]) -> String {
    let mut html = String::from("<details><summary>Email addresses</summary><p class=\"muted\">Someone can sign in, and write to \
        the chapter, from any of their addresses. Mail goes to the first one. Only chapter leads see this list.</p>");
    for p in people {
        let (primary, extras) = addresses_of(state, book, p);
        html.push_str(&format!("<h3>{}</h3><p>{} <span class=\"muted\">(mail goes here)</span></p>",
            esc(&name_of(state, book, p)), esc(primary.as_deref().unwrap_or("no address"))));
        for e in &extras {
            html.push_str(&format!("<form method=\"post\" action=\"/h/{tok}/people/address\" class=\"row\">\
                <input type=\"hidden\" name=\"what\" value=\"remove\"><input type=\"hidden\" name=\"party_id\" value=\"{}\">\
                <input type=\"hidden\" name=\"address\" value=\"{}\"><span>{}</span><button class=\"secondary\">Remove</button></form>",
                esc(&p.party_id), esc(e), esc(e)));
        }
    }
    html.push_str(&format!("<form method=\"post\" action=\"/h/{tok}/people/address\" class=\"stack\">\
        <input type=\"hidden\" name=\"what\" value=\"add\">\
        <label>Person<select name=\"party_id\">{}</select></label>\
        <label>Another address<input type=\"email\" name=\"address\" required></label><button>Add address</button></form></details>",
        options(state, book, people, None)));
    html
}

// ---------------------------------------------------------------------------------------------
// Self-service: a signed-in person adds an address by a link mailed to it
// ---------------------------------------------------------------------------------------------

/// A signed-in chapter person asks to add an address: a link goes to it. The answer is the same
/// whether or not someone else in the chapter has it already, and then no mail is sent.
pub(crate) async fn ask_to_add(s: &RestState, me: &str, address: &str) -> Result<serde_json::Value, ApiError> {
    let address = check_address(address)?;
    let rules = link_rules(s).await;
    let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
    if !knows(&state, me) {
        return Err(ApiError { status: StatusCode::FORBIDDEN, message: "only someone on a committee can add an address".into() });
    }
    let book = load_book(s)?;
    let holder = book.holder_of(&address).map(|h| canonical(&state, &h));
    if holder.as_ref().is_some_and(|h| h.party_id == me) {
        return Err(ApiError::conflict("that address is already yours"));
    }
    let now = Utc::now();
    let mut pending = PENDING.lock().expect("pending addresses");
    pending.retain(|_, p| p.expires > now);
    let mine = pending.values().filter(|p| p.party_id == me).count();
    let already = pending.values().any(|p| p.party_id == me && p.address.eq_ignore_ascii_case(&address));
    if holder.is_none() && !already {
        if mine >= MAX_WAITING_PER_PERSON {
            return Err(ApiError { status: StatusCode::TOO_MANY_REQUESTS,
                message: format!("you have {MAX_WAITING_PER_PERSON} links waiting already: open one, or wait a day") });
        }
        pending.insert(Uuid::new_v4().simple().to_string(), PendingAddress {
            party_id: me.to_string(), address, expires: clock_of(&rules, LinkKind::AddressConfirm, now),
            lifetime: rules.of(LinkKind::AddressConfirm) });
    }
    Ok(serde_json::json!({ "result": "mailed" }))
}

/// The verification mails the carrier should send now: each to the address being added, never
/// to the person's primary. These rows carry the address themselves, as a join's do.
pub(crate) fn address_notices(hub_name: &str, base: Option<&str>, key: Option<&[u8; 32]>, now: DateTime<Utc>) -> Vec<serde_json::Value> {
    let (Some(base), Some(key)) = (base, key) else { return Vec::new() };
    PENDING.lock().expect("pending addresses").iter().filter(|(_, p)| p.expires > now).map(|(id, p)| {
        let token = mint_token(VERIFY_LABEL, key, &[id], p.expires);
        serde_json::json!({
            "notice_id": format!("address:{id}"), "party_id": p.party_id, "address": p.address,
            "subject": format!("Confirm this address for {hub_name}"),
            "body": format!("Hello,\n\nSomeone in {hub_name}, probably you, asked to add this address to their account.\n\n\
                To confirm, open this link and press the button:\n\n  {base}/addresses/confirm/{token}\n\n\
                If it wasn't you, do nothing. This link works for {}; then the request is dropped.", p.lifetime.spoken()),
        })
    }).collect()
}

async fn read_verify(s: &RestState, token: &str, now: DateTime<Utc>) -> Result<(String, String), axum::response::Response> {
    let Ok(Some(key)) = read_link_key(&s.paths.root) else { return Err(link_error_page(LinkError::Invalid)) };
    match read_token(VERIFY_LABEL, &key, token, 1, now) {
        Ok((f, digest)) => Ok((f[0].clone(), digest)),
        Err(LinkError::Expired) => Err(link_expired_page(LinkKind::AddressConfirm, &link_rules(s).await)),
        Err(e) => Err(link_error_page(e)),
    }
}

const USED_PAGE: &str = "<h1>That link is used or too old</h1><p>Ask for a new one from your account settings.</p>";

/// `GET /addresses/confirm/:token`: the link in the verification mail. Opening it shows a button
/// and changes nothing, so a mail scanner that fetches it adds nothing.
pub(crate) async fn address_confirm_page(State(s): State<RestState>, Path(token): Path<String>) -> axum::response::Response {
    let now = Utc::now();
    let (id, _) = match read_verify(&s, &token, now).await {
        Ok(v) => v,
        Err(page) => return page,
    };
    if !PENDING.lock().expect("pending addresses").get(&id).is_some_and(|p| p.expires > now) {
        return link_page_response(StatusCode::GONE, "Ask again", USED_PAGE);
    }
    link_page_response(StatusCode::OK, "Confirm", &format!(
        "<h1>Add this address to your account with {chapter}?</h1>\
         <form method=\"post\" action=\"/addresses/confirm/{token}\"><button>Yes, add it</button></form>\
         <p class=\"muted\">Not you? Close this page. Nothing is added.</p>", chapter = esc(&s.hub_name), token = esc(&token)))
}

/// `POST /addresses/confirm/:token`: the address now identifies the person who asked.
pub(crate) async fn address_confirm(State(s): State<RestState>, Path(token): Path<String>) -> axum::response::Response {
    let now = Utc::now();
    let (id, digest) = match read_verify(&s, &token, now).await {
        Ok(v) => v,
        Err(page) => return page,
    };
    let _serial = COMMITMENT_LOCK.lock().await;
    let Some(p) = PENDING.lock().expect("pending addresses").remove(&id).filter(|p| p.expires > now) else {
        return link_page_response(StatusCode::GONE, "Ask again", USED_PAGE);
    };
    let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
    let me = state.invites.canonical_id(&p.party_id);
    let Some(person) = chapter_people(&state).into_iter().find(|q| q.party_id == me) else {
        return link_page_response(StatusCode::FORBIDDEN, "Not on a committee", "<h1>You're not on a committee right now</h1>");
    };
    match add_address(&s, &person, &p.address, &me, AckVia::Link, Some(digest)).await {
        Ok(_) => link_page_response(StatusCode::OK, "Added", &format!(
            "<h1>Added</h1><p>You can sign in to {} with this address now. The chapter's mail still goes to your main address.</p>",
            esc(&s.hub_name))),
        Err(e) if e.status.is_client_error() => link_page_response(StatusCode::CONFLICT, "Not added",
            "<h1>That address can't be added</h1><p>It may already be on an account in the chapter.</p>"),
        Err(e) => {
            tracing::warn!("address not added: {}", e.message);
            link_page_response(StatusCode::SERVICE_UNAVAILABLE, "Not saved", "<h1>That didn't save just now. Ask for a new link later.</h1>")
        }
    }
}

/// What `/app/v1/me/addresses` answers: the caller's own addresses. Never anyone else's.
pub(crate) fn my_addresses(state: &HubState, book: &ContactBook, me: &str) -> serde_json::Value {
    let person = chapter_people(state).into_iter().find(|p| p.party_id == me)
        .unwrap_or_else(|| PartyRef { party_id: me.to_string(), kind: PartyKind::Contact });
    let (primary, extra) = addresses_of(state, book, &person);
    serde_json::json!({ "primary": primary, "extra": extra })
}

/// The caller themselves, as a chapter person.
pub(crate) fn me_as_person(state: &HubState, me: &str) -> Result<PartyRef, ApiError> {
    chapter_people(state).into_iter().find(|p| p.party_id == me)
        .ok_or_else(|| ApiError { status: StatusCode::FORBIDDEN, message: "only someone on a committee has addresses here".into() })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rest::channel_e2e_tests::fresh_rest_state;
    use axum::http::{header, Method, Request};
    use tower::ServiceExt;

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

    struct Chapter {
        _dir: tempfile::TempDir,
        s: RestState,
        app: axum::Router,
        admin: axum::Router,
        mo: PartyRef,
        sam: PartyRef,
        client_id: String,
        nat_home: String,
        sessions: HashMap<&'static str, String>,
        key: [u8; 32],
    }

    const REDIRECT: &str = "https://site.example.org/cb";

    fn enc(pairs: &[(&str, &str)]) -> String {
        let e = |v: &str| v.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-._~".contains(&b) { (b as char).to_string() }
            else { format!("%{b:02X}") }).collect::<String>();
        pairs.iter().map(|(k, v)| format!("{}={}", e(k), e(v))).collect::<Vec<_>>().join("&")
    }

    fn with_peer(mut req: Request<axum::body::Body>, peer: &str) -> Request<axum::body::Body> {
        req.extensions_mut().insert(axum::extract::ConnectInfo::<std::net::SocketAddr>(peer.parse().unwrap()));
        req
    }

    async fn text(r: axum::response::Response) -> (StatusCode, String) {
        let st = r.status();
        (st, String::from_utf8(axum::body::to_bytes(r.into_body(), 1 << 20).await.unwrap().to_vec()).unwrap())
    }

    impl Chapter {
        async fn form(&self, path: &str, pairs: &[(&str, &str)]) -> (StatusCode, String) {
            let body = enc(pairs);
            let req = Request::builder().method(Method::POST).uri(path)
                .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded").body(axum::body::Body::from(body)).unwrap();
            text(self.app.clone().oneshot(with_peer(req, "203.0.113.9:4000")).await.unwrap()).await
        }

        async fn get(&self, path: &str, who: Option<&str>) -> (StatusCode, String) {
            let mut req = Request::builder().uri(path);
            if let Some(w) = who {
                req = req.header(header::AUTHORIZATION, format!("Bearer {}", self.sessions[w]));
            }
            text(self.app.clone().oneshot(with_peer(req.body(axum::body::Body::empty()).unwrap(), "203.0.113.9:4000")).await.unwrap()).await
        }

        async fn post(&self, path: &str, who: &str, body: serde_json::Value) -> (StatusCode, serde_json::Value) {
            let req = Request::builder().method(Method::POST).uri(path)
                .header(header::AUTHORIZATION, format!("Bearer {}", self.sessions[who]))
                .header(header::CONTENT_TYPE, "application/json").body(axum::body::Body::from(body.to_string())).unwrap();
            let (st, t) = text(self.app.clone().oneshot(with_peer(req, "203.0.113.9:4000")).await.unwrap()).await;
            (st, serde_json::from_str(&t).unwrap_or(serde_json::Value::Null))
        }

        /// Ask for a sign-in mail for `address`, through the sign-in pages, and count the mails
        /// now waiting for `who`.
        async fn sign_in_mails(&self, address: &str, who: &PartyRef) -> usize {
            let q = enc(&[("response_type", "code"), ("client_id", self.client_id.as_str()),
                ("redirect_uri", REDIRECT), ("code_challenge", "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"),
                ("code_challenge_method", "S256"), ("state", "x")]);
            let (st, page) = self.get(&format!("/oauth/authorize?{q}"), None).await;
            assert_eq!(st, StatusCode::OK, "{page}");
            let pending = page.split("/oauth/authorize/").nth(1).unwrap().split("/mail").next().unwrap().to_string();
            let (st, _) = self.form(&format!("/oauth/authorize/{pending}/mail"), &[("address", address)]).await;
            assert_eq!(st, StatusCode::OK);
            signin_notices(Some("https://hub.example"), Utc::now()).iter().filter(|m| m.1 == who.party_id).count()
        }

        async fn intake_from(&self, id: &str, from: &str) -> serde_json::Value {
            let body = serde_json::json!({ "message_id": id, "from_name": "Someone", "from_address": from, "subject": "Hello" });
            let req = Request::builder().method(Method::POST).uri("/admin/api/chapter/intake")
                .header(header::CONTENT_TYPE, "application/json").body(axum::body::Body::from(body.to_string())).unwrap();
            let (st, t) = text(self.admin.clone().oneshot(with_peer(req, "127.0.0.1:4000")).await.unwrap()).await;
            assert_eq!(st, StatusCode::OK, "{t}");
            serde_json::from_str(&t).unwrap()
        }
    }

    async fn chapter() -> Chapter {
        let (dir, s) = fresh_rest_state(None).await;
        let (nat, yem, mo, sam) = (contact(&s, "Natalie Lead").await, contact(&s, "Yemaya Co").await,
            contact(&s, "Mo Member").await, contact(&s, "Sam Other").await);
        committee(&s, "Chapter leads", vec![nat.clone(), yem.clone()], vec![], true).await;
        committee(&s, "Volunteers", vec![yem.clone()], vec![mo.clone(), sam.clone()], false).await;
        let (client_id, key) = {
            let _serial = COMMITMENT_LOCK.lock().await;
            let c = register_client(&s, ClientBody { name: "Chapter site".into(), redirect_uris: vec![REDIRECT.into()],
                origins: vec!["https://site.example.org".into()] }).await.expect("client")["client_id"].as_str().unwrap().to_string();
            (c, link_key_or_create(&s.paths.root).expect("key"))
        };
        let mut sessions = HashMap::new();
        for (who, p) in [("mo", &mo), ("nat", &nat), ("sam", &sam)] {
            sessions.insert(who, signin::testing::session_for(&key, &p.party_id, &client_id, SignInBasis::Email, 0));
        }
        let nat_home = mint_home(&key, &nat.party_id, Utc::now());
        Chapter { _dir: dir, app: crate::rest::router(s.clone()), admin: crate::rest::admin_api_router(s.clone()), s,
            mo, sam, client_id, nat_home, sessions, key }
    }

    fn last_event(s: &RestState) -> HubEvent {
        s.ledger.try_lock().unwrap().entries().last().unwrap().event.clone()
    }

    /// S9's done-when, hub side: a lead gives someone a second address; it signs them in and
    /// identifies their mail; nobody else can have it; removed, it stops working.
    #[tokio::test]
    async fn a_lead_adds_a_second_address_and_it_signs_in_and_identifies_mail_until_removed() {
        let k = chapter().await;
        let path = format!("/h/{}/people/address", k.nat_home);
        // Before: the second address is nobody's. No mail, and intake doesn't know the sender.
        assert_eq!(k.sign_in_mails("mo.work@example.org", &k.mo).await, 0);
        assert!(k.intake_from("<a1@example.org>", "mo.work@example.org").await["from_party"].is_null());

        let (st, page) = k.form(&path, &[("what", "add"), ("party_id", &k.mo.party_id), ("address", "Mo.Work@example.org")]).await;
        assert_eq!(st, StatusCode::OK, "{page}");
        assert!(matches!(last_event(&k.s), HubEvent::ChapterAddressChanged { added: true, ref party_id, ref address_digest, .. }
            if *party_id == k.mo.party_id && !address_digest.contains('@')));

        // Connect with the second address: the sign-in mail is Mo's (and goes to Mo's primary).
        assert_eq!(k.sign_in_mails(" MO.WORK@example.org ", &k.mo).await, 1);
        // Mail from it is Mo's.
        assert_eq!(k.intake_from("<a2@example.org>", "mo.work@example.org").await["from_party"].as_str(), Some(k.mo.party_id.as_str()));

        // One person per address: not Sam's too, and Sam's own can't become Mo's.
        let (st, _) = k.form(&path, &[("what", "add"), ("party_id", &k.sam.party_id), ("address", "mo.work@example.org")]).await;
        assert_eq!(st, StatusCode::CONFLICT);
        let (st, _) = k.form(&path, &[("what", "add"), ("party_id", &k.mo.party_id), ("address", "sam.other@example.org")]).await;
        assert_eq!(st, StatusCode::CONFLICT);
        // Adding a person by their second address finds them, not a new contact.
        assert_eq!(load_book(&k.s).unwrap().holder_of("mo.work@example.org").unwrap().party_id, k.mo.party_id);
        // A member who isn't a chapter lead can't.
        let sam_home = mint_home(&k.key, &k.sam.party_id, Utc::now());
        let (st, _) = k.form(&format!("/h/{sam_home}/people/address"),
            &[("what", "add"), ("party_id", &k.sam.party_id), ("address", "sam.two@example.org")]).await;
        assert_eq!(st, StatusCode::FORBIDDEN);
        // The primary can't be removed here.
        let (st, _) = k.form(&path, &[("what", "remove"), ("party_id", &k.mo.party_id), ("address", "mo.member@example.org")]).await;
        assert_eq!(st, StatusCode::CONFLICT);

        // The roster admin shows it to the chapter lead; the member-facing roster never does.
        let (_, lead_page) = k.get(&format!("/h/{}", k.nat_home), None).await;
        assert!(lead_page.to_lowercase().contains("mo.work@example.org"), "the lead roster admin lists it");
        let (_, people) = k.get("/app/v1/people", Some("sam")).await;
        assert!(!people.contains("@"), "no address on the member-facing roster: {people}");
        let (_, sam_page) = k.get(&format!("/h/{sam_home}"), None).await;
        assert!(!sam_page.contains("mo.work@example.org"), "nor on a member's page");

        // Removed: it no longer signs Mo in or names Mo's mail.
        let (st, _) = k.form(&path, &[("what", "remove"), ("party_id", &k.mo.party_id), ("address", "mo.work@example.org")]).await;
        assert_eq!(st, StatusCode::OK);
        assert!(matches!(last_event(&k.s), HubEvent::ChapterAddressChanged { added: false, .. }));
        assert_eq!(k.sign_in_mails("mo.work@example.org", &k.mo).await, 1, "no new mail");
        assert!(k.intake_from("<a3@example.org>", "mo.work@example.org").await["from_party"].is_null());
    }

    /// Self-service: the address counts only once the link mailed to it is used.
    #[tokio::test]
    async fn a_person_adds_their_own_address_by_a_link_mailed_to_it() {
        let k = chapter().await;
        let notices = || address_notices("Chapter", Some("https://hub.example"), Some(&k.key), Utc::now());
        let (st, v) = k.post("/app/v1/me/addresses", "mo", serde_json::json!({ "address": "mo.home@example.org" })).await;
        assert_eq!((st, v["result"].as_str()), (StatusCode::OK, Some("mailed")), "{v}");
        // Someone else's address: the same answer, and no mail.
        let (st, v) = k.post("/app/v1/me/addresses", "mo", serde_json::json!({ "address": "sam.other@example.org" })).await;
        assert_eq!((st, v["result"].as_str()), (StatusCode::OK, Some("mailed")), "{v}");
        let mine: Vec<serde_json::Value> = notices().into_iter().filter(|n| n["party_id"] == k.mo.party_id.as_str()).collect();
        assert_eq!(mine.len(), 1, "{mine:?}");
        assert_eq!(mine[0]["address"], "mo.home@example.org", "the link goes to the new address");

        // Not yet: it doesn't count before the link is used.
        let (_, me) = k.get("/app/v1/me/addresses", Some("mo")).await;
        let me: serde_json::Value = serde_json::from_str(&me).unwrap();
        assert_eq!((me["primary"].as_str(), me["extra"].as_array().unwrap().len()), (Some("mo.member@example.org"), 0));
        assert_eq!(k.sign_in_mails("mo.home@example.org", &k.mo).await, 0);

        let token = mine[0]["body"].as_str().unwrap().split("/addresses/confirm/").nth(1).unwrap().split_whitespace().next().unwrap().to_string();
        let (st, page) = k.get(&format!("/addresses/confirm/{token}"), None).await;
        assert_eq!(st, StatusCode::OK, "opening it changes nothing: {page}");
        assert_eq!(load_book(&k.s).unwrap().extra.len(), 0);
        let (st, page) = k.form(&format!("/addresses/confirm/{token}"), &[]).await;
        assert_eq!(st, StatusCode::OK, "{page}");
        let (_, me) = k.get("/app/v1/me/addresses", Some("mo")).await;
        assert!(me.contains("mo.home@example.org"));
        let (_, sam_sees) = k.get("/app/v1/me/addresses", Some("sam")).await;
        assert!(!sam_sees.contains("mo.home"), "only one's own");
        assert_eq!(k.sign_in_mails("mo.home@example.org", &k.mo).await, 1);
        // Used once.
        assert_eq!(k.form(&format!("/addresses/confirm/{token}"), &[]).await.0, StatusCode::GONE);

        // And taken off again by the person.
        let (st, v) = k.post("/app/v1/me/addresses/remove", "mo", serde_json::json!({ "address": "mo.home@example.org" })).await;
        assert_eq!((st, v["result"].as_str()), (StatusCode::OK, Some("recorded")), "{v}");
        assert!(load_book(&k.s).unwrap().extra.is_empty());
    }
}
