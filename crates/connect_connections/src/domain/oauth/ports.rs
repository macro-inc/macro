//! The OAuth service as the other contexts see it: the ports in
//! `domain::ports`, each a plain delegation to its own method.

use uuid::Uuid;

use super::OAuthService;
use connect_core::domain::{
    Error, Grant,
    ports::{Disconnects, Grants, SlackBot, SlackBots},
};

#[async_trait::async_trait]
impl Grants for OAuthService {
    async fn mcp_url(
        &self,
        customer_id: Uuid,
        user_id: &str,
        app_id: &str,
    ) -> Result<String, Error> {
        OAuthService::mcp_url(self, customer_id, user_id, app_id).await
    }

    async fn mcp_grant(
        &self,
        customer_id: Uuid,
        user_id: &str,
        app_id: &str,
    ) -> Result<Grant, Error> {
        OAuthService::mcp_grant(self, customer_id, user_id, app_id).await
    }

    async fn export(&self, customer_id: Uuid, user_id: &str, app_id: &str) -> Result<Grant, Error> {
        OAuthService::export(self, customer_id, user_id, app_id).await
    }

    async fn recover_vendor_unauthorized(
        &self,
        customer_id: Uuid,
        user_id: &str,
        app_id: &str,
        rejected_access_token: &str,
        can_retry: bool,
        already_retried: bool,
    ) -> Result<Option<Grant>, Error> {
        OAuthService::recover_vendor_unauthorized(
            self,
            customer_id,
            user_id,
            app_id,
            rejected_access_token,
            can_retry,
            already_retried,
        )
        .await
    }

    async fn record_tool_call(
        &self,
        customer_id: Uuid,
        user_id: &str,
        app_id: &str,
        tool: &str,
        ok: bool,
    ) {
        OAuthService::record_tool_call(self, customer_id, user_id, app_id, tool, ok).await;
    }
}

#[async_trait::async_trait]
impl SlackBots for OAuthService {
    async fn slack_bot(&self, customer_id: Uuid, user_id: &str) -> Result<Option<SlackBot>, Error> {
        OAuthService::slack_bot(self, customer_id, user_id).await
    }

    async fn forget_slack_bot(&self, connection_id: Uuid) -> Result<(), Error> {
        OAuthService::forget_slack_bot(self, connection_id).await
    }
}

#[async_trait::async_trait]
impl Disconnects for OAuthService {
    async fn disconnect(
        &self,
        customer_id: Uuid,
        user_id: &str,
        app_id: &str,
    ) -> Result<bool, Error> {
        OAuthService::disconnect(self, customer_id, user_id, app_id)
            .await
            .map(|disconnected| disconnected.is_some())
    }
}
