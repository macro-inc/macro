use super::*;
use entity_access_db_utils::inheritance::{get_inheritance_state, set_inheritance};
use entity_access_db_utils::project_grants::inherit_project_grants;
use entity_access_db_utils::{EntityAccessSourceType, insert_entity_access_row};

async fn insert_folder(
    pool: &PgPool,
    folder_id: Uuid,
    name: &str,
    owner: &str,
    parent_id: Option<Uuid>,
) -> anyhow::Result<()> {
    let id_str = folder_id.to_string();
    let parent_str = parent_id.map(|id| id.to_string());
    sqlx::query!(
        r#"
        INSERT INTO "Project" (id, name, "userId", "parentId", "createdAt", "updatedAt")
        VALUES ($1, $2, $3, $4, NOW(), NOW())
        "#,
        id_str,
        name,
        owner,
        parent_str,
    )
    .execute(pool)
    .await?;
    let sp_id = sqlx::query_scalar!(
        r#"INSERT INTO "SharePermission" ("createdAt", "updatedAt") VALUES (NOW(), NOW()) RETURNING id"#
    )
    .fetch_one(pool)
    .await?;
    sqlx::query!(
        r#"INSERT INTO "ProjectPermission" ("projectId", "sharePermissionId") VALUES ($1, $2)"#,
        id_str,
        sp_id,
    )
    .execute(pool)
    .await?;
    let mut tx = pool.begin().await?;
    insert_entity_access_row(
        &mut tx,
        &folder_id,
        EntityType::Project,
        owner,
        EntityAccessSourceType::User,
        AccessLevel::Owner,
    )
    .await?;
    tx.commit().await?;
    Ok(())
}

async fn insert_document_in_folder(
    pool: &PgPool,
    doc_id: Uuid,
    name: &str,
    owner: &str,
    folder_id: Uuid,
) -> anyhow::Result<()> {
    let doc_str = doc_id.to_string();
    let folder_str = folder_id.to_string();
    sqlx::query!(
        r#"
        INSERT INTO "Document" (id, name, owner, "projectId", "createdAt", "updatedAt")
        VALUES ($1, $2, $3, $4, NOW(), NOW())
        "#,
        doc_str,
        name,
        owner,
        folder_str,
    )
    .execute(pool)
    .await?;
    let mut tx = pool.begin().await?;
    insert_entity_access_row(
        &mut tx,
        &doc_id,
        EntityType::Document,
        owner,
        EntityAccessSourceType::User,
        AccessLevel::Owner,
    )
    .await?;
    inherit_project_grants(&mut tx, &doc_id, EntityType::Document, &folder_id).await?;
    tx.commit().await?;
    Ok(())
}

async fn entity_access_levels(
    pool: &PgPool,
    entity_id: Uuid,
    entity_type: &str,
    source_id: &str,
) -> anyhow::Result<Vec<(String, Option<String>)>> {
    let rows = sqlx::query!(
        r#"
        SELECT access_level::text AS "level!", granted_from_project_id
        FROM entity_access
        WHERE entity_id = $1
          AND entity_type = $2
          AND source_id = $3
        ORDER BY granted_from_project_id NULLS FIRST
        "#,
        entity_id,
        entity_type,
        source_id,
    )
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| (row.level, row.granted_from_project_id))
        .collect())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn create_atomically_creates_backing_folder_and_mirrors_grants(
    pool: PgPool,
) -> anyhow::Result<()> {
    insert_user(&pool, OWNER).await?;
    insert_user(&pool, MEMBER).await?;
    let repo = repo(pool.clone());

    let created = repo
        .create(
            create_args(OWNER, "Website Redesign", &[MEMBER]),
            share_off(),
            TeamShareCreation::Unshared,
        )
        .await?;

    let folder_id = created
        .folder_id
        .expect("new initiative must create backing folder");
    assert_eq!(created.parent_folder_id, None);

    // Backing folder exists in "Project" with initiative_id set and registered in entity.
    let row = sqlx::query!(
        r#"SELECT name, initiative_id, "parentId" AS parent_id FROM "Project" WHERE id = $1"#,
        folder_id.to_string(),
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(row.name, "Website Redesign");
    assert_eq!(row.initiative_id, Some(created.id.as_uuid()));
    assert_eq!(row.parent_id, None);

    let registered: bool = sqlx::query_scalar!(
        r#"SELECT EXISTS(SELECT 1 FROM entity WHERE id = $1 AND entity_type = 'project') AS "exists!""#,
        folder_id,
    )
    .fetch_one(&pool)
    .await?;
    assert!(registered);

    // Owner and member grants are mirrored onto both initiative and backing folder.
    assert_eq!(
        entity_access_levels(&pool, folder_id, "project", OWNER).await?,
        vec![("owner".to_string(), None)]
    );
    assert_eq!(
        entity_access_levels(&pool, folder_id, "project", MEMBER).await?,
        vec![("edit".to_string(), None)]
    );
    assert_eq!(
        entity_access_levels(&pool, created.id.as_uuid(), "initiative", MEMBER).await?,
        vec![("edit".to_string(), None)]
    );

    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn create_inside_shared_parent_folder_inherits_grants_onto_project_and_folder(
    pool: PgPool,
) -> anyhow::Result<()> {
    insert_user(&pool, OWNER).await?;
    insert_user(&pool, STRANGER).await?;
    let parent_folder_id = Uuid::now_v7();
    insert_folder(&pool, parent_folder_id, "Clients", OWNER, None).await?;

    // Share parent folder with STRANGER.
    let mut tx = pool.begin().await?;
    insert_entity_access_row(
        &mut tx,
        &parent_folder_id,
        EntityType::Project,
        STRANGER,
        EntityAccessSourceType::User,
        AccessLevel::View,
    )
    .await?;
    tx.commit().await?;

    let repo = repo(pool.clone());
    let mut args = create_args(OWNER, "Acme Portal", &[]);
    args.parent_folder_id = Some(parent_folder_id);
    let created = repo
        .create(args, share_off(), TeamShareCreation::Unshared)
        .await?;

    let folder_id = created.folder_id.expect("backing folder created");
    assert_eq!(created.parent_folder_id, Some(parent_folder_id));

    assert_eq!(
        entity_access_levels(&pool, folder_id, "project", STRANGER).await?,
        vec![("view".to_string(), Some(parent_folder_id.to_string()))]
    );
    assert_eq!(
        entity_access_levels(&pool, created.id.as_uuid(), "initiative", STRANGER).await?,
        vec![("view".to_string(), Some(parent_folder_id.to_string()))]
    );
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn ensure_folder_backfills_legacy_initiative_idempotently(
    pool: PgPool,
) -> anyhow::Result<()> {
    insert_user(&pool, OWNER).await?;
    insert_user(&pool, MEMBER).await?;

    // Simulate a pre-migration initiative that has no backing "Project" row yet.
    let initiative_uuid = Uuid::now_v7();
    let initiative_id = InitiativeId::from_uuid(initiative_uuid);
    let sp_id = sqlx::query_scalar!(
        r#"INSERT INTO "SharePermission" ("linkShare", "linkShareAccessLevel", "createdAt", "updatedAt")
        VALUES ('PUBLIC', 'view', NOW(), NOW()) RETURNING id"#
    )
    .fetch_one(&pool)
    .await?;
    sqlx::query!(
        r#"INSERT INTO initiative (id, name, owner_user_id, share_permission_id) VALUES ($1, 'Legacy Project', $2, $3)"#,
        initiative_uuid,
        OWNER,
        sp_id,
    )
    .execute(&pool)
    .await?;
    let mut tx = pool.begin().await?;
    insert_entity_access_row(
        &mut tx,
        &initiative_uuid,
        EntityType::Initiative,
        OWNER,
        EntityAccessSourceType::User,
        AccessLevel::Owner,
    )
    .await?;
    insert_entity_access_row(
        &mut tx,
        &initiative_uuid,
        EntityType::Initiative,
        MEMBER,
        EntityAccessSourceType::User,
        AccessLevel::Edit,
    )
    .await?;
    tx.commit().await?;

    let repo = repo(pool.clone());
    assert_eq!(
        repo.get_detail(initiative_id).await?.unwrap().folder_id,
        None
    );

    let ensured_1 = repo.ensure_folder(initiative_id).await?;
    let ensured_2 = repo.ensure_folder(initiative_id).await?;
    assert_eq!(ensured_1, ensured_2);

    let detail = repo.get_detail(initiative_id).await?.unwrap();
    assert_eq!(detail.folder_id, Some(ensured_1));
    assert_eq!(
        entity_access_levels(&pool, ensured_1, "project", OWNER).await?,
        vec![("owner".to_string(), None)]
    );
    assert_eq!(
        entity_access_levels(&pool, ensured_1, "project", MEMBER).await?,
        vec![("edit".to_string(), None)]
    );
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn move_syncs_inherited_grants_respects_restricted_items_and_rejects_cycles(
    pool: PgPool,
) -> anyhow::Result<()> {
    insert_user(&pool, OWNER).await?;
    insert_user(&pool, MEMBER).await?;
    insert_user(&pool, STRANGER).await?;

    let folder_a = Uuid::now_v7();
    let folder_b = Uuid::now_v7();
    insert_folder(&pool, folder_a, "Folder A", OWNER, None).await?;
    insert_folder(&pool, folder_b, "Folder B", OWNER, None).await?;

    // Share Folder A with MEMBER and Folder B with STRANGER.
    let mut tx = pool.begin().await?;
    insert_entity_access_row(
        &mut tx,
        &folder_a,
        EntityType::Project,
        MEMBER,
        EntityAccessSourceType::User,
        AccessLevel::View,
    )
    .await?;
    insert_entity_access_row(
        &mut tx,
        &folder_b,
        EntityType::Project,
        STRANGER,
        EntityAccessSourceType::User,
        AccessLevel::Edit,
    )
    .await?;
    tx.commit().await?;

    let repo = repo(pool.clone());
    let mut args = create_args(OWNER, "Client Delivery", &[]);
    args.parent_folder_id = Some(folder_a);
    let created = repo
        .create(args, share_off(), TeamShareCreation::Unshared)
        .await?;
    let backing_folder = created.folder_id.unwrap();

    // Add a regular doc, a restricted doc, and a child subfolder inside the project.
    let shared_doc = Uuid::now_v7();
    let restricted_doc = Uuid::now_v7();
    let child_subfolder = Uuid::now_v7();
    insert_document_in_folder(&pool, shared_doc, "Spec", OWNER, backing_folder).await?;
    insert_document_in_folder(
        &pool,
        restricted_doc,
        "Internal Budget",
        OWNER,
        backing_folder,
    )
    .await?;
    insert_folder(
        &pool,
        child_subfolder,
        "Subfolder",
        OWNER,
        Some(backing_folder),
    )
    .await?;

    // Restrict the Internal Budget doc so it drops inherited access from Folder A and never
    // inherits from Folder B or future project shares.
    let mut tx = pool.begin().await?;
    let state = set_inheritance(&mut tx, &restricted_doc, EntityType::Document, false).await?;
    tx.commit().await?;
    assert!(!state.inherits_parent_access);
    assert_eq!(state.parent_container_id, Some(backing_folder));
    assert_eq!(state.parent_initiative_id, Some(created.id.as_uuid()));

    assert_eq!(
        entity_access_levels(&pool, restricted_doc, "document", MEMBER).await?,
        vec![]
    );
    assert_eq!(
        entity_access_levels(&pool, shared_doc, "document", MEMBER).await?,
        vec![("view".to_string(), Some(folder_a.to_string()))]
    );

    // Self-parenting and cycle (moving project into its own subfolder) are rejected.
    let self_err = repo
        .update(UpdateInitiativeRepoArgs {
            parent_folder_id: Some(Some(backing_folder)),
            ..update_args(created.id)
        })
        .await;
    assert!(matches!(self_err, Err(InitiativeError::BadRequest(_))));

    let cycle_err = repo
        .update(UpdateInitiativeRepoArgs {
            parent_folder_id: Some(Some(child_subfolder)),
            ..update_args(created.id)
        })
        .await;
    assert!(matches!(cycle_err, Err(InitiativeError::BadRequest(_))));

    // Move project from Folder A -> Folder B and rename simultaneously.
    let moved = repo
        .update(UpdateInitiativeRepoArgs {
            name: Some("Client Delivery v2".to_string()),
            parent_folder_id: Some(Some(folder_b)),
            ..update_args(created.id)
        })
        .await?;
    assert_eq!(moved.parent_folder_id, Some(folder_b));
    assert_eq!(moved.name, "Client Delivery v2");

    // Backing folder name is synced.
    let backing_name = sqlx::query_scalar!(
        r#"SELECT name FROM "Project" WHERE id = $1"#,
        backing_folder.to_string(),
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(backing_name, "Client Delivery v2");

    // Old Folder A grants are stripped; new Folder B grants apply to project + shared doc,
    // while restricted doc stays private!
    assert_eq!(
        entity_access_levels(&pool, created.id.as_uuid(), "initiative", MEMBER).await?,
        vec![]
    );
    assert_eq!(
        entity_access_levels(&pool, shared_doc, "document", MEMBER).await?,
        vec![]
    );
    assert_eq!(
        entity_access_levels(&pool, created.id.as_uuid(), "initiative", STRANGER).await?,
        vec![("edit".to_string(), Some(folder_b.to_string()))]
    );
    assert_eq!(
        entity_access_levels(&pool, shared_doc, "document", STRANGER).await?,
        vec![("edit".to_string(), Some(folder_b.to_string()))]
    );
    assert_eq!(
        entity_access_levels(&pool, restricted_doc, "document", STRANGER).await?,
        vec![]
    );

    // Adding a member to the project propagates to shared_doc but NOT to restricted_doc.
    repo.update(UpdateInitiativeRepoArgs {
        member_ids_added: vec![user(MEMBER)],
        ..update_args(created.id)
    })
    .await?;
    assert_eq!(
        entity_access_levels(&pool, shared_doc, "document", MEMBER).await?,
        vec![("edit".to_string(), Some(backing_folder.to_string()))]
    );
    assert_eq!(
        entity_access_levels(&pool, restricted_doc, "document", MEMBER).await?,
        vec![]
    );

    // Restoring inheritance on restricted_doc re-inherits BOTH Folder B (STRANGER) and Project (MEMBER).
    let mut tx = pool.begin().await?;
    let restored = set_inheritance(&mut tx, &restricted_doc, EntityType::Document, true).await?;
    tx.commit().await?;
    assert!(restored.inherits_parent_access);
    assert_eq!(
        entity_access_levels(&pool, restricted_doc, "document", MEMBER).await?,
        vec![("edit".to_string(), Some(backing_folder.to_string()))]
    );
    assert_eq!(
        entity_access_levels(&pool, restricted_doc, "document", STRANGER).await?,
        vec![("edit".to_string(), Some(folder_b.to_string()))]
    );
    assert!(
        get_inheritance_state(&pool, &restricted_doc, EntityType::Document)
            .await?
            .inherits_parent_access
    );

    // Removing MEMBER from project strips inherited grant from children.
    repo.update(UpdateInitiativeRepoArgs {
        member_ids_removed: vec![user(MEMBER)],
        ..update_args(created.id)
    })
    .await?;
    assert_eq!(
        entity_access_levels(&pool, shared_doc, "document", MEMBER).await?,
        vec![]
    );
    assert_eq!(
        entity_access_levels(&pool, restricted_doc, "document", MEMBER).await?,
        vec![]
    );

    Ok(())
}

/// A backing folder in a cycle stored before MacroDB refused cycles: moving
/// the project into the cycle is refused and moving it out works, and both
/// end (the move holds the team-share guard, so it must not walk the cycle).
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn move_finishes_when_the_backing_folder_is_in_a_stored_cycle(
    pool: PgPool,
) -> anyhow::Result<()> {
    insert_user(&pool, OWNER).await?;
    let folder_a = Uuid::now_v7();
    let folder_b = Uuid::now_v7();
    insert_folder(&pool, folder_a, "Folder A", OWNER, None).await?;
    insert_folder(&pool, folder_b, "Folder B", OWNER, None).await?;
    let repo = repo(pool.clone());
    let mut args = create_args(OWNER, "Client Delivery", &[]);
    args.parent_folder_id = Some(folder_a);
    let created = repo
        .create(args, share_off(), TeamShareCreation::Unshared)
        .await?;
    let backing_folder = created.folder_id.unwrap();
    let child = Uuid::now_v7();
    let grandchild = Uuid::now_v7();
    insert_folder(&pool, child, "Child", OWNER, Some(backing_folder)).await?;
    insert_folder(&pool, grandchild, "Grandchild", OWNER, Some(child)).await?;
    // The backing folder under its own child: a cycle stored before the
    // triggers existed.
    sqlx::query(r#"ALTER TABLE "Project" DISABLE TRIGGER project_check_nesting_move"#)
        .execute(&pool)
        .await?;
    sqlx::query(r#"UPDATE "Project" SET "parentId" = $1 WHERE id = $2"#)
        .bind(child.to_string())
        .bind(backing_folder.to_string())
        .execute(&pool)
        .await?;
    sqlx::query(r#"ALTER TABLE "Project" ENABLE TRIGGER project_check_nesting_move"#)
        .execute(&pool)
        .await?;

    let finish = |parent: Uuid| {
        let repo = repo.clone();
        async move {
            tokio::time::timeout(
                std::time::Duration::from_secs(10),
                repo.update(UpdateInitiativeRepoArgs {
                    parent_folder_id: Some(Some(parent)),
                    ..update_args(created.id)
                }),
            )
            .await
            .expect("a project move hung on a stored cycle while holding the guard")
        }
    };
    assert!(matches!(
        finish(grandchild).await,
        Err(InitiativeError::BadRequest(_))
    ));
    let moved = finish(folder_b).await?;
    assert_eq!(moved.parent_folder_id, Some(folder_b));
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn delete_reparents_children_before_deleting_backing_folder(
    pool: PgPool,
) -> anyhow::Result<()> {
    insert_user(&pool, OWNER).await?;
    insert_user(&pool, MEMBER).await?;
    insert_user(&pool, STRANGER).await?;

    let parent_folder = Uuid::now_v7();
    insert_folder(&pool, parent_folder, "Parent Folder", OWNER, None).await?;
    let mut tx = pool.begin().await?;
    insert_entity_access_row(
        &mut tx,
        &parent_folder,
        EntityType::Project,
        STRANGER,
        EntityAccessSourceType::User,
        AccessLevel::View,
    )
    .await?;
    tx.commit().await?;

    let repo = repo(pool.clone());
    let mut args = create_args(OWNER, "Ephemeral Project", &[MEMBER]);
    args.parent_folder_id = Some(parent_folder);
    let created = repo
        .create(args, share_off(), TeamShareCreation::Unshared)
        .await?;
    let backing_folder = created.folder_id.unwrap();

    // Put a subfolder AND a document inside the project.
    let child_folder = Uuid::now_v7();
    let child_doc = Uuid::now_v7();
    insert_folder(
        &pool,
        child_folder,
        "Deliverables",
        OWNER,
        Some(backing_folder),
    )
    .await?;
    insert_document_in_folder(&pool, child_doc, "Contract", OWNER, backing_folder).await?;

    // Delete the project. Because `"Project_parentId_fkey"` has `ON DELETE CASCADE`,
    // reparenting MUST happen first so `child_folder` and `child_doc` survive!
    repo.delete(created.id).await?;

    let surviving_folder_parent: Option<String> = sqlx::query_scalar!(
        r#"SELECT "parentId" FROM "Project" WHERE id = $1"#,
        child_folder.to_string(),
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(surviving_folder_parent, Some(parent_folder.to_string()));

    let surviving_doc_parent: Option<String> = sqlx::query_scalar!(
        r#"SELECT "projectId" FROM "Document" WHERE id = $1"#,
        child_doc.to_string(),
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(surviving_doc_parent, Some(parent_folder.to_string()));

    // Backing folder row is gone; project-specific grant to MEMBER is gone;
    // parent_folder grant to STRANGER remains intact on the surviving doc!
    let backing_exists: bool = sqlx::query_scalar!(
        r#"SELECT EXISTS(SELECT 1 FROM "Project" WHERE id = $1) AS "exists!""#,
        backing_folder.to_string(),
    )
    .fetch_one(&pool)
    .await?;
    assert!(!backing_exists);
    assert_eq!(
        entity_access_levels(&pool, child_doc, "document", MEMBER).await?,
        vec![]
    );
    assert_eq!(
        entity_access_levels(&pool, child_doc, "document", STRANGER).await?,
        vec![("view".to_string(), Some(parent_folder.to_string()))]
    );

    Ok(())
}
