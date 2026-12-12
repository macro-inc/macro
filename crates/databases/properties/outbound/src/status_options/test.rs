use super::*;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use properties_types::service::property_option::PropertyOptionValue;

const OWNER: &str = "macro|owner@example.com";
const OTHER: &str = "macro|other@example.com";

fn created(outcome: StatusWriteOutcome) -> PropertyOption {
    match outcome {
        StatusWriteOutcome::Done(option) => option,
        other => panic!("expected a status, got {other:?}"),
    }
}

async fn create(
    repo: &PgStatusOptionsRepository,
    name: &str,
    group: StatusCategory,
) -> anyhow::Result<PropertyOption> {
    Ok(created(
        repo.create(
            OWNER,
            StatusCatalog::Personal,
            Uuid::now_v7(),
            name,
            group,
            None,
        )
        .await?,
    ))
}

async fn names_in_order(pool: &PgPool, owner: &str) -> anyhow::Result<Vec<String>> {
    Ok(sqlx::query_scalar!(
        r#"SELECT string_value AS "name!" FROM property_options
           WHERE owner_user_id = $1 ORDER BY display_order, id"#,
        owner
    )
    .fetch_all(pool)
    .await?)
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_new_status_goes_last_and_a_retry_returns_it(pool: PgPool) -> anyhow::Result<()> {
    let repo = PgStatusOptionsRepository::new(pool.clone());
    let queued = create(&repo, "Queued", StatusCategory::Unstarted).await?;
    let id = Uuid::now_v7();
    let shipped = created(
        repo.create(
            OWNER,
            StatusCatalog::Personal,
            id,
            "Shipped",
            StatusCategory::Completed,
            Some("#22AA44"),
        )
        .await?,
    );
    assert_eq!(shipped.display_order, queued.display_order + 1);
    assert_eq!(shipped.group.as_deref(), Some("completed"));
    assert_eq!(shipped.source_option_id, None);

    let retried = created(
        repo.create(
            OWNER,
            StatusCatalog::Personal,
            id,
            "Shipped",
            StatusCategory::Completed,
            None,
        )
        .await?,
    );
    assert_eq!(retried.id, shipped.id);
    assert!(matches!(
        repo.create(
            OTHER,
            StatusCatalog::Personal,
            id,
            "Shipped",
            StatusCategory::Completed,
            None
        )
        .await?,
        StatusWriteOutcome::IdTaken
    ));
    assert!(matches!(
        repo.create(
            OWNER,
            StatusCatalog::Personal,
            Uuid::now_v7(),
            "Queued",
            StatusCategory::Started,
            None
        )
        .await?,
        StatusWriteOutcome::DuplicateName
    ));
    // Another catalog may use the name.
    created(
        repo.create(
            OTHER,
            StatusCatalog::Personal,
            Uuid::now_v7(),
            "Queued",
            StatusCategory::Unstarted,
            None,
        )
        .await?,
    );
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_catalog_holds_at_most_fifty_active_custom_statuses(pool: PgPool) -> anyhow::Result<()> {
    let repo = PgStatusOptionsRepository::new(pool.clone());
    let mut first = None;
    for index in 0..MAX_CUSTOM_STATUSES {
        let option = create(&repo, &format!("Status {index}"), StatusCategory::Started).await?;
        first.get_or_insert(option.id);
    }
    assert!(matches!(
        repo.create(
            OWNER,
            StatusCatalog::Personal,
            Uuid::now_v7(),
            "One more",
            StatusCategory::Started,
            None
        )
        .await?,
        StatusWriteOutcome::LimitReached
    ));
    created(
        repo.archive(OWNER, StatusCatalog::Personal, first.unwrap())
            .await?,
    );
    create(&repo, "One more", StatusCategory::Started).await?;
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn rename_and_recolor_keep_the_id(pool: PgPool) -> anyhow::Result<()> {
    let repo = PgStatusOptionsRepository::new(pool.clone());
    let queued = create(&repo, "Queued", StatusCategory::Unstarted).await?;
    create(&repo, "Doing", StatusCategory::Started).await?;

    let renamed = created(
        repo.update(
            OWNER,
            StatusCatalog::Personal,
            queued.id,
            Some("Ready"),
            Some("#112233"),
        )
        .await?,
    );
    assert_eq!(renamed.id, queued.id);
    assert_eq!(renamed.value, PropertyOptionValue::String("Ready".into()));
    assert_eq!(renamed.color.as_deref(), Some("#112233"));

    let recolored = created(
        repo.update(
            OWNER,
            StatusCatalog::Personal,
            queued.id,
            None,
            Some("#445566"),
        )
        .await?,
    );
    assert_eq!(recolored.value, PropertyOptionValue::String("Ready".into()));
    let cleared = created(
        repo.update(OWNER, StatusCatalog::Personal, queued.id, None, Some(""))
            .await?,
    );
    assert_eq!(cleared.color, None);

    assert!(matches!(
        repo.update(
            OWNER,
            StatusCatalog::Personal,
            queued.id,
            Some("Doing"),
            None
        )
        .await?,
        StatusWriteOutcome::DuplicateName
    ));
    assert!(matches!(
        repo.update(
            OTHER,
            StatusCatalog::Personal,
            queued.id,
            Some("Mine"),
            None
        )
        .await?,
        StatusWriteOutcome::NotFound
    ));
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn reorder_moves_only_a_whole_valid_list(pool: PgPool) -> anyhow::Result<()> {
    let repo = PgStatusOptionsRepository::new(pool.clone());
    let a = create(&repo, "A", StatusCategory::Unstarted).await?;
    let b = create(&repo, "B", StatusCategory::Unstarted).await?;
    let c = create(&repo, "C", StatusCategory::Unstarted).await?;

    assert!(
        repo.reorder(OWNER, StatusCatalog::Personal, &[c.id, a.id, b.id])
            .await?
    );
    assert_eq!(names_in_order(&pool, OWNER).await?, ["C", "A", "B"]);

    let foreign = created(
        repo.create(
            OTHER,
            StatusCatalog::Personal,
            Uuid::now_v7(),
            "X",
            StatusCategory::Unstarted,
            None,
        )
        .await?,
    );
    assert!(
        !repo
            .reorder(OWNER, StatusCatalog::Personal, &[a.id, foreign.id])
            .await?
    );
    assert!(
        !repo
            .reorder(OWNER, StatusCatalog::Personal, &[a.id, a.id, b.id])
            .await?
    );
    assert!(
        !repo
            .reorder(OWNER, StatusCatalog::Personal, &[b.id, a.id])
            .await?
    );
    assert_eq!(names_in_order(&pool, OWNER).await?, ["C", "A", "B"]);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn archive_keeps_the_row_and_an_unstarted_and_completed_status(
    pool: PgPool,
) -> anyhow::Result<()> {
    let repo = PgStatusOptionsRepository::new(pool.clone());
    let queued = create(&repo, "Queued", StatusCategory::Unstarted).await?;
    let ready = create(&repo, "Ready", StatusCategory::Unstarted).await?;
    let doing = create(&repo, "Doing", StatusCategory::Started).await?;

    let archived = created(
        repo.archive(OWNER, StatusCatalog::Personal, queued.id)
            .await?,
    );
    assert!(archived.archived);
    let again = created(
        repo.archive(OWNER, StatusCatalog::Personal, queued.id)
            .await?,
    );
    assert!(again.archived);

    assert!(matches!(
        repo.archive(OWNER, StatusCatalog::Personal, ready.id)
            .await?,
        StatusWriteOutcome::LastInGroup
    ));
    // Started may empty.
    created(
        repo.archive(OWNER, StatusCatalog::Personal, doing.id)
            .await?,
    );
    assert!(matches!(
        repo.update(
            OWNER,
            StatusCatalog::Personal,
            queued.id,
            Some("Back"),
            None
        )
        .await?,
        StatusWriteOutcome::NotFound
    ));
    assert!(matches!(
        repo.archive(OTHER, StatusCatalog::Personal, ready.id)
            .await?,
        StatusWriteOutcome::NotFound
    ));
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn team_statuses_are_edited_by_owners_and_admins(pool: PgPool) -> anyhow::Result<()> {
    let repo = PgStatusOptionsRepository::new(pool.clone());
    let team = Uuid::now_v7();
    for user in [OWNER, OTHER, "macro|admin@example.com"] {
        let macro_user = Uuid::now_v7();
        let email = user.trim_start_matches("macro|");
        sqlx::query!(
            "INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES ($1, $2, $2, $2)",
            macro_user,
            email
        )
        .execute(&pool)
        .await?;
        sqlx::query!(
            r#"INSERT INTO "User" (id, email, macro_user_id) VALUES ($1, $2, $3)"#,
            user,
            email,
            macro_user
        )
        .execute(&pool)
        .await?;
    }
    sqlx::query!(
        "INSERT INTO team (id, name, owner_id) VALUES ($1, 'Team', $2)",
        team,
        OWNER
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        "INSERT INTO team_user (team_id, user_id, team_role)
         VALUES ($1, $2, 'member'), ($1, 'macro|admin@example.com', 'admin')",
        team,
        OTHER
    )
    .execute(&pool)
    .await?;

    let catalog = StatusCatalog::Team(team);
    assert!(repo.can_edit(OWNER, catalog).await?);
    assert!(repo.can_edit("macro|admin@example.com", catalog).await?);
    assert!(!repo.can_edit(OTHER, catalog).await?);

    let review = created(
        repo.create(
            OWNER,
            catalog,
            Uuid::now_v7(),
            "Review",
            StatusCategory::Started,
            None,
        )
        .await?,
    );
    assert_eq!(repo.catalog_of(OTHER, review.id).await?, Some(catalog));
    assert_eq!(
        repo.catalog_of("macro|stranger@example.com", review.id)
            .await?,
        None
    );
    let mine = create(&repo, "Mine", StatusCategory::Started).await?;
    assert_eq!(
        repo.catalog_of(OWNER, mine.id).await?,
        Some(StatusCatalog::Personal)
    );
    assert_eq!(repo.catalog_of(OTHER, mine.id).await?, None);
    assert_eq!(
        repo.catalog_of(
            OWNER,
            system_properties_core::model::StatusOption::COMPLETED_UUID
        )
        .await?,
        None
    );
    Ok(())
}
