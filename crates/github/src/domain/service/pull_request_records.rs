//! Storing a pull request's record for each Macro source of its installation.
//!
//! The webhook stores a record whenever GitHub sends an event about a pull
//! request; a pull request linked to a task from a coding session stores the
//! same record when it is linked. Both go through [`store_pull_request_records`].

use std::collections::HashSet;

use foreign_entity::domain::models::{ForeignEntity, SourceId};
use github_pull_requests::domain::{
    models::UpsertGithubPullRequest, ports::GithubPullRequestService,
};
use macro_user_id::user_id::MacroUserIdStr;

use crate::domain::{
    models::{EnrichedGithubPullRequest, GithubAppInstallationSource, GithubPullRequestStatus},
    ports::{GithubSyncRealtime, GithubSyncRepo},
};

/// Result of creating or refreshing one source-scoped PR foreign entity row.
#[derive(Debug, Clone)]
pub(crate) struct PullRequestForeignEntityUpsert {
    /// The installation source this foreign entity is scoped to.
    pub(crate) source: GithubAppInstallationSource,
    /// The internal source-specific foreign entity row ID.
    pub(crate) foreign_entity_id: uuid::Uuid,
    /// The previously persisted normalized PR status for this source, when known.
    pub(crate) previous_status: Option<GithubPullRequestStatus>,
    /// The newly persisted normalized PR status for this source, when known.
    pub(crate) status: Option<GithubPullRequestStatus>,
    /// Stable numeric GitHub user IDs for PR participants after metadata merge.
    pub(crate) participant_github_user_ids: Vec<String>,
}

/// Create or refresh one foreign entity record per installation source from already-enriched
/// pull request metadata, and send each saved record to the members of its source.
pub(crate) async fn store_pull_request_records<R, G, P>(
    repo: &R,
    pull_request_service: &G,
    realtime: &P,
    pull_request: EnrichedGithubPullRequest,
    stored_for_sources: &[GithubAppInstallationSource],
) -> Vec<PullRequestForeignEntityUpsert>
where
    R: GithubSyncRepo,
    G: GithubPullRequestService,
    P: GithubSyncRealtime,
{
    let mut upserts = Vec::new();
    let mut seen_sources = HashSet::new();
    for source in stored_for_sources {
        let stored_for = SourceId::new(source.source_id(), source.source_type());
        if !seen_sources.insert(stored_for.clone()) {
            continue;
        }

        let upserted = match pull_request_service
            .upsert_pull_request(UpsertGithubPullRequest {
                pull_request: pull_request.clone(),
                stored_for,
            })
            .await
        {
            Ok(upserted) => upserted,
            Err(error) => {
                tracing::error!(
                    error=?error,
                    source_id=%source.source_id(),
                    source_type=%source.source_type(),
                    "failed to store PR foreign entity"
                );
                continue;
            }
        };

        publish_pull_request(repo, realtime, source, &upserted.foreign_entity).await;

        upserts.push(PullRequestForeignEntityUpsert {
            source: source.clone(),
            foreign_entity_id: upserted.foreign_entity.id,
            previous_status: upserted.previous_status,
            status: pull_request.status,
            participant_github_user_ids: upserted.participant_github_user_ids,
        });
    }

    upserts
}

#[tracing::instrument(
    name = "github.pull_request.realtime",
    skip_all,
    fields(foreign_entity_id = %entity.id, outcome = tracing::field::Empty)
)]
async fn publish_pull_request<R: GithubSyncRepo, P: GithubSyncRealtime>(
    repo: &R,
    realtime: &P,
    source: &GithubAppInstallationSource,
    entity: &ForeignEntity,
) {
    // Unlike activity notifications, live state goes to every source member,
    // including the actor and users who are not PR participants.
    let recipients: Vec<_> = source_member_ids(repo, source).await.into_iter().collect();
    let outcome = if recipients.is_empty() {
        "no_recipients"
    } else {
        match realtime.publish_pull_request(&recipients, entity).await {
            Ok(()) => "published",
            Err(error) => {
                tracing::error!(error=?error, "failed to publish GitHub PR update");
                "error"
            }
        }
    };
    tracing::Span::current().record("outcome", outcome);
}

/// The Macro users a source stands for: a user source's user, or a team source's members.
pub(crate) async fn source_member_ids<R: GithubSyncRepo>(
    repo: &R,
    source: &GithubAppInstallationSource,
) -> HashSet<MacroUserIdStr<'static>> {
    match source {
        GithubAppInstallationSource::Team(team_id) => team_member_ids(repo, *team_id).await,
        GithubAppInstallationSource::User(user_id) => {
            match MacroUserIdStr::try_from(user_id.clone()) {
                Ok(user_id) => HashSet::from([user_id]),
                Err(error) => {
                    tracing::warn!(
                        error=?error,
                        source_id=%user_id,
                        "skipping GitHub PR notification for invalid user source"
                    );
                    HashSet::new()
                }
            }
        }
    }
}

async fn team_member_ids<R: GithubSyncRepo>(
    repo: &R,
    team_id: uuid::Uuid,
) -> HashSet<MacroUserIdStr<'static>> {
    match repo.get_team_member_ids(team_id).await {
        Ok(member_ids) => member_ids.into_iter().collect(),
        Err(error) => {
            tracing::error!(
                error=?error,
                team_id=%team_id,
                "failed to expand GitHub PR notification team recipients"
            );
            HashSet::new()
        }
    }
}
