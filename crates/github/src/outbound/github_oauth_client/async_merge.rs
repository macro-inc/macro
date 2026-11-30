//! Native stack merge submission and one-shot progress reads.

use super::*;
use crate::domain::models::{
    GithubAsyncMergeResult, GithubAsyncMergeSubmission, ReadGithubPullRequestMergeStatus,
};

#[derive(serde::Deserialize)]
#[serde(tag = "status", content = "details", rename_all = "snake_case")]
enum AsyncResult {
    Pending {
        uuid: uuid::Uuid,
        merge_method: String,
        merge_action: String,
        expected_head_sha: String,
        message: String,
    },
    Merged {
        sha: String,
        message: String,
    },
    Enqueued {
        message: String,
    },
    Failed {
        message: String,
    },
}

impl From<AsyncResult> for GithubAsyncMergeResult {
    fn from(result: AsyncResult) -> Self {
        match result {
            AsyncResult::Pending {
                uuid,
                merge_method,
                merge_action,
                expected_head_sha,
                message,
            } => Self::Pending {
                uuid,
                merge_method,
                merge_action,
                expected_head_sha,
                message,
            },
            AsyncResult::Merged { sha, message } => Self::Merged { sha, message },
            AsyncResult::Enqueued { message } => Self::Enqueued { message },
            AsyncResult::Failed { message } => Self::Failed { message },
        }
    }
}

async fn decode(response: reqwest::Response) -> Result<GithubAsyncMergeResult, GithubError> {
    let status = response.status();
    let headers = response.headers().clone();
    let body = response_text(response).await;
    if let Some(failure) = throttling(status, &headers, &body) {
        return Err(upstream(failure));
    }
    // A conflict carries the existing operation, not a moved-head rejection.
    if matches!(
        status,
        StatusCode::OK | StatusCode::ACCEPTED | StatusCode::CONFLICT | StatusCode::BAD_REQUEST
    ) {
        return serde_json::from_str::<AsyncResult>(&body)
            .map(Into::into)
            .map_err(|error| {
                GithubError::Internal(anyhow::anyhow!(
                    "invalid GitHub async merge result: {error}"
                ))
            });
    }
    let rejection = match status {
        StatusCode::FORBIDDEN => GithubMergeRejection::Forbidden,
        StatusCode::NOT_FOUND => GithubMergeRejection::NotFound,
        StatusCode::UNPROCESSABLE_ENTITY => GithubMergeRejection::Invalid,
        _ => {
            return Err(unexpected(
                status,
                &headers,
                body,
                "GitHub async merge request failed",
            ));
        }
    };
    let message = serde_json::from_str::<GithubErrorBody>(&body)
        .map(GithubErrorBody::reason)
        .unwrap_or_else(|_| "GitHub declined the asynchronous merge request.".to_owned());
    Err(GithubError::PullRequestMergeRejected { rejection, message })
}

impl GithubOauthImpl {
    pub(super) async fn submit_async_merge(
        &self,
        token: &str,
        pull_request: &GithubPullRequestNumber,
        submission: &GithubAsyncMergeSubmission,
    ) -> Result<GithubAsyncMergeResult, GithubError> {
        #[derive(serde::Serialize)]
        struct Submission<'a> {
            merge_action: crate::domain::models::GithubAsyncMergeAction,
            #[serde(skip_serializing_if = "Option::is_none")]
            merge_method: Option<GithubMergeMethod>,
            sha: &'a str,
        }
        let mut headers = HeaderMap::new();
        macro_tower_layers::inject_trace_headers(&mut headers);
        let response = self
            .client
            .put(format!(
                "{}/repos/{}/{}/pulls/{}/merge-async",
                self.api_base_url(),
                pull_request.owner,
                pull_request.repo,
                pull_request.number,
            ))
            .headers(headers)
            .bearer_auth(token)
            .header("Accept", "application/vnd.github+json")
            .header("User-Agent", USER_AGENT)
            .header("X-GitHub-Api-Version", "2026-03-10")
            .timeout(REQUEST_TIMEOUT)
            .json(&Submission {
                merge_action: submission.action,
                merge_method: submission.merge_method,
                sha: &submission.expected_head_sha,
            })
            .send()
            .await
            .map_err(transport_error)?;
        decode(response).await
    }

    pub(super) async fn read_async_merge(
        &self,
        token: &str,
        request: &ReadGithubPullRequestMergeStatus,
    ) -> Result<GithubAsyncMergeResult, GithubError> {
        let mut headers = HeaderMap::new();
        macro_tower_layers::inject_trace_headers(&mut headers);
        let response = self
            .client
            .get(format!(
                "{}/repos/{}/{}/pulls/{}/merge-async/{}",
                self.api_base_url(),
                request.owner,
                request.repo,
                request.number,
                request.uuid,
            ))
            .headers(headers)
            .bearer_auth(token)
            .header("Accept", "application/vnd.github+json")
            .header("User-Agent", USER_AGENT)
            .header("X-GitHub-Api-Version", "2026-03-10")
            .timeout(REQUEST_TIMEOUT)
            .send()
            .await
            .map_err(transport_error)?;
        decode(response).await
    }
}
