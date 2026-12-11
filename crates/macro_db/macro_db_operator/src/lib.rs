//! Hosted MacroDB access for operator CLIs run with the operator's own AWS
//! credentials: read the database URL from Secrets Manager, refuse a URL that
//! points anywhere but the named RDS instance, pin the RDS CA bundle, and keep
//! AWS SDK diagnostics out of the logs.

#[cfg(test)]
mod test;

use std::ffi::OsString;

use anyhow::{Context as _, bail, ensure};
use macro_aws_config::SdkConfig;
use sqlx::postgres::{PgConnectOptions, PgSslMode};
use tracing::Subscriber;
use tracing_subscriber::{
    EnvFilter, Layer as _, filter::filter_fn, layer::SubscriberExt as _,
    util::SubscriberInitExt as _,
};
use url::Url;

/// The us-east-1 RDS CA bundle, for CLIs that build their own connection options.
pub const RDS_CA_BUNDLE: &[u8] = include_bytes!("rds-us-east-1-bundle.pem");

/// Connection options for the MacroDB URL in `secret`, which must point at the
/// RDS instance named `instance` (the name of the secret that held it).
pub fn database_options(instance: &str, secret: &str) -> anyhow::Result<PgConnectOptions> {
    // Validate the raw URL before SQLx can interpret query parameters as
    // connection overrides (for example host, socket, or port).
    let url = Url::parse(secret)
        .map_err(|_| anyhow::anyhow!("invalid database URL in selected secret"))?;
    let matches_rds_instance = url
        .host_str()
        .and_then(|host| host.strip_suffix(".us-east-1.rds.amazonaws.com"))
        .and_then(|host| host.split_once('.'))
        .is_some_and(|(name, suffix)| {
            name == instance
                && !suffix.is_empty()
                && suffix.bytes().all(|byte| byte.is_ascii_alphanumeric())
        });
    ensure!(
        matches_rds_instance
            && matches!(url.scheme(), "postgres" | "postgresql")
            && url.port().unwrap_or(5432) == 5432
            && url.path() == "/macrodb"
            && !url.username().is_empty()
            && url.password().is_some_and(|password| !password.is_empty())
            && matches!(url.query(), None | Some("sslmode=require"))
            && url.fragment().is_none(),
        "database secret does not match the selected {instance} RDS target",
    );

    let options = secret
        .parse::<PgConnectOptions>()
        .map_err(|_| anyhow::anyhow!("invalid PostgreSQL options in selected secret"))?;
    Ok(options
        .ssl_mode(PgSslMode::VerifyFull)
        .ssl_root_cert_from_pem(RDS_CA_BUNDLE.to_vec()))
}

/// Refuses environment variables that could redirect the database or AWS
/// calls, plus the caller's own `extra` names.
pub fn check_process_overrides(
    keys: impl IntoIterator<Item = OsString>,
    extra: &[&str],
) -> anyhow::Result<()> {
    for key in keys {
        let key = key.to_string_lossy();
        if key.starts_with("PG")
            || key.starts_with("AWS_ENDPOINT_URL")
            || matches!(
                key.as_ref(),
                "LOG_SENSITIVE_BODIES" | "DATABASE_URL" | "LOCAL_AWS_URL"
            )
            || extra.contains(&key.as_ref())
        {
            bail!("unset {key} to use the selected deployment's configuration");
        }
    }

    Ok(())
}

/// The operator's AWS configuration, or `None` when it names an endpoint override.
pub async fn aws_config() -> anyhow::Result<Option<SdkConfig>> {
    let config = macro_aws_config::get_macro_aws_config().await;
    if config.endpoint_url().is_some() {
        return Ok(None);
    }

    // Share the standard operator credential chain. Leave service-specific
    // profile settings out so they cannot replace an AWS endpoint.
    let scoped = SdkConfig::builder()
        .region(config.region().cloned())
        .behavior_version(
            config
                .behavior_version()
                .context("missing AWS behavior version")?,
        )
        .credentials_provider(
            config
                .credentials_provider()
                .context("missing AWS credentials provider")?,
        )
        .build();
    Ok(Some(scoped))
}

pub async fn secret(
    client: &aws_sdk_secretsmanager::Client,
    name: &'static str,
) -> anyhow::Result<String> {
    let response = client
        .get_secret_value()
        .secret_id(name)
        .send()
        .await
        .map_err(|_| anyhow::anyhow!("could not read {name} from Secrets Manager"))?;
    ensure!(
        response.name() == Some(name),
        "unexpected secret returned for {name}",
    );
    response
        .secret_string()
        .filter(|value| !value.is_empty())
        .map(ToOwned::to_owned)
        .with_context(|| format!("missing value for secret {name}"))
}

/// Logs to stderr at `RUST_LOG` (default info), never from the AWS SDK.
pub fn init_tracing() {
    let operator_filter = EnvFilter::builder()
        .with_default_directive(tracing::Level::INFO.into())
        .from_env_lossy();
    subscriber(operator_filter).init();
}

fn subscriber(operator_filter: EnvFilter) -> impl Subscriber + Send + Sync {
    // The SDK may record response bodies. Apply this independent filter
    // even when RUST_LOG names SDK crates or individual call sites.
    let allow_target = filter_fn(|metadata| !metadata.target().starts_with("aws_"));
    tracing_subscriber::registry().with(
        tracing_subscriber::fmt::layer()
            .with_writer(std::io::stderr)
            .with_filter(operator_filter)
            .with_filter(allow_target),
    )
}
