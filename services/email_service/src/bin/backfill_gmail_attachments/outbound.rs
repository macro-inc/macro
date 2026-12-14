#[cfg(test)]
mod test;

use std::cmp::Reverse;
use std::collections::HashMap;
use std::fmt;
use std::time::Duration;

use base64::{
    Engine as _,
    engine::general_purpose::{STANDARD, URL_SAFE, URL_SAFE_NO_PAD},
};
use bytes::Bytes;
use email_db_client::attachments::provider::upload_filters::{
    ATTACHMENT_MIME_TYPE_FILTERS, ATTACHMENT_WHITELISTED_DOMAINS,
};
use email_links_core::ports::LinkReads;
use email_service::util::upload_attachment::{
    UploadAttachmentError, determine_file_metadata, s3_error_code,
};
use email_types::gmail::AttachmentGetResponse;
use email_types::service::attachment::AttachmentUploadMetadata;
use email_types::service::link::UserProvider;
use macro_env::Environment;
use macro_user_id::user_id::MacroUserIdStr;
use reqwest::StatusCode;
use reqwest::header::{AUTHORIZATION, CONTENT_LENGTH, CONTENT_TYPE, HeaderValue};
use reqwest::redirect::Policy;
use rootcause::{Report, report};
use serde::{Deserialize, Serialize};
use service_urls::{DocumentStorageServiceUrl, GmailApiUrl, GoogleOauthTokenUrl};
use sha2::{Digest as _, Sha256};
use shared_types::document::response::{
    CreateDocumentRequest, CreateDocumentResponse, EMAIL_ATTACHMENT_NOT_FOUND_CODE,
};
use sqlx::{
    PgPool, Row as _,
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
use uuid::Uuid;

use crate::core::{
    AttachmentBackfillStore, BackfillMode, DssAttachmentUploader, DssUploadError, FusionauthApiKey,
    FusionauthIdentityProviderId, GmailAccessToken, GmailAttachmentSource, GmailClientId,
    GmailClientSecret, GmailDownloadError, InternalAuthKey, PendingAttachment, SslMode,
    TargetRefusal, UploadConcurrency, ValidatedDssUrl, ValidatedFusionauthBaseUrl,
    ValidatedPostgresTarget, validate_presigned_upload_url,
};

const APPLICATION_NAME: &str = "backfill_gmail_attachments";
const ACQUIRE_TIMEOUT: Duration = Duration::from_secs(5);
const HTTP_TIMEOUT: Duration = Duration::from_secs(30);
const MAX_DB_POOL_CONNECTIONS: u32 = 60;
const DRY_RUN_MAX_DB_CONNECTIONS: u32 = 4;

const DSS_AUTH_HEADER_KEY: &str = "x-document-storage-service-auth-key";
const DSS_USER_ID_HEADER_KEY: &str = "x-document-storage-service-user-id";
const AMZ_CHECKSUM_SHA256_HEADER: &str = "x-amz-checksum-sha256";

/// Combined query for conditions 1-4:
/// 1. user sent the message
/// 2. message has the IMPORTANT label
/// 3. message came from someone with the same domain as the user
/// 4. sender domain is in the whitelisted domains
const COMBINED_CONDITIONS_QUERY_PREFIX: &str = r#"
        SELECT DISTINCT
            a.id AS attachment_db_id,
            m.provider_id as email_provider_id,
            a.provider_attachment_id,
            a.mime_type,
            a.filename,
            m.internal_date_ts
        FROM email_attachments a
        JOIN email_messages m ON a.message_id = m.id
        JOIN email_threads t ON m.thread_id = t.id
        WHERE t.link_id = $1
        AND a.filename IS NOT NULL
        AND a.import_deleted_at IS NULL
    "#;

const COMBINED_CONDITIONS_QUERY_SUFFIX: &str = r#"
            AND EXISTS (
                SELECT 1
                FROM email_messages m2
                LEFT JOIN email_message_labels ml ON m2.id = ml.message_id
                LEFT JOIN email_labels l ON ml.label_id = l.id
                LEFT JOIN email_contacts c ON m2.from_contact_id = c.id
                JOIN email_links link ON t.link_id = link.id
                WHERE m2.thread_id = t.id
                    AND (
                        m2.is_sent = true
                        OR l.name = 'IMPORTANT'
                        OR (
                            c.email_address IS NOT NULL
                            AND RIGHT(c.email_address, LENGTH(RIGHT(link.email_address,
                                LENGTH(link.email_address) - POSITION('@' IN link.email_address)))) =
                            RIGHT(link.email_address, LENGTH(link.email_address) - POSITION('@' IN link.email_address))
        )
    "#;

const COMBINED_CONDITIONS_QUERY_END: &str = r#"
        )
        )
        ORDER BY m.internal_date_ts DESC
    "#;

/// Condition 5 query: thread involves a participant the user has previously sent mail to.
const PREVIOUSLY_CONTACTED_CONDITION_PREFIX: &str = r#"
WITH
user_email AS (
    SELECT
        email_address
    FROM
        public.email_links
    WHERE
        id = $1
),
previously_contacted_emails AS (
    SELECT DISTINCT
        ec.email_address
    FROM
        public.email_messages em
    JOIN
        public.email_message_recipients emr ON em.id = emr.message_id
    JOIN
        public.email_contacts ec ON emr.contact_id = ec.id
    WHERE
        em.link_id = $1
        AND em.is_sent = true
        AND ec.email_address != (SELECT email_address FROM user_email)
),
thread_participants AS (
    SELECT DISTINCT
        em.thread_id,
        ec.email_address
    FROM
        public.email_messages em
    JOIN
        public.email_contacts ec ON em.from_contact_id = ec.id
    WHERE
        em.link_id = $1
        AND ec.email_address != (SELECT email_address FROM user_email)

    UNION

    SELECT DISTINCT
        em.thread_id,
        ec.email_address
    FROM
        public.email_messages em
    JOIN
        public.email_message_recipients emr ON em.id = emr.message_id
    JOIN
        public.email_contacts ec ON emr.contact_id = ec.id
    WHERE
        em.link_id = $1
        AND ec.email_address != (SELECT email_address FROM user_email)
)
SELECT
    a.id AS attachment_db_id,
    m.provider_id as email_provider_id,
    a.provider_attachment_id,
    a.filename,
    a.mime_type,
    m.internal_date_ts
FROM
    public.email_attachments a
JOIN
    public.email_messages m ON a.message_id = m.id
JOIN
    public.email_contacts from_contact ON m.from_contact_id = from_contact.id
WHERE
    m.thread_id IN (
        SELECT DISTINCT
            tp.thread_id
        FROM
            thread_participants tp
        INNER JOIN
            previously_contacted_emails pce ON tp.email_address = pce.email_address
    )
    AND a.filename IS NOT NULL
    AND a.import_deleted_at IS NULL
    "#;

const PREVIOUSLY_CONTACTED_CONDITION_SUFFIX: &str = r#"
ORDER BY
    m.internal_date_ts DESC;
    "#;

/// Raw environment values loaded once via `macro_env_var` with redacted `Debug`.
#[derive(Default)]
pub(crate) struct RawEnvConfig {
    pub(crate) environment: Option<String>,
    pub(crate) database_url: Option<String>,
    pub(crate) macro_ids: Option<String>,
    pub(crate) dss_url: Option<String>,
    pub(crate) override_dss_url: Option<String>,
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
            .field("has_dss_url", &self.dss_url.is_some())
            .field("has_override_dss_url", &self.override_dss_url.is_some())
            .field("has_internal_auth_key", &self.internal_auth_key.is_some())
            .field("upload_concurrency", &self.upload_concurrency)
            .field("has_fusionauth_api_key", &self.fusionauth_api_key.is_some())
            .field(
                "has_fusionauth_base_url",
                &self.fusionauth_base_url.is_some(),
            )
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
            dss_url: read_optional_env_var("DSS_URL")?,
            override_dss_url: read_optional_env_var(
                DocumentStorageServiceUrl::OVERRIDE_ENV_VAR_NAME,
            )?,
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

fn decode_attachment_row(
    link_id: Uuid,
    row: &sqlx::postgres::PgRow,
) -> Result<PendingAttachment, Report> {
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
    let filename = row
        .try_get("filename")
        .map_err(|err| sanitize_sqlx_error("decoding pending attachment row", &err))?;
    let internal_date_ts = row
        .try_get("internal_date_ts")
        .map_err(|err| sanitize_sqlx_error("decoding pending attachment row", &err))?;

    Ok(PendingAttachment {
        link_id,
        attachment_db_id,
        email_provider_id,
        provider_attachment_id,
        mime_type,
        filename,
        internal_date_ts,
    })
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
        reason = "ATTACHMENT_MIME_TYPE_FILTERS and ATTACHMENT_WHITELISTED_DOMAINS are shared compile-time SQL predicates with no email_db_client helper"
    )]
    async fn fetch_pending_attachments(
        &self,
        macro_id: &MacroUserIdStr<'_>,
    ) -> Result<Vec<PendingAttachment>, Report> {
        let link = email_links_outbound::PgEmailLinks::new(self.pool.clone())
            .link_by_macro_id(macro_id.as_ref())
            .await
            .map_err(|err| match err {
                email_links_outbound::EmailLinksError::Database(sqlx_err) => {
                    sanitize_sqlx_error("fetching email link", &sqlx_err)
                }
                _ => report!("fetching email link failed"),
            })?
            .ok_or_else(|| report!("no email link found for user"))?;

        if link.provider != UserProvider::Gmail {
            return Err(report!("latest email link for user is not a Gmail link"));
        }

        let combined_query = format!(
            "{COMBINED_CONDITIONS_QUERY_PREFIX}{ATTACHMENT_MIME_TYPE_FILTERS}{COMBINED_CONDITIONS_QUERY_SUFFIX}{ATTACHMENT_WHITELISTED_DOMAINS}{COMBINED_CONDITIONS_QUERY_END}"
        );
        let combined_rows = sqlx::query(&combined_query)
            .bind(link.id)
            .fetch_all(&self.pool)
            .await
            .map_err(|err| {
                sanitize_sqlx_error("fetching pending attachments (conditions 1-4)", &err)
            })?;

        let previously_contacted_query = format!(
            "{PREVIOUSLY_CONTACTED_CONDITION_PREFIX}{ATTACHMENT_MIME_TYPE_FILTERS}{PREVIOUSLY_CONTACTED_CONDITION_SUFFIX}"
        );
        let condition5_rows = sqlx::query(&previously_contacted_query)
            .bind(link.id)
            .fetch_all(&self.pool)
            .await
            .map_err(|err| {
                sanitize_sqlx_error("fetching pending attachments (condition 5)", &err)
            })?;

        let combined_count = combined_rows.len();
        let condition5_count = condition5_rows.len();

        let mut unique_attachments = HashMap::with_capacity(combined_count + condition5_count);
        for row in combined_rows.iter().chain(condition5_rows.iter()) {
            let attachment = decode_attachment_row(link.id, row)?;
            unique_attachments.insert(attachment.attachment_db_id, attachment);
        }

        let mut result: Vec<PendingAttachment> = unique_attachments.into_values().collect();
        result.sort_by_key(|item| (Reverse(item.internal_date_ts), item.attachment_db_id));

        tracing::debug!(
            link_id = %link.id,
            combined_rows = combined_count,
            condition5_rows = condition5_count,
            unique_rows = result.len(),
            "fetched unique candidate attachments for user"
        );

        Ok(result)
    }

    async fn attachment_exists_in_dss(
        &self,
        link_id: Uuid,
        attachment_db_id: Uuid,
    ) -> Result<bool, Report> {
        email_db_client::attachments::provider::get_document_id_by_att_id_and_link(
            &self.pool,
            link_id,
            attachment_db_id,
        )
        .await
        .map(|doc_id| doc_id.is_some())
        .map_err(|err| match err.downcast_ref::<sqlx::Error>() {
            Some(sqlx_err) => sanitize_sqlx_error("checking existing DSS document", sqlx_err),
            None => report!("checking existing DSS document failed"),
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

#[derive(Deserialize)]
struct DssErrorCodeBody {
    code: String,
}

/// HTTP adapter implementing [`GmailAttachmentSource`] via FusionAuth, Google OAuth2, and Gmail.
pub(crate) struct HttpGmailAttachmentSource {
    http_client: reqwest::Client,
    auth: GmailAuthConfig,
    google_oauth_token_url: Url,
    gmail_api_base_url: Url,
}

impl HttpGmailAttachmentSource {
    pub(crate) fn new(environment: Environment, auth: GmailAuthConfig) -> Result<Self, Report> {
        let default_token_url = GoogleOauthTokenUrl::default_for_environment(environment);
        let token_url = Url::parse(default_token_url.as_str())
            .map_err(|_| report!("invalid default Google OAuth token URL"))?;
        let default_gmail_url = GmailApiUrl::default_for_environment(environment);
        let gmail_url = Url::parse(default_gmail_url.as_str())
            .map_err(|_| report!("invalid default Gmail API base URL"))?;
        Self::with_endpoints(auth, token_url, gmail_url)
    }

    pub(crate) fn with_endpoints(
        auth: GmailAuthConfig,
        google_oauth_token_url: Url,
        gmail_api_base_url: Url,
    ) -> Result<Self, Report> {
        let http_client = build_hardened_http_client("FusionAuth/OAuth/Gmail")?;

        Ok(Self {
            http_client,
            auth,
            google_oauth_token_url,
            gmail_api_base_url,
        })
    }

    fn fusionauth_auth_header(&self) -> Result<HeaderValue, Report> {
        let mut header = HeaderValue::from_str(self.auth.fusionauth_api_key.expose())
            .map_err(|_| report!("FUSIONAUTH_API_KEY is not a valid HTTP header value"))?;
        header.set_sensitive(true);
        Ok(header)
    }

    fn gmail_bearer_header(access_token: &GmailAccessToken) -> Result<HeaderValue, Report> {
        let mut header = HeaderValue::from_str(&format!("Bearer {}", access_token.expose()))
            .map_err(|_| report!("Gmail access token is not a valid HTTP header value"))?;
        header.set_sensitive(true);
        Ok(header)
    }

    fn attachment_url(&self, attachment: &PendingAttachment) -> Result<Url, Report> {
        let mut url = self.gmail_api_base_url.clone();
        {
            let mut segments = url
                .path_segments_mut()
                .map_err(|()| report!("failed to construct Gmail attachment URL"))?;
            segments.pop_if_empty();
            segments.extend([
                "users",
                "me",
                "messages",
                &attachment.email_provider_id,
                "attachments",
                &attachment.provider_attachment_id,
            ]);
        }
        Ok(url)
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
        let url = self
            .attachment_url(attachment)
            .map_err(GmailDownloadError::Failed)?;
        let auth_header =
            Self::gmail_bearer_header(access_token).map_err(GmailDownloadError::Failed)?;

        let response = self
            .http_client
            .get(url)
            .header(AUTHORIZATION, auth_header)
            .send()
            .await
            .map_err(|err| {
                GmailDownloadError::Failed(sanitize_reqwest_error(
                    "Gmail attachment download",
                    &err,
                ))
            })?;

        let status = response.status();
        if !status.is_success() {
            return Err(classify_gmail_status(status));
        }

        let body: AttachmentGetResponse = response.json().await.map_err(|_| {
            GmailDownloadError::Failed(report!("Gmail attachment response returned invalid JSON"))
        })?;
        let encoded = body.data.ok_or_else(|| {
            GmailDownloadError::Failed(report!("Gmail attachment response missing data field"))
        })?;

        let decoded = URL_SAFE
            .decode(&encoded)
            .or_else(|_| URL_SAFE_NO_PAD.decode(&encoded))
            .map_err(|_| {
                GmailDownloadError::Failed(report!("Gmail attachment data is not valid base64url"))
            })?;

        Ok(Bytes::from(decoded))
    }
}

pub(crate) fn classify_gmail_status(status: StatusCode) -> GmailDownloadError {
    match status.as_u16() {
        400 => GmailDownloadError::Skipped { status_code: 400 },
        404 => GmailDownloadError::Skipped { status_code: 404 },
        500 => GmailDownloadError::Skipped { status_code: 500 },
        401 => GmailDownloadError::Failed(report!("Gmail API authentication failed (HTTP 401)")),
        403 => GmailDownloadError::Failed(report!("Gmail API request forbidden (HTTP 403)")),
        409 => GmailDownloadError::Failed(report!("Gmail API conflict (HTTP 409)")),
        413 => {
            GmailDownloadError::Failed(report!("Gmail attachment exceeds size limit (HTTP 413)"))
        }
        429 => GmailDownloadError::Failed(report!("Gmail API rate limit exceeded (HTTP 429)")),
        _ => GmailDownloadError::Failed(report!(
            "Gmail attachment download failed with HTTP {status}"
        )),
    }
}

/// Hardened HTTP adapter implementing [`DssAttachmentUploader`] with redirect-disabled,
/// proxy-disabled, bounded-timeout clients for both DSS API calls and presigned storage PUTs.
pub(crate) struct HttpDssAttachmentUploader {
    environment: Environment,
    dss_url: ValidatedDssUrl,
    internal_auth_key: InternalAuthKey,
    dss_client: reqwest::Client,
    storage_client: reqwest::Client,
}

impl HttpDssAttachmentUploader {
    pub(crate) fn new(
        environment: Environment,
        dss_url: ValidatedDssUrl,
        internal_auth_key: InternalAuthKey,
    ) -> Result<Self, Report> {
        let dss_client = build_hardened_http_client("Document Storage Service")?;
        let storage_client = build_hardened_http_client("presigned storage")?;

        Ok(Self {
            environment,
            dss_url,
            internal_auth_key,
            dss_client,
            storage_client,
        })
    }

    fn dss_auth_header(&self) -> Result<HeaderValue, Report> {
        let mut header = HeaderValue::from_str(self.internal_auth_key.expose())
            .map_err(|_| report!("INTERNAL_AUTH_KEY is not a valid HTTP header value"))?;
        header.set_sensitive(true);
        Ok(header)
    }

    fn dss_user_header(macro_id: &MacroUserIdStr<'_>) -> Result<HeaderValue, Report> {
        let mut header = HeaderValue::from_str(macro_id.as_ref())
            .map_err(|_| report!("macro user ID is not a valid HTTP header value"))?;
        header.set_sensitive(true);
        Ok(header)
    }

    fn validate_presigned_url(&self, raw: &str) -> Result<Url, Report> {
        validate_presigned_upload_url(self.environment, raw)
            .map_err(|reason| report!("DSS returned an invalid presigned upload URL: {reason}"))
    }
}

impl DssAttachmentUploader for HttpDssAttachmentUploader {
    async fn upload_attachment(
        &self,
        macro_id: &MacroUserIdStr<'_>,
        attachment: &PendingAttachment,
        bytes: Bytes,
    ) -> Result<(), DssUploadError> {
        let metadata = AttachmentUploadMetadata {
            attachment_db_id: attachment.attachment_db_id,
            email_provider_id: attachment.email_provider_id.clone(),
            provider_attachment_id: attachment.provider_attachment_id.clone(),
            mime_type: attachment.mime_type.clone(),
            filename: attachment.filename.clone(),
            internal_date_ts: attachment.internal_date_ts,
            message_db_id: Uuid::nil(),
            thread_db_id: Uuid::nil(),
            sender_email: None,
            subject: None,
        };

        let (file_name, file_type) = match determine_file_metadata(&metadata) {
            Ok(pair) => pair,
            Err(UploadAttachmentError::FileExtensionDeterminationFailed { .. }) => {
                return Err(DssUploadError::Skipped {
                    reason: "unsupported file extension or mime type",
                });
            }
            Err(UploadAttachmentError::FilenameMissing) => {
                return Err(DssUploadError::Skipped {
                    reason: "attachment filename is missing",
                });
            }
            Err(_) => {
                return Err(DssUploadError::Failed(report!(
                    "could not determine attachment document metadata"
                )));
            }
        };

        let (sha256_hex, sha256_base64) = calculate_hashes(&bytes);

        let create_request = CreateDocumentRequest {
            id: None,
            sha: sha256_hex,
            document_name: file_name,
            file_type: Some(file_type),
            mime_type: Some(attachment.mime_type.clone()),
            document_family_id: None,
            branched_from_id: None,
            branched_from_version_id: None,
            job_id: None,
            project_id: None,
            team_id: None,
            created_at: Some(attachment.internal_date_ts),
            email_attachment_id: Some(attachment.attachment_db_id),
            is_task: false,
            skip_history: true,
        };

        let auth_header = self.dss_auth_header().map_err(DssUploadError::Failed)?;
        let user_header = Self::dss_user_header(macro_id).map_err(DssUploadError::Failed)?;
        let create_url = Url::parse(&format!("{}/internal/documents", self.dss_url.as_str()))
            .map_err(|_| {
                DssUploadError::Failed(report!("failed to construct DSS create_document URL"))
            })?;

        let dss_response = self
            .dss_client
            .post(create_url)
            .header(DSS_AUTH_HEADER_KEY, auth_header)
            .header(DSS_USER_ID_HEADER_KEY, user_header)
            .json(&create_request)
            .send()
            .await
            .map_err(|err| {
                DssUploadError::Failed(sanitize_reqwest_error("DSS create_document", &err))
            })?;

        let status = dss_response.status();
        if !status.is_success() {
            if status == StatusCode::NOT_FOUND {
                let body = dss_response.text().await.unwrap_or_default();
                if serde_json::from_str::<DssErrorCodeBody>(&body)
                    .is_ok_and(|parsed| parsed.code == EMAIL_ATTACHMENT_NOT_FOUND_CODE)
                {
                    return Err(DssUploadError::Skipped {
                        reason: "attachment deleted before DSS link",
                    });
                }
            }
            return Err(DssUploadError::Failed(report!(
                "DSS create_document failed with HTTP {status}"
            )));
        }

        let created: CreateDocumentResponse = dss_response.json().await.map_err(|_| {
            DssUploadError::Failed(report!("DSS create_document returned invalid JSON"))
        })?;

        let Some(raw_presigned_url) = created.data.document_response.presigned_url else {
            return Ok(());
        };

        let presigned_url = self
            .validate_presigned_url(&raw_presigned_url)
            .map_err(DssUploadError::Failed)?;
        let content_type_header = HeaderValue::from_str(&created.data.content_type)
            .map_err(|_| DssUploadError::Failed(report!("DSS returned invalid content_type")))?;

        let content_length = bytes.len();
        let put_response = self
            .storage_client
            .put(presigned_url)
            .header(CONTENT_TYPE, content_type_header)
            .header(CONTENT_LENGTH, content_length)
            .header(AMZ_CHECKSUM_SHA256_HEADER, sha256_base64)
            .body(bytes)
            .send()
            .await
            .map_err(|err| {
                DssUploadError::Failed(sanitize_reqwest_error("presigned storage upload", &err))
            })?;

        let put_status = put_response.status();
        if !put_status.is_success() {
            let body = put_response.text().await.unwrap_or_default();
            let code = s3_error_code(&body);
            return Err(DssUploadError::Failed(report!(
                "presigned storage upload failed with HTTP {put_status}, code {}",
                code.as_deref().unwrap_or("none")
            )));
        }

        Ok(())
    }
}

fn calculate_hashes(data: &[u8]) -> (String, String) {
    let mut hasher = Sha256::new();
    hasher.update(data);
    let hash_bytes = hasher.finalize();

    let hex_hash = format!("{hash_bytes:x}");
    let base64_hash = STANDARD.encode(hash_bytes);

    (hex_hash, base64_hash)
}

fn build_hardened_http_client(label: &'static str) -> Result<reqwest::Client, Report> {
    reqwest::Client::builder()
        .redirect(Policy::none())
        .no_proxy()
        .timeout(HTTP_TIMEOUT)
        .build()
        .map_err(|_| report!("failed to initialize {label} HTTP client"))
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

/// Tracing subscriber emitting only `backfill_gmail_attachments` diagnostics to stderr.
pub(crate) fn subscriber(
    operator_filter: EnvFilter,
    diagnostics: impl for<'a> MakeWriter<'a> + Send + Sync + 'static,
) -> impl Subscriber + Send + Sync {
    // Restrict targets independently of RUST_LOG so sqlx, reqwest, hyper, and other dependency
    // crates cannot emit credentials, auth headers, OAuth tokens, URLs, or email addresses even
    // under RUST_LOG=trace.
    let allowed_targets = filter_fn(|metadata| {
        let target = metadata.target();
        target == "backfill_gmail_attachments" || target.starts_with("backfill_gmail_attachments::")
    });

    tracing_subscriber::registry().with(
        tracing_subscriber::fmt::layer()
            .with_writer(diagnostics)
            .with_span_events(FmtSpan::CLOSE)
            .with_filter(operator_filter)
            .with_filter(allowed_targets),
    )
}
