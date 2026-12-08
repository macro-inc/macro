//! Ports (traits) the onboarding domain depends on.

use super::models::{OnboardingRow, PromptId};
use macro_user_id::user_id::MacroUserIdStr;
use thiserror::Error;

/// Errors surfaced by the onboarding service and repository.
#[derive(Debug, Error)]
pub enum OnboardingError {
    /// Database failure.
    #[error("database error: {0}")]
    Db(rootcause::Report),
    /// Anything else.
    #[error(transparent)]
    Other(#[from] anyhow::Error),
}

/// Result alias for onboarding operations.
pub type Result<T> = std::result::Result<T, OnboardingError>;

/// Persistence for the onboarding row.
pub trait OnboardingRepo: Send + Sync + 'static {
    /// Fetch the user's onboarding row, creating an `active` one on first
    /// touch.
    fn ensure_row(
        &self,
        user: &MacroUserIdStr<'static>,
    ) -> impl Future<Output = Result<OnboardingRow>> + Send;

    /// Fetch the user's onboarding row without creating one. `None` means
    /// the user never entered the flow.
    fn get_row(
        &self,
        user: &MacroUserIdStr<'static>,
    ) -> impl Future<Output = Result<Option<OnboardingRow>>> + Send;

    /// Mark the flow completed (idempotent; keeps the earliest completion).
    fn complete(
        &self,
        user: &MacroUserIdStr<'static>,
        skipped: bool,
    ) -> impl Future<Output = Result<OnboardingRow>> + Send;

    /// Remove the user's onboarding row and dismissed prompts, for account
    /// deletion. Idempotent: a user who never entered the flow (or whose
    /// data is already gone from an earlier attempt) is not an error.
    fn delete_row(&self, user: &MacroUserIdStr<'static>)
    -> impl Future<Output = Result<()>> + Send;

    /// The prompt ids the user dismissed, oldest first.
    fn dismissed_prompts(
        &self,
        user: &MacroUserIdStr<'static>,
    ) -> impl Future<Output = Result<Vec<String>>> + Send;

    /// Record a dismissal (idempotent; keeps the first dismissal time).
    fn dismiss_prompt(
        &self,
        user: &MacroUserIdStr<'static>,
        prompt: &PromptId,
    ) -> impl Future<Output = Result<()>> + Send;
}

/// Per-address claims for the "continue on desktop" email a mobile lead gets
/// before they have an account. A claim is held from the first send, so the
/// address is mailed once; releasing it lets a failed send be retried.
/// Addresses compare case-insensitively.
pub trait MobileWelcomeEmailClaims: Send + Sync + 'static {
    /// Claim the address. `true` if this call made the claim, `false` if it
    /// was already held.
    fn claim(&self, email: &str) -> impl Future<Output = Result<bool>> + Send;

    /// Release the address's claim, so the next [`claim`](Self::claim)
    /// succeeds. Releasing an address with no claim is not an error.
    fn release(&self, email: &str) -> impl Future<Output = Result<()>> + Send;
}
