//! The MCP door (`hub/docs/PRD_CHAPTER_LEADS_ASKS.md` §4.8): the hub's general MCP endpoint.
//!
//! One endpoint, `POST /mcp`, speaking the Model Context Protocol over Streamable HTTP. A
//! person hands their own agent the chapter by giving it an **agent link**; a hosted assistant
//! signs in through the sign-in tool instead. Either way the agent acts as that person, on
//! evidence the hub weighs for what it is (§3.2): an agent link is `agent_link`, and the
//! agent's acts stay distinct from the person's own.
//!
//! **Routing is by role, by law.** On every call the hub reads who the caller is and what they
//! showed, and offers the tools of the roles they hold: a visitor's, a chapter person's, a
//! lead's. A tool the chapter's law denies on that evidence isn't listed. A tool the law sends
//! to a second person is listed as waiting for a person.
//!
//! **Every tool is one route of the client contract** (`/app/v1`), called in-process with the
//! caller's own credential. So an agent can do exactly what a client can, with the same checks,
//! the same record, and the same three answers: recorded, waiting, refused.
//!
//! **An agent never sends a message to other people alone**, and can't be the second hand that
//! confirms a waiting act. Both are refused below this module, in the evidence gate. For the
//! same reason an assistant can't plan an event or add a milestone: each puts other people on
//! jobs and mails them. Those two tools aren't offered, and the contract refuses them.
//!
//! **Everyone at this door is an agent.** A hosted assistant reaches it with a session from the
//! sign-in tool, not an agent link, and a person can paste their own link into a client. The
//! door is an agent's door by definition, so whatever arrives is weighed as `agent_link`: the
//! record, the rules above and what people are told all say "assistant".
//!
//! **Listing is a forecast; the call decides.** To list, the law is asked about a tool's act
//! with only the action, the caller and their evidence filled in. A norm that keys on the
//! committee or on the act's content can answer differently when the real act arrives. The
//! call is always judged in full, so the worst case is a listed tool that then waits or is
//! refused, never the reverse being acted on.
//!
//! Protocol notes. The current revision of the specification (2026-07-28) is stateless: no
//! `initialize`, no sessions, and every request names its protocol version. Clients built on
//! earlier revisions send `initialize` first. This door answers both: it keeps no session
//! either way, so `initialize` is answered and then nothing depends on it.

use super::*;
use serde_json::{json, Value};

/// The revisions this door answers. The first is what it offers a client that asks for one it
/// doesn't know.
const REVISIONS: [&str; 4] = ["2025-11-25", "2026-07-28", "2025-06-18", "2025-03-26"];
const STATELESS: &str = "2026-07-28";
const AGENT_LABEL: &[u8] = b"web4-hub agent link v1\n";
pub(crate) const AGENT_LINK_TTL_DAYS: i64 = 30;

// JSON-RPC and MCP error codes.
const PARSE_ERROR: i64 = -32700;
const INVALID_REQUEST: i64 = -32600;
const METHOD_NOT_FOUND: i64 = -32601;
const INVALID_PARAMS: i64 = -32602;
const HEADER_MISMATCH: i64 = -32020;
const UNSUPPORTED_VERSION: i64 = -32022;

/// Mint an agent link for a person: what they paste into their own agent.
pub(crate) fn mint_agent_link(key: &[u8; 32], party_id: &str, epoch: u64, now: DateTime<Utc>) -> String {
    mint_token(AGENT_LABEL, key, &[party_id, &epoch.to_string()], now + chrono::Duration::days(AGENT_LINK_TTL_DAYS))
}

/// Read an agent link: the person it acts for, and the epoch it was minted in.
pub(crate) fn read_agent_link(key: &[u8; 32], token: &str, now: DateTime<Utc>) -> Result<(String, u64), LinkError> {
    let (f, _) = read_token(AGENT_LABEL, key, token, 2, now)?;
    Ok((f[0].clone(), f[1].parse().map_err(|_| LinkError::Invalid)?))
}

/// One tool: its name, the role it belongs to, what it does, its input schema, and whether it
/// changes anything.
struct Tool {
    name: &'static str,
    role: Role,
    title: &'static str,
    description: &'static str,
    input: Value,
    writes: bool,
    /// The record's name for the act, when the chapter's law is asked about it before listing.
    action: Option<&'static str>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Role {
    Visitor,
    Member,
    Lead,
}

impl Role {
    fn word(self) -> &'static str {
        match self {
            Role::Visitor => "visitor",
            Role::Member => "member",
            Role::Lead => "lead",
        }
    }
}

fn obj(required: &[&str], props: Value) -> Value {
    json!({ "type": "object", "properties": props, "required": required, "additionalProperties": false })
}

fn tools() -> Vec<Tool> {
    let s = || json!({ "type": "string" });
    let none = || obj(&[], json!({}));
    let read = |name, role, title, description, input| Tool { name, role, title, description, input, writes: false, action: None };
    let write = |name, role, title, description, input, action| Tool { name, role, title, description, input, writes: true, action };
    vec![
        read("visitor_chapter", Role::Visitor, "The chapter",
            "The public chapter: what it is, upcoming and recent events, committees, what it has written up.", none()),
        write("visitor_join", Role::Visitor, "Ask to hear from the chapter",
            "Ask to hear from the chapter by email. Nothing is kept until the address confirms; the answer is the same whether or not the address is known or waiting.",
            obj(&["name", "address"], json!({ "name": s(), "address": s(), "announcements": { "type": "boolean" },
                "recaps": { "type": "boolean" }, "committees": { "type": "array", "items": s() } })), None),
        read("member_me", Role::Member, "Who I act for", "Who the hub takes the caller to be, their roles, what they showed, and what needs them.", none()),
        read("member_committees", Role::Member, "Committees", "Every committee: its goal, its people, its milestones, its needs, and what is late.", none()),
        read("member_events", Role::Member, "Events", "The chapter's events and how far along each is.", none()),
        read("member_event", Role::Member, "One event", "Where one event stands: every item with its owner, backup, date and state.",
            obj(&["event_id"], json!({ "event_id": s() }))),
        read("member_jobs", Role::Member, "Jobs", "Jobs with people, dates and state. Narrow with mine, committee or event.",
            obj(&[], json!({ "mine": { "type": "boolean" }, "committee": s(), "event": s(), "all": { "type": "boolean" } }))),
        read("member_people", Role::Member, "People", "Who is in the chapter and on which committees. Names only.", none()),
        read("member_waiting", Role::Member, "Waiting for a second person", "What is waiting for a second person: what the caller asked for, and what they can confirm themselves.", none()),
        write("member_job_answer", Role::Member, "Answer a job",
            "Say where one of the caller's jobs stands: ack, update, done, stuck, handoff or take; or skip a job whose \
            step is skippable, with an optional reason.",
            obj(&["job_id", "act"], json!({ "job_id": s(), "act": { "type": "string", "enum": ["ack", "update", "done", "stuck", "handoff", "take", "skip"] },
                "reason": { "type": "string", "maxLength": hub_lib::commitments::MAX_SKIP_REASON } })), None),
        write("member_need_offer", Role::Member, "Offer to help", "Say \"I can help\" on a committee's need. It assigns nothing; the committee's leads are told.",
            obj(&["need_id"], json!({ "need_id": s() })), Some("committee_need_offered")),
        write("lead_goal_set", Role::Lead, "Set a committee's goal", "Set a committee's goal for a quarter (the current one unless period is given, like 2027-Q1).",
            obj(&["committee_id", "goal"], json!({ "committee_id": s(), "goal": s(), "period": s() })), Some("committee_plan_set")),
        write("lead_milestone_add", Role::Lead, "Add a milestone", "Add a milestone to a committee's plan: a job with an owner, a backup and a date (YYYY-MM-DD).",
            obj(&["committee_id", "title", "date", "owner", "backup"], json!({ "committee_id": s(), "title": s(), "date": s(), "owner": s(), "backup": s() })), None),
        write("lead_need_post", Role::Lead, "Post a need", "Ask the chapter (or, with public, anyone) for something a committee needs.",
            obj(&["committee_id", "text"], json!({ "committee_id": s(), "text": s(), "public": { "type": "boolean" } })), Some("committee_need_posted")),
        write("lead_need_close", Role::Lead, "Close a need", "Close a need as filled or withdrawn.",
            obj(&["need_id", "outcome"], json!({ "need_id": s(), "outcome": { "type": "string", "enum": ["filled", "withdrawn"] } })), Some("committee_need_closed")),
        write("lead_event_plan", Role::Lead, "Plan an event", "Plan an event for a committee the caller leads. The chapter's checklist becomes its items: every step that isn't optional.",
            obj(&["title", "date", "committee_id", "owner", "backup"], json!({ "title": s(), "date": s(), "time": s(), "committee_id": s(), "owner": s(), "backup": s() })), None),
        write("lead_event_list", Role::Lead, "List an event publicly", "Put an event on the chapter's front door with its public details, or take it off (listed: false).",
            obj(&["event_id"], json!({ "event_id": s(), "listed": { "type": "boolean" }, "summary": s(), "place": s(), "address": s(), "url": s(), "image_url": s() })), None),
        write("lead_recap_publish", Role::Lead, "Publish a recap", "Publish the public account of an event that is over, or take it down (published: false).",
            obj(&["event_id"], json!({ "event_id": s(), "published": { "type": "boolean" }, "text": s(), "attended": s() })), None),
        write("lead_broadcast", Role::Lead, "Send to the chapter's list", "Send an event's announcement, its published recap, or (kind: correction) its changed details to everyone who asked for that news.",
            obj(&["event_id"], json!({ "event_id": s(), "kind": { "type": "string", "enum": ["announcement", "recap", "correction"] } })), Some("chapter_broadcast_sent")),
        write("lead_waiting_discard", Role::Lead, "Discard something waiting", "Discard something that is waiting for a second person.",
            obj(&["proposal_id"], json!({ "proposal_id": s() })), None),
    ]
}

/// The roles a caller holds: every caller is a visitor; a chapter person is a member; someone
/// who leads a committee, or the chapter, is a lead.
fn roles_of(state: &HubState, caller: &Caller) -> Vec<Role> {
    let mut roles = vec![Role::Visitor];
    if let Some(me) = caller.viewer.party() {
        roles.push(Role::Member);
        if is_chapter_lead(state, me) || state.chapter.live_committees().any(|k| is_lead_of(state, k, me)) {
            roles.push(Role::Lead);
        }
    }
    roles
}

/// What the chapter's law says about an act by name, on the caller's evidence: asked with an
/// event that carries only the action, the caller and how they arrived, which is all a norm on
/// evidence looks at.
async fn law_on(s: &RestState, tool: &Tool, me: &str, ev: Evidence) -> LawSays {
    let Some(action) = tool.action else { return LawSays::Allow };
    let none = None;
    let probe = match action {
        "committee_plan_set" => HubEvent::CommitteePlanSet { committee_id: String::new(), period: String::new(), goal: String::new(),
            by: me.to_string(), via: ev.via, link_digest: None, proposal_id: none.clone(), confirmed_by: none.clone(), confirmed_via: None },
        "committee_need_posted" => HubEvent::CommitteeNeedPosted { need_id: String::new(), committee_id: String::new(), text: String::new(),
            public: false, by: me.to_string(), via: ev.via, link_digest: None, proposal_id: none.clone(), confirmed_by: none.clone(), confirmed_via: None },
        "committee_need_closed" => HubEvent::CommitteeNeedClosed { need_id: String::new(), outcome: hub_lib::chapter::NeedOutcome::Filled,
            by: me.to_string(), via: ev.via, link_digest: None, proposal_id: none.clone(), confirmed_by: none.clone(), confirmed_via: None },
        "committee_need_offered" => HubEvent::CommitteeNeedOffered { need_id: String::new(), by: me.to_string(), via: ev.via, link_digest: None },
        "chapter_broadcast_sent" => HubEvent::ChapterBroadcastSent { broadcast_id: String::new(),
            broadcast_kind: hub_lib::chapter::BroadcastKind::Announcement, event_id: String::new(), content_sha256: String::new(),
            audience_count: 0, by: me.to_string(), via: ev.via, link_digest: None, proposal_id: none.clone(),
            confirmed_by: none.clone(), confirmed_via: None },
        // An action this function doesn't know isn't judged as some other act: it is listed
        // plainly, and the call is judged in full.
        _ => return LawSays::Allow,
    };
    let role = if tool.role == Role::Lead { LEAD_ROLE } else { PERSON_ROLE };
    evidence_law_says(s, role, &probe, ev).await.unwrap_or(LawSays::Allow)
}

/// Tools that put other people on jobs, and so mail them.
const ASSIGNS_PEOPLE: [&str; 2] = ["lead_event_plan", "lead_milestone_add"];

/// The tools this caller is offered, as `tools/list` returns them.
async fn tools_for(s: &RestState, state: &HubState, caller: &Caller) -> Vec<Value> {
    let roles = roles_of(state, caller);
    let mut out = Vec::new();
    for t in tools() {
        // A signed-in caller's own tools replace the visitor's "join": they are already known.
        if !roles.contains(&t.role) || (t.name == "visitor_join" && roles.len() > 1) {
            continue;
        }
        // An agent isn't offered what it can't do alone (not_an_assistant_alone). Every caller
        // at this door is weighed as an agent.
        if caller.evidence.is_some_and(|e| e.via == AckVia::AgentLink) && ASSIGNS_PEOPLE.contains(&t.name) {
            continue;
        }
        // An agent in a seat is offered its role's tools, not its backup's: no lead's tools from a
        // seat that doesn't lead, and nothing that is the backup's own (`agent_seats`).
        if let Some(seat) = caller.seat.as_deref().and_then(|id| state.chapter.agent_seats.get(id)) {
            use hub_lib::agent_seats::SeatRole;
            let leads = matches!(seat.role, SeatRole::ChapterLead | SeatRole::CommitteeLead { .. });
            if SEAT_NEVER.contains(&t.name) || (t.role == Role::Lead && !leads) {
                continue;
            }
        }
        let mut description = format!("[{}] {}", t.role.word(), t.description);
        if let (Some(me), Some(ev)) = (caller.viewer.party(), caller.evidence) {
            match law_on(s, &t, me, ev).await {
                LawSays::Deny(_) => continue,
                LawSays::Escalate(_) => description.push_str(" This waits for a person to confirm it: it is not done when you call it."),
                LawSays::Allow => {}
            }
        }
        out.push(json!({
            "name": t.name, "title": t.title, "description": description, "inputSchema": t.input,
            "annotations": { "readOnlyHint": !t.writes, "destructiveHint": false, "openWorldHint": false },
        }));
    }
    out
}

/// Tools an agent in a seat is never offered: they are its backup's own business.
const SEAT_NEVER: [&str; 2] = ["member_waiting", "lead_waiting_discard"];

fn auth_headers(headers: &axum::http::HeaderMap) -> axum::http::HeaderMap {
    let mut h = axum::http::HeaderMap::new();
    // The contract weighs this call as an agent's: it came through the agent's door.
    h.insert(AGENT_DOOR, axum::http::HeaderValue::from_static("1"));
    if let Some(v) = headers.get(axum::http::header::AUTHORIZATION) {
        h.insert(axum::http::header::AUTHORIZATION, v.clone());
    }
    h
}

async fn body_of(r: axum::response::Response) -> (StatusCode, Value) {
    let status = r.status();
    let bytes = axum::body::to_bytes(r.into_body(), 4 << 20).await.unwrap_or_default();
    (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

fn from_args<T: serde::de::DeserializeOwned>(v: Value) -> Result<T, String> {
    serde_json::from_value(v).map_err(|e| format!("those arguments didn't read: {e}"))
}

fn arg(args: &Value, k: &str) -> Result<String, String> {
    args.get(k).and_then(Value::as_str).map(str::to_string).ok_or_else(|| format!("{k} is needed"))
}

/// Without some keys: the ones that went into the path.
fn without(mut args: Value, keys: &[&str]) -> Value {
    if let Some(o) = args.as_object_mut() {
        for k in keys {
            o.remove(*k);
        }
    }
    args
}

/// Call one tool: the contract's own route, in-process, with the caller's own credential.
async fn call(s: &RestState, peer: SocketAddr, h: axum::http::HeaderMap, name: &str, args: Value) -> Result<(StatusCode, Value), String> {
    let st = || State(s.clone());
    let read = |r: Result<axum::response::Response, ApiError>| async move {
        match r {
            Ok(resp) => body_of(resp).await,
            Err(e) => { let (status, message) = e.into_parts(); (status, json!({ "result": "refused", "error": message })) }
        }
    };
    Ok(match name {
        "visitor_chapter" => read(app_chapter(st(), h).await).await,
        "visitor_join" => body_of(app_join(st(), ConnectInfo(peer), h, Json(from_args(args)?)).await).await,
        "member_me" => read(app_me(st(), h).await).await,
        "member_committees" => read(app_committees(st(), h).await).await,
        "member_events" => read(app_events(st(), h).await).await,
        "member_event" => read(app_event(st(), Path(arg(&args, "event_id")?), h).await).await,
        "member_people" => read(app_people(st(), h).await).await,
        "member_waiting" => read(app_proposals(st(), h).await).await,
        "member_jobs" => {
            let flag = |k: &str| args.get(k).and_then(Value::as_bool).unwrap_or(false).then(|| "1".to_string());
            let q = JobsQuery { mine: flag("mine"), all: flag("all"),
                committee: args.get("committee").and_then(Value::as_str).map(str::to_string),
                event: args.get("event").and_then(Value::as_str).map(str::to_string), from: None, to: None };
            read(app_jobs(st(), axum::extract::Query(q), h).await).await
        }
        "member_job_answer" => {
            let body = match args.get("reason").and_then(Value::as_str) {
                Some(r) => axum::body::Bytes::from(json!({ "reason": r }).to_string()),
                None => axum::body::Bytes::new(),
            };
            body_of(app_job_act(st(), Path((arg(&args, "job_id")?, arg(&args, "act")?)), h, body).await).await
        }
        "member_need_offer" => body_of(app_need_offer(st(), Path(arg(&args, "need_id")?), h).await).await,
        "lead_goal_set" => body_of(app_plan_set(st(), Path(arg(&args, "committee_id")?), h,
            Json(from_args(without(args, &["committee_id"]))?)).await).await,
        "lead_milestone_add" => body_of(app_milestone_add(st(), Path(arg(&args, "committee_id")?), h,
            Json(from_args(without(args, &["committee_id"]))?)).await).await,
        "lead_need_post" => body_of(app_need_post(st(), Path(arg(&args, "committee_id")?), h,
            Json(from_args(without(args, &["committee_id"]))?)).await).await,
        "lead_need_close" => body_of(app_need_close(st(), Path(arg(&args, "need_id")?), h,
            Json(from_args(without(args, &["need_id"]))?)).await).await,
        "lead_event_plan" => body_of(app_event_plan(st(), h, Json(from_args(args)?)).await).await,
        "lead_event_list" => body_of(app_event_list(st(), Path(arg(&args, "event_id")?), h,
            Json(from_args(without(args, &["event_id"]))?)).await).await,
        "lead_recap_publish" => body_of(app_event_recap(st(), Path(arg(&args, "event_id")?), h,
            Json(from_args(without(args, &["event_id"]))?)).await).await,
        "lead_broadcast" => body_of(app_event_broadcast(st(), Path(arg(&args, "event_id")?), h,
            Json(from_args(without(args, &["event_id"]))?)).await).await,
        "lead_waiting_discard" => body_of(app_proposal_act(st(), Path((arg(&args, "proposal_id")?, "discard".to_string())), h).await).await,
        _ => return Err(String::new()),
    })
}

fn rpc_result(id: &Value, result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

fn rpc_error(id: &Value, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

fn answer(status: StatusCode, body: Value) -> axum::response::Response {
    use axum::response::IntoResponse;
    (status, [(axum::http::header::CACHE_CONTROL, "no-store")], Json(body)).into_response()
}

fn public_base() -> String {
    std::env::var("HUB_PUBLIC_BASE_URL").unwrap_or_default().trim_end_matches('/').to_string()
}

const INSTRUCTIONS: &str = "This is a chapter's governance hub. You act for one person, with what they showed the hub. \
    Call member_me first to see who that is and what needs them. If you signed in with an agent seat's key, member_me \
    says which role you are in instead: you act there only, backed by a person, and each act is recorded as yours. Every tool does what that person can do from their own \
    chapter page, and each change is recorded as done through an agent. A write answers recorded, waiting or refused: \
    waiting means a person still has to confirm it, so tell them it isn't done. You can't send a message to other people \
    on your own, and you can't confirm something that is waiting.";

/// `POST /mcp`: the hub's general MCP endpoint.
///
/// surface: mcp door   act: none of its own; each tool is one contract route, with that route's audit
/// S: each tool's own   R: n/a [construct: public listener]
/// W: pass [construct: caller_of on the same Authorization header, per call; an agent link is weighed as
///    agent_link, so the evidence gate keeps it from messaging others alone or confirming a waiting act]
/// O: pass [construct: the tool is listed for this caller before it is called; each route checks before it records]
/// A: pass [construct: acts carry via=agent_link or session]   V: present [construct: each route's own]
/// verdict: PASS
pub(crate) async fn mcp_post(
    State(s): State<RestState>, ConnectInfo(peer): ConnectInfo<SocketAddr>, headers: axum::http::HeaderMap, body: axum::body::Bytes,
) -> axum::response::Response {
    use axum::http::header;
    // Whoever comes through this door is an agent, whatever credential it holds (caller_of).
    let mut headers = headers;
    headers.insert(AGENT_DOOR, axum::http::HeaderValue::from_static("1"));
    // A browser page may drive this door only from a registered client's origin.
    if let Some(origin) = headers.get(header::ORIGIN).and_then(|v| v.to_str().ok()) {
        let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
        if origin != public_base() && !state.chapter.origin_allowed(origin) {
            return answer(StatusCode::FORBIDDEN, rpc_error(&Value::Null, INVALID_REQUEST, "that origin isn't registered with this chapter"));
        }
    }
    let Ok(msg) = serde_json::from_slice::<Value>(&body) else {
        return answer(StatusCode::BAD_REQUEST, rpc_error(&Value::Null, PARSE_ERROR, "that isn't JSON"));
    };
    let Some(method) = msg.get("method").and_then(Value::as_str).filter(|_| msg.is_object() && msg["jsonrpc"] == "2.0") else {
        return answer(StatusCode::BAD_REQUEST, rpc_error(&Value::Null, INVALID_REQUEST, "send one JSON-RPC 2.0 request or notification"));
    };
    let version = headers.get("mcp-protocol-version").and_then(|v| v.to_str().ok());
    let id = msg.get("id").cloned().filter(|i| !i.is_null());
    // A notification asks for nothing back.
    let Some(id) = id else { return axum::response::IntoResponse::into_response(StatusCode::ACCEPTED) };
    if let Some(v) = version.filter(|v| !REVISIONS.contains(v)) {
        return answer(StatusCode::BAD_REQUEST, json!({ "jsonrpc": "2.0", "id": id, "error": { "code": UNSUPPORTED_VERSION,
            "message": format!("this hub doesn't speak MCP revision {v}"), "data": { "supported": REVISIONS, "requested": v } } }));
    }
    // The stateless revision repeats the method in a header, so a proxy can route without reading the body.
    if let Some(h) = headers.get("mcp-method").and_then(|v| v.to_str().ok()) {
        if h != method {
            return answer(StatusCode::BAD_REQUEST, rpc_error(&id, HEADER_MISMATCH, "the Mcp-Method header and the request body disagree"));
        }
    }
    let stateless = version == Some(STATELESS);
    let complete = |mut result: Value| {
        if stateless {
            result["resultType"] = json!("complete");
        }
        result
    };
    let params = msg.get("params").cloned().unwrap_or(json!({}));
    match method {
        "initialize" => {
            let asked = params.get("protocolVersion").and_then(Value::as_str).unwrap_or("");
            let speak = if REVISIONS.contains(&asked) { asked } else { REVISIONS[0] };
            answer(StatusCode::OK, rpc_result(&id, json!({
                "protocolVersion": speak,
                "capabilities": { "tools": { "listChanged": false } },
                "serverInfo": { "name": "chapter-hub", "title": s.hub_name, "version": env!("CARGO_PKG_VERSION") },
                "instructions": INSTRUCTIONS,
            })))
        }
        "ping" => answer(StatusCode::OK, rpc_result(&id, complete(json!({})))),
        "tools/list" | "tools/call" => {
            let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
            let caller = match caller_of(&s, &state, &headers) {
                Ok(c) => c,
                Err(e) => {
                    // A credential the hub can't accept: say where a client finds out how to get one.
                    let (_, message) = e.into_parts();
                    let mut r = answer(StatusCode::UNAUTHORIZED, rpc_error(&id, INVALID_REQUEST, &message));
                    if let Ok(v) = format!("Bearer resource_metadata=\"{}/.well-known/oauth-protected-resource\"", public_base()).parse() {
                        r.headers_mut().insert(header::WWW_AUTHENTICATE, v);
                    }
                    return r;
                }
            };
            let offered = tools_for(&s, &state, &caller).await;
            if method == "tools/list" {
                return answer(StatusCode::OK, rpc_result(&id, complete(json!({ "tools": offered }))));
            }
            let name = params.get("name").and_then(Value::as_str).unwrap_or("");
            if !offered.iter().any(|t| t["name"] == name) {
                return answer(StatusCode::OK, rpc_error(&id, INVALID_PARAMS, &format!("Unknown tool: {name}")));
            }
            let args = params.get("arguments").cloned().filter(Value::is_object).unwrap_or(json!({}));
            match call(&s, peer, auth_headers(&headers), name, args).await {
                Ok((status, value)) => {
                    let refused = status.is_client_error() || status.is_server_error();
                    let text = serde_json::to_string_pretty(&value).unwrap_or_default();
                    let mut result = json!({ "content": [{ "type": "text", "text": text }], "isError": refused });
                    // Structured content is an object; a list rides under a key.
                    result["structuredContent"] = if value.is_object() { value } else { json!({ "items": value }) };
                    answer(StatusCode::OK, rpc_result(&id, complete(result)))
                }
                Err(why) if why.is_empty() => answer(StatusCode::OK, rpc_error(&id, INVALID_PARAMS, &format!("Unknown tool: {name}"))),
                Err(why) => answer(StatusCode::OK, rpc_result(&id, complete(json!({
                    "content": [{ "type": "text", "text": why }], "isError": true })))),
            }
        }
        _ => answer(if stateless { StatusCode::NOT_FOUND } else { StatusCode::OK },
            rpc_error(&id, METHOD_NOT_FOUND, &format!("this hub has no {method}"))),
    }
}

/// `GET` and `DELETE /mcp`: this door offers no stream and keeps no session.
pub(crate) async fn mcp_other() -> axum::response::Response {
    use axum::response::IntoResponse;
    (StatusCode::METHOD_NOT_ALLOWED, [(axum::http::header::ALLOW, "POST")]).into_response()
}

/// `GET /.well-known/oauth-protected-resource`: where a client learns which authorization
/// server issues what this door accepts (RFC 9728): the hub's own sign-in tool.
pub(crate) async fn mcp_resource_metadata() -> axum::response::Response {
    let base = public_base();
    answer(StatusCode::OK, json!({
        "resource": format!("{base}/mcp"),
        "authorization_servers": [base],
        "bearer_methods_supported": ["header"],
    }))
}

/// `POST /h/:token/agent`: a person mints an agent link for their own agent. The page shows it
/// once, with where to point the agent.
///
/// surface: agent link   act: mint a credential that lets one's own agent act as agent_link
/// S: low/reversible [construct: 30 days; "Sign out of every app" voids it; every act it makes is
///    recorded as an agent's and weighed below the person's own]
/// R: n/a   W: pass [construct: the person's own chapter link; only for themselves]
/// O: n/a [construct: minting writes nothing]   A: n/a until it acts [construct: acts carry via=agent_link]
/// V: present [construct: party_credentials_voided; the evidence gate's agent rules]
/// verdict: PASS
pub(crate) async fn home_agent_link(State(s): State<RestState>, Path(token): Path<String>) -> axum::response::Response {
    let claim = match verified_home(&s, &token).await {
        Ok(c) => c,
        Err(page) => return page,
    };
    let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
    let me = state.invites.canonical_id(&claim.party_id);
    if !knows(&state, &me) {
        return form_page(StatusCode::FORBIDDEN, "Not on a committee", &claim.token, "You're not on a committee right now.");
    }
    let now = Utc::now();
    let link = mint_agent_link(&claim.key, &me, state.chapter.epoch(&me), now);
    let base = public_base();
    link_page_response(StatusCode::OK, "Your agent's link", &format!(
        "<p><a href=\"/h/{t}\">← Your chapter page</a></p><h1>A link for your own AI assistant</h1>\
         <p>Give your assistant these two things. It can then read the chapter as you do and do what you can do. \
         Everything it does is recorded as done by your assistant, not by you.</p>\
         <h2>Where</h2><pre>{base}/mcp</pre>\
         <h2>The key</h2><pre>{link}</pre>\
         <p class=\"muted\">It's an MCP server over HTTP. The key goes in an Authorization header, as a bearer token. \
         In Claude Code: <code>claude mcp add --transport http chapter {base}/mcp --header \"Authorization: Bearer &lt;the key&gt;\"</code></p>\
         <h2>What to know</h2><ul>\
         <li>It works for {AGENT_LINK_TTL_DAYS} days. This page won't show it again; make a new one any time.</li>\
         <li>Your assistant can't send messages to other people on its own, and can't confirm something that is waiting for a second lead.</li>\
         <li>To cut it off, press \"Sign out of every app\" on your chapter page.</li></ul>",
        t = esc(&claim.token), base = esc(&base), link = esc(&link)))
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

    fn peer() -> ConnectInfo<SocketAddr> {
        ConnectInfo("127.0.0.1:9".parse().unwrap())
    }

    fn headers(token: Option<&str>, extra: &[(&'static str, &str)]) -> axum::http::HeaderMap {
        let mut h = axum::http::HeaderMap::new();
        if let Some(t) = token {
            h.insert(axum::http::header::AUTHORIZATION, format!("Bearer {t}").parse().unwrap());
        }
        for (k, v) in extra {
            h.insert(*k, v.parse().unwrap());
        }
        h
    }

    async fn rpc(s: &RestState, h: axum::http::HeaderMap, body: Value) -> (StatusCode, Value) {
        let r = mcp_post(State(s.clone()), peer(), h, axum::body::Bytes::from(body.to_string())).await;
        let status = r.status();
        let bytes = axum::body::to_bytes(r.into_body(), 4 << 20).await.unwrap();
        (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
    }

    fn req(id: u64, method: &str, params: Value) -> Value {
        json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params })
    }

    async fn names(s: &RestState, token: Option<&str>) -> Vec<String> {
        let (_, v) = rpc(s, headers(token, &[]), req(1, "tools/list", json!({}))).await;
        v["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap().to_string()).collect()
    }

    async fn tool(s: &RestState, token: &str, name: &str, args: Value) -> Value {
        let (status, v) = rpc(s, headers(Some(token), &[]), req(7, "tools/call", json!({ "name": name, "arguments": args }))).await;
        assert_eq!(status, StatusCode::OK, "{v}");
        v["result"].clone()
    }

    /// Slice 9's done-when: a lead's agent, given an agent link, reads the committee's plan and
    /// posts a need; its attempt to broadcast waits for a person.
    #[tokio::test]
    async fn a_lead_s_agent_reads_the_plan_posts_a_need_and_its_broadcast_waits_for_a_person() {
        let (_dir, s) = fresh_rest_state(None).await;
        let (nat, yem, pat, quinn) = (contact(&s, "Natalie Lead").await, contact(&s, "Yemaya Co").await,
            contact(&s, "Pat Partner").await, contact(&s, "Quinn Q").await);
        committee(&s, "Chapter leads", vec![nat.clone(), yem.clone()], vec![], true).await;
        let partners = committee(&s, "Partnerships", vec![pat.clone()], vec![quinn.clone()], false).await;
        let key = { let _serial = COMMITMENT_LOCK.lock().await; link_key_or_create(&s.paths.root).unwrap() };
        let now = Utc::now();
        {
            let _serial = COMMITMENT_LOCK.lock().await;
            set_plan(&s, &partners, &current_period(now), "Two venues signed for spring", &pat.party_id, AckVia::Link, None).await.unwrap();
        }
        let pat_agent = mint_agent_link(&key, &pat.party_id, 0, now);
        let quinn_agent = mint_agent_link(&key, &quinn.party_id, 0, now);

        // Routing by role: a visitor, a member and a lead are offered different tools.
        let visitor = names(&s, None).await;
        assert_eq!(visitor, ["visitor_chapter", "visitor_join"]);
        let member = names(&s, Some(&quinn_agent)).await;
        assert!(member.contains(&"member_me".to_string()) && member.contains(&"member_job_answer".to_string()));
        assert!(!member.iter().any(|n| n.starts_with("lead_")), "a member is offered no lead's tool: {member:?}");
        assert!(!member.contains(&"visitor_join".to_string()));
        let lead = names(&s, Some(&pat_agent)).await;
        assert!(lead.contains(&"lead_need_post".to_string()) && lead.contains(&"lead_broadcast".to_string()));
        // A tool that isn't offered can't be called, whatever its name.
        let (_, v) = rpc(&s, headers(Some(&quinn_agent), &[]), req(2, "tools/call", json!({ "name": "lead_need_post",
            "arguments": { "committee_id": partners, "text": "x" } }))).await;
        assert_eq!(v["error"]["code"], INVALID_PARAMS);
        assert!(state_of(&s).chapter.needs.is_empty());

        // The agent says who it acts for, and how the hub weighs it.
        let me = tool(&s, &pat_agent, "member_me", json!({})).await;
        assert_eq!(me["isError"], false);
        assert_eq!(me["structuredContent"]["person"]["name"], "Pat Partner");
        assert_eq!(me["structuredContent"]["evidence"], "agent_link");

        // It reads the committee's plan...
        let committees = tool(&s, &pat_agent, "member_committees", json!({})).await;
        let partnerships = committees["structuredContent"]["items"].as_array().unwrap().iter()
            .find(|k| k["name"] == "Partnerships").expect("partnerships").clone();
        assert_eq!(partnerships["goal"], "Two venues signed for spring");
        assert!(committees["content"][0]["text"].as_str().unwrap().contains("Two venues signed for spring"));

        // ...and posts a need, recorded as an agent's act.
        let posted = tool(&s, &pat_agent, "lead_need_post", json!({ "committee_id": partners, "text": "A venue for 60", "public": true })).await;
        assert_eq!((posted["isError"].as_bool(), posted["structuredContent"]["result"].as_str()), (Some(false), Some("recorded")), "{posted}");
        let state = state_of(&s);
        let need = state.chapter.needs.values().next().expect("the need");
        assert_eq!((need.text.as_str(), need.via, need.by.as_str()), ("A venue for 60", AckVia::AgentLink, pat.party_id.as_str()));

        // An assistant can't put other people on jobs by itself: planning an event or adding a
        // milestone mails each of them. Neither tool is offered to it, neither can be called, and
        // the contract refuses the same link directly. The person's own link is offered both.
        assert!(!lead.contains(&"lead_event_plan".to_string()) && !lead.contains(&"lead_milestone_add".to_string()), "{lead:?}");
        // The same holds for any credential used at this door: a person's own link pasted into
        // a client, or a session a hosted assistant signed in for, is an agent here.
        let pat_link = mint_home(&key, &pat.party_id, now);
        let own = names(&s, Some(&pat_link)).await;
        assert!(!own.contains(&"lead_event_plan".to_string()) && !own.contains(&"lead_milestone_add".to_string()), "{own:?}");
        let client_id = { let _serial = COMMITMENT_LOCK.lock().await;
            register_client(&s, ClientBody { name: "Hosted assistant".into(), redirect_uris: vec!["https://assistant.example/cb".into()], origins: vec![] })
                .await.unwrap()["client_id"].as_str().unwrap().to_string() };
        let pat_session = signin::testing::session_for(&key, &pat.party_id, &client_id, SignInBasis::Email, 0);
        let hosted = names(&s, Some(&pat_session)).await;
        assert!(hosted.contains(&"lead_need_post".to_string()) && !hosted.contains(&"lead_event_plan".to_string()), "{hosted:?}");
        let me = tool(&s, &pat_session, "member_me", json!({})).await;
        assert_eq!(me["structuredContent"]["evidence"], "agent_link", "a session at this door is an agent's: {me}");
        // Off this door, the person's own link plans as before (the contract, called directly).
        let state = state_of(&s);
        assert_eq!(caller_of(&s, &state, &headers(Some(&pat_link), &[])).unwrap().evidence, Some(Evidence::from(AckVia::Link)));
        assert_eq!(caller_of(&s, &state, &headers(Some(&pat_session), &[])).unwrap().evidence.map(|e| e.via), Some(AckVia::Session));
        let day = (now + chrono::Duration::days(30)).with_timezone(&chapter_offset()).format("%Y-%m-%d").to_string();
        let plan_args = json!({ "title": "An assistant's idea", "date": day, "committee_id": partners,
            "owner": quinn.party_id, "backup": pat.party_id });
        let (_, v) = rpc(&s, headers(Some(&pat_agent), &[]), req(20, "tools/call", json!({ "name": "lead_event_plan", "arguments": plan_args }))).await;
        assert_eq!(v["error"]["code"], INVALID_PARAMS, "{v}");
        let r = app_event_plan(State(s.clone()), headers(Some(&pat_agent), &[]), Json(serde_json::from_value(plan_args.clone()).unwrap())).await;
        assert_eq!(r.status(), StatusCode::FORBIDDEN);
        let r = app_milestone_add(State(s.clone()), Path(partners.clone()), headers(Some(&pat_agent), &[]),
            Json(serde_json::from_value(json!({ "title": "Venue booked", "date": day, "owner": quinn.party_id, "backup": pat.party_id })).unwrap())).await;
        assert_eq!(r.status(), StatusCode::FORBIDDEN);
        assert!(state_of(&s).chapter.events.is_empty(), "nothing was planned, so nobody is mailed");
        // What people are told matches the record: an assistant's act is the assistant's.
        assert_eq!(acted_as("Rowan", AckVia::AgentLink), "Rowan's assistant");
        assert_eq!(acted_as("Rowan", AckVia::Link), "Rowan");

        // A refusal comes back as a tool error with the reason, not as a protocol error.
        let refused = tool(&s, &quinn_agent, "member_job_answer", json!({ "job_id": "no-such-job", "act": "done" })).await;
        assert_eq!(refused["isError"], true);
        assert_eq!(refused["structuredContent"]["result"], "refused");

        // Its broadcast waits for a person, and nothing is mailed.
        {
            let _serial = COMMITMENT_LOCK.lock().await;
            let date = (now + chrono::Duration::days(40)).with_timezone(&chapter_offset()).format("%Y-%m-%d").to_string();
            let planned = plan_event(&s, PlanBody { title: "Winter demo night".into(), date, time: "18:00".into(),
                committee_id: partners.clone(), owner: quinn.party_id.clone(), backup: pat.party_id.clone(), items: None },
                &pat.party_id, AckVia::Link, None, false).await.unwrap();
            list_event(&s, planned["event_id"].as_str().unwrap(), &EventDetails::default(), &pat.party_id, AckVia::Link, None).await.unwrap();
        }
        let event_id = state_of(&s).chapter.events.keys().next().unwrap().clone();
        let listing = rpc(&s, headers(Some(&pat_agent), &[]), req(3, "tools/list", json!({}))).await.1;
        let broadcast = listing["result"]["tools"].as_array().unwrap().iter().find(|t| t["name"] == "lead_broadcast").unwrap().clone();
        assert!(broadcast["description"].as_str().unwrap().contains("waits for a person"), "{broadcast}");
        let sent = tool(&s, &pat_agent, "lead_broadcast", json!({ "event_id": event_id })).await;
        assert_eq!(sent["structuredContent"]["result"], "waiting", "{sent}");
        assert!(state_of(&s).chapter.broadcasts.is_empty());
        // The agent can see it waiting, and can't be the one to confirm it: there is no such tool.
        let waiting = tool(&s, &pat_agent, "member_waiting", json!({})).await;
        assert_eq!(waiting["structuredContent"]["items"].as_array().unwrap().len(), 1);
        assert!(!lead.iter().any(|n| n.contains("confirm")));
        // Another lead's agent can't confirm it either, even through the contract.
        let nat_agent = mint_agent_link(&key, &nat.party_id, 0, now);
        let pid = sent["structuredContent"]["proposal_id"].as_str().unwrap().to_string();
        let r = app_proposal_act(State(s.clone()), Path((pid.clone(), "confirm".into())), headers(Some(&nat_agent), &[])).await;
        assert!(r.status().is_client_error(), "an agent is never the second hand");
        // A person is.
        { let _serial = COMMITMENT_LOCK.lock().await; confirm_act(&s, &pid, &nat.party_id, AckVia::Link).await.expect("a person confirms"); }
        assert_eq!(state_of(&s).chapter.broadcasts.len(), 1);

        // A law that denies agents a tool takes it off their list.
        *s.law.write().await = Some(serde_yaml::from_str(
            "version: \"1.0.0\"\nnorms:\n  - id: NO-NEEDS-FROM-AGENTS\n    selector: r6.resource.evidence\n    operator: \"==\"\n    value: agent_link\n    decision: deny\n    priority: 90\n").unwrap());
        let under_law = names(&s, Some(&pat_agent)).await;
        assert!(!under_law.contains(&"lead_need_post".to_string()) && under_law.contains(&"member_me".to_string()));
        *s.law.write().await = None;

        // Signing out everywhere cuts the agent off.
        { let _serial = COMMITMENT_LOCK.lock().await; void_credentials(&s, &pat.party_id, AckVia::Link, None).await.unwrap(); }
        let (status, v) = rpc(&s, headers(Some(&pat_agent), &[]), req(9, "tools/list", json!({}))).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{v}");
    }

    #[tokio::test]
    async fn the_door_answers_both_shapes_of_the_protocol() {
        let (_dir, s) = fresh_rest_state(None).await;

        // The handshake of earlier revisions: the version asked for comes back when the door
        // speaks it, and one it speaks otherwise.
        let (st, v) = rpc(&s, headers(None, &[]), req(1, "initialize", json!({ "protocolVersion": "2025-06-18", "capabilities": {},
            "clientInfo": { "name": "t", "version": "0" } }))).await;
        assert_eq!(st, StatusCode::OK);
        assert_eq!(v["result"]["protocolVersion"], "2025-06-18");
        assert_eq!(v["result"]["capabilities"]["tools"]["listChanged"], false);
        assert!(v["result"]["serverInfo"]["name"].is_string() && v["result"]["instructions"].is_string());
        let (_, v) = rpc(&s, headers(None, &[]), req(1, "initialize", json!({ "protocolVersion": "1999-01-01" }))).await;
        assert_eq!(v["result"]["protocolVersion"], REVISIONS[0]);
        // A notification gets 202 and no body.
        let r = mcp_post(State(s.clone()), peer(), headers(None, &[]),
            axum::body::Bytes::from(json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }).to_string())).await;
        assert_eq!(r.status(), StatusCode::ACCEPTED);
        assert!(axum::body::to_bytes(r.into_body(), 1024).await.unwrap().is_empty());

        // The stateless revision: no handshake, the version and the method in headers.
        let h = |method: &'static str| headers(None, &[("mcp-protocol-version", STATELESS), ("mcp-method", method)]);
        let (st, v) = rpc(&s, h("tools/list"), req(2, "tools/list", json!({}))).await;
        assert_eq!((st, v["result"]["resultType"].as_str()), (StatusCode::OK, Some("complete")), "{v}");
        let tool = &v["result"]["tools"][0];
        assert_eq!(tool["inputSchema"]["type"], "object");
        assert_eq!(tool["inputSchema"]["additionalProperties"], false);
        let (_, v) = rpc(&s, h("tools/call"), req(3, "tools/call", json!({ "name": "visitor_chapter", "arguments": {}, "_meta": {} }))).await;
        assert_eq!(v["result"]["isError"], false);
        assert_eq!(v["result"]["content"][0]["type"], "text");
        assert!(v["result"]["structuredContent"]["name"].is_string());
        // The header and the body must agree; an unknown revision or method is refused by name.
        let (st, v) = rpc(&s, h("tools/list"), req(4, "tools/call", json!({}))).await;
        assert_eq!((st, v["error"]["code"].as_i64()), (StatusCode::BAD_REQUEST, Some(HEADER_MISMATCH)));
        let (st, v) = rpc(&s, headers(None, &[("mcp-protocol-version", "2030-01-01")]), req(5, "tools/list", json!({}))).await;
        assert_eq!((st, v["error"]["code"].as_i64()), (StatusCode::BAD_REQUEST, Some(UNSUPPORTED_VERSION)));
        let (st, v) = rpc(&s, h("resources/list"), req(6, "resources/list", json!({}))).await;
        assert_eq!((st, v["error"]["code"].as_i64()), (StatusCode::NOT_FOUND, Some(METHOD_NOT_FOUND)));
        let (_, v) = rpc(&s, headers(None, &[]), req(7, "tools/call", json!({ "name": "no_such_tool" }))).await;
        assert_eq!(v["error"]["code"], INVALID_PARAMS);

        // What isn't a request is refused as such; a batch is not one request.
        let r = mcp_post(State(s.clone()), peer(), headers(None, &[]), axum::body::Bytes::from("not json")).await;
        assert_eq!(r.status(), StatusCode::BAD_REQUEST);
        let r = mcp_post(State(s.clone()), peer(), headers(None, &[]), axum::body::Bytes::from("[]")).await;
        assert_eq!(r.status(), StatusCode::BAD_REQUEST);
        // No stream, no session.
        assert_eq!(mcp_other().await.status(), StatusCode::METHOD_NOT_ALLOWED);
        // A page on an origin nobody registered can't drive the door.
        let (st, _) = rpc(&s, headers(None, &[("origin", "https://evil.example")]), req(8, "tools/list", json!({}))).await;
        assert_eq!(st, StatusCode::FORBIDDEN);
        // A credential the hub didn't make: 401, with where to learn how to get one.
        let r = mcp_post(State(s.clone()), peer(), headers(Some("nope"), &[]),
            axum::body::Bytes::from(req(9, "tools/list", json!({})).to_string())).await;
        assert_eq!(r.status(), StatusCode::UNAUTHORIZED);
        assert!(r.headers().get(axum::http::header::WWW_AUTHENTICATE).unwrap().to_str().unwrap().contains("oauth-protected-resource"));
    }
}
