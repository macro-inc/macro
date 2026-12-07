//! The binary's configuration: loaded once at startup with `macro_config`,
//! then checked into [`Settings`], so a missing or unusable value stops the
//! boot with an error naming it.
//!
//! Stable URLs are not here: they are typed in `service_urls`
//! (`ConnectorPublicUrl`, `ConnectorLegacyPublicUrl`, `ConnectorHostedUrl`,
//! `ConnectorEventsUrl`, `AppServiceUrl`). Callers present a connector token
//! (`connector_token`), checked against `CONNECTOR_TOKEN_ISSUER`,
//! `CONNECTOR_TOKEN_AUDIENCE` and `CONNECTOR_TOKEN_PUBLIC_KEYS`; Macro's own
//! session and API tokens are refused. `macro_aws_config` reads
//! `LOCAL_AWS_URL`.

#[cfg(test)]
mod test;

use std::path::PathBuf;
use std::time::Duration;

use connector_core::model::Secret;
use connector_core::service::{RateLimit, RateLimits};
use connector_outbound::system::{CallbackForward, SessionPrefix};
use connector_token::{KeyError, PublicKey, Verifier};
pub use macro_env::Environment;
use macro_env_var::env_vars;
use serde::Deserialize;
use service_urls::Url;

env_vars! {
    /// The connector's own Postgres (not macrodb). A secret.
    pub struct ConnectorDatabaseUrl;
    /// The KMS key the vault generates data keys under: an ID, ARN or alias
    /// made by infrastructure.
    pub struct ConnectorKmsKeyId;
    /// The HMAC key the event webhooks to Macro are signed with. The deploy
    /// generates it and writes the same value to the connector's and the
    /// harness's Doppler. A secret.
    pub struct ConnectorEventsSigningSecret;
}

/// What `macro_config` loads. Every field without a default is required.
#[derive(macro_config::MacroConfig)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub struct Config {
    /// `local`, `dev` or `prod`. Unset is production, as in every Macro service.
    #[macro_config_default(Environment::new_or_prod())]
    pub environment: Environment,
    /// The private API's port (Macro's network only).
    #[macro_config_default(8080)]
    pub port: u16,
    /// The public port: hosted connect pages, OAuth callback, CIMD documents.
    #[macro_config_default(18080)]
    pub public_port: u16,
    /// The connector database.
    pub connector_database_url: ConnectorDatabaseUrl,
    /// Connections in the repositories' pool.
    #[macro_config_default(10)]
    pub database_max_connections: u32,
    /// Connections in the refresh lock's own pool: one per connection
    /// refreshing on this instance at once (same-connection waiters wait in
    /// memory).
    #[macro_config_default(20)]
    pub refresh_lock_max_connections: u32,
    /// The vault's KMS key.
    pub connector_kms_key_id: ConnectorKmsKeyId,
    pub connector_events_signing_secret: ConnectorEventsSigningSecret,
    /// Secrets Manager secret names or ARNs holding the secrets JSON
    /// (`connector_outbound::secrets`), as a JSON array; merged. Required
    /// unless `CONNECTOR_LOCAL_SECRETS_FILE` is set.
    pub connector_secret_ids: Option<Vec<String>>,
    /// Local development only: read the secrets JSON from this file instead
    /// of Secrets Manager. Refused unless `ENVIRONMENT=local`.
    pub connector_local_secrets_file: Option<PathBuf>,
    /// The per-customer CIMD partitions this deployment serves at
    /// `/v1/oauth/clients/{partition}/client-metadata.json`, as a JSON array
    /// of 32-hex strings. Unset is none.
    #[macro_config_default(Vec::new())]
    pub connector_cimd_partitions: Vec<CimdPartition>,
    /// What every session ID, and so every OAuth `state`, starts with: 1 to
    /// 32 of `A-Z a-z 0-9 _ -`. For a run behind dev's state forward, which
    /// sends a callback here when its `state` starts with this. Unset is none.
    pub connector_session_prefix: Option<String>,
    /// Local development and dev only: `<key>:<port>` of dev's callback
    /// forward (`connector_outbound::system::CallbackForward`). Every OAuth
    /// `state` then starts `fwd.<key>.<port>.`, so the old dev Macro
    /// Connect's `/v1/oauth/callback` sends the browser on to this run (dev's
    /// own deployment uses `connectordev:443`). Refused when
    /// `ENVIRONMENT=prod`.
    pub connector_callback_forward: Option<String>,
    /// Local development and dev only: more origins (besides
    /// `AppServiceUrl`) a connect may send the browser back to, as a JSON
    /// array of bare origins (`https://host[:port]`, no path), e.g. a local
    /// Macro stack tested against dev's deployment. Unset is none. Refused
    /// when `ENVIRONMENT=prod`.
    #[macro_config_default(Vec::new())]
    pub connector_extra_callback_origins: Vec<String>,
    /// The `iss` every caller's connector token must carry: the minting
    /// service's name (e.g. `authentication-service-dev.macro.com`).
    pub connector_token_issuer: String,
    /// The `aud` every caller's connector token must carry: this
    /// deployment (`connector-service-<env>`), so a token minted for another
    /// environment never verifies here.
    pub connector_token_audience: String,
    /// The public keys connector tokens are signed with, as a JSON array of
    /// `{"kid": "...", "pem": "-----BEGIN PUBLIC KEY-----..."}`. A new key is
    /// added here before the signer switches to it. A kid starting
    /// `devtest-` is a dev test key (local stacks minting against deployed
    /// dev): it verifies only test users (`macro|<name>@example.com`) and is
    /// refused when `ENVIRONMENT=prod`.
    pub connector_token_public_keys: Vec<PublicKey>,
    /// `macro_aws_config`'s LocalStack endpoint. Read here only to refuse it
    /// unless `ENVIRONMENT=local`.
    pub local_aws_url: Option<String>,
    /// How long a connect session stays usable.
    #[macro_config_default(600)]
    pub session_ttl_secs: u64,
    /// A token expiring within this is refreshed before a call.
    #[macro_config_default(120)]
    pub refresh_early_secs: u64,
    /// Seconds between `Housekeeping::refresh_due` rounds.
    #[macro_config_default(60)]
    pub refresh_interval_secs: u64,
    /// `refresh_due`'s horizon: refresh tokens expiring within this.
    #[macro_config_default(900)]
    pub refresh_horizon_secs: u64,
    /// Connections `refresh_due` takes per round.
    #[macro_config_default(100)]
    pub refresh_batch: usize,
    /// Seconds between `Housekeeping::expire_sessions` rounds.
    #[macro_config_default(60)]
    pub expire_interval_secs: u64,
    /// Seconds between webhook delivery rounds.
    #[macro_config_default(5)]
    pub deliver_interval_secs: u64,
    /// Outbox rows a delivery round takes.
    #[macro_config_default(100)]
    pub deliver_batch: usize,
    /// Proxied calls one user may burst to, per instance.
    #[macro_config_default(200)]
    pub rate_user_burst: u32,
    /// Proxied calls a second one user gets back, per instance (0: no limit).
    #[macro_config_default(20)]
    pub rate_user_per_sec: u32,
    /// Proxied calls one connection may burst to, per instance.
    #[macro_config_default(100)]
    pub rate_connection_burst: u32,
    /// Proxied calls a second one connection gets back, per instance (0: no limit).
    #[macro_config_default(10)]
    pub rate_connection_per_sec: u32,
}

impl Config {
    /// Loads from `APP_SECRETS_JSON` or the environment; a missing required
    /// value is an error naming it.
    pub fn from_env() -> Result<Self, macro_config::MacroConfigError> {
        macro_config::ConfigLoader::load::<Config>()
    }
}

/// What `connector_service migrate` loads: the database only, so the
/// one-off migration task needs no KMS, secrets or token configuration.
#[derive(macro_config::MacroConfig)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub struct MigrateConfig {
    /// As in [`Config`].
    #[macro_config_default(Environment::new_or_prod())]
    pub environment: Environment,
    /// The connector database.
    pub connector_database_url: ConnectorDatabaseUrl,
}

impl MigrateConfig {
    /// Loads from `APP_SECRETS_JSON` or the environment; a missing database
    /// URL is an error naming it.
    pub fn from_env() -> Result<Self, macro_config::MacroConfigError> {
        macro_config::ConfigLoader::load::<MigrateConfig>()
    }
}

/// Where provider and service secrets come from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SecretsSource {
    /// AWS Secrets Manager, these secret IDs merged.
    Aws(Vec<String>),
    /// A local file: `ENVIRONMENT=local` only.
    LocalFile(PathBuf),
}

/// A per-customer CIMD partition: 32 lowercase hex characters (Macro
/// Connect's hash of the customer ID).
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(try_from = "String")]
pub struct CimdPartition(String);

impl CimdPartition {
    /// The partition as it appears in the URL path.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for CimdPartition {
    type Error = ConfigError;

    fn try_from(text: String) -> Result<Self, ConfigError> {
        let is_hex = text
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
        if text.len() != CIMD_PARTITION_LENGTH || !is_hex {
            return Err(ConfigError::CimdPartition(text));
        }
        Ok(CimdPartition(text))
    }
}

const CIMD_PARTITION_LENGTH: usize = 32;

/// One scheduled job's cadence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Every {
    /// Time between the starts of two rounds (a slow round delays the next).
    pub interval: Duration,
    /// Items a round takes.
    pub batch: usize,
}

/// The configuration, checked.
#[derive(Clone, Debug)]
pub struct Settings {
    pub environment: Environment,
    pub private_port: u16,
    pub public_port: u16,
    pub database_url: String,
    pub database_max_connections: u32,
    pub refresh_lock_max_connections: u32,
    pub kms_key_id: String,
    /// Signs the event webhooks to Macro.
    pub events_signing_secret: Secret,
    pub secrets: SecretsSource,
    pub cimd_partitions: Vec<CimdPartition>,
    pub session_prefix: Option<SessionPrefix>,
    pub callback_forward: Option<CallbackForward>,
    /// `CONNECTOR_EXTRA_CALLBACK_ORIGINS`, checked: callback origins besides
    /// `AppServiceUrl` (never in production).
    pub extra_callback_origins: Vec<Url>,
    /// Checks every caller's connector token.
    pub token_verifier: Verifier,
    pub session_ttl_secs: u64,
    pub refresh_early_secs: u64,
    pub refresh_horizon_secs: u64,
    pub rate_limits: RateLimits,
    pub refresh: Every,
    pub expire: Every,
    pub deliver: Every,
}

/// A configuration that loads but can't be used. Never quotes a secret.
#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error(
        "CONNECTOR_LOCAL_SECRETS_FILE is for local development only and is refused when \
         ENVIRONMENT is {0:?}; hosted deployments read Secrets Manager (CONNECTOR_SECRET_IDS)"
    )]
    LocalSecretsInHostedEnvironment(Environment),
    #[error("LOCAL_AWS_URL (LocalStack) is refused when ENVIRONMENT is {0:?}")]
    LocalAwsInHostedEnvironment(Environment),
    #[error("set both CONNECTOR_LOCAL_SECRETS_FILE and CONNECTOR_SECRET_IDS: pick one")]
    TwoSecretsSources,
    #[error(
        "missing required value: CONNECTOR_SECRET_IDS (or, with ENVIRONMENT=local only, \
         CONNECTOR_LOCAL_SECRETS_FILE)"
    )]
    NoSecretsSource,
    #[error("CONNECTOR_CIMD_PARTITIONS: {0:?} is not 32 lowercase hex characters")]
    CimdPartition(String),
    #[error("CONNECTOR_SESSION_PREFIX: {0}")]
    SessionPrefix(#[from] connector_outbound::system::SessionPrefixError),
    #[error(
        "CONNECTOR_CALLBACK_FORWARD is for local development and dev only and is refused \
         in production"
    )]
    CallbackForwardInProduction,
    #[error("CONNECTOR_CALLBACK_FORWARD: {0}")]
    CallbackForward(#[from] connector_outbound::system::CallbackForwardError),
    #[error(
        "CONNECTOR_EXTRA_CALLBACK_ORIGINS is for local development and dev only and is refused \
         in production"
    )]
    ExtraCallbackOriginsInProduction,
    #[error(
        "CONNECTOR_EXTRA_CALLBACK_ORIGINS: {0:?} is not a bare origin (https://host[:port], or \
         http:// locally or on localhost / 127.0.0.1; no path, query or credentials)"
    )]
    ExtraCallbackOrigin(String),
    #[error("{0} must be greater than zero")]
    Zero(&'static str),
    #[error(
        "CONNECTOR_TOKEN_PUBLIC_KEYS: kid {0:?} is a dev test key (`devtest-`) and is refused \
         in production"
    )]
    DevTestKeyInProduction(String),
    #[error("CONNECTOR_TOKEN_ISSUER, CONNECTOR_TOKEN_AUDIENCE or CONNECTOR_TOKEN_PUBLIC_KEYS: {0}")]
    Tokens(#[from] KeyError),
    #[error(
        "OVERRIDE_CONNECTOR_HOSTED_URL: the hosted origin {hosted} differs from the public origin \
         {public}; that is for local development and dev only and is refused in production"
    )]
    HostedOriginInProduction { hosted: String, public: String },
    #[error("PORT and PUBLIC_PORT must differ: the private API never shares the public listener")]
    SamePort,
}

impl Config {
    /// Checks the loaded values. Run once at startup; the error stops the boot.
    pub fn settings(&self) -> Result<Settings, ConfigError> {
        let hosted = is_hosted(self.environment);
        if hosted && self.local_aws_url.is_some() {
            return Err(ConfigError::LocalAwsInHostedEnvironment(self.environment));
        }
        if self.port == self.public_port {
            return Err(ConfigError::SamePort);
        }

        let secrets = self.secrets_source()?;
        let session_prefix = self
            .connector_session_prefix
            .clone()
            .map(SessionPrefix::try_from)
            .transpose()?;
        let production = matches!(self.environment, Environment::Production);
        if production && self.connector_callback_forward.is_some() {
            return Err(ConfigError::CallbackForwardInProduction);
        }
        let callback_forward = self
            .connector_callback_forward
            .clone()
            .map(CallbackForward::try_from)
            .transpose()?;

        if production && !self.connector_extra_callback_origins.is_empty() {
            return Err(ConfigError::ExtraCallbackOriginsInProduction);
        }
        let extra_callback_origins = self
            .connector_extra_callback_origins
            .iter()
            .map(|text| bare_origin(text, self.environment))
            .collect::<Result<Vec<_>, _>>()?;

        let every = |interval_secs: u64, batch: usize, names: (&'static str, &'static str)| {
            if interval_secs == 0 {
                return Err(ConfigError::Zero(names.0));
            }
            if batch == 0 {
                return Err(ConfigError::Zero(names.1));
            }
            Ok(Every {
                interval: Duration::from_secs(interval_secs),
                batch,
            })
        };
        let refresh = every(
            self.refresh_interval_secs,
            self.refresh_batch,
            ("REFRESH_INTERVAL_SECS", "REFRESH_BATCH"),
        )?;
        // expire_sessions takes no batch; the core bounds its own.
        let expire = every(
            self.expire_interval_secs,
            1,
            ("EXPIRE_INTERVAL_SECS", "EXPIRE_INTERVAL_SECS"),
        )?;
        let deliver = every(
            self.deliver_interval_secs,
            self.deliver_batch,
            ("DELIVER_INTERVAL_SECS", "DELIVER_BATCH"),
        )?;

        if production
            && let Some(key) = self
                .connector_token_public_keys
                .iter()
                .find(|key| key.kid.starts_with(DEV_TEST_KID_PREFIX))
        {
            return Err(ConfigError::DevTestKeyInProduction(key.kid.clone()));
        }
        let token_verifier = Verifier::new(
            self.connector_token_issuer.clone(),
            self.connector_token_audience.clone(),
            &self.connector_token_public_keys,
        )?
        .restrict_kids(DEV_TEST_KID_PREFIX, is_test_subject);

        Ok(Settings {
            environment: self.environment,
            private_port: self.port,
            public_port: self.public_port,
            database_url: self.connector_database_url.as_ref().to_owned(),
            database_max_connections: self.database_max_connections,
            refresh_lock_max_connections: self.refresh_lock_max_connections,
            kms_key_id: self.connector_kms_key_id.as_ref().to_owned(),
            events_signing_secret: Secret(self.connector_events_signing_secret.as_ref().to_owned()),
            secrets,
            cimd_partitions: self.connector_cimd_partitions.clone(),
            session_prefix,
            callback_forward,
            extra_callback_origins,
            token_verifier,
            session_ttl_secs: self.session_ttl_secs,
            refresh_early_secs: self.refresh_early_secs,
            refresh_horizon_secs: self.refresh_horizon_secs,
            rate_limits: RateLimits {
                per_user: RateLimit {
                    burst: self.rate_user_burst,
                    per_sec: self.rate_user_per_sec,
                },
                per_connection: RateLimit {
                    burst: self.rate_connection_burst,
                    per_sec: self.rate_connection_per_sec,
                },
            },
            refresh,
            expire,
            deliver,
        })
    }

    /// The local file only when asked for explicitly and only locally; never
    /// a fallback for Secrets Manager.
    fn secrets_source(&self) -> Result<SecretsSource, ConfigError> {
        let local_file = self.connector_local_secrets_file.as_ref();
        let secret_ids = self
            .connector_secret_ids
            .as_ref()
            .filter(|ids| !ids.is_empty());

        match (local_file, secret_ids) {
            (Some(_), _) if is_hosted(self.environment) => Err(
                ConfigError::LocalSecretsInHostedEnvironment(self.environment),
            ),
            (Some(_), Some(_)) => Err(ConfigError::TwoSecretsSources),
            (Some(path), None) => Ok(SecretsSource::LocalFile(path.clone())),
            (None, Some(ids)) => Ok(SecretsSource::Aws(ids.clone())),
            (None, None) => Err(ConfigError::NoSecretsSource),
        }
    }
}

/// The origin hosted pages are linked on when it differs from the public
/// one (`None` when equal): behind dev's callback forward, in dev's
/// deployment and a local run overriding `ConnectorHostedUrl`. Refused when
/// `ENVIRONMENT=prod`, like the other dev-only settings.
pub fn hosted_origin(
    environment: Environment,
    hosted: Url,
    public: &Url,
) -> Result<Option<Url>, ConfigError> {
    if hosted == *public {
        return Ok(None);
    }
    if matches!(environment, Environment::Production) {
        return Err(ConfigError::HostedOriginInProduction {
            hosted: hosted.to_string(),
            public: public.to_string(),
        });
    }
    Ok(Some(hosted))
}

/// What the kid of a dev test signing key starts with: a key local stacks
/// mint connector tokens with against deployed dev, never trusted in prod.
const DEV_TEST_KID_PREFIX: &str = "devtest-";

/// The only subjects a dev test key may act for: test users,
/// `macro|<name>@example.com`. Real dev users' grants stay out of reach of
/// whoever holds the test key's private half.
fn is_test_subject(subject: &str) -> bool {
    subject
        .strip_prefix("macro|")
        .and_then(|email| email.strip_suffix("@example.com"))
        .is_some_and(|name| !name.is_empty() && !name.contains('@'))
}

/// Anything but a local run.
fn is_hosted(environment: Environment) -> bool {
    !matches!(environment, Environment::Local)
}

/// `text` as an origin: `https://host[:port]` (`http` only locally or on a
/// loopback host) with
/// nothing after it but an optional `/`.
fn bare_origin(text: &str, environment: Environment) -> Result<Url, ConfigError> {
    let refused = || ConfigError::ExtraCallbackOrigin(text.to_owned());
    let url = Url::parse(text).map_err(|_| refused())?;
    let scheme_ok = match url.scheme() {
        "https" => true,
        // A loopback listener (the `connector client connect` CLI) anywhere
        // this is allowed; any http host only locally.
        "http" => {
            matches!(environment, Environment::Local)
                || matches!(url.host_str(), Some("localhost" | "127.0.0.1"))
        }
        _ => false,
    };
    if !scheme_ok
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.path() != "/"
        || url.query().is_some()
        || url.fragment().is_some()
        || text.trim_end_matches('/') != url.origin().ascii_serialization()
    {
        return Err(refused());
    }
    Ok(url)
}
