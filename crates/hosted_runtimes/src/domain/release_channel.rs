//! Teammate runtime release channels: which runtime release a group of agent
//! teammates' computers should run, and how the operator rolls it out to them.
//!
//! Channels are data in each environment's database, written by the
//! `release-channel` CLI; none exist until an environment creates one, and
//! nothing rolls without one. A computer follows its own channel
//! (`hosted_runtime.runtime_channel`) or else the default channel. A channel
//! tracks one runtime major, since a new major changes the template contract.
//! Its candidate, set by promotion or by following the newest release of its
//! major, becomes its target only through
//! [`ReleaseChannels::promote_candidate`](crate::domain::ports::ReleaseChannels::promote_candidate).
//!
//! A channel also names a guest image release. Hosts stage only the images
//! channels target or have as candidates, and an image candidate becomes the
//! image target once every admitting host holds it
//! ([`ReleaseChannels::promote_image_candidate`](crate::domain::ports::ReleaseChannels::promote_image_candidate)).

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
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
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
#[derive(Debug, Clone, PartialEq, Eq)]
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
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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
#[derive(Debug, Clone, PartialEq, Eq)]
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
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChannelSettings {
    /// Make the newest release of the channel's major its candidate, and the
    /// newest image release whose baked runtime is of that major its image
    /// candidate.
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
#[derive(Debug, Clone, PartialEq, Eq)]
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
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChannelPause {
    /// When it was paused.
    pub at: DateTime<Utc>,
    /// Why.
    pub reason: PauseReason,
    /// When the operator paged about this pause; `None` until it has.
    pub notified_at: Option<DateTime<Utc>>,
}

/// The last time someone set a channel's image target by hand
/// (`release-channel set-image`): the audit of that write.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageTargetSet {
    /// Who set it, as they named themselves (`--actor`).
    pub by: String,
    /// When.
    pub at: DateTime<Utc>,
}

/// A stored release channel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseChannel {
    /// Its name.
    pub name: ChannelName,
    /// The runtime major it tracks.
    pub major: RuntimeMajor,
    /// The release its computers should run; `None` before the first
    /// promotion.
    pub target: Option<Version>,
    /// The release waiting to become the target; `None` when none is.
    pub candidate: Option<Version>,
    /// The guest image release (`crate::domain::image_release`) its
    /// computers should run; `None` while it names none.
    pub image_target: Option<Version>,
    /// The image release waiting to become the image target, once every
    /// admitting host holds it.
    pub image_candidate: Option<Version>,
    /// Who set the image target by hand, and when; `None` when the target
    /// came from a promotion or no one has set it.
    pub image_target_set: Option<ImageTargetSet>,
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
    /// Not a plain major.minor.patch, which every image release is.
    #[error("{0} is not an image release: images are released as major.minor.patch")]
    ImageVersion(Version),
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

/// Refuse a version no image release can have:
/// [`ReleaseChannelError::ImageVersion`].
pub fn check_image_version<Err>(version: &Version) -> Result<(), ReleaseChannelError<Err>> {
    if version.pre.is_empty() && version.build.is_empty() {
        Ok(())
    } else {
        Err(ReleaseChannelError::ImageVersion(version.clone()))
    }
}

#[cfg(test)]
mod test;
