//! What an account manager's grant lets it reach: the scopes a person grants,
//! and the route catalog that says which scope each SDK request needs.

#![deny(missing_docs)]

mod catalog;
#[cfg(test)]
mod test;

use std::borrow::Cow;
use std::collections::HashMap;
use std::fmt;
use std::sync::LazyLock;

use agent_attribution::scope::{is_parameter, path_forms, segments_match, template_segments};
use serde::{Deserialize, Serialize};

/// One area of the managed account a grant may reach. Each is read and
/// write, except mail, split into reading and sending.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    PartialOrd,
    Ord,
    Serialize,
    Deserialize,
    strum::Display,
    strum::EnumString,
    strum::EnumIter,
    strum::IntoStaticStr,
)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
#[strum(serialize_all = "snake_case")]
pub enum AccountManagerScope {
    /// Reading mail, threads, attachments and contacts, organizing the
    /// mailbox (labels, archive, read state, snooze, trash) and drafting.
    /// Nothing leaves the mailbox.
    MailRead,
    /// Sending mail: send, scheduled send, draft transfer and forwarding an
    /// invitation. Not reading.
    MailSend,
    /// Documents, projects and folders, their comments, files and properties.
    Documents,
    /// Tasks (documents of the task kind), task templates and properties.
    Tasks,
    /// Channels, direct messages, threads, messages and reactions.
    Channels,
    /// Calendar events, including changes guests hear about.
    Calendar,
    /// Databases, their rows and their properties.
    Databases,
}

impl AccountManagerScope {
    /// Every scope, in stored order.
    pub const ALL: [Self; 7] = [
        Self::MailRead,
        Self::MailSend,
        Self::Documents,
        Self::Tasks,
        Self::Channels,
        Self::Calendar,
        Self::Databases,
    ];

    /// Its stored name, e.g. `mail_read`.
    pub fn as_str(self) -> &'static str {
        self.into()
    }

    const fn bit(self) -> u8 {
        1 << (self as u8)
    }
}

/// A set of scopes. Serialized as the array of their names in stored order.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct ScopeSet(u8);

impl ScopeSet {
    /// No scope.
    pub const EMPTY: Self = Self(0);

    /// Every scope: what grants made before scopes existed hold.
    pub const ALL: Self = Self::of(&AccountManagerScope::ALL);

    /// What a request that names no scopes asks for: everything but sending
    /// mail.
    pub const DEFAULT_REQUEST: Self = Self::of(&[
        AccountManagerScope::MailRead,
        AccountManagerScope::Documents,
        AccountManagerScope::Tasks,
        AccountManagerScope::Channels,
        AccountManagerScope::Calendar,
        AccountManagerScope::Databases,
    ]);

    /// The set of `scopes`.
    pub const fn of(scopes: &[AccountManagerScope]) -> Self {
        let mut bits = 0;
        let mut index = 0;
        while index < scopes.len() {
            bits |= scopes[index].bit();
            index += 1;
        }
        Self(bits)
    }

    /// Whether the set holds `scope`.
    pub const fn contains(self, scope: AccountManagerScope) -> bool {
        self.0 & scope.bit() != 0
    }

    /// Whether the set holds no scope.
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// The scopes in both sets.
    pub const fn intersection(self, other: Self) -> Self {
        Self(self.0 & other.0)
    }

    /// The scopes in either set.
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// The scopes, in stored order.
    pub fn iter(self) -> impl Iterator<Item = AccountManagerScope> {
        AccountManagerScope::ALL
            .into_iter()
            .filter(move |scope| self.contains(*scope))
    }

    /// The stored names, in stored order.
    pub fn names(self) -> Vec<&'static str> {
        self.iter().map(AccountManagerScope::as_str).collect()
    }

    /// The set named by stored names, dropping names this build doesn't
    /// know: a rollback never widens a grant.
    pub fn from_names_lossy<I, S>(names: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        names
            .into_iter()
            .filter_map(|name| name.as_ref().parse::<AccountManagerScope>().ok())
            .collect()
    }
}

impl FromIterator<AccountManagerScope> for ScopeSet {
    fn from_iter<T: IntoIterator<Item = AccountManagerScope>>(iter: T) -> Self {
        Self(iter.into_iter().fold(0, |bits, scope| bits | scope.bit()))
    }
}

impl fmt::Debug for ScopeSet {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_set().entries(self.names()).finish()
    }
}

/// The names joined by commas, e.g. `documents,tasks`, as the refusal header
/// carries them.
impl fmt::Display for ScopeSet {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.names().join(","))
    }
}

impl Serialize for ScopeSet {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(self.iter())
    }
}

/// Strict: an unknown name is an error, so a caller learns it misspelled one.
impl<'de> Deserialize<'de> for ScopeSet {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Ok(Vec::<AccountManagerScope>::deserialize(deserializer)?
            .into_iter()
            .collect())
    }
}

/// What a request needs from a manager's grant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Requirement {
    /// Every grant: reading the account's own profile and other people's
    /// names, without which the SDK can't work.
    Base,
    /// Any one of these scopes.
    AnyOf(ScopeSet),
    /// No grant: managers are refused.
    Never,
}

impl Requirement {
    const fn any(scopes: &[AccountManagerScope]) -> Self {
        Self::AnyOf(ScopeSet::of(scopes))
    }

    /// Whether a grant holding `scopes` meets the requirement, and if not why.
    pub fn check(self, scopes: ScopeSet) -> Result<(), ScopeRefusal> {
        match self {
            Self::Base => Ok(()),
            Self::AnyOf(needed) if !needed.intersection(scopes).is_empty() => Ok(()),
            Self::AnyOf(needed) if needed.is_empty() => Err(ScopeRefusal::NotForManagers),
            Self::AnyOf(needed) => Err(ScopeRefusal::Needs(needed)),
            Self::Never => Err(ScopeRefusal::NotForManagers),
        }
    }
}

/// Why a manager's grant doesn't reach a request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScopeRefusal {
    /// The grant needs one of these scopes, which the person may add.
    Needs(ScopeSet),
    /// No scope reaches this request: managers can't make it.
    NotForManagers,
}

/// What a manager hears on a request no grant reaches ([`ScopeRefusal::NotForManagers`]).
pub const NOT_FOR_MANAGERS: &str = "An account manager can't make this request.";

impl fmt::Display for ScopeRefusal {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Needs(scopes) => write!(
                formatter,
                "This account manager's access doesn't include {}. The person can add it in Settings, Account Managers, or the agent can ask for it with a new request.",
                scopes.names().join(" or ")
            ),
            Self::NotForManagers => formatter.write_str(NOT_FOR_MANAGERS),
        }
    }
}

/// One catalog entry's template, split for matching.
struct Entry {
    segments: Vec<&'static str>,
    requirement: Requirement,
}

/// The catalog by method and segment count, built once.
static INDEX: LazyLock<HashMap<(&'static str, usize), Vec<Entry>>> = LazyLock::new(|| {
    let mut index: HashMap<(&'static str, usize), Vec<Entry>> = HashMap::new();
    for (method, template, requirement) in catalog::CATALOG {
        let Some(segments) = template_segments(template) else {
            continue;
        };
        index
            .entry((method, segments.len()))
            .or_default()
            .push(Entry {
                segments,
                requirement: *requirement,
            });
    }
    index
});

/// Whether `left` is the more specific template: at the first segment where
/// they differ, a literal beats a parameter, as routers choose.
fn more_specific(left: &[&str], right: &[&str]) -> bool {
    left.iter()
        .zip(right)
        .find(|(left, right)| is_parameter(left) != is_parameter(right))
        .is_some_and(|(left, _)| !is_parameter(left))
}

/// The requirement of the most specific template matching one form of a path.
fn requirement_of_form(method: &str, form: &[Cow<'_, str>]) -> Option<Requirement> {
    let entries = INDEX.get(&(method, form.len()))?;
    let mut best: Option<&Entry> = None;
    for entry in entries {
        if !segments_match(form, &entry.segments) {
            continue;
        }
        if best.is_none_or(|best| more_specific(&entry.segments, &best.segments)) {
            best = Some(entry);
        }
    }
    best.map(|entry| entry.requirement)
}

/// What a manager's grant needs to make a request with `method` to `path`.
///
/// `path` is matched as [`agent_attribution::scope::matches`] matches it:
/// under at most one service prefix, then at most one API version,
/// percent-decoded. The fullest form that matches an operation decides
/// ([`path_forms`]' order), so `/email/threads/archived` is the email route,
/// not `/threads/{id}` under an `/email` prefix. A path no SDK operation
/// matches is [`Requirement::Never`]. `HEAD` is answered as `GET`.
pub fn requirement(method: &str, path: &str) -> Requirement {
    let method = if method == "HEAD" { "GET" } else { method };
    path_forms(path)
        .iter()
        .find_map(|form| requirement_of_form(method, form))
        .unwrap_or(Requirement::Never)
}

/// Every catalog entry as `(method, path template, requirement)`, for the
/// tests that hold it to the SDK's operation catalog.
pub fn catalog() -> &'static [(&'static str, &'static str, Requirement)] {
    catalog::CATALOG
}
