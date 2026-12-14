#[cfg(test)]
mod test;

use contacts_core::models::list::InboxSource;
use contacts_core::models::messages::ContactConnection;
use contacts_core::ports::{ContactListIngress as _, ContactsIngress as _};
use email_links_core::ports::LinkReads;
use email_service::composition::{ContactsProducer, contacts_producer};
use email_service::outbound::inbox_source::inbox_source;
use feature_flags_outbound::{FeatureFlagsClient, FlagSettings, FlagsSource};
use macro_env::Environment;
use macro_queues::ContactsQueue;
use macro_user_id::user_id::MacroUserIdStr;
use rootcause::{Report, report};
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
use uuid::Uuid;

use crate::core::{
    BackfillLink, ContactsBackfillPublisher, ContactsBackfillStore, SslMode, TargetRefusal,
    ValidatedContactsQueue, ValidatedLocalAwsEndpoint, ValidatedPostgresTarget,
    ValidatedPosthogConfig,
};

const APPLICATION_NAME: &str = "backfill_contacts";

/// Raw environment values loaded once via `macro_env_var`.
#[derive(Default)]
pub(crate) struct RawEnvConfig {
    pub(crate) environment: Option<String>,
    pub(crate) database_url: Option<String>,
    pub(crate) macro_ids: Option<String>,
    pub(crate) contacts_queue: Option<String>,
    pub(crate) override_contacts_queue: Option<String>,
    pub(crate) posthog_api_key: Option<String>,
    pub(crate) local_aws_url: Option<String>,
    pub(crate) aws_endpoint_url: Option<String>,
    pub(crate) aws_endpoint_url_sqs: Option<String>,
}

impl RawEnvConfig {
    pub(crate) fn load_from_env() -> Result<Self, TargetRefusal> {
        Ok(Self {
            environment: read_optional_env_var("ENVIRONMENT")?,
            database_url: read_optional_env_var("DATABASE_URL")?,
            macro_ids: read_optional_env_var("MACRO_IDS")?,
            contacts_queue: read_optional_env_var("CONTACTS_QUEUE")?,
            override_contacts_queue: read_optional_env_var(ContactsQueue::OVERRIDE_ENV_VAR_NAME)?,
            posthog_api_key: read_optional_env_var("POSTHOG_API_KEY")?,
            local_aws_url: read_optional_env_var("LOCAL_AWS_URL")?,
            aws_endpoint_url: read_optional_env_var("AWS_ENDPOINT_URL")?,
            aws_endpoint_url_sqs: read_optional_env_var("AWS_ENDPOINT_URL_SQS")?,
        })
    }
}

fn read_optional_env_var(name: &'static str) -> Result<Option<String>, TargetRefusal> {
    macro_env_var::optional_read_env_var(name).map_err(|_| TargetRefusal::NonUtf8EnvVar { name })
}

/// Build `PgConnectOptions` explicitly without reading `.pgpass` or reparsing raw URLs.
///
/// The session is configured read-only because contacts backfill only reads PostgreSQL.
pub(crate) fn build_postgres_options(target: &ValidatedPostgresTarget) -> PgConnectOptions {
    let ssl_mode = match target.ssl_mode() {
        SslMode::Disable => PgSslMode::Disable,
        SslMode::Allow => PgSslMode::Allow,
        SslMode::Prefer => PgSslMode::Prefer,
        SslMode::Require => PgSslMode::Require,
        SslMode::VerifyCa => PgSslMode::VerifyCa,
        SslMode::VerifyFull => PgSslMode::VerifyFull,
    };

    let mut options = PgConnectOptions::new_without_pgpass()
        .host(target.host())
        .port(target.port())
        .database(target.database())
        .ssl_mode(ssl_mode)
        .application_name(APPLICATION_NAME)
        .options([("default_transaction_read_only", "on")]);

    if let Some(username) = target.username() {
        options = options.username(username);
    }

    if let Some(password) = target.password() {
        options = options.password(password);
    }

    options
}

/// PostgreSQL adapter implementing [`ContactsBackfillStore`] via `email_links_outbound` and `email_contacts_outbound`.
pub(crate) struct PgContactsBackfillStore {
    pool: PgPool,
}

impl PgContactsBackfillStore {
    pub(crate) async fn connect(target: &ValidatedPostgresTarget) -> Result<Self, Report> {
        let options = build_postgres_options(target);
        let pool = PgPoolOptions::new()
            .min_connections(1)
            .max_connections(4)
            .connect_with(options)
            .await
            .map_err(|_| {
                report!(
                    "could not connect to PostgreSQL at {}",
                    target.sanitized_display()
                )
            })?;

        Ok(Self { pool })
    }
}

impl ContactsBackfillStore for PgContactsBackfillStore {
    async fn fetch_link(
        &self,
        macro_id: &MacroUserIdStr<'_>,
    ) -> Result<Option<BackfillLink>, Report> {
        let link = email_links_outbound::PgEmailLinks::new(self.pool.clone())
            .link_by_macro_id(macro_id.as_ref())
            .await
            .map_err(|_| report!("failed to query email link from PostgreSQL"))?;

        Ok(link.map(|link| BackfillLink {
            id: link.id,
            owner: link.macro_id.clone(),
            inbox_source: inbox_source(&link),
        }))
    }

    async fn fetch_contact_emails(&self, link_id: Uuid) -> Result<Vec<String>, Report> {
        email_contacts_outbound::get::fetch_contacts_emails_by_link_id(&self.pool, link_id)
            .await
            .map_err(|_| report!("failed to query sent contact emails for link {link_id}"))
    }
}

/// The flag reader for a run against a deployment: PostHog at its typed URL
/// (`OVERRIDE_POSTHOG_URL` overrides it), with each reader's own refresh.
/// This operator CLI's PostHog key is optional: without one, list-aware
/// contact messages stay off.
fn flag_client(
    environment: Environment,
    api_key: Option<&str>,
) -> Result<Option<FeatureFlagsClient>, Report> {
    let settings = FlagSettings::new(FlagsSource::PostHog, None, environment)?;
    FeatureFlagsClient::optional(&settings, api_key, std::time::Duration::from_secs(3))
}

/// SQS + PostHog adapter implementing [`ContactsBackfillPublisher`].
pub(crate) struct SqsContactsBackfillPublisher {
    producer: ContactsProducer,
}

impl SqsContactsBackfillPublisher {
    pub(crate) async fn connect(
        environment: Environment,
        contacts_queue: &ValidatedContactsQueue,
        local_aws_endpoint: Option<&ValidatedLocalAwsEndpoint>,
        posthog: &ValidatedPosthogConfig,
    ) -> Result<Self, Report> {
        let sdk_config = build_aws_sdk_config(environment, local_aws_endpoint).await?;
        let flags = flag_client(environment, posthog.api_key())
            .map_err(|error| report!("invalid PostHog feature flag configuration: {error}"))?;

        let producer = contacts_producer(
            aws_sdk_sqs::Client::new(&sdk_config),
            contacts_queue.as_str().to_owned(),
            flags,
            feature_flags_core::FlagRefresh::default(),
        );

        Ok(Self { producer })
    }
}

impl ContactsBackfillPublisher for SqsContactsBackfillPublisher {
    async fn enqueue_contact_connections(
        &self,
        connections: Vec<ContactConnection>,
    ) -> Result<(), Report> {
        self.producer
            .enqueue_contact_connections(connections)
            .await
            .map_err(|_| report!("failed to publish contact connections to SQS"))
    }

    async fn record_inbox_contacts(
        &self,
        inbox: InboxSource,
        contacts: Vec<MacroUserIdStr<'static>>,
    ) -> Result<(), Report> {
        self.producer
            .record_inbox_contacts(inbox, contacts)
            .await
            .map_err(|_| report!("failed to publish inbox contacts to SQS"))
    }
}

async fn build_aws_sdk_config(
    environment: Environment,
    local_aws_endpoint: Option<&ValidatedLocalAwsEndpoint>,
) -> Result<macro_aws_config::SdkConfig, Report> {
    match environment {
        Environment::Local => {
            let endpoint = local_aws_endpoint
                .ok_or_else(|| report!("missing validated local AWS endpoint for --env local"))?;
            Ok(macro_aws_config::local_aws_config(endpoint.as_str()).await)
        }
        Environment::Develop | Environment::Production => {
            let aws = macro_aws_config::get_macro_aws_config().await;
            if aws.endpoint_url().is_some() {
                return Err(report!(
                    "AWS endpoint overrides are unsupported for --env {environment}"
                ));
            }

            // Retain operator credentials, region, and retry policy while dropping any
            // profile-supplied service endpoint override.
            let mut builder = macro_aws_config::SdkConfig::builder()
                .region(aws.region().cloned())
                .behavior_version(
                    aws.behavior_version()
                        .ok_or_else(|| report!("missing AWS behavior version"))?,
                )
                .credentials_provider(
                    aws.credentials_provider()
                        .ok_or_else(|| report!("missing AWS credentials provider"))?,
                );
            builder.set_retry_config(aws.retry_config().cloned());
            Ok(builder.build())
        }
    }
}

/// Tracing subscriber emitting only `backfill_contacts` diagnostics to stderr.
pub(crate) fn subscriber(
    operator_filter: EnvFilter,
    diagnostics: impl for<'a> MakeWriter<'a> + Send + Sync + 'static,
) -> impl Subscriber + Send + Sync {
    // Restrict targets independently of RUST_LOG so transport/DB/AWS SDK crates cannot
    // emit credentials, URLs, or contact emails even under RUST_LOG=trace.
    let cli_target = filter_fn(|metadata| {
        let target = metadata.target();
        target == "backfill_contacts" || target.starts_with("backfill_contacts::")
    });

    tracing_subscriber::registry().with(
        tracing_subscriber::fmt::layer()
            .with_writer(diagnostics)
            .with_span_events(FmtSpan::CLOSE)
            .with_filter(operator_filter)
            .with_filter(cli_target),
    )
}
