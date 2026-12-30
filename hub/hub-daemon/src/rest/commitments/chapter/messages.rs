//! A committee's Contact button (`hub/docs/PRD_JOINED_SITE_ROLE_SCOPED_VISIBILITY.md` R8).
//!
//! Any chapter person may write to a committee, or to the chapter leads as a committee of two.
//! The message goes to the committee's role, never to a person's address: it becomes a request,
//! exactly as an email to the chapter does, carried by a job with an owner and a backup and the
//! request's nudges. It can be passed on like one too. The sender is the request's `from`, the
//! requester; the words stay in the intake file (C3), off the ledger, and out of the job's title
//! (R6). Only the people named on the job, and the leads its ladder ends with, see them.

use super::*;

/// The longest message the Contact button takes, in characters.
pub(crate) const MAX_MESSAGE_CHARS: usize = 2000;

/// Who a message is addressed to.
pub(crate) enum MessageTo<'a> {
    Committee(&'a str),
    Leads,
}

/// Send a message to a committee, or to the chapter leads. The caller holds [`COMMITMENT_LOCK`].
///
/// surface: committee_messaged   act: a chapter person writes to a committee, or to the chapter leads
/// S: low/reversible [construct: a request job; its owner answers it, passes it on, or closes it]
/// R: n/a   W: pass [construct: knows() under COMMITMENT_LOCK: a chapter person; not an assistant alone]
/// O: pass [construct: ch::check and the chapter's law before anything is written]
/// A: pass [construct: CommitteeMessaged carries by, via and digest; the words stay in the intake file]
/// V: present [construct: the intake file entry is erasable; the ledger keeps only the title]
/// verdict: PASS
pub(crate) async fn send_message(
    s: &RestState, to: MessageTo<'_>, text: &str, by: &str, via: impl Into<Evidence>, digest: Option<String>,
) -> Result<serde_json::Value, ApiError> {
    let ev: Evidence = via.into();
    let via = ev.via;
    not_an_assistant_alone(via, "write to a committee")?;
    let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
    let by = state.invites.canonical_id(by);
    if !knows(&state, &by) {
        return Err(ApiError { status: StatusCode::FORBIDDEN, message: "only someone in the chapter can write to a committee".into() });
    }
    let not_ready = |m: String| ApiError::conflict(m);
    let (k, owner, backup, to_leads) = match to {
        MessageTo::Committee(id) => {
            let k = state.chapter.committees.get(id).filter(|k| !k.retired)
                .ok_or_else(|| ApiError::not_found("that committee isn't here"))?;
            let (owner, backup) = request_pair(&state, k)
                .ok_or_else(|| not_ready(format!("{} needs two people before it can take messages", k.name)))?;
            (k, owner, backup, false)
        }
        MessageTo::Leads => {
            let k = state.chapter.inbox()
                .ok_or_else(|| not_ready("the chapter leads can't take messages here yet".into()))?;
            let (owner, backup) = match chapter_leads(&state, Utc::now()).as_slice() {
                [a, b, ..] => (a.clone(), b.clone()),
                _ => return Err(not_ready("the chapter needs two leads before they can take messages".into())),
            };
            (k, owner, backup, true)
        }
    };
    let text = clip(text, MAX_MESSAGE_CHARS + 1);
    if text.is_empty() {
        return Err(ApiError::bad_request("write what you'd like to say first"));
    }
    if text.chars().count() > MAX_MESSAGE_CHARS {
        return Err(ApiError::bad_request(format!("keep it under {MAX_MESSAGE_CHARS} characters")));
    }
    let request_id = ch::new_id();
    let commitment_id = Uuid::new_v4().to_string();
    let event = HubEvent::CommitteeMessaged {
        request_id: request_id.clone(), commitment_id: commitment_id.clone(), committee_id: k.committee_id.clone(),
        to_leads, by: by.clone(), via, link_digest: digest,
    };
    // Check it, and ask the chapter's law, before writing anything: a refused message leaves nothing.
    ch::check(&state.chapter, &event).map_err(ch_refused)?;
    match evidence_law_says(s, PERSON_ROLE, &event, ev).await? {
        LawSays::Allow => {}
        LawSays::Deny(norm) | LawSays::Escalate(norm) => return Err(ApiError { status: StatusCode::FORBIDDEN,
            message: format!("the chapter's rules don't take that from here ({norm})") }),
    }
    let book = load_book(s).unwrap_or_default();
    let sender = name_by_id(&state, &book, &by);
    let title: String = format!("Message from {sender}").chars().take(commitments::MAX_TITLE_LEN).collect();
    let now = Utc::now();
    // The words go to the intake file first, as an email's do: a job whose message is missing is
    // worse than a stored message nobody was given.
    let mut file = load_intake(&s.paths.root)?;
    file.requests.insert(request_id.clone(), IntakeMessage {
        message_id: format!("member:{request_id}"),
        from_name: clip(&sender, 80),
        from_address: String::new(),
        subject: title.clone(),
        excerpt: text,
        received_at: now,
        taken_at: Some(now),
        failed_check: false,
        from_party: Some(by.clone()),
    });
    save_intake(&s.paths.root, &file)?;
    checked_witness(s, HubEvent::CommitmentOpened {
        commitment_id: commitment_id.clone(),
        title,
        owner,
        backup,
        leads_role: ch::committee_role(&k.committee_id),
        ladder: request_ladder(),
        due_at: None,
        recorded_by: s.sovereign_lct_id,
        basis: Basis::NamedByOther,
        group: Some(ch::request_group(&request_id)),
        target_at: None,
        step_id: None,
    }).await?;
    let index = chapter_witness(s, event).await?;
    Ok(serde_json::json!({ "request_id": request_id, "job_id": commitment_id, "record_index": index }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rest::channel_e2e_tests::fresh_rest_state;
    use axum::http::{header, Method, Request};
    use std::collections::HashMap;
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

    fn state_of(s: &RestState) -> HubState {
        let ledger = s.ledger.try_lock().expect("ledger");
        s.projected(&ledger)
    }

    struct Chapter {
        _dir: tempfile::TempDir,
        s: RestState,
        app: axum::Router,
        nat: PartyRef,
        yem: PartyRef,
        pat: PartyRef,
        quinn: PartyRef,
        mo: PartyRef,
        partners: String,
        leads_committee: String,
        sessions: HashMap<&'static str, String>,
    }

    /// Two chapter leads (who answer the chapter's email), a Partnerships committee of two, a
    /// member who writes, and someone the chapter doesn't know; each with a chapter session from
    /// the site, which is what the site's Contact button carries.
    async fn chapter() -> Chapter {
        let (dir, s) = fresh_rest_state(None).await;
        let (nat, yem, pat, quinn, mo, stranger) = (contact(&s, "Natalie Lead").await, contact(&s, "Yemaya Co").await,
            contact(&s, "Pat Partner").await, contact(&s, "Quinn Q").await, contact(&s, "Mo Member").await,
            contact(&s, "Sam Stranger").await);
        let leads_committee = committee(&s, "Chapter leads", vec![nat.clone(), yem.clone()], vec![], true).await;
        let partners = committee(&s, "Partnerships", vec![pat.clone()], vec![quinn.clone()], false).await;
        committee(&s, "Volunteers", vec![mo.clone()], vec![], false).await;
        let (client_id, key) = {
            let _serial = COMMITMENT_LOCK.lock().await;
            let c = register_client(&s, ClientBody { name: "Chapter site".into(),
                redirect_uris: vec!["https://site.example.org/cb".into()], origins: vec!["https://site.example.org".into()] })
                .await.expect("client")["client_id"].as_str().unwrap().to_string();
            (c, link_key_or_create(&s.paths.root).expect("key"))
        };
        let mut sessions = HashMap::new();
        for (who, p) in [("mo", &mo), ("stranger", &stranger), ("nat", &nat)] {
            sessions.insert(who, signin::testing::session_for(&key, &p.party_id, &client_id, SignInBasis::Email, 0));
        }
        let app = crate::rest::router(s.clone());
        Chapter { _dir: dir, s, app, nat, yem, pat, quinn, mo, partners, leads_committee, sessions }
    }

    impl Chapter {
        async fn post(&self, path: &str, who: &str, body: serde_json::Value, key: Option<&str>) -> (StatusCode, serde_json::Value) {
            let mut req = Request::builder().method(Method::POST).uri(path)
                .header(header::AUTHORIZATION, format!("Bearer {}", self.sessions[who])).header(header::CONTENT_TYPE, "application/json");
            if let Some(k) = key {
                req = req.header("idempotency-key", k);
            }
            let r = self.app.clone().oneshot(req.body(axum::body::Body::from(body.to_string())).unwrap()).await.unwrap();
            let st = r.status();
            (st, serde_json::from_slice(&axum::body::to_bytes(r.into_body(), 1 << 20).await.unwrap()).unwrap())
        }

        /// The job a message opened, and the request it carries.
        fn job(&self, v: &serde_json::Value) -> (Commitment, ch::Request) {
            let state = state_of(&self.s);
            let c = state.commitments.get(v["job_id"].as_str().expect("job_id")).expect("the job").clone();
            let r = state.chapter.request_of_commitment(&c.commitment_id).expect("a request").clone();
            (c, r)
        }
    }

    /// R8: a member's message to a committee is a job for it, with an owner, a backup and the
    /// request's nudges. The sender is its requester, and the words are its body, never its title.
    #[tokio::test]
    async fn a_member_writes_to_a_committee_and_it_becomes_the_committee_s_job() {
        let k = chapter().await;
        let path = format!("/app/v1/committees/{}/messages", k.partners);
        let words = "Could the partners team help with the spring venue? My employer may host.";
        let (st, v) = k.post(&path, "mo", serde_json::json!({ "text": words }), Some("contact-1")).await;
        assert_eq!((st, v["result"].as_str()), (StatusCode::OK, Some("recorded")), "{v}");
        assert!(v["record_index"].as_u64().is_some() && v["request_id"].is_string(), "{v}");
        let (c, r) = k.job(&v);
        assert_eq!((c.owner.party_id.as_str(), c.backup.party_id.as_str()), (k.pat.party_id.as_str(), k.quinn.party_id.as_str()));
        assert_eq!(c.leads_role, ch::committee_role(&k.partners));
        assert_eq!(c.ladder, request_ladder(), "the nudges an email to the chapter gets");
        assert_eq!(c.title, "Message from Mo Member");
        assert!(!c.title.contains("venue"), "the words stay out of the title");
        assert_eq!(r.from.as_deref(), Some(k.mo.party_id.as_str()), "the sender is the requester");
        assert_eq!((r.committee_id.as_str(), r.channel.as_str(), r.to_leads), (k.partners.as_str(), ch::MESSAGE_CHANNEL, false));
        let file = load_intake(&k.s.paths.root).unwrap();
        let m = &file.requests[&r.request_id];
        assert_eq!((m.excerpt.as_str(), m.from_address.as_str()), (words, ""), "the body, and no address");
        // The job's page shows the words to whoever answers it, with no address to reply to.
        let page = request_head(&k.s, &state_of(&k.s), &c, true, "Pat", "Quinn");
        assert!(page.contains("spring venue") && page.contains("Mo Member") && !page.contains("mailto:"), "{page}");
        // The same key again: the first answer, and no second job.
        let (_, again) = k.post(&path, "mo", serde_json::json!({ "text": words }), Some("contact-1")).await;
        assert_eq!(again, v);
        assert_eq!(state_of(&k.s).chapter.requests.len(), 1);

        // Refusals, and none of them leaves anything behind.
        let (st, v) = k.post(&path, "mo", serde_json::json!({ "text": "   " }), None).await;
        assert_eq!((st, v["result"].as_str()), (StatusCode::BAD_REQUEST, Some("refused")), "{v}");
        let (st, v) = k.post(&path, "mo", serde_json::json!({ "text": "x".repeat(MAX_MESSAGE_CHARS + 1) }), None).await;
        assert_eq!((st, v["result"].as_str()), (StatusCode::BAD_REQUEST, Some("refused")), "{v}");
        let (st, v) = k.post(&format!("/app/v1/committees/{}/messages", ch::new_id()), "mo",
            serde_json::json!({ "text": "Hello" }), None).await;
        assert_eq!((st, v["result"].as_str()), (StatusCode::NOT_FOUND, Some("refused")), "{v}");
        let (st, v) = k.post(&path, "stranger", serde_json::json!({ "text": "Hello" }), None).await;
        assert!(st == StatusCode::FORBIDDEN || st == StatusCode::UNAUTHORIZED, "{st} {v}");
        assert_eq!(v["result"].as_str(), Some("refused"));
        assert_eq!(state_of(&k.s).chapter.requests.len(), 1, "nothing refused was recorded");
        let (st, _) = k.post(&path, "mo", serde_json::json!({ "text": "x".repeat(MAX_MESSAGE_CHARS) }), None).await;
        assert_eq!(st, StatusCode::OK, "exactly the limit is taken");
    }

    /// R8: the chapter leads are a committee of two. A message to them is their job, owner and
    /// backup, led as the committee they lead that answers the chapter's email.
    #[tokio::test]
    async fn a_member_writes_to_the_chapter_leads_as_a_committee_of_two() {
        let k = chapter().await;
        let (st, v) = k.post("/app/v1/leads/messages", "mo", serde_json::json!({ "text": "A question about dues." }), Some("l-1")).await;
        assert_eq!((st, v["result"].as_str()), (StatusCode::OK, Some("recorded")), "{v}");
        let (c, r) = k.job(&v);
        assert_eq!((c.owner.party_id.as_str(), c.backup.party_id.as_str()), (k.nat.party_id.as_str(), k.yem.party_id.as_str()));
        assert_eq!(c.leads_role, ch::committee_role(&k.leads_committee));
        assert_eq!(c.ladder, request_ladder());
        assert_eq!(c.title, "Message from Mo Member");
        assert_eq!((r.to_leads, r.from.as_deref()), (true, Some(k.mo.party_id.as_str())));
        let page = request_head(&k.s, &state_of(&k.s), &c, true, "Natalie", "Yemaya");
        assert!(page.contains("the chapter leads") && page.contains("A question about dues."), "{page}");

        let (st, v) = k.post("/app/v1/leads/messages", "mo", serde_json::json!({ "text": "" }), None).await;
        assert_eq!((st, v["result"].as_str()), (StatusCode::BAD_REQUEST, Some("refused")), "{v}");
        let (st, v) = k.post("/app/v1/leads/messages", "mo", serde_json::json!({ "text": "y".repeat(MAX_MESSAGE_CHARS + 1) }), None).await;
        assert_eq!((st, v["result"].as_str()), (StatusCode::BAD_REQUEST, Some("refused")), "{v}");
        let (st, v) = k.post("/app/v1/leads/messages", "stranger", serde_json::json!({ "text": "Hello" }), None).await;
        assert!(st == StatusCode::FORBIDDEN || st == StatusCode::UNAUTHORIZED, "{st} {v}");
        assert_eq!(state_of(&k.s).chapter.requests.len(), 1);
        // Any chapter person may write, a chapter lead too.
        assert_eq!(k.post("/app/v1/leads/messages", "nat", serde_json::json!({ "text": "For the other lead" }), None).await.0,
            StatusCode::OK);
    }

    /// The site turns its Contact button on when the contract lists both routes as writes.
    #[tokio::test]
    async fn both_contact_routes_are_writes_in_the_contract() {
        let k = chapter().await;
        let r = k.app.clone().oneshot(Request::builder().uri("/app/v1/openapi.json").body(axum::body::Body::empty()).unwrap())
            .await.unwrap();
        assert_eq!(r.status(), StatusCode::OK);
        let doc: serde_json::Value = serde_json::from_slice(&axum::body::to_bytes(r.into_body(), 1 << 22).await.unwrap()).unwrap();
        for path in ["/app/v1/committees/{id}/messages", "/app/v1/leads/messages"] {
            let post = &doc["paths"][path]["post"];
            assert!(post.is_object(), "{path} is a write: {}", doc["paths"]);
            assert_eq!(post["requestBody"]["content"]["application/json"]["schema"]["$ref"], "#/components/schemas/MessageBody");
        }
        assert_eq!(doc["components"]["schemas"]["MessageBody"]["properties"]["text"]["maxLength"], MAX_MESSAGE_CHARS);
    }

    /// An assistant holding only its person's link doesn't write to other people by itself, and a
    /// law that denies the act by name stops it before anything is written.
    #[tokio::test]
    async fn an_assistant_alone_or_the_chapter_s_law_can_stop_a_message() {
        let k = chapter().await;
        let _serial = COMMITMENT_LOCK.lock().await;
        let e = send_message(&k.s, MessageTo::Committee(&k.partners), "Hi", &k.mo.party_id, AckVia::AgentLink, None).await.unwrap_err();
        assert_eq!(e.status, StatusCode::FORBIDDEN);
        let law: hub_lib::law::Law = serde_yaml::from_str("version: \"1.0.0\"\nnorms:\n  - id: NO-CONTACT\n    selector: r6.request.action\n    \
            operator: \"==\"\n    value: committee_messaged\n    decision: deny\n    priority: 90\n").expect("law parses");
        *k.s.law.write().await = Some(law);
        let e = send_message(&k.s, MessageTo::Leads, "Hi", &k.mo.party_id, AckVia::Session, None).await.unwrap_err();
        assert_eq!(e.status, StatusCode::FORBIDDEN);
        assert!(e.message.contains("NO-CONTACT"), "{}", e.message);
        assert!(state_of(&k.s).chapter.requests.is_empty() && load_intake(&k.s.paths.root).unwrap().requests.is_empty());
    }
}
