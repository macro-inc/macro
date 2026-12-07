//! `AccountLinks`: changes to the accounts users linked and the grants
//! behind them.

use std::borrow::Cow;
use std::net::{IpAddr, Ipv4Addr};
use std::sync::Arc;

use authentication_service_rpc::api::{
    CompletedMicrosoftGrant, FusionAuthUserId, IdentityProviderName, InboxGrantRelocation,
    LinkedEmail, MacroUserIdStr, ReleasedMicrosoftGrant,
};
use authentication_service_rpc::{AccountLinks, ErrorCode, ErrorResponse};
use fusionauth::FusionAuthClient;
use fusionauth::error::FusionAuthClientError;
use fusionauth::identity_provider::{IdentityProviderLink, LinkUserRequest};
use github_core::models::GithubError;
use tracing::Instrument;
use uuid::Uuid;

use super::provider_tokens::GMAIL_IDP_NAME;
use super::{AuthRpc, GithubAccounts, Settlement, SubscriptionPeriods};
use crate::domain::microsoft::MicrosoftAuthError;
use crate::outbound::google_identity_links::{RemoveIdentityLinkError, remove_identity_link};

#[cfg(test)]
mod test;

/// Why a shared mailbox's grant was not relocated.
#[derive(Debug, thiserror::Error)]
pub(crate) enum RelocateInboxGrantError {
    /// The owner holds no grant for the mailbox.
    #[error("owner holds no grant for mailbox")]
    NoOwnerGrant,
    /// A FusionAuth step failed; the message names it.
    #[error("{0}")]
    Failed(&'static str),
}

impl From<RelocateInboxGrantError> for ErrorResponse {
    fn from(error: RelocateInboxGrantError) -> Self {
        let code = match &error {
            RelocateInboxGrantError::NoOwnerGrant => ErrorCode::NotFound,
            RelocateInboxGrantError::Failed(_) => ErrorCode::Internal,
        };
        ErrorResponse::new(code, error.to_string())
    }
}

/// Provisions a dedicated FusionAuth user for a shared mailbox and relocates the mailbox's
/// Google grant onto it, so the inbox keeps syncing no matter which connector stays; the
/// dedicated user's id.
///
/// A Google identity binds to exactly one FusionAuth user, so the grant is moved by
/// unlinking it from the owner and re-linking it to the shared user. If the re-link fails
/// the owner is re-linked (rollback) so the inbox keeps syncing on the original grant.
/// Idempotent: returns the shared user unchanged when the grant already lives there.
///
/// The dedicated user ends up **deactivated**: it exists only to hold the grant (token
/// refresh reads the stored link directly and never authenticates the user), so leaving
/// it active would expose unintended sign-in paths — Google login, passwordless, and
/// password reset all resolve to it by email/identity. Links are only ever created while
/// the user is active, so an existing deactivated stub is reactivated for the duration
/// of the relink and deactivated again afterwards.
///
/// `desired_user_id`, when set, is the id the dedicated user is created with, keeping the
/// FusionAuth id aligned with the mailbox's minted `macro_user.id`.
#[tracing::instrument(skip_all)]
pub(crate) async fn relocate_inbox_grant(
    auth: &FusionAuthClient,
    email: &str,
    owner_fusionauth_user_id: &str,
    desired_user_id: Option<&str>,
) -> Result<String, RelocateInboxGrantError> {
    let idp_id = auth
        .get_identity_provider_id_by_name(GMAIL_IDP_NAME)
        .await
        .map_err(|e| {
            tracing::error!(error=?e, "relocate_inbox_grant: failed to get identity provider id");
            RelocateInboxGrantError::Failed("unable to get identity provider id")
        })?;

    // Get-or-create the dedicated mailbox user. In Develop, the mailbox email must be on
    // the signup allowlist; the create-user webhook then no-ops because the verified
    // MacroDB User for this mailbox already exists (created during promotion), so no Stripe
    // customer is provisioned. Freshly created users start active; they are deactivated once
    // the grant is in place.
    let shared_user_id = match auth.get_user_id_by_email(email).await {
        Ok(id) => id,
        Err(FusionAuthClientError::UserDoesNotExist) => {
            let user = fusionauth::user::create::User {
                data: None,
                email: Cow::Borrowed(email),
                password: Cow::Owned(uuid::Uuid::new_v4().to_string()),
                username: Some(Cow::Borrowed(email)),
            };
            let created = match desired_user_id {
                Some(id) => {
                    auth.create_user_with_id(id, user, true, IpAddr::V4(Ipv4Addr::LOCALHOST))
                        .await
                }
                None => {
                    auth.create_user(user, true, IpAddr::V4(Ipv4Addr::LOCALHOST))
                        .await
                }
            };
            created.map_err(|e| {
                tracing::error!(error=?e, "relocate_inbox_grant: failed to create shared mailbox user");
                RelocateInboxGrantError::Failed("unable to create shared mailbox user")
            })?
        }
        Err(e) => {
            tracing::error!(error=?e, "relocate_inbox_grant: failed to look up shared mailbox user");
            return Err(RelocateInboxGrantError::Failed(
                "unable to look up shared mailbox user",
            ));
        }
    };

    // Deliberately best-effort: by the time this runs the grant has already moved to the
    // stub, and the caller re-homes the link's fusionauth_user_id only on a success
    // response. Failing the request here would skip that re-home and break token
    // resolution for the inbox — a hard failure — whereas an active stub merely retains
    // the pre-deactivation security posture until the next relocation converges it.
    let ensure_deactivated = |user_id: String| async move {
        match auth.get_user_active(&user_id).await {
            Ok(false) => {}
            Ok(true) => {
                if let Err(e) = auth.deactivate_user(&user_id).await {
                    tracing::error!(error=?e, %user_id, "relocate_inbox_grant: failed to deactivate shared mailbox user");
                }
            }
            Err(e) => {
                tracing::error!(error=?e, %user_id, "relocate_inbox_grant: failed to read shared mailbox user state");
            }
        }
    };

    // Idempotent: if the grant already lives on the shared user, just converge it to the
    // deactivated end-state.
    let shared_links = auth
        .get_links(&shared_user_id, Some(idp_id.clone()))
        .await
        .map_err(|e| {
            tracing::error!(error=?e, "relocate_inbox_grant: failed to read shared user links");
            RelocateInboxGrantError::Failed("unable to read shared user links")
        })?;
    if shared_links
        .iter()
        .any(|l| l.display_name.eq_ignore_ascii_case(email))
    {
        ensure_deactivated(shared_user_id.clone()).await;
        return Ok(shared_user_id);
    }

    // Links are only created against active users; a pre-existing stub from an earlier
    // partial relocation may be deactivated, so reactivate it for the relink.
    match auth.get_user_active(&shared_user_id).await {
        Ok(true) => {}
        Ok(false) => {
            auth.reactivate_user(&shared_user_id).await.map_err(|e| {
                tracing::error!(error=?e, "relocate_inbox_grant: failed to reactivate shared mailbox user");
                RelocateInboxGrantError::Failed("unable to reactivate shared mailbox user")
            })?;
        }
        Err(e) => {
            tracing::error!(error=?e, "relocate_inbox_grant: failed to read shared mailbox user state");
            return Err(RelocateInboxGrantError::Failed(
                "unable to read shared mailbox user state",
            ));
        }
    }

    // Capture the grant from the owner before moving it.
    let owner_links = auth
        .get_links(owner_fusionauth_user_id, Some(idp_id.clone()))
        .await
        .map_err(|e| {
            tracing::error!(error=?e, "relocate_inbox_grant: failed to read owner links");
            RelocateInboxGrantError::Failed("unable to read owner links")
        })?;
    let Some(owner_link) = owner_links
        .into_iter()
        .find(|l| l.display_name.eq_ignore_ascii_case(email))
    else {
        tracing::error!(
            email = %email,
            owner = %owner_fusionauth_user_id,
            "relocate_inbox_grant: owner holds no grant for mailbox"
        );
        return Err(RelocateInboxGrantError::NoOwnerGrant);
    };
    let sub = owner_link.identity_provider_user_id;
    let token = owner_link.token;

    let link_to = |user_id: &str| LinkUserRequest {
        identity_provider_link: IdentityProviderLink {
            display_name: Cow::Owned(email.to_owned()),
            identity_provider_id: Cow::Owned(idp_id.clone()),
            identity_provider_user_id: Cow::Owned(sub.clone()),
            user_id: Cow::Owned(user_id.to_string()),
            token: Cow::Owned(token.clone()),
        },
    };

    auth.unlink_user(owner_fusionauth_user_id, &idp_id, &sub)
        .await
        .map_err(|e| {
            tracing::error!(error=?e, "relocate_inbox_grant: failed to unlink owner grant");
            RelocateInboxGrantError::Failed("unable to unlink owner grant")
        })?;

    if let Err(e) = auth.link_user(link_to(&shared_user_id)).await {
        tracing::error!(error=?e, "relocate_inbox_grant: failed to link grant to shared user; rolling back to owner");
        // Roll back so the inbox keeps syncing on the owner's grant rather than ending up
        // with the grant attached to no one.
        if let Err(rollback) = auth.link_user(link_to(owner_fusionauth_user_id)).await {
            tracing::error!(error=?rollback, "relocate_inbox_grant: rollback re-link to owner also failed; grant is detached");
        }
        // Don't leave an active, grant-less stub squatting the mailbox email.
        ensure_deactivated(shared_user_id).await;
        return Err(RelocateInboxGrantError::Failed(
            "unable to link grant to shared user",
        ));
    }

    ensure_deactivated(shared_user_id.clone()).await;

    Ok(shared_user_id)
}

/// Why a shared mailbox's dedicated user was not deleted.
#[derive(Debug, thiserror::Error)]
pub(crate) enum DeleteInboxGrantUserError {
    /// The user is active, so not a mailbox stub.
    #[error("user is active; only deactivated mailbox stubs may be deleted")]
    Active,
    /// A FusionAuth step failed; the message names it.
    #[error("{0}")]
    Failed(&'static str),
}

impl From<DeleteInboxGrantUserError> for ErrorResponse {
    fn from(error: DeleteInboxGrantUserError) -> Self {
        let code = match &error {
            DeleteInboxGrantUserError::Active => ErrorCode::Conflict,
            DeleteInboxGrantUserError::Failed(_) => ErrorCode::Internal,
        };
        ErrorResponse::new(code, error.to_string())
    }
}

/// Hard-deletes the dedicated FusionAuth user minted for a shared mailbox, once the
/// mailbox itself has been torn down, so the stub doesn't squat the address forever.
///
/// Refuses to delete an **active** user: relocated mailbox stubs are always deactivated,
/// while real accounts are active, so the state doubles as a guard against a caller bug
/// pointing this at a human's account. Idempotent on an already-deleted user.
#[tracing::instrument(skip(auth))]
pub(crate) async fn delete_inbox_grant_user(
    auth: &FusionAuthClient,
    fusionauth_user_id: &str,
) -> Result<(), DeleteInboxGrantUserError> {
    match auth.get_user_active(fusionauth_user_id).await {
        Ok(false) => {}
        Ok(true) => {
            tracing::error!(
                %fusionauth_user_id,
                "delete_inbox_grant_user: refusing to delete an active user"
            );
            return Err(DeleteInboxGrantUserError::Active);
        }
        Err(FusionAuthClientError::UserDoesNotExist) => return Ok(()),
        Err(e) => {
            tracing::error!(error=?e, "delete_inbox_grant_user: failed to read user state");
            return Err(DeleteInboxGrantUserError::Failed(
                "unable to read user state",
            ));
        }
    }

    match auth.delete_user(fusionauth_user_id).await {
        // Already gone (possibly deleted between the state check above and here) — the
        // operation is idempotent, so treat as success.
        Ok(()) | Err(FusionAuthClientError::UserDoesNotExist) => Ok(()),
        Err(e) => {
            tracing::error!(error=?e, "delete_inbox_grant_user: failed to delete user");
            Err(DeleteInboxGrantUserError::Failed("unable to delete user"))
        }
    }
}

impl From<RemoveIdentityLinkError> for ErrorResponse {
    fn from(error: RemoveIdentityLinkError) -> Self {
        let code = match error {
            RemoveIdentityLinkError::NoIdentityProvider => ErrorCode::NotFound,
            RemoveIdentityLinkError::LookupProvider(_)
            | RemoveIdentityLinkError::FetchLinks(_)
            | RemoveIdentityLinkError::Unlink(_) => ErrorCode::Internal,
        };
        ErrorResponse::new(code, error.to_string())
    }
}

fn microsoft_not_configured(code: ErrorCode) -> ErrorResponse {
    ErrorResponse::new(code, "Microsoft OAuth is not configured")
}

impl<Github, Billing, Payments> AccountLinks for AuthRpc<Github, Billing, Payments>
where
    Github: GithubAccounts,
    Billing: Settlement,
    Payments: SubscriptionPeriods,
{
    type Error = ErrorResponse;

    #[tracing::instrument(skip_all)]
    async fn remove_link(
        &self,
        fusionauth_user_id: FusionAuthUserId,
        linked_email: LinkedEmail,
        provider: IdentityProviderName,
    ) -> Result<(), ErrorResponse> {
        tracing::info!("internal_remove_link");
        Ok(remove_identity_link(
            &self.auth_client,
            fusionauth_user_id.as_str(),
            linked_email.as_str(),
            provider.as_str(),
        )
        .await?)
    }

    #[tracing::instrument(skip_all)]
    async fn delete_github_link(&self, user: MacroUserIdStr<'static>) -> Result<(), ErrorResponse> {
        self.github
            .delete_user_github_link(&user)
            .await
            .map_err(|error| match error {
                GithubError::Upstream(upstream) => {
                    ErrorResponse::new(ErrorCode::Unavailable, upstream.to_string())
                }
                error => {
                    tracing::error!(error=?error, "failed to delete github link");
                    ErrorResponse::new(ErrorCode::Internal, "internal error occurred")
                }
            })
    }

    async fn completed_microsoft_grant(
        &self,
        attempt_id: Uuid,
        owner: Uuid,
    ) -> Result<CompletedMicrosoftGrant, ErrorResponse> {
        let service = self
            .microsoft_auth
            .as_ref()
            .ok_or_else(|| microsoft_not_configured(ErrorCode::NotFound))?;
        let grant = service
            .completed_grant(attempt_id, owner)
            .await
            .map_err(|error| {
                let code = match error {
                    MicrosoftAuthError::InvalidAttempt | MicrosoftAuthError::MissingPermissions => {
                        ErrorCode::Forbidden
                    }
                    _ => ErrorCode::Unavailable,
                };
                ErrorResponse::new(code, error.to_string())
            })?;
        Ok(CompletedMicrosoftGrant {
            calendar_requested: grant.calendar_requested,
            grant_id: grant.grant_id,
            generation: grant.generation,
            owner: grant.owner,
            email: grant.email,
            tenant_id: grant.tenant_id,
            mailbox_id: grant.mailbox_id,
            scopes: grant.scopes,
        })
    }

    async fn revoke_microsoft_grant(
        &self,
        grant: ReleasedMicrosoftGrant,
    ) -> Result<(), ErrorResponse> {
        let service = self
            .microsoft_auth
            .as_ref()
            .ok_or_else(|| microsoft_not_configured(ErrorCode::Unavailable))?;
        service
            .revoke_released_grant(grant.grant_id, grant.generation, &grant.owner)
            .await
            .map_err(|error| ErrorResponse::new(ErrorCode::Unavailable, error.to_string()))
    }

    async fn relocate_inbox_grant(
        &self,
        relocation: InboxGrantRelocation,
    ) -> Result<FusionAuthUserId, ErrorResponse> {
        // The grant is unlinked from the owner, then linked to the shared
        // user. A call dropped between the two (the caller's deadline, a
        // connection aging out, a drain) must not leave it linked to nobody,
        // so the relocation runs to completion on its own task.
        let (answer, answered) = tokio::sync::oneshot::channel();
        let auth_client = Arc::clone(&self.auth_client);
        tokio::spawn(
            async move {
                let shared = relocate_inbox_grant(
                    &auth_client,
                    relocation.email.as_str(),
                    relocation.owner_fusionauth_user_id.as_str(),
                    relocation
                        .desired_user_id
                        .as_ref()
                        .map(FusionAuthUserId::as_str),
                )
                .await;
                // The caller may be gone; the relocation is done either way.
                let _ = answer.send(shared);
            }
            .in_current_span(),
        );
        let shared = answered.await.map_err(|_| {
            tracing::error!("relocate_inbox_grant: the relocation task ended without answering");
            ErrorResponse::new(
                ErrorCode::Internal,
                "the relocation ended without answering",
            )
        })??;
        FusionAuthUserId::try_new(shared).map_err(|error| {
            tracing::error!(error=?error, "relocate_inbox_grant: FusionAuth answered an empty user id");
            ErrorResponse::new(ErrorCode::Internal, "FusionAuth answered an empty user id")
        })
    }

    async fn delete_inbox_grant_user(
        &self,
        fusionauth_user_id: FusionAuthUserId,
    ) -> Result<(), ErrorResponse> {
        Ok(delete_inbox_grant_user(&self.auth_client, fusionauth_user_id.as_str()).await?)
    }
}
