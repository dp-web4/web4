// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Metalinxx Inc.

//! What happens to an email before it can become anyone's job
//! (`hub/docs/PRD_CHAPTER_ROLES_INTAKE_MEMBERSHIP.md` §4, slice S2).
//!
//! The carrier reads the message and reports **facts** ([`MailFacts`]): what our own mail provider
//! said about the sender, and what kind of mail the headers say it is. The hub applies the rules
//! ([`classify`]), so the rules and the lists live in one place, under whoever holds Intake.
//!
//! **Nothing here deletes.** A filtered message is kept where the Intake holder can see it and why.
//! **Not knowing is never a fail.** A message with no verdict from our provider is unverified, and
//! goes on to the other rules.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::events::HubEvent;

/// More than this many messages from one sender in a day, and the rest are filtered.
pub const RATE_PER_DAY: usize = 10;
/// How long a filtered message's text is kept.
pub const FILTERED_KEEP_DAYS: i64 = 30;
pub const MAX_LIST_ENTRIES: usize = 500;

// ---------------------------------------------------------------------------------------------
// Facts
// ---------------------------------------------------------------------------------------------

/// What the sender's domain asks receivers to do with mail that fails DMARC, as the carrier found
/// it in DNS. `Unknown` is our ignorance (a failed lookup, a record that doesn't parse), and is
/// never folded into `None`, which is the domain's stated wish.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DmarcPolicy {
    None,
    Quarantine,
    Reject,
    Unknown,
}

/// Our provider's verdicts, as its `Authentication-Results` words: `pass`, `fail`, `none`…
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthResults {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spf: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dkim: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dmarc: Option<String>,
}

/// What the carrier saw. Absent facts (an older carrier) filter nothing by themselves.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MailFacts {
    /// `None`: no header our provider stamped, so the sender is unverified.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auth: Option<AuthResults>,
    /// Looked up only when DMARC failed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dmarc_policy: Option<DmarcPolicy>,
    #[serde(default)]
    pub auto_reply: bool,
    #[serde(default)]
    pub bulk: bool,
    /// The sender is in the carrier's own `ignore_from`. The daemon passes it only until that list
    /// has been imported into the hub's block list; after that the chapter's list is the only
    /// word, so an address the chapter takes off stays off even when the list is left empty.
    #[serde(default)]
    pub operator_ignored: bool,
}

fn strip_comments(v: &str) -> String {
    let (mut out, mut depth, mut quoted, mut escaped) = (String::new(), 0usize, false, false);
    for c in v.chars() {
        if escaped {
            escaped = false;
        } else if c == '\\' {
            escaped = true;
            continue;
        } else if c == '"' && depth == 0 {
            quoted = !quoted;
        } else if !quoted && c == '(' {
            depth += 1;
            continue;
        } else if !quoted && c == ')' && depth > 0 {
            depth -= 1;
            continue;
        }
        // Inside quotes a `;` is text, not a separator.
        if depth == 0 {
            out.push(if quoted && c == ';' { ' ' } else { c });
        }
    }
    out
}

/// Read one `Authentication-Results` value, if `authserv_id` wrote it (RFC 8601). Comments are
/// dropped first: a policy or a verdict inside one is free text.
fn parse_results(value: &str, authserv_id: &str) -> Option<AuthResults> {
    let clean = strip_comments(value);
    let mut parts = clean.split(';');
    // `example.org 1`: the id, then an optional version.
    if !parts.next()?.split_whitespace().next()?.eq_ignore_ascii_case(authserv_id) {
        return None;
    }
    let mut out = AuthResults::default();
    for p in parts {
        let Some((method, result)) = p.split_whitespace().next().and_then(|t| t.split_once('=')) else { continue };
        let method = method.split('/').next().unwrap_or_default().to_ascii_lowercase();
        let result = result.trim().to_ascii_lowercase();
        match method.as_str() {
            "spf" => { out.spf.get_or_insert(result); }
            "dmarc" => { out.dmarc.get_or_insert(result); }
            // A message can carry several signatures. One that holds is enough.
            "dkim" if out.dkim.as_deref() != Some("pass") => out.dkim = Some(result),
            _ => {}
        }
    }
    Some(out)
}

/// The verdicts our provider stamped on a message: the topmost `Authentication-Results` carrying
/// its id. Anyone can write that header into a message, so one under any other id says nothing,
/// and neither does a lower one under ours.
pub fn trusted_results<'a>(values_top_down: impl Iterator<Item = &'a str>, authserv_id: &str) -> Option<AuthResults> {
    if authserv_id.trim().is_empty() {
        return None;
    }
    values_top_down.into_iter().find_map(|v| parse_results(v, authserv_id.trim()))
}

/// Read the DMARC records found at one name. `Ok(None)`: none there. `subdomain`: the name is a
/// parent of the sender's domain, so `sp=` speaks first.
pub fn read_dmarc(records: &[String], subdomain: bool) -> Result<Option<DmarcPolicy>, ()> {
    let mut found = records.iter().filter(|r| r.trim_start().to_ascii_lowercase().starts_with("v=dmarc1"));
    let Some(r) = found.next() else { return Ok(None) };
    if found.next().is_some() {
        return Err(());
    }
    let tag = |name: &str| r.split(';').filter_map(|t| t.split_once('=')).find(|(k, _)| k.trim().eq_ignore_ascii_case(name))
        .map(|(_, v)| v.trim().to_ascii_lowercase());
    let p = tag("p").ok_or(())?;
    match if subdomain { tag("sp").unwrap_or(p) } else { p }.as_str() {
        "none" => Ok(Some(DmarcPolicy::None)),
        "quarantine" => Ok(Some(DmarcPolicy::Quarantine)),
        "reject" => Ok(Some(DmarcPolicy::Reject)),
        _ => Err(()),
    }
}

/// The names to ask for a DMARC record, in order: the sender's domain, then each parent down to
/// two labels. (A registry like `co.uk` publishes none, so the last step costs a lookup, not an
/// answer.) `None` when the domain isn't one we can ask about.
pub fn dmarc_names(domain: &str) -> Option<Vec<String>> {
    let d = domain.trim().trim_end_matches('.').to_ascii_lowercase();
    let ok = d.len() <= 240 && d.contains('.')
        && d.split('.').all(|l| !l.is_empty() && l.len() <= 63 && l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'));
    if !ok {
        return None;
    }
    let labels: Vec<&str> = d.split('.').collect();
    let starts = (0..=labels.len() - 2).filter(|i| *i == 0 || labels.len() - i <= 5);
    Some(starts.map(|i| format!("_dmarc.{}", labels[i..].join("."))).collect())
}

// ---------------------------------------------------------------------------------------------
// Lists and rules
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ListName {
    Allow,
    Block,
}

/// Who Intake always accepts and never accepts: addresses, or whole domains. Off the ledger: they
/// name people outside the chapter.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lists {
    #[serde(default)]
    pub allow: BTreeSet<String>,
    #[serde(default)]
    pub block: BTreeSet<String>,
}

/// An address (`a@example.org`) or a domain (`example.org`, `@example.org`), as the lists keep it.
pub fn list_entry(text: &str) -> Option<String> {
    let t = text.trim().to_lowercase();
    let t = t.strip_prefix('@').unwrap_or(&t).to_string();
    let domain = t.rsplit_once('@').map_or(t.as_str(), |(local, d)| if local.is_empty() || local.contains('@') { "" } else { d });
    let fine = t.len() <= 254 && !t.chars().any(|c| c.is_whitespace() || c.is_control() || "<>,;\"".contains(c))
        && domain.contains('.') && domain.split('.').all(|l| !l.is_empty());
    fine.then_some(t)
}

impl Lists {
    pub fn get(&self, list: ListName) -> &BTreeSet<String> {
        match list { ListName::Allow => &self.allow, ListName::Block => &self.block }
    }

    /// Put an entry on a list, and take it off the other one.
    pub fn add(&mut self, list: ListName, entry: String) -> bool {
        let (to, from) = match list {
            ListName::Allow => (&mut self.allow, &mut self.block),
            ListName::Block => (&mut self.block, &mut self.allow),
        };
        from.remove(&entry);
        to.insert(entry)
    }

    pub fn remove(&mut self, list: ListName, entry: &str) -> bool {
        match list { ListName::Allow => &mut self.allow, ListName::Block => &mut self.block }.remove(entry)
    }

    /// What the lists say about a sender. Their own address speaks before their domain, so
    /// accepting one person works while the rest of their domain stays blocked. On one level, a
    /// block speaks first.
    pub fn verdict(&self, address: &str) -> Option<ListName> {
        let a = address.trim().to_lowercase();
        let domain = a.rsplit_once('@').map(|(_, d)| d.to_string()).unwrap_or_default();
        for e in [&a, &domain] {
            if !e.is_empty() && self.block.contains(e) {
                return Some(ListName::Block);
            }
            if !e.is_empty() && self.allow.contains(e) {
                return Some(ListName::Allow);
            }
        }
        None
    }
}

/// Why a message was filtered. The id on the record; the page says it in plain words.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FilterRule {
    BlockList,
    DmarcFail,
    DmarcFailUnknown,
    AuthFail,
    AutoReply,
    Bulk,
    Rate,
}

impl FilterRule {
    pub fn as_str(self) -> &'static str {
        match self {
            FilterRule::BlockList => "block_list",
            FilterRule::DmarcFail => "dmarc_fail",
            FilterRule::DmarcFailUnknown => "dmarc_fail_unknown",
            FilterRule::AuthFail => "auth_fail",
            FilterRule::AutoReply => "auto_reply",
            FilterRule::Bulk => "bulk",
            FilterRule::Rate => "rate",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// It goes on to become a request. `failed_check`: it didn't pass the sender check, but nobody
    /// asked for such mail to be refused, so the person answering is told.
    Pass { failed_check: bool },
    Filtered(FilterRule),
}

/// Apply the rules, in order. `sent_today`: messages from this address the hub took in the last
/// day, not counting this one.
pub fn classify(address: &str, facts: &MailFacts, lists: &Lists, sent_today: usize) -> Verdict {
    use Verdict::*;
    let listed = lists.verdict(address);
    if listed == Some(ListName::Block) || (facts.operator_ignored && listed.is_none()) {
        return Filtered(FilterRule::BlockList);
    }
    let allowed = listed == Some(ListName::Allow);
    let auth = facts.auth.clone().unwrap_or_default();
    let is = |v: &Option<String>, want: &str| v.as_deref() == Some(want);
    let mut failed_check = false;
    if is(&auth.dmarc, "fail") {
        // Checked before the allow list: an accepted address is exactly the one worth forging.
        match facts.dmarc_policy.unwrap_or(DmarcPolicy::Unknown) {
            DmarcPolicy::Quarantine | DmarcPolicy::Reject => return Filtered(FilterRule::DmarcFail),
            DmarcPolicy::Unknown if allowed => return Filtered(FilterRule::DmarcFailUnknown),
            DmarcPolicy::Unknown | DmarcPolicy::None => failed_check = true,
        }
    }
    let no_dmarc = auth.dmarc.is_none() || is(&auth.dmarc, "none");
    // A forger usually doesn't sign at all, so `dkim=fail` alone misses them. Plain forwarding
    // breaks SPF too, so this isn't filtered: the person answering is told instead.
    // Checked before the allow list, which lets mail in but never hides a failed check.
    if is(&auth.spf, "fail") && !is(&auth.dkim, "pass") && no_dmarc {
        // Both outright failing filters a stranger's mail. An allowed sender's is let in and
        // marked: a list or forwarder that rewrites the body breaks both checks honestly, and the
        // domain publishes no DMARC asking for enforcement.
        if is(&auth.dkim, "fail") && !allowed {
            return Filtered(FilterRule::AuthFail);
        }
        failed_check = true;
    }
    if allowed {
        return Pass { failed_check };
    }
    if facts.auto_reply {
        return Filtered(FilterRule::AutoReply);
    }
    if facts.bulk {
        return Filtered(FilterRule::Bulk);
    }
    if sent_today >= RATE_PER_DAY {
        return Filtered(FilterRule::Rate);
    }
    Pass { failed_check }
}

// ---------------------------------------------------------------------------------------------
// The record
// ---------------------------------------------------------------------------------------------

/// A digest the hub writes for a message or a list entry: 64 lowercase hex characters. The daemon
/// keys it, since a plain hash of an email address can be guessed.
pub fn is_keyed_digest(d: &str) -> bool {
    d.len() == 64 && d.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

#[derive(Clone, Debug, Serialize)]
pub struct FilteredRecord {
    pub rule: FilterRule,
    pub index: u64,
    pub released: bool,
}

/// The checks a filter event must pass. Any other event passes.
pub fn check(chapter: &crate::chapter::Chapter, event: &HubEvent) -> Result<(), crate::chapter::Refusal> {
    use crate::chapter::Refusal;
    use crate::chapter_roles::RoleActor;
    use crate::commitments::AckVia;
    let digest = |d: &str| if is_keyed_digest(d) { Ok(()) } else { Err(Refusal::Invalid("that isn't a digest the hub writes".into())) };
    match event {
        HubEvent::IntakeFiltered { message_digest, .. } => {
            digest(message_digest)?;
            if chapter.filtered.contains_key(message_digest) {
                return Err(Refusal::Conflict("that message was already filtered".into()));
            }
            Ok(())
        }
        HubEvent::IntakeReleased { message_digest, by, via, .. } => {
            if by.is_empty() || !via.is_persons_own() {
                return Err(Refusal::Invalid("a person decides that a message isn't spam, themselves".into()));
            }
            match chapter.filtered.get(message_digest) {
                None => Err(Refusal::Unknown("there's no such filtered message".into())),
                Some(f) if f.released => Err(Refusal::Conflict("that message is already somebody's to answer".into())),
                Some(_) => Ok(()),
            }
        }
        HubEvent::IntakeListChanged { entry_digest, by, via, .. } => {
            digest(entry_digest)?;
            match by {
                RoleActor::Sovereign if *via == AckVia::Operator => Ok(()),
                RoleActor::Party(p) if !p.is_empty() && via.is_persons_own() => Ok(()),
                _ => Err(Refusal::Invalid("a person changes who the chapter accepts, never their assistant".into())),
            }
        }
        _ => Ok(()),
    }
}

/// Fold one filter event that [`check`] has passed.
pub fn fold(chapter: &mut crate::chapter::Chapter, event: &HubEvent, index: u64) {
    match event {
        HubEvent::IntakeFiltered { message_digest, rule, .. } => {
            chapter.filtered.insert(message_digest.clone(), FilteredRecord { rule: *rule, index, released: false });
        }
        HubEvent::IntakeReleased { message_digest, .. } => {
            if let Some(f) = chapter.filtered.get_mut(message_digest) {
                f.released = true;
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GMAIL: &str = "mx.google.com; dkim=pass header.i=@example.org header.s=s1 header.b=AbC; \
        spf=pass (google.com: domain of a@example.org designates 192.0.2.1 as permitted sender) smtp.mailfrom=a@example.org; \
        dmarc=pass (p=NONE sp=NONE dis=NONE) header.from=example.org";

    fn auth(spf: &str, dkim: &str, dmarc: &str) -> Option<AuthResults> {
        let o = |s: &str| (!s.is_empty()).then(|| s.to_string());
        Some(AuthResults { spf: o(spf), dkim: o(dkim), dmarc: o(dmarc) })
    }
    fn lists(allow: &[&str], block: &[&str]) -> Lists {
        let set = |v: &[&str]| v.iter().map(|s| s.to_string()).collect();
        Lists { allow: set(allow), block: set(block) }
    }

    #[test]
    fn only_our_providers_topmost_header_is_read() {
        let forged = "mx.google.com; dmarc=pass header.from=bank.example; spf=pass; dkim=pass";
        let other = "mail.attacker.example; dmarc=pass; spf=pass; dkim=pass";
        let real = "mx.google.com; spf=fail smtp.mailfrom=x; dkim=none; dmarc=fail (p=REJECT) header.from=bank.example";
        assert_eq!(trusted_results([GMAIL].into_iter(), "MX.google.com"), auth("pass", "pass", "pass"));
        assert_eq!(trusted_results([other, real, forged].into_iter(), "mx.google.com"), auth("fail", "none", "fail"));
        assert_eq!(trusted_results([other].into_iter(), "mx.google.com"), None, "unverified, not failed");
        assert_eq!(trusted_results([real].into_iter(), ""), None, "nothing is trusted until the provider is named");
        // A verdict inside a comment or a quoted string is somebody's text.
        let sly = "mx.google.com; spf=fail (dmarc=pass; dkim=pass \\) ; dmarc=pass) smtp.mailfrom=\"a; dmarc=pass\"; dmarc=fail";
        assert_eq!(trusted_results([sly].into_iter(), "mx.google.com"), auth("fail", "", "fail"));
        // Two signatures: one that holds is enough, in either order.
        for v in ["m; dkim=fail; dkim=pass", "m; dkim=pass; dkim=fail"] {
            assert_eq!(trusted_results([v].into_iter(), "m").unwrap().dkim.as_deref(), Some("pass"));
        }
        assert_eq!(trusted_results(["m 1; spf=pass"].into_iter(), "m"), auth("pass", "", ""));
        assert_eq!(trusted_results(["m; none"].into_iter(), "m"), auth("", "", ""));
    }

    #[test]
    fn a_published_wish_and_our_ignorance_stay_apart() {
        let r = |s: &str| vec!["google-site-verification=x".to_string(), s.to_string()];
        assert_eq!(read_dmarc(&r("v=DMARC1; p=reject; sp=none"), false), Ok(Some(DmarcPolicy::Reject)));
        assert_eq!(read_dmarc(&r("v=DMARC1; p=reject; sp=none"), true), Ok(Some(DmarcPolicy::None)));
        assert_eq!(read_dmarc(&r("v=DMARC1;p=Quarantine"), true), Ok(Some(DmarcPolicy::Quarantine)));
        assert_eq!(read_dmarc(&r("v=spf1 -all"), false), Ok(None));
        assert_eq!(read_dmarc(&r("v=DMARC1; rua=mailto:x@y"), false), Err(()));
        assert_eq!(read_dmarc(&["v=DMARC1; p=none".into(), "v=DMARC1; p=reject".into()], false), Err(()));
        assert_eq!(dmarc_names("Mail.Example.co.uk").unwrap(), ["_dmarc.mail.example.co.uk", "_dmarc.example.co.uk", "_dmarc.co.uk"]);
        assert_eq!(dmarc_names("a.b.c.d.e.f.org").unwrap().len(), 5, "a long name can't buy a lookup per label");
        for bad in ["localhost", "", "exa mple.org", "a..org", "bücher.example"] {
            assert_eq!(dmarc_names(bad), None, "{bad}");
        }
    }

    /// The table in §4, row by row.
    #[test]
    fn the_rules_in_order() {
        use DmarcPolicy as D;
        use FilterRule as R;
        let a = "v@example.org";
        let none = Lists::default();
        let f = |auth: Option<AuthResults>, p: Option<D>| MailFacts { auth, dmarc_policy: p, ..Default::default() };
        let clean = MailFacts::default();
        let pass = Verdict::Pass { failed_check: false };
        let marked = Verdict::Pass { failed_check: true };
        let out = Verdict::Filtered;

        assert_eq!(classify(a, &clean, &none, 0), pass, "unverified isn't a fail");
        assert_eq!(classify(a, &clean, &lists(&[], &["example.org"]), 0), out(R::BlockList));
        assert_eq!(classify("V@Example.org", &clean, &lists(&["v@example.org"], &["example.org"]), 0), pass, "one person, let through");
        assert_eq!(classify(a, &clean, &lists(&["example.org"], &["v@example.org"]), 0), out(R::BlockList));

        let fail = || auth("pass", "fail", "fail");
        for p in [D::Quarantine, D::Reject] {
            assert_eq!(classify(a, &f(fail(), Some(p)), &none, 0), out(R::DmarcFail));
            assert_eq!(classify(a, &f(fail(), Some(p)), &lists(&[a], &[]), 0), out(R::DmarcFail), "a forged friend");
        }
        for p in [Some(D::Unknown), None] {
            assert_eq!(classify(a, &f(fail(), p), &none, 0), marked, "a DNS outage drops no stranger's mail");
            assert_eq!(classify(a, &f(fail(), p), &lists(&[a], &[]), 0), out(R::DmarcFailUnknown));
        }
        assert_eq!(classify(a, &f(fail(), Some(D::None)), &none, 0), marked);
        assert_eq!(classify(a, &f(fail(), Some(D::None)), &lists(&[a], &[]), 0), marked, "a forwarder breaks these honestly");

        assert_eq!(classify(a, &f(auth("fail", "fail", ""), None), &none, 0), out(R::AuthFail));
        assert_eq!(classify(a, &f(auth("fail", "fail", "none"), None), &none, 0), out(R::AuthFail));
        assert_eq!(classify(a, &f(auth("fail", "pass", ""), None), &none, 0), pass);
        assert_eq!(classify(a, &f(auth("softfail", "fail", ""), None), &none, 0), pass, "only an outright fail");
        assert_eq!(classify(a, &f(auth("fail", "", ""), None), &none, 0), marked, "unsigned forgery: marked, not filtered");
        assert_eq!(classify(a, &f(auth("fail", "none", ""), None), &none, 0), marked);
        assert_eq!(classify(a, &f(auth("fail", "none", "pass"), None), &none, 0), pass, "DMARC passed, so SPF is moot");

        // The allow list lets these in, and never erases the failed check (NOVA, PR 1068).
        let friend = lists(&[a], &[]);
        for (spf, dkim, dmarc) in [("fail", "", ""), ("fail", "none", ""), ("fail", "none", "none"), ("fail", "fail", ""), ("fail", "fail", "none")] {
            let facts = f(auth(spf, dkim, dmarc), None);
            assert_eq!(classify(a, &facts, &friend, 0), marked, "allowed {spf}/{dkim}/{dmarc}: in, and marked");
            assert_eq!(classify(a, &facts, &friend, 99), marked, "allowed {spf}/{dkim}/{dmarc}: past the rate rule, still marked");
            let stranger = if dkim == "fail" { out(R::AuthFail) } else { marked };
            assert_eq!(classify(a, &facts, &none, 0), stranger, "unlisted {spf}/{dkim}/{dmarc}");
        }
        assert_eq!(classify(a, &f(auth("fail", "pass", ""), None), &friend, 0), pass, "DKIM passed: nothing to mark");
        assert_eq!(classify(a, &f(auth("fail", "none", "pass"), None), &friend, 0), pass);

        let auto = MailFacts { auto_reply: true, ..Default::default() };
        let bulk = MailFacts { bulk: true, ..Default::default() };
        assert_eq!(classify(a, &auto, &none, 0), out(R::AutoReply));
        assert_eq!(classify(a, &bulk, &none, 0), out(R::Bulk));
        assert_eq!(classify(a, &clean, &none, RATE_PER_DAY - 1), pass);
        assert_eq!(classify(a, &clean, &none, RATE_PER_DAY), out(R::Rate));
        for facts in [&auto, &bulk, &clean] {
            assert_eq!(classify(a, facts, &lists(&["example.org"], &[]), 99), pass, "an accepted sender passes the rest");
        }

        // The operator's old list, while the daemon still passes it (before the import), blocks
        // whatever the chapter hasn't decided on, whether or not the chapter's list has entries.
        let ours = MailFacts { operator_ignored: true, ..Default::default() };
        assert_eq!(classify(a, &ours, &none, 0), out(R::BlockList));
        assert_eq!(classify(a, &ours, &lists(&[], &["x@y.org"]), 0), out(R::BlockList));
        assert_eq!(classify(a, &ours, &lists(&[a], &[]), 0), pass, "the chapter's own word wins");
    }

    #[test]
    fn a_list_takes_addresses_and_domains_and_one_side_at_a_time() {
        assert_eq!(list_entry(" V@Example.org ").as_deref(), Some("v@example.org"));
        assert_eq!(list_entry("@example.org").as_deref(), Some("example.org"));
        for bad in ["", "example", "a b@example.org", "a@b@example.org", "a@", "<a@example.org>", "a@example..org"] {
            assert_eq!(list_entry(bad), None, "{bad}");
        }
        let mut l = lists(&["a@x.org"], &[]);
        assert!(l.add(ListName::Block, "a@x.org".into()) && l.allow.is_empty());
        assert!(!l.add(ListName::Block, "a@x.org".into()));
        assert!(l.remove(ListName::Block, "a@x.org") && l.verdict("a@x.org").is_none());
    }
}
