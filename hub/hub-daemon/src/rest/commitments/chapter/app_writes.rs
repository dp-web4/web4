//! The client contract's writes (`hub/docs/PRD_CHAPTER_LEADS_ASKS.md` §4.6).
//!
//! **Every write here calls the same function as the button that does it on the hub's own
//! pages.** The route reads who is asking and what they showed, takes the same lock, and hands
//! over. So a client can do exactly what the person can do from their chapter page: no more, and
//! with the same checks. What a view called `mine`, `can_close` or `can_edit` is a hint for
//! drawing a screen; nothing here trusts it.
//!
//! Every write answers one of three ways:
//!
//! - `recorded`, with `record_index` (where a reader finds the entry);
//! - `waiting`, with `proposal_id`: the chapter's rules sent it to a second person (§3.3);
//! - `refused`, with `error`: a reason in plain words. The HTTP status says what kind.
//!
//! A write may carry an `Idempotency-Key`. A repeat with the same key, by the same person,
//! returns the first answer and records nothing new.

use super::*;
use hub_lib::chapter::NeedOutcome;
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

/// Who is acting, and what they showed. `seat`: an agent signed in with its seat's key, acting as
/// its backup (`me`) within the seat's role (`agent_seats`).
pub(crate) struct Acting {
    pub me: String,
    pub ev: Evidence,
    pub seat: Option<String>,
}

/// What the hub holds for one `(person, Idempotency-Key)`.
#[derive(Clone, Debug)]
enum Slot {
    /// The first request with this key is running. A second one doesn't act.
    Running { until: DateTime<Utc> },
    /// The first request's answer, and the digest of the request it answered.
    Done { digest: String, status: StatusCode, body: serde_json::Value, until: DateTime<Utc> },
}

impl Slot {
    fn until(&self) -> DateTime<Utc> {
        match self { Slot::Running { until } | Slot::Done { until, .. } => *until }
    }
}

static IDEMPOTENT: LazyLock<Mutex<HashMap<(String, String), Slot>>> = LazyLock::new(Default::default);
const IDEMPOTENT_TTL_HOURS: i64 = 24;
const IDEMPOTENT_RUNNING_SECS: i64 = 120;
const MAX_IDEMPOTENT: usize = 5000;

/// The header [`request_digest`] sets: a digest of the route and the body, so a key can be held
/// to the request it was first used for. Never the client's word: the middleware removes any
/// copy that arrives.
pub(crate) const REQUEST_DIGEST: &str = "x-hub-request-digest";

/// For a keyed write to the contract, read the body once and note a digest of the route and the
/// body in [`REQUEST_DIGEST`]. Every other request passes untouched, apart from losing any such
/// header it came with.
pub(crate) async fn request_digest(req: axum::extract::Request, next: axum::middleware::Next) -> axum::response::Response {
    use sha2::Digest;
    let (mut parts, body) = req.into_parts();
    parts.headers.remove(REQUEST_DIGEST);
    parts.headers.remove(AGENT_DOOR);
    let keyed = parts.method == axum::http::Method::POST && parts.uri.path().starts_with("/app/v1/")
        && parts.headers.contains_key("idempotency-key");
    if !keyed {
        return next.run(axum::extract::Request::from_parts(parts, body)).await;
    }
    let Ok(bytes) = axum::body::to_bytes(body, 1 << 20).await else {
        let (st, body) = refusal(ApiError { status: StatusCode::PAYLOAD_TOO_LARGE, message: "that request is too large".into() });
        return json_answer(st, &body);
    };
    let mut h = sha2::Sha256::new();
    h.update(parts.uri.path_and_query().map(|p| p.as_str()).unwrap_or("").as_bytes());
    h.update([0u8]);
    h.update(&bytes);
    if let Ok(v) = axum::http::HeaderValue::from_str(&format!("{:x}", h.finalize())) {
        parts.headers.insert(REQUEST_DIGEST, v);
    }
    next.run(axum::extract::Request::from_parts(parts, axum::body::Body::from(bytes))).await
}

/// Holds a key's `Running` mark. If the write ends without an answer (the request was dropped),
/// the mark goes with it, so a retry isn't refused for two minutes.
struct Claim(Option<(String, String)>);

impl Drop for Claim {
    fn drop(&mut self) {
        if let Some(k) = self.0.take() {
            let mut map = IDEMPOTENT.lock().expect("idempotent");
            if matches!(map.get(&k), Some(Slot::Running { .. })) {
                map.remove(&k);
            }
        }
    }
}

pub(crate) fn json_answer(status: StatusCode, body: &serde_json::Value) -> axum::response::Response {
    use axum::response::IntoResponse;
    (status, [(axum::http::header::CACHE_CONTROL, "no-store")], Json(body.clone())).into_response()
}

pub(crate) fn refusal(e: ApiError) -> (StatusCode, serde_json::Value) {
    let (status, message) = e.into_parts();
    (status, serde_json::json!({ "result": "refused", "error": message }))
}

/// An act's outcome as the contract says it, with whatever else the client needs (`job_id`…).
fn outcome_json(outcome: &ActOutcome, mut extra: serde_json::Value) -> serde_json::Value {
    let obj = extra.as_object_mut().expect("extra is an object");
    match outcome {
        ActOutcome::Recorded { index } => {
            obj.insert("result".into(), "recorded".into());
            obj.insert("record_index".into(), (*index).into());
        }
        ActOutcome::Waiting { proposal_id, can_step_up, .. } => {
            obj.insert("result".into(), "waiting".into());
            obj.insert("proposal_id".into(), proposal_id.clone().into());
            obj.insert("can_step_up".into(), (*can_step_up).into());
        }
    }
    extra
}

pub(crate) fn recorded(index: u64, extra: serde_json::Value) -> serde_json::Value {
    outcome_json(&ActOutcome::Recorded { index }, extra)
}

/// Run one write that is the caller's own ([`Reach::Personal`]): no agent in a role reaches it.
async fn write<F, Fut>(s: RestState, headers: axum::http::HeaderMap, hold_lock: bool, act: F) -> axum::response::Response
where
    F: FnOnce(RestState, Acting) -> Fut,
    Fut: std::future::Future<Output = Result<serde_json::Value, ApiError>>,
{
    write_in(s, headers, "", Reach::Personal, hold_lock, act).await
}

/// Run one write: read the caller, honour an `Idempotency-Key`, take the lock if the act needs
/// the caller to hold it, run the act, and say what happened.
///
/// `op` and `reach` say what the write is and what it touches. An agent signed in with a seat's
/// key may run it only if its seat reaches that ([`seat_reaches`]), checked at the act, and once it
/// is done the hub records which agent did it, in which role ([`HubEvent::AgentSeatActed`]).
async fn write_in<F, Fut>(
    s: RestState, headers: axum::http::HeaderMap, op: &'static str, reach: Reach, hold_lock: bool, act: F,
) -> axum::response::Response
where
    F: FnOnce(RestState, Acting) -> Fut,
    Fut: std::future::Future<Output = Result<serde_json::Value, ApiError>>,
{
    let caller = {
        let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
        match caller_of(&s, &state, &headers) {
            Ok(c) => c,
            Err(e) => { let (st, body) = refusal(e); return json_answer(st, &body); }
        }
    };
    let (Some(me), Some(ev)) = (caller.viewer.party().map(str::to_string), caller.evidence) else {
        let (st, body) = refusal(ApiError::unauthorized("sign in to do this"));
        return json_answer(st, &body);
    };
    let seat = caller.seat.clone();
    // An agent's keys are its own, not its backup's.
    let keyed_as = seat.as_ref().map(|id| format!("seat:{id}")).unwrap_or_else(|| me.clone());
    let key = headers.get("idempotency-key").and_then(|v| v.to_str().ok()).map(str::trim)
        .filter(|k| !k.is_empty() && k.len() <= 200).map(|k| (keyed_as, k.to_string()));
    let now = Utc::now();
    let digest = headers.get(REQUEST_DIGEST).and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
    // Look the key up and claim it in one step, under one lock, before anything runs: of two
    // requests with the same key (a retry after a timeout), exactly one acts.
    let mut claim = Claim(None);
    if let Some(k) = &key {
        let mut map = IDEMPOTENT.lock().expect("idempotent");
        map.retain(|_, v| v.until() > now);
        match map.get(k) {
            Some(Slot::Done { digest: first, status, body, .. }) => {
                if *first == digest {
                    return json_answer(*status, body);
                }
                let (st, body) = refusal(ApiError { status: StatusCode::UNPROCESSABLE_ENTITY,
                    message: "that Idempotency-Key was already used for a different request".into() });
                return json_answer(st, &body);
            }
            Some(Slot::Running { .. }) => {
                let (st, body) = refusal(ApiError::conflict("a request with that Idempotency-Key is still running; try again in a moment"));
                return json_answer(st, &body);
            }
            None => {
                // Full: the oldest answer goes, so a new key is never silently unprotected.
                if map.len() >= MAX_IDEMPOTENT {
                    let oldest = map.iter().filter(|(_, v)| matches!(v, Slot::Done { .. }))
                        .min_by_key(|(_, v)| v.until()).map(|(k, _)| k.clone());
                    match oldest {
                        Some(o) => { map.remove(&o); }
                        None => {
                            let (st, body) = refusal(ApiError { status: StatusCode::SERVICE_UNAVAILABLE,
                                message: "too many requests are running; try again in a moment".into() });
                            return json_answer(st, &body);
                        }
                    }
                }
                map.insert(k.clone(), Slot::Running { until: now + chrono::Duration::seconds(IDEMPOTENT_RUNNING_SECS) });
                claim.0 = Some(k.clone());
            }
        }
    }
    let result = if hold_lock {
        let _serial = COMMITMENT_LOCK.lock().await;
        in_seat(&s, seat, op, &reach, Acting { me, ev, seat: None }, act, true).await
    } else {
        in_seat(&s, seat, op, &reach, Acting { me, ev, seat: None }, act, false).await
    };
    let (status, body) = match result {
        Ok(v) => (if v["result"] == "waiting" { StatusCode::ACCEPTED } else { StatusCode::OK }, v),
        Err(e) => refusal(e),
    };
    if let Some(k) = key {
        let mut map = IDEMPOTENT.lock().expect("idempotent");
        if status.is_server_error() {
            // A server error isn't an answer: the client should try again, and may.
            map.remove(&k);
        } else {
            map.insert(k, Slot::Done { digest, status, body: body.clone(), until: now + chrono::Duration::hours(IDEMPOTENT_TTL_HOURS) });
        }
        claim.0 = None;
    }
    json_answer(status, &body)
}

/// Run `act`, held to a seat's reach when an agent in a seat is acting, and record the agent's
/// part afterwards. `locked`: the caller holds [`COMMITMENT_LOCK`].
async fn in_seat<F, Fut>(
    s: &RestState, seat: Option<String>, op: &'static str, reach: &Reach, mut a: Acting, act: F, locked: bool,
) -> Result<serde_json::Value, ApiError>
where
    F: FnOnce(RestState, Acting) -> Fut,
    Fut: std::future::Future<Output = Result<serde_json::Value, ApiError>>,
{
    let Some(seat_id) = seat else { return act(s.clone(), a).await };
    {
        let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
        let now = Utc::now();
        let seat = live_seat(&state, &seat_id, now)?;
        seat_reaches(&state, seat, reach)?;
    }
    a.seat = Some(seat_id.clone());
    let v = act(s.clone(), a).await?;
    if matches!(reach, Reach::Seats) || op.is_empty() {
        return Ok(v);
    }
    let event = HubEvent::AgentSeatActed { seat_id, operation: op.to_string(),
        record_index: v["record_index"].as_u64(), proposal_id: v["proposal_id"].as_str().map(str::to_string) };
    let attributed = if locked {
        chapter_witness(s, event).await
    } else {
        let _serial = COMMITMENT_LOCK.lock().await;
        chapter_witness(s, event).await
    };
    if let Err(e) = attributed {
        // The act stands, done as the backup's assistant; only the seat's own line is missing.
        tracing::warn!("an agent's act at {:?} wasn't attributed to its seat: {}", v["record_index"], e.message);
    }
    Ok(v)
}

/// What the chapter's law says about answering a job on this evidence. A job answer can't wait
/// for a second hand (it is the person's own word about their own job), so an escalation is a
/// refusal that names the rule.
async fn job_law(s: &RestState, job_id: &str, act: LinkAct, a: &Acting) -> Result<(), ApiError> {
    let event = match act {
        LinkAct::Ack => HubEvent::CommitmentAcknowledged { commitment_id: job_id.to_string(), party_id: a.me.clone(),
            via: a.ev.via, link_digest: None },
        LinkAct::Done => HubEvent::CommitmentResolved { commitment_id: job_id.to_string(), outcome: Outcome::Done,
            by: a.me.clone(), resolved_at: Utc::now(), owner_acknowledged: true, link_digest: None, reason: None, as_role: None },
        // Law sees a skip as the resolution it is; act_as names the capacity and checks the step.
        LinkAct::Skip => HubEvent::CommitmentResolved { commitment_id: job_id.to_string(), outcome: Outcome::Skipped,
            by: a.me.clone(), resolved_at: Utc::now(), owner_acknowledged: true, link_digest: None, reason: None,
            as_role: Some("owner".into()) },
        other => HubEvent::CommitmentMoved { commitment_id: job_id.to_string(), by: a.me.clone(), via: a.ev.via,
            move_kind: match other {
                LinkAct::Stuck => MoveKind::Stuck,
                LinkAct::Update => MoveKind::Update,
                _ => MoveKind::Handoff,
            }, to: None, note_ref: None, link_digest: None },
    };
    match evidence_law_says(s, "job_party", &event, a.ev).await? {
        LawSays::Allow => Ok(()),
        LawSays::Escalate(norm) | LawSays::Deny(norm) => Err(ApiError { status: StatusCode::FORBIDDEN,
            message: format!("the chapter's rules don't take that from here ({norm}); use the link in your email") }),
    }
}

/// `POST /app/v1/jobs/:job_id/:act`: the answers a job's own link gives: `ack`, `update`,
/// `done`, `stuck`, `handoff`, `take`, and `skip` for a skippable step's job ([`job_skippable`]),
/// which alone reads a body: an optional [`SkipBody`].
///
/// surface: app job answer   act: a person named on a job says where it stands, hands it on or takes it
/// S: low/reversible [construct: the same acts the job's link gives; audited there]
/// R: n/a   W: pass [construct: caller_of, then act_as: the role is re-read under COMMITMENT_LOCK
///    and the answer must be open to this person now; law sees the evidence first (job_law)]
/// O: pass [construct: act_as checks before checked_witness]   A: pass [construct: the entry carries via]
/// V: n/a
/// verdict: PASS
pub(crate) async fn app_job_act(
    State(s): State<RestState>, Path((job_id, act)): Path<(String, String)>, headers: axum::http::HeaderMap,
    body: axum::body::Bytes,
) -> axum::response::Response {
    let op = if act == "skip" { "SkipJob" } else { "JobAnswer" };
    write_in(s, headers, op, Reach::Job(job_id.clone()), false, |s, a| async move {
        if act == "skip" {
            let reason = if body.iter().all(u8::is_ascii_whitespace) {
                None
            } else {
                serde_json::from_slice::<SkipBody>(&body)
                    .map_err(|e| ApiError::bad_request(format!("the body didn't read: {e}")))?.reason
            };
            let reason = super::super::skip_reason(reason)?;
            job_law(&s, &job_id, LinkAct::Skip, &a).await?;
            let v = act_as_with(&s, &job_id, &a.me, LinkAct::Skip, a.ev.via, None, reason).await?;
            return Ok(recorded(v["entry_index"].as_u64().unwrap_or_default(),
                serde_json::json!({ "job_id": job_id, "state": "skipped" })));
        }
        let act = match act.as_str() {
            "ack" => LinkAct::Ack,
            "update" => LinkAct::Update,
            "done" => LinkAct::Done,
            "stuck" => LinkAct::Stuck,
            "handoff" => LinkAct::Handoff,
            "take" => LinkAct::Take,
            _ => return Err(ApiError::not_found("that isn't something you can say about a job")),
        };
        job_law(&s, &job_id, act, &a).await?;
        let v = act_as(&s, &job_id, &a.me, act, a.ev.via, None).await?;
        Ok(recorded(v["entry_index"].as_u64().unwrap_or_default(), serde_json::json!({ "job_id": job_id })))
    }).await
}

/// `POST /app/v1/jobs/:job_id/skip`: skip a skippable step's job, with an optional [`SkipBody`].
/// Its own route so the contract can describe its body; it is [`app_job_act`]'s `skip`.
///
/// surface: app job skip   act: a person named on a job, or a chapter lead, closes a skippable step's job as skipped
/// S: med/irreversible [construct: the job closes for good, as skipped; never as done]
/// R: n/a   W: pass [construct: act_as_with re-reads the role and job_skippable under COMMITMENT_LOCK; law sees it first]
/// O: pass [construct: act_as checks before checked_witness]   A: pass [construct: the entry carries by, as_role, reason]
/// V: n/a
/// verdict: PASS
pub(crate) async fn app_job_skip(
    State(s): State<RestState>, Path(job_id): Path<String>, headers: axum::http::HeaderMap, body: axum::body::Bytes,
) -> axum::response::Response {
    app_job_act(State(s), Path((job_id, "skip".to_string())), headers, body).await
}

/// What a skip may say: why, in the skipper's words. The body itself may be left out.
#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SkipBody {
    #[serde(default)]
    pub reason: Option<String>,
}

/// `POST /app/v1/events`: plan an event (a lead of its committee). The chapter's checklist
/// becomes its items: those named in `items`, else every step that isn't optional.
pub(crate) async fn app_event_plan(
    State(s): State<RestState>, headers: axum::http::HeaderMap, Json(body): Json<PlanBody>,
) -> axum::response::Response {
    let reach = Reach::Committee { id: body.committee_id.clone(), lead: true };
    write_in(s, headers, "PlanEvent", reach, true, |s, a| async move {
        not_an_assistant_alone(a.ev.via, "plan an event")?;
        let v = plan_event(&s, body, &a.me, a.ev.via, None, false).await?;
        Ok(recorded(v["entry_index"].as_u64().unwrap_or_default(), serde_json::json!({ "event_id": v["event_id"] })))
    }).await
}

/// Who may close an event, or move it: its owner, its backup, or a lead of its committee.
pub(crate) fn can_close_event(state: &HubState, e: &hub_lib::chapter::ChapterEvent, me: &str) -> bool {
    e.owner.party_id == me || e.backup.party_id == me
        || state.chapter.committees.get(&e.committee_id).is_some_and(|k| is_lead_of(state, k, me))
}

/// `POST /app/v1/events/:event_id/move`: give an event another date. Its open checklist items
/// move with it.
pub(crate) async fn app_event_move(
    State(s): State<RestState>, Path(event_id): Path<String>, headers: axum::http::HeaderMap, Json(body): Json<EventMoveBody>,
) -> axum::response::Response {
    write_in(s, headers, "MoveEvent", Reach::Event { id: event_id.clone(), lead: true }, true, |s, a| async move {
        let m = move_event(&s, &event_id, &body, &a.me, a.ev.via, None).await?;
        Ok(recorded(m.index, serde_json::json!({ "event_id": event_id, "starts_at": m.starts_at,
            "list_has_old_date": m.list_has_old_date })))
    }).await
}

/// Close an event: its owner, its backup, or a lead of its committee. The caller holds
/// [`COMMITMENT_LOCK`].
pub(crate) async fn close_event(s: &RestState, event_id: &str, me: &str, via: AckVia, digest: Option<String>) -> Result<u64, ApiError> {
    let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
    let e = state.chapter.events.get(event_id).ok_or_else(|| ApiError::not_found("that event isn't here"))?;
    if !can_close_event(&state, e, me) {
        return Err(ApiError { status: StatusCode::FORBIDDEN,
            message: "only the event's owner, its backup or a committee lead can close it".into() });
    }
    chapter_witness(s, HubEvent::ChapterEventClosed {
        event_id: event_id.to_string(), by: me.to_string(), via, link_digest: digest, closed_at: Utc::now(),
    }).await
}

/// `POST /app/v1/events/:event_id/close`
pub(crate) async fn app_event_close(
    State(s): State<RestState>, Path(event_id): Path<String>, headers: axum::http::HeaderMap,
) -> axum::response::Response {
    write_in(s, headers, "CloseEvent", Reach::Event { id: event_id.clone(), lead: true }, true, |s, a| async move {
        let index = close_event(&s, &event_id, &a.me, a.ev.via, None).await?;
        Ok(recorded(index, serde_json::json!({ "event_id": event_id })))
    }).await
}

#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct GoalBody {
    pub goal: String,
    /// The quarter, like "2027-Q1". Left out: the current one.
    #[serde(default)]
    pub period: Option<String>,
}

/// `POST /app/v1/committees/:id/plan`
pub(crate) async fn app_plan_set(
    State(s): State<RestState>, Path(id): Path<String>, headers: axum::http::HeaderMap, Json(body): Json<GoalBody>,
) -> axum::response::Response {
    write_in(s, headers, "SetGoal", Reach::Committee { id: id.clone(), lead: true }, true, |s, a| async move {
        let period = body.period.unwrap_or_else(|| current_period(Utc::now()));
        let out = set_plan(&s, &id, &period, &body.goal, &a.me, a.ev, None).await?;
        Ok(outcome_json(&out, serde_json::json!({ "period": period })))
    }).await
}

/// `POST /app/v1/committees/:id/milestones`
pub(crate) async fn app_milestone_add(
    State(s): State<RestState>, Path(id): Path<String>, headers: axum::http::HeaderMap, Json(body): Json<MilestoneBody>,
) -> axum::response::Response {
    write_in(s, headers, "AddMilestone", Reach::Committee { id: id.clone(), lead: true }, true, |s, a| async move {
        not_an_assistant_alone(a.ev.via, "add a milestone")?;
        let v = add_milestone(&s, &id, body, &a.me).await?;
        Ok(recorded(v["record_index"].as_u64().unwrap_or_default(),
            serde_json::json!({ "job_id": v["job_id"], "period": v["period"] })))
    }).await
}

#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct NeedBody {
    pub text: String,
    #[serde(default)]
    pub public: bool,
}

/// `POST /app/v1/committees/:id/needs`
pub(crate) async fn app_need_post(
    State(s): State<RestState>, Path(id): Path<String>, headers: axum::http::HeaderMap, Json(body): Json<NeedBody>,
) -> axum::response::Response {
    write_in(s, headers, "PostNeed", Reach::Committee { id: id.clone(), lead: true }, true, |s, a| async move {
        let (need_id, out) = post_need(&s, &id, &body.text, body.public, &a.me, a.ev, None).await?;
        Ok(outcome_json(&out, serde_json::json!({ "need_id": need_id })))
    }).await
}

#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct MessageBody {
    pub text: String,
}

/// `POST /app/v1/committees/:id/messages`: a committee's Contact button (R8). Any chapter person.
/// It becomes a job for the committee, as an email to the chapter does.
pub(crate) async fn app_committee_message(
    State(s): State<RestState>, Path(id): Path<String>, headers: axum::http::HeaderMap, Json(body): Json<MessageBody>,
) -> axum::response::Response {
    write_in(s, headers, "MessageCommittee", Reach::Committee { id: id.clone(), lead: false }, true, |s, a| async move {
        let v = send_message(&s, MessageTo::Committee(&id), &body.text, &a.me, a.ev, None).await?;
        Ok(recorded(v["record_index"].as_u64().unwrap_or_default(),
            serde_json::json!({ "job_id": v["job_id"], "request_id": v["request_id"] })))
    }).await
}

/// `POST /app/v1/leads/messages`: the chapter leads' Contact button (R8), a committee of two.
pub(crate) async fn app_leads_message(
    State(s): State<RestState>, headers: axum::http::HeaderMap, Json(body): Json<MessageBody>,
) -> axum::response::Response {
    write_in(s, headers, "MessageLeads", Reach::Chapter, true, |s, a| async move {
        let v = send_message(&s, MessageTo::Leads, &body.text, &a.me, a.ev, None).await?;
        Ok(recorded(v["record_index"].as_u64().unwrap_or_default(),
            serde_json::json!({ "job_id": v["job_id"], "request_id": v["request_id"] })))
    }).await
}

/// `POST /app/v1/needs/:need_id/offer`: "I can help."
pub(crate) async fn app_need_offer(
    State(s): State<RestState>, Path(need_id): Path<String>, headers: axum::http::HeaderMap,
) -> axum::response::Response {
    write_in(s, headers, "OfferOnNeed", Reach::Need { id: need_id.clone(), lead: false }, true, |s, a| async move {
        let out = offer_need(&s, &need_id, &a.me, a.ev, None).await?;
        Ok(outcome_json(&out, serde_json::json!({ "need_id": need_id })))
    }).await
}

#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct NeedCloseBody {
    /// `filled` or `withdrawn`.
    pub outcome: NeedOutcome,
}

/// `POST /app/v1/needs/:need_id/close`
pub(crate) async fn app_need_close(
    State(s): State<RestState>, Path(need_id): Path<String>, headers: axum::http::HeaderMap, Json(body): Json<NeedCloseBody>,
) -> axum::response::Response {
    write_in(s, headers, "CloseNeed", Reach::Need { id: need_id.clone(), lead: true }, true, |s, a| async move {
        let out = close_need(&s, &need_id, body.outcome, &a.me, a.ev, None).await?;
        Ok(outcome_json(&out, serde_json::json!({ "need_id": need_id })))
    }).await
}

/// `POST /app/v1/proposals/:proposal_id/:what`: `confirm` (the second hand) or `discard`.
pub(crate) async fn app_proposal_act(
    State(s): State<RestState>, Path((proposal_id, what)): Path<(String, String)>, headers: axum::http::HeaderMap,
) -> axum::response::Response {
    write(s, headers, true, |s, a| async move {
        let index = match what.as_str() {
            "confirm" => confirm_act(&s, &proposal_id, &a.me, a.ev.via).await?,
            "discard" => discard_act(&s, &proposal_id, &a.me, a.ev.via, None).await?,
            _ => return Err(ApiError::not_found("confirm it or discard it")),
        };
        Ok(recorded(index, serde_json::json!({ "proposal_id": proposal_id })))
    }).await
}

/// `POST /app/v1/me/signout`: end every session issued for the caller, this one included.
pub(crate) async fn app_signout(State(s): State<RestState>, headers: axum::http::HeaderMap) -> axum::response::Response {
    write(s, headers, true, |s, a| async move {
        let index = void_credentials(&s, &a.me, a.ev.via, None).await?;
        Ok(recorded(index, serde_json::json!({})))
    }).await
}

#[derive(Debug, Default, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ListBody {
    /// `false` takes the event off the front door. Left out: list it.
    #[serde(default = "yes_by_default")]
    pub listed: bool,
    #[serde(default, flatten)]
    pub details: ListDetails,
}

/// The public details in a list request. (A flattened struct can't refuse unknown fields itself.)
#[derive(Debug, Default, serde::Deserialize)]
pub(crate) struct ListDetails {
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub place: String,
    #[serde(default)]
    pub address: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub image_url: String,
}

fn yes_by_default() -> bool {
    true
}

/// `POST /app/v1/events/:event_id/list`: put an event on the front door with its public details,
/// or take it off.
pub(crate) async fn app_event_list(
    State(s): State<RestState>, Path(event_id): Path<String>, headers: axum::http::HeaderMap, Json(body): Json<ListBody>,
) -> axum::response::Response {
    write_in(s, headers, "ListEvent", Reach::Event { id: event_id.clone(), lead: true }, true, |s, a| async move {
        let index = if body.listed {
            let d = body.details;
            list_event(&s, &event_id, &EventDetails { summary: d.summary, place: d.place, address: d.address, url: d.url,
                image_url: d.image_url }, &a.me, a.ev.via, None).await?
        } else {
            unlist_event(&s, &event_id, &a.me, a.ev.via, None).await?
        };
        Ok(recorded(index, serde_json::json!({ "event_id": event_id })))
    }).await
}

#[derive(Debug, Default, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RecapBody {
    /// `false` takes the recap down. Left out: publish it.
    #[serde(default = "yes_by_default")]
    pub published: bool,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub attended: String,
}

/// `POST /app/v1/events/:event_id/recap`: publish an event's public recap, or take it down.
pub(crate) async fn app_event_recap(
    State(s): State<RestState>, Path(event_id): Path<String>, headers: axum::http::HeaderMap, Json(body): Json<RecapBody>,
) -> axum::response::Response {
    write_in(s, headers, "PublishRecap", Reach::Event { id: event_id.clone(), lead: true }, true, |s, a| async move {
        let index = if body.published {
            publish_recap(&s, &event_id, &RecapContent { text: body.text, attended: body.attended }, &a.me, a.ev.via, None).await?
        } else {
            unpublish_recap(&s, &event_id, &a.me, a.ev.via, None).await?
        };
        Ok(recorded(index, serde_json::json!({ "event_id": event_id })))
    }).await
}

#[derive(Debug, Default, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct BroadcastBody {
    /// `announcement` (left out) or `recap`.
    #[serde(default)]
    pub kind: Option<hub_lib::chapter::BroadcastKind>,
}

/// `POST /app/v1/events/:event_id/broadcast`: send the announcement, or the published recap, to
/// everyone who asked for that kind of news. A lead. From a link or a session it waits for a
/// second lead.
pub(crate) async fn app_event_broadcast(
    State(s): State<RestState>, Path(event_id): Path<String>, headers: axum::http::HeaderMap, Json(body): Json<BroadcastBody>,
) -> axum::response::Response {
    write_in(s, headers, "Broadcast", Reach::Event { id: event_id.clone(), lead: true }, true, |s, a| async move {
        let kind = body.kind.unwrap_or(hub_lib::chapter::BroadcastKind::Announcement);
        let (_, out) = send_broadcast(&s, &event_id, kind, &a.me, a.ev, None).await?;
        Ok(outcome_json(&out, serde_json::json!({ "event_id": event_id })))
    }).await
}

/// `POST /app/v1/prefs`: change the caller's own preferences.
pub(crate) async fn app_prefs_set(
    State(s): State<RestState>, headers: axum::http::HeaderMap, Json(prefs): Json<Prefs>,
) -> axum::response::Response {
    write(s, headers, true, |s, a| async move {
        let index = set_prefs(&s, &a.me, prefs, a.ev.via, None).await?;
        Ok(recorded(index, serde_json::json!({})))
    }).await
}

/// `POST /app/v1/checklist`: set the chapter's own event checklist, whole. A chapter lead; the
/// chapter's law may send it to a second lead.
pub(crate) async fn app_checklist_set(
    State(s): State<RestState>, headers: axum::http::HeaderMap, Json(body): Json<ChecklistBody>,
) -> axum::response::Response {
    write_in(s, headers, "SetChecklist", Reach::Chapter, true, |s, a| async move {
        let n = body.steps.len();
        let out = set_checklist(&s, body, &a.me, a.ev, None).await?;
        Ok(outcome_json(&out, serde_json::json!({ "steps": n })))
    }).await
}

#[derive(Deserialize)]
pub(crate) struct AddressBody {
    address: String,
}

/// `POST /app/v1/me/addresses`: ask to add an address to one's own account (R9). A link goes to
/// the new address; it counts once that link is opened and its button pressed. The answer is
/// `mailed` whether or not the address can be added, so it says nothing about anyone else's.
///
/// surface: app_address_ask   act: mail a confirmation link to an address a signed-in person typed
/// S: low/reversible [construct: one mail; nothing is stored but a request in memory for a day]
/// R: n/a   W: pass [construct: a signed-in chapter person; at most a few links waiting per person;
///    no mail to an address someone in the chapter already has]
/// O: n/a   A: n/a [construct: the record is written when the link is used: ChapterAddressChanged]   V: n/a
/// verdict: PASS
pub(crate) async fn app_address_add(
    State(s): State<RestState>, headers: axum::http::HeaderMap, Json(body): Json<AddressBody>,
) -> axum::response::Response {
    write(s, headers, true, |s, a| async move { ask_to_add(&s, &a.me, &body.address).await }).await
}

/// `POST /app/v1/me/addresses/remove`: take one of one's own extra addresses off. It no longer
/// signs the person in. The primary stays.
pub(crate) async fn app_address_remove(
    State(s): State<RestState>, headers: axum::http::HeaderMap, Json(body): Json<AddressBody>,
) -> axum::response::Response {
    write(s, headers, true, |s, a| async move {
        let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
        let person = me_as_person(&state, &a.me)?;
        let index = remove_address(&s, &person, &body.address, &a.me, a.ev.via, None).await?;
        Ok(recorded(index, serde_json::json!({})))
    }).await
}

/// `POST /app/v1/agent-seats`: give an agent a role, for a term, with a human backup
/// ([`grant_seat`]). The answer carries the agent's key, once.
pub(crate) async fn app_seat_grant(
    State(s): State<RestState>, headers: axum::http::HeaderMap, Json(body): Json<GrantSeatBody>,
) -> axum::response::Response {
    write_in(s, headers, "GrantAgentSeat", Reach::Seats, true, |s, a| async move {
        let g = grant_seat(&s, body, &a.me, a.ev, a.seat.as_deref(), None).await?;
        let mut v = recorded(g.index, key_answer(&g.key));
        v["seat_id"] = g.seat_id.into();
        v["waiting_for_second_lead"] = g.pending.into();
        Ok(v)
    }).await
}

/// `POST /app/v1/agent-seats/:seat_id/:what`: `end` the seat now, `confirm` a Chapter-lead seat
/// (a second human lead), or `key`: a fresh key for its agent.
pub(crate) async fn app_seat_act(
    State(s): State<RestState>, Path((seat_id, what)): Path<(String, String)>, headers: axum::http::HeaderMap,
) -> axum::response::Response {
    write_in(s, headers, "AgentSeatAct", Reach::Seats, true, |s, a| async move {
        let person = || if a.seat.is_some() {
            Err(forbidden_seat("a person does that, not an agent"))
        } else {
            Ok(())
        };
        let mut v = match what.as_str() {
            "end" => recorded(end_seat(&s, &seat_id, &a.me, a.ev.via, a.seat.as_deref()).await?, serde_json::json!({})),
            "confirm" => {
                person()?;
                recorded(confirm_seat(&s, &seat_id, &a.me, a.ev.via).await?, serde_json::json!({}))
            }
            "key" => {
                person()?;
                let mut v = key_answer(&rekey_seat(&s, &seat_id, &a.me).await?);
                v["result"] = "recorded".into();
                v
            }
            _ => return Err(ApiError::not_found("end it, confirm it, or ask for a key")),
        };
        v["seat_id"] = seat_id.into();
        Ok(v)
    }).await
}

fn forbidden_seat(m: &str) -> ApiError {
    ApiError { status: StatusCode::FORBIDDEN, message: m.to_string() }
}

/// The contract's writes, as OpenAPI names them: path, operation id, what it does, and the
/// schema of its body (empty: no body).
pub(crate) const APP_WRITES: [(&str, &str, &str, &str); 25] = [
    ("/app/v1/jobs/{job_id}/{act}", "JobAnswer", "Say where a job stands: ack, update, done, stuck, handoff or take.", ""),
    (SKIP_PATH, "SkipJob", "Skip a job opened from a checklist step the chapter marks skippable (the job's `skippable`). \
        Its owner, its backup, a lead of its committee, or a chapter lead. The job closes as skipped, not done; nobody is \
        reminded about it again, and the record keeps who skipped it, in what capacity, when, and why. A job whose step \
        isn't skippable is refused (409). The body may be left out.", "SkipBody"),
    ("/app/v1/events", "PlanEvent", "Plan an event. A lead of its committee.", "PlanEventBody"),
    ("/app/v1/checklist", "SetChecklist", "Set the chapter's own event checklist, whole. A chapter lead; the chapter's rules \
        may send it to a second lead. Events planned after it use it; events already planned keep their items.", "ChecklistBody"),
    ("/app/v1/events/{event_id}/close", "CloseEvent", "Close an event. Its owner, its backup, or a committee lead.", ""),
    ("/app/v1/events/{event_id}/move", "MoveEvent", "Give an event another date. Its open checklist items get new dates with it, \
        and the people on them are emailed. Its owner, its backup, or a committee lead. Nothing is sent to the chapter's list.",
        "MoveEventBody"),
    ("/app/v1/events/{event_id}/list", "ListEvent", "Put an event on the front door with its public details, or take it off.", "ListBody"),
    ("/app/v1/events/{event_id}/recap", "PublishRecap", "Publish an event's public recap, or take it down.", "RecapBody"),
    ("/app/v1/events/{event_id}/broadcast", "Broadcast", "Send the announcement or the published recap to everyone who asked \
        for that kind of news. A lead. From a link or a session it waits for a second lead.", "BroadcastBody"),
    ("/app/v1/committees/{id}/plan", "SetGoal", "Set a committee's goal for a quarter. Its leads, or a chapter lead.", "GoalBody"),
    ("/app/v1/committees/{id}/milestones", "AddMilestone", "Add a milestone: a job with an owner, a backup and a date.", "MilestoneBody"),
    ("/app/v1/committees/{id}/needs", "PostNeed", "Ask for something.", "NeedBody"),
    ("/app/v1/committees/{id}/messages", "MessageCommittee", "Write to a committee: its Contact button. Any chapter person. \
        It becomes a job for the committee with an owner and a backup, like an email to the chapter; the sender is its \
        requester, and the words are its body, never its title.", "MessageBody"),
    ("/app/v1/leads/messages", "MessageLeads", "Write to the chapter leads, a committee of two. As MessageCommittee.", "MessageBody"),
    ("/app/v1/needs/{need_id}/offer", "OfferOnNeed", "Say \"I can help\". It assigns nothing.", ""),
    ("/app/v1/needs/{need_id}/close", "CloseNeed", "Close a need as filled or withdrawn.", "NeedCloseBody"),
    ("/app/v1/proposals/{proposal_id}/{what}", "ProposalAct", "Confirm or discard something that is waiting for a second person.", ""),
    ("/app/v1/me/signout", "SignOutEverywhere", "End every session issued for the caller.", ""),
    ("/app/v1/prefs", "SetPrefs", "Change how, and about what, the chapter reaches the caller.", "Prefs"),
    ("/app/v1/me/addresses", "AddMyAddress", "Ask to add an email address to the caller's own account. A link goes to that \
        address, and the address counts once the link is opened and its button pressed. Answers mailed, whether or not the \
        address can be added.", "AddressBody"),
    ("/app/v1/me/addresses/remove", "RemoveMyAddress", "Take one of the caller's extra addresses off. The primary, where \
        mail goes, stays.", "AddressBody"),
    ("/app/v1/join", "Join", "Ask to hear from the chapter. No session needed. Nothing is kept until the address confirms; \
        the answer is the same whether or not the address is known or waiting.", "JoinBody"),
    (AGENT_SEATS_PATH, "GrantAgentSeat", "Give an AI agent a role: a chapter lead for any role, a committee's lead for \
        that committee's roles, an agent in a chapter lead's seat for ordinary roles only. The term is required, at most 90 \
        days; the backup is a person who holds the role or could (left out: the caller) and answers for the agent there. \
        The answer carries agent_key, once: the agent sends it as Authorization: Bearer to /app/v1 or /mcp, and acts as \
        its backup's assistant, only within the role, each act recorded as the agent's. A chapter lead's seat is the \
        person's own act, and waits for a second human lead when there is one (waiting_for_second_lead).", "GrantSeatBody"),
    (AGENT_SEAT_ACT_PATH, "AgentSeatAct", "end: end an agent's seat now (its backup, whoever granted it, or any human \
        chapter lead; an agent, only its own). confirm: a second human chapter lead confirms an agent's chapter lead \
        seat. key: a fresh agent_key, for whoever may end the seat. No body.", ""),
    (REPORTS_PATH, "Report", "Say that something happened on your side. For a registered client's server, signed with its key; \
        no person's session. The hub keeps it as the client's claim, and it changes nothing else. The same report sent again \
        answers with the first record_index and records nothing new.", "ReportBody"),
];

/// The seat routes, as the contract names them. A site lights "Assign a role to an agent" up when
/// these are listed.
pub(crate) const AGENT_SEATS_PATH: &str = "/app/v1/agent-seats";
pub(crate) const AGENT_SEAT_ACT_PATH: &str = "/app/v1/agent-seats/{seat_id}/{what}";

/// The skip route, as the contract names it. A site lights its Skip button up when this is listed.
pub(crate) const SKIP_PATH: &str = "/app/v1/jobs/{job_id}/skip";

/// The schemas of the write bodies and of the answer, for the contract's description.
pub(crate) fn write_schemas() -> serde_json::Value {
    use serde_json::json;
    let s = || json!({ "type": "string" });
    json!({
        "WriteAnswer": { "type": "object", "required": ["result"], "properties": {
            "result": { "type": "string", "enum": ["recorded", "waiting", "refused", "mailed"],
                "description": "recorded: done. waiting: sent to a second person. refused: not done, see error. \
                    mailed: a confirmation link was sent (AddMyAddress)." },
            "record_index": { "type": "integer", "description": "Where a reader finds the entry. With recorded." },
            "proposal_id": { "type": "string", "description": "What is waiting. With waiting, and on proposal routes." },
            "can_step_up": { "type": "boolean", "description": "With waiting: the person could do it alone on stronger evidence." },
            "error": { "type": "string", "description": "Why, in plain words. With refused." },
            "job_id": s(), "event_id": s(), "need_id": s(), "period": s(),
            "request_id": { "type": "string", "description": "With MessageCommittee and MessageLeads: the request the job carries." },
            "steps": { "type": "integer", "description": "With SetChecklist: how many steps it has." },
            "starts_at": { "type": "string", "format": "date-time", "description": "With MoveEvent: when the event now starts." },
            "list_has_old_date": { "type": "boolean", "description": "With MoveEvent: the chapter's list was told the old date. \
                It hears the new one only if a lead sends a correction (Broadcast)." },
            "external_id": { "type": "string", "description": "On reports: the report this answers." },
            "seat_id": { "type": "string", "description": "With GrantAgentSeat and AgentSeatAct: the agent's seat." },
            "agent_key": { "type": "string", "description": "With GrantAgentSeat, and AgentSeatAct key: what the agent \
                signs in with, as Authorization: Bearer. Shown once." },
            "mcp_url": s(), "app_url": s(), "how": s(),
            "waiting_for_second_lead": { "type": "boolean", "description": "With GrantAgentSeat: a chapter lead's seat that \
                a second human chapter lead has to confirm (AgentSeatAct confirm) before the agent can act." },
            "repeat": { "type": "boolean", "description": "On reports, with recorded: the hub already had it, and record_index is the first one's." },
        } },
        "SeatRole": { "type": "object", "required": ["kind"], "properties": {
            "kind": { "type": "string", "enum": ["chapter_lead", "intake", "committee_member", "committee_lead"] },
            "committee_id": { "type": "string", "description": "With committee_member and committee_lead." },
        } },
        "GrantSeatBody": { "type": "object", "required": ["role", "agent", "ends_at"], "additionalProperties": false, "properties": {
            "role": { "$ref": "#/components/schemas/SeatRole" },
            "agent": { "type": "object", "required": ["label"], "additionalProperties": false, "properties": {
                "label": { "type": "string", "minLength": 1, "maxLength": hub_lib::agent_seats::MAX_LABEL_CHARS,
                    "description": "The agent's name, as people read it." },
                "agent_id": { "type": "string", "maxLength": hub_lib::agent_seats::MAX_AGENT_ID_CHARS,
                    "description": "The agent's own identifier: the identity it carries elsewhere, or any id it is known by. \
                    Left out: the hub gives it one." },
            } },
            "ends_at": { "type": "string", "description": "YYYY-MM-DD (the end of that day, chapter time) or an RFC 3339 \
                moment. In the future, at most 90 days away." },
            "backup": { "type": "string", "description": "A person's id: who answers for the agent. Left out: the caller." },
        } },
        "MoveEventBody": { "type": "object", "required": ["date"], "additionalProperties": false, "properties": {
            "date": { "type": "string", "format": "date", "description": "In the chapter's own time." },
            "time": { "type": "string", "description": "HH:MM. Left out: the time of day it has now." },
        } },
        "PlanEventBody": { "type": "object", "required": ["title", "date", "committee_id", "owner", "backup"], "properties": {
            "title": s(), "date": { "type": "string", "format": "date", "description": "In the chapter's own time." },
            "time": { "type": "string", "description": "HH:MM. Left out: 18:00." },
            "committee_id": s(), "owner": { "type": "string", "description": "A person's id." }, "backup": s(),
            "items": { "type": "array", "items": s(), "description": "Step ids from the chapter's checklist to include, \
                optional steps too. Left out: every step that isn't optional. An id the checklist doesn't have is refused (400)." },
        } },
        "ChecklistStep": { "type": "object", "required": ["id", "label", "days_before"], "additionalProperties": false, "properties": {
            "id": { "type": "string", "pattern": "^[a-z0-9-]{1,32}$", "description": "Unique in the checklist." },
            "label": { "type": "string", "minLength": 1, "maxLength": 40, "description": "One line. Ends each item's title." },
            "days_before": { "type": "integer", "minimum": -60, "maximum": 365,
                "description": "Days before the event it is due. Negative: days after." },
            "team": { "type": "string", "maxLength": 40, "description": "Part of the name of the committee that owns the step \
                (\"marketing\"). Left out, or no such committee with two people: the event's owner and backup." },
            "optional": { "type": "boolean", "description": "Included only when an event asks for it by id. Left out: false." },
            "audience": { "type": "array", "minItems": 1, "maxItems": 8, "uniqueItems": true,
                "items": { "type": "string", "pattern": "^[a-z0-9-]{1,32}$" },
                "description": "Role ids that may see the step's jobs, exactly (not by part of a name, as team is); \
                event-team is the event's owner, backup and helpers. Stored and returned now; enforced once \
                role-scoped visibility lands. Left out: the default audience for a checklist job." },
            "skippable": { "type": "boolean", "description": "The step's job may be skipped, as a recorded act, rather \
                than done. Stored and returned now; the Skip action comes later. Left out: false." },
        } },
        "ChecklistBody": { "type": "object", "required": ["steps"], "properties": {
            "steps": { "type": "array", "minItems": 1, "maxItems": 40, "items": { "$ref": "#/components/schemas/ChecklistStep" },
                "description": "The whole checklist, in order. At least one step isn't optional. Other top-level fields are ignored." },
        } },
        "Checklist": { "type": "object", "required": ["steps", "custom"], "properties": {
            "steps": { "type": "array", "items": { "$ref": "#/components/schemas/ChecklistStep" } },
            "custom": { "type": "boolean", "description": "The chapter's leads set it. false: the hub's built-in checklist." },
        } },
        "GoalBody": { "type": "object", "required": ["goal"], "properties": {
            "goal": { "type": "string", "maxLength": 280 },
            "period": { "type": "string", "description": "Like 2027-Q1. Left out: the current quarter." },
        } },
        "MilestoneBody": { "type": "object", "required": ["title", "date", "owner", "backup"], "properties": {
            "title": s(), "date": { "type": "string", "format": "date" }, "owner": s(), "backup": s(),
        } },
        "NeedBody": { "type": "object", "required": ["text"], "properties": {
            "text": { "type": "string", "maxLength": 200 }, "public": { "type": "boolean" },
        } },
        "MessageBody": { "type": "object", "required": ["text"], "additionalProperties": false, "properties": {
            "text": { "type": "string", "minLength": 1, "maxLength": MAX_MESSAGE_CHARS,
                "description": "What to say. Blank, or longer than this, is refused (400)." },
        } },
        "SkipBody": { "type": "object", "additionalProperties": false, "properties": {
            "reason": { "type": "string", "maxLength": hub_lib::commitments::MAX_SKIP_REASON,
                "description": "Why it was skipped. Kept on the job's record. Blank is no reason." },
        } },
        "NeedCloseBody": { "type": "object", "required": ["outcome"], "properties": {
            "outcome": { "type": "string", "enum": ["filled", "withdrawn"] },
        } },
        "ListBody": { "type": "object", "properties": {
            "listed": { "type": "boolean", "description": "false takes it off. Left out: list it." },
            "summary": { "type": "string", "maxLength": 400 }, "place": { "type": "string", "maxLength": 80 },
            "address": { "type": "string", "maxLength": 160 },
            "url": { "type": "string", "description": "An https link." }, "image_url": { "type": "string", "description": "An https link." },
        } },
        "RecapBody": { "type": "object", "properties": {
            "published": { "type": "boolean", "description": "false takes it down. Left out: publish it." },
            "text": { "type": "string", "maxLength": 2000 }, "attended": { "type": "string", "maxLength": 40 },
        } },
        "BroadcastBody": { "type": "object", "properties": {
            "kind": { "type": "string", "enum": ["announcement", "recap", "correction"] },
        } },
        "Prefs": { "type": "object", "properties": {
            "email": { "type": "boolean", "description": "Reach me by email. Someone holding a job can't turn this off." },
            "announcements": { "type": "boolean", "description": "Upcoming events." },
            "recaps": { "type": "boolean", "description": "What happened at events." },
            "committees": { "type": "array", "items": s(), "description": "Committees whose news I asked for, by id." },
        } },
        "JoinBody": { "type": "object", "required": ["name", "address"], "properties": {
            "name": { "type": "string", "maxLength": 80 }, "address": { "type": "string", "format": "email" },
            "announcements": { "type": "boolean" }, "recaps": { "type": "boolean" },
            "committees": { "type": "array", "items": s() },
        } },
        "ReportBody": report_schema(),
        "AddressBody": { "type": "object", "required": ["address"], "additionalProperties": false, "properties": {
            "address": { "type": "string", "format": "email" },
        } },
        "Addresses": { "type": "object", "required": ["extra"], "properties": {
            "primary": { "type": ["string", "null"], "format": "email", "description": "Where the chapter's mail goes." },
            "extra": { "type": "array", "items": { "type": "string", "format": "email" },
                "description": "Other addresses that sign the caller in and identify their mail." },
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

    fn bearer(token: &str) -> axum::http::HeaderMap {
        let mut h = axum::http::HeaderMap::new();
        h.insert(axum::http::header::AUTHORIZATION, format!("Bearer {token}").parse().unwrap());
        h
    }

    async fn json_of(r: axum::response::Response) -> (StatusCode, serde_json::Value) {
        let status = r.status();
        let bytes = axum::body::to_bytes(r.into_body(), 1 << 20).await.unwrap();
        (status, serde_json::from_slice(&bytes).unwrap())
    }

    fn day(days: i64) -> String {
        (Utc::now() + chrono::Duration::days(days)).with_timezone(&chapter_offset()).format("%Y-%m-%d").to_string()
    }

    /// Slice 5's done-when, for writes: a registered client, with a session, does every write
    /// built so far, and each lands as the same act the hub's own page would record.
    #[tokio::test]
    async fn a_client_with_a_session_does_every_write_and_each_is_the_page_s_own_act() {
        let (_dir, s) = fresh_rest_state(None).await;
        let (nat, yem, pat, quinn) = (contact(&s, "Natalie Lead").await, contact(&s, "Yemaya Co").await,
            contact(&s, "Pat Partner").await, contact(&s, "Quinn Q").await);
        committee(&s, "Chapter leads", vec![nat.clone(), yem.clone()], vec![], true).await;
        let partners = committee(&s, "Partnerships", vec![pat.clone()], vec![quinn.clone()], false).await;
        let (client_id, key) = {
            let _serial = COMMITMENT_LOCK.lock().await;
            let c = register_client(&s, ClientBody { name: "Chapter site".into(),
                redirect_uris: vec!["https://site.example.org/cb".into()], origins: vec!["https://site.example.org".into()] })
                .await.expect("client")["client_id"].as_str().unwrap().to_string();
            (c, link_key_or_create(&s.paths.root).expect("key"))
        };
        let session = |p: &PartyRef| bearer(&signin::testing::session_for(&key, &p.party_id, &client_id, SignInBasis::Email, 0));
        let (as_pat, as_quinn, as_nat) = (session(&pat), session(&quinn), session(&nat));

        // A visitor can't write, and neither can a token the hub didn't make.
        let (st, v) = json_of(app_need_offer(State(s.clone()), Path("x".into()), axum::http::HeaderMap::new()).await).await;
        assert_eq!((st, v["result"].as_str()), (StatusCode::UNAUTHORIZED, Some("refused")));
        assert_eq!(json_of(app_need_offer(State(s.clone()), Path("x".into()), bearer("nope")).await).await.0, StatusCode::UNAUTHORIZED);

        // Plan: a goal, a milestone, a need.
        let (st, v) = json_of(app_plan_set(State(s.clone()), Path(partners.clone()), as_pat.clone(),
            Json(GoalBody { goal: "Two venues signed".into(), period: None })).await).await;
        assert_eq!((st, v["result"].as_str()), (StatusCode::OK, Some("recorded")), "{v}");
        assert!(v["record_index"].is_u64() && v["period"].is_string());
        // A member who doesn't lead the committee is refused, with the reason.
        let (st, v) = json_of(app_plan_set(State(s.clone()), Path(partners.clone()), as_quinn.clone(),
            Json(GoalBody { goal: "Not mine".into(), period: None })).await).await;
        assert_eq!((st, v["result"].as_str()), (StatusCode::FORBIDDEN, Some("refused")));
        assert!(v["error"].as_str().unwrap().contains("only a lead"));

        let (st, v) = json_of(app_milestone_add(State(s.clone()), Path(partners.clone()), as_pat.clone(),
            Json(MilestoneBody { title: "February venue booked".into(), date: day(20), owner: quinn.party_id.clone(),
                backup: pat.party_id.clone() })).await).await;
        assert_eq!((st, v["result"].as_str()), (StatusCode::OK, Some("recorded")), "{v}");
        let job = v["job_id"].as_str().unwrap().to_string();

        let (_, v) = json_of(app_need_post(State(s.clone()), Path(partners.clone()), as_pat.clone(),
            Json(NeedBody { text: "A venue for 60".into(), public: true })).await).await;
        assert_eq!(v["result"], "recorded");
        let need = v["need_id"].as_str().unwrap().to_string();

        // The record says how each arrived: through a session.
        let state = state_of(&s);
        assert_eq!(state.chapter.needs[&need].via, AckVia::Session);
        assert_eq!(state.chapter.plan(&partners, &current_period(Utc::now())).unwrap().via, AckVia::Session);

        // Offer, and close.
        let (_, v) = json_of(app_need_offer(State(s.clone()), Path(need.clone()), as_nat.clone()).await).await;
        assert_eq!(v["result"], "recorded");
        let (st, _) = json_of(app_need_offer(State(s.clone()), Path(need.clone()), as_nat.clone()).await).await;
        assert_eq!(st, StatusCode::CONFLICT, "one offer per person");
        let (st, _) = json_of(app_need_close(State(s.clone()), Path(need.clone()), as_quinn.clone(),
            Json(NeedCloseBody { outcome: NeedOutcome::Filled })).await).await;
        assert_eq!(st, StatusCode::FORBIDDEN);
        let (_, v) = json_of(app_need_close(State(s.clone()), Path(need.clone()), as_pat.clone(),
            Json(NeedCloseBody { outcome: NeedOutcome::Filled })).await).await;
        assert_eq!(v["result"], "recorded");

        // A job: its owner says yes, then done. Someone not named on it can't.
        let (st, _) = json_of(app_job_act(State(s.clone()), Path((job.clone(), "done".into())), as_nat.clone(), Default::default()).await).await;
        assert_eq!(st, StatusCode::FORBIDDEN);
        let (st, v) = json_of(app_job_act(State(s.clone()), Path((job.clone(), "ack".into())), as_quinn.clone(), Default::default()).await).await;
        assert_eq!((st, v["result"].as_str()), (StatusCode::OK, Some("recorded")), "{v}");
        assert!(state_of(&s).commitments[&job].owner_acknowledged(), "a session is the owner's own word");
        let (_, v) = json_of(app_job_act(State(s.clone()), Path((job.clone(), "done".into())), as_quinn.clone(), Default::default()).await).await;
        assert_eq!(v["result"], "recorded");
        assert_eq!(state_of(&s).commitments[&job].resolved.as_ref().map(|r| r.outcome), Some(Outcome::Done));
        assert_eq!(json_of(app_job_act(State(s.clone()), Path((job.clone(), "shout".into())), as_quinn.clone(), Default::default()).await).await.0,
            StatusCode::NOT_FOUND);

        // An event: planned, then closed.
        let (st, v) = json_of(app_event_plan(State(s.clone()), as_pat.clone(), Json(PlanBody { title: "Spring social".into(),
            date: day(60), time: "18:00".into(), committee_id: partners.clone(), owner: quinn.party_id.clone(),
            backup: pat.party_id.clone(), items: None })).await).await;
        assert_eq!((st, v["result"].as_str()), (StatusCode::OK, Some("recorded")), "{v}");
        let event = v["event_id"].as_str().unwrap().to_string();
        assert_eq!(state_of(&s).chapter.events[&event].via, AckVia::Session);
        assert_eq!(json_of(app_event_close(State(s.clone()), Path(event.clone()), as_nat.clone()).await).await.0, StatusCode::FORBIDDEN);
        let to = || Json(EventMoveBody { date: day(67), time: "19:00".into() });
        assert_eq!(json_of(app_event_move(State(s.clone()), Path(event.clone()), as_nat.clone(), to()).await).await.0, StatusCode::FORBIDDEN);
        let (st, v) = json_of(app_event_move(State(s.clone()), Path(event.clone()), as_quinn.clone(), to()).await).await;
        assert_eq!((st, v["result"].as_str(), v["list_has_old_date"].as_bool()), (StatusCode::OK, Some("recorded"), Some(false)), "{v}");
        assert_eq!(v["starts_at"], serde_json::json!(state_of(&s).chapter.events[&event].starts_at));
        assert_eq!(state_of(&s).chapter.events[&event].moves[0].via, AckVia::Session);
        assert_eq!(json_of(app_event_close(State(s.clone()), Path(event.clone()), as_quinn.clone()).await).await.1["result"], "recorded");

        // The same key, the same person: the first answer again, and nothing new recorded.
        let mut keyed = as_pat.clone();
        keyed.insert("idempotency-key", "abc-123".parse().unwrap());
        let post = || app_need_post(State(s.clone()), Path(partners.clone()), keyed.clone(),
            Json(NeedBody { text: "Speakers for March".into(), public: false }));
        let (_, first) = json_of(post().await).await;
        let (_, again) = json_of(post().await).await;
        assert_eq!(first, again);
        assert_eq!(state_of(&s).chapter.needs.values().filter(|n| n.text == "Speakers for March").count(), 1);
        // The same key on a different request is refused, not answered with the first one's answer.
        let mut changed = keyed.clone();
        changed.insert(REQUEST_DIGEST, "another-request".parse().unwrap());
        let (st, v) = json_of(app_need_post(State(s.clone()), Path(partners.clone()), changed,
            Json(NeedBody { text: "Something else entirely".into(), public: false })).await).await;
        assert_eq!((st, v["result"].as_str()), (StatusCode::UNPROCESSABLE_ENTITY, Some("refused")), "{v}");
        assert!(!state_of(&s).chapter.needs.values().any(|n| n.text == "Something else entirely"));

        // Two requests with one key at the same moment (a retry after a timeout): exactly one acts.
        // Both are started while the hub's write lock is held, so both have passed the key check
        // before either can act. Without the claim, both would post.
        let mut racing = as_pat.clone();
        racing.insert("idempotency-key", "race-1".parse().unwrap());
        let held = COMMITMENT_LOCK.lock().await;
        let spawn_one = || {
            let (s, partners, racing) = (s.clone(), partners.clone(), racing.clone());
            tokio::spawn(async move {
                json_of(app_need_post(State(s), Path(partners), racing, Json(NeedBody { text: "A banner".into(), public: false })).await).await
            })
        };
        let (a, b) = (spawn_one(), spawn_one());
        tokio::time::sleep(std::time::Duration::from_millis(150)).await;
        drop(held);
        let (a, b) = (a.await.unwrap(), b.await.unwrap());
        let mut statuses = [a.0, b.0];
        statuses.sort();
        assert_eq!(statuses, [StatusCode::OK, StatusCode::CONFLICT], "{a:?} {b:?}");
        assert_eq!(state_of(&s).chapter.needs.values().filter(|n| n.text == "A banner").count(), 1);
        // Once it has answered, the retry gets that answer.
        let (st, v) = json_of(app_need_post(State(s.clone()), Path(partners.clone()), racing.clone(),
            Json(NeedBody { text: "A banner".into(), public: false })).await).await;
        assert_eq!((st, v["result"].as_str()), (StatusCode::OK, Some("recorded")));
        assert_eq!(state_of(&s).chapter.needs.values().filter(|n| n.text == "A banner").count(), 1);

        // The same key from someone else is their own request.
        let mut other = as_nat.clone();
        other.insert("idempotency-key", "abc-123".parse().unwrap());
        let (_, theirs) = json_of(app_need_post(State(s.clone()), Path(partners.clone()), other,
            Json(NeedBody { text: "A projector".into(), public: false })).await).await;
        assert_ne!(theirs["need_id"], first["need_id"]);

        // Under a law that asks for more than a session, the write waits, and a second lead
        // confirms it through the contract too.
        *s.law.write().await = Some(serde_yaml::from_str(
            "version: \"1.0.0\"\nnorms:\n  - id: NEEDS-A-KEY\n    selector: r6.resource.evidence_rank\n    operator: \"<\"\n    value: 3\n    decision: escalate\n    priority: 50\n  - id: ONLY-NEEDS\n    selector: r6.request.action\n    operator: \"!=\"\n    value: committee_need_posted\n    decision: allow\n    priority: 60\n").unwrap());
        let (st, v) = json_of(app_need_post(State(s.clone()), Path(partners.clone()), as_pat.clone(),
            Json(NeedBody { text: "A van".into(), public: false })).await).await;
        assert_eq!((st, v["result"].as_str()), (StatusCode::ACCEPTED, Some("waiting")), "{v}");
        let pid = v["proposal_id"].as_str().unwrap().to_string();
        assert_eq!(json_of(app_proposal_act(State(s.clone()), Path((pid.clone(), "confirm".into())), as_pat.clone()).await).await.0,
            StatusCode::FORBIDDEN, "the proposer can't confirm their own");
        let (st, v) = json_of(app_proposal_act(State(s.clone()), Path((pid.clone(), "confirm".into())), as_nat.clone()).await).await;
        assert_eq!((st, v["result"].as_str()), (StatusCode::OK, Some("recorded")), "{v}");
        assert!(state_of(&s).chapter.needs.values().any(|n| n.text == "A van"));
        *s.law.write().await = None;

        // Signing out everywhere ends this very session.
        let (_, v) = json_of(app_signout(State(s.clone()), as_pat.clone()).await).await;
        assert_eq!(v["result"], "recorded");
        assert_eq!(json_of(app_need_offer(State(s.clone()), Path(need.clone()), as_pat.clone()).await).await.0, StatusCode::UNAUTHORIZED);

        // A chapter link works as a bearer too, weighed as a link.
        let link = bearer(&mint_home(&key, &yem.party_id, Utc::now()));
        let (_, v) = json_of(app_plan_set(State(s.clone()), Path(partners.clone()), link,
            Json(GoalBody { goal: "Three venues signed".into(), period: None })).await).await;
        assert_eq!(v["result"], "recorded");
        assert_eq!(state_of(&s).chapter.plan(&partners, &current_period(Utc::now())).unwrap().via, AckVia::Link);
    }

    /// The chapter's checklist through the real router: any chapter person reads it, a chapter
    /// lead sets it with the starter file as it is, and under a law that asks for two leads it
    /// waits for the second.
    #[tokio::test]
    async fn the_checklist_is_read_by_the_chapter_and_set_by_its_leads() {
        use axum::http::{header, Method, Request};
        use tower::ServiceExt;
        let (_dir, s) = fresh_rest_state(None).await;
        let (nat, yem, quinn) = (contact(&s, "Natalie Lead").await, contact(&s, "Yemaya Co").await, contact(&s, "Quinn Q").await);
        committee(&s, "Chapter leads", vec![nat.clone(), yem.clone()], vec![], true).await;
        committee(&s, "Partnerships", vec![yem.clone()], vec![quinn.clone()], false).await;
        let key = link_key_or_create(&s.paths.root).unwrap();
        let app = crate::rest::router(s.clone());
        let call = |method: Method, who: Option<&PartyRef>, body: Option<String>, idem: Option<&str>| {
            let mut req = Request::builder().method(method).uri("/app/v1/checklist");
            if let Some(p) = who {
                req = req.header(header::AUTHORIZATION, format!("Bearer {}", mint_home(&key, &p.party_id, Utc::now())));
            }
            if let Some(k) = idem {
                req = req.header("idempotency-key", k);
            }
            let req = match body {
                Some(b) => req.header(header::CONTENT_TYPE, "application/json").body(axum::body::Body::from(b)),
                None => req.body(axum::body::Body::empty()),
            }.unwrap();
            let app = app.clone();
            async move {
                let r = app.oneshot(req).await.unwrap();
                let st = r.status();
                let bytes = axum::body::to_bytes(r.into_body(), 1 << 20).await.unwrap();
                (st, serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null))
            }
        };
        // A visitor isn't told; a chapter person sees the built-in one.
        assert_eq!(call(Method::GET, None, None, None).await.0, StatusCode::UNAUTHORIZED);
        let (st, v) = call(Method::GET, Some(&quinn), None, None).await;
        assert_eq!((st, v["custom"].as_bool(), v["steps"].as_array().map(Vec::len)), (StatusCode::OK, Some(false), Some(5)), "{v}");
        assert_eq!(v["steps"][1], serde_json::json!({ "id": "venue", "label": "Venue and sponsors confirmed",
            "days_before": 21, "team": "partnership" }));

        // The starter file, as it is, from a chapter lead; not from someone who isn't one.
        let starter = include_str!("../../../../../examples/chapter/checklist-starter.json").to_string();
        let (st, v) = call(Method::POST, Some(&quinn), Some(starter.clone()), None).await;
        assert_eq!((st, v["result"].as_str()), (StatusCode::FORBIDDEN, Some("refused")), "{v}");
        let (st, first) = call(Method::POST, Some(&nat), Some(starter.clone()), Some("checklist-1")).await;
        assert_eq!((st, first["result"].as_str(), first["steps"].as_u64()), (StatusCode::OK, Some("recorded"), Some(34)), "{first}");
        let (_, again) = call(Method::POST, Some(&nat), Some(starter.clone()), Some("checklist-1")).await;
        assert_eq!(again, first, "a repeat under the same key records nothing new");
        let sets = || s.ledger.try_lock().unwrap().entries().iter().filter(|e| e.event.kind() == "chapter_checklist_set").count();
        assert_eq!(sets(), 1);
        let (_, v) = call(Method::GET, Some(&quinn), None, None).await;
        assert_eq!((v["custom"].as_bool(), v["steps"].as_array().map(Vec::len)), (Some(true), Some(34)));
        assert_eq!(v["steps"][17], serde_json::json!({ "id": "venue-access", "label": "Confirm access time and door entry",
            "days_before": 7, "optional": true }));

        // A step with a field the hub doesn't know is refused, not read as something else.
        let typo = r#"{ "steps": [ { "id": "a", "label": "A", "days_before": 1, "optinal": true } ] }"#.to_string();
        assert!(call(Method::POST, Some(&nat), Some(typo), None).await.0.is_client_error());

        // The chapter's law decides: under one that asks for a second lead, it waits.
        *s.law.write().await = Some(serde_yaml::from_str(
            "version: \"1.0.0\"\nnorms:\n  - id: TWO-LEADS-FOR-THE-CHECKLIST\n    selector: r6.request.action\n    operator: \"==\"\n    value: chapter_checklist_set\n    decision: escalate\n    priority: 50\n").unwrap());
        let short = r#"{ "steps": [ { "id": "leads", "label": "Name two event leads", "days_before": 56 } ] }"#.to_string();
        let (st, v) = call(Method::POST, Some(&nat), Some(short), None).await;
        assert_eq!((st, v["result"].as_str()), (StatusCode::ACCEPTED, Some("waiting")), "{v}");
        assert_eq!(checklist_steps(&state_of(&s)).len(), 34, "nothing changes while it waits");
        let pid = v["proposal_id"].as_str().unwrap().to_string();
        let waiting = waiting_view(&state_of(&s), &ContactBook::default(), &load_waiting(&s.paths.root).unwrap(), &yem.party_id, Utc::now());
        assert_eq!(waiting.iter().find(|w| w.proposal_id == pid).map(|w| (w.summary.as_str(), w.can_confirm)),
            Some(("Set the chapter's event checklist: 1 steps", true)));
        assert_eq!(json_of(app_proposal_act(State(s.clone()), Path((pid.clone(), "confirm".into())), bearer(&mint_home(&key, &quinn.party_id, Utc::now()))).await).await.0,
            StatusCode::FORBIDDEN, "a committee lead isn't a chapter lead");
        // #1091: the second lead reads what they confirm. A rival proposal with the same count but
        // a different job, day and team is a different item to the confirmer, on the page and in
        // the API, and confirming one records exactly the steps it showed.
        let rival = r#"{ "steps": [ { "id": "venue", "label": "Book the venue", "days_before": 21, "team": "partnership" } ] }"#.to_string();
        let (st, v) = call(Method::POST, Some(&nat), Some(rival), None).await;
        assert_eq!((st, v["result"].as_str()), (StatusCode::ACCEPTED, Some("waiting")), "{v}");
        let rival_pid = v["proposal_id"].as_str().unwrap().to_string();
        let waiting = waiting_view(&state_of(&s), &ContactBook::default(), &load_waiting(&s.paths.root).unwrap(), &yem.party_id, Utc::now());
        let steps_of = |p: &str| waiting.iter().find(|w| w.proposal_id == p).and_then(|w| w.checklist.clone()).unwrap();
        let summary_of = |p: &str| waiting.iter().find(|w| w.proposal_id == p).map(|w| w.summary.clone()).unwrap();
        assert_eq!(summary_of(&pid), summary_of(&rival_pid), "the counts alone can't tell them apart");
        assert_ne!(steps_of(&pid), steps_of(&rival_pid));
        assert_eq!(steps_of(&rival_pid).iter().map(step_line).collect::<Vec<_>>(),
            vec!["Book the venue, 21 days before, team: partnership".to_string()]);
        assert_eq!(step_line(&hub_lib::chapter::ChecklistStep { id: "x".into(), label: "Cater".into(), days_before: -1, team: None, optional: true, audience: None, skippable: false }),
            "Cater, 1 day after, optional");
        assert_eq!(step_line(&hub_lib::chapter::ChecklistStep { id: "x".into(), label: "Recap".into(), days_before: -5,
            team: Some("partnership".into()), optional: true, audience: Some(vec!["partnership".into(), "chapter-leads".into()]), skippable: true }),
            "Recap, 5 days after, team: partnership, seen by: partnership, chapter-leads, optional, skippable");
        let page = waiting_section("tok", &waiting);
        assert!(page.contains("<li>Name two event leads, 56 days before</li>"), "{page}");
        assert!(page.contains("<li>Book the venue, 21 days before, team: partnership</li>"), "{page}");
        let api = serde_json::to_value(&waiting).unwrap();
        let rival_json = api.as_array().unwrap().iter().find(|w| w["proposal_id"] == rival_pid.as_str()).unwrap();
        assert_eq!(rival_json["checklist"], serde_json::json!([{ "id": "venue", "label": "Book the venue",
            "days_before": 21, "team": "partnership" }]));
        let shown = steps_of(&rival_pid);
        let (st, v) = json_of(app_proposal_act(State(s.clone()), Path((rival_pid, "confirm".into())), bearer(&mint_home(&key, &yem.party_id, Utc::now()))).await).await;
        assert_eq!((st, v["result"].as_str()), (StatusCode::OK, Some("recorded")), "{v}");
        assert_eq!(state_of(&s).chapter.checklist.as_ref().map(|c| c.steps.clone()), Some(shown), "what was shown is what was set");

        let (st, v) = json_of(app_proposal_act(State(s.clone()), Path((pid, "confirm".into())), bearer(&mint_home(&key, &yem.party_id, Utc::now()))).await).await;
        assert_eq!((st, v["result"].as_str()), (StatusCode::OK, Some("recorded")), "{v}");
        let state = state_of(&s);
        assert_eq!(state.chapter.checklist.as_ref().map(|c| c.steps.len()), Some(1));
        assert_eq!(state.chapter.checklist.as_ref().map(|c| c.steps[0].id.as_str()), Some("leads"));
        *s.law.write().await = None;

        // A step may name its audience: stored as sent, and returned as it was set. A step without
        // one reads exactly as before.
        let seen = r#"{ "steps": [ { "id": "leads", "label": "Name two event leads", "days_before": 56 },
            { "id": "partner-recap", "label": "Send partner activation recap", "days_before": -5, "team": "partnership",
              "optional": true, "audience": ["partnership", "chapter-leads"], "skippable": true } ] }"#.to_string();
        let (st, v) = call(Method::POST, Some(&nat), Some(seen), None).await;
        assert_eq!((st, v["result"].as_str()), (StatusCode::OK, Some("recorded")), "{v}");
        let (_, v) = call(Method::GET, Some(&quinn), None, None).await;
        assert_eq!(v["steps"], serde_json::json!([{ "id": "leads", "label": "Name two event leads", "days_before": 56 },
            { "id": "partner-recap", "label": "Send partner activation recap", "days_before": -5, "team": "partnership",
              "optional": true, "audience": ["partnership", "chapter-leads"], "skippable": true }]));
        // A bad audience is refused with a 400 that says why, and the checklist stays as it is.
        for (audience, why) in [("[]", "1 to 8 roles"), (r#"["Partnership"]"#, "must be 1 to 32"),
            (r#"["partnership", "partnership"]"#, "named twice"),
            (r#"["a","b","c","d","e","f","g","h","i"]"#, "1 to 8 roles")] {
            let bad = format!(r#"{{ "steps": [ {{ "id": "a", "label": "A", "days_before": 1, "audience": {audience} }} ] }}"#);
            let (st, v) = call(Method::POST, Some(&nat), Some(bad), None).await;
            assert_eq!(st, StatusCode::BAD_REQUEST, "{audience}: {v}");
            assert!(v.to_string().contains(why), "{audience}: {v}");
        }
        let not_a_bool = r#"{ "steps": [ { "id": "a", "label": "A", "days_before": 1, "skippable": "yes" } ] }"#.to_string();
        assert!(call(Method::POST, Some(&nat), Some(not_a_bool), None).await.0.is_client_error());
        let typo = r#"{ "steps": [ { "id": "a", "label": "A", "days_before": 1, "skipable": true } ] }"#.to_string();
        assert!(call(Method::POST, Some(&nat), Some(typo), None).await.0.is_client_error(), "a misspelt skippable is refused");
        let not_a_list = r#"{ "steps": [ { "id": "a", "label": "A", "days_before": 1, "audience": "partnership" } ] }"#.to_string();
        assert!(call(Method::POST, Some(&nat), Some(not_a_list), None).await.0.is_client_error());
        assert_eq!(checklist_steps(&state_of(&s)).len(), 2);
    }

    /// Through the real router: a key is held to the route and body it was first used with, and
    /// the digest is the hub's own, whatever header the client sends.
    #[tokio::test]
    async fn a_key_is_bound_to_its_request_through_the_router() {
        use axum::http::{header, Method, Request};
        use tower::ServiceExt;
        let (_dir, s) = fresh_rest_state(None).await;
        let pat = contact(&s, "Pat Partner").await;
        let quinn = contact(&s, "Quinn Q").await;
        let partners = committee(&s, "Partnerships", vec![pat.clone()], vec![quinn.clone()], false).await;
        let key = link_key_or_create(&s.paths.root).unwrap();
        let token = mint_home(&key, &pat.party_id, Utc::now());
        let app = crate::rest::router(s.clone());
        let post = |idem: &str, text: &str, forged: Option<&str>| {
            let mut req = Request::builder().method(Method::POST).uri(format!("/app/v1/committees/{partners}/needs"))
                .header(header::AUTHORIZATION, format!("Bearer {token}")).header(header::CONTENT_TYPE, "application/json")
                .header("idempotency-key", idem);
            if let Some(f) = forged {
                req = req.header(REQUEST_DIGEST, f);
            }
            let body = serde_json::json!({ "text": text }).to_string();
            let app = app.clone();
            async move {
                let r = app.oneshot(req.body(axum::body::Body::from(body)).unwrap()).await.unwrap();
                let st = r.status();
                let v: serde_json::Value = serde_json::from_slice(&axum::body::to_bytes(r.into_body(), 1 << 20).await.unwrap()).unwrap();
                (st, v)
            }
        };
        let (st, first) = post("router-key-1", "Chairs for forty", None).await;
        assert_eq!((st, first["result"].as_str()), (StatusCode::OK, Some("recorded")), "{first}");
        let (_, again) = post("router-key-1", "Chairs for forty", None).await;
        assert_eq!(again, first, "the same request gets the first answer");
        // A different body under the same key is refused, and posts nothing.
        let (st, v) = post("router-key-1", "Tables for forty", None).await;
        assert_eq!((st, v["result"].as_str()), (StatusCode::UNPROCESSABLE_ENTITY, Some("refused")), "{v}");
        // Nor can a client mark itself as the agent door: that header is dropped too, so the
        // record says what the caller really showed.
        let app2 = app.clone();
        let r = app2.oneshot(Request::builder().method(Method::POST).uri(format!("/app/v1/committees/{partners}/needs"))
            .header(header::AUTHORIZATION, format!("Bearer {token}")).header(header::CONTENT_TYPE, "application/json")
            .header(AGENT_DOOR, "1").body(axum::body::Body::from(serde_json::json!({ "text": "Chairs for forty" }).to_string())).unwrap())
            .await.unwrap();
        assert_eq!(r.status(), StatusCode::OK);
        assert!(state_of(&s).chapter.needs.values().all(|n| n.via == AckVia::Link));
        // The client can't supply the digest: its header is dropped and the hub's own is used.
        let (st, _) = post("router-key-1", "Tables for forty", Some("anything")).await;
        assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY);
        let needs = state_of(&s).chapter.needs.values().map(|n| n.text.clone()).collect::<Vec<_>>();
        assert_eq!(needs, vec!["Chairs for forty".to_string(), "Chairs for forty".to_string()]);
    }

    /// An unregistered origin gets no CORS answer; a registered one does, and never with
    /// credentials allowed.
    #[tokio::test]
    async fn only_a_registered_origin_gets_a_browser_answer() {
        use axum::http::{header, Method, Request};
        use tower::ServiceExt;
        let (_dir, s) = fresh_rest_state(None).await;
        {
            let _serial = COMMITMENT_LOCK.lock().await;
            register_client(&s, ClientBody { name: "Chapter site".into(), redirect_uris: vec!["https://site.example.org/cb".into()],
                origins: vec!["https://site.example.org".into()] }).await.expect("client");
        }
        let app = crate::rest::router(s.clone());
        let call = |method: Method, path: &str, origin: Option<&str>| {
            let mut req = Request::builder().method(method).uri(path);
            if let Some(o) = origin {
                req = req.header(header::ORIGIN, o);
            }
            app.clone().oneshot(req.body(axum::body::Body::empty()).unwrap())
        };
        let acao = |r: &axum::response::Response| r.headers().get(header::ACCESS_CONTROL_ALLOW_ORIGIN).map(|v| v.to_str().unwrap().to_string());

        // The registered origin: its own name back, on a read and on a preflight.
        let r = call(Method::GET, "/app/v1/chapter", Some("https://site.example.org")).await.unwrap();
        assert_eq!((r.status(), acao(&r).as_deref()), (StatusCode::OK, Some("https://site.example.org")));
        assert!(r.headers().get(header::ACCESS_CONTROL_ALLOW_CREDENTIALS).is_none(), "never with credentials");
        let r = call(Method::OPTIONS, "/app/v1/committees/x/needs", Some("https://site.example.org")).await.unwrap();
        assert_eq!(r.status(), StatusCode::NO_CONTENT);
        assert!(r.headers().get(header::ACCESS_CONTROL_ALLOW_HEADERS).unwrap().to_str().unwrap().contains("Idempotency-Key"));
        let r = call(Method::OPTIONS, "/oauth/token", Some("https://site.example.org")).await.unwrap();
        assert_eq!(acao(&r).as_deref(), Some("https://site.example.org"));

        // Any other origin: the read still answers (a server may call), but with no CORS header,
        // so a browser shows the page nothing. A preflight is refused.
        for other in ["https://evil.example", "https://site.example.org:8443", "http://site.example.org", "null"] {
            let r = call(Method::GET, "/app/v1/chapter", Some(other)).await.unwrap();
            assert_eq!((r.status(), acao(&r)), (StatusCode::OK, None), "{other}");
            let r = call(Method::OPTIONS, "/app/v1/committees/x/needs", Some(other)).await.unwrap();
            assert_eq!((r.status(), acao(&r)), (StatusCode::FORBIDDEN, None), "{other}");
        }
        // No origin at all (a server, curl): untouched.
        let r = call(Method::GET, "/app/v1/chapter", None).await.unwrap();
        assert_eq!((r.status(), acao(&r)), (StatusCode::OK, None));
        // Paths outside the contract never get a CORS answer, even for the registered origin.
        let r = call(Method::GET, "/c.css", Some("https://site.example.org")).await.unwrap();
        assert_eq!(acao(&r), None);
    }
    /// PRD_JOINED_SITE_ROLE_SCOPED_VISIBILITY §7 Q6, through the real router: a job opened from a
    /// skippable step can be skipped by its owner, backup, a committee lead or a chapter lead, as a
    /// recorded act with who, the capacity, when and why. It closes as skipped, not done; any
    /// other job is refused with a 409 that says why. The job read says which jobs may be skipped,
    /// and the contract lists the route.
    #[tokio::test]
    async fn a_skippable_step_s_job_is_skipped_as_a_recorded_act() {
        use axum::http::{header, Method, Request};
        use tower::ServiceExt;
        let (_dir, s) = fresh_rest_state(None).await;
        let (nat, yem, pat, quinn, olu) = (contact(&s, "Natalie Lead").await, contact(&s, "Yemaya Co").await,
            contact(&s, "Pat Partner").await, contact(&s, "Quinn Q").await, contact(&s, "Olu Other").await);
        committee(&s, "Chapter leads", vec![nat.clone(), yem.clone()], vec![], true).await;
        let partners = committee(&s, "Partnerships", vec![pat.clone()], vec![quinn.clone(), olu.clone()], false).await;
        let key = link_key_or_create(&s.paths.root).unwrap();
        let app = crate::rest::router(s.clone());
        let call = |method: Method, path: String, who: &PartyRef, body: Option<String>, idem: Option<&str>| {
            let mut req = Request::builder().method(method).uri(path)
                .header(header::AUTHORIZATION, format!("Bearer {}", mint_home(&key, &who.party_id, Utc::now())));
            if let Some(k) = idem {
                req = req.header("idempotency-key", k);
            }
            let req = match body {
                Some(b) => req.header(header::CONTENT_TYPE, "application/json").body(axum::body::Body::from(b)),
                None => req.body(axum::body::Body::empty()),
            }.unwrap();
            let app = app.clone();
            async move {
                let r = app.oneshot(req).await.unwrap();
                let st = r.status();
                let bytes = axum::body::to_bytes(r.into_body(), 1 << 20).await.unwrap();
                (st, serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null))
            }
        };
        let steps = r#"{ "steps": [ { "id": "venue", "label": "Book the venue", "days_before": 21 },
            { "id": "debrief", "label": "Debrief", "days_before": -3, "skippable": true },
            { "id": "photos", "label": "Photos", "days_before": -1, "skippable": true } ] }"#.to_string();
        let (st, v) = call(Method::POST, "/app/v1/checklist".into(), &nat, Some(steps), None).await;
        assert_eq!((st, v["result"].as_str()), (StatusCode::OK, Some("recorded")), "{v}");
        let plan = serde_json::json!({ "title": "Winter social", "date": day(30), "time": "18:00", "committee_id": partners,
            "owner": quinn.party_id, "backup": pat.party_id }).to_string();
        let (st, v) = call(Method::POST, "/app/v1/events".into(), &pat, Some(plan), None).await;
        assert_eq!((st, v["result"].as_str()), (StatusCode::OK, Some("recorded")), "{v}");
        let event = v["event_id"].as_str().unwrap().to_string();
        let job = |step: &str| state_of(&s).commitments.values()
            .find(|c| c.step_id.as_deref() == Some(step)).map(|c| c.commitment_id.clone()).expect("a job per step");
        let (venue, debrief, photos) = (job("venue"), job("debrief"), job("photos"));

        // The job read says which ones may be skipped.
        let (_, me) = call(Method::GET, "/app/v1/me".into(), &quinn, None, None).await;
        let listed: Vec<serde_json::Value> = ["needs_me", "mine", "backing"].iter()
            .flat_map(|k| me[*k].as_array().cloned().unwrap_or_default()).collect();
        let skippable_of = |id: &str| listed.iter().find(|j| j["job_id"] == id).map(|j| j["skippable"].clone());
        assert_eq!(skippable_of(&debrief), Some(serde_json::json!(true)), "{me}");
        assert_eq!(skippable_of(&venue), Some(serde_json::json!(false)), "{me}");

        // A step that isn't skippable: refused, with why, and nothing recorded.
        let skip = |id: &str| format!("/app/v1/jobs/{id}/skip");
        let (st, v) = call(Method::POST, skip(&venue), &quinn, None, None).await;
        assert_eq!((st, v["result"].as_str()), (StatusCode::CONFLICT, Some("refused")), "{v}");
        assert!(v["error"].as_str().unwrap().contains("can't be skipped"), "{v}");
        assert!(state_of(&s).commitments[&venue].is_open());
        // Someone not named on it, and no chapter lead: refused.
        let (st, _) = call(Method::POST, skip(&debrief), &olu, None, None).await;
        assert_eq!(st, StatusCode::FORBIDDEN);
        // A reason too long, or a field the hub doesn't know: refused.
        let long = serde_json::json!({ "reason": "x".repeat(501) }).to_string();
        assert_eq!(call(Method::POST, skip(&debrief), &quinn, Some(long), None).await.0, StatusCode::BAD_REQUEST);
        assert!(call(Method::POST, skip(&debrief), &quinn, Some(r#"{ "why": "no" }"#.into()), None).await.0.is_client_error());
        assert!(state_of(&s).commitments[&debrief].is_open());

        // The owner skips it, with a reason, under a key: recorded once.
        let body = serde_json::json!({ "reason": "  Small turnout, nothing to debrief.  " }).to_string();
        let (st, first) = call(Method::POST, skip(&debrief), &quinn, Some(body.clone()), Some("skip-1")).await;
        assert_eq!((st, first["result"].as_str(), first["state"].as_str()), (StatusCode::OK, Some("recorded"), Some("skipped")), "{first}");
        let (_, again) = call(Method::POST, skip(&debrief), &quinn, Some(body), Some("skip-1")).await;
        assert_eq!(again, first, "a repeat under the same key records nothing new");
        let c = state_of(&s).commitments[&debrief].clone();
        let r = c.resolved.as_ref().expect("closed");
        assert!(!c.is_open(), "closed, so no nudge goes out for it again");
        assert_eq!((r.outcome, r.by.as_str(), r.reason.as_deref(), r.as_role.as_deref()),
            (Outcome::Skipped, quinn.party_id.as_str(), Some("Small turnout, nothing to debrief."), Some("owner")));
        {
            let l = s.ledger.lock().await;
            let skips = l.entries().iter().filter(|e| matches!(&e.event,
                HubEvent::CommitmentResolved { outcome: Outcome::Skipped, .. })).count();
            assert_eq!(skips, 1, "one act on the record");
        }
        // Once skipped, it takes no more answers.
        assert_eq!(call(Method::POST, skip(&debrief), &quinn, None, Some("skip-2")).await.0, StatusCode::CONFLICT);
        assert_eq!(call(Method::POST, format!("/app/v1/jobs/{debrief}/done"), &quinn, None, None).await.0, StatusCode::CONFLICT);

        // A chapter lead who isn't named on the job may skip one too, with no body at all.
        let (st, v) = call(Method::POST, skip(&photos), &nat, None, None).await;
        assert_eq!((st, v["result"].as_str()), (StatusCode::OK, Some("recorded")), "{v}");
        assert_eq!(state_of(&s).commitments[&photos].resolved.as_ref().and_then(|r| r.as_role.clone()).as_deref(), Some("chapter-lead"));

        // The event's checklist shows them as skipped, distinct from done, and the record says who and why.
        let (st, ev) = call(Method::GET, format!("/app/v1/events/{event}"), &pat, None, None).await;
        assert_eq!(st, StatusCode::OK, "{ev}");
        let state_of_item = |id: &str| ev["items"].as_array().unwrap().iter().find(|i| i["job_id"] == id).map(|i| i["state"].clone());
        assert_eq!(state_of_item(&debrief), Some(serde_json::json!("skipped")));
        assert_eq!(state_of_item(&venue), Some(serde_json::json!("on_track")));
        assert_eq!(ev["counts"]["done"], 0, "a skip is not done");
        let record = ev["record"].to_string();
        assert!(record.contains("Debrief: Skipped by Quinn: Small turnout, nothing to debrief."), "{record}");
        assert!(record.contains("Photos: Skipped by Natalie."), "{record}");

        // The contract lists the route, with its optional body, and the job's flag and state.
        let (_, api) = call(Method::GET, "/app/v1/openapi.json".into(), &pat, None, None).await;
        let op = &api["paths"]["/app/v1/jobs/{job_id}/skip"]["post"];
        assert_eq!(op["operationId"], "postSkipJob", "{op}");
        assert_eq!(op["requestBody"]["required"], false);
        assert!(api["components"]["schemas"]["SkipBody"]["properties"]["reason"].is_object());
        assert!(api.to_string().contains("\"skipped\""));
        assert!(api["components"]["schemas"]["Job"]["properties"]["skippable"].is_object(), "{}", api["components"]["schemas"]["Job"]);
    }
}
