//! What a registered client says happened on its side (`hub_lib::client_reports`).
//!
//! `POST /app/v1/reports` is the one write of the contract no person makes: a client's server
//! sends it, signed with the key the operator registered for that client. Nothing else on the
//! contract takes that signature, and this takes no person's session, so neither can stand in
//! for the other.
//!
//! **What is recorded is a claim.** The hub saw a signature, not the act. Every view here says
//! "the client says", and a report gives nobody a role, moves no job and confirms nothing.

use super::*;
use hub_lib::client_reports::{self as cr, ClientReport};
use hub_lib::law::{Decision, R6Request};

pub(crate) const REPORTS_PATH: &str = "/app/v1/reports";
pub(crate) const CLIENT_ID_HEADER: &str = "X-Client-Id";
pub(crate) const CLIENT_SIGNATURE_HEADER: &str = "X-Client-Signature";
const MAX_REPORT_BYTES: usize = 8 * 1024;
/// New reports one client may have recorded in a day. The record only grows, so a client stuck
/// in a loop has to stop somewhere. Counted from the record, so a restart doesn't reset it.
const MAX_REPORTS_PER_DAY: usize = 2000;
/// How far ahead of the hub's clock a client's clock may run.
const MAX_AHEAD_MINS: i64 = 10;
const REPORTS_SHOWN: usize = 200;

/// The one answer to a signature that isn't accepted, whatever was wrong with it.
const NOT_ACCEPTED: &str = "the signature isn't accepted: check the client's id, its registered key, the hub's id, \
    and that the body was signed exactly as sent";

/// The key the client signed `body` with, if it is live and the signature is good for this hub.
fn signed_by(s: &RestState, state: &HubState, client_id: &str, signature: &str, body: &[u8]) -> Result<String, ApiError> {
    let no = || ApiError::unauthorized(NOT_ACCEPTED);
    let key_hex = state.chapter.live_client(client_id).and_then(|c| c.report_key.clone()).ok_or_else(no)?;
    let key = cr::parse_client_key(&key_hex).map_err(|_| no())?;
    if !cr::verify(&key, s.hub_id, client_id, body, signature) {
        return Err(no());
    }
    Ok(key_hex)
}

/// Whether the chapter's law lets a client report this. Nobody can confirm a client's claim for
/// it, so "send it to a second person" is a refusal that names the rule. A law that says nothing
/// leaves it allowed: registering the key was the operator's recorded act.
///
/// `Some` names the rule that warned. A warned report is still recorded, and the caller logs it.
async fn report_law(s: &RestState, event: &HubEvent) -> Result<Option<String>, ApiError> {
    let guard = s.law.read().await;
    let Some(law) = guard.as_ref() else { return Ok(None) };
    let out = law.evaluate_outcome(&R6Request {
        role: "client".to_string(),
        action: event.kind().to_string(),
        payload: serde_yaml::to_value(event).map_err(|e| ApiError::internal(anyhow::anyhow!("serializing event for R6: {e}")))?,
        resource: [("evidence".to_string(), serde_yaml::Value::String("client_signature".into()))].into_iter().collect(),
    });
    match out.decision {
        Decision::Allow => Ok(None),
        Decision::Warn => Ok(Some(out.winning_norm.unwrap_or_else(|| "no norm named".into()))),
        Decision::Deny | Decision::Escalate => Err(ApiError { status: StatusCode::FORBIDDEN,
            message: format!("the chapter's rules don't take that report ({})",
                out.winning_norm.as_deref().unwrap_or("an escalation trigger")) }),
    }
}

async fn take_report(s: &RestState, client_id: &str, signature: &str, body: &[u8], now: DateTime<Utc>) -> Result<serde_json::Value, ApiError> {
    if body.len() > MAX_REPORT_BYTES {
        return Err(ApiError { status: StatusCode::PAYLOAD_TOO_LARGE, message: format!("a report is at most {MAX_REPORT_BYTES} bytes") });
    }
    // Before the lock, so a stranger's request never holds up a person's.
    {
        let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
        signed_by(s, &state, client_id, signature, body)?;
    }
    let report: ClientReport = serde_json::from_slice(body).map_err(|e| ApiError::bad_request(format!("that isn't a report: {e}")))?;
    report.check().map_err(ch_refused)?;
    let signed_body = std::str::from_utf8(body).map_err(|_| ApiError::bad_request("that isn't a report: not UTF-8"))?.to_string();

    let _serial = COMMITMENT_LOCK.lock().await;
    // Again under the lock: the key may have been removed, or the client revoked, since.
    let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
    let public_key = signed_by(s, &state, client_id, signature, body)?;
    let said = |index: u64, repeat: bool| recorded(index, serde_json::json!({ "external_id": report.external_id, "repeat": repeat }));
    // Compared by what it says, not by how it was signed: a retry may be signed again.
    if let Some(first) = state.chapter.report(client_id, &report.external_id) {
        return if first.report == report {
            Ok(said(first.index, true))
        } else {
            Err(ApiError::conflict(format!("{} was already reported, with different content", report.external_id)))
        };
    }
    if report.occurred_at > now + chrono::Duration::minutes(MAX_AHEAD_MINS) {
        return Err(ApiError::bad_request("occurred_at is in the future"));
    }
    let day_ago = now - chrono::Duration::days(1);
    let today = state.chapter.reports.get(client_id).map_or(0, |r| r.values().filter(|r| r.at > day_ago).count());
    if today >= MAX_REPORTS_PER_DAY {
        return Err(ApiError { status: StatusCode::TOO_MANY_REQUESTS,
            message: format!("this client has sent {MAX_REPORTS_PER_DAY} reports in a day; keep the rest and send them later") });
    }
    let event = HubEvent::ClientActReported { client_id: client_id.to_string(), report: report.clone(),
        signed_body, signature: signature.to_lowercase(), public_key };
    let warned = report_law(s, &event).await?;
    let index = chapter_witness(s, event).await?;
    // After the append, so the line points at an entry that exists.
    if let Some(norm) = warned {
        tracing::warn!("client report recorded as entry {index}, flagged by hub law (norm: {norm})");
    }
    Ok(said(index, false))
}

/// `POST /app/v1/reports`: a registered client says something happened on its side.
///
/// surface: client_act_reported   act: keep a client's signed claim on the chapter's record
/// S: low/irreversible [construct: the entry can't be erased, but it is a claim nothing acts on; ClientReport
///    refuses unknown fields, and spaces, @ and %40 in ids, so a name or an address isn't kept by a slip]
/// R: n/a   W: pass [construct: signed_by: the live client's registered Ed25519 key over hub id, client id and body]
/// O: pass [construct: signed_by, the repeat check, the daily limit and report_law before chapter_witness, under COMMITMENT_LOCK]
/// A: pass [construct: ClientActReported carries the report, the body as sent, the signature and the key]
/// V: present [construct: client_key_set with no key, or client_revoked, stops the client's next report]
/// verdict: PASS
pub(crate) async fn app_report(
    State(s): State<RestState>, headers: axum::http::HeaderMap, body: axum::body::Bytes,
) -> axum::response::Response {
    let h = |name: &str| headers.get(name).and_then(|v| v.to_str().ok()).map(str::trim).unwrap_or("").to_string();
    let (client_id, signature) = (h(CLIENT_ID_HEADER), h(CLIENT_SIGNATURE_HEADER));
    let (status, v) = match take_report(&s, &client_id, &signature, &body, Utc::now()).await {
        Ok(v) => (StatusCode::OK, v),
        Err(e) => refusal(e),
    };
    json_answer(status, &v)
}

#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ClientKeyBody {
    /// 64 hex digits; `null` removes the key. It has to be said either way.
    #[serde(deserialize_with = "Option::deserialize")]
    pub public_key: Option<String>,
}

/// `POST /admin/api/chapter/clients/:client_id/key`: set, replace or remove a client's report key.
///
/// surface: client_key_set   act: let a client's server put signed claims on the record, or stop it
/// S: med/reversible [construct: the same act with no key undoes it; claims already recorded stay]
/// R: pass [construct: require_loopback, on the operator plane behind operator_auth_gate]
/// W: pass [construct: the operator plane; ch::check parses the key and refuses a weak one]
/// O: pass [construct: COMMITMENT_LOCK; ch::check before the append]
/// A: pass [construct: ClientKeySet carries the key and set_by]
/// V: present [construct: the same route with null]
/// verdict: PASS
pub(crate) async fn admin_client_key(
    State(s): State<RestState>, ConnectInfo(peer): ConnectInfo<SocketAddr>, Path(client_id): Path<String>, Json(body): Json<ClientKeyBody>,
) -> Result<Json<serde_json::Value>, ApiError> {
    require_loopback(&peer)?;
    let _serial = COMMITMENT_LOCK.lock().await;
    let set = body.public_key.is_some();
    let index = chapter_witness(&s, HubEvent::ClientKeySet { client_id, public_key: body.public_key, set_by: s.sovereign_lct_id }).await?;
    Ok(Json(serde_json::json!({ "can_report": set, "record_index": index })))
}

/// `GET /admin/api/chapter/clients/:client_id/reports`: the newest reports from one client, each
/// split into what the client says and what the hub knows.
pub(crate) async fn admin_client_reports(
    State(s): State<RestState>, ConnectInfo(peer): ConnectInfo<SocketAddr>, Path(client_id): Path<String>,
) -> Result<Json<serde_json::Value>, ApiError> {
    require_loopback(&peer)?;
    let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
    let client = state.chapter.clients.get(&client_id).ok_or_else(|| ApiError::not_found("no such client"))?;
    let mut all: Vec<&cr::ReportRecord> = state.chapter.reports.get(&client_id).map(|r| r.values().collect()).unwrap_or_default();
    all.sort_by_key(|r| std::cmp::Reverse(r.index));
    let rows: Vec<serde_json::Value> = all.iter().take(REPORTS_SHOWN).map(|r| {
        let mut v = serde_json::json!({ "client_says": r.report, "recorded_at": r.at, "record_index": r.index });
        if let Some(f) = &r.report.follows {
            v["follows_record_index"] = match state.chapter.report(&client_id, f) {
                Some(first) => first.index.into(),
                None => "not reported here".into(),
            };
        }
        v
    }).collect();
    Ok(Json(serde_json::json!({ "client_id": client_id, "name": client.name, "total": all.len(), "reports": rows })))
}

/// `ReportBody`, for the contract's description.
pub(crate) fn report_schema() -> serde_json::Value {
    use serde_json::json;
    let id = |what: &str| json!({ "type": "string", "maxLength": cr::MAX_REPORT_ID_LEN, "pattern": "^[!-?A-~]+$",
        "not": { "pattern": "%40" }, "description": what });
    let name = |what: &str| json!({ "type": "string", "maxLength": cr::MAX_REPORT_NAME_LEN, "pattern": "^[a-z0-9._-]+$", "description": what });
    const LEADS_BACK: &str = "If this leads to a row on your side that names a person, you must be able to clear that name too.";
    json!({ "type": "object", "additionalProperties": false,
        "description": "Nothing here can be erased later. Send no name, no address and no content, in any field.",
        "required": ["external_id", "act", "actor_kind", "occurred_at", "ref", "content_sha256"],
        "properties": {
            "external_id": id(&format!("Your own id for this act, used once. The same id with anything changed is refused. \
                A random one is best. {LEADS_BACK}")),
            "act": name("What happened: a short name you choose, like event.publish."),
            "actor_kind": { "type": "string", "enum": ["person", "agent", "system", "visitor"],
                "description": "agent: someone's AI did it, and actor is that person. system: nobody was signed in. visitor: someone not signed in." },
            "actor": id("Required for person and agent; leave it out for system and visitor. It must be a value you can make \
                meaningless: a random one you make for this purpose and keep in your own table, so that you can destroy \
                your row. The record then points at nobody only if external_id, follows and ref don't lead to the person either. \
                Never an account id, a name or an email address."),
            "follows": id(&format!("The external_id of an earlier act of yours that led to this one. It may be one you never reported. {LEADS_BACK}")),
            "occurred_at": { "type": "string", "format": "date-time", "description": "When you say it happened. The hub adds when it was recorded." },
            "ref": { "type": "object", "additionalProperties": false, "required": ["type"], "description": "Your own record of what was acted on.",
                "properties": {
                    "type": name("What it is, like event or message."),
                    "id": id(&format!("Its id on your side, if it has one. Never an account id. {LEADS_BACK}")),
                    "url": { "type": "string", "maxLength": cr::MAX_REPORT_URL_LEN, "pattern": "^https://[^@# ]+$",
                        "not": { "pattern": "%40" }, "description": format!("An https link, with no #, and no @ or %40. {LEADS_BACK}") },
                } },
            "content_sha256": { "type": "string", "pattern": "^sha256:[0-9a-f]{64}$",
                "description": "A digest of the content, which stays with you. Add a random salt and keep it: a digest of something short can be guessed." },
            "hub_event_id": id("The chapter event here that it concerns. It has to exist."),
        } })
}

/// The reports route differs from every other write: a client signs it, it never waits for a
/// second person, and it needs no `Idempotency-Key`.
pub(crate) fn describe_report_route(op: &mut serde_json::Value, answer: &dyn Fn(&str) -> serde_json::Value) {
    op["security"] = serde_json::json!([{ "clientId": [], "clientSignature": [] }]);
    op["parameters"] = serde_json::json!([]);
    op["responses"] = serde_json::json!({
        "200": answer("Recorded, or already recorded (repeat is true)."),
        "400": answer("Refused: the report isn't well formed. Sending it again won't help."),
        "401": answer("Refused: the signature isn't accepted."),
        "403": answer("Refused: the chapter's rules don't take that report."),
        "409": answer("Refused: that external_id was already reported with different content."),
        "413": answer("Refused: too large."),
        "429": answer("Refused for now: too many reports in a day. Keep it and send it later. Too many requests a second is also \
            a 429, in plain text and not JSON: check the status before reading the body."),
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rest::channel_e2e_tests::fresh_rest_state;
    use web4_core::crypto::KeyPair;

    fn loopback() -> ConnectInfo<SocketAddr> {
        ConnectInfo("127.0.0.1:1".parse().unwrap())
    }

    async fn client(s: &RestState, name: &str) -> String {
        let _serial = COMMITMENT_LOCK.lock().await;
        register_client(s, ClientBody { name: name.into(), redirect_uris: vec!["https://site.example.org/cb".into()], origins: vec![] })
            .await.expect("client")["client_id"].as_str().unwrap().to_string()
    }

    async fn set_key(s: &RestState, client_id: &str, key: Option<&KeyPair>) -> Result<Json<serde_json::Value>, ApiError> {
        admin_client_key(State(s.clone()), loopback(), Path(client_id.into()),
            Json(ClientKeyBody { public_key: key.map(|k| k.verifying_key().to_hex()) })).await
    }

    fn body(id: &str) -> serde_json::Value {
        serde_json::json!({ "external_id": id, "act": "event.publish", "actor_kind": "person", "actor": "r_7f3a",
            "occurred_at": "2026-12-15T18:00:00Z", "ref": { "type": "event", "id": "e-9" },
            "content_sha256": format!("sha256:{}", "a".repeat(64)) })
    }

    async fn send_raw(s: &RestState, client_id: &str, signature: &str, body: &str) -> (StatusCode, serde_json::Value) {
        let mut h = axum::http::HeaderMap::new();
        h.insert(CLIENT_ID_HEADER, client_id.parse().unwrap());
        h.insert(CLIENT_SIGNATURE_HEADER, signature.parse().unwrap());
        let r = app_report(State(s.clone()), h, axum::body::Bytes::from(body.to_string())).await;
        let st = r.status();
        (st, serde_json::from_slice(&axum::body::to_bytes(r.into_body(), 1 << 20).await.unwrap()).unwrap())
    }

    async fn send(s: &RestState, client_id: &str, key: &KeyPair, body: &str) -> (StatusCode, serde_json::Value) {
        let sig = key.sign(&cr::signing_bytes(s.hub_id, client_id, body.as_bytes())).to_hex();
        send_raw(s, client_id, &sig, body).await
    }

    async fn length(s: &RestState) -> u64 {
        s.ledger.lock().await.entries().len() as u64
    }

    #[tokio::test]
    async fn a_signed_report_is_recorded_once_and_a_changed_one_is_refused() {
        let (_dir, s) = fresh_rest_state(None).await;
        let key = KeyPair::generate();
        let site = client(&s, "Chapter site").await;
        // A registered client with no key can't report.
        assert_eq!(send(&s, &site, &key, &body("a1").to_string()).await.0, StatusCode::UNAUTHORIZED);
        set_key(&s, &site, Some(&key)).await.expect("key");

        let before = length(&s).await;
        let (st, v) = send(&s, &site, &key, &body("a1").to_string()).await;
        assert_eq!((st, &v["result"], &v["repeat"]), (StatusCode::OK, &"recorded".into(), &false.into()), "{v}");
        let first = v["record_index"].as_u64().unwrap();
        assert_eq!(length(&s).await, before + 1);

        // The same report again, as different bytes with a different signature: the first answer.
        let mut again = body("a1");
        again["occurred_at"] = "2026-12-15T10:00:00-08:00".into();
        let (st, v) = send(&s, &site, &key, &serde_json::to_string_pretty(&again).unwrap()).await;
        assert_eq!((st, v["record_index"].as_u64(), &v["repeat"]), (StatusCode::OK, Some(first), &true.into()), "{v}");
        // Any field changed: refused.
        for (field, value) in [("act", "event.sign_off"), ("actor", "r_other"), ("follows", "a0"), ("occurred_at", "2026-12-15T18:00:01Z")] {
            let mut changed = body("a1");
            changed[field] = value.into();
            assert_eq!(send(&s, &site, &key, &changed.to_string()).await.0, StatusCode::CONFLICT, "{field}");
        }
        assert_eq!(length(&s).await, before + 1, "neither a repeat nor a refusal adds anything");

        // The record alone shows that the client signed these fields: the body is there byte for
        // byte as first sent, the signature is good for it, and it says what `report` says.
        let ledger = s.ledger.lock().await;
        let HubEvent::ClientActReported { client_id, report, signed_body, signature, public_key } = &ledger.entries().last().unwrap().event
            else { panic!("not a report") };
        assert_eq!((client_id, signed_body), (&site, &body("a1").to_string()));
        assert!(cr::verify(&cr::parse_client_key(public_key).unwrap(), s.hub_id, client_id, signed_body.as_bytes(), signature));
        assert_eq!(&serde_json::from_str::<ClientReport>(signed_body).unwrap(), report);
    }

    #[tokio::test]
    async fn only_the_client_s_live_key_for_this_hub_is_accepted() {
        let (_dir, s) = fresh_rest_state(None).await;
        let (key, other_key) = (KeyPair::generate(), KeyPair::generate());
        let (site, other) = (client(&s, "Chapter site").await, client(&s, "Other").await);
        set_key(&s, &site, Some(&key)).await.expect("key");
        set_key(&s, &other, Some(&other_key)).await.expect("key");
        let b = body("a1").to_string();
        let before = length(&s).await;

        let elsewhere = key.sign(&cr::signing_bytes(Uuid::new_v4(), &site, b.as_bytes())).to_hex();
        let good = key.sign(&cr::signing_bytes(s.hub_id, &site, b.as_bytes())).to_hex();
        let refusals = [
            send_raw(&s, &site, &elsewhere, &b).await,                       // made for another hub
            send_raw(&s, &other, &good, &b).await,                           // sent as another client
            send_raw(&s, &site, &good, &body("a2").to_string()).await,       // another body
            send(&s, &site, &other_key, &b).await,                           // another client's key
            send(&s, "nobody", &key, &b).await,                              // no such client
            send_raw(&s, "", "", &b).await,                                  // not signed at all
        ];
        for (st, v) in &refusals {
            assert_eq!((*st, v), (StatusCode::UNAUTHORIZED, &refusals[0].1), "every refusal reads the same");
        }
        // A person's link or session is not a client's signature.
        let mut h = axum::http::HeaderMap::new();
        h.insert(axum::http::header::AUTHORIZATION, "Bearer x".parse().unwrap());
        assert_eq!(app_report(State(s.clone()), h, axum::body::Bytes::from(b.clone())).await.status(), StatusCode::UNAUTHORIZED);
        assert_eq!(length(&s).await, before);

        // Two clients may use the same id: each client's ids are its own.
        assert_eq!(send(&s, &site, &key, &b).await.0, StatusCode::OK);
        let (st, v) = send(&s, &other, &other_key, &b).await;
        assert_eq!((st, &v["repeat"]), (StatusCode::OK, &false.into()));

        // A replaced key stops at once; the same report signed again with the new one is a repeat.
        let new_key = KeyPair::generate();
        set_key(&s, &site, Some(&new_key)).await.expect("rotate");
        assert_eq!(send(&s, &site, &key, &b).await.0, StatusCode::UNAUTHORIZED);
        assert_eq!(send(&s, &site, &new_key, &b).await.1["repeat"], true);
        // So does a removed key, and a revoked client.
        set_key(&s, &site, None).await.expect("remove");
        assert_eq!(send(&s, &site, &new_key, &b).await.0, StatusCode::UNAUTHORIZED);
        let _ = admin_client_revoke(State(s.clone()), loopback(), Path(other.clone())).await.expect("revoke");
        assert_eq!(send(&s, &other, &other_key, &body("a3").to_string()).await.0, StatusCode::UNAUTHORIZED);
        assert_eq!(set_key(&s, &other, Some(&new_key)).await.err().map(|e| e.status), Some(StatusCode::CONFLICT));
    }

    #[tokio::test]
    async fn a_report_that_is_not_well_formed_is_refused_and_leaves_nothing() {
        let (_dir, s) = fresh_rest_state(None).await;
        let key = KeyPair::generate();
        let site = client(&s, "Chapter site").await;
        set_key(&s, &site, Some(&key)).await.expect("key");
        let before = length(&s).await;
        let with = |f: &dyn Fn(&mut serde_json::Value)| { let mut b = body("a1"); f(&mut b); b.to_string() };
        for (why, b) in [
            ("an email address", with(&|b| b["actor"] = "nat@example.org".into())),
            ("one written for a link", with(&|b| b["actor"] = "nat%40example.org".into())),
            ("no kind", with(&|b| { b.as_object_mut().unwrap().remove("actor_kind"); })),
            ("a person with no actor", with(&|b| { b.as_object_mut().unwrap().remove("actor"); })),
            ("a system act naming one", with(&|b| b["actor_kind"] = "system".into())),
            ("a field nobody asked for", with(&|b| b["entity_label"] = "Natalie Lead".into())),
            ("one inside ref", with(&|b| b["ref"]["label"] = "Natalie Lead".into())),
            ("the future", with(&|b| b["occurred_at"] = (Utc::now() + chrono::Duration::hours(1)).to_rfc3339().into())),
            ("an event that isn't here", with(&|b| b["hub_event_id"] = "nowhere".into())),
            ("not JSON", "hello".to_string()),
        ] {
            assert_eq!(send(&s, &site, &key, &b).await.0, StatusCode::BAD_REQUEST, "{why}");
        }
        assert_eq!(send(&s, &site, &key, &" ".repeat(MAX_REPORT_BYTES + 1)).await.0, StatusCode::PAYLOAD_TOO_LARGE);
        assert_eq!(length(&s).await, before);
    }

    #[tokio::test]
    async fn the_chapter_s_law_can_refuse_a_report() {
        let (_dir, s) = fresh_rest_state(None).await;
        let key = KeyPair::generate();
        let site = client(&s, "Chapter site").await;
        set_key(&s, &site, Some(&key)).await.expect("key");
        for (decision, want) in [("deny", StatusCode::FORBIDDEN), ("escalate", StatusCode::FORBIDDEN), ("allow", StatusCode::OK)] {
            let yaml = format!("version: \"1.0.0\"\nnorms:\n  - id: NO-REPORTS\n    selector: r6.request.action\n    operator: \"==\"\n    \
                value: client_act_reported\n    decision: {decision}\n    priority: 90\n");
            *s.law.write().await = Some(hub_lib::law::Law::parse_and_validate(&yaml).expect("law"));
            let (st, v) = send(&s, &site, &key, &body(&format!("a-{decision}")).to_string()).await;
            assert_eq!(st, want, "{decision}: {v}");
            assert!(want == StatusCode::OK || v["error"].as_str().unwrap().contains("NO-REPORTS"), "the refusal names the rule: {v}");
        }
    }

    /// What is logged on this thread while the guard is held.
    #[derive(Clone, Default)]
    struct Logged(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);

    impl std::io::Write for Logged {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(b);
            Ok(b.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    impl Logged {
        fn start(&self) -> tracing::subscriber::DefaultGuard {
            let to = self.clone();
            tracing::subscriber::set_default(tracing_subscriber::fmt().with_ansi(false).with_writer(move || to.clone()).finish())
        }
        fn flagged(&self) -> Vec<String> {
            let all = String::from_utf8(self.0.lock().unwrap().clone()).unwrap();
            all.lines().filter(|l| l.contains("flagged by hub law")).map(str::to_string).collect()
        }
    }

    #[tokio::test]
    async fn a_report_the_law_warns_about_is_recorded_and_the_warning_is_logged() {
        let logged = Logged::default();
        let _on = logged.start();
        let (_dir, s) = fresh_rest_state(None).await;
        let key = KeyPair::generate();
        let site = client(&s, "Chapter site").await;
        set_key(&s, &site, Some(&key)).await.expect("key");
        let law = |decision: &str| Some(hub_lib::law::Law::parse_and_validate(&format!(
            "version: \"1.0.0\"\nnorms:\n  - id: WATCH-REPORTS\n    selector: r6.request.action\n    operator: \"==\"\n    \
            value: client_act_reported\n    decision: {decision}\n    priority: 90\n")).expect("law"));

        // No law, and a law that allows it: recorded, and nothing to notice.
        assert_eq!(send(&s, &site, &key, &body("a1").to_string()).await.0, StatusCode::OK);
        *s.law.write().await = law("allow");
        assert_eq!(send(&s, &site, &key, &body("a2").to_string()).await.0, StatusCode::OK);
        assert_eq!(logged.flagged(), Vec::<String>::new());

        *s.law.write().await = law("warn");
        let before = length(&s).await;
        let (st, v) = send(&s, &site, &key, &body("a3").to_string()).await;
        assert_eq!((st, &v["result"], length(&s).await), (StatusCode::OK, &"recorded".into(), before + 1), "{v}");
        let lines = logged.flagged();
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(lines[0].contains("WARN") && lines[0].contains("WATCH-REPORTS")
            && lines[0].contains(&format!("entry {},", v["record_index"])), "{lines:?}");

        // A repeat records nothing, so there is nothing more to log.
        assert_eq!(send(&s, &site, &key, &body("a3").to_string()).await.1["repeat"], true);
        assert_eq!(logged.flagged().len(), 1);
    }

    #[tokio::test]
    async fn the_operator_reads_claims_as_claims() {
        let (_dir, s) = fresh_rest_state(None).await;
        let key = KeyPair::generate();
        let site = client(&s, "Chapter site").await;
        set_key(&s, &site, Some(&key)).await.expect("key");
        let mut scheduled = body("a1");
        scheduled["follows"] = "before-the-start".into();
        let mut sent = body("a2");
        sent["actor_kind"] = "system".into();
        sent.as_object_mut().unwrap().remove("actor");
        sent["follows"] = "a1".into();
        let first = send(&s, &site, &key, &scheduled.to_string()).await.1["record_index"].clone();
        assert_eq!(send(&s, &site, &key, &sent.to_string()).await.0, StatusCode::OK);
        let v = admin_client_reports(State(s.clone()), loopback(), Path(site.clone())).await.expect("reports").0;
        assert_eq!(v["total"], 2);
        let rows = v["reports"].as_array().unwrap();
        // Newest first. What led to it is found when the hub has it, and said to be missing when it doesn't.
        assert_eq!((&rows[0]["client_says"]["external_id"], &rows[0]["follows_record_index"]), (&"a2".into(), &first));
        assert_eq!(rows[1]["follows_record_index"], "not reported here");
        assert!(rows[0]["client_says"].get("actor").is_none(), "nobody is invented for an act nobody did");
        let far: SocketAddr = "203.0.113.9:1".parse().unwrap();
        assert!(admin_client_reports(State(s.clone()), ConnectInfo(far), Path(site)).await.is_err());
    }

    /// The limit is per client, and a repeat still gets its answer when the day is full.
    #[tokio::test]
    async fn a_client_in_a_loop_stops_at_the_day_s_limit() {
        let (_dir, s) = fresh_rest_state(None).await;
        let key = KeyPair::generate();
        let site = client(&s, "Chapter site").await;
        set_key(&s, &site, Some(&key)).await.expect("key");
        assert_eq!(send(&s, &site, &key, &body("a1").to_string()).await.0, StatusCode::OK);
        {
            // Fill the day in the projection rather than by signing thousands of entries.
            let ledger = s.ledger.lock().await;
            let _ = s.projected(&ledger);
            let mut cache = s.state_cache.lock().unwrap();
            let all = std::sync::Arc::make_mut(&mut cache.state.chapter.reports).get_mut(&site).unwrap();
            let one = all["a1"].clone();
            for i in 0..MAX_REPORTS_PER_DAY - 1 {
                all.insert(format!("f{i}"), one.clone());
            }
        }
        let before = length(&s).await;
        assert_eq!(send(&s, &site, &key, &body("b1").to_string()).await.0, StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(send(&s, &site, &key, &body("a1").to_string()).await.1["repeat"], true);
        assert_eq!(length(&s).await, before);
        // A day later there is room again.
        let b = body("b1").to_string();
        let sig = key.sign(&cr::signing_bytes(s.hub_id, &site, b.as_bytes())).to_hex();
        let later = Utc::now() + chrono::Duration::hours(25);
        assert!(take_report(&s, &site, &sig, b.as_bytes(), later).await.is_ok());
    }
}
