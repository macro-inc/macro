use uuid::Uuid;

use crate::{AuthedClient, Result, error::FusionAuthClientError};

/// The fields of a refresh token that tell an SSO session apart. The rest
/// (including the token itself) is left unread.
#[derive(serde::Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
struct RefreshTokenSummary {
    id: Uuid,
    /// Absent for an SSO session.
    application_id: Option<Uuid>,
}

#[derive(serde::Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
struct RefreshTokensResponse {
    #[serde(default)]
    refresh_tokens: Vec<RefreshTokenSummary>,
}

/// Ids of the user's SSO sessions: FusionAuth keeps each one (the
/// `fusionauth.sso` cookie) as a refresh token with no application.
/// https://fusionauth.io/docs/apis/jwt/retrieve-refresh-tokens
/// Valid responses: 200, 401, 500, 503
pub(crate) async fn sso_session_ids(
    client: &AuthedClient,
    base_url: &str,
    user_id: &str,
) -> Result<Vec<Uuid>> {
    let res = client
        .client()
        .get(format!("{base_url}/api/jwt/refresh"))
        .query(&[("userId", user_id)])
        .send()
        .await
        .map_err(FusionAuthClientError::transport)?;

    if res.status() != reqwest::StatusCode::OK {
        return Err(FusionAuthClientError::unexpected_response(res).await);
    }

    let body = res
        .json::<RefreshTokensResponse>()
        .await
        .map_err(FusionAuthClientError::transport)?;

    Ok(body
        .refresh_tokens
        .into_iter()
        .filter(|token| token.application_id.is_none())
        .map(|token| token.id)
        .collect())
}

/// Revokes one refresh token by id. A token FusionAuth does not know counts as
/// revoked, so callers can retry.
/// https://fusionauth.io/docs/apis/jwt/revoke-refresh-tokens
/// Valid responses: 200, 401, 404, 500, 503
pub(crate) async fn revoke_refresh_token_by_id(
    client: &AuthedClient,
    base_url: &str,
    token_id: Uuid,
) -> Result<()> {
    let res = client
        .client()
        .delete(format!("{base_url}/api/jwt/refresh/{token_id}"))
        .send()
        .await
        .map_err(FusionAuthClientError::transport)?;

    match res.status() {
        reqwest::StatusCode::OK | reqwest::StatusCode::NOT_FOUND => Ok(()),
        _ => Err(FusionAuthClientError::unexpected_response(res).await),
    }
}
