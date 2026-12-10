use std::borrow::Cow;

use super::UserStatus;
use crate::{AuthedClient, Result, error::FusionAuthClientError};

const USER_REQUEST_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);

#[derive(serde::Serialize, serde::Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
pub(crate) struct UserResponse<'a> {
    /// The id of the user
    pub id: Cow<'a, str>,
    /// The email address of the user
    pub email: Cow<'a, str>,
    /// Whether the user may authenticate (false once deactivated)
    pub active: Option<bool>,
    /// The additional data associated with the user
    pub data: Option<serde_json::Value>,
}

#[derive(serde::Serialize, serde::Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
pub(crate) struct GetUserResponse<'a> {
    /// The user
    pub user: UserResponse<'a>,
}

/// Retrieves whether a user is active by id.
/// https://fusionauth.io/docs/apis/users#retrieve-a-user
pub(crate) async fn get_user_active(
    client: &AuthedClient,
    base_url: &str,
    user_id: &str,
) -> Result<bool> {
    get_user_status(client, base_url, user_id)
        .await
        .map(|status| status.active)
}

/// Retrieves a user's email and whether they are active, by id.
/// https://fusionauth.io/docs/apis/users#retrieve-a-user
pub(crate) async fn get_user_status(
    client: &AuthedClient,
    base_url: &str,
    user_id: &str,
) -> Result<UserStatus> {
    let res = client
        .client()
        .get(format!("{base_url}/api/user/{user_id}"))
        .timeout(USER_REQUEST_TIMEOUT)
        .send()
        .await
        .map_err(FusionAuthClientError::transport)?;

    let status_code = res.status();
    match status_code {
        reqwest::StatusCode::OK => {
            let body = res
                .json::<GetUserResponse>()
                .await
                .map_err(FusionAuthClientError::transport)?;

            Ok(UserStatus {
                email: body.user.email.into_owned(),
                active: body.user.active.unwrap_or(true),
            })
        }
        reqwest::StatusCode::NOT_FOUND => Err(FusionAuthClientError::UserDoesNotExist),
        _ => Err(FusionAuthClientError::unexpected_response(res).await),
    }
}

/// Retreives a user by email in fusionauth
/// https://fusionauth.io/docs/apis/users#retrieve-a-user
/// Valid respones: 200, 400, 401, 500, 503
pub(crate) async fn get_user_id_by_email(
    client: &AuthedClient,
    base_url: &str,
    email: &str,
) -> Result<String> {
    let url_email = urlencoding::encode(email);
    let res = client
        .client()
        .get(format!("{base_url}/api/user?email={url_email}"))
        .send()
        .await
        .map_err(FusionAuthClientError::transport)?;

    let status_code = res.status();
    match status_code {
        reqwest::StatusCode::OK => {
            tracing::trace!("user found");
            let body = res
                .json::<GetUserResponse>()
                .await
                .map_err(FusionAuthClientError::transport)?;

            Ok(body.user.id.into())
        }
        _ => {
            let headers = res.headers().clone();
            let body = res.text().await.map_err(FusionAuthClientError::transport)?;

            if status_code == reqwest::StatusCode::NOT_FOUND {
                return Err(FusionAuthClientError::UserDoesNotExist);
            }

            Err(FusionAuthClientError::unexpected(
                status_code,
                &headers,
                body,
            ))
        }
    }
}
