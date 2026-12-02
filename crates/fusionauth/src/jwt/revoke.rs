use std::time::Duration;

use crate::{AuthedClient, Result, error::FusionAuthClientError};

/// How long a revocation may take. Signing out awaits it before its response
/// clears the device's cookies, and the shared client sets no deadline.
pub(crate) const REVOKE_TIMEOUT: Duration = if cfg!(test) {
    Duration::from_millis(200)
} else {
    Duration::from_secs(5)
};

/// Revokes a single refresh token. A token FusionAuth does not know (already
/// revoked or expired) counts as revoked, so callers can retry.
/// The token goes in a JSON body, which FusionAuth accepts in place of the
/// `token` query parameter, so it stays out of URLs and request logs.
/// FusionAuth rejects a form-encoded body here with `[InvalidContentType]`.
/// https://fusionauth.io/docs/apis/jwt/revoke-refresh-tokens
/// Valid responses: 200, 400, 401, 404, 500, 503
pub(crate) async fn revoke_refresh_token(
    client: &AuthedClient,
    base_url: &str,
    refresh_token: &str,
) -> Result<()> {
    let res = client
        .client()
        .delete(format!("{base_url}/api/jwt/refresh"))
        .json(&serde_json::json!({ "token": refresh_token }))
        .timeout(REVOKE_TIMEOUT)
        .send()
        .await
        .map_err(FusionAuthClientError::transport)?;

    match res.status() {
        reqwest::StatusCode::OK | reqwest::StatusCode::NOT_FOUND => {
            tracing::trace!("refresh token revoked");
            Ok(())
        }
        _ => Err(FusionAuthClientError::unexpected_response(res).await),
    }
}
