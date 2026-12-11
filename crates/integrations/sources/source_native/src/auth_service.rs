//! [`GithubAccountLink`] over the authentication service, which owns the
//! GitHub account link.

use super::{GithubAccountLink, LinkToken};
use authentication_service_rpc::api::GithubLink;
use authentication_service_rpc::{AccountLinks, ProviderTokens};
use integrations_outbound::mcp_servers::models::MacroUserIdStr;
use rootcause::Report;
use uuid::Uuid;

/// Reads the link from the authentication service on every call, so linking
/// or unlinking GitHub shows up on the next read.
pub struct AuthServiceGithubLink<Auth> {
    client: Auth,
}

impl<Auth> AuthServiceGithubLink<Auth> {
    /// Read and unlink through `client`.
    pub fn new(client: Auth) -> Self {
        Self { client }
    }
}

#[async_trait::async_trait]
impl<Auth: ProviderTokens + AccountLinks> GithubAccountLink for AuthServiceGithubLink<Auth> {
    #[tracing::instrument(skip_all, err)]
    async fn token(&self, user: &MacroUserIdStr<'static>) -> Result<LinkToken, Report> {
        Ok(match self.client.github_link(user.clone()).await? {
            GithubLink::Linked { link_id, token } => LinkToken::Working {
                link_id,
                token: token.access_token,
            },
            GithubLink::ReauthenticationRequired { link_id } => LinkToken::NeedsReauth { link_id },
            GithubLink::NotLinked => LinkToken::NotLinked,
        })
    }

    #[tracing::instrument(skip_all, err)]
    async fn unlink(&self, user: &MacroUserIdStr<'static>, link_id: Uuid) -> Result<(), Report> {
        Ok(AccountLinks::delete_github_link(&self.client, user.clone(), link_id).await?)
    }
}
