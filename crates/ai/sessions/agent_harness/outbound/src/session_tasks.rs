//! A session's task, as the `documents` and `github` crates know it.
//!
//! Whether the owner may view a task, whether a document is a task, and which pull requests
//! a task has belong to the `documents` crate; how a pull request is linked to a task, and
//! which reference the webhook recognizes, belong to the `github` crate. These adapters only
//! translate between those services and the session's ports.

use std::sync::Arc;

use documents_core::ports::DocumentService;
use entity_access_core::ports::EntityAccessService;
use github_core::service::PullRequestTaskLinkService;
use github_pull_requests_core::ports::GithubPullRequestService;
use macro_user_id::user_id::MacroUserIdStr;
use {documents_core::models::DocumentError, documents_core::models::GithubPullRequest};
use {
    entity_access_core::models::AccessError, entity_access_core::models::EntityType,
    entity_access_core::models::ViewAccessLevel,
};
use {
    github_core::models::GithubPullRequestNumber, github_core::models::MacroTaskId,
    github_core::models::TeamTaskReference, github_core::models::pull_request_task_reference,
};
use {
    github_core::ports::GithubSyncClient, github_core::ports::GithubSyncRealtime,
    github_core::ports::GithubSyncRepo,
};

use {
    agent_session_core::session_task::PullRequestState,
    agent_session_core::session_task::SessionTaskError,
    agent_session_core::session_task::TaskDirectory,
    agent_session_core::session_task::TaskDocumentId, agent_session_core::session_task::TaskFacts,
    agent_session_core::session_task::TaskPullRequest,
    agent_session_core::session_task::TaskPullRequestLinker,
};

#[cfg(test)]
mod test;

/// [`TaskDirectory`] over the documents service, checked with entity access.
pub struct DocumentTaskDirectory<Documents, Access> {
    documents: Arc<Documents>,
    access: Arc<Access>,
}

impl<Documents, Access> DocumentTaskDirectory<Documents, Access> {
    /// Read tasks through `documents` after `access` grants the viewer a view receipt.
    pub fn new(documents: Arc<Documents>, access: Arc<Access>) -> Self {
        Self { documents, access }
    }
}

impl<Documents, Access> DocumentTaskDirectory<Documents, Access>
where
    Documents: DocumentService,
    Access: EntityAccessService,
{
    async fn view(
        &self,
        viewer: &MacroUserIdStr<'static>,
        task: &TaskDocumentId,
    ) -> Result<
        (
            entity_access_core::models::EntityAccessReceipt<ViewAccessLevel>,
            shared_types::document::DocumentBasic,
        ),
        SessionTaskError,
    > {
        let receipt = self
            .access
            .generate_entity_access_receipt::<ViewAccessLevel>(
                viewer,
                None,
                task.as_str(),
                EntityType::Document,
            )
            .await
            .map_err(access_error)?;
        let document = self
            .documents
            .internal_get_basic_document(task.as_str())
            .await
            .map_err(document_error)?;
        Ok((receipt, document))
    }
}

impl<Documents, Access> TaskDirectory for DocumentTaskDirectory<Documents, Access>
where
    Documents: DocumentService,
    Access: EntityAccessService,
{
    async fn task(
        &self,
        viewer: &MacroUserIdStr<'static>,
        task: &TaskDocumentId,
    ) -> Result<TaskFacts, SessionTaskError> {
        let (receipt, document) = self.view(viewer, task).await?;
        let identity = self
            .documents
            .get_task_identity(receipt, &document)
            .await
            .map_err(document_error)?;
        let short = MacroTaskId::from_short_uuid(&identity.short_id).ok_or_else(|| {
            SessionTaskError::Unavailable(rootcause::report!(
                "task short id {} is not a short uuid",
                identity.short_id
            ))
        })?;
        let team = identity
            .team_task
            .and_then(|team| TeamTaskReference::new(&team.team_slug, team.task_num));
        Ok(TaskFacts {
            id: task.clone(),
            title: identity.title,
            reference: pull_request_task_reference(&short, team.as_ref()),
            short_id: identity.short_id,
        })
    }

    async fn pull_requests(
        &self,
        viewer: &MacroUserIdStr<'static>,
        task: &TaskDocumentId,
    ) -> Result<Vec<TaskPullRequest>, SessionTaskError> {
        let (receipt, document) = self.view(viewer, task).await?;
        let response = self
            .documents
            .get_task_github_pull_requests(receipt, &document)
            .await
            .map_err(document_error)?;
        Ok(response
            .pull_requests
            .into_iter()
            .map(task_pull_request)
            .collect())
    }
}

/// A task's pull request as the session tools show it.
fn task_pull_request(pull_request: GithubPullRequest) -> TaskPullRequest {
    let state = pull_request
        .status
        .as_deref()
        .and_then(|status| match status {
            "open" => Some(PullRequestState::Open),
            "closed" => Some(PullRequestState::Closed),
            "merged" => Some(PullRequestState::Merged),
            unknown => {
                tracing::warn!(status = unknown, github_key = %pull_request.github_key, "unknown pull request status");
                None
            }
        });
    TaskPullRequest {
        url: pull_request.url,
        title: pull_request.name,
        state,
    }
}

/// A hidden task and a missing one are the same answer.
fn access_error(error: AccessError) -> SessionTaskError {
    match error {
        AccessError::Unauthorized
        | AccessError::UnauthorizedWithMessage(_)
        | AccessError::NotFound(_) => SessionTaskError::TaskNotFound,
        AccessError::BadRequest(_) => SessionTaskError::InvalidTaskReference,
        AccessError::Unavailable(report) | AccessError::Internal(report) => {
            SessionTaskError::Unavailable(report)
        }
    }
}

fn document_error(error: DocumentError) -> SessionTaskError {
    match error {
        DocumentError::NotFound(_) | DocumentError::Unauthorized | DocumentError::Gone => {
            SessionTaskError::TaskNotFound
        }
        // The documents service refuses task operations on other documents as a bad request.
        DocumentError::BadRequest(_) => SessionTaskError::NotATask,
        other => SessionTaskError::Unavailable(rootcause::report!("{other}")),
    }
}

/// [`TaskPullRequestLinker`] over the `github` crate's link service.
pub struct GithubTaskPullRequestLinker<Repo, Client, PullRequests, Realtime> {
    links: PullRequestTaskLinkService<Repo, Client, PullRequests, Realtime>,
}

impl<Repo, Client, PullRequests, Realtime>
    GithubTaskPullRequestLinker<Repo, Client, PullRequests, Realtime>
{
    /// Wrap the `github` crate's link service.
    pub fn new(links: PullRequestTaskLinkService<Repo, Client, PullRequests, Realtime>) -> Self {
        Self { links }
    }
}

impl<Repo, Client, PullRequests, Realtime> TaskPullRequestLinker
    for GithubTaskPullRequestLinker<Repo, Client, PullRequests, Realtime>
where
    Repo: GithubSyncRepo,
    Client: GithubSyncClient,
    PullRequests: GithubPullRequestService,
    Realtime: GithubSyncRealtime,
{
    async fn link(
        &self,
        github_key: &str,
        task: &TaskFacts,
        owner: &MacroUserIdStr<'static>,
    ) -> Result<(), SessionTaskError> {
        let malformed = || {
            SessionTaskError::Unavailable(rootcause::report!(
                "not an owner/repo/pull/number key: {github_key}"
            ))
        };
        let Some((repository_owner, repo, number)) =
            github_key
                .split_once('/')
                .and_then(|(repository_owner, rest)| {
                    rest.split_once("/pull/")
                        .map(|(repo, number)| (repository_owner, repo, number))
                })
        else {
            return Err(malformed());
        };
        let number: u64 = number.parse().map_err(|_| malformed())?;
        let short = MacroTaskId::from_short_uuid(&task.short_id).ok_or_else(|| {
            SessionTaskError::Unavailable(rootcause::report!(
                "task short id {} is not a short uuid",
                task.short_id
            ))
        })?;
        let pull_request = GithubPullRequestNumber {
            owner: repository_owner.to_string(),
            repo: repo.to_string(),
            number,
        };
        self.links
            .link(&pull_request, short, owner)
            .await
            .map_err(|error| SessionTaskError::Unavailable(rootcause::report!("{error}")))
    }
}
