#![deny(missing_docs)]
//! Part of `github`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//!
//! Inbound adapters for the github domain.

#[cfg(feature = "sync")]
pub mod github_sync_router;
#[cfg(feature = "sync")]
pub mod pull_request_index_router;

/// Maps a domain failure to the GitHub HTTP contract without coupling core to Axum.
#[derive(Debug)]
pub struct GithubApiError(pub github_core::models::GithubError);

impl From<github_core::models::GithubError> for GithubApiError {
    fn from(error: github_core::models::GithubError) -> Self {
        Self(error)
    }
}

impl std::fmt::Display for GithubApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Display::fmt(&self.0, f)
    }
}

impl std::error::Error for GithubApiError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.0)
    }
}

impl axum::response::IntoResponse for GithubApiError {
    fn into_response(self) -> axum::response::Response {
        use axum::{http::StatusCode, response::IntoResponse};
        use std::borrow::Cow;
        let (status_code, message): (StatusCode, Cow<'static, str>) = match self.0 {
            github_core::models::GithubError::Graphql(_) => (
                StatusCode::BAD_GATEWAY,
                "GitHub GraphQL request failed".into(),
            ),
            github_core::models::GithubError::Internal(_) => (
                StatusCode::INTERNAL_SERVER_ERROR,
                "internal server error occurred".into(),
            ),
            github_core::models::GithubError::NoLinkFound => {
                (StatusCode::FORBIDDEN, "no account link found".into())
            }
            github_core::models::GithubError::ReauthenticationRequired => (
                StatusCode::PRECONDITION_REQUIRED,
                "ReauthenticationRequired".into(),
            ),
            github_core::models::GithubError::AccountMismatch => (
                StatusCode::CONFLICT,
                "Disconnect the current GitHub account before linking a different account.".into(),
            ),
            github_core::models::GithubError::NoRefreshTokenProvided => (
                StatusCode::UNPROCESSABLE_ENTITY,
                "no refresh token was provided".into(),
            ),
            github_core::models::GithubError::InvalidWebhookSignature => {
                (StatusCode::UNAUTHORIZED, "unauthenticated".into())
            }
            github_core::models::GithubError::Forbidden
            | github_core::models::GithubError::SetupUserNotLinked
            // Deliberately the same answer as any other refusal: whether the
            // App is uninstalled or installed somewhere the caller has no
            // claim to is a fact about other people's accounts.
            | github_core::models::GithubError::RepositoryUnavailable => {
                (StatusCode::FORBIDDEN, "forbidden".into())
            }
            github_core::models::GithubError::InvalidInstallationState
            | github_core::models::GithubError::InvalidInstallationSetupAction
            | github_core::models::GithubError::MissingInstallationSetupField(_)
            | github_core::models::GithubError::InstallationNotOwned => (
                StatusCode::BAD_REQUEST,
                "invalid installation setup callback".into(),
            ),
            // GitHub's message is the one worth showing: it names the failing
            // check, the missing review, or the disallowed method.
            github_core::models::GithubError::PullRequestMergeRejected {
                rejection,
                message,
            } => (merge_rejection_status(rejection), message.into()),
            github_core::models::GithubError::PullRequestUpdateRejected {
                rejection,
                message,
            } => (update_rejection_status(rejection), message.into()),
            github_core::models::GithubError::ReviewThreadUnavailable => (
                StatusCode::BAD_GATEWAY,
                "review-thread target is unavailable".into(),
            ),
            github_core::models::GithubError::ReviewThreadSnapshotTooLarge => (
                StatusCode::BAD_GATEWAY,
                "review-thread snapshot exceeds supported bounds".into(),
            ),
            github_core::models::GithubError::TooManyPullRequests => (
                StatusCode::UNPROCESSABLE_ENTITY,
                "too many pull requests requested".into(),
            ),
            github_core::models::GithubError::Upstream(error) => {
                return <upstream_error::UpstreamError as IntoResponse>::into_response(error);
            }
        };

        (
            status_code,
            axum::Json(model_error_response::ErrorResponse { message }),
        )
            .into_response()
    }
}

#[cfg(test)]
mod test;

/// The status a declined merge is reported with. GitHub's own 405 for "not
/// mergeable" is misleading on our route (the method is fine), so it becomes
/// a 409: the pull request's state conflicts with the request.
pub fn merge_rejection_status(
    rejection: github_core::models::GithubMergeRejection,
) -> axum::http::StatusCode {
    use axum::http::StatusCode;
    use github_core::models::GithubMergeRejection;
    match rejection {
        GithubMergeRejection::NotMergeable | GithubMergeRejection::HeadChanged => {
            StatusCode::CONFLICT
        }
        GithubMergeRejection::NotFound => StatusCode::NOT_FOUND,
        GithubMergeRejection::Forbidden => StatusCode::FORBIDDEN,
        GithubMergeRejection::Invalid => StatusCode::UNPROCESSABLE_ENTITY,
    }
}

/// The status a declined pull request change is reported with.
pub fn update_rejection_status(
    rejection: github_core::models::GithubPullRequestUpdateRejection,
) -> axum::http::StatusCode {
    use axum::http::StatusCode;
    use github_core::models::GithubPullRequestUpdateRejection;
    match rejection {
        GithubPullRequestUpdateRejection::NotFound => StatusCode::NOT_FOUND,
        GithubPullRequestUpdateRejection::Forbidden => StatusCode::FORBIDDEN,
        GithubPullRequestUpdateRejection::Invalid => StatusCode::UNPROCESSABLE_ENTITY,
    }
}
