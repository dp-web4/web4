// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Metalinxx Inc.

//! `hub-intake`: the chapter's inbound carrier (`hub/docs/PRD_CHAPTER_PRODUCT.md`).
//!
//! The chapter keeps its address and its mail program. A copy of what arrives there (a forward,
//! or a mailbox the chapter shares) lands in a mailbox this carrier reads. Each pass:
//! 1. asks the IMAP server, through `curl`, for messages newer than the last one handed over;
//! 2. reads each one: sender, subject, Message-ID, date and the plain text;
//! 3. hands it to `POST /admin/api/chapter/intake` on the hub's operator plane, which opens a job
//!    for the committee that answers the chapter's address.
//!
//! A message the hub refuses for what it is (a 400 or 413 answer: say a Message-ID or sender
//! address it does not accept) is not retried: it is recorded in `<state_file stem>.quarantine.jsonl`
//! beside the state file, logged at error level, and the carrier moves on to later mail. It stays
//! in the mailbox. Any other failure (the link, a locked or not-ready hub, the operator token)
//! stops the pass and the same message is tried again next pass.
//!
//! The hub never sees the mailbox login. The hub dedups by Message-ID, so a pass that dies
//! half-way and runs again opens nothing twice. Auto-replies and messages from the hub's own
//! sending address are skipped, so a nudge bounced back can't become a job.
//!
//! Usage: `hub-intake --config intake.json [--dry-run] [--every SECS]`.

use std::path::{Path, PathBuf};
use std::process::Stdio;

use anyhow::{bail, Context, Result};
use chrono::{DateTime, Utc};
use clap::Parser;
use serde::{Deserialize, Serialize};

#[derive(Parser)]
#[command(name = "hub-intake", about = "Hand new mail in the chapter's inbox to the hub as requests")]
struct Args {
    #[arg(long)]
    config: PathBuf,
    /// Print what would be handed over; change nothing.
    #[arg(long)]
    dry_run: bool,
    /// Run a pass every SECS seconds instead of once.
    #[arg(long)]
    every: Option<u64>,
}

#[derive(Clone, Debug, Deserialize)]
struct Config {
    /// The hub's operator plane, e.g. `http://127.0.0.1:8782`.
    hub_admin_url: String,
    /// The mailbox, e.g. `imaps://imap.gmail.com:993/INBOX`.
    imap_url: String,
    /// A 0600 netrc file with the mailbox login, passed to curl so it is never on a command line.
    netrc_file: PathBuf,
    #[serde(default = "default_curl")]
    curl: PathBuf,
    /// Where the carrier remembers the last message it handed over. Messages the hub refused are
    /// recorded beside it, in the same name with the extension `.quarantine.jsonl`.
    state_file: PathBuf,
    /// Addresses whose mail is never a request: the hub's own sender, at least.
    #[serde(default)]
    ignore_from: Vec<String>,
    /// On the very first pass, how many days back to pick up. Later passes take only new mail.
    #[serde(default = "default_backfill")]
    backfill_days: i64,
    /// The hub's `operator.token`, for a hub run with `HUB_OPERATOR_AUTH=token`. Sent as
    /// `X-Operator-Token`. Omit it on a loopback-only hub.
    #[serde(default)]
    operator_token_file: Option<PathBuf>,
}

/// Read the operator token file, if one is configured. A configured file that is missing or
/// empty is an error at start.
fn read_operator_token(file: Option<&Path>) -> Result<Option<String>> {
    let Some(f) = file else { return Ok(None) };
    let t = std::fs::read_to_string(f).with_context(|| format!("reading operator_token_file {}", f.display()))?;
    let t = t.trim();
    if t.is_empty() {
        bail!("operator_token_file {} is empty", f.display());
    }
    Ok(Some(t.to_string()))
}

fn default_curl() -> PathBuf {
    PathBuf::from("curl")
}

fn default_backfill() -> i64 {
    1
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct CarrierState {
    last_uid: Option<u64>,
}

impl CarrierState {
    fn load(path: &Path) -> Result<Self> {
        match std::fs::read(path) {
            Ok(b) => serde_json::from_slice(&b).context("reading the intake state file"),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e.into()),
        }
    }

    fn save(&self, path: &Path) -> Result<()> {
        let tmp = path.with_extension("tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(self)?)?;
        std::fs::rename(&tmp, path)?;
        Ok(())
    }
}

// ---------------------------------------------------------------------------------------------
// Reading one message (RFC 5322 + the MIME needed for ordinary mail)
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
struct Parsed {
    message_id: String,
    from_name: String,
    from_address: String,
    subject: String,
    text: String,
    received_at: Option<DateTime<Utc>>,
    auto: bool,
}

fn split_head(raw: &str) -> (&str, &str) {
    for sep in ["\r\n\r\n", "\n\n"] {
        if let Some(i) = raw.find(sep) {
            return (&raw[..i], &raw[i + sep.len()..]);
        }
    }
    (raw, "")
}

/// Headers, unfolded, names lowercased, in order.
fn headers(head: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for line in head.lines() {
        let line = line.trim_end_matches('\r');
        if line.starts_with(' ') || line.starts_with('\t') {
            if let Some(last) = out.last_mut() {
                last.1.push(' ');
                last.1.push_str(line.trim());
            }
        } else if let Some((k, v)) = line.split_once(':') {
            out.push((k.trim().to_ascii_lowercase(), v.trim().to_string()));
        }
    }
    out
}

fn header<'a>(h: &'a [(String, String)], name: &str) -> Option<&'a str> {
    h.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
}

fn b64_decode(s: &str) -> Vec<u8> {
    let val = |c: u8| -> Option<u32> {
        match c {
            b'A'..=b'Z' => Some(u32::from(c - b'A')),
            b'a'..=b'z' => Some(u32::from(c - b'a') + 26),
            b'0'..=b'9' => Some(u32::from(c - b'0') + 52),
            b'+' | b'-' => Some(62),
            b'/' | b'_' => Some(63),
            _ => None,
        }
    };
    let mut out = Vec::new();
    let (mut acc, mut bits) = (0u32, 0u32);
    for c in s.bytes() {
        if c == b'=' {
            break;
        }
        let Some(v) = val(c) else { continue };
        acc = (acc << 6) | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    out
}

fn qp_decode(s: &str, underscore_is_space: bool) -> Vec<u8> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'=' => {
                let hex = |c: u8| (c as char).to_digit(16);
                if i + 1 < b.len() && (b[i + 1] == b'\n' || b[i + 1] == b'\r') {
                    // Soft line break.
                    i += 1;
                    if b[i] == b'\r' && i + 1 < b.len() && b[i + 1] == b'\n' {
                        i += 1;
                    }
                    i += 1;
                    continue;
                }
                match (b.get(i + 1).and_then(|c| hex(*c)), b.get(i + 2).and_then(|c| hex(*c))) {
                    (Some(h), Some(l)) => {
                        out.push((h * 16 + l) as u8);
                        i += 3;
                    }
                    _ => {
                        out.push(b'=');
                        i += 1;
                    }
                }
            }
            b'_' if underscore_is_space => {
                out.push(b' ');
                i += 1;
            }
            c => {
                out.push(c);
                i += 1;
            }
        }
    }
    out
}

/// Bytes to text in the named charset: UTF-8, or Latin-1 / Windows-1252 byte for byte.
fn to_text(bytes: &[u8], charset: &str) -> String {
    let cs = charset.to_ascii_lowercase();
    if cs.contains("8859-1") || cs.contains("1252") || cs.contains("latin") {
        bytes.iter().map(|b| *b as char).collect()
    } else {
        String::from_utf8_lossy(bytes).into_owned()
    }
}

/// Decode RFC 2047 encoded words (`=?utf-8?B?...?=`), as subjects and names carry them.
fn decode_words(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    let mut last_was_word = false;
    while let Some(start) = rest.find("=?") {
        let before = &rest[..start];
        if !(last_was_word && before.trim().is_empty()) {
            out.push_str(before);
        }
        let after = &rest[start + 2..];
        let parts: Vec<&str> = after.splitn(3, '?').collect();
        if parts.len() == 3 {
            if let Some(end) = parts[2].find("?=") {
                let (charset, enc, text) = (parts[0], parts[1], &parts[2][..end]);
                let bytes = if enc.eq_ignore_ascii_case("b") { b64_decode(text) } else { qp_decode(text, true) };
                out.push_str(&to_text(&bytes, charset));
                let consumed = start + 2 + parts[0].len() + 1 + parts[1].len() + 1 + end + 2;
                rest = &rest[consumed..];
                last_was_word = true;
                continue;
            }
        }
        out.push_str("=?");
        rest = after;
        last_was_word = false;
    }
    out.push_str(rest);
    out
}

/// `Name <addr>` or a bare address.
fn parse_from(v: &str) -> (String, String) {
    let v = decode_words(v);
    if let (Some(a), Some(b)) = (v.rfind('<'), v.rfind('>')) {
        if a < b {
            let name = v[..a].trim().trim_matches('"').trim().to_string();
            return (name, v[a + 1..b].trim().to_string());
        }
    }
    (String::new(), v.trim().to_string())
}

fn param(value: &str, name: &str) -> Option<String> {
    value.split(';').skip(1).find_map(|p| {
        let (k, v) = p.split_once('=')?;
        (k.trim().eq_ignore_ascii_case(name)).then(|| v.trim().trim_matches('"').to_string())
    })
}

fn strip_html(s: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for c in s.chars() {
        match c {
            '<' => in_tag = true,
            '>' => {
                in_tag = false;
                out.push(' ');
            }
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    let out = out.replace("&nbsp;", " ").replace("&amp;", "&").replace("&lt;", "<").replace("&gt;", ">");
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The readable text of a part: text/plain preferred, text/html stripped as a fallback.
fn body_text(h: &[(String, String)], body: &str, depth: u8) -> Option<(bool, String)> {
    let ctype = header(h, "content-type").unwrap_or("text/plain");
    let lower = ctype.to_ascii_lowercase();
    if lower.starts_with("multipart/") && depth < 4 {
        let boundary = param(ctype, "boundary")?;
        let marker = format!("--{boundary}");
        let mut html: Option<String> = None;
        for part in body.split(&marker).skip(1) {
            if part.starts_with("--") {
                break;
            }
            let part = part.trim_start_matches(['\r', '\n']);
            let (ph, pb) = split_head(part);
            let ph = headers(ph);
            if let Some((is_plain, t)) = body_text(&ph, pb, depth + 1) {
                if is_plain {
                    return Some((true, t));
                }
                html.get_or_insert(t);
            }
        }
        return html.map(|t| (false, t));
    }
    if !(lower.starts_with("text/plain") || lower.starts_with("text/html")) {
        return None;
    }
    let charset = param(ctype, "charset").unwrap_or_else(|| "utf-8".into());
    let cte = header(h, "content-transfer-encoding").unwrap_or("7bit").to_ascii_lowercase();
    let bytes = match cte.as_str() {
        "base64" => b64_decode(body),
        "quoted-printable" => qp_decode(body, false),
        _ => body.as_bytes().to_vec(),
    };
    let text = to_text(&bytes, &charset);
    if lower.starts_with("text/html") {
        Some((false, strip_html(&text)))
    } else {
        Some((true, text.replace("\r\n", "\n")))
    }
}

fn parse_message(raw: &str) -> Option<Parsed> {
    let (head, body) = split_head(raw);
    let h = headers(head);
    let (from_name, from_address) = parse_from(header(&h, "from")?);
    let message_id = header(&h, "message-id").map(str::to_string)
        .unwrap_or_else(|| {
            use std::hash::{Hash, Hasher};
            let mut s = std::collections::hash_map::DefaultHasher::new();
            raw.hash(&mut s);
            format!("<no-id-{:x}@hub-intake>", s.finish())
        });
    let auto = header(&h, "auto-submitted").is_some_and(|v| !v.eq_ignore_ascii_case("no"))
        || header(&h, "x-autoreply").is_some()
        || header(&h, "precedence").is_some_and(|v| v.eq_ignore_ascii_case("auto_reply"));
    Some(Parsed {
        message_id,
        from_name,
        from_address,
        subject: decode_words(header(&h, "subject").unwrap_or("")),
        text: body_text(&h, body, 0).map(|(_, t)| t).unwrap_or_default().trim().to_string(),
        received_at: header(&h, "date").and_then(|d| DateTime::parse_from_rfc2822(d).ok()).map(|d| d.with_timezone(&Utc)),
        auto,
    })
}

/// UIDs from an IMAP `* SEARCH 4 7 9` line.
fn parse_search(out: &str) -> Vec<u64> {
    out.lines().filter_map(|l| l.trim().strip_prefix("* SEARCH"))
        .flat_map(|rest| rest.split_whitespace().filter_map(|n| n.parse().ok()).collect::<Vec<u64>>())
        .collect()
}

// ---------------------------------------------------------------------------------------------
// The pass
// ---------------------------------------------------------------------------------------------

async fn curl(cfg: &Config, url: &str, request: Option<&str>) -> Result<String> {
    let mut cmd = tokio::process::Command::new(&cfg.curl);
    // `--ssl-reqd`: the mailbox login never crosses in the clear. `imaps://` is TLS from the first
    // byte anyway; on an `imap://` URL this demands STARTTLS and fails if the server lacks it.
    cmd.arg("--silent").arg("--show-error").arg("--fail").arg("--ssl-reqd").arg("--max-time").arg("60")
        .arg("--netrc-file").arg(&cfg.netrc_file).arg("--url").arg(url);
    if let Some(r) = request {
        cmd.arg("--request").arg(r);
    }
    let out = cmd.stdin(Stdio::null()).output().await.context("running curl")?;
    if !out.status.success() {
        bail!("curl failed: {}", String::from_utf8_lossy(&out.stderr).trim());
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn imap_date(t: DateTime<Utc>) -> String {
    t.format("%d-%b-%Y").to_string()
}

/// The hub's answer to one hand-over, when it is an answer about the message itself.
#[derive(Debug)]
enum HandOver {
    /// The hub took it (or already had it: `duplicate`).
    Taken(serde_json::Value),
    /// The hub refused this message for what it is. Handing it over again gets the same answer.
    Refused { status: u16, error: String },
}

/// Is this refusal about the message (so retrying it can never succeed), rather than about the
/// hub, the link or the carrier's own setup (so the next pass may well succeed)?
///
/// Only the answers the intake route gives for a message it will not take: 400 (a field the hub
/// does not accept, e.g. the Message-ID or the sender's address) and 413 (too large). Everything
/// else stops the pass and the message is retried:
/// - 401/403: the operator token or the loopback rule, which refuse every message alike;
/// - 404/405: the wrong `hub_admin_url`, or an older hub;
/// - 408/429: slow down;
/// - 409: the hub is refusing writes (its served law and its recorded law disagree). A message the
///   hub already has answers 200 with `duplicate`, never 409;
/// - 422: the hub could not read the body's shape. The carrier builds that body, so this is the
///   carrier and the hub disagreeing about it (a version skew), and it would be every message;
/// - any 5xx (the hub is locked, down, or not ready to take mail yet), and network errors. When in doubt a status is transient: a stalled
/// carrier is loud and loses nothing; a quarantined message has to be replayed by hand.
fn refusal_is_permanent(status: reqwest::StatusCode) -> bool {
    matches!(status.as_u16(), 400 | 413)
}

/// Where refused messages are recorded: beside the state file, one JSON object per line.
fn quarantine_path(state_file: &Path) -> PathBuf {
    state_file.with_extension("quarantine.jsonl")
}

/// At most `n` characters of `s`, control characters dropped: what a quarantine line may carry of
/// a header the hub just refused.
fn safe_clip(s: &str, n: usize) -> String {
    let mut t: String = s.chars().filter(|c| !c.is_control()).take(n).collect();
    if s.chars().filter(|c| !c.is_control()).nth(n).is_some() {
        t.push('…');
    }
    t
}

/// Append one refused message to the quarantine file (0600: it names a sender). The message stays
/// in the mailbox untouched; this line is what lets an operator find it and replay it.
fn quarantine(state_file: &Path, uid: u64, status: u16, error: &str, p: &Parsed) -> Result<PathBuf> {
    use std::io::Write;
    let path = quarantine_path(state_file);
    let line = serde_json::json!({
        "at": Utc::now(), "uid": uid, "status": status, "error": safe_clip(error, 300),
        "message_id": safe_clip(&p.message_id, 200), "from_address": safe_clip(&p.from_address, 200),
        "subject": safe_clip(&p.subject, 120),
    });
    let mut opts = std::fs::OpenOptions::new();
    opts.create(true).append(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut opts, 0o600);
    let mut f = opts.open(&path).with_context(|| format!("opening the quarantine file {}", path.display()))?;
    f.write_all(format!("{line}\n").as_bytes())
        .and_then(|()| f.sync_data())
        .with_context(|| format!("writing the quarantine file {}", path.display()))?;
    Ok(path)
}

/// Hand one message to the hub. `Err` is a failure the next pass may not see (the link, the hub's
/// state, the carrier's setup); `Ok(Refused)` is the hub's verdict on this message.
async fn hand_over(cfg: &Config, operator_token: Option<&str>, p: &Parsed) -> Result<HandOver> {
    let url = format!("{}/admin/api/chapter/intake", cfg.hub_admin_url.trim_end_matches('/'));
    let mut req = reqwest::Client::new().post(&url);
    if let Some(t) = operator_token {
        req = req.header("X-Operator-Token", t);
    }
    let resp = req.json(&serde_json::json!({
        "message_id": p.message_id, "from_name": p.from_name, "from_address": p.from_address,
        "subject": p.subject, "text": p.text, "received_at": p.received_at,
    })).send().await.context("reaching the hub")?;
    let status = resp.status();
    if status == reqwest::StatusCode::UNAUTHORIZED || status == reqwest::StatusCode::FORBIDDEN {
        // The operator plane, not the intake route, said no: name the config field that fixes it.
        bail!("{url} answered {status}: {}", if operator_token.is_some() {
            "the hub refused the operator token. Check that operator_token_file holds the hub's current operator.token"
        } else {
            "the hub wants an operator token (HUB_OPERATOR_AUTH=token). Set operator_token_file to the hub's operator.token"
        });
    }
    let body: serde_json::Value = resp.json().await.unwrap_or(serde_json::Value::Null);
    if status.is_success() {
        return Ok(HandOver::Taken(body));
    }
    let error = body["error"].as_str().or(body["message"].as_str()).unwrap_or("").to_string();
    if refusal_is_permanent(status) {
        return Ok(HandOver::Refused { status: status.as_u16(), error });
    }
    bail!("the hub could not take it ({status}): {error}")
}

async fn pass(cfg: &Config, operator_token: Option<&str>, state: &mut CarrierState, dry_run: bool) -> Result<usize> {
    let search = match state.last_uid {
        Some(last) => format!("UID SEARCH UID {}:*", last + 1),
        None => format!("UID SEARCH SINCE {}", imap_date(Utc::now() - chrono::Duration::days(cfg.backfill_days))),
    };
    let mut uids: Vec<u64> = parse_search(&curl(cfg, &cfg.imap_url, Some(&search)).await?);
    // `n:*` always returns the highest UID, even when it is not newer.
    uids.retain(|u| state.last_uid.map_or(true, |last| *u > last));
    uids.sort_unstable();
    let base = cfg.imap_url.trim_end_matches('/');
    carry(cfg, operator_token, state, uids, dry_run, |uid| {
        let url = format!("{base};UID={uid}");
        async move { curl(cfg, &url, None).await }
    }).await
}

/// Fetch and hand over each UID in order, advancing `last_uid` past every message that is settled:
/// handed over, skipped, or refused by the hub and quarantined. A failure that a later pass may not
/// see (fetching, reaching the hub, a hub that is not ready) stops here, so that message and every
/// later one are tried again next pass.
async fn carry<F, Fut>(
    cfg: &Config, operator_token: Option<&str>, state: &mut CarrierState, uids: Vec<u64>, dry_run: bool,
    mut fetch: F,
) -> Result<usize>
where
    F: FnMut(u64) -> Fut,
    Fut: std::future::Future<Output = Result<String>>,
{
    let mut handed = 0;
    for uid in uids {
        let raw = fetch(uid).await?;
        match parse_message(&raw) {
            None => tracing::warn!(uid, "unreadable message skipped"),
            Some(p) if p.auto => tracing::info!(uid, "auto-reply skipped"),
            Some(p) if cfg.ignore_from.iter().any(|a| a.eq_ignore_ascii_case(&p.from_address)) => {
                tracing::info!(uid, "message from an ignored sender skipped")
            }
            Some(p) if dry_run => println!("would hand over uid {uid}: \"{}\" from {}", p.subject, p.from_address),
            Some(p) => match hand_over(cfg, operator_token, &p).await.with_context(|| format!("message uid {uid}"))? {
                HandOver::Taken(v) => {
                    tracing::info!(uid, duplicate = v["duplicate"].as_bool().unwrap_or(false), "handed over");
                    handed += 1;
                }
                HandOver::Refused { status, error } => {
                    // The hub's verdict on this message; retrying it would stall every later one.
                    // If it cannot be recorded, stop: nothing is passed over without a record.
                    let path = quarantine(&cfg.state_file, uid, status, &error, &p)
                        .with_context(|| format!("message uid {uid} was refused ({status}: {error})"))?;
                    tracing::error!(uid, status, error = %error, quarantine = %path.display(),
                        "the hub refused this message; recorded it in the quarantine file and moved past it");
                }
            },
        }
        if !dry_run {
            state.last_uid = Some(uid);
        }
    }
    Ok(handed)
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt().with_target(false).init();
    let args = Args::parse();
    let cfg: Config = serde_json::from_slice(&std::fs::read(&args.config).context("reading the config")?)
        .context("parsing the config")?;
    let operator_token = read_operator_token(cfg.operator_token_file.as_deref())?;
    loop {
        let mut state = CarrierState::load(&cfg.state_file)?;
        let before = state.clone();
        let r = pass(&cfg, operator_token.as_deref(), &mut state, args.dry_run).await;
        if state != before {
            state.save(&cfg.state_file)?;
        }
        match (&r, args.every) {
            (Ok(n), _) => tracing::info!(handed = n, "pass done"),
            (Err(e), Some(_)) => tracing::warn!("pass failed: {e:#}"),
            (Err(_), None) => {}
        }
        let Some(secs) = args.every else { return r.map(|_| ()) };
        tokio::time::sleep(std::time::Duration::from_secs(secs)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_plain_message() {
        let raw = "From: \"Venue Person\" <venue@example.org>\r\nSubject: Hosting your\r\n January event?\r\n\
                   Message-ID: <abc@example.org>\r\nDate: Mon, 23 Nov 2026 10:00:00 -0800\r\n\r\nWe'd love to host.\r\n";
        let p = parse_message(raw).unwrap();
        assert_eq!(p.from_name, "Venue Person");
        assert_eq!(p.from_address, "venue@example.org");
        assert_eq!(p.subject, "Hosting your January event?");
        assert_eq!(p.message_id, "<abc@example.org>");
        assert_eq!(p.text, "We'd love to host.");
        assert_eq!(p.received_at.unwrap().to_rfc3339(), "2026-11-23T18:00:00+00:00");
        assert!(!p.auto);
    }

    #[test]
    fn reads_encoded_words_and_multipart_alternative() {
        let raw = "From: =?utf-8?B?SsO8cmdlbg==?= <j@example.org>\nSubject: =?utf-8?Q?Caf=C3=A9_night?=\n\
                   Content-Type: multipart/alternative; boundary=\"xyz\"\n\n--xyz\nContent-Type: text/plain; charset=utf-8\n\
                   Content-Transfer-Encoding: quoted-printable\n\nSee you at the caf=C3=A9 =\nsoon.\n--xyz\n\
                   Content-Type: text/html\n\n<p>See you</p>\n--xyz--\n";
        let p = parse_message(raw).unwrap();
        assert_eq!(p.from_name, "Jürgen");
        assert_eq!(p.subject, "Café night");
        assert_eq!(p.text, "See you at the café soon.");
    }

    #[test]
    fn html_only_mail_is_stripped_and_base64_decoded() {
        let raw = "From: a@example.org\nSubject: hi\nContent-Type: text/html; charset=utf-8\n\
                   Content-Transfer-Encoding: base64\n\nPHA+SGVsbG8gPGI+dGhlcmU8L2I+PC9wPg==\n";
        let p = parse_message(raw).unwrap();
        assert_eq!(p.text, "Hello there");
        assert_eq!(p.from_address, "a@example.org");
    }

    #[test]
    fn auto_replies_are_marked() {
        let raw = "From: a@example.org\nSubject: Out of office\nAuto-Submitted: auto-replied\n\nAway.\n";
        assert!(parse_message(raw).unwrap().auto);
    }

    #[test]
    fn search_lines_parse() {
        assert_eq!(parse_search("* SEARCH 4 7 9\r\n"), vec![4, 7, 9]);
        assert!(parse_search("* SEARCH\r\n").is_empty());
    }

    /// A hub run with `HUB_OPERATOR_AUTH=token` refuses a hand-over without `X-Operator-Token`,
    /// and the refusal names the field that fixes it.
    #[tokio::test]
    async fn a_token_mode_hub_takes_the_hand_over_only_with_the_token() {
        use axum::{http::{HeaderMap, StatusCode}, response::IntoResponse, routing::post, Json, Router};
        let app = Router::new().route("/admin/api/chapter/intake", post(|h: HeaderMap| async move {
            if h.get("x-operator-token").and_then(|v| v.to_str().ok()) != Some("s3cret") {
                return StatusCode::FORBIDDEN.into_response();
            }
            Json(serde_json::json!({ "duplicate": false })).into_response()
        }));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let cfg = Config {
            hub_admin_url: format!("http://{addr}"), imap_url: "imaps://imap.example.org/INBOX".into(),
            netrc_file: "/nonexistent".into(), curl: default_curl(), state_file: "/nonexistent".into(),
            ignore_from: Vec::new(), backfill_days: 1, operator_token_file: None,
        };
        let p = parse_message("From: v@example.org\r\nSubject: Hi\r\nMessage-ID: <a@example.org>\r\n\r\nHello\r\n").unwrap();
        let e = hand_over(&cfg, None, &p).await.unwrap_err();
        assert!(e.to_string().contains("403") && e.to_string().contains("operator_token_file"), "{e:#}");
        let e = hand_over(&cfg, Some("stale"), &p).await.unwrap_err();
        assert!(e.to_string().contains("refused the operator token"), "{e:#}");
        let HandOver::Taken(v) = hand_over(&cfg, Some("s3cret"), &p).await.unwrap() else { panic!("not taken") };
        assert_eq!(v["duplicate"], false);
    }

    /// Only an answer about the message itself is final. Auth, routing, throttling and every 5xx
    /// would refuse the next message alike, so they stop the pass instead of discarding mail.
    #[test]
    fn only_a_verdict_on_the_message_is_permanent() {
        use reqwest::StatusCode as S;
        for s in [S::BAD_REQUEST, S::PAYLOAD_TOO_LARGE] {
            assert!(refusal_is_permanent(s), "{s}");
        }
        for s in [S::CONFLICT, S::UNPROCESSABLE_ENTITY, S::UNAUTHORIZED, S::FORBIDDEN, S::NOT_FOUND, S::METHOD_NOT_ALLOWED, S::REQUEST_TIMEOUT,
                  S::UNSUPPORTED_MEDIA_TYPE, S::TOO_MANY_REQUESTS, S::INTERNAL_SERVER_ERROR, S::BAD_GATEWAY,
                  S::SERVICE_UNAVAILABLE, S::GATEWAY_TIMEOUT] {
            assert!(!refusal_is_permanent(s), "{s}");
        }
    }

    #[test]
    fn the_quarantine_file_sits_beside_the_state_file() {
        assert_eq!(quarantine_path(Path::new("/var/lib/hub-intake/state.json")),
                   PathBuf::from("/var/lib/hub-intake/state.quarantine.jsonl"));
    }

    /// A stand-in for the hub's intake route: it refuses an over-long Message-ID (400, as the hub
    /// does), answers 503 for a sender named `busy@`, 409 for one named `law@` (as the hub does while
    /// it is refusing writes), and takes everything else.
    async fn fake_hub() -> (String, std::sync::Arc<std::sync::Mutex<Vec<String>>>) {
        use axum::{http::StatusCode, response::IntoResponse, routing::post, Json, Router};
        let taken = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        let t = taken.clone();
        let app = Router::new().route("/admin/api/chapter/intake", post(move |Json(b): Json<serde_json::Value>| {
            let t = t.clone();
            async move {
                let id = b["message_id"].as_str().unwrap_or("").to_string();
                if id.len() > 300 {
                    return (StatusCode::BAD_REQUEST, Json(serde_json::json!({ "error": "message_id is required" }))).into_response();
                }
                if b["from_address"].as_str().unwrap_or("").starts_with("law@") {
                    return (StatusCode::CONFLICT, Json(serde_json::json!({ "error": "law integrity mismatch" }))).into_response();
                }
                if b["from_address"].as_str().unwrap_or("").starts_with("busy@") {
                    return (StatusCode::SERVICE_UNAVAILABLE, Json(serde_json::json!({ "error": "not ready" }))).into_response();
                }
                t.lock().unwrap().push(id);
                Json(serde_json::json!({ "received": true, "duplicate": false })).into_response()
            }
        }));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        (format!("http://{addr}"), taken)
    }

    fn cfg_for(hub: String, dir: &Path) -> Config {
        Config {
            hub_admin_url: hub, imap_url: "imaps://imap.example.org/INBOX".into(), netrc_file: "/nonexistent".into(),
            curl: default_curl(), state_file: dir.join("state.json"), ignore_from: Vec::new(), backfill_days: 1,
            operator_token_file: None,
        }
    }

    fn mail(from: &str, id: &str) -> String {
        format!("From: {from}\r\nSubject: Hi\r\nMessage-ID: {id}\r\n\r\nHello\r\n")
    }

    /// SEC-09: one message the hub will never take used to stop every later message for good.
    /// Now it is quarantined, `last_uid` moves past it, and the next message is handed over.
    #[tokio::test]
    async fn a_refused_message_does_not_block_the_next_uid() {
        let (hub, taken) = fake_hub().await;
        let dir = tempfile::tempdir().unwrap();
        let cfg = cfg_for(hub, dir.path());
        let long_id = format!("<{}@example.org>", "x".repeat(400));
        let inbox: std::collections::HashMap<u64, String> = [
            (5, mail("a@example.org", "<five@example.org>")),
            (6, mail("b@example.org", &long_id)),
            (7, mail("c@example.org", "<seven@example.org>")),
        ].into();
        let mut state = CarrierState { last_uid: Some(4) };
        let n = carry(&cfg, None, &mut state, vec![5, 6, 7], false, |uid| {
            let raw = inbox[&uid].clone();
            async move { Ok(raw) }
        }).await.expect("the pass carries on past a refusal");
        assert_eq!(n, 2);
        assert_eq!(state.last_uid, Some(7));
        assert_eq!(*taken.lock().unwrap(), vec!["<five@example.org>".to_string(), "<seven@example.org>".to_string()]);

        let q = std::fs::read_to_string(quarantine_path(&cfg.state_file)).expect("quarantine file");
        let lines: Vec<serde_json::Value> = q.lines().map(|l| serde_json::from_str(l).unwrap()).collect();
        assert_eq!(lines.len(), 1, "{q}");
        assert_eq!((lines[0]["uid"].as_u64(), lines[0]["status"].as_u64()), (Some(6), Some(400)));
        assert_eq!(lines[0]["error"], "message_id is required");
        assert_eq!(lines[0]["from_address"], "b@example.org");
        // The refused header is recorded clipped, not whole.
        assert!(lines[0]["message_id"].as_str().unwrap().chars().count() <= 201);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(quarantine_path(&cfg.state_file)).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
    }

    /// A failure the next pass may not see keeps today's behaviour: the pass stops at that message,
    /// `last_uid` stays before it, nothing later is handed over and nothing is quarantined.
    #[tokio::test]
    async fn a_transient_failure_stops_the_pass_for_a_retry() {
        let (hub, taken) = fake_hub().await;
        let dir = tempfile::tempdir().unwrap();
        let cfg = cfg_for(hub, dir.path());
        let inbox: std::collections::HashMap<u64, String> = [
            (5, mail("a@example.org", "<five@example.org>")),
            (6, mail("busy@example.org", "<six@example.org>")),
            (7, mail("c@example.org", "<seven@example.org>")),
        ].into();
        let mut state = CarrierState { last_uid: Some(4) };
        let e = carry(&cfg, None, &mut state, vec![5, 6, 7], false, |uid| {
            let raw = inbox[&uid].clone();
            async move { Ok(raw) }
        }).await.unwrap_err();
        assert!(format!("{e:#}").contains("503"), "{e:#}");
        assert_eq!(state.last_uid, Some(5));
        assert_eq!(*taken.lock().unwrap(), vec!["<five@example.org>".to_string()]);
        assert!(!quarantine_path(&cfg.state_file).exists());

        // A hub that is refusing writes answers 409. That is its state, not the message: the
        // pass stops, nothing is set aside, and the message is handed over once the hub is right.
        let (hub, taken) = fake_hub().await;
        let cfg = cfg_for(hub, dir.path());
        let inbox: std::collections::HashMap<u64, String> = [
            (5, mail("law@example.org", "<five@example.org>")),
            (6, mail("c@example.org", "<six@example.org>")),
        ].into();
        let mut state = CarrierState { last_uid: Some(4) };
        let e = carry(&cfg, None, &mut state, vec![5, 6], false, |uid| {
            let raw = inbox[&uid].clone();
            async move { Ok(raw) }
        }).await.unwrap_err();
        assert!(format!("{e:#}").contains("409"), "{e:#}");
        assert_eq!(state.last_uid, Some(4));
        assert!(taken.lock().unwrap().is_empty());
        assert!(!quarantine_path(&cfg.state_file).exists());

        // A hub that cannot be reached at all is transient too.
        let cfg = cfg_for("http://127.0.0.1:1".into(), dir.path());
        let mut state = CarrierState { last_uid: Some(4) };
        let r = carry(&cfg, None, &mut state, vec![5], false, |uid| {
            let raw = inbox[&uid].clone();
            async move { Ok(raw) }
        }).await;
        assert!(r.is_err());
        assert_eq!(state.last_uid, Some(4));
    }
}
