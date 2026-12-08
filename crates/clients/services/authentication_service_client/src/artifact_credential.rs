use std::time::Duration;

use agent_attribution::scope::ArtifactScope;
use shared_types::authentication::artifact_credential::{
    ArtifactCredentialRequest, ArtifactCredentialResponse, MAX_LIFETIME, MIN_LIFETIME,
};

use crate::AuthServiceClient;
use crate::error::{AuthServiceClientError, GenericErrorResponse};

impl AuthServiceClient {
    /// A credential for `macro_user_id` using the page of artifact
    /// `artifact_id`: a Macro API token that signs the artifact and `scope`,
    /// lasting `lifetime` (one to fifteen minutes). Every service that accepts
    /// it holds it to the scope and counts its calls as a program's.
    ///
    /// The caller decides `scope` from the person's level on the artifact,
    /// after checking it; this signs whatever it is asked. 404 when there is
    /// no such user. Returns [`AuthServiceClientError::InvalidRequest`] for
    /// a lifetime outside the allowed range or an issuer HTTP 400.
    #[tracing::instrument(
        name = "artifact.credential.request",
        skip_all,
        err,
        fields(
            %artifact_id,
            scope = scope.session_scope().as_str(),
            lifetime_seconds = lifetime.as_secs(),
        )
    )]
    pub async fn issue_artifact_credential(
        &self,
        macro_user_id: &str,
        artifact_id: uuid::Uuid,
        scope: ArtifactScope,
        lifetime: Duration,
    ) -> Result<ArtifactCredentialResponse, AuthServiceClientError> {
        if !(MIN_LIFETIME..=MAX_LIFETIME).contains(&lifetime) {
            return Err(AuthServiceClientError::InvalidRequest {
                details: "an artifact credential lives from 1 to 15 minutes".to_owned(),
            });
        }

        let mut trace = reqwest::header::HeaderMap::new();
        macro_tower_layers::inject_trace_headers(&mut trace);
        let res = self
            .client
            .post(format!("{}/internal/artifact_credential", self.url))
            .headers(trace)
            .json(&ArtifactCredentialRequest {
                macro_user_id: macro_user_id.to_owned(),
                artifact_id,
                scope,
                lifetime_seconds: lifetime.as_secs(),
            })
            .send()
            .await
            .map_err(|e| AuthServiceClientError::RequestBuildError {
                details: e.to_string(),
            })?;

        match res.status() {
            reqwest::StatusCode::OK => {
                res.json::<ArtifactCredentialResponse>().await.map_err(|e| {
                    AuthServiceClientError::Generic(GenericErrorResponse {
                        message: e.to_string(),
                    })
                })
            }
            reqwest::StatusCode::NOT_FOUND => Err(AuthServiceClientError::NotFound),
            reqwest::StatusCode::BAD_REQUEST => Err(AuthServiceClientError::InvalidRequest {
                details: res.text().await.unwrap_or_default(),
            }),
            reqwest::StatusCode::UNAUTHORIZED => Err(AuthServiceClientError::Unauthorized),
            reqwest::StatusCode::FORBIDDEN => Err(AuthServiceClientError::Forbidden),
            status => {
                let details = res.text().await.unwrap_or_default();
                Err(AuthServiceClientError::InternalServerError {
                    details: format!("{status}: {details}"),
                })
            }
        }
    }
}
