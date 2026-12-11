//! User API key credential authorization policy.

#[cfg(test)]
mod test;

use model_user::UserContext;
use rootcause::Report;
use tracing::Level;
use uuid::Uuid;

use super::{
    models::{
        AccountManagerRequest, AccountManagerVia, AuthorizedUserApiKey, MacroAuthorizationError,
        ResolvedApiKeyUser,
    },
    ports::{UserApiKeyAuthorizationRepo, UserApiKeyAuthorizer},
};

/// User API key authorizer backed by transport-independent authorization facts.
#[derive(Clone, Debug)]
pub struct UserApiKeyAuthorizerService<R> {
    repo: R,
}

impl<R> UserApiKeyAuthorizerService<R> {
    /// Create a user API key authorizer backed by the supplied repository.
    pub fn new(repo: R) -> Self {
        Self { repo }
    }
}

impl<R> UserApiKeyAuthorizer for UserApiKeyAuthorizerService<R>
where
    R: UserApiKeyAuthorizationRepo,
{
    #[tracing::instrument(
        err(level = Level::DEBUG),
        skip_all,
        fields(
            account_manager_grant_id = tracing::field::Empty,
            account_manager.via = tracing::field::Empty,
        )
    )]
    async fn authorize_user_api_key(
        &self,
        api_key: &str,
    ) -> Result<AuthorizedUserApiKey, Report<MacroAuthorizationError>> {
        let owner = self
            .repo
            .find_key_owner(api_key)
            .await
            .map_err(|error| repository_error(error, "find key owner"))?
            .ok_or_else(|| Report::new(MacroAuthorizationError::InvalidCredentials))?;

        self.authorized(owner).await
    }

    #[tracing::instrument(
        err(level = Level::DEBUG),
        skip_all,
        fields(
            account_manager_grant_id = %grant_id,
            account_manager.via = tracing::field::Empty,
        )
    )]
    async fn authorize_delegated_user_api_key(
        &self,
        api_key: &str,
        grant_id: Uuid,
    ) -> Result<AuthorizedUserApiKey, Report<MacroAuthorizationError>> {
        // A key with no such active grant of its own is refused, never
        // authenticated as the key's own account.
        let owner = self
            .repo
            .find_delegated_owner(api_key, grant_id)
            .await
            .map_err(|error| repository_error(error, "find delegated owner"))?
            .filter(|owner| {
                owner.account_manager.as_ref().is_some_and(|manager| {
                    manager.grant_id == grant_id && manager.via == AccountManagerVia::Delegated
                })
            })
            .ok_or_else(|| Report::new(MacroAuthorizationError::InvalidCredentials))?;

        self.authorized(owner).await
    }

    /// Both credential kinds land here: a legacy manager key and a delegated
    /// request each queue their per-request record.
    fn record_account_manager_request(&self, request: AccountManagerRequest) {
        self.repo.record_account_manager_request(request);
    }
}

impl<R> UserApiKeyAuthorizerService<R>
where
    R: UserApiKeyAuthorizationRepo,
{
    async fn authorized(
        &self,
        owner: ResolvedApiKeyUser,
    ) -> Result<AuthorizedUserApiKey, Report<MacroAuthorizationError>> {
        if let Some(manager) = &owner.account_manager {
            let span = tracing::Span::current();
            span.record(
                "account_manager_grant_id",
                tracing::field::display(manager.grant_id),
            );
            span.record("account_manager.via", manager.via.as_str());
            self.repo
                .mark_account_manager_grant_used(manager.grant_id)
                .await
                .map_err(|error| repository_error(error, "mark account manager grant used"))?;
        }

        Ok(AuthorizedUserApiKey {
            account_manager: owner.account_manager.clone(),
            user_context: user_context(owner),
        })
    }
}

fn user_context(owner: ResolvedApiKeyUser) -> UserContext {
    UserContext {
        user_id: owner.macro_user_id.as_ref().to_owned(),
        fusion_user_id: owner.fusion_user_id,
        permissions: None,
        organization_id: owner.organization_id,
    }
}

fn repository_error(
    error: impl std::fmt::Debug,
    operation: &'static str,
) -> Report<MacroAuthorizationError> {
    tracing::error!(
        error=?error,
        operation,
        "user api key authorization repository failed"
    );
    Report::new(MacroAuthorizationError::Unavailable)
}
