//! The chapter's front page (`hub/docs/PRD_CHAPTER_FRONT_PAGE.md`): what a visitor sees at `/`,
//! kept by a **page maintainer**.
//!
//! Page maintainer is a role. A chapter lead fills it with their own AI assistant from their
//! chapter page, and the assistant acts through a link minted for that appointment:
//!
//! - `GET  /a/:token`: the role packet, in Markdown, for the assistant to read. It holds who it
//!   acts for, what the chapter's law says about the role right now, the role's context (the
//!   chapter's brief), what the page says now, and how to change it.
//! - `GET  /a/:token/page`: the page now, as JSON.
//! - `POST /a/:token/page`: a new page, as JSON.
//! - `POST /a/:token/brief`: a new brief, as text.
//!
//! **Every change is a governed act.** The hub evaluates it against the chapter's law as an R6
//! request with `role = page_maintainer` (or `chapter_lead` when a lead presses a button) and
//! `action = chapter_page_set`. Allow publishes and records it. Escalate records it as a
//! proposal (`chapter_page_proposed`) that a lead publishes or discards by its id, so a lead
//! approves exactly what they previewed. Deny refuses it. The record names the lead answerable
//! for the change and the assistant that wrote it. Any chapter lead can undo the page, one
//! version at a time back to the placeholders, and can stop any assistant. Stopping is not
//! discarding: what a stopped assistant left waiting stays, for a lead to publish or discard.
//!
//! The ledger is the record of what's in force and what's waiting. The page file only holds the
//! words, by digest, and is checked against the digest on every read: content that's missing or
//! doesn't match shows as damaged, never quietly as placeholders.
//!
//! The page is structured content rendered escaped (`hub_lib::chapter_page`), so nothing an
//! assistant writes runs on it. It never shows a person: committees appear by name and purpose
//! only.

use super::*;
use hub_lib::chapter::{Maintainer, PageVersion};
use hub_lib::chapter_page::{self as cp, PageContent, PagePart, PageVia, PAGE_AGENT, PAGE_MAINTAINER};
use super::front_text;

// The chapter's own assistant: the hub fills the page role with its own agent
// (`hub/docs/PRD_CHAPTER_PAGE_AGENT.md`).
mod page_agent;
pub(crate) use page_agent::*;

const MAINTAINER_LABEL: &[u8] = b"web4-hub chapter maintainer v1\n";
/// A maintainer link minted after its lead signed out everywhere: it also names their epoch.
const MAINTAINER_EPOCH_LABEL: &[u8] = b"web4-hub chapter maintainer v2\n";
/// The R6 role a chapter lead acts in from their own page.
pub(crate) const ROLE_CHAPTER_LEAD: &str = "chapter_lead";

// ---------------------------------------------------------------------------------------------
// The page file: every version's content, by digest. Off the ledger, and checked against it.
// ---------------------------------------------------------------------------------------------

/// The words behind the ledger's digests. The ledger says what is in force and what is waiting;
/// this file only holds content, so losing a write here never loses a decision.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(crate) struct PageFile {
    #[serde(default)]
    pub pages: BTreeMap<String, PageContent>,
    #[serde(default)]
    pub briefs: BTreeMap<String, String>,
}

fn page_path(root: &std::path::Path) -> std::path::PathBuf {
    root.join("chapter-page.json")
}

pub(crate) fn load_page_file(root: &std::path::Path) -> Result<PageFile, ApiError> {
    match std::fs::read(page_path(root)) {
        Ok(b) => serde_json::from_slice(&b).map_err(|e| ApiError::internal(anyhow::anyhow!("page file: {e}"))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(PageFile::default()),
        Err(e) => Err(ApiError::internal(e.into())),
    }
}

/// The page file for reading. `None` when it can't be read, which every reader shows as damage
/// rather than as an empty page.
pub(super) fn read_page_file(root: &std::path::Path) -> Option<PageFile> {
    load_page_file(root).map_err(|e| tracing::warn!(error = %e.message, "the chapter page file can't be read")).ok()
}

fn save_page_file(root: &std::path::Path, f: &PageFile) -> Result<(), ApiError> {
    let bytes = serde_json::to_vec_pretty(f).map_err(|e| ApiError::internal(e.into()))?;
    hub_lib::atomic_file::write_atomic_mode(&page_path(root), bytes, 0o600).map_err(ApiError::internal)
}

/// The page content filed under `sha256`, if it's there and is what the digest names.
fn verified_page(file: Option<&PageFile>, sha256: &str) -> Option<PageContent> {
    file?.pages.get(sha256).filter(|p| cp::page_matches(p, sha256)).cloned()
}

/// The brief filed under `sha256`, if it's there and is what the digest names.
fn verified_brief(file: Option<&PageFile>, sha256: &str) -> Option<String> {
    file?.briefs.get(sha256).filter(|b| cp::brief_matches(b, sha256)).cloned()
}

/// A part as the ledger and the page file leave it together.
#[derive(Clone, Debug)]
pub(crate) enum InForce<T> {
    /// Nothing published, or undone back to nothing.
    Nothing,
    Live(T, PageVersion),
    /// The ledger names a version whose words are missing from the page file, or don't match its
    /// digest. It's shown as damaged, never quietly as placeholders or the default brief.
    Damaged(PageVersion),
}

impl<T> InForce<T> {
    pub(crate) fn live(&self) -> Option<&T> {
        match self {
            InForce::Live(t, _) => Some(t),
            _ => None,
        }
    }

    pub(crate) fn version(&self) -> Option<&PageVersion> {
        match self {
            InForce::Nothing => None,
            InForce::Live(_, v) | InForce::Damaged(v) => Some(v),
        }
    }
}

fn damaged_warning(part: PagePart, v: &PageVersion) {
    tracing::warn!(part = part.as_str(), sha256 = %v.sha256, index = v.index,
        "the chapter page's version in force is missing from the page file or doesn't match its digest");
}

/// The page in force, checked against its digest.
pub(crate) fn current_page(state: &HubState, file: Option<&PageFile>) -> InForce<PageContent> {
    let Some(v) = state.chapter.current(PagePart::Page) else { return InForce::Nothing };
    match verified_page(file, &v.sha256) {
        Some(p) => InForce::Live(p, v.clone()),
        None => {
            damaged_warning(PagePart::Page, v);
            InForce::Damaged(v.clone())
        }
    }
}

/// The chapter's own brief in force, checked against its digest.
pub(crate) fn current_brief(state: &HubState, file: Option<&PageFile>) -> InForce<String> {
    let Some(v) = state.chapter.current(PagePart::Brief) else { return InForce::Nothing };
    match verified_brief(file, &v.sha256) {
        Some(b) => InForce::Live(b, v.clone()),
        None => {
            damaged_warning(PagePart::Brief, v);
            InForce::Damaged(v.clone())
        }
    }
}

/// A part's content, ready to store.
#[derive(Clone, Debug)]
pub(crate) enum PartContent {
    Page(PageContent),
    Brief(String),
}

impl PartContent {
    fn part(&self) -> PagePart {
        match self {
            PartContent::Page(_) => PagePart::Page,
            PartContent::Brief(_) => PagePart::Brief,
        }
    }

    /// Validate, normalize, and name by digest.
    fn prepared(self) -> Result<(PartContent, String), ApiError> {
        match self {
            PartContent::Page(p) => {
                p.validate().map_err(|e| ApiError::bad_request(e.0))?;
                let n = p.normalized();
                let d = n.digest();
                Ok((PartContent::Page(n), d))
            }
            PartContent::Brief(b) => {
                cp::validate_brief(&b).map_err(|e| ApiError::bad_request(e.0))?;
                let n = cp::normalize_brief(&b);
                let d = cp::brief_digest(&n);
                Ok((PartContent::Brief(n), d))
            }
        }
    }

    /// Whether the file already holds exactly this content under `sha`.
    fn on_file(&self, file: &PageFile, sha: &str) -> bool {
        match self {
            PartContent::Page(_) => verified_page(Some(file), sha).is_some(),
            PartContent::Brief(_) => verified_brief(Some(file), sha).is_some(),
        }
    }

    fn store(&self, file: &mut PageFile, sha: &str) {
        match self {
            PartContent::Page(p) => { file.pages.insert(sha.to_string(), p.clone()); }
            PartContent::Brief(b) => { file.briefs.insert(sha.to_string(), b.clone()); }
        }
    }
}

/// File `content` under `sha` unless it's already there, exactly. A file that can't be read is
/// left alone (an error), not replaced with one holding only this content.
fn keep_content(root: &std::path::Path, content: &PartContent, sha: &str) -> Result<(), ApiError> {
    let mut file = load_page_file(root)?;
    if content.on_file(&file, sha) {
        return Ok(());
    }
    content.store(&mut file, sha);
    save_page_file(root, &file)
}

// ---------------------------------------------------------------------------------------------
// The law: every front-page act is an R6 request the chapter's law decides
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum LawSays {
    Allow,
    /// The act waits for a person. The norm that said so.
    Escalate(String),
    Deny(String),
}

/// The norm named when no law is loaded and the hub's own assistant acts: its drafts wait.
pub(crate) const NO_LAW_AGENT_NORM: &str = "no law loaded: the chapter's own assistant waits for a co-lead";
/// The norm named when the law allows the hub's own assistant only through a norm that isn't
/// about its role (a catch-all): its drafts wait.
pub(crate) const NO_ROLE_NORM_AGENT: &str = "no norm names page_agent: the chapter's own assistant waits for a co-lead";

/// What the chapter's law says about `event` done in `role`. No law loaded allows, as the
/// single-signer gate does, except for the hub's own assistant (`page_agent`): its release
/// approval must not depend on a law file being present, so with no law it escalates.
pub(crate) async fn law_says(s: &RestState, role: &str, event: &HubEvent) -> Result<LawSays, ApiError> {
    let guard = s.law.read().await;
    let Some(law) = guard.as_ref() else {
        return Ok(if role == PAGE_AGENT { LawSays::Escalate(NO_LAW_AGENT_NORM.to_string()) } else { LawSays::Allow });
    };
    let req = hub_lib::law::R6Request {
        role: role.to_string(),
        action: event.kind().to_string(),
        payload: serde_yaml::to_value(event)
            .map_err(|e| ApiError::internal(anyhow::anyhow!("serializing event for R6: {e}")))?,
        resource: Default::default(),
    };
    let out = law.evaluate_outcome(&req);
    let norm = out.winning_norm.clone().unwrap_or_else(|| "an escalation trigger".to_string());
    // The hub's own assistant acts without a lead's click only under a norm that names its role.
    // A law written before the role existed allows it through a catch-all (DEFAULT-ALLOW) or a
    // broad pattern (`r6.role matches '^[a-z_]+$'`); that must not become "publish at once". So
    // an allow for page_agent stands only if the winning norm grants it by name (web4 #1005).
    if role == PAGE_AGENT && matches!(out.decision, hub_lib::law::Decision::Allow | hub_lib::law::Decision::Warn) {
        let winner = out.winning_norm.as_deref().and_then(|id| law.norms.iter().find(|n| n.id == id));
        if !winner.is_some_and(|n| names_role(n, PAGE_AGENT)) {
            return Ok(LawSays::Escalate(format!("{NO_ROLE_NORM_AGENT} ({norm} doesn't name page_agent)")));
        }
    }
    Ok(match out.decision {
        hub_lib::law::Decision::Allow | hub_lib::law::Decision::Warn => LawSays::Allow,
        hub_lib::law::Decision::Escalate => LawSays::Escalate(norm),
        hub_lib::law::Decision::Deny => LawSays::Deny(norm),
    })
}

/// Does `norm` grant `role` by name? Two forms count: `r6.role == <role>` and `r6.role in
/// [..., <role>, ...]`. A pattern (`matches`), an exclusion (`!=`, `not_in`) or any other
/// selector never does, even when it happens to match the role.
pub(crate) fn names_role(norm: &hub_lib::law::Norm, role: &str) -> bool {
    use hub_lib::law::Operator;
    let named = |v: &serde_yaml::Value| v.as_str() == Some(role);
    norm.selector == "r6.role" && match norm.operator {
        Operator::Eq => named(&norm.value),
        Operator::In => norm.value.as_sequence().is_some_and(|seq| seq.iter().any(named)),
        _ => false,
    }
}

/// Witness `event` if the law allows it in `role`. Escalate and deny are refusals here; only a
/// maintainer's page change has somewhere to wait ([`set_part`]). The caller holds
/// [`COMMITMENT_LOCK`].
async fn governed_witness(s: &RestState, role: &str, event: HubEvent) -> Result<u64, ApiError> {
    match law_says(s, role, &event).await? {
        LawSays::Allow => chapter_witness(s, event).await,
        LawSays::Escalate(norm) => Err(ApiError { status: StatusCode::FORBIDDEN,
            message: format!("the chapter's law sends this to a person first (norm {norm}), and there's no queue for it yet") }),
        LawSays::Deny(norm) => Err(ApiError { status: StatusCode::FORBIDDEN,
            message: format!("the chapter's law doesn't allow this (norm {norm})") }),
    }
}

/// What a set did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum SetOutcome {
    Published { sha256: String },
    /// Already what the page says: nothing recorded. If its words had gone missing from the
    /// page file, these put them back.
    Unchanged { sha256: String },
    /// The law sent it to a lead, who publishes or discards it, by `proposal_id`, from their
    /// chapter page.
    Waiting { sha256: String, norm: String, proposal_id: String },
}

impl SetOutcome {
    fn json(&self, part: PagePart) -> serde_json::Value {
        let base = link_base().unwrap_or_default();
        match self {
            SetOutcome::Published { sha256 } => serde_json::json!({ "result": "published", "part": part.as_str(),
                "sha256": sha256, "url": format!("{base}/"),
                "note": "Live now. It's recorded under the co-lead who appointed you, and any co-lead can undo it." }),
            SetOutcome::Unchanged { sha256 } => serde_json::json!({ "result": "unchanged", "part": part.as_str(),
                "sha256": sha256, "note": "That's already what it says. Nothing was recorded." }),
            SetOutcome::Waiting { sha256, norm, proposal_id } => serde_json::json!({ "result": "waiting_for_a_co_lead",
                "part": part.as_str(), "sha256": sha256, "norm": norm, "proposal_id": proposal_id,
                "note": "The chapter's rules ask a co-lead to publish this. It's waiting on their chapter page; tell the co-lead who appointed you. If you send another change before they decide, it replaces this one." }),
        }
    }
}

/// Set a part of the front page: validate, ask the law, then publish it or leave it waiting.
///
/// `by` is the chapter lead answerable (the one acting, or the one who appointed `maintainer_id`).
/// `proposal_id` is set when a lead publishes a waiting proposal, and binds the act to exactly
/// that proposal's content.
///
/// O: the law decides before anything is written, and a refusal writes nothing.
/// A: the content goes to the page file before the ledger names its digest, so a recorded
///    version or proposal always has its words on file. What's in force and what's waiting live
///    only on the ledger, so a failed witness loses no decision: it leaves an unused file entry.
/// The caller holds [`COMMITMENT_LOCK`].
pub(crate) async fn set_part(
    s: &RestState, content: PartContent, by: &str, via: PageVia, maintainer_id: Option<String>,
    link_digest: Option<String>, proposal_id: Option<String>,
) -> Result<SetOutcome, ApiError> {
    let part = content.part();
    let (content, sha) = content.prepared()?;
    let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
    if state.chapter.current(part).is_some_and(|v| v.sha256 == sha) {
        keep_content(&s.paths.root, &content, &sha)?;
        return Ok(SetOutcome::Unchanged { sha256: sha });
    }
    // A maintainer acts in the role it was appointed to: a lead's own assistant
    // (`page_maintainer`) or the chapter's own (`page_agent`), whose law differs.
    let role = if via == PageVia::Maintainer {
        maintainer_id.as_ref().and_then(|id| state.chapter.maintainers.get(id))
            .map(|m| m.role.clone()).unwrap_or_else(|| PAGE_MAINTAINER.to_string())
    } else {
        ROLE_CHAPTER_LEAD.to_string()
    };
    let role = role.as_str();
    let event = HubEvent::ChapterPageSet { part, sha256: sha.clone(), by: by.to_string(), via,
        maintainer_id: maintainer_id.clone(), link_digest: link_digest.clone(), proposal_id, undo: false };
    ch::check(&state.chapter, &event).map_err(ch_refused)?;
    match law_says(s, role, &event).await? {
        LawSays::Deny(norm) => Err(ApiError { status: StatusCode::FORBIDDEN,
            message: format!("the chapter's law doesn't allow this (norm {norm}). Nothing was stored.") }),
        LawSays::Escalate(norm) => {
            let Some(mid) = maintainer_id.filter(|_| via == PageVia::Maintainer) else {
                return Err(ApiError { status: StatusCode::FORBIDDEN,
                    message: format!("the chapter's law sends this to a person first (norm {norm})") });
            };
            let proposal_id = ch::new_id();
            let proposal = HubEvent::ChapterPageProposed { proposal_id: proposal_id.clone(), part, sha256: sha.clone(),
                by: by.to_string(), maintainer_id: mid, norm: norm.clone(), link_digest };
            ch::check(&state.chapter, &proposal).map_err(ch_refused)?;
            keep_content(&s.paths.root, &content, &sha)?;
            chapter_witness(s, proposal).await?;
            Ok(SetOutcome::Waiting { sha256: sha, norm, proposal_id })
        }
        LawSays::Allow => {
            keep_content(&s.paths.root, &content, &sha)?;
            chapter_witness(s, event).await?;
            Ok(SetOutcome::Published { sha256: sha })
        }
    }
}

/// Why a proposal is no longer waiting, in a lead's words.
fn closed_words(how: ch::ProposalEnd) -> &'static str {
    match how {
        ch::ProposalEnd::Published => "it was already published",
        ch::ProposalEnd::Discarded => "a co-lead discarded it",
        ch::ProposalEnd::Replaced => "the assistant sent a newer version, which is waiting instead",
    }
}

/// A waiting proposal, by id, for a lead to act on.
fn open_proposal<'a>(state: &'a HubState, proposal_id: &str) -> Result<&'a ch::Proposal, ApiError> {
    let p = state.chapter.proposals.get(proposal_id).ok_or_else(|| ApiError::not_found("no such proposal"))?;
    match &p.closed {
        None => Ok(p),
        Some(c) => Err(ApiError { status: StatusCode::CONFLICT,
            message: format!("That proposal isn't waiting any more: {}. Go back to your chapter page to see what is.",
                closed_words(c.how)) }),
    }
}

/// A chapter lead publishes the waiting proposal `proposal_id`: exactly the content it names.
/// The caller holds [`COMMITMENT_LOCK`].
pub(crate) async fn publish_proposal(s: &RestState, me: &str, proposal_id: &str, link_digest: Option<String>)
    -> Result<SetOutcome, ApiError>
{
    let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
    require_chapter_lead(&state, me)?;
    let p = open_proposal(&state, proposal_id)?;
    let file = load_page_file(&s.paths.root)?;
    let missing = || ApiError { status: StatusCode::CONFLICT,
        message: "the proposal's words are missing from the hub's file, so it can't be published. \
                  Discard it and ask the assistant to send it again.".into() };
    let content = match p.part {
        PagePart::Page => PartContent::Page(verified_page(Some(&file), &p.sha256).ok_or_else(missing)?),
        PagePart::Brief => PartContent::Brief(verified_brief(Some(&file), &p.sha256).ok_or_else(missing)?),
    };
    set_part(s, content, me, PageVia::Link, Some(p.maintainer_id.clone()), link_digest, Some(p.proposal_id.clone())).await
}

/// A chapter lead discards the waiting proposal `proposal_id`. Recorded, and governed like any
/// other act: the page stays as it was. The caller holds [`COMMITMENT_LOCK`].
pub(crate) async fn discard_proposal(s: &RestState, me: &str, proposal_id: &str, link_digest: Option<String>)
    -> Result<(), ApiError>
{
    let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
    require_chapter_lead(&state, me)?;
    open_proposal(&state, proposal_id)?;
    let via = if link_digest.is_some() { AckVia::Link } else { AckVia::Operator };
    let event = HubEvent::ChapterPageDiscarded { proposal_id: proposal_id.to_string(), by: me.to_string(), via, link_digest };
    governed_witness(s, ROLE_CHAPTER_LEAD, event).await.map(|_| ())
}

/// Where an undo of the page would go, in words.
fn undo_words(state: &HubState) -> Option<String> {
    state.chapter.undo_target(PagePart::Page).map(|t| match t {
        None => "back to the placeholders, before anything was published".to_string(),
        Some(v) => format!("back to the version from {}", local_day(v.at)),
    })
}

/// A chapter lead takes the page back one version: to the one before the version in force, or
/// to the placeholders if it's the first. Each undo walks back one more. `expected` is the
/// ledger index of the version the lead saw in force; if the page changed since, the undo is
/// refused rather than applied to a version they didn't see. The caller holds
/// [`COMMITMENT_LOCK`]. Returns where it went, in words.
pub(crate) async fn undo_page(s: &RestState, me: &str, expected: Option<u64>, link_digest: Option<String>)
    -> Result<String, ApiError>
{
    let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
    require_chapter_lead(&state, me)?;
    if let Some(i) = expected {
        if state.chapter.current(PagePart::Page).map(|v| v.index) != Some(i) {
            return Err(ApiError { status: StatusCode::CONFLICT,
                message: "the page changed since you looked, so nothing was undone. Go back to your chapter page to see it now.".into() });
        }
    }
    let target = state.chapter.undo_target(PagePart::Page)
        .ok_or_else(|| ApiError::bad_request("the page has nothing to undo"))?;
    let sha = match target {
        None => cp::NOTHING_PUBLISHED.to_string(),
        Some(v) => {
            let file = load_page_file(&s.paths.root)?;
            if verified_page(Some(&file), &v.sha256).is_none() {
                return Err(ApiError { status: StatusCode::CONFLICT,
                    message: "the earlier version's words are missing from the hub's file, so undo can't bring it back. \
                              Ask your assistant to publish the page again.".into() });
            }
            v.sha256.clone()
        }
    };
    let words = undo_words(&state).unwrap_or_default();
    let via = if link_digest.is_some() { PageVia::Link } else { PageVia::Operator };
    let event = HubEvent::ChapterPageSet { part: PagePart::Page, sha256: sha, by: me.to_string(), via,
        maintainer_id: None, link_digest, proposal_id: None, undo: true };
    governed_witness(s, ROLE_CHAPTER_LEAD, event).await?;
    Ok(words)
}

fn require_chapter_lead(state: &HubState, me: &str) -> Result<(), ApiError> {
    if is_chapter_lead(state, me) {
        Ok(())
    } else {
        Err(ApiError { status: StatusCode::FORBIDDEN, message: "only a chapter lead can do that".into() })
    }
}

// ---------------------------------------------------------------------------------------------
// Appointing and stopping a page maintainer
// ---------------------------------------------------------------------------------------------

/// A maintainer link for a lead who has never signed out everywhere (epoch 0). Tests only.
#[cfg(test)]
fn mint_maintainer(key: &[u8; 32], maintainer_id: &str, expires: DateTime<Utc>) -> String {
    mint_maintainer_at(key, maintainer_id, 0, expires)
}

/// A maintainer link in its appointing lead's epoch: the assistant acts in their name, so their
/// signing out everywhere ends it, as it ends their own assistant's link.
fn mint_maintainer_at(key: &[u8; 32], maintainer_id: &str, epoch: u64, expires: DateTime<Utc>) -> String {
    mint_token_at(MAINTAINER_LABEL, MAINTAINER_EPOCH_LABEL, key, &[maintainer_id], epoch, expires)
}

/// The link an assistant acts through. Deterministic within the lead's epoch, so they can see it
/// again; after they sign out everywhere it is a new link, and the old one is over.
pub(crate) fn maintainer_url(state: &HubState, base: &str, key: &[u8; 32], m: &Maintainer) -> String {
    format!("{base}/a/{}", mint_maintainer_at(key, &m.maintainer_id, party_epoch(state, &m.appointed_by), m.expires_at))
}

/// A chapter lead appoints their own assistant as page maintainer. The caller holds
/// [`COMMITMENT_LOCK`]. Returns the maintainer's id.
pub(crate) async fn appoint_maintainer(s: &RestState, me: &str, label: &str, link_digest: Option<String>)
    -> Result<String, ApiError>
{
    let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
    require_chapter_lead(&state, me)?;
    let id = ch::new_id();
    let via = if link_digest.is_some() { AckVia::Link } else { AckVia::Operator };
    // The appointment, and so its link, lasts the law's `maintainer_link` lifetime (R10).
    let expires_at = clock_of(&link_rules(s).await, LinkKind::MaintainerLink, Utc::now());
    let event = HubEvent::ChapterMaintainerAppointed { maintainer_id: id.clone(), role: PAGE_MAINTAINER.to_string(),
        label: label.trim().to_string(), appointed_by: me.to_string(), expires_at, via, link_digest };
    governed_witness(s, ROLE_CHAPTER_LEAD, event).await?;
    Ok(id)
}

/// Any chapter lead stops any assistant: co-leads check each other. The caller holds
/// [`COMMITMENT_LOCK`].
pub(crate) async fn stop_maintainer(s: &RestState, me: &str, maintainer_id: &str, link_digest: Option<String>)
    -> Result<(), ApiError>
{
    let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
    require_chapter_lead(&state, me)?;
    let via = if link_digest.is_some() { AckVia::Link } else { AckVia::Operator };
    let event = HubEvent::ChapterMaintainerRevoked { maintainer_id: maintainer_id.to_string(), by: me.to_string(),
        via, link_digest };
    governed_witness(s, ROLE_CHAPTER_LEAD, event).await.map(|_| ())
}

/// A maintainer link, verified, and read as who it acts for now.
struct MaintainerClaim {
    maintainer: Maintainer,
    /// The appointing lead, as who they are now.
    lead: String,
    digest: String,
    token: String,
}

fn json_refusal(status: StatusCode, msg: &str) -> ApiError {
    ApiError { status, message: msg.to_string() }
}

fn verified_maintainer(s: &RestState, state: &HubState, token: &str) -> Result<MaintainerClaim, ApiError> {
    let key = read_link_key(&s.paths.root).map_err(ApiError::internal)?
        .ok_or_else(|| json_refusal(StatusCode::NOT_FOUND, "this link doesn't work"))?;
    let refusal = |e| match e {
        LinkError::Invalid => json_refusal(StatusCode::NOT_FOUND, "this link doesn't work"),
        LinkError::Expired => json_refusal(StatusCode::GONE,
            "this link has expired: ask the co-lead who appointed you for a new one"),
    };
    let (mut fields, digest, epoch) = read_token_at(MAINTAINER_LABEL, MAINTAINER_EPOCH_LABEL, &key, token, 1, Utc::now())
        .map_err(refusal)?;
    let id = fields.pop().expect("one field");
    let m = state.chapter.live_maintainer(&id).cloned()
        .ok_or_else(|| json_refusal(StatusCode::FORBIDDEN, "a co-lead stopped this assistant: this link no longer acts"))?;
    // A link from before its lead last signed out everywhere reads as expired.
    if epoch != party_epoch(state, &m.appointed_by) {
        return Err(refusal(LinkError::Expired));
    }
    // The chapter's own assistant acts only through the jobs the hub hands its runner, never
    // through a maintainer link.
    if m.role != PAGE_MAINTAINER {
        return Err(json_refusal(StatusCode::NOT_FOUND, "this link doesn't work"));
    }
    let lead = state.invites.canonical_id(&m.appointed_by);
    if !is_chapter_lead(state, &lead) {
        return Err(json_refusal(StatusCode::FORBIDDEN,
            "the co-lead who appointed you isn't a chapter lead any more, so this link no longer acts"));
    }
    Ok(MaintainerClaim { maintainer: m, lead, digest, token: token.to_string() })
}

// ---------------------------------------------------------------------------------------------
// The maintainer's routes: /a/:token
// ---------------------------------------------------------------------------------------------

fn agent_headers() -> [(axum::http::HeaderName, &'static str); 2] {
    [(axum::http::header::CACHE_CONTROL, "no-store"), (axum::http::header::REFERRER_POLICY, "no-referrer")]
}

/// What the chapter's law says about this role right now, in words.
async fn law_line(s: &RestState, claim: &MaintainerClaim, part: PagePart) -> String {
    let probe = HubEvent::ChapterPageSet { part, sha256: format!("sha256:{}", "0".repeat(64)), by: claim.lead.clone(),
        via: PageVia::Maintainer, maintainer_id: Some(claim.maintainer.maintainer_id.clone()), link_digest: None,
        proposal_id: None, undo: false };
    match law_says(s, PAGE_MAINTAINER, &probe).await {
        Ok(LawSays::Allow) => "**allowed**: your change goes live at once".to_string(),
        Ok(LawSays::Escalate(n)) => format!("**waits for a co-lead** (norm `{n}`): your change is held until a co-lead publishes it"),
        Ok(LawSays::Deny(n)) => format!("**not allowed** (norm `{n}`)"),
        Err(_) => "unknown right now".to_string(),
    }
}

/// `GET /a/:token` — the role packet: everything an assistant needs to keep the page, in one read.
///
/// surface: chapter_maintainer_packet   act: none (a read)
/// S: low [no write]   R: pass [HMAC over maintainer + epoch + expiry, the epoch its lead's current one; live, unrevoked, its lead still leads]
/// W: n/a   O: n/a   A: n/a   V: n/a — discloses only what the front page and brief already say,
///    committee names and purposes, and the appointing lead's first name.
/// verdict: PASS
pub(crate) async fn maintainer_packet(State(s): State<RestState>, Path(token): Path<String>) -> axum::response::Response {
    use axum::response::IntoResponse;
    let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
    let claim = match verified_maintainer(&s, &state, &token) {
        Ok(c) => c,
        Err(e) => return e.into_response(),
    };
    let book = load_book(&s).unwrap_or_default();
    let file = read_page_file(&s.paths.root);
    let base = link_base().unwrap_or_default();
    let lead = first_name(&name_by_id(&state, &book, &claim.lead));
    let page_json = match current_page(&state, file.as_ref()) {
        InForce::Live(p, _) => serde_json::to_string_pretty(&p).unwrap_or_default(),
        InForce::Nothing => "null   (nothing published yet: the page shows placeholders)".to_string(),
        InForce::Damaged(v) => format!("null   (DAMAGED: the version in force, {}, is missing from the hub's file or \
            doesn't match its record. Visitors see a short \"being updated\" page. Ask {} what the page should say, \
            then send the whole page again.)", v.sha256, first_name(&name_by_id(&state, &book, &claim.lead))),
    };
    let brief = match current_brief(&state, file.as_ref()) {
        InForce::Live(b, _) => b,
        InForce::Nothing => cp::default_brief(&s.hub_name),
        InForce::Damaged(v) => format!("> **The chapter's own brief is damaged.** The version in force ({}) is missing \
            from the hub's file or doesn't match its record. Below is the starting brief instead. Check it with the \
            co-lead who appointed you before relying on it, and send the brief again.\n\n{}",
            v.sha256, cp::default_brief(&s.hub_name)),
    };
    // The same list the page shows: the committee that answers the chapter's email is how the
    // chapter works, not a team to join.
    let committees: String = committee_lines(&state).iter()
        .map(|(name, purpose)| format!("- **{name}**{}\n", if purpose.is_empty() { String::new() } else { format!(": {purpose}") }))
        .collect();
    let waiting = state.chapter.open_proposals().into_iter().map(|p| format!("- a {} change from {} (`{}`), waiting since {}\n",
        p.part.as_str(), if p.maintainer_id == claim.maintainer.maintainer_id { "you" } else { "another assistant" },
        p.sha256, local_day(p.at)))
        .collect::<String>();
    let me = &claim.maintainer;
    let law_page = law_line(&s, &claim, PagePart::Page).await;
    let law_brief = law_line(&s, &claim, PagePart::Brief).await;
    let md = format!(
"# You are the page maintainer for {chapter}

You keep the chapter's public front page: {base}/

- **You act for:** {lead}, a chapter co-lead, who appointed you as \"{label}\" on {appointed}.
- **This link works until:** {expires}. A co-lead can stop it sooner.
- **Everything you change is recorded** under {lead}'s name, with you as the assistant that wrote it. Any co-lead can undo the page.

## Your law: what the chapter's rules say about this role, now

- Publishing the front page: {law_page}.
- Rewriting your brief: {law_brief}.

These come from the chapter's hub law (role `page_maintainer`, action `chapter_page_set`). The co-leads can change them.

## Your context: the chapter's brief

The co-leads own this brief. Follow it. You may rewrite it with {lead}, for example to fill in the chapter facts they give you.

{brief}

## The chapter's committees

You may list these by name and purpose. Never list the people in them.

{committees}
## What the page says now

```json
{page_json}
```
{waiting_block}
## How to change the page

Send the **whole page** as JSON (it replaces what's there):

    POST {base}/a/{token}/page
    Content-Type: application/json

Fields (every one is plain text; nothing is rendered as HTML):

| field | what | limit |
|---|---|---|
| `headline` | why people come, one line (required) | {mh} chars |
| `story` | two or three sentences; a blank line separates paragraphs. A short first paragraph (up to 140 chars) followed by a blank line is shown as the highlighted line under the headline | {ms} chars |
| `next` | upcoming events: `title` (required), `when`, `where`, `note`, `link`. Write `when` like \"Thu Dec 10, 6–9 pm\" and start `where` with the quadrant, like \"SE Central Eastside · venue on RSVP\", to get a date stamp and a quadrant badge | {mev} events |
| `recent` | recent events, same fields; use `note` for one line of proof, with the count first: \"70+ signed up\" | {mev} events |
| `ways_in` | ways to take part: `title` (required), `text`, `link` | {mw} |
| `contact` | one email address or an https:// link | {mc} chars |
| `links` | `label` and `url` | {ml} |
| `show_committees` | list the committees (default true) | |
| `members` | how many people are in this chapter, like \"2,500+\". This chapter only, never the AI Collective's worldwide count. Leave it out if you don't have the chapter's own figure | {mm} chars |

Links must be `https://`. Unknown fields are refused. The answer is JSON. Its `result` is `published`, `unchanged` or `waiting_for_a_co_lead`. On a mistake it's an `error` naming the field.

Example, shortened:

```json
{{\"headline\": \"...\", \"story\": \"...\", \"next\": [{{\"title\": \"...\", \"when\": \"Thu Dec 10, 6pm\", \"link\": \"https://...\"}}], \"contact\": \"...\"}}
```

To read the page as JSON: `GET {base}/a/{token}/page`.

## How to change your brief

    POST {base}/a/{token}/brief
    Content-Type: text/markdown

Send the whole brief as the body, at most {mb} characters.

## Before you publish

- Re-read the brief's rules. No person's name unless a co-lead said they agreed.
- Use only facts from the co-leads or the chapter's own pages. If something's missing, leave the field out and ask {lead}.
- Shorter is better. A visitor should get the story from one screen on a phone.
",
        chapter = s.hub_name, base = base, token = claim.token, lead = lead, label = me.label,
        appointed = local_day(me.appointed_at), expires = local_day(me.expires_at),
        law_page = law_page, law_brief = law_brief,
        brief = brief, committees = committees, page_json = page_json,
        waiting_block = if waiting.is_empty() { String::new() } else { format!("\n## Waiting for a co-lead\n\n{waiting}") },
        mh = cp::MAX_HEADLINE, ms = cp::MAX_STORY, mev = cp::MAX_EVENTS, mw = cp::MAX_WAYS, mc = cp::MAX_CONTACT,
        ml = cp::MAX_LINKS, mb = cp::MAX_BRIEF, mm = cp::MAX_MEMBERS,
    );
    let mut resp = (StatusCode::OK, agent_headers(), md).into_response();
    resp.headers_mut().insert(axum::http::header::CONTENT_TYPE,
        axum::http::HeaderValue::from_static("text/markdown; charset=utf-8"));
    resp
}

/// `GET /a/:token/page` — the page now, as JSON.
pub(crate) async fn maintainer_page_get(State(s): State<RestState>, Path(token): Path<String>) -> axum::response::Response {
    use axum::response::IntoResponse;
    let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
    if let Err(e) = verified_maintainer(&s, &state, &token) {
        return e.into_response();
    }
    let file = read_page_file(&s.paths.root);
    let body = match current_page(&state, file.as_ref()) {
        InForce::Live(p, v) => serde_json::json!({ "page": p, "sha256": v.sha256, "updated": v.at }),
        InForce::Nothing => serde_json::json!({ "page": null, "note": "nothing published yet: the page shows placeholders" }),
        InForce::Damaged(v) => serde_json::json!({ "page": null, "damaged": true, "sha256": v.sha256,
            "note": "the version in force is missing from the hub's file or doesn't match its record; send the whole page again" }),
    };
    (StatusCode::OK, agent_headers(), Json(body)).into_response()
}

/// `POST /a/:token/page` — a page maintainer sets the front page.
///
/// surface: chapter_maintainer_page   act: chapter_page_set (part page)
/// S: low/reversible [public content; any chapter lead undoes it; versions kept by digest]
/// R: pass [maintainer link: HMAC + its lead's current epoch + live appointment + its lead still a chapter lead, re-read under
///    COMMITMENT_LOCK]
/// W: pass [the ledger names the answerable lead, `via: maintainer`, and the maintainer id]
/// O: pass [the law decides before anything is stored; deny stores nothing]
/// A: pass [the content is on file, by digest, before the ledger names it]
/// V: n/a (reversible)
/// verdict: PASS
pub(crate) async fn maintainer_page_set(State(s): State<RestState>, Path(token): Path<String>, body: axum::body::Bytes)
    -> axum::response::Response
{
    use axum::response::IntoResponse;
    let page: PageContent = match serde_json::from_slice(&body) {
        Ok(p) => p,
        Err(e) => return ApiError::bad_request(format!("the page must be JSON with the documented fields: {e}")).into_response(),
    };
    maintainer_set(s, token, PartContent::Page(page)).await
}

/// `POST /a/:token/brief` — a page maintainer rewrites the brief (with its co-lead).
pub(crate) async fn maintainer_brief_set(State(s): State<RestState>, Path(token): Path<String>, body: axum::body::Bytes)
    -> axum::response::Response
{
    use axum::response::IntoResponse;
    let Ok(text) = String::from_utf8(body.to_vec()) else {
        return ApiError::bad_request("the brief must be UTF-8 text").into_response();
    };
    maintainer_set(s, token, PartContent::Brief(text)).await
}

async fn maintainer_set(s: RestState, token: String, content: PartContent) -> axum::response::Response {
    use axum::response::IntoResponse;
    let part = content.part();
    let _serial = COMMITMENT_LOCK.lock().await;
    let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
    let claim = match verified_maintainer(&s, &state, &token) {
        Ok(c) => c,
        Err(e) => return e.into_response(),
    };
    match set_part(&s, content, &claim.lead, PageVia::Maintainer, Some(claim.maintainer.maintainer_id.clone()),
        Some(claim.digest.clone()), None).await
    {
        Ok(out) => (StatusCode::OK, agent_headers(), Json(out.json(part))).into_response(),
        Err(e) => e.into_response(),
    }
}

// ---------------------------------------------------------------------------------------------
// A chapter lead's controls, on their chapter page
// ---------------------------------------------------------------------------------------------

/// The "Front page" section of a chapter lead's page. Empty for anyone else.
pub(crate) async fn front_page_section(s: &RestState, state: &HubState, book: &ContactBook, key: &[u8; 32], token: &str, me: &str)
    -> String
{
    if !is_chapter_lead(state, me) {
        return String::new();
    }
    let file = read_page_file(&s.paths.root);
    let tok = esc(token);
    let who = |v: &PageVersion| -> String {
        let lead = first_name(&name_by_id(state, book, &v.by));
        match (&v.via, v.maintainer_id.as_ref().and_then(|id| state.chapter.maintainers.get(id))) {
            (PageVia::Maintainer, Some(m)) => format!("{lead}'s assistant ({})", m.label),
            (PageVia::Link, Some(m)) => format!("{lead}, from {}'s draft", m.label),
            (PageVia::Operator, _) => "the hub's operator".to_string(),
            _ => lead,
        }
    };
    let mut html = String::from("<section><h2>Front page</h2>");
    match current_page(state, file.as_ref()) {
        InForce::Nothing => html.push_str("<p>Nothing published yet, so visitors see a sample page, labelled as placeholder content to be removed, until you publish the chapter's own. <a href=\"/\">See it</a>.</p>"),
        InForce::Live(_, v) => html.push_str(&format!("<p>Last changed {} by {}. <a href=\"/\">See it</a>.</p>",
            esc(&local_day(v.at)), esc(&who(&v)))),
        InForce::Damaged(v) => html.push_str(&format!("<div class=\"pending\"><p><strong>The page is damaged.</strong> \
            The version {} put up on {} is missing from the hub's file, or doesn't match its record, so visitors see a \
            short \"being updated\" page. Undo it, or ask your assistant to send the page again. If it keeps happening, \
            tell the hub's operator.</p></div>", esc(&who(&v)), esc(&local_day(v.at)))),
    }
    if let InForce::Damaged(v) = current_brief(state, file.as_ref()) {
        html.push_str(&format!("<div class=\"pending\"><p><strong>The assistant's brief is damaged.</strong> The version \
            from {} is missing from the hub's file, or doesn't match its record, so assistants are given the starting \
            brief with a warning. Ask your assistant to send the brief again.</p></div>", esc(&local_day(v.at))));
    }
    // Each waiting proposal is acted on by its own id, so Publish publishes exactly what Preview showed.
    for p in state.chapter.open_proposals() {
        let m = state.chapter.maintainers.get(&p.maintainer_id);
        let label = m.map(|m| m.label.clone()).unwrap_or_default();
        let stopped = if m.is_some_and(|m| m.revoked.is_some()) { " That assistant has since been stopped." } else { "" };
        let pid = esc(&p.proposal_id);
        let whose = if m.is_some_and(|m| m.role == PAGE_AGENT) {
            format!("The chapter's assistant, asked by {},", first_name(&name_by_id(state, book, &p.by)))
        } else {
            format!("{}'s assistant ({})", first_name(&name_by_id(state, book, &p.by)), label)
        };
        html.push_str(&format!(
            "<div class=\"pending\"><p><strong>{} proposed a new {}</strong> on {}. \
             The chapter's rules ask a co-lead to publish it.{stopped}</p>\
             <p><a href=\"/h/{tok}/proposals/{pid}\">Look at it first</a></p>\
             <form method=\"post\" action=\"/h/{tok}/proposals/{pid}/publish\"><button>Publish it</button></form>\
             <form method=\"post\" action=\"/h/{tok}/proposals/{pid}/discard\"><button class=\"secondary\">Discard it</button></form></div>",
            esc(&whose),
            if p.part == PagePart::Page { "front page" } else { "brief" }, esc(&local_day(p.at))));
    }
    if let (Some(words), Some(v)) = (undo_words(state), state.chapter.current(PagePart::Page)) {
        html.push_str(&format!("<form method=\"post\" action=\"/h/{tok}/page/undo/{}\" class=\"row\">\
            <span class=\"muted\">Undo goes {}.</span><button class=\"secondary\">Undo the last change</button></form>",
            v.index, esc(&words)));
    }
    html.push_str(&agent_section(s, state, book, token).await);
    let live: Vec<&Maintainer> = state.chapter.maintainers.values()
        .filter(|m| m.revoked.is_none() && m.expires_at > Utc::now()).collect();
    html.push_str("<h3>Or hand it to your own AI assistant</h3>\
        <p>Hand the page to your own assistant: Claude, ChatGPT, or any that can read a web page. It gets a private \
        link holding its instructions, the chapter's brief, the rules it works under, and what the page says now. \
        Tell it what to say; it writes the page. It acts for you: each change is recorded under your name, and any \
        co-lead can undo it or stop it.</p>");
    for m in &live {
        let lead = first_name(&name_by_id(state, book, &m.appointed_by));
        let mine = state.invites.canonical_id(&m.appointed_by) == me && m.role == PAGE_MAINTAINER;
        let link = if mine {
            link_base().map(|b| format!("<details><summary>Its link</summary><pre>{}</pre></details>",
                esc(&maintainer_url(state, &b, key, m)))).unwrap_or_default()
        } else { String::new() };
        html.push_str(&format!("<form method=\"post\" action=\"/h/{tok}/maintainers/{}/stop\" class=\"row\">\
            <span>{} <span class=\"muted\">({}'s, until {})</span></span><button class=\"secondary\">Stop it</button></form>{}",
            esc(&m.maintainer_id), esc(&m.label), esc(&lead), esc(&local_day(m.expires_at)), link));
    }
    html.push_str(&format!("<form method=\"post\" action=\"/h/{tok}/maintainers/add\" class=\"stack\">\
        <label>What do you call your assistant?<input name=\"label\" required maxlength=\"40\" placeholder=\"Claude\"></label>\
        <button>Give my assistant the page</button></form>"));
    let probe = HubEvent::ChapterPageSet { part: PagePart::Page, sha256: format!("sha256:{}", "0".repeat(64)),
        by: me.to_string(), via: PageVia::Maintainer, maintainer_id: live.first().map(|m| m.maintainer_id.clone()),
        link_digest: None, proposal_id: None, undo: false };
    let rule = match law_says(s, PAGE_MAINTAINER, &probe).await {
        Ok(LawSays::Allow) => "an assistant's change goes live at once",
        Ok(LawSays::Escalate(_)) => "an assistant's change waits here until a co-lead publishes it",
        Ok(LawSays::Deny(_)) => "assistants may not change the page",
        Err(_) => "unknown",
    };
    html.push_str(&format!("<p class=\"muted\">The chapter's rules today: {rule}. \
        <a href=\"/about-this-hub\">How this is run</a>.</p></section>"));
    html
}

/// The lead's controls share one shape: verify the page link, take the lock, act, say what happened.
async fn lead_act<F, Fut>(s: RestState, token: String, f: F) -> axum::response::Response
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
        Ok(html) => link_page_response(StatusCode::OK, "Front page",
            &format!("{html}<p><a href=\"/h/{}\">Back to your chapter page</a></p>", esc(&claim.token))),
        Err(e) => api_error_page(&claim.token, e),
    }
}

/// `POST /h/:token/maintainers/add` — a chapter lead appoints their assistant as page maintainer.
///
/// surface: chapter_maintainer_appoint   act: chapter_maintainer_appointed
/// S: medium/reversible [delegates page edits to an AI for the law's maintainer_link lifetime, 30 days by default; any co-lead stops it]
/// R: pass [home link; chapter lead re-checked under COMMITMENT_LOCK]   W: pass [ledger names the lead]
/// O: pass [law decides before witnessing]   A: pass   V: n/a
/// verdict: PASS
pub(crate) async fn home_maintainer_add(
    State(s): State<RestState>, Path(token): Path<String>,
    axum::extract::Form(form): axum::extract::Form<std::collections::HashMap<String, String>>,
) -> axum::response::Response {
    lead_act(s, token, |s, me, digest| async move {
        let label = form_field(&form, "label");
        let id = appoint_maintainer(&s, &me, &label, Some(digest)).await?;
        let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
        let key = link_key_or_create(&s.paths.root).map_err(ApiError::internal)?;
        let m = state.chapter.maintainers.get(&id).cloned().ok_or_else(|| ApiError::internal(anyhow::anyhow!("appointment not projected")))?;
        let Some(base) = link_base() else {
            return Ok("<h1>Appointed</h1><p>The hub has no public address yet, so there's no link to give. Ask the operator to set it.</p>".into());
        };
        let url = maintainer_url(&state, &base, &key, &m);
        Ok(format!("<h1>{} keeps the front page now</h1>\
            <p>Copy this into a conversation with {}. It's a private link: whoever has it can change the page in your name, \
            so give it only to your own assistant. It works until {} (the chapter's rules give an appointment {}), and any co-lead can stop it sooner.</p>\
            <pre>You're the page maintainer for {} (the chapter's public front page). Read your instructions, \
            the chapter's brief and the page as it is now at:\n{}\nThen ask me what the page should say, \
            and fill in the brief's chapter facts with me.</pre>",
            esc(&m.label), esc(&m.label), esc(&m.expires_at.format("%Y-%m-%d %H:%M UTC").to_string()),
            esc(&link_rules(&s).await.of(LinkKind::MaintainerLink).spoken()),
            esc(&s.hub_name), esc(&url)))
    }).await
}

/// `POST /h/:token/maintainers/:id/stop` — any chapter lead stops an assistant.
pub(crate) async fn home_maintainer_stop(
    State(s): State<RestState>, Path((token, maintainer_id)): Path<(String, String)>,
) -> axum::response::Response {
    lead_act(s, token, |s, me, digest| async move {
        stop_maintainer(&s, &me, &maintainer_id, Some(digest)).await?;
        let waiting = {
            let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
            state.chapter.open_proposals().iter().filter(|p| p.maintainer_id == maintainer_id).count()
        };
        let left = match waiting {
            0 => String::new(),
            1 => " It left one change waiting. That's still on your chapter page, to publish or discard.".into(),
            n => format!(" It left {n} changes waiting. They're still on your chapter page, to publish or discard."),
        };
        Ok(format!("<h1>Stopped</h1><p>That assistant's link no longer works. The page stays as it is.{left}</p>"))
    }).await
}

/// `POST /h/:token/proposals/:proposal_id/publish` — a chapter lead publishes an assistant's
/// waiting change: exactly the proposal named, or nothing.
///
/// surface: chapter_proposal_publish   act: chapter_page_set (with proposal_id)
/// S: low/reversible [public content; undo walks it back]
/// R: pass [home link; chapter lead re-checked under COMMITMENT_LOCK]
/// W: pass [the ledger names the publishing lead, the assistant credited, and the proposal]
/// O: pass [the law decides before witnessing; a closed or replaced proposal is refused]
/// A: pass [the proposal's words are checked against its digest before publishing]   V: n/a
/// verdict: PASS
pub(crate) async fn home_proposal_publish(
    State(s): State<RestState>, Path((token, proposal_id)): Path<(String, String)>,
) -> axum::response::Response {
    lead_act(s, token, |s, me, digest| async move {
        publish_proposal(&s, &me, &proposal_id, Some(digest)).await?;
        Ok("<h1>Published</h1><p><a href=\"/\">See the front page</a>.</p>".into())
    }).await
}

/// `POST /h/:token/proposals/:proposal_id/discard` — a chapter lead turns down an assistant's
/// waiting change. Recorded; the page stays as it was.
///
/// surface: chapter_proposal_discard   act: chapter_page_discarded
/// S: low [nothing in force changes]   R: pass [home link; chapter lead re-checked under lock]
/// W: pass [the ledger names the lead]   O: pass [law decides before witnessing]   A: pass   V: n/a
/// verdict: PASS
pub(crate) async fn home_proposal_discard(
    State(s): State<RestState>, Path((token, proposal_id)): Path<(String, String)>,
) -> axum::response::Response {
    lead_act(s, token, |s, me, digest| async move {
        discard_proposal(&s, &me, &proposal_id, Some(digest)).await?;
        Ok("<h1>Discarded</h1><p>The page stays as it was.</p>".into())
    }).await
}

/// `POST /h/:token/page/undo/:index` — a chapter lead takes the page back one version, or to
/// the placeholders if it's the first. `index` is the version in force when the button was
/// shown: if the page has changed since, nothing happens.
///
/// surface: chapter_page_undo   act: chapter_page_set (undo)
/// S: low/reversible [the undone version stays on file; republishing brings it back]
/// R: pass [home link; chapter lead re-checked under lock]   W: pass [the ledger names the lead]
/// O: pass [law decides; the ledger refuses an undo that names anywhere but one version back]
/// A: pass [the target's words are checked against its digest first]   V: n/a
/// verdict: PASS
pub(crate) async fn home_page_undo(
    State(s): State<RestState>, Path((token, index)): Path<(String, String)>,
) -> axum::response::Response {
    // Parsed here rather than by the extractor, so a bad index gets the lead's own error page
    // (and the route sweep drives this route past its extractors).
    lead_act(s, token, |s, me, digest| async move {
        let index: u64 = index.parse().map_err(|_| ApiError::not_found("no such version"))?;
        let words = undo_page(&s, &me, Some(index), Some(digest)).await?;
        Ok(format!("<h1>Undone</h1><p>The front page went {}. <a href=\"/\">See it</a>.</p>", esc(&words)))
    }).await
}

/// `GET /h/:token/proposals/:proposal_id` — a chapter lead looks at one waiting proposal: the
/// page as visitors would see it, or the brief as text. Exactly the content that proposal's
/// Publish button publishes.
pub(crate) async fn home_proposal_view(
    State(s): State<RestState>, Path((token, proposal_id)): Path<(String, String)>,
) -> axum::response::Response {
    use axum::response::IntoResponse;
    let claim = match verified_home(&s, &token).await {
        Ok(c) => c,
        Err(page) => return page,
    };
    let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
    let me = state.invites.canonical_id(&claim.party_id);
    if !is_chapter_lead(&state, &me) {
        return api_error_page(&claim.token, ApiError { status: StatusCode::FORBIDDEN, message: "only a chapter lead can look at this".into() });
    }
    let p = match open_proposal(&state, &proposal_id) {
        Ok(p) => p,
        Err(e) => return api_error_page(&claim.token, e),
    };
    let file = read_page_file(&s.paths.root);
    let missing = || api_error_page(&claim.token, ApiError { status: StatusCode::CONFLICT,
        message: "the proposal's words are missing from the hub's file. Discard it and ask the assistant to send it again.".into() });
    match p.part {
        PagePart::Page => {
            let Some(page) = verified_page(file.as_ref(), &p.sha256) else { return missing() };
            let html = render_front_page(&s.hub_name, Some(&page), &committee_lines(&state), None, true);
            (StatusCode::OK, [(axum::http::header::CACHE_CONTROL, "no-store"), (axum::http::header::REFERRER_POLICY, "no-referrer"),
                (axum::http::header::CONTENT_SECURITY_POLICY, crate::rest::PUBLIC_PAGE_CSP)], axum::response::Html(html)).into_response()
        }
        PagePart::Brief => {
            let Some(brief) = verified_brief(file.as_ref(), &p.sha256) else { return missing() };
            let (tok, pid) = (esc(&claim.token), esc(&p.proposal_id));
            link_page_response(StatusCode::OK, "A proposed brief", &format!(
                "<h1>A proposed brief</h1><p class=\"muted\">Not in force yet. This is exactly what Publish puts in force.</p>\
                 <pre>{}</pre>\
                 <form method=\"post\" action=\"/h/{tok}/proposals/{pid}/publish\"><button>Publish it</button></form>\
                 <form method=\"post\" action=\"/h/{tok}/proposals/{pid}/discard\"><button class=\"secondary\">Discard it</button></form>\
                 <p><a href=\"/h/{tok}\">Back to your chapter page</a></p>", esc(&brief)))
        }
    }
}

// ---------------------------------------------------------------------------------------------
// The public front page: `/`
// ---------------------------------------------------------------------------------------------

pub(super) fn committee_lines(state: &HubState) -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = state.chapter.live_committees()
        .filter(|k| !k.inbox)
        .map(|k| (k.name.clone(), k.purpose.clone())).collect();
    v.sort_by_key(|(n, _)| n.to_lowercase());
    v
}

/// The chapter's front page, when this hub runs a chapter: a committee answers its address.
/// `None` means it doesn't, and `/` stays the hub's own page.
pub(crate) async fn chapter_front_page(s: &RestState) -> Option<axum::response::Response> {
    use axum::response::IntoResponse;
    let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
    state.chapter.inbox()?;
    let file = read_page_file(&s.paths.root);
    // The front page is a client of the contract: it renders what `GET /app/v1/chapter` gives a
    // visitor (PRD_CHAPTER_LEADS_ASKS §3.1), so any other front end can show the same chapter.
    let look = FrontLook::now();
    let view = chapter_view(&s.hub_name, &state, &ContactBook::default(), &current_page(&state, file.as_ref()),
        &load_front(&s.paths.root).unwrap_or_default(), &Viewer::Visitor, look.today, Utc::now());
    let html = match view.page {
        PageState::Published => render_front_page_as(&s.hub_name, Some(&view.page_content()), &view.committee_lines(),
            view.updated_at.zip(view.updated_by.map(UpdatedBy::via)), false, look),
        PageState::NotPublished => render_unpublished(&s.hub_name, &view.committee_lines(), look),
        // Not the placeholders: those tell co-leads nothing was ever published, which isn't so.
        PageState::BeingUpdated => render_being_updated(&s.hub_name, &view.committee_lines()),
    };
    Some((StatusCode::OK, [(axum::http::header::CACHE_CONTROL, "no-cache")], axum::response::Html(html)).into_response())
}

/// `/about-this-hub` when this hub runs a chapter: what the tool is, in plain words, for a
/// chapter member who followed the front page's footer (issue 1021). `None` means it doesn't,
/// and the hub's protocol page answers instead. That page stays reachable for technical readers
/// at `/about-this-hub/technical`, linked from here.
pub(crate) async fn chapter_about_page(s: &RestState) -> Option<axum::response::Response> {
    use axum::response::IntoResponse;
    let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
    state.chapter.inbox()?;
    let file = read_page_file(&s.paths.root);
    let page = match current_page(&state, file.as_ref()) { InForce::Live(p, _) => Some(p), _ => None };
    let html = render_about(&s.hub_name, page.as_ref());
    Some((StatusCode::OK, [(axum::http::header::CACHE_CONTROL, "no-cache")], axum::response::Html(html)).into_response())
}

/// The chapter's "About this site", rendered. Pure. No protocol words: a chapter member joins by
/// a co-lead's link and never installs anything, so nothing here asks them to. The ways in are
/// the chapter's own, from its published page, falling back to the chapter page.
pub(crate) fn render_about(hub_name: &str, page: Option<&PageContent>) -> String {
    let empty = PageContent::default();
    let p = page.unwrap_or(&empty);
    let luma = luma_link(p);
    let contact = contact_of(p);
    let mut h = page_top(hub_name);
    h.push_str(&format!("<main class=\"wrap\"><div class=\"sections\">\
        <section class=\"flyer tl\" aria-labelledby=\"ab\"><h1 id=\"ab\">About this site</h1>\
        <p>This is {}'s own tool. The co-leads use it to keep this page, the chapter's teams and \
        who is on them, and who backs up whom, so nothing depends on one person.</p>\
        <p>It keeps a record of who did what. Every change to the page or the teams is written \
        down with who made it and when, so anyone running the chapter can see how things got \
        the way they are.</p>\
        <p><b>Who runs it:</b> the chapter's co-leads. Members don't need an account or an app. \
        When there's something for you to do, a co-lead sends you a link.</p></section>",
        esc(hub_name)));
    h.push_str(&get_involved(p, luma));
    h.push_str(&contact_sheet(&contact));
    h.push_str("<p class=\"sub\">For technical readers: <a href=\"/about-this-hub/technical\">how this hub \
        works</a>.</p></div></main>");
    h.push_str(&page_foot("Kept by the chapter's co-leads.", luma, &p.links));
    front_document(hub_name, &format!("About {hub_name}'s site"), &h)
}

/// `/about-this-hub/technical` when this hub runs a chapter: the hub's protocol page, its facts
/// as `admin::landing_page` reads them and unchanged, in the front page's look. `None` means it
/// doesn't, and the protocol page keeps its own look.
pub(crate) async fn chapter_technical_page(s: &RestState, facts: &str) -> Option<axum::response::Response> {
    use axum::response::IntoResponse;
    let state = { let ledger = s.ledger.lock().await; s.projected(&ledger) };
    state.chapter.inbox()?;
    let html = render_technical(&s.hub_name, &s.hub_id.to_string(), facts);
    Some((StatusCode::OK, [(axum::http::header::CACHE_CONTROL, "no-cache")], axum::response::Html(html)).into_response())
}

/// The technical page, rendered. Pure. `facts` is already-escaped HTML from the protocol page.
pub(crate) fn render_technical(hub_name: &str, hub_id: &str, facts: &str) -> String {
    let mut h = page_top(hub_name);
    h.push_str(&format!("<main class=\"wrap\"><div class=\"sections\">\
        <section class=\"flyer tl tech\" aria-labelledby=\"tech\"><h1 id=\"tech\" class=\"vh\">How {} works</h1>{facts}</section>\
        <p class=\"sub\">In plain words: <a href=\"/about-this-hub\">about this site</a>.</p></div></main>", esc(hub_name)));
    h.push_str(&format!("<footer class=\"wrap foot\"><span>Web4 hub</span><a href=\"/about-this-hub\">About this hub</a>\
        <a href=\"/.well-known/web4-hub.json\">Descriptor</a><a href=\"/v1/hubs/{}/law\">Law</a></footer>", esc(hub_id)));
    front_document_with(hub_name, &format!("How {hub_name}'s hub works"), PAGES_CSS, &h)
}

// The design: "Pole Flyer". A utility pole on a Portland corner, covered in two-ink
// screen-printed flyers (AIC orange and fir teal). Spec: the Portland chapter's design handoff;
// stylesheet and the four bridge prints in `front_assets/`. No script, no request beyond the
// page: art is inline SVG and CSS, fonts are the reader's own.

const FRONT_CSS: &str = include_str!("front_assets/front.css");

/// The hero prints: side elevations of four Portland bridges, two inks. One is inlined per
/// render, chosen at random, so the page changes without any script.
const BRIDGES: [&str; 4] = [
    include_str!("front_assets/bridge-st-johns.svg"),
    include_str!("front_assets/bridge-tilikum.svg"),
    include_str!("front_assets/bridge-hawthorne.svg"),
    include_str!("front_assets/bridge-fremont.svg"),
];

/// The chapter's page on the global AI Collective site: the top-bar link, and where "follow"
/// goes when the page lists no Luma calendar.
const CHAPTER_PAGE: &str = "https://www.aicollective.com/chapters/portland";

/// Which bridge, and what day it is, for one render. Tests fix both.
#[derive(Clone, Copy, Debug)]
pub(crate) struct FrontLook {
    pub bridge: usize,
    pub today: chrono::NaiveDate,
}

impl FrontLook {
    fn now() -> Self {
        FrontLook { bridge: rand::random::<usize>() % BRIDGES.len(),
            today: Utc::now().with_timezone(&super::chapter_offset()).date_naive() }
    }
}

fn is_luma(url: &str) -> bool {
    let host = url.trim().trim_start_matches("https://").split(['/', '?', '#']).next().unwrap_or("").to_ascii_lowercase();
    host == "lu.ma" || host == "luma.com" || host.ends_with(".luma.com")
}

/// The chapter's Luma calendar: a link labelled or pointing there.
fn luma_link(p: &PageContent) -> Option<&str> {
    p.links.iter().map(|l| l.url.as_str())
        .chain(p.ways_in.iter().map(|w| w.link.as_str()))
        .find(|u| cp::is_https(u) && is_luma(u))
}

/// Percent-encoding for a query value.
fn q(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn ext(url: &str) -> String {
    format!("href=\"{}\" rel=\"noopener nofollow\"", esc(url))
}

/// "AI Collective Portland" → ("AI Collective", "Portland"); otherwise the name alone.
/// Text only: the AI Collective's logo is its trademark and isn't carried in this repository.
fn name_tag(hub_name: &str) -> String {
    match hub_name.strip_prefix("AI Collective ").filter(|r| !r.trim().is_empty()) {
        Some(city) => format!("<a class=\"mark\" href=\"/\"><span>AI Collective</span><b>{}</b></a>", esc(city.trim())),
        None => format!("<a class=\"mark\" href=\"/\"><b>{}</b></a>", esc(hub_name)),
    }
}

fn page_top(hub_name: &str) -> String {
    format!("<header class=\"wrap top\">{}<a class=\"parent\" {}>Chapter page</a></header>", name_tag(hub_name), ext(CHAPTER_PAGE))
}

/// A headline in two lines when it has two parts: "Portland's AI people, | one room at a time."
fn headline_html(h: &str) -> String {
    let h = h.trim();
    let split = h.find(". ").map(|i| i + 1)
        .filter(|i| !h[*i..].trim().is_empty())
        .or_else(|| h.rfind(", ").map(|i| i + 1).filter(|i| h[*i..].split_whitespace().count() >= 2));
    match split {
        Some(i) => format!("{} <em>{}</em>", esc(h[..i].trim()), esc(h[i..].trim())),
        None => esc(h),
    }
}

/// The story, as (the "why people come" line, the intro paragraphs). The first paragraph is the
/// why line when there's more than one and it's short.
fn story_parts(story: &str) -> (Option<String>, Vec<String>) {
    let mut paras: Vec<String> = story.split("\n\n").map(|x| x.trim().replace('\n', " "))
        .filter(|x| !x.is_empty()).collect();
    if paras.len() >= 2 && paras[0].chars().count() <= 140 {
        let why = paras.remove(0);
        (Some(why), paras)
    } else {
        (None, paras)
    }
}

/// A Google Calendar "add event" link, in UTC from the chapter's offset.
fn calendar_link(e: &cp::PageEvent, w: &front_text::When) -> Option<String> {
    use chrono::TimeZone;
    let off = super::chapter_offset();
    let dates = match w.start {
        Some(st) => {
            let start = off.from_local_datetime(&w.date.and_time(st)).single()?.with_timezone(&Utc);
            let mut end = match w.end {
                Some(en) => off.from_local_datetime(&w.date.and_time(en)).single()?.with_timezone(&Utc),
                None => start + chrono::Duration::hours(2),
            };
            if end <= start { end += chrono::Duration::days(1); }
            format!("{}/{}", start.format("%Y%m%dT%H%M%SZ"), end.format("%Y%m%dT%H%M%SZ"))
        }
        None => format!("{}/{}", w.date.format("%Y%m%d"), (w.date + chrono::Duration::days(1)).format("%Y%m%d")),
    };
    let mut url = format!("https://calendar.google.com/calendar/render?action=TEMPLATE&text={}&dates={}", q(&e.title), dates);
    if !e.place.trim().is_empty() { url.push_str(&format!("&location={}", q(e.place.trim()))); }
    if cp::is_https(&e.link) { url.push_str(&format!("&details={}", q(e.link.trim()))); }
    Some(url)
}

fn directions_link(place: &str) -> String {
    format!("https://www.google.com/maps/search/?api=1&query={}", q(place.trim()))
}

/// The when and where rows of an event: a stamp and a chip when the text reads, the text as
/// written when it doesn't.
fn when_where_rows(e: &cp::PageEvent, w: Option<&front_text::When>, today: chrono::NaiveDate) -> String {
    let mut rows = String::new();
    match w {
        Some(w) => {
            let (mon, day, wd) = w.stamp();
            let tw = w.time_words();
            rows.push_str(&format!("<p class=\"row\"><span class=\"datestamp\" aria-hidden=\"true\"><small>{mon}</small>{day}<small>{wd}</small></span>\
                <span><strong><time datetime=\"{}\">{}</time></strong>{}</span></p>", w.machine(), esc(&w.day_words(today)), esc(&tw)));
        }
        None if !e.when.trim().is_empty() => rows.push_str(&format!("<p class=\"rawt\"><b>When</b> {}</p>", esc(e.when.trim()))),
        None => {}
    }
    match front_text::parse_where(&e.place) {
        Some(wh) => rows.push_str(&format!("<p class=\"row\"><abbr class=\"quad\" title=\"{}\">{}</abbr><span><strong>{}</strong>{}</span></p>",
            wh.quad.name(), wh.quad.code(), esc(&wh.place), esc(&wh.detail))),
        None if !e.place.trim().is_empty() => rows.push_str(&format!("<p class=\"rawt\"><b>Where</b> {}</p>", esc(e.place.trim()))),
        None => {}
    }
    if rows.is_empty() { rows } else { format!("<div class=\"rows\">{rows}</div>") }
}

fn tabs(label: &str, list: &[(String, &str)]) -> String {
    if list.is_empty() {
        return String::new();
    }
    let n = match list.len() { 1 => " n1", 2 => " n2", _ => "" };
    let mut h = format!("<nav class=\"tabs{n}\" aria-label=\"{}\">", esc(label));
    for (url, text) in list {
        h.push_str(&format!("<a class=\"tab\" {}>{}</a>", ext(url), esc(text)));
    }
    h.push_str("</nav>");
    h
}

/// The Next up flyer.
fn next_up(p: &PageContent, luma: Option<&str>, today: chrono::NaiveDate) -> String {
    let mut h = String::from("<article class=\"flyer nextf tr\" aria-labelledby=\"nx\"><h2 class=\"label\" id=\"nx\">Next up</h2>");
    let Some((e, more)) = p.next.split_first() else {
        let (line, follow, url) = match luma {
            Some(u) => ("Follow us on Luma and you'll hear the day it's posted.", "Follow us on Luma", u),
            None => ("Follow the chapter and you'll hear the day it's posted.", "Follow the chapter", CHAPTER_PAGE),
        };
        h.push_str(&format!("<div class=\"soon\"><p class=\"big\">Next event coming soon.</p><p>{line}</p>{}</div></article>",
            tabs("Follow", &[(url.to_string(), follow)])));
        return h;
    };
    let w = front_text::parse_when(&e.when, today, front_text::Toward::Ahead);
    h.push_str(&format!("<h3>{}</h3>", esc(&e.title)));
    h.push_str(&when_where_rows(e, w.as_ref(), today));
    if !e.note.trim().is_empty() {
        h.push_str(&format!("<p class=\"note\">{}</p>", esc(e.note.trim())));
    }
    if !more.is_empty() {
        h.push_str("<ul class=\"then\">");
        for m in more {
            let mw = front_text::parse_when(&m.when, today, front_text::Toward::Ahead);
            let meta: Vec<String> = [mw.map(|x| { let t = x.time_words(); if t.is_empty() { x.short_day() } else { format!("{}, {t}", x.short_day()) } })
                    .unwrap_or_else(|| m.when.trim().to_string()), m.place.trim().to_string()]
                .into_iter().filter(|x| !x.is_empty()).collect();
            h.push_str(&format!("<li><b>{}</b>{}{}</li>", esc(&m.title),
                if meta.is_empty() { String::new() } else { format!("<span class=\"meta\">{}</span>", esc(&meta.join(" · "))) },
                if cp::is_https(&m.link) { format!("<a {}>RSVP</a>", ext(&m.link)) } else { String::new() }));
        }
        h.push_str("</ul>");
    }
    let mut t: Vec<(String, &str)> = Vec::new();
    if cp::is_https(&e.link) { t.push((e.link.trim().to_string(), "RSVP")); }
    if let Some(c) = w.as_ref().and_then(|w| calendar_link(e, w)) { t.push((c, "Add to calendar")); }
    if !e.place.trim().is_empty() { t.push((directions_link(&e.place), "Directions")); }
    h.push_str(&tabs(&e.title, &t));
    h.push_str("</article>");
    h
}

/// The Lately flyer: recent events, with turnout drawn to scale when the notes give numbers.
fn lately(p: &PageContent, luma: Option<&str>, today: chrono::NaiveDate) -> String {
    let mut h = String::from("<section class=\"flyer tr\" aria-labelledby=\"lt\"><h2 class=\"label\" id=\"lt\">Lately</h2>");
    if p.recent.is_empty() {
        let (line, url) = match luma {
            Some(u) => ("Past events and who came are on Luma.", u),
            None => ("Past events and who came are on the chapter page.", CHAPTER_PAGE),
        };
        h.push_str(&format!("<p class=\"empty-note\">{line} <a {}>See past events</a></p>{RECAPS_LINK}</section>", ext(url)));
        return h;
    }
    let counts: Vec<Option<u32>> = p.recent.iter().map(|e| front_text::parse_turnout(&e.note)).collect();
    let most = counts.iter().flatten().copied().max().unwrap_or(1).max(1);
    h.push_str("<ol class=\"log\">");
    for (e, n) in p.recent.iter().zip(&counts) {
        let w = front_text::parse_when(&e.when, today, front_text::Toward::Behind);
        let meta: Vec<String> = [w.map(|x| x.short_day()).unwrap_or_else(|| e.when.trim().to_string()), e.place.trim().to_string()]
            .into_iter().filter(|x| !x.is_empty()).collect();
        h.push_str(&format!("<li><b>{}</b>", esc(&e.title)));
        if !meta.is_empty() {
            let m = esc(&meta.join(" · "));
            h.push_str(&match w {
                Some(w) => format!("<span class=\"meta\"><time datetime=\"{}\">{m}</time></span>", w.date.format("%Y-%m-%d")),
                None => format!("<span class=\"meta\">{m}</span>"),
            });
        }
        if !e.note.trim().is_empty() {
            match n {
                Some(n) => h.push_str(&format!("<span class=\"turn\"><i class=\"bar\" aria-hidden=\"true\" style=\"--w:{}%\"></i><span>{}</span></span>",
                    (u64::from(*n) * 100 / u64::from(most)).max(4), esc(e.note.trim()))),
                None => h.push_str(&format!("<span class=\"meta\">{}</span>", esc(e.note.trim()))),
            }
        }
        if cp::is_https(&e.link) {
            h.push_str(&format!("<a {}>See it</a>", ext(&e.link)));
        }
        h.push_str("</li>");
    }
    h.push_str("</ol>");
    h.push_str(RECAPS_LINK);
    h.push_str("</section>");
    h
}

/// Where a "write to us" goes: an email address, or an https link.
enum Contact<'a> { Email(&'a str), Link(&'a str), None }

fn contact_of(p: &PageContent) -> Contact<'_> {
    let c = p.contact.trim();
    if c.is_empty() { Contact::None } else if cp::is_https(c) { Contact::Link(c) } else { Contact::Email(c) }
}

fn mailto(addr: &str, subject: &str) -> String {
    format!("mailto:{addr}?subject={}", q(subject))
}

/// The chapter's history, written up by the people who ran each event (`/recaps`).
const RECAPS_LINK: &str = "<p class=\"empty-note\"><a href=\"/recaps\">What we've done</a></p>";

/// The way in every chapter has: hear from it. The form is the hub's own (`/join`); nothing is
/// kept until the address confirms (PRD_CHAPTER_LEADS_ASKS §4.4).
const JOIN_WAY: &str = "<li><b>Hear from us</b><span>Upcoming events and what happened, by email.</span><a href=\"/join\">Join the list</a></li>";

/// The Get involved flyer.
fn get_involved(p: &PageContent, luma: Option<&str>) -> String {
    let mut h = String::from("<section class=\"flyer tl\" aria-labelledby=\"gi\"><h2 class=\"label\" id=\"gi\">Get involved</h2><ul class=\"ways\">");
    if p.ways_in.is_empty() {
        let (url, text) = luma.map_or((CHAPTER_PAGE, "Chapter page"), |u| (u, "Follow on Luma"));
        h.push_str(&format!("<li><b>Come to an event</b><a {}>{text}</a></li>{JOIN_WAY}</ul></section>", ext(url)));
        return h;
    }
    for w in &p.ways_in {
        let action = if cp::is_https(&w.link) {
            format!("<a {}>{}</a>", ext(&w.link), if is_luma(&w.link) { "On Luma" } else { "More" })
        } else {
            match contact_of(p) {
                Contact::Email(a) => format!("<a href=\"{}\">Write us</a>", esc(&mailto(a, &w.title))),
                Contact::Link(u) => format!("<a {}>Write us</a>", ext(u)),
                Contact::None => String::new(),
            }
        };
        h.push_str(&format!("<li><b>{}</b>{}{action}</li>", esc(&w.title),
            if w.text.is_empty() { String::new() } else { format!("<span>{}</span>", esc(&w.text)) }));
    }
    h.push_str(JOIN_WAY);
    h.push_str("</ul></section>");
    h
}

fn count_words(n: usize) -> String {
    ["No", "One", "Two", "Three", "Four", "Five", "Six", "Seven", "Eight", "Nine", "Ten", "Eleven", "Twelve"]
        .get(n).map_or_else(|| n.to_string(), |w| w.to_string())
}

/// Help run it: one flyer per committee, by name and purpose only, never a person.
fn help_run_it(committees: &[(String, String)], contact: &Contact, with_purpose: bool) -> String {
    if committees.is_empty() {
        return String::new();
    }
    const TILT: [&str; 6] = [" tl", " tr", "", " tr", "", " tl"];
    let n = committees.len();
    let mut h = format!("<section aria-labelledby=\"hr\"><h2 class=\"sechead\" id=\"hr\">Help run it</h2><p class=\"sub\">{} {} the chapter going.{}</p><ul class=\"cms\">",
        count_words(n), if n == 1 { "committee keeps" } else { "committees keep" },
        if matches!(contact, Contact::None) { "" } else { " Tear a tab and a co-lead writes back." });
    for (i, (name, purpose)) in committees.iter().enumerate() {
        let tab = match contact {
            Contact::Email(a) => format!("<a href=\"{}\">Raise your hand</a>", esc(&mailto(a, &format!("Raise my hand: {name}")))),
            Contact::Link(u) => format!("<a {}>Raise your hand</a>", ext(u)),
            Contact::None => String::new(),
        };
        h.push_str(&format!("<li class=\"flyer cm k{}{}{}\"><span class=\"ink\" aria-hidden=\"true\"></span><h3>{}</h3>{}{tab}</li>",
            i % 6 + 1, TILT[i % 6], if tab.is_empty() { " nolink" } else { "" }, esc(name),
            if with_purpose && !purpose.trim().is_empty() { format!("<p>{}</p>", esc(purpose.trim())) } else { String::new() }));
    }
    h.push_str("</ul></section>");
    h
}

fn contact_sheet(contact: &Contact) -> String {
    let line = match contact {
        Contact::Email(a) => format!("Write to <a href=\"mailto:{}\">{}</a>", esc(a), esc(a)),
        Contact::Link(u) => format!("<a {}>Get in touch</a>", ext(u)),
        Contact::None => return String::new(),
    };
    format!("<section class=\"ask\" aria-labelledby=\"ak\"><h2 id=\"ak\">Got a venue, a speaker, a question?</h2><p>{line}</p></section>")
}

fn page_foot(kept: &str, luma: Option<&str>, links: &[cp::PageLink]) -> String {
    let mut h = format!("<footer class=\"wrap foot\"><span>{}</span><a href=\"/about-this-hub\">About this hub</a>", esc(kept));
    if let Some(u) = luma {
        h.push_str(&format!("<a {}>Events on Luma</a>", ext(u)));
    }
    for l in links.iter().filter(|l| cp::is_https(&l.url) && !is_luma(&l.url)) {
        h.push_str(&format!("<a {}>{}</a>", ext(&l.url), esc(&l.label)));
    }
    h.push_str("</footer>");
    h
}

/// Sample content for a chapter that hasn't published its page yet, so the design isn't shown
/// empty. Only for the hub it was written for; every other hub keeps the bare starter page.
/// Labelled on the page as placeholder content, to be removed. It has no upcoming event (no
/// made-up date anyone could turn up for) and no contact (no unconfirmed address).
const SAMPLE_PAGE: &str = include_str!("front_assets/sample-page.json");
const SAMPLE_FOR: &str = "AI Collective Portland";

fn sample_page(hub_name: &str) -> Option<PageContent> {
    if hub_name.trim() != SAMPLE_FOR { return None; }
    serde_json::from_str::<PageContent>(SAMPLE_PAGE).ok().filter(|p| p.validate().is_ok())
}

/// What visitors see before anything is published: the labelled sample where there is one,
/// otherwise the starter page.
pub(crate) fn render_unpublished(hub_name: &str, committees: &[(String, String)], look: FrontLook) -> String {
    match sample_page(hub_name) {
        Some(p) => render_page(hub_name, Some(&p), committees, None, false, true, look),
        None => render_front_page_as(hub_name, None, committees, None, false, look),
    }
}

/// The front page, rendered. Pure: content in, HTML out, every value escaped.
pub(crate) fn render_front_page(hub_name: &str, page: Option<&PageContent>, committees: &[(String, String)],
    updated: Option<(DateTime<Utc>, PageVia)>, preview: bool) -> String
{
    render_front_page_as(hub_name, page, committees, updated, preview, FrontLook::now())
}

/// The front page with the bridge and the day given.
///
/// Before the maintainer writes anything, every slot falls back to something that reads as
/// finished: the poster is just the bridge, Next up says what's coming, and nothing tells a
/// visitor what's missing. The co-leads' instructions live on their own chapter pages.
pub(crate) fn render_front_page_as(hub_name: &str, page: Option<&PageContent>, committees: &[(String, String)],
    updated: Option<(DateTime<Utc>, PageVia)>, preview: bool, look: FrontLook) -> String
{
    render_page(hub_name, page, committees, updated, preview, false, look)
}

fn render_page(hub_name: &str, page: Option<&PageContent>, committees: &[(String, String)],
    updated: Option<(DateTime<Utc>, PageVia)>, preview: bool, sample: bool, look: FrontLook) -> String
{
    let empty = PageContent { show_committees: true, ..Default::default() };
    let p = page.unwrap_or(&empty);
    let luma = luma_link(p);
    let contact = contact_of(p);
    let mut h = String::new();
    if preview {
        h.push_str("<div class=\"preview\">Preview: not published yet</div>");
    }
    if sample {
        h.push_str("<p class=\"sample-note\" role=\"note\"><b>Placeholder content, to be removed.</b> \
            This is sample text until the chapter's co-leads publish their own page.</p>");
    }
    h.push_str(&page_top(hub_name));
    h.push_str("<main class=\"wrap\"><div class=\"lead\">");

    // The hero poster: the headline over a bridge print, or the print alone.
    let (why, intro) = story_parts(&p.story);
    let headline = p.headline.trim();
    if headline.is_empty() {
        h.push_str(&format!("<section class=\"flyer poster bare tl\" aria-labelledby=\"h\"><h1 id=\"h\" class=\"vh\">{}</h1>", esc(hub_name)));
    } else {
        h.push_str(&format!("<section class=\"flyer poster tl\" aria-labelledby=\"h\"><h1 id=\"h\">{}</h1>", headline_html(headline)));
        if let Some(w) = &why {
            h.push_str(&format!("<p class=\"why\"><mark>{}</mark></p>", esc(w)));
        }
    }
    h.push_str(&format!("<figure class=\"printf\">{}</figure></section>", BRIDGES[look.bridge % BRIDGES.len()].trim()));

    h.push_str(&next_up(p, luma, look.today));

    // The member count is the chapter's own figure, as its maintainer wrote it.
    let members = Some(p.members.trim()).filter(|m| !m.is_empty());
    if !intro.is_empty() || members.is_some() {
        h.push_str("<div class=\"about\">");
        for para in &intro {
            h.push_str(&format!("<p class=\"lede\">{}</p>", esc(para)));
        }
        if let Some(m) = members {
            h.push_str(&format!("<p class=\"count\"><b>{}</b> members</p>", esc(m)));
        }
        h.push_str("</div>");
    }
    h.push_str("</div><div class=\"sections\"><div class=\"row2\">");
    h.push_str(&lately(p, luma, look.today));
    h.push_str(&get_involved(p, luma));
    h.push_str("</div>");
    if p.show_committees {
        h.push_str(&help_run_it(committees, &contact, page.is_some()));
    }
    h.push_str(&contact_sheet(&contact));
    h.push_str("</div></main>");

    let kept = match updated {
        Some((at, via)) => format!("Kept by the chapter's co-leads{}. Updated {}.",
            if via == PageVia::Maintainer { " and their assistant" } else { "" }, local_day(at)),
        None if sample => "Placeholder content, to be removed when the chapter's co-leads publish their page.".to_string(),
        None => "Kept by the chapter's co-leads.".to_string(),
    };
    h.push_str(&page_foot(&kept, luma, &p.links));

    let description = if headline.is_empty() { hub_name.to_string() } else { headline.to_string() };
    front_document(hub_name, &description, &h)
}

/// The tab icon: a bridge in the chapter's two inks on its teal. Inlined as a `data:` URL, so
/// it costs no request and needs no route; the public CSP's `img-src 'self' data:` allows it.
const FAVICON: &str = include_str!("front_assets/favicon.svg");

fn favicon_link() -> String {
    format!("<link rel=\"icon\" type=\"image/svg+xml\" href=\"data:image/svg+xml,{}\">", q(FAVICON.trim()))
}

fn front_document(hub_name: &str, description: &str, body: &str) -> String {
    front_document_with(hub_name, description, "", body)
}

fn front_document_with(hub_name: &str, description: &str, more_css: &str, body: &str) -> String {
    format!("<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\">\
        <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\"><meta name=\"color-scheme\" content=\"light dark\">\
        <title>{}</title><meta name=\"description\" content=\"{}\">{}<style>{FRONT_CSS}{more_css}</style></head><body>{body}</body></html>",
        esc(hub_name), esc(description), favicon_link())
}

/// The pages behind the front page (joining, the technical page): the front page's look, plus
/// the forms and the protocol facts.
const PAGES_CSS: &str = include_str!("front_assets/pages.css");

/// `GET /flyer.css`: the front page's look as a file, for the join and preferences pages. They
/// carry a link that acts for a party, so their policy forbids inline style (`KEY_PAGE_CSP`).
pub(crate) async fn flyer_css() -> axum::response::Response {
    use axum::response::IntoResponse;
    ([(axum::http::header::CONTENT_TYPE, "text/css; charset=utf-8")], format!("{FRONT_CSS}{PAGES_CSS}")).into_response()
}

/// `GET /icon.svg`: the tab icon as a file, for pages whose policy allows no `data:` image.
pub(crate) async fn icon_svg() -> axum::response::Response {
    use axum::response::IntoResponse;
    ([(axum::http::header::CONTENT_TYPE, "image/svg+xml")], FAVICON).into_response()
}

/// A join or preferences page in the front page's look: the chapter's name tag, one flyer, a foot. Everything
/// comes from `/flyer.css` and `/icon.svg`, so the page holds no inline style.
pub(crate) fn flyer_page(hub_name: &str, title: &str, body: &str) -> String {
    format!("<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\">\
        <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\"><meta name=\"robots\" content=\"noindex\">\
        <meta name=\"color-scheme\" content=\"light dark\"><title>{}</title>\
        <link rel=\"icon\" type=\"image/svg+xml\" href=\"/icon.svg\"><link rel=\"stylesheet\" href=\"/flyer.css\"></head>\
        <body class=\"narrow\">{}<main class=\"wrap one\"><section class=\"flyer solo\">{body}</section></main>\
        <footer class=\"wrap foot\"><a href=\"/\">Back to the front page</a><a href=\"/about-this-hub\">About this hub</a></footer>\
        </body></html>", esc(title), page_top(hub_name))
}

/// What visitors see while the page in force is damaged: the chapter's name and teams, and no
/// placeholders, which would tell co-leads nothing was ever published.
fn render_being_updated(hub_name: &str, committees: &[(String, String)]) -> String {
    let look = FrontLook::now();
    let mut h = page_top(hub_name);
    h.push_str(&format!("<main class=\"wrap\"><div class=\"lead\"><section class=\"flyer poster tl\" aria-labelledby=\"h\"><h1 id=\"h\">{}</h1>\
        <p class=\"why\"><mark>This page is being updated. Check back soon.</mark></p><figure class=\"printf\">{}</figure></section></div>\
        <div class=\"sections\">{}</div></main>",
        esc(hub_name), BRIDGES[look.bridge % BRIDGES.len()].trim(), help_run_it(committees, &Contact::None, true)));
    h.push_str(&page_foot("Kept by the chapter's co-leads.", None, &[]));
    front_document(hub_name, hub_name, &h)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Issue 1021: a chapter member who clicks "About this hub" reads plain words, not the
    /// protocol page, and is never told to install anything.
    #[test]
    fn the_chapter_about_page_speaks_plainly_and_points_technical_readers_on() {
        for page in [None, sample_page(SAMPLE_FOR)] {
            let h = render_about("AI Collective Portland", page.as_ref());
            assert!(h.contains("About this site"), "{h}");
            assert!(h.contains("Who runs it"), "{h}");
            assert!(h.contains("Get involved"), "{h}");
            assert!(h.contains("href=\"/about-this-hub/technical\""), "{h}");
            for protocol in ["Hestia", "hestia", "connect-hub", "this-host", "Society", "charter", " norms", "Web4"] {
                assert!(!h.contains(protocol), "plain page says {protocol:?}: {h}");
            }
        }
    }

    #[test]
    fn the_chapter_about_page_escapes_the_hub_name() {
        let h = render_about("<script>x</script>", None);
        assert!(!h.contains("<script>x"), "{h}");
    }

    /// The technical page carries the protocol page's facts as given, in the front page's look,
    /// and keeps the old footer's links.
    #[test]
    fn the_technical_page_keeps_every_fact_in_the_front_page_look() {
        let facts = "<div><h2>About this chapter</h2><dl class=\"grid\"><dt>Law</dt><dd><a href=\"/v1/hubs/h1/law\">Read the law</a></dd></dl></div>";
        let h = render_technical("AI Collective Portland", "h1", facts);
        assert!(h.contains(facts), "{h}");
        assert!(h.contains("class=\"mark\"") && h.contains("class=\"flyer tl tech\"") && h.contains("rel=\"icon\""), "{h}");
        assert!(h.contains("href=\"/.well-known/web4-hub.json\"") && h.contains("href=\"/v1/hubs/h1/law\">Law</a>"), "{h}");
        assert!(h.contains("href=\"/about-this-hub\""), "{h}");
        assert!(!h.contains("<script"), "{h}");
        let h = render_technical("<script>x</script>", "<b>", "");
        assert!(!h.contains("<script>x") && !h.contains("/v1/hubs/<b>"), "{h}");
    }
    use crate::rest::channel_e2e_tests::fresh_rest_state;

    async fn contact(s: &RestState, name: &str) -> PartyRef {
        let v = add_contact(s, ContactBody { name: name.into(), address: format!("{}@example.org", name.to_lowercase().replace(' ', ".")) })
            .await.expect("contact");
        PartyRef { party_id: v["party"]["party_id"].as_str().unwrap().into(), kind: PartyKind::Contact }
    }

    async fn committee(s: &RestState, name: &str, purpose: &str, leads: Vec<PartyRef>, members: Vec<PartyRef>, inbox: bool) {
        let _serial = COMMITMENT_LOCK.lock().await;
        chapter_witness(s, HubEvent::CommitteeSet { committee_id: ch::new_id(), name: name.into(), purpose: purpose.into(),
            leads, members, inbox, retired: false, set_by: s.sovereign_lct_id }).await.expect("committee");
    }

    pub(super) fn state_of(s: &RestState) -> HubState {
        let ledger = s.ledger.try_lock().expect("ledger");
        s.projected(&ledger)
    }

    fn example() -> PageContent {
        serde_json::from_str(include_str!("../../../../../examples/chapter/page-maintainer/page.example.json")).unwrap()
    }

    /// A chapter: Natalie and Yemaya lead it, Augustina leads Partnerships.
    pub(super) async fn chapter(law: Option<&str>) -> (tempfile::TempDir, RestState, PartyRef, PartyRef, PartyRef) {
        let (dir, s) = fresh_rest_state(law).await;
        let (nat, yem, aug) = (contact(&s, "Natalie Lead").await, contact(&s, "Yemaya Co").await, contact(&s, "Augustina P").await);
        committee(&s, "Chapter leads", "Answers the chapter's email", vec![nat.clone(), yem.clone()], vec![], true).await;
        committee(&s, "Partnerships", "Venues and sponsors", vec![aug.clone()], vec![], false).await;
        (dir, s, nat, yem, aug)
    }

    #[tokio::test]
    async fn the_front_page_starts_as_placeholders_and_never_names_a_person() {
        let (_dir, s, _nat, _yem, _aug) = chapter(None).await;
        let resp = chapter_front_page(&s).await.expect("a chapter hub serves its front page");
        let body = String::from_utf8(axum::body::to_bytes(resp.into_body(), 1 << 20).await.unwrap().to_vec()).unwrap();
        // Nothing published: every slot shows its finished-looking empty state, never instructions.
        assert!(body.contains("Next event coming soon."), "{body}");
        assert!(!body.contains("[chapter contact") && !body.contains("goes here"));
        assert!(body.contains("Partnerships"));
        for name in ["Natalie", "Yemaya", "Augustina", "example.org"] {
            assert!(!body.contains(name), "the public page shows {name}");
        }
        // The inbox committee is how the chapter works, not a team to join.
        assert!(!body.contains("Chapter leads"));
    }

    #[tokio::test]
    async fn a_hub_without_a_chapter_keeps_its_own_page() {
        let (_dir, s) = fresh_rest_state(None).await;
        assert!(chapter_front_page(&s).await.is_none());
    }

    /// Audit SEC-02: the page-maintainer link acts in its lead's name, so their signing out
    /// everywhere ends it; the link their page shows after is a new one, and works.
    #[tokio::test]
    async fn signing_out_everywhere_ends_the_maintainer_link_the_lead_handed_out() {
        let (_dir, s, nat, yem, _aug) = chapter(None).await;
        let (id, yem_id, key) = {
            let _serial = COMMITMENT_LOCK.lock().await;
            (appoint_maintainer(&s, &nat.party_id, "Claude", Some("d".repeat(32))).await.expect("appoint"),
             appoint_maintainer(&s, &yem.party_id, "Claude", Some("d".repeat(32))).await.expect("appoint"),
             link_key_or_create(&s.paths.root).unwrap())
        };
        let state = state_of(&s);
        let token = |state: &HubState, id: &str| maintainer_url(state, "https://x", &key, &state.chapter.maintainers[id])
            .rsplit('/').next().unwrap().to_string();
        let (old, yem_old) = (token(&state, &id), token(&state, &yem_id));
        assert_eq!(old, mint_maintainer(&key, &id, state.chapter.maintainers[&id].expires_at), "epoch 0 keeps the original form");
        assert!(verified_maintainer(&s, &state, &old).is_ok());

        { let _serial = COMMITMENT_LOCK.lock().await; void_credentials(&s, &nat.party_id, AckVia::Link, None).await.expect("void"); }
        let state = state_of(&s);
        // Natalie's old link reads as expired, like any expired maintainer link.
        let refused = verified_maintainer(&s, &state, &old).err().expect("refused");
        assert_eq!(refused.status, StatusCode::GONE, "{}", refused.message);
        // Yemaya's assistant is hers, and she didn't sign out.
        assert!(verified_maintainer(&s, &state, &yem_old).is_ok());
        // The link Natalie's page shows now is a new one, and it acts.
        let fresh = token(&state, &id);
        assert_ne!(fresh, old);
        assert!(verified_maintainer(&s, &state, &fresh).is_ok());
        // The epoch is under the MAC.
        assert_eq!(verified_maintainer(&s, &state, &fresh.replacen(".1.", ".2.", 1)).err().map(|e| e.status),
            Some(StatusCode::NOT_FOUND));
    }

    #[tokio::test]
    async fn a_co_leads_assistant_publishes_and_any_co_lead_undoes_or_stops_it() {
        let (_dir, s, nat, yem, aug) = chapter(None).await;
        let _serial = COMMITMENT_LOCK.lock().await;
        // Only a chapter lead appoints.
        assert_eq!(appoint_maintainer(&s, &aug.party_id, "Claude", Some("d".repeat(32))).await.unwrap_err().status,
            StatusCode::FORBIDDEN);
        let id = appoint_maintainer(&s, &nat.party_id, "Claude", Some("d".repeat(32))).await.expect("appoint");
        let first = example();
        let out = set_part(&s, PartContent::Page(first.clone()), &nat.party_id, PageVia::Maintainer, Some(id.clone()), None, None)
            .await.expect("publish");
        assert!(matches!(out, SetOutcome::Published { .. }), "{out:?}");
        // The same page again writes nothing.
        let before = s.ledger.try_lock().unwrap().len();
        let again = set_part(&s, PartContent::Page(first.clone()), &nat.party_id, PageVia::Maintainer, Some(id.clone()), None, None).await.unwrap();
        assert!(matches!(again, SetOutcome::Unchanged { .. }));
        assert_eq!(s.ledger.try_lock().unwrap().len(), before);
        // A maintainer acts only for the lead who appointed it.
        let mut second = first.clone();
        second.headline = "A second headline".into();
        assert!(set_part(&s, PartContent::Page(second.clone()), &yem.party_id, PageVia::Maintainer, Some(id.clone()), None, None).await.is_err());
        set_part(&s, PartContent::Page(second.clone()), &nat.party_id, PageVia::Maintainer, Some(id.clone()), None, None).await.unwrap();
        // Yemaya undoes it: the first page is back.
        undo_page(&s, &yem.party_id, None, Some("e".repeat(32))).await.expect("undo");
        drop(_serial);
        let state = state_of(&s);
        let file = load_page_file(&s.paths.root).unwrap();
        let InForce::Live(now, v) = current_page(&state, Some(&file)) else { panic!("the first page is in force") };
        assert_eq!(now.headline, first.headline);
        assert_eq!(v.by.as_str(), nat.party_id.as_str(), "the version in force is the first one, still Natalie's");
        let resp = chapter_front_page(&s).await.unwrap();
        let body = String::from_utf8(axum::body::to_bytes(resp.into_body(), 1 << 20).await.unwrap().to_vec()).unwrap();
        assert!(body.contains(&esc(&first.headline)), "{body}");
        assert!(!body.contains("Next event coming soon."));
        // Yemaya stops Natalie's assistant; its link no longer acts.
        let _serial = COMMITMENT_LOCK.lock().await;
        stop_maintainer(&s, &yem.party_id, &id, Some("f".repeat(32))).await.expect("stop");
        assert!(set_part(&s, PartContent::Page(second), &nat.party_id, PageVia::Maintainer, Some(id.clone()), None, None).await.is_err());
        drop(_serial);
        let state = state_of(&s);
        let key = { let _serial = COMMITMENT_LOCK.lock().await; link_key_or_create(&s.paths.root).unwrap() };
        let token = mint_maintainer(&key, &id, state.chapter.maintainers[&id].expires_at);
        assert_eq!(verified_maintainer(&s, &state, &token).err().map(|e| e.status), Some(StatusCode::FORBIDDEN));
    }

    fn headlined(h: &str) -> PageContent {
        let mut p = example();
        p.headline = h.into();
        p
    }

    async fn body_of(r: axum::response::Response) -> String {
        String::from_utf8(axum::body::to_bytes(r.into_body(), 1 << 22).await.unwrap().to_vec()).unwrap()
    }

    /// Nova's P2 on #999: the first publication couldn't be undone, and a second undo toggled
    /// between the last two versions. Undo now walks back one version each time, to the
    /// placeholders, and refuses when the page changed since the lead looked.
    #[tokio::test]
    async fn undo_walks_back_one_version_at_a_time_to_the_placeholders() {
        let (_dir, s, nat, yem, _aug) = chapter(None).await;
        let _serial = COMMITMENT_LOCK.lock().await;
        let id = appoint_maintainer(&s, &nat.party_id, "Claude", Some("d".repeat(32))).await.unwrap();
        for h in ["One", "Two", "Three"] {
            set_part(&s, PartContent::Page(headlined(h)), &nat.party_id, PageVia::Maintainer, Some(id.clone()), None, None).await.unwrap();
        }
        let headline = |s: &RestState| {
            let state = state_of(s);
            current_page(&state, read_page_file(&s.paths.root).as_ref()).live().map(|p| p.headline.clone())
        };
        // A lead who saw "Three" in force and presses Undo after the page moved on undoes nothing.
        let shown = state_of(&s).chapter.current(PagePart::Page).unwrap().index;
        undo_page(&s, &yem.party_id, Some(shown), Some("e".repeat(32))).await.expect("undo Three");
        assert_eq!(headline(&s).as_deref(), Some("Two"));
        assert_eq!(undo_page(&s, &nat.party_id, Some(shown), Some("e".repeat(32))).await.unwrap_err().status,
            StatusCode::CONFLICT, "a stale Undo button does nothing");
        assert_eq!(headline(&s).as_deref(), Some("Two"));
        undo_page(&s, &yem.party_id, None, Some("e".repeat(32))).await.expect("undo Two");
        assert_eq!(headline(&s).as_deref(), Some("One"));
        let words = undo_page(&s, &yem.party_id, None, Some("e".repeat(32))).await.expect("undo One");
        assert!(words.contains("placeholders"), "{words}");
        assert!(state_of(&s).chapter.current(PagePart::Page).is_none());
        assert_eq!(undo_page(&s, &yem.party_id, None, Some("e".repeat(32))).await.unwrap_err().status, StatusCode::BAD_REQUEST);
        // The ledger refuses an undo that names anywhere but one version back.
        set_part(&s, PartContent::Page(headlined("Four")), &nat.party_id, PageVia::Maintainer, Some(id.clone()), None, None).await.unwrap();
        let wrong = HubEvent::ChapterPageSet { part: PagePart::Page, sha256: headlined("Two").digest(), by: yem.party_id.clone(),
            via: PageVia::Link, maintainer_id: None, link_digest: Some("e".repeat(32)), proposal_id: None, undo: true };
        assert!(ch::check(&state_of(&s).chapter, &wrong).is_err());
        drop(_serial);
        let body = body_of(chapter_front_page(&s).await.unwrap()).await;
        assert!(body.contains("Four"));
        // The undos emptied the stack, so undoing "Four" goes back to the placeholders.
        let _serial = COMMITMENT_LOCK.lock().await;
        undo_page(&s, &yem.party_id, None, Some("e".repeat(32))).await.unwrap();
        drop(_serial);
        assert!(body_of(chapter_front_page(&s).await.unwrap()).await.contains("Next event coming soon."));
    }

    fn escalate_law() -> String {
        let law = format!("{}\n", include_str!("../../../../../examples/starter-law.yaml")
            .replace("value: page_maintainer\n    decision: allow", "value: page_maintainer\n    decision: escalate"));
        assert!(law.contains("decision: escalate\n    priority: 20"), "the starter law carries the maintainer norm");
        law
    }

    fn waiting_id(out: &SetOutcome) -> String {
        match out {
            SetOutcome::Waiting { proposal_id, .. } => proposal_id.clone(),
            other => panic!("expected a waiting proposal, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn when_the_law_says_escalate_the_change_waits_for_a_co_lead() {
        let (_dir, s, nat, yem, _aug) = chapter(Some(&escalate_law())).await;
        let _serial = COMMITMENT_LOCK.lock().await;
        let id = appoint_maintainer(&s, &nat.party_id, "Claude", Some("d".repeat(32))).await.expect("appoint");
        let out = set_part(&s, PartContent::Page(example()), &nat.party_id, PageVia::Maintainer, Some(id.clone()), None, None)
            .await.expect("waits");
        assert!(matches!(&out, SetOutcome::Waiting { norm, .. } if norm == "CHAPTER-PAGE-MAINTAINER"), "{out:?}");
        let pid = waiting_id(&out);
        assert!(state_of(&s).chapter.current(PagePart::Page).is_none(), "nothing is in force yet");
        assert!(state_of(&s).chapter.proposals[&pid].closed.is_none(), "the proposal is on the ledger, waiting");
        // Yemaya publishes it from her page; the record credits Natalie's assistant and names the proposal.
        publish_proposal(&s, &yem.party_id, &pid, Some("e".repeat(32))).await.expect("publish");
        drop(_serial);
        let state = state_of(&s);
        let v = state.chapter.current(PagePart::Page).unwrap();
        assert_eq!((v.by.as_str(), v.via, v.maintainer_id.as_deref(), v.proposal_id.as_deref()),
            (yem.party_id.as_str(), PageVia::Link, Some(id.as_str()), Some(pid.as_str())));
        assert_eq!(state.chapter.proposals[&pid].closed.as_ref().map(|c| c.how), Some(ch::ProposalEnd::Published));
        assert!(state.chapter.open_proposals().is_empty());
    }

    /// Nova's P1 on #999: a co-lead could preview version A and, after another assistant sent
    /// version B, publish B with the same button. Each proposal now has its own id; Publish names
    /// it and publishes exactly its digest, and a replaced proposal can't be published.
    #[tokio::test]
    async fn a_co_lead_publishes_exactly_the_proposal_they_looked_at() {
        let (_dir, s, nat, yem, _aug) = chapter(Some(&escalate_law())).await;
        let _serial = COMMITMENT_LOCK.lock().await;
        let nat_ai = appoint_maintainer(&s, &nat.party_id, "Claude", Some("d".repeat(32))).await.unwrap();
        let yem_ai = appoint_maintainer(&s, &yem.party_id, "ChatGPT", Some("d".repeat(32))).await.unwrap();
        let a = waiting_id(&set_part(&s, PartContent::Page(headlined("Version A")), &nat.party_id, PageVia::Maintainer,
            Some(nat_ai.clone()), None, None).await.unwrap());
        // Natalie's assistant sends B: it replaces A. Yemaya's assistant sends C: it waits beside B.
        let b = waiting_id(&set_part(&s, PartContent::Page(headlined("Version B")), &nat.party_id, PageVia::Maintainer,
            Some(nat_ai.clone()), None, None).await.unwrap());
        let c = waiting_id(&set_part(&s, PartContent::Page(headlined("Version C")), &yem.party_id, PageVia::Maintainer,
            Some(yem_ai.clone()), None, None).await.unwrap());
        let state = state_of(&s);
        assert_eq!(state.chapter.proposals[&a].closed.as_ref().map(|x| x.how), Some(ch::ProposalEnd::Replaced));
        assert_eq!(state.chapter.open_proposals().iter().map(|p| p.proposal_id.as_str()).collect::<Vec<_>>(), vec![b.as_str(), c.as_str()]);
        // The lead looked at A; A is gone, so its Publish does nothing.
        let e = publish_proposal(&s, &yem.party_id, &a, Some("e".repeat(32))).await.unwrap_err();
        assert_eq!(e.status, StatusCode::CONFLICT);
        assert!(e.message.contains("newer version"), "{}", e.message);
        assert!(state_of(&s).chapter.current(PagePart::Page).is_none());
        // The ledger itself refuses a publish that names one proposal and another's content.
        let mismatched = HubEvent::ChapterPageSet { part: PagePart::Page, sha256: headlined("Version C").digest(),
            by: yem.party_id.clone(), via: PageVia::Link, maintainer_id: Some(nat_ai.clone()), link_digest: None,
            proposal_id: Some(b.clone()), undo: false };
        assert!(ch::check(&state_of(&s).chapter, &mismatched).is_err());
        // Publishing B publishes B, and C still waits.
        publish_proposal(&s, &yem.party_id, &b, Some("e".repeat(32))).await.expect("publish B");
        let state = state_of(&s);
        assert_eq!(state.chapter.current(PagePart::Page).unwrap().sha256, headlined("Version B").digest());
        assert!(state.chapter.proposals[&c].closed.is_none());
        // Discarding is recorded, and governed like any other act.
        let before = s.ledger.try_lock().unwrap().len();
        discard_proposal(&s, &nat.party_id, &c, Some("e".repeat(32))).await.expect("discard");
        assert_eq!(s.ledger.try_lock().unwrap().len(), before + 1);
        assert_eq!(state_of(&s).chapter.proposals[&c].closed.as_ref().map(|x| x.how), Some(ch::ProposalEnd::Discarded));
        assert_eq!(discard_proposal(&s, &nat.party_id, &c, Some("e".repeat(32))).await.unwrap_err().status, StatusCode::CONFLICT);
        // Stopping is not discarding (dp, 11-25): a stopped assistant's proposals stay waiting,
        // and a lead can still publish one or discard another.
        let d = waiting_id(&set_part(&s, PartContent::Page(headlined("Version D")), &nat.party_id, PageVia::Maintainer,
            Some(nat_ai.clone()), None, None).await.unwrap());
        let e = waiting_id(&set_part(&s, PartContent::Brief("A brief from the stopped assistant.".into()), &nat.party_id,
            PageVia::Maintainer, Some(nat_ai.clone()), None, None).await.unwrap());
        stop_maintainer(&s, &yem.party_id, &nat_ai, Some("f".repeat(32))).await.unwrap();
        let state = state_of(&s);
        assert!(state.chapter.proposals[&d].closed.is_none() && state.chapter.proposals[&e].closed.is_none());
        drop(_serial);
        let key = { let _serial = COMMITMENT_LOCK.lock().await; link_key_or_create(&s.paths.root).unwrap() };
        let home = mint_home(&key, &yem.party_id, Utc::now());
        let page = body_of(home_page(State(s.clone()), Path(home.clone())).await).await;
        assert!(page.contains("has since been stopped") && page.contains(&format!("/proposals/{d}/publish")), "{page}");
        let _serial = COMMITMENT_LOCK.lock().await;
        publish_proposal(&s, &yem.party_id, &d, Some("e".repeat(32))).await.expect("a stopped assistant's proposal publishes");
        assert_eq!(state_of(&s).chapter.current(PagePart::Page).unwrap().sha256, headlined("Version D").digest());
        discard_proposal(&s, &yem.party_id, &e, Some("e".repeat(32))).await.expect("and another discards");
        drop(_serial);
        // Nothing is waiting now, so the lead's page offers no proposal controls.
        let page = body_of(home_page(State(s.clone()), Path(home.clone())).await).await;
        assert!(!page.contains("/page/publish/") && !page.contains("/proposals/"), "nothing is waiting now");
    }

    /// Nova's P1 on #999: what's waiting used to live only in the page file, which was rewritten
    /// before the ledger append, so a failed append lost the proposal. Now the ledger holds what's
    /// waiting and the file only holds words: a lost or broken file loses no decision, and the
    /// hub says so instead of publishing what it can't check.
    #[tokio::test]
    async fn what_is_waiting_lives_on_the_ledger_not_in_the_page_file() {
        let (_dir, s, nat, yem, _aug) = chapter(Some(&escalate_law())).await;
        let _serial = COMMITMENT_LOCK.lock().await;
        let id = appoint_maintainer(&s, &nat.party_id, "Claude", Some("d".repeat(32))).await.unwrap();
        let pid = waiting_id(&set_part(&s, PartContent::Page(example()), &nat.party_id, PageVia::Maintainer,
            Some(id.clone()), None, None).await.unwrap());
        std::fs::remove_file(page_path(&s.paths.root)).unwrap();
        assert!(state_of(&s).chapter.proposals[&pid].closed.is_none(), "still waiting, by the ledger");
        let e = publish_proposal(&s, &yem.party_id, &pid, Some("e".repeat(32))).await.unwrap_err();
        assert_eq!(e.status, StatusCode::CONFLICT);
        assert!(!e.message.contains("chapter-page.json"), "a lead isn't told the operator's file names");
        assert!(state_of(&s).chapter.current(PagePart::Page).is_none(), "nothing unchecked was published");
        // The assistant sends it again; this one can be published.
        let again = waiting_id(&set_part(&s, PartContent::Page(example()), &nat.party_id, PageVia::Maintainer,
            Some(id.clone()), None, None).await.unwrap());
        publish_proposal(&s, &yem.party_id, &again, Some("e".repeat(32))).await.expect("publish");
    }

    /// Nova's P1 on #999: content was trusted under its digest key without rehashing, and missing
    /// content fell back silently to placeholders or the default brief. Now it's checked on
    /// every read, damage shows as damage, and sending the same content again repairs it.
    #[tokio::test]
    async fn content_that_does_not_match_its_record_shows_as_damaged_and_can_be_repaired() {
        let (_dir, s, nat, _yem, _aug) = chapter(None).await;
        let _serial = COMMITMENT_LOCK.lock().await;
        let id = appoint_maintainer(&s, &nat.party_id, "Claude", Some("d".repeat(32))).await.unwrap();
        let page = example();
        set_part(&s, PartContent::Page(page.clone()), &nat.party_id, PageVia::Maintainer, Some(id.clone()), None, None).await.unwrap();
        set_part(&s, PartContent::Brief("Our brief: be brief.".into()), &nat.party_id, PageVia::Maintainer, Some(id.clone()), None, None)
            .await.unwrap();
        drop(_serial);
        // Someone edits the file by hand: the words no longer match the ledger's digest.
        let mut file = load_page_file(&s.paths.root).unwrap();
        for p in file.pages.values_mut() { p.headline = "Tampered".into(); }
        for b in file.briefs.values_mut() { *b = "Tampered brief".into(); }
        save_page_file(&s.paths.root, &file).unwrap();
        let body = body_of(chapter_front_page(&s).await.unwrap()).await;
        assert!(body.contains("being updated"), "{body}");
        assert!(!body.contains("Tampered") && !body.contains("Next event coming soon."), "{body}");
        let state = state_of(&s);
        let key = { let _serial = COMMITMENT_LOCK.lock().await; link_key_or_create(&s.paths.root).unwrap() };
        let token = mint_maintainer(&key, &id, state.chapter.maintainers[&id].expires_at);
        let packet = body_of(maintainer_packet(State(s.clone()), Path(token.clone())).await).await;
        assert!(packet.contains("DAMAGED") && packet.contains("brief is damaged"), "{packet}");
        assert!(!packet.contains("Tampered"));
        let json = body_of(maintainer_page_get(State(s.clone()), Path(token)).await).await;
        assert!(json.contains("\"damaged\":true"), "{json}");
        let home = mint_home(&key, &nat.party_id, Utc::now());
        let lead_page = body_of(home_page(State(s.clone()), Path(home)).await).await;
        assert!(lead_page.contains("The page is damaged") && lead_page.contains("brief is damaged"));
        // A file that can't be parsed at all is damage too, not an empty page.
        std::fs::write(page_path(&s.paths.root), b"{ not json").unwrap();
        assert!(body_of(chapter_front_page(&s).await.unwrap()).await.contains("being updated"));
        // The assistant sends the same page again: nothing new is recorded, and the words are back.
        std::fs::remove_file(page_path(&s.paths.root)).unwrap();
        let _serial = COMMITMENT_LOCK.lock().await;
        let before = s.ledger.try_lock().unwrap().len();
        let out = set_part(&s, PartContent::Page(page.clone()), &nat.party_id, PageVia::Maintainer, Some(id), None, None).await.unwrap();
        assert!(matches!(out, SetOutcome::Unchanged { .. }));
        assert_eq!(s.ledger.try_lock().unwrap().len(), before);
        drop(_serial);
        assert!(body_of(chapter_front_page(&s).await.unwrap()).await.contains(&esc(&page.headline)));
    }

    #[tokio::test]
    async fn bad_content_is_refused_and_stores_nothing() {
        let (_dir, s, nat, _yem, _aug) = chapter(None).await;
        let _serial = COMMITMENT_LOCK.lock().await;
        let id = appoint_maintainer(&s, &nat.party_id, "Claude", Some("d".repeat(32))).await.unwrap();
        let mut bad = example();
        bad.links[0].url = "javascript:alert(1)".into();
        let e = set_part(&s, PartContent::Page(bad), &nat.party_id, PageVia::Maintainer, Some(id), None, None).await.unwrap_err();
        assert_eq!(e.status, StatusCode::BAD_REQUEST);
        assert!(e.message.contains("links[0].url"), "{}", e.message);
        assert!(load_page_file(&s.paths.root).unwrap().pages.is_empty());
    }

    /// With `FRONT_PAGE_SNAPSHOT_DIR` set, write what each person sees, for review in a browser:
    /// the empty front page, a co-lead's chapter page, the assistant's role packet, the filled page.
    #[tokio::test]
    async fn snapshots_for_review() {
        let Ok(dir) = std::env::var("FRONT_PAGE_SNAPSHOT_DIR") else { return };
        let dir = std::path::PathBuf::from(dir);
        std::env::set_var("HUB_PUBLIC_BASE_URL", "https://chapter.example.org");
        let (_tmp, s, nat, _yem, _aug) = chapter(None).await;
        let body = |r: axum::response::Response| async move {
            String::from_utf8(axum::body::to_bytes(r.into_body(), 1 << 22).await.unwrap().to_vec()).unwrap()
        };
        std::fs::write(dir.join("1-front-empty.html"), body(chapter_front_page(&s).await.unwrap()).await).unwrap();
        let key = { let _serial = COMMITMENT_LOCK.lock().await; link_key_or_create(&s.paths.root).unwrap() };
        let home = mint_home(&key, &nat.party_id, Utc::now());
        let page = body(home_page(State(s.clone()), Path(home.clone())).await).await
            .replace("href=\"/c.css\"", "href=\"c.css\"");
        std::fs::write(dir.join("2-colead-page.html"), page).unwrap();
        std::fs::write(dir.join("c.css"), LINK_PAGE_CSS).unwrap();
        let _serial = COMMITMENT_LOCK.lock().await;
        let id = appoint_maintainer(&s, &nat.party_id, "Claude", Some("d".repeat(32))).await.unwrap();
        drop(_serial);
        let state = state_of(&s);
        let token = mint_maintainer(&key, &id, state.chapter.maintainers[&id].expires_at);
        std::fs::write(dir.join("3-role-packet.md"), body(maintainer_packet(State(s.clone()), Path(token)).await).await).unwrap();
        let _serial = COMMITMENT_LOCK.lock().await;
        set_part(&s, PartContent::Page(example()), &nat.party_id, PageVia::Maintainer, Some(id), None, None).await.unwrap();
        drop(_serial);
        std::fs::write(dir.join("4-front-filled.html"), body(chapter_front_page(&s).await.unwrap()).await).unwrap();
        let page = body(home_page(State(s.clone()), Path(home)).await).await.replace("href=\"/c.css\"", "href=\"c.css\"");
        std::fs::write(dir.join("5-colead-page-after.html"), page).unwrap();
        let mut no_event = portland_sample();
        no_event.next.clear();
        for bridge in 0..BRIDGES.len() {
            for (name, page) in [("empty", None), ("filled", Some(portland_sample())), ("noevent", Some(no_event.clone())), ("raw", Some(portland_raw()))] {
                std::fs::write(dir.join(format!("pole-{name}-{bridge}.html")), render(page.as_ref(), bridge)).unwrap();
            }
            std::fs::write(dir.join(format!("pole-sample-{bridge}.html")),
                render_unpublished("AI Collective Portland", &six_committees(), look(bridge))).unwrap();
        }
        // The join pages and the technical page, with their files beside them.
        std::fs::write(dir.join("flyer.css"), format!("{FRONT_CSS}{PAGES_CSS}")).unwrap();
        std::fs::write(dir.join("icon.svg"), FAVICON).unwrap();
        let local = |h: String| h.replace("href=\"/flyer.css\"", "href=\"flyer.css\"").replace("href=\"/icon.svg\"", "href=\"icon.svg\"");
        std::fs::write(dir.join("join.html"), local(body(crate::rest::commitments::join_page(State(s.clone())).await).await)).unwrap();
        std::fs::write(dir.join("join-sent.html"), local(flyer_page("AI Collective Portland", "Check your email",
            "<h1>Check your email</h1><p>We've sent a link to confirm. Nothing is kept until you press the button in that email, \
             and the request is dropped after two days.</p>"))).unwrap();
        std::fs::write(dir.join("join-confirm.html"), local(flyer_page("AI Collective Portland", "Confirm",
            "<p class=\"label\">One more step</p><h1>Hear from <em>AI Collective Portland?</em></h1>\
             <form method=\"post\" action=\"#\"><button>Yes, add me</button></form>\
             <p class=\"muted\">Not you? Close this page. Nothing is kept.</p>"))).unwrap();
        if let Ok(path) = std::env::var("FRONT_PAGE_TECH_FACTS") {
            std::fs::write(dir.join("technical.html"),
                render_technical("AI Collective Portland", "53a3160b", &std::fs::read_to_string(path).unwrap())).unwrap();
        }
        // A real page to try, checked as the hub checks a maintainer's POST.
        if let Ok(path) = std::env::var("FRONT_PAGE_TRY") {
            let page: PageContent = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).expect("fields");
            page.validate().expect("valid");
            for bridge in 0..BRIDGES.len() {
                std::fs::write(dir.join(format!("try-{bridge}.html")), render(Some(&page), bridge)).unwrap();
            }
        }
    }

    // ---- The Pole Flyer page: every state, every bridge -----------------------------------------

    fn look(bridge: usize) -> FrontLook {
        FrontLook { bridge, today: chrono::NaiveDate::from_ymd_opt(2026, 11, 25).unwrap() }
    }

    fn six_committees() -> Vec<(String, String)> {
        [("Community & Education", "Workshops, expert panels, networking, and a presence at local fairs."),
         ("Marketing", "Getting events to the right people; the chapter's voice; Luma pages."),
         ("Partnerships", "Event spaces, food and drink sponsors, local businesses, co-hosts."),
         ("Students", "High school, college and grad students, plugged into Portland."),
         ("Technical Events", "Hackathons, build nights, events for people at the frontier."),
         ("Wellness", "Bridging wellness and technology.")]
            .iter().map(|(n, p)| (n.to_string(), p.to_string())).collect()
    }

    /// The approved mockup's content, as a page maintainer would write it.
    fn portland_sample() -> PageContent {
        serde_json::from_value(serde_json::json!({
            "headline": "Portland's AI people, one room at a time.",
            "story": "Come for the demos. Stay for the people you meet.\n\nEvery few weeks we fill a back room, a co-working space or a campus hall with engineers, researchers, founders, students and the curious. Someone shows what they built, we talk about what it means, and you leave knowing a few more people in town who care about this.",
            "next": [{ "title": "Winter Build Night", "when": "Thursday, Dec 10 · 6–9 pm", "where": "SE Central Eastside · Venue on RSVP",
                       "note": "Streetcar A/B Loop · bike racks out front", "link": "https://lu.ma/example-build-night" }],
            "recent": [
                { "title": "Hack for Humanity: Portland, OR", "when": "Sat Nov 7", "note": "70+ signed up" },
                { "title": "IT & AI In Action: How to Grow Your Business Safely with AI", "when": "Sat Sep 5", "note": "30+ signed up" },
                { "title": "AI and the Future of Work", "when": "Wed Aug 12", "note": "60+ signed up" },
                { "title": "Gemini Student Build: Portland", "when": "Sat Jul 25", "note": "30+ signed up" },
                { "title": "Summer PDX Mixer", "when": "Wed Jul 15", "note": "80+ signed up" }],
            "ways_in": [
                { "title": "Come to an event", "text": "Bring a friend, bring a question.", "link": "https://lu.ma/example-calendar" },
                { "title": "Demo something", "text": "Five minutes and whatever you're building." },
                { "title": "Host or sponsor", "text": "A room, some food, a co-host with expertise.", "link": "https://www.aicollective.com/partners?chapterId=portland" }],
            "contact": "chapter@4-pub.org",
            "links": [{ "label": "Events on Luma", "url": "https://lu.ma/example-calendar" }],
            "show_committees": true,
            "members": "2,500+"
        })).unwrap()
    }

    /// The same page with event text the parsers can't read.
    fn portland_raw() -> PageContent {
        let mut p = portland_sample();
        p.next[0].when = "Second Thursday in December, doors 6-ish".into();
        p.next[0].place = "Inner eastside, address on Luma".into();
        p.recent[0].note = "About seventy, standing room by 7".into();
        p
    }

    fn render(page: Option<&PageContent>, bridge: usize) -> String {
        render_front_page_as("AI Collective Portland", page, &six_committees(), None, false, look(bridge))
    }

    #[test]
    fn the_page_fits_every_bridge_and_runs_nothing() {
        let (sample, raw) = (portland_sample(), portland_raw());
        let mut no_event = portland_sample();
        no_event.next.clear();
        for b in 0..BRIDGES.len() {
            for (state, page) in [("empty", None), ("filled", Some(&sample)), ("no event", Some(&no_event)), ("raw", Some(&raw))] {
                let html = render(page, b);
                println!("bridge {b} {state}: {} bytes", html.len());
                assert!(html.len() < 30 * 1024, "bridge {b} {state} is {} bytes", html.len());
                assert!(html.contains(BRIDGES[b].trim()), "exactly the chosen print");
                assert_eq!(html.matches("class=\"print\"").count(), 1);
                assert!(!html.contains("<svg class=\"aic\""), "no third-party mark");
                for no in ["<script", "src=", "@import", "url(", "http://", "/h/", "/j/", "/c/", "<img"] {
                    assert!(!html.contains(no), "bridge {b} {state} has {no}");
                }
            }
        }
    }

    #[test]
    fn event_text_reads_as_a_stamp_and_a_chip_or_shows_as_written() {
        let html = render(Some(&portland_sample()), 0);
        assert!(html.contains("<time datetime=\"2026-12-10T18:00\">Thursday, Dec 10</time></strong>6–9 pm"), "{html}");
        assert!(html.contains("<small>DEC</small>10<small>THU</small>"));
        assert!(html.contains("<abbr class=\"quad\" title=\"Southeast\">SE</abbr><span><strong>Central Eastside</strong>Venue on RSVP"));
        assert!(html.contains(">RSVP</a>") && html.contains(">Add to calendar</a>") && html.contains(">Directions</a>"));
        assert!(html.contains("style=\"--w:87%\"") && html.contains("style=\"--w:100%\""), "turnout to scale");
        assert!(html.contains("AI people, <em>one room at a time.</em>"), "two-line headline");
        assert!(html.contains("<mark>Come for the demos. Stay for the people you meet.</mark>"));
        assert!(html.contains("<p class=\"count\"><b>2,500+</b> members</p>"));
        assert!(html.contains("mailto:chapter@4-pub.org?subject=Raise%20my%20hand%3A%20Technical%20Events"));

        let raw = render(Some(&portland_raw()), 0);
        assert!(raw.contains("<b>When</b> Second Thursday in December, doors 6-ish"));
        assert!(raw.contains("<b>Where</b> Inner eastside, address on Luma"));
        assert!(!raw.contains("class=\"datestamp\"") && !raw.contains("class=\"quad\""));
        assert!(!raw.contains("Add to calendar"), "no date, no calendar entry");
        assert!(raw.contains(">Directions</a>"));
        assert!(raw.contains("About seventy, standing room by 7"));
        assert_eq!(raw.matches("class=\"bar\"").count(), 4);

        let mut nowhere = portland_raw();
        nowhere.next[0].place.clear();
        assert!(!render(Some(&nowhere), 0).contains("Directions"), "no where, no directions");
    }

    #[test]
    fn empty_slots_read_as_finished_and_never_instruct() {
        let html = render(None, 1);
        assert!(html.contains("<h1 id=\"h\" class=\"vh\">AI Collective Portland</h1>"));
        assert!(html.contains("Next event coming soon.") && html.contains("Follow the chapter"));
        assert!(html.contains("Past events and who came are on the chapter page."));
        assert!(html.contains("<b>Come to an event</b>"));
        assert!(!html.contains("class=\"count\""), "no figure, no sticker");
        assert!(html.contains("Community &amp; Education") && !html.contains("Bridging wellness"), "names only");
        assert!(!html.contains("Raise your hand") && !html.contains("class=\"ask\""), "no contact, no tabs");
        for no in ["goes here", "waiting for", "co-lead's", "Co-leads:", "[chapter contact", "placeholder", "class=\"ph\""] {
            assert!(!html.contains(no), "the empty page shows {no:?}");
        }
        let mut no_event = portland_sample();
        no_event.next.clear();
        let ne = render(Some(&no_event), 2);
        assert!(ne.contains("Next event coming soon.") && ne.contains("Follow us on Luma") && ne.contains("one room at a time"));
    }

    #[test]
    fn an_unpublished_portland_page_shows_the_sample_labelled_as_placeholder() {
        let p = sample_page("AI Collective Portland").expect("the sample parses and passes the page's own rules");
        assert!(p.next.is_empty(), "no made-up upcoming event");
        assert!(p.contact.is_empty(), "no unconfirmed contact address");
        for b in 0..BRIDGES.len() {
            let html = render_unpublished("AI Collective Portland", &six_committees(), look(b));
            assert!(html.contains("class=\"sample-note\" role=\"note\"><b>Placeholder content, to be removed.</b>"));
            assert!(html.contains("Placeholder content, to be removed when the chapter&#39;s co-leads publish their page.")
                || html.contains("Placeholder content, to be removed when the chapter's co-leads publish their page."));
            assert!(html.contains("one room at a time") && html.contains("Next event coming soon."));
            assert!(html.contains("Hack for Humanity") && html.contains("<b>2,500+</b> members"));
            assert!(!html.contains("Raise your hand") && !html.contains("mailto:"), "no contact, no tabs");
            assert!(html.len() < 30 * 1024);
            for no in ["<script", "src=", "url(", "http://", "/h/", "/j/", "/c/", "<img"] {
                assert!(!html.contains(no), "the sample page has {no}");
            }
        }
    }

    #[test]
    fn other_hubs_keep_the_bare_starter_page() {
        assert!(sample_page("AI Collective Seattle").is_none() && sample_page("Chapter").is_none());
        let html = render_unpublished("AI Collective Seattle", &six_committees(), look(0));
        assert!(!html.contains("class=\"sample-note\"") && !html.contains("Placeholder content"));
        assert!(html.contains("Next event coming soon."));
    }

    #[test]
    fn the_only_link_is_the_inline_icon() {
        for html in [render(None, 0), render(Some(&portland_sample()), 1),
                     render_unpublished("AI Collective Portland", &six_committees(), look(2))] {
            assert_eq!(html.matches("<link").count(), 1, "one link element");
            assert!(html.contains("<link rel=\"icon\" type=\"image/svg+xml\" href=\"data:image/svg+xml,%3Csvg"));
            let href = html.split("href=\"data:image/svg+xml,").nth(1).unwrap().split('"').next().unwrap();
            assert!(!href.contains(['<', '>', '"', ' ']), "the icon is fully percent-encoded");
        }
        assert!(!FAVICON.contains("<script") && !FAVICON.contains("href") && !FAVICON.contains(" on"));
    }

    #[test]
    fn what_an_assistant_writes_is_escaped() {
        let mut p = example();
        p.headline = "<script>alert(1)</script>".into();
        p.story = "\"><img src=x onerror=alert(1)>".into();
        let html = render_front_page("Chapter", Some(&p), &[], None, false);
        assert!(!html.contains("<script>alert") && !html.contains("<img src=x"));
        assert!(html.contains("&lt;script&gt;"));
    }
}
