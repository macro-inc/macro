use std::collections::HashMap;

use entity_registry_db_utils::OwnedEntityRegistrar;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};
use model_owner::Owner;
use permissions_types::share_permission::{
    LinkShare, SharePermissionV2, UpdateSharePermissionRequestV2, access_level::AccessLevel,
};
use shared_types::document::FileType;
use shared_types::folder::{FileSystemNode, FileSystemNodeWithIds, FolderItem};
use shared_types::item::Item;
use shared_types::project::ProjectPreviewV2;
use sqlx::{PgPool, Pool, Postgres, Row};
use {
    entity_registry_core::BotFacts, entity_registry_core::EntityRegistryResult,
    entity_registry_core::OwnerGrantPolicy,
};

use super::PgProjectRepo;
use folder_core::models::{
    CreateProjectArgs, EditProjectArgs, ProjectError, ProjectItemKind, ProjectTree,
    ProjectTreeFolder, ProjectTreeItem, UploadFolderRepoArgs,
};
use folder_core::ports::ProjectRepo;

mod nesting;

#[derive(Clone)]
pub(super) struct NoBots;

impl BotFacts for NoBots {
    async fn sponsor(&self, _bot: bot_id::BotId) -> EntityRegistryResult<Option<Owner>> {
        Ok(None)
    }
}

#[derive(Clone)]
pub(super) struct SponsoredBy(pub(super) Owner);

impl BotFacts for SponsoredBy {
    async fn sponsor(&self, _bot: bot_id::BotId) -> EntityRegistryResult<Option<Owner>> {
        Ok(Some(self.0.clone()))
    }
}

pub(super) type TestRepo = PgProjectRepo<NoBots>;

pub(super) fn test_repo_with<B: BotFacts>(pool: PgPool, bots: B) -> PgProjectRepo<B> {
    PgProjectRepo::new(pool, OwnedEntityRegistrar::new(OwnerGrantPolicy::new(bots)))
}

pub(super) fn test_repo(pool: PgPool) -> TestRepo {
    test_repo_with(pool, NoBots)
}

const ROOT_ID: &str = "10000000-0000-0000-0000-000000000001";
const CHILD_ID: &str = "10000000-0000-0000-0000-000000000002";
const DELETED_ID: &str = "10000000-0000-0000-0000-000000000009";
const DOCUMENT_ID: &str = "20000000-0000-0000-0000-000000000001";
const DELETED_DOCUMENT_ID: &str = "20000000-0000-0000-0000-000000000002";
const CHAT_ID: &str = "30000000-0000-0000-0000-000000000001";
const DELETED_CHAT_ID: &str = "30000000-0000-0000-0000-000000000002";

fn project_owner() -> Owner {
    Owner::User(MacroUserIdStr::try_from("macro|owner@test.com").unwrap())
}

#[derive(Debug, Eq, PartialEq)]
struct StoredSharePermission {
    link_share: Option<String>,
    link_share_access_level: Option<String>,
}

struct EntityRow {
    owner_type: String,
    owner_id: String,
    entity_type: String,
    deleted_at: Option<chrono::DateTime<chrono::Utc>>,
}

async fn fetch_entity_row(pool: &Pool<Postgres>, id: &str) -> EntityRow {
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
    .bind(uuid::Uuid::parse_str(id).unwrap())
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

async fn count_entity_rows(pool: &Pool<Postgres>) -> i64 {
    sqlx::query_scalar("SELECT COUNT(*) FROM entity")
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn count_entity_rows_for_ids(pool: &Pool<Postgres>, ids: &[String]) -> i64 {
    sqlx::query_scalar("SELECT COUNT(*) FROM entity WHERE id::text = ANY($1)")
        .bind(ids)
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn count_entity_rows_for_id(pool: &Pool<Postgres>, id: &str) -> i64 {
    sqlx::query_scalar("SELECT COUNT(*) FROM entity WHERE id::text = $1")
        .bind(id)
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn project_share_permission_columns(
    pool: &Pool<Postgres>,
    project_id: &str,
) -> StoredSharePermission {
    sqlx::query_as!(
        StoredSharePermission,
        r#"
        SELECT
            permission."linkShare" AS "link_share?",
            permission."linkShareAccessLevel"::text AS "link_share_access_level?"
        FROM "SharePermission" permission
        JOIN "ProjectPermission" project_permission
            ON project_permission."sharePermissionId" = permission.id
        WHERE project_permission."projectId" = $1
        "#,
        project_id,
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("projects_test_data"))
)]
async fn history_listing_differs_from_owner_pending_listing(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let repo = test_repo(pool);

    let viewed = repo.get_projects_for_user("macro|viewer@test.com").await?;
    assert_eq!(
        viewed
            .iter()
            .map(|project| project.id.as_str())
            .collect::<Vec<_>>(),
        vec!["10000000-0000-0000-0000-000000000005", ROOT_ID]
    );

    let owner_pending = repo
        .get_pending_root_projects("macro|owner@test.com")
        .await?;
    assert_eq!(owner_pending.len(), 1);
    assert_eq!(
        owner_pending[0].project.id,
        "10000000-0000-0000-0000-000000000006"
    );
    assert_eq!(
        owner_pending[0].upload_request_id.as_deref(),
        Some("request-owner")
    );

    let viewer_pending = repo
        .get_pending_root_projects("macro|viewer@test.com")
        .await?;
    assert_eq!(viewer_pending.len(), 1);
    assert_eq!(
        viewer_pending[0].project.id,
        "10000000-0000-0000-0000-000000000007"
    );
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("projects_test_data"))
)]
async fn accessible_listing_uses_entity_access_not_history(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let repo = test_repo(pool);

    let owner = repo
        .get_accessible_projects_for_user("macro|owner@test.com")
        .await?;
    assert_eq!(
        owner
            .iter()
            .map(|project| project.id.as_str())
            .collect::<Vec<_>>(),
        vec![
            "10000000-0000-0000-0000-000000000008",
            "10000000-0000-0000-0000-000000000006",
            "10000000-0000-0000-0000-000000000005",
            ROOT_ID,
            "10000000-0000-0000-0000-000000000003",
            "10000000-0000-0000-0000-000000000002",
        ]
    );

    let viewer = repo
        .get_accessible_projects_for_user("macro|viewer@test.com")
        .await?;
    assert_eq!(
        viewer
            .iter()
            .map(|project| project.id.as_str())
            .collect::<Vec<_>>(),
        vec!["10000000-0000-0000-0000-000000000007", ROOT_ID,]
    );

    // Shared-history project is in the viewer's UserHistory but not entity_access.
    assert!(
        !viewer
            .iter()
            .any(|project| { project.id == "10000000-0000-0000-0000-000000000005" })
    );
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("projects_test_data"))
)]
async fn basic_lookup_includes_deleted_but_full_lookup_excludes_it(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let repo = test_repo(pool);

    let basic = repo
        .get_basic_project(DELETED_ID)
        .await?
        .expect("deleted project");
    assert!(basic.deleted_at.is_some());
    assert!(repo.get_project_by_id(DELETED_ID).await?.is_none());
    assert!(repo.get_project_by_id(ROOT_ID).await?.is_some());
    assert!(repo.get_basic_project("missing").await?.is_none());
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("projects_test_data"))
)]
async fn children_are_depth_one_filtered_and_type_ordered(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let repo = test_repo(pool);
    let children = repo.get_project_children(ROOT_ID).await?;

    let children = children
        .into_iter()
        .map(|item| match item {
            Item::Project(project) => ("project", project.id),
            Item::Document(document) => ("document", document.document_id),
            Item::Chat(chat) => ("chat", chat.id),
        })
        .collect::<Vec<_>>();
    assert_eq!(
        children,
        vec![
            ("project", CHILD_ID.to_owned()),
            (
                "document",
                "20000000-0000-0000-0000-000000000001".to_owned()
            ),
            ("chat", "30000000-0000-0000-0000-000000000001".to_owned()),
        ]
    );
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("projects_test_data"))
)]
async fn preview_preserves_found_and_missing_input_entries(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let repo = test_repo(pool);
    let missing = "10000000-0000-0000-0000-000000000099".to_owned();
    let previews = repo
        .batch_get_project_preview(&[CHILD_ID.to_owned(), missing.clone()], None)
        .await?;

    match &previews[0] {
        ProjectPreviewV2::Found(project) => {
            assert_eq!(project.id, CHILD_ID);
            assert_eq!(project.path, vec!["Root", "First child"]);
        }
        ProjectPreviewV2::DoesNotExist(_) => panic!("child should exist"),
    }
    match &previews[1] {
        ProjectPreviewV2::DoesNotExist(project) => assert_eq!(project.id, missing),
        ProjectPreviewV2::Found(_) => panic!("missing project should not be found"),
    }
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("projects_test_data"))
)]
async fn trashed_project_previews_only_for_its_owner(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let repo = test_repo(pool);
    let trashed = "10000000-0000-0000-0000-000000000004".to_owned();
    let ids = [trashed.clone(), CHILD_ID.to_owned()];
    let Owner::User(owner_id) = project_owner() else {
        panic!("the fixture's projects belong to a user");
    };
    let other = MacroUserIdStr::try_from("macro|preview-other@example.com")?;

    for viewer in [None, Some(other)] {
        let previews = repo.batch_get_project_preview(&ids, viewer.clone()).await?;
        assert!(
            matches!(&previews[0], ProjectPreviewV2::DoesNotExist(project) if project.id == trashed),
            "{viewer:?} must not see the trashed project"
        );
        assert!(matches!(&previews[1], ProjectPreviewV2::Found(project) if project.id == CHILD_ID));
    }

    let previews = repo.batch_get_project_preview(&ids, Some(owner_id)).await?;
    match &previews[0] {
        ProjectPreviewV2::Found(project) => {
            assert_eq!(project.path, vec!["Root", "Deleted child"]);
        }
        ProjectPreviewV2::DoesNotExist(_) => panic!("the owner still sees its trashed project"),
    }
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("projects_test_data"))
)]
async fn reads_share_permissions_and_bumps_modified_timestamp(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let repo = test_repo(pool);
    let permission = repo.get_project_share_permission(ROOT_ID).await?;
    assert_eq!(permission.id, "share-root");
    assert_eq!(permission.owner, "macro|owner@test.com");
    assert_eq!(permission.link_share, Some(LinkShare::Public));
    assert_eq!(permission.link_share_access_level, Some(AccessLevel::Edit));
    assert_eq!(
        permission.channel_share_permissions.expect("channel").len(),
        1
    );

    let before = repo
        .get_project_by_id(ROOT_ID)
        .await?
        .expect("root")
        .updated_at;
    repo.update_project_modified(ROOT_ID).await?;
    let after = repo
        .get_project_by_id(ROOT_ID)
        .await?
        .expect("root")
        .updated_at;
    assert!(after > before);
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("projects_test_data"))
)]
async fn create_keeps_the_last_edit_time_it_is_given(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let repo = test_repo(pool.clone());
    let project = repo
        .create_project(CreateProjectArgs {
            owner: project_owner(),
            name: "Imported".to_owned(),
            parent_id: Some(ROOT_ID.to_owned()),
            share_permission: SharePermissionV2::new_project_share_permission(None),
            updated_at: Some(chrono::DateTime::UNIX_EPOCH),
        })
        .await?;

    let updated_at = sqlx::query_scalar!(
        r#"SELECT "updatedAt"::text AS "updated_at!" FROM "Project" WHERE id = $1"#,
        project.id,
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(updated_at, "1970-01-01 00:00:00");
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("projects_test_data"))
)]
async fn create_is_atomic_and_inserts_all_metadata(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let repo = test_repo(pool.clone());
    let permission = SharePermissionV2::new_project_share_permission(None);
    let project = repo
        .create_project(CreateProjectArgs {
            owner: project_owner(),
            name: "Created".to_owned(),
            parent_id: Some(ROOT_ID.to_owned()),
            share_permission: permission.clone(),
            updated_at: None,
        })
        .await?;

    let metadata_count = sqlx::query_scalar!(
        r#"
        SELECT COUNT(*) AS "count!"
        FROM "ProjectPermission" permission
        JOIN "UserHistory" history ON history."itemId" = permission."projectId"
        JOIN entity_access access ON access.entity_id::text = permission."projectId"
        WHERE permission."projectId" = $1
          AND history."itemType" = 'project'
          AND access.access_level = 'owner'
        "#,
        project.id,
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(metadata_count, 1);
    assert_eq!(
        project_share_permission_columns(&pool, &project.id).await,
        StoredSharePermission {
            link_share: None,
            link_share_access_level: None,
        }
    );

    let entity = fetch_entity_row(&pool, &project.id).await;
    assert_eq!(entity.owner_type, "user");
    assert_eq!(entity.owner_id, "macro|owner@test.com");
    assert_eq!(entity.entity_type, "project");
    assert_eq!(entity.deleted_at, None);

    let entity_count_before_failed_create = count_entity_rows(&pool).await;

    assert!(
        repo.create_project(CreateProjectArgs {
            owner: project_owner(),
            name: "Must roll back".to_owned(),
            parent_id: Some("missing-parent".to_owned()),
            share_permission: permission,
            updated_at: None,
        })
        .await
        .is_err()
    );
    let rolled_back = sqlx::query_scalar!(
        r#"SELECT COUNT(*) AS "count!" FROM "Project" WHERE name = 'Must roll back'"#
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(rolled_back, 0);
    let rolled_back_entity: i64 = sqlx::query_scalar(
        r#"
        SELECT COUNT(*)
        FROM entity
        JOIN "Project" ON "Project".id = entity.id::text
        WHERE "Project".name = 'Must roll back'
        "#,
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(rolled_back_entity, 0);
    assert_eq!(
        count_entity_rows(&pool).await,
        entity_count_before_failed_create
    );
    Ok(())
}

#[derive(Debug, PartialEq)]
struct OwnershipRowCounts {
    projects: i64,
    entities: i64,
    grants: i64,
}

async fn ownership_row_counts(pool: &Pool<Postgres>) -> OwnershipRowCounts {
    sqlx::query_as!(
        OwnershipRowCounts,
        r#"
        SELECT
            (SELECT COUNT(*) FROM "Project") AS "projects!",
            (SELECT COUNT(*) FROM entity) AS "entities!",
            (SELECT COUNT(*) FROM entity_access) AS "grants!"
        "#,
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("projects_test_data"))
)]
async fn unsponsored_bot_owner_leaves_no_project_rows(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let bot_project = || CreateProjectArgs {
        owner: Owner::Bot(bot_id::BotId::TEST_A),
        name: "Bot project".to_owned(),
        parent_id: None,
        share_permission: SharePermissionV2::new_project_share_permission(None),
        updated_at: None,
    };
    let before = ownership_row_counts(&pool).await;

    assert!(
        test_repo(pool.clone())
            .create_project(bot_project())
            .await
            .is_err()
    );
    assert_eq!(ownership_row_counts(&pool).await, before);

    test_repo_with(pool.clone(), SponsoredBy(project_owner()))
        .create_project(bot_project())
        .await?;
    assert_eq!(
        ownership_row_counts(&pool).await,
        OwnershipRowCounts {
            projects: before.projects + 1,
            entities: before.entities + 1,
            grants: before.grants + 2,
        }
    );
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("projects_test_data"))
)]
async fn create_defaults_enabled_link_share_to_view(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let repo = test_repo(pool.clone());
    let mut permission = SharePermissionV2::new_project_share_permission(None);
    permission.link_share = Some(LinkShare::Team);

    let project = repo
        .create_project(CreateProjectArgs {
            owner: project_owner(),
            name: "Team project".to_owned(),
            parent_id: None,
            share_permission: permission,
            updated_at: None,
        })
        .await?;

    assert_eq!(
        project_share_permission_columns(&pool, &project.id).await,
        StoredSharePermission {
            link_share: Some("TEAM".to_owned()),
            link_share_access_level: Some("view".to_owned()),
        }
    );
    let permission = repo.get_project_share_permission(&project.id).await?;
    assert_eq!(permission.link_share, Some(LinkShare::Team));
    assert_eq!(permission.link_share_access_level, Some(AccessLevel::View));
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("projects_test_data"))
)]
async fn edit_supports_parent_flags_and_sharing(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let repo = test_repo(pool.clone());
    let unchanged = repo
        .edit_project(EditProjectArgs {
            project_id: CHILD_ID.to_owned(),
            name: Some("Renamed".to_owned()),
            update_parent: false,
            parent_id: None,
            share_permission: None,
            team_share: None,
        })
        .await?;
    assert_eq!(unchanged.parent_id.as_deref(), Some(ROOT_ID));

    let moved = repo
        .edit_project(EditProjectArgs {
            project_id: CHILD_ID.to_owned(),
            name: None,
            update_parent: true,
            parent_id: Some("10000000-0000-0000-0000-000000000005".to_owned()),
            share_permission: None,
            team_share: None,
        })
        .await?;
    assert_eq!(
        moved.parent_id.as_deref(),
        Some("10000000-0000-0000-0000-000000000005")
    );

    let updated = repo
        .edit_project(EditProjectArgs {
            project_id: ROOT_ID.to_owned(),
            name: None,
            update_parent: true,
            parent_id: None,
            share_permission: Some(UpdateSharePermissionRequestV2 {
                link_share: Some(Some(LinkShare::Team)),
                link_share_access_level: Some(None),
                team_share_access_level: None,
                channel_share_permissions: None,
            }),
            team_share: None,
        })
        .await?;
    assert!(updated.parent_id.is_none());
    assert_eq!(
        project_share_permission_columns(&pool, ROOT_ID).await,
        StoredSharePermission {
            link_share: Some("TEAM".to_owned()),
            link_share_access_level: Some("view".to_owned()),
        }
    );

    repo.edit_project(EditProjectArgs {
        project_id: ROOT_ID.to_owned(),
        name: None,
        update_parent: false,
        parent_id: None,
        share_permission: Some(UpdateSharePermissionRequestV2 {
            link_share: None,
            link_share_access_level: Some(Some(AccessLevel::Comment)),
            team_share_access_level: None,
            channel_share_permissions: None,
        }),
        team_share: None,
    })
    .await?;
    assert_eq!(
        project_share_permission_columns(&pool, ROOT_ID).await,
        StoredSharePermission {
            link_share: Some("TEAM".to_owned()),
            link_share_access_level: Some("comment".to_owned()),
        }
    );

    repo.edit_project(EditProjectArgs {
        project_id: ROOT_ID.to_owned(),
        name: None,
        update_parent: false,
        parent_id: None,
        share_permission: Some(UpdateSharePermissionRequestV2 {
            link_share: Some(Some(LinkShare::Public)),
            link_share_access_level: Some(Some(AccessLevel::Edit)),
            team_share_access_level: None,
            channel_share_permissions: None,
        }),
        team_share: None,
    })
    .await?;
    let before_omitted_update = project_share_permission_columns(&pool, ROOT_ID).await;
    assert_eq!(
        before_omitted_update,
        StoredSharePermission {
            link_share: Some("PUBLIC".to_owned()),
            link_share_access_level: Some("edit".to_owned()),
        }
    );

    repo.edit_project(EditProjectArgs {
        project_id: ROOT_ID.to_owned(),
        name: None,
        update_parent: false,
        parent_id: None,
        share_permission: Some(UpdateSharePermissionRequestV2 {
            link_share: None,
            link_share_access_level: None,
            team_share_access_level: None,
            channel_share_permissions: None,
        }),
        team_share: None,
    })
    .await?;
    assert_eq!(
        project_share_permission_columns(&pool, ROOT_ID).await,
        before_omitted_update
    );

    repo.edit_project(EditProjectArgs {
        project_id: ROOT_ID.to_owned(),
        name: None,
        update_parent: false,
        parent_id: None,
        share_permission: Some(UpdateSharePermissionRequestV2 {
            link_share: Some(None),
            link_share_access_level: Some(Some(AccessLevel::Edit)),
            team_share_access_level: None,
            channel_share_permissions: None,
        }),
        team_share: None,
    })
    .await?;
    assert_eq!(
        project_share_permission_columns(&pool, ROOT_ID).await,
        StoredSharePermission {
            link_share: None,
            link_share_access_level: None,
        }
    );
    let permission = repo.get_project_share_permission(ROOT_ID).await?;
    assert_eq!(permission.link_share, None);
    assert_eq!(permission.link_share_access_level, None);
    assert_eq!(
        permission.channel_share_permissions.expect("channel").len(),
        1
    );
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("projects_test_data"))
)]
async fn recursive_detection_and_soft_delete_output(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let repo = test_repo(pool.clone());
    let move_root_under = |parent: &str| EditProjectArgs {
        project_id: ROOT_ID.to_owned(),
        name: None,
        update_parent: true,
        parent_id: Some(parent.to_owned()),
        share_permission: None,
        team_share: None,
    };
    assert!(matches!(
        repo.edit_project(move_root_under(ROOT_ID)).await,
        Err(ProjectError::RecursiveNesting)
    ));
    assert!(matches!(
        repo.edit_project(move_root_under(CHILD_ID)).await,
        Err(ProjectError::RecursiveNesting)
    ));

    let result = repo.soft_delete_project(ROOT_ID).await?;
    assert_eq!(result.project_ids.len(), 3);
    assert_eq!(result.document_ids.len(), 2);
    assert_eq!(result.chat_ids.len(), 2);
    let remaining_history = sqlx::query_scalar!(
        r#"SELECT COUNT(*) AS "count!" FROM "UserHistory" WHERE "itemId" = $1"#,
        ROOT_ID,
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(remaining_history, 0);
    let root_entity = fetch_entity_row(&pool, ROOT_ID).await;
    assert!(root_entity.deleted_at.is_some());
    assert!(
        fetch_entity_row(&pool, DOCUMENT_ID)
            .await
            .deleted_at
            .is_some()
    );
    assert!(
        fetch_entity_row(&pool, DELETED_DOCUMENT_ID)
            .await
            .deleted_at
            .is_some()
    );
    assert!(fetch_entity_row(&pool, CHAT_ID).await.deleted_at.is_some());
    assert!(
        fetch_entity_row(&pool, DELETED_CHAT_ID)
            .await
            .deleted_at
            .is_some()
    );
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("projects_test_data"))
)]
async fn revert_restores_subtree_and_handles_parent_state(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let repo = test_repo(pool.clone());
    sqlx::query!(
        r#"UPDATE "Project" SET "parentId" = $2 WHERE id = $1"#,
        ROOT_ID,
        DELETED_ID
    )
    .execute(&pool)
    .await?;
    repo.soft_delete_project(ROOT_ID).await?;
    let restored = repo
        .revert_delete_project(ROOT_ID, Some(DELETED_ID.to_owned()))
        .await?;
    assert_eq!(restored.project_ids.len(), 4);
    assert!(
        repo.get_basic_project(ROOT_ID)
            .await?
            .expect("root")
            .parent_id
            .is_none()
    );
    assert!(repo.get_project_by_id(CHILD_ID).await?.is_some());
    assert_eq!(fetch_entity_row(&pool, ROOT_ID).await.deleted_at, None);

    repo.soft_delete_project(CHILD_ID).await?;
    repo.revert_delete_project(CHILD_ID, Some(ROOT_ID.to_owned()))
        .await?;
    assert_eq!(
        repo.get_basic_project(CHILD_ID)
            .await?
            .expect("child")
            .parent_id
            .as_deref(),
        Some(ROOT_ID)
    );
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("projects_test_data"))
)]
async fn purge_returns_outputs_and_removes_access_and_permissions(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let repo = test_repo(pool.clone());
    let deleted = repo.soft_delete_project(ROOT_ID).await?;
    let document_id = &deleted.document_ids[0];
    let bom_id = sqlx::query_scalar!(
        r#"INSERT INTO "DocumentBom" ("documentId") VALUES ($1) RETURNING id"#,
        document_id,
    )
    .fetch_one(&pool)
    .await?;
    sqlx::query!(
        r#"
        INSERT INTO "BomPart" (sha, path, "documentBomId")
        VALUES ('shared-sha', 'one', $1), ('shared-sha', 'two', $1), ('other-sha', 'three', $1)
        "#,
        bom_id,
    )
    .execute(&pool)
    .await?;

    let result = repo.purge_deleted_project_tree(ROOT_ID).await?;
    assert_eq!(result.project_ids.len(), 4);
    assert_eq!(result.documents.len(), 2);
    assert_eq!(result.chat_ids.len(), 2);
    assert_eq!(
        result.bom_shas,
        vec![("other-sha".to_owned(), 1), ("shared-sha".to_owned(), 2)]
    );

    let purged_ids = result
        .project_ids
        .iter()
        .chain(result.documents.iter().map(|(id, _)| id))
        .chain(&result.chat_ids)
        .cloned()
        .collect::<Vec<_>>();
    let remaining_access = sqlx::query_scalar!(
        r#"SELECT COUNT(*) AS "count!" FROM entity_access WHERE entity_id::text = ANY($1)"#,
        &purged_ids,
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(remaining_access, 0);
    assert_eq!(count_entity_rows_for_ids(&pool, &purged_ids).await, 0);
    let remaining_permissions = sqlx::query_scalar!(
        r#"SELECT COUNT(*) AS "count!" FROM "ProjectPermission" WHERE "projectId" = ANY($1)"#,
        &result.project_ids,
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(remaining_permissions, 0);
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("projects_test_data"))
)]
async fn purge_rolls_back_all_deletions(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let repo = test_repo(pool.clone());
    repo.soft_delete_project(ROOT_ID).await?;

    let mut transaction = pool.begin().await?;
    let result = super::delete::purge_deleted_project_tree(&mut transaction, ROOT_ID).await?;
    assert!(!result.project_ids.is_empty());
    transaction.rollback().await?;

    assert!(repo.get_basic_project(ROOT_ID).await?.is_some());
    let access_count = sqlx::query_scalar!(
        r#"SELECT COUNT(*) AS "count!" FROM entity_access WHERE entity_id::text = $1"#,
        ROOT_ID,
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(access_count, 2);
    assert_eq!(count_entity_rows_for_id(&pool, ROOT_ID).await, 1);
    let permission_count = sqlx::query_scalar!(
        r#"SELECT COUNT(*) AS "count!" FROM "ProjectPermission" WHERE "projectId" = $1"#,
        ROOT_ID,
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(permission_count, 1);
    Ok(())
}

fn nested_upload_args() -> anyhow::Result<UploadFolderRepoArgs> {
    let file = FolderItem {
        name: "nested.pdf".to_owned(),
        full_name: "nested.pdf".to_owned(),
        file_type: Some(FileType::Pdf),
        relative_path: "/Upload/Nested".to_owned(),
        sha: "upload-sha".to_owned(),
    };
    let root_folder = FileSystemNode::Folder(HashMap::from([
        (
            "Nested".to_owned(),
            FileSystemNode::Folder(HashMap::from([(
                "nested.pdf".to_owned(),
                FileSystemNode::File(file),
            )])),
        ),
        ("Empty".to_owned(), FileSystemNode::Folder(HashMap::new())),
    ]));
    let mut share_permission = SharePermissionV2::new_project_share_permission(None);
    share_permission.link_share = Some(LinkShare::Team);
    Ok(UploadFolderRepoArgs {
        user_id: MacroUserIdStr::parse_from_str("macro|owner@test.com")?.into_owned(),
        share_permission,
        root_folder,
        root_folder_name: "Upload".to_owned(),
        upload_request_id: "lambda-request-id".to_owned(),
        parent_id: Some(ROOT_ID.to_owned()),
    })
}

async fn direct_grants(pool: &Pool<Postgres>, id: &str) -> Vec<(String, String, String)> {
    sqlx::query!(
        r#"
        SELECT source_type::text AS "source_type!", source_id,
               access_level::text AS "access_level!"
        FROM entity_access
        WHERE entity_id::text = $1 AND granted_from_project_id IS NULL
        ORDER BY source_type::text, source_id
        "#,
        id,
    )
    .fetch_all(pool)
    .await
    .unwrap()
    .into_iter()
    .map(|row| (row.source_type, row.source_id, row.access_level))
    .collect()
}

#[derive(Debug, PartialEq)]
struct UploaderRows {
    upload_projects: i64,
    documents: i64,
    entities: i64,
    grants: i64,
}

async fn uploader_rows(pool: &Pool<Postgres>) -> UploaderRows {
    sqlx::query_as!(
        UploaderRows,
        r#"
        SELECT
            (SELECT COUNT(*) FROM "Project" WHERE "uploadRequestId" = 'lambda-request-id')
                AS "upload_projects!",
            (SELECT COUNT(*) FROM "Document" WHERE owner = $1) AS "documents!",
            (SELECT COUNT(*) FROM entity WHERE owner_id = $1) AS "entities!",
            (SELECT COUNT(*) FROM entity_access WHERE source_id = $1) AS "grants!"
        "#,
        "macro|owner@test.com",
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("projects_test_data"))
)]
async fn upload_folder_preserves_tree_metadata_and_compensates(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let repo = test_repo(pool.clone());
    let result = repo.upload_folder(nested_upload_args()?).await?;

    assert_eq!(result.project_ids.len(), 3);
    assert_eq!(result.documents.len(), 1);
    let FileSystemNodeWithIds::Folder { project_id, .. } = &result.file_system else {
        panic!("root must be a folder");
    };
    let root = sqlx::query!(
        r#"
        SELECT "parentId" AS parent_id, "uploadPending" AS upload_pending,
               "uploadRequestId" AS upload_request_id
        FROM "Project" WHERE id = $1
        "#,
        project_id,
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(root.parent_id.as_deref(), Some(ROOT_ID));
    assert!(root.upload_pending);
    assert_eq!(root.upload_request_id.as_deref(), Some("lambda-request-id"));
    assert_eq!(result.documents[0].project_name.as_deref(), Some("Nested"));

    let document_ids = result
        .documents
        .iter()
        .map(|document| document.document_id.clone())
        .collect::<Vec<_>>();
    let created_permissions = sqlx::query_scalar!(
        r#"
        WITH created_permission_ids AS (
            SELECT "sharePermissionId" AS id
            FROM "ProjectPermission"
            WHERE "projectId" = ANY($1)
            UNION
            SELECT "sharePermissionId" AS id
            FROM "DocumentPermission"
            WHERE "documentId" = ANY($2)
        )
        SELECT COUNT(*) AS "count!"
        FROM "SharePermission" permission
        WHERE permission.id IN (SELECT id FROM created_permission_ids)
          AND permission."linkShare" = 'TEAM'
          AND permission."linkShareAccessLevel" = 'view'
        "#,
        &result.project_ids,
        &document_ids,
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(created_permissions, 4);

    let uploader_grant = || {
        (
            "user".to_owned(),
            "macro|owner@test.com".to_owned(),
            "owner".to_owned(),
        )
    };
    for project_id in &result.project_ids {
        let entity = fetch_entity_row(&pool, project_id).await;
        assert_eq!(entity.owner_type, "user");
        assert_eq!(entity.owner_id, "macro|owner@test.com");
        assert_eq!(entity.entity_type, "project");
        assert_eq!(direct_grants(&pool, project_id).await, [uploader_grant()]);
    }
    let document_entity = fetch_entity_row(&pool, &result.documents[0].document_id).await;
    assert_eq!(document_entity.owner_type, "user");
    assert_eq!(document_entity.owner_id, "macro|owner@test.com");
    assert_eq!(document_entity.entity_type, "document");
    assert_eq!(
        direct_grants(&pool, &result.documents[0].document_id).await,
        [uploader_grant()]
    );

    repo.delete_uploaded_tree(&result.project_ids, &document_ids)
        .await?;
    let remaining = sqlx::query_scalar!(
        r#"SELECT COUNT(*) AS "count!" FROM "Project" WHERE id = ANY($1)"#,
        &result.project_ids,
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(remaining, 0);
    let remaining_access = sqlx::query_scalar!(
        r#"SELECT COUNT(*) AS "count!" FROM entity_access WHERE entity_id::text = ANY($1)"#,
        &document_ids,
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(remaining_access, 0);
    assert_eq!(
        count_entity_rows_for_ids(&pool, &result.project_ids).await,
        0
    );
    assert_eq!(count_entity_rows_for_ids(&pool, &document_ids).await, 0);
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("projects_test_data"))
)]
async fn upload_folder_rolls_back_the_whole_tree_when_a_registration_fails(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let repo = test_repo(pool.clone());
    let before = uploader_rows(&pool).await;
    sqlx::raw_sql(
        r#"
        CREATE FUNCTION reject_document_grant() RETURNS trigger LANGUAGE plpgsql AS $$
        BEGIN RAISE EXCEPTION 'injected document grant failure'; END $$;
        CREATE TRIGGER reject_document_grant BEFORE INSERT ON entity_access
        FOR EACH ROW WHEN (NEW.entity_type = 'document') EXECUTE FUNCTION reject_document_grant();
    "#,
    )
    .execute(&pool)
    .await?;

    assert!(repo.upload_folder(nested_upload_args()?).await.is_err());
    assert_eq!(uploader_rows(&pool).await, before);

    sqlx::raw_sql("DROP TRIGGER reject_document_grant ON entity_access")
        .execute(&pool)
        .await?;
    repo.upload_folder(nested_upload_args()?).await?;
    assert_eq!(
        uploader_rows(&pool).await,
        UploaderRows {
            upload_projects: before.upload_projects + 3,
            documents: before.documents + 1,
            entities: before.entities + 4,
            grants: before.grants + 4,
        }
    );
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("projects_test_data"))
)]
async fn mark_uploaded_is_recursive_and_rejects_missing_root(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let repo = test_repo(pool.clone());
    let uploaded_tree = repo
        .mark_projects_uploaded("10000000-0000-0000-0000-000000000006")
        .await?;
    assert_eq!(uploaded_tree.id, "10000000-0000-0000-0000-000000000006");
    assert_eq!(uploaded_tree.name, "Owner pending");
    assert_eq!(uploaded_tree.user_id.as_ref(), "macro|owner@test.com");
    assert_eq!(uploaded_tree.parent_id, None);
    assert!(uploaded_tree.upload_pending_transitioned);

    let mut project_ids = uploaded_tree.project_ids;
    project_ids.sort();
    assert_eq!(
        project_ids,
        [
            "10000000-0000-0000-0000-000000000006".to_owned(),
            "10000000-0000-0000-0000-000000000008".to_owned(),
        ]
    );
    let pending = sqlx::query_scalar!(
        r#"SELECT COUNT(*) AS "count!" FROM "Project" WHERE id = ANY($1) AND "uploadPending""#,
        &project_ids,
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(pending, 0);

    let repeated = repo
        .mark_projects_uploaded("10000000-0000-0000-0000-000000000006")
        .await?;
    assert!(!repeated.upload_pending_transitioned);
    let mut repeated_project_ids = repeated.project_ids;
    repeated_project_ids.sort();
    assert_eq!(repeated_project_ids, project_ids);

    let missing_error = repo.mark_projects_uploaded("missing").await.unwrap_err();
    assert!(matches!(missing_error, sqlx::Error::RowNotFound));
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("projects_test_data"))
)]
async fn project_tree_lists_live_descendants_parents_first(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let repo = test_repo(pool);

    let tree = repo.get_project_tree(ROOT_ID, 10).await?;

    assert_eq!(
        tree.folders,
        vec![
            ProjectTreeFolder {
                id: CHILD_ID.to_string(),
                parent_id: ROOT_ID.to_string(),
                name: "First child".to_string(),
            },
            ProjectTreeFolder {
                id: "10000000-0000-0000-0000-000000000003".to_string(),
                parent_id: CHILD_ID.to_string(),
                name: "Grandchild".to_string(),
            },
        ]
    );
    assert_eq!(
        tree.items,
        vec![
            ProjectTreeItem {
                kind: ProjectItemKind::Document,
                id: DOCUMENT_ID.to_string(),
                project_id: ROOT_ID.to_string(),
                name: "Document".to_string(),
            },
            ProjectTreeItem {
                kind: ProjectItemKind::Chat,
                id: CHAT_ID.to_string(),
                project_id: ROOT_ID.to_string(),
                name: "Chat".to_string(),
            },
        ]
    );

    let capped = repo.get_project_tree(ROOT_ID, 1).await?;
    assert_eq!(capped.folders.len(), 1);
    assert_eq!(capped.items.len(), 2);

    let leaf = repo
        .get_project_tree("10000000-0000-0000-0000-000000000003", 10)
        .await?;
    assert_eq!(leaf, ProjectTree::default());
    Ok(())
}

const OWNER_ONLY_ID: &str = "10000000-0000-0000-0000-000000000005";

fn assert_refused<T: std::fmt::Debug, E: std::fmt::Debug>(outcome: Result<T, E>) {
    let error = format!("{:?}", outcome.expect_err("a sharing refusal"));
    assert!(
        error.contains(agent_attribution::context::SharingRefused::MESSAGE),
        "expected a sharing refusal, got {error}"
    );
}

async fn parent_of(pool: &Pool<Postgres>, id: &str) -> Option<String> {
    sqlx::query_scalar!(r#"SELECT "parentId" FROM "Project" WHERE id = $1"#, id)
        .fetch_one(pool)
        .await
        .expect("project")
}

/// The root folder is shared with a viewer, so filing a folder in it under a
/// scope that may not share would give the viewer the folder: nothing is
/// written. A folder only its owner can open takes new folders as before.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("projects_test_data"))
)]
async fn a_scoped_session_cant_file_a_folder_in_a_shared_one(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    use agent_attribution::scope::SessionScope;
    use {agent_attribution::context::Attribution, agent_attribution::context::scope_attribution};

    let repo = test_repo(pool.clone());
    let create_in = |parent: &str| CreateProjectArgs {
        owner: project_owner(),
        name: "Scoped".to_owned(),
        parent_id: Some(parent.to_owned()),
        share_permission: SharePermissionV2::new_project_share_permission(None),
        updated_at: None,
    };
    let no_send = Attribution {
        scope: Some(SessionScope::NoSend),
        ..Attribution::default()
    };
    let projects_before = count_entity_rows(&pool).await;

    scope_attribution(no_send, async {
        assert_refused(repo.create_project(create_in(ROOT_ID)).await);
        assert_refused(
            repo.edit_project(EditProjectArgs {
                project_id: OWNER_ONLY_ID.to_owned(),
                name: None,
                update_parent: true,
                parent_id: Some(ROOT_ID.to_owned()),
                share_permission: None,
                team_share: None,
            })
            .await,
        );
    })
    .await;
    assert_eq!(count_entity_rows(&pool).await, projects_before);
    assert_eq!(parent_of(&pool, OWNER_ONLY_ID).await, None);

    let created = scope_attribution(no_send, repo.create_project(create_in(OWNER_ONLY_ID))).await?;
    assert_eq!(created.parent_id.as_deref(), Some(OWNER_ONLY_ID));
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn soft_delete_detaches_nested_project_backing_folder_and_rename_syncs_initiative(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let owner_id = project_owner().principal_id();
    let owner_email = owner_id.trim_start_matches("macro|");
    let owner_mu_id = uuid::Uuid::now_v7();
    sqlx::query(
        r#"INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES ($1, $2, $3, $2) ON CONFLICT DO NOTHING"#,
    )
    .bind(owner_mu_id)
    .bind(&owner_id)
    .bind(owner_email)
    .execute(&pool)
    .await?;
    sqlx::query(
        r#"INSERT INTO "User" (id, email, macro_user_id) VALUES ($1, $2, $3) ON CONFLICT DO NOTHING"#,
    )
    .bind(&owner_id)
    .bind(owner_email)
    .bind(owner_mu_id)
    .execute(&pool)
    .await?;

    let repo = test_repo(pool.clone());
    let parent = repo
        .create_project(CreateProjectArgs {
            owner: project_owner(),
            name: "Clients".to_owned(),
            parent_id: None,
            share_permission: SharePermissionV2::new_project_share_permission(None),
            updated_at: None,
        })
        .await?;
    let backing = repo
        .create_project(CreateProjectArgs {
            owner: project_owner(),
            name: "Client Portal".to_owned(),
            parent_id: Some(parent.id.clone()),
            share_permission: SharePermissionV2::new_project_share_permission(None),
            updated_at: None,
        })
        .await?;

    let initiative_id = uuid::Uuid::now_v7();
    let sp_id: String = sqlx::query_scalar(
        r#"INSERT INTO "SharePermission" ("createdAt", "updatedAt") VALUES (NOW(), NOW()) RETURNING id"#,
    )
    .fetch_one(&pool)
    .await?;
    sqlx::query(
        r#"INSERT INTO initiative (id, name, owner_user_id, share_permission_id) VALUES ($1, $2, $3, $4)"#,
    )
    .bind(initiative_id)
    .bind("Client Portal")
    .bind(project_owner().principal_id())
    .bind(&sp_id)
    .execute(&pool)
    .await?;
    sqlx::query(r#"UPDATE "Project" SET initiative_id = $1 WHERE id = $2"#)
        .bind(initiative_id)
        .bind(&backing.id)
        .execute(&pool)
        .await?;

    // Renaming the backing folder syncs `initiative.name`.
    let renamed = repo
        .edit_project(EditProjectArgs {
            project_id: backing.id.clone(),
            name: Some("Client Portal v2".to_owned()),
            update_parent: false,
            parent_id: None,
            share_permission: None,
            team_share: None,
        })
        .await?;
    assert_eq!(renamed.initiative_id, Some(initiative_id));
    let init_name: String = sqlx::query_scalar("SELECT name FROM initiative WHERE id = $1")
        .bind(initiative_id)
        .fetch_one(&pool)
        .await?;
    assert_eq!(init_name, "Client Portal v2");

    // Folder tree for duplication skips nested project backing folders.
    let tree = repo.get_project_tree(&parent.id, 100).await?;
    assert!(tree.folders.is_empty());

    // Soft-deleting the parent folder detaches the nested project backing folder to root
    // instead of trashing it.
    let deleted = repo.soft_delete_project(&parent.id).await?;
    assert_eq!(deleted.project_ids, vec![parent.id.clone()]);
    assert_eq!(deleted.detached_initiative_folders.len(), 1);
    assert_eq!(deleted.detached_initiative_folders[0].folder_id, backing.id);
    assert_eq!(
        deleted.detached_initiative_folders[0].previous_parent_id,
        parent.id
    );
    assert_eq!(
        deleted.detached_initiative_folders[0].initiative_id,
        initiative_id
    );

    let reloaded = repo
        .get_basic_project(&backing.id)
        .await?
        .expect("backing folder still exists");
    assert_eq!(reloaded.deleted_at, None);
    assert_eq!(reloaded.parent_id, None);
    assert_eq!(reloaded.initiative_id, Some(initiative_id));
    Ok(())
}

mod cycles;
