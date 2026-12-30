// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Metalinxx Inc.

//! How long each kind of link the hub mails or shows keeps working
//! (`hub/docs/PRD_JOINED_SITE_ROLE_SCOPED_VISIBILITY.md` R10, slice S10).
//!
//! A lifetime is a rule in the chapter's law, not a constant in code. The law's
//! `link_lifetimes` section names a lifetime per [`LinkKind`]; a kind it leaves out has the
//! default listed here. A sign-in may also be set per role, under `by_role`:
//!
//! ```yaml
//! link_lifetimes:
//!   attention: until_used     # a reminder's link: until the job is done, or a newer reminder replaces it
//!   sign_in: 15m              # the mailed sign-in link and its six-digit code
//!   chapter_page: 45d
//!   by_role:
//!     chapter_lead:
//!       sign_in: 10m
//! ```
//!
//! A lifetime is written with its unit (`15m`, `24h`, `7d`), or `until_used` where the kind
//! allows it. Each kind has bounds; a law outside them is refused when it loads, as is an
//! unknown kind, an unknown role, or a role setting for a kind that doesn't read roles. A
//! setting that could never take effect is refused rather than left to read as a rule.

use std::collections::BTreeMap;

use anyhow::{anyhow, Result};
use serde::{Deserialize, Serialize};

/// One kind of link.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LinkKind {
    /// A reminder's link to one job (`/c/:token`): something needs this person.
    Attention,
    /// A sign-in: the mailed link and the six-digit code for another device, counted from when
    /// the sign-in started.
    SignIn,
    /// A person's chapter page (`/h/:token`), the "Not for you?" leave link under it, and the
    /// job links that page shows.
    ChapterPage,
    /// Confirming another email address for an account (R9).
    AddressConfirm,
    /// An invite the operator hands to a contact (`/j/:token`).
    Invite,
    /// Confirming a request to hear from the chapter (`/join/confirm/:token`).
    JoinConfirm,
    /// A person's preferences and leave link (`/p/:token`), in every broadcast.
    Preferences,
    /// The key a person gives their own AI assistant for the chapter's MCP door.
    AgentLink,
    /// The page maintainer's link (`/a/:token`): how long an appointment lasts.
    MaintainerLink,
}

/// The roles a lifetime can be set for (`by_role`). Each is one the hub can tell a person holds.
/// Committee sub-roles join this list when the hub has them as roles (PRD R2, slice S7).
pub const LINK_ROLES: &[&str] = &["member", "committee_lead", "intake", "chapter_lead"];

const MINUTE: u32 = 1;
const HOUR: u32 = 60;
const DAY: u32 = 24 * 60;

impl LinkKind {
    pub const ALL: [LinkKind; 9] = [
        LinkKind::Attention, LinkKind::SignIn, LinkKind::ChapterPage, LinkKind::AddressConfirm, LinkKind::Invite,
        LinkKind::JoinConfirm, LinkKind::Preferences, LinkKind::AgentLink, LinkKind::MaintainerLink,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            LinkKind::Attention => "attention",
            LinkKind::SignIn => "sign_in",
            LinkKind::ChapterPage => "chapter_page",
            LinkKind::AddressConfirm => "address_confirm",
            LinkKind::Invite => "invite",
            LinkKind::JoinConfirm => "join_confirm",
            LinkKind::Preferences => "preferences",
            LinkKind::AgentLink => "agent_link",
            LinkKind::MaintainerLink => "maintainer_link",
        }
    }

    pub fn parse(s: &str) -> Option<LinkKind> {
        LinkKind::ALL.into_iter().find(|k| k.as_str() == s)
    }

    /// What the link is, in plain words.
    pub fn what(self) -> &'static str {
        match self {
            LinkKind::Attention => "The link in a reminder about a job: say it's yours, mark it done, or hand it on.",
            LinkKind::SignIn => "A sign-in link, and the six-digit code in the same email, counted from when the sign-in started.",
            LinkKind::ChapterPage => "A person's chapter page link, the leave link beside it, and the job links that page shows.",
            LinkKind::AddressConfirm => "The link that confirms another email address for an account.",
            LinkKind::Invite => "An invite to join, handed over by the operator.",
            LinkKind::JoinConfirm => "The link that confirms a request to hear from the chapter.",
            LinkKind::Preferences => "The link to change what a person hears about, or leave, in every chapter email.",
            LinkKind::AgentLink => "The key a person gives their own AI assistant.",
            LinkKind::MaintainerLink => "The page maintainer's link, and how long an appointment lasts.",
        }
    }

    /// What a page calls this kind of link, plural: "Links in reminders work for …".
    pub fn noun(self) -> &'static str {
        match self {
            LinkKind::Attention => "Links in reminders",
            LinkKind::SignIn => "Sign-in links and codes",
            LinkKind::ChapterPage => "Chapter page links",
            LinkKind::AddressConfirm => "Address confirmation links",
            LinkKind::Invite => "Invites",
            LinkKind::JoinConfirm => "Confirmation links",
            LinkKind::Preferences => "Preferences links",
            LinkKind::AgentLink => "Assistant keys",
            LinkKind::MaintainerLink => "Page maintainer links",
        }
    }

    /// What to do when one of these has expired.
    pub fn way_forward(self) -> &'static str {
        match self {
            LinkKind::Attention => "Your chapter page lists the job, and the next reminder about it carries a fresh link.",
            LinkKind::SignIn => "Go back to the app and start signing in again.",
            LinkKind::ChapterPage => "Every newer email from the chapter has a fresh link to your chapter page.",
            LinkKind::AddressConfirm => "Add the address again from your account settings, and we'll send a fresh link.",
            LinkKind::Invite => "Ask whoever invited you for a new invite.",
            LinkKind::JoinConfirm => "Ask to hear from the chapter again from its front page.",
            LinkKind::Preferences => "Every newer email from the chapter has a fresh link.",
            LinkKind::AgentLink => "Make a new key from your chapter page.",
            LinkKind::MaintainerLink => "Ask a chapter lead to appoint the assistant again.",
        }
    }

    /// How long one of these works, as a mail or a page says it, for the lifetime in force:
    /// "This link works for 15 minutes." A reminder's link also ends when a newer one replaces it.
    pub fn works(self, lifetime: Lifetime) -> String {
        match (self, lifetime) {
            (LinkKind::Attention, Lifetime::UntilUsed) =>
                "This link works until you answer or we send a newer reminder.".to_string(),
            (LinkKind::Attention, l) => format!("This link works for {}, or until we send a newer reminder.", l.spoken()),
            (_, l) => format!("This link works for {}.", l.spoken()),
        }
    }

    /// The lifetime when the law names none.
    pub fn default_lifetime(self) -> Lifetime {
        match self {
            LinkKind::Attention => Lifetime::UntilUsed,
            LinkKind::SignIn => Lifetime::Minutes(15 * MINUTE),
            LinkKind::ChapterPage => Lifetime::Minutes(45 * DAY),
            LinkKind::AddressConfirm => Lifetime::Minutes(24 * HOUR),
            LinkKind::Invite => Lifetime::Minutes(7 * DAY),
            LinkKind::JoinConfirm => Lifetime::Minutes(48 * HOUR),
            LinkKind::Preferences => Lifetime::Minutes(400 * DAY),
            LinkKind::AgentLink => Lifetime::Minutes(30 * DAY),
            LinkKind::MaintainerLink => Lifetime::Minutes(30 * DAY),
        }
    }

    /// The shortest and longest clock the law may set, in minutes.
    ///
    /// A sign-in can't be set above a day (R10). A preferences link can't go below 30 days: it
    /// is the unsubscribe link in every broadcast, and an old message's must keep working.
    pub fn bounds(self) -> (u32, u32) {
        match self {
            LinkKind::Attention => (DAY, 400 * DAY),
            LinkKind::SignIn => (MINUTE, DAY),
            LinkKind::ChapterPage => (DAY, 400 * DAY),
            LinkKind::AddressConfirm => (15 * MINUTE, 7 * DAY),
            LinkKind::Invite => (HOUR, 30 * DAY),
            LinkKind::JoinConfirm => (HOUR, 14 * DAY),
            LinkKind::Preferences => (30 * DAY, 800 * DAY),
            LinkKind::AgentLink => (HOUR, 90 * DAY),
            LinkKind::MaintainerLink => (DAY, 90 * DAY),
        }
    }

    /// Whether the kind may have no clock. Only a reminder's link: it ends when the job is
    /// done, or when a newer reminder replaces it.
    pub fn allows_until_used(self) -> bool {
        matches!(self, LinkKind::Attention)
    }

    /// Whether the hub reads the person's roles for this kind (`by_role`).
    pub fn by_role(self) -> bool {
        matches!(self, LinkKind::SignIn)
    }

    /// Whether `lifetime` is one the law may set for this kind.
    pub fn check(self, lifetime: Lifetime) -> Result<()> {
        let (lo, hi) = self.bounds();
        match lifetime {
            Lifetime::UntilUsed if self.allows_until_used() => Ok(()),
            Lifetime::UntilUsed => Err(anyhow!(
                "link_lifetimes.{}: until_used is only for attention links; give a time between {} and {}",
                self.as_str(), Lifetime::Minutes(lo), Lifetime::Minutes(hi))),
            Lifetime::Minutes(m) if m < lo || m > hi => Err(anyhow!(
                "link_lifetimes.{}: {} is outside its bounds, {} to {}",
                self.as_str(), lifetime, Lifetime::Minutes(lo), Lifetime::Minutes(hi))),
            Lifetime::Minutes(_) => Ok(()),
        }
    }
}

impl std::fmt::Display for LinkKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// How long a link works: a clock, in minutes, or until it is used (or replaced).
///
/// Ordered by how long it lasts: `UntilUsed` outlasts any clock.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Lifetime {
    Minutes(u32),
    UntilUsed,
}

impl Lifetime {
    /// Read `15m`, `24h`, `7d` or `until_used`.
    pub fn parse(s: &str) -> Result<Lifetime> {
        let s = s.trim();
        if s == "until_used" {
            return Ok(Lifetime::UntilUsed);
        }
        let unit = s.chars().last().ok_or_else(|| anyhow!("a lifetime is empty"))?;
        let per = match unit {
            'm' => MINUTE,
            'h' => HOUR,
            'd' => DAY,
            _ => return Err(anyhow!("lifetime {s:?}: write a number and a unit, like 15m, 24h or 7d, or until_used")),
        };
        let n: u32 = s[..s.len() - 1].parse()
            .map_err(|_| anyhow!("lifetime {s:?}: write a number and a unit, like 15m, 24h or 7d, or until_used"))?;
        n.checked_mul(per).map(Lifetime::Minutes).ok_or_else(|| anyhow!("lifetime {s:?} is too long"))
    }

    /// The clock, if there is one.
    pub fn duration(self) -> Option<chrono::Duration> {
        match self {
            Lifetime::Minutes(m) => Some(chrono::Duration::minutes(i64::from(m))),
            Lifetime::UntilUsed => None,
        }
    }

    /// In words, for a mail or a page: "15 minutes", "2 days".
    pub fn spoken(self) -> String {
        match self {
            Lifetime::UntilUsed => "until it's used".to_string(),
            Lifetime::Minutes(m) => {
                let (n, unit) = if m % DAY == 0 {
                    (m / DAY, "day")
                } else if m % HOUR == 0 {
                    (m / HOUR, "hour")
                } else {
                    (m, "minute")
                };
                format!("{n} {unit}{}", if n == 1 { "" } else { "s" })
            }
        }
    }
}

/// The law's spelling: the largest whole unit.
impl std::fmt::Display for Lifetime {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match *self {
            Lifetime::UntilUsed => f.write_str("until_used"),
            Lifetime::Minutes(m) if m % DAY == 0 => write!(f, "{}d", m / DAY),
            Lifetime::Minutes(m) if m % HOUR == 0 => write!(f, "{}h", m / HOUR),
            Lifetime::Minutes(m) => write!(f, "{m}m"),
        }
    }
}

impl Serialize for Lifetime {
    fn serialize<S: serde::Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Lifetime {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        struct V;
        impl serde::de::Visitor<'_> for V {
            type Value = Lifetime;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("a lifetime with its unit, like 15m, 24h or 7d, or until_used")
            }
            fn visit_str<E: serde::de::Error>(self, v: &str) -> std::result::Result<Lifetime, E> {
                Lifetime::parse(v).map_err(|e| E::custom(format!("{e:#}")))
            }
            fn visit_u64<E: serde::de::Error>(self, v: u64) -> std::result::Result<Lifetime, E> {
                Err(E::custom(format!("lifetime {v} has no unit: write {v}m, {v}h or {v}d")))
            }
            fn visit_i64<E: serde::de::Error>(self, v: i64) -> std::result::Result<Lifetime, E> {
                Err(E::custom(format!("lifetime {v} has no unit: write {v}m, {v}h or {v}d")))
            }
        }
        d.deserialize_any(V)
    }
}

/// The law's `link_lifetimes` section. Absent, or a kind left out, is that kind's default.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinkLifetimesPolicy {
    /// Per role, a lifetime for a kind that reads roles ([`LinkKind::by_role`]).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub by_role: BTreeMap<String, BTreeMap<LinkKind, Lifetime>>,
    /// A lifetime per kind. An unknown kind fails to parse.
    #[serde(flatten)]
    pub kinds: BTreeMap<LinkKind, Lifetime>,
}

/// One kind as the law has it now, for a read or a page.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct LinkLifetimeRow {
    pub kind: LinkKind,
    pub what: &'static str,
    pub lifetime: Lifetime,
    /// In words, as a mail says it.
    pub spoken: String,
    pub default: Lifetime,
    /// The law names this kind (rather than leaving the default).
    pub set_in_law: bool,
    pub min: Lifetime,
    pub max: Lifetime,
    pub until_used_allowed: bool,
    /// Role settings, for a kind that reads roles.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub by_role: BTreeMap<String, Lifetime>,
}

impl LinkLifetimesPolicy {
    /// Bounds, kinds and roles. Called from the law's validation, so a law that breaks one never loads.
    pub fn validate(&self) -> Result<()> {
        for (kind, life) in &self.kinds {
            kind.check(*life)?;
        }
        for (role, kinds) in &self.by_role {
            if !LINK_ROLES.contains(&role.as_str()) {
                return Err(anyhow!("link_lifetimes.by_role: unknown role {role:?} (known: {})", LINK_ROLES.join(", ")));
            }
            for (kind, life) in kinds {
                if !kind.by_role() {
                    return Err(anyhow!(
                        "link_lifetimes.by_role.{role}.{kind}: {kind} links don't depend on a role, so this would never apply"));
                }
                kind.check(*life).map_err(|e| anyhow!("by_role.{role}: {e:#}"))?;
            }
        }
        Ok(())
    }

    /// A kind's lifetime for anyone: the law's value, or the default.
    pub fn of(&self, kind: LinkKind) -> Lifetime {
        self.kinds.get(&kind).copied().unwrap_or_else(|| kind.default_lifetime())
    }

    /// A kind's lifetime for a person holding `roles`. Of the roles that have a setting, the
    /// shortest wins: holding a stricter role is never undone by also holding a looser one.
    /// With no setting for any of them, [`Self::of`].
    pub fn for_roles(&self, kind: LinkKind, roles: &[&str]) -> Lifetime {
        roles.iter().filter_map(|r| self.by_role.get(*r)?.get(&kind).copied()).min()
            .unwrap_or_else(|| self.of(kind))
    }

    /// The longest a kind may last for anyone: before the hub knows who is asking, nothing can
    /// be allowed less than this, and nobody is given more.
    pub fn widest(&self, kind: LinkKind) -> Lifetime {
        self.by_role.values().filter_map(|k| k.get(&kind).copied()).chain([self.of(kind)]).max()
            .unwrap_or_else(|| self.of(kind))
    }

    /// Whether any role has its own setting for this kind.
    pub fn varies_by_role(&self, kind: LinkKind) -> bool {
        self.by_role.values().any(|k| k.contains_key(&kind))
    }

    /// Set (or, with `None`, clear back to the default) one kind's lifetime, for everyone or
    /// for one role. The result is validated, so a refused change leaves `self` as it was.
    pub fn set(&mut self, kind: LinkKind, role: Option<&str>, lifetime: Option<Lifetime>) -> Result<()> {
        let mut next = self.clone();
        match (role, lifetime) {
            (None, Some(l)) => { next.kinds.insert(kind, l); }
            (None, None) => { next.kinds.remove(&kind); }
            (Some(r), Some(l)) => { next.by_role.entry(r.to_string()).or_default().insert(kind, l); }
            (Some(r), None) => {
                if let Some(k) = next.by_role.get_mut(r) {
                    k.remove(&kind);
                    if k.is_empty() {
                        next.by_role.remove(r);
                    }
                }
            }
        }
        next.validate()?;
        *self = next;
        Ok(())
    }

    /// Every kind, as the law has it now.
    pub fn rows(&self) -> Vec<LinkLifetimeRow> {
        LinkKind::ALL.into_iter().map(|kind| {
            let (lo, hi) = kind.bounds();
            let lifetime = self.of(kind);
            LinkLifetimeRow {
                kind, what: kind.what(), lifetime, spoken: lifetime.spoken(), default: kind.default_lifetime(),
                set_in_law: self.kinds.contains_key(&kind), min: Lifetime::Minutes(lo), max: Lifetime::Minutes(hi),
                until_used_allowed: kind.allows_until_used(),
                by_role: self.by_role.iter().filter_map(|(r, k)| Some((r.clone(), *k.get(&kind)?))).collect(),
            }
        }).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(yaml: &str) -> Result<LinkLifetimesPolicy> {
        let p: LinkLifetimesPolicy = serde_yaml::from_str(yaml)?;
        p.validate()?;
        Ok(p)
    }

    #[test]
    fn defaults_are_the_rulings() {
        let p = LinkLifetimesPolicy::default();
        assert_eq!(p.of(LinkKind::Attention), Lifetime::UntilUsed, "a reminder's link has no clock");
        assert_eq!(p.of(LinkKind::SignIn), Lifetime::Minutes(15), "sign-in: 15 minutes by default");
        for kind in LinkKind::ALL {
            kind.check(kind.default_lifetime()).unwrap_or_else(|e| panic!("{kind}'s default is out of its own bounds: {e}"));
            assert_eq!(LinkKind::parse(kind.as_str()), Some(kind));
        }
    }

    #[test]
    fn lifetimes_read_and_write_with_their_unit() {
        for (text, life, spoken) in [("15m", Lifetime::Minutes(15), "15 minutes"), ("1h", Lifetime::Minutes(60), "1 hour"),
            ("90m", Lifetime::Minutes(90), "90 minutes"), ("2d", Lifetime::Minutes(2 * DAY), "2 days"),
            ("until_used", Lifetime::UntilUsed, "until it's used")] {
            assert_eq!(Lifetime::parse(text).unwrap(), life);
            assert_eq!(life.spoken(), spoken);
            assert_eq!(Lifetime::parse(&life.to_string()).unwrap(), life, "the written form reads back");
        }
        assert_eq!(Lifetime::Minutes(60 * 24).to_string(), "1d");
        for bad in ["15", "m", "15s", "-5m", "", "forever"] {
            assert!(Lifetime::parse(bad).is_err(), "{bad:?} read as a lifetime");
        }
        assert!(Lifetime::UntilUsed > Lifetime::Minutes(u32::MAX), "no clock outlasts every clock");
    }

    #[test]
    fn the_law_section_parses_and_refuses_what_could_not_apply() {
        let p = parse("sign_in: 20m\nattention: 30d\nby_role:\n  chapter_lead:\n    sign_in: 10m\n").unwrap();
        assert_eq!(p.of(LinkKind::SignIn), Lifetime::Minutes(20));
        assert_eq!(p.of(LinkKind::Attention), Lifetime::Minutes(30 * DAY));
        assert_eq!(p.of(LinkKind::Invite), LinkKind::Invite.default_lifetime(), "a kind left out keeps its default");
        assert_eq!(p.for_roles(LinkKind::SignIn, &["member", "chapter_lead"]), Lifetime::Minutes(10));
        assert_eq!(p.for_roles(LinkKind::SignIn, &["member"]), Lifetime::Minutes(20));
        assert_eq!(p.widest(LinkKind::SignIn), Lifetime::Minutes(20));

        for (bad, why) in [
            ("sign_in: 25h\n", "outside its bounds"),
            ("sign_in: 0m\n", "outside its bounds"),
            ("sign_in: until_used\n", "only for attention"),
            ("preferences: 7d\n", "outside its bounds"),
            ("sign_inn: 15m\n", "unknown variant"),
            ("sign_in: 15\n", "no unit"),
            ("by_role:\n  chapter_leads:\n    sign_in: 5m\n", "unknown role"),
            ("by_role:\n  chapter_lead:\n    invite: 2d\n", "never apply"),
            ("by_role:\n  chapter_lead:\n    sign_in: 2d\n", "outside its bounds"),
        ] {
            let e = format!("{:#}", parse(bad).expect_err(bad));
            assert!(e.contains(why), "{bad:?}: {e}");
        }
    }

    #[test]
    fn the_law_carries_the_section_and_refuses_it_out_of_bounds() {
        use crate::law::{HubLawExt, Law};
        let law = Law::parse_and_validate("version: \"1.0.0\"\nlink_lifetimes:\n  sign_in: 10m\n").unwrap();
        assert_eq!(law.link_lifetimes().of(LinkKind::SignIn), Lifetime::Minutes(10));
        let none = Law::parse_and_validate("version: \"1.0.0\"\n").unwrap();
        assert_eq!(none.link_lifetimes(), LinkLifetimesPolicy::default(), "no section: every default");
        let e = Law::parse_and_validate("version: \"1.0.0\"\nlink_lifetimes:\n  sign_in: 2d\n").expect_err("above a day");
        assert!(format!("{e:#}").contains("outside its bounds"), "{e:#}");
        // The section survives the law's own round trip.
        let yaml = serde_yaml::to_string(&law).unwrap();
        assert_eq!(Law::parse_and_validate(&yaml).unwrap().link_lifetimes(), law.link_lifetimes(), "{yaml}");
    }

    #[test]
    fn the_strictest_role_wins_and_a_looser_one_widens_only_its_own() {
        let mut p = LinkLifetimesPolicy::default();
        p.set(LinkKind::SignIn, Some("member"), Some(Lifetime::Minutes(30))).unwrap();
        p.set(LinkKind::SignIn, Some("chapter_lead"), Some(Lifetime::Minutes(5))).unwrap();
        assert_eq!(p.for_roles(LinkKind::SignIn, &["member"]), Lifetime::Minutes(30));
        assert_eq!(p.for_roles(LinkKind::SignIn, &["member", "chapter_lead"]), Lifetime::Minutes(5));
        assert_eq!(p.for_roles(LinkKind::SignIn, &[]), Lifetime::Minutes(15));
        assert_eq!(p.widest(LinkKind::SignIn), Lifetime::Minutes(30));
        assert!(p.varies_by_role(LinkKind::SignIn));
        // A refused change leaves the policy as it was.
        let before = p.clone();
        assert!(p.set(LinkKind::SignIn, None, Some(Lifetime::Minutes(2 * DAY))).is_err());
        assert_eq!(p, before);
        // Clearing goes back to the default, and an emptied role disappears.
        p.set(LinkKind::SignIn, Some("member"), None).unwrap();
        p.set(LinkKind::SignIn, Some("chapter_lead"), None).unwrap();
        assert_eq!(p, LinkLifetimesPolicy::default());
        // It writes the law's spelling.
        p.set(LinkKind::SignIn, Some("chapter_lead"), Some(Lifetime::Minutes(10))).unwrap();
        let yaml = serde_yaml::to_string(&p).unwrap();
        assert_eq!(parse(&yaml).unwrap(), p, "{yaml}");
        assert!(yaml.contains("sign_in: 10m"), "{yaml}");
    }
}
