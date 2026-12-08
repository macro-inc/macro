use crate::{FusionAuthClient, Result};

mod refresh;
mod revoke;
mod sso;
#[cfg(test)]
mod test;

impl FusionAuthClient {
    /// Refreshes a JWT token using the provided access and refresh tokens.
    #[tracing::instrument(skip(self, access_token, refresh_token), fields(application_id=%self.client_id, fusion_auth_base_url=%self.fusion_auth_base_url))]
    pub async fn refresh_token(
        &self,
        access_token: &str,
        refresh_token: &str,
    ) -> Result<(String, String)> {
        refresh::refresh_token(
            &self.unauth_client,
            &self.fusion_auth_base_url,
            access_token,
            refresh_token,
        )
        .await
    }

    /// Revokes a refresh token so it can no longer be exchanged.
    #[tracing::instrument(skip_all, err, fields(application_id=%self.client_id, fusion_auth_base_url=%self.fusion_auth_base_url))]
    pub async fn revoke_refresh_token(&self, refresh_token: &str) -> Result<()> {
        revoke::revoke_refresh_token(&self.auth_client, &self.fusion_auth_base_url, refresh_token)
            .await
    }

    /// Ends every SSO session the user has, so the next `/oauth2/authorize`
    /// in any browser asks them to sign in again. Their application refresh
    /// tokens, which keep each device signed in to Macro, are left alone.
    /// Returns how many sessions it ended. Stops at the first failure.
    #[tracing::instrument(skip(self), err, fields(application_id=%self.client_id, fusion_auth_base_url=%self.fusion_auth_base_url, sso_sessions = tracing::field::Empty))]
    pub async fn end_sso_sessions(&self, user_id: &str) -> Result<usize> {
        let ids =
            sso::sso_session_ids(&self.auth_client, &self.fusion_auth_base_url, user_id).await?;
        tracing::Span::current().record("sso_sessions", ids.len());

        for id in &ids {
            sso::revoke_refresh_token_by_id(&self.auth_client, &self.fusion_auth_base_url, *id)
                .await?;
        }

        Ok(ids.len())
    }
}
