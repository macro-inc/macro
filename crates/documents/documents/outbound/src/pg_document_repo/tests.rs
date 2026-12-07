use entity_kind::EntityType;
use entity_registry_db_utils::OwnedEntityRegistrar;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_user_id::cowlike::CowLike;
use model_owner::Owner;
use permissions_types::share_permission::access_level::AccessLevel;
use permissions_types::share_permission::channel_share_permission::{
    UpdateChannelSharePermission, UpdateOperation,
};
use permissions_types::share_permission::{
    LinkShare, SharePermissionV2, TeamLinkShareDefault, UpdateSharePermissionRequestV2,
};
use properties_types::shared::task_status::BuiltinTaskStatus;
use sqlx::{Pool, Postgres, Row};
use {
    entity_registry_core::BotFacts, entity_registry_core::EntityRegistryResult,
    entity_registry_core::OwnerGrantPolicy,
};

mod email_import_deleted;
mod email_link_trashed;

use crate::pg_document_repo::PgDocumentRepo;
use documents_core::models::{
    CopyDocumentRepoArgs, CreateDocumentRepoArgs, EditDocumentRepoArgs, EmailImportRepoOutcome,
    FileTypeUpdate, GithubPullRequest, GithubPullRequestsResponse, ImportEmailAttachmentRepoArgs,
    InitialLinkShare, NewDocument, TeamTaskNumber,
};
use documents_core::ports::DocumentRepo;
use permissions_types::share_permission::team_share::{
    TeamShareGrant, TeamShareLevel, TeamShareRequest, authorize_team_share,
};

#[derive(Clone)]
struct SponsoredByOwner;

impl BotFacts for SponsoredByOwner {
    async fn sponsor(&self, _bot: bot_id::BotId) -> EntityRegistryResult<Option<Owner>> {
        Ok(Some(Owner::User(user_id(TEST_DOCUMENT_OWNER_ID))))
    }
}

type TestRepo = PgDocumentRepo<SponsoredByOwner>;

fn test_repo(pool: Pool<Postgres>) -> TestRepo {
    PgDocumentRepo::new(
        pool,
        OwnedEntityRegistrar::new(OwnerGrantPolicy::new(SponsoredByOwner)),
    )
}

#[derive(Clone)]
struct SponsoredByTeam(uuid::Uuid);

impl BotFacts for SponsoredByTeam {
    async fn sponsor(&self, _bot: bot_id::BotId) -> EntityRegistryResult<Option<Owner>> {
        Ok(Some(Owner::Team(self.0)))
    }
}

fn team_bot_repo(pool: Pool<Postgres>, team_id: uuid::Uuid) -> PgDocumentRepo<SponsoredByTeam> {
    let facts = SponsoredByTeam(team_id);
    PgDocumentRepo::new(
        pool,
        OwnedEntityRegistrar::new(OwnerGrantPolicy::new(facts)),
    )
}

async fn set_legacy_team_share(
    repo: &TestRepo,
    document_id: &str,
    enabled: bool,
) -> Result<documents_core::models::DocumentTeamShare, documents_core::models::DocumentError> {
    let facts = repo.get_team_share_facts(document_id).await?;
    let command = authorize_team_share(
        facts.owner.as_user(),
        &facts,
        TeamShareRequest {
            access_level: None,
            legacy_enabled: Some(enabled),
        },
        TeamShareLevel::Edit,
    )
    .map_err(|e| documents_core::models::DocumentError::BadRequest(e.to_string()))?
    .unwrap();
    repo.set_team_share(command).await
}

async fn set_comment_share(repo: &TestRepo) {
    let facts = repo.get_team_share_facts(TEST_DOCUMENT_ID).await.unwrap();
    let command = authorize_team_share(
        facts.owner.as_user(),
        &facts,
        TeamShareRequest {
            access_level: Some(Some(AccessLevel::Comment)),
            legacy_enabled: None,
        },
        TeamShareLevel::Edit,
    )
    .unwrap()
    .unwrap();
    repo.set_team_share(command).await.unwrap();
}

async fn team_edit_args(repo: &TestRepo, level: Option<AccessLevel>) -> EditDocumentRepoArgs {
    let facts = repo.get_team_share_facts(TEST_DOCUMENT_ID).await.unwrap();
    let command = authorize_team_share(
        facts.owner.as_user(),
        &facts,
        TeamShareRequest {
            access_level: Some(level),
            legacy_enabled: None,
        },
        TeamShareLevel::Edit,
    )
    .unwrap()
    .unwrap();
    EditDocumentRepoArgs {
        document_id: TEST_DOCUMENT_ID.to_string(),
        document_name: Some("team-edit".to_string()),
        project_id: None,
        share_permission: Some(UpdateSharePermissionRequestV2 {
            link_share: Some(Some(LinkShare::Team)),
            link_share_access_level: Some(Some(AccessLevel::Comment)),
            team_share_access_level: Some(level),
            channel_share_permissions: Some(vec![UpdateChannelSharePermission {
                operation: UpdateOperation::Add,
                channel_id: "c0000000-0000-0000-0000-000000000001".to_string(),
                access_level: Some(AccessLevel::View),
            }]),
        }),
        team_share: Some(command),
        revoke_non_owner_user_access: true,
        file_type: None,
    }
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn get_user_name_reads_the_name_a_user_set(pool: Pool<Postgres>) {
    sqlx::query!(
        "INSERT INTO macro_user_info (macro_user_id, first_name, last_name) VALUES ($1, 'Jacob', 'Beckerman')",
        uuid::Uuid::parse_str("a2222222-2222-2222-2222-222222222222").unwrap(),
    )
    .execute(&pool)
    .await
    .unwrap();
    let repo = test_repo(pool);
    assert_eq!(
        repo.get_user_name("macro|teammate1@user.com")
            .await
            .unwrap(),
        (Some("Jacob".to_owned()), Some("Beckerman".to_owned()))
    );
    // A user who never set a name has none.
    assert_eq!(
        repo.get_user_name("macro|teammate2@user.com")
            .await
            .unwrap(),
        (None, None)
    );
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn team_edit_exact_levels_omission_and_legacy_preservation(pool: Pool<Postgres>) {
    let repo = test_repo(pool.clone());
    let mut revision = 0;
    for level in [AccessLevel::Edit, AccessLevel::Comment, AccessLevel::View] {
        let args = team_edit_args(&repo, Some(level)).await;
        repo.edit_document(args).await.unwrap();
        revision += 1;
        let facts = repo.get_team_share_facts(TEST_DOCUMENT_ID).await.unwrap();
        assert_eq!(facts.revision, revision);
        assert_eq!(AccessLevel::from(facts.current.unwrap().level), level);
        let persisted = {
            use super::sql_types::AccessLevel;
            sqlx::query_scalar!(
                r#"SELECT sp.team_share_access_level AS "level: AccessLevel"
               FROM "SharePermission" sp JOIN "DocumentPermission" dp ON dp."sharePermissionId" = sp.id
               WHERE dp."documentId" = $1"#,
                TEST_DOCUMENT_ID,
            )
            .fetch_one(&pool)
            .await
            .unwrap()
        }
        .map(AccessLevel::from);
        assert_eq!(persisted, Some(level));
        let direct = AccessLevel::from({
            use super::sql_types::AccessLevel;
            sqlx::query_scalar!(
                r#"SELECT access_level AS "level: AccessLevel" FROM entity_access
               WHERE entity_id = $1 AND entity_type = 'document' AND source_type = 'team'
               AND source_id = $2 AND granted_from_project_id IS NULL"#,
                uuid::Uuid::parse_str(TEST_DOCUMENT_ID).unwrap(),
                TEST_TEAM_ID.to_string(),
            )
            .fetch_one(&pool)
            .await
            .unwrap()
        });
        assert_eq!(direct, level);
        set_legacy_team_share(&repo, TEST_DOCUMENT_ID, true)
            .await
            .unwrap();
        revision += 1;
        let facts = repo.get_team_share_facts(TEST_DOCUMENT_ID).await.unwrap();
        assert_eq!(facts.revision, revision);
        assert_eq!(AccessLevel::from(facts.current.unwrap().level), level);

        let mut args = team_edit_args(&repo, Some(level)).await;
        args.team_share = None;
        args.share_permission
            .as_mut()
            .unwrap()
            .team_share_access_level = None;
        repo.edit_document(args).await.unwrap();
        assert_eq!(
            repo.get_team_share_facts(TEST_DOCUMENT_ID).await.unwrap(),
            facts
        );
    }
    assert_eq!(
        repo.get_basic_document(TEST_DOCUMENT_ID)
            .await
            .unwrap()
            .document_name,
        "team-edit"
    );
    assert_eq!(
        share_permission_columns(&pool, TEST_DOCUMENT_ID)
            .await
            .link_share
            .as_deref(),
        Some("TEAM")
    );
    for _ in 0..2 {
        repo.edit_document(team_edit_args(&repo, None).await)
            .await
            .unwrap();
        revision += 1;
        let facts = repo.get_team_share_facts(TEST_DOCUMENT_ID).await.unwrap();
        assert!(facts.current.is_none());
        assert_eq!(facts.revision, revision);
        let remaining = sqlx::query_scalar!(
            r#"SELECT COUNT(*) as "count!" FROM entity_access
               WHERE entity_id = $1 AND entity_type = 'document' AND source_type = 'team'
                 AND granted_from_project_id IS NULL"#,
            uuid::Uuid::parse_str(TEST_DOCUMENT_ID).unwrap(),
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(remaining, 0);
    }
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn team_edit_stale_command_rolls_back_accompanying_changes(pool: Pool<Postgres>) {
    let repo = test_repo(pool.clone());
    let args = team_edit_args(&repo, Some(AccessLevel::View)).await;
    set_legacy_team_share(&repo, TEST_DOCUMENT_ID, true)
        .await
        .unwrap();
    let before = repo.get_basic_document(TEST_DOCUMENT_ID).await.unwrap();
    let facts = repo.get_team_share_facts(TEST_DOCUMENT_ID).await.unwrap();
    assert!(matches!(
        repo.edit_document(args).await,
        Err(documents_core::models::DocumentError::Conflict(_))
    ));
    assert_eq!(
        repo.get_basic_document(TEST_DOCUMENT_ID)
            .await
            .unwrap()
            .document_name,
        before.document_name
    );
    assert_eq!(
        repo.get_team_share_facts(TEST_DOCUMENT_ID).await.unwrap(),
        facts
    );
    assert_eq!(
        share_permission_columns(&pool, TEST_DOCUMENT_ID)
            .await
            .link_share
            .as_deref(),
        Some("PUBLIC")
    );
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn team_edit_channel_failure_rolls_back_metadata_permissions_and_grant(pool: Pool<Postgres>) {
    let repo = test_repo(pool.clone());
    insert_non_owner_user_access(&pool).await;
    let args = team_edit_args(&repo, Some(AccessLevel::View)).await;
    let before = repo.get_basic_document(TEST_DOCUMENT_ID).await.unwrap();
    let facts = repo.get_team_share_facts(TEST_DOCUMENT_ID).await.unwrap();
    sqlx::raw_sql(
        r#"
        CREATE FUNCTION reject_channel_share() RETURNS trigger LANGUAGE plpgsql AS $$
        BEGIN RAISE EXCEPTION 'injected channel failure'; END $$;
        CREATE TRIGGER reject_channel_share BEFORE INSERT ON "ChannelSharePermission"
        FOR EACH ROW EXECUTE FUNCTION reject_channel_share();
    "#,
    )
    .execute(&pool)
    .await
    .unwrap();
    assert!(repo.edit_document(args).await.is_err());
    assert_eq!(
        repo.get_basic_document(TEST_DOCUMENT_ID)
            .await
            .unwrap()
            .document_name,
        before.document_name
    );
    assert_eq!(
        repo.get_team_share_facts(TEST_DOCUMENT_ID).await.unwrap(),
        facts
    );
    assert_eq!(
        share_permission_columns(&pool, TEST_DOCUMENT_ID)
            .await
            .link_share
            .as_deref(),
        Some("PUBLIC")
    );
    assert_eq!(direct_user_access_sources(&pool).await.len(), 2);
    let team_grants = sqlx::query_scalar!(
        "SELECT COUNT(*) FROM entity_access WHERE entity_id = $1 AND source_type = 'team'",
        uuid::Uuid::parse_str(TEST_DOCUMENT_ID).unwrap(),
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(team_grants, Some(0));
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn inherited_team_grant_does_not_enable_explicit_toggle(pool: Pool<Postgres>) {
    let repo = test_repo(pool.clone());
    sqlx::query!(
        r#"INSERT INTO entity_access (entity_id, entity_type, source_id, source_type, access_level, granted_from_project_id)
           VALUES ($1, 'document', $2, 'team', 'owner', $3)"#,
        uuid::Uuid::parse_str(TEST_DOCUMENT_ID).unwrap(), TEST_TEAM_ID.to_string(),
        "d0000000-0000-0000-0000-100000000001",
    ).execute(&pool).await.unwrap();
    assert!(
        !repo
            .get_team_share(TEST_DOCUMENT_ID)
            .await
            .unwrap()
            .shared_with_team
    );
    set_legacy_team_share(&repo, TEST_DOCUMENT_ID, true)
        .await
        .unwrap();
    set_legacy_team_share(&repo, TEST_DOCUMENT_ID, false)
        .await
        .unwrap();
    assert!(
        !repo
            .get_team_share(TEST_DOCUMENT_ID)
            .await
            .unwrap()
            .shared_with_team
    );
    let inherited = sqlx::query_scalar!(
        "SELECT COUNT(*) FROM entity_access WHERE entity_id = $1 AND source_type = 'team' AND granted_from_project_id IS NOT NULL",
        uuid::Uuid::parse_str(TEST_DOCUMENT_ID).unwrap(),
    ).fetch_one(&pool).await.unwrap();
    assert_eq!(inherited, Some(1));
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn creation_team_consent_is_explicit_and_uses_owner_membership(pool: Pool<Postgres>) {
    let repo = test_repo(pool.clone());
    for subtype in [
        None,
        Some(document_sub_type::DocumentSubType::Task),
        Some(document_sub_type::DocumentSubType::Snippet),
    ] {
        let mut args = create_document_args(TEST_DOCUMENT_OWNER_ID, false, None);
        args.document.sub_type = subtype;
        let document = repo
            .create_document(args, md_share_permission())
            .await
            .unwrap();
        let facts = repo
            .get_team_share_facts(&document.document_id)
            .await
            .unwrap();
        assert_eq!(facts.current, None);
        assert_eq!(facts.revision, 0);
    }

    insert_second_team(&pool).await;
    let mut args = create_document_args(TEST_DOCUMENT_OWNER_ID, true, Some(SECOND_TEAM_ID));
    args.document.share_with_team = true;
    let document = repo
        .create_document(args, md_share_permission())
        .await
        .unwrap();
    let facts = repo
        .get_team_share_facts(&document.document_id)
        .await
        .unwrap();
    let grant = facts.current.unwrap();
    assert_eq!(grant.team_id, TEST_TEAM_ID);
    assert_eq!(grant.level, TeamShareLevel::Edit);
    assert_eq!(facts.revision, 1);
    assert_eq!(
        repo.get_team_task_metadata(&document.document_id)
            .await
            .unwrap()
            .unwrap()
            .team_id,
        SECOND_TEAM_ID
    );
    let level = AccessLevel::from({
        use super::sql_types::AccessLevel;
        sqlx::query_scalar!(
            r#"SELECT access_level AS "level: AccessLevel" FROM entity_access
        WHERE entity_id = $1 AND source_type = 'team' AND granted_from_project_id IS NULL"#,
            uuid::Uuid::parse_str(&document.document_id).unwrap(),
        )
        .fetch_one(&pool)
        .await
        .unwrap()
    });
    assert_eq!(level, AccessLevel::Edit);
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn team_bot_task_does_not_manage_the_sponsor_owner_grant_as_a_share(pool: Pool<Postgres>) {
    sqlx::query!(
        r#"
        INSERT INTO bots (id, kind, team_id, name, handle)
        VALUES ($1, 'owned', $2, 'Task bot', 'task-bot-owner')
        "#,
        bot_id::BotId::TEST_A.as_uuid(),
        TEST_TEAM_ID,
    )
    .execute(&pool)
    .await
    .unwrap();
    let repo = team_bot_repo(pool.clone(), TEST_TEAM_ID);
    let mut args = create_document_args(TEST_DOCUMENT_OWNER_ID, true, Some(TEST_TEAM_ID));
    args.owner = Owner::Bot(bot_id::BotId::TEST_A);
    args.document.share_with_team = true;

    let document = repo
        .create_document(args, md_share_permission())
        .await
        .unwrap();
    let facts = repo
        .get_team_share_facts(&document.document_id)
        .await
        .unwrap();
    assert_eq!(facts.current, None);
    assert_eq!(facts.revision, 0);
    assert_eq!(
        AccessLevel::from({
            use super::sql_types::AccessLevel;
            sqlx::query_scalar!(
                r#"
            SELECT access_level AS "level: AccessLevel"
            FROM entity_access
            WHERE entity_id = $1
              AND source_type = 'team'
              AND source_id = $2
              AND granted_from_project_id IS NULL
            "#,
                uuid::Uuid::parse_str(&document.document_id).unwrap(),
                TEST_TEAM_ID.to_string(),
            )
            .fetch_one(&pool)
            .await
            .unwrap()
        }),
        AccessLevel::Owner
    );
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn task_creation_failure_rolls_back_all_initialization(pool: Pool<Postgres>) {
    let repo = test_repo(pool.clone());
    let permissions_before = sqlx::query_scalar!(r#"SELECT COUNT(*) FROM "SharePermission""#)
        .fetch_one(&pool)
        .await
        .unwrap();
    let id = uuid::Uuid::new_v4();
    let mut args = create_document_args("macro|no-team@user.com", true, Some(TEST_TEAM_ID));
    args.document.id = Some(id);
    args.document.share_with_team = true;
    assert!(
        repo.create_document(args, md_share_permission())
            .await
            .is_err()
    );
    assert!(repo.get_document_metadata(&id.to_string()).await.is_err());
    assert_eq!(
        sqlx::query_scalar!(r#"SELECT COUNT(*) FROM "SharePermission""#)
            .fetch_one(&pool)
            .await
            .unwrap(),
        permissions_before
    );
    assert_eq!(
        sqlx::query_scalar!(
            "SELECT COUNT(*) FROM entity_access WHERE entity_id = $1",
            id
        )
        .fetch_one(&pool)
        .await
        .unwrap(),
        Some(0)
    );
    assert_eq!(count_entity_rows_for_id(&pool, &id.to_string()).await, 0);
    assert!(team_task_numbers(&pool, TEST_TEAM_ID).await.is_empty());

    sqlx::raw_sql(
        r#"
        CREATE FUNCTION reject_team_grant() RETURNS trigger LANGUAGE plpgsql AS $$
        BEGIN RAISE EXCEPTION 'injected team grant failure'; END $$;
        CREATE TRIGGER reject_team_grant BEFORE INSERT ON entity_access
        FOR EACH ROW WHEN (NEW.source_type = 'team') EXECUTE FUNCTION reject_team_grant();
    "#,
    )
    .execute(&pool)
    .await
    .unwrap();
    let mut args = create_document_args(TEST_DOCUMENT_OWNER_ID, true, Some(TEST_TEAM_ID));
    args.document.id = Some(id);
    args.document.share_with_team = true;
    assert!(
        repo.create_document(args, md_share_permission())
            .await
            .is_err()
    );
    assert!(repo.get_document_metadata(&id.to_string()).await.is_err());
    assert_eq!(
        sqlx::query_scalar!(r#"SELECT COUNT(*) FROM "SharePermission""#)
            .fetch_one(&pool)
            .await
            .unwrap(),
        permissions_before
    );
    assert_eq!(
        sqlx::query_scalar!(
            "SELECT COUNT(*) FROM entity_access WHERE entity_id = $1",
            id
        )
        .fetch_one(&pool)
        .await
        .unwrap(),
        Some(0)
    );
    assert_eq!(
        sqlx::query_scalar!(
            r#"SELECT COUNT(*) FROM "UserHistory" WHERE "itemId" = $1"#,
            id.to_string()
        )
        .fetch_one(&pool)
        .await
        .unwrap(),
        Some(0)
    );
    assert_eq!(
        sqlx::query_scalar!(
            r#"SELECT COUNT(*) FROM "DocumentInstance" WHERE "documentId" = $1"#,
            id.to_string()
        )
        .fetch_one(&pool)
        .await
        .unwrap(),
        Some(0)
    );
    assert_eq!(count_entity_rows_for_id(&pool, &id.to_string()).await, 0);
    assert!(team_task_numbers(&pool, TEST_TEAM_ID).await.is_empty());
}

const TEST_TEAM_ID: uuid::Uuid = uuid::uuid!("a0000000-0000-0000-0000-000000000001");
const SECOND_TEAM_ID: uuid::Uuid = uuid::uuid!("a0000000-0000-0000-0000-000000000002");
const TEST_DOCUMENT_ID: &str = "d0000000-0000-0000-0000-000000000001";
const TEST_DOCUMENT_OWNER_ID: &str = "macro|user@user.com";
const TEST_DOCUMENT_NON_OWNER_ID: &str = "macro|teammate1@user.com";

fn user_id(user_id: &str) -> macro_user_id::user_id::MacroUserIdStr<'static> {
    macro_user_id::user_id::MacroUserIdStr::parse_from_str(user_id)
        .unwrap()
        .into_owned()
}

fn create_document_args(
    user_id: &str,
    is_task: bool,
    team_id: Option<uuid::Uuid>,
) -> CreateDocumentRepoArgs {
    CreateDocumentRepoArgs {
        owner: Owner::User(self::user_id(user_id)),
        document: NewDocument {
            id: None,
            sha: "sha".to_string(),
            document_name: "task".to_string(),
            file_type: Some(shared_types::document::FileType::Md),
            project_id: None,
            team_id,
            share_with_team: false,
            created_at: None,
            updated_at: None,
            sub_type: is_task.then_some(document_sub_type::DocumentSubType::Task),
            skip_history: false,
            initial_link_share: InitialLinkShare::EntityDefault,
        },
    }
}

struct EntityRow {
    owner_type: String,
    owner_id: String,
    entity_type: String,
    deleted_at: Option<chrono::DateTime<chrono::Utc>>,
}

async fn fetch_entity_row(pool: &Pool<Postgres>, document_id: &str) -> EntityRow {
    let row = sqlx::query(
        r#"
        SELECT
            owner_type::text AS owner_type,
            owner_id,
            entity_type,
            deleted_at
        FROM entity
        WHERE id = $1
        "#,
    )
    .bind(uuid::Uuid::parse_str(document_id).unwrap())
    .fetch_one(pool)
    .await
    .unwrap();
    EntityRow {
        owner_type: row.get("owner_type"),
        owner_id: row.get("owner_id"),
        entity_type: row.get("entity_type"),
        deleted_at: row.get("deleted_at"),
    }
}

async fn count_entity_rows_for_id(pool: &Pool<Postgres>, document_id: &str) -> i64 {
    sqlx::query_scalar("SELECT COUNT(*) FROM entity WHERE id::text = $1")
        .bind(document_id)
        .fetch_one(pool)
        .await
        .unwrap()
}

/// The no-team default permission for an md document — the repo persists whatever
/// the domain layer resolved, so tests pass it explicitly.
fn md_share_permission() -> SharePermissionV2 {
    SharePermissionV2::new_document_share_permission(
        Some(shared_types::document::FileType::Md),
        None,
    )
}

async fn create_task_for_team(
    repo: &TestRepo,
    user_id: &str,
    team_id: uuid::Uuid,
) -> shared_types::document::DocumentMetadata {
    repo.create_document(
        create_document_args(user_id, true, Some(team_id)),
        md_share_permission(),
    )
    .await
    .unwrap()
}

async fn team_task_numbers(pool: &Pool<Postgres>, team_id: uuid::Uuid) -> Vec<i32> {
    sqlx::query(
        r#"
        SELECT task_num
        FROM team_task
        WHERE team_id = $1
        ORDER BY task_num
        "#,
    )
    .bind(team_id)
    .fetch_all(pool)
    .await
    .unwrap()
    .into_iter()
    .map(|row| row.try_get("task_num").unwrap())
    .collect()
}

fn short_id_for_document_id(document_id: &str) -> String {
    let uuid = macro_uuid::string_to_uuid(document_id).unwrap();
    macro_uuid::ShortUuidConverter::default().from_uuid(&uuid)
}

async fn insert_github_pr_task(
    pool: &Pool<Postgres>,
    github_key: &str,
    task_short_id: &str,
    created_at: chrono::DateTime<chrono::Utc>,
) {
    sqlx::query(
        r#"
        INSERT INTO github_pr_tasks (id, github_key, task_id, created_at, updated_at)
        VALUES ($1, $2, $3, $4, $4)
        "#,
    )
    .bind(uuid::Uuid::new_v4())
    .bind(github_key)
    .bind(task_short_id)
    .bind(created_at)
    .execute(pool)
    .await
    .unwrap();
}

#[derive(Debug, Eq, PartialEq)]
struct SharePermissionColumns {
    link_share: Option<String>,
    link_share_access_level: Option<String>,
    team_share_access_level: Option<AccessLevel>,
    team_share_team_id: Option<uuid::Uuid>,
}

struct StoredSharePermissionColumns {
    link_share: Option<String>,
    link_share_access_level: Option<String>,
    team_share_access_level: Option<super::sql_types::AccessLevel>,
    team_share_team_id: Option<uuid::Uuid>,
}

async fn share_permission_columns(
    pool: &Pool<Postgres>,
    document_id: &str,
) -> SharePermissionColumns {
    use super::sql_types::AccessLevel;
    let row = sqlx::query_as!(
        StoredSharePermissionColumns,
        r#"
        SELECT
            sp."linkShare" as "link_share?",
            sp."linkShareAccessLevel"::text as "link_share_access_level?",
            sp.team_share_access_level as "team_share_access_level?: AccessLevel",
            sp.team_share_team_id as "team_share_team_id?"
        FROM "SharePermission" sp
        JOIN "DocumentPermission" dp ON dp."sharePermissionId" = sp.id
        WHERE dp."documentId" = $1
        "#,
        document_id,
    )
    .fetch_one(pool)
    .await
    .unwrap();
    SharePermissionColumns {
        link_share: row.link_share,
        link_share_access_level: row.link_share_access_level,
        team_share_access_level: row
            .team_share_access_level
            .map(permissions_types::share_permission::access_level::AccessLevel::from),
        team_share_team_id: row.team_share_team_id,
    }
}

async fn insert_non_owner_user_access(pool: &Pool<Postgres>) {
    let document_id = macro_uuid::string_to_uuid(TEST_DOCUMENT_ID).unwrap();

    sqlx::query!(
        r#"
        INSERT INTO entity_access
            (entity_id, entity_type, source_id, source_type, access_level)
        VALUES ($1, 'document', $2, 'user', 'edit')
        "#,
        document_id,
        TEST_DOCUMENT_NON_OWNER_ID,
    )
    .execute(pool)
    .await
    .unwrap();
}

async fn direct_user_access_sources(pool: &Pool<Postgres>) -> Vec<String> {
    let document_id = macro_uuid::string_to_uuid(TEST_DOCUMENT_ID).unwrap();

    sqlx::query_scalar!(
        r#"
        SELECT source_id
        FROM entity_access
        WHERE entity_id = $1
          AND entity_type = 'document'
          AND source_type = 'user'
          AND granted_from_project_id IS NULL
        ORDER BY source_id
        "#,
        document_id,
    )
    .fetch_all(pool)
    .await
    .unwrap()
}

async fn insert_second_team(pool: &Pool<Postgres>) {
    sqlx::query(
        r#"
        INSERT INTO public."macro_user" ("id", "username", "email", "stripe_customer_id")
        VALUES ($1, 'other', 'other@user.com', 'stripe_id_other')
        ON CONFLICT DO NOTHING
        "#,
    )
    .bind(uuid::uuid!("a4444444-4444-4444-4444-444444444444"))
    .execute(pool)
    .await
    .unwrap();

    sqlx::query(
        r#"
        INSERT INTO public."User" ("id", "email", "stripeCustomerId", "organizationId", "macro_user_id")
        VALUES ('macro|other@user.com', 'other@user.com', 'stripe_id_other', 1, $1)
        ON CONFLICT DO NOTHING
        "#,
    )
    .bind(uuid::uuid!("a4444444-4444-4444-4444-444444444444"))
    .execute(pool)
    .await
    .unwrap();

    sqlx::query(
        r#"
        INSERT INTO public."team" ("id", "name", "owner_id")
        VALUES ($1, 'second-team', 'macro|other@user.com')
        ON CONFLICT DO NOTHING
        "#,
    )
    .bind(SECOND_TEAM_ID)
    .execute(pool)
    .await
    .unwrap();

    sqlx::query(
        r#"
        INSERT INTO public."team_user" ("user_id", "team_id", "team_role")
        VALUES ('macro|other@user.com', $1, 'owner')
        ON CONFLICT DO NOTHING
        "#,
    )
    .bind(SECOND_TEAM_ID)
    .execute(pool)
    .await
    .unwrap();
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn test_get_document_metadata(pool: Pool<Postgres>) {
    let repo = test_repo(pool);

    // Document exists
    let metadata = repo
        .get_document_metadata("d0000000-0000-0000-0000-000000000001")
        .await
        .unwrap();
    assert_eq!(metadata.document_id, "d0000000-0000-0000-0000-000000000001");
    assert_eq!(metadata.document_name, "test_document_name");
    assert_eq!(
        metadata.owner,
        Owner::from_principal_str("macro|user@user.com").unwrap()
    );
    assert_eq!(metadata.document_version_id, 1);
    assert_eq!(metadata.file_type, Some("txt".to_string()));

    // Document does not exist
    let result = repo.get_document_metadata("nonexistent").await;
    assert!(result.is_err());
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn test_get_basic_document(pool: Pool<Postgres>) {
    let repo = test_repo(pool);

    let basic = repo
        .get_basic_document("d0000000-0000-0000-0000-000000000001")
        .await
        .unwrap();
    assert_eq!(basic.document_id, "d0000000-0000-0000-0000-000000000001");
    assert_eq!(basic.document_name, "test_document_name");
    assert_eq!(
        basic.owner,
        Owner::from_principal_str("macro|user@user.com").unwrap()
    );
    assert_eq!(basic.file_type, Some("txt".to_string()));

    // Not found
    let result = repo.get_basic_document("nonexistent").await;
    assert!(result.is_err());
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn get_document_metadata_and_basic_document_decode_bot_and_team_owners(pool: Pool<Postgres>) {
    const BOT_OWNER: &str = "bot|00000000-0000-0000-0000-00000000a1a1";
    const TEAM_OWNER: &str = "00000000-0000-0000-0000-00000000a2a2";

    sqlx::query(
        r#"
        INSERT INTO "User" (id, email, macro_user_id)
        VALUES ($1, $2, $3), ($4, $5, $6)
        ON CONFLICT (id) DO NOTHING
        "#,
    )
    .bind(BOT_OWNER)
    .bind("bot-owner-fixture@example.com")
    .bind(uuid::Uuid::parse_str("a1111111-1111-1111-1111-111111111111").unwrap())
    .bind(TEAM_OWNER)
    .bind("team-owner-fixture@example.com")
    .bind(uuid::Uuid::parse_str("a2222222-2222-2222-2222-222222222222").unwrap())
    .execute(&pool)
    .await
    .unwrap();

    sqlx::query(r#"UPDATE "Document" SET owner = $1 WHERE id = $2"#)
        .bind(BOT_OWNER)
        .bind(TEST_DOCUMENT_ID)
        .execute(&pool)
        .await
        .unwrap();

    let repo = test_repo(pool.clone());
    let metadata = repo.get_document_metadata(TEST_DOCUMENT_ID).await.unwrap();
    assert_eq!(
        metadata.owner,
        Owner::from_principal_str(BOT_OWNER).unwrap()
    );
    let basic = repo.get_basic_document(TEST_DOCUMENT_ID).await.unwrap();
    assert_eq!(basic.owner, Owner::from_principal_str(BOT_OWNER).unwrap());

    sqlx::query(r#"UPDATE "Document" SET owner = $1 WHERE id = $2"#)
        .bind(TEAM_OWNER)
        .bind(TEST_DOCUMENT_ID)
        .execute(&pool)
        .await
        .unwrap();

    let metadata = repo.get_document_metadata(TEST_DOCUMENT_ID).await.unwrap();
    assert_eq!(
        metadata.owner,
        Owner::from_principal_str(TEAM_OWNER).unwrap()
    );
    let basic = repo.get_basic_document(TEST_DOCUMENT_ID).await.unwrap();
    assert_eq!(basic.owner, Owner::from_principal_str(TEAM_OWNER).unwrap());
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn test_soft_delete_document(pool: Pool<Postgres>) {
    let repo = test_repo(pool.clone());
    let document_id = TEST_DOCUMENT_ID;
    let mut transaction = pool.begin().await.unwrap();
    entity_registry_db_utils::insert_entity(
        &mut transaction,
        entity_registry_db_utils::NewEntityRecord::new(
            uuid::Uuid::parse_str(document_id).unwrap(),
            entity_registry_db_utils::RegisteredEntityType::Document,
            model_owner::Owner::User(user_id(TEST_DOCUMENT_OWNER_ID)),
        ),
    )
    .await
    .unwrap();
    transaction.commit().await.unwrap();

    repo.soft_delete_document(document_id).await.unwrap();

    let row = sqlx::query!(
        r#"SELECT "deletedAt"::timestamptz as deleted_at FROM "Document" WHERE id = $1"#,
        document_id
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(row.deleted_at.is_some());

    let entity = fetch_entity_row(&pool, document_id).await;
    assert!(entity.deleted_at.is_some());
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn create_document_keeps_the_dates_it_is_given(pool: Pool<Postgres>) {
    let repo = test_repo(pool.clone());
    let mut args = create_document_args(TEST_DOCUMENT_OWNER_ID, false, None);
    args.document.created_at = Some(
        chrono::DateTime::parse_from_rfc3339("2021-03-01T00:00:00Z")
            .unwrap()
            .to_utc(),
    );
    args.document.updated_at = Some(
        chrono::DateTime::parse_from_rfc3339("2024-02-01T00:00:00Z")
            .unwrap()
            .to_utc(),
    );
    let created = repo
        .create_document(args, md_share_permission())
        .await
        .unwrap();

    let row = sqlx::query!(
        r#"SELECT "createdAt"::text AS "created_at!", "updatedAt"::text AS "updated_at!" FROM "Document" WHERE id = $1"#,
        created.document_id,
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        (row.created_at.as_str(), row.updated_at.as_str()),
        ("2021-03-01 00:00:00", "2024-02-01 00:00:00")
    );
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn extend_project_dates_widens_the_project_and_those_above_it(pool: Pool<Postgres>) {
    // child_project sits in test_project_name.
    sqlx::query!(
        r#"
        UPDATE "Project"
        SET "createdAt" = '2026-01-01 00:00:00', "updatedAt" = '2026-02-01 00:00:00'
        WHERE id IN ('d0000000-0000-0000-0000-100000000001', 'd0000000-0000-0000-0000-100000000002')
        "#,
    )
    .execute(&pool)
    .await
    .unwrap();
    let repo = test_repo(pool.clone());

    // Inside the projects' span: nothing moves.
    repo.extend_project_dates(
        "d0000000-0000-0000-0000-100000000002",
        chrono::DateTime::parse_from_rfc3339("2026-01-10T00:00:00Z")
            .unwrap()
            .to_utc(),
        chrono::DateTime::parse_from_rfc3339("2026-01-20T00:00:00Z")
            .unwrap()
            .to_utc(),
    )
    .await
    .unwrap();
    // Wider: creation moves back and last edit forward, up the tree.
    repo.extend_project_dates(
        "d0000000-0000-0000-0000-100000000002",
        chrono::DateTime::parse_from_rfc3339("2021-03-01T00:00:00Z")
            .unwrap()
            .to_utc(),
        chrono::DateTime::parse_from_rfc3339("2026-03-01T00:00:00Z")
            .unwrap()
            .to_utc(),
    )
    .await
    .unwrap();

    let rows = sqlx::query!(
        r#"
        SELECT id, "createdAt"::text AS "created_at!", "updatedAt"::text AS "updated_at!"
        FROM "Project"
        WHERE id IN ('d0000000-0000-0000-0000-100000000001', 'd0000000-0000-0000-0000-100000000002')
        ORDER BY id
        "#,
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    let rows: Vec<(&str, &str, &str)> = rows
        .iter()
        .map(|row| {
            (
                row.id.as_str(),
                row.created_at.as_str(),
                row.updated_at.as_str(),
            )
        })
        .collect();
    assert_eq!(
        rows,
        vec![
            (
                "d0000000-0000-0000-0000-100000000001",
                "2021-03-01 00:00:00",
                "2026-03-01 00:00:00"
            ),
            (
                "d0000000-0000-0000-0000-100000000002",
                "2021-03-01 00:00:00",
                "2026-03-01 00:00:00"
            ),
        ]
    );
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn test_update_document_modified(pool: Pool<Postgres>) {
    let document_id = "d0000000-0000-0000-0000-000000000001";
    sqlx::query!(
        r#"
        UPDATE "Document"
        SET "updatedAt" = '2000-01-01 00:00:00'
        WHERE id = $1
        "#,
        document_id,
    )
    .execute(&pool)
    .await
    .unwrap();

    let repo = test_repo(pool);
    let before = repo
        .get_document_metadata(document_id)
        .await
        .unwrap()
        .updated_at
        .unwrap();

    repo.update_document_modified(document_id).await.unwrap();

    let after = repo
        .get_document_metadata(document_id)
        .await
        .unwrap()
        .updated_at
        .unwrap();
    assert!(after > before);
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn initial_notion_ready_preserves_source_dates_and_ordinary_edit_advances_time(
    pool: Pool<Postgres>,
) {
    use documents_core::content::{DocumentContent, DocumentContentLocation};

    let repo = test_repo(pool);
    let document = "d0000000-0000-0000-0000-000000000001";
    let source_edited = chrono::DateTime::parse_from_rfc3339("2019-03-02T12:00:00Z")
        .unwrap()
        .to_utc();
    let created = repo
        .get_document_metadata(document)
        .await
        .unwrap()
        .created_at;
    repo.set_document_content(document, DocumentContent::pending())
        .await
        .unwrap();

    repo.ready_imported_document(document, source_edited)
        .await
        .unwrap();

    let ready = repo.get_document_metadata(document).await.unwrap();
    assert_eq!(ready.created_at, created);
    assert_eq!(ready.updated_at, Some(source_edited));
    assert_eq!(
        repo.get_persisted_document_content(document).await.unwrap(),
        Some(DocumentContent::ready(DocumentContentLocation::SyncService))
    );

    repo.update_document_modified(document).await.unwrap();
    assert!(
        repo.ready_imported_document(document, source_edited)
            .await
            .is_err()
    );
    let edited = repo.get_document_metadata(document).await.unwrap();
    assert_eq!(edited.created_at, created);
    assert!(edited.updated_at.unwrap() > source_edited);
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn failed_content_keeps_its_reason_until_the_document_is_uploaded(pool: Pool<Postgres>) {
    use documents_core::content::{
        DocumentContent, DocumentContentFailure, DocumentContentLocation,
    };

    let repo = test_repo(pool.clone());
    let document = "d0000000-0000-0000-0000-000000000001";
    let failed = DocumentContent::failed(DocumentContentFailure::PasswordProtected);

    repo.set_document_content(document, failed.clone())
        .await
        .unwrap();
    assert_eq!(
        repo.get_persisted_document_content(document).await.unwrap(),
        Some(failed)
    );

    repo.mark_document_uploaded(document).await.unwrap();
    assert_eq!(
        repo.get_persisted_document_content(document).await.unwrap(),
        Some(DocumentContent::ready(DocumentContentLocation::Unknown))
    );

    for (state, failure) in [
        ("failed", None),
        ("ready", Some("damaged")),
        ("failed", Some("encrypted")),
    ] {
        let refused = sqlx::query(
            r#"UPDATE "Document" SET "contentState" = $2, "contentFailure" = $3 WHERE id = $1"#,
        )
        .bind(document)
        .bind(state)
        .bind(failure)
        .execute(&pool)
        .await;
        assert!(refused.is_err(), "{state} with {failure:?} was stored");
    }
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn an_import_readies_a_failed_document_without_its_reason(pool: Pool<Postgres>) {
    use documents_core::content::{
        DocumentContent, DocumentContentFailure, DocumentContentLocation,
    };

    let repo = test_repo(pool);
    let document = "d0000000-0000-0000-0000-000000000001";
    repo.set_document_content(
        document,
        DocumentContent::failed(DocumentContentFailure::Damaged),
    )
    .await
    .unwrap();

    repo.ready_imported_document(document, chrono::Utc::now())
        .await
        .unwrap();

    assert_eq!(
        repo.get_persisted_document_content(document).await.unwrap(),
        Some(DocumentContent::ready(DocumentContentLocation::SyncService))
    );
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn test_get_latest_document_version_id(pool: Pool<Postgres>) {
    let repo = test_repo(pool);

    let (version_id, _uploaded) = repo
        .get_latest_document_version_id("d0000000-0000-0000-0000-000000000001")
        .await
        .unwrap();
    assert_eq!(version_id, 1);
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn test_get_document_version_id(pool: Pool<Postgres>) {
    let repo = test_repo(pool);

    let (version_id, _uploaded) = repo
        .get_document_version_id("d0000000-0000-0000-0000-000000000001")
        .await
        .unwrap();
    assert_eq!(version_id, 1);
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn test_get_user_view_location(pool: Pool<Postgres>) {
    let repo = test_repo(pool);

    // No view location exists
    let location = repo
        .get_user_view_location(
            "macro|user@user.com",
            "d0000000-0000-0000-0000-000000000001",
        )
        .await
        .unwrap();
    assert!(location.is_none());
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn test_create_document_writes_link_share_fields(pool: Pool<Postgres>) {
    let repo = test_repo(pool.clone());
    let document = repo
        .create_document(
            create_document_args(TEST_DOCUMENT_OWNER_ID, false, None),
            SharePermissionV2::from_link_share_state(
                permissions_types::share_permission::LinkShareState::On {
                    scope: permissions_types::share_permission::LinkShare::Public,
                    level: permissions_types::share_permission::access_level::AccessLevel::Edit,
                },
            ),
        )
        .await
        .unwrap();

    let result = share_permission_columns(&pool, &document.document_id).await;

    assert_eq!(result.link_share.as_deref(), Some("PUBLIC"));
    assert_eq!(result.link_share_access_level.as_deref(), Some("edit"));
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn test_create_document_persists_resolved_team_share_permission(pool: Pool<Postgres>) {
    let repo = test_repo(pool.clone());
    let document = repo
        .create_document(
            create_document_args(TEST_DOCUMENT_OWNER_ID, false, None),
            SharePermissionV2::new_document_share_permission(
                Some(shared_types::document::FileType::Md),
                Some(TeamLinkShareDefault(Some(LinkShare::Team))),
            ),
        )
        .await
        .unwrap();

    let result = share_permission_columns(&pool, &document.document_id).await;

    assert_eq!(result.link_share.as_deref(), Some("TEAM"));
    assert_eq!(result.link_share_access_level.as_deref(), Some("edit"));
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn test_edit_document_name(pool: Pool<Postgres>) {
    let repo = test_repo(pool.clone());

    repo.edit_document(EditDocumentRepoArgs {
        team_share: None,
        document_id: "d0000000-0000-0000-0000-000000000001".to_string(),
        document_name: Some("new-name".to_string()),
        project_id: None,
        share_permission: None,
        revoke_non_owner_user_access: false,
        file_type: None,
    })
    .await
    .unwrap();

    let doc = repo
        .get_basic_document("d0000000-0000-0000-0000-000000000001")
        .await
        .unwrap();
    assert_eq!(doc.document_name, "new-name");
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn test_edit_document_set_file_type(pool: Pool<Postgres>) {
    let repo = test_repo(pool.clone());

    repo.edit_document(EditDocumentRepoArgs {
        document_id: "d0000000-0000-0000-0000-000000000001".to_string(),
        document_name: None,
        project_id: None,
        share_permission: None,
        revoke_non_owner_user_access: false,
        file_type: Some(FileTypeUpdate::Set(shared_types::document::FileType::Rs)),
        team_share: None,
    })
    .await
    .unwrap();

    let doc = repo
        .get_basic_document("d0000000-0000-0000-0000-000000000001")
        .await
        .unwrap();
    assert_eq!(doc.file_type, Some("rs".to_string()));
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn test_edit_document_clear_file_type(pool: Pool<Postgres>) {
    let repo = test_repo(pool.clone());

    repo.edit_document(EditDocumentRepoArgs {
        document_id: "d0000000-0000-0000-0000-000000000001".to_string(),
        document_name: None,
        project_id: None,
        share_permission: None,
        revoke_non_owner_user_access: false,
        file_type: Some(FileTypeUpdate::Clear),
        team_share: None,
    })
    .await
    .unwrap();

    let doc = repo
        .get_basic_document("d0000000-0000-0000-0000-000000000001")
        .await
        .unwrap();
    assert_eq!(doc.file_type, None);
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn test_edit_document_project(pool: Pool<Postgres>) {
    let repo = test_repo(pool.clone());

    repo.edit_document(EditDocumentRepoArgs {
        team_share: None,
        document_id: "d0000000-0000-0000-0000-000000000001".to_string(),
        document_name: None,
        project_id: Some("d0000000-0000-0000-0000-100000000001".to_string()),
        share_permission: None,
        revoke_non_owner_user_access: false,
        file_type: None,
    })
    .await
    .unwrap();

    let doc = repo
        .get_basic_document("d0000000-0000-0000-0000-000000000001")
        .await
        .unwrap();
    assert_eq!(
        doc.project_id,
        Some("d0000000-0000-0000-0000-100000000001".to_string())
    );
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn test_edit_document_remove_project(pool: Pool<Postgres>) {
    let repo = test_repo(pool.clone());

    // First set a project
    repo.edit_document(EditDocumentRepoArgs {
        team_share: None,
        document_id: "d0000000-0000-0000-0000-000000000001".to_string(),
        document_name: None,
        project_id: Some("d0000000-0000-0000-0000-100000000001".to_string()),
        share_permission: None,
        revoke_non_owner_user_access: false,
        file_type: None,
    })
    .await
    .unwrap();

    let doc = repo
        .get_basic_document("d0000000-0000-0000-0000-000000000001")
        .await
        .unwrap();
    assert_eq!(
        doc.project_id,
        Some("d0000000-0000-0000-0000-100000000001".to_string())
    );

    // Then remove it by passing empty string
    repo.edit_document(EditDocumentRepoArgs {
        team_share: None,
        document_id: "d0000000-0000-0000-0000-000000000001".to_string(),
        document_name: None,
        project_id: Some("".to_string()),
        share_permission: None,
        revoke_non_owner_user_access: false,
        file_type: None,
    })
    .await
    .unwrap();

    let doc = repo
        .get_basic_document("d0000000-0000-0000-0000-000000000001")
        .await
        .unwrap();
    assert_eq!(doc.project_id, None);
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn test_edit_document_public_to_null_revokes_non_owner_access(pool: Pool<Postgres>) {
    let repo = test_repo(pool.clone());
    insert_non_owner_user_access(&pool).await;

    repo.edit_document(EditDocumentRepoArgs {
        team_share: None,
        document_id: TEST_DOCUMENT_ID.to_string(),
        document_name: None,
        project_id: None,
        share_permission: Some(UpdateSharePermissionRequestV2 {
            link_share: Some(None),
            link_share_access_level: Some(None),
            team_share_access_level: None,
            channel_share_permissions: None,
        }),
        revoke_non_owner_user_access: true,
        file_type: None,
    })
    .await
    .unwrap();

    let result = share_permission_columns(&pool, TEST_DOCUMENT_ID).await;

    assert_eq!(result.link_share, None);
    assert_eq!(result.link_share_access_level, None);
    assert_eq!(
        direct_user_access_sources(&pool).await,
        vec![TEST_DOCUMENT_OWNER_ID.to_string()]
    );
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn test_edit_document_public_to_team_revokes_non_owner_access(pool: Pool<Postgres>) {
    let repo = test_repo(pool.clone());
    insert_non_owner_user_access(&pool).await;

    repo.edit_document(EditDocumentRepoArgs {
        team_share: None,
        document_id: TEST_DOCUMENT_ID.to_string(),
        document_name: None,
        project_id: None,
        share_permission: Some(UpdateSharePermissionRequestV2 {
            link_share: Some(Some(LinkShare::Team)),
            link_share_access_level: Some(Some(AccessLevel::Comment)),
            team_share_access_level: None,
            channel_share_permissions: None,
        }),
        revoke_non_owner_user_access: true,
        file_type: None,
    })
    .await
    .unwrap();

    let result = share_permission_columns(&pool, TEST_DOCUMENT_ID).await;

    assert_eq!(result.link_share.as_deref(), Some("TEAM"));
    assert_eq!(result.link_share_access_level.as_deref(), Some("comment"));
    assert_eq!(
        direct_user_access_sources(&pool).await,
        vec![TEST_DOCUMENT_OWNER_ID.to_string()]
    );
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn test_edit_document_omitted_link_share_does_not_revoke(pool: Pool<Postgres>) {
    let repo = test_repo(pool.clone());
    insert_non_owner_user_access(&pool).await;

    repo.edit_document(EditDocumentRepoArgs {
        document_id: TEST_DOCUMENT_ID.to_string(),
        document_name: None,
        project_id: None,
        share_permission: Some(UpdateSharePermissionRequestV2 {
            link_share: None,
            link_share_access_level: Some(Some(AccessLevel::Edit)),
            team_share_access_level: None,
            channel_share_permissions: None,
        }),
        team_share: None,
        revoke_non_owner_user_access: false,
        file_type: None,
    })
    .await
    .unwrap();

    let result = share_permission_columns(&pool, TEST_DOCUMENT_ID).await;

    assert_eq!(result.link_share.as_deref(), Some("PUBLIC"));
    assert_eq!(result.link_share_access_level.as_deref(), Some("edit"));

    repo.edit_document(EditDocumentRepoArgs {
        document_id: TEST_DOCUMENT_ID.to_string(),
        document_name: None,
        project_id: None,
        share_permission: Some(UpdateSharePermissionRequestV2 {
            link_share: None,
            link_share_access_level: Some(None),
            team_share_access_level: None,
            channel_share_permissions: None,
        }),
        team_share: None,
        revoke_non_owner_user_access: false,
        file_type: None,
    })
    .await
    .unwrap();

    let result = share_permission_columns(&pool, TEST_DOCUMENT_ID).await;
    assert_eq!(result.link_share.as_deref(), Some("PUBLIC"));
    assert_eq!(result.link_share_access_level, None);
    assert_eq!(
        direct_user_access_sources(&pool).await,
        vec![
            TEST_DOCUMENT_NON_OWNER_ID.to_string(),
            TEST_DOCUMENT_OWNER_ID.to_string(),
        ]
    );
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn test_edit_document_name_and_project(pool: Pool<Postgres>) {
    let repo = test_repo(pool.clone());
    insert_non_owner_user_access(&pool).await;

    repo.edit_document(EditDocumentRepoArgs {
        document_id: "d0000000-0000-0000-0000-000000000001".to_string(),
        document_name: Some("renamed".to_string()),
        team_share: None,
        project_id: Some("d0000000-0000-0000-0000-100000000001".to_string()),
        share_permission: Some(UpdateSharePermissionRequestV2 {
            link_share: Some(Some(LinkShare::Public)),
            link_share_access_level: Some(Some(AccessLevel::Edit)),
            team_share_access_level: None,
            channel_share_permissions: None,
        }),
        revoke_non_owner_user_access: false,
        file_type: None,
    })
    .await
    .unwrap();

    let doc = repo.get_basic_document(TEST_DOCUMENT_ID).await.unwrap();
    assert_eq!(doc.document_name, "renamed");
    assert_eq!(
        doc.project_id,
        Some("d0000000-0000-0000-0000-100000000001".to_string())
    );

    let result = share_permission_columns(&pool, TEST_DOCUMENT_ID).await;

    assert_eq!(result.link_share.as_deref(), Some("PUBLIC"));
    assert_eq!(result.link_share_access_level.as_deref(), Some("edit"));
    assert_eq!(
        direct_user_access_sources(&pool).await,
        vec![
            TEST_DOCUMENT_NON_OWNER_ID.to_string(),
            TEST_DOCUMENT_OWNER_ID.to_string(),
        ]
    );
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn test_share_with_team_creates_access_for_team_members(pool: Pool<Postgres>) {
    let repo = test_repo(pool.clone());

    set_comment_share(&repo).await;

    // The owner and team have independent direct access rows.
    let doc_uuid = macro_uuid::string_to_uuid("d0000000-0000-0000-0000-000000000001").unwrap();
    let rows = sqlx::query!(
        r#"
        SELECT source_id, access_level::text as "access_level"
        FROM entity_access
        WHERE entity_id = $1 AND entity_type = 'document'
        ORDER BY source_id
        "#,
        doc_uuid,
    )
    .fetch_all(&pool)
    .await
    .unwrap();

    assert_eq!(rows.len(), 2); // 1 owner and 1 team

    // Owner row should still be 'owner' (not downgraded)
    let owner_row = rows
        .iter()
        .find(|r| r.source_id == "macro|user@user.com")
        .unwrap();
    assert_eq!(owner_row.access_level, Some("owner".to_string()));

    // Teammates should have 'comment' access
    let t1 = rows
        .iter()
        .find(|r| r.source_id == "a0000000-0000-0000-0000-000000000001")
        .unwrap();
    assert_eq!(t1.access_level, Some("comment".to_string()));
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn test_get_team_ids_for_user_returns_empty_when_user_not_on_team(pool: Pool<Postgres>) {
    let repo = test_repo(pool);

    let team_ids = repo
        .get_team_ids_for_user("macro|no-team@user.com")
        .await
        .unwrap();

    assert!(team_ids.is_empty());
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn test_share_with_team_idempotent(pool: Pool<Postgres>) {
    let repo = test_repo(pool.clone());

    // Repeated consent advances revision without duplicating grants.
    set_comment_share(&repo).await;
    set_comment_share(&repo).await;
    assert_eq!(
        repo.get_team_share_facts(TEST_DOCUMENT_ID)
            .await
            .unwrap()
            .revision,
        2
    );

    let doc_uuid = macro_uuid::string_to_uuid("d0000000-0000-0000-0000-000000000001").unwrap();
    let count = sqlx::query_scalar!(
        r#"
        SELECT COUNT(*) as "count!"
        FROM entity_access
        WHERE entity_id = $1 AND entity_type = 'document'
        "#,
        doc_uuid,
    )
    .fetch_one(&pool)
    .await
    .unwrap();

    assert_eq!(count, 2); // owner + 1 team, no duplicates
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn test_team_share_roundtrip(pool: Pool<Postgres>) {
    let repo = test_repo(pool.clone());
    let document_id = "d0000000-0000-0000-0000-000000000001";

    // Unshared by default, but the owner's team resolves
    let state = repo.get_team_share(document_id).await.unwrap();
    assert_eq!(state.team_id, Some(TEST_TEAM_ID));
    assert!(!state.shared_with_team);

    // Share grants the team Edit access
    let state = set_legacy_team_share(&repo, document_id, true)
        .await
        .unwrap();
    assert_eq!(state.team_id, Some(TEST_TEAM_ID));
    assert!(state.shared_with_team);

    let doc_uuid = macro_uuid::string_to_uuid(document_id).unwrap();
    let team_row = sqlx::query!(
        r#"
        SELECT access_level::text as "access_level"
        FROM entity_access
        WHERE entity_id = $1 AND entity_type = 'document'
          AND source_type = 'team'
        "#,
        doc_uuid,
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(team_row.access_level, Some("edit".to_string()));

    let state = repo.get_team_share(document_id).await.unwrap();
    assert!(state.shared_with_team);

    // Unshare removes the team row
    let state = set_legacy_team_share(&repo, document_id, false)
        .await
        .unwrap();
    assert!(!state.shared_with_team);

    let count = sqlx::query_scalar!(
        r#"
        SELECT COUNT(*) as "count!"
        FROM entity_access
        WHERE entity_id = $1 AND entity_type = 'document'
          AND source_type = 'team'
        "#,
        doc_uuid,
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(count, 0);
}

async fn insert_untracked_team_grant(pool: &Pool<Postgres>, level: AccessLevel) {
    sqlx::query!(
        r#"INSERT INTO entity_access (entity_id, entity_type, source_id, source_type, access_level)
           VALUES ($1, 'document', $2, 'team', $3)"#,
        uuid::Uuid::parse_str(TEST_DOCUMENT_ID).unwrap(),
        TEST_TEAM_ID.to_string(),
        super::sql_types::AccessLevel::from(level) as _,
    )
    .execute(pool)
    .await
    .unwrap();
}

async fn direct_team_grant_levels(pool: &Pool<Postgres>) -> Vec<Option<String>> {
    sqlx::query_scalar!(
        r#"SELECT access_level::text FROM entity_access
           WHERE entity_id = $1 AND entity_type = 'document' AND source_type = 'team'
             AND granted_from_project_id IS NULL"#,
        uuid::Uuid::parse_str(TEST_DOCUMENT_ID).unwrap(),
    )
    .fetch_all(pool)
    .await
    .unwrap()
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn historical_team_grant_is_adopted_as_explicit_consent(pool: Pool<Postgres>) {
    let repo = test_repo(pool.clone());
    // A task shared before canonical state existed: a direct Comment grant, NULL level.
    insert_untracked_team_grant(&pool, AccessLevel::Comment).await;

    // Reading adopts the grant exactly once; a second read changes nothing.
    assert!(
        repo.get_team_share(TEST_DOCUMENT_ID)
            .await
            .unwrap()
            .shared_with_team
    );
    let facts = repo.get_team_share_facts(TEST_DOCUMENT_ID).await.unwrap();
    assert_eq!(
        facts.current,
        Some(TeamShareGrant {
            team_id: TEST_TEAM_ID,
            level: TeamShareLevel::Comment,
        })
    );
    assert_eq!(facts.revision, 1);
    assert_eq!(
        repo.get_team_share_facts(TEST_DOCUMENT_ID).await.unwrap(),
        facts
    );
    let columns = share_permission_columns(&pool, TEST_DOCUMENT_ID).await;
    assert_eq!(columns.team_share_access_level, Some(AccessLevel::Comment));
    assert_eq!(columns.team_share_team_id, Some(TEST_TEAM_ID));

    // The owner's legacy enable keeps the adopted level instead of conflicting.
    let state = set_legacy_team_share(&repo, TEST_DOCUMENT_ID, true)
        .await
        .unwrap();
    assert!(state.shared_with_team);
    let facts = repo.get_team_share_facts(TEST_DOCUMENT_ID).await.unwrap();
    assert_eq!(facts.revision, 2);
    assert_eq!(facts.current.unwrap().level, TeamShareLevel::Comment);
    assert_eq!(
        direct_team_grant_levels(&pool).await,
        vec![Some("comment".to_string())]
    );

    // Disabling removes the adopted grant like any managed grant.
    set_legacy_team_share(&repo, TEST_DOCUMENT_ID, false)
        .await
        .unwrap();
    assert!(
        !repo
            .get_team_share(TEST_DOCUMENT_ID)
            .await
            .unwrap()
            .shared_with_team
    );
    assert!(direct_team_grant_levels(&pool).await.is_empty());
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn untracked_grant_after_canonical_history_still_conflicts(pool: Pool<Postgres>) {
    let repo = test_repo(pool.clone());
    set_comment_share(&repo).await;
    set_legacy_team_share(&repo, TEST_DOCUMENT_ID, false)
        .await
        .unwrap();
    assert!(direct_team_grant_levels(&pool).await.is_empty());

    // A grant appearing after canonical history is an anomaly, not legacy consent.
    insert_untracked_team_grant(&pool, AccessLevel::Comment).await;
    assert!(
        !repo
            .get_team_share(TEST_DOCUMENT_ID)
            .await
            .unwrap()
            .shared_with_team
    );
    assert!(matches!(
        set_legacy_team_share(&repo, TEST_DOCUMENT_ID, true).await,
        Err(documents_core::models::DocumentError::Conflict(_))
    ));
    let facts = repo.get_team_share_facts(TEST_DOCUMENT_ID).await.unwrap();
    assert_eq!(facts.current, None);
    assert_eq!(facts.revision, 2);
    assert_eq!(
        direct_team_grant_levels(&pool).await,
        vec![Some("comment".to_string())]
    );
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn owner_level_historical_grant_is_not_adopted(pool: Pool<Postgres>) {
    let repo = test_repo(pool.clone());
    insert_untracked_team_grant(&pool, AccessLevel::Owner).await;

    // Owner is not a team-share level, so the row stays untracked and conflicts.
    assert!(
        !repo
            .get_team_share(TEST_DOCUMENT_ID)
            .await
            .unwrap()
            .shared_with_team
    );
    assert_eq!(
        repo.get_team_share_facts(TEST_DOCUMENT_ID)
            .await
            .unwrap()
            .revision,
        0
    );
    assert!(matches!(
        set_legacy_team_share(&repo, TEST_DOCUMENT_ID, true).await,
        Err(documents_core::models::DocumentError::Conflict(_))
    ));
    assert_eq!(
        direct_team_grant_levels(&pool).await,
        vec![Some("owner".to_string())]
    );
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn test_team_share_no_team_owner(pool: Pool<Postgres>) {
    let repo = test_repo(pool.clone());

    // Create a document owned by a user without a team
    let metadata = repo
        .create_document(
            create_document_args("macro|no-team@user.com", false, None),
            md_share_permission(),
        )
        .await
        .unwrap();

    let state = repo.get_team_share(&metadata.document_id).await.unwrap();
    assert_eq!(state.team_id, None);
    assert!(!state.shared_with_team);

    // Enabling fails without a team, but an explicit clear still succeeds.
    assert!(
        set_legacy_team_share(&repo, &metadata.document_id, true)
            .await
            .is_err()
    );
    let state = set_legacy_team_share(&repo, &metadata.document_id, false)
        .await
        .unwrap();
    assert_eq!(state.team_id, None);
    assert!(!state.shared_with_team);
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn test_share_with_team_skips_user_with_existing_direct_access(pool: Pool<Postgres>) {
    let repo = test_repo(pool.clone());

    let doc_uuid = macro_uuid::string_to_uuid("d0000000-0000-0000-0000-000000000001").unwrap();

    // Give teammate1 direct user-sourced edit access before team sharing
    sqlx::query!(
        r#"
        INSERT INTO entity_access
            (entity_id, entity_type, source_id, source_type, access_level)
        VALUES ($1, 'document', 'macro|teammate1@user.com', 'user', 'edit')
        "#,
        doc_uuid,
    )
    .execute(&pool)
    .await
    .unwrap();

    set_comment_share(&repo).await;

    // teammate1 should still have just their original edit row, not a second comment row
    let rows = sqlx::query!(
        r#"
        SELECT access_level::text as "access_level"
        FROM entity_access
        WHERE entity_id = $1 AND entity_type = 'document'
          AND source_id = 'macro|teammate1@user.com' AND source_type = 'user'
        "#,
        doc_uuid,
    )
    .fetch_all(&pool)
    .await
    .unwrap();

    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].access_level, Some("edit".to_string()));
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn test_share_with_owner_team(pool: Pool<Postgres>) {
    let repo = test_repo(pool.clone());

    set_comment_share(&repo).await;

    let doc_uuid = macro_uuid::string_to_uuid("d0000000-0000-0000-0000-000000000001").unwrap();
    let rows = sqlx::query!(
        r#"
        SELECT source_id, access_level::text as "access_level"
        FROM entity_access
        WHERE entity_id = $1 AND entity_type = 'document'
        ORDER BY source_id
        "#,
        doc_uuid,
    )
    .fetch_all(&pool)
    .await
    .unwrap();

    // Owner keeps their original owner row (no duplicate), teammates get comment
    assert_eq!(rows.len(), 2);

    let owner = rows
        .iter()
        .find(|r| r.source_id == "macro|user@user.com")
        .unwrap();
    assert_eq!(owner.access_level, Some("owner".to_string()));

    let t1 = rows
        .iter()
        .find(|r| r.source_id == "a0000000-0000-0000-0000-000000000001")
        .unwrap();
    assert_eq!(t1.access_level, Some("comment".to_string()));
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn test_create_first_task_assigns_team_task_id_one(pool: Pool<Postgres>) {
    let repo = test_repo(pool.clone());

    let metadata = create_task_for_team(&repo, "macro|user@user.com", TEST_TEAM_ID).await;
    let task_metadata = repo
        .get_team_task_metadata(&metadata.document_id)
        .await
        .unwrap()
        .unwrap();

    assert_eq!(task_metadata.team_id, TEST_TEAM_ID);
    assert_eq!(task_metadata.task_num, 1);
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn test_get_team_task_number_names_the_team_slug(pool: Pool<Postgres>) {
    sqlx::query!("UPDATE team SET slug = 'ENG' WHERE id = $1", TEST_TEAM_ID)
        .execute(&pool)
        .await
        .unwrap();
    let repo = test_repo(pool);
    let task = create_task_for_team(&repo, "macro|user@user.com", TEST_TEAM_ID).await;

    assert_eq!(
        repo.get_team_task_number(&task.document_id).await.unwrap(),
        Some(TeamTaskNumber {
            team_slug: "ENG".to_string(),
            task_num: 1,
        })
    );
    assert_eq!(
        repo.get_team_task_number(TEST_DOCUMENT_ID).await.unwrap(),
        None
    );
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn test_get_document_id_by_team_task_number(pool: Pool<Postgres>) {
    insert_second_team(&pool).await;
    let repo = test_repo(pool);

    let first_team_task = create_task_for_team(&repo, "macro|user@user.com", TEST_TEAM_ID).await;
    let second_team_task =
        create_task_for_team(&repo, "macro|other@user.com", SECOND_TEAM_ID).await;

    assert_eq!(
        repo.get_document_id_by_team_task_number(&TEST_TEAM_ID, 1)
            .await
            .unwrap(),
        Some(first_team_task.document_id)
    );
    assert_eq!(
        repo.get_document_id_by_team_task_number(&SECOND_TEAM_ID, 1)
            .await
            .unwrap(),
        Some(second_team_task.document_id)
    );
    assert_eq!(
        repo.get_document_id_by_team_task_number(&TEST_TEAM_ID, 2)
            .await
            .unwrap(),
        None
    );
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn test_create_multiple_tasks_same_team_assigns_sequence(pool: Pool<Postgres>) {
    let repo = test_repo(pool.clone());

    for _ in 0..3 {
        create_task_for_team(&repo, "macro|user@user.com", TEST_TEAM_ID).await;
    }

    assert_eq!(team_task_numbers(&pool, TEST_TEAM_ID).await, vec![1, 2, 3]);
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn test_create_tasks_different_teams_have_independent_sequences(pool: Pool<Postgres>) {
    insert_second_team(&pool).await;
    let repo = test_repo(pool.clone());

    create_task_for_team(&repo, "macro|user@user.com", TEST_TEAM_ID).await;
    create_task_for_team(&repo, "macro|user@user.com", TEST_TEAM_ID).await;
    create_task_for_team(&repo, "macro|other@user.com", SECOND_TEAM_ID).await;

    assert_eq!(team_task_numbers(&pool, TEST_TEAM_ID).await, vec![1, 2]);
    assert_eq!(team_task_numbers(&pool, SECOND_TEAM_ID).await, vec![1]);
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn test_concurrent_task_creates_same_team_get_unique_numbers(pool: Pool<Postgres>) {
    let repo = test_repo(pool.clone());
    let mut handles = Vec::new();

    for _ in 0..8 {
        let repo = repo.clone();
        handles.push(tokio::spawn(async move {
            create_task_for_team(&repo, "macro|user@user.com", TEST_TEAM_ID).await;
        }));
    }

    for handle in handles {
        handle.await.unwrap();
    }

    assert_eq!(
        team_task_numbers(&pool, TEST_TEAM_ID).await,
        (1..=8).collect::<Vec<_>>()
    );
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn test_non_task_document_does_not_create_team_task_row(pool: Pool<Postgres>) {
    let repo = test_repo(pool);

    let metadata = repo
        .create_document(
            create_document_args("macro|user@user.com", false, Some(TEST_TEAM_ID)),
            md_share_permission(),
        )
        .await
        .unwrap();

    assert!(
        repo.get_team_task_metadata(&metadata.document_id)
            .await
            .unwrap()
            .is_none()
    );
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn test_task_without_team_id_does_not_create_team_task_row(pool: Pool<Postgres>) {
    let repo = test_repo(pool);

    let metadata = repo
        .create_document(
            create_document_args("macro|user@user.com", true, None),
            md_share_permission(),
        )
        .await
        .unwrap();

    assert!(
        repo.get_team_task_metadata(&metadata.document_id)
            .await
            .unwrap()
            .is_none()
    );
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn test_deleting_document_cascades_team_task_row(pool: Pool<Postgres>) {
    let repo = test_repo(pool.clone());
    let metadata = create_task_for_team(&repo, "macro|user@user.com", TEST_TEAM_ID).await;

    repo.delete_document_by_id(&metadata.document_id)
        .await
        .unwrap();

    let count: i64 = sqlx::query(
        r#"
        SELECT COUNT(*) AS count
        FROM team_task
        WHERE document_id = $1
        "#,
    )
    .bind(&metadata.document_id)
    .fetch_one(&pool)
    .await
    .unwrap()
    .try_get("count")
    .unwrap();

    assert_eq!(count, 0);
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn test_delete_document_by_id_removes_entity_row(pool: Pool<Postgres>) {
    let repo = test_repo(pool.clone());
    let document_id = TEST_DOCUMENT_ID;
    let mut transaction = pool.begin().await.unwrap();
    entity_registry_db_utils::insert_entity(
        &mut transaction,
        entity_registry_db_utils::NewEntityRecord::new(
            uuid::Uuid::parse_str(document_id).unwrap(),
            entity_registry_db_utils::RegisteredEntityType::Document,
            model_owner::Owner::User(user_id(TEST_DOCUMENT_OWNER_ID)),
        ),
    )
    .await
    .unwrap();
    transaction.commit().await.unwrap();

    repo.delete_document_by_id(document_id).await.unwrap();

    assert_eq!(count_entity_rows_for_id(&pool, document_id).await, 0);
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn test_copying_task_allocates_new_team_task_number(pool: Pool<Postgres>) {
    let repo = test_repo(pool.clone());
    let original = create_task_for_team(&repo, "macro|user@user.com", TEST_TEAM_ID).await;

    let copied = repo
        .copy_document(
            CopyDocumentRepoArgs {
                original_document: original,
                owner: Owner::User(user_id("macro|user@user.com")),
                document_name: "copied task".to_string(),
                file_type: Some(shared_types::document::FileType::Md),
                team_id: Some(TEST_TEAM_ID),
            },
            md_share_permission(),
        )
        .await
        .unwrap();

    let copied_task_metadata = repo
        .get_team_task_metadata(&copied.document_id)
        .await
        .unwrap()
        .unwrap();

    assert_eq!(copied_task_metadata.task_num, 2);
    assert_eq!(team_task_numbers(&pool, TEST_TEAM_ID).await, vec![1, 2]);
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn test_get_branch_name_context_prefers_github_and_team_task(pool: Pool<Postgres>) {
    let repo = test_repo(pool.clone());
    sqlx::query!(
        r#"
        UPDATE team
        SET slug = 'ENG'
        WHERE id = $1
        "#,
        TEST_TEAM_ID,
    )
    .execute(&pool)
    .await
    .unwrap();

    sqlx::query!(
        r#"
        INSERT INTO github_links (id, macro_id, fusionauth_user_id, github_username, github_user_id)
        VALUES ($1, 'macro|user@user.com', $2, 'octocat', '12345')
        "#,
        uuid::uuid!("b0000000-0000-0000-0000-000000000001"),
        uuid::uuid!("b0000000-0000-0000-0000-000000000002"),
    )
    .execute(&pool)
    .await
    .unwrap();

    let task = create_task_for_team(&repo, "macro|user@user.com", TEST_TEAM_ID).await;
    let context = repo
        .get_branch_name_context(&task.document_id, "macro|user@user.com")
        .await
        .unwrap();

    assert_eq!(context.user_email, "user@user.com");
    assert_eq!(context.github_username, Some("octocat".to_string()));
    assert_eq!(context.team_slug, Some("ENG".to_string()));
    assert_eq!(context.team_task_id, Some(1));
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn test_get_branch_name_context_falls_back_for_unknown_user(pool: Pool<Postgres>) {
    let repo = test_repo(pool);

    let context = repo
        .get_branch_name_context(
            "d0000000-0000-0000-0000-000000000001",
            "macro|no-team@user.com",
        )
        .await
        .unwrap();

    assert_eq!(context.user_email, "no-team@user.com");
    assert_eq!(context.github_username, None);
    assert_eq!(context.team_slug, None);
    assert_eq!(context.team_task_id, None);
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn test_get_github_pull_request_keys_orders_and_parses(pool: Pool<Postgres>) {
    let repo = test_repo(pool.clone());
    let task = create_task_for_team(&repo, "macro|user@user.com", TEST_TEAM_ID).await;
    let other_task = create_task_for_team(&repo, "macro|user@user.com", TEST_TEAM_ID).await;
    let task_short_id = short_id_for_document_id(&task.document_id);
    let other_task_short_id = short_id_for_document_id(&other_task.document_id);
    let created_at = chrono::DateTime::parse_from_rfc3339("2026-01-01T00:00:00Z")
        .unwrap()
        .with_timezone(&chrono::Utc);

    insert_github_pr_task(&pool, "not-a-github-pr-key", &task_short_id, created_at).await;
    insert_github_pr_task(
        &pool,
        "macro/macro/pull/10",
        &task_short_id,
        created_at + chrono::Duration::seconds(1),
    )
    .await;
    insert_github_pr_task(
        &pool,
        "macro/api/pull/5",
        &task_short_id,
        created_at + chrono::Duration::seconds(1),
    )
    .await;
    insert_github_pr_task(
        &pool,
        "macro/macro/pull/20",
        &task_short_id,
        created_at + chrono::Duration::seconds(2),
    )
    .await;
    insert_github_pr_task(&pool, "other/repo/pull/1", &other_task_short_id, created_at).await;

    let github_keys = repo
        .get_task_github_pull_request_keys(&task_short_id)
        .await
        .unwrap();
    assert_eq!(
        github_keys,
        vec![
            "not-a-github-pr-key".to_string(),
            "macro/api/pull/5".to_string(),
            "macro/macro/pull/10".to_string(),
            "macro/macro/pull/20".to_string(),
        ]
    );

    let response = GithubPullRequestsResponse::from_github_keys(github_keys);
    assert_eq!(
        response.pull_requests,
        vec![
            GithubPullRequest {
                github_key: "macro/api/pull/5".to_string(),
                owner: "macro".to_string(),
                repo: "api".to_string(),
                number: 5,
                url: "https://github.com/macro/api/pull/5".to_string(),
                display_name: "macro/api#5".to_string(),
                foreign_entity_id: None,
                name: None,
                status: None,
                additions: None,
                deletions: None,
                comments: None,
                checks: None,
            },
            GithubPullRequest {
                github_key: "macro/macro/pull/10".to_string(),
                owner: "macro".to_string(),
                repo: "macro".to_string(),
                number: 10,
                url: "https://github.com/macro/macro/pull/10".to_string(),
                display_name: "macro/macro#10".to_string(),
                foreign_entity_id: None,
                name: None,
                status: None,
                additions: None,
                deletions: None,
                comments: None,
                checks: None,
            },
            GithubPullRequest {
                github_key: "macro/macro/pull/20".to_string(),
                owner: "macro".to_string(),
                repo: "macro".to_string(),
                number: 20,
                url: "https://github.com/macro/macro/pull/20".to_string(),
                display_name: "macro/macro#20".to_string(),
                foreign_entity_id: None,
                name: None,
                status: None,
                additions: None,
                deletions: None,
                comments: None,
                checks: None,
            },
        ]
    );
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn test_edit_document_channel_share_creates_user_item_access(pool: Pool<Postgres>) {
    let repo = test_repo(pool.clone());
    let channel_id = "c0000000-0000-0000-0000-000000000001";

    repo.edit_document(EditDocumentRepoArgs {
        team_share: None,
        document_id: "d0000000-0000-0000-0000-000000000001".to_string(),
        document_name: None,
        project_id: None,
        share_permission: Some(UpdateSharePermissionRequestV2 {
            link_share: None,
            link_share_access_level: None,
            team_share_access_level: None,
            channel_share_permissions: Some(vec![UpdateChannelSharePermission {
                operation: UpdateOperation::Add,
                channel_id: channel_id.to_string(),
                access_level: Some(AccessLevel::View),
            }]),
        }),
        revoke_non_owner_user_access: false,
        file_type: None,
    })
    .await
    .unwrap();

    // Verify ChannelSharePermission was created
    let csp_count = sqlx::query_scalar!(
        r#"
        SELECT COUNT(*) as "count!"
        FROM "ChannelSharePermission"
        WHERE "channel_id" = $1::text
        "#,
        channel_id,
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        csp_count, 1,
        "Should have created one ChannelSharePermission"
    );

    // Verify entity_access rows were created for the channel
    let doc_uuid = macro_uuid::string_to_uuid("d0000000-0000-0000-0000-000000000001").unwrap();

    let access_rows = sqlx::query!(
        r#"
        SELECT source_id, access_level::text as "access_level", source_type::text as "source_type"
        FROM entity_access
        WHERE entity_id = $1
          AND entity_type = 'document'
          AND source_id = $2
          AND source_type = 'channel'
        "#,
        doc_uuid,
        channel_id,
    )
    .fetch_all(&pool)
    .await
    .unwrap();

    assert_eq!(
        access_rows.len(),
        1,
        "Channel should have one entity_access row"
    );

    assert_eq!(access_rows[0].access_level, Some("view".to_string()));
    assert_eq!(access_rows[0].source_id, channel_id);
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn test_edit_document_channel_share_idempotent(pool: Pool<Postgres>) {
    let repo = test_repo(pool.clone());
    let channel_id = "c0000000-0000-0000-0000-000000000001";

    let make_args = || EditDocumentRepoArgs {
        team_share: None,
        document_id: "d0000000-0000-0000-0000-000000000001".to_string(),
        document_name: None,
        project_id: None,
        share_permission: Some(UpdateSharePermissionRequestV2 {
            link_share: None,
            link_share_access_level: None,
            team_share_access_level: None,
            channel_share_permissions: Some(vec![UpdateChannelSharePermission {
                operation: UpdateOperation::Add,
                channel_id: channel_id.to_string(),
                access_level: Some(AccessLevel::View),
            }]),
        }),
        revoke_non_owner_user_access: false,
        file_type: None,
    };

    // Call twice — second call should upsert without duplicates
    repo.edit_document(make_args()).await.unwrap();
    repo.edit_document(make_args()).await.unwrap();

    let doc_uuid = macro_uuid::string_to_uuid("d0000000-0000-0000-0000-000000000001").unwrap();
    let count = sqlx::query_scalar!(
        r#"
        SELECT COUNT(*) as "count!"
        FROM entity_access
        WHERE entity_id = $1
          AND entity_type = 'document'
          AND source_id = $2
          AND source_type = 'channel'
        "#,
        doc_uuid,
        channel_id,
    )
    .fetch_one(&pool)
    .await
    .unwrap();

    assert_eq!(
        count, 1,
        "Should still have exactly 1 channel row after idempotent upsert"
    );
}
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn test_get_project_name(pool: Pool<Postgres>) {
    let repo = test_repo(pool);

    let name = repo
        .get_project_name("d0000000-0000-0000-0000-100000000001")
        .await
        .unwrap();
    assert_eq!(name, "test_project_name");

    let result = repo.get_project_name("nonexistent").await;
    assert!(result.is_err());
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn test_get_project_children(pool: Pool<Postgres>) {
    let repo = test_repo(pool);

    let children = repo
        .get_project_children("d0000000-0000-0000-0000-100000000001")
        .await
        .unwrap();

    assert_eq!(children.len(), 2);

    let has_doc = children.iter().any(|e| {
        e.entity_type == EntityType::Document
            && e.entity_id == "d0000000-0000-0000-0000-000000000003"
    });
    assert!(has_doc, "should include the child document");

    let has_sub_project = children.iter().any(|e| {
        e.entity_type == EntityType::Project
            && e.entity_id == "d0000000-0000-0000-0000-100000000002"
    });
    assert!(has_sub_project, "should include the sub-project");
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn test_get_project_children_empty(pool: Pool<Postgres>) {
    let repo = test_repo(pool);

    let children = repo
        .get_project_children("d0000000-0000-0000-0000-100000000002")
        .await
        .unwrap();

    assert!(children.is_empty());
}

fn pdf_share_permission() -> SharePermissionV2 {
    SharePermissionV2::new_document_share_permission(
        Some(shared_types::document::FileType::Pdf),
        None,
    )
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn email_import_does_not_initialize_team_consent(pool: Pool<Postgres>) {
    let repo = test_repo(pool.clone());
    let attachments = insert_email_attachments(&pool, 1).await;
    let mut args = import_email_document_args(TEST_DOCUMENT_OWNER_ID, "import", attachments[0]);
    args.document.share_with_team = true;
    let mut permission = pdf_share_permission();
    permission.team_share_access_level = Some(AccessLevel::Edit);
    let EmailImportRepoOutcome::Created(document) = repo
        .import_email_attachment_document(args, permission)
        .await
        .unwrap()
    else {
        panic!("expected a new import");
    };
    let facts = repo
        .get_team_share_facts(&document.document_id)
        .await
        .unwrap();
    assert_eq!(facts.current, None);
    assert_eq!(facts.revision, 0);
    assert_eq!(
        sqlx::query_scalar!(
            r#"SELECT COUNT(*) AS "count!" FROM "UserHistory" WHERE "itemId" = $1"#,
            document.document_id,
        )
        .fetch_one(&pool)
        .await
        .unwrap(),
        0
    );
    assert_eq!(
        sqlx::query_scalar!(
            r#"
            SELECT COUNT(*) AS "count!"
            FROM "ItemLastAccessed"
            WHERE item_id = $1 AND item_type = 'document'
            "#,
            document.document_id,
        )
        .fetch_one(&pool)
        .await
        .unwrap(),
        0
    );
}

fn import_email_document_args(
    owner: &str,
    sha: &str,
    email_attachment_id: uuid::Uuid,
) -> ImportEmailAttachmentRepoArgs {
    ImportEmailAttachmentRepoArgs {
        email_attachment_id,
        owner: user_id(owner),
        document: NewDocument {
            id: None,
            sha: sha.to_string(),
            document_name: "contract".to_string(),
            file_type: Some(shared_types::document::FileType::Pdf),
            project_id: None,
            team_id: None,
            share_with_team: false,
            created_at: None,
            updated_at: None,
            sub_type: None,
            skip_history: true,
            initial_link_share: InitialLinkShare::EntityDefault,
        },
    }
}

async fn insert_email_attachments(pool: &Pool<Postgres>, count: usize) -> Vec<uuid::Uuid> {
    let link_id = uuid::Uuid::new_v4();
    let contact_id = uuid::Uuid::new_v4();
    let thread_id = uuid::Uuid::new_v4();
    let message_id = uuid::Uuid::new_v4();

    sqlx::query(
        r#"
        INSERT INTO email_links (id, macro_id, fusionauth_user_id, email_address, provider, is_sync_active)
        VALUES ($1, $2, $3, $4, 'GMAIL', true)
        "#,
    )
    .bind(link_id)
    .bind(TEST_DOCUMENT_OWNER_ID)
    .bind(TEST_DOCUMENT_OWNER_ID)
    .bind("user@user.com")
    .execute(pool)
    .await
    .unwrap();

    sqlx::query(
        r#"
        INSERT INTO email_contacts (id, link_id, email_address)
        VALUES ($1, $2, 'sender@example.com')
        "#,
    )
    .bind(contact_id)
    .bind(link_id)
    .execute(pool)
    .await
    .unwrap();

    sqlx::query(
        r#"
        INSERT INTO email_threads (id, link_id, inbox_visible, is_read)
        VALUES ($1, $2, true, false)
        "#,
    )
    .bind(thread_id)
    .bind(link_id)
    .execute(pool)
    .await
    .unwrap();

    sqlx::query(
        r#"
        INSERT INTO email_messages (
            id, thread_id, link_id, provider_id, is_sent, from_contact_id,
            internal_date_ts, has_attachments, is_read, is_starred, is_draft
        )
        VALUES ($1, $2, $3, $4, false, $5, NOW(), true, false, false, false)
        "#,
    )
    .bind(message_id)
    .bind(thread_id)
    .bind(link_id)
    .bind(format!("provider-msg-{message_id}"))
    .bind(contact_id)
    .execute(pool)
    .await
    .unwrap();

    let mut ids = Vec::with_capacity(count);
    for i in 0..count {
        let attachment_id = uuid::Uuid::new_v4();
        sqlx::query(
            r#"
            INSERT INTO email_attachments (
                id, message_id, provider_attachment_id, filename, mime_type, size_bytes
            )
            VALUES ($1, $2, $3, $4, 'application/pdf', 1024)
            "#,
        )
        .bind(attachment_id)
        .bind(message_id)
        .bind(format!("provider-att-{i}"))
        .bind(format!("contract-{i}.pdf"))
        .execute(pool)
        .await
        .unwrap();
        ids.push(attachment_id);
    }
    ids
}

async fn document_email_rows(pool: &Pool<Postgres>, document_id: &str) -> Vec<uuid::Uuid> {
    sqlx::query_scalar::<_, uuid::Uuid>(
        r#"SELECT email_attachment_id FROM document_email WHERE document_id = $1 ORDER BY email_attachment_id"#,
    )
    .bind(document_id)
    .fetch_all(pool)
    .await
    .unwrap()
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn test_import_email_attachment_reuses_document_by_sha(pool: Pool<Postgres>) {
    let repo = test_repo(pool.clone());
    let attachments = insert_email_attachments(&pool, 2).await;
    let sha = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

    let first = repo
        .import_email_attachment_document(
            import_email_document_args(TEST_DOCUMENT_OWNER_ID, sha, attachments[0]),
            pdf_share_permission(),
        )
        .await
        .unwrap();
    let second = repo
        .import_email_attachment_document(
            import_email_document_args(TEST_DOCUMENT_OWNER_ID, sha, attachments[1]),
            pdf_share_permission(),
        )
        .await
        .unwrap();

    assert!(matches!(first, EmailImportRepoOutcome::Created(_)));
    assert!(matches!(second, EmailImportRepoOutcome::Reused(_)));
    assert_eq!(first.metadata().document_id, second.metadata().document_id);
    let mut expected = attachments.clone();
    expected.sort();
    assert_eq!(
        document_email_rows(&pool, &first.metadata().document_id).await,
        expected
    );
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn test_import_email_attachment_same_attachment_id_reuses_document(pool: Pool<Postgres>) {
    let repo = test_repo(pool.clone());
    let attachments = insert_email_attachments(&pool, 1).await;
    let sha = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

    let first = repo
        .import_email_attachment_document(
            import_email_document_args(TEST_DOCUMENT_OWNER_ID, sha, attachments[0]),
            pdf_share_permission(),
        )
        .await
        .unwrap();
    let second = repo
        .import_email_attachment_document(
            import_email_document_args(TEST_DOCUMENT_OWNER_ID, sha, attachments[0]),
            pdf_share_permission(),
        )
        .await
        .unwrap();

    assert!(matches!(first, EmailImportRepoOutcome::Created(_)));
    assert!(matches!(second, EmailImportRepoOutcome::Reused(_)));
    // A pending document's upload is signed again from this checksum and version.
    assert_eq!(second.metadata().sha.as_deref(), Some(sha));
    assert_eq!(
        second.metadata().document_version_id,
        first.metadata().document_version_id
    );
    assert_eq!(first.metadata().document_id, second.metadata().document_id);
    assert_eq!(
        document_email_rows(&pool, &first.metadata().document_id).await,
        attachments
    );
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn test_import_email_attachment_does_not_reuse_non_email_document_by_sha(
    pool: Pool<Postgres>,
) {
    let repo = test_repo(pool.clone());
    let attachments = insert_email_attachments(&pool, 1).await;
    let sha = "cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc";

    let mut uploaded = create_document_args(TEST_DOCUMENT_OWNER_ID, false, None);
    uploaded.document.sha = sha.to_string();
    uploaded.document.file_type = Some(shared_types::document::FileType::Pdf);
    uploaded.document.document_name = "manual-upload".to_string();

    let uploaded_doc = repo
        .create_document(uploaded, pdf_share_permission())
        .await
        .unwrap();
    let imported = repo
        .import_email_attachment_document(
            import_email_document_args(TEST_DOCUMENT_OWNER_ID, sha, attachments[0]),
            pdf_share_permission(),
        )
        .await
        .unwrap();

    assert!(matches!(imported, EmailImportRepoOutcome::Created(_)));
    assert_ne!(uploaded_doc.document_id, imported.metadata().document_id);
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn test_import_email_attachment_does_not_reuse_other_owner_sha(pool: Pool<Postgres>) {
    let repo = test_repo(pool.clone());
    let attachments = insert_email_attachments(&pool, 2).await;
    let sha = "dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd";

    let owner_doc = repo
        .import_email_attachment_document(
            import_email_document_args(TEST_DOCUMENT_OWNER_ID, sha, attachments[0]),
            pdf_share_permission(),
        )
        .await
        .unwrap();
    let teammate_doc = repo
        .import_email_attachment_document(
            import_email_document_args(TEST_DOCUMENT_NON_OWNER_ID, sha, attachments[1]),
            pdf_share_permission(),
        )
        .await
        .unwrap();

    assert!(matches!(owner_doc, EmailImportRepoOutcome::Created(_)));
    assert!(matches!(teammate_doc, EmailImportRepoOutcome::Created(_)));
    assert_ne!(
        owner_doc.metadata().document_id,
        teammate_doc.metadata().document_id
    );
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn test_create_document_does_not_reuse_email_document_by_sha(pool: Pool<Postgres>) {
    let repo = test_repo(pool.clone());
    let attachments = insert_email_attachments(&pool, 1).await;
    let sha = "eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee";

    let imported = repo
        .import_email_attachment_document(
            import_email_document_args(TEST_DOCUMENT_OWNER_ID, sha, attachments[0]),
            pdf_share_permission(),
        )
        .await
        .unwrap();

    let mut created = create_document_args(TEST_DOCUMENT_OWNER_ID, false, None);
    created.document.sha = sha.to_string();
    created.document.file_type = Some(shared_types::document::FileType::Pdf);
    created.document.document_name = "same-sha-upload".to_string();

    let created_doc = repo
        .create_document(created, pdf_share_permission())
        .await
        .unwrap();

    assert!(matches!(imported, EmailImportRepoOutcome::Created(_)));
    assert_ne!(imported.metadata().document_id, created_doc.document_id);
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn test_import_email_attachment_only_reuses_latest_instance_sha(pool: Pool<Postgres>) {
    let repo = test_repo(pool.clone());
    let attachments = insert_email_attachments(&pool, 3).await;
    let old_sha = "ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff";
    let new_sha = "1111111111111111111111111111111111111111111111111111111111111111";

    let first = repo
        .import_email_attachment_document(
            import_email_document_args(TEST_DOCUMENT_OWNER_ID, old_sha, attachments[0]),
            pdf_share_permission(),
        )
        .await
        .unwrap();
    let document_id = first.metadata().document_id.clone();

    sqlx::query(
        r#"
        INSERT INTO "DocumentInstance" ("documentId", sha, "createdAt", "updatedAt")
        VALUES ($1, $2, NOW() + INTERVAL '1 second', NOW() + INTERVAL '1 second')
        "#,
    )
    .bind(&document_id)
    .bind(new_sha)
    .execute(&pool)
    .await
    .unwrap();

    let reused_latest = repo
        .import_email_attachment_document(
            import_email_document_args(TEST_DOCUMENT_OWNER_ID, new_sha, attachments[1]),
            pdf_share_permission(),
        )
        .await
        .unwrap();
    let superseded = repo
        .import_email_attachment_document(
            import_email_document_args(TEST_DOCUMENT_OWNER_ID, old_sha, attachments[2]),
            pdf_share_permission(),
        )
        .await
        .unwrap();

    assert!(matches!(first, EmailImportRepoOutcome::Created(_)));
    assert!(matches!(reused_latest, EmailImportRepoOutcome::Reused(_)));
    assert_eq!(document_id, reused_latest.metadata().document_id);
    assert!(matches!(superseded, EmailImportRepoOutcome::Created(_)));
    assert_ne!(document_id, superseded.metadata().document_id);
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn create_document_registers_entity_row(pool: Pool<Postgres>) {
    let repo = test_repo(pool.clone());
    let document = repo
        .create_document(
            create_document_args(TEST_DOCUMENT_OWNER_ID, false, None),
            md_share_permission(),
        )
        .await
        .unwrap();

    let entity = fetch_entity_row(&pool, &document.document_id).await;
    assert_eq!(entity.entity_type, "document");
    assert_eq!(entity.owner_type, "user");
    assert_eq!(entity.owner_id, TEST_DOCUMENT_OWNER_ID);
    assert_eq!(entity.deleted_at, None);
    assert_eq!(
        count_entity_rows_for_id(&pool, &document.document_id).await,
        1
    );
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn copy_document_registers_distinct_entity_row(pool: Pool<Postgres>) {
    let repo = test_repo(pool.clone());
    let original = create_task_for_team(&repo, TEST_DOCUMENT_OWNER_ID, TEST_TEAM_ID).await;

    let copied = repo
        .copy_document(
            CopyDocumentRepoArgs {
                original_document: original.clone(),
                owner: Owner::User(user_id(TEST_DOCUMENT_OWNER_ID)),
                document_name: "copied task".to_string(),
                file_type: Some(shared_types::document::FileType::Md),
                team_id: Some(TEST_TEAM_ID),
            },
            md_share_permission(),
        )
        .await
        .unwrap();

    assert_ne!(original.document_id, copied.document_id);

    let source = fetch_entity_row(&pool, &original.document_id).await;
    let copy = fetch_entity_row(&pool, &copied.document_id).await;
    assert_eq!(source.entity_type, "document");
    assert_eq!(copy.entity_type, "document");
    assert_eq!(source.owner_type, "user");
    assert_eq!(copy.owner_type, "user");
    assert_eq!(source.owner_id, TEST_DOCUMENT_OWNER_ID);
    assert_eq!(copy.owner_id, TEST_DOCUMENT_OWNER_ID);
    assert_eq!(source.deleted_at, None);
    assert_eq!(copy.deleted_at, None);
    assert_eq!(
        count_entity_rows_for_id(&pool, &original.document_id).await,
        1
    );
    assert_eq!(
        count_entity_rows_for_id(&pool, &copied.document_id).await,
        1
    );
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn import_email_created_registers_one_entity_row(pool: Pool<Postgres>) {
    let repo = test_repo(pool.clone());
    let attachments = insert_email_attachments(&pool, 1).await;
    let sha = "eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee";

    let created = repo
        .import_email_attachment_document(
            import_email_document_args(TEST_DOCUMENT_OWNER_ID, sha, attachments[0]),
            pdf_share_permission(),
        )
        .await
        .unwrap();

    assert!(matches!(created, EmailImportRepoOutcome::Created(_)));
    let document_id = &created.metadata().document_id;
    let entity = fetch_entity_row(&pool, document_id).await;
    assert_eq!(entity.entity_type, "document");
    assert_eq!(entity.owner_type, "user");
    assert_eq!(entity.owner_id, TEST_DOCUMENT_OWNER_ID);
    assert_eq!(entity.deleted_at, None);
    assert_eq!(count_entity_rows_for_id(&pool, document_id).await, 1);
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn import_email_reuse_keeps_one_entity_row_on_original(pool: Pool<Postgres>) {
    let repo = test_repo(pool.clone());
    let attachments = insert_email_attachments(&pool, 2).await;
    let sha = "ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff";

    let first = repo
        .import_email_attachment_document(
            import_email_document_args(TEST_DOCUMENT_OWNER_ID, sha, attachments[0]),
            pdf_share_permission(),
        )
        .await
        .unwrap();
    let sha_reuse = repo
        .import_email_attachment_document(
            import_email_document_args(TEST_DOCUMENT_OWNER_ID, sha, attachments[1]),
            pdf_share_permission(),
        )
        .await
        .unwrap();
    let same_attachment = repo
        .import_email_attachment_document(
            import_email_document_args(TEST_DOCUMENT_OWNER_ID, sha, attachments[0]),
            pdf_share_permission(),
        )
        .await
        .unwrap();

    assert!(matches!(first, EmailImportRepoOutcome::Created(_)));
    assert!(matches!(sha_reuse, EmailImportRepoOutcome::Reused(_)));
    assert!(matches!(same_attachment, EmailImportRepoOutcome::Reused(_)));
    let original_id = first.metadata().document_id.clone();
    assert_eq!(original_id, sha_reuse.metadata().document_id);
    assert_eq!(original_id, same_attachment.metadata().document_id);
    assert_eq!(count_entity_rows_for_id(&pool, &original_id).await, 1);
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn soft_delete_document_sets_entity_deleted_at(pool: Pool<Postgres>) {
    let repo = test_repo(pool.clone());
    let document = repo
        .create_document(
            create_document_args(TEST_DOCUMENT_OWNER_ID, false, None),
            md_share_permission(),
        )
        .await
        .unwrap();

    repo.soft_delete_document(&document.document_id)
        .await
        .unwrap();

    let entity = fetch_entity_row(&pool, &document.document_id).await;
    assert!(entity.deleted_at.is_some());
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn delete_document_by_id_removes_entity_row(pool: Pool<Postgres>) {
    let repo = test_repo(pool.clone());
    let document = repo
        .create_document(
            create_document_args(TEST_DOCUMENT_OWNER_ID, false, None),
            md_share_permission(),
        )
        .await
        .unwrap();

    repo.delete_document_by_id(&document.document_id)
        .await
        .unwrap();

    assert_eq!(
        count_entity_rows_for_id(&pool, &document.document_id).await,
        0
    );
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn soft_delete_and_hard_delete_tolerate_missing_entity_row(pool: Pool<Postgres>) {
    let repo = test_repo(pool.clone());

    repo.soft_delete_document(TEST_DOCUMENT_ID).await.unwrap();
    assert_eq!(count_entity_rows_for_id(&pool, TEST_DOCUMENT_ID).await, 0);

    let document = repo
        .create_document(
            create_document_args(TEST_DOCUMENT_OWNER_ID, false, None),
            md_share_permission(),
        )
        .await
        .unwrap();
    sqlx::query("DELETE FROM entity WHERE id::text = $1")
        .bind(&document.document_id)
        .execute(&pool)
        .await
        .unwrap();

    repo.soft_delete_document(&document.document_id)
        .await
        .unwrap();
    repo.delete_document_by_id(&document.document_id)
        .await
        .unwrap();
    assert_eq!(
        count_entity_rows_for_id(&pool, &document.document_id).await,
        0
    );
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn task_snippet_and_skill_register_one_document_entity_row(pool: Pool<Postgres>) {
    let repo = test_repo(pool.clone());
    let task = create_task_for_team(&repo, TEST_DOCUMENT_OWNER_ID, TEST_TEAM_ID).await;
    assert_eq!(count_entity_rows_for_id(&pool, &task.document_id).await, 1);
    assert_eq!(
        fetch_entity_row(&pool, &task.document_id).await.entity_type,
        "document"
    );
    assert_eq!(
        task.sub_type,
        Some(document_sub_type::DocumentSubType::Task)
    );

    for sub_type in [
        document_sub_type::DocumentSubType::Snippet,
        document_sub_type::DocumentSubType::Skill,
    ] {
        let mut args = create_document_args(TEST_DOCUMENT_OWNER_ID, false, None);
        args.document.sub_type = Some(sub_type);
        let document = repo
            .create_document(args, md_share_permission())
            .await
            .unwrap();
        assert_eq!(document.sub_type, Some(sub_type));
        assert_eq!(
            count_entity_rows_for_id(&pool, &document.document_id).await,
            1
        );
        assert_eq!(
            fetch_entity_row(&pool, &document.document_id)
                .await
                .entity_type,
            "document"
        );
    }
}

const TEST_BOT_ID: &str = "bot|00000000-0000-0000-0000-00000000b07a";

fn owned_document_args(owner: Owner) -> CreateDocumentRepoArgs {
    let mut args = create_document_args(TEST_DOCUMENT_OWNER_ID, false, None);
    args.owner = owner;
    args
}

fn copy_args(
    original: &shared_types::document::DocumentMetadata,
    owner: Owner,
) -> CopyDocumentRepoArgs {
    CopyDocumentRepoArgs {
        original_document: original.clone(),
        owner,
        document_name: "copy".to_string(),
        file_type: Some(shared_types::document::FileType::Md),
        team_id: None,
    }
}

fn principal(kind: &str, id: &str) -> (String, String) {
    (kind.to_string(), id.to_string())
}

#[derive(Debug, PartialEq)]
struct OwnershipRecords {
    owner: Owner,
    registered_owner: (String, String),
    owner_grants: Vec<(String, String)>,
    user_history_rows: i64,
}

async fn ownership_records(
    repo: &TestRepo,
    pool: &Pool<Postgres>,
    document_id: &str,
) -> OwnershipRecords {
    let entity = fetch_entity_row(pool, document_id).await;
    let owner_grants = sqlx::query!(
        r#"
        SELECT source_type::text AS "source_type!", source_id
        FROM entity_access
        WHERE entity_id = $1 AND access_level = 'owner'
        ORDER BY source_type::text
        "#,
        uuid::Uuid::parse_str(document_id).unwrap(),
    )
    .fetch_all(pool)
    .await
    .unwrap()
    .into_iter()
    .map(|row| (row.source_type, row.source_id))
    .collect();
    let user_history_rows = sqlx::query_scalar!(
        r#"SELECT COUNT(*) AS "count!" FROM "UserHistory" WHERE "itemId" = $1"#,
        document_id,
    )
    .fetch_one(pool)
    .await
    .unwrap();
    OwnershipRecords {
        owner: repo.get_document_metadata(document_id).await.unwrap().owner,
        registered_owner: (entity.owner_type, entity.owner_id),
        owner_grants,
        user_history_rows,
    }
}

fn ownership_cases() -> [(Owner, OwnershipRecords); 2] {
    [
        (
            Owner::User(user_id(TEST_DOCUMENT_OWNER_ID)),
            OwnershipRecords {
                owner: Owner::User(user_id(TEST_DOCUMENT_OWNER_ID)),
                registered_owner: principal("user", TEST_DOCUMENT_OWNER_ID),
                owner_grants: vec![principal("user", TEST_DOCUMENT_OWNER_ID)],
                user_history_rows: 1,
            },
        ),
        (
            Owner::Bot(bot_id::BotId::TEST_A),
            OwnershipRecords {
                owner: Owner::Bot(bot_id::BotId::TEST_A),
                registered_owner: principal("bot", TEST_BOT_ID),
                owner_grants: vec![
                    principal("bot", TEST_BOT_ID),
                    principal("user", TEST_DOCUMENT_OWNER_ID),
                ],
                user_history_rows: 0,
            },
        ),
    ]
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn create_records_the_owner_its_grants_and_user_only_history(pool: Pool<Postgres>) {
    let repo = test_repo(pool.clone());
    for (owner, expected) in ownership_cases() {
        let document = repo
            .create_document(owned_document_args(owner), md_share_permission())
            .await
            .unwrap();
        assert_eq!(
            ownership_records(&repo, &pool, &document.document_id).await,
            expected
        );
    }
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn copy_records_the_copy_owner_its_grants_and_user_only_history(pool: Pool<Postgres>) {
    let repo = test_repo(pool.clone());
    let original = repo
        .create_document(
            create_document_args(TEST_DOCUMENT_OWNER_ID, false, None),
            md_share_permission(),
        )
        .await
        .unwrap();
    for (owner, expected) in ownership_cases() {
        let copied = repo
            .copy_document(copy_args(&original, owner), md_share_permission())
            .await
            .unwrap();
        assert_eq!(
            ownership_records(&repo, &pool, &copied.document_id).await,
            expected
        );
    }
    assert_eq!(
        ownership_records(&repo, &pool, &original.document_id)
            .await
            .owner_grants,
        vec![principal("user", TEST_DOCUMENT_OWNER_ID)]
    );
}

#[derive(Debug, PartialEq)]
struct TestBotRows {
    documents: i64,
    entities: i64,
    grants: i64,
}

async fn test_bot_rows(pool: &Pool<Postgres>) -> TestBotRows {
    sqlx::query_as!(
        TestBotRows,
        r#"
        SELECT
            (SELECT COUNT(*) FROM "Document" WHERE owner = $1) AS "documents!",
            (SELECT COUNT(*) FROM entity WHERE owner_id = $1) AS "entities!",
            (SELECT COUNT(*) FROM entity_access WHERE source_id = $1) AS "grants!"
        "#,
        TEST_BOT_ID,
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn failed_sponsor_grant_leaves_no_bot_owned_rows(pool: Pool<Postgres>) {
    let repo = test_repo(pool.clone());
    let original = repo
        .create_document(
            create_document_args(TEST_DOCUMENT_OWNER_ID, false, None),
            md_share_permission(),
        )
        .await
        .unwrap();
    let bot = Owner::Bot(bot_id::BotId::TEST_A);
    sqlx::raw_sql(
        r#"
        CREATE FUNCTION reject_sponsor_grant() RETURNS trigger LANGUAGE plpgsql AS $$
        BEGIN RAISE EXCEPTION 'injected sponsor grant failure'; END $$;
        CREATE TRIGGER reject_sponsor_grant BEFORE INSERT ON entity_access
        FOR EACH ROW WHEN (NEW.source_type = 'user') EXECUTE FUNCTION reject_sponsor_grant();
    "#,
    )
    .execute(&pool)
    .await
    .unwrap();

    assert!(
        repo.create_document(owned_document_args(bot.clone()), md_share_permission())
            .await
            .is_err()
    );
    assert!(
        repo.copy_document(copy_args(&original, bot.clone()), md_share_permission())
            .await
            .is_err()
    );
    assert_eq!(
        test_bot_rows(&pool).await,
        TestBotRows {
            documents: 0,
            entities: 0,
            grants: 0,
        }
    );

    sqlx::raw_sql("DROP TRIGGER reject_sponsor_grant ON entity_access")
        .execute(&pool)
        .await
        .unwrap();
    repo.create_document(owned_document_args(bot.clone()), md_share_permission())
        .await
        .unwrap();
    repo.copy_document(copy_args(&original, bot), md_share_permission())
        .await
        .unwrap();
    assert_eq!(
        test_bot_rows(&pool).await,
        TestBotRows {
            documents: 2,
            entities: 2,
            grants: 2,
        }
    );
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn test_get_github_pull_request_task_links_returns_requested_keys_oldest_first(
    pool: Pool<Postgres>,
) {
    let repo = test_repo(pool.clone());
    let task = create_task_for_team(&repo, "macro|user@user.com", TEST_TEAM_ID).await;
    let other_task = create_task_for_team(&repo, "macro|user@user.com", TEST_TEAM_ID).await;
    let task_short_id = short_id_for_document_id(&task.document_id);
    let other_task_short_id = short_id_for_document_id(&other_task.document_id);
    let created_at = chrono::DateTime::parse_from_rfc3339("2026-01-01T00:00:00Z")
        .unwrap()
        .with_timezone(&chrono::Utc);

    insert_github_pr_task(
        &pool,
        "macro/macro/pull/1",
        &other_task_short_id,
        created_at + chrono::Duration::seconds(2),
    )
    .await;
    insert_github_pr_task(&pool, "macro/macro/pull/1", &task_short_id, created_at).await;
    insert_github_pr_task(
        &pool,
        "macro/macro/pull/2",
        &task_short_id,
        created_at + chrono::Duration::seconds(1),
    )
    .await;
    insert_github_pr_task(&pool, "macro/macro/pull/3", &task_short_id, created_at).await;

    let links = repo
        .get_github_pull_request_task_links(&[
            "macro/macro/pull/1".to_string(),
            "macro/macro/pull/2".to_string(),
            "macro/macro/pull/9".to_string(),
        ])
        .await
        .unwrap();

    assert_eq!(
        links,
        vec![
            ("macro/macro/pull/1".to_string(), task_short_id.clone()),
            ("macro/macro/pull/2".to_string(), task_short_id),
            ("macro/macro/pull/1".to_string(), other_task_short_id),
        ]
    );
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn appearance_persists_copies_and_preserves_content_dates(pool: Pool<Postgres>) {
    use activity_core::ports::EntityActivityReads;
    let repo = test_repo(pool.clone());
    let original = repo
        .create_document(
            create_document_args(TEST_DOCUMENT_OWNER_ID, false, None),
            md_share_permission(),
        )
        .await
        .unwrap();
    let appearance = entity_kind::EntityAppearance {
        icon: Some(entity_kind::AppearanceIcon::Emoji {
            value: "🌱".into()
        }),
        color: Some(entity_kind::AppearanceColor::Green),
    };
    let update = activity_core::AppearanceUpdate {
        appearance: appearance.clone(),
        attribution: None,
        event_id: uuid::Uuid::now_v7(),
        occurred_at: chrono::Utc::now(),
    };
    assert_eq!(
        repo.set_appearance(&original.document_id, &update)
            .await
            .unwrap(),
        Some(entity_kind::EntityAppearance::default())
    );
    assert_eq!(
        repo.set_appearance(&original.document_id, &update)
            .await
            .unwrap(),
        None
    );
    let history = activity_outbound::pg_activity_repo::PgActivityRepo::new(pool.clone());
    assert!(
        history
            .entity_feed(
                EntityType::Document,
                &original.document_id,
                None,
                std::num::NonZeroU32::new(10).unwrap()
            )
            .await
            .unwrap()
            .records
            .is_empty()
    );
    let updated = repo
        .get_document_metadata(&original.document_id)
        .await
        .unwrap();
    assert_eq!(updated.appearance, Some(appearance.clone()));
    assert_eq!(updated.updated_at, original.updated_at);
    let copied = repo
        .copy_document(
            copy_args(&updated, original.owner.clone()),
            md_share_permission(),
        )
        .await
        .unwrap();
    assert_eq!(
        repo.get_document_metadata(&copied.document_id)
            .await
            .unwrap()
            .appearance,
        Some(appearance)
    );
    repo.set_appearance(
        &original.document_id,
        &activity_core::AppearanceUpdate {
            appearance: entity_kind::EntityAppearance::default(),
            ..update
        },
    )
    .await
    .unwrap();
    assert!(
        repo.get_document_metadata(&original.document_id)
            .await
            .unwrap()
            .appearance
            .unwrap()
            .is_default()
    );
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn appearance_history_failure_rolls_back_and_retry_is_idempotent(pool: Pool<Postgres>) {
    use activity_core::ports::EntityActivityReads;
    let repo = test_repo(pool.clone());
    let original = repo
        .create_document(
            create_document_args(TEST_DOCUMENT_OWNER_ID, false, None),
            md_share_permission(),
        )
        .await
        .unwrap();
    let appearance = entity_kind::EntityAppearance {
        icon: None,
        color: Some(entity_kind::AppearanceColor::Blue),
    };
    let update = activity_core::AppearanceUpdate {
        appearance: appearance.clone(),
        attribution: Some(activity_core::Attribution::new(
            activity_core::Actor::new_from_user(user_id(TEST_DOCUMENT_OWNER_ID)),
            None,
        )),
        event_id: uuid::Uuid::now_v7(),
        occurred_at: chrono::Utc::now(),
    };
    sqlx::query!("ALTER TABLE activity_events ADD CONSTRAINT refuse_appearance_test CHECK (action <> 'appearance_changed')")
        .execute(&pool).await.unwrap();
    assert!(
        repo.set_appearance(&original.document_id, &update)
            .await
            .is_err()
    );
    assert!(
        repo.get_document_metadata(&original.document_id)
            .await
            .unwrap()
            .appearance
            .unwrap_or_default()
            .is_default()
    );
    let history = activity_outbound::pg_activity_repo::PgActivityRepo::new(pool.clone());
    assert!(
        history
            .entity_feed(
                EntityType::Document,
                &original.document_id,
                None,
                std::num::NonZeroU32::new(10).unwrap()
            )
            .await
            .unwrap()
            .records
            .is_empty()
    );
    sqlx::query!("ALTER TABLE activity_events DROP CONSTRAINT IF EXISTS refuse_appearance_test")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        repo.set_appearance(&original.document_id, &update)
            .await
            .unwrap(),
        Some(entity_kind::EntityAppearance::default())
    );
    assert_eq!(
        repo.set_appearance(&original.document_id, &update)
            .await
            .unwrap(),
        None
    );
    let page = activity_outbound::pg_activity_repo::PgActivityRepo::new(pool)
        .entity_feed(
            EntityType::Document,
            &original.document_id,
            None,
            std::num::NonZeroU32::new(10).unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(page.records.len(), 1);
    assert_eq!(
        page.records[0].id,
        activity_core::activity_id(update.event_id, 0)
    );
    assert_eq!(
        page.records[0].occurred_at.timestamp_micros(),
        update.occurred_at.timestamp_micros()
    );
    assert_eq!(page.records[0].subject_id, TEST_DOCUMENT_OWNER_ID);
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn skill_descriptions_are_stored_replaced_and_read_by_id(pool: Pool<Postgres>) {
    use documents_core::skill_description::SkillDescription;
    let repo = test_repo(pool);
    let described = "d0000000-0000-0000-0000-000000000003";
    let undescribed = "d0000000-0000-0000-0000-000000000004";

    repo.set_skill_description(
        described,
        &SkillDescription::parse("Use when drafting notes").unwrap(),
    )
    .await
    .unwrap();
    repo.set_skill_description(
        described,
        &SkillDescription::parse("Use when drafting release notes; not changelogs").unwrap(),
    )
    .await
    .unwrap();

    let descriptions = repo
        .get_skill_descriptions(&[described.to_owned(), undescribed.to_owned()])
        .await
        .unwrap();
    assert_eq!(descriptions.len(), 1);
    assert_eq!(
        descriptions[described].as_str(),
        "Use when drafting release notes; not changelogs"
    );
}

const SHARED_PROJECT_ID: &str = "d0000000-0000-0000-0000-100000000001";

fn assert_refused<T: std::fmt::Debug, E: std::fmt::Debug>(outcome: Result<T, E>) {
    let error = format!("{:?}", outcome.expect_err("a sharing refusal"));
    assert!(
        error.contains(agent_attribution::context::SharingRefused::MESSAGE),
        "expected a sharing refusal, got {error}"
    );
}

async fn document_count(pool: &Pool<Postgres>) -> i64 {
    sqlx::query_scalar!(r#"SELECT COUNT(*) AS "count!" FROM "Document""#)
        .fetch_one(pool)
        .await
        .unwrap()
}

/// Under a scope that may not share, a document can't be created shared with
/// its team, or created in or moved into a folder whose grants would reach
/// someone new, and a refused write leaves nothing behind. A folder only the
/// owner can open still takes new documents.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn a_scoped_session_cant_share_a_document_through_creation_or_a_folder(pool: Pool<Postgres>) {
    use agent_attribution::scope::SessionScope;
    use {agent_attribution::context::Attribution, agent_attribution::context::scope_attribution};

    let project = uuid::Uuid::parse_str(SHARED_PROJECT_ID).unwrap();
    sqlx::query!(
        r#"INSERT INTO entity_access (entity_id, entity_type, source_id, source_type, access_level)
        VALUES ($1, 'project', $2, 'user', 'owner'), ($1, 'project', $3, 'team', 'view')"#,
        project,
        TEST_DOCUMENT_OWNER_ID,
        TEST_TEAM_ID.to_string(),
    )
    .execute(&pool)
    .await
    .unwrap();
    let repo = test_repo(pool.clone());
    let no_send = Attribution {
        scope: Some(SessionScope::NoSend),
        ..Attribution::default()
    };
    let in_project = || {
        let mut args = create_document_args(TEST_DOCUMENT_OWNER_ID, false, None);
        args.document.project_id = Some(project);
        args
    };
    let documents_before = document_count(&pool).await;

    scope_attribution(no_send, async {
        let mut shared_task =
            create_document_args(TEST_DOCUMENT_OWNER_ID, true, Some(TEST_TEAM_ID));
        shared_task.document.share_with_team = true;
        assert_refused(
            repo.create_document(shared_task, md_share_permission())
                .await,
        );
        assert_refused(
            repo.create_document(in_project(), md_share_permission())
                .await,
        );
        assert_refused(
            repo.edit_document(EditDocumentRepoArgs {
                document_id: TEST_DOCUMENT_ID.to_string(),
                document_name: None,
                project_id: Some(SHARED_PROJECT_ID.to_string()),
                share_permission: None,
                team_share: None,
                revoke_non_owner_user_access: false,
                file_type: None,
            })
            .await,
        );
    })
    .await;
    assert_eq!(document_count(&pool).await, documents_before);
    let project_of_document = sqlx::query_scalar!(
        r#"SELECT "projectId" FROM "Document" WHERE id = $1"#,
        TEST_DOCUMENT_ID,
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(project_of_document, None);

    sqlx::query!(
        "DELETE FROM entity_access WHERE entity_id = $1 AND source_type = 'team'",
        project,
    )
    .execute(&pool)
    .await
    .unwrap();
    scope_attribution(
        no_send,
        repo.create_document(in_project(), md_share_permission()),
    )
    .await
    .unwrap();
}

const UNREGISTERED_DOCUMENT_ID: &str = "unregistered-document";

fn move_args(document_id: &str, project_id: &str) -> EditDocumentRepoArgs {
    EditDocumentRepoArgs {
        document_id: document_id.to_string(),
        document_name: Some("renamed".to_string()),
        project_id: Some(project_id.to_string()),
        share_permission: None,
        team_share: None,
        revoke_non_owner_user_access: false,
        file_type: None,
    }
}

/// A document whose id isn't a UUID has no grant rows and reads its folders'
/// grants. Under a scope that may not share, it can't be moved into a folder
/// that reaches someone new; a folder only its owner reaches takes it, and an
/// edit that keeps it where it is stays allowed once that folder is shared.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn a_scoped_session_cant_file_an_unregistered_document_in_a_shared_folder(
    pool: Pool<Postgres>,
) {
    use agent_attribution::scope::SessionScope;
    use {agent_attribution::context::Attribution, agent_attribution::context::scope_attribution};

    let project = uuid::Uuid::parse_str(SHARED_PROJECT_ID).unwrap();
    sqlx::query!(
        r#"INSERT INTO "Document" ("id", "name", "fileType", "owner") VALUES ($1, 'unregistered', 'pdf', $2)"#,
        UNREGISTERED_DOCUMENT_ID,
        TEST_DOCUMENT_OWNER_ID,
    )
    .execute(&pool)
    .await
    .unwrap();
    let share_project_with_team = || {
        sqlx::query!(
            r#"INSERT INTO entity_access (entity_id, entity_type, source_id, source_type, access_level)
            VALUES ($1, 'project', $2, 'team', 'view')"#,
            project,
            TEST_TEAM_ID.to_string(),
        )
        .execute(&pool)
    };
    share_project_with_team().await.unwrap();
    let repo = test_repo(pool.clone());
    let no_send = Attribution {
        scope: Some(SessionScope::NoSend),
        ..Attribution::default()
    };
    let folder_of_document = || {
        sqlx::query_scalar!(
            r#"SELECT "projectId" FROM "Document" WHERE id = $1"#,
            UNREGISTERED_DOCUMENT_ID,
        )
        .fetch_one(&pool)
    };

    assert_refused(
        scope_attribution(
            no_send,
            repo.edit_document(move_args(UNREGISTERED_DOCUMENT_ID, SHARED_PROJECT_ID)),
        )
        .await,
    );
    assert_eq!(folder_of_document().await.unwrap(), None);

    sqlx::query!(
        "DELETE FROM entity_access WHERE entity_id = $1 AND source_type = 'team'",
        project,
    )
    .execute(&pool)
    .await
    .unwrap();
    scope_attribution(
        no_send,
        repo.edit_document(move_args(UNREGISTERED_DOCUMENT_ID, SHARED_PROJECT_ID)),
    )
    .await
    .unwrap();
    assert_eq!(
        folder_of_document().await.unwrap().as_deref(),
        Some(SHARED_PROJECT_ID)
    );

    share_project_with_team().await.unwrap();
    scope_attribution(
        no_send,
        repo.edit_document(move_args(UNREGISTERED_DOCUMENT_ID, SHARED_PROJECT_ID)),
    )
    .await
    .unwrap();
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn task_catalog_bindings_keep_creation_controllers_across_lifecycle_changes(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let private_id = uuid::Uuid::from_u128(0xbc01);
    let shared_id = uuid::Uuid::from_u128(0xbc02);
    let mut tx = pool.begin().await?;
    for id in [private_id, shared_id] {
        sqlx::query!(
            "INSERT INTO \"Document\" (id, name, owner) VALUES ($1, 'Bound task', $2)",
            id.to_string(),
            TEST_DOCUMENT_OWNER_ID
        )
        .execute(&mut *tx)
        .await?;
        sqlx::query!(
            "INSERT INTO document_sub_type (document_id, sub_type) VALUES ($1, 'task')",
            id.to_string()
        )
        .execute(&mut *tx)
        .await?;
    }
    sqlx::query!("INSERT INTO entity_access (entity_id, entity_type, source_id, source_type, access_level) VALUES ($1, 'document', $2, 'team', 'edit')", shared_id, TEST_TEAM_ID.to_string())
        .execute(&mut *tx).await?;
    assert_eq!(
        sqlx::query_scalar!(
            "SELECT count(*) FROM task_catalog_bindings WHERE document_id = ANY($1)",
            &vec![private_id.to_string(), shared_id.to_string()]
        )
        .fetch_one(&mut *tx)
        .await?,
        Some(0)
    );
    tx.commit().await?;

    let private = sqlx::query!("SELECT scope_kind AS \"scope_kind!\", scope_user_id, scope_team_id, option_team_id FROM resolve_task_policy_scope($1)", private_id)
        .fetch_one(&pool).await?;
    assert_eq!(private.scope_kind, "personal");
    assert_eq!(
        private.scope_user_id.as_deref(),
        Some(TEST_DOCUMENT_OWNER_ID)
    );
    assert_eq!(private.scope_team_id, None);
    assert_eq!(private.option_team_id, Some(TEST_TEAM_ID));
    let shared = sqlx::query!("SELECT scope_kind AS \"scope_kind!\", scope_user_id, scope_team_id, option_team_id FROM resolve_task_policy_scope($1)", shared_id)
        .fetch_one(&pool).await?;
    assert_eq!(shared.scope_kind, "team");
    assert_eq!(shared.scope_user_id, None);
    assert_eq!(shared.scope_team_id, Some(TEST_TEAM_ID));
    assert_eq!(shared.option_team_id, None);

    sqlx::query!("INSERT INTO entity_access (entity_id, entity_type, source_id, source_type, access_level) VALUES ($1, 'document', $2, 'team', 'edit')", private_id, TEST_TEAM_ID.to_string())
        .execute(&pool).await?;
    sqlx::query!(
        "DELETE FROM entity_access WHERE entity_id = $1 AND source_type = 'team'",
        shared_id
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        "DELETE FROM team_user WHERE user_id = $1",
        TEST_DOCUMENT_OWNER_ID
    )
    .execute(&pool)
    .await?;
    let next_team = uuid::Uuid::from_u128(0xbc03);
    sqlx::query!(
        "INSERT INTO team (id, name, owner_id) VALUES ($1, 'Next team', $2)",
        next_team,
        TEST_DOCUMENT_NON_OWNER_ID
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        "INSERT INTO team_user (team_id, user_id, team_role) VALUES ($1, $2, 'member')",
        next_team,
        TEST_DOCUMENT_OWNER_ID
    )
    .execute(&pool)
    .await?;
    sqlx::query!("DELETE FROM team WHERE id = $1", TEST_TEAM_ID)
        .execute(&pool)
        .await?;
    let private = sqlx::query!("SELECT scope_kind AS \"scope_kind!\", scope_user_id, scope_team_id, option_team_id FROM resolve_task_policy_scope($1)", private_id)
        .fetch_one(&pool).await?;
    assert_eq!(private.scope_kind, "personal");
    assert_eq!(
        private.scope_user_id.as_deref(),
        Some(TEST_DOCUMENT_OWNER_ID)
    );
    assert_eq!(private.option_team_id, Some(TEST_TEAM_ID));
    let shared = sqlx::query!(
        "SELECT scope_kind AS \"scope_kind!\", scope_team_id FROM resolve_task_policy_scope($1)",
        shared_id
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(shared.scope_kind, "team");
    assert_eq!(shared.scope_team_id, Some(TEST_TEAM_ID));
    assert!(sqlx::query!("UPDATE task_catalog_bindings SET scope_kind = 'system', user_id = NULL, team_id = NULL WHERE document_id = $1", private_id.to_string())
        .execute(&pool).await.is_err());
    assert!(
        sqlx::query!(
            "DELETE FROM task_catalog_bindings WHERE document_id = $1",
            private_id.to_string()
        )
        .execute(&pool)
        .await
        .is_err()
    );
    sqlx::query!(
        "DELETE FROM \"Document\" WHERE id = $1",
        private_id.to_string()
    )
    .execute(&pool)
    .await?;
    assert_eq!(
        sqlx::query_scalar!(
            "SELECT count(*) FROM task_catalog_bindings WHERE document_id = $1",
            private_id.to_string()
        )
        .fetch_one(&pool)
        .await?,
        Some(0)
    );
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn task_catalog_binding_backfill_is_bounded_and_preserves_selected_statuses(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let ids = [
        uuid::Uuid::from_u128(0xbd10),
        uuid::Uuid::from_u128(0xbd20),
        uuid::Uuid::from_u128(0xbd30),
    ];
    sqlx::query!(
        "UPDATE task_catalog_binding_backfill SET after_id = NULL, rows_processed = 0, bindings_created = 0, completed_at = NULL WHERE singleton"
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        "ALTER TABLE document_sub_type DISABLE TRIGGER capture_task_catalog_binding_at_commit"
    )
    .execute(&pool)
    .await?;
    for id in ids {
        sqlx::query!(
            "INSERT INTO \"Document\" (id, name, owner) VALUES ($1, 'Legacy task', $2)",
            id.to_string(),
            TEST_DOCUMENT_OWNER_ID
        )
        .execute(&pool)
        .await?;
        sqlx::query!(
            "INSERT INTO document_sub_type (document_id, sub_type) VALUES ($1, 'task')",
            id.to_string()
        )
        .execute(&pool)
        .await?;
        sqlx::query!(
            "INSERT INTO entity_properties (id, entity_id, entity_type, property_definition_id, values) VALUES ($1, $2, 'TASK', $3, $4)",
            id,
            id.to_string(),
            BuiltinTaskStatus::DEFINITION_UUID,
            serde_json::json!({"type":"SelectOption","value":[BuiltinTaskStatus::COMPLETED_UUID]})
        )
        .execute(&pool).await?;
    }
    sqlx::query!(
        "ALTER TABLE document_sub_type ENABLE TRIGGER capture_task_catalog_binding_at_commit"
    )
    .execute(&pool)
    .await?;
    let mut tx = pool.begin().await?;
    let trial = sqlx::query!(
        "SELECT after_id FROM advance_task_catalog_binding_backfill($1)",
        1
    )
    .fetch_one(&mut *tx)
    .await?;
    assert!(trial.after_id.is_some());
    tx.rollback().await?;
    assert_eq!(
        sqlx::query_scalar!("SELECT after_id FROM task_catalog_binding_backfill WHERE singleton")
            .fetch_one(&pool)
            .await?,
        None
    );

    let first = sqlx::query!("SELECT after_id, rows_processed, bindings_created FROM advance_task_catalog_binding_backfill($1)", 1)
        .fetch_one(&pool).await?;
    assert_eq!(first.rows_processed, Some(1));
    assert_eq!(first.bindings_created, Some(1));
    let inserted_behind = uuid::Uuid::from_u128(0xbd01);
    sqlx::query!(
        "INSERT INTO \"Document\" (id, name, owner) VALUES ($1, 'Concurrent task', $2)",
        inserted_behind.to_string(),
        TEST_DOCUMENT_OWNER_ID
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        "INSERT INTO document_sub_type (document_id, sub_type) VALUES ($1, 'task')",
        inserted_behind.to_string()
    )
    .execute(&pool)
    .await?;
    let mut previous_count = 1;
    let mut completed = false;
    for _ in 0..100 {
        let page = sqlx::query!(
            "SELECT rows_processed, completed_at FROM advance_task_catalog_binding_backfill($1)",
            1
        )
        .fetch_one(&pool)
        .await?;
        let count = page.rows_processed.unwrap();
        assert!(count >= previous_count && count <= previous_count + 1);
        previous_count = count;
        if page.completed_at.is_some() {
            completed = true;
            break;
        }
    }
    assert!(completed);
    for id in ids {
        assert_eq!(
            sqlx::query_scalar!(
                "SELECT scope_kind FROM task_catalog_bindings WHERE document_id = $1",
                id.to_string()
            )
            .fetch_one(&pool)
            .await?,
            "personal"
        );
        let value = sqlx::query_scalar!(
            "SELECT values AS \"values!: serde_json::Value\" FROM entity_properties WHERE entity_id = $1 AND property_definition_id = $2",
            id.to_string(),
            BuiltinTaskStatus::DEFINITION_UUID,
        )
        .fetch_one(&pool).await?;
        assert_eq!(
            value["value"][0],
            BuiltinTaskStatus::COMPLETED_UUID.to_string()
        );
    }
    assert_eq!(
        sqlx::query_scalar!(
            "SELECT count(*) FROM task_catalog_bindings WHERE document_id = $1",
            inserted_behind.to_string()
        )
        .fetch_one(&pool)
        .await?,
        Some(1)
    );
    let again = sqlx::query!(
        "SELECT rows_processed, completed_at FROM advance_task_catalog_binding_backfill($1)",
        1
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(again.rows_processed, Some(previous_count));
    assert!(again.completed_at.is_some());
    for batch_size in [None, Some(0), Some(1001)] {
        assert!(
            sqlx::query!(
                "SELECT * FROM advance_task_catalog_binding_backfill($1)",
                batch_size
            )
            .fetch_one(&pool)
            .await
            .is_err()
        );
    }
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn task_catalog_binding_migration_commits_pages_and_resumes_after_failure(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let migration = MACRO_DB_MIGRATIONS
        .iter()
        .find(|migration| migration.description == "backfill task catalog bindings")
        .ok_or_else(|| {
            anyhow::anyhow!("task catalog binding orchestration migration is missing")
        })?;
    let index_migration = MACRO_DB_MIGRATIONS
        .iter()
        .find(|migration| migration.description == "index task catalog binding backfill")
        .ok_or_else(|| anyhow::anyhow!("task catalog binding index migration is missing"))?;
    let mut connection = pool.acquire().await?;
    assert!(
        sqlx::query_scalar!(
            "SELECT completed_at IS NOT NULL FROM task_catalog_binding_backfill WHERE singleton"
        )
        .fetch_one(&mut *connection)
        .await?
        .unwrap_or(false)
    );
    sqlx::raw_sql(
        r#"
        UPDATE task_catalog_binding_backfill
        SET after_id = NULL, rows_processed = 0, bindings_created = 0, completed_at = NULL;
        ALTER TABLE document_sub_type DISABLE TRIGGER capture_task_catalog_binding_at_commit;
        "#,
    )
    .execute(&mut *connection)
    .await?;
    sqlx::query!(
        r#"INSERT INTO "Document" (id, name, owner)
        SELECT 'binding-legacy-' || lpad(n::TEXT, 4, '0'), 'Legacy binding', $1
        FROM generate_series(1, 1300) n"#,
        TEST_DOCUMENT_OWNER_ID
    )
    .execute(&mut *connection)
    .await?;
    sqlx::raw_sql(
        r#"
        INSERT INTO document_sub_type (document_id, sub_type)
        SELECT 'binding-legacy-' || lpad(n::TEXT, 4, '0'), 'task'
        FROM generate_series(1, 1300) n;
        ALTER TABLE document_sub_type ENABLE TRIGGER capture_task_catalog_binding_at_commit;
        CREATE FUNCTION interrupt_second_binding_page() RETURNS TRIGGER LANGUAGE plpgsql AS $$
        BEGIN
            IF NEW.document_id = 'binding-legacy-1001' THEN
                RAISE EXCEPTION 'interrupt second binding page';
            END IF;
            RETURN NEW;
        END;
        $$;
        CREATE TRIGGER interrupt_second_binding_page
        BEFORE INSERT ON task_catalog_bindings
        FOR EACH ROW EXECUTE FUNCTION interrupt_second_binding_page();
        "#,
    )
    .execute(&mut *connection)
    .await?;
    sqlx::raw_sql("DROP INDEX CONCURRENTLY idx_document_sub_type_task_catalog_backfill")
        .execute(&mut *connection)
        .await?;
    sqlx::raw_sql(
        "CREATE UNIQUE INDEX CONCURRENTLY idx_document_sub_type_task_catalog_backfill ON document_sub_type (sub_type)",
    )
    .execute(&mut *connection)
    .await
    .expect_err("duplicate task subtypes leave an invalid index after the failed build");
    sqlx::raw_sql(&index_migration.sql)
        .execute(&mut *connection)
        .await
        .expect_err("an invalid index must not silently mark the migration as applied");
    let error = sqlx::raw_sql(&migration.sql)
        .execute(&mut *connection)
        .await
        .expect_err("backfill must reject the invalid index");
    assert!(
        error
            .to_string()
            .contains("requires its valid partial index")
    );
    sqlx::raw_sql("DROP INDEX CONCURRENTLY idx_document_sub_type_task_catalog_backfill")
        .execute(&mut *connection)
        .await?;
    sqlx::raw_sql(&index_migration.sql)
        .execute(&mut *connection)
        .await?;
    let error = sqlx::raw_sql(&migration.sql)
        .execute(&mut *connection)
        .await
        .expect_err("the second page must fail without undoing the first page");
    assert!(error.to_string().contains("interrupt second binding page"));
    let progress = sqlx::query!(
        "SELECT rows_processed, bindings_created, completed_at FROM task_catalog_binding_backfill WHERE singleton"
    )
    .fetch_one(&mut *connection)
    .await?;
    assert_eq!(progress.rows_processed, 1000);
    assert_eq!(progress.bindings_created, 1000);
    assert!(progress.completed_at.is_none());
    sqlx::raw_sql("DROP TRIGGER interrupt_second_binding_page ON task_catalog_bindings")
        .execute(&mut *connection)
        .await?;
    sqlx::raw_sql(&migration.sql)
        .execute(&mut *connection)
        .await?;
    assert_eq!(
        sqlx::query_scalar!(
            "SELECT count(*) FROM task_catalog_bindings WHERE document_id LIKE 'binding-legacy-%'"
        )
        .fetch_one(&mut *connection)
        .await?,
        Some(1300)
    );
    assert!(
        sqlx::query_scalar!(
            "SELECT completed_at IS NOT NULL FROM task_catalog_binding_backfill WHERE singleton"
        )
        .fetch_one(&mut *connection)
        .await?
        .unwrap_or(false)
    );
    sqlx::raw_sql(&migration.sql)
        .execute(&mut *connection)
        .await?;
    Ok(())
}
