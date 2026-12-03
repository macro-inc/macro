//! GitHub GraphQL reads and native automatic merge mutations.

use super::*;
use crate::domain::models::{
    GithubAutoMerge, GithubMergeOptionsSnapshot, GithubMergeQueue, GithubMergeQueueEntry,
    GithubPullRequestMergeOptions,
};
use crate::domain::ports::GithubAutoMergeOperation;

const OPTIONS_QUERY: &str = "query($owner: String!, $repo: String!, $number: Int!) { \
    repository(owner: $owner, name: $repo) { \
      mergeCommitAllowed squashMergeAllowed rebaseMergeAllowed autoMergeAllowed viewerDefaultMergeMethod \
      pullRequest(number: $number) { id headRefOid stack { id } isMergeQueueEnabled \
        viewerCanEnableAutoMerge viewerCanDisableAutoMerge \
        autoMergeRequest { mergeMethod enabledBy { login } } \
        mergeQueue { configuration { mergeMethod } } \
        mergeQueueEntry { id enqueuedBy: enqueuer { login } } } } }";
const SETTINGS_QUERY: &str = "query($owner: String!, $repo: String!) { \
    repository(owner: $owner, name: $repo) { \
      mergeCommitAllowed squashMergeAllowed rebaseMergeAllowed viewerDefaultMergeMethod } }";

#[derive(serde::Deserialize)]
struct OptionsData {
    repository: Option<OptionsRepository>,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct OptionsRepository {
    merge_commit_allowed: bool,
    squash_merge_allowed: bool,
    rebase_merge_allowed: bool,
    #[serde(default)]
    auto_merge_allowed: bool,
    viewer_default_merge_method: Option<String>,
    pull_request: Option<OptionsPullRequest>,
}

impl OptionsRepository {
    fn settings(&self) -> GithubRepositoryMergeSettings {
        GithubRepositoryMergeSettings {
            allow_merge_commit: self.merge_commit_allowed,
            allow_squash_merge: self.squash_merge_allowed,
            allow_rebase_merge: self.rebase_merge_allowed,
            viewer_default_merge_method: self
                .viewer_default_merge_method
                .as_deref()
                .and_then(method),
        }
    }
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct OptionsPullRequest {
    id: String,
    head_ref_oid: Option<String>,
    stack: Option<serde::de::IgnoredAny>,
    is_merge_queue_enabled: bool,
    viewer_can_enable_auto_merge: bool,
    viewer_can_disable_auto_merge: bool,
    auto_merge_request: Option<AutoMergeRequest>,
    merge_queue: Option<Queue>,
    merge_queue_entry: Option<QueueEntry>,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct AutoMergeRequest {
    merge_method: String,
    enabled_by: Option<Login>,
}

#[derive(serde::Deserialize)]
struct Login {
    login: String,
}

#[derive(serde::Deserialize)]
struct Queue {
    configuration: Option<QueueConfiguration>,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct QueueConfiguration {
    merge_method: Option<String>,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct QueueEntry {
    id: String,
    enqueued_by: Option<Login>,
}

fn method(value: &str) -> Option<GithubMergeMethod> {
    match value {
        "MERGE" => Some(GithubMergeMethod::Merge),
        "SQUASH" => Some(GithubMergeMethod::Squash),
        "REBASE" => Some(GithubMergeMethod::Rebase),
        _ => None,
    }
}

fn refusal(errors: Vec<GraphqlError>) -> GithubError {
    if errors
        .iter()
        .any(|error| error.kind.as_deref() == Some("RATE_LIMITED"))
    {
        return upstream(UpstreamFailure::RateLimited { retry_after: None });
    }
    let error = errors.into_iter().next();
    let rejection = error
        .as_ref()
        .map(|error| match error.kind.as_deref() {
            Some("NOT_FOUND") => GithubMergeRejection::NotFound,
            Some("FORBIDDEN") => GithubMergeRejection::Forbidden,
            _ => GithubMergeRejection::Invalid,
        })
        .unwrap_or(GithubMergeRejection::NotFound);
    GithubError::PullRequestMergeRejected {
        rejection,
        message: error
            .map(|error| error.message)
            .unwrap_or_else(|| "GitHub could not find the pull request.".into()),
    }
}

impl GithubOauthImpl {
    pub(super) async fn read_repository_merge_settings(
        &self,
        token: &str,
        owner: &str,
        repo: &str,
    ) -> Result<GithubRepositoryMergeSettings, GithubError> {
        let response: GraphqlResponse<OptionsData> = self
            .graphql(
                token,
                SETTINGS_QUERY,
                serde_json::json!({ "owner": owner, "repo": repo }),
            )
            .await?;
        if !response.errors.is_empty() {
            return Err(refusal(response.errors));
        }
        response
            .data
            .and_then(|data| data.repository)
            .map(|repo| repo.settings())
            .ok_or_else(|| refusal(response.errors))
    }

    pub(super) async fn read_pull_request_merge_options(
        &self,
        token: &str,
        owner: &str,
        repo: &str,
        number: u64,
    ) -> Result<GithubMergeOptionsSnapshot, GithubError> {
        let response: GraphqlResponse<OptionsData> = self
            .graphql(
                token,
                OPTIONS_QUERY,
                serde_json::json!({ "owner": owner, "repo": repo, "number": number }),
            )
            .await?;
        if !response.errors.is_empty() {
            return Err(refusal(response.errors));
        }
        let repository = response
            .data
            .and_then(|data| data.repository)
            .ok_or_else(|| refusal(Vec::new()))?;
        let settings = repository.settings();
        let pull_request = repository.pull_request.ok_or_else(|| refusal(Vec::new()))?;
        let allowed_merge_methods = [
            GithubMergeMethod::Merge,
            GithubMergeMethod::Squash,
            GithubMergeMethod::Rebase,
        ]
        .into_iter()
        .filter(|method| settings.allows(*method))
        .collect();
        let auto_merge = pull_request
            .auto_merge_request
            .map(|request| {
                method(&request.merge_method)
                    .map(|merge_method| GithubAutoMerge {
                        merge_method,
                        enabled_by_login: request.enabled_by.map(|user| user.login),
                    })
                    .ok_or_else(|| {
                        GithubError::Internal(anyhow::anyhow!(
                            "unsupported GitHub auto-merge method"
                        ))
                    })
            })
            .transpose()?;
        let merge_method = pull_request
            .merge_queue
            .and_then(|queue| queue.configuration)
            .and_then(|config| config.merge_method)
            .as_deref()
            .and_then(method);
        let entry = pull_request
            .merge_queue_entry
            .map(|entry| GithubMergeQueueEntry {
                id: entry.id,
                enqueued_by_login: entry.enqueued_by.map(|user| user.login),
            });
        Ok(GithubMergeOptionsSnapshot {
            options: GithubPullRequestMergeOptions {
                native_stack: pull_request.stack.is_some(),
                allowed_merge_methods,
                default_merge_method: settings.default_method(),
                auto_merge_allowed: repository.auto_merge_allowed,
                auto_merge,
                merge_queue: GithubMergeQueue {
                    required: pull_request.is_merge_queue_enabled,
                    merge_method,
                    entry,
                },
                viewer_can_enable_auto_merge: pull_request.viewer_can_enable_auto_merge,
                viewer_can_disable_auto_merge: pull_request.viewer_can_disable_auto_merge,
                merge_request: None,
            },
            pull_request_id: pull_request.id,
            head_oid: pull_request.head_ref_oid,
        })
    }

    pub(super) async fn mutate_pull_request_auto_merge(
        &self,
        token: &str,
        pull_request_id: &str,
        head_oid: Option<String>,
        operation: GithubAutoMergeOperation,
        merge_method: Option<GithubMergeMethod>,
        include_stack: bool,
    ) -> Result<(), GithubError> {
        let (query, input) = match operation {
            GithubAutoMergeOperation::Enable => (
                "mutation($input: EnablePullRequestAutoMergeInput!) { enablePullRequestAutoMerge(input: $input) { clientMutationId } }",
                serde_json::json!({ "pullRequestId": pull_request_id,
                    "mergeMethod": merge_method.ok_or_else(|| refusal(Vec::new()))?.as_str().to_uppercase(),
                    "includeStack": include_stack }),
            ),
            GithubAutoMergeOperation::Disable => (
                "mutation($input: DisablePullRequestAutoMergeInput!) { disablePullRequestAutoMerge(input: $input) { clientMutationId } }",
                serde_json::json!({ "pullRequestId": pull_request_id, "includeStack": include_stack }),
            ),
            GithubAutoMergeOperation::Enqueue => (
                "mutation($input: EnqueuePullRequestInput!) { enqueuePullRequest(input: $input) { clientMutationId } }",
                serde_json::json!({ "pullRequestId": pull_request_id }),
            ),
            GithubAutoMergeOperation::Dequeue => (
                "mutation($input: DequeuePullRequestInput!) { dequeuePullRequest(input: $input) { clientMutationId } }",
                serde_json::json!({ "id": pull_request_id }),
            ),
        };
        let mut input = input;
        if matches!(
            operation,
            GithubAutoMergeOperation::Enable | GithubAutoMergeOperation::Enqueue
        ) && let Some(head_oid) = head_oid
        {
            input["expectedHeadOid"] = head_oid.into();
        }
        let response: GraphqlResponse<serde_json::Value> = self
            .graphql(token, query, serde_json::json!({ "input": input }))
            .await?;
        if !response.errors.is_empty() {
            return Err(refusal(response.errors));
        }
        if response.data.is_none() {
            return Err(refusal(Vec::new()));
        }
        Ok(())
    }
}
