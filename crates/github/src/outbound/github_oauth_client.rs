//! Github Oauth Client implementation of the [`GithubOauth`] port.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use reqwest::{
    StatusCode,
    header::{HeaderMap, RETRY_AFTER},
};
use upstream_error::{UpstreamError, UpstreamFailure};

use super::pull_request_metadata::fetch_pull_request_metadata;

use crate::domain::{
    models::{
        GithubAsyncMergeResult, GithubAsyncMergeSubmission, GithubDraftOutcome, GithubError,
        GithubExchangeTokenResponse, GithubMergeMethod, GithubMergeOptionsSnapshot,
        GithubMergeOutcome, GithubMergeRejection, GithubPullRequestDetails, GithubPullRequestMerge,
        GithubPullRequestMergeability, GithubPullRequestMergeabilityEntry, GithubPullRequestNumber,
        GithubPullRequestState, GithubPullRequestUpdateRejection, GithubRepositoryMergeSettings,
        GithubStateOutcome, GithubUserInfo, ReadGithubPullRequestMergeStatus,
    },
    ports::{GithubAutoMergeOperation, GithubOauth},
};

mod async_merge;
mod merge_options;
#[cfg(test)]
mod test;

const GITHUB_API_BASE_URL: &str = "https://api.github.com";
/// GitHub's name in error messages users see.
const GITHUB: &str = "GitHub";
const USER_AGENT: &str = "Macro-Auth-Service";
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);

fn upstream(failure: UpstreamFailure) -> GithubError {
    GithubError::Upstream(UpstreamError {
        service: GITHUB,
        failure,
    })
}

/// A request that got no usable answer from GitHub.
fn transport_error(error: reqwest::Error) -> GithubError {
    tracing::error!(error=?error, "request to github failed");
    upstream(UpstreamFailure::from_transport(&error))
}

/// GitHub throttling. A 429, or a 403 that carries `Retry-After`, exhausts
/// `x-ratelimit-remaining` (primary limit), or says it hit a secondary rate
/// limit, which GitHub may send without either header; any other 403 is a
/// real refusal.
/// See https://docs.github.com/en/rest/using-the-rest-api/rate-limits-for-the-rest-api
fn throttling(status: StatusCode, headers: &HeaderMap, body: &str) -> Option<UpstreamFailure> {
    let quota_exhausted = headers
        .get("x-ratelimit-remaining")
        .is_some_and(|remaining| remaining == "0");
    let throttled = status == StatusCode::TOO_MANY_REQUESTS
        || (status == StatusCode::FORBIDDEN
            && (headers.contains_key(RETRY_AFTER)
                || quota_exhausted
                || body.to_ascii_lowercase().contains("secondary rate limit")));
    // `x-ratelimit-reset` is when the primary quota refills, so it only says
    // when to retry once that quota is spent.
    throttled.then(|| UpstreamFailure::RateLimited {
        retry_after: upstream_error::retry_after(headers)
            .or_else(|| quota_exhausted.then(|| rate_limit_reset(headers)).flatten()),
    })
}

/// How long until `x-ratelimit-reset`, a Unix time in seconds.
fn rate_limit_reset(headers: &HeaderMap) -> Option<Duration> {
    let reset: u64 = headers
        .get("x-ratelimit-reset")?
        .to_str()
        .ok()?
        .parse()
        .ok()?;
    let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs();
    Some(Duration::from_secs(reset.saturating_sub(now)))
}

/// A response the call did not expect: GitHub throttling or failing is
/// upstream; anything else is ours to look into.
async fn unexpected_response(response: reqwest::Response, context: &str) -> GithubError {
    let status = response.status();
    let headers = response.headers().clone();
    let body = response_text(response).await;
    unexpected(status, &headers, body, context)
}

/// [`unexpected_response`] for a call that already read the body.
fn unexpected(status: StatusCode, headers: &HeaderMap, body: String, context: &str) -> GithubError {
    let failure = throttling(status, headers, &body)
        .or_else(|| UpstreamFailure::from_status(status, headers));
    match failure {
        Some(failure) => {
            tracing::error!(status=%status, body=%body, context, "github is failing");
            upstream(failure)
        }
        None => GithubError::Internal(anyhow::anyhow!("{context} (status {status}): {body}")),
    }
}

async fn response_text(response: reqwest::Response) -> String {
    response
        .text()
        .await
        .unwrap_or_else(|_| "unknown error".to_string())
}

/// Github email information from /user/emails endpoint
#[derive(Debug, serde::Deserialize)]
struct GithubEmail {
    /// The email
    email: String,
    /// If the email is primary
    primary: bool,
    /// If the email is verified
    verified: bool,
}

/// Github Oauth implementation
#[derive(Clone, Default)]
pub struct GithubOauthImpl {
    /// The reqwest client
    client: reqwest::Client,
    #[cfg(test)]
    api_base_url: Option<String>,
}

/// The `message` GitHub puts in every error body.
#[derive(serde::Deserialize)]
struct GithubErrorBody {
    message: String,
    /// Validation failures; a 422's top-level message is only
    /// "Validation Failed", and the reason is here.
    #[serde(default)]
    errors: Vec<GithubValidationError>,
}

#[derive(serde::Deserialize)]
struct GithubValidationError {
    message: Option<String>,
}

impl GithubErrorBody {
    /// The most specific reason GitHub gave.
    fn reason(self) -> String {
        self.errors
            .into_iter()
            .find_map(|error| error.message)
            .unwrap_or(self.message)
    }
}

/// A GraphQL answer: data, errors, or both when part of the query failed.
#[derive(serde::Deserialize)]
struct GraphqlResponse<T> {
    data: Option<T>,
    #[serde(default)]
    errors: Vec<GraphqlError>,
}

#[derive(serde::Deserialize)]
struct GraphqlError {
    message: String,
    #[serde(rename = "type")]
    kind: Option<String>,
}

impl GraphqlError {
    fn rejection(&self) -> GithubPullRequestUpdateRejection {
        match self.kind.as_deref() {
            Some("NOT_FOUND") => GithubPullRequestUpdateRejection::NotFound,
            Some("FORBIDDEN") => GithubPullRequestUpdateRejection::Forbidden,
            _ => GithubPullRequestUpdateRejection::Invalid,
        }
    }
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct DraftStateRepository {
    pull_request: Option<DraftStatePullRequest>,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct DraftStatePullRequest {
    id: String,
    is_draft: bool,
}

#[derive(serde::Deserialize)]
struct DraftStateData {
    repository: Option<DraftStateRepository>,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct MergeabilityRepository {
    pull_request: Option<MergeabilityPullRequest>,
}

#[derive(serde::Deserialize)]
struct MergeabilityPullRequest {
    mergeable: Option<String>,
}

const DRAFT_STATE_QUERY: &str = "query($owner: String!, $repo: String!, $number: Int!) { \
     repository(owner: $owner, name: $repo) { pullRequest(number: $number) { id isDraft } } }";
const CONVERT_TO_DRAFT_MUTATION: &str = "mutation($id: ID!) { \
     convertPullRequestToDraft(input: { pullRequestId: $id }) { pullRequest { isDraft } } }";
const MARK_READY_MUTATION: &str = "mutation($id: ID!) { \
     markPullRequestReadyForReview(input: { pullRequestId: $id }) { pullRequest { isDraft } } }";

/// One aliased lookup per pull request, so a batch is a single request.
fn mergeability_query(
    pull_requests: &[GithubPullRequestNumber],
) -> (String, serde_json::Map<String, serde_json::Value>) {
    let mut parameters = Vec::with_capacity(pull_requests.len());
    let mut fields = Vec::with_capacity(pull_requests.len());
    let mut variables = serde_json::Map::new();
    for (index, pull_request) in pull_requests.iter().enumerate() {
        parameters.push(format!(
            "$o{index}: String!, $r{index}: String!, $n{index}: Int!"
        ));
        fields.push(format!(
            "p{index}: repository(owner: $o{index}, name: $r{index}) \
             {{ pullRequest(number: $n{index}) {{ mergeable }} }}"
        ));
        variables.insert(format!("o{index}"), pull_request.owner.clone().into());
        variables.insert(format!("r{index}"), pull_request.repo.clone().into());
        variables.insert(format!("n{index}"), pull_request.number.into());
    }
    (
        format!(
            "query({}) {{ {} }}",
            parameters.join(", "),
            fields.join(" ")
        ),
        variables,
    )
}

fn mergeability(value: Option<&str>) -> GithubPullRequestMergeability {
    match value {
        Some("MERGEABLE") => GithubPullRequestMergeability::Mergeable,
        Some("CONFLICTING") => GithubPullRequestMergeability::Conflicting,
        _ => GithubPullRequestMergeability::Unknown,
    }
}

impl GithubOauthImpl {
    /// Runs a GraphQL request as the user. GraphQL reports refusals in the
    /// body, so only a failed request is an error here.
    async fn graphql<T: serde::de::DeserializeOwned>(
        &self,
        access_token: &str,
        query: &str,
        variables: serde_json::Value,
    ) -> Result<GraphqlResponse<T>, GithubError> {
        let mut trace_headers = reqwest::header::HeaderMap::new();
        macro_tower_layers::inject_trace_headers(&mut trace_headers);
        let response = self
            .client
            .post(format!("{}/graphql", self.api_base_url()))
            .headers(trace_headers)
            .header("Authorization", format!("Bearer {access_token}"))
            .header("User-Agent", USER_AGENT)
            .json(&serde_json::json!({ "query": query, "variables": variables }))
            .timeout(REQUEST_TIMEOUT)
            .send()
            .await
            .map_err(transport_error)?;

        if !response.status().is_success() {
            return Err(unexpected_response(response, "GitHub GraphQL request failed").await);
        }

        response.json().await.map_err(transport_error)
    }

    fn api_base_url(&self) -> &str {
        #[cfg(test)]
        if let Some(api_base_url) = &self.api_base_url {
            return api_base_url;
        }

        GITHUB_API_BASE_URL
    }

    #[cfg(test)]
    fn with_api_base_url(api_base_url: String) -> Self {
        Self {
            client: reqwest::Client::default(),
            api_base_url: Some(api_base_url),
        }
    }
}

impl GithubOauth for GithubOauthImpl {
    type Err = GithubError;

    #[tracing::instrument(skip(self), err)]
    fn construct_oauth_url(
        &self,
        client_id: &str,
        redirect_uri: &str,
        state: &str,
    ) -> Result<String, Self::Err> {
        let url = format!(
            "https://github.com/login/oauth/authorize?client_id={}&redirect_uri={}&scope={}&state={}",
            client_id,
            urlencoding::encode(redirect_uri),
            urlencoding::encode("repo user:email"),
            urlencoding::encode(state)
        );

        Ok(url)
    }

    #[tracing::instrument(skip(self, client_secret), err)]
    async fn exchange_oauth_code_for_tokens(
        &self,
        client_id: &str,
        client_secret: &str,
        redirect_uri: &str,
        code: &str,
    ) -> Result<GithubExchangeTokenResponse, Self::Err> {
        #[derive(serde::Serialize)]
        struct TokenRequest<'a> {
            client_id: &'a str,
            client_secret: &'a str,
            code: &'a str,
            redirect_uri: &'a str,
        }

        let token_request = TokenRequest {
            client_id,
            client_secret,
            code,
            redirect_uri,
        };

        let response = self
            .client
            .post("https://github.com/login/oauth/access_token")
            .header("Accept", "application/json")
            .json(&token_request)
            .timeout(Duration::from_secs(30))
            .send()
            .await
            .map_err(transport_error)?;

        if !response.status().is_success() {
            return Err(unexpected_response(response, "token exchange failed").await);
        }

        // GitHub answers a bad or expired code with a 200 and an error body,
        // which fails to decode here. That is the code's fault, not GitHub's.
        let token_response: GithubExchangeTokenResponse = response
            .json()
            .await
            .map_err(|error| GithubError::Internal(error.into()))?;

        Ok(token_response)
    }

    #[tracing::instrument(skip(self, access_token), err)]
    async fn get_user_info(&self, access_token: &str) -> Result<GithubUserInfo, Self::Err> {
        // Get basic user info
        let user_response = self
            .client
            .get(format!("{}/user", self.api_base_url()))
            .header("Authorization", format!("Bearer {}", access_token))
            .header("User-Agent", "Macro-Auth-Service")
            .timeout(Duration::from_secs(30))
            .send()
            .await
            .map_err(transport_error)?;

        let status = user_response.status();

        if !status.is_success() {
            // Check for 401 Unauthorized - token expired or invalid
            if status.as_u16() == 401 {
                let error_body = user_response
                    .text()
                    .await
                    .unwrap_or_else(|_| "unknown error".to_string());
                tracing::warn!(error_body=%error_body, "GitHub token expired or invalid");
                return Err(GithubError::Internal(anyhow::anyhow!("token expired")));
            }

            return Err(unexpected_response(user_response, "failed to get user info").await);
        }

        let mut user_info: GithubUserInfo = user_response.json().await.map_err(transport_error)?;

        // If email is not public, try to fetch from emails endpoint (optional)
        if user_info.email.is_none() {
            tracing::debug!("Email not in public profile, attempting to fetch from /user/emails");

            match self
                .client
                .get(format!("{}/user/emails", self.api_base_url()))
                .header("Authorization", format!("Bearer {}", access_token))
                .header("User-Agent", "Macro-Auth-Service")
                .timeout(Duration::from_secs(30))
                .send()
                .await
            {
                Ok(emails_response) => {
                    let status = emails_response.status();
                    tracing::trace!(status=?status, "received response from /user/emails");

                    if status.is_success() {
                        match emails_response.json::<Vec<GithubEmail>>().await {
                            Ok(emails) => {
                                tracing::debug!(
                                    email_count = emails.len(),
                                    "Fetched emails from GitHub"
                                );

                                // Find the primary verified email
                                if let Some(primary_email) = emails
                                    .iter()
                                    .find(|e| e.primary && e.verified)
                                    .or_else(|| emails.iter().find(|e| e.verified))
                                {
                                    tracing::debug!(email=?primary_email.email, "Found verified email");
                                    user_info.email = Some(primary_email.email.clone());
                                } else {
                                    tracing::debug!("No verified email found in GitHub account");
                                }
                            }
                            Err(e) => {
                                tracing::error!(error=?e, "Failed to parse emails response");
                            }
                        }
                    } else {
                        let error_body = emails_response.text().await.unwrap_or_default();
                        tracing::warn!(status=?status, error=?error_body, "Failed to fetch user emails from GitHub (non-critical)");
                    }
                }
                Err(e) => {
                    tracing::debug!(error=?e, "Failed to fetch user emails (non-critical)");
                }
            }
        }

        Ok(user_info)
    }

    #[tracing::instrument(skip(self, access_token), err)]
    async fn is_access_token_expired(&self, access_token: &str) -> Result<bool, Self::Err> {
        let user_response = self
            .client
            .get(format!("{}/user", self.api_base_url()))
            .header("Authorization", format!("Bearer {}", access_token))
            .header("User-Agent", "Macro-Auth-Service")
            .timeout(Duration::from_secs(30))
            .send()
            .await
            .map_err(transport_error)?;

        let status = user_response.status();

        if status == reqwest::StatusCode::UNAUTHORIZED {
            return Ok(true);
        }

        if !status.is_success() {
            return Err(
                unexpected_response(user_response, "failed to validate access token").await,
            );
        }

        Ok(false)
    }

    #[tracing::instrument(skip(self, access_token), err)]
    async fn get_pull_request_details(
        &self,
        access_token: &str,
        owner: &str,
        repo: &str,
        number: u64,
    ) -> Result<GithubPullRequestDetails, Self::Err> {
        fetch_pull_request_metadata(&self.client, access_token, owner, repo, number)
            .await
            .map_err(GithubError::Internal)
    }

    #[tracing::instrument(skip(self, access_token), err)]
    async fn get_repository_merge_settings(
        &self,
        access_token: &str,
        owner: &str,
        repo: &str,
    ) -> Result<GithubRepositoryMergeSettings, Self::Err> {
        self.read_repository_merge_settings(access_token, owner, repo)
            .await
    }

    #[tracing::instrument(skip_all)]
    async fn get_pull_request_merge_options(
        &self,
        token: &str,
        owner: &str,
        repo: &str,
        number: u64,
    ) -> Result<GithubMergeOptionsSnapshot, Self::Err> {
        self.read_pull_request_merge_options(token, owner, repo, number)
            .await
    }

    #[tracing::instrument(skip_all)]
    async fn set_pull_request_auto_merge(
        &self,
        token: &str,
        pull_request_id: &str,
        head_oid: Option<String>,
        operation: GithubAutoMergeOperation,
        method: Option<GithubMergeMethod>,
        include_stack: bool,
    ) -> Result<(), Self::Err> {
        self.mutate_pull_request_auto_merge(
            token,
            pull_request_id,
            head_oid,
            operation,
            method,
            include_stack,
        )
        .await
    }

    #[tracing::instrument(skip(self, access_token), err)]
    async fn merge_pull_request(
        &self,
        access_token: &str,
        owner: &str,
        repo: &str,
        number: u64,
        merge_method: GithubMergeMethod,
    ) -> Result<GithubMergeOutcome, Self::Err> {
        #[derive(serde::Serialize)]
        struct MergeRequest {
            merge_method: GithubMergeMethod,
        }

        #[derive(serde::Deserialize)]
        struct MergeResponse {
            sha: String,
            message: String,
        }

        let response = self
            .client
            .put(format!(
                "{}/repos/{owner}/{repo}/pulls/{number}/merge",
                self.api_base_url()
            ))
            .header("Authorization", format!("Bearer {access_token}"))
            .header("Accept", "application/vnd.github+json")
            .header("User-Agent", USER_AGENT)
            .header("X-GitHub-Api-Version", "2022-11-28")
            .json(&MergeRequest { merge_method })
            .timeout(REQUEST_TIMEOUT)
            .send()
            .await
            .map_err(transport_error)?;

        let status = response.status();
        if status.is_success() {
            let merged: MergeResponse = response.json().await.map_err(transport_error)?;
            return Ok(GithubMergeOutcome::Merged(GithubPullRequestMerge {
                sha: merged.sha,
                message: merged.message,
            }));
        }

        let headers = response.headers().clone();
        let body = response_text(response).await;
        // A throttled merge is a 403 too; it must not read as a refusal.
        if throttling(status, &headers, &body).is_some() {
            return Err(unexpected(
                status,
                &headers,
                body,
                "failed to merge pull request",
            ));
        }

        // The statuses GitHub documents for this endpoint, each a decision
        // about the pull request rather than a failure to reach GitHub.
        let rejection = match status {
            reqwest::StatusCode::METHOD_NOT_ALLOWED => GithubMergeRejection::NotMergeable,
            reqwest::StatusCode::CONFLICT => GithubMergeRejection::HeadChanged,
            reqwest::StatusCode::NOT_FOUND => GithubMergeRejection::NotFound,
            reqwest::StatusCode::FORBIDDEN => GithubMergeRejection::Forbidden,
            reqwest::StatusCode::UNPROCESSABLE_ENTITY => GithubMergeRejection::Invalid,
            _ => {
                return Err(unexpected(
                    status,
                    &headers,
                    body,
                    "failed to merge pull request",
                ));
            }
        };
        let message = serde_json::from_str::<GithubErrorBody>(&body)
            .map(|body| body.message)
            .unwrap_or_else(|_| "GitHub declined to merge the pull request.".to_string());

        Ok(GithubMergeOutcome::Rejected { rejection, message })
    }

    #[tracing::instrument(skip_all, err)]
    async fn submit_pull_request_merge(
        &self,
        token: &str,
        pull_request: &GithubPullRequestNumber,
        submission: &GithubAsyncMergeSubmission,
    ) -> Result<GithubAsyncMergeResult, Self::Err> {
        self.submit_async_merge(token, pull_request, submission)
            .await
    }

    #[tracing::instrument(skip_all, err)]
    async fn read_pull_request_merge_status(
        &self,
        token: &str,
        request: &ReadGithubPullRequestMergeStatus,
    ) -> Result<GithubAsyncMergeResult, Self::Err> {
        self.read_async_merge(token, request).await
    }
    #[tracing::instrument(skip(self, access_token), err)]
    async fn set_pull_request_draft(
        &self,
        access_token: &str,
        owner: &str,
        repo: &str,
        number: u64,
        draft: bool,
    ) -> Result<GithubDraftOutcome, Self::Err> {
        let state: GraphqlResponse<DraftStateData> = self
            .graphql(
                access_token,
                DRAFT_STATE_QUERY,
                serde_json::json!({ "owner": owner, "repo": repo, "number": number }),
            )
            .await?;
        let pull_request = state
            .data
            .and_then(|data| data.repository)
            .and_then(|repository| repository.pull_request);
        let Some(pull_request) = pull_request else {
            let error = state.errors.into_iter().next();
            return Ok(GithubDraftOutcome::Rejected {
                rejection: error
                    .as_ref()
                    .map(GraphqlError::rejection)
                    .unwrap_or(GithubPullRequestUpdateRejection::NotFound),
                message: error
                    .map(|error| error.message)
                    .unwrap_or_else(|| "GitHub could not find the pull request.".to_string()),
            });
        };
        if pull_request.is_draft == draft {
            return Ok(GithubDraftOutcome::Changed { draft });
        }

        let mutation = if draft {
            CONVERT_TO_DRAFT_MUTATION
        } else {
            MARK_READY_MUTATION
        };
        let changed: GraphqlResponse<serde_json::Value> = self
            .graphql(
                access_token,
                mutation,
                serde_json::json!({ "id": pull_request.id }),
            )
            .await?;
        if let Some(error) = changed.errors.into_iter().next() {
            return Ok(GithubDraftOutcome::Rejected {
                rejection: error.rejection(),
                message: error.message,
            });
        }

        Ok(GithubDraftOutcome::Changed { draft })
    }

    #[tracing::instrument(skip(self, access_token), err)]
    async fn set_pull_request_state(
        &self,
        access_token: &str,
        owner: &str,
        repo: &str,
        number: u64,
        state: GithubPullRequestState,
    ) -> Result<GithubStateOutcome, Self::Err> {
        /// The request body GitHub takes, and the field of the pull request it
        /// answers with.
        #[derive(serde::Serialize, serde::Deserialize)]
        struct PullRequestState {
            state: GithubPullRequestState,
        }

        let response = self
            .client
            .patch(format!(
                "{}/repos/{owner}/{repo}/pulls/{number}",
                self.api_base_url()
            ))
            .header("Authorization", format!("Bearer {access_token}"))
            .header("Accept", "application/vnd.github+json")
            .header("User-Agent", USER_AGENT)
            .header("X-GitHub-Api-Version", "2022-11-28")
            .json(&PullRequestState { state })
            .timeout(REQUEST_TIMEOUT)
            .send()
            .await
            .map_err(transport_error)?;

        let status = response.status();
        if status.is_success() {
            let changed: PullRequestState = response.json().await.map_err(transport_error)?;
            return Ok(GithubStateOutcome::Changed {
                state: changed.state,
            });
        }

        let headers = response.headers().clone();
        let body = response_text(response).await;
        // A throttled change is a 403 too; it must not read as a refusal.
        if throttling(status, &headers, &body).is_some() {
            return Err(unexpected(
                status,
                &headers,
                body,
                "failed to change pull request state",
            ));
        }

        // The statuses GitHub documents for this endpoint, each a decision
        // about the pull request rather than a failure to reach GitHub.
        let rejection = match status {
            reqwest::StatusCode::FORBIDDEN => GithubPullRequestUpdateRejection::Forbidden,
            reqwest::StatusCode::NOT_FOUND => GithubPullRequestUpdateRejection::NotFound,
            reqwest::StatusCode::UNPROCESSABLE_ENTITY => GithubPullRequestUpdateRejection::Invalid,
            _ => {
                return Err(unexpected(
                    status,
                    &headers,
                    body,
                    "failed to change pull request state",
                ));
            }
        };
        let message = serde_json::from_str::<GithubErrorBody>(&body)
            .map(GithubErrorBody::reason)
            .unwrap_or_else(|_| "GitHub declined to change the pull request.".to_string());

        Ok(GithubStateOutcome::Rejected { rejection, message })
    }

    #[tracing::instrument(skip(self, access_token, pull_requests), fields(count = pull_requests.len()), err)]
    async fn get_pull_request_mergeability(
        &self,
        access_token: &str,
        pull_requests: &[GithubPullRequestNumber],
    ) -> Result<Vec<GithubPullRequestMergeabilityEntry>, Self::Err> {
        if pull_requests.is_empty() {
            return Ok(Vec::new());
        }

        let (query, variables) = mergeability_query(pull_requests);
        // Pull requests the user cannot see come back as null with an error
        // beside them; they are left out rather than failing the batch.
        let response: GraphqlResponse<
            std::collections::HashMap<String, Option<MergeabilityRepository>>,
        > = self
            .graphql(access_token, &query, serde_json::Value::Object(variables))
            .await?;
        let Some(mut data) = response.data else {
            let message = response
                .errors
                .into_iter()
                .next()
                .map(|error| error.message)
                .unwrap_or_else(|| "no data".to_string());
            return Err(GithubError::Internal(anyhow::anyhow!(
                "failed to read pull request mergeability: {message}"
            )));
        };

        Ok(pull_requests
            .iter()
            .enumerate()
            .filter_map(|(index, pull_request)| {
                let found = data.remove(&format!("p{index}")).flatten()?.pull_request?;
                Some(GithubPullRequestMergeabilityEntry {
                    owner: pull_request.owner.clone(),
                    repo: pull_request.repo.clone(),
                    number: pull_request.number,
                    mergeability: mergeability(found.mergeable.as_deref()),
                })
            })
            .collect())
    }
}
