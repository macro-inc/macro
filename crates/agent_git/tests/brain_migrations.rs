//! Brain migrations end to end: a real `git` clone records its answer and
//! pushes; the index follows in Postgres and the internal API reads it.

use std::path::Path;
use std::process::Output;
use std::sync::Arc;

use agent_git::client::AgentGitClient;
use agent_git::domain::migrations::service::BrainMigrationService;
use agent_git::domain::migrations::{MigrationNumber, MigrationStatus};
use agent_git::domain::models::{GitProcessLimits, RepoLimits};
use agent_git::domain::service::{AgentGitAdapters, AgentGitServiceImpl};
use agent_git::domain::template::WORKSPACE_TEMPLATE;
use agent_git::inbound::http::migrations::{
    BrainMigrationsRouterState, IndexAfterPush, brain_migrations_router,
};
use agent_git::inbound::http::{AgentGitRouterState, agent_git_router};
use agent_git::outbound::bare_repo_store::BareRepoStore;
use agent_git::outbound::git_http_backend::{GIT_REQUEST_DEADLINE, GitHttpBackend};
use agent_git::outbound::pg_repo_repository::PgRepoRepository;
use agent_git::outbound::push_rate_limiter::PgPushRateLimiter;
use agent_git::outbound::repo_directories::RepoDirectories;
use agent_git::outbound::team_admins::TeamRepositoryAdmins;
use macro_authorization::{
    InternalAuthConfig, MacroAuthorizationServiceImpl, MacroAuthorizationState, NoBotAuthorizer,
    NoopMacroAuthJwtValidator, PgUserApiKeyAuthorizationRepo, PgUserApiKeyAuthorizer,
};
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_user_id::cowlike::CowLike;
use macro_user_id::user_id::MacroUserIdStr;
use sqlx::PgPool;
use uuid::Uuid;

const INTERNAL_API_KEY: &str = "internal-test-key";
const TEAM_ID: Uuid = Uuid::from_u128(0x0190_0000_0000_7000_8000_0000_0000_0001);
const AGENT: &str = "macro|agent-a@example.com";
const OTHER_AGENT: &str = "macro|agent-b@example.com";

/// The teammate's record of migration 02, applied.
const RECORD: &str = "---
number: 2
title: 'config/screen.json: rename \"size\" to \"resolution\"'
why: The runtime reads resolution and ignores size.
owner_message: May I rename one key in my screen settings? Nothing else changes.
touches: [config/screen.json]
ask_owner: true
reversible: true
status: applied
decided_at: 2026-12-02T10:00:00Z
decided_by: macro|admin@example.com
reason: null
commit: abc123
---

Your screen settings name their size `size`; the runtime now calls it
`resolution`.
";

struct Rollout;

impl feature_flags::FeatureFlags for Rollout {
    async fn load(
        &self,
        _: &MacroUserIdStr<'_>,
    ) -> Result<feature_flags::FlagSnapshot, rootcause::Report> {
        Ok(feature_flags::FlagSnapshot::new([(
            agent_credentials::AGENT_TEAMMATES_FLAG.to_owned(),
            feature_flags::FlagValue::Boolean(true),
        )]))
    }
}

async fn insert_fixtures(pool: &PgPool) {
    sqlx::raw_sql(
        r#"
        INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES
            ('01900000-0000-7000-8000-00000000000a', 'agent-a', 'agent-a@example.com', 'cus_a'),
            ('01900000-0000-7000-8000-00000000000b', 'agent-b', 'agent-b@example.com', 'cus_b'),
            ('01900000-0000-7000-8000-00000000000c', 'admin', 'admin@example.com', 'cus_c');
        INSERT INTO "User" (id, email, macro_user_id) VALUES
            ('macro|agent-a@example.com', 'agent-a@example.com', '01900000-0000-7000-8000-00000000000a'),
            ('macro|agent-b@example.com', 'agent-b@example.com', '01900000-0000-7000-8000-00000000000b'),
            ('macro|admin@example.com', 'admin@example.com', '01900000-0000-7000-8000-00000000000c');
        INSERT INTO team (id, name, owner_id) VALUES
            ('01900000-0000-7000-8000-000000000001', 'Team', 'macro|admin@example.com');
        INSERT INTO team_user (user_id, team_id, team_role) VALUES
            ('macro|admin@example.com', '01900000-0000-7000-8000-000000000001', 'admin');
        "#,
    )
    .execute(pool)
    .await
    .unwrap();
}

/// Both routers on a random port, as the harness mounts them; the base URL.
async fn start_server(pool: PgPool, storage_root: &Path) -> String {
    let directories = RepoDirectories::new(storage_root.to_path_buf());
    let mut creators = agent_credentials::FakeAgentCreators::default();
    for agent in [AGENT, OTHER_AGENT] {
        creators.set(
            MacroUserIdStr::try_from(agent.to_owned()).unwrap(),
            MacroUserIdStr::try_from("macro|admin@example.com".to_owned()).unwrap(),
        );
    }
    let service = AgentGitServiceImpl::new(
        AgentGitAdapters {
            repos: PgRepoRepository::new(pool.clone()),
            store: BareRepoStore::new(directories.clone()),
            admins: TeamRepositoryAdmins::new(teams::outbound::team_repo::TeamRepositoryImpl::new(
                pool.clone(),
            )),
            limiter: PgPushRateLimiter::new(pool.clone(), 30),
            backend: GitHttpBackend::new(
                directories.clone(),
                tokio_util::task::TaskTracker::new(),
                GIT_REQUEST_DEADLINE,
            ),
            creators,
            flags: Some(Rollout),
        },
        RepoLimits {
            max_repo_size_bytes: 1024 * 1024,
            git: GitProcessLimits::default(),
        },
        WORKSPACE_TEMPLATE,
    );
    let migrations = Arc::new(BrainMigrationService::new(
        PgRepoRepository::new(pool.clone()),
        BareRepoStore::new(directories),
    ));
    let authorization = MacroAuthorizationState::new(Arc::new(MacroAuthorizationServiceImpl::new(
        NoopMacroAuthJwtValidator,
        InternalAuthConfig {
            api_key: INTERNAL_API_KEY.to_owned(),
            default_user_id: None,
        },
        NoBotAuthorizer,
        PgUserApiKeyAuthorizer::new(PgUserApiKeyAuthorizationRepo::new(pool)),
    )));

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base_url = format!("http://{}", listener.local_addr().unwrap());
    let app: axum::Router = agent_git_router(AgentGitRouterState::new(
        Arc::new(service),
        authorization.clone(),
        base_url.clone(),
        Arc::new(IndexAfterPush(Arc::clone(&migrations))),
    ))
    .merge(brain_migrations_router(BrainMigrationsRouterState::new(
        migrations,
        authorization,
    )));
    tokio::spawn(async move { axum::serve(listener, app).await });
    base_url
}

async fn git(directory: &Path, arguments: &[&str]) -> Output {
    tokio::process::Command::new("git")
        .args(arguments)
        .current_dir(directory)
        .env_clear()
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_AUTHOR_NAME", "Agent")
        .env("GIT_AUTHOR_EMAIL", "agent@example.com")
        .env("GIT_COMMITTER_NAME", "Agent")
        .env("GIT_COMMITTER_EMAIL", "agent@example.com")
        .output()
        .await
        .unwrap()
}

fn with_password(clone_url: &str, password: &str) -> String {
    clone_url.replacen("http://", &format!("http://agent:{password}@"), 1)
}

fn seed() -> agent_git::domain::template::PersonaSeed {
    agent_git::domain::template::PersonaSeed {
        name: "Sam".to_owned(),
        job_description: "Books venues.".to_owned(),
        personality: "Warm and direct.".to_owned(),
        voice: None,
        creator_id: Some(
            MacroUserIdStr::parse_from_str("macro|admin@example.com")
                .expect("creator id")
                .into_owned(),
        ),
    }
}

/// The brain's rows once there are `count`, polled: indexing runs after the
/// push's answer.
async fn indexed(
    client: &AgentGitClient,
    agent: &MacroUserIdStr<'_>,
    count: usize,
) -> Vec<agent_git::domain::migrations::IndexedMigration> {
    for _ in 0..100 {
        let rows = client.migrations(agent).await.unwrap();
        if rows.len() == count {
            return rows;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    client.migrations(agent).await.unwrap()
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_teammates_answer_is_indexed_after_its_push(pool: PgPool) {
    insert_fixtures(&pool).await;
    let storage = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    let base = start_server(pool.clone(), storage.path()).await;
    let client = AgentGitClient::new(base, INTERNAL_API_KEY.to_owned()).unwrap();
    let agent = MacroUserIdStr::try_from(AGENT.to_owned()).unwrap();
    let other = MacroUserIdStr::try_from(OTHER_AGENT.to_owned()).unwrap();
    let number = MigrationNumber::new(2).unwrap();

    let repo = client
        .create_repo(agent.clone(), TEAM_ID, seed())
        .await
        .unwrap();
    client
        .create_repo(other.clone(), TEAM_ID, seed())
        .await
        .unwrap();
    let mut unanswered = client.unanswered_migration(number, 10).await.unwrap();
    unanswered.sort_by(|a, b| a.as_ref().cmp(b.as_ref()));
    assert_eq!(unanswered, [agent.clone(), other.clone()]);
    assert!(client.migrations(&agent).await.unwrap().is_empty());

    // The teammate applies it and records its answer in its repository.
    let clone_url = with_password(&repo.clone_url, repo.token.expose());
    assert!(
        git(work.path(), &["clone", "-q", &clone_url, "agent"])
            .await
            .status
            .success()
    );
    let checkout = work.path().join("agent");
    let folder = checkout.join(".migrations/02");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("MIGRATION.md"), RECORD).unwrap();
    std::fs::write(
        folder.join("main.ts"),
        "export const apply = async (repo: string): Promise<boolean> => false;\n",
    )
    .unwrap();
    assert!(git(&checkout, &["add", "-A"]).await.status.success());
    assert!(
        git(&checkout, &["commit", "-qm", "migration 02: applied"])
            .await
            .status
            .success()
    );
    let pushed = git(&checkout, &["push", "-q", "origin", "main"]).await;
    assert!(pushed.status.success(), "{pushed:?}");

    let rows = indexed(&client, &agent, 1).await;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].number, number);
    assert_eq!(rows[0].status, MigrationStatus::Applied);
    assert_eq!(
        rows[0].decided_by.as_deref(),
        Some("macro|admin@example.com")
    );
    assert_eq!(rows[0].commit_sha.as_deref(), Some("abc123"));
    assert_eq!(
        client.unanswered_migration(number, 10).await.unwrap(),
        std::slice::from_ref(&other)
    );

    // A revert takes the record away; the row follows.
    assert!(
        git(&checkout, &["revert", "--no-edit", "HEAD"])
            .await
            .status
            .success()
    );
    let pushed = git(&checkout, &["push", "-q", "origin", "main"]).await;
    assert!(pushed.status.success(), "{pushed:?}");
    assert!(indexed(&client, &agent, 0).await.is_empty());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_unknown_agent_has_no_status(pool: PgPool) {
    insert_fixtures(&pool).await;
    let storage = tempfile::tempdir().unwrap();
    let base = start_server(pool, storage.path()).await;
    let client = AgentGitClient::new(base, INTERNAL_API_KEY.to_owned()).unwrap();
    let agent = MacroUserIdStr::try_from(AGENT.to_owned()).unwrap();

    let missing = client.migrations(&agent).await;
    assert!(format!("{:?}", missing.unwrap_err()).contains("404"));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_stored_row_with_an_unknown_status_is_left_out_not_the_list(pool: PgPool) {
    insert_fixtures(&pool).await;
    // As a newer build that knows more statuses would have stored it.
    sqlx::raw_sql(
        r#"
        ALTER TABLE teammate_repo_migration DROP CONSTRAINT teammate_repo_migration_status_check;
        INSERT INTO agent_repos (agent_user_id, team_id, token_hash) VALUES
            ('macro|agent-a@example.com', '01900000-0000-7000-8000-000000000001', 'hash');
        INSERT INTO teammate_repo_migration
            (agent_user_id, migration_id, status, decided_at, manifest_blob) VALUES
            ('macro|agent-a@example.com', 1, 'applied', '2026-12-02T10:00:00Z', 'blob-1'),
            ('macro|agent-a@example.com', 2, 'postponed', '2026-12-02T10:00:00Z', 'blob-2');
        "#,
    )
    .execute(&pool)
    .await
    .unwrap();
    let agent = MacroUserIdStr::try_from(AGENT.to_owned()).unwrap();

    let rows = agent_git::domain::ports::MigrationRecords::migrations(
        &PgRepoRepository::new(pool),
        &agent,
    )
    .await
    .unwrap();

    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].number, MigrationNumber::new(1).unwrap());
    assert_eq!(rows[0].status, MigrationStatus::Applied);
}
