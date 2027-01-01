//! An agent in a role, end to end through the hub's router: a lead gives it a role, it signs in
//! with its seat's key, acts there and nowhere else, and its seat ends. The rules alone are tested
//! in `hub_lib::agent_seats`.

use super::*;
use crate::rest::channel_e2e_tests::fresh_rest_state;
use axum::http::{header, Method, Request};
use tower::ServiceExt;

async fn contact(s: &RestState, name: &str) -> PartyRef {
    let v = add_contact(s, ContactBody { name: name.into(), address: format!("{}@example.org", name.to_lowercase()) }).await.expect("contact");
    PartyRef { party_id: v["party"]["party_id"].as_str().unwrap().into(), kind: PartyKind::Contact }
}

/// The operator's route, as the setup page calls it.
async fn set(s: &RestState, name: &str, leads: &[&PartyRef], members: &[&PartyRef], inbox: bool) -> String {
    let body: CommitteeBody = serde_json::from_value(serde_json::json!({ "committee_id": null, "name": name, "leads": leads,
        "members": members, "inbox": inbox })).unwrap();
    let Json(v) = admin_committee_set(State(s.clone()), ConnectInfo("127.0.0.1:1".parse().unwrap()), Json(body)).await.expect("committee");
    v["committee_id"].as_str().unwrap().to_string()
}

fn state_of(s: &RestState) -> HubState {
    let ledger = s.ledger.try_lock().expect("ledger");
    s.projected(&ledger)
}

fn link(s: &RestState, p: &PartyRef) -> String {
    mint_home(&link_key_or_create(&s.paths.root).unwrap(), &p.party_id, Utc::now())
}

fn day(days: i64) -> String {
    (Utc::now() + chrono::Duration::days(days)).with_timezone(&chapter_offset()).format("%Y-%m-%d").to_string()
}

/// One request through the hub's own router.
async fn call(s: &RestState, method: Method, path: &str, token: Option<&str>, body: Option<serde_json::Value>) -> (StatusCode, serde_json::Value) {
    let mut req = Request::builder().method(method).uri(path);
    if let Some(t) = token {
        req = req.header(header::AUTHORIZATION, format!("Bearer {t}"));
    }
    let body = match body {
        Some(b) => {
            req = req.header(header::CONTENT_TYPE, "application/json");
            axum::body::Body::from(b.to_string())
        }
        None => axum::body::Body::empty(),
    };
    let mut req = req.body(body).unwrap();
    req.extensions_mut().insert(ConnectInfo::<std::net::SocketAddr>("127.0.0.1:9".parse().unwrap()));
    let r = crate::rest::router(s.clone()).oneshot(req).await.unwrap();
    let st = r.status();
    let bytes = axum::body::to_bytes(r.into_body(), 1 << 20).await.unwrap();
    (st, serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null))
}

async fn post(s: &RestState, path: &str, token: &str, body: serde_json::Value) -> (StatusCode, serde_json::Value) {
    call(s, Method::POST, path, Some(token), Some(body)).await
}

async fn get(s: &RestState, path: &str, token: &str) -> (StatusCode, serde_json::Value) {
    call(s, Method::GET, path, Some(token), None).await
}

fn grant(role: serde_json::Value, label: &str, ends_at: &str, backup: Option<&PartyRef>) -> serde_json::Value {
    let mut v = serde_json::json!({ "role": role, "agent": { "label": label }, "ends_at": ends_at });
    if let Some(b) = backup {
        v["backup"] = b.party_id.clone().into();
    }
    v
}

fn member_of(k: &str) -> serde_json::Value {
    serde_json::json!({ "kind": "committee_member", "committee_id": k })
}

/// The whole path dp asked for: a committee's lead puts an agent in one of its roles, the agent
/// signs in with the key, says what role it is in, acts there and only there, every act is on the
/// record as the agent's, and a chapter lead ends the seat, which stops the key.
#[tokio::test]
async fn a_lead_puts_an_agent_in_a_role_and_it_acts_there_only() {
    let (_dir, s) = fresh_rest_state(None).await;
    let (ann, bea, pat, quinn, mo) = (contact(&s, "Ann").await, contact(&s, "Bea").await, contact(&s, "Pat").await,
        contact(&s, "Quinn").await, contact(&s, "Mo").await);
    set(&s, "Core", &[&ann], &[&bea], true).await;
    let partners = set(&s, "Partnerships", &[&pat], &[&quinn], false).await;
    let marketing = set(&s, "Marketing", &[&mo], &[&bea], false).await;
    let (as_ann, as_pat, as_quinn, as_mo) = (link(&s, &ann), link(&s, &pat), link(&s, &quinn), link(&s, &mo));

    // The contract lists the routes, so a site can light its button up.
    let (_, api) = call(&s, Method::GET, "/app/v1/openapi.json", None, None).await;
    for (path, verb) in [("/app/v1/agent-seats", "post"), ("/app/v1/agent-seats", "get"),
        ("/app/v1/agent-seats/{seat_id}/{what}", "post"), ("/app/v1/agent-seat", "get")] {
        assert!(api["paths"][path][verb].is_object(), "{path} {verb} is described");
    }

    // Who may grant: a committee member can't; its lead can, for its own roles only.
    let (st, v) = post(&s, "/app/v1/agent-seats", &as_quinn, grant(member_of(&partners), "Helper", &day(30), None)).await;
    assert_eq!(st, StatusCode::FORBIDDEN, "{v}");
    let (st, _) = post(&s, "/app/v1/agent-seats", &as_pat, grant(serde_json::json!({ "kind": "intake" }), "Helper", &day(30), None)).await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    let (st, _) = post(&s, "/app/v1/agent-seats", &as_pat, grant(member_of(&marketing), "Helper", &day(30), None)).await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    // The term is required and bounded; the backup holds the role or could.
    let (st, _) = post(&s, "/app/v1/agent-seats", &as_pat, grant(member_of(&partners), "Helper", &day(91), None)).await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
    let (st, _) = post(&s, "/app/v1/agent-seats", &as_pat, grant(member_of(&partners), "Helper", &day(-1), None)).await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
    let (st, _) = post(&s, "/app/v1/agent-seats", &as_pat, serde_json::json!({ "role": member_of(&partners), "agent": { "label": "Helper" } })).await;
    assert!(st.is_client_error());
    let (st, _) = post(&s, "/app/v1/agent-seats", &as_pat, grant(member_of(&partners), "Helper", &day(30), Some(&mo))).await;
    assert_eq!(st, StatusCode::BAD_REQUEST, "Mo isn't on Partnerships");

    // The lead's own page lists what they may grant, and to whom the backup may fall.
    let (_, seats) = get(&s, "/app/v1/agent-seats", &as_pat).await;
    let names: Vec<&str> = seats["can_grant"].as_array().unwrap().iter().map(|g| g["role_name"].as_str().unwrap()).collect();
    assert_eq!(names, ["Partnerships", "Partnerships lead"]);

    let (st, v) = post(&s, "/app/v1/agent-seats", &as_pat, grant(member_of(&partners), "Quinn's helper", &day(30), Some(&quinn))).await;
    assert_eq!((st, v["result"].as_str()), (StatusCode::OK, Some("recorded")), "{v}");
    let seat_id = v["seat_id"].as_str().unwrap().to_string();
    let key = v["agent_key"].as_str().unwrap().to_string();
    assert!(v["mcp_url"].as_str().unwrap().ends_with("/mcp"));
    assert_eq!(v["waiting_for_second_lead"], false);

    // The agent: what role am I in.
    let (st, me) = get(&s, "/app/v1/agent-seat", &key).await;
    assert_eq!(st, StatusCode::OK, "{me}");
    assert_eq!(me["agent_seat"]["role_name"], "Partnerships");
    assert_eq!(me["agent_seat"]["backup"]["id"], quinn.party_id.as_str());
    assert_eq!(me["agent_seat"]["granted_by"]["id"], pat.party_id.as_str());
    assert_eq!(get(&s, "/app/v1/me", &key).await.1["agent_seat"]["seat_id"], seat_id.as_str());
    // A person has no seat to read.
    assert_eq!(get(&s, "/app/v1/agent-seat", &as_quinn).await.0, StatusCode::NOT_FOUND);
    // Its backup's own business is not the role's.
    for path in ["/app/v1/prefs", "/app/v1/me/addresses", "/app/v1/proposals"] {
        assert_eq!(get(&s, path, &key).await.0, StatusCode::FORBIDDEN, "{path}");
    }
    assert_eq!(post(&s, "/app/v1/me/signout", &key, serde_json::json!({})).await.0, StatusCode::FORBIDDEN);

    // Inside the role: offering to help on the committee's need.
    let (_, need) = post(&s, &format!("/app/v1/committees/{partners}/needs"), &as_pat, serde_json::json!({ "text": "Chairs" })).await;
    let need_id = need["need_id"].as_str().unwrap().to_string();
    let (st, v) = post(&s, &format!("/app/v1/needs/{need_id}/offer"), &key, serde_json::json!({})).await;
    assert_eq!((st, v["result"].as_str()), (StatusCode::OK, Some("recorded")), "{v}");
    let at = v["record_index"].as_u64().unwrap();
    // On the record: the act is the backup's assistant's, and the next entry names the agent and its seat.
    let (act, said) = {
        let ledger = s.ledger.try_lock().unwrap();
        let es = ledger.entries();
        let act = es.iter().find(|e| e.index == at).map(|e| e.event.clone()).unwrap();
        let said = es.iter().find(|e| matches!(&e.event, HubEvent::AgentSeatActed { record_index: Some(i), .. } if *i == at))
            .map(|e| e.event.clone());
        (act, said)
    };
    assert!(matches!(act, HubEvent::CommitteeNeedOffered { ref by, via: AckVia::AgentLink, .. } if *by == quinn.party_id), "{act:?}");
    assert!(matches!(said, Some(HubEvent::AgentSeatActed { seat_id: ref acted, ref operation, .. })
        if *acted == seat_id && operation == "OfferOnNeed"), "the agent's act is on the record as its seat's");

    // Outside it: a lead's act from a member's seat, another committee's work, giving roles.
    let (st, v) = post(&s, &format!("/app/v1/committees/{partners}/needs"), &key, serde_json::json!({ "text": "Tables" })).await;
    assert_eq!(st, StatusCode::FORBIDDEN, "{v}");
    assert!(v["error"].as_str().unwrap().contains("outside the role"));
    let (_, other) = post(&s, &format!("/app/v1/committees/{marketing}/needs"), &as_mo, serde_json::json!({ "text": "Posters" })).await;
    let (st, _) = post(&s, &format!("/app/v1/needs/{}/offer", other["need_id"].as_str().unwrap()), &key, serde_json::json!({})).await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    let (st, _) = post(&s, "/app/v1/agent-seats", &key, grant(member_of(&partners), "Another", &day(10), None)).await;
    assert_eq!(st, StatusCode::FORBIDDEN);

    // Everyone in the chapter sees who the agent is, in which role, and what it did.
    let (_, seen) = get(&s, &format!("/app/v1/agent-seats?committee_id={partners}"), &as_ann).await;
    let row = &seen["seats"][0];
    assert_eq!((row["agent"]["label"].as_str(), row["state"].as_str()), (Some("Quinn's helper"), Some("active")));
    assert_eq!(row["acts"].as_array().unwrap().len(), 1);
    assert_eq!(row["can_end"], true, "a chapter lead can end it");
    assert_eq!(get(&s, "/app/v1/agent-seats", &as_mo).await.1["seats"][0]["can_end"], false);

    // An agent ends only its own seat; Mo, who neither backs nor granted it and doesn't lead, can't.
    let (_, v2) = post(&s, "/app/v1/agent-seats", &as_pat, grant(member_of(&partners), "Second", &day(5), None)).await;
    let second = v2["seat_id"].as_str().unwrap().to_string();
    assert_eq!(post(&s, &format!("/app/v1/agent-seats/{second}/end"), &key, serde_json::json!({})).await.0, StatusCode::FORBIDDEN);
    assert_eq!(post(&s, &format!("/app/v1/agent-seats/{seat_id}/end"), &as_mo, serde_json::json!({})).await.0, StatusCode::FORBIDDEN);
    // A fresh key, for whoever may end the seat.
    let (st, k2) = post(&s, &format!("/app/v1/agent-seats/{seat_id}/key"), &as_quinn, serde_json::json!({})).await;
    assert_eq!(st, StatusCode::OK, "{k2}");
    assert_eq!(get(&s, "/app/v1/agent-seat", k2["agent_key"].as_str().unwrap()).await.0, StatusCode::OK);

    // A chapter lead ends it alone; every key stops at once.
    let (st, v) = post(&s, &format!("/app/v1/agent-seats/{seat_id}/end"), &as_ann, serde_json::json!({})).await;
    assert_eq!((st, v["result"].as_str()), (StatusCode::OK, Some("recorded")), "{v}");
    assert_eq!(get(&s, "/app/v1/agent-seat", &key).await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(get(&s, "/app/v1/agent-seat", k2["agent_key"].as_str().unwrap()).await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(post(&s, &format!("/app/v1/needs/{need_id}/offer"), &key, serde_json::json!({})).await.0, StatusCode::UNAUTHORIZED);
    let st = state_of(&s);
    let ended = st.chapter.agent_seats[&seat_id].ended.as_ref().unwrap();
    assert_eq!((ended.how, ended.by.as_deref()), (SeatEnd::Ended, Some(ann.party_id.as_str())));
}

/// Q1, Q5, Q8: an agent co-lead is the person's own act, waits for a second human lead when there
/// is one, gives ordinary roles only with its own human backup, and one human lead ends it alone.
#[tokio::test]
async fn an_agent_co_lead_is_bounded_and_a_human_lead_ends_it() {
    let (_dir, s) = fresh_rest_state(None).await;
    let (ann, bea, cy) = (contact(&s, "Ann").await, contact(&s, "Bea").await, contact(&s, "Cy").await);
    let core = set(&s, "Core", &[&ann, &bea], &[&cy], true).await;
    let events = set(&s, "Events", &[&cy], &[&ann], false).await;
    let (as_ann, as_bea) = (link(&s, &ann), link(&s, &bea));
    let lead = serde_json::json!({ "kind": "chapter_lead" });

    // Not from a person's own assistant.
    let agent_link = mint_agent_link(&link_key_or_create(&s.paths.root).unwrap(), &ann.party_id, 0, Utc::now());
    let (st, _) = post(&s, "/app/v1/agent-seats", &agent_link, grant(lead.clone(), "Co-lead bot", &day(30), None)).await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    // The backup of a co-lead's seat is a human lead.
    let (st, _) = post(&s, "/app/v1/agent-seats", &as_ann, grant(lead.clone(), "Co-lead bot", &day(30), Some(&cy))).await;
    assert_eq!(st, StatusCode::BAD_REQUEST);

    // With two human leads it waits for the other one.
    let (st, v) = post(&s, "/app/v1/agent-seats", &as_ann, grant(lead.clone(), "Co-lead bot", &day(30), None)).await;
    assert_eq!(st, StatusCode::OK, "{v}");
    assert_eq!(v["waiting_for_second_lead"], true);
    let (seat_id, key) = (v["seat_id"].as_str().unwrap().to_string(), v["agent_key"].as_str().unwrap().to_string());
    assert_eq!(get(&s, "/app/v1/agent-seat", &key).await.0, StatusCode::UNAUTHORIZED, "not until it is confirmed");
    assert_eq!(post(&s, &format!("/app/v1/agent-seats/{seat_id}/confirm"), &as_ann, serde_json::json!({})).await.0, StatusCode::FORBIDDEN);
    let (st, v) = post(&s, &format!("/app/v1/agent-seats/{seat_id}/confirm"), &as_bea, serde_json::json!({})).await;
    assert_eq!(st, StatusCode::OK, "{v}");
    assert_eq!(get(&s, "/app/v1/agent-seat", &key).await.1["agent_seat"]["state"], "active");
    // The agent co-lead doesn't lead by holding: the chapter's leads are the humans.
    assert_eq!(chapter_leads(&state_of(&s), Utc::now()).len(), 2);

    // As a co-lead it gives ordinary roles only, backed by its own backup.
    let (_, mine) = get(&s, "/app/v1/agent-seats", &key).await;
    let can: Vec<&str> = mine["can_grant"].as_array().unwrap().iter().map(|g| g["role_name"].as_str().unwrap()).collect();
    assert!(!can.contains(&"Chapter lead") && can.contains(&"Events"), "{can:?}");
    assert_eq!(post(&s, "/app/v1/agent-seats", &key, grant(lead.clone(), "Another", &day(10), None)).await.0, StatusCode::FORBIDDEN);
    assert_eq!(post(&s, "/app/v1/agent-seats", &key, grant(member_of(&events), "Helper", &day(10), Some(&cy))).await.0,
        StatusCode::FORBIDDEN, "it can't name someone else to answer for it");
    let (st, v) = post(&s, "/app/v1/agent-seats", &key, grant(member_of(&events), "Helper", &day(10), None)).await;
    assert_eq!(st, StatusCode::OK, "{v}");
    let given = v["seat_id"].as_str().unwrap().to_string();
    let g = &state_of(&s).chapter.agent_seats[&given];
    assert_eq!((g.backup.party_id.as_str(), g.by_seat.as_deref()), (ann.party_id.as_str(), Some(seat_id.as_str())));
    // It can't end a seat it gave, nor confirm one.
    assert_eq!(post(&s, &format!("/app/v1/agent-seats/{given}/end"), &key, serde_json::json!({})).await.0, StatusCode::FORBIDDEN);

    // One human lead ends the agent co-lead alone, by their own act: not through their assistant.
    let bea_agent = mint_agent_link(&link_key_or_create(&s.paths.root).unwrap(), &bea.party_id, 0, Utc::now());
    assert_eq!(post(&s, &format!("/app/v1/agent-seats/{seat_id}/end"), &bea_agent, serde_json::json!({})).await.0, StatusCode::FORBIDDEN);
    let (st, v) = post(&s, &format!("/app/v1/agent-seats/{seat_id}/end"), &as_bea, serde_json::json!({})).await;
    assert_eq!(st, StatusCode::OK, "{v}");
    assert_eq!(get(&s, "/app/v1/agent-seat", &key).await.0, StatusCode::UNAUTHORIZED);
    let _ = core;
}

/// The term ends by itself: the sweep records it, and the key stops.
#[tokio::test]
async fn the_term_ends_by_itself() {
    let (_dir, s) = fresh_rest_state(None).await;
    let (ann, bea) = (contact(&s, "Ann").await, contact(&s, "Bea").await);
    set(&s, "Core", &[&ann], &[&bea], true).await;
    let as_ann = link(&s, &ann);
    let (st, v) = post(&s, "/app/v1/agent-seats", &as_ann, grant(serde_json::json!({ "kind": "intake" }), "Mail bot", &day(3), None)).await;
    assert_eq!(st, StatusCode::OK, "{v}");
    let (seat_id, key) = (v["seat_id"].as_str().unwrap().to_string(), v["agent_key"].as_str().unwrap().to_string());
    assert_eq!(get(&s, "/app/v1/agent-seat", &key).await.1["agent_seat"]["role_name"], "Intake (the chapter's email)");
    let out = { let _l = COMMITMENT_LOCK.lock().await; settle(&s, Utc::now() + chrono::Duration::days(4)).await.unwrap() };
    assert_eq!(out.seats_ended, 1);
    let st = state_of(&s);
    assert_eq!(st.chapter.agent_seats[&seat_id].ended.as_ref().map(|e| e.how), Some(SeatEnd::TermEnded));
    assert_eq!(get(&s, "/app/v1/agent-seat", &key).await.0, StatusCode::UNAUTHORIZED);
    // Ended seats are still on the record, on request.
    let (_, all) = get(&s, "/app/v1/agent-seats?all=1", &as_ann).await;
    assert_eq!(all["seats"][0]["state"], "ended");
    assert_eq!(get(&s, "/app/v1/agent-seats", &as_ann).await.1["seats"].as_array().unwrap().len(), 0);
}

/// At the MCP door an agent in a seat is offered its role's tools, and member_me says its seat.
#[tokio::test]
async fn at_the_mcp_door_an_agent_gets_its_roles_tools() {
    let (_dir, s) = fresh_rest_state(None).await;
    let (ann, bea, pat, quinn) = (contact(&s, "Ann").await, contact(&s, "Bea").await, contact(&s, "Pat").await, contact(&s, "Quinn").await);
    set(&s, "Core", &[&ann], &[&bea], true).await;
    let partners = set(&s, "Partnerships", &[&pat], &[&quinn], false).await;
    // Pat leads Partnerships, so the seat's backup could do a lead's acts; the seat can't.
    let (_, v) = post(&s, "/app/v1/agent-seats", &link(&s, &pat), grant(member_of(&partners), "Helper", &day(30), None)).await;
    let key = v["agent_key"].as_str().unwrap().to_string();
    let rpc = |method: &str, params: serde_json::Value| serde_json::json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params });
    let (st, v) = post(&s, "/mcp", &key, rpc("tools/list", serde_json::json!({}))).await;
    assert_eq!(st, StatusCode::OK, "{v}");
    let names: Vec<&str> = v["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert!(names.contains(&"member_need_offer") && names.contains(&"member_me"), "{names:?}");
    assert!(!names.contains(&"lead_goal_set") && !names.contains(&"member_waiting"), "{names:?}");
    let (_, v) = post(&s, "/mcp", &key, rpc("tools/call", serde_json::json!({ "name": "member_me", "arguments": {} }))).await;
    assert_eq!(v["result"]["structuredContent"]["agent_seat"]["role_name"], "Partnerships", "{v}");
}
