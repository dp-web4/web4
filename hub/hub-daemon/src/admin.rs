// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Metalinxx Inc.

//! V2-16: read-only operator dashboard at `/admin`.
//!
//! Purpose: give a hub operator a single-page view of what the hub is
//! holding without grepping JSON. Renders the same data the REST + MCP
//! surfaces expose — chapter identity, members, role-fill snapshot,
//! recent ledger acts, current law — in a hand-rolled HTML page.
//!
//! Read-only by design. Operators still mutate via CLI (`hub set-law`,
//! `hub assign-role`, etc.) or REST (`POST /v1/hubs/{id}/events`).
//! Adding write paths here would force decisions about authentication
//! that V2-7's signed-envelope model already answered for non-browser
//! clients — those decisions can wait until there's evidence we need
//! browser-driven writes.
//!
//! No templating engine. Plain `format!()` + a tiny embedded stylesheet.
//! If this grows past a handful of pages, switch to askama then.

use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::{Html, IntoResponse},
    routing::get,
    Router,
};
use hub_lib::events::HubEvent;
use hub_lib::law::HubLawExt;
use hub_lib::signer::RemoteSigner; // signer_kind() — signer is now a concrete SwappableSigner
use hub_lib::state::HubState;

use crate::rest::RestState;

// Style family: Metalinxx Web4 Tools palette (charcoal + sage), per
// 4-gov/source/brand/BRAND.md. Deliberately NO product or company logo —
// the hub is the standard's reference implementation ("standard, not
// product"); the society name is the masthead.
const STYLE: &str = r#"
<style>
  body { font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif;
         max-width: 1100px; margin: 1.5rem auto; padding: 0 1rem;
         background: #2d2d2d; color: #e8e8e8; }
  h1 { font-size: 1.4rem; border-bottom: 2px solid #509982; padding-bottom: 0.3rem; }
  h2 { font-size: 1.1rem; margin-top: 1.5rem; color: #a8aeac; }
  nav { background: #383838; padding: 0.6rem 0.9rem; border-radius: 4px;
        margin-bottom: 1.2rem; }
  nav a { margin-right: 1rem; text-decoration: none; color: #5fb89a; }
  nav a:hover { text-decoration: underline; }
  /* Body links were unstyled and fell back to the browser default -- dark blue
     on a #2d2d2d background, effectively unreadable. Match the nav link colour. */
  a { color: #5fb89a; }
  table { border-collapse: collapse; width: 100%; margin: 0.5rem 0 1rem; }
  th, td { text-align: left; padding: 0.35rem 0.6rem; border-bottom: 1px solid #565656;
           font-family: ui-monospace, "SF Mono", Menlo, monospace; font-size: 0.85rem; }
  th { background: #383838; font-weight: 600; }
  .muted { color: #7b817f; font-style: italic; }
  .pill { display: inline-block; padding: 0.1rem 0.5rem; border-radius: 10px;
          font-size: 0.75rem; background: #4d6664; color: #d7deda; }
  .pill-warn { background: #6b5a3a; color: #f5deb8; }
  pre { background: #383838; padding: 0.8rem; border-radius: 4px;
        overflow-x: auto; font-size: 0.8rem; }
  .grid { display: grid; grid-template-columns: max-content 1fr; gap: 0.3rem 1rem; }
  .grid dt { font-weight: 600; color: #a8aeac; }
  .grid dd { margin: 0; font-family: ui-monospace, monospace; font-size: 0.9rem; }
  footer { margin-top: 2rem; padding-top: 0.6rem; border-top: 1px solid #565656;
           color: #7b817f; font-size: 0.8rem; }
</style>
"#;

fn layout(s: &RestState, title: &str, body: &str) -> Html<String> {
    let hub_name = &s.hub_name;
    // The Members page lists full rosters + skills, and the Joins/Manage write
    // pages exist ONLY on the loopback operator plane. Show their nav links
    // there; omit them on the read-only fleet plane so we don't advertise links
    // that would 404 or expose member data to anonymous public visitors.
    let operator_nav = if s.operator_plane {
        r#"
      <a href="/admin">Overview</a>
      <a href="/admin/ledger">Ledger</a>
      <a href="/admin/pairs">Pairs</a>
      <a href="/admin/members">Members</a>
      <a href="/admin/hubs">Hubs</a>
      <a href="/admin/joins">Joins ⚙</a>
      <a href="/admin/manage">Manage ⚙</a>
      <a href="/admin/commitments">Commitments ⚙</a>"#
    } else {
        ""
    };
    // "Home" pointed at `/`, the chapter's PUBLIC landing page — which is rendered
    // by a different handler and carries no nav, so clicking it from the console
    // was a one-way trip out (dp, 2026-09-01: "renders to a screen with no nav").
    // Inside the console, Home means the console's own index. The public page is
    // still worth reaching -- it is what a stranger sees -- so it keeps a link of
    // its own, marked as leaving.
    let home = if s.operator_plane { "/admin" } else { "/" };
    let nav = format!(
        r#"<nav>
      <a href="{home}">Home</a>
      <a href="/admin/roles">Roles</a>
      <a href="/admin/law">Law</a>
      <a href="/admin/council">Council</a>
      <a href="/admin/channels">Channels</a>{operator_nav}
      <a href="/" title="The chapter's public landing page — no console nav there">Public page &#8599;</a>
    </nav>"#
    );
    Html(format!(
        "<!doctype html><html><head><meta charset=\"utf-8\">\
         <title>{title} — {hub_name}</title>{STYLE}</head>\
         <body><h1>{hub_name} — {title}</h1>{nav}{body}\
         <footer>Web4 hub admin · read-only · operator dashboard</footer>\
         </body></html>",
        title = html_escape(title),
        hub_name = html_escape(hub_name),
    ))
}

/// Simple public layout for the fleet-plane landing page (no admin nav).
fn public_layout(hub_name: &str, hub_id: &str, body: &str) -> Html<String> {
    Html(format!(
        "<!doctype html><html><head><meta charset=\"utf-8\">\
         <title>{hub_name}</title>{STYLE}<style>.button {{ display:inline-block; padding:0.4rem 0.9rem; \
         background:#509982; color:#fff; border-radius:4px; text-decoration:none; margin:0.3rem 0; }}\
         code {{ background:#383838; padding:0.15rem 0.4rem; border-radius:3px; }}</style></head>\
         <body><h1>{hub_name}</h1>{body}\
         <footer>Web4 hub · <a href=\"/.well-known/web4-hub.json\">descriptor</a> · <a href=\"/v1/hubs/{hub_id}/law\">law</a></footer>\
         </body></html>",
        hub_name = html_escape(hub_name),
        hub_id = html_escape(hub_id),
    ))
}

/// A string destined for a single-quoted JS literal INSIDE an HTML attribute
/// (`onclick="f('…')"`). Two contexts, two escapes, in this order: JS first
/// (`\\` and `\'`), then HTML — because the HTML parser decodes entities
/// BEFORE the JS engine sees the text, so HTML-escaping a quote to `&#39;`
/// would hand JS a bare quote and break the literal. `html_escape` deliberately
/// leaves `'` alone, which is why it cannot be used for this on its own.
fn js_attr_escape(s: &str) -> String {
    html_escape(&s.replace('\\', "\\\\").replace('\'', "\\'"))
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// PUBLIC admin surfaces: deliberate transparency only — the landing page,
/// the society's law, the council roster, and role fill (same info as public
/// `/v1/state`). The ledger browser does NOT belong here: `ledger_detail`
/// renders full event payloads, and `MemberAdded`/`MemberProfileUpdated`/
/// `MemberSkillDeclared` events carry names, pubkeys, skills, and profile
/// values (including self-tier fields) — a public ledger page lets an
/// anonymous visitor reconstruct the entire roster, bypassing the MCP
/// read-tool gating AND the profile visibility tiers (review 2026-07-23).
pub fn router(state: RestState) -> Router {
    Router::new()
        .route("/", get(front_page))
        .route("/about-this-hub", get(about_page))
        .route("/about-this-hub/technical", get(technical_page))
        .route("/record", get(public_record_page))
        .route("/admin/roles", get(roles))
        .route("/admin/law", get(law))
        .route("/admin/channels", get(channels))
        .route("/admin/council", get(council))
        .with_state(state)
}

/// Operator-plane admin pages. These expose member rosters, skills, and
/// admission/management actions, so they live ONLY on the loopback operator
/// listener behind operator auth.

// ---------- error ----------

#[derive(Debug)]
pub(crate) struct AdminError(StatusCode, String);

impl IntoResponse for AdminError {
    fn into_response(self) -> axum::response::Response {
        let body = format!(
            "<!doctype html><html><body>{STYLE}<h1>Error {}</h1><pre>{}</pre></body></html>",
            self.0.as_u16(),
            html_escape(&self.1),
        );
        (self.0, Html(body)).into_response()
    }
}

impl From<anyhow::Error> for AdminError {
    fn from(e: anyhow::Error) -> Self {
        AdminError::internal(format!("{:#}", e))
    }
}

impl AdminError {
    /// Every internal failure an admin page can hit, redacted at the source
    /// (see [`crate::rest::redact_internal`]). Four of these handlers —
    /// `landing_page`, `roles`, `law`, `council` — are declared in [`router`],
    /// which `main::public_plane_router` merges onto the anonymous listener.
    pub(crate) fn internal(detail: String) -> Self {
        AdminError(
            StatusCode::INTERNAL_SERVER_ERROR,
            crate::rest::redact_internal(detail),
        )
    }
}

// ---------- handlers ----------

/// Public landing page for the hub. This is the first thing an external visitor
/// sees; it explains what the hub is, how to install Hestia, and how to request
/// membership, without exposing member rosters or skills.
/// `GET /record` — B1's third half: the public decision record, for a human.
///
/// A reference UI over the SAME `public_record` projection `/v1/hubs/:id/decisions`
/// serializes. The renderer classifies nothing: it receives acts already marked disclosed or
/// withheld and draws what it is given. If this page ever showed a fact the JSON withheld,
/// the bug would be here, so there is deliberately no branch here that can disclose.
///
/// The withheld runs are the point. They are drawn as counted spans *in sequence*, so a
/// reader sees that the chain is continuous and that nothing was quietly dropped — the
/// difference between "private" and "deleted" is the whole credibility of the surface.
/// Hashes are present but visually subordinate: they are what makes verification possible,
/// and they are not what a person came to read.
///
/// surface: GET /record   act: none (read-only public projection)
/// S: low/reversible [construct: no state mutated]   R: n/a [construct: public by classification]
/// W: n/a   O: n/a   A: n/a   V: n/a   verdict: PASS
async fn public_record_page(State(s): State<RestState>) -> Result<Html<String>, AdminError> {
    const LIMIT: usize = 100;
    let ledger = s.ledger.lock().await;
    let all: Vec<_> = ledger.entries().to_vec();
    let total = all.len();
    drop(ledger);
    let (decisions, _scanned) = hub_lib::public_ledger::public_record(&all, LIMIT);
    let withheld: u64 = decisions.iter().filter_map(|d| d.withheld_before.as_ref().map(|w| w.count)).sum();

    let mut body = String::from("<div style=\"max-width:820px\">");
    body.push_str(&format!(
        "<h2>Governance record</h2>\
         <p>Every consequential act this chapter takes is appended to a hash-chained ledger. \
            Below are the <b>{}</b> governing acts in the most recent window, newest first, out of \
            <b>{}</b> total entries. The other <b>{}</b> entries in this window are member business \
            and disclose nothing here — they are shown as counted gaps, in sequence, and each gap \
            publishes its hash links — so the chain is checkable straight through them.</p>\
         <p class=\"muted\">Same data as <a href=\"/v1/hubs/{}/decisions\">the JSON record</a>. \
            <a href=\"/\">About this chapter</a> &middot; <a href=\"/v1/hubs/{}/law\">the law it follows</a>.</p>",
        decisions.len(), total, withheld, s.hub_id, s.hub_id,
    ));

    if decisions.is_empty() {
        body.push_str("<p class=\"muted\">No public governing acts recorded yet.</p></div>");
        return Ok(public_layout(&s.hub_name, &s.hub_id.to_string(), &body));
    }

    body.push_str("<table><thead><tr><th>#</th><th>When (UTC)</th><th>Act</th><th>Detail</th></tr></thead><tbody>");
    for d in &decisions {
        // The withheld run sits ABOVE the act it precedes, because the list is newest-first and
        // the span describes what lies between this act and the next more recent one.
        if let Some(w) = &d.withheld_before {
            body.push_str(&format!(
                "<tr><td colspan=\"4\" class=\"muted\" style=\"padding:0.5rem 0.6rem\">\
                 &#8942; <b>{}</b> entr{} withheld (#{}&ndash;#{}) &mdash; hash-linked and \
                 verifiable, not disclosed at this tier</td></tr>",
                w.count, if w.count == 1 { "y" } else { "ies" }, w.from_index, w.to_index,
            ));
        }
        let council = if d.council_authorized {
            " <span class=\"pill\">council-authorized</span>"
        } else { "" };
        body.push_str(&format!(
            "<tr><td><code>{}</code></td><td>{}</td><td><b>{}</b>{}</td><td>{}</td></tr>",
            d.index,
            d.timestamp.format("%Y-%m-%d %H:%M"),
            html_escape(&d.kind),
            council,
            html_escape(d.detail.as_deref().unwrap_or("")),
        ));
    }
    body.push_str("</tbody></table>");
    body.push_str(&format!(
        "<p class=\"muted\" style=\"margin-top:1rem\">Every entry here is hash-linked to the one \
         before it, <b>including the ones withheld</b>: each withheld run publishes its \
         hashes even though it publishes nothing about the acts. A hash discloses nothing on \
         its own, and it is exactly what lets you check that the chain runs unbroken \
         <i>through</i> the private stretches rather than stopping at them. Substitute any \
         hash inside a run and verification fails at the next link. The evidence is in \
         <a href=\"/v1/hubs/{}/decisions\">the JSON</a>.</p></div>",
        s.hub_id,
    ));
    Ok(public_layout(&s.hub_name, &s.hub_id.to_string(), &body))
}

/// `/`: a chapter's own front page when this hub runs one (PRD_CHAPTER_FRONT_PAGE), else the
/// hub's page. The hub's page stays at `/about-this-hub`, linked from the front page's footer.
async fn front_page(State(s): State<RestState>, headers: axum::http::HeaderMap) -> axum::response::Response {
    use axum::response::IntoResponse;
    if let Some(page) = crate::rest::commitments::chapter_front_page(&s).await {
        return page;
    }
    landing_page(State(s), headers).await.into_response()
}

/// `/about-this-hub`: on a chapter hub, what the tool is in plain words, for a chapter member
/// who arrived from the front page's footer (issue 1021). Every other hub, and the technical
/// reader on a chapter hub (`/about-this-hub/technical`), gets the protocol page below.
async fn about_page(State(s): State<RestState>, headers: axum::http::HeaderMap) -> axum::response::Response {
    if let Some(page) = crate::rest::commitments::chapter_about_page(&s).await {
        return page;
    }
    landing_page(State(s), headers).await.into_response()
}

async fn landing_page(State(s): State<RestState>, headers: axum::http::HeaderMap) -> Result<Html<String>, AdminError> {
    let body = landing_facts(&s, &headers).await;
    Ok(public_layout(&s.hub_name, &s.hub_id.to_string(), &body))
}

/// `/about-this-hub/technical`: the protocol page. On a chapter hub the same facts wear the
/// chapter's front-page look; every other hub keeps the page as it is.
async fn technical_page(State(s): State<RestState>, headers: axum::http::HeaderMap) -> axum::response::Response {
    use axum::response::IntoResponse;
    let facts = landing_facts(&s, &headers).await;
    if let Some(page) = crate::rest::commitments::chapter_technical_page(&s, &facts).await {
        return page;
    }
    public_layout(&s.hub_name, &s.hub_id.to_string(), &facts).into_response()
}

/// The protocol page's facts, without the page around them.
async fn landing_facts(s: &RestState, headers: &axum::http::HeaderMap) -> String {
    // B1: the page is a REFERENCE UI over the public projection, not a second description of
    // the chapter. Every fact below comes from `chapter_profile`, the same value
    // `GET /v1/hubs/:id/chapter` serializes — so HTML and JSON cannot disagree about
    // disclosure, which is the acceptance criterion this page exists to meet. Adding a fact
    // here means adding it to the projection, where the allowlist is.
    let law_guard = s.law.read().await;
    let admission = crate::rest::admission_posture(law_guard.as_ref());
    let projected = {
        let ledger = s.ledger.lock().await;
        HubState::project(&ledger)
    };
    let c = hub_lib::public_chapter::chapter_profile(
        s.hub_id, &s.hub_name, &projected, law_guard.as_ref(), s.is_locked(), admission,
    );
    drop(law_guard);

    let status = if c.locked {
        r#"<span class="pill pill-warn">🔒 sealed</span> The vault is locked, so most routes answer 503 until an operator ignites it. This is a safety posture, not an outage."#
    } else {
        r#"<span class="pill">open</span> The hub is running and accepting sealed requests."#
    };
    // Three states, never two: law present, no law loaded, and SEALED. Collapsing the third
    // into the second is what made a locked hub advertise open admission.
    let law_line = match &c.law {
        Some(l) if l.present => format!(
            "Version <b>{}</b> &mdash; {} norm{}, {} procedure{}. <a href=\"{}\">Read the law in force</a>.",
            html_escape(l.version.as_deref().unwrap_or("?")),
            l.norms, if l.norms == 1 { "" } else { "s" },
            l.procedures, if l.procedures == 1 { "" } else { "s" },
            html_escape(&c.links.law),
        ),
        Some(_) => "<span class=\"pill pill-warn\">no law loaded</span> Nothing constrains admission \
                    here yet, so requests are allowed by default. That is a real state, not a missing \
                    page.".to_string(),
        None => "<span class=\"pill pill-warn\">sealed</span> The law is encrypted with the vault \
                 and cannot be read until an operator ignites this hub.".to_string(),
    };
    let admission_line = match &c.admission {
        Some(a) => a.describe().to_string(),
        None => "Not disclosed while the vault is sealed. The chapter's admission rule is part of \
                 its law, and the law is encrypted &mdash; so this page will not guess at it."
                 .to_string(),
    };
    let charter_line = match &c.charter_hash {
        Some(h) => format!(
            "<dt>Charter</dt><dd><code>{}</code> <span class=\"muted\">— the hash of the founding \
             charter. Compare it against any copy you were handed.</span></dd>",
            html_escape(h)
        ),
        // ABSENT IS NOT UNFOUNDED. A sealed hub has an empty projection, so a missing
        // charter hash means "cannot say" far more often than "never founded".
        None if c.locked => "<dt>Charter</dt><dd class=\"muted\">sealed &mdash; not disclosed while the vault is locked</dd>".to_string(),
        None => "<dt>Charter</dt><dd class=\"muted\">not yet founded</dd>".to_string(),
    };

    let body = format!(
        r#"<div style="max-width:760px">
<h2>About this chapter</h2>
<p>A <strong>Web4 chapter</strong> — a self-governing society with its own law, its own members,
   and an append-only record of every consequential act it takes. This page is the whole of what
   it discloses publicly.</p>

<dl class="grid">
  <dt>Status</dt><dd>{status}</dd>
  <dt>Society</dt><dd><code>{hub_id}</code></dd>
  {charter_line}
  <dt>Law</dt><dd>{law_line}</dd>
  <dt>Joining</dt><dd>{admission}</dd>
</dl>

<h3>What has this chapter decided?</h3>
<p>Every consequential act is written to a hash-chained ledger. The public record shows the
   governing acts in sequence; member business stays private, and where it does, the record says
   so and stays continuous rather than silently skipping.</p>
<p><a class="button" href="/record">Read the governance record</a></p>

<h3>Joining</h3>
<ol>
  <li><strong>Install Hestia</strong>, the local app that holds your identity and speaks to this hub.<br>
      <a class="button" href="https://github.com/dp-web4/hestia/releases">Download Hestia</a></li>
  <li><strong>Request citizenship</strong>: <code>hestia connect-hub {origin}</code></li>
</ol>

<h3>Machine-readable</h3>
<ul>
  <li><a href="/v1/hubs/{hub_id}/chapter">This page as JSON</a> — the same projection this page reads</li>
  <li><a href="{decisions}">The governance record as JSON</a></li>
  <li><a href="{descriptor}">Hub descriptor</a></li>
</ul>

<p class="muted">Operators: the dashboard is on the loopback operator plane (<code>/admin</code>).</p>
</div>"#,
        hub_id = html_escape(&c.hub_id),
        // The real address, not a `<this-host>` placeholder. `public_origin` prefers the
        // configured HUB_PUBLIC_BASE_URL; the Host fallback is reflected only to the reader
        // who sent it, and escaped.
        origin = html_escape(&crate::rest::public_origin(&headers)),
        status = status,
        charter_line = charter_line,
        law_line = law_line,
        admission = admission_line,
        decisions = html_escape(&c.links.decisions),
        descriptor = html_escape(&c.links.descriptor),
    );
    body
}


/// F0.3 (R7c): the deploy-ratification block for the operator surface.
///
/// Two independently-produced records are compared: what this binary attests
/// about itself (compile-time stamp) and what the supervisor recorded as
/// approved. Both arms render — the RUNNING one, and the STAGED one at the
/// exec path, which answers before a restart makes an unratified artifact the
/// running one.
///
/// Fail-closed in rendering as well as in logic: `unknown` gets the warning
/// pill, not a neutral one. An operator scanning this page must not read
/// "we could not check" as "checked and fine".
fn ratified_block(s: &RestState) -> String {
    use hub_lib::ratified::{self, DeployVerdict};
    let path = s.paths.ratified_manifest();
    let (manifest, read_err) = match ratified::RatifiedManifest::read(&path) {
        Ok(m) => (m, None),
        Err(e) => (None, Some(e.to_string())),
    };
    // The RUNNING arm decides on the executing image's bytes when the manifest
    // pins a digest — commit identity is provenance, artifact identity is the
    // ratification claim.
    //
    // Hashing the image is ~20 MB read + digest (12-36 ms measured) and runs
    // SYNCHRONOUSLY inside an async handler, so it is computed only when a
    // manifest actually pins a digest to compare against. Without one,
    // `evaluate_running` returns before ever looking at it — which is every
    // seat that has not been ratified yet, i.e. the common case today.
    let running_digest = if ratified::is_artifact_pinned(manifest.as_ref()) {
        ratified::running_image_sha256()
    } else {
        None
    };
    let running = ratified::evaluate_running(
        &hub_lib::build_info::BUILD, running_digest.as_deref(), manifest.as_ref());
    // The STAGED arm answers "what will the supervisor execute next?" — which
    // only the supervisor's configured path can answer. Falling back to this
    // process's own image would label a fact about the PRESENT as a fact about
    // the NEXT restart, which is precisely the substitution this check exists
    // to catch. Unconfigured ⇒ Unknown, never inferred.
    let staged = match std::env::var("HUB_EXEC_PATH") {
        Ok(p) if !p.trim().is_empty() => {
            let path = std::path::PathBuf::from(p);
            let digest = ratified::file_sha256(&path);
            ratified::evaluate_staged(digest.as_deref(), manifest.as_ref())
        }
        _ => DeployVerdict::Unknown {
            reason: "HUB_EXEC_PATH is not set, so the artifact the supervisor will execute on restart \
                     is not known to this process — it is NOT assumed to be the running image"
                .to_string(),
        },
    };

    let pill = |v: &DeployVerdict| match v {
        DeployVerdict::Current => r#"<span class="pill">current</span>"#.to_string(),
        DeployVerdict::Stale { .. } => r#"<span class="pill pill-warn">STALE</span>"#.to_string(),
        DeployVerdict::Unknown { .. } => r#"<span class="pill pill-warn">unknown</span>"#.to_string(),
    };
    let detail = |v: &DeployVerdict| v.detail()
        .map(|d| format!(" <span class=\"muted\">— {}</span>", html_escape(d)))
        .unwrap_or_default();

    let b = &hub_lib::build_info::BUILD;
    let mut out = String::from("<h3>Deploy ratification</h3><dl>");
    // A commit-only `current` must not read as "these are the ratified bytes".
    let claim_note = if running.is_current() && !ratified::is_artifact_pinned(manifest.as_ref()) {
        " <span class=\"muted\">(commit-level only — no artifact digest ratified)</span>"
    } else {
        ""
    };
    out.push_str(&format!(
        "<dt>Running</dt><dd>{}{}{}</dd>", pill(&running), detail(&running), claim_note));
    out.push_str(&format!(
        "<dt>Staged at exec path</dt><dd>{}{}</dd>", pill(&staged), detail(&staged)));
    out.push_str(&format!(
        "<dt>This binary</dt><dd><code>{}</code> ({:?}, built {})</dd>",
        html_escape(b.git_sha_short), b.provenance, html_escape(b.built_at)));
    match (&manifest, &read_err) {
        (Some(m), _) => out.push_str(&format!(
            "<dt>Ratified</dt><dd><code>{}</code>{}{}</dd>",
            html_escape(&m.ratified_git_sha),
            m.ratified_by.as_deref().map(|w| format!(" by {}", html_escape(w))).unwrap_or_default(),
            m.ratified_at.as_deref().map(|a| format!(" at {}", html_escape(a))).unwrap_or_default())),
        (None, Some(e)) => out.push_str(&format!(
            "<dt>Ratified</dt><dd><span class=\"pill pill-warn\">manifest unreadable</span> \
             <span class=\"muted\">— {}</span></dd>", html_escape(e))),
        (None, None) => out.push_str(&format!(
            "<dt>Ratified</dt><dd><span class=\"muted\">no manifest at {}</span></dd>",
            html_escape(&path.display().to_string()))),
    }
    out.push_str("</dl>");
    out
}

async fn overview(State(s): State<RestState>) -> Result<Html<String>, AdminError> {
    let ledger = s.ledger.lock().await;
    let projected = HubState::project(&*ledger);
    let entries = ledger.entries();
    let head_hash = ledger.head_hash().to_string();
    let backend = ledger.backend_kind().as_str();
    let ledger_len = entries.len();
    let last_20: Vec<_> = entries.iter().rev().take(20).cloned().collect();
    drop(ledger);

    let society = s.society().await?;
    let law_guard = s.law.read().await;
    let (law_version, norms, procedures) = match &*law_guard {
        Some(l) => (l.version.clone(), l.norms.len(), l.procedures.len()),
        None => ("(none set)".into(), 0, 0),
    };
    drop(law_guard);

    let mut body = String::new();
    body.push_str("<h2>Hub identity</h2><dl class=\"grid\">");
    body.push_str(&format!("<dt>Society LCT</dt><dd>{}</dd>", s.hub_id));
    body.push_str(&format!("<dt>Sovereign LCT</dt><dd>{}</dd>", s.sovereign_lct_id));
    body.push_str(&format!(
        "<dt>Sovereign mode</dt><dd>{:?}</dd>",
        s.signer.signer_kind()
    ));
    body.push_str(&format!("<dt>Charter hash</dt><dd>{}</dd>", html_escape(&society.charter_hash)));
    body.push_str(&format!("<dt>Metabolic state</dt><dd>{:?}</dd>", society.state));
    body.push_str(&format!("<dt>Ledger backend</dt><dd>{}</dd>", backend));
    body.push_str(&format!("<dt>Ledger length</dt><dd>{}</dd>", ledger_len));
    body.push_str(&format!("<dt>Head hash</dt><dd>{}</dd>", html_escape(&head_hash)));
    body.push_str("</dl>");

    // F0.3 (R7c): is this seat running what the society ratified? Placed high
    // on the overview, next to identity — an operator who reads no further
    // still sees whether the thing they are administering is the approved
    // build. (A verdict rendered somewhere nobody looks is not filed.)
    body.push_str(&ratified_block(&s));

    body.push_str("<h2>Membership</h2><dl class=\"grid\">");
    body.push_str(&format!("<dt>Members</dt><dd>{}</dd>", projected.member_count()));
    body.push_str(&format!("<dt>Member pubkeys pinned</dt><dd>{}</dd>", projected.member_pubkeys.len()));
    body.push_str(&format!("<dt>Skills declared</dt><dd>{}</dd>", projected.skill_index.len()));
    body.push_str("</dl>");

    body.push_str("<h2>Law</h2><dl class=\"grid\">");
    body.push_str(&format!("<dt>Version</dt><dd>{}</dd>", html_escape(&law_version)));
    body.push_str(&format!("<dt>Norms</dt><dd>{}</dd>", norms));
    body.push_str(&format!("<dt>Procedures</dt><dd>{}</dd>", procedures));
    body.push_str("</dl>");

    body.push_str("<h2>Recent acts (last 20)</h2>");
    body.push_str(&render_ledger_table(&last_20));

    Ok(layout(&s, "Overview", &body))
}

pub(crate) async fn members(State(s): State<RestState>) -> Result<Html<String>, AdminError> {
    let ledger = s.ledger.lock().await;
    let projected = HubState::project(&*ledger);
    drop(ledger);

    let mut body = String::from("<h2>Members</h2>");
    if projected.members.is_empty() {
        body.push_str("<p class=\"muted\">No members.</p>");
    } else {
        body.push_str("<table><thead><tr><th>LCT</th><th>Name</th><th>Skills</th><th>Has pubkey</th></tr></thead><tbody>");
        for m in projected.members.values() {
            let name = m.name.as_deref().unwrap_or("(unnamed)");
            // Skills are member-declared free text (`declare_skill` is a
            // member-self act — rest.rs `EnvelopeAction::DeclareSkill`), and the
            // projection only lowercases them. This page shares an origin with
            // the Sovereign-signing `/admin/api/*` writes (both merged into the
            // one operator app in main.rs), so an unescaped skill is a member →
            // Sovereign escalation, not a cosmetic bug. Escape at render.
            let skills = if m.skills.is_empty() {
                "<span class=\"muted\">none</span>".to_string()
            } else {
                m.skills.iter().map(|s| html_escape(s)).collect::<Vec<_>>().join(", ")
            };
            // "Has pubkey" must answer "can this member's envelopes verify?",
            // and `member_pubkeys` is only ONE of the three sources the resolver
            // is seeded from at startup (rest.rs `RestState::new`). Two keyed
            // classes are absent from it by construction:
            //   - the Sovereign, whose key comes from the identity store/vault
            //     and is inserted into the resolver directly; it is never a
            //     MemberAdded pubkey, so it never lands in `member_pubkeys`.
            //   - council holders, whose key lands in `council_pubkeys`
            //     (state.rs `CouncilMemberAdded`) while the same handler adds
            //     them to `members` — so they get a member row and no key.
            // Reading the raw map warns on both forever. Ask the same question
            // the resolver does.
            let pk_pill = if projected.member_pubkeys.contains_key(&m.lct_id) {
                "<span class=\"pill\">yes</span>"
            } else if m.lct_id == s.sovereign_lct_id {
                "<span class=\"pill\">yes (sovereign key)</span>"
            } else if projected.council_pubkeys.contains_key(&m.lct_id) {
                "<span class=\"pill\">yes (council key)</span>"
            } else {
                // Genuinely unkeyed: this member cannot open a sealed channel
                // and cannot self-repair — both self-service paths short-circuit
                // on `already_member` before pinning anything (rest.rs
                // `request_citizenship` / `/members/join`). Only an operator
                // re-key clears it. NOT a legacy-only state, so the old
                // "(pre-V2-12)" label told the operator this could not have been
                // created recently. Every minting path now *accepts* a pubkey
                // (`--pubkey-hex`, `/tools/add_member`, the Sovereign
                // `AddMember` action) and warns when one is omitted — but the
                // field is still optional for back-compat, so this row is
                // reachable by a caller that declines to key at mint.
                "<span class=\"pill pill-warn\">no (operator re-key needed)</span>"
            };
            body.push_str(&format!(
                "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
                m.lct_id,
                html_escape(name),
                skills,
                pk_pill,
            ));
        }
        body.push_str("</tbody></table>");
    }

    Ok(layout(&s, "Members", &body))
}

/// The council's quorum as every PUBLIC page renders it: N established, O occupied, M
/// required, and whether the body can presently reach a verdict (ruled 2026-09-10, PRD
/// Sprint 3). One renderer over [`hub_lib::council_mirror::authoritative_quorum`], because the
/// roles page and the council page used to compute these numbers separately — and disagreed:
/// one counted holders without the founding Sovereign, one with, and one still said the
/// threshold was "recorded only" long after council mode began enforcing it.
fn council_quorum_panel(q: hub_lib::state::SeatQuorum) -> String {
    let reach = if q.reachable() {
        "<span class=\"pill\">quorum reachable</span>"
    } else {
        "<span class=\"pill pill-warn\">quorum currently unreachable</span>"
    };
    let mode = if q.required < 2 {
        "<span class=\"pill\">single-signer mode — propose flow optional</span>"
    } else {
        "<span class=\"pill\">council enforcement active — single-signer governed writes are refused</span>"
    };
    format!(
        "<dt>Seats</dt><dd>{} established · {} occupied · {} required {reach}</dd>\
         <dt>Threshold</dt><dd>{}-of-{} {mode}</dd>",
        q.established, q.occupied, q.required, q.required, q.established,
    )
}

async fn roles(State(s): State<RestState>) -> Result<Html<String>, AdminError> {
    let society = s.society().await?;
    let ledger = s.ledger.lock().await;
    let projected = HubState::project(&*ledger);
    drop(ledger);

    let mut body = String::from("<h2>Role assignments</h2>");
    if society.roles.is_empty() {
        body.push_str("<p class=\"muted\">No roles assigned.</p>");
    } else {
        body.push_str("<table><thead><tr><th>Role</th><th>Role LCT</th><th>Filled by</th></tr></thead><tbody>");
        let mut entries: Vec<_> = society.roles.iter().collect();
        entries.sort_by(|a, b| a.0.cmp(b.0));
        for (role_key, assignment) in entries {
            body.push_str(&format!(
                "<tr><td>{}</td><td>{}</td><td>{}</td></tr>",
                html_escape(role_key),
                assignment.role_lct_id,
                assignment.filling_entity_lct_id,
            ));
        }
        body.push_str("</tbody></table>");
    }

    body.push_str("<h2 style=\"margin-top:2rem\">Sovereign Council</h2>");
    body.push_str("<dl class=\"grid\">");
    body.push_str(&format!("<dt>Founding Sovereign</dt><dd>{}</dd>", society.founder_lct_id));
    body.push_str(&format!("<dt>Active sovereign</dt><dd>{}</dd>", s.sovereign_lct_id));
    if society.founder_lct_id != s.sovereign_lct_id {
        body.push_str("<dt>Note</dt><dd><span class=\"pill pill-warn\">sovereignty has rotated since founding</span></dd>");
    }
    body.push_str(&council_quorum_panel(
        hub_lib::council_mirror::authoritative_quorum(&projected, s.sovereign_lct_id)));
    body.push_str("</dl>");

    if !projected.council_holders.is_empty() {
        body.push_str("<table style=\"margin-top:0.6rem\"><thead><tr><th>Holder LCT</th><th>Name</th><th>Pubkey pinned</th></tr></thead><tbody>");
        for holder in &projected.council_holders {
            let name = projected.members.get(holder)
                .and_then(|m| m.name.clone())
                .unwrap_or_else(|| "(unnamed)".into());
            let pk_pill = if projected.council_pubkeys.contains_key(holder) {
                "<span class=\"pill\">yes</span>"
            } else {
                "<span class=\"pill pill-warn\">no</span>"
            };
            body.push_str(&format!(
                "<tr><td>{}</td><td>{}</td><td>{}</td></tr>",
                holder, html_escape(&name), pk_pill,
            ));
        }
        body.push_str("</tbody></table>");
    }

    Ok(layout(&s, "Roles", &body))
}

/// CHANNELS — every addressable surface of this society (PRD_CHAPTER_DELIVERY §4.5,
/// dp 2026-09-01). Placeholder: the shape is decided, the surface is not built.
///
/// It is on the PUBLIC nav deliberately. A chapter's channels are as public as its roles
/// and its law — how to reach it is the first thing a stranger needs, and the tier-1 answer
/// ("this chapter has a Discord") discloses nothing a member would not put on a poster.
async fn channels(State(s): State<RestState>) -> Result<Html<String>, AdminError> {
    let body = r#"
      <h2>Channels</h2>
      <p class="pill">not yet implemented</p>
      <p>One place for every way the world reaches this chapter, and reads it: its
         <b>social and contact channels</b> (Discord, Slack, Matrix, Meetup, a mailing list,
         a site) and its <b>witness log</b> &mdash; the chapter's own record is a channel too.</p>
      <p><b>Access is tiered</b>, each level answering a deeper question:</p>
      <ul>
        <li><b>public</b> &mdash; that it exists, and that acts occurred <span class="muted">(live now: the public decision record)</span></li>
        <li><b>member</b> &mdash; the address, or who took part</li>
        <li><b>governance</b> &mdash; the substance and the outcome</li>
      </ul>
      <p>You reach a deeper level by asking through a role that can grant it &mdash; and the
         asking is recorded too.</p>
      <p class="muted">Spec: <code>docs/PRD_CHAPTER_DELIVERY.md</code> &sect;4.5</p>
    "#;
    Ok(layout(&s, "Channels", body))
}

/// The chapter's own roster is live; federation with *other* chapters is not.
///
/// Two different questions share this page on purpose. "Who is in this chapter"
/// is answered from the ledger, now. "Which other chapters do we recognise" has
/// no answer at all -- there is no peer-hub protocol, no registry, and no way to
/// discover a chapter except by being handed its URL. Splitting them into two
/// screens would let a reader assume the second was merely empty rather than
/// absent.
async fn hubs(State(s): State<RestState>) -> Result<Html<String>, AdminError> {
    use hub_lib::state::JoinStatus;
    let ledger = s.ledger.lock().await;
    let projected = HubState::project(&*ledger);
    drop(ledger);

    let members = projected.members.len();
    let pending = projected
        .pending_joins
        .values()
        .filter(|j| j.status == JoinStatus::Pending)
        .count();

    let body = format!(
        r#"
      <h2>This chapter</h2>
      <p>{members} member{ms} &middot; {pending} join request{ps} awaiting review.</p>
      <p><a href="/admin/members">Members</a> &mdash; who is enrolled, and whether their
         key is pinned. <a href="/admin/joins">Joins</a> &mdash; who has asked, and how each
         request was resolved.</p>

      <h2>Other chapters</h2>
      <p class="pill">not yet implemented</p>
      <p>A chapter is not meant to be alone. Federation is how one recognises another:
         a shared roster of peer hubs, so a member of one can be introduced to another
         without either chapter surrendering its own law.</p>
      <p>Four acts, none of which exist yet:</p>
      <ul>
        <li><b>discover</b> &mdash; find a chapter you were not handed a URL for.
            There is no registry; today a hub is reachable only by address.</li>
        <li><b>apply</b> &mdash; ask a peer chapter to recognise this one.</li>
        <li><b>withdraw</b> &mdash; end that recognition from this side.
            <span class="muted">Note the same gap exists for people: a member cannot
            leave this chapter either &mdash; only an operator can remove them
            (<a href="https://github.com/dp-web4/web4/issues/804">#804</a>,
            PRD R8.2 <i>exit without penalty</i>).</span></li>
        <li><b>remove from list</b> &mdash; forget a peer's address locally, which is
            <i>not</i> the same as ending recognition, and must never be shown as if
            it were.</li>
      </ul>
      <p>Each act is a witnessed decision, not a config edit &mdash; recognising a peer
         chapter changes who this chapter will vouch for, so it belongs in the ledger
         where anyone can see it happen.</p>
      <p class="muted">Spec: <code>docs/PRD_HUB_V2_FEDERATED.md</code></p>
    "#,
        members = members,
        ms = if members == 1 { "" } else { "s" },
        pending = pending,
        ps = if pending == 1 { "" } else { "s" },
    );
    Ok(layout(&s, "Hubs", &body))
}

async fn ledger_list(State(s): State<RestState>) -> Result<Html<String>, AdminError> {
    let ledger = s.ledger.lock().await;
    let entries: Vec<_> = ledger.entries().iter().rev().take(200).cloned().collect();
    drop(ledger);

    let body = format!(
        "<h2>Ledger ({} entries shown, newest first)</h2>{}",
        entries.len(),
        render_ledger_table(&entries),
    );
    Ok(layout(&s, "Ledger", &body))
}

async fn ledger_detail(
    State(s): State<RestState>,
    Path(index): Path<u64>,
) -> Result<Html<String>, AdminError> {
    let ledger = s.ledger.lock().await;
    let entry = ledger.entries().iter().find(|e| e.index == index).cloned();
    drop(ledger);

    let entry = entry.ok_or_else(|| {
        AdminError(StatusCode::NOT_FOUND, format!("no ledger entry at index {}", index))
    })?;

    let event_json = serde_json::to_string_pretty(&entry.event)
        .map_err(|e| AdminError::internal(e.to_string()))?;

    let proposal_ref_html = match entry.proposal_ref {
        Some(id) => format!(
            "<dt>Proposal</dt><dd><a href=\"/admin/council\">{}</a> \
             <span class=\"pill\">council-authorized</span></dd>",
            id,
        ),
        None => String::new(),
    };
    let body = format!(
        "<h2>Entry #{}</h2><dl class=\"grid\">\
         <dt>Index</dt><dd>{}</dd>\
         <dt>Timestamp</dt><dd>{}</dd>\
         <dt>Actor LCT</dt><dd>{}</dd>\
         <dt>Event kind</dt><dd>{}</dd>\
         {}\
         <dt>Prev hash</dt><dd>{}</dd>\
         <dt>Entry hash</dt><dd>{}</dd>\
         <dt>Signature</dt><dd>{}</dd>\
         </dl>\
         <h2>Event payload</h2><pre>{}</pre>",
        index,
        entry.index,
        entry.timestamp,
        entry.actor_lct_id,
        entry.event.kind(),
        proposal_ref_html,
        html_escape(&entry.prev_hash),
        html_escape(&entry.entry_hash),
        html_escape(&entry.signature),
        html_escape(&event_json),
    );
    Ok(layout(&s, &format!("Entry #{}", index), &body))
}

async fn council(State(s): State<RestState>) -> Result<Html<String>, AdminError> {
    use hub_lib::proposal::ProposalStatus;
    let ledger = s.ledger.lock().await;
    let projected = HubState::project(&*ledger);
    drop(ledger);
    // A backend that does not store proposals is a MISSING CAPABILITY, not an
    // internal error. This page used to call `list_proposals()` unconditionally;
    // on the sqlite backend that bails, and the operator got
    // `500 internal error ... reference=f17cd53e` on a plain nav link — an error
    // shape that says "something broke, look in the log" about a hub working
    // exactly as built. Everything else on this page comes from the ledger
    // projection and is perfectly renderable, so the page now renders.
    let store = s.open_store().await
        .map_err(|e| AdminError::internal(e.to_string()))?;
    let supported = store.supports_proposals();
    let proposals = if supported {
        store.list_proposals().await
            .map_err(|e| AdminError::internal(e.to_string()))?
    } else {
        Vec::new()
    };
    drop(store);

    let mut body = String::from("<h2>Sovereign Council proposals</h2><dl class=\"grid\">");
    let quorum = hub_lib::council_mirror::authoritative_quorum(&projected, s.sovereign_lct_id);
    let m = quorum.required;
    body.push_str(&council_quorum_panel(quorum));
    if supported {
        body.push_str(&format!("<dt>Proposals on record</dt><dd>{}</dd>", proposals.len()));
    } else {
        body.push_str("<dt>Proposals on record</dt><dd><span class=\"pill pill-warn\">not stored by this backend</span></dd>");
    }
    body.push_str("</dl>");

    if !supported {
        body.push_str(
            "<p class=\"pill pill-warn\">council proposals are not implemented on this backend</p>\
             <p>The threshold and holders above are real — they come from the ledger, and council \
             <i>enforcement</i> works. What is missing is <b>storage for proposals in flight</b>: this \
             hub's storage backend has not implemented the four proposal methods, so a proposal cannot \
             be opened, signed toward threshold, or listed here.</p>\
             <p>The file, sqlite and DynamoDB backends all store proposals (web4#810). Seeing this \
             page means the hub is on a backend that does not, and multi-signer council governance \
             cannot be exercised on it until that backend implements them.</p>"
        );
    } else if proposals.is_empty() {
        body.push_str("<p class=\"muted\">No proposals yet. POST a council_propose envelope to /v1/hubs/{id}/council/propose to create one.</p>");
    } else {
        body.push_str("<table><thead><tr><th>Proposal</th><th>Act</th><th>Proposer</th><th>Votes</th><th>Status</th><th>Proposed</th><th>Expires</th></tr></thead><tbody>");
        for p in &proposals {
            let votes = p.unique_signers().len();
            let status_html = match &p.status {
                ProposalStatus::Open => format!(
                    "<span class=\"pill\">open ({}/{})</span>",
                    votes.min(m as usize), m,
                ),
                ProposalStatus::Committed { entry_index, .. } => format!(
                    "<span class=\"pill\">committed → <a href=\"/admin/ledger/{}\">#{}</a></span>",
                    entry_index, entry_index,
                ),
                ProposalStatus::Rejected { reason } => format!(
                    "<span class=\"pill pill-warn\">rejected: {}</span>",
                    html_escape(reason),
                ),
                ProposalStatus::Expired => "<span class=\"pill pill-warn\">expired</span>".into(),
            };
            body.push_str(&format!(
                "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
                short(&p.id),
                p.proposed_event.kind(),
                short(&p.proposed_by),
                votes,
                status_html,
                p.proposed_at.format("%Y-%m-%d %H:%M:%S UTC"),
                p.expires_at.format("%Y-%m-%d %H:%M:%S UTC"),
            ));
        }
        body.push_str("</tbody></table>");
    }

    Ok(layout(&s, "Council", &body))
}

async fn pairs(State(s): State<RestState>) -> Result<Html<String>, AdminError> {
    use hub_lib::state::PairStatus;
    let ledger = s.ledger.lock().await;
    let projected = HubState::project(&*ledger);
    drop(ledger);

    let now = chrono::Utc::now();
    let mut body = String::from("<h2>LCT paired channels</h2>");
    body.push_str(&format!(
        "<dl class=\"grid\"><dt>Total pairs on ledger</dt><dd>{}</dd>\
         <dt>Active right now</dt><dd>{}</dd>\
         <dt>Pending</dt><dd>{}</dd>\
         <dt>Revoked or expired</dt><dd>{}</dd></dl>",
        projected.pairs.len(),
        projected.pairs.values().filter(|p| p.effective_status(now) == "active").count(),
        projected.pairs.values().filter(|p| p.effective_status(now) == "pending").count(),
        projected.pairs.values()
            .filter(|p| matches!(p.effective_status(now), "revoked" | "expired"))
            .count(),
    ));

    if projected.pairs.is_empty() {
        body.push_str("<p class=\"muted\">No pairs on record. \
            POST a pair_request envelope to /v1/hubs/{id}/pairs/request.</p>");
    } else {
        body.push_str(
            "<table><thead><tr>\
             <th>Pair</th><th>Initiator → Counterparty</th><th>Purpose</th>\
             <th>Status</th><th>Proposed</th><th>Confirmed</th><th>Msgs</th>\
             </tr></thead><tbody>"
        );
        // Newest-first
        let mut pairs: Vec<_> = projected.pairs.values().collect();
        pairs.sort_by(|a, b| b.proposed_at.cmp(&a.proposed_at));
        for p in pairs {
            let eff = p.effective_status(now);
            let pill_class = match eff {
                "active" => "pill",
                "pending" => "pill",
                _ => "pill pill-warn",
            };
            let revoke_detail = match &p.revocation_kind {
                Some(k) => format!(" ({:?})", k),
                None => String::new(),
            };
            body.push_str(&format!(
                "<tr><td>{}</td><td>{} → {}</td><td>{}</td>\
                 <td><span class=\"{}\">{}{}</span></td>\
                 <td>{}</td><td>{}</td><td>{}</td></tr>",
                short(&p.id),
                short(&p.initiator),
                short(&p.counterparty),
                html_escape(&p.purpose),
                pill_class,
                eff,
                html_escape(&revoke_detail),
                p.proposed_at.format("%Y-%m-%d %H:%M:%S UTC"),
                p.confirmed_at.map(|t| t.format("%H:%M:%S UTC").to_string())
                    .unwrap_or_else(|| "—".into()),
                p.message_count,
            ));
        }
        body.push_str("</tbody></table>");
        body.push_str(
            "<p class=\"muted\" style=\"margin-top:1rem\">\
             Sprint D will increment the Msgs column as relayed messages flow. \
             Today the column tracks 0 for all pairs.</p>"
        );
    }

    Ok(layout(&s, "Pairs", &body))
}

async fn law(State(s): State<RestState>) -> Result<Html<String>, AdminError> {
        let store = s.open_store().await?;
    let yaml = store.read_law().await?;

    let mut body = String::from("<h2>Hub law</h2>");
    match yaml {
        None => {
            body.push_str(
                "<p class=\"muted\">No law set. Open-admission applies by default.</p>\
                 <p>Set one via <code>hub set-law &lt;hub-dir&gt; law.yaml</code>, \
                 then <code>POST /v1/admin/reload-law</code> on the operator plane \
                 (<code>127.0.0.1:8772</code>).</p>",
            );
        }
        Some(yaml) => {
            // Provenance of the most recent amendment, surfaced from the witnessed
            // LawAmended entry so it's inspectable here (no ledger-digging).
            let last_amend = {
                let ledger = s.ledger.lock().await;
                ledger.entries().iter().rev().find_map(|e| match &e.event {
                    HubEvent::LawAmended { amended_by, .. } => Some((e.timestamp, *amended_by)),
                    _ => None,
                })
            };
            let amended = match last_amend {
                Some((ts, by)) => format!(
                    "<dt>Last amended</dt><dd>{} <span class=\"muted\">by {}</span></dd>",
                    ts.format("%Y-%m-%d %H:%M UTC"), short(&by),
                ),
                None => "<dt>Last amended</dt><dd class=\"muted\">never (genesis law)</dd>".to_string(),
            };
            let law_guard = s.law.read().await;
            if let Some(l) = &*law_guard {
                body.push_str(&format!(
                    "<dl class=\"grid\"><dt>Version</dt><dd>{}</dd>{}\
                     <dt>Norms</dt><dd>{}</dd><dt>Procedures</dt><dd>{}</dd>\
                     <dt>Escalation triggers</dt><dd>{}</dd></dl>",
                    html_escape(&l.version),
                    amended,
                    l.norms.len(),
                    l.procedures.len(),
                    l.escalation.len(),
                ));
            }
            drop(law_guard);
            body.push_str("<h2>Raw YAML</h2><pre>");
            body.push_str(&html_escape(&yaml));
            body.push_str("</pre>");
        }
    }
    // With no law, or a law that names none, every kind has its default: listed either way.
    body.push_str(&link_lifetimes_table(&crate::rest::commitments::link_rules(&s).await));
    Ok(layout(&s, "Law", &body))
}

/// The law page's table of link lifetimes (PRD_JOINED_SITE_ROLE_SCOPED_VISIBILITY R10): every
/// kind, its value now, whether the law sets it or it is the default, and its bounds.
fn link_lifetimes_table(rules: &hub_lib::link_lifetimes::LinkLifetimesPolicy) -> String {
    let mut out = String::from("<h2>How long links work</h2>\
        <table><thead><tr><th>Link</th><th>Works</th><th>Set by</th><th>Bounds</th></tr></thead><tbody>");
    for r in rules.rows() {
        let works = match r.lifetime {
            hub_lib::link_lifetimes::Lifetime::UntilUsed => "until used, or replaced by a newer reminder".to_string(),
            l => format!("for {}", l.spoken()),
        };
        let roles: Vec<String> = r.by_role.iter().map(|(role, l)| format!("{role}: {}", l.spoken())).collect();
        out.push_str(&format!(
            "<tr><td><code>{kind}</code><br><span class=\"muted\">{what}</span></td><td>{works}{roles}</td>\
             <td>{set}</td><td>{min} to {max}{open}</td></tr>",
            kind = html_escape(r.kind.as_str()), what = html_escape(r.what), works = html_escape(&works),
            roles = if roles.is_empty() { String::new() } else { format!("<br><span class=\"muted\">{}</span>", html_escape(&roles.join(", "))) },
            set = if r.set_in_law { "law" } else { "default" },
            min = html_escape(&r.min.to_string()), max = html_escape(&r.max.to_string()),
            open = if r.until_used_allowed { ", or until_used" } else { "" }));
    }
    out.push_str("</tbody></table><p class=\"muted\">A change is an amendment of this law, recorded on the ledger \
        (operator plane: <code>POST /admin/api/link-lifetimes</code>).</p>");
    out
}

// ---------- shared bits ----------

fn render_ledger_table(entries: &[hub_lib::ledger::LedgerEntry]) -> String {
    if entries.is_empty() {
        return "<p class=\"muted\">No entries.</p>".into();
    }
    let mut out = String::from(
        "<table><thead><tr><th>#</th><th>Kind</th><th>Actor</th><th>When</th><th>Summary</th></tr></thead><tbody>",
    );
    for e in entries {
        let council_pill = if e.proposal_ref.is_some() {
            " <span class=\"pill\">council</span>"
        } else {
            ""
        };
        out.push_str(&format!(
            "<tr><td><a href=\"/admin/ledger/{idx}\">#{idx}</a>{pill}</td>\
             <td>{kind}</td><td>{actor}</td><td>{ts}</td><td>{summary}</td></tr>",
            idx = e.index,
            pill = council_pill,
            kind = e.event.kind(),
            actor = e.actor_lct_id,
            ts = e.timestamp.format("%Y-%m-%d %H:%M:%S UTC"),
            summary = event_summary(&e.event),
        ));
    }
    out.push_str("</tbody></table>");
    out
}

fn event_summary(event: &HubEvent) -> String {
    match event {
        HubEvent::Genesis { hub_name, .. } => format!("Founded \"{}\"", html_escape(hub_name)),
        HubEvent::MemberAdded { member_lct_id, member_name, member_pubkey_hex, .. } => {
            let name = member_name.as_deref().unwrap_or("(unnamed)");
            let pk = if member_pubkey_hex.is_some() { " · self-signed" } else { "" };
            format!("Member {} added{}", html_escape(name), pk)
                + &format!(" <span class=\"muted\">[{}]</span>", short(member_lct_id))
        }
        HubEvent::RoleCreated { role_lct_id, role, parent_role_lct_id, .. } => format!(
            "Role {:?} created as {}{}",
            role,
            short(role_lct_id),
            parent_role_lct_id.map(|p| format!(" — a seat within {}", short(&p))).unwrap_or_default(),
        ),
        HubEvent::RoleRetired { role_lct_id, reason, .. } => format!(
            "Role {} retired — struck from the constitution, record kept{}",
            short(role_lct_id),
            reason.as_deref().map(|r| format!(" — {}", html_escape(r))).unwrap_or_default(),
        ),
        HubEvent::RoleVacated { role_lct_id, previous_occupant, vacation_kind, reason, .. } => format!(
            "Role {} vacated by {} ({:?}){}",
            short(role_lct_id),
            short(previous_occupant),
            vacation_kind,
            reason.as_deref().map(|r| format!(" — {}", html_escape(r))).unwrap_or_default(),
        ),
        HubEvent::RouterRegistered { router_lct, member, issued_at } => format!(
            "Router {} registered as member {} (certificate issued {})", html_escape(router_lct), short(member), issued_at,
        ),
        HubEvent::RouterRetired { router_lct } => format!("Router {} retired", html_escape(router_lct)),
        HubEvent::MemberOfReported { member, of, .. } => format!(
            "{} reported member-of {}", html_escape(member), html_escape(of),
        ),
        HubEvent::MemberOfWithdrawn { member, by } => format!("{} member-of edge withdrawn by {}", html_escape(member),
            match by { hub_lib::events::MemberOfWithdrawnBy::Router { member } => format!("router member {}", short(member)),
                       hub_lib::events::MemberOfWithdrawnBy::Member { .. } => "the member itself".to_string() }),
        HubEvent::MemberWithdrew { member_lct_id, reason, roles_vacated } => format!(
            "Member {} withdrew{}{}",
            short(member_lct_id),
            reason.as_deref().map(|r| format!(" — {}", html_escape(r))).unwrap_or_default(),
            if roles_vacated.is_empty() { String::new() } else {
                format!(" (vacating {})", html_escape(&roles_vacated.join(", ")))
            },
        ),
        HubEvent::MemberRemoved { member_lct_id, reason, .. } => format!(
            "Member {} removed{}",
            short(member_lct_id),
            reason
                .as_deref()
                .map(|r| format!(" ({})", html_escape(r)))
                .unwrap_or_default(),
        ),
        HubEvent::RoleAssigned { role, assigned_to, .. } => {
            // `SocietyRole::Custom(String)` carries free text, and `Debug`
            // escapes `"` and `\` but not `<`/`>`/`&` — so escape the RENDERED
            // form. Every other `{:?}` in this function is over a unit-only
            // enum (audited 2026-07-30: DeviceType, RoleEventKind,
            // PairRevocationKind, LctProvenance, EntityType, MetabolicState,
            // SignerKind); this is the one that can carry a payload.
            format!("Role {} → {}", html_escape(&format!("{:?}", role)), short(assigned_to))
        }
        // Both carry member-supplied free text into the admin page, so both go
        // through `html_escape` for the same reason `RoleAssigned` does above.
        HubEvent::TopicCreated { title, created_by, .. } => format!(
            "Topic opened: \"{}\" by {}",
            html_escape(title),
            short(created_by)
        ),
        HubEvent::PostAdded { body, posted_by, .. } => {
            let preview: String = body.chars().take(80).collect();
            format!(
                "Post by {}: \"{}{}\"",
                short(posted_by),
                html_escape(&preview),
                if body.chars().count() > 80 { "…" } else { "" }
            )
        }
        HubEvent::EventRecorded { event_kind, title, attended_by, .. } => format!(
            "{}: \"{}\" · {} attendee(s)",
            html_escape(event_kind),
            html_escape(title),
            attended_by.len(),
        ),
        HubEvent::CharterAmended { diff_summary, .. } => format!(
            "Charter amended{}",
            diff_summary
                .as_deref()
                .map(|s| format!(": {}", html_escape(s)))
                .unwrap_or_default(),
        ),
        HubEvent::MemberSkillDeclared { member_lct_id, skill, .. } => {
            format!("Skill \"{}\" by {}", html_escape(skill), short(member_lct_id))
        }
        HubEvent::MemberKeyPinned { member_lct_id, .. } => {
            format!("Channel key pinned for {}", short(member_lct_id))
        }
        HubEvent::ChannelPinRefused { member, refused, .. } => if *refused {
            format!("🔒 {} refused its pin: only its vouched channel key opens the channel now", short(member))
        } else {
            format!("{} re-admitted its pin as a channel credential", short(member))
        },
        HubEvent::MemberRenamed { member_lct_id, name, previous_name, reason, .. } => format!(
            "Member {} renamed {} → \"{}\"{}",
            short(member_lct_id),
            previous_name.as_deref().map(|p| format!("\"{}\"", html_escape(p))).unwrap_or_else(|| "(unnamed)".into()),
            html_escape(name),
            reason.as_deref().map(|r| format!(" — {}", html_escape(r))).unwrap_or_default(),
        ),
        HubEvent::DeviceEnrolled { owner_lct_id, device_lct_id, device_class, .. } => format!(
            "Device {} ({:?}) enrolled by {}",
            short(device_lct_id), device_class, short(owner_lct_id)
        ),
        HubEvent::DeviceRevoked { owner_lct_id, device_lct_id } => format!(
            "Device {} revoked by {}", short(device_lct_id), short(owner_lct_id)
        ),
        HubEvent::IntroRequested { from_lct, to_lct, .. } => {
            format!("Intro requested {} → {}", short(from_lct), short(to_lct))
        }
        HubEvent::IntroResponded { intro_id, accepted, .. } => {
            format!("Intro {} {}", short(intro_id), if *accepted { "accepted" } else { "declined" })
        }
        HubEvent::MemberProfileUpdated { member_lct_id, fields, .. } => {
            let keys: Vec<&str> = fields.keys().map(|k| k.as_str()).collect();
            format!("Profile update ({}) by {}", html_escape(&keys.join(", ")), short(member_lct_id))
        }
        HubEvent::LawAmended { version, diff_summary, .. } => format!(
            "Law → v{}{}",
            html_escape(version),
            diff_summary
                .as_deref()
                .map(|s| format!(" · {}", html_escape(s)))
                .unwrap_or_default(),
        ),
        HubEvent::CouncilMemberAdded { member_lct_id, member_name, .. } => {
            let name = member_name.as_deref().unwrap_or("(unnamed)");
            format!(
                "Council holder {} admitted <span class=\"muted\">[{}]</span>",
                html_escape(name),
                short(member_lct_id),
            )
        }
        HubEvent::CouncilMemberRemoved { member_lct_id, removal_kind, .. } => {
            format!("Council holder {} removed ({:?})", short(member_lct_id), removal_kind)
        }
        HubEvent::CouncilThresholdChanged { new_m, .. } => {
            format!("Council threshold M={} requested", new_m)
        }
        // Both carry only ids and integers — no member-supplied free text — so nothing here
        // needs `html_escape`.
        HubEvent::CouncilMirrored { council_role_lct_id, seats, required_m, legacy_basis_index, .. } => format!(
            "Council constituted as role {} — {} seat(s), each filled, M={} (derived from the legacy council at entry {})",
            short(council_role_lct_id), seats.len(), required_m, legacy_basis_index,
        ),
        HubEvent::RoleQuorumSet { role_lct_id, required_m, .. } => format!(
            "Role {} now requires {} signature(s)", short(role_lct_id), required_m,
        ),
        HubEvent::PairingRequested { pair_id, initiator_lct_id, counterparty_lct_id, purpose, .. } => {
            format!(
                "Pair requested {} ↔ {} <span class=\"muted\">[{}, \"{}\"]</span>",
                short(initiator_lct_id),
                short(counterparty_lct_id),
                short(pair_id),
                html_escape(purpose),
            )
        }
        HubEvent::PairingConfirmed { pair_id, confirmed_by, counterparty_ephemeral_pub_hex } => {
            let fs_pill = if counterparty_ephemeral_pub_hex.is_some() {
                " <span class=\"pill\">FS</span>"
            } else { "" };
            format!(
                "Pair confirmed by {} <span class=\"muted\">[{}]</span>{}",
                short(confirmed_by),
                short(pair_id),
                fs_pill,
            )
        }
        HubEvent::PairingRevoked { pair_id, revoked_by, revocation_kind, .. } => {
            format!(
                "Pair revoked by {} ({:?}) <span class=\"muted\">[{}]</span>",
                short(revoked_by),
                revocation_kind,
                short(pair_id),
            )
        }
        HubEvent::PairMessagePosted { pair_id, seq, from, .. } => {
            format!(
                "Pair msg seq={} from {} <span class=\"muted\">[{}]</span>",
                seq,
                short(from),
                short(pair_id),
            )
        }
        HubEvent::HubIgnited { via, tier } => format!(
            "🔥 Hub ignited by {}{}",
            match via {
                hub_lib::events::IgnitionVia::Held => "its held passphrase",
                hub_lib::events::IgnitionVia::Human => "a person",
                hub_lib::events::IgnitionVia::Env => "HUB_PASSPHRASE (dev tier)",
            },
            tier.map(|t| format!(" <span class=\"muted\">[{}]</span>", ignition_tier_name(t))).unwrap_or_default(),
        ),
        HubEvent::IgnitionHeld { tier } => format!(
            "🔐 Hub now holds its passphrase <span class=\"muted\">[{}]</span>",
            ignition_tier_name(*tier)
        ),
        HubEvent::IgnitionReleased { reason } => format!(
            "🔓 Hub stopped holding its passphrase ({})",
            match reason {
                hub_lib::events::IgnitionRelease::LawOff => "the law turned it off",
                hub_lib::events::IgnitionRelease::BelowMinTier => "the seal is weaker than the law requires",
                hub_lib::events::IgnitionRelease::ResealFailed => "re-sealing failed at a person's unlock",
                hub_lib::events::IgnitionRelease::Absent => "the held copy was gone, cause unknown",
            }
        ),
        HubEvent::VaultUnlockRequested { challenge_id, tier, required, .. } => {
            format!(
                "🔒 Tier-2 unlock requested for \"{}\" (need {}) <span class=\"muted\">[{}]</span>",
                html_escape(tier),
                required,
                short(challenge_id),
            )
        }
        HubEvent::VaultUnlockAttested { challenge_id, admin_lct_id, decision, .. } => {
            format!(
                "🔑 Admin {} {} unlock <span class=\"muted\">[{}]</span>",
                short(admin_lct_id),
                html_escape(decision),
                short(challenge_id),
            )
        }
        HubEvent::VaultUnlockResolved { challenge_id, tier, granted, approvals, declines, .. } => {
            format!(
                "{} Tier-2 unlock of \"{}\" — {}/{}↑ {}↓ <span class=\"muted\">[{}]</span>",
                if *granted { "🔓" } else { "⛔" },
                html_escape(tier),
                approvals.len(),
                approvals.len(),
                declines.len(),
                short(challenge_id),
            )
        }
        HubEvent::ReferencedAct { act, on_behalf_of, .. } => {
            use web4_core::act::ActAddress;
            let dst = match &act.address {
                ActAddress::FutureSelf { entity } => format!("future-self {}", short(entity)),
                ActAddress::Peer { lct_id } => format!("peer {}", short(lct_id)),
                ActAddress::Citizen { lct_id } => format!("citizen {}", short(lct_id)),
                ActAddress::Role { role } => format!("role {}", html_escape(role)),
                ActAddress::Society { lct_id } => format!("society {}", short(lct_id)),
                ActAddress::Lct { canonical } => format!("lct {}", html_escape(canonical)),
            };
            // H5: the router member carried it; the child said it.
            let speaker = match on_behalf_of {
                Some(a) => format!("{} <span class=\"muted\">via</span> {}", html_escape(&a.lct), short(&act.actor_lct)),
                None => short(&act.actor_lct),
            };
            format!(
                "✉️ act <code>{}</code> <span class=\"muted\">from</span> {} → {} <span class=\"muted\">[{}]</span>",
                html_escape(&act.kind),
                speaker,
                dst,
                html_escape(&act.substance.uri),
            )
        }
        HubEvent::DegradedReconciled { count, first_ts, last_ts, by_source, .. } => format!(
            "🛠 degraded window reconciled <span class=\"muted\">— {} infrastructure event(s), \
             {} → {}, by source: {}</span>",
            count,
            first_ts.format("%Y-%m-%d %H:%M"),
            last_ts.format("%Y-%m-%d %H:%M"),
            html_escape(
                &by_source.iter().map(|(k, v)| format!("{k}×{v}")).collect::<Vec<_>>().join(", ")
            ),
        ),
        HubEvent::ReputationRecorded { delta, applied } => format!(
            "📊 reputation Δ for {} <span class=\"muted\">in role</span> {} \
             <span class=\"muted\">(ΔT3 {:+.3}, ΔV3 {:+.3}, class {:?}, {}) — {}</span>",
            html_escape(&delta.subject_lct),
            html_escape(&delta.role_lct),
            delta.net_trust_change(),
            delta.net_value_change(),
            delta.class,
            if *applied { "applied" } else { "recorded-only" },
            html_escape(&delta.reason),
        ),
        HubEvent::ObligationOpened { request_id, subject_lct, role_lct, due_at, criticality, .. } => format!(
            "⏳ obligation <code>{}</code> opened by {} <span class=\"muted\">in role</span> {} \
             <span class=\"muted\">(due {}, {:?})</span>",
            html_escape(request_id),
            html_escape(subject_lct),
            html_escape(role_lct),
            due_at.format("%Y-%m-%d %H:%M UTC"),
            criticality,
        ),
        HubEvent::ObligationResolved { request_id, outcome, .. } => format!(
            "✅ obligation <code>{}</code> resolved <span class=\"muted\">({})</span>",
            html_escape(request_id),
            html_escape(outcome),
        ),
        HubEvent::CommitmentOpened { commitment_id, title, owner, backup, due_at, basis, .. } => format!(
            "📌 commitment <code>{}</code> “{}” opened: owner {}, backup {} \
             <span class=\"muted\">({:?}{})</span>",
            html_escape(commitment_id),
            html_escape(title),
            party_label(owner),
            party_label(backup),
            basis,
            due_at.map(|d| format!(", due {}", d.format("%Y-%m-%d %H:%M UTC"))).unwrap_or_default(),
        ),
        HubEvent::CommitmentAcknowledged { commitment_id, party_id, via, .. } => format!(
            "🤝 commitment <code>{}</code> acknowledged by <code>{}</code> <span class=\"muted\">(via {:?})</span>",
            html_escape(commitment_id), html_escape(party_id), via,
        ),
        HubEvent::CommitmentBackupChanged { commitment_id, to, by, .. } => format!(
            "↪ commitment <code>{}</code>: {} is the backup now <span class=\"muted\">(by <code>{}</code>)</span>",
            html_escape(commitment_id), party_label(to), html_escape(by),
        ),
        HubEvent::CommitmentMoved { commitment_id, by, via, move_kind, to, .. } => format!(
            "↪ commitment <code>{}</code> {:?} by <code>{}</code>{} <span class=\"muted\">(via {:?})</span>",
            html_escape(commitment_id), move_kind, html_escape(by),
            to.as_ref().map(|t| format!(" → {}", party_label(t))).unwrap_or_default(), via,
        ),
        HubEvent::CommitmentEscalated { commitment_id, step, cause, .. } => format!(
            "⏫ commitment <code>{}</code> moved to {:?} <span class=\"muted\">(cause {:?}; a queue move, not a verdict)</span>",
            html_escape(commitment_id), step, cause,
        ),
        HubEvent::CommitmentResolved { commitment_id, outcome, by, owner_acknowledged, .. } => format!(
            "🏁 commitment <code>{}</code> {} by <code>{}</code> <span class=\"muted\">(owner acknowledged: {})</span>",
            html_escape(commitment_id), hub_lib::commitments::outcome_str(*outcome), html_escape(by), owner_acknowledged,
        ),
        HubEvent::NudgeDelivered { commitment_id, about_index, party_id, channel, ok } => format!(
            "✉ nudge about entry #{} of commitment <code>{}</code> to <code>{}</code> via {}: {}",
            about_index, html_escape(commitment_id), html_escape(party_id), html_escape(channel),
            if *ok { "sent" } else { "<b>failed</b>" },
        ),
        HubEvent::ContactBound { party_id, member_lct_id, invite_digest, .. } => format!(
            "🔗 contact <code>{}</code> joined from invite <code>{}</code> as member {}",
            html_escape(party_id), html_escape(invite_digest), short(member_lct_id),
        ),
        HubEvent::InviteRevoked { invite_digest, .. } => format!(
            "✂ invite <code>{}</code> withdrawn", html_escape(invite_digest),
        ),
        HubEvent::CommitteePlanSet { committee_id, period, .. } => format!(
            "🎯 committee <code>{}</code> set its goal for {}", html_escape(committee_id), html_escape(period),
        ),
        HubEvent::CommitteeNeedPosted { need_id, committee_id, public, .. } => format!(
            "🙋 committee <code>{}</code> posted need <code>{}</code>{}", html_escape(committee_id),
            html_escape(need_id), if *public { " (public)" } else { "" },
        ),
        HubEvent::CommitteeNeedOffered { need_id, by, .. } => format!(
            "🤝 <code>{}</code> offered on need <code>{}</code>", html_escape(by), html_escape(need_id),
        ),
        HubEvent::CommitteeNeedClosed { need_id, outcome, .. } => format!(
            "✔ need <code>{}</code> closed: {}", html_escape(need_id),
            if *outcome == hub_lib::chapter::NeedOutcome::Filled { "filled" } else { "withdrawn" },
        ),
        HubEvent::ChapterEventListed { event_id, listed, .. } => format!(
            "📅 event <code>{}</code> {} the front page", html_escape(event_id), if *listed { "listed on" } else { "taken off" },
        ),
        HubEvent::ChapterRecapPublished { event_id, published, .. } => format!(
            "📝 recap for event <code>{}</code> {}", html_escape(event_id), if *published { "published" } else { "taken down" },
        ),
        HubEvent::ChapterBroadcastSent { broadcast_id, broadcast_kind: kind, event_id, audience_count, .. } => format!(
            "📣 {} for event <code>{}</code> sent to {} people (<code>{}</code>)",
            match kind {
                hub_lib::chapter::BroadcastKind::Recap => "recap",
                hub_lib::chapter::BroadcastKind::Announcement => "announcement",
                hub_lib::chapter::BroadcastKind::Correction => "correction",
            },
            html_escape(event_id), audience_count, html_escape(broadcast_id),
        ),
        HubEvent::ChapterCitizenJoined { party_id, .. } => format!(
            "📬 <code>{}</code> joined from the front page", html_escape(party_id),
        ),
        HubEvent::ChapterCitizenLeft { party_id, .. } => format!(
            "📭 <code>{}</code> left the list; their details are erased", html_escape(party_id),
        ),
        HubEvent::ChapterPrefsChanged { party_id, .. } => format!(
            "⚙ <code>{}</code> changed how the chapter reaches them", html_escape(party_id),
        ),
        HubEvent::ChapterAddressChanged { party_id, added, by, .. } => format!(
            "✉ <code>{}</code> {} an email address <span class=\"muted\">(by {})</span>", html_escape(party_id),
            if *added { "gained" } else { "lost" }, html_escape(by),
        ),
        HubEvent::ClientRegistered { client_id, name, redirect_uris, origins, .. } => format!(
            "🔌 client “{}” <code>{}</code> registered: {} redirect address(es), {} origin(s)",
            html_escape(name), html_escape(client_id), redirect_uris.len(), origins.len(),
        ),
        HubEvent::ClientRevoked { client_id, .. } => format!(
            "🔌 client <code>{}</code> revoked", html_escape(client_id),
        ),
        HubEvent::ClientKeySet { client_id, public_key, .. } => format!(
            "🔑 client <code>{}</code>: report key {}", html_escape(client_id),
            public_key.as_ref().map_or("removed".to_string(), |k| format!("set to <code>{}</code>", html_escape(k))),
        ),
        // A claim, and shown as one: the hub saw the client's signature, not the act.
        HubEvent::ClientActReported { client_id, report, .. } => format!(
            "🗒 client <code>{}</code> says: <code>{}</code> on {} <code>{}</code>, by {} <code>{}</code>, at {} (its id <code>{}</code>)",
            html_escape(client_id), html_escape(&report.act), html_escape(&report.reference.ref_type),
            html_escape(report.reference.id.as_deref().unwrap_or("-")), report.actor_kind.words(),
            html_escape(report.actor.as_deref().unwrap_or("-")), report.occurred_at.to_rfc3339(), html_escape(&report.external_id),
        ),
        HubEvent::PartyCredentialsVoided { party_id, epoch, .. } => format!(
            "🚪 <code>{}</code> signed out everywhere (epoch {})", html_escape(party_id), epoch,
        ),
        HubEvent::ChapterActProposed { proposal_id, action, by, norm, .. } => format!(
            "⏳ <code>{}</code> by <code>{}</code> waits for a second hand as <code>{}</code> (norm {})",
            html_escape(action), html_escape(by), html_escape(proposal_id), html_escape(norm),
        ),
        HubEvent::ChapterActDiscarded { proposal_id, by, .. } => format!(
            "🗑 waiting act <code>{}</code> discarded by <code>{}</code>", html_escape(proposal_id), html_escape(by),
        ),
        HubEvent::IntakeFiltered { message_digest, rule, .. } => format!(
            "🧹 email <code>{}</code> filtered: {}", html_escape(&message_digest[..message_digest.len().min(12)]), rule.as_str(),
        ),
        HubEvent::IntakeReleased { message_digest, by, .. } => format!(
            "📥 filtered email <code>{}</code> is not spam, says <code>{}</code>",
            html_escape(&message_digest[..message_digest.len().min(12)]), html_escape(by),
        ),
        HubEvent::IntakeListChanged { list, added, by, .. } => format!(
            "🧹 a sender was {} the “{}” list <span class=\"muted\">(by {})</span>", if *added { "put on" } else { "taken off" },
            match list { hub_lib::intake_filter::ListName::Allow => "always accept", hub_lib::intake_filter::ListName::Block => "never accept" },
            match by { hub_lib::chapter_roles::RoleActor::Party(id) => html_escape(id), hub_lib::chapter_roles::RoleActor::Sovereign => "the Sovereign".into() },
        ),
        HubEvent::ChapterRoleHeld { role, holders, by, basis, .. } => {
            use hub_lib::chapter_roles::{HoldBasis, RoleActor};
            let who: Vec<String> = holders.all().iter().filter_map(|h| h.party()).map(party_label).collect();
            format!("🪑 chapter role <b>{}</b> {}: held by {} <span class=\"muted\">(by {})</span>", role.as_str(),
                match basis {
                    HoldBasis::Migrated => "set up",
                    HoldBasis::Accepted { .. } => "accepted",
                    HoldBasis::HandedBack => "handed back",
                    HoldBasis::SetBySovereign => "set by the operator",
                },
                if who.is_empty() { "nobody".to_string() } else { who.join(", ") },
                match by { RoleActor::Party(id) => format!("<code>{}</code>", html_escape(id)), RoleActor::Sovereign => "the Sovereign".into() })
        }
        HubEvent::RoleOffered { offer_id, role, to, by, confirmed_by, .. } => format!(
            "🪑 chapter role <b>{}</b> offered to {} by <code>{}</code>{} <span class=\"muted\">(offer <code>{}</code>)</span>",
            role.as_str(), to.party().map(party_label).unwrap_or_else(|| "an agent".into()), html_escape(by),
            confirmed_by.as_deref().map(|c| format!(", confirmed by <code>{}</code>", html_escape(c))).unwrap_or_default(),
            html_escape(offer_id),
        ),
        HubEvent::RoleOfferConfirmed { offer_id, confirmed_by, .. } => format!(
            "🪑 role offer <code>{}</code> confirmed by <code>{}</code>", html_escape(offer_id), html_escape(confirmed_by),
        ),
        HubEvent::RoleOfferAnswered { offer_id, answer, .. } => format!(
            "🪑 role offer <code>{}</code> {}", html_escape(offer_id),
            if *answer == hub_lib::chapter_roles::OfferAnswer::Declined { "declined" } else { "lapsed" },
        ),
        HubEvent::ChapterRoleNoticeGiven { role, by, effective_at, .. } => format!(
            "🪑 <code>{}</code> hands back chapter role <b>{}</b> on {}", html_escape(by), role.as_str(),
            effective_at.format("%Y-%m-%d %H:%M UTC"),
        ),
        HubEvent::CommitteeSet { committee_id, name, leads, members, inbox, retired, .. } => format!(
            "👥 committee “{}” <code>{}</code> {}: {} lead(s), {} member(s){}",
            html_escape(name), html_escape(committee_id), if *retired { "retired" } else { "set" },
            leads.len(), members.len(), if *inbox { " · answers the chapter's address" } else { "" },
        ),
        HubEvent::ChapterEventPlanned { event_id, title, starts_at, owner, backup, via, .. } => format!(
            "📅 event “{}” <code>{}</code> planned for {}: owner {}, backup {} <span class=\"muted\">(via {:?})</span>",
            html_escape(title), html_escape(event_id), starts_at.format("%Y-%m-%d %H:%M UTC"),
            party_label(owner), party_label(backup), via,
        ),
        HubEvent::ChapterEventMoved { event_id, from, starts_at, items, by, via, .. } => format!(
            "📅 event <code>{}</code> moved from {} to {} by <code>{}</code>, with {} open item(s) <span class=\"muted\">(via {:?})</span>",
            html_escape(event_id), from.format("%Y-%m-%d %H:%M UTC"), starts_at.format("%Y-%m-%d %H:%M UTC"),
            html_escape(by), items.len(), via,
        ),
        HubEvent::ChapterChecklistSet { steps, by, via, .. } => format!(
            "☑ chapter checklist set by <code>{}</code>: {} step(s), {} optional <span class=\"muted\">(via {:?})</span>",
            html_escape(by), steps.len(), steps.iter().filter(|st| st.optional).count(), via,
        ),
        HubEvent::ChapterEventClosed { event_id, by, via, .. } => format!(
            "🏁 event <code>{}</code> closed by <code>{}</code> <span class=\"muted\">(via {:?})</span>",
            html_escape(event_id), html_escape(by), via,
        ),
        HubEvent::RequestReceived { request_id, commitment_id, channel, .. } => format!(
            "📥 request <code>{}</code> received by {} as commitment <code>{}</code>",
            html_escape(request_id), html_escape(channel), html_escape(commitment_id),
        ),
        HubEvent::CommitteeMessaged { request_id, commitment_id, committee_id, to_leads, by, via, .. } => format!(
            "✉ <code>{}</code> messaged {} <code>{}</code>: request <code>{}</code>, commitment <code>{}</code> <span class=\"muted\">(via {:?})</span>",
            html_escape(by), if *to_leads { "the chapter leads, through committee" } else { "committee" },
            html_escape(committee_id), html_escape(request_id), html_escape(commitment_id), via,
        ),
        HubEvent::RequestPassed { request_id, to_committee_id, by, via, .. } => format!(
            "↪ request <code>{}</code> passed to committee <code>{}</code> by <code>{}</code> <span class=\"muted\">(via {:?})</span>",
            html_escape(request_id), html_escape(to_committee_id), html_escape(by), via,
        ),
        HubEvent::ChapterMaintainerAppointed { maintainer_id, role, label, appointed_by, expires_at, .. } => format!(
            "🤖 <code>{}</code> appointed “{}” as {} <code>{}</code> until {}",
            html_escape(appointed_by), html_escape(label), html_escape(role), html_escape(maintainer_id),
            expires_at.format("%Y-%m-%d"),
        ),
        HubEvent::ChapterMaintainerRevoked { maintainer_id, by, .. } => format!(
            "⏹ maintainer <code>{}</code> stopped by <code>{}</code>", html_escape(maintainer_id), html_escape(by),
        ),
        HubEvent::ChapterPageSet { part, sha256, by, via, maintainer_id, proposal_id, undo, .. } => format!(
            "📰 front {} {} <code>{}</code>, answerable <code>{}</code> <span class=\"muted\">(via {:?}{}{})</span>",
            part.as_str(), if *undo { "undone to" } else { "set to" }, html_escape(sha256), html_escape(by), via,
            maintainer_id.as_deref().map(|m| format!(", maintainer {}", html_escape(m))).unwrap_or_default(),
            proposal_id.as_deref().map(|p| format!(", proposal {}", html_escape(p))).unwrap_or_default(),
        ),
        HubEvent::ChapterPageProposed { proposal_id, part, sha256, by, maintainer_id, norm, .. } => format!(
            "📝 maintainer <code>{}</code> proposed front {} <code>{}</code> as proposal <code>{}</code>, answerable \
             <code>{}</code> <span class=\"muted\">(held by norm {})</span>",
            html_escape(maintainer_id), part.as_str(), html_escape(sha256), html_escape(proposal_id),
            html_escape(by), html_escape(norm),
        ),
        HubEvent::ChapterPageDiscarded { proposal_id, by, via, .. } => format!(
            "🗑 proposal <code>{}</code> discarded by <code>{}</code> <span class=\"muted\">(via {:?})</span>",
            html_escape(proposal_id), html_escape(by), via,
        ),
        HubEvent::ChapterAgentAsked { request_id, maintainer_id, by, sha256, .. } => format!(
            "💬 <code>{}</code> asked the chapter's assistant <code>{}</code>: ask <code>{}</code> \
             <span class=\"muted\">(words {})</span>",
            html_escape(by), html_escape(maintainer_id), html_escape(request_id), html_escape(sha256),
        ),
        HubEvent::ChapterAgentAnswered { request_id, outcome, proposal_ids, runner, .. } => format!(
            "🤖 the chapter's assistant answered ask <code>{}</code>: {}{} <span class=\"muted\">(runner says: {})</span>",
            html_escape(request_id), outcome.as_str(),
            if proposal_ids.is_empty() { String::new() } else { format!(", drafts {}", html_escape(&proposal_ids.join(", "))) },
            html_escape(runner.as_deref().unwrap_or("hub")),
        ),
        HubEvent::LctPublished { lct_id, document, published_by, provenance, .. } => format!(
            "🪪 LCT published: {:?} <code>{}</code> by {} <span class=\"muted\">({:?})</span>",
            document.entity_type,
            html_escape(lct_id),
            short(published_by),
            provenance,
        ),
        HubEvent::LctRotated { old, new, submitted_by, .. } => format!(
            "🔁 LCT rotated (verified): <code>{}</code> → <code>{}</code> relayed by {}",
            html_escape(old),
            html_escape(new),
            short(submitted_by),
        ),
        HubEvent::LctPredecessorAttested { old, new, attested_by, .. } => format!(
            "🪢 LCT predecessor ATTESTED (Sovereign claim, not verified): <code>{}</code> ⇢ <code>{}</code> \
             <span class=\"muted\">via {}</span>",
            html_escape(old),
            html_escape(new),
            html_escape(attested_by),
        ),
        HubEvent::LctPredecessorAttestationWithdrawn { old, new, attestation_index, .. } => format!(
            "↩️ LCT predecessor attestation withdrawn: <code>{}</code> ⇢ <code>{}</code> (entry {})",
            html_escape(old),
            html_escape(new),
            attestation_index,
        ),
        HubEvent::MemberJoinRequested { member_lct_id, name, .. } => format!(
            "🚪 join requested by {} {} <span class=\"muted\">[escalated → review]</span>",
            short(member_lct_id),
            name.as_deref().map(html_escape).unwrap_or_default(),
        ),
        HubEvent::MemberJoinResolved { request_id, approved, resolved_by, reason, resolved_as, .. } => format!(
            "🚪 join {} (req {}) by {}{}{}",
            if *approved { "APPROVED" } else { "DENIED" },
            short(request_id),
            short(resolved_by),
            resolved_as.as_deref().map(|r| format!(" as {}", html_escape(r))).unwrap_or_default(),
            reason.as_deref().map(|r| format!(" — {}", html_escape(r))).unwrap_or_default(),
        ),
        HubEvent::MemberJoinReviewRequested { member_lct_id, .. } => format!(
            "🛠 denial-review requested by {} <span class=\"muted\">[repair path]</span>",
            short(member_lct_id),
        ),
        HubEvent::MemberJoinReviewResolved { review_id, granted, resolved_by, reason, .. } => format!(
            "🛠 review {} (rev {}) by {}{}",
            if *granted { "GRANTED" } else { "REFUSED" },
            short(review_id),
            short(resolved_by),
            reason.as_deref().map(|r| format!(" — {}", html_escape(r))).unwrap_or_default(),
        ),
        HubEvent::MemberAdmissionReset { member_lct_id, reset_by, .. } => format!(
            "🧹 admission reset for {} by {}",
            short(member_lct_id), short(reset_by),
        ),
    }
}

/// A party as the ledger names it: the opaque id and its kind. Contact names live in the
/// operator's contact book, which a ledger render never reads (C3).
fn party_label(p: &hub_lib::commitments::PartyRef) -> String {
    format!("<code>{}</code> <span class=\"muted\">({:?})</span>", html_escape(&p.party_id), p.kind)
}

fn short(id: &uuid::Uuid) -> String {
    let s = id.to_string();
    format!("{}…", &s[..8])
}

// ============================================================================
// Operator plane GUI — write pages, mounted ONLY on the 127.0.0.1 operator
// listener (the buttons POST to the loopback-only /admin/api/* surface).
// ============================================================================

const OPERATOR_BANNER: &str = r#"<div style="background:#4d3a3a;color:#f5d5d5;padding:0.5rem 0.9rem;border-radius:4px;margin-bottom:1rem;">
  ⚙ <b>Operator plane</b> — local-only (127.0.0.1). Actions sign as the Sovereign and are witnessed to the ledger.
  &nbsp;|&nbsp; <a href="/admin/joins" style="color:#ffd9a8">Admission queue</a>
  &nbsp; <a href="/admin/manage" style="color:#ffd9a8">Manage members</a>
  &nbsp; <a href="/admin" style="color:#ffd9a8">Dashboard</a>
</div>
<style>
  button { background:#509982; color:#fff; border:0; border-radius:4px; padding:0.3rem 0.7rem;
           font-size:0.8rem; cursor:pointer; margin-right:0.3rem; }
  button:hover { background:#5fb89a; }
  button.danger { background:#a85a5a; } button.danger:hover { background:#c06b6b; }
</style>"#;

const OPERATOR_JS: &str = r#"<script>
async function hubAct(url, body) {
  const r = await fetch(url, {method:'POST', headers:{'Content-Type':'application/json'}, body: JSON.stringify(body||{})});
  const t = await r.text();
  if (!r.ok) { alert('Failed ('+r.status+'): '+t); return; }
  location.reload();
}
function admit(id){ if(confirm('Admit this applicant as a member? Their key is pinned live.')) hubAct('/admin/api/joins/'+id+'/admit'); }
function deny(id){ const reason=prompt('Deny — reason (optional):'); if(reason!==null) hubAct('/admin/api/joins/'+id+'/deny',{reason:reason||null}); }
function rekey(id){ const k=prompt('New 64-hex Ed25519 public key for member '+id+':'); if(k) hubAct('/admin/api/members/'+id+'/key',{pubkey_hex:k.trim()}); }
function renameMember(id,current){ const n=prompt('Rename member '+id+' (currently: '+current+'). New name:', current); if(n===null) return; if(!n.trim()){ alert('A name is required. Renaming to nothing is not a thing this does.'); return; } const reason=prompt('Reason (optional, goes on the ledger):'); if(reason!==null) hubAct('/admin/api/members/'+id+'/rename',{name:n.trim(),reason:reason||null}); }
function removeMember(id){ const reason=prompt('Remove member '+id+' — reason (optional):'); if(reason!==null) hubAct('/admin/api/members/'+id+'/remove',{reason:reason||null}); }
function addMember(){
  const lct=document.getElementById('add-lct').value.trim();
  const pubkey_hex=document.getElementById('add-key').value.trim();
  const name=document.getElementById('add-name').value.trim();
  if(!lct||!pubkey_hex){ alert('LCT id and pubkey (64 hex) are required.'); return; }
  hubAct('/admin/api/members/add',{lct_id:lct,pubkey_hex:pubkey_hex,name:name||null});
}
function grantReview(id){ if(confirm('Grant this review? Clears the applicant’s auto-block so they can apply again.')) hubAct('/admin/api/reviews/'+id+'/grant'); }
function refuseReview(id){ const reason=prompt('Refuse review — reason (optional):'); if(reason!==null) hubAct('/admin/api/reviews/'+id+'/refuse',{reason:reason||null}); }
function councilAdd(){
  const lct=document.getElementById('cc-lct').value.trim(), key=document.getElementById('cc-key').value.trim(), name=document.getElementById('cc-name').value.trim();
  if(!lct||!key){ alert('LCT id and pubkey (64 hex) are required.'); return; }
  if(confirm('Admit '+lct+' as a Sovereign Council holder? They can then co-sign governed acts.')) hubAct('/admin/api/council/add',{lct_id:lct,pubkey_hex:key,name:name||null});
}
function councilRemove(id){ const reason=prompt('Remove council holder '+id+' — reason (optional):'); if(reason!==null) hubAct('/admin/api/council/'+id+'/remove',{kind:'resigned',reason:reason||null}); }
function councilMirror(){
  if(confirm('Mirror the Sovereign Council onto roles? This writes TWO witnessed acts: a law amendment protecting the founding Sovereign\'s seat, then the mirror itself. It can happen once.')) hubAct('/admin/api/council/mirror',{});
}
function councilThreshold(){
  const m=parseInt(document.getElementById('cc-m').value.trim(),10); if(!(m>=1)){ alert('M must be at least 1.'); return; }
  if(confirm('Set the council threshold to '+m+'-of-N? At 2 or more, every governed act — including changing the council — must go through propose/sign.')) hubAct('/admin/api/council/threshold',{m:m});
}
function assignRole(){
  const role=document.getElementById('rl-role').value, lct=document.getElementById('rl-lct').value.trim();
  if(!lct){ alert('Member LCT id is required.'); return; }
  if(confirm('Assign role '+role+' to '+lct+'? Witnessed as RoleAssigned.')) hubAct('/tools/assign_role',{role:role,member_lct_id:lct});
}
function roleCreate(){
  const role=document.getElementById('re-role').value.trim(), kind=document.getElementById('re-kind').value;
  const charter=document.getElementById('re-charter').value.trim(), occ=document.getElementById('re-occ').value.trim();
  if(!role){ alert('A role name is required.'); return; }
  if(kind==='capacity' && !occ){ alert('A capacity is created for a holder: give the member LCT id.'); return; }
  if(kind==='office' && occ){ alert('An office is constituted before it is filled. Leave the holder blank, then Fill it.'); return; }
  const parent=document.getElementById('re-parent').value.trim();
  const body={role:(role.indexOf(':')<0 && ['sovereign','law_oracle','policy_entity','treasurer','administrator','archivist','citizen','maintainer','membership','relations','witness','auditor'].indexOf(role)>=0)?role:{custom:role}, role_kind:kind, charter:charter||null, occupant_lct_id:occ||null, parent_role_lct_id:parent||null};
  const where=parent?(' as a seat within '+parent):' as a top-level role';
  if(confirm('Constitute '+role+' as a '+kind+where+'? Witnessed as RoleCreated. No verb deletes a role.')) hubAct('/admin/api/roles/create',body);
}
function roleSeat(id){ document.getElementById('re-parent').value=id; document.getElementById('re-role').focus(); window.scrollTo(0,document.body.scrollHeight); }
function roleFill(id){ const lct=prompt('Fill role '+id+' — member LCT id:'); if(!lct) return; hubAct('/admin/api/roles/'+id+'/fill',{member_lct_id:lct.trim()}); }
function roleVacate(id){ const reason=prompt('Vacate role '+id+' — reason (optional). The role and its whole occupancy log survive:'); if(reason!==null) hubAct('/admin/api/roles/'+id+'/vacate',{kind:'resigned',reason:reason||null}); }
function roleSpend(id){ const reason=prompt('SPEND capacity '+id+' — reason (optional). Its holder stays on the record; a new holder needs a new instance:'); if(reason!==null) hubAct('/admin/api/roles/'+id+'/retire',{reason:reason||null}); }
function roleRetire(id){ const reason=prompt('RETIRE role '+id+' — reason (optional). This strikes the seat from the constitution and there is no un-retire:'); if(reason!==null) hubAct('/admin/api/roles/'+id+'/retire',{reason:reason||null}); }
function admissionReset(){ const lct=prompt('Admission-reset which LCT id? (clears denial + review standing)'); if(!lct) return; const reason=prompt('Reason (optional):'); if(reason!==null) hubAct('/admin/api/members/'+lct.trim()+'/admission-reset',{reason:reason||null}); }
function setLimits(){
  const rt=document.getElementById('lim-repeat').value.trim();
  const rv=document.getElementById('lim-review').value.trim();
  const body={};
  if(rt!=='') body.repeat_limit=parseInt(rt,10);
  if(rv!=='') body.review_limit=parseInt(rv,10);
  const ac=document.getElementById('lim-ceilings').value.trim();
  if(ac!==''){
    // "4=0.6, 5=0.6" -> {"4":0.6,"5":0.6}; "clear" -> {} (clears the gate).
    // Parsing is deliberately dumb: law's Rule 9b is the validator and its
    // refusal text comes back verbatim, so this only has to produce a map.
    const m={};
    if(ac.toLowerCase()!=='clear'){
      for(const part of ac.split(',')){
        const kv=part.split('='); if(kv.length!==2){ alert('Ceilings: use level=ceiling pairs, e.g. 4=0.6, 5=0.6 (or "clear").'); return; }
        const k=parseInt(kv[0].trim(),10), v=parseFloat(kv[1].trim());
        if(!Number.isInteger(k)||Number.isNaN(v)){ alert('Ceilings: "'+part.trim()+'" is not level=number.'); return; }
        m[k]=v;
      }
    }
    body.anchor_ceilings=m;
  }
  if(Object.keys(body).length===0){ alert('Enter at least one limit or ceiling to set.'); return; }
  if(confirm('Write this to hub law? (witnessed amendment)')) hubAct('/admin/api/admission-limits',body);
}
</script>"#;

pub(crate) async fn joins_page(State(s): State<RestState>) -> Result<Html<String>, AdminError> {
    use hub_lib::state::JoinStatus;
    let ledger = s.ledger.lock().await;
    let projected = HubState::project(&*ledger);
    drop(ledger);

    let mut joins: Vec<hub_lib::state::JoinRequest> = projected.pending_joins.into_values().collect();
    joins.sort_by(|a, b| {
        let ak = (a.status != JoinStatus::Pending, std::cmp::Reverse(a.requested_at));
        let bk = (b.status != JoinStatus::Pending, std::cmp::Reverse(b.requested_at));
        ak.cmp(&bk)
    });
    let pending = joins.iter().filter(|j| j.status == JoinStatus::Pending).count();

    // Admission policy (the repair-path limits) — effective values from hub law,
    // or code defaults if unset. Setting them writes hub law (witnessed).
    let (repeat_limit, review_limit, src) = match s.law.read().await.as_ref() {
        Some(l) => {
            let in_law = l.ext.admission.as_ref()
                .map(|a| a.repeat_limit.is_some() || a.review_limit.is_some())
                .unwrap_or(false);
            (l.admission_repeat_limit(), l.admission_review_limit(),
             if in_law { "from hub law" } else { "default (not yet in law)" })
        }
        None => (
            hub_lib::law::DEFAULT_ADMISSION_REPEAT_LIMIT,
            hub_lib::law::DEFAULT_ADMISSION_REVIEW_LIMIT,
            "default (no law set)",
        ),
    };

    // Anchor ceilings — the society's own grant per hardware-binding level.
    // Rendered as it is actually enforced: an absent or empty map means the gate
    // is NOT in force and every applicant is uncapped, and that state must read
    // as a warning rather than as "nothing to see" (web4#730).
    let ceilings_html = match s.law.read().await.as_ref()
        .and_then(|l| l.ext.admission.as_ref())
        .and_then(|a| a.anchor_ceilings.as_ref())
        .filter(|c| !c.is_empty())
    {
        Some(c) => {
            let rows: Vec<String> = c.iter().map(|(l, v)| format!("level {l} → <b>{v}</b>")).collect();
            format!("<span class=\"pill\">in force</span> {}", rows.join(" · "))
        }
        None => "<span class=\"pill pill-warn\">not configured — gate not in force</span> \
                 every applicant's asserted level is accepted uncapped; a level-5 claim is free to make \
                 and buys the top band".to_string(),
    };
    let mut body = String::from(OPERATOR_BANNER);
    body.push_str("<h2>Admission policy</h2>");
    body.push_str(&format!(
        "<p class=\"muted\">Retries before auto-block: <b>{repeat_limit}</b> · denial-reviews (appeals) \
         before terminal: <b>{review_limit}</b> &nbsp;<span class=\"pill\">{src}</span>. \
         Setting these <b>amends hub law</b> (witnessed, inspectable) — the single source of truth.</p>"
    ));
    body.push_str(&format!(
        "<div style=\"display:grid;grid-template-columns:max-content 1fr;gap:0.4rem 0.6rem;max-width:520px;align-items:center;\">\
         <label>Retries (repeat_limit)</label><input id=\"lim-repeat\" type=\"number\" min=\"1\" placeholder=\"{repeat_limit}\" style=\"padding:0.3rem;width:6rem;\">\
         <label>Appeals (review_limit)</label><input id=\"lim-review\" type=\"number\" min=\"0\" placeholder=\"{review_limit}\" style=\"padding:0.3rem;width:6rem;\">\
         <label>Anchor ceilings (anchor_ceilings)</label><input id=\"lim-ceilings\" type=\"text\" placeholder=\"4=0.6, 5=0.6  (or: clear)\" style=\"padding:0.3rem;width:16rem;\">\
         <span></span><span><button onclick=\"setLimits()\">Write to hub law</button></span>\
         </div>\
         <p class=\"muted\" style=\"max-width:640px\">Anchor ceilings: {ceilings_html}. \
         The map is the society's <i>own</i> maximum trust per hardware-binding level (0–3 weak, 4 software, 5 hardware); \
         an applicant's asserted ceiling is clamped to it, and a level the map does not name is refused. \
         Law requires it monotonic: a stronger anchor is never granted less than a weaker one.</p>"
    ));

    body.push_str("<h2 style=\"margin-top:1.5rem\">Admission queue</h2>");
    body.push_str(&format!(
        "<p class=\"muted\">{} pending · {} total. Law-<code>Allow</code> joins are auto-admitted and never queue; \
         only law-<code>Escalate</code> requests land here.</p>",
        pending, joins.len(),
    ));
    if joins.is_empty() {
        body.push_str("<p class=\"muted\">No join requests waiting.</p>");
    } else {
        body.push_str("<table><thead><tr><th>Status</th><th>Requested</th><th>LCT</th><th>Name</th>\
                       <th>Message</th><th>Pubkey</th><th>Actions</th></tr></thead><tbody>");
        for j in &joins {
            let status = match j.status {
                JoinStatus::Pending => "<span class=\"pill pill-warn\">pending</span>",
                JoinStatus::Approved => "<span class=\"pill\">approved</span>",
                JoinStatus::Denied => "<span class=\"pill\">denied</span>",
            };
            let actions = if j.status == JoinStatus::Pending {
                format!(
                    "<button onclick=\"admit('{id}')\">Admit</button>\
                     <button class=\"danger\" onclick=\"deny('{id}')\">Deny</button>",
                    id = j.request_id
                )
            } else {
                let by = j.resolved_by.map(|u| short(&u)).unwrap_or_default();
                let reason = j.reason.as_deref().map(|r| format!(" — {}", html_escape(r))).unwrap_or_default();
                format!("<span class=\"muted\">by {}{}</span>", by, reason)
            };
            // `chars()`, not a byte slice: `&s[..12]` panics on a non-ASCII
            // string whose 12th byte is mid-codepoint, which would take the
            // whole admission queue down. Today every writer of this field
            // validates it as hex first (rest.rs `request_citizenship` →
            // `hestia_sovereign_lct`, and `admin_add_member` → `admit_member`),
            // so this is defence-in-depth on a page whose availability IS the
            // admission path — not a live reachable panic.
            let pk: String = j.member_pubkey_hex.chars().take(12).collect();
            // F0.2 (R7b): the applicant's own words and the hub's finding about
            // their sponsor claim render in the same cell but are never blended
            // — the finding is labelled and styled as the system speaking, so an
            // operator cannot mistake an assertion for a check.
            let applicant_says = j.message.as_deref().map(html_escape).unwrap_or_default();
            let hub_found = j.sponsor_note.as_deref().map(|n| format!(
                "<div class=\"muted\" style=\"margin-top:0.3rem\">⚖ sponsor check: {}</div>",
                html_escape(n)
            )).unwrap_or_default();
            body.push_str(&format!(
                "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}{}</td><td><code>{}…</code></td><td>{}</td></tr>",
                status,
                j.requested_at.format("%Y-%m-%d %H:%M"),
                short(&j.member_lct_id),
                j.name.as_deref().map(html_escape).unwrap_or_default(),
                applicant_says,
                hub_found,
                pk,
                actions,
            ));
        }
        body.push_str("</tbody></table>");
    }

    // ── Denial-review queue (the repair path) ──
    use hub_lib::state::ReviewStatus;
    let mut reviews: Vec<hub_lib::state::JoinReview> = projected.join_reviews.into_values().collect();
    reviews.sort_by(|a, b| {
        let ak = (a.status != ReviewStatus::Pending, std::cmp::Reverse(a.requested_at));
        let bk = (b.status != ReviewStatus::Pending, std::cmp::Reverse(b.requested_at));
        ak.cmp(&bk)
    });
    let rpending = reviews.iter().filter(|r| r.status == ReviewStatus::Pending).count();
    body.push_str("<h2 style=\"margin-top:1.5rem\">Denial reviews</h2>");
    body.push_str(&format!(
        "<p class=\"muted\">{} pending. A blocked applicant (≥ repeat_limit denials) pleads here; \
         granting clears their auto-block. &nbsp; \
         <button onclick=\"admissionReset()\">Admission-reset an LCT…</button></p>",
        rpending,
    ));
    if reviews.is_empty() {
        body.push_str("<p class=\"muted\">No reviews.</p>");
    } else {
        body.push_str("<table><thead><tr><th>Status</th><th>Requested</th><th>LCT</th>\
                       <th>Plea</th><th>Actions</th></tr></thead><tbody>");
        for r in &reviews {
            let status = match r.status {
                ReviewStatus::Pending => "<span class=\"pill pill-warn\">pending</span>",
                ReviewStatus::Granted => "<span class=\"pill\">granted</span>",
                ReviewStatus::Refused => "<span class=\"pill\">refused</span>",
            };
            let actions = if r.status == ReviewStatus::Pending {
                format!(
                    "<button onclick=\"grantReview('{id}')\">Grant</button>\
                     <button class=\"danger\" onclick=\"refuseReview('{id}')\">Refuse</button>",
                    id = r.review_id
                )
            } else {
                let by = r.resolved_by.map(|u| short(&u)).unwrap_or_default();
                let reason = r.reason.as_deref().map(|x| format!(" — {}", html_escape(x))).unwrap_or_default();
                format!("<span class=\"muted\">by {}{}</span>", by, reason)
            };
            body.push_str(&format!(
                "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
                status,
                r.requested_at.format("%Y-%m-%d %H:%M"),
                short(&r.member_lct_id),
                r.plea.as_deref().map(html_escape).unwrap_or_default(),
                actions,
            ));
        }
        body.push_str("</tbody></table>");
    }

    body.push_str(OPERATOR_JS);
    Ok(layout(&s, "Admission queue", &body))
}

pub(crate) async fn manage_page(State(s): State<RestState>) -> Result<Html<String>, AdminError> {
    let ledger = s.ledger.lock().await;
    let projected = HubState::project(&*ledger);
    drop(ledger);

    let mut body = String::from(OPERATOR_BANNER);

    // Proactive admission: the Sovereign adds a known member directly (e.g. a
    // fleet machine whose pubkey is already committed in fleet-identity), without
    // waiting for them to submit a join request. Live — no restart.
    body.push_str("<h2>Add a member</h2>");
    body.push_str(
        "<p class=\"muted\">Add a known member directly (Sovereign act). Takes effect live — no restart.</p>\
         <div style=\"display:grid;grid-template-columns:max-content 1fr;gap:0.4rem 0.6rem;max-width:760px;align-items:center;\">\
         <label>LCT id</label><input id=\"add-lct\" placeholder=\"uuid\" style=\"font-family:monospace;padding:0.3rem;\">\
         <label>Pubkey (64 hex)</label><input id=\"add-key\" placeholder=\"Ed25519 public key, hex\" style=\"font-family:monospace;padding:0.3rem;\">\
         <label>Name</label><input id=\"add-name\" placeholder=\"(optional)\" style=\"padding:0.3rem;\">\
         <span></span><span><button onclick=\"addMember()\">Add member</button></span>\
         </div>",
    );

    body.push_str("<h2 style=\"margin-top:1.5rem\">Members</h2>");
    body.push_str("<p class=\"muted\">Re-key (rotate a member's channel pubkey) and remove take effect live — no serve restart.</p>");
    if projected.members.is_empty() {
        body.push_str("<p class=\"muted\">No members.</p>");
    } else {
        body.push_str("<table><thead><tr><th>LCT</th><th>Name</th><th>Pubkey</th><th>Actions</th></tr></thead><tbody>");
        for m in projected.members.values() {
            let name = m.name.as_deref().unwrap_or("(unnamed)");
            let pk_pill = if projected.member_pubkeys.contains_key(&m.lct_id) {
                "<span class=\"pill\">pinned</span>"
            } else {
                "<span class=\"pill pill-warn\">none</span>"
            };
            body.push_str(&format!(
                "<tr><td><code>{}</code></td><td>{}</td><td>{}</td>\
                 <td><button onclick=\"renameMember('{id}','{name_js}')\">Rename</button>\
                 <button onclick=\"rekey('{id}')\">Re-key</button>\
                 <button class=\"danger\" onclick=\"removeMember('{id}')\">Remove</button></td></tr>",
                m.lct_id,
                html_escape(name),
                pk_pill,
                id = m.lct_id,
                name_js = js_attr_escape(name),
            ));
        }
        body.push_str("</tbody></table>");
    }
    body.push_str(OPERATOR_JS);
    // ---- Sovereign Council (dp 2026-09-08: "i don't see a ui to edit council or roles") ----
    // Council changes were CLI-only (an offline store write with the passphrase). They are
    // now operator-plane acts through the same governance gate the MCP tools carry, live.
    let (holders, threshold) = {
        let l = s.ledger.lock().await;
        crate::rest::project_council(&s, &*l)
    };
    let council_mode = threshold.0 >= 2;
    let differential = {
        let l = s.ledger.lock().await;
        hub_lib::council_mirror::council_differential(&HubState::project(&*l), s.sovereign_lct_id)
    };
    body.push_str("<h2 style=\"margin-top:1.5rem\">Sovereign Council</h2>");
    body.push_str(&format!(
        "<p class=\"muted\">Threshold <b>{}-of-{}</b>. {}</p>",
        threshold.0, threshold.1,
        if council_mode {
            "<span class=\"pill\">council mode</span> Governed acts — including changes to this \
             council — go through <code>/council/propose</code> + <code>/sign</code>; the \
             single-signer controls below are refused by the gate while this holds."
        } else {
            "<span class=\"pill pill-warn\">single-signer</span> The Sovereign acts alone. Raising \
             the threshold to 2 or more hands further council changes to the council itself."
        }
    ));
    // PRD Sprint 3: the role-tree mirror and its differential, where the operator acts on it.
    match &differential.roles {
        None => body.push_str(
            "<p class=\"muted\">Role tree: <b>not mirrored</b>. Mirroring constitutes this council \
             as a role with one seat per holder, and first amends the law to protect the founding \
             Sovereign's seat. <button onclick=\"councilMirror()\">Mirror council onto roles</button></p>"),
        Some(roles) => {
            let q = roles.quorum;
            let verdict = if differential.agrees() {
                "<span class=\"pill\">agrees with the gate</span>".to_string()
            } else {
                let names: Vec<String> = differential.divergences.iter().map(|d| {
                    serde_json::to_value(d).ok()
                        .and_then(|v| v.get("divergence").and_then(|x| x.as_str()).map(str::to_string))
                        .unwrap_or_else(|| "divergence".into())
                }).collect();
                format!("<span class=\"pill pill-warn\">differs: {}</span>", html_escape(&names.join(", ")))
            };
            let cutover = if differential.cutover_permitted() { "permitted" } else { "not permitted" };
            body.push_str(&format!(
                "<p class=\"muted\">Role tree: council <code>{}</code> — {} established · {} occupied · \
                 {} required. {verdict} Cutover to occupancy-based signing: <b>{cutover}</b>.</p>",
                roles.council_role_lct_id, q.established, q.occupied, q.required,
            ));
        }
    }
    body.push_str("<table><thead><tr><th>Holder LCT</th><th>Name</th><th>Actions</th></tr></thead><tbody>");
    for h in &holders {
        let name = projected.members.get(h).and_then(|m| m.name.as_deref()).unwrap_or("");
        let action = if *h == s.sovereign_lct_id {
            "<span class=\"pill\">founding Sovereign</span>".to_string()
        } else {
            format!("<button class=\"danger\" onclick=\"councilRemove('{h}')\">Remove</button>")
        };
        body.push_str(&format!("<tr><td><code>{h}</code></td><td>{}</td><td>{action}</td></tr>", html_escape(name)));
    }
    body.push_str("</tbody></table>");
    body.push_str(
        "<div style=\"display:grid;grid-template-columns:max-content 1fr;gap:0.4rem 0.6rem;max-width:760px;align-items:center;margin-top:0.6rem\">\
         <label>Holder LCT id</label><input id=\"cc-lct\" placeholder=\"uuid\" style=\"font-family:monospace;padding:0.3rem;\">\
         <label>Pubkey (64 hex)</label><input id=\"cc-key\" placeholder=\"Ed25519 public key, hex\" style=\"font-family:monospace;padding:0.3rem;\">\
         <label>Name</label><input id=\"cc-name\" placeholder=\"(optional)\" style=\"padding:0.3rem;\">\
         <span></span><span><button onclick=\"councilAdd()\">Add council holder</button></span>\
         <label>Threshold M</label><input id=\"cc-m\" type=\"number\" min=\"1\" style=\"padding:0.3rem;width:6rem;\">\
         <span></span><span><button onclick=\"councilThreshold()\">Set threshold</button></span>\
         </div>",
    );

    // ---- Roles: a form over the EXISTING /tools/assign_role write tool (same plane, same
    // gate). No new route — the tool already existed; only the form did not.
    body.push_str("<h2 style=\"margin-top:1.5rem\">Assign a role</h2>");
    body.push_str("<p class=\"muted\">Witnessed as <code>RoleAssigned</code>; web4-core enforces who may hold what. Current fills are on <a href=\"/admin/roles\">Roles</a>.</p>");
    body.push_str(
        "<div style=\"display:grid;grid-template-columns:max-content 1fr;gap:0.4rem 0.6rem;max-width:760px;align-items:center;\">\
         <label>Role</label><select id=\"rl-role\" style=\"padding:0.3rem;\">\
           <option value=\"law_oracle\">law_oracle</option><option value=\"policy_entity\">policy_entity</option>\
           <option value=\"treasurer\">treasurer</option><option value=\"administrator\">administrator</option>\
           <option value=\"archivist\">archivist</option><option value=\"citizen\">citizen</option>\
           <option value=\"maintainer\">maintainer</option>\
           <option value=\"membership\">membership</option>\
           <option value=\"relations\">relations</option>\
           <option value=\"witness\">witness</option><option value=\"auditor\">auditor</option>\
         </select>\
         <label>Member LCT id</label><input id=\"rl-lct\" placeholder=\"uuid\" style=\"font-family:monospace;padding:0.3rem;\">\
         <span></span><span><button onclick=\"assignRole()\">Assign role</button></span>\
         </div>",
    );

    // ---- Role entities (Sprint 1b). Distinct from "Assign a role" above, and the
    // difference is the whole PRD: `/tools/assign_role` writes the society document,
    // whose map is keyed by the role's NAME, so it holds one assignment per name and
    // rotates on the second. These write ledger ENTITIES keyed by the role's own LCT,
    // which is what lets a role exist while vacant and lets many entities hold one
    // capacity.
    //
    // Rendered on the OPERATOR page and deliberately not on public `/admin/roles`:
    // a vacancy table publishes exactly when a council cannot reach quorum. That is a
    // tiered-disclosure call, and holding it at the operator tier is the reversible
    // direction — dp can open it, nobody can un-publish it.
    body.push_str("<h2 style=\"margin-top:1.5rem\">Role entities</h2>");
    body.push_str("<p class=\"muted\">A role is <em>filled</em> only while paired with an entity. \
        A vacant role exists and cannot act; the only act available to it is to be filled. \
        An <strong>office</strong> is constituted first and may sit vacant. A <strong>capacity</strong> \
        is created for its holder and there is no unfilled one. Retiring is the only exit, and it \
        erases nothing.</p>");
    // Sprint 2: rendered as a TREE, walked from the roots downward. That walk is also the
    // cycle defence at this layer — a ring has no root, so it is never entered. But
    // "never entered" would make a ring INVISIBLE, so anything the walk did not reach is
    // appended afterwards and flagged, because a corrupt lineage is the one thing an
    // operator most needs to see.
    let mut role_entities: Vec<(usize, &hub_lib::state::ProjectedRole)> = Vec::new();
    {
        let mut stack: Vec<(usize, uuid::Uuid)> =
            projected.root_roles().map(|r| (0usize, r.role_lct_id)).collect();
        stack.reverse();
        let mut seen = std::collections::BTreeSet::new();
        while let Some((depth, id)) = stack.pop() {
            if !seen.insert(id) { continue; }
            if let Some(r) = projected.roles.get(&id) {
                role_entities.push((depth, r));
                if depth + 1 < hub_lib::state::HubState::MAX_ROLE_DEPTH {
                    let mut kids: Vec<_> = projected.children_of(id).map(|c| c.role_lct_id).collect();
                    kids.reverse();
                    stack.extend(kids.into_iter().map(|k| (depth + 1, k)));
                }
            }
        }
        for r in projected.roles.values() {
            if !seen.contains(&r.role_lct_id) { role_entities.push((0, r)); }
        }
    }
    if role_entities.is_empty() {
        body.push_str("<p class=\"muted\">No role entities yet. The roles on \
            <a href=\"/admin/roles\">Roles</a> are society-document assignments, which predate this.</p>");
    } else {
        body.push_str("<table><thead><tr><th>Role</th><th>Kind</th><th>Role LCT</th>\
            <th>Occupant</th><th>State</th><th>Actions</th></tr></thead><tbody>");
        for (depth, r) in role_entities {
            let id = r.role_lct_id;
            let lineage = projected.lineage_of(id);
            let indent = "&nbsp;&nbsp;&nbsp;&nbsp;".repeat(depth);
            let kind = match r.role_kind {
                hub_lib::events::RoleKind::Office => "office",
                hub_lib::events::RoleKind::Capacity => "capacity",
            };
            let occupant = match r.occupant {
                Some(o) => {
                    let who = projected.members.get(&o).and_then(|m| m.name.as_deref()).unwrap_or("");
                    format!("<code>{o}</code> {}", html_escape(who))
                }
                None => "<span class=\"muted\">—</span>".to_string(),
            };
            // The kinds get DIFFERENT pills and different buttons, because they have
            // different lifecycles. Offering Fill on a spent capacity — which an earlier
            // cut did — invites the operator to do the one thing the model forbids, and a
            // UI that offers an act the surface refuses is a UI that teaches the wrong
            // model.
            let is_capacity = r.role_kind == hub_lib::events::RoleKind::Capacity;
            let state_pill = match (is_capacity, r.retired, r.occupant.is_some()) {
                (false, true, _)      => "<span class=\"pill\">retired</span>",
                (false, false, true)  => "<span class=\"pill\">filled</span>",
                (false, false, false) => "<span class=\"pill pill-warn\">vacant</span>",
                (true, true, _)       => "<span class=\"pill\">spent</span>",
                (true, false, true)   => "<span class=\"pill\">held</span>",
                // `is_incoherent_capacity()` — reported, never repaired.
                (true, false, false)  => "<span class=\"pill pill-warn\">unheld — invalid</span>",
            };
            // "Add seat" is offered on OFFICES only. A capacity is minted per holder and
            // unbounded, so constituted seats under one would multiply with its holders —
            // there is no coherent reading of "a seat within a citizenship". GPT's #846
            // note: the earlier "every usable role" wording was broader than the seat
            // definition `seats_of()` actually uses.
            let seat_btn = if !is_capacity {
                format!(" <button onclick=\"roleSeat('{id}')\">Add seat</button>")
            } else { String::new() };
            let actions = match (is_capacity, r.retired, r.occupant.is_some()) {
                (_, true, _) => "<span class=\"muted\">readable, not usable</span>".to_string(),
                (false, false, true) =>
                    format!("<button onclick=\"roleFill('{id}')\">Rotate</button> \
                             <button onclick=\"roleVacate('{id}')\">Vacate</button>{seat_btn}"),
                (false, false, false) =>
                    format!("<button onclick=\"roleFill('{id}')\">Fill</button>{seat_btn} \
                             <button class=\"danger\" onclick=\"roleRetire('{id}')\">Retire</button>"),
                // A held capacity has exactly one act: end it. Not vacate, not rotate, and
                // no seats beneath it.
                (true, false, true) =>
                    format!("<button class=\"danger\" onclick=\"roleSpend('{id}')\">Spend</button>"),
                (true, false, false) =>
                    "<span class=\"muted\">invalid state; not repaired here</span>".to_string(),
            };
            // `name` carries the indent markup this function built plus a `{:?}` of the
            // role, and `SocietyRole::Custom` holds operator free text — so escape the
            // ROLE and concatenate the markup, rather than escaping the whole string and
            // rendering the indent as literal `&amp;nbsp;`.
            let rendered_name = format!("{}{}{}", indent,
                if depth > 0 { "└ " } else { "" },
                html_escape(&format!("{:?}", r.role)));
            // Partial and corrupt get DIFFERENT warnings, and the dangling one names the
            // id it is missing — a warning that does not say what to go and look for is
            // most of the way to no warning at all.
            let flag = match &lineage {
                hub_lib::state::Lineage::Circular =>
                    " <span class=\"pill pill-warn\">circular lineage</span>".to_string(),
                hub_lib::state::Lineage::Dangling { missing_parent } =>
                    format!(" <span class=\"pill pill-warn\">dangling parent {missing_parent}</span>"),
                _ => String::new(),
            };
            body.push_str(&format!(
                "<tr><td>{rendered_name}{flag}</td><td>{kind}</td><td><code>{id}</code></td><td>{occupant}</td>\
                 <td>{state_pill}</td><td>{actions}</td></tr>"));
        }
        body.push_str("</tbody></table>");
    }
    body.push_str(
        "<div style=\"display:grid;grid-template-columns:max-content 1fr;gap:0.4rem 0.6rem;max-width:760px;align-items:center;margin-top:0.6rem\">\
         <label>Role name</label><input id=\"re-role\" placeholder=\"council-member, citizen, auditor…\" style=\"padding:0.3rem;\">\
         <label>Kind</label><select id=\"re-kind\" style=\"padding:0.3rem;\">\
           <option value=\"office\">office — constituted, may be vacant, counts toward quorum</option>\
           <option value=\"capacity\">capacity — per-holder, created on demand, never vacant</option>\
         </select>\
         <label>Charter</label><input id=\"re-charter\" placeholder=\"(optional) what this role may do\" style=\"padding:0.3rem;\">\
         <label>Holder LCT id</label><input id=\"re-occ\" placeholder=\"required for a capacity, blank for an office\" style=\"font-family:monospace;padding:0.3rem;\">\
         <label>Within role</label><input id=\"re-parent\" placeholder=\"(optional) parent role LCT — makes this a seat\" style=\"font-family:monospace;padding:0.3rem;\">\
         <span></span><span><button onclick=\"roleCreate()\">Constitute role</button></span>\
         </div>",
    );

    Ok(layout(&s, "Manage members", &body))
}

fn ignition_tier_name(t: hub_lib::law::IgnitionTier) -> &'static str {
    match t {
        hub_lib::law::IgnitionTier::Unknown => "unknown seal",
        hub_lib::law::IgnitionTier::HostKey => "host-key",
        hub_lib::law::IgnitionTier::Tpm2 => "tpm2",
        hub_lib::law::IgnitionTier::HostTpm2 => "host+tpm2",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rest::channel_e2e_tests::{fresh_rest_state, witness_for_test};
    use axum::extract::State;
    use uuid::Uuid;

    /// The page HTML, driven through the REAL route handler — not a helper.
    /// Re-inlining the rendering cannot make these guards vacuous.
    async fn render(h: Result<Html<String>, AdminError>) -> String {
        h.map(|Html(s)| s).unwrap_or_else(|e| panic!("handler failed: {} {}", e.0, e.1))
    }

    /// Issue 1021: the join line names this hub's address, never a literal `<this-host>`.
    /// Asserted without pinning which address: another test sets HUB_PUBLIC_BASE_URL, which
    /// `public_origin` rightly prefers over Host.
    #[tokio::test]
    async fn the_about_page_renders_the_real_host_not_a_placeholder() {
        let (_tmp, s) = fresh_rest_state(None).await;
        let mut headers = axum::http::HeaderMap::new();
        headers.insert(axum::http::header::HOST, "hub.example.org".parse().unwrap());
        let html = render(landing_page(State(s), headers).await).await;
        assert!(!html.contains("this-host"), "{html}");
        assert!(html.contains("hestia connect-hub http"), "{html}");
    }

    /// PRD_JOINED_SITE_ROLE_SCOPED_VISIBILITY R10: the law page lists every kind of link with how
    /// long it works now, default or set by law, and its bounds.
    #[tokio::test]
    async fn the_law_page_lists_every_link_lifetime() {
        let (_tmp, s) = fresh_rest_state(Some("version: \"1.0.0\"\nlink_lifetimes:\n  by_role:\n    chapter_lead:\n      sign_in: 5m\n")).await;
        let html = render(law(State(s)).await).await;
        assert!(html.contains("How long links work"), "{html}");
        for kind in hub_lib::link_lifetimes::LinkKind::ALL {
            assert!(html.contains(&format!("<code>{}</code>", kind.as_str())), "{kind} missing: {html}");
        }
        assert!(html.contains("until used, or replaced by a newer reminder"), "{html}");
        assert!(html.contains("for 15 minutes") && html.contains("chapter_lead: 5 minutes") && html.contains("1m to 1d"), "{html}");
    }

    /// Off a chapter hub, `/about-this-hub/technical` is the protocol page exactly as it was.
    #[tokio::test]
    async fn the_technical_page_off_a_chapter_hub_is_the_protocol_page() {
        let (_tmp, s) = fresh_rest_state(None).await;
        let r = technical_page(State(s.clone()), axum::http::HeaderMap::new()).await;
        let html = String::from_utf8(axum::body::to_bytes(r.into_body(), 1 << 20).await.unwrap().to_vec()).unwrap();
        assert_eq!(html, render(landing_page(State(s), axum::http::HeaderMap::new()).await).await);
        assert!(!html.contains("class=\"flyer"), "{html}");
    }

    /// The Seats + Threshold rows of a public page, exactly as rendered.
    fn quorum_panel(html: &str) -> String {
        let start = html.find("<dt>Seats</dt>").expect("the page renders a Seats row");
        let t = start + html[start..].find("<dt>Threshold</dt>").expect("and a Threshold row");
        let end = t + html[t..].find("</dd>").expect("closed") + "</dd>".len();
        html[start..end].to_string()
    }

    /// The two public council surfaces render ONE reading of the quorum.
    ///
    /// Before this they computed it separately and disagreed on a fleet-shaped hub: the roles
    /// page counted council holders WITHOUT the founding Sovereign and the council page WITH,
    /// and the roles page still said the threshold was "recorded only; Phase 2 will enforce" —
    /// on a hub where council mode refuses single-signer writes. Two transparency pages
    /// disagreeing about whether a body can act is the failure the N/O/M ruling names.
    #[tokio::test]
    async fn the_public_roles_and_council_pages_render_one_quorum() {
        let (_tmp, state) = fresh_rest_state(None).await;
        for _ in 0..2 {
            witness_for_test(&state, HubEvent::CouncilMemberAdded {
                member_lct_id: Uuid::new_v4(),
                member_pubkey_hex: "00".repeat(32),
                added_by: state.sovereign_lct_id,
                member_name: None,
            }).await;
        }
        witness_for_test(&state, HubEvent::CouncilThresholdChanged {
            new_m: 2, initiated_by: state.sovereign_lct_id,
        }).await;

        let roles_html = render(roles(State(state.clone())).await).await;
        let council_html = render(council(State(state.clone())).await).await;
        let (a, b) = (quorum_panel(&roles_html), quorum_panel(&council_html));
        assert_eq!(a, b, "one quorum, two pages");
        assert!(a.contains("3 established · 3 occupied · 2 required"),
            "the founding Sovereign is a seat like any other: {a}");
        assert!(a.contains("2-of-3") && a.contains("council enforcement active"), "{a}");
        assert!(a.contains("quorum reachable"), "{a}");
        assert!(!roles_html.contains("recorded only"),
            "the roles page no longer claims an enforced threshold is unenforced");
    }

    /// The single `<tr>` for one member. Asserting against the whole page
    /// would let another member's pill satisfy the assertion.
    fn member_row(html: &str, lct: Uuid) -> String {
        html.split("<tr>")
            .find(|row| row.contains(&lct.to_string()))
            .unwrap_or_else(|| panic!("no row for {lct} in:\n{html}"))
            .to_string()
    }

    async fn member_with_skill(s: &RestState, skill: &str, name: &str) -> Uuid {
        let lct = Uuid::new_v4();
        witness_for_test(s, HubEvent::MemberAdded {
            member_lct_id: lct,
            added_by: s.sovereign_lct_id,
            member_name: Some(name.to_string()),
            member_pubkey_hex: None,
            anchor_level: None,
            trust_ceiling: None,
        }).await;
        witness_for_test(s, HubEvent::MemberSkillDeclared {
            member_lct_id: lct,
            skill: skill.to_string(),
            declared_by: lct, // a member-self act: the member IS the declarer
        }).await;
        lct
    }

    /// The escalation this fix closes. `declare_skill` is a member-self act, so
    /// ANY citizen can write this string; `/admin/members` and the
    /// Sovereign-signing `/admin/api/*` writes are merged into one app on one
    /// origin (main.rs), so script in this cell runs same-origin with
    /// add-member / remove / re-key / amend-law.
    #[tokio::test]
    async fn a_declared_skill_cannot_smuggle_script_onto_the_operators_page() {
        let (_tmp, s) = fresh_rest_state(None).await;
        let payload = r#"<img src=x onerror="fetch('/admin/api/members/add',{method:'POST'})">"#;
        member_with_skill(&s, payload, "Mallory").await;

        let html = render(members(State(s.clone())).await).await;
        assert!(!html.contains("<img src=x"), "raw tag reached the operator page:\n{html}");
        assert!(!html.contains("onerror=\""), "live event handler reached the operator page");
        assert!(
            html.contains("&lt;img src=x onerror=&quot;fetch("),
            "the skill must still be SHOWN, escaped — got:\n{html}"
        );
    }

    /// Escaping must not be achieved by dropping the content: this is the
    /// baseline that stops "escape everything into nothing" from passing the
    /// guard above, and it pins that the name cell is escaped in the same pass.
    #[tokio::test]
    async fn an_ordinary_skill_still_renders_readably_and_the_name_is_escaped_too() {
        let (_tmp, s) = fresh_rest_state(None).await;
        member_with_skill(&s, "Rust & Systems", "<b>Alice</b>").await;

        let html = render(members(State(s.clone())).await).await;
        // `rust & systems` — the projection lowercases skills; `&` is escaped.
        assert!(html.contains("rust &amp; systems"), "skill lost or mangled:\n{html}");
        assert!(!html.contains("<b>Alice</b>"), "member name is not escaped");
        assert!(html.contains("&lt;b&gt;Alice&lt;/b&gt;"), "member name lost:\n{html}");
    }

    /// Measured on the live Web4 Fleet hub 2026-08-02: `/admin` reported
    /// "Members 9 / Member pubkeys pinned 8", and the one warned row on
    /// `/admin/members` was the founding Sovereign itself. The Sovereign's key
    /// is loaded from the identity store and seeded into the resolver directly
    /// (rest.rs `RestState::new`), so it is keyed and verifying every ledger
    /// entry while `member_pubkeys` — which only ever holds MemberAdded
    /// pubkeys — will never contain it. The pill read the raw map, so the one
    /// identity that definitionally cannot be unkeyed was flagged forever.
    #[tokio::test]
    async fn the_sovereigns_own_member_row_is_not_reported_as_unkeyed() {
        let (_tmp, s) = fresh_rest_state(None).await;
        // Exactly the live shape: the Sovereign carries a member row, added
        // without a MemberAdded pubkey.
        witness_for_test(&s, HubEvent::MemberAdded {
            member_lct_id: s.sovereign_lct_id,
            added_by: s.sovereign_lct_id,
            member_name: Some("Sovereign".to_string()),
            member_pubkey_hex: None,
            anchor_level: None,
            trust_ceiling: None,
        }).await;

        let html = render(members(State(s.clone())).await).await;
        let row = member_row(&html, s.sovereign_lct_id);
        assert!(
            !row.contains("pill-warn"),
            "the Sovereign is keyed via the identity store and must not be warned as unkeyed:\n{row}"
        );
        assert!(row.contains("yes (sovereign key)"), "row did not name the key's source:\n{row}");
    }

    /// The same defect one handler away: `CouncilMemberAdded` puts the holder's
    /// key in `council_pubkeys` and, in the same arm, adds them to `members`
    /// (state.rs). It never touches `member_pubkeys`. So every co-Sovereign got
    /// a member row that claimed it had no pubkey — while `RestState::new`
    /// seeds the resolver from `council_pubkeys` and their envelopes verify.
    #[tokio::test]
    async fn a_council_holders_row_is_not_reported_as_unkeyed() {
        let (_tmp, s) = fresh_rest_state(None).await;
        let holder = Uuid::new_v4();
        witness_for_test(&s, HubEvent::CouncilMemberAdded {
            member_lct_id: holder,
            member_pubkey_hex: "aa".repeat(32),
            added_by: s.sovereign_lct_id,
            member_name: Some("Holder".to_string()),
        }).await;

        let html = render(members(State(s.clone())).await).await;
        let row = member_row(&html, holder);
        assert!(
            !row.contains("pill-warn"),
            "a council holder is keyed via council_pubkeys and must not be warned:\n{row}"
        );
        assert!(row.contains("yes (council key)"), "row did not name the key's source:\n{row}");
    }

    /// The warning must still FIRE for the state it exists to report, or the
    /// two fixes above would have been "stop warning" rather than "warn
    /// accurately". An ordinary member added with no pubkey — still reachable,
    /// since key-at-mint made `member_pubkey_hex` available on every minting
    /// path but left it optional for back-compat — is genuinely unable to open
    /// a sealed channel.
    #[tokio::test]
    async fn an_ordinary_keyless_member_is_still_warned_and_the_label_does_not_claim_it_is_legacy() {
        let (_tmp, s) = fresh_rest_state(None).await;
        let ghost = Uuid::new_v4();
        witness_for_test(&s, HubEvent::MemberAdded {
            member_lct_id: ghost,
            added_by: s.sovereign_lct_id,
            member_name: Some("Ghost".to_string()),
            member_pubkey_hex: None,
            anchor_level: None,
            trust_ceiling: None,
        }).await;

        let html = render(members(State(s.clone())).await).await;
        let row = member_row(&html, ghost);
        assert!(row.contains("pill-warn"), "a genuinely keyless member must still be warned:\n{row}");
        // The old label asserted this state could only predate V2-12. It is
        // reachable today, so the label named the wrong cause and pointed the
        // operator at no remedy.
        assert!(
            !row.contains("pre-V2-12"),
            "the label still claims a keyless member must be legacy:\n{row}"
        );
        assert!(row.contains("re-key"), "the warning must name the only repair:\n{row}");
    }

    /// `SocietyRole::Custom(String)` is free text and `Debug` does not escape
    /// HTML. Sovereign-supplied (role assignment is Sovereign-only), so this is
    /// self-inflicted rather than an escalation — but it is the same defect,
    /// and the ledger table renders on `/admin` and `/admin/ledger`.
    #[tokio::test]
    async fn a_custom_role_name_is_escaped_in_the_ledger_summary() {
        use web4_core::role::SocietyRole;
        let summary = event_summary(&HubEvent::RoleAssigned {
            role: SocietyRole::Custom("<script>alert(1)</script>".into()),
            role_lct_id: Uuid::new_v4(),
            assigned_to: Uuid::new_v4(),
            assigned_by: Uuid::new_v4(),
        });
        assert!(!summary.contains("<script>"), "raw script tag in ledger summary: {summary}");
        assert!(summary.contains("&lt;script&gt;"), "role name lost: {summary}");
    }

    /// `&s[..12]` on a String is a BYTE slice and panics mid-codepoint. Every
    /// writer validates this field as hex today, so this guard is against the
    /// page's availability if that ever stops being true — the admission queue
    /// going down IS admissions going down.
    #[tokio::test]
    async fn the_admission_queue_survives_a_pubkey_that_is_not_ascii() {
        let (_tmp, s) = fresh_rest_state(None).await;
        witness_for_test(&s, HubEvent::MemberJoinRequested {
            sponsor_note: None,
            request_id: Uuid::new_v4(),
            member_lct_id: Uuid::new_v4(),
            // Byte 12 must land INSIDE a codepoint, not merely past one — an
            // all-`é` string puts a boundary exactly at 12 and the byte-slice
            // mutant survives it (measured 2026-07-30). One ASCII byte first
            // shifts every `é` odd, so byte 12 is the tail of the 6th.
            member_pubkey_hex: "aéééééééééé".to_string(),
            invite_party_id: None,
            invite_digest: None,
            name: Some("Applicant".into()),
            message: None,
            requested_at: chrono::Utc::now(),
            anchor_level: None,
            asserted_trust_ceiling: None,
        }).await;

        let html = render(joins_page(State(s.clone())).await).await;
        assert!(html.contains("Applicant"), "the queue must still render:\n{html}");
    }
}

/// Commitments K1 (PRD_COMMITMENTS §7): who owes what, ordered by whose move it is. The forms
/// write through `/admin/api/commitments` and `/admin/api/contacts`. Names come from the roster
/// and the contact book; the ledger holds only ids (C3).
pub(crate) async fn commitments_page(State(s): State<RestState>) -> Result<Html<String>, AdminError> {
    use hub_lib::commitments::{ContactBook, QueuePos};
    let projected = { let l = s.ledger.lock().await; s.projected(&l) };
    let book = ContactBook::load(&ContactBook::path(&s.paths.root))?;
    let name_of = |p: &hub_lib::commitments::PartyRef| {
        let v = crate::rest::commitments::party_view(&projected, &book, p);
        match (v["name"].as_str(), v["erased"].as_bool()) {
            (Some(n), _) => html_escape(n),
            (None, Some(true)) => "<span class=\"muted\">(erased contact)</span>".to_string(),
            (None, _) => format!("<code>{}</code>", html_escape(&p.party_id)),
        }
    };

    let mut body = String::from(OPERATOR_BANNER);
    body.push_str("<h2>Commitments</h2><p class=\"muted\">Who owes what, and whose move it is. \
        Silence moves a commitment along owner → backup → leads; it never records a verdict. \
        Naming someone is not their acknowledgement.</p>");
    let open = crate::rest::commitments::open_by_queue(&projected);
    if open.is_empty() {
        body.push_str("<p class=\"muted\">No open commitments.</p>");
    } else {
        body.push_str("<table><thead><tr><th>Waiting on</th><th>Since</th><th>Commitment</th><th>Owner</th>\
                       <th>Backup</th><th>Due</th><th>Actions</th></tr></thead><tbody>");
        for c in open {
            let waiting = match c.queue {
                QueuePos::Owner => "owner",
                QueuePos::Backup => "<span class=\"pill pill-warn\">backup</span>",
                QueuePos::Leads => "<span class=\"pill pill-warn\">leads</span>",
            };
            let ack = if c.owner_acknowledged() { "" } else { " <span class=\"muted\">(not yet acknowledged)</span>" };
            body.push_str(&format!(
                "<tr><td>{waiting}</td><td>{since}</td><td>{title}</td><td>{owner}{ack}</td><td>{backup}</td><td>{due}</td>\
                 <td><button onclick=\"cmMove('{id}','update')\">Update</button>\
                 <button onclick=\"cmMove('{id}','stuck')\">Stuck</button>\
                 <button onclick=\"cmHandoff('{id}')\">Hand off</button>\
                 <button onclick=\"cmAck('{id}')\">Acknowledged</button>\
                 <button onclick=\"cmResolve('{id}','done')\">Done</button>\
                 <button class=\"danger\" onclick=\"cmResolve('{id}','withdrawn')\">Withdraw</button></td></tr>",
                since = c.queue_since.format("%Y-%m-%d %H:%M UTC"),
                title = html_escape(&c.title),
                owner = name_of(&c.owner),
                backup = name_of(&c.backup),
                due = c.due_at.map(|d| d.format("%Y-%m-%d").to_string()).unwrap_or_default(),
                id = js_attr_escape(&c.commitment_id),
            ));
        }
        body.push_str("</tbody></table>");
    }

    // Party choices: members by roster name, contacts by book name. The value carries the kind.
    let mut parties = String::new();
    for m in projected.members.values() {
        parties.push_str(&format!("<option value=\"member:{id}\">{} (member)</option>",
            html_escape(m.name.as_deref().unwrap_or("(unnamed)")), id = m.lct_id));
    }
    for (id, c) in &book.contacts {
        parties.push_str(&format!("<option value=\"contact:{}\">{} (contact)</option>",
            html_escape(id), html_escape(&c.name)));
    }
    let mut roles = String::new();
    for r in projected.roles.values().filter(|r| !r.retired) {
        roles.push_str(&format!("<option value=\"{}\">{}</option>", r.role_lct_id, html_escape(&format!("{:?}", r.role))));
    }
    body.push_str(&format!(
        "<h2 style=\"margin-top:1.5rem\">Open a commitment</h2>\
         <div style=\"display:grid;grid-template-columns:max-content 1fr;gap:0.4rem 0.6rem;max-width:760px;align-items:center;\">\
         <label>What</label><input id=\"cm-title\" maxlength=\"80\" placeholder=\"Venue AV\" style=\"padding:0.3rem;\">\
         <label>Owner</label><select id=\"cm-owner\">{parties}</select>\
         <label>Backup</label><select id=\"cm-backup\">{parties}</select>\
         <label>Leads role</label><select id=\"cm-leads\">{roles}</select>\
         <label>Quiet hours before moving on</label><input id=\"cm-ladder\" value=\"48,24,24\" style=\"padding:0.3rem;\">\
         <label>Due (optional)</label><input id=\"cm-due\" type=\"date\" style=\"padding:0.3rem;\">\
         <span></span><span><button onclick=\"cmOpen()\">Open</button></span></div>\
         <h2 style=\"margin-top:1.5rem\">Contacts</h2>\
         <p class=\"muted\">People with no hub key yet. Kept off the ledger, in a file only this operator reads; erase removes them.</p>"));
    if !book.contacts.is_empty() {
        body.push_str("<table><thead><tr><th>Name</th><th>Address</th><th></th></tr></thead><tbody>");
        for (id, c) in &book.contacts {
            body.push_str(&format!(
                "<tr><td>{}</td><td>{}</td><td><button class=\"danger\" onclick=\"cmErase('{}')\">Erase</button></td></tr>",
                html_escape(&c.name), html_escape(&c.address), js_attr_escape(id)));
        }
        body.push_str("</tbody></table>");
    }
    body.push_str(
        "<div style=\"display:flex;gap:0.5rem;margin-top:0.5rem\">\
         <input id=\"ct-name\" placeholder=\"Name\" style=\"padding:0.3rem;\">\
         <input id=\"ct-addr\" placeholder=\"email\" style=\"padding:0.3rem;\">\
         <button onclick=\"ctAdd()\">Add contact</button></div>");
    body.push_str(&format!("<script>const CM_OPERATOR='{}';</script>", s.sovereign_lct_id));
    body.push_str(OPERATOR_JS);
    body.push_str(COMMITMENTS_JS);
    Ok(layout(&s, "Commitments", &body))
}

const COMMITMENTS_JS: &str = r#"<script>
function cmParty(v){ const i=v.indexOf(':'); return {kind:v.slice(0,i), party_id:v.slice(i+1)}; }
function cmBy(){ const b=prompt('Who moved it? Their id (blank = you, the operator):'); if(b===null) return null; return b.trim()||CM_OPERATOR; }
function cmOpen(){
  const title=document.getElementById('cm-title').value.trim();
  const ladder=document.getElementById('cm-ladder').value.split(',').map(x=>parseInt(x.trim(),10));
  const due=document.getElementById('cm-due').value;
  if(!title){ alert('Say what the commitment is.'); return; }
  hubAct('/admin/api/commitments',{title:title, owner:cmParty(document.getElementById('cm-owner').value),
    backup:cmParty(document.getElementById('cm-backup').value), leads_role:document.getElementById('cm-leads').value,
    ladder:ladder, due_at: due ? due+'T23:59:00Z' : null});
}
function cmMove(id,kind){ const by=cmBy(); if(by) hubAct('/admin/api/commitments/'+id+'/move',{by:by,move_kind:kind}); }
function cmHandoff(id){ const by=cmBy(); if(!by) return; const to=prompt('Hand to (member:<id> or contact:<id>):'); if(to) hubAct('/admin/api/commitments/'+id+'/move',{by:by,move_kind:'handoff',to:cmParty(to.trim())}); }
function cmAck(id){ const p=prompt('Whose acknowledgement are you relaying? Their id:'); if(p) hubAct('/admin/api/commitments/'+id+'/acknowledge',{party_id:p.trim()}); }
function cmResolve(id,outcome){ const by=cmBy(); if(by && confirm('Record this commitment as '+outcome+'? It cannot be reopened.')) hubAct('/admin/api/commitments/'+id+'/resolve',{outcome:outcome,by:by}); }
function ctAdd(){ const n=document.getElementById('ct-name').value.trim(), a=document.getElementById('ct-addr').value.trim(); if(n&&a) hubAct('/admin/api/contacts',{name:n,address:a}); }
function cmErase(id){ if(confirm('Erase this contact? Their name and address are deleted; commitments keep only an id.')) hubAct('/admin/api/contacts/'+id+'/erase'); }
</script>"#;

/// Operator-plane GUI pages (member roster, admit/deny + member management).
/// Mounted ONLY on the loopback operator listener, alongside the read-only
/// dashboard router.
pub fn operator_router(state: RestState) -> Router {
    Router::new()
        .route("/admin", get(overview))
        .route("/admin/members", get(members))
        .route("/admin/hubs", get(hubs))
        .route("/admin/joins", get(joins_page))
        .route("/admin/manage", get(manage_page))
        .route("/admin/commitments", get(commitments_page))
        // Moved off the public plane (review 2026-07-23): these render act
        // payloads / relationship data — roster, skills, profile values (all
        // tiers), pair metadata. Public transparency = law + roles + council;
        // history browsing is an operator affordance.
        .route("/admin/ledger", get(ledger_list))
        .route("/admin/ledger/:index", get(ledger_detail))
        .route("/admin/pairs", get(pairs))
        .with_state(state)
}


#[cfg(test)]
mod ratified_surface_tests {
    use super::*;
    use crate::rest::channel_e2e_tests::fresh_rest_state;
    use axum::extract::State;

    async fn overview_html(s: &RestState) -> String {
        overview(State(s.clone())).await.map(|Html(h)| h)
            .unwrap_or_else(|e| panic!("overview failed: {} {}", e.0, e.1))
    }

    fn write_manifest(s: &RestState, json: &str) {
        std::fs::write(s.paths.ratified_manifest(), json).expect("write manifest");
    }

    /// `HUB_EXEC_PATH` is process-global, and cargo runs these tests on
    /// parallel threads — one test's `set_var` leaks into another's read.
    /// (Caught by the full-suite run: both env tests passed in isolation and
    /// one failed together, which is how env-racing test flakiness always
    /// presents.) Every test that touches the variable takes this lock, so
    /// they serialize against each other while the rest of the suite still
    /// runs in parallel.
    static EXEC_PATH_ENV: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// **The guard must be run against what it guards.** Each arm INDUCES its
    /// condition and asserts the operator page changes — a rendering test that
    /// only ever sees one state proves nothing about the other.
    #[tokio::test]
    async fn operator_page_distinguishes_unknown_stale_and_current() {
        let (_tmp, state) = fresh_rest_state(None).await;

        // ARM 1 — nothing ratified. Must read `unknown`, never a pass, and must
        // carry the WARNING pill: an operator scanning the page cannot be
        // allowed to read "we could not check" as "checked and fine".
        let html = overview_html(&state).await;
        assert!(html.contains("Deploy ratification"), "the section renders");
        assert!(html.contains("no manifest at"), "says what is missing");
        let running_line = html.split("<dt>Running</dt>").nth(1).expect("running row");
        assert!(running_line.contains("pill-warn"),
            "an unknown seat wears the warning pill, not a neutral one");
        assert!(!running_line.starts_with("<dd><span class=\"pill\">current</span>"),
            "unratified must never render current");

        // ARM 2 — a manifest ratifying a DIFFERENT commit. This is the
        // parked-checkout shape: the binary is clean and newer than merged
        // source (every currency arm passes) but nobody ratified this commit.
        write_manifest(&state, r#"{"ratified_git_sha":"0000000deadbeef00000000deadbeef000000000","ratified_by":"dp"}"#);
        let html = overview_html(&state).await;
        let running_line = html.split("<dt>Running</dt>").nth(1).expect("running row");
        assert!(running_line.contains("STALE"),
            "a clean build of an unratified commit is STALE, not current:\n{running_line}");
        assert!(html.contains("0000000deadbeef"), "the ratified sha is shown for comparison");

        // ARM 3 — ratify what is actually running. Under `cargo test` the build
        // stamp may be `unknown` provenance, which is legitimately `unknown`
        // rather than `current`; assert the DISCRIMINATING property instead —
        // matching the running commit must not still read STALE-for-mismatch.
        let running_sha = hub_lib::build_info::BUILD.git_sha;
        if running_sha != "unknown" {
            write_manifest(&state, &format!(
                r#"{{"ratified_git_sha":"{running_sha}","ratified_by":"dp"}}"#));
            let html = overview_html(&state).await;
            let running_line = html.split("<dt>Running</dt>").nth(1).expect("running row");
            assert!(!running_line.contains("is ratified for this seat"),
                "a matching commit must not report a commit mismatch:\n{running_line}");
        }
    }

    /// A manifest that exists but is malformed is its own state — not silently
    /// the same as absent, and emphatically not a pass.
    #[tokio::test]
    async fn a_malformed_manifest_is_surfaced_not_swallowed() {
        let (_tmp, state) = fresh_rest_state(None).await;
        write_manifest(&state, "{ this is not json");
        let html = overview_html(&state).await;
        assert!(html.contains("manifest unreadable"),
            "a broken ratification record is shown to the operator");
        let running_line = html.split("<dt>Running</dt>").nth(1).expect("running row");
        assert!(running_line.contains("pill-warn"), "and still fails closed");
    }

    /// Review follow-up (PR 708): with no configured exec path, the staged arm
    /// must say UNKNOWN — it must not label this process's own image as "what
    /// the supervisor will run next", which would report a fact about the
    /// present as a fact about the next restart.
    #[tokio::test]
    async fn staged_arm_does_not_infer_the_future_exec_path() {
        let (_tmp, state) = fresh_rest_state(None).await;
        write_manifest(&state, &format!(
            r#"{{"ratified_git_sha":"abcdef1234567890abcdef1234567890abcdef12","ratified_binary_sha256":"{}"}}"#,
            "aa".repeat(32)));
        let _env = EXEC_PATH_ENV.lock().unwrap_or_else(|e| e.into_inner());
        std::env::remove_var("HUB_EXEC_PATH");
        let html = overview_html(&state).await;
        let staged_line = html.split("<dt>Staged at exec path</dt>").nth(1).expect("staged row");
        assert!(staged_line.contains("unknown"),
            "unconfigured next-exec path is unknown, not inferred:\n{staged_line}");
        assert!(staged_line.contains("not assumed") || staged_line.contains("NOT assumed"),
            "and says so explicitly:\n{staged_line}");
    }

    /// The staged arm answers BEFORE a restart: an unratified artifact at the
    /// exec path is a fact the operator should see now, not discover after the
    /// ignition that makes it the running binary.
    #[tokio::test]
    async fn staged_artifact_mismatch_is_visible_without_a_restart() {
        let (tmp, state) = fresh_rest_state(None).await;
        // A manifest that ratifies some binary digest...
        write_manifest(&state, &format!(
            r#"{{"ratified_git_sha":"abcdef1234567890abcdef1234567890abcdef12","ratified_binary_sha256":"{}"}}"#,
            "aa".repeat(32)));
        // ...and an artifact at the exec path that is NOT it.
        let staged = tmp.path().join("staged-hub");
        std::fs::write(&staged, b"an unratified binary").unwrap();
        let _env = EXEC_PATH_ENV.lock().unwrap_or_else(|e| e.into_inner());
        std::env::set_var("HUB_EXEC_PATH", &staged);
        let html = overview_html(&state).await;
        std::env::remove_var("HUB_EXEC_PATH");

        let staged_line = html.split("<dt>Staged at exec path</dt>").nth(1).expect("staged row");
        assert!(staged_line.contains("STALE"), "staged mismatch is STALE:\n{staged_line}");
        assert!(staged_line.contains("next restart"),
            "the operator is told the consequence, not just the fact");
    }
}
