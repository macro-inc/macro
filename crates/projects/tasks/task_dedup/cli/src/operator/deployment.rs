//! Deployment-bound database, Secrets Manager and lexical configuration.

#[cfg(test)]
#[path = "deployment/test.rs"]
mod test;

use std::ffi::OsString;
use std::fmt;

use anyhow::{Context as _, Result, bail, ensure};
use macro_env::Environment;
use macro_env_var::env_var;
use service_urls::{GoogleGenerativeAiApiUrl, LexicalServiceUrl};
use sqlx::{
    PgPool,
    postgres::{PgConnectOptions, PgPoolOptions, PgSslMode},
};
use tracing::Subscriber;
use tracing_subscriber::{
    EnvFilter, Layer as _, filter::filter_fn, fmt::MakeWriter, layer::SubscriberExt as _,
};
use url::Url;

const DATABASE: &str = "macrodb";
const DATABASE_PORT: u16 = 5432;
const REGION: &str = "us-east-1";
const SECRET_ARN_PREFIX: &str = "arn:aws:secretsmanager:us-east-1:569036502058:secret:";
// Pinned us-east-1 RDS CA bundle, also used by the formula-cell backfill.
const RDS_CA: &[u8] = include_bytes!("rds-us-east-1-bundle.pem");

env_var! { struct InternalApiSecretKey; }

/// The command could not verify that the resolved target matches the deployment.
#[derive(Debug)]
pub(crate) struct RejectedTarget;

impl fmt::Display for RejectedTarget {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("selected deployment could not be verified")
    }
}

/// Reject ambient configuration that can redirect connections or expose content.
pub(crate) fn check_process_overrides(
    environment: Environment,
    keys: impl IntoIterator<Item = OsString>,
) -> Result<()> {
    for key in keys {
        let key = key.to_string_lossy();
        let postgres = key.starts_with("PG");
        let deployment_override = !matches!(environment, Environment::Local)
            && (key.starts_with("AWS_ENDPOINT_URL")
                || matches!(
                    key.as_ref(),
                    "DATABASE_URL"
                        | "LOCAL_AWS_URL"
                        | "INTERNAL_API_SECRET_KEY"
                        | "OPENAI_BASE_URL"
                        | "OPENAI_API_BASE"
                        | "OPENAI_ORG_ID"
                        | "OPENAI_PROJECT_ID"
                ));
        // Local lexical access uses HTTP, so a process proxy could receive its key.
        let local_proxy = matches!(environment, Environment::Local)
            && ["HTTP_PROXY", "ALL_PROXY"]
                .iter()
                .any(|name| key.eq_ignore_ascii_case(name));
        if postgres
            || deployment_override
            || local_proxy
            || matches!(
                key.as_ref(),
                "LOG_SENSITIVE_BODIES"
                    | LexicalServiceUrl::OVERRIDE_ENV_VAR_NAME
                    | GoogleGenerativeAiApiUrl::OVERRIDE_ENV_VAR_NAME
            )
        {
            bail!("unset {key:?} to use the selected deployment safely");
        }
    }

    Ok(())
}

/// Database and lexical endpoints with credentials from the selected deployment.
pub(crate) struct Target {
    environment: Environment,
    secrets: Option<aws_sdk_secretsmanager::Client>,
}

impl Target {
    /// Build a Secrets Manager client for dev/prod. The local stack uses no AWS client.
    pub(crate) async fn new(environment: Environment) -> Result<Self> {
        let secrets = match environment {
            Environment::Local => None,
            Environment::Develop | Environment::Production => {
                let aws = macro_aws_config::get_macro_aws_config().await;
                if aws.endpoint_url().is_some() {
                    return Err(anyhow::anyhow!("AWS endpoint overrides are unsupported")
                        .context(RejectedTarget));
                }

                // Retain the operator credential chain without inheriting a
                // service endpoint or configuration profile from the SDK.
                let config = macro_aws_config::SdkConfig::builder()
                    .region(aws_sdk_secretsmanager::config::Region::new(REGION))
                    .behavior_version(
                        aws.behavior_version()
                            .context("missing AWS behavior version")?,
                    )
                    .credentials_provider(
                        aws.credentials_provider()
                            .context("missing AWS credentials provider")?,
                    )
                    .build();

                Some(aws_sdk_secretsmanager::Client::new(&config))
            }
        };

        Ok(Self {
            environment,
            secrets,
        })
    }

    /// Resolve and validate connection parameters without connecting to PostgreSQL.
    pub(crate) async fn database_options(
        &self,
        application_name: &str,
        read_only: bool,
    ) -> Result<PgConnectOptions> {
        let options = match &self.secrets {
            Some(_) => {
                let name = database_secret(self.environment)?;
                let value = self.secret(name).await?;
                remote_database_options(&value, name)?
            }
            None => PgConnectOptions::new_without_pgpass()
                .host("127.0.0.1")
                .port(DATABASE_PORT)
                .username("user")
                .password("password")
                .database(DATABASE)
                .ssl_mode(PgSslMode::Disable),
        };

        Ok(session_options(options, application_name, read_only))
    }

    /// Return the deployment's fixed lexical endpoint.
    pub(crate) fn lexical_url(&self) -> LexicalServiceUrl {
        LexicalServiceUrl::default_for_environment(self.environment)
    }

    /// Resolve the credential for the deployment's lexical endpoint.
    pub(crate) async fn lexical_key(&self) -> Result<String> {
        let name = match self.environment {
            Environment::Local => {
                return Ok(InternalApiSecretKey::new()?.to_string());
            }
            Environment::Develop => "document-storage-service-auth-key-dev",
            Environment::Production => "document-storage-service-auth-key-prod",
        };
        self.secret(name).await
    }

    /// Read an account-scoped secret from the selected remote deployment.
    pub(crate) async fn secret(&self, name: &str) -> Result<String> {
        let client = self
            .secrets
            .as_ref()
            .context("missing Secrets Manager client")?;
        read_secret(client, name).await
    }
}

fn database_secret(environment: Environment) -> Result<&'static str> {
    match environment {
        Environment::Develop => Ok("macro-db-dev"),
        Environment::Production => Ok("macro-db-prod"),
        Environment::Local => bail!("the local stack does not use an RDS secret"),
    }
}

fn matches_secret_arn(arn: &str, name: &str) -> bool {
    arn.strip_prefix(SECRET_ARN_PREFIX)
        .and_then(|resource| resource.strip_prefix(name))
        .and_then(|suffix| suffix.strip_prefix('-'))
        .is_some_and(|suffix| {
            suffix.len() == 6 && suffix.bytes().all(|byte| byte.is_ascii_alphanumeric())
        })
}

async fn read_secret(client: &aws_sdk_secretsmanager::Client, name: &str) -> Result<String> {
    let response = client
        .get_secret_value()
        .secret_id(format!("{SECRET_ARN_PREFIX}{name}"))
        .send()
        .await
        .map_err(|_| anyhow::anyhow!("could not read {name} from Secrets Manager"))?;
    if response.name() != Some(name)
        || !response
            .arn()
            .is_some_and(|arn| matches_secret_arn(arn, name))
    {
        return Err(
            anyhow::anyhow!("unexpected Secrets Manager secret for {name}").context(RejectedTarget),
        );
    }

    response
        .secret_string()
        .filter(|value| !value.is_empty())
        .map(ToOwned::to_owned)
        .with_context(|| format!("missing value for secret {name}"))
}

fn remote_database_options(value: &str, name: &str) -> Result<PgConnectOptions> {
    parse_remote_database_options(value, name).context(RejectedTarget)
}

fn parse_remote_database_options(value: &str, name: &str) -> Result<PgConnectOptions> {
    let url = Url::parse(value)
        .map_err(|_| anyhow::anyhow!("invalid PostgreSQL URL in database secret"))?;
    let host = url
        .host_str()
        .filter(|host| {
            host.strip_suffix(".us-east-1.rds.amazonaws.com")
                .and_then(|instance| instance.split_once('.'))
                .is_some_and(|(label, suffix)| {
                    label == name
                        && !suffix.is_empty()
                        && suffix.bytes().all(|byte| byte.is_ascii_alphanumeric())
                })
        })
        .with_context(|| format!("database secret does not point to the {name} RDS primary"))?;
    let password = url
        .password()
        .filter(|password| !password.is_empty())
        .context("database secret is missing a PostgreSQL password")?;
    ensure!(
        matches!(url.scheme(), "postgres" | "postgresql")
            && url.port().unwrap_or(DATABASE_PORT) == DATABASE_PORT
            && url.path().strip_prefix('/') == Some(DATABASE)
            && !url.username().is_empty()
            && matches!(url.query(), None | Some("sslmode=require"))
            && url.fragment().is_none(),
        "database secret has unsupported connection fields",
    );

    // Build SQLx options directly, so the URL cannot supply TLS or startup options.
    let username = urlencoding::decode(url.username())
        .map_err(|_| anyhow::anyhow!("invalid username encoding in database secret"))?;
    let password = urlencoding::decode(password)
        .map_err(|_| anyhow::anyhow!("invalid password encoding in database secret"))?;
    Ok(PgConnectOptions::new_without_pgpass()
        .host(host)
        .port(DATABASE_PORT)
        .username(&username)
        .password(&password)
        .database(DATABASE)
        .ssl_mode(PgSslMode::VerifyFull)
        .ssl_root_cert_from_pem(RDS_CA.to_vec()))
}

fn session_options(
    options: PgConnectOptions,
    application_name: &str,
    read_only: bool,
) -> PgConnectOptions {
    let options = options.application_name(application_name);
    if read_only {
        options.options([("default_transaction_read_only", "on")])
    } else {
        options
    }
}

/// Connect using the validated target, without exposing credentials in errors.
pub(crate) async fn connect(options: PgConnectOptions) -> Result<PgPool> {
    PgPoolOptions::new()
        .connect_with(options)
        .await
        .map_err(|_| anyhow::anyhow!("could not connect to the selected database"))
}

/// Configure tracing with an independent allowlist for this binary's events.
pub(crate) fn subscriber(
    cli_target: &'static str,
    operator_filter: EnvFilter,
    diagnostics: impl for<'a> MakeWriter<'a> + Send + Sync + 'static,
) -> impl Subscriber + Send + Sync {
    let cli_only = filter_fn(move |metadata| {
        let target = metadata.target();
        target == cli_target
            || target
                .strip_prefix(cli_target)
                .is_some_and(|rest| rest.starts_with("::"))
    });

    tracing_subscriber::registry().with(
        tracing_subscriber::fmt::layer()
            .with_writer(diagnostics)
            .with_filter(operator_filter)
            .with_filter(cli_only),
    )
}
