use super::{fetch_alias_signatures, patch_settings};
use email_types::service::settings::{AliasSignature, SettingsPatch};
use email_types::{db, service};
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use sqlx::types::Uuid;
use sqlx::{Pool, Postgres};

async fn insert_link(pool: &Pool<Postgres>) -> Uuid {
    let link_id = Uuid::new_v4();
    sqlx::query!(
        r#"INSERT INTO email_links (id, macro_id, fusionauth_user_id, email_address, provider)
           VALUES ($1, 'macro|owner@corp.test', 'macro|owner@corp.test', 'owner@corp.test', 'GMAIL')"#,
        link_id,
    )
    .execute(pool)
    .await
    .unwrap();
    link_id
}

/// Reads the inbox's settings back.
async fn fetch_settings(
    pool: &Pool<Postgres>,
    link_id: Uuid,
) -> anyhow::Result<service::settings::Settings> {
    let result = sqlx::query_as!(
        db::settings::Settings,
        r#"
        SELECT link_id, signature_on_replies_forwards, signature, read_receipts_enabled
        FROM email_settings
        WHERE link_id = $1
        "#,
        link_id
    )
    .fetch_one(pool)
    .await?;
    let alias_signatures = fetch_alias_signatures(pool, link_id).await?;

    Ok(service::settings::Settings::new(result, alias_signatures))
}

fn patch(link_id: Uuid) -> SettingsPatch {
    SettingsPatch {
        link_id,
        signature_on_replies_forwards: None,
        signature: None,
        read_receipts_enabled: None,
        alias_signatures: None,
    }
}

fn alias(email_address: &str, signature: &str) -> AliasSignature {
    AliasSignature {
        email_address: email_address.into(),
        signature: signature.into(),
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn read_receipts_default_on_and_patch_independently(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let link_id = insert_link(&pool).await;

    let created = patch_settings(
        &pool,
        SettingsPatch {
            signature: Some("<p>sig</p>".into()),
            ..patch(link_id)
        },
    )
    .await?;
    assert!(created.read_receipts_enabled);

    let disabled = patch_settings(
        &pool,
        SettingsPatch {
            read_receipts_enabled: Some(false),
            ..patch(link_id)
        },
    )
    .await?;
    assert!(!disabled.read_receipts_enabled);
    assert_eq!(disabled.signature.as_deref(), Some("<p>sig</p>"));

    let untouched = patch_settings(
        &pool,
        SettingsPatch {
            signature_on_replies_forwards: Some(true),
            ..patch(link_id)
        },
    )
    .await?;
    assert!(!untouched.read_receipts_enabled);
    assert!(!fetch_settings(&pool, link_id).await?.read_receipts_enabled);

    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn alias_signatures_are_stored_replaced_and_removed_per_alias(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let link_id = insert_link(&pool).await;

    let created = patch_settings(
        &pool,
        SettingsPatch {
            signature: Some("<p>inbox</p>".into()),
            alias_signatures: Some(vec![
                alias("support@example.com", "<p>support</p>"),
                alias("sales@example.com", "<p>sales</p>"),
            ]),
            ..patch(link_id)
        },
    )
    .await?;
    assert_eq!(created.signature.as_deref(), Some("<p>inbox</p>"));
    assert_eq!(
        created.alias_signatures,
        vec![
            alias("sales@example.com", "<p>sales</p>"),
            alias("support@example.com", "<p>support</p>"),
        ]
    );

    // An inbox-only patch leaves every alias as it was.
    let inbox_only = patch_settings(
        &pool,
        SettingsPatch {
            signature: Some("<p>inbox 2</p>".into()),
            ..patch(link_id)
        },
    )
    .await?;
    assert_eq!(inbox_only.alias_signatures, created.alias_signatures);

    // Only the named aliases change; an empty signature removes the alias's own.
    let changed = patch_settings(
        &pool,
        SettingsPatch {
            alias_signatures: Some(vec![
                alias("sales@example.com", "<p>sales 2</p>"),
                alias("support@example.com", ""),
                alias("billing@example.com", ""),
            ]),
            ..patch(link_id)
        },
    )
    .await?;
    assert_eq!(changed.signature.as_deref(), Some("<p>inbox 2</p>"));
    assert_eq!(
        changed.alias_signatures,
        vec![alias("sales@example.com", "<p>sales 2</p>")]
    );
    assert_eq!(
        fetch_settings(&pool, link_id).await?.alias_signatures,
        changed.alias_signatures
    );
    Ok(())
}
