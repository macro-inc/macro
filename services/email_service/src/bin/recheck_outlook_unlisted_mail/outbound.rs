#[cfg(test)]
mod test;

use std::{ffi::OsString, net::IpAddr, num::NonZeroU16};

use macro_env::Environment;
use rootcause::{Report, bail, report};
use sqlx::{
    PgPool,
    postgres::{PgConnectOptions, PgPoolOptions, PgSslMode},
};
use tracing::Subscriber;
use tracing_subscriber::{
    EnvFilter,
    filter::filter_fn,
    fmt::{MakeWriter, format::FmtSpan},
    layer::SubscriberExt as _,
};
use url::Url;

use email_core::mailbox::unlisted_recheck::RecheckMode;

// The us-east-1 RDS bundle also pinned by the database collector.
const RDS_CA: &[u8] = include_bytes!("outbound/rds-us-east-1-bundle.pem");
const DATABASE: &str = "macrodb";
const SECRET_ARN_PREFIX: &str = "arn:aws:secretsmanager:us-east-1:569036502058:secret:";
const APPLICATION_NAME: &str = "recheck_outlook_unlisted_mail";
const TUNNEL_HOST: &str = "127.0.0.1";
// A batch waits on no lock for long; one link's candidate read stays bounded.
const SESSION_LIMITS: [(&str, &str); 2] = [("lock_timeout", "2s"), ("statement_timeout", "60s")];

pub(crate) struct Target {
    environment: Environment,
    tunnel_port: Option<NonZeroU16>,
}

/// Where a run connects: the host the deployment names, which the
/// confirmation shows, and the options that reach it.
pub(crate) struct DatabaseTarget {
    pub(crate) host: String,
    pub(crate) options: PgConnectOptions,
    tunnel_port: Option<NonZeroU16>,
}

impl DatabaseTarget {
    /// The port forward a tunnelled run reaches `host` through.
    pub(crate) fn tunnel(&self) -> Option<String> {
        self.tunnel_port.map(|port| format!("{TUNNEL_HOST}:{port}"))
    }
}

impl Target {
    pub(crate) fn new(
        environment: Environment,
        tunnel_port: Option<NonZeroU16>,
    ) -> Result<Self, Report> {
        if tunnel_port.is_some() && matches!(environment, Environment::Local) {
            bail!("--tunnel-port reaches a dev or prod primary; a local run uses DATABASE_URL");
        }
        Ok(Self {
            environment,
            tunnel_port,
        })
    }

    pub(crate) fn environment(&self) -> Environment {
        self.environment
    }

    fn secret(&self) -> Option<&'static str> {
        match self.environment {
            Environment::Local => None,
            Environment::Develop => Some("macro-db-dev"),
            Environment::Production => Some("macro-db-prod"),
        }
    }

    /// Refuse process settings that could point the run somewhere other than
    /// the selected deployment. Only a local run reads `DATABASE_URL`.
    pub(crate) fn check_process_overrides(
        &self,
        keys: impl IntoIterator<Item = OsString>,
    ) -> Result<(), Report> {
        for key in keys {
            let key = key.to_string_lossy();
            let database_url =
                key == "DATABASE_URL" && !matches!(self.environment, Environment::Local);
            if database_url
                || key.starts_with("PG")
                || key.starts_with("AWS_ENDPOINT_URL")
                || matches!(key.as_ref(), "LOCAL_AWS_URL" | "LOG_SENSITIVE_BODIES")
            {
                bail!("unset {key:?} to use the selected deployment's configuration");
            }
        }
        Ok(())
    }

    #[tracing::instrument(
        name = "outlook.unlisted_recheck.load_target",
        skip_all,
        fields(environment = %self.environment)
    )]
    pub(crate) async fn database_options(
        &self,
        mode: RecheckMode,
    ) -> Result<DatabaseTarget, Report> {
        let DatabaseTarget {
            host,
            options,
            tunnel_port,
        } = match self.secret() {
            None => {
                let url = macro_env_var::optional_read_env_var("DATABASE_URL")
                    .ok()
                    .flatten()
                    .ok_or_else(|| report!("set DATABASE_URL to the local MacroDB"))?;
                Self::parse_local_options(&url)?
            }
            Some(secret) => {
                let value = Self::read_secret(secret).await?;
                let target = self.parse_remote_options(secret, &value)?;
                if let Some(port) = self.tunnel_port {
                    let addresses = tokio::net::lookup_host((target.host.as_str(), port.get()))
                        .await
                        .map_err(|_| report!("could not resolve {}", target.host))?;
                    ensure_tunnel(&target.host, addresses.map(|address| address.ip()))?;
                }
                target
            }
        };
        let options = session(options.application_name(APPLICATION_NAME), mode);
        Ok(DatabaseTarget {
            host,
            options,
            tunnel_port,
        })
    }

    async fn read_secret(secret: &'static str) -> Result<String, Report> {
        let aws = macro_aws_config::get_macro_aws_config().await;
        if aws.endpoint_url().is_some() {
            bail!("AWS endpoint overrides are unsupported");
        }

        // Keep the operator credential chain but omit the service profile
        // provider, which could supply a separate Secrets Manager endpoint.
        let scoped = macro_aws_config::SdkConfig::builder()
            .region(aws.region().cloned())
            .behavior_version(
                aws.behavior_version()
                    .ok_or_else(|| report!("missing AWS behavior version"))?,
            )
            .credentials_provider(
                aws.credentials_provider()
                    .ok_or_else(|| report!("missing AWS credentials provider"))?,
            )
            .build();
        let client = aws_sdk_secretsmanager::Client::new(&scoped);
        let response = client
            .get_secret_value()
            .secret_id(format!("{SECRET_ARN_PREFIX}{secret}"))
            .send()
            .await
            .map_err(|_| report!("could not read {secret} from Secrets Manager"))?;
        if response.name() != Some(secret)
            || !response
                .arn()
                .is_some_and(|arn| matches_secret_arn(arn, secret))
        {
            bail!("unexpected Secrets Manager secret for {secret}");
        }
        response
            .secret_string()
            .map(ToOwned::to_owned)
            .ok_or_else(|| report!("database secret has no string value"))
    }

    fn parse_remote_options(&self, secret: &str, value: &str) -> Result<DatabaseTarget, Report> {
        let url =
            Url::parse(value).map_err(|_| report!("invalid PostgreSQL URL in database secret"))?;
        let Some(host) = url.host_str().filter(|host| {
            host.strip_suffix(".us-east-1.rds.amazonaws.com")
                .and_then(|instance| instance.split_once('.'))
                .is_some_and(|(label, suffix)| {
                    label == secret
                        && !suffix.is_empty()
                        && suffix.bytes().all(|byte| byte.is_ascii_alphanumeric())
                })
        }) else {
            bail!(
                "database secret does not point to the {} RDS primary",
                self.environment
            );
        };
        if !(matches!(url.scheme(), "postgres" | "postgresql")
            && url.port().unwrap_or(5432) == 5432
            && url.path().strip_prefix('/') == Some(DATABASE)
            && !url.username().is_empty()
            && url.password().is_some_and(|password| !password.is_empty())
            && matches!(url.query(), None | Some("sslmode=require"))
            && url.fragment().is_none())
        {
            bail!("database secret has unsupported connection fields");
        }

        let options = credentials(&url)?
            .host(host)
            .port(self.tunnel_port.map_or(5432, NonZeroU16::get))
            .ssl_mode(PgSslMode::VerifyFull)
            .ssl_root_cert_from_pem(RDS_CA.to_vec());
        Ok(DatabaseTarget {
            host: host.to_owned(),
            options,
            tunnel_port: self.tunnel_port,
        })
    }

    fn parse_local_options(value: &str) -> Result<DatabaseTarget, Report> {
        let url =
            Url::parse(value).map_err(|_| report!("invalid PostgreSQL URL in DATABASE_URL"))?;
        let loopback = match url.host() {
            Some(url::Host::Domain(domain)) => {
                domain == "localhost"
                    || domain
                        .parse::<IpAddr>()
                        .is_ok_and(|address| address.is_loopback())
            }
            Some(url::Host::Ipv4(address)) => IpAddr::V4(address).is_loopback(),
            Some(url::Host::Ipv6(address)) => IpAddr::V6(address).is_loopback(),
            None => false,
        };
        if !loopback {
            bail!("--env local requires a loopback DATABASE_URL");
        }
        if !(matches!(url.scheme(), "postgres" | "postgresql")
            && url
                .path()
                .strip_prefix('/')
                .is_some_and(|db| !db.is_empty())
            && url.query().is_none()
            && url.fragment().is_none())
        {
            bail!("DATABASE_URL has unsupported connection fields");
        }
        let database = urlencoding::decode(url.path().trim_start_matches('/'))
            .map_err(|_| report!("invalid database name encoding in DATABASE_URL"))?;

        let host = url.host_str().unwrap_or("localhost").to_owned();
        let options = credentials(&url)?
            .host(&host)
            .port(url.port().unwrap_or(5432))
            .database(&database)
            .ssl_mode(PgSslMode::Disable);
        Ok(DatabaseTarget {
            host,
            options,
            tunnel_port: None,
        })
    }
}

/// Bounds every session; a dry run's sessions also refuse any write.
fn session(options: PgConnectOptions, mode: RecheckMode) -> PgConnectOptions {
    match mode {
        RecheckMode::Verify => options.options(
            SESSION_LIMITS
                .into_iter()
                .chain([("default_transaction_read_only", "on")]),
        ),
        RecheckMode::Apply => options.options(SESSION_LIMITS),
    }
}

/// Decode only the credentials: SQLx never parses the URL or reads a pgpass
/// file, and the startup check has already refused `PG*` variables.
fn credentials(url: &Url) -> Result<PgConnectOptions, Report> {
    let username = urlencoding::decode(url.username())
        .map_err(|_| report!("invalid username encoding in the database URL"))?;
    let mut options = PgConnectOptions::new_without_pgpass()
        .username(&username)
        .database(DATABASE);
    if let Some(password) = url.password() {
        let password = urlencoding::decode(password)
            .map_err(|_| report!("invalid password encoding in the database URL"))?;
        options = options.password(&password);
    }
    Ok(options)
}

/// A tunnelled run keeps the RDS hostname so the certificate is verified in
/// full; the operator maps that name to loopback for the run, so it reaches
/// the port forward. Any other address is refused rather than dialled.
fn ensure_tunnel(host: &str, addresses: impl IntoIterator<Item = IpAddr>) -> Result<(), Report> {
    let mut addresses = addresses.into_iter().peekable();
    if addresses.peek().is_none() || !addresses.all(|address| address.is_loopback()) {
        bail!("--tunnel-port needs {host} mapped to {TUNNEL_HOST} for this run (see the runbook)");
    }
    Ok(())
}

fn matches_secret_arn(arn: &str, secret: &str) -> bool {
    arn.strip_prefix(SECRET_ARN_PREFIX)
        .and_then(|resource| resource.strip_prefix(secret))
        .and_then(|suffix| suffix.strip_prefix('-'))
        .is_some_and(|suffix| {
            suffix.len() == 6 && suffix.bytes().all(|byte| byte.is_ascii_alphanumeric())
        })
}

/// One connection per mailbox rechecked at once, and one to list the links.
#[tracing::instrument(name = "outlook.unlisted_recheck.connect", skip_all)]
pub(crate) async fn connect(options: PgConnectOptions, concurrency: u8) -> Result<PgPool, Report> {
    PgPoolOptions::new()
        .min_connections(1)
        .max_connections(u32::from(concurrency) + 1)
        .connect_with(options)
        .await
        .map_err(|_| report!("could not connect to the selected database"))
}

pub(crate) fn subscriber(
    operator_filter: EnvFilter,
    diagnostics: impl for<'a> MakeWriter<'a> + Send + Sync + 'static,
) -> impl Subscriber + Send + Sync {
    // Apply this filter independently of RUST_LOG. Credential and transport
    // diagnostics may include raw responses, so only emit this CLI's events
    // and the recheck's spans, which carry each mailbox and batch.
    let cli_target = filter_fn(|metadata| {
        let target = metadata.target();
        target == APPLICATION_NAME
            || target.starts_with("recheck_outlook_unlisted_mail::")
            || target == "email_core::mailbox::unlisted_recheck"
    });
    // Global filters, not per-layer ones: the log bridge asks the subscriber
    // whether a record is on without sending one, which leaves a per-layer
    // filter's state set and drops the next event that passes.
    tracing_subscriber::registry()
        .with(cli_target)
        .with(operator_filter)
        .with(
            tracing_subscriber::fmt::layer()
                .with_writer(diagnostics)
                .with_span_events(FmtSpan::CLOSE),
        )
}
