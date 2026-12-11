#![deny(missing_docs)]
//! Provider-neutral flag loading and immutable evaluation results.

#[cfg(any(test, feature = "test-utils"))]
pub mod fake;
pub mod polling;

/// Every flag declared in the repository's `feature-flags.json`, one const
/// each (`enable-activity-feed` is [`flags::ENABLE_ACTIVITY_FEED`]), generated at
/// build time. Reading a flag the file doesn't declare doesn't compile.
pub mod flags {
    use super::Flag;
    include!(concat!(env!("OUT_DIR"), "/flags.rs"));
}
#[cfg(test)]
mod test;

use macro_user_id::user_id::MacroUserIdStr;
use rootcause::Report;
use std::{collections::HashMap, fmt, future::Future, num::NonZeroU64, time::Duration};

/// A flag declared in the repository's `feature-flags.json`. The only values
/// are the consts in [`flags`], generated from that file at build time, so a
/// flag read through one is declared.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Flag {
    key: &'static str,
    /// The file's `dev` value: what hosted dev reads when the source doesn't
    /// list the flag.
    dev: Option<bool>,
}

impl Flag {
    /// The flag's key, as PostHog and flagPig name it.
    pub const fn key(self) -> &'static str {
        self.key
    }

    /// The value hosted dev reads when the source doesn't list the flag, if
    /// the file sets one.
    pub const fn dev(self) -> Option<bool> {
        self.dev
    }

    /// A flag the file doesn't declare, for this crate's tests and consumer
    /// fakes only (feature `test-utils`).
    #[cfg(any(test, feature = "test-utils"))]
    pub const fn undeclared(key: &'static str) -> Self {
        Self { key, dev: None }
    }
}

/// A flag's key, for keying a snapshot a fake or test builds.
impl From<Flag> for String {
    fn from(flag: Flag) -> Self {
        flag.key.to_owned()
    }
}

impl fmt::Display for Flag {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.key)
    }
}

/// What a hosted-dev read answers for an unlisted flag with a `dev` value.
static DEV_ON: FlagValue = FlagValue::Boolean(true);
static DEV_OFF: FlagValue = FlagValue::Boolean(false);

/// A successfully evaluated boolean flag or multivariate assignment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FlagValue {
    /// Whether a boolean flag is enabled.
    Boolean(bool),
    /// The assigned variant of an enabled multivariate flag.
    Variant(String),
}

/// Stable results from one completed load for one authenticated user.
///
/// Reads take a [`Flag`], so every key read is declared; they perform no
/// evaluation or network requests. Missing keys are distinct from failed
/// loads: only a successful load produces a snapshot. A key the source didn't
/// list is missing. A snapshot [for hosted dev](Self::in_hosted_dev) answers a
/// missing flag's `dev` value instead.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FlagSnapshot {
    flags: HashMap<String, FlagValue>,
    /// Whether a missing flag reads its `dev` value (hosted dev).
    hosted_dev: bool,
}

impl FlagSnapshot {
    /// Construct a snapshot from successfully evaluated flags, keyed as the
    /// source names them.
    pub fn new(flags: impl IntoIterator<Item = (String, FlagValue)>) -> Self {
        Self {
            flags: flags.into_iter().collect(),
            hosted_dev: false,
        }
    }

    /// This snapshot read as hosted dev (`Environment::Develop`) reads flags:
    /// a flag the source didn't list (PostHog has no such flag) reads its
    /// `dev` value from `feature-flags.json`, if it has one. A flag the source
    /// listed, on or off, reads the source's answer.
    #[must_use]
    pub fn in_hosted_dev(mut self) -> Self {
        self.hosted_dev = true;
        self
    }

    /// How many flags the source answered.
    pub fn len(&self) -> usize {
        self.flags.len()
    }

    /// Whether the source answered no flags.
    pub fn is_empty(&self) -> bool {
        self.flags.is_empty()
    }

    /// Whether a flag is enabled, including any assigned variant.
    /// Disabled and missing keys return `false`.
    pub fn is_enabled(&self, flag: Flag) -> bool {
        matches!(
            self.get(flag),
            Some(FlagValue::Boolean(true) | FlagValue::Variant(_))
        )
    }

    /// Read a flag, preserving the distinction between disabled and missing.
    pub fn get(&self, flag: Flag) -> Option<&FlagValue> {
        if let Some(value) = self.flags.get(flag.key) {
            return Some(value);
        }

        match flag.dev {
            Some(true) if self.hosted_dev => Some(&DEV_ON),
            Some(false) if self.hosted_dev => Some(&DEV_OFF),
            _ => None,
        }
    }

    /// Read a variant; boolean and missing flags return `None`.
    pub fn variant(&self, flag: Flag) -> Option<&str> {
        match self.get(flag) {
            Some(FlagValue::Variant(variant)) => Some(variant),
            _ => None,
        }
    }
}

/// Capability for loading all flags for an authenticated Macro user.
///
/// Implementations use the exact Macro user ID as the distinct ID, without
/// deriving it from email or normalizing it. Failures, including incomplete
/// evaluations, return an error; callers own fallback policy. No reads on the
/// resulting snapshot can trigger further evaluation.
pub trait FeatureFlags: Send + Sync {
    /// Await evaluation once, then use synchronous reads on the returned snapshot.
    fn load(
        &self,
        user_id: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<FlagSnapshot, Report>> + Send;
}

/// Explicit service evaluation identity, independent of authenticated users.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ServiceContext(&'static str);
impl ServiceContext {
    /// Select a documented, stable service distinct ID for global rollout.
    pub const fn new(distinct_id: &'static str) -> Self {
        Self(distinct_id)
    }
    /// The exact service distinct ID sent to the evaluator.
    pub const fn distinct_id(self) -> &'static str {
        self.0
    }
}

/// Load a global service decision through the same strict snapshot contract.
pub trait ServiceFeatureFlags: Send + Sync {
    /// Evaluate the explicit service context without fabricating a user identity.
    fn load_service(
        &self,
        context: ServiceContext,
    ) -> impl Future<Output = Result<FlagSnapshot, Report>> + Send;
}

/// How often polled flags are re-read: one interval for every poller and
/// cache, or each one's own. Unset everywhere but local stacks, which re-read
/// every few seconds so a flag change shows without a restart.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FlagRefresh(Option<Duration>);

impl FlagRefresh {
    /// Every reader re-reads after `secs` seconds.
    pub const fn every(secs: NonZeroU64) -> Self {
        Self(Some(Duration::from_secs(secs.get())))
    }

    /// The interval a reader whose own is `default` uses.
    pub fn or(self, default: Duration) -> Duration {
        self.0.unwrap_or(default)
    }
}
