//! Recognising and recovering a stranded `macro_user` when `user.create` fires
//! for an email address already stored under a different FusionAuth id.
//!
//! Two failure modes leave a `macro_user` whose FusionAuth id no longer exists:
//!
//! 1. An aborted sign-up: `user.create` exceeded FusionAuth's read timeout, so
//!    FusionAuth rolled back its user while the webhook finished committing
//!    MacroDB rows (`signup_confirmed = false`). Re-keying `macro_user.id` to
//!    the new FusionAuth id adopts those rows in one transaction without
//!    duplicating the Stripe customer, support channel, or starter documents.
//! 2. A failed account deletion: FusionAuth hard-deleted the user, then the
//!    non-transactional `user.delete.complete` webhook failed halfway
//!    (`signup_confirmed = true`, or `"User"` is already gone leaving only
//!    `macro_user`). We finish `delete_user_data` fail-closed before onboarding
//!    fresh so half-deleted data is never resurrected.
//!
//! Real accounts (any existing FusionAuth user, secondary linked emails,
//! promoted shared mailboxes, team agents, deactivated accounts, or accounts in
//! an active merge) are never modified and remain rejected.

#[cfg(test)]
mod test;

use std::future::Future;

use macro_db_client::user::signup_recovery::ExistingSignupAccount;
use upstream_error::UpstreamError;
use uuid::Uuid;

/// Legacy `macro_user.stripe_customer_id` prefixes reserved for non-human
/// accounts minted directly in Postgres (`shared_inbox.rs`, `pg_team_agents_repo.rs`).
const SHARED_MAILBOX_CUSTOMER_PREFIX: &str = "cus_shared_";
const TEAM_AGENT_CUSTOMER_PREFIX: &str = "cus_agent_";

/// Whether FusionAuth currently holds a user for an existing `macro_user.id`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FusionAuthUserPresence {
    /// FusionAuth returned the user (active or deactivated).
    Present { active: bool },
    /// FusionAuth returned HTTP 404 (`UserDoesNotExist`).
    Absent,
}

/// Incoming `user.create` signup parameters needed to check or adopt an
/// existing MacroDB account.
#[derive(Debug, Clone, Copy)]
pub(crate) struct IncomingSignup<'a> {
    pub fusionauth_user_id: &'a Uuid,
    pub email: &'a str,
    pub username: &'a str,
    pub is_verified: bool,
    pub requested_agent: bool,
}

/// Result of resolving any existing MacroDB account for an incoming signup.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ExistingAccountResolution {
    /// The incoming FusionAuth id already has its profile (same-id retry or
    /// `relocate_inbox_grant`). Skip onboarding.
    AlreadyOnboarded {
        user_id: String,
        organization_id: Option<i32>,
    },
    /// No blocking account remains (either none existed, or a dead confirmed /
    /// profile-less orphan was cleaned up fail-closed). Proceed with `create_user`.
    ProceedToCreate { cleaned_up_orphan: bool },
    /// An unconfirmed aborted sign-up was re-keyed to `incoming.fusionauth_user_id`.
    AdoptedAbortedSignup(AdoptedSignup),
}

/// State returned after re-keying an aborted sign-up to a new FusionAuth id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AdoptedSignup {
    pub user_id: String,
    pub organization_id: Option<i32>,
    pub is_agent: bool,
    /// True when the aborted attempt was unverified (e.g. email-code signup)
    /// and this retry verified the address (e.g. Google SSO), so domain team
    /// auto-join has not run yet.
    pub became_verified: bool,
    /// True when the aborted attempt was an agent signup (which skipped human
    /// onboarding content) and this retry is a human signup.
    pub became_human: bool,
}

/// Why resolving an existing account stopped the signup.
#[derive(Debug, thiserror::Error)]
pub(crate) enum SignupRecoveryError {
    /// The address belongs to a real, active, or protected account.
    #[error("cannot login through secondary account link")]
    SecondaryAccountConflict,
    /// Another request confirmed or claimed the unconfirmed row before our
    /// re-key ran.
    #[error("aborted signup was already claimed or confirmed by another request")]
    ConcurrentClaim,
    /// FusionAuth could not be reached or answered with an upstream failure
    /// while verifying the existing account. Answered 502/503 and always fails
    /// closed without modifying the account.
    #[error(transparent)]
    FusionAuthUnavailable(UpstreamError),
    /// A database or fail-closed cleanup failure. Always aborts the webhook
    /// rather than assuming the existing user is absent.
    #[error(transparent)]
    Infrastructure(#[from] anyhow::Error),
}

/// External reads and mutations required by [`resolve_existing_signup_account`].
pub(crate) trait SignupRecoveryPort: Send + Sync {
    /// Look up any existing MacroDB account occupying `email`.
    fn find_existing_account(
        &self,
        email: &str,
    ) -> impl Future<Output = anyhow::Result<Option<ExistingSignupAccount>>> + Send;

    /// Determine whether `email` is signing up as an agent (explicit request
    /// or pending agent invite). Called only when adopting an aborted signup.
    fn resolve_is_agent(
        &self,
        email: &str,
        requested_agent: bool,
    ) -> impl Future<Output = anyhow::Result<bool>> + Send;

    /// Ask FusionAuth whether `fusionauth_user_id` still exists. Outages and
    /// timeouts MUST return `Err(SignupRecoveryError::FusionAuthUnavailable(_))`
    /// (or `Infrastructure`), never `Absent`.
    fn check_fusionauth_user(
        &self,
        fusionauth_user_id: &Uuid,
    ) -> impl Future<Output = Result<FusionAuthUserPresence, SignupRecoveryError>> + Send;

    /// Atomically re-key an unconfirmed `macro_user` from `old_id` to
    /// `incoming.fusionauth_user_id`. Returns `Ok(true)` if this call updated
    /// the row, or `Ok(false)` if it was confirmed or replaced concurrently.
    fn rekey_unconfirmed_signup(
        &self,
        old_id: &Uuid,
        incoming: &IncomingSignup<'_>,
        existing_user_id: &str,
        is_agent: bool,
    ) -> impl Future<Output = anyhow::Result<bool>> + Send;

    /// Finish fail-closed deletion of a confirmed or profile-less account whose
    /// FusionAuth user is gone.
    fn cleanup_orphaned_account(
        &self,
        account_id: &Uuid,
    ) -> impl Future<Output = anyhow::Result<()>> + Send;
}

fn is_protected_account(existing: &ExistingSignupAccount) -> bool {
    if existing.has_merge_request
        || existing
            .account_stripe_customer_id
            .starts_with(SHARED_MAILBOX_CUSTOMER_PREFIX)
        || existing
            .account_stripe_customer_id
            .starts_with(TEAM_AGENT_CUSTOMER_PREFIX)
    {
        return true;
    }

    existing.profile.as_ref().is_some_and(|profile| {
        profile.is_promoted_shared_mailbox || profile.is_team_agent || profile.is_deactivated
    })
}

fn can_adopt_as_aborted_signup(existing: &ExistingSignupAccount, email: &str) -> bool {
    !existing.signup_confirmed
        && !existing.has_non_cascading_fusionauth_refs
        && existing.profile.is_some()
        && existing.profile_count == 1
        && existing.account_email.eq_ignore_ascii_case(email)
}

/// Checks whether `incoming.email` is already occupied in MacroDB and either
/// skips onboarding (same FusionAuth id), rejects a real/protected account,
/// adopts an unconfirmed aborted sign-up, or finishes deleting a stranded
/// confirmed/profile-less account whose FusionAuth user is gone.
#[tracing::instrument(
    name = "auth.signup_recovery.resolve",
    skip_all,
    fields(
        fusionauth_user_id = %incoming.fusionauth_user_id,
        existing_macro_user_id = tracing::field::Empty,
        outcome = tracing::field::Empty,
    ),
    err
)]
pub(crate) async fn resolve_existing_signup_account<P: SignupRecoveryPort>(
    port: &P,
    incoming: &IncomingSignup<'_>,
) -> Result<ExistingAccountResolution, SignupRecoveryError> {
    let span = tracing::Span::current();
    let Some(existing) = port.find_existing_account(incoming.email).await? else {
        span.record("outcome", "no_existing_account");
        return Ok(ExistingAccountResolution::ProceedToCreate {
            cleaned_up_orphan: false,
        });
    };

    span.record(
        "existing_macro_user_id",
        tracing::field::display(existing.macro_user_id),
    );

    if existing.macro_user_id == *incoming.fusionauth_user_id {
        if let Some(profile) = existing.profile {
            span.record("outcome", "already_onboarded");
            tracing::info!(
                existing_macro_user_id = %existing.macro_user_id,
                organization_id = ?profile.organization_id,
                "user profile already exists for FusionAuth user; skipping onboarding"
            );
            return Ok(ExistingAccountResolution::AlreadyOnboarded {
                user_id: profile.user_id,
                organization_id: profile.organization_id,
            });
        }

        span.record("outcome", "same_id_missing_profile");
        return Err(SignupRecoveryError::Infrastructure(anyhow::anyhow!(
            "macro_user {} exists without a matching user profile",
            existing.macro_user_id
        )));
    }

    if is_protected_account(&existing) {
        span.record("outcome", "rejected_protected_account");
        tracing::warn!(
            existing_macro_user_id = %existing.macro_user_id,
            has_merge_request = existing.has_merge_request,
            "email belongs to a protected account; rejecting signup"
        );
        return Err(SignupRecoveryError::SecondaryAccountConflict);
    }

    if !existing.account_email.eq_ignore_ascii_case(incoming.email) {
        span.record("outcome", "rejected_secondary_email_link");
        tracing::warn!(
            existing_macro_user_id = %existing.macro_user_id,
            "email matches a secondary profile on another account; rejecting signup"
        );
        return Err(SignupRecoveryError::SecondaryAccountConflict);
    }

    match port.check_fusionauth_user(&existing.macro_user_id).await? {
        FusionAuthUserPresence::Present { active } => {
            span.record("outcome", "rejected_existing_fusionauth_user");
            tracing::warn!(
                existing_macro_user_id = %existing.macro_user_id,
                active,
                "email already belongs to an existing FusionAuth user; rejecting signup through secondary account link"
            );
            return Err(SignupRecoveryError::SecondaryAccountConflict);
        }
        FusionAuthUserPresence::Absent => {}
    }

    if can_adopt_as_aborted_signup(&existing, incoming.email)
        && let Some(profile) = existing.profile
    {
        let is_agent = port
            .resolve_is_agent(incoming.email, incoming.requested_agent)
            .await?;
        let adopted = port
            .rekey_unconfirmed_signup(
                &existing.macro_user_id,
                incoming,
                &profile.user_id,
                is_agent,
            )
            .await?;

        if !adopted {
            span.record("outcome", "concurrent_claim");
            tracing::warn!(
                existing_macro_user_id = %existing.macro_user_id,
                "aborted signup was confirmed or claimed concurrently"
            );
            return Err(SignupRecoveryError::ConcurrentClaim);
        }

        let became_verified = incoming.is_verified && !profile.is_email_verified;
        let became_human = profile.is_agent && !is_agent;
        span.record("outcome", "adopted_aborted_signup");
        tracing::info!(
            existing_macro_user_id = %existing.macro_user_id,
            new_fusionauth_user_id = %incoming.fusionauth_user_id,
            became_verified,
            became_human,
            "adopted unconfirmed aborted signup for new FusionAuth id"
        );

        return Ok(ExistingAccountResolution::AdoptedAbortedSignup(
            AdoptedSignup {
                user_id: profile.user_id,
                organization_id: profile.organization_id,
                is_agent,
                became_verified,
                became_human,
            },
        ));
    }

    tracing::info!(
        existing_macro_user_id = %existing.macro_user_id,
        signup_confirmed = existing.signup_confirmed,
        profile_count = existing.profile_count,
        "cleaning up orphaned MacroDB account whose FusionAuth user no longer exists"
    );
    port.cleanup_orphaned_account(&existing.macro_user_id)
        .await?;
    span.record("outcome", "cleaned_up_orphaned_account");

    Ok(ExistingAccountResolution::ProceedToCreate {
        cleaned_up_orphan: true,
    })
}
