//! The release rollout pass: each tick, every release channel moves its
//! rollout forward by what [`plan_rollout`] decides. The runtime update pass
//! then runs the updates it starts, as it runs the CLI's.

use tracing::Instrument;
use tracing::field::Empty;

use super::internal;
use crate::domain::ports::{BundleUrls, ReleaseChannels, RuntimeReleaseCatalog};
use crate::domain::release_channel::{PauseReason, ReleaseChannel};
use crate::domain::release_rollout::{BUNDLE_URL_LIFETIME, RolloutBatch, plan_rollout};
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

    /// Move every channel's rollout one step. With no channels, nothing
    /// happens; one channel's failure does not stop the others.
    #[tracing::instrument(name = "computer.release_rollout.pass", skip_all, fields(channels = Empty), err)]
    pub async fn pass(&self) -> Result<(), ComputerError> {
        let channels = self.channels.list().await.map_err(internal)?;
        tracing::Span::current().record("channels", channels.len());
        for channel in channels {
            let span = tracing::info_span!(
                "computer.release_rollout.channel",
                channel = %channel.name,
                major = channel.major.get(),
                target = channel.target.as_ref().map(ToString::to_string),
                candidate = channel.candidate.as_ref().map(ToString::to_string),
                paused = channel.pause.is_some(),
                batch = Empty,
                computers = Empty,
                applied = Empty,
                in_flight = Empty,
                waiting = Empty,
                excluded = Empty,
                unstarted = Empty,
                started = Empty,
                promoted = Empty,
                halted = Empty,
            );
            let name = channel.name.clone();
            if let Err(error) = self.roll(channel).instrument(span).await {
                tracing::warn!(channel = %name, error = ?error, "release rollout failed for a channel");
            }
        }
        Ok(())
    }

    async fn roll(&self, channel: ReleaseChannel) -> Result<(), ComputerError> {
        if channel.pause.is_some() {
            return self.page_once(&channel).await;
        }
        let channel = self.follow_newest(channel).await?;
        let Some(version) = channel.candidate.clone().or_else(|| channel.target.clone()) else {
            return Ok(());
        };

        // The catalog, not the channel row, says what the release is.
        let Some(release) = self.catalog.get(&version).await.map_err(internal)? else {
            return self
                .halt(&channel, format!("{version} is not in the release catalog"))
                .await;
        };

        let computers = self
            .channels
            .channel_computers(&channel.name, channel.settings.is_default)
            .await
            .map_err(internal)?;
        let attempts = self
            .updates
            .rollout_attempts(&channel.name, &version)
            .await
            .map_err(internal)?;
        let plan = plan_rollout(
            &channel,
            channel.resumed_at,
            &version,
            &computers,
            &attempts,
            self.clock.now(),
        );

        let span = tracing::Span::current();
        span.record("batch", plan.batch);
        span.record("computers", plan.counts.computers);
        span.record("applied", plan.counts.applied);
        span.record("in_flight", plan.counts.in_flight);
        span.record("waiting", plan.counts.waiting);
        span.record("excluded", plan.counts.excluded);
        span.record("unstarted", plan.counts.unstarted);

        for computer in &plan.record_applied {
            self.channels
                .record_runtime_version(*computer, &version)
                .await
                .map_err(internal)?;
        }

        if let Some(reason) = plan.halt {
            span.record("halted", true);
            return self.halt(&channel, reason).await;
        }

        let mut started = 0_usize;
        if !plan.starts.is_empty() {
            // One URL serves every start of this pass; it is never logged.
            let url = self
                .bundles
                .bundle_url(&release, BUNDLE_URL_LIFETIME)
                .await
                .map_err(internal)?;
            for start in &plan.starts {
                let bundle = bundle(&release, url.clone()).with_kind(start.kind);
                let rollout = RolloutBatch {
                    channel: channel.name.clone(),
                    version: version.clone(),
                    batch: start.batch,
                };
                let id = self
                    .updates
                    .request_rollout_update(start.computer, &bundle, &rollout, start.through)
                    .await
                    .map_err(internal)?;
                if id.is_some() {
                    started += 1;
                }
            }
        }
        span.record("started", started);

        if plan.promote {
            let promoted = self
                .channels
                .promote_candidate(&channel.name, &version, self.clock.now())
                .await
                .map_err(internal)?;
            span.record("promoted", promoted);
            if promoted {
                tracing::info!(channel = %channel.name, %version, "release channel promoted its candidate");
            }
        }
        Ok(())
    }

    /// Make the newest release of the channel's major its candidate when
    /// the channel follows it and it is newer than both its target and its
    /// candidate.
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
        let newer_than = |current: &Option<semver::Version>| {
            current.as_ref().is_none_or(|current| newest > current)
        };
        if !newer_than(&channel.target) || !newer_than(&channel.candidate) {
            return Ok(channel);
        }
        let updated = self
            .channels
            .set_candidate(&channel.name, newest, self.clock.now())
            .await
            .map_err(internal)?;
        tracing::info!(channel = %channel.name, candidate = %newest, "release channel follows its newest release");
        Ok(updated)
    }

    /// Pause `channel` for `reason`, then page once about the pause.
    async fn halt(&self, channel: &ReleaseChannel, reason: String) -> Result<(), ComputerError> {
        let reason = PauseReason::try_new(reason).map_err(internal)?;
        self.channels
            .pause(&channel.name, &reason, self.clock.now())
            .await
            .map_err(internal)?;
        // Page about the pause as stored: the first pause's reason and time
        // when another replica paused it first.
        let Some(paused) = self.channels.get(&channel.name).await.map_err(internal)? else {
            return Ok(());
        };
        self.page_once(&paused).await
    }

    /// Page about `channel`'s pause unless someone already did. The mark
    /// comes first and only the replica that sets it pages, so each pause
    /// pages exactly once, however many passes and replicas see it.
    async fn page_once(&self, channel: &ReleaseChannel) -> Result<(), ComputerError> {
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
        if marked {
            let version = channel.candidate.as_ref().or(channel.target.as_ref());
            tracing::error!(
                rollout.halted = true,
                channel = %channel.name,
                reason = %pause.reason,
                version = version.map(ToString::to_string),
                paused_at = %pause.at,
                "release channel rollout halted"
            );
        }
        Ok(())
    }
}

/// `release`'s bundle, downloaded from `url`.
fn bundle(release: &RuntimeRelease, url: String) -> RuntimeBundle {
    RuntimeBundle {
        version: release.source_sha().to_owned(),
        digest: release.digest().to_owned(),
        url,
        kind: Default::default(),
    }
}

#[cfg(test)]
mod test;
