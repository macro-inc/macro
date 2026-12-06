//! [`ReleaseChannels`] in memory, with the Postgres adapter's rules.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Arc, Mutex};

use chrono::{DateTime, Utc};
use semver::Version;

use super::FakeError;
use crate::domain::ids::{ComputerId, HostId};
use crate::domain::ports::{ChannelResult, ReleaseChannels};
use crate::domain::release_channel::{
    ChannelName, ChannelPause, ChannelSettings, NewReleaseChannel, PauseReason, ReleaseChannel,
    ReleaseChannelError, RuntimeMajor, check_release_version,
};
use crate::domain::release_rollout::ChannelComputer;
use crate::domain::runtime_update::{BundleIdentity, RunningRuntime};

/// A computer's channel and last applied runtime release.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ComputerRuntime {
    pub channel: Option<ChannelName>,
    /// What it runs, when known.
    pub running: Option<RunningRuntime>,
    /// Running and awake.
    pub ready: bool,
    /// Its host, when not one every pass drives.
    pub host: Option<HostId>,
    /// Since when it is held for operator recovery.
    pub held_since: Option<DateTime<Utc>>,
    /// Its guest is running a runtime command.
    pub guest_busy: bool,
    /// Its daemon is disconnected.
    pub daemon_disconnected: bool,
}

/// Channels by name, and the computers that exist.
#[derive(Default)]
pub struct FakeReleaseChannels {
    pub channels: Mutex<BTreeMap<ChannelName, ReleaseChannel>>,
    pub computers: Mutex<HashMap<ComputerId, ComputerRuntime>>,
    /// The channels whose rollout lock is held.
    pub rollout_locks: Arc<Mutex<HashSet<ChannelName>>>,
}

type FakeResult<T> = ChannelResult<T, FakeError>;

impl FakeReleaseChannels {
    /// A computer on the default channel with its image's runtime.
    pub fn add_computer(&self, computer: ComputerId) {
        self.computers
            .lock()
            .unwrap()
            .insert(computer, ComputerRuntime::default());
    }

    /// Change `name` with `change`, which says whether it changed anything.
    fn change(
        &self,
        name: &ChannelName,
        change: impl FnOnce(&mut ReleaseChannel) -> bool,
    ) -> FakeResult<bool> {
        let mut channels = self.channels.lock().unwrap();
        let channel = channels
            .get_mut(name)
            .ok_or_else(|| ReleaseChannelError::NotFound(name.clone()))?;
        Ok(change(channel))
    }
}

/// Whether a channel other than `name` in `channels` is the default.
fn other_default(channels: &BTreeMap<ChannelName, ReleaseChannel>, name: &ChannelName) -> bool {
    channels
        .values()
        .any(|channel| channel.settings.is_default && channel.name != *name)
}

/// Whether `channel` is unpaused and still as a pass `read` it: storage's
/// fence on a rollout pass's writes.
fn unchanged(channel: &ReleaseChannel, read: &ReleaseChannel) -> bool {
    channel.pause.is_none()
        && channel.updated_at == read.updated_at
        && channel.target == read.target
        && channel.candidate == read.candidate
}

impl ReleaseChannels for FakeReleaseChannels {
    type Err = FakeError;
    type RolloutLock = FakeRolloutLock;

    async fn list(&self) -> FakeResult<Vec<ReleaseChannel>> {
        Ok(self.channels.lock().unwrap().values().cloned().collect())
    }

    async fn get(&self, name: &ChannelName) -> FakeResult<Option<ReleaseChannel>> {
        Ok(self.channels.lock().unwrap().get(name).cloned())
    }

    async fn default_channel(&self) -> FakeResult<Option<ReleaseChannel>> {
        Ok(self
            .channels
            .lock()
            .unwrap()
            .values()
            .find(|channel| channel.settings.is_default)
            .cloned())
    }

    async fn create(
        &self,
        channel: NewReleaseChannel,
        now: DateTime<Utc>,
    ) -> FakeResult<ReleaseChannel> {
        // One guard over the check and the insert, as the table's primary
        // key and unique default index hold them in one statement.
        let mut channels = self.channels.lock().unwrap();
        if channels.contains_key(&channel.name) {
            return Err(ReleaseChannelError::Exists(channel.name));
        }
        if channel.settings.is_default && other_default(&channels, &channel.name) {
            return Err(ReleaseChannelError::DefaultTaken);
        }
        let created = ReleaseChannel {
            name: channel.name.clone(),
            major: channel.major,
            target: None,
            candidate: None,
            settings: channel.settings,
            pause: None,
            resumed_at: None,
            set_at: now,
            updated_at: now,
        };
        channels.insert(channel.name, created.clone());
        Ok(created)
    }

    async fn update_settings(
        &self,
        name: &ChannelName,
        read: &ChannelSettings,
        settings: &ChannelSettings,
        now: DateTime<Utc>,
    ) -> FakeResult<ReleaseChannel> {
        let mut channels = self.channels.lock().unwrap();
        let taken = settings.is_default && other_default(&channels, name);
        let channel = channels
            .get_mut(name)
            .ok_or_else(|| ReleaseChannelError::NotFound(name.clone()))?;
        if channel.settings != *read {
            return Err(ReleaseChannelError::Changed(name.clone()));
        }
        if taken {
            return Err(ReleaseChannelError::DefaultTaken);
        }
        channel.settings = settings.clone();
        channel.updated_at = now;
        Ok(channel.clone())
    }

    async fn set_candidate(
        &self,
        name: &ChannelName,
        version: &Version,
        now: DateTime<Utc>,
    ) -> FakeResult<ReleaseChannel> {
        check_release_version(version)?;
        let mut channels = self.channels.lock().unwrap();
        let channel = channels
            .get_mut(name)
            .ok_or_else(|| ReleaseChannelError::NotFound(name.clone()))?;
        if !channel.major.includes(version) {
            return Err(ReleaseChannelError::WrongMajor {
                channel: channel.name.clone(),
                major: channel.major,
                version: version.clone(),
            });
        }
        channel.candidate = Some(version.clone());
        channel.updated_at = now;
        Ok(channel.clone())
    }

    async fn set_target(
        &self,
        name: &ChannelName,
        expected: Option<&Version>,
        version: &Version,
        now: DateTime<Utc>,
    ) -> FakeResult<ReleaseChannel> {
        check_release_version(version)?;
        let mut channels = self.channels.lock().unwrap();
        let channel = channels
            .get_mut(name)
            .ok_or_else(|| ReleaseChannelError::NotFound(name.clone()))?;
        let major =
            RuntimeMajor::try_new(version.major).map_err(|_| ReleaseChannelError::WrongMajor {
                channel: channel.name.clone(),
                major: channel.major,
                version: version.clone(),
            })?;
        if channel.target.as_ref() != expected {
            return Err(ReleaseChannelError::Changed(name.clone()));
        }
        channel.major = major;
        channel.target = Some(version.clone());
        channel.candidate = None;
        channel.set_at = now;
        channel.updated_at = now;
        Ok(channel.clone())
    }

    async fn promote_candidate(
        &self,
        read: &ReleaseChannel,
        candidate: &Version,
        now: DateTime<Utc>,
    ) -> FakeResult<bool> {
        check_release_version(candidate)?;
        self.change(&read.name, |channel| {
            if !unchanged(channel, read) || channel.candidate.as_ref() != Some(candidate) {
                return false;
            }
            channel.target = channel.candidate.take();
            channel.set_at = now;
            channel.updated_at = now;
            true
        })
    }

    async fn halt(
        &self,
        read: &ReleaseChannel,
        reason: &PauseReason,
        now: DateTime<Utc>,
    ) -> FakeResult<bool> {
        self.change(&read.name, |channel| {
            if !unchanged(channel, read) {
                return false;
            }
            channel.pause = Some(ChannelPause {
                at: now,
                reason: reason.clone(),
                notified_at: None,
            });
            channel.updated_at = now;
            true
        })
    }

    async fn pause(
        &self,
        name: &ChannelName,
        reason: &PauseReason,
        now: DateTime<Utc>,
    ) -> FakeResult<bool> {
        self.change(name, |channel| {
            if channel.pause.is_some() {
                return false;
            }
            channel.pause = Some(ChannelPause {
                at: now,
                reason: reason.clone(),
                notified_at: None,
            });
            channel.updated_at = now;
            true
        })
    }

    async fn mark_pause_notified(
        &self,
        name: &ChannelName,
        paused_at: DateTime<Utc>,
        now: DateTime<Utc>,
    ) -> FakeResult<bool> {
        self.change(name, |channel| {
            let Some(pause) = channel.pause.as_mut() else {
                return false;
            };
            if pause.at != paused_at || pause.notified_at.is_some() {
                return false;
            }
            pause.notified_at = Some(now);
            channel.updated_at = now;
            true
        })
    }

    async fn unpause(&self, name: &ChannelName, now: DateTime<Utc>) -> FakeResult<bool> {
        self.change(name, |channel| {
            if channel.pause.take().is_none() {
                return false;
            }
            channel.resumed_at = Some(now);
            channel.updated_at = now;
            true
        })
    }

    async fn set_computer_channel(
        &self,
        computer: ComputerId,
        channel: Option<&ChannelName>,
    ) -> FakeResult<Option<ChannelName>> {
        if let Some(channel) = channel
            && !self.channels.lock().unwrap().contains_key(channel)
        {
            return Err(ReleaseChannelError::NotFound(channel.clone()));
        }
        let mut computers = self.computers.lock().unwrap();
        let runtime = computers
            .get_mut(&computer)
            .ok_or(ReleaseChannelError::UnknownComputer(computer))?;
        Ok(std::mem::replace(&mut runtime.channel, channel.cloned()))
    }

    /// Every computer here is an agent computer; one with no `host` is on
    /// a driven host.
    async fn channel_computers(
        &self,
        name: &ChannelName,
        is_default: bool,
        hosts: &[HostId],
    ) -> FakeResult<Vec<ChannelComputer>> {
        let mut computers: Vec<ChannelComputer> = self
            .computers
            .lock()
            .unwrap()
            .iter()
            .filter(|(_, runtime)| match &runtime.channel {
                Some(channel) => channel == name,
                None => is_default,
            })
            .map(|(id, runtime)| ChannelComputer {
                id: *id,
                running: runtime.running.clone(),
                ready: runtime.ready,
                driven: runtime.host.is_none_or(|host| hosts.contains(&host)),
                held_since: runtime.held_since,
                guest_busy: runtime.guest_busy,
                daemon_connected: !runtime.daemon_disconnected,
            })
            .collect();
        computers.sort_by_key(|computer| computer.id.as_uuid());
        Ok(computers)
    }

    /// Always: the fake does not know the rollout's updates, so every pass
    /// reads the channel.
    async fn rollout_pending(
        &self,
        _name: &ChannelName,
        _is_default: bool,
        _version: &Version,
        _bundle: &BundleIdentity,
        _resumed_at: Option<DateTime<Utc>>,
        _hosts: &[HostId],
    ) -> FakeResult<bool> {
        Ok(true)
    }

    async fn lock_rollout(&self, name: &ChannelName) -> FakeResult<Option<FakeRolloutLock>> {
        let mut held = self.rollout_locks.lock().unwrap();
        if !held.insert(name.clone()) {
            return Ok(None);
        }
        Ok(Some(FakeRolloutLock {
            held: Arc::clone(&self.rollout_locks),
            name: name.clone(),
        }))
    }
}

/// A held [`FakeReleaseChannels`] rollout lock: released on drop.
pub struct FakeRolloutLock {
    held: Arc<Mutex<HashSet<ChannelName>>>,
    name: ChannelName,
}

impl Drop for FakeRolloutLock {
    fn drop(&mut self) {
        self.held.lock().unwrap().remove(&self.name);
    }
}
