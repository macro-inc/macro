//! `AccountLinks`: changes to the accounts users linked and the grants
//! behind them.

use std::borrow::Cow;
use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr};
use std::sync::{Arc, Mutex, PoisonError, Weak};

use authentication_service_rpc::api::{
    CompletedMicrosoftGrant, FusionAuthUserId, IdentityProviderName, InboxGrantRelocation,
    LinkedEmail, MacroUserIdStr, ReleasedMicrosoftGrant,
};
use authentication_service_rpc::{AccountLinks, ErrorCode, ErrorResponse};
use fusionauth::FusionAuthClient;
use fusionauth::error::FusionAuthClientError;
use fusionauth::identity_provider::{IdentityProviderLink, Link, LinkUserRequest};
use github_core::models::GithubError;
use tokio_util::task::TaskTracker;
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
enum RelocateInboxGrantError {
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
/// The dedicated user ends up **deactivated**, whether or not the grant moved: it exists
/// only to hold the grant (token refresh reads the stored link directly and never
/// authenticates the user), so leaving it active would expose unintended sign-in paths —
/// Google login, passwordless, and password reset all resolve to it by email/identity.
/// Links are only ever created while the user is active, so an existing deactivated stub
/// is reactivated for the duration of the relink, once the owner is known to hold the
/// grant.
///
/// `desired_user_id`, when set, is the id the dedicated user is created with, keeping the
/// FusionAuth id aligned with the mailbox's minted `macro_user.id`.
#[tracing::instrument(skip_all)]
async fn relocate_inbox_grant(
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
    // customer is provisioned. Freshly created users start active; they are deactivated
    // below.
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

    let moved = move_grant(
        auth,
        &idp_id,
        email,
        owner_fusionauth_user_id,
        &shared_user_id,
    )
    .await;

    // Deliberately best-effort: after a move the caller re-homes the link's
    // fusionauth_user_id only on a success response, so failing the request here would
    // break token resolution for the inbox, whereas an active stub merely retains the
    // pre-deactivation security posture until the next relocation converges it. After a
    // failure the stub must not stay active either: it squats the mailbox email.
    ensure_deactivated(auth, &shared_user_id).await;

    moved.map(|()| shared_user_id)
}

/// Deactivates `user_id` unless it already is, logging a failure.
async fn ensure_deactivated(auth: &FusionAuthClient, user_id: &str) {
    match auth.get_user_active(user_id).await {
        Ok(false) => {}
        Ok(true) => {
            if let Err(e) = auth.deactivate_user(user_id).await {
                tracing::error!(error=?e, %user_id, "relocate_inbox_grant: failed to deactivate shared mailbox user");
            }
        }
        Err(e) => {
            tracing::error!(error=?e, %user_id, "relocate_inbox_grant: failed to read shared mailbox user state");
        }
    }
}

/// Whether `user_id` holds the Google grant of `email`: the link when it does.
async fn grant_of(
    auth: &FusionAuthClient,
    idp_id: &str,
    user_id: &str,
    email: &str,
) -> Result<Option<Link>, FusionAuthClientError> {
    let links = auth.get_links(user_id, Some(idp_id.to_owned())).await?;
    Ok(links
        .into_iter()
        .find(|link| link.display_name.eq_ignore_ascii_case(email)))
}

/// Moves the grant of `email` from the owner to the shared user, leaving it on exactly one
/// of them. `Ok` once the shared user holds it, also when it already did.
async fn move_grant(
    auth: &FusionAuthClient,
    idp_id: &str,
    email: &str,
    owner_fusionauth_user_id: &str,
    shared_user_id: &str,
) -> Result<(), RelocateInboxGrantError> {
    let shared_grant = grant_of(auth, idp_id, shared_user_id, email)
        .await
        .map_err(|e| {
            tracing::error!(error=?e, "relocate_inbox_grant: failed to read shared user links");
            RelocateInboxGrantError::Failed("unable to read shared user links")
        })?;
    if shared_grant.is_some() {
        return Ok(());
    }

    // Capture the grant from the owner before touching the stub, so a call for a grant
    // the owner does not hold changes nothing.
    let Some(owner_link) = grant_of(auth, idp_id, owner_fusionauth_user_id, email)
        .await
        .map_err(|e| {
            tracing::error!(error=?e, "relocate_inbox_grant: failed to read owner links");
            RelocateInboxGrantError::Failed("unable to read owner links")
        })?
    else {
        tracing::error!(
            owner = %owner_fusionauth_user_id,
            "relocate_inbox_grant: owner holds no grant for mailbox"
        );
        return Err(RelocateInboxGrantError::NoOwnerGrant);
    };
    let sub = owner_link.identity_provider_user_id;
    let token = owner_link.token;

    // Links are only created against active users; a pre-existing stub from an earlier
    // relocation is deactivated, so reactivate it for the relink.
    match auth.get_user_active(shared_user_id).await {
        Ok(true) => {}
        Ok(false) => {
            auth.reactivate_user(shared_user_id).await.map_err(|e| {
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

    let link_to = |user_id: &str| LinkUserRequest {
        identity_provider_link: IdentityProviderLink {
            display_name: Cow::Owned(email.to_owned()),
            identity_provider_id: Cow::Owned(idp_id.to_owned()),
            identity_provider_user_id: Cow::Owned(sub.clone()),
            user_id: Cow::Owned(user_id.to_owned()),
            token: Cow::Owned(token.clone()),
        },
    };

    // A failed unlink may still have happened (the answer was lost), so the owner's links
    // decide: a grant still there was not unlinked and nothing moved; a grant gone was
    // unlinked and moves on. When even that read fails the owner is re-linked: the owner
    // holds the grant afterwards whether or not the unlink happened.
    if let Err(e) = auth
        .unlink_user(owner_fusionauth_user_id, idp_id, &sub)
        .await
    {
        tracing::warn!(error=?e, "relocate_inbox_grant: unlinking the owner grant failed; checking whether it happened");
        match grant_of(auth, idp_id, owner_fusionauth_user_id, email).await {
            Ok(Some(_)) => {
                return Err(RelocateInboxGrantError::Failed(
                    "unable to unlink owner grant",
                ));
            }
            Ok(None) => {}
            Err(read) => {
                tracing::error!(error=?read, "relocate_inbox_grant: failed to read owner links after a failed unlink; re-linking the owner");
                if let Err(relink) = auth.link_user(link_to(owner_fusionauth_user_id)).await {
                    tracing::error!(error=?relink, "relocate_inbox_grant: re-linking the owner failed");
                }
                return Err(RelocateInboxGrantError::Failed(
                    "unable to unlink owner grant",
                ));
            }
        }
    }

    if let Err(e) = auth.link_user(link_to(shared_user_id)).await {
        // The link may have happened with its answer lost: then the grant has moved.
        if let Ok(Some(_)) = grant_of(auth, idp_id, shared_user_id, email).await {
            return Ok(());
        }
        tracing::error!(error=?e, "relocate_inbox_grant: failed to link grant to shared user; rolling back to owner");
        // Roll back so the inbox keeps syncing on the owner's grant rather than ending up
        // with the grant attached to no one.
        if let Err(rollback) = auth.link_user(link_to(owner_fusionauth_user_id)).await {
            tracing::error!(error=?rollback, "relocate_inbox_grant: rollback re-link to owner also failed; grant is detached");
        }
        return Err(RelocateInboxGrantError::Failed(
            "unable to link grant to shared user",
        ));
    }

    Ok(())
}

/// The inbox grant relocations in flight. Each runs on a task tracked here, so shutdown
/// can wait for one caught between unlinking the owner and linking the shared user; and
/// relocations of one mailbox run one at a time, so a retry waits for the move in flight
/// and then finds the grant on the shared user instead of on neither. Link removals,
/// which may unlink and relink a user's sign-in link, run here the same way.
#[derive(Clone, Default)]
pub(crate) struct InboxGrantRelocations {
    tasks: TaskTracker,
    /// One lock per mailbox address, lowercased, while a relocation holds or awaits it.
    mailboxes: Arc<Mutex<HashMap<String, Weak<tokio::sync::Mutex<()>>>>>,
}

impl InboxGrantRelocations {
    /// The lock of `email`'s relocations.
    fn mailbox(&self, email: &str) -> Arc<tokio::sync::Mutex<()>> {
        let mut mailboxes = self
            .mailboxes
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        mailboxes.retain(|_, lock| lock.strong_count() > 0);
        let key = email.to_lowercase();
        if let Some(lock) = mailboxes.get(&key).and_then(Weak::upgrade) {
            return lock;
        }
        let lock = Arc::new(tokio::sync::Mutex::new(()));
        mailboxes.insert(key, Arc::downgrade(&lock));
        lock
    }

    /// Stop taking relocations and wait for the ones in flight.
    pub(crate) async fn finish(&self) {
        self.tasks.close();
        self.tasks.wait().await;
    }
}

/// Why a shared mailbox's dedicated user was not deleted.
#[derive(Debug, thiserror::Error)]
enum DeleteInboxGrantUserError {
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
async fn delete_inbox_grant_user(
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
            | RemoveIdentityLinkError::Unlink(_)
            | RemoveIdentityLinkError::ReadUser(_)
            | RemoveIdentityLinkError::KeepSignIn(_) => ErrorCode::Internal,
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
        // Removing an account's own inbox unlinks and relinks its sign-in link,
        // so like a relocation it runs to completion on its own task, holding
        // the address's lock.
        let (answer, answered) = tokio::sync::oneshot::channel();
        let auth_client = Arc::clone(&self.auth_client);
        let mailbox = self.relocations.mailbox(linked_email.as_str());
        self.relocations.tasks.spawn(
            async move {
                let _removing = mailbox.lock_owned().await;
                let removed = remove_identity_link(
                    &auth_client,
                    fusionauth_user_id.as_str(),
                    linked_email.as_str(),
                    provider.as_str(),
                )
                .await;
                let _ = answer.send(removed);
            }
            .in_current_span(),
        );
        Ok(answered.await.map_err(|_| {
            tracing::error!("remove_link: the removal task ended without answering");
            ErrorResponse::new(ErrorCode::Internal, "the removal ended without answering")
        })??)
    }

    #[tracing::instrument(skip_all)]
    async fn delete_github_link(
        &self,
        user: MacroUserIdStr<'static>,
        link_id: Uuid,
    ) -> Result<(), ErrorResponse> {
        self.github
            .delete_user_github_link(&user, link_id)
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
        // so the relocation runs to completion on its own task, holding its
        // mailbox's lock throughout.
        let (answer, answered) = tokio::sync::oneshot::channel();
        let auth_client = Arc::clone(&self.auth_client);
        let mailbox = self.relocations.mailbox(relocation.email.as_str());
        self.relocations.tasks.spawn(
            async move {
                let _relocating = mailbox.lock_owned().await;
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
