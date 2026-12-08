#[cfg(test)]
mod test;

use std::ffi::OsString;

use anyhow::{bail, ensure};
use datastore_env_vars::DatabaseUrl;
use macro_env::Environment;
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
use url::{Host, Url};

// The us-east-1 RDS bundle also pinned by the database collector.
const RDS_CA: &[u8] = include_bytes!("outbound/rds-us-east-1-bundle.pem");
const DATABASE: &str = "macrodb";
const SECRET_ARN_PREFIX: &str = "arn:aws:secretsmanager:us-east-1:569036502058:secret:";

#[derive(Debug)]
pub(crate) enum TargetError {
    Refused(anyhow::Error),
    Failed(anyhow::Error),
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Target {
    Local,
    Remote {
        environment: Environment,
        secret: &'static str,
    },
}

impl Target {
    pub(crate) fn from_environment(environment: Environment) -> Self {
        match environment {
            Environment::Local => Self::Local,
            Environment::Develop => Self::Remote {
                environment,
                secret: "macro-db-dev",
            },
            Environment::Production => Self::Remote {
                environment,
                secret: "macro-db-prod",
            },
        }
    }

    #[tracing::instrument(name = "explain_access.load_target", skip_all)]
    pub(crate) async fn database_options(&self) -> Result<PgConnectOptions, TargetError> {
        match *self {
            Self::Local => {
                let url = DatabaseUrl::new()
                    .map_err(|error| TargetError::Failed(anyhow::anyhow!("{error}")))?;
                parse_local_database_options(url.as_ref()).map_err(TargetError::Refused)
            }
            Self::Remote {
                environment,
                secret,
            } => load_remote_database_options(environment, secret).await,
        }
    }
}

async fn load_remote_database_options(
    environment: Environment,
    secret: &'static str,
) -> Result<PgConnectOptions, TargetError> {
    let aws = macro_aws_config::get_macro_aws_config().await;
    if aws.endpoint_url().is_some() {
        return Err(TargetError::Refused(anyhow::anyhow!(
            "AWS endpoint overrides are unsupported"
        )));
    }

    // Keep the operator credential chain but omit the service profile
    // provider, which could supply a separate Secrets Manager endpoint.
    let behavior_version = aws
        .behavior_version()
        .ok_or_else(|| TargetError::Failed(anyhow::anyhow!("missing AWS behavior version")))?;
    let credentials_provider = aws
        .credentials_provider()
        .ok_or_else(|| TargetError::Failed(anyhow::anyhow!("missing AWS credentials provider")))?;
    let scoped = macro_aws_config::SdkConfig::builder()
        .region(aws.region().cloned())
        .behavior_version(behavior_version)
        .credentials_provider(credentials_provider)
        .build();
    let client = aws_sdk_secretsmanager::Client::new(&scoped);
    let secret_arn = format!("{SECRET_ARN_PREFIX}{secret}");
    let response = client
        .get_secret_value()
        .secret_id(&secret_arn)
        .send()
        .await
        .map_err(|_| {
            TargetError::Failed(anyhow::anyhow!(
                "could not read {secret} from Secrets Manager"
            ))
        })?;
    if response.name() != Some(secret)
        || !response
            .arn()
            .is_some_and(|arn| matches_secret_arn(secret, arn))
    {
        return Err(TargetError::Refused(anyhow::anyhow!(
            "unexpected Secrets Manager secret for {environment}"
        )));
    }
    let value = response.secret_string().ok_or_else(|| {
        TargetError::Failed(anyhow::anyhow!("database secret has no string value"))
    })?;

    parse_remote_database_options(environment, secret, value).map_err(TargetError::Refused)
}

fn matches_secret_arn(secret: &str, arn: &str) -> bool {
    arn.strip_prefix(SECRET_ARN_PREFIX)
        .and_then(|resource| resource.strip_prefix(secret))
        .and_then(|suffix| suffix.strip_prefix('-'))
        .is_some_and(|suffix| {
            suffix.len() == 6 && suffix.bytes().all(|byte| byte.is_ascii_alphanumeric())
        })
}

fn parse_local_database_options(value: &str) -> anyhow::Result<PgConnectOptions> {
    let url = Url::parse(value.trim())
        .map_err(|_| anyhow::anyhow!("invalid PostgreSQL URL in DATABASE_URL"))?;
    ensure!(
        matches!(url.scheme(), "postgres" | "postgresql"),
        "DATABASE_URL for local must use the postgres or postgresql scheme",
    );
    let host = match url.host() {
        Some(Host::Domain(domain)) if domain.eq_ignore_ascii_case("localhost") => {
            domain.to_ascii_lowercase()
        }
        Some(Host::Domain(domain)) => match domain.parse::<std::net::IpAddr>() {
            Ok(ip) if ip.is_loopback() => ip.to_string(),
            _ => bail!(
                "DATABASE_URL for local must point to a loopback host (localhost, 127.0.0.1, or ::1)"
            ),
        },
        Some(Host::Ipv4(addr)) if addr.is_loopback() => addr.to_string(),
        Some(Host::Ipv6(addr)) if addr.is_loopback() => addr.to_string(),
        _ => bail!(
            "DATABASE_URL for local must point to a loopback host (localhost, 127.0.0.1, or ::1)"
        ),
    };
    let database = url.path().strip_prefix('/').unwrap_or("");
    ensure!(
        !database.is_empty() && !database.contains('/'),
        "DATABASE_URL for local must specify a database name",
    );
    ensure!(
        !url.username().is_empty(),
        "DATABASE_URL for local must specify a PostgreSQL username",
    );
    ensure!(
        url.fragment().is_none(),
        "DATABASE_URL for local must not contain a URL fragment",
    );

    let mut ssl_mode = None;
    for (key, value) in url.query_pairs() {
        match key.as_ref() {
            "sslmode" | "ssl-mode" => {
                ssl_mode = Some(parse_local_ssl_mode(&value)?);
            }
            _ => bail!("DATABASE_URL for local contains unsupported query parameters"),
        }
    }

    let username = urlencoding::decode(url.username())
        .map_err(|_| anyhow::anyhow!("invalid username encoding in DATABASE_URL"))?;
    let database = urlencoding::decode(database)
        .map_err(|_| anyhow::anyhow!("invalid database encoding in DATABASE_URL"))?;
    let password = match url.password() {
        Some(password) => Some(
            urlencoding::decode(password)
                .map_err(|_| anyhow::anyhow!("invalid password encoding in DATABASE_URL"))?,
        ),
        None => None,
    };

    let mut options = PgConnectOptions::new_without_pgpass()
        .host(&host)
        .port(url.port().unwrap_or(5432))
        .username(&username)
        .database(&database)
        .application_name("explain_access")
        .options([("default_transaction_read_only", "on")]);
    if let Some(password) = password {
        options = options.password(&password);
    }
    if let Some(mode) = ssl_mode {
        options = options.ssl_mode(mode);
    }
    Ok(options)
}

fn parse_local_ssl_mode(value: &str) -> anyhow::Result<PgSslMode> {
    match value {
        "disable" => Ok(PgSslMode::Disable),
        "allow" => Ok(PgSslMode::Allow),
        "prefer" => Ok(PgSslMode::Prefer),
        "require" => Ok(PgSslMode::Require),
        _ => bail!("DATABASE_URL for local has unsupported sslmode"),
    }
}

fn parse_remote_database_options(
    environment: Environment,
    secret: &'static str,
    value: &str,
) -> anyhow::Result<PgConnectOptions> {
    let url = Url::parse(value)
        .map_err(|_| anyhow::anyhow!("invalid PostgreSQL URL in database secret"))?;
    let Some(host) = url.host_str().filter(|host| {
        host.strip_suffix(".us-east-1.rds.amazonaws.com")
            .and_then(|instance| instance.split_once('.'))
            .is_some_and(|(label, suffix)| {
                label == secret
                    && !suffix.is_empty()
                    && suffix.bytes().all(|byte| byte.is_ascii_alphanumeric())
            })
    }) else {
        bail!("database secret does not point to the {environment} RDS primary");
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
    Ok(PgConnectOptions::new_without_pgpass()
        .host(host)
        .port(5432)
        .username(&username)
        .password(&password)
        .database(DATABASE)
        .ssl_mode(PgSslMode::VerifyFull)
        .ssl_root_cert_from_pem(RDS_CA.to_vec())
        .application_name("explain_access")
        .options([("default_transaction_read_only", "on")]))
}

pub(crate) fn check_process_overrides(
    environment: Environment,
    keys: impl IntoIterator<Item = OsString>,
) -> anyhow::Result<()> {
    for key in keys {
        let key = key.to_string_lossy();
        let blocked = match environment {
            Environment::Local => key.starts_with("PG") || key.as_ref() == "LOG_SENSITIVE_BODIES",
            Environment::Develop | Environment::Production => {
                key.starts_with("PG")
                    || key.starts_with("AWS_ENDPOINT_URL")
                    || matches!(
                        key.as_ref(),
                        "DATABASE_URL" | "LOCAL_AWS_URL" | "LOG_SENSITIVE_BODIES"
                    )
            }
        };
        if blocked {
            bail!("unset {key:?} to use the selected {environment} configuration");
        }
    }
    Ok(())
}

#[tracing::instrument(name = "explain_access.connect", skip_all)]
pub(crate) async fn connect(options: PgConnectOptions) -> anyhow::Result<PgPool> {
    PgPoolOptions::new()
        .min_connections(1)
        .max_connections(5)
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
        target == "explain_access" || target.starts_with("explain_access::")
    });
    tracing_subscriber::registry().with(
        tracing_subscriber::fmt::layer()
            .with_writer(diagnostics)
            .with_span_events(FmtSpan::CLOSE)
            .with_filter(operator_filter)
            .with_filter(cli_target),
    )
}
