#[cfg(test)]
mod test;

use std::{ffi::OsString, fmt};

use macro_env::Environment;
use source_items::{audit::Mismatches, backfill::Backfill};
use sqlx::{
    PgPool,
    postgres::{PgConnectOptions, PgPoolOptions, PgSslMode},
};
use tracing::Subscriber;
use tracing_subscriber::{
    EnvFilter, Layer as _,
    filter::filter_fn,
    fmt::{MakeWriter, format::FmtSpan},
    layer::SubscriberExt as _,
};
use url::Url;

use crate::core::{AccessMode, SourceItemsStore};

// The us-east-1 RDS bundle also pinned by the database collector.
const RDS_CA: &[u8] = include_bytes!("outbound/rds-us-east-1-bundle.pem");
const DATABASE: &str = "macrodb";
const SECRET_ARN_PREFIX: &str = "arn:aws:secretsmanager:us-east-1:569036502058:secret:";

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum TargetError {
    Refused(String),
    Failed(String),
}

impl fmt::Display for TargetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Refused(reason) | Self::Failed(reason) => f.write_str(reason),
        }
    }
}

impl std::error::Error for TargetError {}

pub(crate) struct Target {
    environment: Environment,
    secret: &'static str,
}

impl Target {
    pub(crate) fn new(environment: Environment) -> Result<Self, TargetError> {
        let secret = match environment {
            Environment::Develop => "macro-db-dev",
            Environment::Production => "macro-db-prod",
            Environment::Local => {
                return Err(TargetError::Refused(
                    "this CLI requires dev or prod".to_owned(),
                ));
            }
        };
        Ok(Self {
            environment,
            secret,
        })
    }

    pub(crate) fn environment(&self) -> Environment {
        self.environment
    }

    #[tracing::instrument(
        name = "source_items.load_target",
        skip_all,
        fields(environment = %self.environment)
    )]
    pub(crate) async fn database_options(
        &self,
        access_mode: AccessMode,
    ) -> Result<PgConnectOptions, TargetError> {
        let aws = macro_aws_config::get_macro_aws_config().await;
        if aws.endpoint_url().is_some() {
            return Err(TargetError::Refused(
                "AWS endpoint overrides are unsupported".to_owned(),
            ));
        }

        // Keep the operator credential chain but omit the service profile
        // provider, which could supply a separate Secrets Manager endpoint.
        let scoped =
            macro_aws_config::SdkConfig::builder()
                .region(aws.region().cloned())
                .behavior_version(aws.behavior_version().ok_or_else(|| {
                    TargetError::Failed("missing AWS behavior version".to_owned())
                })?)
                .credentials_provider(aws.credentials_provider().ok_or_else(|| {
                    TargetError::Failed("missing AWS credentials provider".to_owned())
                })?)
                .build();
        let client = aws_sdk_secretsmanager::Client::new(&scoped);
        let secret_arn = format!("{SECRET_ARN_PREFIX}{}", self.secret);
        let response = client
            .get_secret_value()
            .secret_id(&secret_arn)
            .send()
            .await
            .map_err(|_| {
                TargetError::Failed(format!(
                    "could not read {} from Secrets Manager",
                    self.secret
                ))
            })?;
        if response.name() != Some(self.secret)
            || !response
                .arn()
                .is_some_and(|arn| self.matches_secret_arn(arn))
        {
            return Err(TargetError::Refused(format!(
                "unexpected Secrets Manager secret for {}",
                self.environment
            )));
        }
        let value = response.secret_string().ok_or_else(|| {
            TargetError::Refused("database secret has no string value".to_owned())
        })?;

        self.parse_database_options(value, access_mode)
    }

    fn matches_secret_arn(&self, arn: &str) -> bool {
        arn.strip_prefix(SECRET_ARN_PREFIX)
            .and_then(|resource| resource.strip_prefix(self.secret))
            .and_then(|suffix| suffix.strip_prefix('-'))
            .is_some_and(|suffix| {
                suffix.len() == 6 && suffix.bytes().all(|byte| byte.is_ascii_alphanumeric())
            })
    }

    fn parse_database_options(
        &self,
        value: &str,
        access_mode: AccessMode,
    ) -> Result<PgConnectOptions, TargetError> {
        let url = Url::parse(value).map_err(|_| {
            TargetError::Refused("invalid PostgreSQL URL in database secret".to_owned())
        })?;
        let Some(host) = url.host_str().filter(|host| {
            host.strip_suffix(".us-east-1.rds.amazonaws.com")
                .and_then(|instance| instance.split_once('.'))
                .is_some_and(|(label, suffix)| {
                    label == self.secret
                        && !suffix.is_empty()
                        && suffix.bytes().all(|byte| byte.is_ascii_alphanumeric())
                })
        }) else {
            return Err(TargetError::Refused(format!(
                "database secret does not point to the {} RDS primary",
                self.environment
            )));
        };
        let Some(password) = url.password().filter(|password| !password.is_empty()) else {
            return Err(TargetError::Refused(
                "database secret is missing a PostgreSQL password".to_owned(),
            ));
        };
        if !(matches!(url.scheme(), "postgres" | "postgresql")
            && url.port().unwrap_or(5432) == 5432
            && url.path().strip_prefix('/') == Some(DATABASE)
            && !url.username().is_empty()
            && matches!(url.query(), None | Some("sslmode=require"))
            && url.fragment().is_none())
        {
            return Err(TargetError::Refused(
                "database secret has unsupported connection fields".to_owned(),
            ));
        }

        // Decode only the credentials. SQLx never parses the URL or reads a
        // pgpass file, and the startup guard has already rejected PG* vars.
        let username = urlencoding::decode(url.username()).map_err(|_| {
            TargetError::Refused("invalid username encoding in database secret".to_owned())
        })?;
        let password = urlencoding::decode(password).map_err(|_| {
            TargetError::Refused("invalid password encoding in database secret".to_owned())
        })?;
        let mut options = PgConnectOptions::new_without_pgpass()
            .host(host)
            .port(5432)
            .username(&username)
            .password(&password)
            .database(DATABASE)
            .ssl_mode(PgSslMode::VerifyFull)
            .ssl_root_cert_from_pem(RDS_CA.to_vec())
            .application_name("source_items");
        if access_mode == AccessMode::ReadOnly {
            options = options.options([("default_transaction_read_only", "on")]);
        }

        Ok(options)
    }
}

pub(crate) fn check_process_overrides(
    keys: impl IntoIterator<Item = OsString>,
) -> Result<(), TargetError> {
    for key in keys {
        let key = key.to_string_lossy();
        if key.starts_with("PG")
            || key.starts_with("AWS_ENDPOINT_URL")
            || matches!(
                key.as_ref(),
                "DATABASE_URL" | "LOCAL_AWS_URL" | "LOG_SENSITIVE_BODIES"
            )
        {
            return Err(TargetError::Refused(format!(
                "unset {key:?} to use the selected deployment's configuration"
            )));
        }
    }
    Ok(())
}

#[tracing::instrument(name = "source_items.connect", skip_all)]
pub(crate) async fn connect(options: PgConnectOptions) -> Result<PgPool, TargetError> {
    PgPoolOptions::new()
        .min_connections(1)
        .max_connections(1)
        .connect_with(options)
        .await
        .map_err(|_| TargetError::Failed("could not connect to the selected database".to_owned()))
}

pub(crate) struct PgSourceItemsStore {
    pool: PgPool,
}

impl PgSourceItemsStore {
    pub(crate) fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

impl SourceItemsStore for PgSourceItemsStore {
    type Error = sqlx::Error;

    async fn audit(&self) -> Result<Mismatches, Self::Error> {
        source_items::audit::run(&self.pool).await
    }

    async fn backfill(&self) -> Result<Backfill, Self::Error> {
        source_items::backfill::run(&self.pool).await
    }
}

pub(crate) fn subscriber(
    operator_filter: EnvFilter,
    diagnostics: impl for<'a> MakeWriter<'a> + Send + Sync + 'static,
) -> impl Subscriber + Send + Sync {
    // Apply this filter independently of RUST_LOG. Credential and transport
    // diagnostics may include raw responses, so only emit this CLI's events.
    let cli_target = filter_fn(|metadata| {
        let target = metadata.target();
        target == "source_items" || target.starts_with("source_items::")
    });
    tracing_subscriber::registry().with(
        tracing_subscriber::fmt::layer()
            .with_writer(diagnostics)
            .with_span_events(FmtSpan::CLOSE)
            .with_filter(operator_filter)
            .with_filter(cli_target),
    )
}
