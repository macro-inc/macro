#[cfg(test)]
mod test;

use std::ffi::OsString;

use anyhow::{bail, ensure};
use macro_env::Environment;
use sqlx::{
    PgPool,
    postgres::{PgConnectOptions, PgPoolOptions, PgSslMode},
};
use tracing::Subscriber;
use tracing_subscriber::{
    EnvFilter, Layer as _, filter::filter_fn, fmt::MakeWriter, layer::SubscriberExt as _,
};
use url::Url;

// The us-east-1 RDS bundle also pinned by the database collector.
const RDS_CA: &[u8] =
    include_bytes!("../backfill_markdown_content_location/rds-us-east-1-bundle.pem");
// Both the queue and the drain notification use the selected PostgreSQL pool.
pub(crate) const QUEUE: &str = "released_email_attachment_documents";
const DATABASE: &str = "macrodb";
const SECRET_ARN_PREFIX: &str = "arn:aws:secretsmanager:us-east-1:569036502058:secret:";

pub(crate) struct Target {
    pub(crate) environment: Environment,
    secret: &'static str,
}

impl Target {
    pub(crate) fn new(environment: Environment) -> anyhow::Result<Self> {
        let secret = match environment {
            Environment::Develop => "macro-db-dev",
            Environment::Production => "macro-db-prod",
            Environment::Local => bail!("this CLI requires dev or prod"),
        };
        Ok(Self {
            environment,
            secret,
        })
    }

    #[tracing::instrument(
        name = "orphaned_attachment_scan.load_target",
        skip_all,
        fields(environment = %self.environment)
    )]
    pub(crate) async fn database_options(&self, apply: bool) -> anyhow::Result<PgConnectOptions> {
        let aws = macro_aws_config::get_macro_aws_config().await;
        ensure!(
            aws.endpoint_url().is_none(),
            "AWS endpoint overrides are unsupported"
        );

        // Keep the operator credential chain but omit the service profile
        // provider, which could supply a separate Secrets Manager endpoint.
        let scoped = macro_aws_config::SdkConfig::builder()
            .region(aws.region().cloned())
            .behavior_version(
                aws.behavior_version()
                    .ok_or_else(|| anyhow::anyhow!("missing AWS behavior version"))?,
            )
            .credentials_provider(
                aws.credentials_provider()
                    .ok_or_else(|| anyhow::anyhow!("missing AWS credentials provider"))?,
            )
            .build();
        let client = aws_sdk_secretsmanager::Client::new(&scoped);
        let secret_arn = format!("{SECRET_ARN_PREFIX}{}", self.secret);
        let response = client
            .get_secret_value()
            .secret_id(&secret_arn)
            .send()
            .await
            .map_err(|_| anyhow::anyhow!("could not read {} from Secrets Manager", self.secret))?;
        ensure!(
            response.name() == Some(self.secret)
                && response
                    .arn()
                    .is_some_and(|arn| self.matches_secret_arn(arn)),
            "unexpected Secrets Manager secret for {}",
            self.environment,
        );
        let value = response
            .secret_string()
            .ok_or_else(|| anyhow::anyhow!("database secret has no string value"))?;

        self.parse_database_options(value, apply)
    }

    fn matches_secret_arn(&self, arn: &str) -> bool {
        arn.strip_prefix(SECRET_ARN_PREFIX)
            .and_then(|resource| resource.strip_prefix(self.secret))
            .and_then(|suffix| suffix.strip_prefix('-'))
            .is_some_and(|suffix| {
                suffix.len() == 6 && suffix.bytes().all(|byte| byte.is_ascii_alphanumeric())
            })
    }

    fn parse_database_options(&self, value: &str, apply: bool) -> anyhow::Result<PgConnectOptions> {
        let url = Url::parse(value)
            .map_err(|_| anyhow::anyhow!("invalid PostgreSQL URL in database secret"))?;
        let Some(host) = url.host_str().filter(|host| {
            host.strip_suffix(".us-east-1.rds.amazonaws.com")
                .and_then(|instance| instance.split_once('.'))
                .is_some_and(|(label, suffix)| {
                    label == self.secret
                        && !suffix.is_empty()
                        && suffix.bytes().all(|byte| byte.is_ascii_alphanumeric())
                })
        }) else {
            bail!(
                "database secret does not point to the {} RDS primary",
                self.environment
            );
        };
        let Some(password) = url.password().filter(|password| !password.is_empty()) else {
            bail!("database secret is missing a PostgreSQL password");
        };
        ensure!(
            matches!(url.scheme(), "postgres" | "postgresql")
                && url.port().unwrap_or(5432) == 5432
                && url.path().strip_prefix('/') == Some(DATABASE)
                && !url.username().is_empty()
                && matches!(url.query(), None | Some("sslmode=require"))
                && url.fragment().is_none(),
            "database secret has unsupported connection fields",
        );

        // Decode only the credentials. SQLx never parses the URL or reads a
        // pgpass file, and the startup guard has already rejected PG* vars.
        let username = urlencoding::decode(url.username())
            .map_err(|_| anyhow::anyhow!("invalid username encoding in database secret"))?;
        let password = urlencoding::decode(password)
            .map_err(|_| anyhow::anyhow!("invalid password encoding in database secret"))?;
        let mut options = PgConnectOptions::new_without_pgpass()
            .host(host)
            .port(5432)
            .username(&username)
            .password(&password)
            .database(DATABASE)
            .ssl_mode(PgSslMode::VerifyFull)
            .ssl_root_cert_from_pem(RDS_CA.to_vec())
            .application_name("enqueue_orphaned_email_attachments");
        if !apply {
            options = options.options([("default_transaction_read_only", "on")]);
        }

        Ok(options)
    }
}

pub(crate) fn check_process_overrides(
    keys: impl IntoIterator<Item = OsString>,
) -> anyhow::Result<()> {
    for key in keys {
        let key = key.to_string_lossy();
        if key.starts_with("PG")
            || key.starts_with("AWS_ENDPOINT_URL")
            || key.ends_with("_QUEUE_URL")
            || key == "QUEUE_URL"
            || matches!(
                key.as_ref(),
                "DATABASE_URL" | "LOCAL_AWS_URL" | "LOG_SENSITIVE_BODIES"
            )
        {
            bail!("unset {key:?} to use the selected deployment's configuration");
        }
    }
    Ok(())
}

#[tracing::instrument(name = "orphaned_attachment_scan.connect", skip_all)]
pub(crate) async fn connect(options: PgConnectOptions) -> anyhow::Result<PgPool> {
    PgPoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await
        .map_err(|_| anyhow::anyhow!("could not connect to the selected database"))
}

pub(crate) fn subscriber(
    operator_filter: EnvFilter,
    diagnostics: impl for<'a> MakeWriter<'a> + Send + Sync + 'static,
) -> impl Subscriber + Send + Sync {
    // Apply this filter independently of RUST_LOG. Credential and transport
    // diagnostics may include raw responses, so only emit this CLI's events.
    let cli_target = filter_fn(|metadata| {
        let target = metadata.target();
        target == "enqueue_orphaned_email_attachments"
            || target.starts_with("enqueue_orphaned_email_attachments::")
            || target.starts_with("documents_core::released_attachments::orphans")
    });
    tracing_subscriber::registry().with(
        tracing_subscriber::fmt::layer()
            .with_writer(diagnostics)
            .with_filter(operator_filter)
            .with_filter(cli_target),
    )
}
