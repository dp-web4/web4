// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Metalinxx Inc.

//! Acts a registered client says happened on its side (`POST /app/v1/reports`).
//!
//! A chapter's own site does things the hub never sees: it publishes an event page, it queues a
//! message. A report puts that on the chapter's record as exactly what it is: **client X says
//! this happened**. Who acted, when, and what it followed are the client's claims. The hub adds
//! only what it knows itself: which client's key signed it, and when it arrived.
//!
//! A report gives nobody a role, moves no job and confirms nothing.
//!
//! **The record can't be erased,** so a report carries no name, no address and no content. The
//! content stays with the client, which sends a digest of it, salted so that something short
//! can't be guessed back. `actor` is a value the client makes for this purpose and can make
//! meaningless by forgetting whose it was. That works only if nothing else here leads back to the
//! person: `external_id`, `follows` and `ref` may name a row in the client's own history, so the
//! client has to be able to clear the name there too.

use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;
use web4_core::crypto::{sha256_hex, PublicKey, SignatureBytes};

use crate::chapter::{valid_redirect, Refusal};
use crate::chapter_page::is_digest;

/// The first line of what a client signs. It names this call and its version, so a signature
/// made for anything else is never a report.
pub const REPORT_LABEL: &str = "web4-hub client report v1";
pub const MAX_REPORT_ID_LEN: usize = 120;
pub const MAX_REPORT_NAME_LEN: usize = 64;
pub const MAX_REPORT_URL_LEN: usize = 300;

/// What kind of actor did it, as the client tells it. Required, with no default: a report that
/// doesn't say must not read as "a person did it".
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActorKind {
    /// A signed-in person did it themselves. `actor` is that person.
    Person,
    /// Someone's AI did it. `actor` is the person it acted for.
    Agent,
    /// The client did it with nobody signed in: a timer, a worker, setup.
    System,
    /// Someone who isn't signed in.
    Visitor,
}

impl ActorKind {
    /// Whether this kind names a person. The other two must not: nobody should have to invent one.
    pub fn names_a_person(self) -> bool {
        matches!(self, ActorKind::Person | ActorKind::Agent)
    }

    pub fn words(self) -> &'static str {
        match self {
            ActorKind::Person => "person",
            ActorKind::Agent => "agent",
            ActorKind::System => "system",
            ActorKind::Visitor => "visitor",
        }
    }
}

/// The client's own record of what was acted on.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OutsideRef {
    /// What it is there, such as `event` or `message`.
    #[serde(rename = "type")]
    pub ref_type: String,
    /// Its id there. Some things (a site's settings) have none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}

/// One report, as the client sends it and as the record keeps it. Unknown fields are refused:
/// this can't be erased, so nothing is kept that nobody asked for.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClientReport {
    /// The client's own id for this act. Used once per client.
    pub external_id: String,
    /// What happened: a short name the adopter chooses, such as `event.publish`.
    pub act: String,
    pub actor_kind: ActorKind,
    /// For `person` and `agent`, and only for them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub actor: Option<String>,
    /// The `external_id` of an earlier act at the same client that led to this one. It may name
    /// one the hub was never sent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub follows: Option<String>,
    /// When the client says it happened.
    pub occurred_at: DateTime<Utc>,
    #[serde(rename = "ref")]
    pub reference: OutsideRef,
    /// `sha256:` and 64 hex digits: a salted digest of the content, which stays with the client.
    pub content_sha256: String,
    /// The chapter event at the hub that it concerns.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hub_event_id: Option<String>,
}

/// A report on the record.
#[derive(Clone, Debug, Serialize)]
pub struct ReportRecord {
    pub report: ClientReport,
    /// When the hub recorded it. The hub's own fact, unlike `report.occurred_at`.
    pub at: DateTime<Utc>,
    pub index: u64,
}

/// Every report, by client and then by the client's own id for it.
pub type Reports = BTreeMap<String, BTreeMap<String, ReportRecord>>;

/// `@`, or `%40`, which is the same thing in a link. This is a guard against a slip, not a proof
/// that a value names nobody.
fn has_at(s: &str) -> bool {
    s.contains('@') || s.contains("%40")
}

/// An id that is safe to keep forever: printable ASCII, no spaces, and no `@`, so an email
/// address can't be sent as one by mistake.
fn opaque(s: &str, field: &str) -> Result<(), Refusal> {
    if s.is_empty() || s.len() > MAX_REPORT_ID_LEN || !s.bytes().all(|b| b.is_ascii_graphic()) || has_at(s) {
        return Err(Refusal::Invalid(format!(
            "{field} is 1 to {MAX_REPORT_ID_LEN} plain characters, with no spaces and no @ or %40")));
    }
    Ok(())
}

fn short_name(s: &str, field: &str) -> Result<(), Refusal> {
    let ok = (1..=MAX_REPORT_NAME_LEN).contains(&s.len())
        && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'.' | b'_' | b'-'));
    if !ok {
        return Err(Refusal::Invalid(format!(
            "{field} is 1 to {MAX_REPORT_NAME_LEN} of a-z, 0-9, dot, dash and underscore, like event.publish")));
    }
    Ok(())
}

impl ClientReport {
    /// The shape of a report, whoever sent it.
    pub fn check(&self) -> Result<(), Refusal> {
        opaque(&self.external_id, "external_id")?;
        short_name(&self.act, "act")?;
        match (&self.actor, self.actor_kind.names_a_person()) {
            (Some(a), true) => opaque(a, "actor")?,
            (None, false) => {}
            (None, true) => return Err(Refusal::Invalid(format!(
                "actor is missing: a report by {} names the person. If no person answers for it, send actor_kind system",
                self.actor_kind.words()))),
            (Some(_), false) => return Err(Refusal::Invalid(format!(
                "actor must be left out when actor_kind is {}", self.actor_kind.words()))),
        }
        if let Some(f) = &self.follows {
            opaque(f, "follows")?;
            if *f == self.external_id {
                return Err(Refusal::Invalid("a report can't follow itself".into()));
            }
        }
        short_name(&self.reference.ref_type, "ref.type")?;
        if let Some(id) = &self.reference.id {
            opaque(id, "ref.id")?;
        }
        if let Some(u) = &self.reference.url {
            // `valid_redirect` also takes http on this machine, for a client in development. A link
            // that is kept forever has no use for that.
            if u.len() > MAX_REPORT_URL_LEN || !u.starts_with("https://") || !valid_redirect(u) || has_at(u) {
                return Err(Refusal::Invalid(format!(
                    "ref.url is an https address of at most {MAX_REPORT_URL_LEN} characters, with no #, and no @ or %40")));
            }
        }
        if !is_digest(&self.content_sha256) {
            return Err(Refusal::Invalid("content_sha256 is sha256: and 64 lowercase hex digits".into()));
        }
        if let Some(e) = &self.hub_event_id {
            opaque(e, "hub_event_id")?;
        }
        Ok(())
    }
}

/// A client's public key as the operator registers it: 64 hex digits (the raw 32 bytes of an
/// Ed25519 key), and not one of the degenerate keys anybody can sign for.
pub fn parse_client_key(key_hex: &str) -> Result<PublicKey, Refusal> {
    let bad = || Refusal::Invalid("a client's key is an Ed25519 public key as 64 lowercase hex digits".into());
    if key_hex.len() != 64 || !key_hex.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) {
        return Err(bad());
    }
    let raw = hex::decode(key_hex).map_err(|_| bad())?;
    let arr = <[u8; 32]>::try_from(raw.as_slice()).map_err(|_| bad())?;
    let key = PublicKey::from_bytes(&arr).map_err(|_| bad())?;
    if key.is_weak() {
        return Err(bad());
    }
    Ok(key)
}

/// The exact bytes a client signs: four lines, each ended by a newline.
///
/// ```text
/// web4-hub client report v1
/// <the hub's id>
/// <the client's id>
/// <SHA-256 of the request body exactly as sent, 64 lowercase hex digits>
/// ```
///
/// The hub's id is in it so a report made for one hub is never good at another. There is no time
/// in it: the same report sent twice records nothing new, so a replay gains nothing, and a client
/// may keep a signed request and send those same bytes however late.
pub fn signing_bytes(hub_id: Uuid, client_id: &str, body: &[u8]) -> Vec<u8> {
    format!("{REPORT_LABEL}\n{hub_id}\n{client_id}\n{}\n", sha256_hex(body)).into_bytes()
}

/// Whether `signature_hex` is `key`'s signature over `body` for this hub and this client.
pub fn verify(key: &PublicKey, hub_id: Uuid, client_id: &str, body: &[u8], signature_hex: &str) -> bool {
    let Ok(raw) = hex::decode(signature_hex) else { return false };
    let Ok(arr) = <[u8; 64]>::try_from(raw.as_slice()) else { return false };
    key.verify(&signing_bytes(hub_id, client_id, body), &SignatureBytes::from_bytes(arr)).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use web4_core::crypto::KeyPair;

    fn report() -> ClientReport {
        serde_json::from_value(serde_json::json!({
            "external_id": "log-41", "act": "event.publish", "actor_kind": "person", "actor": "r_7f3a",
            "occurred_at": "2026-12-15T18:00:00Z", "ref": { "type": "event", "id": "e-9", "url": "https://site.example.org/events/9" },
            "content_sha256": format!("sha256:{}", "a".repeat(64)),
        })).expect("report")
    }

    #[test]
    fn who_acted_is_named_for_a_person_or_an_agent_and_for_nobody_else() {
        use ActorKind::*;
        for (kind, named, ok) in [(Person, true, true), (Agent, true, true), (System, false, true), (Visitor, false, true),
            (Person, false, false), (Agent, false, false), (System, true, false), (Visitor, true, false)] {
            let mut r = report();
            r.actor_kind = kind;
            r.actor = named.then(|| "r_7f3a".to_string());
            assert_eq!(r.check().is_ok(), ok, "{kind:?} named={named}");
        }
        // Left out, the kind has no default.
        let mut v = serde_json::to_value(report()).unwrap();
        v.as_object_mut().unwrap().remove("actor_kind");
        assert!(serde_json::from_value::<ClientReport>(v).is_err());
    }

    #[test]
    fn a_report_refuses_what_should_never_be_kept() {
        let bad = |f: &dyn Fn(&mut ClientReport)| { let mut r = report(); f(&mut r); r.check().is_err() };
        assert!(report().check().is_ok());
        assert!(bad(&|r| r.actor = Some("natalie@example.org".into())));
        assert!(bad(&|r| r.actor = Some("Natalie Lead".into())));
        // `%40` is an `@`, in every id.
        assert!(bad(&|r| r.actor = Some("nat%40example.org".into())));
        assert!(bad(&|r| r.external_id = "nat%40example.org".into()));
        assert!(bad(&|r| r.follows = Some("nat%40example.org".into())));
        assert!(bad(&|r| r.reference.id = Some("nat%40example.org".into())));
        assert!(bad(&|r| r.hub_event_id = Some("nat%40example.org".into())));
        assert!(bad(&|r| r.external_id = String::new()));
        assert!(bad(&|r| r.external_id = "x".repeat(MAX_REPORT_ID_LEN + 1)));
        assert!(bad(&|r| r.act = "Event Publish".into()));
        assert!(bad(&|r| r.follows = Some("log-41".into())), "itself");
        assert!(bad(&|r| r.reference.url = Some("https://site.example.org/u?mail=a%40b.org".into())));
        assert!(bad(&|r| r.reference.url = Some("http://site.example.org/x".into())));
        assert!(bad(&|r| r.reference.url = Some("http://localhost/x".into())) && bad(&|r| r.reference.url = Some("http://127.0.0.1:3000/x".into())));
        assert!(bad(&|r| r.content_sha256 = "a".repeat(64)), "the digest says what it is");
        // A field nobody asked for is refused, not dropped: the site's own label can hold a name.
        let mut v = serde_json::to_value(report()).unwrap();
        v["entity_label"] = "Natalie Lead".into();
        assert!(serde_json::from_value::<ClientReport>(v).is_err());
        // Something with no id of its own is fine.
        let mut r = report();
        r.reference = OutsideRef { ref_type: "site_settings".into(), id: None, url: None };
        assert!(r.check().is_ok());
    }

    #[test]
    fn a_signature_is_good_for_one_hub_one_client_and_one_body() {
        let key = KeyPair::generate();
        let (hub, other) = (Uuid::new_v4(), Uuid::new_v4());
        let sig = key.sign(&signing_bytes(hub, "c1", b"{}")).to_hex();
        let public = parse_client_key(&key.verifying_key().to_hex()).expect("key");
        assert!(verify(&public, hub, "c1", b"{}", &sig));
        assert!(!verify(&public, other, "c1", b"{}", &sig), "another hub");
        assert!(!verify(&public, hub, "c2", b"{}", &sig), "another client");
        assert!(!verify(&public, hub, "c1", b"{ }", &sig), "another body");
        assert!(!verify(&KeyPair::generate().verifying_key(), hub, "c1", b"{}", &sig), "another key");
        assert!(!verify(&public, hub, "c1", b"{}", "nope") && !verify(&public, hub, "c1", b"{}", ""));
    }

    /// The same key, ids and body as `examples/chapter/report-client.mjs --check`, which prints
    /// the same signature from Node. If either side changes what it signs, one of them fails.
    #[test]
    fn the_signed_bytes_match_the_example_client() {
        let key = KeyPair::from_secret_bytes(&[7u8; 32]);
        let hub: Uuid = "edf4d5ba-3cdd-4919-aaf7-bc2aa1d9d96f".parse().unwrap();
        let body = br#"{"external_id":"log-41"}"#;
        assert_eq!(String::from_utf8(signing_bytes(hub, "client-1", body)).unwrap(),
            format!("web4-hub client report v1\nedf4d5ba-3cdd-4919-aaf7-bc2aa1d9d96f\nclient-1\n{}\n", sha256_hex(body)));
        let script = include_str!("../../examples/chapter/report-client.mjs");
        for value in [key.verifying_key().to_hex(), key.sign(&signing_bytes(hub, "client-1", body)).to_hex()] {
            assert!(script.contains(&value), "the example's known answer should be {value}");
        }
    }

    #[test]
    fn a_key_is_a_real_ed25519_key_in_hex() {
        let good = KeyPair::generate().verifying_key().to_hex();
        assert!(parse_client_key(&good).is_ok());
        assert!(parse_client_key(&good.to_uppercase()).is_err() || good.bytes().all(|b| b.is_ascii_digit()));
        for bad in ["", "zz", &good[..62], &format!("{good}00")] {
            assert!(parse_client_key(bad).is_err(), "{bad}");
        }
        // The identity point: a signature for it can be forged by anyone.
        assert!(parse_client_key(&format!("01{}", "0".repeat(62))).is_err());
    }
}
