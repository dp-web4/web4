//! Evidence in front of law, and the second hand (`hub/docs/PRD_CHAPTER_LEADS_ASKS.md` §3.2, §3.3).
//!
//! The hub evaluates identity; it never provides it. Every chapter act arrives with **evidence**:
//! a link, an agent link, a session, a key in the person's browser. Before the act is stored, the
//! chapter's law is asked, and it sees the evidence as `r6.resource.evidence` (the class) and
//! `r6.resource.evidence_rank` (a number, so a norm can say `<`).
//!
//! | Law says | What happens |
//! |---|---|
//! | allow | the act is recorded |
//! | escalate | the act **waits for a second hand**: another holder of the role confirms it |
//! | deny | refused; nothing is stored |
//!
//! **Nothing that works from a link today gets harder.** A law that says nothing about evidence
//! leaves every act as it was. The one exception is a short list of built-in floors
//! ([`builtin_floor`]) for acts where silence must not mean allow.
//!
//! A waiting act is stored like a page proposal: its content in the operator's proposals file,
//! its digest on the record. Confirming carries out exactly that act, by its digest.
//!
//! **The 7-day limit is the caller's.** `ch::check` has no clock, so it can't refuse a stale
//! confirmation. Every path that confirms goes through [`confirm_act`], which reads the proposal
//! with `waiting()`. A new path that writes a confirmation must do the same.
//!
//! **The law is asked twice:** when the act is proposed, and again when it is confirmed. An act
//! the law has come to deny while it waited is not carried in on the old answer.

use super::*;
use hub_lib::chapter::{self as chx, ActProposal};
use hub_lib::law::{Decision, Operator, R6Request};
use serde::{Deserialize, Serialize};

/// What the caller showed the hub, and how the hub reads its strength. The rank is the class's
/// own unless something lowers it: a session a person got by showing only a link is a session,
/// and ranks as a link (§4.7).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Evidence {
    pub via: AckVia,
    pub rank: u8,
}

impl From<AckVia> for Evidence {
    fn from(via: AckVia) -> Self {
        Evidence { via, rank: via.evidence_rank() }
    }
}

/// What became of an act the hub was asked to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ActOutcome {
    /// Recorded, at this index.
    Recorded { index: u64 },
    /// The chapter's law sent it to a second person. `can_step_up`: the same person could do it
    /// alone on stronger evidence (the key in their own browser).
    Waiting { proposal_id: String, norm: String, can_step_up: bool },
}

impl ActOutcome {
    pub(crate) fn index(&self) -> Option<u64> {
        match self {
            ActOutcome::Recorded { index } => Some(*index),
            ActOutcome::Waiting { .. } => None,
        }
    }

    /// What a volunteer is told.
    pub(crate) fn words(&self, done: &str) -> String {
        match self {
            ActOutcome::Recorded { .. } => done.to_string(),
            ActOutcome::Waiting { .. } =>
                "It's waiting for a second lead to confirm it. They'll see it on their chapter page.".to_string(),
        }
    }
}

/// The least evidence rank one person needs to do `action` alone when the chapter's law doesn't
/// name the action. Below it, the act waits for a second hand.
///
/// These are the acts where "silence is allow" would be wrong: irreversible, and reaching many
/// people. The starter chapter law writes the same floors down as norms, so a chapter can read
/// them and change them; a law that names the action decides alone.
pub(crate) fn builtin_floor(action: &str) -> Option<u8> {
    match action {
        // A broadcast mails many people and can't be unsent (§4.5). From a link or a session it
        // waits for a second lead; with the person's own key they send alone.
        "chapter_broadcast_sent" => Some(3),
        _ => None,
    }
}

/// An act that puts other people on jobs mails each of them. An assistant holding only its
/// person's link doesn't do that by itself (`PRD_CHAPTER_LEADS_ASKS.md` §3.3: an agent never
/// sends a message to other people alone). These acts are several records, not one, so they
/// can't wait for a second hand yet: from an assistant they are refused, and its person does
/// them from their own page.
pub(crate) fn not_an_assistant_alone(via: AckVia, what: &str) -> Result<(), ApiError> {
    if via == AckVia::AgentLink {
        return Err(ApiError { status: StatusCode::FORBIDDEN, message: format!(
            "an assistant can't {what} by itself: it puts other people on jobs, or changes their dates, and emails them. Its person does that from their own chapter page") });
    }
    Ok(())
}

/// How a notice names who did something: the person, or their assistant when the act came by
/// an agent link. The record says `agent_link`; what people are told says the same.
pub(crate) fn acted_as(name: &str, via: AckVia) -> String {
    if via == AckVia::AgentLink { format!("{name}'s assistant") } else { name.to_string() }
}

/// Whether `law` has a norm about `action` by name: `r6.request.action == <action>` or
/// `r6.request.action in [..., <action>, ...]`. Such a law has spoken, and the built-in floor
/// steps back.
fn law_names_action(law: &hub_lib::law::Law, action: &str) -> bool {
    let named = |v: &serde_yaml::Value| v.as_str() == Some(action);
    law.norms.iter().any(|n| n.selector == "r6.request.action" && match n.operator {
        Operator::Eq => named(&n.value),
        Operator::In => n.value.as_sequence().is_some_and(|seq| seq.iter().any(named)),
        _ => false,
    })
}

const FLOOR_NORM: &str = "built-in floor: this needs stronger evidence, or a second person";

/// What the chapter's law says about `event`, done in `role` on evidence `via`.
pub(crate) async fn evidence_law_says(
    s: &RestState, role: &str, event: &HubEvent, ev: impl Into<Evidence>,
) -> Result<LawSays, ApiError> {
    let ev: Evidence = ev.into();
    let via = ev.via;
    let action = event.kind();
    let floor_says = || match builtin_floor(action) {
        Some(min) if ev.rank < min || via == AckVia::AgentLink => LawSays::Escalate(FLOOR_NORM.to_string()),
        _ => LawSays::Allow,
    };
    let guard = s.law.read().await;
    let Some(law) = guard.as_ref() else { return Ok(floor_says()) };
    let mut resource = std::collections::BTreeMap::new();
    resource.insert("evidence".to_string(), serde_yaml::Value::String(via.evidence().to_string()));
    resource.insert("evidence_rank".to_string(), serde_yaml::Value::Number(u64::from(ev.rank).into()));
    let req = R6Request {
        role: role.to_string(),
        action: action.to_string(),
        payload: serde_yaml::to_value(event)
            .map_err(|e| ApiError::internal(anyhow::anyhow!("serializing event for R6: {e}")))?,
        resource: resource.into_iter().collect(),
    };
    let out = law.evaluate_outcome(&req);
    let norm = out.winning_norm.clone().unwrap_or_else(|| "an escalation trigger".to_string());
    Ok(match out.decision {
        Decision::Deny => LawSays::Deny(norm),
        Decision::Escalate => LawSays::Escalate(norm),
        Decision::Allow | Decision::Warn if law_names_action(law, action) => LawSays::Allow,
        Decision::Allow | Decision::Warn => floor_says(),
    })
}

/// The content of waiting acts, by digest. The record says what is waiting; this file only holds
/// the act itself, so a lost write here never loses a decision.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(crate) struct WaitingFile {
    #[serde(default)]
    pub acts: BTreeMap<String, HubEvent>,
}

fn waiting_path(root: &std::path::Path) -> std::path::PathBuf {
    root.join("chapter-waiting.json")
}

pub(crate) fn load_waiting(root: &std::path::Path) -> Result<WaitingFile, ApiError> {
    match std::fs::read(waiting_path(root)) {
        Ok(b) => serde_json::from_slice(&b).map_err(|e| ApiError::internal(anyhow::anyhow!("waiting file: {e}"))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(WaitingFile::default()),
        Err(e) => Err(ApiError::internal(e.into())),
    }
}

fn save_waiting(root: &std::path::Path, f: &WaitingFile) -> Result<(), ApiError> {
    let bytes = serde_json::to_vec_pretty(f).map_err(|e| ApiError::internal(e.into()))?;
    hub_lib::atomic_file::write_atomic_mode(&waiting_path(root), bytes, 0o600).map_err(ApiError::internal)
}

/// The waiting act filed under `sha256`, if it is there and is what the digest names.
fn waiting_act(file: &WaitingFile, sha256: &str) -> Option<HubEvent> {
    file.acts.get(sha256).filter(|e| chx::act_digest(e) == sha256).cloned()
}

/// Do `event` in `role` on evidence `via`, if the chapter's law allows it; let it wait for a
/// second hand if the law escalates it. The caller has already checked that `by` holds the role,
/// and holds [`COMMITMENT_LOCK`].
///
/// surface: governed chapter act   act: record it, or let it wait for a second hand
/// S: the act's own [construct: each act's audit block names its stakes]
/// R: n/a [construct: the public listener; reachability grants nothing]
/// W: pass [construct: the caller's role check, then evidence_law_says with the evidence class and rank]
/// O: pass [construct: ch::check on the act BEFORE it may wait, so an act that could never be
///    recorded is refused now; the content is filed before the record names its digest]
/// A: pass [construct: the act's event carries by, via and digest; a waiting act is
///    ChapterActProposed with the norm that sent it to a person]
/// V: present [construct: escalate: the act waits for a second holder of the role]
/// verdict: PASS
pub(crate) async fn governed_act(
    s: &RestState, role: &str, event: HubEvent, by: &str, ev: impl Into<Evidence>, digest: Option<String>,
) -> Result<ActOutcome, ApiError> {
    let ev: Evidence = ev.into();
    let via = ev.via;
    match evidence_law_says(s, role, &event, ev).await? {
        LawSays::Allow => Ok(ActOutcome::Recorded { index: chapter_witness(s, event).await? }),
        LawSays::Deny(norm) => Err(ApiError { status: StatusCode::FORBIDDEN,
            message: format!("the chapter's rules don't allow this ({norm})") }),
        LawSays::Escalate(norm) => {
            if !chx::SECOND_HAND_ACTIONS.contains(&event.kind()) {
                return Err(ApiError { status: StatusCode::FORBIDDEN,
                    message: format!("the chapter's rules send this to a second person ({norm}), and it can't wait yet") });
            }
            // Could this person do it alone with the key in their own browser?
            let can_step_up = ev.rank < AckVia::MemberAct.evidence_rank()
                && evidence_law_says(s, role, &event, AckVia::MemberAct).await? == LawSays::Allow;
            wait_for_second(s, role, event, by, via, digest, norm, can_step_up).await
        }
    }
}

/// Let `event` wait for a second hand under `norm`, whatever sent it there: the chapter's law, or
/// a rule of the role itself (a Chapter-lead offer, `roles.rs`). Same terms as [`governed_act`].
#[allow(clippy::too_many_arguments)]
pub(crate) async fn wait_for_second(
    s: &RestState, role: &str, event: HubEvent, by: &str, via: AckVia, digest: Option<String>, norm: String, can_step_up: bool,
) -> Result<ActOutcome, ApiError> {
    // Refuse now what could never be recorded: a waiting act must be one a confirmation can carry out.
    let sha = chx::act_digest(&event);
    let mut file = load_waiting(&s.paths.root)?;
    {
        let ledger = s.ledger.lock().await;
        let chapter = s.projected(&ledger).chapter;
        ch::check(&chapter, &event).map_err(ch_refused)?;
        let now = Utc::now();
        // The same act doesn't wait twice: a second copy would outlive the first's confirmation.
        if chapter.act_proposals.values().any(|p| p.sha256 == sha && p.is_waiting(now)) {
            return Err(ApiError::conflict("that is already waiting for a second lead to confirm it"));
        }
        // Keep the file to what still waits: confirmed, discarded and expired content goes.
        file.acts.retain(|k, _| chapter.act_proposals.values().any(|p| p.sha256 == *k && p.is_waiting(now)));
    }
    if !file.acts.contains_key(&sha) {
        file.acts.insert(sha.clone(), chx::with_second_hand(&event, None, None));
        save_waiting(&s.paths.root, &file)?;
    }
    let proposal_id = ch::new_id();
    chapter_witness(s, HubEvent::ChapterActProposed {
        proposal_id: proposal_id.clone(), action: event.kind().to_string(), sha256: sha, role: role.to_string(),
        by: by.to_string(), via, norm: norm.clone(), link_digest: digest,
    }).await?;
    Ok(ActOutcome::Waiting { proposal_id, norm, can_step_up })
}

/// Whether `me` holds the role a waiting act needs, read from the act itself: the same check the
/// act's own route makes. `None`: the act names nothing the chapter has any more.
fn holds_role_for(state: &HubState, event: &HubEvent, me: &str) -> Option<bool> {
    // A place in a chapter role is the chapter leads' to confirm, not any committee's.
    if let HubEvent::RoleOffered { role, .. } = event {
        return state.chapter.roles.contains_key(role).then(|| is_chapter_lead(state, me));
    }
    // The chapter's checklist is the chapter leads'.
    if let HubEvent::ChapterChecklistSet { .. } = event {
        return Some(is_chapter_lead(state, me));
    }
    let committee_id = match event {
        HubEvent::CommitteePlanSet { committee_id, .. } | HubEvent::CommitteeNeedPosted { committee_id, .. } => committee_id.clone(),
        HubEvent::CommitteeNeedClosed { need_id, .. } => state.chapter.needs.get(need_id)?.committee_id.clone(),
        HubEvent::ChapterBroadcastSent { event_id, .. } => state.chapter.events.get(event_id)?.committee_id.clone(),
        _ => return None,
    };
    let k = state.chapter.committees.get(&committee_id).filter(|k| !k.retired)?;
    Some(is_lead_of(state, k, me) || is_chapter_lead(state, me))
}

fn waiting<'a>(state: &'a HubState, proposal_id: &str, now: DateTime<Utc>) -> Result<&'a ActProposal, ApiError> {
    match state.chapter.act_proposals.get(proposal_id) {
        None => Err(ApiError::not_found("that isn't waiting here")),
        Some(p) if p.closed.is_some() => Err(ApiError::conflict("that isn't waiting any more")),
        Some(p) if !p.is_waiting(now) => Err(ApiError { status: StatusCode::GONE,
            message: format!("that waited more than {} days and can't be confirmed now; ask again", chx::ACT_PROPOSAL_TTL_DAYS) }),
        Some(p) => Ok(p),
    }
}

/// Confirm a waiting act: the second hand.
///
/// surface: second hand   act: another holder of the role confirms exactly the act that waits
/// S: the waiting act's own
/// R: n/a   W: pass [construct: holds_role_for re-read under COMMITMENT_LOCK; not the proposer;
///    a person's own evidence (ch::check refuses an agent link or a relay)]
/// O: pass [construct: the act is re-read from the file by digest and ch::check verifies it is
///    the proposal's exact act, before the append]
/// A: pass [construct: the act's event carries proposal_id, confirmed_by and confirmed_via]
/// V: n/a (this is the veto path's other half: without it nothing happens)
/// verdict: PASS
///
/// **The law is asked again here,** with the proposer's role and evidence, as it was when the
/// act was proposed. If it now denies the act, the confirmation is refused: the rules changed
/// while it waited. Allow or escalate both stand, since the second hand is what escalate asks for.
///
/// **The proposer's own role is not re-checked, on purpose.** If they stopped being a lead while
/// the act waited, it still records with them as `by`: the confirmer holds the role now and
/// carries it, and the record names both.
pub(crate) async fn confirm_act(s: &RestState, proposal_id: &str, me: &str, via: AckVia) -> Result<u64, ApiError> {
    let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
    let p = waiting(&state, proposal_id, Utc::now())?;
    if state.invites.canonical_id(&p.by) == me {
        return Err(ApiError { status: StatusCode::FORBIDDEN, message: "someone else has to confirm what you asked for".into() });
    }
    let event = waiting_act(&load_waiting(&s.paths.root)?, &p.sha256)
        .ok_or_else(|| ApiError::conflict("what was waiting can't be read; ask the person who asked to do it again"))?;
    match holds_role_for(&state, &event, me) {
        Some(true) => {}
        Some(false) => return Err(ApiError { status: StatusCode::FORBIDDEN, message: "only another lead can confirm this".into() }),
        None => return Err(ApiError::conflict("what this was about isn't there any more; discard it")),
    }
    if let LawSays::Deny(norm) = evidence_law_says(s, &p.role, &event, p.via).await? {
        return Err(ApiError { status: StatusCode::FORBIDDEN,
            message: format!("the chapter's rules changed while this waited and don't allow it now ({norm}); discard it") });
    }
    chapter_witness(s, chx::with_second_hand(&event, Some(p.proposal_id.clone()), Some((me.to_string(), via)))).await
}

/// Discard a waiting act: whoever asked for it, or anyone who could have confirmed it.
pub(crate) async fn discard_act(
    s: &RestState, proposal_id: &str, me: &str, via: AckVia, digest: Option<String>,
) -> Result<u64, ApiError> {
    let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
    let p = state.chapter.act_proposals.get(proposal_id).filter(|p| p.closed.is_none())
        .ok_or_else(|| ApiError::conflict("that isn't waiting any more"))?;
    let mine = state.invites.canonical_id(&p.by) == me;
    let could_confirm = waiting_act(&load_waiting(&s.paths.root)?, &p.sha256)
        .and_then(|e| holds_role_for(&state, &e, me)).unwrap_or(false);
    if !mine && !could_confirm && !is_chapter_lead(&state, me) {
        return Err(ApiError { status: StatusCode::FORBIDDEN, message: "only the person who asked, or a lead, can discard this".into() });
    }
    chapter_witness(s, HubEvent::ChapterActDiscarded {
        proposal_id: proposal_id.to_string(), by: me.to_string(), via, link_digest: digest,
    }).await
}

// ---------------------------------------------------------------------------------------------
// Views
// ---------------------------------------------------------------------------------------------

/// A waiting act, as the caller may see it.
#[derive(Clone, Debug, Serialize)]
pub(crate) struct WaitingView {
    pub proposal_id: String,
    /// What would happen, in plain words.
    pub summary: String,
    pub asked_by: PersonView,
    pub waiting_since: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
    /// The caller asked for it.
    pub mine: bool,
    pub can_confirm: bool,
    pub can_discard: bool,
    /// For a waiting checklist: every step it would set, in order, exactly as stored. The summary
    /// gives only a count, and two checklists with the same count can assign different jobs to
    /// different teams on different days. The second lead must be able to read what they confirm.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub checklist: Option<Vec<chx::ChecklistStep>>,
}

/// When a checklist step falls, in words.
fn step_when(days_before: i64) -> String {
    match days_before {
        0 => "on the day".to_string(),
        1 => "1 day before".to_string(),
        -1 => "1 day after".to_string(),
        d if d > 0 => format!("{d} days before"),
        d => format!("{} days after", -d),
    }
}

/// One checklist step as a line a lead reads: label, when, which team, who may see it, optional,
/// skippable.
pub(crate) fn step_line(st: &chx::ChecklistStep) -> String {
    let mut line = format!("{}, {}", st.label, step_when(st.days_before));
    if let Some(team) = &st.team {
        line.push_str(&format!(", team: {team}"));
    }
    if let Some(audience) = &st.audience {
        line.push_str(&format!(", seen by: {}", audience.join(", ")));
    }
    if st.optional {
        line.push_str(", optional");
    }
    if st.skippable {
        line.push_str(", skippable");
    }
    line
}

fn act_summary(state: &HubState, book: &ContactBook, event: &HubEvent) -> String {
    match event {
        HubEvent::RoleOffered { role, slot, to, outgoing, by, .. } => {
            use hub_lib::chapter_roles::{ChapterRole, Outgoing, Slot};
            let who = to.party().map(|p| name_by_id(state, book, &p.party_id)).unwrap_or_else(|| "someone".into());
            let what = match (role, slot) {
                (ChapterRole::ChapterLead, _) => "be a chapter lead",
                (ChapterRole::Intake, Slot::Backup) => "be the backup for the chapter's email",
                (ChapterRole::Intake, _) => "answer the chapter's email",
            };
            let instead = if *outgoing == Outgoing::OffererExits {
                format!(", in place of {}", name_by_id(state, book, by)) } else { String::new() };
            format!("Ask {who} to {what}{instead}")
        }
        HubEvent::CommitteePlanSet { committee_id, period, goal, .. } =>
            format!("Set {}'s goal for {period}: {goal}", committee_name(state, committee_id)),
        HubEvent::ChapterChecklistSet { steps, .. } => {
            let optional = steps.iter().filter(|st| st.optional).count();
            format!("Set the chapter's event checklist: {} steps{}", steps.len(),
                if optional > 0 { format!(", {optional} of them optional") } else { String::new() })
        }
        HubEvent::CommitteeNeedPosted { committee_id, text, public, .. } =>
            format!("{} asks for: {text}{}", committee_name(state, committee_id), if *public { " (shown publicly)" } else { "" }),
        HubEvent::CommitteeNeedClosed { need_id, outcome, .. } => {
            let text = state.chapter.needs.get(need_id).map(|n| n.text.as_str()).unwrap_or("a need");
            format!("Close the need \"{text}\" as {}", if *outcome == chx::NeedOutcome::Filled { "sorted" } else { "no longer needed" })
        }
        HubEvent::ChapterBroadcastSent { event_id, broadcast_kind, audience_count, .. } => {
            let title = state.chapter.events.get(event_id).map(|e| e.title.as_str()).unwrap_or("an event");
            format!("Send the {} for {title} to {audience_count} {}",
                match broadcast_kind {
                    chx::BroadcastKind::Recap => "recap",
                    chx::BroadcastKind::Announcement => "announcement",
                    chx::BroadcastKind::Correction => "new details",
                },
                if *audience_count == 1 { "person" } else { "people" })
        }
        other => other.kind().replace('_', " "),
    }
}

/// The acts waiting that concern `me`: what I asked for, and what I could confirm.
pub(crate) fn waiting_view(state: &HubState, book: &ContactBook, file: &WaitingFile, me: &str, now: DateTime<Utc>) -> Vec<WaitingView> {
    let mut out: Vec<WaitingView> = state.chapter.act_proposals.values().filter(|p| p.is_waiting(now)).filter_map(|p| {
        let event = waiting_act(file, &p.sha256)?;
        let asker = state.invites.canonical_id(&p.by);
        let mine = asker == me;
        let holds = holds_role_for(state, &event, me).unwrap_or(false);
        if !mine && !holds {
            return None;
        }
        Some(WaitingView {
            proposal_id: p.proposal_id.clone(),
            summary: act_summary(state, book, &event),
            asked_by: PersonView { name: name_by_id(state, book, &asker), id: asker },
            waiting_since: p.at,
            expires_at: p.at + chrono::Duration::days(chx::ACT_PROPOSAL_TTL_DAYS),
            mine,
            can_confirm: holds && !mine,
            can_discard: true,
            checklist: match &event {
                HubEvent::ChapterChecklistSet { steps, .. } => Some(steps.clone()),
                _ => None,
            },
        })
    }).collect();
    out.sort_by_key(|w| w.waiting_since);
    out
}

/// The "waiting for a second lead" section of a person's chapter page. Empty when nothing waits.
pub(crate) fn waiting_section(token: &str, items: &[WaitingView]) -> String {
    if items.is_empty() {
        return String::new();
    }
    let t = esc(token);
    let mut h = String::from("<section><h2>Waiting for a second lead</h2><ul class=\"items\">");
    for w in items {
        h.push_str(&format!("<li>{}<br><span class=\"muted\">{}, since {}</span><div class=\"chips\">",
            esc(&w.summary), if w.mine { "You asked".to_string() } else { format!("{} asked", esc(&first_name(&w.asked_by.name))) },
            esc(&local_day(w.waiting_since))));
        if let Some(steps) = &w.checklist {
            h.push_str("<ol class=\"steps\">");
            for st in steps {
                h.push_str(&format!("<li>{}</li>", esc(&step_line(st))));
            }
            h.push_str("</ol>");
        }
        if w.can_confirm {
            h.push_str(&format!("<form method=\"post\" action=\"/h/{t}/waiting/{}/confirm\"><button>Confirm it</button></form>",
                esc(&w.proposal_id)));
        }
        if w.can_discard {
            h.push_str(&format!("<form method=\"post\" action=\"/h/{t}/waiting/{}/discard\"><button>Discard it</button></form>",
                esc(&w.proposal_id)));
        }
        h.push_str("</div></li>");
    }
    h.push_str("</ul></section>");
    h
}

async fn waiting_form<F, Fut>(s: RestState, token: String, f: F) -> axum::response::Response
where
    F: FnOnce(RestState, String, String) -> Fut,
    Fut: std::future::Future<Output = Result<String, ApiError>>,
{
    let claim = match verified_home(&s, &token).await {
        Ok(c) => c,
        Err(page) => return page,
    };
    let _serial = COMMITMENT_LOCK.lock().await;
    let me = { let ledger = s.ledger.lock().await; s.projected(&ledger).invites.canonical_id(&claim.party_id) };
    match f(s.clone(), me, claim.digest.clone()).await {
        Ok(msg) => form_page(StatusCode::OK, "Done", &claim.token, &msg),
        Err(e) => api_error_page(&claim.token, e),
    }
}

/// `POST /h/:token/waiting/:proposal_id/confirm`
pub(crate) async fn home_waiting_confirm(
    State(s): State<RestState>, Path((token, proposal_id)): Path<(String, String)>,
) -> axum::response::Response {
    waiting_form(s, token, |s, me, _digest| async move {
        confirm_act(&s, &proposal_id, &me, AckVia::Link).await?;
        Ok("Confirmed. It's done.".to_string())
    }).await
}

/// `POST /h/:token/waiting/:proposal_id/discard`
pub(crate) async fn home_waiting_discard(
    State(s): State<RestState>, Path((token, proposal_id)): Path<(String, String)>,
) -> axum::response::Response {
    waiting_form(s, token, |s, me, digest| async move {
        discard_act(&s, &proposal_id, &me, AckVia::Link, Some(digest)).await?;
        Ok("Discarded. Nothing changed.".to_string())
    }).await
}

/// `GET /app/v1/proposals`: what is waiting for the caller to confirm, and what they asked for.
pub(crate) async fn app_proposals(State(s): State<RestState>, headers: axum::http::HeaderMap) -> Result<axum::response::Response, ApiError> {
    not_in_a_seat(&s, &headers).await?;
    use axum::response::IntoResponse;
    let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
    let viewer = viewer_of(&s, &state, &headers)?;
    let me = viewer.party().ok_or_else(|| ApiError::unauthorized("sign in to see this"))?;
    let book = load_book(&s).unwrap_or_default();
    let file = load_waiting(&s.paths.root)?;
    Ok(([(axum::http::header::CACHE_CONTROL, "no-store")], Json(waiting_view(&state, &book, &file, me, Utc::now()))).into_response())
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

    async fn set_law(s: &RestState, yaml: &str) {
        let law: hub_lib::law::Law = serde_yaml::from_str(yaml).expect("law parses");
        *s.law.write().await = Some(law);
    }

    /// A law that asks for the person's own key (rank 3) to post a need alone.
    const NEEDS_A_KEY: &str = r#"
version: "1.0.0"
norms:
  - id: NEED-ALONE-NEEDS-A-KEY
    selector: r6.resource.evidence_rank
    operator: "<"
    value: 3
    decision: escalate
    priority: 50
    description: "Below the person's own key, posting a need waits for a second lead."
  - id: ONLY-NEEDS
    selector: r6.request.action
    operator: "!="
    value: committee_need_posted
    decision: allow
    priority: 60
    description: "Everything else is as it was."
"#;

    /// Slice 4's done-when.
    #[tokio::test]
    async fn an_escalated_act_waits_a_second_lead_confirms_the_proposer_cannot_and_a_key_acts_alone() {
        let (_dir, s) = fresh_rest_state(None).await;
        let (nat, yem, pat, quinn) = (contact(&s, "Natalie Lead").await, contact(&s, "Yemaya Co").await,
            contact(&s, "Pat Partner").await, contact(&s, "Quinn Q").await);
        committee(&s, "Chapter leads", vec![nat.clone(), yem.clone()], vec![], true).await;
        let partners = committee(&s, "Partnerships", vec![pat.clone()], vec![quinn.clone()], false).await;
        let period = current_period(Utc::now());
        let _serial = COMMITMENT_LOCK.lock().await;

        // With no law, and under a law that says nothing about evidence, a link acts alone: as before.
        let (_, out) = post_need(&s, &partners, "Before any law", false, &pat.party_id, AckVia::Link, None).await.expect("no law");
        assert!(matches!(out, ActOutcome::Recorded { .. }));
        set_law(&s, "version: \"1.0.0\"\nnorms: []\n").await;
        let (_, out) = post_need(&s, &partners, "Under a silent law", false, &pat.party_id, AckVia::Link, None).await.expect("silent");
        assert!(matches!(out, ActOutcome::Recorded { .. }));

        set_law(&s, NEEDS_A_KEY).await;
        // Other acts are untouched by that law.
        assert!(matches!(set_plan(&s, &partners, &period, "Two venues signed", &pat.party_id, AckVia::Link, None).await.expect("plan"),
            ActOutcome::Recorded { .. }));

        // From a link, the need waits. Nothing is posted yet.
        let before = state_of(&s).chapter.needs.len();
        let (_, out) = post_need(&s, &partners, "A venue for 60", true, &pat.party_id, AckVia::Link, Some("d".repeat(32))).await.expect("waits");
        let ActOutcome::Waiting { proposal_id, norm, can_step_up } = out else { panic!("expected it to wait: {out:?}") };
        assert_eq!(norm, "NEED-ALONE-NEEDS-A-KEY");
        assert!(can_step_up, "with their own key they could post alone");
        let state = state_of(&s);
        assert_eq!(state.chapter.needs.len(), before);
        assert!(state.chapter.act_proposals[&proposal_id].is_waiting(Utc::now()));

        // Who sees it: the proposer (theirs to discard) and a chapter lead (theirs to confirm).
        let book = load_book(&s).unwrap();
        let file = load_waiting(&s.paths.root).unwrap();
        let for_pat = waiting_view(&state, &book, &file, &pat.party_id, Utc::now());
        assert_eq!(for_pat.len(), 1);
        assert!(for_pat[0].mine && !for_pat[0].can_confirm && for_pat[0].can_discard);
        assert_eq!(for_pat[0].summary, "Partnerships asks for: A venue for 60 (shown publicly)");
        let for_nat = waiting_view(&state, &book, &file, &nat.party_id, Utc::now());
        assert!(for_nat.len() == 1 && for_nat[0].can_confirm && !for_nat[0].mine);
        assert!(waiting_view(&state, &book, &file, &quinn.party_id, Utc::now()).is_empty(), "a member who can't confirm isn't shown it");

        // The proposer can't confirm their own; a member who isn't a lead can't; an agent can't.
        assert_eq!(confirm_act(&s, &proposal_id, &pat.party_id, AckVia::Link).await.unwrap_err().status, StatusCode::FORBIDDEN);
        assert_eq!(confirm_act(&s, &proposal_id, &quinn.party_id, AckVia::Link).await.unwrap_err().status, StatusCode::FORBIDDEN);
        assert!(confirm_act(&s, &proposal_id, &nat.party_id, AckVia::AgentLink).await.is_err());
        assert_eq!(state_of(&s).chapter.needs.len(), before, "none of those posted it");

        // A second lead confirms: exactly that need is posted, and the record says who and how.
        confirm_act(&s, &proposal_id, &nat.party_id, AckVia::Link).await.expect("confirm");
        let state = state_of(&s);
        let need = state.chapter.needs.values().find(|n| n.text == "A venue for 60").expect("posted");
        assert!(need.public && need.by == pat.party_id);
        let ledger = s.ledger.try_lock().unwrap();
        let last = ledger.entries().last().unwrap().event.clone();
        drop(ledger);
        assert!(matches!(&last, HubEvent::CommitteeNeedPosted { proposal_id: Some(p), confirmed_by: Some(c), confirmed_via: Some(AckVia::Link), .. }
            if *p == proposal_id && *c == nat.party_id), "{last:?}");
        assert_eq!(confirm_act(&s, &proposal_id, &yem.party_id, AckVia::Link).await.unwrap_err().status, StatusCode::CONFLICT);

        // The same act with the person's own key records at once.
        let (_, out) = post_need(&s, &partners, "Speakers for March", false, &pat.party_id, AckVia::MemberAct, None).await.expect("key");
        assert!(matches!(out, ActOutcome::Recorded { .. }));

        // A waiting act can be discarded by whoever asked, and then can't be confirmed.
        let (_, out) = post_need(&s, &partners, "A van", false, &pat.party_id, AckVia::Session, None).await.expect("waits");
        let ActOutcome::Waiting { proposal_id: p2, .. } = out else { panic!("a session ranks below a key here") };
        assert_eq!(discard_act(&s, &p2, &quinn.party_id, AckVia::Link, None).await.unwrap_err().status, StatusCode::FORBIDDEN);
        discard_act(&s, &p2, &pat.party_id, AckVia::Link, None).await.expect("discard");
        assert_eq!(confirm_act(&s, &p2, &nat.party_id, AckVia::Link).await.unwrap_err().status, StatusCode::CONFLICT);
        assert!(!state_of(&s).chapter.needs.values().any(|n| n.text == "A van"));

        // The same act doesn't wait twice.
        let (_, out) = post_need(&s, &partners, "A tent", false, &pat.party_id, AckVia::Link, None).await.expect("waits");
        let ActOutcome::Waiting { proposal_id: p3, .. } = out else { panic!("expected it to wait") };
        let mut again = chx::with_second_hand(&waiting_act(&load_waiting(&s.paths.root).unwrap(),
            &state_of(&s).chapter.act_proposals[&p3].sha256).expect("filed"), None, None);
        if let HubEvent::CommitteeNeedPosted { .. } = &mut again {} else { panic!("a need") }
        assert_eq!(governed_act(&s, &format!("committee:{partners}"), again, &pat.party_id, AckVia::Link, None).await.unwrap_err().status,
            StatusCode::CONFLICT);
        // The file holds only what still waits: the confirmed and the discarded content are gone.
        let file = load_waiting(&s.paths.root).unwrap();
        assert_eq!(file.acts.len(), 1, "{:?}", file.acts.keys().collect::<Vec<_>>());

        // The law is asked again at confirm time: an act it has come to deny is not carried in.
        set_law(&s, "version: \"1.0.0\"\nnorms:\n  - id: NO-NEEDS-NOW\n    selector: r6.request.action\n    operator: \"==\"\n    value: committee_need_posted\n    decision: deny\n    priority: 90\n").await;
        let refused = confirm_act(&s, &p3, &nat.party_id, AckVia::Link).await.unwrap_err();
        assert_eq!(refused.status, StatusCode::FORBIDDEN);
        assert!(refused.message.contains("NO-NEEDS-NOW") && refused.message.contains("changed"), "{}", refused.message);
        assert!(!state_of(&s).chapter.needs.values().any(|n| n.text == "A tent"));
        // It can still be discarded, and under the old law again it could have been confirmed.
        set_law(&s, NEEDS_A_KEY).await;
        confirm_act(&s, &p3, &nat.party_id, AckVia::Link).await.expect("the law allows it again");
        assert!(state_of(&s).chapter.needs.values().any(|n| n.text == "A tent"));

        // An act that could never be recorded doesn't wait: it is refused now.
        assert!(post_need(&s, &partners, "", false, &pat.party_id, AckVia::Link, None).await.is_err());
        // A law can refuse outright.
        set_law(&s, "version: \"1.0.0\"\nnorms:\n  - id: NO-AGENTS\n    selector: r6.resource.evidence\n    operator: \"==\"\n    value: agent_link\n    decision: deny\n    priority: 90\n").await;
        assert_eq!(post_need(&s, &partners, "From an agent", false, &pat.party_id, AckVia::AgentLink, None).await.unwrap_err().status,
            StatusCode::FORBIDDEN);
        assert!(post_need(&s, &partners, "From a person", false, &pat.party_id, AckVia::Link, None).await.is_ok());
    }

    #[tokio::test]
    async fn the_built_in_floor_holds_under_silence_and_steps_back_when_law_names_the_act() {
        let (_dir, s) = fresh_rest_state(None).await;
        // A stand-in for the broadcast, which doesn't exist yet: the floor is read by action name.
        assert_eq!(builtin_floor("chapter_broadcast_sent"), Some(3));
        assert_eq!(builtin_floor("committee_need_posted"), None);
        for existing in ["commitment_acknowledged", "commitment_moved", "chapter_event_planned", "committee_set", "chapter_page_set"] {
            assert_eq!(builtin_floor(existing), None, "{existing} works from a link today and has no floor");
        }
        let law: hub_lib::law::Law = serde_yaml::from_str(
            "version: \"1.0.0\"\nnorms:\n  - id: A\n    selector: r6.request.action\n    operator: \"==\"\n    value: chapter_broadcast_sent\n    decision: allow\n  - id: B\n    selector: r6.request.action\n    operator: in\n    value: [committee_need_posted, committee_plan_set]\n    decision: allow\n").unwrap();
        assert!(law_names_action(&law, "chapter_broadcast_sent") && law_names_action(&law, "committee_plan_set"));
        assert!(!law_names_action(&law, "committee_need_closed"));
        // Evidence reaches law under the two names the PRD gives.
        let event = HubEvent::CommitteeNeedPosted { need_id: "n".into(), committee_id: "k".into(), text: "x".into(), public: false,
            by: "p".into(), via: AckVia::Link, link_digest: None, proposal_id: None, confirmed_by: None, confirmed_via: None };
        set_law(&s, "version: \"1.0.0\"\nnorms:\n  - id: BY-CLASS\n    selector: r6.resource.evidence\n    operator: \"==\"\n    value: session\n    decision: escalate\n").await;
        assert_eq!(evidence_law_says(&s, "committee_lead", &event, AckVia::Session).await.unwrap(), LawSays::Escalate("BY-CLASS".into()));
        assert_eq!(evidence_law_says(&s, "committee_lead", &event, AckVia::Link).await.unwrap(), LawSays::Allow);
    }
}
