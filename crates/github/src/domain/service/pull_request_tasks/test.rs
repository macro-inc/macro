use super::*;
use crate::domain::models::{
    GithubAuthenticatedUser, GithubInstallationAccessToken, GithubPullRequestStatus,
    GithubSetupAccessToken, GithubUserInstallation, ResolvedTeamTaskReference, TeamTaskReference,
};
use entity_access::domain::models::{EntityAccessReceipt, ViewAccessLevel};
use foreign_entity::domain::models::{ForeignEntity, SourceId};
use github_pull_requests::domain::models::{
    GithubPullRequestError, StoredGithubPullRequest, UpsertGithubPullRequest,
    UpsertedGithubPullRequest,
};
use std::collections::HashMap;
use std::sync::Mutex;

/// SAFETY: test-only key, the one the installation token tests sign with.
const TEST_PEM: &str = include_str!("../installation_tokens/test_key.pem");

const INSTALLATION: u64 = 42;
const REPOSITORY_ID: u64 = 99;

fn owner() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from_email("owner@example.com").expect("a valid user id")
}

fn teammate() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from_email("teammate@example.com").expect("a valid user id")
}

fn team() -> uuid::Uuid {
    uuid::Uuid::parse_str("dddddddd-dddd-dddd-dddd-dddddddddddd").unwrap()
}

fn task() -> MacroTaskId {
    MacroTaskId::from_short_uuid("2BuyvtY3ae").unwrap()
}

fn pull_request() -> GithubPullRequestNumber {
    GithubPullRequestNumber {
        owner: "acme".to_string(),
        repo: "widgets".to_string(),
        number: 7,
    }
}

fn details() -> GithubPullRequestDetails {
    serde_json::from_value(serde_json::json!({
        "title": "Ship the widget",
        "state": "open",
        "repository_id": REPOSITORY_ID,
        "merged_at": null,
        "additions": 37,
        "deletions": 31,
        "author_login": "acme-bot[bot]",
    }))
    .unwrap()
}

/// Records links and answers the installation and team lookups.
struct FakeRepo {
    sources: Vec<GithubAppInstallationSource>,
    owner_teams: Vec<uuid::Uuid>,
    fail_link: bool,
    links: Mutex<Vec<(String, Vec<MacroTaskId>)>>,
}

impl FakeRepo {
    fn new(sources: Vec<GithubAppInstallationSource>, owner_teams: Vec<uuid::Uuid>) -> Self {
        Self {
            sources,
            owner_teams,
            fail_link: false,
            links: Mutex::default(),
        }
    }

    fn links(&self) -> Vec<(String, Vec<MacroTaskId>)> {
        self.links.lock().unwrap().clone()
    }
}

impl GithubSyncRepo for FakeRepo {
    async fn request_review_thread_refreshes(
        &self,
        _: &[crate::domain::models::ReviewThreadRefreshRequest],
    ) -> Result<(), Self::Err> {
        unreachable!("no thread refresh in this fixture")
    }

    async fn request_review_thread_refresh(
        &self,
        _: &crate::domain::models::ReviewThreadRefreshRequest,
    ) -> Result<(), Self::Err> {
        unreachable!("no thread refresh in this fixture")
    }
    async fn claim_review_thread_refreshes(
        &self,
        _: u32,
    ) -> Result<Vec<crate::domain::models::ClaimedReviewThreadRefresh>, Self::Err> {
        unreachable!("no thread refresh in this fixture")
    }
    async fn review_thread_refresh_lease_valid(
        &self,
        _: &crate::domain::models::ClaimedReviewThreadRefresh,
    ) -> Result<bool, Self::Err> {
        unreachable!("no thread refresh in this fixture")
    }
    async fn finish_review_thread_refresh(
        &self,
        _: &crate::domain::models::ClaimedReviewThreadRefresh,
        _: Option<crate::domain::models::ReviewThreadRetry>,
    ) -> Result<(), Self::Err> {
        unreachable!("no thread refresh in this fixture")
    }

    type Err = anyhow::Error;

    async fn upsert_task_ids(
        &self,
        github_key: GithubKey,
        task_ids: &[MacroTaskId],
    ) -> Result<(), Self::Err> {
        if self.fail_link {
            anyhow::bail!("database unavailable");
        }
        self.links
            .lock()
            .unwrap()
            .push((github_key.as_ref().to_string(), task_ids.to_vec()));
        Ok(())
    }

    async fn get_installation_sources(
        &self,
        installation_id: &str,
    ) -> Result<Vec<GithubAppInstallationSource>, Self::Err> {
        assert_eq!(installation_id, INSTALLATION.to_string());
        Ok(self.sources.clone())
    }

    async fn get_user_team_ids(&self, macro_id: &str) -> Result<Vec<uuid::Uuid>, Self::Err> {
        assert_eq!(macro_id, owner().as_ref());
        Ok(self.owner_teams.clone())
    }

    async fn get_team_member_ids(
        &self,
        team_id: uuid::Uuid,
    ) -> Result<Vec<MacroUserIdStr<'static>>, Self::Err> {
        assert_eq!(team_id, team());
        Ok(vec![owner(), teammate()])
    }

    async fn get_task_ids(&self, _github_key: GithubKey) -> Result<Vec<MacroTaskId>, Self::Err> {
        unimplemented!("linking does not read tasks")
    }

    async fn filter_duplicate_tasks(
        &self,
        _github_key: GithubKey,
        _task_ids: &[MacroTaskId],
    ) -> Result<Vec<MacroTaskId>, Self::Err> {
        unimplemented!("linking does not filter tasks")
    }

    async fn resolve_team_task_references(
        &self,
        _installation_id: &str,
        _references: &[TeamTaskReference],
    ) -> Result<Vec<ResolvedTeamTaskReference>, Self::Err> {
        unimplemented!("linking does not resolve task references")
    }

    async fn get_macro_ids_by_github_user_ids(
        &self,
        _github_user_ids: &[String],
    ) -> Result<HashMap<String, Vec<String>>, Self::Err> {
        unimplemented!("linking does not map github users")
    }

    async fn get_macro_ids_by_github_logins(
        &self,
        _github_logins: &[String],
    ) -> Result<HashMap<String, Vec<String>>, Self::Err> {
        unimplemented!("linking does not map github logins")
    }

    async fn get_installation_ids_for_sources(
        &self,
        _macro_id: &str,
        _team_ids: &[uuid::Uuid],
    ) -> Result<Vec<String>, Self::Err> {
        unimplemented!("linking starts from a repository, not from a user")
    }

    async fn upsert_installation_sources(
        &self,
        _installation_id: &str,
        _sources: &[GithubAppInstallationSource],
    ) -> Result<(), Self::Err> {
        unimplemented!("linking does not change installations")
    }

    async fn delete_installation_sources(&self, _installation_id: &str) -> Result<(), Self::Err> {
        unimplemented!("linking does not change installations")
    }

    async fn upsert_installation_request(
        &self,
        _github_user_id: &str,
        _source: &GithubAppInstallationSource,
    ) -> Result<(), Self::Err> {
        unimplemented!("linking does not change installation requests")
    }

    async fn get_installation_request(
        &self,
        _github_user_id: &str,
    ) -> Result<Option<GithubAppInstallationSource>, Self::Err> {
        unimplemented!("linking does not read installation requests")
    }

    async fn delete_installation_request(&self, _github_user_id: &str) -> Result<(), Self::Err> {
        unimplemented!("linking does not change installation requests")
    }
}

/// Answers the repository's installation and the pull request, and records
/// the installations it mints tokens for.
struct FakeClient {
    installation: Option<u64>,
    details: Result<GithubPullRequestDetails, ()>,
    minted: Mutex<Vec<u64>>,
}

impl FakeClient {
    fn installed() -> Self {
        Self {
            installation: Some(INSTALLATION),
            details: Ok(details()),
            minted: Mutex::default(),
        }
    }

    fn minted(&self) -> Vec<u64> {
        self.minted.lock().unwrap().clone()
    }
}

impl GithubSyncClient for FakeClient {
    async fn get_pull_request_review_threads(
        &self,
        _: &str,
        _: &str,
        _: &str,
        _: u64,
    ) -> Result<crate::domain::models::GithubPullRequestReviewThreads, GithubError> {
        unreachable!("this fixture does not reconcile review threads")
    }

    async fn get_pull_request_stack(
        &self,
        _access_token: &str,
        _review: &github_pull_requests::domain::models::CodeReviewReference,
    ) -> Result<Option<github_pull_requests::domain::models::CodeReviewStack>, GithubError> {
        Ok(None)
    }

    async fn get_repository_installation(
        &self,
        _jwt: &AppJwt,
        owner: &str,
        repository: &str,
    ) -> Result<Option<u64>, GithubError> {
        assert_eq!((owner, repository), ("acme", "widgets"));
        Ok(self.installation)
    }

    async fn generate_installation_access_token(
        &self,
        _jwt: &AppJwt,
        installation_id: u64,
    ) -> Result<GithubInstallationAccessToken, GithubError> {
        self.minted.lock().unwrap().push(installation_id);
        Ok(GithubInstallationAccessToken {
            token: "ghs-installation".to_owned(),
            expires_at: "2099-01-01T00:00:00Z".to_owned(),
        })
    }

    async fn get_pull_request_details(
        &self,
        access_token: &str,
        owner: &str,
        repo: &str,
        number: u64,
    ) -> Result<GithubPullRequestDetails, GithubError> {
        assert_eq!(access_token, "ghs-installation");
        assert_eq!((owner, repo, number), ("acme", "widgets", 7));
        self.details
            .clone()
            .map_err(|()| GithubError::Internal(anyhow::anyhow!("GitHub unavailable")))
    }

    async fn exchange_setup_code(
        &self,
        _client_id: &str,
        _client_secret: &str,
        _code: &str,
    ) -> Result<GithubSetupAccessToken, GithubError> {
        unimplemented!("linking does not exchange setup codes")
    }

    async fn list_user_installations(
        &self,
        _access_token: &str,
    ) -> Result<Vec<GithubUserInstallation>, GithubError> {
        unimplemented!("ownership comes from our own records, not from GitHub")
    }

    async fn get_authenticated_user(
        &self,
        _access_token: &str,
    ) -> Result<GithubAuthenticatedUser, GithubError> {
        unimplemented!("linking does not need a github user")
    }

    async fn generate_scoped_installation_access_token(
        &self,
        _jwt: &AppJwt,
        _installation_id: u64,
        _repository: &str,
        _permissions: &[(&str, &str)],
    ) -> Result<GithubInstallationAccessToken, GithubError> {
        unimplemented!("linking reads with the webhook's installation token")
    }

    async fn create_pr_comment(
        &self,
        _access_token: &str,
        _owner: &str,
        _repo: &str,
        _pull_number: u64,
        _body: &str,
    ) -> Result<(), GithubError> {
        unimplemented!("linking does not comment")
    }

    async fn list_open_pull_requests(
        &self,
        _access_token: &str,
    ) -> Result<Vec<EnrichedGithubPullRequest>, GithubError> {
        unimplemented!("linking reads one pull request")
    }

    async fn list_repository_branches(
        &self,
        _access_token: &str,
        _owner: &str,
        _repository: &str,
    ) -> Result<Vec<String>, GithubError> {
        unimplemented!("linking does not list branches")
    }
}

/// Records every record it is asked to store.
#[derive(Default)]
struct FakePullRequests {
    stored: Vec<SourceId>,
    upserts: Mutex<Vec<UpsertGithubPullRequest>>,
}

impl FakePullRequests {
    fn upserts(&self) -> Vec<UpsertGithubPullRequest> {
        self.upserts.lock().unwrap().clone()
    }
}

impl GithubPullRequestService for FakePullRequests {
    async fn lock_review_thread_sync(
        &self,
        _: i64,
        _: i64,
    ) -> Result<Box<dyn Send>, github_pull_requests::domain::models::GithubPullRequestError> {
        unreachable!("no thread refresh in this fixture")
    }
    async fn update_review_threads(
        &self,
        _: i64,
        _: i64,
        _: i64,
        _: &[github_pull_requests::domain::models::GithubPullRequestReviewThread],
        _: &[github_pull_requests::domain::models::GithubPullRequestComment],
        _: chrono::DateTime<chrono::Utc>,
    ) -> Result<bool, github_pull_requests::domain::models::GithubPullRequestError> {
        unreachable!("no thread refresh in this fixture")
    }

    async fn lock_stack_sync(
        &self,
        _repository: &str,
    ) -> Result<Box<dyn Send>, GithubPullRequestError> {
        Ok(Box::new(()))
    }

    async fn stored_stack(
        &self,
        _key: &str,
    ) -> Result<Option<github_pull_requests::domain::models::CodeReviewStack>, GithubPullRequestError>
    {
        Ok(None)
    }

    async fn stored_stacks(
        &self,
        _repository_id: i64,
        _keys: &[String],
    ) -> Result<
        std::collections::BTreeMap<
            String,
            Option<github_pull_requests::domain::models::CodeReviewStack>,
        >,
        GithubPullRequestError,
    > {
        Ok(Default::default())
    }

    async fn update_stacks(
        &self,
        _repository_id: i64,
        _updates: &[github_pull_requests::domain::models::GithubPullRequestStackUpdate],
    ) -> Result<(), GithubPullRequestError> {
        Ok(())
    }
    async fn upsert_pull_request(
        &self,
        upsert: UpsertGithubPullRequest,
    ) -> Result<UpsertedGithubPullRequest, GithubPullRequestError> {
        let foreign_entity = ForeignEntity {
            id: macro_uuid::generate_uuid_v7(),
            foreign_entity_id: upsert.pull_request.github_key.clone(),
            foreign_entity_source: "github_pull_request".to_string(),
            metadata: serde_json::to_value(&upsert.pull_request).unwrap(),
            stored_for_id: upsert.stored_for.id.clone(),
            stored_for_auth_entity: upsert.stored_for.auth_entity.clone(),
            created_at: chrono::Utc::now(),
            updated_at: chrono::Utc::now(),
        };
        self.upserts.lock().unwrap().push(upsert);
        Ok(UpsertedGithubPullRequest {
            foreign_entity,
            previous_status: None,
            participant_github_user_ids: Vec::new(),
        })
    }

    async fn refresh_pull_request(
        &self,
        _pull_request: &EnrichedGithubPullRequest,
    ) -> Result<Vec<ForeignEntity>, GithubPullRequestError> {
        unimplemented!("linking stores records, it does not only refresh them")
    }

    async fn stored_sources(
        &self,
        github_key: &str,
    ) -> Result<Vec<SourceId>, GithubPullRequestError> {
        assert_eq!(github_key, "acme/widgets/pull/7");
        Ok(self.stored.clone())
    }

    async fn get_pull_request(
        &self,
        _receipt: EntityAccessReceipt<ViewAccessLevel>,
    ) -> Result<StoredGithubPullRequest, GithubPullRequestError> {
        unimplemented!("linking does not read records")
    }
}

/// Records who each saved record was sent to.
#[derive(Default)]
struct FakeRealtime {
    sent: Mutex<Vec<(Vec<MacroUserIdStr<'static>>, ForeignEntity)>>,
}

impl GithubSyncRealtime for FakeRealtime {
    async fn publish_pull_request(
        &self,
        recipients: &[MacroUserIdStr<'static>],
        entity: &ForeignEntity,
    ) -> Result<(), GithubError> {
        self.sent
            .lock()
            .unwrap()
            .push((recipients.to_vec(), entity.clone()));
        Ok(())
    }
}

type TestService = PullRequestTaskLinkService<FakeRepo, FakeClient, FakePullRequests, FakeRealtime>;

fn service(repo: FakeRepo, client: FakeClient) -> TestService {
    service_with(repo, client, FakePullRequests::default())
}

fn service_with(
    repo: FakeRepo,
    client: FakeClient,
    pull_requests: FakePullRequests,
) -> TestService {
    PullRequestTaskLinkService::new(
        InstallationTokenConfig {
            client_id: "Iv1.testclient".to_owned(),
            private_key_pem: TEST_PEM.to_owned(),
        },
        repo,
        client,
        pull_requests,
        FakeRealtime::default(),
    )
}

#[tokio::test(start_paused = true)]
async fn a_link_stores_the_record_after_the_webhook_grace() {
    let service = service(
        FakeRepo::new(
            vec![GithubAppInstallationSource::Team(team())],
            vec![team()],
        ),
        FakeClient::installed(),
    );

    let started = tokio::time::Instant::now();
    service
        .link_then_store_record(&pull_request(), task(), &owner())
        .await
        .unwrap()
        .await
        .unwrap();

    assert!(started.elapsed() >= WEBHOOK_GRACE);
    let records = &service.records;
    assert_eq!(
        records.repo.links(),
        vec![("acme/widgets/pull/7".to_string(), vec![task()])]
    );
    assert_eq!(records.client.minted(), vec![INSTALLATION]);

    let upserts = records.pull_requests.upserts();
    assert_eq!(upserts.len(), 1);
    assert_eq!(upserts[0].stored_for.id, team().to_string());
    assert_eq!(upserts[0].stored_for.auth_entity, "team");
    let stored = &upserts[0].pull_request;
    assert_eq!(stored.github_key, "acme/widgets/pull/7");
    assert_eq!(stored.display_name, "acme/widgets#7");
    assert_eq!(stored.url, "https://github.com/acme/widgets/pull/7");
    assert_eq!(stored.repository_id, Some(REPOSITORY_ID));
    assert_eq!(stored.name.as_deref(), Some("Ship the widget"));
    assert_eq!(stored.status, Some(GithubPullRequestStatus::Open));
    assert_eq!((stored.additions, stored.deletions), (Some(37), Some(31)));

    let sent = records.realtime.sent.lock().unwrap();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].0.len(), 2);
    assert_eq!(sent[0].1.foreign_entity_id, "acme/widgets/pull/7");
}

#[tokio::test]
async fn stores_the_record_for_every_source_of_an_installation_the_owner_made() {
    let service = service(
        FakeRepo::new(
            vec![
                GithubAppInstallationSource::User(owner().to_string()),
                GithubAppInstallationSource::Team(team()),
            ],
            vec![],
        ),
        FakeClient::installed(),
    );

    service
        .records
        .store_record(&pull_request(), &owner())
        .await;

    let stored_for: Vec<_> = service
        .records
        .pull_requests
        .upserts()
        .into_iter()
        .map(|upsert| upsert.stored_for.auth_entity)
        .collect();
    assert_eq!(stored_for, vec!["user", "team"]);
}

#[tokio::test]
async fn leaves_a_record_the_webhook_stored_for_the_owners_team() {
    let service = service_with(
        FakeRepo::new(
            vec![GithubAppInstallationSource::Team(team())],
            vec![team()],
        ),
        FakeClient::installed(),
        FakePullRequests {
            stored: vec![SourceId::team(team())],
            ..FakePullRequests::default()
        },
    );

    service
        .records
        .store_record(&pull_request(), &owner())
        .await;

    assert!(service.records.client.minted().is_empty());
    assert!(service.records.pull_requests.upserts().is_empty());
}

#[tokio::test]
async fn stores_no_record_when_the_owner_has_no_claim_to_the_installation() {
    let service = service(
        FakeRepo::new(
            vec![GithubAppInstallationSource::Team(team())],
            vec![macro_uuid::generate_uuid_v7()],
        ),
        FakeClient::installed(),
    );

    service
        .records
        .store_record(&pull_request(), &owner())
        .await;

    assert!(service.records.client.minted().is_empty());
    assert!(service.records.pull_requests.upserts().is_empty());
}

#[tokio::test]
async fn stores_no_record_when_the_app_is_not_installed() {
    let service = service(
        FakeRepo::new(
            vec![GithubAppInstallationSource::Team(team())],
            vec![team()],
        ),
        FakeClient {
            installation: None,
            ..FakeClient::installed()
        },
    );

    service
        .records
        .store_record(&pull_request(), &owner())
        .await;

    assert!(service.records.client.minted().is_empty());
    assert!(service.records.pull_requests.upserts().is_empty());
}

#[tokio::test]
async fn stores_no_record_when_the_pull_request_cannot_be_fetched() {
    let service = service(
        FakeRepo::new(
            vec![GithubAppInstallationSource::Team(team())],
            vec![team()],
        ),
        FakeClient {
            details: Err(()),
            ..FakeClient::installed()
        },
    );

    service
        .records
        .store_record(&pull_request(), &owner())
        .await;

    assert!(service.records.pull_requests.upserts().is_empty());
}

#[tokio::test]
async fn reports_a_failed_link_without_storing_a_record() {
    let mut repo = FakeRepo::new(
        vec![GithubAppInstallationSource::Team(team())],
        vec![team()],
    );
    repo.fail_link = true;
    let service = service(repo, FakeClient::installed());

    let result = service
        .link_then_store_record(&pull_request(), task(), &owner())
        .await;

    assert!(matches!(result, Err(GithubError::Internal(_))));
    assert!(service.records.client.minted().is_empty());
    assert!(service.records.pull_requests.upserts().is_empty());
}

#[tokio::test]
async fn stores_the_owners_team_record_when_only_another_source_has_one() {
    let other = teammate().to_string();
    let service = service_with(
        FakeRepo::new(
            vec![
                GithubAppInstallationSource::User(other.clone()),
                GithubAppInstallationSource::Team(team()),
            ],
            vec![team()],
        ),
        FakeClient::installed(),
        FakePullRequests {
            stored: vec![SourceId::user(other)],
            ..FakePullRequests::default()
        },
    );

    service
        .records
        .store_record(&pull_request(), &owner())
        .await;

    let upserts = service.records.pull_requests.upserts();
    assert_eq!(upserts.len(), 1);
    assert_eq!(upserts[0].stored_for, SourceId::team(team()));
}
