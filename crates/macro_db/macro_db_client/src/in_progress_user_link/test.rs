use super::*;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use sqlx::{Pool, Postgres};

const DIGEST: [u8; 32] = [7; 32];

async fn insert_macro_user(pool: &Pool<Postgres>, id: Uuid) -> anyhow::Result<()> {
    sqlx::query!(
        r#"
        INSERT INTO macro_user (id, username, email, stripe_customer_id)
        VALUES ($1, 'tester', 'tester@example.com', 'cus_test')
        "#,
        &id
    )
    .execute(pool)
    .await?;
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn set_linked_email_then_get(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let macro_user_id = macro_uuid::generate_uuid_v7();
    insert_macro_user(&pool, macro_user_id).await?;

    let link_id = create_in_progress_user_link(&pool, &macro_user_id.to_string()).await?;

    let pre = get_in_progress_user_link(&pool, &link_id).await?;
    assert_eq!(pre.macro_user_id, macro_user_id);
    assert!(pre.linked_email.is_none());
    assert!(pre.requested_google_scopes.is_empty());
    assert!(pre.granted_google_scopes.is_empty());
    assert!(pre.completion_digest.is_none());

    set_linked_email(&pool, &link_id, "linked@example.com").await?;

    let post = get_in_progress_user_link(&pool, &link_id).await?;
    assert_eq!(post.macro_user_id, macro_user_id);
    assert_eq!(post.linked_email.as_deref(), Some("linked@example.com"));

    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn google_link_records_requested_and_granted_scopes(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let macro_user_id = macro_uuid::generate_uuid_v7();
    insert_macro_user(&pool, macro_user_id).await?;
    let requested = vec!["gmail".to_string(), "calendar".to_string()];
    let granted = vec!["gmail".to_string()];

    let link_id = begin_google_link(&pool, macro_user_id, &requested).await?;
    set_linked_google_grant(
        &pool,
        &link_id,
        "linked@example.com",
        &granted,
        false,
        &DIGEST,
    )
    .await?;

    let link = get_in_progress_user_link(&pool, &link_id).await?;
    assert_eq!(link.requested_google_scopes, requested);
    assert_eq!(link.granted_google_scopes, granted);
    assert_eq!(link.linked_email.as_deref(), Some("linked@example.com"));
    assert_eq!(link.completion_digest.as_deref(), Some(DIGEST.as_slice()));

    // A later consent on the same attempt replaces the address and the digest
    // together.
    let later = [9; 32];
    set_linked_google_grant(
        &pool,
        &link_id,
        "other@example.com",
        &granted,
        false,
        &later,
    )
    .await?;
    let link = get_in_progress_user_link(&pool, &link_id).await?;
    assert_eq!(link.linked_email.as_deref(), Some("other@example.com"));
    assert_eq!(link.completion_digest.as_deref(), Some(later.as_slice()));

    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn count_excludes_expired_links(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let macro_user_id = macro_uuid::generate_uuid_v7();
    insert_macro_user(&pool, macro_user_id).await?;

    // A link created just over 24 hours ago should no longer count toward the cap.
    let expired_link_id = create_in_progress_user_link(&pool, &macro_user_id.to_string()).await?;
    let stale_created_at = chrono::Utc::now().naive_utc() - chrono::Duration::hours(25);
    sqlx::query!(
        r#"
            UPDATE in_progress_user_link
            SET created_at = $1
            WHERE id = $2
        "#,
        stale_created_at,
        expired_link_id
    )
    .execute(&pool)
    .await?;

    // A freshly created link should still count.
    create_in_progress_user_link(&pool, &macro_user_id.to_string()).await?;

    let count =
        count_existing_in_progress_user_links_for_user(&pool, &macro_user_id.to_string()).await?;
    assert_eq!(
        count, 1,
        "in-progress links older than 24 hours should not count toward the cap"
    );

    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn recording_a_grant_on_a_released_attempt_reports_the_row_missing(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let macro_user_id = macro_uuid::generate_uuid_v7();
    insert_macro_user(&pool, macro_user_id).await?;
    let requested = vec!["gmail".to_string()];
    let link_id = begin_google_link(&pool, macro_user_id, &requested).await?;
    delete_in_progress_user_link(&pool, &link_id).await?;

    let error = set_linked_google_grant(
        &pool,
        &link_id,
        "linked@example.com",
        &requested,
        true,
        &DIGEST,
    )
    .await
    .expect_err("the attempt was released");

    assert!(
        matches!(
            error.downcast_ref::<sqlx::Error>(),
            Some(sqlx::Error::RowNotFound)
        ),
        "{error:?}"
    );

    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn delete_clears_row(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let macro_user_id = macro_uuid::generate_uuid_v7();
    insert_macro_user(&pool, macro_user_id).await?;

    let link_id = create_in_progress_user_link(&pool, &macro_user_id.to_string()).await?;
    set_linked_email(&pool, &link_id, "linked@example.com").await?;
    delete_in_progress_user_link(&pool, &link_id).await?;

    let err = get_in_progress_user_link(&pool, &link_id).await;
    assert!(err.is_err(), "row should be gone after delete");

    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_refused_attempt_waits_for_its_identity_release_only_if_it_linked_one(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let owner = macro_uuid::generate_uuid_v7();
    insert_macro_user(&pool, owner).await?;
    let granted = vec!["gmail".to_string()];
    let linked = begin_google_link(&pool, owner, &granted).await?;
    set_linked_google_grant(&pool, &linked, "new@example.com", &granted, true, &DIGEST).await?;
    let existing = begin_google_link(&pool, owner, &granted).await?;
    set_linked_google_grant(
        &pool,
        &existing,
        "old@example.com",
        &granted,
        false,
        &DIGEST,
    )
    .await?;
    let pending = begin_google_link(&pool, owner, &granted).await?;
    set_linked_google_grant(
        &pool,
        &pending,
        "pending@example.com",
        &granted,
        true,
        &DIGEST,
    )
    .await?;

    discard_owned_in_progress_user_link(&pool, linked, &owner.to_string()).await?;
    discard_owned_in_progress_user_link(&pool, existing, &owner.to_string()).await?;
    discard_owned_in_progress_user_link(&pool, pending, &Uuid::now_v7().to_string()).await?;

    let due = identity_link_attempts_to_release(&pool, 100).await?;
    assert_eq!(
        due.iter()
            .map(|attempt| (attempt.id, attempt.linked_email.as_str()))
            .collect::<Vec<_>>(),
        [(linked, "new@example.com")],
        "an attempt that linked nothing is deleted, another owner's is untouched"
    );
    assert_eq!(due[0].fusionauth_user_id, owner);
    assert!(get_in_progress_user_link(&pool, &existing).await.is_err());
    assert_eq!(
        count_existing_in_progress_user_links_for_user(&pool, &owner.to_string()).await?,
        1,
        "a refused attempt no longer counts toward the cap"
    );

    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_lapsed_attempt_that_linked_an_identity_is_left_for_its_release(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let owner = macro_uuid::generate_uuid_v7();
    insert_macro_user(&pool, owner).await?;
    let granted = vec!["gmail".to_string()];
    let linked = begin_google_link(&pool, owner, &granted).await?;
    set_linked_google_grant(&pool, &linked, "new@example.com", &granted, true, &DIGEST).await?;
    let plain = begin_google_link(&pool, owner, &granted).await?;
    set_linked_google_grant(&pool, &plain, "old@example.com", &granted, false, &DIGEST).await?;
    let lapsed = chrono::Utc::now().naive_utc() - chrono::Duration::hours(25);
    sqlx::query!(
        "UPDATE in_progress_user_link SET created_at = $1 WHERE id = ANY($2)",
        lapsed,
        &[linked, plain]
    )
    .execute(&pool)
    .await?;

    assert_eq!(
        identity_link_attempts_to_release(&pool, 100)
            .await?
            .iter()
            .map(|attempt| attempt.id)
            .collect::<Vec<_>>(),
        [linked]
    );
    delete_day_old_in_progress_user_links(&pool).await?;
    assert!(get_in_progress_user_link(&pool, &plain).await.is_err());
    assert!(
        get_in_progress_user_link(&pool, &linked).await.is_ok(),
        "the day-old cleanup leaves it to the identity release"
    );

    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_new_google_attempt_releases_only_the_unfinished_google_ones(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let owner = macro_uuid::generate_uuid_v7();
    insert_macro_user(&pool, owner).await?;
    let other = macro_uuid::generate_uuid_v7();
    sqlx::query!(
        "INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES ($1, 'other', 'other@example.com', 'cus_other')",
        other
    )
    .execute(&pool)
    .await?;
    let scopes = vec!["openid".to_string(), "email".to_string()];

    let returned = begin_google_link(&pool, owner, &scopes).await?;
    set_linked_google_grant(
        &pool,
        &returned,
        "linked@example.com",
        &scopes,
        true,
        &DIGEST,
    )
    .await?;
    let abandoned = begin_google_link(&pool, owner, &scopes).await?;
    let github = create_in_progress_user_link(&pool, &owner.to_string()).await?;
    let someone_elses = begin_google_link(&pool, other, &scopes).await?;

    let latest = begin_google_link(&pool, owner, &scopes).await?;

    assert!(get_in_progress_user_link(&pool, &abandoned).await.is_err());
    for kept in [returned, github, someone_elses, latest] {
        assert!(get_in_progress_user_link(&pool, &kept).await.is_ok());
    }

    Ok(())
}
