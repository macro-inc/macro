//! `AccountLinks`: changes to the accounts users linked and the grants
//! behind them.

use std::borrow::Cow;
use std::collections::HashMap;
use std::future::Future;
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
use sqlx::PgPool;
use std::time::Duration;
use tokio::time::{Instant, timeout};
use tokio_util::{sync::CancellationToken, task::TaskTracker};
use tracing::Instrument;
use uuid::Uuid;

use super::provider_tokens::GMAIL_IDP_NAME;
use super::{AuthRpc, GithubAccounts, Settlement, SubscriptionPeriods};
use crate::domain::microsoft::MicrosoftAuthError;
use crate::outbound::google_identity_links::{RemoveIdentityLinkError, remove_identity_link};

#[cfg(test)]
mod test;

// A move can need three writes (unlink, link, rollback) and two reads to
// resolve ambiguous answers. Reserve time for all five before unlinking.
const RELOCATION_WRITE_TIMEOUT: Duration = Duration::from_secs(2);
const RELOCATION_READ_TIMEOUT: Duration = Duration::from_secs(1);
const RELOCATION_CLEANUP_TIMEOUT: Duration = Duration::from_secs(2);
const RELOCATION_LOCK_RELEASE_TIMEOUT: Duration = Duration::from_secs(1);
pub(crate) const RELOCATION_FINISH_RESERVE: Duration = RELOCATION_WRITE_TIMEOUT
    .saturating_mul(3)
    .saturating_add(RELOCATION_READ_TIMEOUT.saturating_mul(2))
    .saturating_add(RELOCATION_CLEANUP_TIMEOUT)
    .saturating_add(RELOCATION_LOCK_RELEASE_TIMEOUT);
// Both clients normally wait 15 seconds. Leave time to return the answer.
const RELOCATION_PREPARE_BUDGET: Duration =
    Duration::from_secs(14).saturating_sub(RELOCATION_FINISH_RESERVE);
const RELOCATION_WINDOW_ELAPSED: RelocateInboxGrantError =
    RelocateInboxGrantError::Unavailable("relocation can no longer start");

async fn relocation_step<T>(
    limit: Duration,
    request: impl Future<Output = Result<T, FusionAuthClientError>>,
) -> anyhow::Result<T> {
    Ok(timeout(limit, request).await??)
}

/// Why a shared mailbox's grant was not relocated.
#[derive(Debug, thiserror::Error)]
pub(crate) enum RelocateInboxGrantError {
    /// The owner holds no grant for the mailbox.
    #[error("owner holds no grant for mailbox")]
    NoOwnerGrant,
    /// Shutdown or lock contention prevented the move from starting.
    #[error("{0}")]
    Unavailable(&'static str),
    /// A relocation step failed; the message names it.
    #[error("{0}")]
    Failed(&'static str),
}

impl From<RelocateInboxGrantError> for ErrorResponse {
    fn from(error: RelocateInboxGrantError) -> Self {
        let code = match &error {
            RelocateInboxGrantError::NoOwnerGrant => ErrorCode::NotFound,
            RelocateInboxGrantError::Unavailable(_) => ErrorCode::Unavailable,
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
    can_move: &(impl Fn() -> bool + Sync),
) -> Result<String, RelocateInboxGrantError> {
    if !can_move() {
        return Err(RELOCATION_WINDOW_ELAPSED);
    }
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
            if !can_move() {
                return Err(RELOCATION_WINDOW_ELAPSED);
            }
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
        can_move,
    )
    .await;

    // Deliberately best-effort: after a move the caller re-homes the link's
    // fusionauth_user_id only on a success response, so failing the request here would
    // break token resolution for the inbox, whereas an active stub merely retains the
    // pre-deactivation security posture until the next relocation converges it. After a
    // failure the stub must not stay active either: it squats the mailbox email.
    if timeout(
        RELOCATION_CLEANUP_TIMEOUT,
        ensure_deactivated(auth, &shared_user_id),
    )
    .await
    .is_err()
    {
        tracing::warn!("relocate_inbox_grant: timed out deactivating mailbox stub");
    }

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
    can_move: &(impl Fn() -> bool + Sync),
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
        tracing::error!("relocate_inbox_grant: owner holds no grant for mailbox");
        return Err(RelocateInboxGrantError::NoOwnerGrant);
    };
    if !can_move() {
        return Err(RELOCATION_WINDOW_ELAPSED);
    }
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

    // This is the last cancellation point. Once unlink starts, complete
    // the bounded move or attempt rollback even if the caller goes away.
    if !can_move() {
        return Err(RELOCATION_WINDOW_ELAPSED);
    }

    // A failed unlink may still have happened (the answer was lost), so the owner's links
    // decide: a grant still there was not unlinked and nothing moved; a grant gone was
    // unlinked and moves on. When even that read fails the owner is re-linked: the owner
    // holds the grant afterwards whether or not the unlink happened.
    if let Err(e) = relocation_step(
        RELOCATION_WRITE_TIMEOUT,
        auth.unlink_user(owner_fusionauth_user_id, idp_id, &sub),
    )
    .await
    {
        tracing::warn!(error=?e, "relocate_inbox_grant: unlinking the owner grant failed; checking whether it happened");
        match relocation_step(
            RELOCATION_READ_TIMEOUT,
            grant_of(auth, idp_id, owner_fusionauth_user_id, email),
        )
        .await
        {
            Ok(Some(_)) => {
                return Err(RelocateInboxGrantError::Failed(
                    "unable to unlink owner grant",
                ));
            }
            Ok(None) => {}
            Err(read) => {
                tracing::error!(error=?read, "relocate_inbox_grant: failed to read owner links after a failed unlink; re-linking the owner");
                if let Err(relink) = relocation_step(
                    RELOCATION_WRITE_TIMEOUT,
                    auth.link_user(link_to(owner_fusionauth_user_id)),
                )
                .await
                {
                    tracing::error!(error=?relink, "relocate_inbox_grant: re-linking the owner failed");
                }
                return Err(RelocateInboxGrantError::Failed(
                    "unable to unlink owner grant",
                ));
            }
        }
    }

    if let Err(e) = relocation_step(
        RELOCATION_WRITE_TIMEOUT,
        auth.link_user(link_to(shared_user_id)),
    )
    .await
    {
        // The link may have happened with its answer lost: then the grant has moved.
        if let Ok(Some(_)) = relocation_step(
            RELOCATION_READ_TIMEOUT,
            grant_of(auth, idp_id, shared_user_id, email),
        )
        .await
        {
            return Ok(());
        }
        tracing::error!(error=?e, "relocate_inbox_grant: failed to link grant to shared user; rolling back to owner");
        // Roll back so the inbox keeps syncing on the owner's grant rather than ending up
        // with the grant attached to no one.
        if let Err(rollback) = relocation_step(
            RELOCATION_WRITE_TIMEOUT,
            auth.link_user(link_to(owner_fusionauth_user_id)),
        )
        .await
        {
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
/// and then finds the grant on the shared user instead of on neither.
#[derive(Clone)]
#[cfg_attr(test, derive(Default))]
pub(crate) struct InboxGrantRelocations {
    // Tests can exercise the use case against FusionAuth without a database.
    db: Option<(PgPool, Arc<tokio::sync::Semaphore>)>,
    tasks: TaskTracker,
    admission: Arc<Mutex<()>>,
    shutdown: CancellationToken,
    /// One lock per mailbox address, lowercased, while a relocation holds or awaits it.
    mailboxes: Arc<Mutex<HashMap<String, Weak<tokio::sync::Mutex<()>>>>>,
}

impl InboxGrantRelocations {
    pub(crate) fn new(db: PgPool) -> Self {
        Self {
            // The FusionAuth create-user webhook also needs a connection.
            db: Some((db, Arc::new(tokio::sync::Semaphore::new(4)))),
            tasks: TaskTracker::new(),
            admission: Arc::default(),
            shutdown: CancellationToken::new(),
            mailboxes: Arc::default(),
        }
    }

    /// The REST and RPC adapters both hand off to the same tracked operation.
    pub(crate) async fn relocate(
        &self,
        auth: Arc<FusionAuthClient>,
        email: String,
        owner_user_id: String,
        desired_user_id: Option<String>,
    ) -> Result<String, RelocateInboxGrantError> {
        let (answer, answered) = tokio::sync::oneshot::channel();
        let mailbox = self.mailbox(&email);
        let db = self.db.clone();
        let shutdown = self.shutdown.clone();
        let start_by = Instant::now() + RELOCATION_PREPARE_BUDGET;
        {
            let _admission = self
                .admission
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            if self.tasks.is_closed() {
                return Err(RelocateInboxGrantError::Unavailable("auth is draining"));
            }
            self.tasks.spawn(
                async move {
                    // Queue locally first so requests for this mailbox share one
                    // database connection per replica while waiting across replicas.
                    let _relocating = mailbox.lock_owned().await;
                    let can_move = || {
                        Instant::now() < start_by && !shutdown.is_cancelled() && !answer.is_closed()
                    };
                    let result = relocate_with_lock(
                        db,
                        &auth,
                        &email,
                        &owner_user_id,
                        desired_user_id.as_deref(),
                        &can_move,
                    )
                    .await;
                    if let Err(Ok(_)) = answer.send(result) {
                        tracing::warn!("relocate_inbox_grant: result could not reach caller");
                    }
                }
                .in_current_span(),
            );
        }
        answered.await.map_err(|_| {
            tracing::error!("relocate_inbox_grant: the relocation task ended without answering");
            RelocateInboxGrantError::Failed("the relocation ended without answering")
        })?
    }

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

    /// Close admission and stop queued and preparing requests before unlink.
    fn close(&self) {
        let _admission = self
            .admission
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        self.shutdown.cancel();
        self.tasks.close();
    }

    /// Close admission and wait for the tracked work to finish.
    pub(crate) async fn finish(&self) {
        self.close();
        self.tasks.wait().await;
    }
}

/// Hold the mailbox lock through the FusionAuth move and any rollback.
async fn relocate_with_lock(
    db: Option<(PgPool, Arc<tokio::sync::Semaphore>)>,
    auth: &FusionAuthClient,
    email: &str,
    owner_user_id: &str,
    desired_user_id: Option<&str>,
    can_move: &(impl Fn() -> bool + Sync),
) -> Result<String, RelocateInboxGrantError> {
    if !can_move() {
        return Err(RELOCATION_WINDOW_ELAPSED);
    }
    let Some((db, connections)) = db else {
        return relocate_inbox_grant(auth, email, owner_user_id, desired_user_id, can_move).await;
    };
    let acquire = async {
        let slot = connections.acquire().await?;
        let lock =
            crate::outbound::google_identity_links::lock_mailbox_relocation(&db, email).await?;
        Ok::<_, anyhow::Error>((slot, lock))
    };
    let (_slot, lock) = tokio::time::timeout(
        Duration::from_secs(15),
        acquire.instrument(tracing::info_span!("auth.inbox_grant_relocation.lock")),
    )
    .await
    .map_err(|_| RelocateInboxGrantError::Unavailable("timed out waiting to lock mailbox"))?
    .map_err(|error| {
        // PostgreSQL can time out the advisory lock before the Rust deadline.
        let code = error
            .downcast_ref::<sqlx::Error>()
            .and_then(sqlx::Error::as_database_error)
            .and_then(|error| error.code());
        if matches!(code.as_deref(), Some("57014" | "55P03")) {
            return RelocateInboxGrantError::Unavailable("timed out waiting to lock mailbox");
        }
        tracing::error!(%error, "relocate_inbox_grant: unable to lock mailbox");
        RelocateInboxGrantError::Failed("unable to lock mailbox")
    })?;
    let result = relocate_inbox_grant(auth, email, owner_user_id, desired_user_id, can_move).await;
    match timeout(RELOCATION_LOCK_RELEASE_TIMEOUT, lock.rollback()).await {
        Ok(Ok(())) => {}
        Ok(Err(error)) => {
            tracing::warn!(%error, "relocate_inbox_grant: unable to release mailbox lock");
        }
        Err(_) => tracing::warn!("relocate_inbox_grant: timed out releasing mailbox lock"),
    }
    // Preserve success when the move committed so the caller saves the owner.
    result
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
        let code = match &error {
            RemoveIdentityLinkError::NoIdentityProvider => ErrorCode::NotFound,
            RemoveIdentityLinkError::LookupProvider(cause)
            | RemoveIdentityLinkError::FetchLinks(cause)
            | RemoveIdentityLinkError::Unlink(cause) => {
                if let Some(upstream) = cause.upstream() {
                    return ErrorResponse::new(ErrorCode::Unavailable, upstream.to_string());
                }
                ErrorCode::Internal
            }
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
        let shared = self
            .relocations
            .relocate(
                self.auth_client.clone(),
                relocation.email.as_str().to_owned(),
                relocation.owner_fusionauth_user_id.as_str().to_owned(),
                relocation
                    .desired_user_id
                    .as_ref()
                    .map(|id| id.as_str().to_owned()),
            )
            .await?;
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
