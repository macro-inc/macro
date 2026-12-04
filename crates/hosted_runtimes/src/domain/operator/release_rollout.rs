//! The release rollout pass: each tick, every release channel moves its
//! rollout forward by what [`plan_rollout`] decides. The runtime update pass
//! then runs the updates it starts, as it runs the CLI's.

use tracing::Instrument;
use tracing::field::Empty;

use super::internal;
use crate::domain::ids::HostId;
use crate::domain::ports::{BundleUrls, ReleaseChannels, RuntimeReleaseCatalog};
use crate::domain::release_channel::{PauseReason, ReleaseChannel};
use semver::Version;

use crate::domain::release_rollout::{
    BUNDLE_URL_LIFETIME, MAX_IN_FLIGHT, RolloutPlan, RolloutScope, RolloutStart, plan_rollout,
};
use crate::domain::runtime_release::RuntimeRelease;
use crate::domain::runtime_update::{RuntimeBundle, RuntimeUpdates};
use crate::domain::service::{Clock, ComputerError};

/// Rolls each release channel's runtime release out to its computers.
/// Every replica runs it; storage serializes the starts on a channel.
pub struct ReleaseRollout<Channels, Updates, Catalog, Bundles, Time> {
    channels: Channels,
    updates: Updates,
    catalog: Catalog,
    bundles: Bundles,
    clock: Time,
}

impl<Channels, Updates, Catalog, Bundles, Time>
    ReleaseRollout<Channels, Updates, Catalog, Bundles, Time>
where
    Channels: ReleaseChannels,
    Updates: RuntimeUpdates,
    Catalog: RuntimeReleaseCatalog,
    Bundles: BundleUrls,
    Time: Clock,
{
    /// The pass over these ports.
    pub fn new(
        channels: Channels,
        updates: Updates,
        catalog: Catalog,
        bundles: Bundles,
        clock: Time,
    ) -> Self {
        Self {
            channels,
            updates,
            catalog,
            bundles,
            clock,
        }
    }

    /// Move every channel's rollout one step, on the computers of `hosts`:
    /// the hosts this control plane drives, the only ones whose updates it
    /// claims. With no channels, nothing happens; one channel's failure does
    /// not stop the others.
    #[tracing::instrument(name = "computer.release_rollout.pass", skip_all, fields(channels = Empty, hosts = hosts.len()), err)]
    pub async fn pass(&self, hosts: &[HostId]) -> Result<(), ComputerError> {
        let channels = self.channels.list().await.map_err(internal)?;
        tracing::Span::current().record("channels", channels.len());
        for channel in channels {
            let span = tracing::info_span!(
                "computer.release_rollout.channel",
                channel = %channel.name,
                major = channel.major.get(),
                target = Empty,
                candidate = Empty,
                followed = Empty,
                paused = channel.pause.is_some(),
                batch = Empty,
                computers = Empty,
                applied = Empty,
                in_flight = Empty,
                waiting = Empty,
                excluded = Empty,
                deferred = Empty,
                unstarted = Empty,
                idle = Empty,
                locked_elsewhere = Empty,
                changed = Empty,
                started = Empty,
                promoted = Empty,
                halted = Empty,
            );
            let name = channel.name.clone();
            if let Err(error) = self.roll(channel, hosts).instrument(span).await {
                tracing::warn!(channel = %name, error = ?error, "release rollout failed for a channel");
            }
        }
        Ok(())
    }

    async fn roll(&self, listed: ReleaseChannel, hosts: &[HostId]) -> Result<(), ComputerError> {
        let span = tracing::Span::current();
        record_releases(&listed);
        if listed.pause.is_some() {
            return self.page_once(&listed, PauseSource::Found).await;
        }
        let listed = self.follow_newest(listed).await?;
        let Some(version) = rolling(&listed) else {
            return Ok(());
        };

        // Prepared before the lock, which the update pass's claims of the
        // channel's updates skip while it is held: S3 (the release record,
        // the presigned bundle URL) never runs under it.
        // The catalog, not the channel row, says what the release is.
        let Some(release) = self.catalog.get(&version).await.map_err(internal)? else {
            return self
                .halt(&listed, format!("{version} is not in the release catalog"))
                .await;
        };
        // In the steady state (no candidate, every running computer on the
        // target, nothing in flight) one existence check replaces the reads.
        if listed.candidate.is_none()
            && !self
                .channels
                .rollout_pending(
                    &listed.name,
                    listed.settings.is_default,
                    &version,
                    listed.resumed_at,
                    hosts,
                )
                .await
                .map_err(internal)?
        {
            span.record("idle", true);
            return Ok(());
        }
        // One URL serves every start of this pass; it is never logged.
        let url = self
            .bundles
            .bundle_url(&release, BUNDLE_URL_LIFETIME)
            .await
            .map_err(internal)?;

        // One pass per channel at a time, across replicas: everything below
        // reads and writes under the lock, and the update pass claims none
        // of the channel's updates meanwhile. Another replica's pass has it:
        // this one skips the channel.
        let Some(_lock) = self
            .channels
            .lock_rollout(&listed.name)
            .await
            .map_err(internal)?
        else {
            span.record("locked_elsewhere", true);
            return Ok(());
        };
        // Read again under the lock. What was prepared is for the release
        // the channel rolled then: changed since (paused, or another
        // release), the next pass prepares again.
        let Some(channel) = self.channels.get(&listed.name).await.map_err(internal)? else {
            return Ok(());
        };
        if channel.pause.is_some() || rolling(&channel).as_ref() != Some(&version) {
            span.record("changed", true);
            return Ok(());
        }

        let plan = self.plan(&channel, &version, hosts).await?;
        record_counts(&plan);
        if self.settle(&channel, &plan).await? {
            return Ok(());
        }

        let mut started = 0_usize;
        if !plan.starts.is_empty() {
            let starts: Vec<RolloutStart> = plan
                .starts
                .iter()
                .map(|start| RolloutStart {
                    computer: start.computer,
                    batch: start.batch,
                    bundle: bundle(&release, url.clone()),
                    after: start.after,
                })
                .collect();
            let scope = RolloutScope {
                channel: channel.name.clone(),
                version: version.clone(),
                revision: channel.updated_at,
            };
            started = self
                .updates
                .request_rollout_updates(&scope, plan.through, MAX_IN_FLIGHT, &starts, hosts)
                .await
                .map_err(internal)?
                .len();
        }
        span.record("started", started);

        if plan.promote {
            let promoted = self
                .channels
                .promote_candidate(&channel, &version, self.clock.now())
                .await
                .map_err(internal)?;
            span.record("promoted", promoted);
            if promoted {
                tracing::info!(channel = %channel.name, %version, "release channel promoted its candidate");
            }
        }
        Ok(())
    }

    /// A channel that follows the newest release of its major takes that
    /// release as its candidate once it is newer than what the channel rolls
    /// (its candidate, or with none its target), so it rolls in the
    /// channel's batches like a promoted one. Returns the channel as it now
    /// is. Only an unpaused channel follows: a pause holds what it rolls.
    async fn follow_newest(
        &self,
        channel: ReleaseChannel,
    ) -> Result<ReleaseChannel, ComputerError> {
        if !channel.settings.follow_newest {
            return Ok(channel);
        }
        let Some(newest) = self
            .catalog
            .newest_in_major(u64::from(channel.major.get()))
            .await
            .map_err(internal)?
        else {
            return Ok(channel);
        };
        let newest = newest.version();
        if rolling(&channel).is_some_and(|current| current >= *newest) {
            return Ok(channel);
        }
        let followed = self
            .channels
            .set_candidate(&channel.name, newest, self.clock.now())
            .await
            .map_err(internal)?;
        record_releases(&followed);
        tracing::Span::current().record("followed", newest.to_string());
        tracing::info!(channel = %channel.name, version = %newest, "release channel follows the newest release of its major");
        Ok(followed)
    }

    /// Read the channel's computers and the rollout's updates and plan the
    /// pass.
    async fn plan(
        &self,
        channel: &ReleaseChannel,
        version: &Version,
        hosts: &[HostId],
    ) -> Result<RolloutPlan, ComputerError> {
        let computers = self
            .channels
            .channel_computers(&channel.name, channel.settings.is_default, hosts)
            .await
            .map_err(internal)?;
        let attempts = self
            .updates
            .rollout_attempts(&channel.name, version)
            .await
            .map_err(internal)?;
        Ok(plan_rollout(
            channel,
            version,
            &computers,
            &attempts,
            self.clock.now(),
        ))
    }

    /// Halt the channel when `plan` says so. True when it halted.
    async fn settle(
        &self,
        channel: &ReleaseChannel,
        plan: &RolloutPlan,
    ) -> Result<bool, ComputerError> {
        let Some(reason) = &plan.halt else {
            return Ok(false);
        };
        self.halt(channel, reason.clone()).await?;
        Ok(true)
    }

    /// Pause `channel` for `reason`, only while it is still as this pass
    /// read it (a channel the operator changed meanwhile is judged again
    /// next pass), then page once about the pause.
    async fn halt(&self, channel: &ReleaseChannel, reason: String) -> Result<(), ComputerError> {
        let reason = PauseReason::try_new(reason).map_err(internal)?;
        let halted = self
            .channels
            .halt(channel, &reason, self.clock.now())
            .await
            .map_err(internal)?;
        tracing::Span::current().record("halted", halted);
        // Page about the pause as stored: the first pause's reason and time
        // when another replica or an operator paused it first.
        let Some(paused) = self.channels.get(&channel.name).await.map_err(internal)? else {
            return Ok(());
        };
        self.page_once(&paused, PauseSource::Rollout).await
    }

    /// Page about `channel`'s pause unless someone already did. The mark
    /// comes first and only the replica that sets it pages, so each pause
    /// pages exactly once, however many passes and replicas see it.
    async fn page_once(
        &self,
        channel: &ReleaseChannel,
        source: PauseSource,
    ) -> Result<(), ComputerError> {
        let Some(pause) = channel
            .pause
            .as_ref()
            .filter(|pause| pause.notified_at.is_none())
        else {
            return Ok(());
        };
        let marked = self
            .channels
            .mark_pause_notified(&channel.name, pause.at, self.clock.now())
            .await
            .map_err(internal)?;
        if !marked {
            return Ok(());
        }
        let version = channel
            .candidate
            .as_ref()
            .or(channel.target.as_ref())
            .map(ToString::to_string);
        match source {
            PauseSource::Rollout => tracing::error!(
                rollout.halted = true,
                channel = %channel.name,
                reason = %pause.reason,
                version,
                paused_at = %pause.at,
                "release channel rollout halted"
            ),
            PauseSource::Found => tracing::error!(
                rollout.halted = true,
                channel = %channel.name,
                reason = %pause.reason,
                version,
                paused_at = %pause.at,
                "release channel paused"
            ),
        }
        Ok(())
    }
}

/// Record where the channel's computers stand on its span, once per pass:
/// for the release the pass rolls.
fn record_counts(plan: &RolloutPlan) {
    let span = tracing::Span::current();
    span.record("batch", plan.batch);
    span.record("computers", plan.counts.computers);
    span.record("applied", plan.counts.applied);
    span.record("in_flight", plan.counts.in_flight);
    span.record("waiting", plan.counts.waiting);
    span.record("excluded", plan.counts.excluded);
    span.record("deferred", plan.counts.deferred);
    span.record("unstarted", plan.counts.unstarted);
}

/// Record the channel's target and candidate on its span.
/// The release `channel` rolls: its candidate, or with none its target.
fn rolling(channel: &ReleaseChannel) -> Option<Version> {
    channel.candidate.clone().or_else(|| channel.target.clone())
}

fn record_releases(channel: &ReleaseChannel) {
    let span = tracing::Span::current();
    span.record("target", channel.target.as_ref().map(ToString::to_string));
    span.record(
        "candidate",
        channel.candidate.as_ref().map(ToString::to_string),
    );
}

/// Who paused a channel the pass pages about.
#[derive(Debug, Clone, Copy)]
enum PauseSource {
    /// This pass halted it.
    Rollout,
    /// The pass found it paused (by an operator's CLI, or by a pass that
    /// stopped before paging).
    Found,
}

/// `release`'s bundle, downloaded from `url`.
fn bundle(release: &RuntimeRelease, url: String) -> RuntimeBundle {
    RuntimeBundle {
        version: release.source_sha().to_owned(),
        digest: release.digest().to_owned(),
        url,
    }
}

#[cfg(test)]
mod test;
