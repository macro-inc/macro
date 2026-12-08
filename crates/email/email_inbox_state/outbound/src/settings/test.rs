use super::patch_settings;
use email_types::service::settings::SettingsPatch;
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

/// Reads the inbox's settings row back.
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

    Ok(service::settings::Settings::from(result))
}

fn patch(link_id: Uuid) -> SettingsPatch {
    SettingsPatch {
        link_id,
        signature_on_replies_forwards: None,
        signature: None,
        read_receipts_enabled: None,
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
