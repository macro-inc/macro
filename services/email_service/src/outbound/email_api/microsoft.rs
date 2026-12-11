//! Generation-scoped Microsoft credentials and the email domain's provider adapter.

use authentication_service_rpc::api::{MicrosoftAccessToken, MicrosoftGrantBinding};
use authentication_service_rpc::client::AuthRpcClient;
use authentication_service_rpc::{AuthRpcError, ErrorCode, ProviderTokens};
use email_api_client_core::{models::*, ports::*, service::mailbox::MailboxApiService};
use tracing::Instrument;
use {email_core::mailbox::MailboxGateway, email_core::mailbox::MailboxKey};

mod contacts;
mod drafts;
mod watches;

#[derive(Clone)]
pub struct MicrosoftCredentialsClient(pub AuthRpcClient);

impl email_core::mailbox::credentials::MailboxCredentialGateway for MicrosoftCredentialsClient {
    async fn acquire(
        &self,
        mailbox: MailboxAccess,
        freshness: TokenFreshness,
    ) -> Result<email_core::mailbox::credentials::MailboxCredentialToken, TokenError> {
        let fresh = matches!(freshness, TokenFreshness::Fresh);
        let span = tracing::info_span!(
            "outlook.token.acquire",
            mailbox.link_id = %mailbox.link_id,
            mailbox.sync_generation = mailbox.sync_generation,
            outlook.token_refresh_requested = fresh,
            outlook.token_cache = tracing::field::Empty,
            outlook.outcome = tracing::field::Empty,
            http.response.status_code = tracing::field::Empty,
            otel.status_description = tracing::field::Empty,
        );
        let result = self
            .0
            .microsoft_access_token(
                MicrosoftGrantBinding {
                    link_id: mailbox.link_id,
                    generation: mailbox.grant_generation,
                    sync_generation: mailbox.sync_generation,
                },
                fresh,
            )
            .instrument(span.clone())
            .await;
        record_token(&span, &result);
        result
            .map(
                |response| email_core::mailbox::credentials::MailboxCredentialToken {
                    token: AccessToken::new(response.access_token),
                    scopes: response.scopes,
                },
            )
            .map_err(|error| {
                if requires_reauthorization(&error) {
                    TokenError::ReauthRequired
                } else {
                    TokenError::Transient {
                        message: "Microsoft authorization is temporarily unavailable".into(),
                    }
                }
            })
    }
}

/// The grant is gone, lacks permissions or was refused: only the user can
/// fix it by authorizing again.
fn requires_reauthorization(error: &AuthRpcError) -> bool {
    matches!(
        error.code(),
        Some(ErrorCode::ReauthorizationRequired | ErrorCode::Forbidden)
    )
}

/// `hit` only when authentication served a cached token; a refresh, a
/// failure or an older authentication service that does not say is a `miss`.
fn record_token(span: &tracing::Span, result: &Result<MicrosoftAccessToken, AuthRpcError>) {
    let cached = matches!(result, Ok(token) if token.cached == Some(true));
    span.record("outlook.token_cache", if cached { "hit" } else { "miss" });
    let outcome = match result {
        Ok(_) => "ok",
        Err(error) if requires_reauthorization(error) => "auth_required",
        Err(_) => "unavailable",
    };
    span.record("outlook.outcome", outcome);
    if let Err(error) = result {
        span.record("otel.status_description", tracing::field::display(error));
    }
}

/// The adapter depends only on the foreign domain service and its capability ports.
/// Concrete Graph and storage adapters are supplied by the composition root.
#[derive(Clone)]
pub struct ProviderMailboxGateway<R, T, L>(pub MailboxApiService<R, T, L>);

fn access(mailbox: MailboxKey) -> MailboxAccess {
    MailboxAccess {
        link_id: mailbox.link_id,
        sync_generation: mailbox.sync_generation,
        grant_generation: mailbox.grant_generation,
    }
}

impl<R, T, L> email_core::mailbox::projection::MailboxAttachmentAccess
    for ProviderMailboxGateway<R, T, L>
where
    R: MailboxContentReader + ScopedMailboxRepository,
    T: MailboxTokenSource,
    L: ProviderRateLimiter,
{
    async fn download(
        &self,
        provider: email_types::service::link::UserProvider,
        mailbox: MailboxKey,
        message_id: &str,
        attachment_id: &str,
    ) -> Result<Vec<u8>, email_core::mailbox::MailboxError> {
        if provider != email_types::service::link::UserProvider::Outlook {
            return Err(email_core::mailbox::MailboxError::Stale);
        }
        Ok(self
            .0
            .attachment(
                access(mailbox),
                &ProviderId::new(message_id)?,
                &ProviderId::new(attachment_id)?,
            )
            .await?)
    }
}

impl<R, T, L> MailboxGateway for ProviderMailboxGateway<R, T, L>
where
    R: MailboxContentReader + FolderChangeReader + MailboxRequestCount + ScopedMailboxRepository,
    T: MailboxTokenSource,
    L: ProviderRateLimiter,
{
    async fn folders(&self, mailbox: MailboxKey) -> Result<MailFolderCatalog, EmailApiError> {
        self.0.folders(access(mailbox)).await
    }
    async fn recoverable_folders(
        &self,
        mailbox: MailboxKey,
    ) -> Result<Vec<ProviderId>, EmailApiError> {
        self.0.recoverable_folders(access(mailbox)).await
    }
    async fn changes(
        &self,
        mailbox: MailboxKey,
        folder: &ProviderId,
        position: Option<&StreamToken>,
        start: RoundStart,
    ) -> Result<MailboxChangePage, EmailApiError> {
        self.0
            .changes(access(mailbox), folder, position, start)
            .await
    }
    async fn message(
        &self,
        mailbox: MailboxKey,
        id: &ProviderId,
        folders: &[MailFolder],
    ) -> Result<Option<MailboxMessage>, EmailApiError> {
        self.0.message(access(mailbox), id, folders).await
    }
    async fn admitted_requests(&self, mailbox: MailboxKey) -> Option<u64> {
        self.0.admitted_requests(access(mailbox)).await
    }
}

impl<R, T, L> email_core::mailbox::commands::MailboxCommandGateway
    for ProviderMailboxGateway<R, T, L>
where
    R: MailboxContentReader
        + FolderChangeReader
        + MailboxActionWriter
        + MailboxRequestCount
        + ScopedMailboxRepository,
    T: MailboxTokenSource,
    L: ProviderRateLimiter,
{
    async fn organization(
        &self,
        mailbox: MailboxKey,
        message: &ProviderId,
        folders: &[MailFolder],
    ) -> Result<Option<MailboxOrganization>, EmailApiError> {
        self.0.organization(access(mailbox), message, folders).await
    }
    async fn apply(
        &self,
        mailbox: MailboxKey,
        message: &ProviderId,
        action: &MessageAction,
        expected_version: Option<&str>,
    ) -> Result<email_api_client_core::models::MessageWriteReceipt, EmailApiError> {
        self.0
            .apply(access(mailbox), message, action, expected_version)
            .await
    }
}
