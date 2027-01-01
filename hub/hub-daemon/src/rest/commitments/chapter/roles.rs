//! Chapter roles, slice S1 (`hub/docs/PRD_CHAPTER_ROLES_INTAKE_MEMBERSHIP.md` §3a, §9): who leads
//! the chapter, who answers its email, and how either changes hands.
//!
//! The rules are `hub_lib::chapter_roles`. This file brings the clock, the chapter's law, the
//! jobs that move with a role, and the page.
//!
//! **Setting the roles up** ([`prepare`]) takes four entries, since the ledger has no way to write
//! several at once. It can stop between any two: each role reads from the committee until it is
//! held, and the next call finishes what is missing.

use super::*;
use hub_lib::chapter_roles::{
    self as cr, ChapterRole, Holder, Holders, HoldBasis, Notice, OfferAnswer, Outgoing, RoleActor, RoleOffer, Slot,
};
use hub_lib::events::RoleKind;
use web4_core::role::SocietyRole;

/// The norm a Chapter-lead offer waits under. It is the role's own rule (Q1), so a person's key or
/// a law that allows the action doesn't lift it.
const SECOND_LEAD_NORM: &str = "a second chapter lead confirms a new chapter lead";

fn forbidden(m: &str) -> ApiError {
    ApiError { status: StatusCode::FORBIDDEN, message: m.to_string() }
}

/// What a role is called on a page.
fn role_words(role: ChapterRole) -> &'static str {
    match role {
        ChapterRole::ChapterLead => "chapter lead",
        ChapterRole::Intake => "answering the chapter's email",
    }
}

fn offer_words(o: &RoleOffer) -> &'static str {
    match (o.role, o.slot) {
        (ChapterRole::ChapterLead, _) => "be a chapter lead",
        (ChapterRole::Intake, Slot::Backup) => "be the backup for the chapter's email",
        (ChapterRole::Intake, _) => "answer the chapter's email",
    }
}

// ---------------------------------------------------------------------------------------------
// Reading
// ---------------------------------------------------------------------------------------------

/// The chapter leads at `now`, in seat order. Before the role is set up: the leads of the
/// committee that answers the chapter's email.
pub(crate) fn chapter_leads(state: &HubState, now: DateTime<Utc>) -> Vec<PartyRef> {
    match state.chapter.roles.get(&ChapterRole::ChapterLead) {
        Some(h) => h.active(now).into_iter().map(|p| canonical(state, p)).collect(),
        None => state.chapter.inbox().map(|k| k.leads.iter().map(|p| canonical(state, p)).collect()).unwrap_or_default(),
    }
}

/// Everyone who could take an email to the chapter, in the order it would reach them: whoever
/// answers it, their backup, then the chapter leads (§2.4). Each person once.
pub(crate) fn intake_line(state: &HubState, now: DateTime<Utc>) -> Vec<PartyRef> {
    let Some(h) = state.chapter.roles.get(&ChapterRole::Intake) else {
        return state.chapter.inbox().map(|k| committee_people(state, k)).unwrap_or_default();
    };
    let mut out: Vec<PartyRef> = Vec::new();
    for p in h.active(now).into_iter().map(|p| canonical(state, p)).chain(chapter_leads(state, now)) {
        if !out.iter().any(|q| q.party_id == p.party_id) {
            out.push(p);
        }
    }
    out
}

/// Who a new email to the chapter goes to: an owner and a backup, always two people. `None` only
/// when the role's holders and the chapter leads are fewer than two.
pub(crate) fn intake_route(state: &HubState, now: DateTime<Utc>) -> Option<(PartyRef, PartyRef)> {
    match intake_line(state, now).as_slice() {
        [a, b, ..] => Some((a.clone(), b.clone())),
        _ => None,
    }
}

/// Who a request to this committee goes to: the Intake role for the committee that answers the
/// chapter's email, the first two people for any other.
pub(crate) fn request_pair(state: &HubState, k: &Committee) -> Option<(PartyRef, PartyRef)> {
    if k.inbox {
        return intake_route(state, Utc::now());
    }
    k.intake_pair().map(|(a, b)| (canonical(state, &a), canonical(state, &b)))
}

/// Everyone who holds a chapter role.
pub(crate) fn role_holders(state: &HubState) -> Vec<PartyRef> {
    state.chapter.roles.values().flat_map(|h| h.holders.all()).filter_map(Holder::party)
        .map(|p| canonical(state, p)).collect()
}

// ---------------------------------------------------------------------------------------------
// Setting up, and what is due
// ---------------------------------------------------------------------------------------------

/// Set up whichever of the two roles the chapter doesn't have yet, from the committee that
/// answers its email. Does nothing without one. The caller holds [`COMMITMENT_LOCK`].
///
/// surface: chapter_roles_constitute   act: record who already leads, and who already answers the email, as roles
/// S: low/reversible [construct: changes nobody's power: each role starts with exactly who it read from]
/// R: n/a (internal)   W: pass [construct: the Sovereign's act, from a committee the operator flagged]
/// O: pass [construct: COMMITMENT_LOCK; resumable between any two writes; chapter check before each holding]
/// A: pass [construct: RoleCreated, then ChapterRoleHeld basis migrated, by sovereign]
/// V: n/a (reversible)
/// verdict: PASS
async fn constitute(s: &RestState) -> Result<bool, ApiError> {
    let mut wrote = false;
    for role in ChapterRole::ALL {
        let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
        if state.chapter.roles.contains_key(&role) {
            continue;
        }
        let Some(k) = state.chapter.inbox() else { return Ok(wrote) };
        let who = |p: &PartyRef| Holder::person(canonical(&state, p));
        let holders = match role {
            ChapterRole::ChapterLead => {
                let mut seats: Vec<Holder> = Vec::new();
                for h in k.leads.iter().map(who) {
                    if !seats.contains(&h) {
                        seats.push(h);
                    }
                }
                Holders::Seats { seats }
            }
            ChapterRole::Intake => {
                let Some((a, b)) = k.intake_pair().map(|(a, b)| (who(&a), who(&b))) else { return Ok(wrote) };
                Holders::Pair { backup: Some(b).filter(|b| *b != a), primary: Some(a) }
            }
        };
        let name = role.entity_name();
        let existing = state.roles.values().find(|r| !r.retired && r.role == SocietyRole::Custom(name.clone())).map(|r| r.role_lct_id);
        let role_lct_id = match existing {
            Some(id) => id,
            None => {
                let id = Uuid::new_v4();
                // A hub has one chapter, so its roles sit at the top: there is no chapter entity to
                // name as their parent. Holders are on ChapterRoleHeld, since most have no LCT.
                witness_event(s, HubEvent::RoleCreated {
                    role_lct_id: id, role: SocietyRole::Custom(name), role_kind: RoleKind::Office, charter: None,
                    parent_role_lct_id: None, initial_occupant: None, created_by: s.sovereign_lct_id,
                }).await?;
                id
            }
        };
        chapter_witness(s, HubEvent::ChapterRoleHeld {
            role, role_lct_id, holders, by: RoleActor::Sovereign, via: AckVia::Operator, basis: HoldBasis::Migrated,
            prior_index: None, link_digest: None,
        }).await?;
        wrote = true;
    }
    Ok(wrote)
}

/// What a settling pass wrote.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Settled {
    pub handed_back: u32,
    pub lapsed: u32,
    /// Agent seats whose term ran out, or that nobody confirmed in time.
    pub seats_ended: u32,
}

/// Record what has come due: offers nobody answered, and hand-backs whose notice is over. The
/// caller holds [`COMMITMENT_LOCK`].
pub(crate) async fn settle(s: &RestState, now: DateTime<Utc>) -> Result<Settled, ApiError> {
    let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
    let mut out = Settled::default();
    for o in state.chapter.role_offers.values().filter(|o| o.is_open() && o.lapses_at <= now) {
        chapter_witness(s, HubEvent::RoleOfferAnswered {
            offer_id: o.offer_id.clone(), answer: OfferAnswer::Lapsed, by: None, via: None, link_digest: None,
        }).await?;
        out.lapsed += 1;
    }
    let due: Vec<(ChapterRole, String, Notice)> = state.chapter.roles.values()
        .flat_map(|h| h.notices.iter().filter(|(_, n)| n.effective_at <= now).map(|(id, n)| (h.role, id.clone(), n.clone())))
        .collect();
    for (role, me, n) in due {
        write_hand_back(s, role, &me, n.via, n.link_digest).await?;
        // The clock moved the jobs, not the person: they gave their word some days ago.
        move_intake_jobs(s, &me, SWEEP_ACTOR, AckVia::Operator, None).await?;
        out.handed_back += 1;
    }
    out.seats_ended = settle_seats(s, &state, now).await?;
    Ok(out)
}

/// Roles set up and nothing overdue: where every role act starts. The caller holds
/// [`COMMITMENT_LOCK`].
pub(crate) async fn prepare(s: &RestState, now: DateTime<Utc>) -> Result<HubState, ApiError> {
    constitute(s).await?;
    settle(s, now).await?;
    let ledger = s.ledger.lock().await;
    Ok(s.projected(&ledger))
}

/// The sweep's own setup: a hub upgraded to this version gets its roles without anyone acting.
pub(crate) async fn constitute_from_sweep(s: &RestState) {
    let _serial = COMMITMENT_LOCK.lock().await;
    match constitute(s).await {
        Ok(true) => tracing::info!("chapter roles set up from the committee that answers the chapter's email"),
        Ok(false) => {}
        Err(e) => tracing::warn!("chapter roles not set up (retries next tick): {}", e.message),
    }
}

/// `events`, each checked against the chapter as the ones before it leave it. Nothing is written,
/// so an act of several entries is refused whole or not at all.
pub(crate) fn dry_run(chapter: &ch::Chapter, events: &[HubEvent]) -> Result<(), ApiError> {
    let mut c = chapter.clone();
    for e in events {
        ch::check(&c, e).map_err(ch_refused)?;
        ch::fold(&mut c, e, Utc::now(), u64::MAX);
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// Acts
// ---------------------------------------------------------------------------------------------

fn held<'a>(state: &'a HubState, role: ChapterRole) -> Result<&'a cr::Holding, ApiError> {
    state.chapter.roles.get(&role).ok_or_else(|| ApiError::conflict(
        "the chapter's roles aren't set up yet: the hub's operator has to say which committee answers the chapter's email"))
}

pub(crate) struct OfferAsk {
    pub role: ChapterRole,
    pub slot: Slot,
    pub to: String,
    /// Left out: the slot's default (§3a).
    pub outgoing: Option<Outgoing>,
}

/// Offer someone a place in a role. The caller holds [`COMMITMENT_LOCK`].
///
/// surface: chapter_role_offer   act: offer a person a role; a Chapter-lead offer waits for a second lead
/// S: low/reversible [construct: changes no holder; the offeree may decline, and it lapses in 14 days]
/// R: n/a [construct: the public listener; reachability grants nothing]
/// W: pass [construct: a chapter lead, or the holder of the place; a sole lead's naming is their own act]
/// O: pass [construct: COMMITMENT_LOCK; chapter check, which dry-runs the acceptance, before witness]
/// A: pass [construct: RoleOffered carries by, via and, when confirmed, the second lead]
/// V: present [construct: a different human lead confirms a Chapter-lead offer, whatever the proposer's evidence
///    and whatever the chapter's law allows; a law that denies still denies]
/// verdict: PASS
pub(crate) async fn offer_role(
    s: &RestState, ask: OfferAsk, me: &str, ev: impl Into<Evidence>, digest: Option<String>,
) -> Result<(String, ActOutcome), ApiError> {
    let ev: Evidence = ev.into();
    let now = Utc::now();
    let state = prepare(s, now).await?;
    let h = held(&state, ask.role)?;
    let leads = is_chapter_lead(&state, me);
    let place = h.active_at(ask.slot, now).cloned();
    if !leads && (ask.role == ChapterRole::ChapterLead || !place.as_ref().is_some_and(|p| p.party_id == me)) {
        return Err(forbidden("only a chapter lead, or whoever does this now, can offer it to someone"));
    }
    let to = known_party(&state, &ask.to, "person")?;
    let outgoing = ask.outgoing.unwrap_or(if ask.slot == Slot::Seat { Outgoing::Stays } else { Outgoing::Out });
    let offer_id = ch::new_id();
    let event = HubEvent::RoleOffered {
        offer_id: offer_id.clone(), role: ask.role, role_lct_id: h.role_lct_id, slot: ask.slot, to: Holder::person(to.clone()),
        displaces: place, outgoing, by: me.to_string(), via: ev.via, link_digest: digest.clone(),
        lapses_at: now + chrono::Duration::days(cr::OFFER_TTL_DAYS),
        proposal_id: None, confirmed_by: None, confirmed_via: None,
    };
    if ask.role != ChapterRole::ChapterLead {
        let law_role = if leads { LEAD_ROLE } else { PERSON_ROLE };
        return Ok((offer_id, governed_act(s, law_role, event, me, ev, digest).await?));
    }
    ch::check(&state.chapter, &event).map_err(ch_refused)?;
    let alone = cr::other_leads(&state.chapter, me).is_empty();
    match evidence_law_says(s, LEAD_ROLE, &event, ev).await? {
        LawSays::Deny(norm) => Err(forbidden(&format!("the chapter's rules don't allow this ({norm})"))),
        LawSays::Escalate(norm) if alone => Err(forbidden(&format!(
            "the chapter's rules ask for a second lead here ({norm}), and you're the only one"))),
        LawSays::Allow if alone => Ok((offer_id, ActOutcome::Recorded { index: chapter_witness(s, event).await? })),
        _ => {
            // Each offer has its own id, so the usual "already waiting" test can't see a repeat.
            let file = load_waiting(&s.paths.root)?;
            let repeat = state.chapter.act_proposals.values().filter(|p| p.is_waiting(now)).any(|p| matches!(
                file.acts.get(&p.sha256), Some(HubEvent::RoleOffered { role: ChapterRole::ChapterLead, to: Holder::Party { party, .. }, .. })
                    if state.invites.canonical_id(&party.party_id) == to.party_id));
            if repeat {
                return Err(ApiError::conflict("that is already waiting for a second lead to confirm it"));
            }
            Ok((offer_id, wait_for_second(s, LEAD_ROLE, event, me, ev.via, digest, SECOND_LEAD_NORM.to_string(), false).await?))
        }
    }
}

/// The open offer, if it hasn't run out at `now`.
fn live_offer<'a>(state: &'a HubState, offer_id: &str, now: DateTime<Utc>) -> Result<&'a RoleOffer, ApiError> {
    let o = cr::open_offer(&state.chapter, offer_id).map_err(ch_refused)?;
    if o.lapses_at <= now {
        return Err(ApiError { status: StatusCode::GONE, message: "that offer ran out; ask for a new one".into() });
    }
    Ok(o)
}

fn offered_to_me(o: &RoleOffer, me: &str) -> Result<(), ApiError> {
    if o.to.is_party(me) { Ok(()) } else { Err(forbidden("only the person it was offered to can answer it")) }
}

/// Accept an offered place. The swap is this one entry: who comes in and who goes out, as the
/// offer said. The caller holds [`COMMITMENT_LOCK`].
///
/// surface: chapter_role_accept   act: take up a role
/// S: medium/reversible [construct: the holder can hand it back; a lead names only with a second lead]
/// R: n/a   W: pass [construct: the offeree only; for Chapter lead, on their own evidence]
/// O: pass [construct: COMMITMENT_LOCK; deadline read at use; chapter check re-derives the holding]
/// A: pass [construct: ChapterRoleHeld basis accepted names the offer]
/// V: present [construct: an offer a sole lead sent is refused here once another lead is seated, until confirmed]
/// verdict: PASS
pub(crate) async fn accept_offer(
    s: &RestState, offer_id: &str, me: &str, ev: impl Into<Evidence>, digest: Option<String>,
) -> Result<u64, ApiError> {
    let ev: Evidence = ev.into();
    let now = Utc::now();
    let state = prepare(s, now).await?;
    let o = live_offer(&state, offer_id, now)?;
    offered_to_me(o, me)?;
    let h = held(&state, o.role)?;
    let next = cr::holders_after(h, o.slot, &o.to, o.displaces.as_ref(), o.outgoing, &o.by).map_err(ch_refused)?;
    let out = governed_act(s, PERSON_ROLE, HubEvent::ChapterRoleHeld {
        role: o.role, role_lct_id: h.role_lct_id, holders: next.clone(), by: RoleActor::Party(me.to_string()), via: ev.via,
        basis: HoldBasis::Accepted { offer_id: o.offer_id.clone() }, prior_index: Some(h.index), link_digest: digest.clone(),
    }, me, ev, digest.clone()).await?;
    if o.role == ChapterRole::Intake {
        for gone in h.holders.all().into_iter().filter_map(Holder::party).filter(|p| !next.holds(&p.party_id)) {
            move_intake_jobs(s, &gone.party_id, me, ev.via, digest.clone()).await?;
        }
    }
    out.index().ok_or_else(|| ApiError::conflict("that can't wait for someone else"))
}

/// Turn an offer down. No reason is asked for. The caller holds [`COMMITMENT_LOCK`].
pub(crate) async fn decline_offer(
    s: &RestState, offer_id: &str, me: &str, via: AckVia, digest: Option<String>,
) -> Result<u64, ApiError> {
    let now = Utc::now();
    let state = prepare(s, now).await?;
    offered_to_me(live_offer(&state, offer_id, now)?, me)?;
    chapter_witness(s, HubEvent::RoleOfferAnswered {
        offer_id: offer_id.to_string(), answer: OfferAnswer::Declined, by: Some(me.to_string()), via: Some(via), link_digest: digest,
    }).await
}

/// Confirm an offer that went out while there was one lead, now that there are more (§3a). The
/// deadline doesn't move. The caller holds [`COMMITMENT_LOCK`].
pub(crate) async fn confirm_offer(
    s: &RestState, offer_id: &str, me: &str, ev: impl Into<Evidence>, digest: Option<String>,
) -> Result<u64, ApiError> {
    let ev: Evidence = ev.into();
    let now = Utc::now();
    let state = prepare(s, now).await?;
    let o = live_offer(&state, offer_id, now)?;
    if !is_chapter_lead(&state, me) || o.by == me {
        return Err(forbidden("only another chapter lead can confirm this"));
    }
    governed_act(s, LEAD_ROLE, HubEvent::RoleOfferConfirmed {
        offer_id: offer_id.to_string(), confirmed_by: me.to_string(), confirmed_via: ev.via, link_digest: digest.clone(),
    }, me, ev, digest).await?.index().ok_or_else(|| ApiError::conflict("that can't wait for someone else"))
}

async fn write_hand_back(s: &RestState, role: ChapterRole, me: &str, via: AckVia, digest: Option<String>) -> Result<u64, ApiError> {
    let event = {
        let ledger = s.ledger.lock().await;
        let state = s.projected(&ledger);
        hand_back_event(held(&state, role)?, me, via, digest)
    };
    chapter_witness(s, event).await
}

pub(crate) fn hand_back_event(h: &cr::Holding, me: &str, via: AckVia, digest: Option<String>) -> HubEvent {
    HubEvent::ChapterRoleHeld {
        role: h.role, role_lct_id: h.role_lct_id, holders: h.holders.without(me), by: RoleActor::Party(me.to_string()), via,
        basis: HoldBasis::HandedBack, prior_index: Some(h.index), link_digest: digest,
    }
}

/// Give a role back, now or after some days' notice. The caller holds [`COMMITMENT_LOCK`].
///
/// surface: chapter_role_hand_back   act: leave a role one holds
/// S: medium/reversible [construct: it can be offered back]
/// R: n/a   W: pass [construct: the holder only; a lead's seat on their own evidence, never their assistant's]
/// O: pass [construct: COMMITMENT_LOCK; the standing-lead rule is in the chapter check, counted from when notice is given]
/// A: pass [construct: ChapterRoleHeld basis handed_back, or ChapterRoleNoticeGiven]
/// V: n/a (reversible)
/// verdict: PASS
pub(crate) async fn hand_back(
    s: &RestState, role: ChapterRole, notice_days: u32, me: &str, ev: impl Into<Evidence>, digest: Option<String>,
) -> Result<u64, ApiError> {
    let ev: Evidence = ev.into();
    if notice_days > cr::MAX_NOTICE_DAYS {
        return Err(ApiError::bad_request(format!("notice can be up to {} days", cr::MAX_NOTICE_DAYS)));
    }
    let now = Utc::now();
    let state = prepare(s, now).await?;
    let h = held(&state, role)?;
    if !h.holds_at(me, now) {
        return Err(forbidden("that isn't yours to hand back"));
    }
    let event = if notice_days == 0 {
        hand_back_event(h, me, ev.via, digest.clone())
    } else {
        HubEvent::ChapterRoleNoticeGiven { role, role_lct_id: h.role_lct_id,
            effective_at: now + chrono::Duration::days(i64::from(notice_days)), by: me.to_string(), via: ev.via, link_digest: digest.clone() }
    };
    let out = governed_act(s, PERSON_ROLE, event, me, ev, digest.clone()).await?;
    if notice_days == 0 && role == ChapterRole::Intake {
        move_intake_jobs(s, me, me, ev.via, digest).await?;
    }
    out.index().ok_or_else(|| ApiError::conflict("that can't wait for someone else"))
}

/// Someone stopped answering the chapter's email: the emails still open in their name go to
/// whoever a new one would go to first, and those they were the backup on get another backup. The
/// caller holds [`COMMITMENT_LOCK`].
pub(crate) async fn move_intake_jobs(
    s: &RestState, leaver: &str, by: &str, via: AckVia, digest: Option<String>,
) -> Result<(), ApiError> {
    let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
    let now = Utc::now();
    if state.chapter.roles.get(&ChapterRole::Intake).is_some_and(|h| h.holds_at(leaver, now)) {
        return Ok(());
    }
    // One person is enough here: an email already open is better with whoever is left than with
    // someone who has stopped. (A new one still needs two, as it always has.)
    if let Some(owner) = intake_line(&state, now).into_iter().find(|p| p.party_id != leaver) {
        for c in state.commitments.values().filter(|c| c.is_open() && c.owner.party_id == leaver && is_chapter_email(&state, c)) {
            // If that was the backup, the two swap, and the next step replaces the leaver.
            witness_move(s, c, MoveBody { by: by.to_string(), move_kind: MoveKind::Handoff, to: Some(owner.clone()), note_ref: None },
                via, digest.clone()).await?;
        }
    }
    replace_backup(s, leaver, by, via, digest, false).await
}

/// A request still with the committee that answers the chapter's email.
pub(crate) fn is_chapter_email(state: &HubState, c: &Commitment) -> bool {
    let inbox = state.chapter.inbox().map(|k| k.committee_id.as_str());
    inbox.is_some() && state.chapter.request_of_commitment(&c.commitment_id).map(|r| r.committee_id.as_str()) == inbox
}

/// Give every open job someone was the backup on another backup: the chapter's emails, or, when
/// they are leaving the chapter (`all`), everything. In order: for an email, whoever answers the
/// chapter's email next; otherwise the job's own leads, then the chapter leads; when leaving, then
/// anyone in the chapter. Never the owner. The caller holds [`COMMITMENT_LOCK`].
///
/// surface: chapter_backup_replace   act: name a new backup on jobs whose backup has gone
/// S: low/reversible [construct: changes no owner; the next change replaces it]
/// R: n/a (internal)   W: pass [construct: only for someone who stopped or left, by that act or the sweep's]
/// O: pass [construct: COMMITMENT_LOCK; commitments::check refuses the owner, the same backup, or a closed job]
/// A: pass [construct: CommitmentBackupChanged carries by, via and the link's digest]
/// V: n/a (reversible)
/// verdict: PASS
pub(crate) async fn replace_backup(
    s: &RestState, leaver: &str, by: &str, via: AckVia, digest: Option<String>, all: bool,
) -> Result<(), ApiError> {
    let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
    let now = Utc::now();
    for c in state.commitments.values().filter(|c| c.is_open() && c.backup.party_id == leaver) {
        let email = is_chapter_email(&state, c);
        if !all && !email {
            continue;
        }
        let first = if email { intake_line(&state, now) } else { lead_parties(&state, c) };
        let anyone = if all { chapter_people(&state) } else { Vec::new() };
        // (`left_without_a_backup` relies on `anyone`: when leaving, only the owner is passed over.)
        let next = first.into_iter().chain(chapter_leads(&state, now)).chain(anyone)
            .find(|p| p.party_id != leaver && p.party_id != c.owner.party_id);
        match next {
            Some(to) => {
                checked_witness(s, HubEvent::CommitmentBackupChanged { commitment_id: c.commitment_id.clone(), to, by: by.to_string(),
                    via, link_digest: digest.clone() }).await?;
            }
            // `leave` refuses before its first entry when this would happen.
            None if all => tracing::error!(commitment = %c.commitment_id, "someone left and nobody could take over as this job's backup"),
            // Still in the chapter, and nobody else could do it: better them than nobody.
            None => tracing::info!(commitment = %c.commitment_id, "no one else can back this job up; its backup stays"),
        }
    }
    Ok(())
}

/// The open jobs that would still name `leaver` as their backup once they had gone, because the
/// job's owner would be the only person left. `after` is the chapter without them. Only a chapter
/// where no committee answers the email can get here: that committee always keeps two people.
pub(crate) fn left_without_a_backup<'a>(after: &'a HubState, leaver: &str) -> Vec<&'a Commitment> {
    let people = chapter_people(after);
    after.commitments.values().filter(|c| c.is_open() && c.backup.party_id == leaver
        && !people.iter().any(|p| p.party_id != leaver && p.party_id != c.owner.party_id)).collect()
}

/// The operator's change to who leads: the Chapter-lead holding, in the Sovereign's name (§9).
/// `None` when these are already the leads, or the role isn't set up.
pub(crate) fn sovereign_seats(state: &HubState, leads: &[PartyRef]) -> Option<HubEvent> {
    let h = state.chapter.roles.get(&ChapterRole::ChapterLead)?;
    let same = h.holders.all().len() == leads.len() && leads.iter().all(|p| h.holders.holds(&p.party_id));
    if same {
        return None;
    }
    Some(HubEvent::ChapterRoleHeld {
        role: h.role, role_lct_id: h.role_lct_id,
        holders: Holders::Seats { seats: leads.iter().cloned().map(Holder::person).collect() },
        by: RoleActor::Sovereign, via: AckVia::Operator, basis: HoldBasis::SetBySovereign, prior_index: Some(h.index), link_digest: None,
    })
}

// ---------------------------------------------------------------------------------------------
// The page
// ---------------------------------------------------------------------------------------------

fn offer_form(tok: &str, role: &str, slot: &str, outgoing: &str, label: &str, people: &str, button: &str) -> String {
    format!("<form method=\"post\" action=\"/h/{tok}/roles/offer\" class=\"row\"><input type=\"hidden\" name=\"role\" value=\"{role}\">\
        <input type=\"hidden\" name=\"slot\" value=\"{slot}\"><input type=\"hidden\" name=\"outgoing\" value=\"{outgoing}\">\
        <span>{label}</span><select name=\"to\">{people}</select><button class=\"secondary\">{button}</button></form>")
}

fn doing(role: ChapterRole) -> &'static str {
    if role == ChapterRole::ChapterLead { "being a chapter lead" } else { role_words(role) }
}

fn back_form(tok: &str, role: ChapterRole) -> String {
    // Nothing is picked to start with: handing back today takes effect at once.
    format!("<form method=\"post\" action=\"/h/{tok}/roles/handback\" class=\"row\"><input type=\"hidden\" name=\"role\" value=\"{}\">\
        <span>Stop {}</span><select name=\"days\" required><option value=\"\">When?</option><option value=\"0\">today</option>\
        <option value=\"7\">in a week</option><option value=\"14\">in two weeks</option><option value=\"30\">in 30 days</option></select>\
        <button class=\"secondary\">Hand it back</button></form>", role.as_str(), doing(role))
}

/// What a chapter role is waiting on this person for: an offer to answer, or one to confirm. It
/// sits under "Needs you", because nothing happens until they do it. Empty when there is nothing.
pub(crate) fn offers_for(state: &HubState, book: &ContactBook, token: &str, me: &str, now: DateTime<Utc>) -> String {
    let tok = esc(token);
    let name = |id: &str| esc(&name_by_id(state, book, id));
    let mut h = String::new();
    for o in open_offers(state, now) {
        let waits = cr::needs_confirmation(&state.chapter, o);
        let act = |what: &str, label: &str| format!("<form method=\"post\" action=\"/h/{tok}/offers/{}/{what}\"><button>{label}</button></form>",
            esc(&o.offer_id));
        if o.to.is_party(me) {
            h.push_str(&format!("<p>{} asked you to {}. Answer by {}.{}</p><div class=\"chips\">{}{}</div>",
                name(&o.by), offer_words(o), esc(&local_day(o.lapses_at)),
                if waits { " You can say yes once another chapter lead confirms it." } else { "" },
                if waits { String::new() } else { act("accept", "Yes, I'll do it") }, act("decline", "No thanks")));
        } else if waits && o.by != me && is_chapter_lead(state, me) {
            h.push_str(&format!("<p>{} asked {} to {} before you were a lead, so it needs you to confirm it.</p><div class=\"chips\">{}</div>",
                name(&o.by), name(offeree(o)), offer_words(o), act("confirm", "Confirm it")));
        }
    }
    h
}

fn open_offers(state: &HubState, now: DateTime<Utc>) -> Vec<&RoleOffer> {
    let mut v: Vec<&RoleOffer> = state.chapter.role_offers.values().filter(|o| o.is_open() && now < o.lapses_at).collect();
    v.sort_by_key(|o| o.index);
    v
}

fn offeree(o: &RoleOffer) -> &str {
    o.to.party().map(|p| p.party_id.as_str()).unwrap_or_default()
}

/// Who leads the chapter and who answers its email, with what this person can do about it. What
/// waits on them is [`offers_for`]. Empty until the roles are set up.
pub(crate) fn roles_section(state: &HubState, book: &ContactBook, token: &str, me: &str, now: DateTime<Utc>) -> String {
    let (Some(lead), Some(intake)) = (state.chapter.roles.get(&ChapterRole::ChapterLead), state.chapter.roles.get(&ChapterRole::Intake))
        else { return String::new() };
    let tok = esc(token);
    let name = |id: &str| esc(&name_by_id(state, book, id));
    let i_lead = is_chapter_lead(state, me);
    let mut h = String::from("<section><h2>Who runs the chapter</h2>");
    for o in open_offers(state, now).into_iter().filter(|o| !o.to.is_party(me) && (i_lead || o.by == me)) {
        h.push_str(&format!("<p class=\"muted\">{} asked {} to {}. No answer yet; it runs out on {}.</p>",
            name(&o.by), name(offeree(o)), offer_words(o), esc(&local_day(o.lapses_at))));
    }

    let leaving = |r: &cr::Holding, id: &str| r.notices.get(id).map(|n| format!(" (until {})", esc(&local_day(n.effective_at)))).unwrap_or_default();
    let leads: Vec<String> = lead.active(now).into_iter().map(|p| format!("{}{}", name(&p.party_id), leaving(lead, &p.party_id))).collect();
    h.push_str(&format!("<h3>Chapter leads</h3><p>{}</p>", leads.join(", ")));
    let everyone = chapter_people(state);
    let pick = |skip: &dyn Fn(&str) -> bool| {
        let p: Vec<PartyRef> = everyone.iter().filter(|p| !skip(&p.party_id)).cloned().collect();
        options(state, book, &p, None)
    };
    if i_lead {
        let people = pick(&|id| lead.holders.holds(id));
        if !people.is_empty() {
            h.push_str(&offer_form(&tok, "chapter_lead", "seat", "stays", "Ask someone to lead with you", &people, "Ask them"));
            h.push_str(&offer_form(&tok, "chapter_lead", "seat", "offerer_exits", "Hand your place to", &people, "Ask them"));
            if lead.holders.all().len() > 1 {
                h.push_str("<p class=\"muted\">Another chapter lead confirms it before they're asked.</p>");
            }
        }
        if lead.standing().iter().any(|p| p.party_id != me) && !lead.notices.contains_key(me) {
            h.push_str(&back_form(&tok, ChapterRole::ChapterLead));
        }
    }

    h.push_str("<h3>The chapter's email</h3>");
    let at = |slot| intake.active_at(slot, now).map(|p| p.party_id.as_str());
    let (primary, backup) = (at(Slot::Primary), at(Slot::Backup));
    h.push_str(&match (primary, backup) {
        (Some(a), Some(b)) => format!("<p>{}{} answers it. {}{} is the backup.</p>", name(a), leaving(intake, a), name(b), leaving(intake, b)),
        (Some(a), None) => format!("<p>{}{} answers it. The chapter leads are the backup.</p>", name(a), leaving(intake, a)),
        (None, b) => format!("<p>Vacant, waiting for someone. {} covering it.</p>",
            b.map(|b| format!("{} is", name(b))).unwrap_or_else(|| "The chapter leads are".into())),
    });
    if i_lead || primary == Some(me) {
        h.push_str(&offer_form(&tok, "intake", "primary", "out", "Ask someone to answer it", &pick(&|id| Some(id) == primary), "Ask them"));
    }
    if i_lead || backup == Some(me) {
        h.push_str(&offer_form(&tok, "intake", "backup", "out", "Ask someone to be the backup",
            &pick(&|id| Some(id) == primary || Some(id) == backup), "Ask them"));
    }
    if intake.holds_at(me, now) && !intake.notices.contains_key(me) {
        h.push_str(&back_form(&tok, ChapterRole::Intake));
    }
    h.push_str("</section>");
    h
}

/// One email per offer, to the person it's for, once they could say yes to it.
pub(crate) fn role_offer_notices(state: &HubState, book: &ContactBook, chapter: &str, now: DateTime<Utc>) -> Vec<(String, PartyRef, String, String)> {
    state.chapter.role_offers.values()
        .filter(|o| o.is_open() && now < o.lapses_at && !cr::needs_confirmation(&state.chapter, o))
        .filter_map(|o| {
            let to = canonical(state, o.to.party()?);
            let by = name_by_id(state, book, &o.by);
            Some((format!("role_offer:{}", o.offer_id), to, format!("{chapter}: {} is asking for your help", first_name(&by)), format!(
                "{by} asked you to {}.\n\nYou can say yes or no on your chapter page until {}. Nothing changes unless you say yes, \
                 and you can hand it back later.", offer_words(o), local_day(o.lapses_at))))
        }).collect()
}

fn parse<T: serde::de::DeserializeOwned>(v: &str, what: &str) -> Result<T, ApiError> {
    serde_json::from_value(serde_json::Value::String(v.to_string())).map_err(|_| ApiError::bad_request(format!("pick {what} from the list")))
}

type Form = axum::extract::Form<std::collections::HashMap<String, String>>;

/// Run one role form: verify the person's page, take the lock, act, and say what happened.
pub(crate) async fn role_form<F, Fut>(s: RestState, token: String, f: F) -> axum::response::Response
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
    match f(s.clone(), me, Some(claim.digest.clone())).await {
        Ok(msg) => form_page(StatusCode::OK, "Saved", &claim.token, &msg),
        Err(e) => api_error_page(&claim.token, e),
    }
}

/// `POST /h/:token/roles/offer`
pub(crate) async fn home_role_offer(
    State(s): State<RestState>, Path(token): Path<String>, axum::extract::Form(form): Form,
) -> axum::response::Response {
    role_form(s, token, |s, me, digest| async move {
        let ask = OfferAsk { role: parse(&form_field(&form, "role"), "a role")?, slot: parse(&form_field(&form, "slot"), "a place")?,
            to: form_field(&form, "to"), outgoing: Some(parse(&form_field(&form, "outgoing"), "what happens next")?) };
        let (_, out) = offer_role(&s, ask, &me, AckVia::Link, digest).await?;
        Ok(out.words("Asked. They'll get an email, and nothing changes until they say yes."))
    }).await
}

/// `POST /h/:token/roles/handback`
pub(crate) async fn home_role_handback(
    State(s): State<RestState>, Path(token): Path<String>, axum::extract::Form(form): Form,
) -> axum::response::Response {
    role_form(s, token, |s, me, digest| async move {
        let role: ChapterRole = parse(&form_field(&form, "role"), "a role")?;
        let days: u32 = form_field(&form, "days").parse().map_err(|_| ApiError::bad_request("pick when from the list"))?;
        hand_back(&s, role, days, &me, AckVia::Link, digest).await?;
        Ok(if days == 0 { format!("Done. You're no longer {}.", role_words(role)) }
            else { format!("Noted. You'll stop {} in {days} days.", doing(role)) })
    }).await
}

/// `POST /h/:token/offers/:offer_id/:what`: `accept`, `decline` or `confirm`.
pub(crate) async fn home_offer_act(
    State(s): State<RestState>, Path((token, offer_id, what)): Path<(String, String, String)>,
) -> axum::response::Response {
    role_form(s, token, |s, me, digest| async move {
        match what.as_str() {
            "accept" => accept_offer(&s, &offer_id, &me, AckVia::Link, digest).await.map(|_| "Thank you. It's yours now.".to_string()),
            "decline" => decline_offer(&s, &offer_id, &me, AckVia::Link, digest).await.map(|_| "That's fine. Nothing changed.".to_string()),
            "confirm" => confirm_offer(&s, &offer_id, &me, AckVia::Link, digest).await.map(|_| "Confirmed. They can say yes now.".to_string()),
            _ => Err(ApiError::not_found("accept it, decline it or confirm it")),
        }
    }).await
}

#[cfg(test)]
mod tests;
