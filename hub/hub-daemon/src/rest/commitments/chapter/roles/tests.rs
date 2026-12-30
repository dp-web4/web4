//! AC1 (Intake's half) and AC6 of the chapter roles PRD, through the hub's own functions. The
//! rules alone are tested in `hub_lib::chapter_roles`.

use super::*;
use crate::rest::channel_e2e_tests::fresh_rest_state;

async fn contact(s: &RestState, name: &str) -> PartyRef {
    let v = add_contact(s, ContactBody { name: name.into(), address: format!("{}@example.org", name.to_lowercase()) }).await.expect("contact");
    PartyRef { party_id: v["party"]["party_id"].as_str().unwrap().into(), kind: PartyKind::Contact }
}

/// The operator's route, as the setup page calls it.
async fn set(s: &RestState, id: Option<&str>, name: &str, leads: &[&PartyRef], members: &[&PartyRef], inbox: bool) -> Result<String, ApiError> {
    let body: CommitteeBody = serde_json::from_value(serde_json::json!({ "committee_id": id, "name": name, "leads": leads,
        "members": members, "inbox": inbox })).unwrap();
    let Json(v) = admin_committee_set(State(s.clone()), ConnectInfo("127.0.0.1:1".parse().unwrap()), Json(body)).await?;
    Ok(v["committee_id"].as_str().unwrap().to_string())
}

fn state_of(s: &RestState) -> HubState {
    let ledger = s.ledger.try_lock().expect("ledger");
    s.projected(&ledger)
}

fn entries(s: &RestState) -> usize {
    s.ledger.try_lock().expect("ledger").len() as usize
}

fn last_event(s: &RestState) -> HubEvent {
    s.ledger.try_lock().expect("ledger").entries().last().unwrap().event.clone()
}

fn leads(s: &RestState) -> Vec<String> {
    chapter_leads(&state_of(s), Utc::now()).into_iter().map(|p| p.party_id).collect()
}

fn digest() -> Option<String> {
    Some("d".repeat(32))
}

fn seat(to: &PartyRef) -> OfferAsk {
    OfferAsk { role: ChapterRole::ChapterLead, slot: Slot::Seat, to: to.party_id.clone(), outgoing: None }
}

fn primary(to: &PartyRef) -> OfferAsk {
    OfferAsk { role: ChapterRole::Intake, slot: Slot::Primary, to: to.party_id.clone(), outgoing: None }
}

async fn email(s: &RestState, id: &str) -> String {
    intake(s, IntakeBody { message_id: id.into(), from_name: "V".into(), from_address: "v@example.org".into(), subject: id.into(),
        text: "hello".into(), received_at: None, facts: None }).await.expect("intake")["commitment_id"].as_str().unwrap().to_string()
}

fn held_by(s: &RestState, job: &str) -> (String, String) {
    let c = &state_of(s).commitments[job];
    (c.owner.party_id.clone(), c.backup.party_id.clone())
}

/// AC6 (l), and the attribution half of SEC-06.
#[tokio::test]
async fn the_first_flagged_committee_sets_the_roles_up_and_the_operator_changes_leads_in_the_sovereigns_name() {
    let (_dir, s) = fresh_rest_state(None).await;
    let (a, b, c) = (contact(&s, "Ann").await, contact(&s, "Bea").await, contact(&s, "Cy").await);
    set(&s, None, "Events", &[&c], &[], false).await.expect("events");
    assert!(state_of(&s).chapter.roles.is_empty(), "no committee answers the email yet");
    let core = set(&s, None, "Core", &[&a], &[&b], true).await.expect("core");
    let state = state_of(&s);
    assert_eq!(leads(&s), [a.party_id.clone()]);
    // Intake comes from the pair that answered the email, so one lead and one member is enough.
    assert_eq!(intake_route(&state, Utc::now()).unwrap(), (a.clone(), b.clone()));
    for role in ChapterRole::ALL {
        let h = &state.chapter.roles[&role];
        assert!(state.roles[&h.role_lct_id].role == SocietyRole::Custom(role.entity_name()));
    }
    // Doing it again writes nothing.
    let n = entries(&s);
    { let _l = COMMITMENT_LOCK.lock().await; prepare(&s, Utc::now()).await.unwrap(); }
    assert_eq!(entries(&s), n);

    // The operator seats Bea and unseats Ann: the holding changes, as the Sovereign's act.
    set(&s, Some(&core), "Core", &[&b], &[&a], true).await.expect("operator");
    assert_eq!(leads(&s), [b.party_id.clone()]);
    let seen = s.ledger.try_lock().unwrap().entries().iter().any(|e| matches!(&e.event, HubEvent::ChapterRoleHeld {
        by: RoleActor::Sovereign, basis: HoldBasis::SetBySovereign, .. }));
    assert!(seen);
    // Whoever was newly seated is told, once each: Ann at setup (and gone since), then Bea.
    let (book, file) = (load_book(&s).unwrap(), load_notices(&s.paths.root).unwrap());
    let told: Vec<String> = due_notices(&s, &state_of(&s), &book, &file, None, None, Utc::now()).iter()
        .filter(|n| n["notice_id"].as_str().unwrap().starts_with("seated:")).map(|n| n["party_id"].as_str().unwrap().to_string()).collect();
    assert_eq!(told, [b.party_id.clone()]);
    // On a joined site, a lead's seat still points at the hub's chapter page: the site has no
    // page to hand it back from yet.
    let key = { let _l = COMMITMENT_LOCK.lock().await; link_key_or_create(&s.paths.root).unwrap() };
    let seated = due_notices_to(&s, &state_of(&s), &book, &file, Some("https://hub.example.org"), Some(&key),
        Some("https://site.example.org/my-tasks"), &LinkLifetimesPolicy::default(), Utc::now()).into_iter()
        .find(|n| n["notice_id"].as_str().unwrap().starts_with("seated:")).expect("seated");
    let body = seated["body"].as_str().unwrap();
    assert!(body.contains("https://hub.example.org/h/") && !body.contains("site.example.org"), "{body}");

    // Refused whole: no lead left standing, and a second inbox under other leads.
    { let _l = COMMITMENT_LOCK.lock().await; offer_role(&s, seat(&a), &b.party_id, AckVia::Link, digest()).await.expect("sole lead");
      let id = state_of(&s).chapter.role_offers.keys().next().unwrap().clone();
      accept_offer(&s, &id, &a.party_id, AckVia::Link, digest()).await.expect("accept");
      hand_back(&s, ChapterRole::ChapterLead, 7, &b.party_id, AckVia::Link, digest()).await.expect("notice"); }
    let n = entries(&s);
    assert!(set(&s, Some(&core), "Core", &[&b], &[&a], true).await.is_err(), "Bea is leaving, so she can't be left alone");
    assert_eq!(entries(&s), n);
    set(&s, Some(&core), "Core", &[&a, &b], &[], false).await.expect("stop answering");
    assert!(set(&s, None, "Desk", &[&c], &[&a], true).await.is_err());
    assert_eq!(leads(&s).len(), 2, "moving the email never changes who leads");
}

/// The ledger takes one entry at a time, so setup can stop after any of them.
#[tokio::test]
async fn an_interrupted_setup_is_finished_not_repeated() {
    let (_dir, s) = fresh_rest_state(None).await;
    let (a, b) = (contact(&s, "Ann").await, contact(&s, "Bea").await);
    let _l = COMMITMENT_LOCK.lock().await;
    chapter_witness(&s, HubEvent::CommitteeSet { committee_id: "k".into(), name: "Core".into(), purpose: String::new(),
        leads: vec![a.clone(), b.clone()], members: vec![], inbox: true, retired: false, set_by: s.sovereign_lct_id }).await.unwrap();
    assert!(is_chapter_lead(&state_of(&s), &a.party_id), "before the role exists, the committee's leads lead");
    let id = Uuid::new_v4();
    witness_event(&s, HubEvent::RoleCreated { role_lct_id: id, role: SocietyRole::Custom(ChapterRole::ChapterLead.entity_name()),
        role_kind: RoleKind::Office, charter: None, parent_role_lct_id: None, initial_occupant: None, created_by: s.sovereign_lct_id }).await.unwrap();
    let state = prepare(&s, Utc::now()).await.unwrap();
    assert_eq!(state.chapter.roles[&ChapterRole::ChapterLead].role_lct_id, id);
    assert_eq!(state.chapter.roles.len(), 2);
}

/// AC6 (h), with the key and with a law that allows it.
#[tokio::test]
async fn a_second_lead_confirms_a_new_lead_whatever_the_first_one_showed() {
    let (_dir, s) = fresh_rest_state(None).await;
    let (a, b, c, d) = (contact(&s, "Ann").await, contact(&s, "Bea").await, contact(&s, "Cy").await, contact(&s, "Di").await);
    set(&s, None, "Core", &[&a, &b], &[&c, &d], true).await.unwrap();
    let law: hub_lib::law::Law = serde_yaml::from_str("version: \"1.0.0\"\nnorms:\n  - id: OK\n    selector: r6.request.action\n    \
        operator: \"==\"\n    value: role_offered\n    decision: allow\n").unwrap();
    *s.law.write().await = Some(law);
    let _l = COMMITMENT_LOCK.lock().await;
    let (_, out) = offer_role(&s, seat(&c), &a.party_id, AckVia::MemberAct, None).await.expect("waits");
    let ActOutcome::Waiting { proposal_id, can_step_up, .. } = out else { panic!("{out:?}") };
    assert!(!can_step_up, "no key lets her do it alone");
    assert!(state_of(&s).chapter.role_offers.is_empty(), "it has reached nobody");
    assert_eq!(offer_role(&s, seat(&c), &b.party_id, AckVia::Link, digest()).await.unwrap_err().status, StatusCode::CONFLICT);
    for (who, via) in [(&a, AckVia::Link), (&d, AckVia::Link), (&b, AckVia::AgentLink)] {
        assert!(confirm_act(&s, &proposal_id, &who.party_id, via).await.is_err());
    }
    let (book, file) = (load_book(&s).unwrap(), load_waiting(&s.paths.root).unwrap());
    assert_eq!(waiting_view(&state_of(&s), &book, &file, &b.party_id, Utc::now())[0].summary, "Ask Cy to be a chapter lead");
    confirm_act(&s, &proposal_id, &b.party_id, AckVia::Link).await.expect("second lead");
    let offer = state_of(&s).chapter.role_offers.values().next().unwrap().offer_id.clone();
    assert_eq!(accept_offer(&s, &offer, &d.party_id, AckVia::Link, digest()).await.unwrap_err().status, StatusCode::FORBIDDEN);
    assert!(accept_offer(&s, &offer, &c.party_id, AckVia::AgentLink, None).await.is_err());
    accept_offer(&s, &offer, &c.party_id, AckVia::Link, digest()).await.expect("accept");
    assert_eq!(leads(&s), [a.party_id.clone(), b.party_id.clone(), c.party_id.clone()]);

    // A law that denies still denies.
    *s.law.write().await = Some(serde_yaml::from_str("version: \"1.0.0\"\nnorms:\n  - id: NO\n    selector: r6.request.action\n    \
        operator: \"==\"\n    value: role_offered\n    decision: deny\n").unwrap());
    assert_eq!(offer_role(&s, seat(&d), &a.party_id, AckVia::Link, digest()).await.unwrap_err().status, StatusCode::FORBIDDEN);
}

/// AC6 (h): two offers from a sole lead, and what each person's page says.
#[tokio::test]
async fn a_sole_leads_second_offer_waits_for_the_first_to_confirm_it() {
    let (_dir, s) = fresh_rest_state(None).await;
    let (a, x, y) = (contact(&s, "Ann").await, contact(&s, "Xan").await, contact(&s, "Yi").await);
    set(&s, None, "Core", &[&a], &[&x, &y], true).await.unwrap();
    let _l = COMMITMENT_LOCK.lock().await;
    assert!(offer_role(&s, seat(&x), &a.party_id, AckVia::AgentLink, None).await.is_err(), "not her assistant's to do");
    let (ox, out) = offer_role(&s, seat(&x), &a.party_id, AckVia::Link, digest()).await.unwrap();
    assert!(matches!(out, ActOutcome::Recorded { .. }));
    let (oy, _) = offer_role(&s, seat(&y), &a.party_id, AckVia::Link, digest()).await.unwrap();
    let book = load_book(&s).unwrap();
    let asks = |who: &PartyRef| offers_for(&state_of(&s), &book, "t", &who.party_id, Utc::now());
    let page = |who: &PartyRef| asks(who) + &roles_section(&state_of(&s), &book, "t", &who.party_id, Utc::now());
    assert!(asks(&a).is_empty(), "Ann has nothing to answer");
    assert!(page(&y).contains("Ann asked you to be a chapter lead") && page(&y).contains("Yes, I'll do it"));
    let mailed = |s: &RestState| role_offer_notices(&state_of(s), &book, "Chapter", Utc::now()).len();
    assert_eq!(mailed(&s), 2);
    accept_offer(&s, &ox, &x.party_id, AckVia::Link, digest()).await.unwrap();
    assert!(accept_offer(&s, &oy, &y.party_id, AckVia::Link, digest()).await.is_err());
    assert!(page(&y).contains("once another chapter lead confirms it") && !page(&y).contains("Yes, I'll do it"));
    assert!(asks(&x).contains("needs you to confirm it") && !page(&a).contains("Confirm it</button>"));
    assert_eq!(mailed(&s), 0, "nobody is asked by email for what they can't say yes to");
    assert!(confirm_offer(&s, &oy, &a.party_id, AckVia::Link, digest()).await.is_err());
    confirm_offer(&s, &oy, &x.party_id, AckVia::Link, digest()).await.unwrap();
    accept_offer(&s, &oy, &y.party_id, AckVia::Link, digest()).await.unwrap();
    assert_eq!(leads(&s).len(), 3);
    for who in [&a, &x, &y] {
        for word in ["LCT", "witness", "MRH", "ledger", "sovereign"] {
            assert!(!page(who).to_lowercase().contains(&word.to_lowercase()), "{word}");
        }
    }
}

/// AC1 (Intake) and AC6 (c): the email follows the role, and nothing in it is dropped.
#[tokio::test]
async fn the_chapters_email_goes_to_whoever_holds_intake_and_open_ones_move_when_they_stop() {
    let (_dir, s) = fresh_rest_state(None).await;
    let (a, b, c) = (contact(&s, "Ann").await, contact(&s, "Bea").await, contact(&s, "Cy").await);
    set(&s, None, "Core", &[&a], &[&b, &c], true).await.unwrap();
    let id = |p: &PartyRef| p.party_id.clone();
    let first = email(&s, "<1@x>").await;
    assert_eq!(held_by(&s, &first), (id(&a), id(&b)));

    // Cy takes it over: new mail and the open one go to Cy. Ann still leads the chapter.
    { let _l = COMMITMENT_LOCK.lock().await;
      let (o, _) = offer_role(&s, primary(&c), &a.party_id, AckVia::Link, digest()).await.unwrap();
      accept_offer(&s, &o, &c.party_id, AckVia::Link, digest()).await.unwrap(); }
    assert_eq!(held_by(&s, &first), (id(&c), id(&b)));
    assert_eq!(leads(&s), [id(&a)]);
    let second = email(&s, "<2@x>").await;
    assert_eq!(held_by(&s, &second), (id(&c), id(&b)));

    // Cy stops: the backup has it, with a chapter lead behind them, and the role reads as vacant.
    { let _l = COMMITMENT_LOCK.lock().await;
      assert!(hand_back(&s, ChapterRole::Intake, 0, &a.party_id, AckVia::Link, digest()).await.is_err(), "not hers");
      hand_back(&s, ChapterRole::Intake, 0, &c.party_id, AckVia::Link, digest()).await.unwrap(); }
    for job in [&first, &second] {
        assert_eq!(held_by(&s, job), (id(&b), id(&a)));
    }
    assert_eq!(held_by(&s, &email(&s, "<3@x>").await), (id(&b), id(&a)));
    let page = roles_section(&state_of(&s), &load_book(&s).unwrap(), "t", &a.party_id, Utc::now());
    assert!(page.contains("Vacant, waiting for someone. Bea is covering it"), "{page}");

    // Both gone, and one chapter lead left: one person isn't two, so the hub isn't ready for mail.
    { let _l = COMMITMENT_LOCK.lock().await;
      hand_back(&s, ChapterRole::Intake, 0, &b.party_id, AckVia::Link, digest()).await.unwrap(); }
    let refused = intake(&s, IntakeBody { message_id: "<4@x>".into(), from_name: String::new(), from_address: "v@example.org".into(),
        subject: "x".into(), text: String::new(), received_at: None, facts: None }).await.unwrap_err();
    assert_eq!(refused.status, StatusCode::SERVICE_UNAVAILABLE);
}

/// AC6 (d), (g): deadlines hold at use, and the sweep only writes them down.
#[tokio::test]
async fn notice_and_offers_run_out_on_time_whether_or_not_the_sweep_has_run() {
    let (_dir, s) = fresh_rest_state(None).await;
    let (a, b, c) = (contact(&s, "Ann").await, contact(&s, "Bea").await, contact(&s, "Cy").await);
    set(&s, None, "Core", &[&a, &b], &[&c], true).await.unwrap();
    let job = email(&s, "<1@x>").await;
    let (offer, _) = { let _l = COMMITMENT_LOCK.lock().await;
        assert!(hand_back(&s, ChapterRole::ChapterLead, 31, &a.party_id, AckVia::Link, digest()).await.is_err());
        assert!(hand_back(&s, ChapterRole::ChapterLead, 7, &a.party_id, AckVia::AgentLink, None).await.is_err());
        hand_back(&s, ChapterRole::ChapterLead, 7, &a.party_id, AckVia::Link, digest()).await.unwrap();
        hand_back(&s, ChapterRole::Intake, 7, &a.party_id, AckVia::Link, digest()).await.unwrap();
        for days in [0, 7] {
            assert!(hand_back(&s, ChapterRole::ChapterLead, days, &b.party_id, AckVia::Link, digest()).await.is_err(), "{days}");
        }
        offer_role(&s, OfferAsk { slot: Slot::Backup, ..primary(&c) }, &a.party_id, AckVia::Link, digest()).await.unwrap() };
    assert_eq!(leads(&s).len(), 2, "a lead until the day");
    let (week, later) = (Utc::now() + chrono::Duration::days(8), Utc::now() + chrono::Duration::days(15));
    assert_eq!(chapter_leads(&state_of(&s), week).len(), 1, "gone on the day, unswept");
    assert_eq!(intake_line(&state_of(&s), week), [b.clone()], "Bea is the only one left to take an email");
    assert_eq!(intake_route(&state_of(&s), week), None, "and a new one needs two people");

    let r = sweep_once(&s, week).await.unwrap();
    assert_eq!((r.roles_handed_back, r.offers_lapsed), (2, 0));
    assert_eq!(leads(&s), [b.party_id.clone()]);
    assert_eq!(held_by(&s, &job).0, b.party_id);
    assert!(state_of(&s).chapter.inbox().unwrap().includes(&a.party_id), "still in the chapter");
    assert_eq!(sweep_once(&s, later).await.unwrap().offers_lapsed, 1);
    let _l = COMMITMENT_LOCK.lock().await;
    assert!(accept_offer(&s, &offer, &c.party_id, AckVia::Link, digest()).await.is_err());

    // An offer past its date that no sweep has seen.
    let h = state_of(&s).chapter.roles[&ChapterRole::Intake].clone();
    chapter_witness(&s, HubEvent::RoleOffered { offer_id: "old".into(), role: ChapterRole::Intake, role_lct_id: h.role_lct_id,
        slot: Slot::Primary, to: Holder::person(c.clone()), displaces: None, outgoing: Outgoing::Out, by: b.party_id.clone(),
        via: AckVia::Link, link_digest: digest(), lapses_at: Utc::now() - chrono::Duration::hours(1),
        proposal_id: None, confirmed_by: None, confirmed_via: None }).await.unwrap();
    assert!(accept_offer(&s, "old", &c.party_id, AckVia::Link, digest()).await.is_err());
    assert!(!state_of(&s).chapter.roles[&ChapterRole::Intake].holders.holds(&c.party_id));
}

/// AC6 (j), leaving; and who the record says did it.
#[tokio::test]
async fn leaving_hands_back_every_role_and_the_record_names_the_person() {
    let (_dir, s) = fresh_rest_state(None).await;
    let (a, b, c) = (contact(&s, "Ann").await, contact(&s, "Bea").await, contact(&s, "Cy").await);
    let core = set(&s, None, "Core", &[&a, &b], &[&c], true).await.unwrap();
    let events = set(&s, None, "Events", &[&a], &[], false).await.unwrap();
    let job = email(&s, "<1@x>").await;
    let _l = COMMITMENT_LOCK.lock().await;
    let me = Uuid::parse_str(&b.party_id).unwrap();
    set_place(&s, &b.party_id, &c.party_id, &events, "member", false, AckVia::Link, digest()).await.unwrap();
    assert!(matches!(last_event(&s), HubEvent::CommitteeSet { set_by, .. } if set_by == me));

    // The roster no longer sets who leads the chapter.
    for (who, place) in [(&c, "lead"), (&a, "member"), (&a, "out")] {
        assert_eq!(set_place(&s, &b.party_id, &who.party_id, &core, place, false, AckVia::Link, digest()).await.unwrap_err().status, StatusCode::BAD_REQUEST);
    }
    assert!(add_person(&s, &b.party_id, "Di", "di@example.org", &core, true, false).await.is_err());
    assert!(!load_book(&s).unwrap().contacts.values().any(|p| p.name == "Di"), "refused before anything was kept");

    let n = entries(&s);
    assert!(leave(&s, &a.party_id, AckVia::AgentLink, None).await.is_err());
    assert_eq!(entries(&s), n);
    leave(&s, &a.party_id, AckVia::Link, digest()).await.expect("leave");
    let state = state_of(&s);
    assert_eq!(leads(&s), [b.party_id.clone()]);
    assert!(!state.chapter.knows(&a.party_id) && !role_holders(&state).iter().any(|p| p.party_id == a.party_id));
    assert!(state.chapter.committees[&events].is_lead(&b.party_id), "a committee she led alone falls to the chapter leads");
    assert_eq!(held_by(&s, &job).0, b.party_id);

    // Bea is the last: she can't go, with or without Cy's answer still out.
    let n = entries(&s);
    let e = leave(&s, &b.party_id, AckVia::Link, digest()).await.unwrap_err();
    assert!(e.message.contains("last chapter lead") && e.message.contains("Nothing was changed"));
    assert_eq!(entries(&s), n);
    let (o, _) = offer_role(&s, OfferAsk { outgoing: Some(Outgoing::OffererExits), ..seat(&c) }, &b.party_id, AckVia::Link, digest()).await.unwrap();
    assert!(leave(&s, &b.party_id, AckVia::Link, digest()).await.is_err());
    accept_offer(&s, &o, &c.party_id, AckVia::Link, digest()).await.unwrap();
    assert_eq!(leads(&s), [c.party_id.clone()]);
}

/// NOVA's review of S1: someone who is *only the backup* on an open email, and goes. Their place
/// is taken by a fixed successor, who is told, and nothing they still hold lets them act.
#[tokio::test]
async fn nobody_who_has_gone_stays_a_backup() {
    let (_dir, s) = fresh_rest_state(None).await;
    let (a, b, c, d) = (contact(&s, "Ann").await, contact(&s, "Bea").await, contact(&s, "Cy").await, contact(&s, "Di").await);
    set(&s, None, "Core", &[&a, &c], &[&b], true).await.unwrap();
    let events = set(&s, None, "Events", &[&d], &[&b], false).await.unwrap();
    let id = |p: &PartyRef| p.party_id.clone();
    { let _l = COMMITMENT_LOCK.lock().await;
      let (o, _) = offer_role(&s, OfferAsk { slot: Slot::Backup, ..primary(&b) }, &a.party_id, AckVia::Link, digest()).await.unwrap();
      accept_offer(&s, &o, &b.party_id, AckVia::Link, digest()).await.unwrap(); }
    // One email untouched, one already waiting on the backup, and a job on another committee.
    let (quiet, waiting) = (email(&s, "<1@x>").await, email(&s, "<2@x>").await);
    let open = |title: &str, owner: &PartyRef| HubEvent::CommitmentOpened { commitment_id: title.into(), title: title.into(),
        owner: owner.clone(), backup: b.clone(), leads_role: ch::committee_role(&events), ladder: vec![24, 24], due_at: None,
        recorded_by: s.sovereign_lct_id, basis: Basis::NamedByOther, group: None, target_at: None, step_id: None };
    let key = {
        let _l = COMMITMENT_LOCK.lock().await;
        checked_witness(&s, HubEvent::CommitmentEscalated { commitment_id: waiting.clone(), step: commitments::EscalationStep::Backup,
            cause: commitments::EscalationCause::Stuck, silent_since: None, window_hours: None, swept_at: Utc::now() }).await.unwrap();
        checked_witness(&s, open("venue", &a)).await.unwrap();
        checked_witness(&s, open("run by its only lead", &d)).await.unwrap();
        link_key_or_create(&s.paths.root).unwrap()
    };
    for job in [&quiet, &waiting] {
        assert_eq!(held_by(&s, job), (id(&a), id(&b)));
    }
    let due = |s: &RestState| due_nudges(&state_of(s), &load_book(s).unwrap(), Utc::now(), None).into_iter()
        .map(|n| (n["commitment_id"].as_str().unwrap().to_string(), n["party"]["party_id"].as_str().unwrap().to_string(),
            n["about"].as_str().unwrap().to_string())).collect::<Vec<_>>();
    assert!(due(&s).contains(&(waiting.clone(), id(&b), "escalated".into())));

    // Bea stops backing the email up, but stays: her other jobs are still hers to back up.
    { let _l = COMMITMENT_LOCK.lock().await;
      hand_back(&s, ChapterRole::Intake, 0, &b.party_id, AckVia::Link, digest()).await.unwrap(); }
    for job in [&quiet, &waiting] {
        assert_eq!(held_by(&s, job), (id(&a), id(&c)), "the next chapter lead");
    }
    assert_eq!(held_by(&s, "venue"), (id(&a), id(&b)));
    assert!(matches!(last_event(&s), HubEvent::CommitmentBackupChanged { by, via: AckVia::Link, link_digest: Some(_), .. } if by == id(&b)));
    // The owner of each is as they were, and the one that waited on the backup waits on the new one.
    assert_eq!(state_of(&s).commitments[&waiting].queue, commitments::QueuePos::Backup);
    assert!(due(&s).contains(&(waiting.clone(), id(&c), "escalated".into())) && due(&s).contains(&(quiet.clone(), id(&c), "named_backup".into())));
    assert!(!due(&s).iter().any(|(job, who, _)| (job == &quiet || job == &waiting) && *who == id(&b)));

    // Bea leaves: everything else she backed up moves too.
    let link = |job: &str| mint_link_at(&key, job, &b.party_id, 0, Utc::now() + chrono::Duration::days(1));
    let old = [link(&quiet), link(&waiting), link("venue")];
    { let _l = COMMITMENT_LOCK.lock().await; leave(&s, &b.party_id, AckVia::Link, digest()).await.unwrap(); }
    assert_eq!(held_by(&s, "venue"), (id(&a), id(&d)), "its committee's lead");
    assert_eq!(held_by(&s, "run by its only lead"), (id(&d), id(&a)), "its lead owns it, so a chapter lead");
    let state = state_of(&s);
    assert!(!state.commitments.values().any(|c| c.is_open() && (c.owner.party_id == b.party_id || c.backup.party_id == b.party_id)));
    assert!(!due(&s).iter().any(|(_, who, _)| *who == id(&b)), "nothing more is sent to her");
    let n = entries(&s);
    for token in old {
        let claim = verified_link(&s, &token).await.ok().expect("the link still reads");
        for act in [LinkAct::Ack, LinkAct::Done, LinkAct::Take, LinkAct::Stuck, LinkAct::Update, LinkAct::Handoff] {
            assert!(act_by_link(&s, &claim, act).await.is_err(), "{act:?}");
        }
    }
    assert_eq!(entries(&s), n, "and nothing she still holds does anything");
    // The sweep goes to the successor, never to her.
    let later = Utc::now() + chrono::Duration::hours(25);
    sweep_once(&s, later).await.unwrap();
    assert!(!due(&s).iter().any(|(_, who, _)| *who == id(&b)));
}

/// NOVA's second review of S1: with nobody left to take over as backup, leaving is refused before
/// anything is written, and works once the job is finished or someone joins.
#[tokio::test]
async fn nobody_leaves_a_job_without_a_backup() {
    // No committee answers the email yet, so nothing else keeps two people in the chapter.
    for someone_joins in [false, true] {
        let (_dir, s) = fresh_rest_state(None).await;
        let (a, b, c) = (contact(&s, "Ann").await, contact(&s, "Bea").await, contact(&s, "Cy").await);
        let events = set(&s, None, "Events", &[&a], &[&b], false).await.unwrap();
        {
            let _l = COMMITMENT_LOCK.lock().await;
            checked_witness(&s, HubEvent::CommitmentOpened { commitment_id: "venue".into(), title: "Book the venue".into(),
                owner: a.clone(), backup: b.clone(), leads_role: ch::committee_role(&events), ladder: vec![24, 24], due_at: None,
                recorded_by: s.sovereign_lct_id, basis: Basis::NamedByOther, group: None, target_at: None, step_id: None }).await.unwrap();
            let n = entries(&s);
            let e = leave(&s, &b.party_id, AckVia::Link, digest()).await.unwrap_err();
            assert_eq!(e.status, StatusCode::BAD_REQUEST);
            assert!(e.message.contains("Book the venue") && e.message.contains("Nothing was changed"), "{}", e.message);
            assert_eq!(entries(&s), n, "nothing was written");
            assert!(knows(&state_of(&s), &b.party_id) && load_book(&s).unwrap().contacts.contains_key(&b.party_id));
            if !someone_joins {
                checked_witness(&s, HubEvent::CommitmentResolved { commitment_id: "venue".into(), outcome: commitments::Outcome::Done,
                    by: a.party_id.clone(), resolved_at: Utc::now(), owner_acknowledged: false, link_digest: None, reason: None, as_role: None }).await.unwrap();
            }
        }
        if someone_joins {
            set(&s, Some(&events), "Events", &[&a], &[&b, &c], false).await.unwrap();
        }
        let _l = COMMITMENT_LOCK.lock().await;
        leave(&s, &b.party_id, AckVia::Link, digest()).await.expect("now she can go");
        assert!(!knows(&state_of(&s), &b.party_id));
        if someone_joins {
            assert_eq!(held_by(&s, "venue"), (a.party_id.clone(), c.party_id.clone()));
        }
    }
}

/// The same for the chapter's email: the committee that answers it keeps two people, so the last
/// two can't come apart, whichever of them the job is with.
#[tokio::test]
async fn the_last_two_who_answer_the_email_cannot_come_apart() {
    let (_dir, s) = fresh_rest_state(None).await;
    let (a, b) = (contact(&s, "Ann").await, contact(&s, "Bea").await);
    set(&s, None, "Core", &[&a, &b], &[], true).await.unwrap();
    let job = email(&s, "<1@x>").await;
    let _l = COMMITMENT_LOCK.lock().await;
    let (n, held) = (entries(&s), held_by(&s, &job));
    for who in [&a, &b] {
        let e = leave(&s, &who.party_id, AckVia::Link, digest()).await.unwrap_err();
        assert!(e.message.contains("needs two people") && e.message.contains("Nothing was changed"), "{}", e.message);
    }
    assert_eq!((entries(&s), held_by(&s, &job)), (n, held));
}

/// A new backup who is told once, whatever moved the job last.
#[tokio::test]
async fn a_new_backup_is_told_after_a_handoff_too() {
    let (_dir, s) = fresh_rest_state(None).await;
    let (a, b, c) = (contact(&s, "Ann").await, contact(&s, "Bea").await, contact(&s, "Cy").await);
    set(&s, None, "Core", &[&a, &c], &[&b], true).await.unwrap();
    let job = email(&s, "<1@x>").await;
    let _l = COMMITMENT_LOCK.lock().await;
    // Ann gives it to Cy; its backup is whoever the hub put there, and then that person goes.
    let first = state_of(&s).commitments[&job].clone();
    let (owner, to) = if first.backup.party_id == c.party_id { (&a, &b) } else { (&a, &c) };
    witness_move(&s, &first, MoveBody { by: owner.party_id.clone(), move_kind: MoveKind::Handoff, to: Some(to.clone()), note_ref: None },
        AckVia::Link, digest()).await.unwrap();
    let gone = state_of(&s).commitments[&job].backup.party_id.clone();
    replace_backup(&s, &gone, &gone, AckVia::Link, digest(), true).await.unwrap();
    let now = state_of(&s).commitments[&job].clone();
    assert!(now.backup.party_id != gone && now.owner.party_id == to.party_id);
    let told: Vec<_> = now.nudge_targets_to(&[]).into_iter().filter(|t| t.party.party_id == now.backup.party_id).collect();
    assert_eq!(told.len(), 1);
    let t = &told[0];
    chapter_nudge_message(&state_of(&s), &now, t, &|p| p.party_id.clone()).expect("worded");
    checked_witness(&s, HubEvent::NudgeDelivered { commitment_id: job.clone(), about_index: t.about_index, party_id: t.party.party_id.clone(),
        channel: "email".into(), ok: true }).await.expect("the carrier can report it");
    assert!(state_of(&s).commitments[&job].delivered(t.about_index, &t.party.party_id));
}

/// NOVA's hold at 772544b7 (HUB's finding at d1e1b5bd): a chapter lead taking someone off their
/// last committee is the other way out of the chapter, so the jobs they back up move as on leaving.
/// Off one committee while still on another, nothing moves.
#[tokio::test]
async fn off_the_last_committee_their_backups_move() {
    let (_dir, s) = fresh_rest_state(None).await;
    let (a, b, c, d) = (contact(&s, "Ann").await, contact(&s, "Bea").await, contact(&s, "Cy").await, contact(&s, "Di").await);
    set(&s, None, "Core", &[&a, &c], &[], true).await.unwrap();
    let events = set(&s, None, "Events", &[&d], &[&b], false).await.unwrap();
    let garden = set(&s, None, "Garden", &[&d], &[&b], false).await.unwrap();
    let id = |p: &PartyRef| p.party_id.clone();
    let _l = COMMITMENT_LOCK.lock().await;
    checked_witness(&s, HubEvent::CommitmentOpened { commitment_id: "venue".into(), title: "Book the venue".into(),
        owner: d.clone(), backup: b.clone(), leads_role: ch::committee_role(&events), ladder: vec![24, 24], due_at: None,
        recorded_by: s.sovereign_lct_id, basis: Basis::NamedByOther, group: None, target_at: None, step_id: None }).await.unwrap();

    // Off Garden, still on Events: still in the chapter, still the backup.
    set_place(&s, &a.party_id, &b.party_id, &garden, "out", false, AckVia::Link, digest()).await.unwrap();
    assert!(knows(&state_of(&s), &b.party_id));
    assert_eq!(held_by(&s, "venue"), (id(&d), id(&b)));

    // Off Events too: out of the chapter, and the job gets another backup in the same act. Its
    // committee's only lead owns it, so the first chapter lead; the record names the lead who moved her.
    set_place(&s, &a.party_id, &b.party_id, &events, "out", false, AckVia::Link, digest()).await.unwrap();
    assert!(!knows(&state_of(&s), &b.party_id));
    assert_eq!(held_by(&s, "venue"), (id(&d), id(&a)));
    assert!(matches!(last_event(&s), HubEvent::CommitmentBackupChanged { by, via: AckVia::Link, link_digest: Some(_), .. } if by == id(&a)));
    let state = state_of(&s);
    assert!(!state.commitments.values().any(|c| c.is_open() && c.backup.party_id == b.party_id));
}

/// ...and with nobody left to take over, taking them off is refused before anything is written,
/// and works once someone joins.
#[tokio::test]
async fn off_the_last_committee_is_refused_with_nobody_to_back_up() {
    let (_dir, s) = fresh_rest_state(None).await;
    let (a, b, c) = (contact(&s, "Ann").await, contact(&s, "Bea").await, contact(&s, "Cy").await);
    // No committee answers the email, so nothing else keeps two people in the chapter.
    let events = set(&s, None, "Events", &[&a], &[&b], false).await.unwrap();
    let _l = COMMITMENT_LOCK.lock().await;
    checked_witness(&s, HubEvent::CommitmentOpened { commitment_id: "venue".into(), title: "Book the venue".into(),
        owner: a.clone(), backup: b.clone(), leads_role: ch::committee_role(&events), ladder: vec![24, 24], due_at: None,
        recorded_by: s.sovereign_lct_id, basis: Basis::NamedByOther, group: None, target_at: None, step_id: None }).await.unwrap();
    let n = entries(&s);
    let e = set_place(&s, &a.party_id, &b.party_id, &events, "out", true, AckVia::Operator, None).await.unwrap_err();
    assert_eq!(e.status, StatusCode::BAD_REQUEST);
    assert!(e.message.contains("Book the venue") && e.message.contains("Nothing was changed"), "{}", e.message);
    assert_eq!(entries(&s), n, "nothing was written");
    assert!(state_of(&s).chapter.committees[&events].includes(&b.party_id));
    drop(_l);

    set(&s, Some(&events), "Events", &[&a], &[&b, &c], false).await.unwrap();
    let _l = COMMITMENT_LOCK.lock().await;
    set_place(&s, &a.party_id, &b.party_id, &events, "out", true, AckVia::Operator, None).await.expect("now she can come off");
    assert!(!knows(&state_of(&s), &b.party_id));
    assert_eq!(held_by(&s, "venue"), (a.party_id.clone(), c.party_id.clone()));
    assert!(matches!(last_event(&s), HubEvent::CommitmentBackupChanged { by, via: AckVia::Operator, link_digest: None, .. }
        if by == s.sovereign_lct_id.to_string()));
}
