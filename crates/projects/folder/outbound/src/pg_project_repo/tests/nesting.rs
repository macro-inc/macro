//! The folder depth limit and cycle refusal, enforced by MacroDB's
//! `project_check_nesting` triggers and mapped to typed errors.

use std::time::Duration;

use share_permission_db_utils::team_share;

use super::*;
use folder_core::models::MAX_FOLDER_DEPTH;

fn create_args(name: &str, parent_id: Option<&str>) -> CreateProjectArgs {
    CreateProjectArgs {
        owner: project_owner(),
        name: name.to_owned(),
        parent_id: parent_id.map(str::to_owned),
        share_permission: SharePermissionV2::new_project_share_permission(None),
        updated_at: None,
    }
}

fn move_args(project_id: &str, parent_id: Option<&str>) -> EditProjectArgs {
    EditProjectArgs {
        project_id: project_id.to_owned(),
        name: None,
        update_parent: true,
        parent_id: parent_id.map(str::to_owned),
        share_permission: None,
        team_share: None,
    }
}

/// Write `parent_id` as `project_id`'s parent with the move trigger off, the
/// way a cycle was stored before `project_check_nesting` existed.
async fn store_parent_without_checks(
    pool: &Pool<Postgres>,
    project_id: &str,
    parent_id: &str,
) -> anyhow::Result<()> {
    sqlx::query(r#"ALTER TABLE "Project" DISABLE TRIGGER project_check_nesting_move"#)
        .execute(pool)
        .await?;
    sqlx::query(r#"UPDATE "Project" SET "parentId" = $1 WHERE id = $2"#)
        .bind(parent_id)
        .bind(project_id)
        .execute(pool)
        .await?;
    sqlx::query(r#"ALTER TABLE "Project" ENABLE TRIGGER project_check_nesting_move"#)
        .execute(pool)
        .await?;
    Ok(())
}

/// Create folders below `ROOT_ID` (depth 1) until the chain reaches `depth`,
/// returning the ids from depth 1 down.
async fn chain_to_depth(repo: &TestRepo, depth: u8) -> anyhow::Result<Vec<String>> {
    let mut chain = vec![ROOT_ID.to_owned()];
    for level in 2..=depth {
        let parent = chain.last().map(String::as_str);
        let created = repo
            .create_project(create_args(&format!("Level {level}"), parent))
            .await?;
        chain.push(created.id);
    }
    Ok(chain)
}

async fn project_count(pool: &PgPool) -> i64 {
    sqlx::query_scalar(r#"SELECT COUNT(*) FROM "Project""#)
        .fetch_one(pool)
        .await
        .unwrap()
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("projects_test_data"))
)]
async fn create_and_move_stop_at_the_depth_limit(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let repo = test_repo(pool.clone());
    let chain = chain_to_depth(&repo, MAX_FOLDER_DEPTH).await?;
    let deepest = chain.last().map(String::as_str);

    let too_deep = repo.create_project(create_args("Too deep", deepest)).await;
    assert!(matches!(
        too_deep,
        Err(ProjectError::NestingTooDeep {
            max: MAX_FOLDER_DEPTH
        })
    ));

    // A two-level tree fits under depth 98 but not under depth 99.
    let moved = repo.create_project(create_args("Moved", None)).await?;
    repo.create_project(create_args("Moved child", Some(&moved.id)))
        .await?;
    let depth_99 = &chain[usize::from(MAX_FOLDER_DEPTH) - 2];
    let depth_98 = &chain[usize::from(MAX_FOLDER_DEPTH) - 3];
    assert!(matches!(
        repo.edit_project(move_args(&moved.id, Some(depth_99)))
            .await,
        Err(ProjectError::NestingTooDeep { .. })
    ));
    repo.edit_project(move_args(&moved.id, Some(depth_98)))
        .await?;

    // The chain's own top can't move into the chain.
    assert!(matches!(
        repo.edit_project(move_args(&chain[1], deepest)).await,
        Err(ProjectError::RecursiveNesting)
    ));
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("projects_test_data"))
)]
async fn upload_past_the_depth_limit_writes_nothing(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let repo = test_repo(pool.clone());
    let chain = chain_to_depth(&repo, MAX_FOLDER_DEPTH - 1).await?;
    let before = project_count(&pool).await;

    // The upload's root lands at the limit; its `Nested` folder would pass it.
    let mut args = super::nested_upload_args()?;
    args.parent_id = chain.last().cloned();
    let refused = repo.upload_folder(args).await;

    assert!(matches!(refused, Err(ProjectError::NestingTooDeep { .. })));
    assert_eq!(project_count(&pool).await, before);
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("projects_test_data"))
)]
async fn folders_already_past_the_limit_can_move_up_but_not_deeper(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let repo = test_repo(pool.clone());
    // A tree written before the limit existed.
    sqlx::query(r#"ALTER TABLE "Project" DISABLE TRIGGER project_check_nesting_insert"#)
        .execute(&pool)
        .await?;
    let legacy_depth = MAX_FOLDER_DEPTH + 10;
    let chain = chain_to_depth(&repo, legacy_depth).await?;
    sqlx::query(r#"ALTER TABLE "Project" ENABLE TRIGGER project_check_nesting_insert"#)
        .execute(&pool)
        .await?;
    let deepest = &chain[usize::from(legacy_depth) - 1];
    let past_limit = &chain[usize::from(MAX_FOLDER_DEPTH) + 4];

    // Reading and renaming still work.
    repo.edit_project(EditProjectArgs {
        name: Some("Renamed".to_owned()),
        update_parent: false,
        ..move_args(deepest, None)
    })
    .await?;
    // Nothing new goes below the limit.
    assert!(matches!(
        repo.create_project(create_args("Deeper", Some(deepest)))
            .await,
        Err(ProjectError::NestingTooDeep { .. })
    ));
    let outside = repo.create_project(create_args("Outside", None)).await?;
    assert!(matches!(
        repo.edit_project(move_args(&outside.id, Some(past_limit)))
            .await,
        Err(ProjectError::NestingTooDeep { .. })
    ));
    // A move that keeps the subtree no deeper than it was is allowed.
    repo.edit_project(move_args(past_limit, Some(&chain[10])))
        .await?;
    repo.edit_project(move_args(&chain[50], None)).await?;
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("projects_test_data"))
)]
async fn concurrent_moves_cannot_nest_two_folders_into_each_other(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let repo = test_repo(pool.clone());
    let a = repo.create_project(create_args("A", None)).await?;
    let b = repo.create_project(create_args("B", None)).await?;

    // Another move holds the guard and has filed B under A, not yet committed.
    let mut other = pool.begin().await?;
    team_share::acquire_guard(&mut other).await?;
    sqlx::query(r#"UPDATE "Project" SET "parentId" = $1 WHERE id = $2"#)
        .bind(&a.id)
        .bind(&b.id)
        .execute(other.as_mut())
        .await?;

    let mover = {
        let repo = repo.clone();
        let args = move_args(&a.id, Some(&b.id));
        tokio::spawn(async move { repo.edit_project(args).await })
    };
    // Filing A under B waits for the other move rather than reading the tree
    // it is about to change.
    let mut mover = std::pin::pin!(mover);
    assert!(
        tokio::time::timeout(Duration::from_millis(300), &mut mover)
            .await
            .is_err(),
        "a move went ahead while another held the guard"
    );
    other.commit().await?;

    assert!(matches!(mover.await?, Err(ProjectError::RecursiveNesting)));
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("projects_test_data"))
)]
async fn moves_finish_when_a_cycle_is_already_stored(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let repo = test_repo(pool.clone());
    let x = repo.create_project(create_args("X", None)).await?;
    let y = repo.create_project(create_args("Y", Some(&x.id))).await?;
    let below = repo
        .create_project(create_args("Below", Some(&y.id)))
        .await?;
    let outside = repo.create_project(create_args("Outside", None)).await?;
    store_parent_without_checks(&pool, &x.id, &y.id).await?;

    // Each move holds the guard, so each must end rather than walk the cycle.
    let finish = |args| {
        let repo = repo.clone();
        async move {
            tokio::time::timeout(Duration::from_secs(10), repo.edit_project(args))
                .await
                .expect("a move hung on a stored cycle while holding the guard")
        }
    };
    assert!(matches!(
        finish(move_args(&x.id, Some(&below.id))).await,
        Err(ProjectError::RecursiveNesting)
    ));
    // Below the cycle the depth can't be measured, so the walk stops at the
    // limit and the move is refused as too deep.
    assert!(matches!(
        finish(move_args(&outside.id, Some(&below.id))).await,
        Err(ProjectError::NestingTooDeep { .. })
    ));
    // Moving a member out breaks the cycle.
    finish(move_args(&x.id, Some(&outside.id))).await?;
    Ok(())
}

/// Moving a folder in a stored cycle to the parent it already has, from a
/// session that may not share, is no move: it ends without taking the guard
/// or walking the cycle to check what filing would share.
#[cfg(feature = "service")]
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("projects_test_data"))
)]
async fn a_scoped_move_to_the_current_parent_finishes_on_a_stored_cycle(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    use agent_attribution::context::{Attribution, scope_attribution};
    use agent_attribution::scope::SessionScope;
    use entity_access_core::models::EntityAccessReceipt;
    use entity_kind::EntityType;
    use folder_core::ports::ProjectService;
    use shared_types::project::request::PatchProjectRequestV2;

    let repo = test_repo(pool.clone());
    let x = repo.create_project(create_args("X", None)).await?;
    let y = repo.create_project(create_args("Y", Some(&x.id))).await?;
    store_parent_without_checks(&pool, &x.id, &y.id).await?;
    let projects = crate::duplicate_test::projects(pool.clone());
    let project = repo
        .get_basic_project(&x.id)
        .await?
        .expect("X was just created");
    let receipt = EntityAccessReceipt::dangerously_assert_authenticated_user(
        MacroUserIdStr::try_from(project_owner().principal_id())?,
        &x.id,
        EntityType::Project,
    );
    let no_send = Attribution {
        scope: Some(SessionScope::NoSend),
        ..Attribution::default()
    };

    let moved = tokio::time::timeout(
        Duration::from_secs(10),
        scope_attribution(
            no_send,
            projects.edit_project(
                receipt,
                project,
                PatchProjectRequestV2 {
                    name: None,
                    project_parent_id: Some(y.id.clone()),
                    share_permission: None,
                },
            ),
        ),
    )
    .await
    .expect("a move to the current parent hung on a stored cycle");

    assert!(moved.is_ok(), "{moved:?}");
    assert_eq!(
        parent_of(&pool, &x.id).await.as_deref(),
        Some(y.id.as_str())
    );
    Ok(())
}
