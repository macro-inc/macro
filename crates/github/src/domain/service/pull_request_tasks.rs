//! Linking a pull request to a Macro task from outside the webhook.
//!
//! The webhook links a pull request to the tasks its text references; a coding
//! session that knows both its task and its pull request links them directly.
//! Both write the same additive `github_pr_tasks` record, so later webhook
//! events (merge, close) reach the task either way.
//!
//! The webhook also stores the pull request's record, which lets a task open
//! the pull request in Macro, but only when GitHub sends it an event. So a
//! direct link stores that record too, fetched through the App's installation
//! on the repository, when the session's owner has a claim to it and has no
//! record yet by [`WEBHOOK_GRACE`] after the link.

use std::sync::Arc;
use std::time::Duration;

use foreign_entity::domain::models::SourceId;
use macro_user_id::user_id::MacroUserIdStr;
use tokio::task::JoinHandle;
use tracing::Instrument;

use github_pull_requests::domain::ports::GithubPullRequestService;

use crate::domain::models::{
    AppJwt, EnrichedGithubPullRequest, GithubAppInstallationSource, GithubError, GithubKey,
    GithubPullRequestDetails, GithubPullRequestNumber, MacroTaskId, app_jwt,
};
use crate::domain::ports::{GithubSyncClient, GithubSyncRealtime, GithubSyncRepo};

use super::installation_tokens::{InstallationTokenConfig, user_has_claim};
use super::pull_request_records::store_pull_request_records;

#[cfg(test)]
mod test;

// A webhook that creates a pull request's first record compares it with no
// previous status and sends the "opened" notification. A record this path
// stored first would read as already open and swallow it, so a link leaves
// the webhook this long to arrive and then stores records only for sources
// that still have none.
const WEBHOOK_GRACE: Duration = Duration::from_secs(60);

/// Records pull request to task links, and the linked pull request's record.
pub struct PullRequestTaskLinkService<Repo, Client, PullRequests, Realtime> {
    records: Arc<LinkedPullRequestRecords<Repo, Client, PullRequests, Realtime>>,
}

/// What a link stores the linked pull request's record with.
struct LinkedPullRequestRecords<Repo, Client, PullRequests, Realtime> {
    config: InstallationTokenConfig,
    repo: Repo,
    client: Client,
    pull_requests: PullRequests,
    realtime: Realtime,
}

/// The App installation on a linked pull request's repository, as `owner` may use it.
enum LinkedInstallation {
    /// The App is not installed on the repository.
    NotInstalled,
    /// It is, by someone the owner has no claim to.
    NoClaim,
    /// It is, by the owner or a team they belong to.
    Claimed {
        id: u64,
        sources: Vec<GithubAppInstallationSource>,
    },
}

/// What storing a linked pull request's record came to.
enum StoreOutcome {
    Stored,
    AlreadyStored,
    NotInstalled,
    NoClaim,
    Failed,
}

impl StoreOutcome {
    fn label(&self) -> &'static str {
        match self {
            Self::Stored => "stored",
            Self::AlreadyStored => "already_stored",
            Self::NotInstalled => "not_installed",
            Self::NoClaim => "no_claim",
            Self::Failed => "failed",
        }
    }
}

impl<Repo, Client, PullRequests, Realtime>
    PullRequestTaskLinkService<Repo, Client, PullRequests, Realtime>
where
    Repo: GithubSyncRepo,
    Client: GithubSyncClient,
    PullRequests: GithubPullRequestService,
    Realtime: GithubSyncRealtime,
{
    /// Build the service over the store the webhook links through, and what
    /// the webhook stores pull request records with.
    pub fn new(
        config: InstallationTokenConfig,
        repo: Repo,
        client: Client,
        pull_requests: PullRequests,
        realtime: Realtime,
    ) -> Self {
        Self {
            records: Arc::new(LinkedPullRequestRecords {
                config,
                repo,
                client,
                pull_requests,
                realtime,
            }),
        }
    }

    /// Link `pull_request` to `task` for `owner`, the session's owner. Linking
    /// an existing pair changes nothing, and other tasks linked to the pull
    /// request stay linked. The link alone decides the result: the pull
    /// request's record is stored in the background afterwards, and that only
    /// warns when it fails.
    pub async fn link(
        &self,
        pull_request: &GithubPullRequestNumber,
        task: MacroTaskId,
        owner: &MacroUserIdStr<'static>,
    ) -> Result<(), GithubError> {
        self.link_then_store_record(pull_request, task, owner)
            .await
            .map(drop)
    }

    #[tracing::instrument(skip_all, err, fields(pull_number = pull_request.number))]
    async fn link_then_store_record(
        &self,
        pull_request: &GithubPullRequestNumber,
        task: MacroTaskId,
        owner: &MacroUserIdStr<'static>,
    ) -> Result<JoinHandle<()>, GithubError> {
        self.records
            .repo
            .upsert_task_ids(github_key(pull_request), &[task])
            .await
            .map_err(|error| GithubError::Internal(error.into()))?;

        let records = Arc::clone(&self.records);
        let pull_request = pull_request.clone();
        let owner = owner.clone();
        Ok(tokio::spawn(
            async move {
                tokio::time::sleep(WEBHOOK_GRACE).await;
                records.store_record(&pull_request, &owner).await;
            }
            .in_current_span(),
        ))
    }
}

/// What a GitHub or App failure was, without its text: a transport error's
/// text carries the request URL, and the URL names the repository's owner,
/// a person's GitHub username for a personal installation.
fn github_error_kind(error: &GithubError) -> &'static str {
    match error {
        GithubError::Internal(_) => "internal",
        GithubError::Graphql(_)
        | GithubError::Upstream(_)
        | GithubError::ReviewThreadSnapshotTooLarge
        | GithubError::ReviewThreadUnavailable => "upstream",
        GithubError::NoLinkFound
        | GithubError::ReauthenticationRequired
        | GithubError::AccountMismatch
        | GithubError::NoRefreshTokenProvided => "account_link",
        GithubError::InvalidWebhookSignature
        | GithubError::InvalidInstallationState
        | GithubError::InvalidInstallationSetupAction
        | GithubError::MissingInstallationSetupField(_)
        | GithubError::InstallationNotOwned
        | GithubError::SetupUserNotLinked => "installation_setup",
        GithubError::Forbidden | GithubError::RepositoryUnavailable => "refused",
        GithubError::PullRequestMergeRejected { .. }
        | GithubError::PullRequestUpdateRejected { .. }
        | GithubError::TooManyPullRequests => "pull_request_rejected",
    }
}

fn github_key(pull_request: &GithubPullRequestNumber) -> GithubKey {
    GithubKey::new(&pull_request.owner, &pull_request.repo, pull_request.number)
}

impl<Repo, Client, PullRequests, Realtime>
    LinkedPullRequestRecords<Repo, Client, PullRequests, Realtime>
where
    Repo: GithubSyncRepo,
    Client: GithubSyncClient,
    PullRequests: GithubPullRequestService,
    Realtime: GithubSyncRealtime,
{
    #[tracing::instrument(
        name = "github.pull_request.store_linked",
        skip_all,
        fields(
            pull_number = pull_request.number,
            installation_id = tracing::field::Empty,
            repository_id = tracing::field::Empty,
            outcome = tracing::field::Empty,
        )
    )]
    async fn store_record(
        &self,
        pull_request: &GithubPullRequestNumber,
        owner: &MacroUserIdStr<'_>,
    ) {
        let outcome = self.fetch_and_store_record(pull_request, owner).await;
        tracing::Span::current().record("outcome", outcome.label());
    }

    async fn fetch_and_store_record(
        &self,
        pull_request: &GithubPullRequestNumber,
        owner: &MacroUserIdStr<'_>,
    ) -> StoreOutcome {
        let stored_sources = match self
            .pull_requests
            .stored_sources(github_key(pull_request).as_ref())
            .await
        {
            Ok(stored_sources) => stored_sources,
            Err(error) => {
                tracing::warn!(
                    error = ?error,
                    pull_number = pull_request.number,
                    "could not tell whether a linked pull request's record exists, so it is not stored"
                );
                return StoreOutcome::Failed;
            }
        };
        match self.owner_has_record(owner, &stored_sources).await {
            Ok(true) => return StoreOutcome::AlreadyStored,
            Ok(false) => {}
            Err(error) => {
                tracing::warn!(
                    error_kind = github_error_kind(&error),
                    pull_number = pull_request.number,
                    "could not tell whether a linked pull request's record exists, so it is not stored"
                );
                return StoreOutcome::Failed;
            }
        }

        let jwt = match app_jwt(&self.config.client_id, &self.config.private_key_pem) {
            Ok(jwt) => jwt,
            Err(error) => {
                tracing::warn!(
                    error_kind = github_error_kind(&error),
                    pull_number = pull_request.number,
                    "could not sign in as the GitHub App, so a linked pull request's record is not stored"
                );
                return StoreOutcome::Failed;
            }
        };

        let (installation_id, sources) = match self.installation(&jwt, pull_request, owner).await {
            Ok(LinkedInstallation::Claimed { id, sources }) => (id, sources),
            Ok(LinkedInstallation::NotInstalled) => return StoreOutcome::NotInstalled,
            Ok(LinkedInstallation::NoClaim) => return StoreOutcome::NoClaim,
            Err(error) => {
                tracing::warn!(
                    error_kind = github_error_kind(&error),
                    pull_number = pull_request.number,
                    "could not find the GitHub App installation for a linked pull request, so its record is not stored"
                );
                return StoreOutcome::Failed;
            }
        };

        // Only sources with no record yet: rewriting a stored record would move
        // its status ahead of the webhook, which then sends no notification
        // for that change.
        let missing: Vec<_> = sources
            .into_iter()
            .filter(|source| {
                !stored_sources.contains(&SourceId::new(source.source_id(), source.source_type()))
            })
            .collect();
        if missing.is_empty() {
            return StoreOutcome::AlreadyStored;
        }

        let (details, token) = match self.details(&jwt, installation_id, pull_request).await {
            Ok(details) => details,
            Err(error) => {
                tracing::warn!(
                    error_kind = github_error_kind(&error),
                    installation_id,
                    pull_number = pull_request.number,
                    "could not fetch a linked pull request through its installation, so its record is not stored"
                );
                return StoreOutcome::Failed;
            }
        };

        let record = EnrichedGithubPullRequest::from_details(pull_request.to_reference(), details);
        tracing::Span::current().record("repository_id", record.repository_id);
        let repository_id = record.repository_id;
        let stored = store_pull_request_records(
            &self.repo,
            &self.pull_requests,
            &self.realtime,
            record,
            &missing,
        )
        .await;
        if !stored.is_empty() {
            let reference = github_pull_requests::domain::models::CodeReviewReference {
                repository: format!("{}/{}", pull_request.owner, pull_request.repo),
                number: pull_request.number,
            };
            if let Err(error) = super::pull_request_stack::sync_pull_request_stack(
                &self.pull_requests,
                &self.client,
                &token.token,
                &reference,
                repository_id,
            )
            .await
            {
                tracing::warn!(
                    error_kind = github_error_kind(&error),
                    "could not sync a linked PR stack"
                );
            }
        }
        if stored.is_empty() {
            StoreOutcome::Failed
        } else {
            StoreOutcome::Stored
        }
    }

    /// Whether a record is already stored for `owner` or one of their teams,
    /// so they can open the pull request in Macro.
    async fn owner_has_record(
        &self,
        owner: &MacroUserIdStr<'_>,
        stored_sources: &[SourceId],
    ) -> Result<bool, GithubError> {
        if stored_sources.is_empty() {
            return Ok(false);
        }
        if stored_sources.contains(&SourceId::user(owner.as_ref())) {
            return Ok(true);
        }

        let teams = self
            .repo
            .get_user_team_ids(owner.as_ref())
            .await
            .map_err(|error| {
                GithubError::Internal(anyhow::anyhow!("could not read user teams: {error:?}"))
            })?;
        Ok(teams
            .into_iter()
            .any(|team| stored_sources.contains(&SourceId::team(team))))
    }

    /// The App's installation on the pull request's repository, and whether
    /// `owner` may use it, by the rule
    /// [`InstallationTokenService`](super::InstallationTokenService) applies
    /// before it mints a token.
    async fn installation(
        &self,
        jwt: &AppJwt,
        pull_request: &GithubPullRequestNumber,
        owner: &MacroUserIdStr<'_>,
    ) -> Result<LinkedInstallation, GithubError> {
        let Some(id) = self
            .client
            .get_repository_installation(jwt, &pull_request.owner, &pull_request.repo)
            .await?
        else {
            return Ok(LinkedInstallation::NotInstalled);
        };
        tracing::Span::current().record("installation_id", id);

        let sources = self
            .repo
            .get_installation_sources(&id.to_string())
            .await
            .map_err(|error| {
                GithubError::Internal(anyhow::anyhow!(
                    "could not read installation sources: {error:?}"
                ))
            })?;

        if !user_has_claim(&self.repo, owner, &sources).await? {
            return Ok(LinkedInstallation::NoClaim);
        }

        Ok(LinkedInstallation::Claimed { id, sources })
    }

    /// The pull request as GitHub has it, read with the installation token
    /// the webhook reads it with, so the record holds the same checks and
    /// comments. The token never leaves this call.
    async fn details(
        &self,
        jwt: &AppJwt,
        installation_id: u64,
        pull_request: &GithubPullRequestNumber,
    ) -> Result<
        (
            GithubPullRequestDetails,
            crate::domain::models::GithubInstallationAccessToken,
        ),
        GithubError,
    > {
        let token = self
            .client
            .generate_installation_access_token(jwt, installation_id)
            .await?;
        let details = self
            .client
            .get_pull_request_details(
                &token.token,
                &pull_request.owner,
                &pull_request.repo,
                pull_request.number,
            )
            .await?;
        Ok((details, token))
    }
}
