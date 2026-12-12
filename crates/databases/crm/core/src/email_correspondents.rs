//! A member's recent correspondents, grouped by domain, for choosing what to share.
//! The read is bounded by a window, row caps and a deadline; it never changes sharing.
use super::{
    email_rules::domain_rule_allowed,
    generic_email_domains::{is_generic_email_domain, is_personal_email_domain},
    model::CrmError,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeSet, HashMap, HashSet},
    time::{Duration, Instant},
};
use subsequence_match::ranking::is_automated_recipient;
use utoipa::ToSchema;
use uuid::Uuid;

#[cfg(test)]
mod test;

/// How far back the read looks.
pub const CORRESPONDENT_WINDOW_DAYS: i64 = 90;
/// Newest sent messages read.
pub const CORRESPONDENT_SENT_MESSAGES: i64 = 2_000;
/// Recipients read per sent message.
pub const CORRESPONDENT_RECIPIENTS_PER_MESSAGE: i64 = 50;
/// Recipients, newest first, checked for a reply older than the thread walk
/// reaches.
pub const CORRESPONDENT_REPLY_PROBES: i64 = 1_000;
/// Newest inbound messages read per probed recipient.
pub const CORRESPONDENT_REPLY_MESSAGES: i64 = 5;
/// Newest non-spam threads read for inbound mail.
pub const CORRESPONDENT_THREADS: i64 = 2_000;
/// Newest messages read per thread.
pub const CORRESPONDENT_MESSAGES_PER_THREAD: i64 = 25;
/// Domains returned.
pub const CORRESPONDENT_DOMAINS: usize = 50;
/// People returned per domain.
pub const CORRESPONDENT_PEOPLE_PER_DOMAIN: usize = 20;
/// Inbound-only domains whose latest message is checked for bulk headers.
pub const CORRESPONDENT_BULK_CHECKS: usize = 50;
/// Whole-read budget; the read fails rather than return a partial list.
pub const CORRESPONDENT_READ_BUDGET: Duration = Duration::from_secs(5);

/// How the member corresponds with a domain, in display order.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, ToSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum EmailCorrespondentGroup {
    /// At least one person there both wrote to the member and was written to.
    TwoWay,
    /// People there wrote to the member, but no one there in both directions.
    TheyWrote,
    /// Only mail the member sent there.
    YouWrote,
    /// Automated senders, bulk mail, or a generic provider or vendor domain.
    Automated,
}

/// One address at a domain.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct EmailCorrespondentPerson {
    /// Lowercased address.
    pub email: String,
    /// Display name from the latest message that carried one.
    pub name: Option<String>,
    /// Latest message to or from this address in the window.
    pub last_interaction: DateTime<Utc>,
}

/// One domain and its people.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct EmailCorrespondentDomain {
    /// Lowercased domain, as CRM keys a company by it.
    pub domain: String,
    /// How the member corresponds with the domain.
    pub group: EmailCorrespondentGroup,
    /// Latest message with a person at the domain, or with any address when all
    /// are automated.
    pub last_interaction: DateTime<Utc>,
    /// People first, automated addresses last, newest first.
    pub people: Vec<EmailCorrespondentPerson>,
    /// Addresses found at the domain before the cap.
    pub total_people: u32,
}

/// Ranked recent correspondents of one mailbox.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct EmailCorrespondents {
    /// Mailbox that was read.
    pub link_id: Uuid,
    /// Start of the read window.
    pub since: DateTime<Utc>,
    /// Two-way, then they wrote, then you wrote, then automated; newest first in each.
    pub domains: Vec<EmailCorrespondentDomain>,
    /// Domains found before the cap.
    pub total_domains: u32,
    /// The mailbox's own domain and the team's mailbox domains, personal
    /// providers aside: colleagues, left out of the list, and of any search
    /// offered beside it.
    pub internal_domains: Vec<String>,
}

/// What to read: the authorized mailbox and its owner's exclusions.
#[derive(Debug, Clone)]
pub struct CorrespondentScanRequest {
    /// Already authorized CRM team.
    pub team_id: Uuid,
    /// Consent owner: the member, or the shared inbox's user.
    pub owner_id: String,
    /// The mailbox, resolved from the owner's policy.
    pub link_id: Uuid,
    /// Start of the read window.
    pub since: DateTime<Utc>,
    /// Shared deadline for every query of the read.
    pub deadline: Instant,
}

/// Mail facts for one address, before classification.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CorrespondentFact {
    /// Lowercased address.
    pub email: String,
    /// Display name from the newest message that carried one.
    pub name: Option<String>,
    /// Sent messages seen that included the address.
    pub sent: u32,
    /// Inbound messages seen from the address; only whether it is zero
    /// decides the group.
    pub received: u32,
    /// Newest sent message that included the address.
    pub last_sent: Option<DateTime<Utc>>,
    /// Newest inbound message from the address.
    pub last_received: Option<DateTime<Utc>>,
    /// Newest inbound message from the address, for the bulk-header check.
    pub latest_inbound: Option<Uuid>,
}

/// Facts read from the mailbox. Drafts, withheld threads and threads the owner
/// kept out of CRM are already left out.
#[derive(Debug, Clone, Default)]
pub struct CorrespondentScan {
    /// One entry per address.
    pub facts: Vec<CorrespondentFact>,
    /// Mailbox domains of the team's members and shared inboxes.
    pub internal_domains: Vec<String>,
    /// The owner's live mailbox addresses, which population refuses.
    pub own_addresses: Vec<String>,
    /// Domains the team or the owner blocked and domains of companies with
    /// email sharing off; addresses at or under one are left out, as
    /// `crm_email_domain_blocked` decides one domain at a time.
    pub blocked_domains: Vec<String>,
}

/// Bounded reads of the member's own mailbox.
pub trait EmailCorrespondentRepository: Clone + Send + Sync + 'static {
    /// Recent correspondents within the window and row caps, or
    /// [`CrmError::EmailCorrespondentsDeadline`] once the deadline passes.
    fn scan_email_correspondents(
        &self,
        request: CorrespondentScanRequest,
    ) -> impl Future<Output = Result<CorrespondentScan, CrmError>> + Send;

    /// Which of these messages of the mailbox carry bulk-mail headers.
    fn bulk_email_messages(
        &self,
        link_id: Uuid,
        messages: Vec<Uuid>,
        deadline: Instant,
    ) -> impl Future<Output = Result<HashSet<Uuid>, CrmError>> + Send;
}

/// A domain before the bulk check and ranking.
#[derive(Debug, Clone)]
pub struct CorrespondentDraft {
    domain: String,
    group: EmailCorrespondentGroup,
    last_interaction: DateTime<Utc>,
    latest_inbound: Option<Uuid>,
    people: Vec<(bool, EmailCorrespondentPerson)>,
}

/// The internal domain a rule's domain names colleagues at: at or under it,
/// or, for a domain rule (`above`), a parent that covers it.
pub fn colleague_domain<'a>(domain: &str, internal: &'a [String], above: bool) -> Option<&'a str> {
    let under = |child: &str, parent: &str| {
        child == parent
            || child
                .strip_suffix(parent)
                .is_some_and(|rest| rest.ends_with('.'))
    };
    internal
        .iter()
        .find(|internal| under(domain, internal) || (above && under(internal, domain)))
        .map(String::as_str)
}

fn at_or_under(domain: &str, parents: &HashSet<String>) -> bool {
    std::iter::successors(Some(domain), |rest| {
        rest.split_once('.').map(|(_, parent)| parent)
    })
    .any(|suffix| parents.contains(suffix))
}

/// The read mailbox's domain and the team's mailbox domains, lowercased,
/// sorted and deduplicated, without personal providers, whose people are not
/// colleagues: the domains [`group_correspondents`] leaves out as internal.
pub fn internal_domains(team_mailbox_domains: &[String], mailbox_email: &str) -> Vec<String> {
    let mailbox_domain = mailbox_email
        .trim()
        .split_once('@')
        .map(|(_, domain)| domain.to_owned());
    let domains: BTreeSet<String> = team_mailbox_domains
        .iter()
        .cloned()
        .chain(mailbox_domain)
        .map(|domain| domain.trim().to_ascii_lowercase())
        .filter(|domain| !domain.is_empty() && !is_personal_email_domain(domain))
        .collect();
    domains.into_iter().collect()
}

/// Group facts by domain, leaving out the owner's own addresses, the read
/// mailbox's domain, personal providers, the team's mailbox domains, blocked
/// domains and domains a Domain rule could not name, and classify each domain.
/// The owner's other unshared mailboxes leave out only their own addresses, as
/// population does.
pub fn group_correspondents(
    scan: CorrespondentScan,
    mailbox_email: &str,
) -> Vec<CorrespondentDraft> {
    let mailbox_email = mailbox_email.trim().to_ascii_lowercase();
    let own: HashSet<String> = scan
        .own_addresses
        .iter()
        .map(|address| address.trim().to_ascii_lowercase())
        .chain([mailbox_email.clone()])
        .collect();
    let blocked = scan
        .blocked_domains
        .iter()
        .map(|domain| domain.trim().to_ascii_lowercase())
        .filter(|domain| !domain.is_empty() && !is_personal_email_domain(domain));
    let excluded: HashSet<String> = internal_domains(&scan.internal_domains, &mailbox_email)
        .into_iter()
        .chain(blocked)
        .collect();
    let mut by_address: HashMap<String, CorrespondentFact> = HashMap::new();
    for fact in scan.facts {
        let email = fact.email.trim().to_ascii_lowercase();
        let Some((local, domain)) = email.split_once('@') else {
            continue;
        };
        if local.is_empty()
            || domain.contains('@')
            || own.contains(&email)
            || !domain_rule_allowed(domain)
            || at_or_under(domain, &excluded)
        {
            continue;
        }
        match by_address.entry(email) {
            std::collections::hash_map::Entry::Vacant(entry) => {
                let email = entry.key().clone();
                entry.insert(CorrespondentFact { email, ..fact });
            }
            std::collections::hash_map::Entry::Occupied(mut entry) => merge(entry.get_mut(), fact),
        }
    }
    let mut by_domain: HashMap<String, Vec<CorrespondentFact>> = HashMap::new();
    for fact in by_address.into_values() {
        let domain = fact.email.split_once('@').map_or("", |(_, domain)| domain);
        by_domain.entry(domain.to_owned()).or_default().push(fact);
    }
    by_domain
        .into_iter()
        .filter_map(|(domain, facts)| draft(domain, facts))
        .collect()
}

fn merge(into: &mut CorrespondentFact, other: CorrespondentFact) {
    let other_latest = other.last_sent.max(other.last_received);
    if other.name.is_some()
        && (into.name.is_none() || other_latest > into.last_sent.max(into.last_received))
    {
        into.name = other.name;
    }
    into.sent = into.sent.saturating_add(other.sent);
    into.received = into.received.saturating_add(other.received);
    into.last_sent = into.last_sent.max(other.last_sent);
    if other.last_received > into.last_received {
        into.last_received = other.last_received;
        into.latest_inbound = other.latest_inbound.or(into.latest_inbound);
    }
}

fn draft(domain: String, facts: Vec<CorrespondentFact>) -> Option<CorrespondentDraft> {
    let mut wrote_to = false;
    let mut heard_from = false;
    let mut exchanged = false;
    let mut latest_inbound: Option<(DateTime<Utc>, Uuid)> = None;
    let mut people = Vec::with_capacity(facts.len());
    for fact in facts {
        let Some(last_interaction) = fact.last_sent.max(fact.last_received) else {
            continue;
        };
        let local = fact.email.split_once('@').map_or("", |(local, _)| local);
        let automated = is_automated_recipient(local, &domain);
        if !automated {
            wrote_to |= fact.sent > 0;
            heard_from |= fact.received > 0;
            exchanged |= fact.sent > 0 && fact.received > 0;
            if let (Some(at), Some(id)) = (fact.last_received, fact.latest_inbound)
                && latest_inbound.is_none_or(|(latest, _)| at > latest)
            {
                latest_inbound = Some((at, id));
            }
        }
        people.push((
            automated,
            EmailCorrespondentPerson {
                email: fact.email,
                name: fact.name.filter(|name| !name.trim().is_empty()),
                last_interaction,
            },
        ));
    }
    let latest = |people_only: bool| {
        people
            .iter()
            .filter(|(automated, _)| !(people_only && *automated))
            .map(|(_, person)| person.last_interaction)
            .max()
    };
    let last_interaction = latest(true).or_else(|| latest(false))?;
    let group = if is_generic_email_domain(&domain) || !(wrote_to || heard_from) {
        EmailCorrespondentGroup::Automated
    } else if exchanged {
        EmailCorrespondentGroup::TwoWay
    } else if heard_from {
        EmailCorrespondentGroup::TheyWrote
    } else {
        EmailCorrespondentGroup::YouWrote
    };
    people.sort_by(|(a_auto, a), (b_auto, b)| {
        a_auto
            .cmp(b_auto)
            .then(b.last_interaction.cmp(&a.last_interaction))
            .then_with(|| a.email.cmp(&b.email))
    });
    Some(CorrespondentDraft {
        domain,
        group,
        last_interaction,
        latest_inbound: latest_inbound.map(|(_, id)| id),
        people,
    })
}

/// Latest inbound message of the newest inbound-only domains, to check for
/// bulk-mail headers.
pub fn bulk_candidates(drafts: &[CorrespondentDraft]) -> Vec<Uuid> {
    let mut candidates: Vec<&CorrespondentDraft> = drafts
        .iter()
        .filter(|draft| draft.group == EmailCorrespondentGroup::TheyWrote)
        .collect();
    candidates.sort_by(|a, b| {
        b.last_interaction
            .cmp(&a.last_interaction)
            .then_with(|| a.domain.cmp(&b.domain))
    });
    candidates
        .into_iter()
        .filter_map(|draft| draft.latest_inbound)
        .take(CORRESPONDENT_BULK_CHECKS)
        .collect()
}

/// Mark bulk inbound-only domains automated, rank and cap the result.
pub fn rank_correspondents(
    drafts: Vec<CorrespondentDraft>,
    bulk: &HashSet<Uuid>,
    link_id: Uuid,
    since: DateTime<Utc>,
    internal_domains: Vec<String>,
) -> EmailCorrespondents {
    let mut domains: Vec<CorrespondentDraft> = drafts
        .into_iter()
        .map(|mut draft| {
            if draft.group == EmailCorrespondentGroup::TheyWrote
                && draft.latest_inbound.is_some_and(|id| bulk.contains(&id))
            {
                draft.group = EmailCorrespondentGroup::Automated;
            }
            draft
        })
        .collect();
    domains.sort_by(|a, b| {
        a.group
            .cmp(&b.group)
            .then(b.last_interaction.cmp(&a.last_interaction))
            .then_with(|| a.domain.cmp(&b.domain))
    });
    let total_domains = u32::try_from(domains.len()).unwrap_or(u32::MAX);
    let domains = domains
        .into_iter()
        .take(CORRESPONDENT_DOMAINS)
        .map(|draft| {
            let total_people = u32::try_from(draft.people.len()).unwrap_or(u32::MAX);
            EmailCorrespondentDomain {
                domain: draft.domain,
                group: draft.group,
                last_interaction: draft.last_interaction,
                people: draft
                    .people
                    .into_iter()
                    .take(CORRESPONDENT_PEOPLE_PER_DOMAIN)
                    .map(|(_, person)| person)
                    .collect(),
                total_people,
            }
        })
        .collect();
    EmailCorrespondents {
        link_id,
        since,
        domains,
        total_domains,
        internal_domains,
    }
}
