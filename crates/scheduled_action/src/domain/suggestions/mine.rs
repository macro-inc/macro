//! Routines drawn from what one person did to their own mail.
//!
//! [`observe`] reads a month of the person's mail, received and sent, and
//! says what they did to each message they received: labeled it, archived it
//! untouched, replied, forwarded it, or made a task of it. [`mine`] finds the
//! senders whose mail they treat the same way nearly every time and makes one
//! [`MinedRule`] per act, replayed over that month: a rule whose replay
//! agrees with what they did less often than [`MineLimits::agreement`], or
//! that would have fired fewer than [`MineLimits::min_fires`] times, is
//! dropped. Nothing here is generic: every rule names the person's own
//! senders, labels and destinations, and no rule is a fallback.
//!
//! Pure: the mail comes from [`super::ports::SuggestionSources`], and
//! [`routine`] turns a rule into the routine that does it.

pub mod routine;

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use chrono::{DateTime, Duration, Utc};
use macro_uuid::Uuid;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

#[cfg(test)]
mod test;

/// How many days of mail a person's rules are drawn from and replayed over.
pub const MONTH_DAYS: u16 = 30;
/// Mail younger than this is left out: its owner may not have acted on it
/// yet.
pub const SETTLE: Duration = Duration::hours(24);
/// Examples a rule's card shows.
pub const EXAMPLES: usize = 3;
/// Senders one rule names at most.
pub const MAX_SENDERS: usize = 12;
/// Rules drawn for one person at most, best first.
pub const MAX_RULES: usize = 6;

/// Free mail providers: their domains name no organization, so a rule names
/// their senders one by one.
const PUBLIC_DOMAINS: &[&str] = &[
    "gmail.com",
    "googlemail.com",
    "outlook.com",
    "hotmail.com",
    "live.com",
    "msn.com",
    "yahoo.com",
    "ymail.com",
    "icloud.com",
    "me.com",
    "mac.com",
    "aol.com",
    "proton.me",
    "protonmail.com",
    "pm.me",
    "gmx.com",
    "gmx.net",
    "mail.com",
    "zoho.com",
    "fastmail.com",
    "hey.com",
    "yandex.com",
    "qq.com",
    "163.com",
];

/// Labels that say where a message is or what the provider made of it,
/// never one the person gave it.
const SYSTEM_LABELS: &[&str] = &[
    "INBOX",
    "UNREAD",
    "SENT",
    "DRAFT",
    "SPAM",
    "TRASH",
    "IMPORTANT",
    "STARRED",
    "CHAT",
    "OPENED",
];

/// The labels [`MailboxMessage::labels`] carries for where a message is.
pub mod labels {
    /// In the inbox.
    pub const INBOX: &str = "INBOX";
    /// Not read yet.
    pub const UNREAD: &str = "UNREAD";
    /// Sent by the mailbox's owner.
    pub const SENT: &str = "SENT";
    /// An unsent draft.
    pub const DRAFT: &str = "DRAFT";
    /// In spam.
    pub const SPAM: &str = "SPAM";
    /// In the trash.
    pub const TRASH: &str = "TRASH";
}

/// One message of a person's month of mail, received or sent, as read from
/// the provider.
#[derive(Debug, Clone, PartialEq)]
pub struct MailboxMessage {
    /// The mailbox it is in: its owner's address.
    pub inbox: String,
    /// The provider's thread.
    pub thread: Option<String>,
    /// Macro's thread, when it has synchronized.
    pub macro_thread: Option<Uuid>,
    pub from: Option<Sender>,
    /// The recipients' addresses.
    pub to: Vec<String>,
    pub subject: Option<String>,
    /// Where it is ([`labels`]) and the person's own labels by name.
    pub labels: Vec<String>,
    pub at: Option<DateTime<Utc>>,
}

/// Who sent a message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sender {
    pub name: Option<String>,
    pub address: String,
}

/// A task the person made from an email.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmailTask {
    /// The Macro thread it was made from.
    pub thread: Uuid,
    /// The project (initiative) it is in, by id.
    pub project: Option<String>,
}

/// What a person did to a message they received.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Act {
    /// Gave it their label, by name.
    Label(String),
    /// Archived it without replying, forwarding or making a task.
    Archive,
    /// Replied in its thread.
    Reply,
    /// Forwarded it to this address.
    Forward(String),
    /// Made a task of it.
    Task,
}

impl Act {
    /// Its name on spans and in the bench.
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Label(_) => "label",
            Self::Archive => "archive",
            Self::Reply => "reply",
            Self::Forward(_) => "forward",
            Self::Task => "task",
        }
    }
}

/// A message the person received, and what they did to it.
#[derive(Debug, Clone, PartialEq)]
pub struct Observed {
    pub from: Sender,
    pub subject: String,
    pub at: DateTime<Utc>,
    pub macro_thread: Option<Uuid>,
    pub acts: BTreeSet<Act>,
    /// The project of the task made of it, when it is in one.
    pub task_project: Option<String>,
}

/// A person's month of mail as [`observe`] reads it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Month {
    /// Each message they received, and what they did to it.
    pub observed: Vec<Observed>,
    /// Their own organizations' domains.
    pub own_domains: HashSet<String>,
    /// The days the mail reaches back, at most [`MONTH_DAYS`]: fewer when
    /// the read stopped at its message cap, or the mailbox is younger.
    pub days: u16,
}

impl Month {
    /// The mail received before `at` and from `at` on, as the bench splits a
    /// month to draw rules from one part and score them on the other.
    pub fn split(&self, at: DateTime<Utc>) -> (Self, Self) {
        let (before, after) = self
            .observed
            .iter()
            .cloned()
            .partition(|message| message.at < at);
        (
            Self {
                observed: before,
                own_domains: self.own_domains.clone(),
                days: self.days,
            },
            Self {
                observed: after,
                own_domains: self.own_domains.clone(),
                days: self.days,
            },
        )
    }
}

/// A sender a rule acts on: one address, or every address of an
/// organization's domain.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum SenderKey {
    Address(String),
    Domain(String),
}

impl SenderKey {
    /// Whether mail from `address` is this sender's, as the routine's code
    /// decides it: the address itself, or any address at the domain or a
    /// subdomain of it.
    pub fn matches(&self, address: &str) -> bool {
        let address = address.trim().to_lowercase();
        match self {
            Self::Address(own) => *own == address,
            Self::Domain(domain) => domain_of(&address).is_some_and(|of| {
                of == domain
                    || of
                        .strip_suffix(domain.as_str())
                        .is_some_and(|sub| sub.ends_with('.'))
            }),
        }
    }

    /// How the routine's `senders` knob writes it.
    pub fn as_knob(&self) -> &str {
        match self {
            Self::Address(address) => address,
            Self::Domain(domain) => domain,
        }
    }
}

/// How sure a rule must be to be suggested.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MineLimits {
    /// The least share, 0 to 1, of the mail a rule fires on that the person
    /// treated the way it would.
    pub agreement: f64,
    /// The fewest times a rule must have fired over the month.
    pub min_fires: u32,
}

impl Default for MineLimits {
    fn default() -> Self {
        Self {
            agreement: 0.8,
            min_fires: 5,
        }
    }
}

/// A routine drawn from the person's month of mail.
#[derive(Debug, Clone, PartialEq)]
pub struct MinedRule {
    pub act: Act,
    /// Its senders, most agreed first, with the name the person sees.
    pub senders: Vec<(SenderKey, String)>,
    /// For a label rule: the labeled mail was nearly always archived too, so
    /// the routine skips the inbox.
    pub skip_inbox: bool,
    /// For a task rule: the project nearly every such task is in.
    pub project: Option<String>,
    /// What it would have done over the month.
    pub replay: Replay,
}

impl MinedRule {
    /// Whether it fires on mail from `address`.
    pub fn fires_on(&self, address: &str) -> bool {
        self.senders.iter().any(|(key, _)| key.matches(address))
    }
}

/// What drawing routines from one person's month of mail read and kept.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Mined {
    /// Messages read, received and sent.
    pub messages: usize,
    /// Tasks they made from email.
    pub tasks: usize,
    /// The days the mail reached back.
    pub days: u16,
    /// Rules that agreed with them often enough.
    pub rules: usize,
    /// Of those, the ones kept as suggestions: not suggested before, and
    /// passing saving's checks.
    pub kept: usize,
}

/// A rule replayed over a month of mail.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Replay {
    /// Messages it would have fired on.
    pub fires: u32,
    /// Of those, the ones the person treated the way it would.
    pub agreed: u32,
    /// The days of mail it was replayed over.
    pub days: u16,
    /// The newest messages it agreed on, newest first.
    pub examples: Vec<ReplayExample>,
}

impl Replay {
    /// The share of its fires that agreed, 0 when it never fired.
    pub fn agreement(&self) -> f64 {
        if self.fires == 0 {
            0.0
        } else {
            f64::from(self.agreed) / f64::from(self.fires)
        }
    }
}

/// One message a rule would have acted on as the person did.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ReplayExample {
    pub subject: String,
    /// The sender's name, or their address when the mail gives none.
    pub from: String,
    pub at: DateTime<Utc>,
    /// Macro's thread, to open it.
    #[schema(value_type = Option<String>, format = Uuid)]
    pub thread: Option<Uuid>,
}

/// A message the owner sent in a thread: when, and its recipients when it
/// was a forward.
type SentInThread<'a> = (DateTime<Utc>, Option<&'a [String]>);

/// A thread in one of the owner's inboxes: the inbox, then the thread.
type ThreadKey<'a> = (&'a str, &'a str);

/// A message the owner received in a thread: its index and when it came.
type ReceivedInThread = (usize, DateTime<Utc>);

/// What the person did to each message they received over the month, from
/// their mail and the tasks they made of it. Mail they sent, drafts, spam,
/// trash and mail younger than [`SETTLE`] are left out; so is mail with no
/// sender or date.
pub fn observe(messages: &[MailboxMessage], tasks: &[EmailTask], now: DateTime<Utc>) -> Month {
    let own: HashSet<String> = messages
        .iter()
        .map(|message| message.inbox.trim().to_lowercase())
        .collect();
    let task_projects: HashMap<Uuid, Option<&str>> = tasks
        .iter()
        .map(|task| (task.thread, task.project.as_deref()))
        .collect();
    let sent_by_owner = |message: &MailboxMessage| {
        has(message, labels::SENT)
            || message
                .from
                .as_ref()
                .is_some_and(|from| own.contains(&from.address.trim().to_lowercase()))
    };
    // What the owner sent, by thread: when, and whether it was a forward and
    // to whom.
    let mut sent: HashMap<ThreadKey<'_>, Vec<SentInThread<'_>>> = HashMap::new();
    for message in messages.iter().filter(|message| sent_by_owner(message)) {
        let (Some(thread), Some(at)) = (message.thread.as_deref(), message.at) else {
            continue;
        };
        let forward = is_forward(message.subject.as_deref()).then_some(message.to.as_slice());
        sent.entry((message.inbox.as_str(), thread))
            .or_default()
            .push((at, forward));
    }

    let received = |message: &MailboxMessage| {
        !sent_by_owner(message)
            && ![labels::DRAFT, labels::SPAM, labels::TRASH]
                .iter()
                .any(|label| has(message, label))
    };
    // A reply or forward answers the newest message received in its thread
    // before it, and only that one: one forward late in a long thread is one
    // act, not one for each message above it.
    let mut received_in: HashMap<ThreadKey<'_>, Vec<ReceivedInThread>> = HashMap::new();
    for (index, message) in messages.iter().enumerate() {
        if let (true, Some(thread), Some(at)) =
            (received(message), message.thread.as_deref(), message.at)
        {
            received_in
                .entry((message.inbox.as_str(), thread))
                .or_default()
                .push((index, at));
        }
    }
    let mut answered: HashMap<usize, Vec<Option<&[String]>>> = HashMap::new();
    for (key, sends) in &sent {
        let Some(received) = received_in.get(key) else {
            continue;
        };
        for (sent_at, forward) in sends {
            if let Some((index, _)) = received
                .iter()
                .filter(|(_, at)| at < sent_at)
                .max_by_key(|(_, at)| *at)
            {
                answered.entry(*index).or_default().push(*forward);
            }
        }
    }

    let observed = messages
        .iter()
        .enumerate()
        .filter(|(_, message)| received(message))
        .filter_map(|(index, message)| {
            let from = message
                .from
                .clone()
                .filter(|from| from.address.contains('@'))?;
            let at = message.at.filter(|at| *at <= now - SETTLE)?;
            let mut acts = BTreeSet::new();
            for label in message.labels.iter().filter(|label| is_user_label(label)) {
                acts.insert(Act::Label(label.trim().to_owned()));
            }
            for forward in answered.get(&index).into_iter().flatten() {
                match forward {
                    Some(to) => {
                        for address in *to {
                            let address = address.trim().to_lowercase();
                            if address.contains('@') && !own.contains(&address) {
                                acts.insert(Act::Forward(address));
                            }
                        }
                    }
                    None => {
                        acts.insert(Act::Reply);
                    }
                }
            }
            let task = message
                .macro_thread
                .and_then(|thread| task_projects.get(&thread).copied());
            if task.is_some() {
                acts.insert(Act::Task);
            }
            let acted = acts
                .iter()
                .any(|act| matches!(act, Act::Reply | Act::Forward(_) | Act::Task));
            // Out of the inbox with nothing done reads as archived, but
            // only for mail whose Macro thread is known: without it, a task
            // made from the thread can't be seen.
            if !has(message, labels::INBOX) && !acted && message.macro_thread.is_some() {
                acts.insert(Act::Archive);
            }
            Some(Observed {
                from: Sender {
                    name: from.name.filter(|name| !name.trim().is_empty()),
                    address: from.address.trim().to_lowercase(),
                },
                subject: message.subject.clone().unwrap_or_default(),
                at,
                macro_thread: message.macro_thread,
                acts,
                task_project: task.flatten().map(str::to_owned),
            })
        })
        .collect();
    let oldest = messages.iter().filter_map(|message| message.at).min();
    let days = oldest.map_or(MONTH_DAYS, |oldest| {
        let hours = (now - oldest).num_hours().max(1);
        u16::try_from((hours + 23) / 24).map_or(MONTH_DAYS, |days| days.min(MONTH_DAYS))
    });
    Month {
        observed,
        days,
        own_domains: own
            .iter()
            .filter_map(|address| organization(address))
            .map(str::to_owned)
            .collect(),
    }
}

/// The rules the person's month of mail supports, best first, each kind of
/// act in turn: for each act,
/// the senders whose mail got it at least [`MineLimits::agreement`] of the
/// time, as one rule replayed over the month, kept when it agrees and fires
/// enough. The person's own organization is never a sender acted on as a
/// whole: its people are named one by one.
pub fn mine(month: &Month, limits: &MineLimits) -> Vec<MinedRule> {
    let observed = month.observed.as_slice();
    let acts: BTreeSet<&Act> = observed.iter().flat_map(|message| &message.acts).collect();
    let mut rules: Vec<MinedRule> = acts
        .into_iter()
        .filter_map(|act| rule_for(act, month, limits))
        .collect();

    // A label rule that also skips the inbox already archives its senders'
    // mail: the archive rule leaves them to it.
    let skipping: Vec<SenderKey> = rules
        .iter()
        .filter(|rule| rule.skip_inbox)
        .flat_map(|rule| rule.senders.iter().map(|(key, _)| key.clone()))
        .collect();
    if !skipping.is_empty() {
        rules = rules
            .into_iter()
            .filter_map(|rule| {
                if rule.act != Act::Archive {
                    return Some(rule);
                }
                let senders: Vec<_> = rule
                    .senders
                    .into_iter()
                    .filter(|(key, _)| !skipping.contains(key))
                    .collect();
                with_senders(Act::Archive, senders, month, limits)
            })
            .collect();
    }

    rules.sort_by(|a, b| {
        b.replay
            .agreed
            .cmp(&a.replay.agreed)
            .then_with(|| a.act.cmp(&b.act))
    });
    // Each kind of act takes its turn, best first, so a person's many labels
    // don't crowd out the mail they answer or forward.
    let mut turns: HashMap<&'static str, usize> = HashMap::new();
    let mut ranked: Vec<(usize, MinedRule)> = rules
        .into_iter()
        .map(|rule| {
            let turn = turns.entry(rule.act.kind()).or_default();
            *turn += 1;
            (*turn, rule)
        })
        .collect();
    ranked.sort_by_key(|(turn, _)| *turn);
    ranked
        .into_iter()
        .map(|(_, rule)| rule)
        .take(MAX_RULES)
        .collect()
}

/// Replays `rule`'s act and senders over `observed`, as the bench scores a
/// rule drawn from earlier mail on later mail.
pub fn replay(rule: &MinedRule, month: &Month) -> Replay {
    let keys: Vec<SenderKey> = rule.senders.iter().map(|(key, _)| key.clone()).collect();
    replay_keys(&rule.act, &keys, month)
}

/// The one rule for `act`, if its senders support one.
fn rule_for(act: &Act, month: &Month, limits: &MineLimits) -> Option<MinedRule> {
    let observed = month.observed.as_slice();
    let mut by_address: BTreeMap<&str, (u32, u32)> = BTreeMap::new();
    let mut by_domain: BTreeMap<&str, (u32, u32, BTreeSet<&str>)> = BTreeMap::new();
    for message in observed {
        let agreed = u32::from(message.acts.contains(act));
        let address = by_address.entry(message.from.address.as_str()).or_default();
        address.0 += 1;
        address.1 += agreed;
        if let Some(domain) = organization(&message.from.address)
            .filter(|domain| !month.own_domains.contains(*domain))
        {
            let domain = by_domain.entry(domain).or_default();
            domain.0 += 1;
            domain.1 += agreed;
            domain.2.insert(message.from.address.as_str());
        }
    }
    let agrees = |fires: u32, agreed: u32| {
        agreed > 0 && f64::from(agreed) >= limits.agreement * f64::from(fires)
    };
    let mut keys: Vec<(SenderKey, u32)> = by_domain
        .iter()
        .filter(|(_, (fires, agreed, senders))| {
            senders.len() >= 2 && *fires >= 3 && agrees(*fires, *agreed)
        })
        .map(|(domain, (_, agreed, _))| (SenderKey::Domain((*domain).to_owned()), *agreed))
        .collect();
    let domains: Vec<SenderKey> = keys.iter().map(|(key, _)| key.clone()).collect();
    keys.extend(
        by_address
            .iter()
            .filter(|(address, (fires, agreed))| {
                *fires >= 2
                    && agrees(*fires, *agreed)
                    && !domains.iter().any(|domain| domain.matches(address))
            })
            .map(|(address, (_, agreed))| (SenderKey::Address((*address).to_owned()), *agreed)),
    );
    keys.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    keys.truncate(MAX_SENDERS);
    let senders = keys
        .into_iter()
        .map(|(key, _)| {
            let name = shown_name(&key, observed);
            (key, name)
        })
        .collect();
    with_senders(act.clone(), senders, month, limits)
}

/// The rule for `act` on `senders`, replayed and kept only when it agrees
/// and fires enough.
fn with_senders(
    act: Act,
    senders: Vec<(SenderKey, String)>,
    month: &Month,
    limits: &MineLimits,
) -> Option<MinedRule> {
    let observed = month.observed.as_slice();
    if senders.is_empty() {
        return None;
    }
    let keys: Vec<SenderKey> = senders.iter().map(|(key, _)| key.clone()).collect();
    let replay = replay_keys(&act, &keys, month);
    if replay.fires < limits.min_fires || replay.agreement() < limits.agreement {
        return None;
    }
    let fired = || {
        observed
            .iter()
            .filter(|message| keys.iter().any(|key| key.matches(&message.from.address)))
    };
    let skip_inbox = matches!(act, Act::Label(_)) && {
        let archived = fired()
            .filter(|message| message.acts.contains(&Act::Archive))
            .count();
        archived as f64 >= limits.agreement * f64::from(replay.fires)
    };
    let project = if act == Act::Task {
        let mut projects: HashMap<&str, u32> = HashMap::new();
        for project in fired().filter_map(|message| message.task_project.as_deref()) {
            *projects.entry(project).or_default() += 1;
        }
        projects
            .into_iter()
            .max_by(|a, b| a.1.cmp(&b.1).then_with(|| b.0.cmp(a.0)))
            .filter(|(_, count)| f64::from(*count) >= limits.agreement * f64::from(replay.agreed))
            .map(|(project, _)| project.to_owned())
    } else {
        None
    };
    Some(MinedRule {
        act,
        senders,
        skip_inbox,
        project,
        replay,
    })
}

fn replay_keys(act: &Act, keys: &[SenderKey], month: &Month) -> Replay {
    let mut fired: Vec<&Observed> = month
        .observed
        .iter()
        .filter(|message| keys.iter().any(|key| key.matches(&message.from.address)))
        .collect();
    fired.sort_by(|a, b| b.at.cmp(&a.at));
    let agreed: Vec<&&Observed> = fired
        .iter()
        .filter(|message| message.acts.contains(act))
        .collect();
    Replay {
        fires: u32::try_from(fired.len()).unwrap_or(u32::MAX),
        agreed: u32::try_from(agreed.len()).unwrap_or(u32::MAX),
        days: month.days,
        examples: agreed
            .into_iter()
            .take(EXAMPLES)
            .map(|message| ReplayExample {
                subject: message.subject.chars().take(140).collect(),
                from: message
                    .from
                    .name
                    .clone()
                    .unwrap_or_else(|| message.from.address.clone()),
                at: message.at,
                thread: message.macro_thread,
            })
            .collect(),
    }
}

/// The name the person knows a sender by: the name their mail most often
/// gives, else the domain or the address's name part.
fn shown_name(key: &SenderKey, observed: &[Observed]) -> String {
    let mut names: BTreeMap<&str, u32> = BTreeMap::new();
    for message in observed
        .iter()
        .filter(|message| key.matches(&message.from.address))
    {
        if let Some(name) = message.from.name.as_deref() {
            *names.entry(name.trim()).or_default() += 1;
        }
    }
    match key {
        SenderKey::Domain(domain) => domain.clone(),
        SenderKey::Address(address) => names
            .into_iter()
            .max_by(|a, b| a.1.cmp(&b.1).then_with(|| b.0.cmp(a.0)))
            .map(|(name, _)| name.to_owned())
            .unwrap_or_else(|| {
                address
                    .split_once('@')
                    .map_or(address.as_str(), |(name, _)| name)
                    .to_owned()
            }),
    }
}

/// The organization an address belongs to, when its domain names one.
fn organization(address: &str) -> Option<&str> {
    domain_of(address).filter(|domain| !PUBLIC_DOMAINS.contains(domain))
}

fn domain_of(address: &str) -> Option<&str> {
    address
        .rsplit_once('@')
        .map(|(_, domain)| domain)
        .filter(|domain| domain.contains('.'))
}

fn has(message: &MailboxMessage, label: &str) -> bool {
    message.labels.iter().any(|own| own == label)
}

/// A label the person gave, not one saying where the message is or a
/// provider's category.
fn is_user_label(label: &str) -> bool {
    let label = label.trim();
    !label.is_empty()
        && !SYSTEM_LABELS.contains(&label)
        && !label.starts_with("CATEGORY_")
        && !label.starts_with("Label_")
}

/// Whether a subject is a forward's.
fn is_forward(subject: Option<&str>) -> bool {
    let subject = subject.unwrap_or_default().trim_start().to_lowercase();
    ["fwd:", "fw:", "fwd :", "tr:", "wg:"]
        .iter()
        .any(|prefix| subject.starts_with(prefix))
}
