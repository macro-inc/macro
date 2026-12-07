//! `ProviderTokens`: access tokens of the Google, Outlook and GitHub
//! accounts users linked.

use authentication_service_rpc::api::{
    FusionAuthUserId, GithubAccessToken, GithubLink, GoogleAccessToken, LinkedEmail,
    MacroUserIdStr, MicrosoftAccessToken, MicrosoftGrantBinding,
};
use authentication_service_rpc::{ErrorCode, ErrorResponse, ProviderTokens};
use fusionauth::FusionAuthClient;
use fusionauth::error::FusionAuthClientError;
use github_core::models::GithubError;
use upstream_error::UpstreamError;

use super::{AuthRpc, GithubAccounts, Settlement, SubscriptionPeriods};
use crate::domain::microsoft::{MicrosoftAccessGrant, MicrosoftAuthError};

#[cfg(test)]
mod test;

/// The FusionAuth identity provider that holds users' Gmail grants.
pub(crate) const GMAIL_IDP_NAME: &str = "google_gmail";

/// Why no Gmail access token was minted.
#[derive(Debug, thiserror::Error)]
pub(crate) enum GoogleTokenError {
    /// No such link (or no Gmail provider, or no such FusionAuth user): the
    /// caller treats it as a missing grant, not a fault.
    #[error("No {} link found for this user", GMAIL_IDP_NAME)]
    NoLink,
    /// FusionAuth or Google could not answer.
    #[error(transparent)]
    Upstream(UpstreamError),
    /// Google refused the grant: revoked, expired, or blocked by the user's
    /// organization. The caller asks the user to reauthorize.
    #[error("unable to fetch {} access token", GMAIL_IDP_NAME)]
    Refused,
    /// Looking up the identity provider failed.
    #[error("unable to find idp")]
    ProviderLookup,
    /// Reading the user's links failed.
    #[error("unable to fetch links")]
    Links,
    /// Refreshing the token failed.
    #[error("unable to fetch {} access token", GMAIL_IDP_NAME)]
    Refresh,
}

impl From<GoogleTokenError> for ErrorResponse {
    fn from(error: GoogleTokenError) -> Self {
        let code = match &error {
            GoogleTokenError::NoLink => ErrorCode::NotFound,
            GoogleTokenError::Upstream(_) => ErrorCode::Unavailable,
            GoogleTokenError::Refused => ErrorCode::Forbidden,
            GoogleTokenError::ProviderLookup
            | GoogleTokenError::Links
            | GoogleTokenError::Refresh => ErrorCode::Internal,
        };
        ErrorResponse::new(code, error.to_string())
    }
}

/// A fresh Gmail access token for `fusionauth_user_id`'s linked Google
/// account `email`. A FusionAuth user can hold several Google links, one
/// per address; FusionAuth keeps Google's capitalization while Macro stores
/// lowercase addresses, so the address matches case-insensitively.
#[tracing::instrument(skip_all)]
pub(crate) async fn google_access_token(
    auth_client: &FusionAuthClient,
    fusionauth_user_id: &str,
    email: &str,
) -> Result<GoogleAccessToken, GoogleTokenError> {
    let idp_id = auth_client
        .get_identity_provider_id_by_name(GMAIL_IDP_NAME)
        .await
        .map_err(provider_lookup_error)?;

    let links = auth_client
        .get_links(fusionauth_user_id, Some(idp_id.clone()))
        .await
        .map_err(|e| links_error(e, fusionauth_user_id))?;

    let link = links
        .into_iter()
        .find(|l| l.display_name.eq_ignore_ascii_case(email))
        .ok_or_else(|| {
            // NOTE: this is going to be something we encounter a lot until users reauthenticate
            // their gmail so I'm downgrading to a debug to not overflow logs
            tracing::debug!(
                "link not found for user id {} and idp id {}",
                fusionauth_user_id,
                idp_id.as_str()
            );
            GoogleTokenError::NoLink
        })?;

    let token_response = auth_client
        .refresh_google_token(link.token.as_str())
        .await
        .map_err(|e| refresh_error(e, fusionauth_user_id))?;

    Ok(GoogleAccessToken {
        access_token: token_response.access_token,
    })
}

pub(crate) fn provider_lookup_error(error: FusionAuthClientError) -> GoogleTokenError {
    // No Gmail identity provider configured (e.g. local / --no-doppler
    // stacks, or a deployment without the Google integration). This is
    // an expected "no grant" outcome, not a server fault: the email
    // service treats it as NoGmailGrant and skips inbox init, while an
    // internal error would surface as a hard login failure.
    if matches!(error, FusionAuthClientError::NoIdentityProviderFound) {
        tracing::debug!(error=?error, "no {} identity provider configured", GMAIL_IDP_NAME);
        return GoogleTokenError::NoLink;
    }
    if let Some(upstream) = error.upstream() {
        return GoogleTokenError::Upstream(upstream);
    }
    tracing::error!(error=?error, "unable to find idp id for {}", GMAIL_IDP_NAME);
    GoogleTokenError::ProviderLookup
}

pub(crate) fn links_error(
    error: FusionAuthClientError,
    fusionauth_user_id: &str,
) -> GoogleTokenError {
    if let Some(upstream) = error.upstream() {
        return GoogleTokenError::Upstream(upstream);
    }
    // The grant's FusionAuth user is gone, so there is no grant.
    if matches!(error, FusionAuthClientError::UserDoesNotExist) {
        tracing::warn!(
            fusionauth_user_id,
            "no fusionauth user for {} grant",
            GMAIL_IDP_NAME
        );
        return GoogleTokenError::NoLink;
    }
    tracing::error!(error=?error, "error fetching {} links for userid {}", GMAIL_IDP_NAME, fusionauth_user_id);
    GoogleTokenError::Links
}

pub(crate) fn refresh_error(
    error: FusionAuthClientError,
    fusionauth_user_id: &str,
) -> GoogleTokenError {
    if let Some(upstream) = error.upstream() {
        tracing::warn!(error=%error, "google token refresh failed upstream");
        return GoogleTokenError::Upstream(upstream);
    }
    match &error {
        // A revoked or expired grant is an expected outcome the caller
        // handles by asking the user to reauthorize.
        FusionAuthClientError::InvalidGrant => {
            tracing::warn!(error=?error, "refresh token rejected for userid {}", fusionauth_user_id);
            GoogleTokenError::Refused
        }
        // The user's organization blocks Macro. Callers treat it like a
        // revoked grant, so they ask for reauthorization instead of retrying.
        FusionAuthClientError::GrantBlocked { reason } => {
            tracing::warn!(reason = %reason, "{} grant blocked by policy for userid {}", GMAIL_IDP_NAME, fusionauth_user_id);
            GoogleTokenError::Refused
        }
        _ => {
            tracing::error!(error=?error, "error fetching access token for userid {}", fusionauth_user_id);
            GoogleTokenError::Refresh
        }
    }
}

/// The answer to a Microsoft token request that failed: a grant that is gone
/// or lacks permissions needs the user to authorize again; anything else is
/// worth a retry.
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "served once the listener can build its TLS configuration"
    )
)]
fn microsoft_token_error(error: MicrosoftAuthError) -> ErrorResponse {
    let code = match error {
        MicrosoftAuthError::ReauthorizationRequired | MicrosoftAuthError::MissingPermissions => {
            ErrorCode::ReauthorizationRequired
        }
        _ => ErrorCode::Unavailable,
    };
    ErrorResponse::new(code, error.to_string())
}

#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "served once the listener can build its TLS configuration"
    )
)]
fn microsoft_not_configured() -> ErrorResponse {
    ErrorResponse::new(ErrorCode::NotFound, "Microsoft OAuth is not configured")
}

#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "served once the listener can build its TLS configuration"
    )
)]
fn microsoft_token(grant: MicrosoftAccessGrant, cached: Option<bool>) -> MicrosoftAccessToken {
    MicrosoftAccessToken {
        access_token: grant.as_str().to_owned(),
        scopes: grant.scopes,
        cached,
    }
}

impl<Github, Billing, Payments> ProviderTokens for AuthRpc<Github, Billing, Payments>
where
    Github: GithubAccounts,
    Billing: Settlement,
    Payments: SubscriptionPeriods,
{
    type Error = ErrorResponse;

    async fn google_access_token(
        &self,
        fusionauth_user_id: FusionAuthUserId,
        email: LinkedEmail,
    ) -> Result<GoogleAccessToken, ErrorResponse> {
        Ok(google_access_token(
            &self.auth_client,
            fusionauth_user_id.as_str(),
            email.as_str(),
        )
        .await?)
    }

    async fn microsoft_access_token(
        &self,
        binding: MicrosoftGrantBinding,
        force_refresh: bool,
    ) -> Result<MicrosoftAccessToken, ErrorResponse> {
        let service = self
            .microsoft_auth
            .as_ref()
            .ok_or_else(microsoft_not_configured)?;
        let grant = service
            .access_token(
                binding.link_id,
                binding.generation,
                binding.sync_generation,
                force_refresh,
            )
            .await
            .map_err(microsoft_token_error)?;
        let cached = grant.cached;
        Ok(microsoft_token(grant, Some(cached)))
    }

    async fn microsoft_disconnect_token(
        &self,
        binding: MicrosoftGrantBinding,
    ) -> Result<MicrosoftAccessToken, ErrorResponse> {
        let service = self
            .microsoft_auth
            .as_ref()
            .ok_or_else(microsoft_not_configured)?;
        let grant = service
            .disconnect_token(binding.link_id, binding.generation, binding.sync_generation)
            .await
            .map_err(microsoft_token_error)?;
        Ok(microsoft_token(grant, None))
    }

    #[tracing::instrument(skip_all)]
    async fn github_link(
        &self,
        user: MacroUserIdStr<'static>,
    ) -> Result<GithubLink, ErrorResponse> {
        match self.github.user_access_token(&user).await {
            Ok(token) => Ok(GithubLink::Linked(GithubAccessToken {
                access_token: token.as_str().to_owned(),
            })),
            Err(GithubError::NoLinkFound) => Ok(GithubLink::NotLinked),
            Err(GithubError::ReauthenticationRequired) => Ok(GithubLink::ReauthenticationRequired),
            Err(GithubError::Upstream(error)) => Err(ErrorResponse::new(
                ErrorCode::Unavailable,
                error.to_string(),
            )),
            Err(error) => {
                tracing::error!(error=?error, "failed to read github access token");
                Err(ErrorResponse::new(ErrorCode::Internal, "internal error"))
            }
        }
    }
}
