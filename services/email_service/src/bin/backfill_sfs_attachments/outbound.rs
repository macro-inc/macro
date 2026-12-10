#[cfg(test)]
mod test;

use std::fmt;
use std::time::Duration;

use bytes::Bytes;
use email_api_client_core::models::EmailApiError;
use email_api_client_core::ports::AlwaysAllowRateLimiter;
use email_api_client_core::service::EmailApiClientServiceImpl;
use email_api_client_outbound::GmailApiClientRepository;
use email_db_client::attachments::provider::upload_filters::ATTACHMENT_MIME_TYPE_FILTERS_WITH_MEDIA;
use email_service::outbound::email_api::StaticTokenSource;
use email_types::service::attachment::AttachmentSfs;
use macro_env::Environment;
use macro_user_id::user_id::MacroUserIdStr;
use reqwest::header::{AUTHORIZATION, HeaderValue};
use reqwest::redirect::Policy;
use rootcause::{Report, report};
use serde::{Deserialize, Serialize};
use service_urls::{GoogleOauthTokenUrl, StaticFileServiceUrl};
use sqlx::{
    PgPool, Row as _,
    postgres::{PgConnectOptions, PgPoolOptions, PgSslMode},
};
use static_file_service_client::StaticFileServiceClient;
use tokio_retry::{Retry, strategy::ExponentialBackoff};
use tracing::Subscriber;
use tracing_subscriber::{
    EnvFilter, Layer as _,
    filter::filter_fn,
    fmt::{MakeWriter, format::FmtSpan},
    layer::SubscriberExt as _,
};
use url::Url;
use uuid::Uuid;

use crate::core::{
    AttachmentBackfillStore, BackfillMode, FusionauthApiKey, FusionauthIdentityProviderId,
    GmailAccessToken, GmailAttachmentSource, GmailClientId, GmailClientSecret, GmailDownloadError,
    InternalAuthKey, PendingAttachment, SfsAttachmentUploader, SslMode, TargetRefusal,
    UploadConcurrency, ValidatedFusionauthBaseUrl, ValidatedPostgresTarget, ValidatedSfsUrl,
};

const APPLICATION_NAME: &str = "backfill_sfs_attachments";
const ACQUIRE_TIMEOUT: Duration = Duration::from_secs(5);
const HTTP_TIMEOUT: Duration = Duration::from_secs(30);
const MAX_DB_POOL_CONNECTIONS: u32 = 60;
const DRY_RUN_MAX_DB_CONNECTIONS: u32 = 4;
const SFS_UPLOAD_MAX_ATTEMPTS: usize = 5;
const SFS_UPLOAD_FILE_NAME: &str = "a";

/// Raw environment values loaded once via `macro_env_var` with redacted `Debug`.
#[derive(Default)]
pub(crate) struct RawEnvConfig {
    pub(crate) environment: Option<String>,
    pub(crate) database_url: Option<String>,
    pub(crate) macro_ids: Option<String>,
    pub(crate) sfs_url: Option<String>,
    pub(crate) override_sfs_url: Option<String>,
    pub(crate) internal_auth_key: Option<String>,
    pub(crate) upload_concurrency: Option<String>,
    pub(crate) fusionauth_api_key: Option<String>,
    pub(crate) fusionauth_base_url: Option<String>,
    pub(crate) fusionauth_identity_provider_id: Option<String>,
    pub(crate) gmail_client_id: Option<String>,
    pub(crate) gmail_client_secret: Option<String>,
}

impl fmt::Debug for RawEnvConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RawEnvConfig")
            .field("environment", &self.environment)
            .field("has_database_url", &self.database_url.is_some())
            .field("has_macro_ids", &self.macro_ids.is_some())
            .field("sfs_url", &self.sfs_url)
            .field("override_sfs_url", &self.override_sfs_url)
            .field("has_internal_auth_key", &self.internal_auth_key.is_some())
            .field("upload_concurrency", &self.upload_concurrency)
            .field("has_fusionauth_api_key", &self.fusionauth_api_key.is_some())
            .field("fusionauth_base_url", &self.fusionauth_base_url)
            .field(
                "has_fusionauth_identity_provider_id",
                &self.fusionauth_identity_provider_id.is_some(),
            )
            .field("has_gmail_client_id", &self.gmail_client_id.is_some())
            .field(
                "has_gmail_client_secret",
                &self.gmail_client_secret.is_some(),
            )
            .finish()
    }
}

impl RawEnvConfig {
    pub(crate) fn load_from_env() -> Result<Self, TargetRefusal> {
        Ok(Self {
            environment: read_optional_env_var("ENVIRONMENT")?,
            database_url: read_optional_env_var("DATABASE_URL")?,
            macro_ids: read_optional_env_var("MACRO_IDS")?,
            sfs_url: read_optional_env_var("SFS_URL")?,
            override_sfs_url: read_optional_env_var(StaticFileServiceUrl::OVERRIDE_ENV_VAR_NAME)?,
            internal_auth_key: read_optional_env_var("INTERNAL_AUTH_KEY")?,
            upload_concurrency: read_optional_env_var("UPLOAD_CONCURRENCY")?,
            fusionauth_api_key: read_optional_env_var("FUSIONAUTH_API_KEY")?,
            fusionauth_base_url: read_optional_env_var("FUSIONAUTH_BASE_URL")?,
            fusionauth_identity_provider_id: read_optional_env_var(
                "FUSIONAUTH_IDENTITY_PROVIDER_ID",
            )?,
            gmail_client_id: read_optional_env_var("GMAIL_CLIENT_ID")?,
            gmail_client_secret: read_optional_env_var("GMAIL_CLIENT_SECRET")?,
        })
    }
}

fn read_optional_env_var(name: &'static str) -> Result<Option<String>, TargetRefusal> {
    macro_env_var::optional_read_env_var(name).map_err(|_| TargetRefusal::NonUtf8EnvVar { name })
}

/// Build `PgConnectOptions` explicitly without reading `.pgpass` or reparsing raw URLs.
///
/// Dry-run mode marks every session transaction read-only.
pub(crate) fn build_postgres_options(
    target: &ValidatedPostgresTarget,
    mode: BackfillMode,
) -> PgConnectOptions {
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
        .application_name(APPLICATION_NAME);

    if !mode.is_write() {
        options = options.options([("default_transaction_read_only", "on")]);
    }

    if let Some(username) = target.username() {
        options = options.username(username);
    }

    if let Some(password) = target.password() {
        options = options.password(password);
    }

    options
}

/// Convert `sqlx::Error` to a sanitized summary that never echoes credentials,
/// email addresses, macro IDs, or SQL parameters.
fn sanitize_sqlx_error(operation: &'static str, error: &sqlx::Error) -> Report {
    match error {
        sqlx::Error::Database(db_err) => match db_err.code() {
            Some(code) => report!("{operation} failed with database error code {code}"),
            None => report!("{operation} failed with database error"),
        },
        sqlx::Error::PoolTimedOut => {
            report!("{operation} timed out waiting for a database connection")
        }
        sqlx::Error::PoolClosed => report!("{operation} failed because the database pool closed"),
        sqlx::Error::Io(_) => report!("{operation} failed with a database I/O error"),
        sqlx::Error::Tls(_) => report!("{operation} failed with a database TLS error"),
        sqlx::Error::Protocol(_) => report!("{operation} failed with a database protocol error"),
        _ => report!("{operation} failed with a database error"),
    }
}

/// PostgreSQL adapter implementing [`AttachmentBackfillStore`].
pub(crate) struct PgAttachmentBackfillStore {
    pool: PgPool,
}

impl PgAttachmentBackfillStore {
    pub(crate) async fn connect(
        target: &ValidatedPostgresTarget,
        upload_concurrency: UploadConcurrency,
        mode: BackfillMode,
    ) -> Result<Self, Report> {
        let options = build_postgres_options(target, mode);
        let max_connections = match mode {
            BackfillMode::DryRun => DRY_RUN_MAX_DB_CONNECTIONS,
            BackfillMode::Execute => u32::try_from(upload_concurrency.get())
                .unwrap_or(MAX_DB_POOL_CONNECTIONS)
                .clamp(1, MAX_DB_POOL_CONNECTIONS),
        };

        let pool = PgPoolOptions::new()
            .min_connections(1)
            .max_connections(max_connections)
            .acquire_timeout(ACQUIRE_TIMEOUT)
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

impl AttachmentBackfillStore for PgAttachmentBackfillStore {
    #[expect(
        clippy::disallowed_methods,
        reason = "ATTACHMENT_MIME_TYPE_FILTERS_WITH_MEDIA is a shared compile-time SQL predicate with no email_db_client helper"
    )]
    async fn fetch_pending_attachments(
        &self,
        macro_id: &MacroUserIdStr<'_>,
    ) -> Result<Vec<PendingAttachment>, Report> {
        let query = format!(
            r#"
            WITH link AS (
                SELECT id
                FROM public.email_links
                WHERE macro_id = $1 AND provider = 'GMAIL'
                LIMIT 1
            )
            SELECT
                link.id AS link_id,
                a.id AS attachment_db_id,
                m.provider_id AS email_provider_id,
                a.provider_attachment_id AS provider_attachment_id,
                a.mime_type AS mime_type
            FROM public.email_attachments a
            JOIN public.email_messages m ON a.message_id = m.id
            JOIN public.email_contacts from_contact ON m.from_contact_id = from_contact.id
            JOIN link ON m.link_id = link.id
            LEFT JOIN public.email_attachments_sfs eas ON eas.attachment_id = a.id
            WHERE
                ({ATTACHMENT_MIME_TYPE_FILTERS_WITH_MEDIA})
                AND eas.attachment_id IS NULL
            ORDER BY m.internal_date_ts ASC
            "#
        );

        let rows = sqlx::query(&query)
            .bind(macro_id.as_ref())
            .fetch_all(&self.pool)
            .await
            .map_err(|err| sanitize_sqlx_error("fetching pending attachments", &err))?;

        let mut attachments = Vec::with_capacity(rows.len());
        for row in rows {
            let link_id = row
                .try_get("link_id")
                .map_err(|err| sanitize_sqlx_error("decoding pending attachment row", &err))?;
            let attachment_db_id = row
                .try_get("attachment_db_id")
                .map_err(|err| sanitize_sqlx_error("decoding pending attachment row", &err))?;
            let email_provider_id = row
                .try_get("email_provider_id")
                .map_err(|err| sanitize_sqlx_error("decoding pending attachment row", &err))?;
            let provider_attachment_id = row
                .try_get("provider_attachment_id")
                .map_err(|err| sanitize_sqlx_error("decoding pending attachment row", &err))?;
            let mime_type = row
                .try_get("mime_type")
                .map_err(|err| sanitize_sqlx_error("decoding pending attachment row", &err))?;

            attachments.push(PendingAttachment {
                link_id,
                attachment_db_id,
                email_provider_id,
                provider_attachment_id,
                mime_type,
            });
        }

        Ok(attachments)
    }

    async fn insert_attachment_sfs(
        &self,
        attachment_db_id: Uuid,
        sfs_id: Uuid,
    ) -> Result<(), Report> {
        let attachment_sfs = AttachmentSfs {
            id: macro_uuid::generate_uuid_v7(),
            attachment_id: Some(attachment_db_id),
            sfs_id,
        };

        email_db_client::attachments::sfs::insert_attachment_sfs(&self.pool, &attachment_sfs)
            .await
            .map_err(|err| match err.downcast_ref::<sqlx::Error>() {
                Some(sqlx_err) => {
                    sanitize_sqlx_error("inserting attachment SFS metadata", sqlx_err)
                }
                None => report!("inserting attachment SFS metadata failed"),
            })
    }
}

/// Validated FusionAuth and Gmail OAuth credentials needed for live execution.
pub(crate) struct GmailAuthConfig {
    pub(crate) fusionauth_base_url: ValidatedFusionauthBaseUrl,
    pub(crate) fusionauth_api_key: FusionauthApiKey,
    pub(crate) fusionauth_identity_provider_id: FusionauthIdentityProviderId,
    pub(crate) gmail_client_id: GmailClientId,
    pub(crate) gmail_client_secret: GmailClientSecret,
}

#[derive(Deserialize)]
struct FusionAuthUserResponse {
    user: Option<FusionAuthUser>,
}

#[derive(Deserialize)]
struct FusionAuthUser {
    id: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct FusionAuthLinksResponse {
    #[serde(default)]
    identity_provider_links: Vec<FusionAuthIdentityLink>,
}

#[derive(Deserialize)]
struct FusionAuthIdentityLink {
    token: Option<String>,
}

#[derive(Serialize)]
struct GoogleRefreshTokenRequest<'a> {
    client_id: &'a str,
    client_secret: &'a str,
    refresh_token: &'a str,
    grant_type: &'static str,
}

#[derive(Deserialize)]
struct GoogleTokenResponse {
    access_token: Option<String>,
}

/// HTTP adapter implementing [`GmailAttachmentSource`] via FusionAuth, Google OAuth2, and Gmail.
pub(crate) struct HttpGmailAttachmentSource {
    http_client: reqwest::Client,
    auth: GmailAuthConfig,
    google_oauth_token_url: Url,
    email_api_repository: GmailApiClientRepository,
}

impl HttpGmailAttachmentSource {
    pub(crate) fn new(environment: Environment, auth: GmailAuthConfig) -> Result<Self, Report> {
        let default_token_url = GoogleOauthTokenUrl::default_for_environment(environment);
        let token_url = Url::parse(default_token_url.as_str())
            .map_err(|_| report!("invalid default Google OAuth token URL"))?;
        Self::with_token_url(auth, token_url)
    }

    pub(crate) fn with_token_url(
        auth: GmailAuthConfig,
        google_oauth_token_url: Url,
    ) -> Result<Self, Report> {
        let http_client = reqwest::Client::builder()
            .redirect(Policy::none())
            .no_proxy()
            .timeout(HTTP_TIMEOUT)
            .build()
            .map_err(|_| report!("failed to initialize FusionAuth/OAuth HTTP client"))?;

        let email_api_repository = GmailApiClientRepository::from_subscription_topic("unused");

        Ok(Self {
            http_client,
            auth,
            google_oauth_token_url,
            email_api_repository,
        })
    }

    fn fusionauth_auth_header(&self) -> Result<HeaderValue, Report> {
        let mut header = HeaderValue::from_str(self.auth.fusionauth_api_key.expose())
            .map_err(|_| report!("FUSIONAUTH_API_KEY is not a valid HTTP header value"))?;
        header.set_sensitive(true);
        Ok(header)
    }
}

impl GmailAttachmentSource for HttpGmailAttachmentSource {
    async fn acquire_access_token(
        &self,
        macro_id: &MacroUserIdStr<'_>,
    ) -> Result<GmailAccessToken, Report> {
        let auth_header = self.fusionauth_auth_header()?;
        let user_email = macro_id.email_str();

        // 1. Look up user ID in FusionAuth by email using properly encoded query params.
        let mut user_url = Url::parse(&format!(
            "{}/api/user",
            self.auth.fusionauth_base_url.as_str()
        ))
        .map_err(|_| report!("failed to construct FusionAuth user lookup URL"))?;
        user_url.query_pairs_mut().append_pair("email", user_email);

        let user_response = self
            .http_client
            .get(user_url)
            .header(AUTHORIZATION, auth_header.clone())
            .send()
            .await
            .map_err(|err| sanitize_reqwest_error("FusionAuth user lookup", &err))?;

        let user_status = user_response.status();
        if !user_status.is_success() {
            return Err(report!(
                "FusionAuth user lookup failed with HTTP {user_status}"
            ));
        }

        let user_body: FusionAuthUserResponse = user_response
            .json()
            .await
            .map_err(|_| report!("FusionAuth user lookup returned invalid JSON"))?;
        let fusionauth_user_id = user_body
            .user
            .and_then(|user| user.id)
            .filter(|id| !id.trim().is_empty())
            .ok_or_else(|| report!("FusionAuth user lookup response missing user.id"))?;

        // 2. Fetch the user's Google identity provider link to obtain the OAuth refresh token.
        let mut link_url = Url::parse(&format!(
            "{}/api/identity-provider/link",
            self.auth.fusionauth_base_url.as_str()
        ))
        .map_err(|_| report!("failed to construct FusionAuth identity-provider link URL"))?;
        link_url
            .query_pairs_mut()
            .append_pair(
                "identityProviderId",
                self.auth.fusionauth_identity_provider_id.expose(),
            )
            .append_pair("userId", &fusionauth_user_id);

        let link_response = self
            .http_client
            .get(link_url)
            .header(AUTHORIZATION, auth_header)
            .send()
            .await
            .map_err(|err| sanitize_reqwest_error("FusionAuth identity link lookup", &err))?;

        let link_status = link_response.status();
        if !link_status.is_success() {
            return Err(report!(
                "FusionAuth identity link lookup failed with HTTP {link_status}"
            ));
        }

        let link_body: FusionAuthLinksResponse = link_response
            .json()
            .await
            .map_err(|_| report!("FusionAuth identity link lookup returned invalid JSON"))?;
        let refresh_token = link_body
            .identity_provider_links
            .into_iter()
            .next()
            .and_then(|link| link.token)
            .filter(|token| !token.trim().is_empty())
            .ok_or_else(|| report!("FusionAuth identity link response missing refresh token"))?;

        // 3. Exchange the refresh token for a fresh Gmail access token.
        let token_request = GoogleRefreshTokenRequest {
            client_id: self.auth.gmail_client_id.expose(),
            client_secret: self.auth.gmail_client_secret.expose(),
            refresh_token: &refresh_token,
            grant_type: "refresh_token",
        };

        let token_response = self
            .http_client
            .post(self.google_oauth_token_url.clone())
            .json(&token_request)
            .send()
            .await
            .map_err(|err| sanitize_reqwest_error("Google OAuth token exchange", &err))?;

        let token_status = token_response.status();
        if !token_status.is_success() {
            return Err(report!(
                "Google OAuth token exchange failed with HTTP {token_status}"
            ));
        }

        let token_body: GoogleTokenResponse = token_response
            .json()
            .await
            .map_err(|_| report!("Google OAuth token exchange returned invalid JSON"))?;
        let raw_access_token = token_body
            .access_token
            .ok_or_else(|| report!("Google OAuth response missing access_token"))?;

        GmailAccessToken::try_new(raw_access_token)
            .map_err(|_| report!("Google OAuth response contained an invalid access_token"))
    }

    async fn download_attachment(
        &self,
        access_token: &GmailAccessToken,
        attachment: &PendingAttachment,
    ) -> Result<Bytes, GmailDownloadError> {
        let email_api = EmailApiClientServiceImpl::new(
            self.email_api_repository.clone(),
            StaticTokenSource::new(access_token.expose()),
            AlwaysAllowRateLimiter,
        );

        let bytes = email_api
            .get_attachment(
                attachment.link_id,
                &attachment.email_provider_id,
                &attachment.provider_attachment_id,
            )
            .await
            .map_err(classify_gmail_error)?;

        Ok(Bytes::from(bytes))
    }
}

pub(crate) fn classify_gmail_error(error: EmailApiError) -> GmailDownloadError {
    match error {
        EmailApiError::NotFound => GmailDownloadError::Skipped { status_code: 404 },
        EmailApiError::Permanent { message } if message.starts_with("Gmail API returned 400") => {
            GmailDownloadError::Skipped { status_code: 400 }
        }
        EmailApiError::Transient { message } if message.starts_with("Gmail API returned 500") => {
            GmailDownloadError::Skipped { status_code: 500 }
        }
        EmailApiError::AuthRequired => {
            GmailDownloadError::Failed(report!("Gmail API authentication failed (HTTP 401)"))
        }
        EmailApiError::Forbidden => {
            GmailDownloadError::Failed(report!("Gmail API request forbidden (HTTP 403)"))
        }
        EmailApiError::RateLimited { .. } => {
            GmailDownloadError::Failed(report!("Gmail API rate limit exceeded"))
        }
        EmailApiError::Conflict => {
            GmailDownloadError::Failed(report!("Gmail API conflict (HTTP 409)"))
        }
        EmailApiError::ContentTooLarge => {
            GmailDownloadError::Failed(report!("Gmail attachment exceeds size limit"))
        }
        EmailApiError::Transient { .. } => {
            GmailDownloadError::Failed(report!("transient Gmail API failure"))
        }
        EmailApiError::Permanent { .. } => {
            GmailDownloadError::Failed(report!("permanent Gmail API failure"))
        }
        _ => GmailDownloadError::Failed(report!("Gmail attachment download failed")),
    }
}

fn sanitize_reqwest_error(operation: &'static str, error: &reqwest::Error) -> Report {
    if error.is_timeout() {
        return report!("{operation} timed out");
    }
    if error.is_redirect() {
        return report!("{operation} refused HTTP redirect");
    }
    if error.is_connect() {
        return report!("{operation} connection failed");
    }
    if let Some(status) = error.status() {
        return report!("{operation} failed with HTTP {status}");
    }
    report!("{operation} request failed")
}

/// HTTP adapter implementing [`SfsAttachmentUploader`] via `StaticFileServiceClient`.
pub(crate) struct HttpSfsAttachmentUploader {
    client: StaticFileServiceClient,
}

impl HttpSfsAttachmentUploader {
    pub(crate) fn new(
        sfs_url: &ValidatedSfsUrl,
        auth_key: &InternalAuthKey,
    ) -> Result<Self, Report> {
        let client = StaticFileServiceClient::try_new_without_redirects(
            auth_key.expose().to_owned(),
            sfs_url.as_str().to_owned(),
        )
        .map_err(|_| report!("failed to initialize Static File Service HTTP client"))?;

        Ok(Self { client })
    }
}

impl SfsAttachmentUploader for HttpSfsAttachmentUploader {
    async fn upload_attachment(&self, bytes: Bytes, mime_type: &str) -> Result<Uuid, Report> {
        let retry_strategy = ExponentialBackoff::from_millis(2)
            .factor(100)
            .take(SFS_UPLOAD_MAX_ATTEMPTS - 1);
        let mut attempt = 0usize;

        let response = Retry::start(retry_strategy, || {
            attempt += 1;
            let current_attempt = attempt;
            let bytes = bytes.clone();
            let mime_type = mime_type.to_owned();
            async move {
                match self
                    .client
                    .put_file_with_bytes(SFS_UPLOAD_FILE_NAME, bytes, mime_type)
                    .await
                {
                    Ok(response) => Ok(response),
                    Err(error) => {
                        let sanitized = sanitize_sfs_upload_error(&error, current_attempt);
                        tracing::warn!(
                            attempt = current_attempt,
                            max_attempts = SFS_UPLOAD_MAX_ATTEMPTS,
                            will_retry = current_attempt < SFS_UPLOAD_MAX_ATTEMPTS,
                            error = %sanitized.format_current_context(),
                            "SFS upload attempt failed"
                        );
                        Err(sanitized)
                    }
                }
            }
        })
        .await?;

        Uuid::parse_str(&response.id)
            .map_err(|_| report!("SFS upload response returned an invalid file UUID"))
    }
}

fn sanitize_sfs_upload_error(error: &anyhow::Error, attempt: usize) -> Report {
    if let Some(req_err) = error.downcast_ref::<reqwest::Error>() {
        if let Some(status) = req_err.status() {
            return report!(
                "SFS upload failed with HTTP {status} (attempt {attempt}/{SFS_UPLOAD_MAX_ATTEMPTS})"
            );
        }
        if req_err.is_timeout() {
            return report!("SFS upload timed out (attempt {attempt}/{SFS_UPLOAD_MAX_ATTEMPTS})");
        }
        if req_err.is_redirect() {
            return report!(
                "SFS upload refused HTTP redirect (attempt {attempt}/{SFS_UPLOAD_MAX_ATTEMPTS})"
            );
        }
        if req_err.is_connect() {
            return report!(
                "SFS upload connection failed (attempt {attempt}/{SFS_UPLOAD_MAX_ATTEMPTS})"
            );
        }
    }

    report!("SFS upload request failed (attempt {attempt}/{SFS_UPLOAD_MAX_ATTEMPTS})")
}

/// Tracing subscriber emitting only `backfill_sfs_attachments` diagnostics to stderr.
pub(crate) fn subscriber(
    operator_filter: EnvFilter,
    diagnostics: impl for<'a> MakeWriter<'a> + Send + Sync + 'static,
) -> impl Subscriber + Send + Sync {
    // Restrict targets independently of RUST_LOG so sqlx, reqwest, hyper, and other dependency
    // crates cannot emit credentials, auth headers, OAuth tokens, URLs, or email addresses even
    // under RUST_LOG=trace.
    let allowed_targets = filter_fn(|metadata| {
        let target = metadata.target();
        target == "backfill_sfs_attachments" || target.starts_with("backfill_sfs_attachments::")
    });

    tracing_subscriber::registry().with(
        tracing_subscriber::fmt::layer()
            .with_writer(diagnostics)
            .with_span_events(FmtSpan::CLOSE)
            .with_filter(operator_filter)
            .with_filter(allowed_targets),
    )
}
