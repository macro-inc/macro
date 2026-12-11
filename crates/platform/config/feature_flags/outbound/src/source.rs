//! The one place a service chooses where its flags come from: the
//! [`FlagSettings`] its composition root builds once at startup from its own
//! config (`FEATURE_FLAGS_SOURCE`, `FEATURE_FLAGS_REFRESH_SECS`, its
//! environment) and the typed flag-server URLs. Composition roots construct
//! [`FeatureFlagsClient`] (or [`LocalFeatureFlags`] for local evaluation) from
//! it and never branch on the environment for flags.
//!
//! Reads take a declared `Flag`, so the compiler refuses an undeclared key.
//! In hosted dev (`Environment::Develop`) a flag PostHog doesn't list (no
//! such PostHog flag) reads its `dev` value from `feature-flags.json`
//! ([`FlagSnapshot::in_hosted_dev`]); a flag PostHog answers, on or off,
//! reads PostHog's answer.

use crate::flagpig::FlagPigFeatureFlags;
use crate::posthog::PostHogFeatureFlags;
use crate::posthog_local::PostHogLocalFeatureFlags;
use feature_flags_core::{
    FeatureFlags, Flag, FlagRefresh, FlagSnapshot, ServiceContext, ServiceFeatureFlags,
};
use macro_env::Environment;
use macro_user_id::user_id::MacroUserIdStr;
use rootcause::Report;
use service_urls::{FlagPigUrl, PosthogUrl};
use std::num::NonZeroU64;
use std::time::Duration;

#[cfg(test)]
mod test;

/// Where a process reads its flags: a service config's
/// `FEATURE_FLAGS_SOURCE`, `posthog` or `flagpig`. Declare it with
/// `#[macro_config_default(FlagsSource::PostHog)]`: unset is PostHog.
#[derive(
    Debug,
    Clone,
    Copy,
    Default,
    PartialEq,
    Eq,
    serde::Deserialize,
    strum::EnumString,
    strum::Display,
)]
#[serde(rename_all = "lowercase")]
#[strum(serialize_all = "lowercase")]
pub enum FlagsSource {
    /// PostHog at [`PosthogUrl`], with the service's project key.
    #[default]
    PostHog,
    /// The local stack's flagPig at [`FlagPigUrl`]: the same on/off answer
    /// for everyone, for exactly the declared flags.
    FlagPig,
}

/// What a composition root reads once at startup to build its flag readers:
/// the source, the refresh interval, the environment and both servers'
/// origins (from the typed URLs).
#[derive(Debug, Clone)]
pub struct FlagSettings {
    source: FlagsSource,
    refresh: FlagRefresh,
    posthog: String,
    flagpig: String,
    environment: Environment,
}

impl FlagSettings {
    /// The settings from a service config's `FEATURE_FLAGS_SOURCE` and
    /// `FEATURE_FLAGS_REFRESH_SECS` (unset: each reader's own interval) and
    /// its `environment`, which is also sent to PostHog as the `environment`
    /// person property. The origins come from [`PosthogUrl`] and
    /// [`FlagPigUrl`]. flagPig runs only in local stacks: any other
    /// environment refuses it.
    pub fn new(
        source: FlagsSource,
        refresh_secs: Option<NonZeroU64>,
        environment: Environment,
    ) -> Result<Self, Report> {
        let posthog = PosthogUrl::new().map_err(|error| rootcause::report!("{error}"))?;
        let flagpig = FlagPigUrl::new().map_err(|error| rootcause::report!("{error}"))?;
        Self::with_origins(
            source,
            refresh_secs,
            posthog.as_ref().to_owned(),
            flagpig.as_ref().to_owned(),
            environment,
        )
    }

    /// [`Self::new`] with explicit origins.
    pub(crate) fn with_origins(
        source: FlagsSource,
        refresh_secs: Option<NonZeroU64>,
        posthog: String,
        flagpig: String,
        environment: Environment,
    ) -> Result<Self, Report> {
        if source == FlagsSource::FlagPig && !matches!(environment, Environment::Local) {
            return Err(rootcause::report!(
                "FEATURE_FLAGS_SOURCE=flagpig is for local stacks only, not {environment:?}"
            ));
        }
        Ok(Self {
            source,
            refresh: refresh_secs.map(FlagRefresh::every).unwrap_or_default(),
            posthog,
            flagpig,
            environment,
        })
    }

    /// How often polled and cached flags are re-read.
    pub fn refresh(&self) -> FlagRefresh {
        self.refresh
    }
}

/// Where a [`FeatureFlagsClient`] reads flags.
#[derive(Clone)]
pub enum Reader {
    /// Remote evaluation by PostHog; a key PostHog doesn't list is missing.
    PostHog(PostHogFeatureFlags),
    /// The local stack's flagPig.
    FlagPig(FlagPigFeatureFlags),
}

/// The flag reader a composition root builds: one type whatever the source,
/// so consumers stay generic over [`FeatureFlags`] and [`ServiceFeatureFlags`].
/// In hosted dev a flag the source doesn't list reads its declared `dev`
/// value. Each load
/// is one `feature_flags.load` span. Clone to share its HTTP pool.
#[derive(Clone)]
pub struct FeatureFlagsClient {
    reader: Reader,
    hosted_dev: bool,
}

impl FeatureFlagsClient {
    /// The reader `settings` select, with the service's PostHog project key
    /// (required: a blank key is refused). `timeout` bounds each load.
    pub fn new(
        settings: &FlagSettings,
        posthog_api_key: &str,
        timeout: Duration,
    ) -> Result<Self, Report> {
        Self::optional(settings, Some(posthog_api_key), timeout)?
            .ok_or_else(|| rootcause::report!("PostHog project key must be set"))
    }

    /// [`Self::new`] for a host whose PostHog key is optional (a shared
    /// library built into hosts without one): `None` when the source is
    /// PostHog and there is no nonblank key, so its flags read off. flagPig
    /// needs no key.
    pub fn optional(
        settings: &FlagSettings,
        posthog_api_key: Option<&str>,
        timeout: Duration,
    ) -> Result<Option<Self>, Report> {
        let key = posthog_api_key.filter(|key| !key.trim().is_empty());
        let reader = match (settings.source, key) {
            (FlagsSource::FlagPig, _) => {
                Reader::FlagPig(FlagPigFeatureFlags::new(&settings.flagpig, timeout)?)
            }
            (FlagsSource::PostHog, Some(key)) => Reader::PostHog(PostHogFeatureFlags::new(
                &settings.posthog,
                key.to_owned(),
                timeout,
                settings.environment,
            )?),
            (FlagsSource::PostHog, None) => return Ok(None),
        };
        Ok(Some(Self::from_reader(reader, settings.environment)))
    }

    /// A client over `reader`; in hosted dev (`environment` `Develop`) its
    /// snapshots read a missing flag's declared `dev` value.
    pub fn from_reader(reader: Reader, environment: Environment) -> Self {
        Self {
            reader,
            hosted_dev: hosted_dev(environment),
        }
    }

    /// Where this client reads flags.
    pub fn reader(&self) -> &Reader {
        &self.reader
    }

    fn source(&self) -> &'static str {
        match self.reader {
            Reader::PostHog(_) => "posthog",
            Reader::FlagPig(_) => "flagpig",
        }
    }
}

impl FeatureFlags for FeatureFlagsClient {
    #[tracing::instrument(
        name = "feature_flags.load",
        err,
        skip_all,
        fields(source = self.source(), flags = tracing::field::Empty)
    )]
    async fn load(&self, user_id: &MacroUserIdStr<'_>) -> Result<FlagSnapshot, Report> {
        let snapshot = match &self.reader {
            Reader::PostHog(flags) => flags.load(user_id).await?,
            Reader::FlagPig(flags) => flags.load(user_id).await?,
        };
        tracing::Span::current().record("flags", snapshot.len());
        Ok(apply(self.hosted_dev, snapshot))
    }
}

impl ServiceFeatureFlags for FeatureFlagsClient {
    #[tracing::instrument(
        name = "feature_flags.load",
        err,
        skip_all,
        fields(source = self.source(), context = context.distinct_id(), flags = tracing::field::Empty)
    )]
    async fn load_service(&self, context: ServiceContext) -> Result<FlagSnapshot, Report> {
        let snapshot = match &self.reader {
            Reader::PostHog(flags) => flags.load_service(context).await?,
            Reader::FlagPig(flags) => flags.load_service(context).await?,
        };
        tracing::Span::current().record("flags", snapshot.len());
        Ok(apply(self.hosted_dev, snapshot))
    }
}

/// Where a [`LocalFeatureFlags`] reads flags.
#[derive(Clone)]
pub enum LocalReader {
    /// PostHog's polled definitions, evaluated in memory.
    PostHog(PostHogLocalFeatureFlags),
    /// The local stack's flagPig.
    FlagPig(FlagPigFeatureFlags),
}

/// A per-user reader evaluated in memory, for a service that reads a flag too
/// often to pay for a remote PostHog load each time (email focus). With
/// flagPig it reads flagPig like every other service. Its snapshots follow
/// `feature-flags.json` as [`FeatureFlagsClient`]'s do.
#[derive(Clone)]
pub struct LocalFeatureFlags {
    reader: LocalReader,
    hosted_dev: bool,
}

impl LocalFeatureFlags {
    /// The reader `settings` select. With PostHog it evaluates `keys` from
    /// definitions read with `project_key` and `secret_key` (see
    /// [`PostHogLocalFeatureFlags::new`]), polled as the settings' refresh
    /// says; flagPig needs neither key.
    pub fn new(
        settings: &FlagSettings,
        project_key: &str,
        secret_key: String,
        keys: &[Flag],
        timeout: Duration,
    ) -> Result<Self, Report> {
        let reader = match settings.source {
            FlagsSource::FlagPig => {
                LocalReader::FlagPig(FlagPigFeatureFlags::new(&settings.flagpig, timeout)?)
            }
            FlagsSource::PostHog => LocalReader::PostHog(PostHogLocalFeatureFlags::new(
                &settings.posthog,
                project_key,
                secret_key,
                keys,
                timeout,
                settings.refresh,
                settings.environment,
            )?),
        };
        Ok(Self::from_reader(reader, settings.environment))
    }

    /// A reader over `reader`; in hosted dev (`environment` `Develop`) its
    /// snapshots read a missing flag's declared `dev` value.
    pub fn from_reader(reader: LocalReader, environment: Environment) -> Self {
        Self {
            reader,
            hosted_dev: hosted_dev(environment),
        }
    }
}

impl FeatureFlags for LocalFeatureFlags {
    #[tracing::instrument(
        name = "feature_flags.load",
        err,
        skip_all,
        fields(source = "local_evaluation", flags = tracing::field::Empty)
    )]
    async fn load(&self, user_id: &MacroUserIdStr<'_>) -> Result<FlagSnapshot, Report> {
        let snapshot = match &self.reader {
            LocalReader::PostHog(flags) => flags.load(user_id).await?,
            LocalReader::FlagPig(flags) => flags.load(user_id).await?,
        };
        tracing::Span::current().record("flags", snapshot.len());
        Ok(apply(self.hosted_dev, snapshot))
    }
}

/// Whether a reader in `environment` falls back to the declared `dev` values.
fn hosted_dev(environment: Environment) -> bool {
    matches!(environment, Environment::Develop)
}

/// `snapshot` as a reader in hosted dev (or not) answers it.
fn apply(hosted_dev: bool, snapshot: FlagSnapshot) -> FlagSnapshot {
    if hosted_dev {
        snapshot.in_hosted_dev()
    } else {
        snapshot
    }
}
