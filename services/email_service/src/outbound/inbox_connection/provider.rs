use super::*;
use crate::outbound::auth_call::AuthCallError;
use authentication_service_rpc::AccountLinks;
use authentication_service_rpc::api::{FusionAuthUserId, InboxGrantRelocation, LinkedEmail};
use authentication_service_rpc::client::AuthRpcClient;
use email_api_client_core::models::{AccessToken, EmailApiError, TokenFreshness};
use std::sync::Arc;

mod token_scopes;

pub struct GoogleConnectionProvider {
    pub gmail: crate::outbound::email_api::GmailApi,
    pub auth: Arc<AuthRpcClient>,
    /// Resolved once at startup, so an override points scope discovery at a
    /// local Gmail emulator.
    pub token_info_url: service_urls::GoogleOauthTokenInfoUrl,
}

impl ConnectionProvider for GoogleConnectionProvider {
    type ScopeErr = InboxPersistenceError;
    type RelocationErr = AuthCallError;

    async fn register_watch(&self, link: &Link) -> Result<String, EmailApiError> {
        self.gmail
            .register_subscription_without_cache(link)
            .await
            .map(|subscription| subscription.cursor.as_str().to_owned())
    }

    async fn fresh_token(&self, link: Uuid) -> Result<AccessToken, EmailApiError> {
        self.gmail
            .get_access_token(link, TokenFreshness::Fresh)
            .await
    }

    async fn token_scopes(&self, token: &AccessToken) -> Result<Vec<String>, Self::ScopeErr> {
        token_scopes::fetch_token_scopes(&self.token_info_url, token.expose_secret())
            .await
            .map_err(Into::into)
    }

    async fn relocate_grant(
        &self,
        email: &str,
        owner: &str,
        shared_owner: &str,
    ) -> Result<String, Self::RelocationErr> {
        let relocation = InboxGrantRelocation {
            email: LinkedEmail::try_new(email)?,
            owner_fusionauth_user_id: FusionAuthUserId::try_new(owner)?,
            desired_user_id: Some(FusionAuthUserId::try_new(shared_owner)?),
        };
        let shared = self.auth.relocate_inbox_grant(relocation).await?;
        Ok(shared.into_inner())
    }
}
