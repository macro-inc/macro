use super::*;
use crate::models::AppJwt;
use crate::models::{
    EnrichedGithubPullRequest, GithubAuthenticatedUser, GithubKey, GithubPullRequestDetails,
    GithubSetupAccessToken, GithubUserInstallation, MacroTaskId, ResolvedTeamTaskReference,
    TeamTaskReference,
};
use std::collections::HashMap;
use std::sync::Mutex;

/// SAFETY: test-only key, matching the one the sync service's tests sign with.
const TEST_PEM: &str = include_str!("test_key.pem");

const INSTALLATION: u64 = 42;
/// Where a repository lands after moving to another installation the user also owns.
const OTHER_INSTALLATION: u64 = INSTALLATION + 1;

fn user() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from_email("owner@example.com").expect("a valid user id")
}

fn config() -> InstallationTokenConfig {
    InstallationTokenConfig {
        client_id: "Iv1.testclient".to_owned(),
        private_key_pem: TEST_PEM.to_owned(),
    }
}

fn permissions() -> Vec<(&'static str, &'static str)> {
    vec![("contents", "write")]
}

/// Answers the two lookups this service makes and refuses the rest: a call to
/// anything else would mean the service reached further into the repository
/// than minting a token needs.
struct FakeRepo {
    sources: Vec<GithubAppInstallationSource>,
    teams: Vec<uuid::Uuid>,
}

impl GithubSyncRepo for FakeRepo {
    type Err = anyhow::Error;

    async fn get_installation_sources(
        &self,
        installation_id: &str,
    ) -> Result<Vec<GithubAppInstallationSource>, Self::Err> {
        assert!(
            [INSTALLATION, OTHER_INSTALLATION]
                .iter()
                .any(|installation| installation.to_string() == installation_id)
        );
        Ok(self.sources.clone())
    }

    async fn get_user_team_ids(&self, _macro_id: &str) -> Result<Vec<uuid::Uuid>, Self::Err> {
        Ok(self.teams.clone())
    }

    async fn get_task_ids(&self, _github_key: GithubKey) -> Result<Vec<MacroTaskId>, Self::Err> {
        unimplemented!("minting a token does not read tasks")
    }

    async fn upsert_task_ids(
        &self,
        _github_key: GithubKey,
        _task_ids: &[MacroTaskId],
    ) -> Result<(), Self::Err> {
        unimplemented!("minting a token does not write tasks")
    }

    async fn filter_duplicate_tasks(
        &self,
        _github_key: GithubKey,
        _task_ids: &[MacroTaskId],
    ) -> Result<Vec<MacroTaskId>, Self::Err> {
        unimplemented!("minting a token does not read tasks")
    }

    async fn resolve_team_task_references(
        &self,
        _installation_id: &str,
        _references: &[TeamTaskReference],
    ) -> Result<Vec<ResolvedTeamTaskReference>, Self::Err> {
        unimplemented!("minting a token does not resolve task references")
    }

    async fn get_macro_ids_by_github_user_ids(
        &self,
        _github_user_ids: &[String],
    ) -> Result<HashMap<String, Vec<String>>, Self::Err> {
        unimplemented!("minting a token does not map github users")
    }

    async fn get_macro_ids_by_github_logins(
        &self,
        _github_logins: &[String],
    ) -> Result<HashMap<String, Vec<String>>, Self::Err> {
        unimplemented!("minting a token does not map github logins")
    }

    async fn get_installation_ids_for_sources(
        &self,
        _macro_id: &str,
        _team_ids: &[uuid::Uuid],
    ) -> Result<Vec<String>, Self::Err> {
        unimplemented!("minting a token starts from a repository, not from a user")
    }

    async fn get_team_member_ids(
        &self,
        _team_id: uuid::Uuid,
    ) -> Result<Vec<MacroUserIdStr<'static>>, Self::Err> {
        unimplemented!("minting a token does not list team members")
    }

    async fn upsert_installation_sources(
        &self,
        _installation_id: &str,
        _sources: &[GithubAppInstallationSource],
    ) -> Result<(), Self::Err> {
        unimplemented!("minting a token does not change installations")
    }

    async fn delete_installation_sources(&self, _installation_id: &str) -> Result<(), Self::Err> {
        unimplemented!("minting a token does not change installations")
    }

    async fn upsert_installation_request(
        &self,
        _github_user_id: &str,
        _source: &GithubAppInstallationSource,
    ) -> Result<(), Self::Err> {
        unimplemented!("minting a token does not change installation requests")
    }

    async fn get_installation_request(
        &self,
        _github_user_id: &str,
    ) -> Result<Option<GithubAppInstallationSource>, Self::Err> {
        unimplemented!("minting a token does not read installation requests")
    }

    async fn delete_installation_request(&self, _github_user_id: &str) -> Result<(), Self::Err> {
        unimplemented!("minting a token does not change installation requests")
    }
}

/// Records what it was asked to mint, so a test can assert the scope.
struct FakeClient {
    /// The installation covering every repository; a test can move or remove it.
    installation: Mutex<Option<u64>>,
    minted: Mutex<Vec<(u64, String, Vec<(String, String)>)>>,
    branches: Vec<String>,
    /// How long a minted token lives.
    lifetime: chrono::TimeDelta,
}

impl FakeClient {
    fn installed() -> Self {
        Self {
            installation: Mutex::new(Some(INSTALLATION)),
            minted: Mutex::default(),
            branches: vec!["main".to_owned(), "develop".to_owned()],
            lifetime: chrono::TimeDelta::hours(1),
        }
    }

    /// Mints tokens that live only `lifetime`.
    fn lasting(mut self, lifetime: chrono::TimeDelta) -> Self {
        self.lifetime = lifetime;
        self
    }

    fn not_installed() -> Self {
        Self {
            installation: Mutex::new(None),
            minted: Mutex::default(),
            branches: Vec::new(),
            lifetime: chrono::TimeDelta::hours(1),
        }
    }

    fn mint_count(&self) -> usize {
        self.minted.lock().expect("lock").len()
    }
}

impl GithubSyncClient for FakeClient {
    fn task_comment_url(&self) -> String {
        "https://macro.com/app/task".to_string()
    }

    async fn get_pull_request_stack(
        &self,
        _access_token: &str,
        _review: &github_pull_requests_core::models::CodeReviewReference,
    ) -> Result<Option<github_pull_requests_core::models::CodeReviewStack>, GithubError> {
        Ok(None)
    }

    async fn get_repository_installation(
        &self,
        _jwt: &AppJwt,
        _owner: &str,
        _repository: &str,
    ) -> Result<Option<u64>, GithubError> {
        Ok(*self.installation.lock().expect("lock"))
    }

    async fn generate_scoped_installation_access_token(
        &self,
        _jwt: &AppJwt,
        installation_id: u64,
        repository: &str,
        permissions: &[(&str, &str)],
    ) -> Result<GithubInstallationAccessToken, GithubError> {
        let mut minted = self.minted.lock().expect("lock");
        minted.push((
            installation_id,
            repository.to_owned(),
            permissions
                .iter()
                .map(|(permission, level)| ((*permission).to_owned(), (*level).to_owned()))
                .collect(),
        ));
        // Every mint is a distinct token, so a test can tell a reused one from a new one.
        let token = match minted.len() {
            1 => "ghs-scoped".to_owned(),
            n => format!("ghs-scoped-{n}"),
        };

        Ok(GithubInstallationAccessToken {
            token,
            expires_at: (chrono::Utc::now() + self.lifetime).to_rfc3339(),
        })
    }

    async fn exchange_setup_code(
        &self,
        _client_id: &str,
        _client_secret: &str,
        _code: &str,
    ) -> Result<GithubSetupAccessToken, GithubError> {
        unimplemented!("minting a token does not exchange setup codes")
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
        unimplemented!("minting a token does not need a github user")
    }

    async fn generate_installation_access_token(
        &self,
        _jwt: &AppJwt,
        _installation_id: u64,
    ) -> Result<GithubInstallationAccessToken, GithubError> {
        unimplemented!("this service only ever mints scoped tokens")
    }

    async fn create_pr_comment(
        &self,
        _access_token: &str,
        _owner: &str,
        _repo: &str,
        _pull_number: u64,
        _body: &str,
    ) -> Result<(), GithubError> {
        unimplemented!("minting a token does not comment")
    }

    async fn get_pull_request_details(
        &self,
        _access_token: &str,
        _owner: &str,
        _repo: &str,
        _number: u64,
    ) -> Result<GithubPullRequestDetails, GithubError> {
        unimplemented!("minting a token does not read pull requests")
    }

    async fn list_open_pull_requests(
        &self,
        _access_token: &str,
    ) -> Result<Vec<EnrichedGithubPullRequest>, GithubError> {
        unimplemented!("minting a token does not list pull requests")
    }

    async fn list_repository_branches(
        &self,
        _access_token: &str,
        _owner: &str,
        _repository: &str,
    ) -> Result<Vec<String>, GithubError> {
        Ok(self.branches.clone())
    }
}

fn service(
    sources: Vec<GithubAppInstallationSource>,
    teams: Vec<uuid::Uuid>,
    client: FakeClient,
) -> InstallationTokenService<FakeRepo, FakeClient> {
    InstallationTokenService::new(config(), FakeRepo { sources, teams }, client)
}

fn cached_service(
    sources: Vec<GithubAppInstallationSource>,
    client: FakeClient,
) -> InstallationTokenService<FakeRepo, FakeClient> {
    InstallationTokenService::new(
        config(),
        FakeRepo {
            sources,
            teams: vec![],
        },
        client,
    )
    .with_token_cache()
}

fn own_installation() -> Vec<GithubAppInstallationSource> {
    vec![GithubAppInstallationSource::User(user().to_string())]
}

#[tokio::test]
async fn mints_for_an_installation_the_user_installed_themselves() {
    let service = service(
        vec![GithubAppInstallationSource::User(user().to_string())],
        vec![],
        FakeClient::installed(),
    );

    let token = service
        .for_repository(&user(), "macro-inc", "macro", &permissions())
        .await
        .expect("minted");

    assert_eq!(token.token, "ghs-scoped");
}

#[tokio::test]
async fn mints_for_an_installation_owned_by_one_of_the_users_teams() {
    let team = uuid::Uuid::from_u128(7);
    let service = service(
        vec![GithubAppInstallationSource::Team(team)],
        vec![team],
        FakeClient::installed(),
    );

    service
        .for_repository(&user(), "macro-inc", "macro", &permissions())
        .await
        .expect("minted");
}

/// The check that stops any session minting a token for any repository our App
/// happens to be installed on.
#[tokio::test]
async fn refuses_an_installation_belonging_to_someone_else() {
    let service = service(
        vec![GithubAppInstallationSource::Team(uuid::Uuid::from_u128(1))],
        vec![uuid::Uuid::from_u128(2)],
        FakeClient::installed(),
    );

    let error = service
        .for_repository(&user(), "someone-else", "private", &permissions())
        .await
        .expect_err("refused");

    assert!(matches!(error, GithubError::RepositoryUnavailable));
}

#[tokio::test]
async fn refuses_a_repository_the_app_is_not_installed_on() {
    let service = service(vec![], vec![], FakeClient::not_installed());

    let error = service
        .for_repository(&user(), "macro-inc", "macro", &permissions())
        .await
        .expect_err("refused");

    assert!(matches!(error, GithubError::RepositoryUnavailable));
}

/// A refusal must not mint first and check afterwards.
#[tokio::test]
async fn refusing_mints_nothing() {
    let client = FakeClient::installed();
    let service = service(
        vec![GithubAppInstallationSource::Team(uuid::Uuid::from_u128(1))],
        vec![],
        client,
    );

    service
        .for_repository(&user(), "someone-else", "private", &permissions())
        .await
        .expect_err("refused");

    assert_eq!(service.client.mint_count(), 0);
}

#[tokio::test]
async fn scopes_the_token_to_the_one_repository_and_the_asked_for_permissions() {
    let service = service(
        vec![GithubAppInstallationSource::User(user().to_string())],
        vec![],
        FakeClient::installed(),
    );

    service
        .for_repository(
            &user(),
            "macro-inc",
            "macro",
            &[("contents", "write"), ("pull_requests", "write")],
        )
        .await
        .expect("minted");

    let minted = service.client.minted.lock().expect("lock").clone();
    assert_eq!(
        minted,
        vec![(
            INSTALLATION,
            "macro".to_owned(),
            vec![
                ("contents".to_owned(), "write".to_owned()),
                ("pull_requests".to_owned(), "write".to_owned()),
            ]
        )]
    );
}

#[tokio::test]
async fn lists_branches_after_proving_the_user_reaches_the_repository() {
    let service = service(
        vec![GithubAppInstallationSource::User(user().to_string())],
        vec![],
        FakeClient::installed(),
    );

    let branches = service
        .branches_for_repository(&user(), "macro-inc", "macro")
        .await
        .expect("listed");

    assert_eq!(branches, vec!["main".to_owned(), "develop".to_owned()]);
    let minted = service.client.minted.lock().expect("lock").clone();
    assert_eq!(
        minted,
        vec![(
            INSTALLATION,
            "macro".to_owned(),
            vec![("contents".to_owned(), "read".to_owned())]
        )]
    );
}

#[tokio::test]
async fn listing_branches_refuses_a_repository_the_user_cannot_reach() {
    let service = service(
        vec![GithubAppInstallationSource::Team(uuid::Uuid::from_u128(1))],
        vec![uuid::Uuid::from_u128(2)],
        FakeClient::installed(),
    );

    let error = service
        .branches_for_repository(&user(), "someone-else", "private")
        .await
        .expect_err("refused");

    assert!(matches!(error, GithubError::RepositoryUnavailable));
    assert_eq!(service.client.mint_count(), 0);
}

#[test]
fn reads_the_expiry_github_sent() {
    let token = GithubInstallationAccessToken {
        token: "ghs-scoped".to_owned(),
        expires_at: "2099-01-01T00:00:00Z".to_owned(),
    };

    assert_eq!(
        token.expires_at().expect("parsed").to_rfc3339(),
        "2099-01-01T00:00:00+00:00"
    );
}

#[test]
fn an_unparseable_expiry_is_an_error() {
    let token = GithubInstallationAccessToken {
        token: "ghs-scoped".to_owned(),
        expires_at: "whenever".to_owned(),
    };

    assert!(matches!(token.expires_at(), Err(GithubError::Internal(_))));
}

#[tokio::test]
async fn without_the_cache_every_call_mints() {
    let service = service(own_installation(), vec![], FakeClient::installed());

    for _ in 0..2 {
        service
            .for_repository(&user(), "macro-inc", "macro", &permissions())
            .await
            .expect("minted");
    }

    assert_eq!(service.client.mint_count(), 2);
}

#[tokio::test]
async fn the_cache_reuses_a_token_for_the_same_repository_and_permissions() {
    let service = cached_service(own_installation(), FakeClient::installed());

    let first = service
        .for_repository(
            &user(),
            "macro-inc",
            "macro",
            &[("issues", "read"), ("pull_requests", "read")],
        )
        .await
        .expect("minted");
    // Same scope, spelled differently: repository case and permission order do not matter.
    let second = service
        .for_repository(
            &user(),
            "Macro-Inc",
            "Macro",
            &[("pull_requests", "read"), ("issues", "read")],
        )
        .await
        .expect("cached");

    assert_eq!(service.client.mint_count(), 1);
    assert_eq!(first.token, second.token);
}

#[tokio::test]
async fn a_cached_token_still_needs_the_users_claim() {
    let service = cached_service(own_installation(), FakeClient::installed());
    service
        .for_repository(&user(), "macro-inc", "macro", &permissions())
        .await
        .expect("minted");

    let stranger = MacroUserIdStr::try_from_email("stranger@example.com").expect("user");
    let refused = service
        .for_repository(&stranger, "macro-inc", "macro", &permissions())
        .await;

    assert!(matches!(refused, Err(GithubError::RepositoryUnavailable)));
    assert_eq!(service.client.mint_count(), 1);
}

#[tokio::test]
async fn the_cache_mints_again_for_another_repository_or_permissions() {
    let service = cached_service(own_installation(), FakeClient::installed());

    let macro_read = service
        .for_repository(&user(), "macro-inc", "macro", &[("pull_requests", "read")])
        .await
        .expect("minted");
    let other_repository = service
        .for_repository(&user(), "macro-inc", "other", &[("pull_requests", "read")])
        .await
        .expect("minted");
    let other_permissions = service
        .for_repository(&user(), "macro-inc", "macro", &[("issues", "read")])
        .await
        .expect("minted");

    assert_eq!(service.client.mint_count(), 3);
    assert_ne!(macro_read.token, other_repository.token);
    assert_ne!(macro_read.token, other_permissions.token);
    assert_ne!(other_repository.token, other_permissions.token);
}

#[tokio::test]
async fn the_cache_refreshes_a_token_close_to_expiry() {
    // Inside the refresh margin from the moment it is minted.
    let service = cached_service(
        own_installation(),
        FakeClient::installed().lasting(chrono::TimeDelta::minutes(4)),
    );

    let first = service
        .for_repository(&user(), "macro-inc", "macro", &permissions())
        .await
        .expect("minted");
    let second = service
        .for_repository(&user(), "macro-inc", "macro", &permissions())
        .await
        .expect("minted again");

    assert_eq!(service.client.mint_count(), 2);
    assert_ne!(first.token, second.token);
}

#[tokio::test]
async fn concurrent_misses_mint_once() {
    let service = cached_service(own_installation(), FakeClient::installed());
    let user = user();
    let permissions = permissions();

    let (first, second) = tokio::join!(
        service.for_repository(&user, "macro-inc", "macro", &permissions),
        service.for_repository(&user, "macro-inc", "macro", &permissions),
    );

    assert_eq!(first.expect("minted").token, second.expect("minted").token);
    assert_eq!(service.client.mint_count(), 1);
}

#[tokio::test]
async fn a_cached_token_is_not_used_once_the_app_leaves_the_repository() {
    let service = cached_service(own_installation(), FakeClient::installed());
    service
        .for_repository(&user(), "macro-inc", "macro", &permissions())
        .await
        .expect("minted");

    *service.client.installation.lock().expect("lock") = None;
    let refused = service
        .for_repository(&user(), "macro-inc", "macro", &permissions())
        .await;

    assert!(matches!(refused, Err(GithubError::RepositoryUnavailable)));
}

#[tokio::test]
async fn a_repository_under_another_installation_gets_its_own_token() {
    let service = cached_service(own_installation(), FakeClient::installed());
    let before = service
        .for_repository(&user(), "macro-inc", "macro", &permissions())
        .await
        .expect("minted");

    *service.client.installation.lock().expect("lock") = Some(OTHER_INSTALLATION);
    let after = service
        .for_repository(&user(), "macro-inc", "macro", &permissions())
        .await
        .expect("minted");

    assert_eq!(service.client.mint_count(), 2);
    assert_ne!(before.token, after.token);
}

#[test]
fn a_scope_names_the_access_its_token_has() {
    // The mint keeps a permission's last level, so these two ask for different access.
    let write = TokenScope::new(1, "o", "r", &[("contents", "read"), ("contents", "write")]);
    let read = TokenScope::new(1, "o", "r", &[("contents", "write"), ("contents", "read")]);
    assert_ne!(write, read);
    assert_eq!(
        write,
        TokenScope::new(1, "O", "R", &[("contents", "write")])
    );
    // Owner and repository stay apart, so a slash cannot move between them.
    assert_ne!(
        TokenScope::new(1, "a/b", "c", &[]),
        TokenScope::new(1, "a", "b/c", &[])
    );
}

#[test]
fn a_cached_token_due_for_refresh_is_dropped() {
    let now = chrono::Utc::now();
    let scope = TokenScope::new(INSTALLATION, "macro-inc", "macro", &permissions());
    let tokens = Mutex::new(LruCache::new(TOKEN_CACHE_CAPACITY));
    let cached = |refresh_at: chrono::DateTime<chrono::Utc>| CachedToken {
        token: GithubInstallationAccessToken {
            token: "ghs-scoped".to_owned(),
            expires_at: (refresh_at + TOKEN_REFRESH_MARGIN).to_rfc3339(),
        },
        refresh_at,
    };

    tokens
        .lock()
        .expect("lock")
        .put(scope.clone(), cached(now + chrono::TimeDelta::minutes(1)));
    assert!(cached_token(&tokens, &scope, now).is_some());

    // Past its refresh time, the next read misses and forgets it.
    assert!(cached_token(&tokens, &scope, now + chrono::TimeDelta::minutes(2)).is_none());
    assert!(tokens.lock().expect("lock").is_empty());
}
