//! Brain migrations end to end: the internal API asks a real bare repo, a
//! real `git` clone answers by pushing, and the index follows in Postgres.

use std::path::Path;
use std::process::Output;
use std::sync::Arc;

use agent_git::client::AgentGitClient;
use agent_git::domain::migrations::service::{
    AskOutcome, BrainMigrationAdapters, BrainMigrationService, WakeOutcome,
};
use agent_git::domain::migrations::{
    EmbeddedMigration, MigrationCatalog, MigrationNumber, MigrationStatus, parse_manifest,
};
use agent_git::domain::models::{GitProcessLimits, RepoLimits};
use agent_git::domain::ports::TeammateWake;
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

const MANIFEST: &str = "---
number: 2
title: 'config/screen.json: rename \"size\" to \"resolution\"'
why: The runtime reads resolution and ignores size.
requires: '>=0.3.0'
touches: [config/screen.json]
ask_owner: true
reversible: true
---

Your screen settings name their size `size`; the runtime now calls it
`resolution`. This renames the key and keeps its value.
";

const PROGRAM: &str = "export const apply = async (repo: string): Promise<boolean> => false;\n";

const MIGRATIONS: &[EmbeddedMigration] = &[EmbeddedMigration {
    folder: "02",
    manifest: MANIFEST,
    program: PROGRAM,
}];

/// Agents without a computer.
struct NoComputers;

#[derive(Debug, thiserror::Error)]
#[error("never fails")]
struct NeverFails;

impl TeammateWake for NoComputers {
    type Err = NeverFails;

    async fn wake(&self, _: &MacroUserIdStr<'_>) -> Result<WakeOutcome, NeverFails> {
        Ok(WakeOutcome::NotAComputer)
    }
}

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
        BrainMigrationAdapters {
            records: PgRepoRepository::new(pool.clone()),
            store: BareRepoStore::new(directories),
            wake: NoComputers,
        },
        MigrationCatalog::new(MIGRATIONS).unwrap(),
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
    let app: axum::Router = agent_git_router(
        AgentGitRouterState::new(Arc::new(service), authorization.clone(), base_url.clone())
            .with_after_push(Arc::new(IndexAfterPush(Arc::clone(&migrations)))),
    )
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

/// The row's status once it is `wanted`, polled: indexing runs after the
/// push's answer.
async fn indexed_status(
    client: &AgentGitClient,
    agent: &MacroUserIdStr<'_>,
    wanted: MigrationStatus,
) -> MigrationStatus {
    let mut last = MigrationStatus::Requested;
    for _ in 0..100 {
        let rows = client.migrations(agent).await.unwrap();
        if let Some(row) = rows.first() {
            last = row.status;
            if last == wanted {
                return last;
            }
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    last
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_teammate_is_asked_and_its_answer_is_indexed_after_its_push(pool: PgPool) {
    insert_fixtures(&pool).await;
    let storage = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    let base = start_server(pool.clone(), storage.path()).await;
    let client = AgentGitClient::new(base, INTERNAL_API_KEY.to_owned()).unwrap();
    let agent = MacroUserIdStr::try_from(AGENT.to_owned()).unwrap();
    let other = MacroUserIdStr::try_from(OTHER_AGENT.to_owned()).unwrap();
    let number = MigrationNumber::new(2).unwrap();

    let catalog = client.migration_catalog().await.unwrap();
    assert_eq!(catalog.len(), 1);
    assert_eq!(catalog[0].touches, ["config/screen.json"]);

    let repo = client
        .create_repo(agent.clone(), TEAM_ID, seed())
        .await
        .unwrap();
    client
        .create_repo(other.clone(), TEAM_ID, seed())
        .await
        .unwrap();
    let mut unasked = client.unasked_for_migration(number, 10).await.unwrap();
    unasked.sort_by(|a, b| a.as_ref().cmp(b.as_ref()));
    assert_eq!(unasked, [agent.clone(), other.clone()]);

    let asked = client.request_migration(&agent, number).await.unwrap();
    let AskOutcome::Asked { commit_sha, wake } = asked else {
        panic!("not asked: {asked:?}");
    };
    assert!(commit_sha.is_some());
    assert_eq!(wake, WakeOutcome::NotAComputer);
    assert_eq!(
        client.unasked_for_migration(number, 10).await.unwrap(),
        [other.clone()]
    );
    let rows = client.migrations(&agent).await.unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].status, MigrationStatus::Requested);

    // Asking again changes nothing; it says where the teammate stands.
    assert_eq!(
        client.request_migration(&agent, number).await.unwrap(),
        AskOutcome::AlreadyAsked {
            status: Some(MigrationStatus::Requested)
        }
    );

    // The request is in the teammate's repo: the manifest asked, and the program.
    let clone_url = with_password(&repo.clone_url, repo.token.expose());
    assert!(
        git(work.path(), &["clone", &clone_url, "agent"])
            .await
            .status
            .success()
    );
    let checkout = work.path().join("agent");
    let manifest_path = checkout.join(".migrations/02/MIGRATION.md");
    let manifest = std::fs::read_to_string(&manifest_path).unwrap();
    let parsed = parse_manifest(&manifest).unwrap();
    assert_eq!(parsed.status, Some(MigrationStatus::Requested));
    assert!(parsed.requested_at.is_some());
    assert!(
        manifest.ends_with("keeps its value.\n"),
        "body kept: {manifest}"
    );
    assert_eq!(
        std::fs::read_to_string(checkout.join(".migrations/02/main.ts")).unwrap(),
        PROGRAM
    );
    let log = git(&checkout, &["log", "-1", "--format=%an%n%B"]).await;
    let log = String::from_utf8(log.stdout).unwrap();
    assert!(log.starts_with("Macro\nAsk for migration 02: "), "{log}");
    assert!(log.contains("Macro-Migration-Request: 2"), "{log}");

    // A reminder while it waits: a new requested_at only.
    let waiting = client.waiting_on_migration(number, 0, 10).await.unwrap();
    assert_eq!(waiting, [agent.clone()]);
    assert!(matches!(
        client.remind_migration(&agent, number).await.unwrap(),
        AskOutcome::Asked { .. }
    ));
    assert!(
        git(&checkout, &["pull", "-q", "origin", "main"])
            .await
            .status
            .success()
    );

    // The teammate applies it and says so in the manifest; its push is indexed.
    let reminded = std::fs::read_to_string(&manifest_path).unwrap();
    let answered = reminded.replace(
        "status: requested",
        "status: applied\ndecided_at: 2026-12-02T10:00:00Z\ndecided_by: agent\ncommit: abc123",
    );
    std::fs::write(&manifest_path, answered).unwrap();
    assert!(
        git(&checkout, &["commit", "-qam", "migration 02: applied"])
            .await
            .status
            .success()
    );
    let pushed = git(&checkout, &["push", "-q", "origin", "main"]).await;
    assert!(pushed.status.success(), "{pushed:?}");
    assert_eq!(
        indexed_status(&client, &agent, MigrationStatus::Applied).await,
        MigrationStatus::Applied
    );
    let rows = client.migrations(&agent).await.unwrap();
    assert_eq!(rows[0].decided_by.as_deref(), Some("agent"));
    assert_eq!(rows[0].commit_sha.as_deref(), Some("abc123"));

    // Answered: no reminder, and it no longer waits.
    assert!(client.remind_migration(&agent, number).await.is_err());
    assert!(
        client
            .waiting_on_migration(number, 0, 10)
            .await
            .unwrap()
            .is_empty()
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn unknown_migrations_and_agents_are_not_found(pool: PgPool) {
    insert_fixtures(&pool).await;
    let storage = tempfile::tempdir().unwrap();
    let base = start_server(pool, storage.path()).await;
    let client = AgentGitClient::new(base, INTERNAL_API_KEY.to_owned()).unwrap();
    let agent = MacroUserIdStr::try_from(AGENT.to_owned()).unwrap();

    let no_repo = client
        .request_migration(&agent, MigrationNumber::new(2).unwrap())
        .await;
    assert!(format!("{:?}", no_repo.unwrap_err()).contains("404"));
    client
        .create_repo(agent.clone(), TEAM_ID, seed())
        .await
        .unwrap();
    let unknown = client
        .request_migration(&agent, MigrationNumber::new(3).unwrap())
        .await;
    assert!(format!("{:?}", unknown.unwrap_err()).contains("404"));
    assert!(client.migrations(&agent).await.unwrap().is_empty());
}
