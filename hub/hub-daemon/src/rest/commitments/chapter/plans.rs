//! Committee plans, milestones and needs (`hub/docs/PRD_CHAPTER_LEADS_ASKS.md` §4.2).
//!
//! - A **plan** is a committee's goal for a quarter.
//! - A **milestone** is a job: a commitment in the plan's group, with an owner, a backup and a
//!   target date. The silence ladder covers it exactly as it covers an event's checklist item,
//!   and nothing lists milestones a second time, so the plan cannot disagree with the jobs.
//! - A **need** is a short ask anyone in the chapter may answer. "I can help" tells the
//!   committee's leads who offered. It assigns nothing: a lead decides.
//!
//! Every act here re-checks the caller's role against the projection, under
//! [`COMMITMENT_LOCK`], which the caller holds.

use super::*;
use hub_lib::chapter::NeedOutcome;
use serde::Serialize;

/// The role a committee's plan and needs are changed in, as the chapter's law sees it
/// (`r6.role`). A chapter lead acting on a committee acts in this role too.
pub(crate) const LEAD_ROLE: &str = "committee_lead";
/// The role any chapter person acts in when they offer to help.
pub(crate) const PERSON_ROLE: &str = "chapter_person";

/// The plan's quarter right now, in the chapter's own time.
pub(crate) fn current_period(now: DateTime<Utc>) -> String {
    ch::period_of(now.with_timezone(&chapter_offset()).date_naive())
}

fn lead_of_committee<'a>(state: &'a HubState, committee_id: &str, me: &str) -> Result<&'a Committee, ApiError> {
    let k = state.chapter.committees.get(committee_id).filter(|k| !k.retired)
        .ok_or_else(|| ApiError::not_found("that committee isn't here"))?;
    if !is_lead_of(state, k, me) && !is_chapter_lead(state, me) {
        return Err(ApiError { status: StatusCode::FORBIDDEN, message: format!("only a lead of {} can do that", k.name) });
    }
    Ok(k)
}

/// Set a committee's goal for a quarter.
///
/// surface: committee_plan_set   act: a lead states the committee's goal for a quarter
/// S: low/reversible [construct: setting it again replaces it; every version stays on the record]
/// R: n/a [construct: the public listener; reachability grants nothing]
/// W: pass [construct: lead_of_committee, re-read under COMMITMENT_LOCK; `via` says how the word arrived]
/// O: pass [construct: ch::check in chapter_witness before the append]
/// A: pass [construct: CommitteePlanSet carries by, via and the link's digest]
/// V: n/a (reversible)
/// verdict: PASS
pub(crate) async fn set_plan(
    s: &RestState, committee_id: &str, period: &str, goal: &str, by: &str, via: impl Into<Evidence>, digest: Option<String>,
) -> Result<ActOutcome, ApiError> {
    let ev: Evidence = via.into();
    let via = ev.via;
    let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
    let k = lead_of_committee(&state, committee_id, by)?;
    governed_act(s, LEAD_ROLE, HubEvent::CommitteePlanSet {
        committee_id: k.committee_id.clone(), period: period.trim().to_string(), goal: goal.trim().to_string(),
        by: by.to_string(), via, link_digest: digest.clone(), proposal_id: None, confirmed_by: None, confirmed_via: None,
    }, by, ev, digest).await
}

#[derive(Debug, serde::Deserialize)]
pub(crate) struct MilestoneBody {
    pub title: String,
    /// `YYYY-MM-DD`, in the chapter's own time.
    pub date: String,
    pub owner: String,
    pub backup: String,
}

/// Add a milestone to a committee's plan: a job with an owner, a backup and a target date. Its
/// period is the quarter its date falls in.
///
/// surface: milestone_opened   act: a lead names an owner and a backup for a dated commitment
/// S: low/reversible [construct: a commitment; it can be handed on or closed]
/// R: n/a   W: pass [construct: lead_of_committee under COMMITMENT_LOCK; known_party for both people]
/// O: pass [construct: checked_witness]   A: pass [construct: CommitmentOpened with basis and group]
/// V: n/a
/// verdict: PASS
pub(crate) async fn add_milestone(
    s: &RestState, committee_id: &str, body: MilestoneBody, by: &str,
) -> Result<serde_json::Value, ApiError> {
    let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
    let k = lead_of_committee(&state, committee_id, by)?;
    let owner = known_party(&state, &body.owner, "owner")?;
    let backup = known_party(&state, &body.backup, "backup")?;
    if owner.party_id == backup.party_id {
        return Err(ApiError::bad_request("the backup has to be someone else"));
    }
    let by_when = parse_local(&body.date, "17:00").ok_or_else(|| ApiError::bad_request("the date didn't read"))?;
    let now = Utc::now();
    if by_when < now {
        return Err(ApiError::bad_request("that date has already passed"));
    }
    let title: String = body.title.trim().chars().take(commitments::MAX_TITLE_LEN).collect();
    if title.is_empty() {
        return Err(ApiError::bad_request("say what the milestone is"));
    }
    let period = ch::period_of(by_when.with_timezone(&chapter_offset()).date_naive());
    let hours = (((by_when - now).num_hours()).max(24) as u32).min(commitments::MAX_WINDOW_HOURS);
    let commitment_id = Uuid::new_v4().to_string();
    let index = checked_witness(s, HubEvent::CommitmentOpened {
        commitment_id: commitment_id.clone(),
        title,
        owner: owner.clone(),
        backup,
        leads_role: ch::committee_role(&k.committee_id),
        ladder: vec![hours, BACKUP_WINDOW_HOURS],
        due_at: None,
        recorded_by: s.sovereign_lct_id,
        basis: if owner.party_id == by { Basis::TakenBySelf } else { Basis::NamedByOther },
        group: Some(ch::plan_group(&k.committee_id, &period)),
        // The date the lead gave. The window above is capped, so a milestone more than a month
        // off is asked after before its date: its backup hears if a month passes in silence.
        target_at: Some(by_when),
        step_id: None,
    }).await?;
    Ok(serde_json::json!({ "job_id": commitment_id, "period": period, "record_index": index }))
}

/// Post a need.
///
/// surface: committee_need_posted   act: a lead asks the chapter (or the public) for something
/// S: low/reversible [construct: a lead closes it]
/// R: n/a   W: pass [construct: lead_of_committee under COMMITMENT_LOCK]
/// O: pass [construct: ch::check before the append]   A: pass [construct: by, via, digest on the entry]
/// V: n/a
/// verdict: PASS
pub(crate) async fn post_need(
    s: &RestState, committee_id: &str, text: &str, public: bool, by: &str, via: impl Into<Evidence>, digest: Option<String>,
) -> Result<(String, ActOutcome), ApiError> {
    let ev: Evidence = via.into();
    let via = ev.via;
    let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
    let k = lead_of_committee(&state, committee_id, by)?;
    let need_id = ch::new_id();
    let outcome = governed_act(s, LEAD_ROLE, HubEvent::CommitteeNeedPosted {
        need_id: need_id.clone(), committee_id: k.committee_id.clone(), text: text.trim().to_string(), public,
        by: by.to_string(), via, link_digest: digest.clone(), proposal_id: None, confirmed_by: None, confirmed_via: None,
    }, by, ev, digest).await?;
    Ok((need_id, outcome))
}

/// "I can help." Any chapter person may offer; it assigns nothing.
///
/// surface: committee_need_offered   act: a chapter person offers to help with a need
/// S: low/reversible [construct: it moves no job and grants nothing]
/// R: n/a   W: pass [construct: knows() under COMMITMENT_LOCK: on a live committee]
/// O: pass [construct: ch::check: the need is open and this person hasn't offered]
/// A: pass [construct: by, via, digest on the entry]   V: n/a
/// verdict: PASS
pub(crate) async fn offer_need(
    s: &RestState, need_id: &str, by: &str, via: impl Into<Evidence>, digest: Option<String>,
) -> Result<ActOutcome, ApiError> {
    let ev: Evidence = via.into();
    let via = ev.via;
    let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
    if !knows(&state, by) {
        return Err(ApiError { status: StatusCode::FORBIDDEN, message: "only someone in the chapter can offer here".into() });
    }
    governed_act(s, PERSON_ROLE, HubEvent::CommitteeNeedOffered {
        need_id: need_id.to_string(), by: by.to_string(), via, link_digest: digest.clone(),
    }, by, ev, digest).await
}

/// Close a need: filled, or withdrawn.
///
/// surface: committee_need_closed   act: a lead closes a need
/// S: low/reversible [construct: the same ask can be posted again]
/// R: n/a   W: pass [construct: lead_of_committee for the need's own committee, under COMMITMENT_LOCK]
/// O: pass [construct: ch::check: it exists and is open]   A: pass   V: n/a
/// verdict: PASS
pub(crate) async fn close_need(
    s: &RestState, need_id: &str, outcome: NeedOutcome, by: &str, via: impl Into<Evidence>, digest: Option<String>,
) -> Result<ActOutcome, ApiError> {
    let ev: Evidence = via.into();
    let via = ev.via;
    let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
    let need = state.chapter.needs.get(need_id).ok_or_else(|| ApiError::not_found("that need isn't here"))?;
    lead_of_committee(&state, &need.committee_id, by)?;
    governed_act(s, LEAD_ROLE, HubEvent::CommitteeNeedClosed {
        need_id: need_id.to_string(), outcome, by: by.to_string(), via, link_digest: digest.clone(),
        proposal_id: None, confirmed_by: None, confirmed_via: None,
    }, by, ev, digest).await
}

// ---------------------------------------------------------------------------------------------
// Views
// ---------------------------------------------------------------------------------------------

/// A need, as the caller may see it.
#[derive(Clone, Debug, Serialize)]
pub(crate) struct NeedView {
    pub need_id: String,
    pub text: String,
    /// Shown on the chapter's front door.
    pub public: bool,
    pub posted_at: DateTime<Utc>,
    /// The caller has offered.
    pub offered: bool,
    /// Who offered. Only the committee's leads (and chapter leads) are told.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub offers: Option<Vec<PersonView>>,
    /// The caller may close it.
    pub can_close: bool,
}

/// A committee's open needs for this viewer: public ones for a visitor, all of them for a
/// chapter person.
pub(crate) fn needs_view(state: &HubState, book: &ContactBook, k: &Committee, viewer: &Viewer) -> Vec<NeedView> {
    let me = viewer.party();
    let leads_it = me.is_some_and(|me| is_lead_of(state, k, me) || is_chapter_lead(state, me));
    state.chapter.open_needs(&k.committee_id)
        .filter(|n| me.is_some() || n.public)
        .map(|n| NeedView {
            need_id: n.need_id.clone(),
            text: n.text.clone(),
            public: n.public,
            posted_at: n.posted_at,
            offered: me.is_some_and(|me| n.offers.iter().any(|o| state.invites.canonical_id(&o.by) == me)),
            offers: leads_it.then(|| n.offers.iter()
                .map(|o| { let id = state.invites.canonical_id(&o.by); PersonView { name: name_by_id(state, book, &id), id } })
                .collect()),
            can_close: leads_it,
        })
        .collect()
}

/// A committee's plan: the quarter's goal. `None` when it has set none for that quarter.
#[derive(Clone, Debug, Serialize)]
pub(crate) struct PlanView {
    pub period: String,
    pub goal: String,
    pub set_at: DateTime<Utc>,
}

pub(crate) fn plan_view(state: &HubState, committee_id: &str, period: &str) -> Option<PlanView> {
    state.chapter.plan(committee_id, period)
        .map(|p| PlanView { period: p.period.clone(), goal: p.goal.clone(), set_at: p.set_at })
}

/// A committee's open milestones, soonest first, whatever quarter they fall in.
pub(crate) fn open_milestones<'a>(state: &'a HubState, committee_id: &str) -> Vec<&'a Commitment> {
    let mut v: Vec<&Commitment> = state.commitments.values()
        .filter(|c| c.is_open() && c.group.as_deref().and_then(ch::plan_of_group).is_some_and(|(k, _)| k == committee_id))
        .collect();
    v.sort_by_key(|c| (target_of(c), c.opened_index));
    v
}

/// The notices this layer adds: each lead of a committee hears once about each offer on one of
/// its needs. The carrier sends them with the rest (`due_notices`).
pub(crate) fn offer_notices(state: &HubState, book: &ContactBook) -> Vec<(String, PartyRef, String, String)> {
    let mut out = Vec::new();
    for n in state.chapter.needs.values().filter(|n| n.is_open()) {
        let Some(k) = state.chapter.committees.get(&n.committee_id).filter(|k| !k.retired) else { continue };
        for o in &n.offers {
            let who_id = state.invites.canonical_id(&o.by);
            let who = name_by_id(state, book, &who_id);
            for lead in &k.leads {
                let lead = canonical(state, lead);
                if lead.party_id == who_id {
                    continue;
                }
                out.push((
                    format!("offer:{}:{}:{}", n.need_id, who_id, lead.party_id),
                    lead.clone(),
                    format!("{}: {} can help", k.name, first_name(&who)),
                    format!("{} offered to help with this need from {}:\n\n  {}\n\nNothing has been assigned. \
                        It's yours to decide: get in touch with them, and close the need on your chapter page when it's sorted.",
                        acted_as(&who, o.via), k.name, n.text),
                ));
            }
        }
    }
    out
}

// ---------------------------------------------------------------------------------------------
// Pages: a committee's own page, and the core team's view
// ---------------------------------------------------------------------------------------------

fn need_rows(token: &str, needs: &[NeedView]) -> String {
    if needs.is_empty() {
        return "<p class=\"muted\">Nothing asked for right now.</p>".to_string();
    }
    let mut h = String::from("<ul class=\"items\">");
    for n in needs {
        h.push_str(&format!("<li>{}{}", esc(&n.text), if n.public { " <span class=\"tag\">public</span>" } else { "" }));
        if let Some(offers) = &n.offers {
            if !offers.is_empty() {
                let names: Vec<String> = offers.iter().map(|p| p.name.clone()).collect();
                h.push_str(&format!("<br><span class=\"ok\">Offered: {}</span>", esc(&names.join(", "))));
            }
        }
        h.push_str("<div class=\"chips\">");
        if n.offered {
            h.push_str("<span class=\"muted\">You offered. The leads know.</span>");
        } else {
            h.push_str(&format!("<form method=\"post\" action=\"/h/{}/needs/{}/offer\"><button>I can help</button></form>",
                esc(token), esc(&n.need_id)));
        }
        if n.can_close {
            h.push_str(&format!(
                "<form method=\"post\" action=\"/h/{t}/needs/{id}/close\"><input type=\"hidden\" name=\"outcome\" value=\"filled\">\
                 <button>Sorted</button></form>\
                 <form method=\"post\" action=\"/h/{t}/needs/{id}/close\"><input type=\"hidden\" name=\"outcome\" value=\"withdrawn\">\
                 <button>No longer needed</button></form>", t = esc(token), id = esc(&n.need_id)));
        }
        h.push_str("</div></li>");
    }
    h.push_str("</ul>");
    h
}

/// One row of lanes on a timeline: a committee (named on the whole-chapter page, unnamed on its
/// own page) and its open milestones.
pub(crate) struct Lane<'a> {
    pub name: Option<&'a str>,
    pub jobs: &'a [JobView],
}

/// The timeline looks back two weeks, so what just went late is still on it, and ahead a quarter.
const TIMELINE_BACK_DAYS: i64 = 14;
const TIMELINE_AHEAD_DAYS: i64 = 92;
/// The chart is drawn 360 units wide: a phone's width, so its text is never scaled below its
/// own size there, and on a wider page it only grows.
const TL_WIDTH: f64 = 360.0;
const TL_PAD: f64 = 6.0;
const TL_HEAD: f64 = 22.0;
const TL_LANE: f64 = 24.0;
const TL_ROW: f64 = 48.0;
/// What a line of the chart may hold, so no line runs off its edge whatever a title, a name or a
/// committee is called: each clip fits the chart's width even in the widest letters. The whole
/// of each is in the row's `<title>` and in the list.
const TL_TITLE_CHARS: usize = 28;
const TL_NAME_CHARS: usize = 12;
const TL_LANE_CHARS: usize = 24;
/// The most characters any line of the chart holds: a clipped name, a state, a date and the dots
/// between them. A test holds every line to it.
#[cfg(test)]
const TL_LINE_MAX_CHARS: usize = 40;

fn clipped(s: &str, n: usize) -> String {
    let mut t: String = s.chars().take(n).collect();
    if s.chars().count() > n {
        t.push('…');
    }
    t
}

/// Open milestones drawn on a timeline (`PRD_CHAPTER_LEADS_ASKS.md` §3.6): one bar per milestone,
/// from when it was set to its date, coloured by where it stands on the silence ladder.
///
/// - **It draws what the lists say,** from the same views, so the two cannot disagree. Every
///   row carries its state in words too, so colour is never the only signal. Nothing here is a
///   link or a form.
/// - **Only what is inside the window is drawn as inside it.** A milestone dated after the window
///   is counted and said, not drawn. One that was due before the window is still open and late,
///   so it stays on: a stub at the left edge, with its date in words.
/// - **Every line fits.** Each row is two short lines with fixed clips; the full title, both
///   people and the state are in the row's `<title>`.
/// - Empty when nothing would be drawn, so a page with nothing planned shows no empty chart.
///
/// The link pages' policy allows no inline style, so this is SVG with geometry attributes only,
/// and its colours are classes in `/c.css`.
pub(crate) fn timeline_svg(lanes: &[Lane<'_>], now: DateTime<Utc>) -> String {
    let start = now - chrono::Duration::days(TIMELINE_BACK_DAYS);
    let end = now + chrono::Duration::days(TIMELINE_AHEAD_DAYS);
    let drawn_in = |lane: &Lane<'_>| lane.jobs.iter().filter(|j| j.item.target_at.is_some_and(|t| t <= end)).count();
    let drawn: usize = lanes.iter().map(drawn_in).sum();
    let later: usize = lanes.iter().map(|l| l.jobs.iter().filter(|j| j.item.target_at.is_some_and(|t| t > end)).count()).sum();
    if drawn == 0 {
        return String::new();
    }
    let span = (end - start).num_seconds() as f64;
    let x = |t: DateTime<Utc>| {
        let f = ((t - start).num_seconds() as f64 / span).clamp(0.0, 1.0);
        TL_PAD + f * (TL_WIDTH - 2.0 * TL_PAD)
    };

    let mut rows = String::new();
    let mut earlier = 0usize;
    let mut y = TL_HEAD;
    for lane in lanes.iter().filter(|l| drawn_in(l) > 0) {
        if let Some(name) = lane.name {
            rows.push_str(&format!("<text class=\"lane\" x=\"{TL_PAD}\" y=\"{:.0}\">{}</text>", y + 16.0,
                esc(&clipped(name, TL_LANE_CHARS))));
            y += TL_LANE;
        }
        for j in lane.jobs {
            let Some(target) = j.item.target_at.filter(|t| *t <= end) else { continue };
            let class = if j.item.late {
                "late"
            } else if j.item.state == ItemState::OnTrack {
                "ontrack"
            } else {
                "waiting"
            };
            let short = if j.item.late {
                "late"
            } else {
                match j.item.state {
                    ItemState::WithBackup => "with backup",
                    ItemState::WithLeads => "with leads",
                    other => other.words(),
                }
            };
            let day = j.item.target_day.clone().unwrap_or_default();
            let words = if j.item.late { format!("late: {}", j.item.state.words()) } else { j.item.state.words().to_string() };
            rows.push_str(&format!(
                "<g><title>{}</title><text x=\"{TL_PAD}\" y=\"{:.0}\">{}</text>\
                 <text class=\"sub\" x=\"{TL_PAD}\" y=\"{:.0}\">{}</text>",
                esc(&format!("{}: {}, backup {}. {words}. Due {day}.", j.item.title, j.item.owner.name, j.item.backup.name)),
                y + 12.0, esc(&clipped(&j.item.title, TL_TITLE_CHARS)),
                y + 26.0, esc(&format!("{} · {short} · {day}", clipped(&first_name(&j.item.owner.name), TL_NAME_CHARS)))));
            if target < start {
                // Due before the window opens, and still open: a stub at the edge, not a bar that
                // would put its date inside the window.
                earlier += 1;
                rows.push_str(&format!(
                    "<rect class=\"bar {class} off\" x=\"{TL_PAD}\" y=\"{:.0}\" width=\"10\" height=\"8\" rx=\"4\"/>", y + 32.0));
            } else {
                let (x0, x1) = (x(j.opened_at.min(target)), x(target));
                rows.push_str(&format!(
                    "<rect class=\"bar {class}\" x=\"{x0:.1}\" y=\"{:.0}\" width=\"{:.1}\" height=\"8\" rx=\"4\"/>\
                     <circle class=\"{class}\" cx=\"{x1:.1}\" cy=\"{:.0}\" r=\"5\"/>",
                    y + 32.0, (x1 - x0).max(3.0), y + 36.0));
            }
            rows.push_str("</g>");
            y += TL_ROW;
        }
    }

    // Month lines, in the chapter's own time, and today.
    let mut grid = String::new();
    let offset = chapter_offset();
    let mut month = {
        use chrono::Datelike;
        let d = start.with_timezone(&offset).date_naive();
        chrono::NaiveDate::from_ymd_opt(d.year(), d.month(), 1).expect("the first of a month")
    };
    loop {
        month = month.checked_add_months(chrono::Months::new(1)).expect("a later month");
        let Some(at) = month.and_hms_opt(0, 0, 0).and_then(|t| t.and_local_timezone(offset).single()) else { break };
        let at = at.with_timezone(&Utc);
        if at >= end {
            break;
        }
        let mx = x(at);
        grid.push_str(&format!(
            "<line class=\"grid\" x1=\"{mx:.1}\" y1=\"{:.0}\" x2=\"{mx:.1}\" y2=\"{y:.0}\"/>\
             <text class=\"axis\" x=\"{:.1}\" y=\"12\">{}</text>", TL_HEAD - 6.0, mx + 3.0, month.format("%b")));
    }
    let tx = x(now);
    grid.push_str(&format!(
        "<line class=\"today\" x1=\"{tx:.1}\" y1=\"{:.0}\" x2=\"{tx:.1}\" y2=\"{y:.0}\"/>\
         <text class=\"axis\" x=\"{:.1}\" y=\"{:.0}\">today</text>", TL_HEAD - 6.0, tx + 3.0, y + 12.0));

    let (from, to) = (local_day(start), local_day(end));
    let mut notes = String::from("Each bar runs from when a milestone was set to its date. Green is on track, amber is \
        waiting on someone, red is late.");
    if earlier > 0 {
        notes.push_str(&format!(" A short red mark at the left edge is one that was due before {from}."));
    }
    if later > 0 {
        notes.push_str(&format!(" {later} more {} dated after {to} and {} drawn.",
            if later == 1 { "is" } else { "are" }, if later == 1 { "isn't" } else { "aren't" }));
    }
    format!(
        "<svg class=\"timeline\" viewBox=\"0 0 {TL_WIDTH} {:.0}\" role=\"img\" \
         aria-label=\"Timeline of {drawn} open milestone{} from {from} to {to}. The lists on this page say the same in words.\">\
         {grid}{rows}</svg><p class=\"muted\">{}</p>",
        y + 18.0, if drawn == 1 { "" } else { "s" }, esc(&notes))
}

fn milestone_rows(key: &[u8; 32], me: &str, epoch: u64, rules: &LinkLifetimesPolicy, jobs: &[JobView], now: DateTime<Utc>) -> String {
    if jobs.is_empty() {
        return "<p class=\"muted\">No milestones yet.</p>".to_string();
    }
    let mut h = String::from("<ul class=\"items\">");
    for j in jobs {
        h.push_str(&event_item_row(key, me, epoch, rules, &j.item, now));
    }
    h.push_str("</ul>");
    h
}

/// `GET /h/:token/k/:committee_id`: a committee's plan, milestones and needs. Its leads edit
/// here; everyone else in the chapter reads, and can say "I can help".
pub(crate) async fn committee_page(
    State(s): State<RestState>, Path((token, committee_id)): Path<(String, String)>,
) -> axum::response::Response {
    let claim = match verified_home(&s, &token).await {
        Ok(c) => c,
        Err(page) => return page,
    };
    let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
    let book = load_book(&s).unwrap_or_default();
    let me = state.invites.canonical_id(&claim.party_id);
    let viewer = if knows(&state, &me) { Viewer::Person { party_id: me.clone() } } else { Viewer::Visitor };
    let now = Utc::now();
    let Some(v) = state.chapter.committees.get(&committee_id).filter(|k| !k.retired && viewer.party().is_some())
        .map(|k| committee_view(&state, &book, k, &viewer, now)) else {
        return link_page_response(StatusCode::NOT_FOUND, "Not found", "<h1>That committee isn't here</h1>");
    };
    let people = v.people.as_ref().expect("a chapter person's view has the people");
    let leads_it = people.can_edit;
    let t = esc(&claim.token);
    let mut html = format!("<p><a href=\"/h/{t}\">← Your chapter page</a> · <a href=\"/h/{t}/team\">The whole chapter</a></p>\
        <h1>{}</h1>", esc(&v.name));
    if !v.purpose.is_empty() {
        html.push_str(&format!("<p class=\"muted\">{}</p>", esc(&v.purpose)));
    }
    let names = |ps: &[PersonView]| ps.iter().map(|p| p.name.clone()).collect::<Vec<_>>().join(", ");
    html.push_str(&format!("<p>Led by {}{}</p>", esc(&names(&people.leads)),
        if people.members.is_empty() { String::new() } else { format!(". With {}.", esc(&names(&people.members))) }));

    html.push_str(&format!("<section><h2>This quarter's goal <span class=\"tag\">{}</span></h2>", esc(&v.period)));
    match &v.goal {
        Some(goal) => html.push_str(&format!("<p>{}</p>", esc(goal))),
        None => html.push_str("<p class=\"muted\">No goal set for this quarter yet.</p>"),
    }
    if leads_it {
        html.push_str(&format!(
            "<details><summary>{}</summary><form method=\"post\" action=\"/h/{t}/k/{k}/plan\" class=\"stack\">\
             <label>The goal, in a sentence or two<input name=\"goal\" required maxlength=\"{max}\" value=\"{goal}\"></label>\
             <input type=\"hidden\" name=\"period\" value=\"{period}\"><button>Save the goal</button></form></details>",
            if v.goal.is_some() { "Change the goal" } else { "Set the goal" },
            k = esc(&v.id), max = ch::MAX_GOAL_LEN, goal = esc(v.goal.as_deref().unwrap_or("")), period = esc(&v.period)));
    }
    html.push_str("</section>");

    html.push_str("<section><h2>Milestones</h2>");
    html.push_str(&timeline_svg(&[Lane { name: None, jobs: &people.milestones }], now));
    html.push_str(&milestone_rows(&claim.key, &me, party_epoch(&state, &me), &claim.rules, &people.milestones, now));
    if leads_it {
        let everyone = chapter_people(&state);
        html.push_str(&format!(
            "<details><summary>Add a milestone</summary><form method=\"post\" action=\"/h/{t}/k/{k}/milestone\" class=\"stack\">\
             <label>What will be true<input name=\"title\" required maxlength=\"80\" placeholder=\"Venue booked for February\"></label>\
             <label>By<input type=\"date\" name=\"date\" required></label>\
             <label>Owner<select name=\"owner\">{owners}</select></label>\
             <label>Backup<select name=\"backup\">{backups}</select></label>\
             <button>Add it</button>\
             <p class=\"muted\">The owner and backup each hear once. After that, only if the date passes with nobody on it, \
             or a month does when the date is further off than that.</p>\
             </form></details>",
            k = esc(&v.id),
            owners = options(&state, &book, &everyone, Some(&me)),
            backups = options(&state, &book, &everyone, everyone.iter().map(|p| p.party_id.as_str()).find(|p| *p != me))));
    }
    html.push_str("</section>");

    html.push_str("<section><h2>What we need</h2>");
    html.push_str(&need_rows(&claim.token, &v.needs));
    if leads_it {
        html.push_str(&format!(
            "<details><summary>Ask for something</summary><form method=\"post\" action=\"/h/{t}/k/{k}/need\" class=\"stack\">\
             <label>What do you need<input name=\"text\" required maxlength=\"{max}\" placeholder=\"A venue for 60 in February\"></label>\
             <label class=\"check\"><input type=\"checkbox\" name=\"public\"> Show it on the chapter's front page too</label>\
             <button>Post it</button>\
             <p class=\"muted\">Everyone in the chapter sees it. \"I can help\" tells you who offered; it assigns nothing.</p>\
             </form></details>", k = esc(&v.id), max = ch::MAX_NEED_LEN));
    }
    html.push_str("</section>");

    if !people.late.is_empty() {
        html.push_str("<section><h2>Late</h2><ul class=\"items\">");
        for j in &people.late {
            html.push_str(&event_item_row(&claim.key, &me, party_epoch(&state, &me), &claim.rules, &j.item, now));
        }
        html.push_str("</ul></section>");
    }
    link_page_response(StatusCode::OK, &v.name, &html)
}

/// `GET /h/:token/team`: every committee side by side: its goal, its next milestones, what it
/// needs, and what's late. A reading view; editing happens on each committee's own page.
pub(crate) async fn team_page(State(s): State<RestState>, Path(token): Path<String>) -> axum::response::Response {
    let claim = match verified_home(&s, &token).await {
        Ok(c) => c,
        Err(page) => return page,
    };
    let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
    let book = load_book(&s).unwrap_or_default();
    let me = state.invites.canonical_id(&claim.party_id);
    if !knows(&state, &me) {
        return link_page_response(StatusCode::OK, &s.hub_name,
            "<h1>You're not on a committee right now</h1><p>Ask a chapter lead to add you.</p>");
    }
    let now = Utc::now();
    let viewer = Viewer::Person { party_id: me.clone() };
    let t = esc(&claim.token);
    let mut html = format!("<p><a href=\"/h/{t}\">← Your chapter page</a></p><h1>The whole chapter</h1>\
        <p class=\"muted\">Each committee's goal for {}, what's coming in the next three months, and what it needs. \
        See something you can help with? Say so.</p>", esc(&current_period(now)));
    let horizon = now + chrono::Duration::days(TIMELINE_AHEAD_DAYS);
    let views = committees_view(&state, &book, &viewer, now);
    let lanes: Vec<Lane<'_>> = views.iter()
        .filter_map(|v| v.people.as_ref().map(|p| Lane { name: Some(v.name.as_str()), jobs: &p.milestones })).collect();
    let chart = timeline_svg(&lanes, now);
    if !chart.is_empty() {
        html.push_str(&format!("<section><h2>The next three months</h2>{chart}</section>"));
    }
    for v in &views {
        let people = v.people.as_ref().expect("a chapter person's view has the people");
        html.push_str(&format!("<section><h2><a href=\"/h/{t}/k/{}\">{}</a>{}</h2>", esc(&v.id), esc(&v.name),
            if people.late.is_empty() { String::new() } else { format!(" <span class=\"tag late\">{} late</span>", people.late.len()) }));
        match &v.goal {
            Some(goal) => html.push_str(&format!("<p>{}</p>", esc(goal))),
            None => html.push_str("<p class=\"muted\">No goal set for this quarter yet.</p>"),
        }
        let soon: Vec<JobView> = people.milestones.iter()
            .filter(|j| j.item.target_at.map_or(true, |d| d <= horizon)).cloned().collect();
        if !soon.is_empty() {
            html.push_str("<h3>Coming up</h3>");
            html.push_str(&milestone_rows(&claim.key, &me, party_epoch(&state, &me), &claim.rules, &soon, now));
        }
        if !v.needs.is_empty() {
            html.push_str("<h3>Needs</h3>");
            html.push_str(&need_rows(&claim.token, &v.needs));
        }
        html.push_str("</section>");
    }
    link_page_response(StatusCode::OK, "The whole chapter", &html)
}

fn checked(form: &std::collections::HashMap<String, String>, k: &str) -> bool {
    form.get(k).is_some_and(|v| !v.is_empty() && v != "0" && v != "false")
}

type Form = axum::extract::Form<std::collections::HashMap<String, String>>;

/// A committee page's form: verify the link, take the lock, run the act as this person through
/// their link, and send them back to the committee's page.
async fn committee_form<F, Fut>(s: RestState, token: String, committee_id: Option<String>, f: F) -> axum::response::Response
where
    F: FnOnce(RestState, String, Option<String>) -> Fut,
    Fut: std::future::Future<Output = Result<String, ApiError>>,
{
    let claim = match verified_home(&s, &token).await {
        Ok(c) => c,
        Err(page) => return page,
    };
    let _serial = COMMITMENT_LOCK.lock().await;
    let me = { let ledger = s.ledger.lock().await; s.projected(&ledger).invites.canonical_id(&claim.party_id) };
    let back = match &committee_id {
        Some(k) => format!("<p><a href=\"/h/{}/k/{}\">Back to the committee</a></p>", esc(&claim.token), esc(k)),
        None => format!("<p><a href=\"/h/{}/team\">Back to the whole chapter</a></p>", esc(&claim.token)),
    };
    match f(s.clone(), me, Some(claim.digest.clone())).await {
        Ok(msg) => link_page_response(StatusCode::OK, "Saved", &format!("<h1>{}</h1>{back}", esc(&msg))),
        Err(e) if e.status.is_server_error() => {
            tracing::warn!("committee form not saved: {}", e.message);
            link_page_response(StatusCode::SERVICE_UNAVAILABLE, "Not saved",
                &format!("<h1>That didn't save just now. Please try again later.</h1>{back}"))
        }
        Err(e) => link_page_response(e.status, "Not saved", &format!("<h1>Not saved: {}</h1>{back}", esc(&e.message))),
    }
}

/// `POST /h/:token/k/:committee_id/plan`
pub(crate) async fn home_plan_set(
    State(s): State<RestState>, Path((token, committee_id)): Path<(String, String)>, axum::extract::Form(form): Form,
) -> axum::response::Response {
    let k = committee_id.clone();
    committee_form(s, token, Some(committee_id), |s, me, digest| async move {
        let period = form.get("period").filter(|p| !p.trim().is_empty()).cloned().unwrap_or_else(|| current_period(Utc::now()));
        let out = set_plan(&s, &k, &period, form.get("goal").map_or("", String::as_str), &me, AckVia::Link, digest).await?;
        Ok(out.words("The goal is saved."))
    }).await
}

/// `POST /h/:token/k/:committee_id/milestone`
pub(crate) async fn home_milestone_add(
    State(s): State<RestState>, Path((token, committee_id)): Path<(String, String)>, axum::extract::Form(form): Form,
) -> axum::response::Response {
    let k = committee_id.clone();
    committee_form(s, token, Some(committee_id), |s, me, _digest| async move {
        let field = |name: &str| form.get(name).cloned().unwrap_or_default();
        add_milestone(&s, &k, MilestoneBody { title: field("title"), date: field("date"), owner: field("owner"),
            backup: field("backup") }, &me).await?;
        Ok("Added. The owner and backup will hear about it.".to_string())
    }).await
}

/// `POST /h/:token/k/:committee_id/need`
pub(crate) async fn home_need_post(
    State(s): State<RestState>, Path((token, committee_id)): Path<(String, String)>, axum::extract::Form(form): Form,
) -> axum::response::Response {
    let k = committee_id.clone();
    committee_form(s, token, Some(committee_id), |s, me, digest| async move {
        let (_, out) = post_need(&s, &k, form.get("text").map_or("", String::as_str), checked(&form, "public"), &me, AckVia::Link, digest).await?;
        Ok(out.words("Posted. Everyone in the chapter can see it."))
    }).await
}

/// `POST /h/:token/needs/:need_id/offer`
pub(crate) async fn home_need_offer(
    State(s): State<RestState>, Path((token, need_id)): Path<(String, String)>,
) -> axum::response::Response {
    committee_form(s, token, None, |s, me, digest| async move {
        offer_need(&s, &need_id, &me, AckVia::Link, digest).await?;
        Ok("Thanks. The committee's leads will hear that you offered.".to_string())
    }).await
}

/// `POST /h/:token/needs/:need_id/close`
pub(crate) async fn home_need_close(
    State(s): State<RestState>, Path((token, need_id)): Path<(String, String)>, axum::extract::Form(form): Form,
) -> axum::response::Response {
    committee_form(s, token, None, |s, me, digest| async move {
        let outcome = if form.get("outcome").map(String::as_str) == Some("withdrawn") { NeedOutcome::Withdrawn } else { NeedOutcome::Filled };
        let out = close_need(&s, &need_id, outcome, &me, AckVia::Link, digest).await?;
        Ok(out.words("Closed."))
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

    fn day(days: i64) -> String {
        (Utc::now() + chrono::Duration::days(days)).with_timezone(&chapter_offset()).format("%Y-%m-%d").to_string()
    }

    /// A milestone keeps the date its lead gave, however far off. The date used to be read back
    /// from the owner's silence window, which is capped at 30 days, so a February milestone set in
    /// December showed as due in January.
    #[tokio::test]
    async fn a_milestone_keeps_its_date_when_it_is_more_than_a_month_off() {
        let (_dir, s) = fresh_rest_state(None).await;
        let (pat, quinn) = (contact(&s, "Pat Partner").await, contact(&s, "Quinn Q").await);
        let partners = committee(&s, "Partnerships", vec![pat.clone()], vec![quinn.clone()], false).await;
        let (far, near) = {
            let _serial = COMMITMENT_LOCK.lock().await;
            (add_milestone(&s, &partners, MilestoneBody { title: "Spring venue signed".into(), date: day(75),
                owner: quinn.party_id.clone(), backup: pat.party_id.clone() }, &pat.party_id).await.expect("far"),
             add_milestone(&s, &partners, MilestoneBody { title: "Shortlist of venues".into(), date: day(10),
                owner: quinn.party_id.clone(), backup: pat.party_id.clone() }, &pat.party_id).await.expect("near"))
        };
        let state = state_of(&s);
        let (far, near) = (&state.commitments[far["job_id"].as_str().unwrap()], &state.commitments[near["job_id"].as_str().unwrap()]);
        assert_eq!(far.ladder[0], commitments::MAX_WINDOW_HOURS, "the silence window is still capped at a month");
        assert!(near.ladder[0] < commitments::MAX_WINDOW_HOURS);
        // The date is what the job aims for, not a deadline.
        assert!(far.due_at.is_none() && near.due_at.is_none() && far.target_at.is_some() && near.target_at.is_some());

        let book = load_book(&s).unwrap();
        let now = Utc::now();
        let v = committee_view(&state, &book, &state.chapter.committees[&partners], &Viewer::Person { party_id: pat.party_id.clone() }, now);
        let stones = &v.people.as_ref().unwrap().milestones;
        // Soonest first, by their real dates.
        assert_eq!(stones.iter().map(|j| j.item.title.as_str()).collect::<Vec<_>>(), vec!["Shortlist of venues", "Spring venue signed"]);
        let days = |j: &JobView| (j.item.target_at.expect("dated") - now).num_days();
        assert!((9..=10).contains(&days(&stones[0])), "{}", days(&stones[0]));
        assert!((74..=75).contains(&days(&stones[1])), "{}", days(&stones[1]));
        assert!(stones.iter().all(|j| !j.item.late));
        // Not late a month in, when the window has run out but the date hasn't come.
        let later = now + chrono::Duration::days(40);
        let v = committee_view(&state, &book, &state.chapter.committees[&partners], &Viewer::Person { party_id: pat.party_id.clone() }, later);
        let far_then = v.people.as_ref().unwrap().milestones.iter().find(|j| j.item.title == "Spring venue signed").unwrap();
        assert!(!far_then.item.late, "a milestone is late when its date passes, not when its window does");
    }

    /// A milestone's date is not a deadline. When it passes in silence the job climbs its ladder
    /// to the backup and then the committee's leads, and stays open: a late venue still needs a
    /// venue. The sweep closes a job as missed only on `due_at`, which a milestone never has.
    #[tokio::test]
    async fn a_milestone_past_its_date_climbs_its_ladder_and_is_never_closed_as_missed() {
        let (_dir, s) = fresh_rest_state(None).await;
        let (pat, quinn) = (contact(&s, "Pat Partner").await, contact(&s, "Quinn Q").await);
        let partners = committee(&s, "Partnerships", vec![pat.clone()], vec![quinn.clone()], false).await;
        let m = {
            let _serial = COMMITMENT_LOCK.lock().await;
            add_milestone(&s, &partners, MilestoneBody { title: "Shortlist of venues".into(), date: day(3),
                owner: quinn.party_id.clone(), backup: pat.party_id.clone() }, &pat.party_id).await.expect("milestone")
        };
        let job = m["job_id"].as_str().unwrap().to_string();
        let date = state_of(&s).commitments[&job].target_at.expect("dated");

        // A day past its date: with the backup, open, and nothing missed.
        let r = crate::rest::commitments::sweep_once(&s, date + chrono::Duration::days(1)).await.expect("sweep");
        assert_eq!(r.commitments_missed, 0, "{r:?}");
        assert!(r.escalated >= 1, "{r:?}");
        let state = state_of(&s);
        let c = &state.commitments[&job];
        assert!(c.is_open() && c.resolved.is_none());
        assert_eq!(c.queue, commitments::QueuePos::Backup);
        // A fortnight past: with the leads, still open, still not missed.
        let r = crate::rest::commitments::sweep_once(&s, date + chrono::Duration::days(14)).await.expect("sweep");
        assert_eq!(r.commitments_missed, 0, "{r:?}");
        let state = state_of(&s);
        let c = &state.commitments[&job];
        assert!(c.is_open() && c.resolved.is_none());
        assert_eq!(c.queue, commitments::QueuePos::Leads);
        // And the committee's page shows it late, on its real date.
        let book = load_book(&s).unwrap();
        let v = committee_view(&state, &book, &state.chapter.committees[&partners], &Viewer::Person { party_id: pat.party_id.clone() },
            date + chrono::Duration::days(14));
        let people = v.people.as_ref().unwrap();
        assert_eq!(people.milestones.len(), 1);
        assert!(people.milestones[0].item.late && people.milestones[0].item.target_at == Some(date));
    }

    /// The done-when of slice 3: a lead sets a goal and a milestone; someone outside the
    /// committee offers on a need; the milestone escalates like any job.
    #[tokio::test]
    async fn a_lead_plans_someone_outside_offers_and_a_milestone_escalates_like_any_job() {
        let (_dir, s) = fresh_rest_state(None).await;
        let (nat, pat, quinn, out) = (contact(&s, "Natalie Lead").await, contact(&s, "Pat Partner").await,
            contact(&s, "Quinn Q").await, contact(&s, "Olu Outside").await);
        let yem = contact(&s, "Yemaya Co").await;
        committee(&s, "Chapter leads", vec![nat.clone(), yem], vec![], true).await;
        let partners = committee(&s, "Partnerships", vec![pat.clone()], vec![quinn.clone()], false).await;
        committee(&s, "Marketing", vec![out.clone()], vec![], false).await;
        let period = current_period(Utc::now());
        let _serial = COMMITMENT_LOCK.lock().await;

        // Only a lead of the committee (or a chapter lead) sets its plan.
        assert_eq!(set_plan(&s, &partners, &period, "Not mine to set", &quinn.party_id, AckVia::Link, None).await.unwrap_err().status,
            StatusCode::FORBIDDEN);
        set_plan(&s, &partners, &period, "Two venues signed for spring", &pat.party_id, AckVia::Link, Some("d".repeat(32)))
            .await.expect("plan");
        assert!(set_plan(&s, &partners, "next quarter", "x", &pat.party_id, AckVia::Link, None).await.is_err());
        // A chapter lead can set it too.
        set_plan(&s, &partners, &period, "Two venues signed for spring, one for summer", &nat.party_id, AckVia::Link, None)
            .await.expect("chapter lead");

        // A milestone is a job with an owner, a backup and a date.
        let m = add_milestone(&s, &partners, MilestoneBody { title: "February venue booked".into(), date: day(20),
            owner: quinn.party_id.clone(), backup: pat.party_id.clone() }, &pat.party_id).await.expect("milestone");
        assert_eq!(add_milestone(&s, &partners, MilestoneBody { title: "x".into(), date: day(20), owner: quinn.party_id.clone(),
            backup: quinn.party_id.clone() }, &pat.party_id).await.unwrap_err().status, StatusCode::BAD_REQUEST);
        assert!(add_milestone(&s, &partners, MilestoneBody { title: "x".into(), date: day(-2), owner: quinn.party_id.clone(),
            backup: pat.party_id.clone() }, &pat.party_id).await.is_err(), "a date in the past");
        assert_eq!(add_milestone(&s, &partners, MilestoneBody { title: "x".into(), date: day(20), owner: quinn.party_id.clone(),
            backup: pat.party_id.clone() }, &out.party_id).await.unwrap_err().status, StatusCode::FORBIDDEN);

        // A need, and an offer from someone on another committee.
        let (need_id, posted) = post_need(&s, &partners, "A venue for 60 in February", true, &pat.party_id, AckVia::Link, None)
            .await.expect("need");
        assert!(matches!(posted, ActOutcome::Recorded { .. }), "with no law about evidence, a link posts alone");
        assert_eq!(post_need(&s, &partners, "x", false, &out.party_id, AckVia::Link, None).await.unwrap_err().status,
            StatusCode::FORBIDDEN);
        offer_need(&s, &need_id, &out.party_id, AckVia::Link, None).await.expect("offer");
        assert_eq!(offer_need(&s, &need_id, &out.party_id, AckVia::Link, None).await.unwrap_err().status, StatusCode::CONFLICT);
        assert_eq!(offer_need(&s, &need_id, "nobody-we-know", AckVia::Link, None).await.unwrap_err().status, StatusCode::FORBIDDEN);
        drop(_serial);

        let state = state_of(&s);
        let book = load_book(&s).unwrap();
        let now = Utc::now();
        let k = &state.chapter.committees[&partners];

        // What the outsider sees: the goal, the milestone with its people, the need, their own offer.
        let seen = committee_view(&state, &book, k, &Viewer::Person { party_id: out.party_id.clone() }, now);
        assert_eq!(seen.goal.as_deref(), Some("Two venues signed for spring, one for summer"));
        let people = seen.people.as_ref().unwrap();
        assert_eq!(people.milestones.len(), 1);
        assert_eq!(people.milestones[0].kind, JobKind::Milestone);
        assert_eq!((people.milestones[0].item.owner.name.as_str(), people.milestones[0].item.backup.name.as_str()),
            ("Quinn Q", "Pat Partner"));
        assert!(!people.can_edit);
        assert_eq!(seen.needs.len(), 1);
        assert!(seen.needs[0].offered && seen.needs[0].offers.is_none() && !seen.needs[0].can_close);
        // What the committee's lead sees: who offered.
        let led = committee_view(&state, &book, k, &Viewer::Person { party_id: pat.party_id.clone() }, now);
        assert_eq!(led.needs[0].offers.as_ref().unwrap()[0].name, "Olu Outside");
        assert!(led.needs[0].can_close && led.people.as_ref().unwrap().can_edit);
        // What a visitor sees: the goal and the public need. No person, no milestone.
        let public = committee_view(&state, &book, k, &Viewer::Visitor, now);
        assert_eq!(public.goal.as_deref(), Some("Two venues signed for spring, one for summer"));
        assert_eq!(public.needs.len(), 1);
        assert!(public.people.is_none() && public.needs[0].offers.is_none());
        let text = serde_json::to_string(&public).unwrap();
        for name in ["Olu", "Pat Partner", "Quinn", "Natalie"] {
            assert!(!text.contains(name), "a visitor's committee names {name}: {text}");
        }

        // The lead hears about the offer, once; nobody else does.
        let notices = offer_notices(&state, &book);
        assert_eq!(notices.len(), 1);
        assert_eq!(notices[0].1.party_id, pat.party_id);
        assert!(notices[0].3.contains("Olu Outside") && notices[0].3.contains("A venue for 60 in February"));

        // The timeline draws that milestone, and says in words what the colour says.
        let chart = timeline_svg(&[Lane { name: Some("Partnerships"), jobs: &people.milestones }], now);
        assert!(chart.starts_with("<svg class=\"timeline\""), "{chart}");
        assert!(chart.contains(">February venue booked</text>") && chart.contains(">Quinn · on track · "), "{chart}");
        assert!(chart.contains("<title>February venue booked: Quinn Q, backup Pat Partner. on track. Due "), "{chart}");
        assert!(chart.contains("class=\"bar ontrack\"") && chart.contains("<circle class=\"ontrack\""), "{chart}");
        assert!(chart.contains(">Partnerships</text>") && chart.contains(">today</text>"), "{chart}");
        assert!(chart.contains("Timeline of 1 open milestone from "), "{chart}");
        // Nothing in it is a link, a form or a style attribute (the link pages allow no inline style).
        for banned in ["<a ", "href", "<form", "style=", "<script"] {
            assert!(!chart.contains(banned), "{banned}: {chart}");
        }
        assert_eq!(timeline_svg(&[Lane { name: Some("Marketing"), jobs: &[] }], now), "", "nothing dated, nothing drawn");

        // Only what is inside the window is drawn as inside it.
        let at = |days: i64, title: &str, late: bool| {
            let mut j = people.milestones[0].clone();
            j.item.title = title.to_string();
            j.item.target_at = Some(now + chrono::Duration::days(days));
            j.item.target_day = j.item.target_at.map(local_day);
            j.item.late = late;
            j
        };
        // Dated after the window: said, not drawn. Alone, there is no chart at all.
        let far = at(TIMELINE_AHEAD_DAYS + 30, "Summer venue", false);
        assert_eq!(timeline_svg(&[Lane { name: None, jobs: &[far.clone()] }], now), "");
        let chart = timeline_svg(&[Lane { name: None, jobs: &[people.milestones[0].clone(), far.clone()] }], now);
        assert!(!chart.contains("Summer venue"), "{chart}");
        assert!(chart.contains("Timeline of 1 open milestone from ") && chart.contains("1 more is dated after "), "{chart}");
        assert_eq!(chart.matches("<circle").count(), 1, "{chart}");
        // Due before the window, and still open: a mark at the edge with its date in words, and
        // no dot that would put its date inside the window.
        let old = at(-(TIMELINE_BACK_DAYS + 30), "Autumn recap", true);
        let chart = timeline_svg(&[Lane { name: None, jobs: &[old.clone(), people.milestones[0].clone()] }], now);
        assert!(chart.contains("class=\"bar late off\" x=\"6\"") && chart.contains("width=\"10\""), "{chart}");
        assert!(chart.contains(&format!("late · {}", old.item.target_day.as_deref().unwrap())), "{chart}");
        assert!(chart.contains("was due before ") && chart.contains("Timeline of 2 open milestones from "), "{chart}");
        assert_eq!(chart.matches("<circle").count(), 1, "the late one has no dot: {chart}");
        assert!(!chart.contains("class=\"lane\""), "an unnamed lane has no heading");
        // The edges of the window themselves are inside it.
        let chart = timeline_svg(&[Lane { name: None, jobs: &[at(TIMELINE_AHEAD_DAYS - 1, "Edge", false), at(-(TIMELINE_BACK_DAYS - 1), "Just late", true)] }], now);
        assert_eq!(chart.matches("<circle").count(), 2, "{chart}");
        assert!(!chart.contains(" off\"") && !chart.contains("more is dated"), "{chart}");

        // No line runs off the chart, whatever things are called; the whole of it is in the title.
        let mut long = at(20, &format!("<b>{}", "W".repeat(76)), false);
        long.item.owner.name = format!("{} Smith", "W".repeat(40));
        long.item.state = ItemState::WithBackup;
        let lane_name = "W".repeat(70);
        let chart = timeline_svg(&[Lane { name: Some(lane_name.as_str()), jobs: &[long.clone(), old] }], now);
        let svg = &chart[..chart.find("</svg>").unwrap()];
        for line in svg.split("</text>") {
            let words = line.rsplit('>').next().unwrap().replace("&lt;", "<").replace("&gt;", ">");
            assert!(words.chars().count() <= TL_LINE_MAX_CHARS, "{} characters: {words}", words.chars().count());
        }
        assert!(chart.contains("&lt;b&gt;") && !chart.contains("<b>") && chart.contains("… · with backup · "), "{chart}");
        assert!(chart.contains(&format!("<title>&lt;b&gt;{}: {} Smith, backup ", "W".repeat(76), "W".repeat(40))), "{chart}");
        assert!(chart.contains("class=\"bar waiting\""), "{chart}");

        // The milestone is a job like any other: the sweep moves it to the backup when its date
        // passes in silence, and then to the committee's leads.
        let job = m["job_id"].as_str().unwrap().to_string();
        let c = &state.commitments[&job];
        assert_eq!(c.group.as_deref(), Some(ch::plan_group(&partners, &m["period"].as_str().unwrap().to_string()).as_str()));
        assert_eq!(c.ladder.len(), 2);
        assert_eq!(lead_parties(&state, c).iter().map(|p| p.party_id.clone()).collect::<Vec<_>>(), vec![pat.party_id.clone()]);
        let target = c.opened_at + chrono::Duration::hours(i64::from(c.ladder[0]));
        let late = committee_view(&state, &book, k, &Viewer::Person { party_id: out.party_id.clone() },
            target + chrono::Duration::hours(1));
        assert_eq!(late.people.as_ref().unwrap().late.len(), 1, "past its date, it is late before anyone asks");

        // Closing the need: only its committee's lead (or a chapter lead).
        let _serial = COMMITMENT_LOCK.lock().await;
        assert_eq!(close_need(&s, &need_id, NeedOutcome::Filled, &out.party_id, AckVia::Link, None).await.unwrap_err().status,
            StatusCode::FORBIDDEN);
        close_need(&s, &need_id, NeedOutcome::Filled, &pat.party_id, AckVia::Link, None).await.expect("close");
        drop(_serial);
        let state = state_of(&s);
        assert!(needs_view(&state, &book, &state.chapter.committees[&partners], &Viewer::Visitor).is_empty());
        assert!(offer_notices(&state, &book).is_empty(), "a closed need sends nothing more");
    }
}
