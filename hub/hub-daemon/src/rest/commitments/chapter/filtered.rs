//! Email that didn't become a job, and why (`hub/docs/PRD_CHAPTER_ROLES_INTAKE_MEMBERSHIP.md` §4).
//!
//! The rules are `hub_lib::intake_filter`. This file keeps what was filtered (off the ledger, 0600,
//! erased after 30 days), the two lists, and the page where whoever answers the chapter's email
//! sees both. The record carries which rule decided, and a keyed digest: never a sender or a word
//! of the message.

use super::*;
use hub_lib::chapter_roles::{ChapterRole, RoleActor};
use hub_lib::intake_filter::{self as fi, classify, FilterRule, ListName, Lists, MailFacts, Verdict};

const DIGEST_LABEL: &[u8] = b"web4-hub intake filter v1\n";

/// One filtered email. After [`fi::FILTERED_KEEP_DAYS`] only the rule and the time are left.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct FilteredMail {
    pub rule: FilterRule,
    pub taken_at: DateTime<Utc>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mail: Option<IntakeMessage>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(crate) struct FilteredFile {
    /// By the digest the record uses.
    #[serde(default)]
    pub mail: BTreeMap<String, FilteredMail>,
    #[serde(default)]
    pub lists: Lists,
    /// The operator's old `ignore_from` was taken in. It happens once.
    #[serde(default)]
    pub imported: bool,
}

fn filtered_path(root: &std::path::Path) -> std::path::PathBuf {
    root.join("chapter-filtered.json")
}

pub(crate) fn load_filtered(root: &std::path::Path) -> Result<FilteredFile, ApiError> {
    match std::fs::read(filtered_path(root)) {
        Ok(b) => serde_json::from_slice(&b).map_err(|e| ApiError::internal(anyhow::anyhow!("filtered mail file: {e}"))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(FilteredFile::default()),
        Err(e) => Err(ApiError::internal(e.into())),
    }
}

fn save_filtered(root: &std::path::Path, f: &FilteredFile) -> Result<(), ApiError> {
    let bytes = serde_json::to_vec_pretty(f).map_err(|e| ApiError::internal(e.into()))?;
    hub_lib::atomic_file::write_atomic_mode(&filtered_path(root), bytes, 0o600).map_err(ApiError::internal)
}

/// The name a message or a list entry has on the record. Keyed with the hub's own key: an email
/// address is short enough to guess from a plain hash.
fn digest_of(s: &RestState, what: &str, text: &str) -> Result<String, ApiError> {
    use hmac::Mac;
    let key = link_key_or_create(&s.paths.root).map_err(ApiError::internal)?;
    Ok(hex::encode(token_mac(DIGEST_LABEL, &key, &format!("{what}\n{text}")).finalize().into_bytes()))
}

/// Decide whether a new email is filtered. `Some`: it was, and this is the answer for the carrier.
/// A success either way: the message was dealt with, so it is never tried again. The caller holds
/// [`COMMITMENT_LOCK`], and has checked that this message isn't already a request.
///
/// surface: chapter_intake_filter   act: set an email aside instead of opening a job
/// S: low/reversible [construct: it is kept, shown to whoever holds Intake, and one tap makes it a job]
/// R: pass [construct: the operator plane, as the intake it is part of]
/// W: pass [construct: the rules and lists decide; facts come only from the operator's own carrier]
/// O: pass [construct: kept in the file before it is on the record; a retry finishes the record]
/// A: pass [construct: IntakeFiltered names the rule and a keyed digest; no sender, no text]
/// V: present [construct: "Not spam" on the Filtered page]
/// verdict: PASS
pub(crate) async fn filter_mail(
    s: &RestState, state: &HubState, requests: &IntakeFile, mail: &mut IntakeMessage, facts: &MailFacts, now: DateTime<Utc>,
) -> Result<Option<serde_json::Value>, ApiError> {
    let mut file = load_filtered(&s.paths.root)?;
    let digest = digest_of(s, "message", &mail.message_id)?;
    let answer = |rule: FilterRule, duplicate: bool| Some(serde_json::json!({
        "received": true, "filtered": true, "rule": rule.as_str(), "duplicate": duplicate }));
    if let Some(r) = state.chapter.filtered.get(&digest) {
        return Ok(answer(r.rule, true));
    }
    // Kept by an earlier try whose record didn't land: finish that decision, don't make another.
    let rule = match file.mail.get(&digest) {
        Some(kept) => kept.rule,
        None => {
            let day = now - chrono::Duration::days(1);
            let same = |m: &IntakeMessage| m.from_address.eq_ignore_ascii_case(&mail.from_address) && m.taken_at.is_some_and(|t| t > day);
            let sent_today = requests.requests.values().chain(file.mail.values().filter_map(|f| f.mail.as_ref())).filter(|m| same(m)).count();
            // The carrier's `ignore_from` counts only until it has been imported. After that the
            // chapter's list is the only word: an address taken off it must stay off, even when
            // that leaves the list empty (web4 PR 1068 review at 928b1a31).
            let facts = &MailFacts { operator_ignored: facts.operator_ignored && !file.imported, ..facts.clone() };
            match classify(&mail.from_address, facts, &file.lists, sent_today) {
                Verdict::Pass { failed_check } => {
                    mail.failed_check = failed_check;
                    return Ok(None);
                }
                Verdict::Filtered(rule) => {
                    file.mail.insert(digest.clone(), FilteredMail { rule, taken_at: now, mail: Some(mail.clone()) });
                    save_filtered(&s.paths.root, &file)?;
                    rule
                }
            }
        }
    };
    chapter_witness(s, HubEvent::IntakeFiltered { message_digest: digest, rule, by_agent: false, reason_digest: None }).await?;
    Ok(answer(rule, false))
}

/// Erase the text of mail filtered long ago. The caller holds [`COMMITMENT_LOCK`].
pub(crate) fn erase_old_filtered(s: &RestState, now: DateTime<Utc>) -> Result<u32, ApiError> {
    let mut file = load_filtered(&s.paths.root)?;
    let before = now - chrono::Duration::days(fi::FILTERED_KEEP_DAYS);
    let mut erased = 0;
    for f in file.mail.values_mut().filter(|f| f.mail.is_some() && f.taken_at < before) {
        f.mail = None;
        erased += 1;
    }
    if erased > 0 {
        save_filtered(&s.paths.root, &file)?;
    }
    Ok(erased)
}

/// Whether someone answers the chapter's email: the holders of Intake, or the chapter leads while
/// nobody holds it.
pub(crate) fn answers_email(state: &HubState, me: &str, now: DateTime<Utc>) -> bool {
    match state.chapter.roles.get(&ChapterRole::Intake) {
        Some(h) if !h.active(now).is_empty() => h.holds_at(me, now),
        Some(_) => is_chapter_lead(state, me),
        None => intake_line(state, now).iter().take(2).any(|p| p.party_id == me),
    }
}

fn may_sort_mail(state: &HubState, me: &str, via: AckVia) -> Result<(), ApiError> {
    if !answers_email(state, me, Utc::now()) {
        return Err(ApiError { status: StatusCode::FORBIDDEN, message: "only whoever answers the chapter's email can do this".into() });
    }
    if !via.is_persons_own() {
        return Err(ApiError { status: StatusCode::FORBIDDEN, message: "a person decides who the chapter accepts, not their assistant".into() });
    }
    Ok(())
}

/// Put a sender on a list, or take them off. The caller holds [`COMMITMENT_LOCK`].
///
/// surface: chapter_intake_list   act: always accept, or never accept, a sender
/// S: low/reversible [construct: the other button undoes it; blocked mail is kept, not refused]
/// R: n/a   W: pass [construct: an Intake holder, on their own evidence]
/// O: pass [construct: COMMITMENT_LOCK; the record is checked and written before the list changes, so a refused
///    act changes nothing]
/// A: pass [construct: IntakeListChanged names who, which list, and a keyed digest of the entry]
/// V: n/a (reversible)
/// verdict: PASS
pub(crate) async fn change_list(
    s: &RestState, list: ListName, entry: &str, add: bool, me: &str, ev: impl Into<Evidence>, digest: Option<String>,
) -> Result<bool, ApiError> {
    let ev: Evidence = ev.into();
    let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
    may_sort_mail(&state, me, ev.via)?;
    let entry = fi::list_entry(entry).ok_or_else(|| ApiError::bad_request("give an email address, or a domain like example.org"))?;
    let mut file = load_filtered(&s.paths.root)?;
    if file.lists.get(list).contains(&entry) == add {
        return Ok(false);
    }
    if add && file.lists.allow.len() + file.lists.block.len() >= fi::MAX_LIST_ENTRIES {
        return Err(ApiError::conflict(format!("the lists hold at most {} senders: take some off first", fi::MAX_LIST_ENTRIES)));
    }
    let event = HubEvent::IntakeListChanged { list, added: add, entry_digest: digest_of(s, "sender", &entry)?,
        by: RoleActor::Party(me.to_string()), via: ev.via, link_digest: digest.clone() };
    governed_act(s, PERSON_ROLE, event, me, ev, digest).await?;
    if add { file.lists.add(list, entry); } else { file.lists.remove(list, &entry); }
    save_filtered(&s.paths.root, &file)?;
    Ok(true)
}

/// "Not spam": accept the sender from now on, and make this message a job now. Every step can be
/// repeated, so a second tap finishes one that stopped half way. The caller holds
/// [`COMMITMENT_LOCK`].
///
/// surface: chapter_intake_release   act: turn a filtered email into a job
/// S: low/reversible [construct: a job can be closed or passed on]
/// R: n/a   W: pass [construct: an Intake holder, on their own evidence]
/// O: pass [construct: COMMITMENT_LOCK; the job is opened once per Message-ID; the release is recorded last]
/// A: pass [construct: IntakeReleased, plus the list change and the request it opened]
/// V: n/a (reversible)
/// verdict: PASS
pub(crate) async fn not_spam(s: &RestState, id: &str, me: &str, ev: impl Into<Evidence>, digest: Option<String>) -> Result<(), ApiError> {
    let ev: Evidence = ev.into();
    let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
    may_sort_mail(&state, me, ev.via)?;
    match state.chapter.filtered.get(id) {
        None => return Err(ApiError::not_found("that isn't in the filtered email")),
        Some(f) if f.released => return Err(ApiError::conflict("that's already somebody's to answer")),
        Some(_) => {}
    }
    let mut mail = load_filtered(&s.paths.root)?.mail.get(id).and_then(|f| f.mail.clone())
        .ok_or_else(|| ApiError { status: StatusCode::GONE, message: "that was too long ago: the message has been erased".into() })?;
    change_list(s, ListName::Allow, &mail.from_address, true, me, ev, digest.clone()).await?;
    // Whoever answers it is told what the filter saw.
    let rule = state.chapter.filtered[id].rule;
    mail.failed_check |= matches!(rule, FilterRule::DmarcFail | FilterRule::DmarcFailUnknown | FilterRule::AuthFail);
    open_request(s, mail).await?;
    governed_act(s, PERSON_ROLE, HubEvent::IntakeReleased { message_digest: id.to_string(), by: me.to_string(), via: ev.via,
        link_digest: digest.clone() }, me, ev, digest).await?;
    let mut file = load_filtered(&s.paths.root)?;
    if let Some(f) = file.mail.get_mut(id) {
        f.mail = None;
        save_filtered(&s.paths.root, &file)?;
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// The carrier's questions
// ---------------------------------------------------------------------------------------------

/// `GET /admin/api/chapter/intake/filter`: lets a carrier know this hub filters, so it can hand
/// over what it used to skip.
pub(crate) async fn admin_filter_status(
    State(s): State<RestState>, ConnectInfo(peer): ConnectInfo<SocketAddr>,
) -> Result<Json<serde_json::Value>, ApiError> {
    require_loopback(&peer)?;
    Ok(Json(serde_json::json!({ "filters": true, "imported": load_filtered(&s.paths.root)?.imported })))
}

#[derive(Deserialize)]
pub(crate) struct ImportBody {
    addresses: Vec<String>,
}

/// `POST /admin/api/chapter/intake/filter/import`: take the operator's `ignore_from` into the block
/// list, once. A second call changes nothing, so an entry the chapter removed stays removed.
pub(crate) async fn admin_filter_import(
    State(s): State<RestState>, ConnectInfo(peer): ConnectInfo<SocketAddr>, Json(body): Json<ImportBody>,
) -> Result<Json<serde_json::Value>, ApiError> {
    require_loopback(&peer)?;
    let _serial = COMMITMENT_LOCK.lock().await;
    let mut file = load_filtered(&s.paths.root)?;
    if file.imported {
        return Ok(Json(serde_json::json!({ "imported": 0 })));
    }
    let mut n = 0;
    for entry in body.addresses.iter().filter_map(|a| fi::list_entry(a)).take(fi::MAX_LIST_ENTRIES) {
        // The chapter's own decision about a sender stands over the operator's old one.
        if file.lists.allow.contains(&entry) || file.lists.block.contains(&entry) {
            continue;
        }
        chapter_witness(&s, HubEvent::IntakeListChanged { list: ListName::Block, added: true, entry_digest: digest_of(&s, "sender", &entry)?,
            by: RoleActor::Sovereign, via: AckVia::Operator, link_digest: None }).await?;
        file.lists.add(ListName::Block, entry);
        n += 1;
    }
    file.imported = true;
    save_filtered(&s.paths.root, &file)?;
    Ok(Json(serde_json::json!({ "imported": n })))
}

// ---------------------------------------------------------------------------------------------
// The page
// ---------------------------------------------------------------------------------------------

/// Why, in words a volunteer would use.
fn rule_words(rule: FilterRule) -> &'static str {
    match rule {
        FilterRule::BlockList => "this sender is on your \"Never accept\" list",
        FilterRule::DmarcFail => "looks forged: it failed the sender check",
        FilterRule::DmarcFailUnknown => "looks forged: it says it's from someone you accept, but it failed the sender check",
        FilterRule::AuthFail => "failed the sender check",
        FilterRule::AutoReply => "automatic reply",
        FilterRule::Bulk => "newsletter or mailing list",
        FilterRule::Rate => "too many emails from this sender in a day",
    }
}

/// The filtered messages still there to look at, newest first.
fn waiting_mail<'a>(state: &HubState, file: &'a FilteredFile) -> Vec<(&'a String, &'a FilteredMail, &'a IntakeMessage)> {
    let mut v: Vec<_> = file.mail.iter().filter(|(d, _)| state.chapter.filtered.get(*d).is_some_and(|f| !f.released))
        .filter_map(|(d, f)| f.mail.as_ref().map(|m| (d, f, m))).collect();
    v.sort_by_key(|(_, f, _)| std::cmp::Reverse(f.taken_at));
    v
}

/// The line on a chapter page that leads to the filtered email. Empty for anyone who doesn't
/// answer the chapter's email.
pub(crate) fn filtered_link(s: &RestState, state: &HubState, token: &str, me: &str, now: DateTime<Utc>) -> String {
    if !answers_email(state, me, now) {
        return String::new();
    }
    let n = load_filtered(&s.paths.root).map(|f| waiting_mail(state, &f).len()).unwrap_or(0);
    format!("<p><a href=\"/h/{}/filtered\">Filtered email</a> <span class=\"muted\">{}</span></p>", esc(token), match n {
        0 => "nothing there now".to_string(),
        1 => "1 message that didn't look like it needed an answer".to_string(),
        n => format!("{n} messages that didn't look like they needed an answer"),
    })
}

pub(crate) fn filtered_html(state: &HubState, file: &FilteredFile, token: &str) -> String {
    let t = esc(token);
    let mut h = format!("<p><a href=\"/h/{t}\">Back to your chapter page</a></p><h1>Filtered email</h1>\
        <p class=\"muted\">These emails to the chapter were set aside instead of going to someone. They're erased after {} days.</p>",
        fi::FILTERED_KEEP_DAYS);
    let mail = waiting_mail(state, file);
    if mail.is_empty() {
        h.push_str("<p class=\"ok\">Nothing here.</p>");
    }
    h.push_str("<ul class=\"items\">");
    for (id, f, m) in mail {
        let who = if m.from_name.is_empty() { esc(&m.from_address) } else { format!("{} &lt;{}&gt;", esc(&m.from_name), esc(&m.from_address)) };
        let tap = |what: &str, label: &str| format!("<form method=\"post\" action=\"/h/{t}/filtered/{}/{what}\"><button>{label}</button></form>", esc(id));
        h.push_str(&format!("<li><b>{}</b><br>{who}<br><span class=\"muted\">{} · {}</span>\
            <details><summary>Read it</summary><pre>{}</pre></details><div class=\"chips\">{}{}</div></li>",
            esc(&m.subject), esc(&local_time(f.taken_at)), esc(rule_words(f.rule)), esc(&m.excerpt),
            tap("ok", "Not spam"), if f.rule == FilterRule::BlockList { String::new() } else { tap("block", "Block sender") }));
    }
    h.push_str("</ul><p class=\"muted\">\"Not spam\" gives this email to whoever answers the chapter's email, and accepts the sender \
        from now on. If it looked forged, the next one is still checked.</p>\
        <p class=\"muted\">The lists take one address, or everyone at a domain, like example.org.</p>");
    for (list, name, title, none) in [(ListName::Allow, "allow", "Always accept", "Nobody yet."), (ListName::Block, "block", "Never accept", "Nobody yet.")] {
        h.push_str(&format!("<h2>{title}</h2>"));
        let entries = file.lists.get(list);
        if entries.is_empty() {
            h.push_str(&format!("<p class=\"muted\">{none}</p>"));
        }
        for e in entries {
            h.push_str(&format!("<form method=\"post\" action=\"/h/{t}/filtered/lists\" class=\"row\"><input type=\"hidden\" name=\"list\" value=\"{name}\">\
                <input type=\"hidden\" name=\"do\" value=\"remove\"><input type=\"hidden\" name=\"entry\" value=\"{0}\"><span>{0}</span>\
                <button class=\"secondary\">Take off</button></form>", esc(e)));
        }
        h.push_str(&format!("<form method=\"post\" action=\"/h/{t}/filtered/lists\" class=\"row\"><input type=\"hidden\" name=\"list\" value=\"{name}\">\
            <input type=\"hidden\" name=\"do\" value=\"add\"><input name=\"entry\" required maxlength=\"254\" placeholder=\"name@example.org\">\
            <button class=\"secondary\">Add</button></form>"));
    }
    h
}

/// `GET /h/:token/filtered`: what was filtered, and who is always or never accepted.
pub(crate) async fn home_filtered(State(s): State<RestState>, Path(token): Path<String>) -> axum::response::Response {
    let claim = match verified_home(&s, &token).await {
        Ok(c) => c,
        Err(page) => return page,
    };
    let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
    let me = state.invites.canonical_id(&claim.party_id);
    if !answers_email(&state, &me, Utc::now()) {
        return form_page(StatusCode::FORBIDDEN, "Filtered email", &claim.token, "Only whoever answers the chapter's email can see this.");
    }
    match load_filtered(&s.paths.root) {
        Ok(file) => link_page_response(StatusCode::OK, "Filtered email", &filtered_html(&state, &file, &claim.token)),
        Err(e) => api_error_page(&claim.token, e),
    }
}

/// `POST /h/:token/filtered/:id/:what`: `ok` (not spam) or `block`.
pub(crate) async fn home_filtered_act(
    State(s): State<RestState>, Path((token, id, what)): Path<(String, String, String)>,
) -> axum::response::Response {
    role_form(s, token, |s, me, digest| async move {
        match what.as_str() {
            "ok" => {
                not_spam(&s, &id, &me, AckVia::Link, digest).await?;
                Ok("Done. It's with whoever answers the chapter's email, and this sender is accepted from now on.".to_string())
            }
            "block" => {
                let from = load_filtered(&s.paths.root)?.mail.get(&id).and_then(|f| f.mail.as_ref().map(|m| m.from_address.clone()))
                    .ok_or_else(|| ApiError::not_found("that isn't in the filtered email"))?;
                change_list(&s, ListName::Block, &from, true, &me, AckVia::Link, digest).await?;
                Ok("Blocked. Their email will be filtered from now on.".to_string())
            }
            _ => Err(ApiError::not_found("choose not spam, or block")),
        }
    }).await
}

/// `POST /h/:token/filtered/lists`: add a sender to a list, or take one off.
pub(crate) async fn home_filter_list(
    State(s): State<RestState>, Path(token): Path<String>,
    axum::extract::Form(form): axum::extract::Form<std::collections::HashMap<String, String>>,
) -> axum::response::Response {
    role_form(s, token, |s, me, digest| async move {
        let list = match form_field(&form, "list").as_str() {
            "allow" => ListName::Allow,
            "block" => ListName::Block,
            _ => return Err(ApiError::bad_request("pick a list")),
        };
        let add = form_field(&form, "do") != "remove";
        let changed = change_list(&s, list, &form_field(&form, "entry"), add, &me, AckVia::Link, digest).await?;
        Ok(if changed { "Saved." } else { "That was already so. Nothing changed." }.to_string())
    }).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rest::channel_e2e_tests::fresh_rest_state;

    async fn contact(s: &RestState, name: &str) -> PartyRef {
        let v = add_contact(s, ContactBody { name: name.into(), address: format!("{}@example.org", name.to_lowercase()) }).await.expect("contact");
        PartyRef { party_id: v["party"]["party_id"].as_str().unwrap().into(), kind: PartyKind::Contact }
    }

    /// Ann leads and answers the email, Bea backs her up, Cy is only a member.
    async fn chapter(s: &RestState) -> (PartyRef, PartyRef, PartyRef) {
        let (a, b, c) = (contact(s, "Ann").await, contact(s, "Bea").await, contact(s, "Cy").await);
        let _l = COMMITMENT_LOCK.lock().await;
        chapter_witness(s, HubEvent::CommitteeSet { committee_id: "k".into(), name: "Core".into(), purpose: String::new(),
            leads: vec![a.clone()], members: vec![b.clone(), c.clone()], inbox: true, retired: false, set_by: s.sovereign_lct_id }).await.unwrap();
        prepare(s, Utc::now()).await.unwrap();
        (a, b, c)
    }

    fn state_of(s: &RestState) -> HubState {
        let ledger = s.ledger.try_lock().expect("ledger");
        s.projected(&ledger)
    }

    async fn send(s: &RestState, id: &str, from: &str, facts: Option<MailFacts>) -> serde_json::Value {
        intake(s, IntakeBody { message_id: id.into(), from_name: "V".into(), from_address: from.into(), subject: format!("About {id}"),
            text: "secret words".into(), received_at: None, facts }).await.expect("taken")
    }

    fn auth(dmarc: &str, policy: fi::DmarcPolicy) -> Option<MailFacts> {
        Some(MailFacts { auth: Some(fi::AuthResults { dmarc: Some(dmarc.into()), ..Default::default() }), dmarc_policy: Some(policy), ..Default::default() })
    }

    fn bulk() -> Option<MailFacts> {
        Some(MailFacts { bulk: true, ..Default::default() })
    }

    fn digest() -> Option<String> {
        Some("d".repeat(32))
    }

    /// AC3, whole: what is filtered never becomes a job and says why; "Not spam" lets the sender
    /// in; "Block sender" keeps them out.
    #[tokio::test]
    async fn filtered_mail_never_becomes_a_job_until_someone_says_it_is_not_spam() {
        let (_dir, s) = fresh_rest_state(None).await;
        let (a, _, c) = chapter(&s).await;
        let news = send(&s, "<n1@x>", "news@list.example", bulk()).await;
        assert_eq!((news["filtered"].as_bool(), news["rule"].as_str()), (Some(true), Some("bulk")));
        let forged = send(&s, "<f1@x>", "bank@bank.example", auth("fail", fi::DmarcPolicy::Reject)).await;
        assert_eq!(forged["rule"], "dmarc_fail");
        assert!(state_of(&s).chapter.requests.is_empty() && state_of(&s).commitments.is_empty());
        assert_eq!(send(&s, "<n1@x>", "news@list.example", bulk()).await["duplicate"], true, "the carrier trying again");

        let page = || filtered_html(&state_of(&s), &load_filtered(&s.paths.root).unwrap(), "t");
        assert!(page().contains("newsletter or mailing list") && page().contains("looks forged: it failed the sender check"));
        assert!(page().contains("About &lt;n1@x&gt;"), "escaped: {}", page());
        for word in ["dmarc", "spf", "dkim", "witness", "ledger"] {
            assert!(!page().to_lowercase().contains(word), "{word}");
        }
        // Only whoever answers the email sees it, and their assistant decides nothing.
        assert!(!filtered_link(&s, &state_of(&s), "t", &a.party_id, Utc::now()).is_empty());
        assert!(filtered_link(&s, &state_of(&s), "t", &c.party_id, Utc::now()).is_empty());
        let file = load_filtered(&s.paths.root).unwrap();
        let id = |from: &str| file.mail.iter().find(|(_, f)| f.mail.as_ref().unwrap().from_address == from).unwrap().0.clone();
        let (news_id, forged_id) = (id("news@list.example"), id("bank@bank.example"));
        let _l = COMMITMENT_LOCK.lock().await;
        assert_eq!(not_spam(&s, &news_id, &c.party_id, AckVia::Link, digest()).await.unwrap_err().status, StatusCode::FORBIDDEN);
        assert!(not_spam(&s, &news_id, &a.party_id, AckVia::AgentLink, None).await.is_err());

        not_spam(&s, &news_id, &a.party_id, AckVia::Link, digest()).await.expect("not spam");
        assert_eq!(state_of(&s).chapter.requests.len(), 1);
        assert_eq!(not_spam(&s, &news_id, &a.party_id, AckVia::Link, digest()).await.unwrap_err().status, StatusCode::CONFLICT);
        not_spam(&s, &forged_id, &a.party_id, AckVia::Link, digest()).await.expect("this one is real");
        drop(_l);
        assert!(send(&s, "<n2@x>", "News@list.example", bulk()).await["request_id"].is_string(), "their next one is a job");
        let again = send(&s, "<f2@x>", "bank@bank.example", auth("fail", fi::DmarcPolicy::Reject)).await;
        assert_eq!(again["rule"], "dmarc_fail", "accepting a sender doesn't accept whoever forges them");

        let _l = COMMITMENT_LOCK.lock().await;
        change_list(&s, ListName::Block, "list.example", true, &a.party_id, AckVia::Link, digest()).await.unwrap();
        drop(_l);
        assert!(send(&s, "<n3@x>", "news@list.example", None).await["request_id"].is_string(), "one accepted person, whatever their domain");
        assert_eq!(send(&s, "<n4@x>", "other@list.example", None).await["rule"], "block_list");

        // Nothing about a person is on the record.
        let ledger = s.ledger.lock().await;
        let filter: Vec<String> = ledger.entries().iter().filter(|e| e.event.kind().starts_with("intake_"))
            .map(|e| serde_json::to_string(&e.event).unwrap()).collect();
        assert!(filter.len() >= 7, "{filter:?}");
        for t in &filter {
            assert!(!t.contains("example") && !t.contains("secret") && !t.contains("About"), "{t}");
        }
    }

    /// A failed check nobody asked to have enforced: the person answering is told.
    #[tokio::test]
    async fn mail_that_failed_the_check_softly_arrives_marked() {
        let (_dir, s) = fresh_rest_state(None).await;
        chapter(&s).await;
        let v = send(&s, "<1@x>", "v@fwd.example", auth("fail", fi::DmarcPolicy::None)).await;
        let state = state_of(&s);
        let c = &state.commitments[v["commitment_id"].as_str().unwrap()];
        assert!(request_head(&s, &state, c, true, "Ann", "Bea").contains("failed the sender check"));
        let v = send(&s, "<2@x>", "v@ok.example", None).await;
        let state = state_of(&s);
        let c = &state.commitments[v["commitment_id"].as_str().unwrap()];
        assert!(!request_head(&s, &state, c, true, "Ann", "Bea").contains("failed the sender check"), "unverified isn't failed");
    }

    #[tokio::test]
    async fn a_flood_from_one_sender_stops_at_ten_a_day() {
        let (_dir, s) = fresh_rest_state(None).await;
        chapter(&s).await;
        for i in 0..fi::RATE_PER_DAY {
            assert!(send(&s, &format!("<{i}@x>"), "loud@x.example", None).await["request_id"].is_string());
        }
        assert_eq!(send(&s, "<more@x>", "LOUD@x.example", None).await["rule"], "rate");
        assert!(send(&s, "<other@x>", "quiet@x.example", None).await["request_id"].is_string());
    }

    /// A stop between keeping the message and recording it: the retry records it, with the first
    /// decision, and a message already a request is never filtered afterwards.
    #[tokio::test]
    async fn a_retry_finishes_the_same_decision() {
        let (_dir, s) = fresh_rest_state(None).await;
        let (a, ..) = chapter(&s).await;
        send(&s, "<1@x>", "v@x.example", bulk()).await;
        let mut file = load_filtered(&s.paths.root).unwrap();
        let kept = file.mail.values().next().unwrap().clone();
        let mut mail = kept.mail.clone().unwrap();
        mail.message_id = "<2@x>".into();
        file.mail.insert(digest_of(&s, "message", "<2@x>").unwrap(), FilteredMail { mail: Some(mail), ..kept });
        file.lists.add(ListName::Allow, "v@x.example".into());
        save_filtered(&s.paths.root, &file).unwrap();
        assert_eq!(send(&s, "<2@x>", "v@x.example", None).await["rule"], "bulk");
        assert_eq!(state_of(&s).chapter.filtered.len(), 2);

        assert!(send(&s, "<3@x>", "v@x.example", None).await["request_id"].is_string());
        let _l = COMMITMENT_LOCK.lock().await;
        change_list(&s, ListName::Block, "v@x.example", true, &a.party_id, AckVia::Link, digest()).await.unwrap();
        drop(_l);
        assert_eq!(send(&s, "<3@x>", "v@x.example", None).await["duplicate"], true);
        assert_eq!(state_of(&s).chapter.filtered.len(), 2);
    }

    #[tokio::test]
    async fn the_operators_old_list_is_taken_in_once_and_old_text_is_erased() {
        let (_dir, s) = fresh_rest_state(None).await;
        let (a, ..) = chapter(&s).await;
        let import = |v: &[&str]| admin_filter_import(State(s.clone()), ConnectInfo("127.0.0.1:1".parse().unwrap()),
            Json(ImportBody { addresses: v.iter().map(|x| x.to_string()).collect() }));
        assert_eq!(import(&["Hub@Example.org", "nonsense"]).await.unwrap().0["imported"], 1);
        assert_eq!(send(&s, "<1@x>", "hub@example.org", None).await["rule"], "block_list");
        { let _l = COMMITMENT_LOCK.lock().await;
          change_list(&s, ListName::Block, "hub@example.org", false, &a.party_id, AckVia::Link, digest()).await.unwrap(); }
        assert_eq!(import(&["hub@example.org"]).await.unwrap().0["imported"], 0, "an entry the chapter removed stays removed");
        // The carrier still says `operator_ignored` for this sender (its config is unchanged), and
        // the chapter's block list is now empty. The removal must hold anyway.
        let r = send(&s, "<2@x>", "hub@example.org", Some(MailFacts { operator_ignored: true, ..Default::default() })).await;
        assert!(r["request_id"].is_string(), "taken off Never accept, so it becomes a request: {r}");

        let later = Utc::now() + chrono::Duration::days(fi::FILTERED_KEEP_DAYS + 1);
        sweep_once(&s, later).await.unwrap();
        let text = std::fs::read_to_string(filtered_path(&s.paths.root)).unwrap();
        assert!(!text.contains("secret words") && !text.contains("hub@example.org"), "{text}");
        assert_eq!(send(&s, "<1@x>", "hub@example.org", None).await["duplicate"], true, "still known after it is erased");
    }
}
