//! Teammate runtime release channels: which runtime release a group of agent
//! teammates' computers should run, and how the operator rolls it out to them.
//!
//! Channels are data in each environment's database, written by an
//! operator through agent_harness_service's internal routes
//! ([`crate::domain::channel_admin`]); none exist until an environment creates one, and
//! nothing rolls without one. A computer follows its own channel
//! (`hosted_runtime.runtime_channel`) or else the default channel. A channel
//! tracks one runtime major, since a new major changes the template contract.
//! Its candidate, set by an operator, becomes its target only through
//! [`ReleaseChannels::promote_candidate`](crate::domain::ports::ReleaseChannels::promote_candidate).

use std::fmt;
use std::num::NonZeroU32;
use std::str::FromStr;

use chrono::{DateTime, Utc};
use semver::Version;

use crate::domain::ids::ComputerId;

/// The longest channel name, as the database checks it.
pub const MAX_CHANNEL_NAME_LEN: usize = 63;

/// The longest pause reason, as the database checks it.
pub const MAX_PAUSE_REASON_LEN: usize = 500;

/// A channel's name: a lowercase slug of letters, digits and dashes that
/// starts with a letter or digit.
#[derive(
    Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
#[serde(try_from = "String", into = "String")]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema), schema(value_type = String))]
pub struct ChannelName(String);

impl ChannelName {
    /// Check `name`'s shape.
    pub fn try_new(name: impl Into<String>) -> Result<Self, InvalidReleaseChannel> {
        let name = name.into();
        let starts_well = name
            .bytes()
            .next()
            .is_some_and(|first| first.is_ascii_lowercase() || first.is_ascii_digit());
        let only_slug_bytes = name
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-');
        if !starts_well || !only_slug_bytes || name.len() > MAX_CHANNEL_NAME_LEN {
            return Err(InvalidReleaseChannel::Name(name));
        }
        Ok(Self(name))
    }

    /// The name as stored.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for ChannelName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl FromStr for ChannelName {
    type Err = InvalidReleaseChannel;

    fn from_str(name: &str) -> Result<Self, Self::Err> {
        Self::try_new(name)
    }
}

/// The runtime major a channel tracks; at most `i16::MAX`, as stored.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
#[serde(try_from = "u64", into = "u16")]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema), schema(value_type = u16))]
pub struct RuntimeMajor(u16);

impl RuntimeMajor {
    /// Check that `major` fits the column.
    pub fn try_new(major: u64) -> Result<Self, InvalidReleaseChannel> {
        u16::try_from(major)
            .ok()
            .filter(|major| i16::try_from(*major).is_ok())
            .map(Self)
            .ok_or(InvalidReleaseChannel::Major(major))
    }

    /// The major number.
    pub fn get(self) -> u16 {
        self.0
    }

    /// Whether `version` is a release of this major.
    pub fn includes(self, version: &Version) -> bool {
        version.major == u64::from(self.0)
    }
}

impl fmt::Display for RuntimeMajor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl FromStr for RuntimeMajor {
    type Err = InvalidReleaseChannel;

    fn from_str(major: &str) -> Result<Self, Self::Err> {
        let parsed = major
            .parse()
            .map_err(|_| InvalidReleaseChannel::MajorText(major.to_owned()))?;
        Self::try_new(parsed)
    }
}

/// How a channel's computers are split into batches: the cumulative percent
/// of them updated by the end of each batch. Strictly increasing, each
/// 1..=100, ending at 100.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(try_from = "Vec<u8>", into = "Vec<u8>")]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema), schema(value_type = Vec<u8>))]
pub struct BatchPlan(Vec<u8>);

impl BatchPlan {
    /// Every computer at once.
    pub fn all_at_once() -> Self {
        Self(vec![100])
    }

    /// Check `percents`.
    pub fn try_new(percents: Vec<u8>) -> Result<Self, InvalidReleaseChannel> {
        let Some(&last) = percents.last() else {
            return Err(InvalidReleaseChannel::Batches(BatchPlanError::Empty));
        };
        if let Some(&percent) = percents
            .iter()
            .find(|percent| !(1..=100).contains(*percent))
        {
            return Err(InvalidReleaseChannel::Batches(BatchPlanError::OutOfRange(
                percent,
            )));
        }
        if percents.windows(2).any(|pair| pair[0] >= pair[1]) {
            return Err(InvalidReleaseChannel::Batches(
                BatchPlanError::NotIncreasing,
            ));
        }
        if last != 100 {
            return Err(InvalidReleaseChannel::Batches(BatchPlanError::NotAll(last)));
        }
        Ok(Self(percents))
    }

    /// The cumulative percents.
    pub fn percents(&self) -> &[u8] {
        &self.0
    }

    /// How many of `computers` each batch updates. A batch's end is the
    /// ceiling of its percent of `computers`, and at least one more than the
    /// previous batch's, so no batch is empty; once every computer is
    /// counted, the remaining batches are dropped, so a small channel gets
    /// fewer batches than the plan has (none for no computers).
    pub fn batch_sizes(&self, computers: usize) -> Vec<usize> {
        let mut sizes = Vec::with_capacity(self.0.len());
        let mut done = 0;
        for &percent in &self.0 {
            if done == computers {
                break;
            }
            let share = (computers * usize::from(percent)).div_ceil(100);
            let end = share.max(done + 1).min(computers);
            sizes.push(end - done);
            done = end;
        }
        sizes
    }
}

impl Default for BatchPlan {
    fn default() -> Self {
        Self::all_at_once()
    }
}

impl fmt::Display for BatchPlan {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let percents: Vec<String> = self.0.iter().map(u8::to_string).collect();
        f.write_str(&percents.join(","))
    }
}

impl FromStr for BatchPlan {
    type Err = InvalidReleaseChannel;

    /// Comma-separated percents, such as `1,10,50,100`.
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let percents = text
            .split(',')
            .map(|percent| {
                percent.trim().parse().map_err(|_| {
                    InvalidReleaseChannel::Batches(BatchPlanError::NotAPercent(percent.to_owned()))
                })
            })
            .collect::<Result<Vec<u8>, _>>()?;
        Self::try_new(percents)
    }
}

/// The longest a computer may be unavailable during an update before the
/// operator counts it as failed, in milliseconds; at most `i32::MAX`, as
/// stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(try_from = "u32", into = "u32")]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema), schema(value_type = u32))]
pub struct MaxUnavailableMs(NonZeroU32);

impl MaxUnavailableMs {
    /// Check that `milliseconds` is positive and fits the column.
    pub fn try_new(milliseconds: u32) -> Result<Self, InvalidReleaseChannel> {
        NonZeroU32::new(milliseconds)
            .filter(|_| i32::try_from(milliseconds).is_ok())
            .map(Self)
            .ok_or(InvalidReleaseChannel::MaxUnavailable(milliseconds))
    }

    /// The limit in milliseconds.
    pub fn get(self) -> u32 {
        self.0.get()
    }
}

impl fmt::Display for MaxUnavailableMs {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl FromStr for MaxUnavailableMs {
    type Err = InvalidReleaseChannel;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let milliseconds = text
            .parse()
            .map_err(|_| InvalidReleaseChannel::MaxUnavailableText(text.to_owned()))?;
        Self::try_new(milliseconds)
    }
}

/// Why a channel was paused, for whoever unpauses it: not blank, at most
/// [`MAX_PAUSE_REASON_LEN`] characters.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(try_from = "String", into = "String")]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema), schema(value_type = String))]
pub struct PauseReason(String);

impl PauseReason {
    /// Check `reason`.
    pub fn try_new(reason: impl Into<String>) -> Result<Self, InvalidReleaseChannel> {
        let reason = reason.into();
        if reason.trim().is_empty() || reason.chars().count() > MAX_PAUSE_REASON_LEN {
            return Err(InvalidReleaseChannel::PauseReason);
        }
        Ok(Self(reason))
    }

    /// The reason as stored.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for PauseReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl FromStr for PauseReason {
    type Err = InvalidReleaseChannel;

    fn from_str(reason: &str) -> Result<Self, Self::Err> {
        Self::try_new(reason)
    }
}

/// How the operator rolls a channel's target out; an operator edits these.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub struct ChannelSettings {
    /// Follow the newest release of the channel's major: the rollout pass
    /// makes it the candidate once it is newer than what the channel rolls.
    pub follow_newest: bool,
    /// How the channel's computers are split into batches.
    pub batches: BatchPlan,
    /// Pause the channel when an update rolls back.
    pub pause_on_rollback: bool,
    /// The longest one computer may be unavailable; `None` sets no limit.
    pub max_unavailable: Option<MaxUnavailableMs>,
    /// Computers without a channel of their own follow this one. At most one
    /// channel is the default.
    pub is_default: bool,
}

impl Default for ChannelSettings {
    /// The database's defaults: promoted releases only, all at once, pausing
    /// on rollback, no downtime limit, not the default.
    fn default() -> Self {
        Self {
            follow_newest: false,
            batches: BatchPlan::all_at_once(),
            pause_on_rollback: true,
            max_unavailable: None,
            is_default: false,
        }
    }
}

/// A channel to create.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub struct NewReleaseChannel {
    /// Its name.
    pub name: ChannelName,
    /// The runtime major it tracks, fixed for its life: computers move to
    /// another channel for another major.
    pub major: RuntimeMajor,
    /// How it rolls out.
    pub settings: ChannelSettings,
}

/// A paused channel: the operator starts no update on it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub struct ChannelPause {
    /// When it was paused.
    pub at: DateTime<Utc>,
    /// Why.
    pub reason: PauseReason,
    /// When the operator paged about this pause; `None` until it has.
    pub notified_at: Option<DateTime<Utc>>,
}

/// A stored release channel.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub struct ReleaseChannel {
    /// Its name.
    pub name: ChannelName,
    /// The runtime major it tracks.
    pub major: RuntimeMajor,
    /// The release its computers should run; `None` before the first
    /// promotion.
    #[cfg_attr(feature = "schema", schema(value_type = Option<String>))]
    pub target: Option<Version>,
    /// The release waiting to become the target; `None` when none is.
    #[cfg_attr(feature = "schema", schema(value_type = Option<String>))]
    pub candidate: Option<Version>,
    /// How it rolls out.
    pub settings: ChannelSettings,
    /// Set while it is paused.
    pub pause: Option<ChannelPause>,
    /// When it was last unpaused: what it paused for before is not a reason
    /// to pause again.
    pub resumed_at: Option<DateTime<Utc>>,
    /// When the target was last set (its creation before any).
    pub set_at: DateTime<Utc>,
    /// When anything about it last changed.
    pub updated_at: DateTime<Utc>,
}

/// A value that is not a valid part of a channel.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum InvalidReleaseChannel {
    /// Not a lowercase slug of at most [`MAX_CHANNEL_NAME_LEN`] bytes.
    #[error(
        "{0:?} is not a channel name: lowercase letters, digits and dashes, starting with a letter or digit, at most 63"
    )]
    Name(String),
    /// Larger than the column holds.
    #[error("major {0} is larger than {max}", max = i16::MAX)]
    Major(u64),
    /// Not a number.
    #[error("{0:?} is not a major version number")]
    MajorText(String),
    /// Not a batch plan.
    #[error(transparent)]
    Batches(BatchPlanError),
    /// Zero, or larger than the column holds.
    #[error("{0} is not a downtime limit: between 1 and {max} ms", max = i32::MAX)]
    MaxUnavailable(u32),
    /// Not a number.
    #[error("{0:?} is not a number of milliseconds")]
    MaxUnavailableText(String),
    /// Blank or too long.
    #[error("a pause reason is not blank and at most 500 characters")]
    PauseReason,
}

/// Why percents are not a [`BatchPlan`].
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum BatchPlanError {
    /// No batches.
    #[error("a batch plan has at least one batch")]
    Empty,
    /// A percent outside 1..=100.
    #[error("batch percent {0} is not between 1 and 100")]
    OutOfRange(u8),
    /// Not a number from 0 to 255.
    #[error("{0:?} is not a batch percent")]
    NotAPercent(String),
    /// A percent not above the one before it.
    #[error("batch percents must strictly increase")]
    NotIncreasing,
    /// The last batch does not reach every computer.
    #[error("the last batch is {0}%, not 100%")]
    NotAll(u8),
}

/// Why a release channel operation was refused.
#[derive(Debug, thiserror::Error)]
pub enum ReleaseChannelError<Err> {
    /// No channel has the name.
    #[error("no release channel is named {0}")]
    NotFound(ChannelName),
    /// A channel already has the name.
    #[error("a release channel named {0} already exists")]
    Exists(ChannelName),
    /// Another channel is the default.
    #[error("another release channel is already the default")]
    DefaultTaken,
    /// The channel's settings changed after the caller read them, so a write
    /// based on that read would undo the other change.
    #[error("release channel {0} changed since it was read: read it again and retry")]
    Changed(ChannelName),
    /// The version is not a release of the channel's major.
    #[error("{version} is not a release of channel {channel}'s major {major}")]
    WrongMajor {
        /// The channel.
        channel: ChannelName,
        /// Its major.
        major: RuntimeMajor,
        /// The refused version.
        version: Version,
    },
    /// No computer has the id.
    #[error("no computer has id {0}")]
    UnknownComputer(ComputerId),
    /// The version carries build metadata, which no release has: two
    /// versions differing only in it would have the same precedence.
    #[error("{0} carries build metadata, which no runtime release has")]
    BuildMetadata(Version),
    /// Storage failed.
    #[error(transparent)]
    Storage(Err),
}

/// Refuse a version no runtime release can have, before storing or
/// comparing it: [`ReleaseChannelError::BuildMetadata`].
pub fn check_release_version<Err>(version: &Version) -> Result<(), ReleaseChannelError<Err>> {
    if version.build.is_empty() {
        Ok(())
    } else {
        Err(ReleaseChannelError::BuildMetadata(version.clone()))
    }
}

/// Why a version may not become a channel's candidate.
#[derive(Debug, thiserror::Error)]
pub enum PromoteRefusal {
    /// The release catalog has no such release.
    #[error("{0} is not released: the release catalog has no record of it")]
    NotReleased(Version),
    /// The release is of another major than the channel's.
    #[error(
        "{version} is a release of major {release_major}, not of channel {channel}'s major {major}"
    )]
    WrongMajor {
        /// The channel.
        channel: ChannelName,
        /// Its major.
        major: RuntimeMajor,
        /// The refused version.
        version: Version,
        /// The major its release record names.
        release_major: u64,
    },
    /// The catalog could not be read.
    #[error(transparent)]
    Catalog(#[from] crate::domain::runtime_release::RuntimeCatalogError),
}

/// Check that `version` is a release of `channel`'s major in `catalog`,
/// before it is made the channel's candidate: storage cannot see the
/// catalog, so whoever promotes checks here.
pub async fn check_promotable<Catalog: crate::domain::ports::RuntimeReleaseCatalog>(
    catalog: &Catalog,
    channel: &ReleaseChannel,
    version: &Version,
) -> Result<(), PromoteRefusal> {
    let release = catalog
        .get(version)
        .await?
        .ok_or_else(|| PromoteRefusal::NotReleased(version.clone()))?;
    if !channel.major.includes(version) || release.major() != u64::from(channel.major.get()) {
        return Err(PromoteRefusal::WrongMajor {
            channel: channel.name.clone(),
            major: channel.major,
            version: version.clone(),
            release_major: release.major(),
        });
    }
    Ok(())
}

#[cfg(test)]
mod test;

impl TryFrom<String> for ChannelName {
    type Error = InvalidReleaseChannel;

    fn try_from(name: String) -> Result<Self, Self::Error> {
        Self::try_new(name)
    }
}

impl From<ChannelName> for String {
    fn from(name: ChannelName) -> Self {
        name.0
    }
}

impl TryFrom<u64> for RuntimeMajor {
    type Error = InvalidReleaseChannel;

    fn try_from(major: u64) -> Result<Self, Self::Error> {
        Self::try_new(major)
    }
}

impl From<RuntimeMajor> for u16 {
    fn from(major: RuntimeMajor) -> Self {
        major.0
    }
}

impl TryFrom<Vec<u8>> for BatchPlan {
    type Error = InvalidReleaseChannel;

    fn try_from(percents: Vec<u8>) -> Result<Self, Self::Error> {
        Self::try_new(percents)
    }
}

impl From<BatchPlan> for Vec<u8> {
    fn from(plan: BatchPlan) -> Self {
        plan.0
    }
}

impl TryFrom<u32> for MaxUnavailableMs {
    type Error = InvalidReleaseChannel;

    fn try_from(milliseconds: u32) -> Result<Self, Self::Error> {
        Self::try_new(milliseconds)
    }
}

impl From<MaxUnavailableMs> for u32 {
    fn from(limit: MaxUnavailableMs) -> Self {
        limit.get()
    }
}

impl TryFrom<String> for PauseReason {
    type Error = InvalidReleaseChannel;

    fn try_from(reason: String) -> Result<Self, Self::Error> {
        Self::try_new(reason)
    }
}

impl From<PauseReason> for String {
    fn from(reason: PauseReason) -> Self {
        reason.0
    }
}
