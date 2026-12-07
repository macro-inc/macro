//! The batched document check gives every document the answer the
//! one-document check gives it. The fixture holds one document per way that
//! check grants or refuses access.

use super::*;
use entity_access_core::{
    models::ViewAccessLevel, ports::EntityAccessService, service::EntityAccessServiceImpl,
};
// Ordered maps, so a failed comparison lists documents in order.
use std::collections::BTreeMap;

const VIEWER: &str = "macro|viewer@batch.test";
const TEAMMATE: &str = "macro|teammate@batch.test";
const STRANGER: &str = "macro|stranger@batch.test";
const OUTSIDER: &str = "macro|outsider@batch.test";
const READERS: [&str; 4] = [VIEWER, TEAMMATE, STRANGER, OUTSIDER];

fn document(n: u8) -> String {
    format!("d0000000-0000-0000-0000-{n:012}")
}

/// Every fixture document, out of order, plus a repeated id and an uppercase
/// spelling of one: each spelling gets its own answer, as it would one at a time.
fn requested_ids() -> Vec<String> {
    let mut ids: Vec<String> = (1..=26).rev().map(document).collect();
    ids.extend(["legacy-owned", "legacy-public", "legacy-missing"].map(String::from));
    ids.push(document(2));
    ids.push(document(3).to_uppercase());
    ids
}

async fn one_at_a_time(
    repo: &PgAccessRepository,
    ids: &[String],
    reader: &str,
) -> anyhow::Result<BTreeMap<String, AccessLevel>> {
    let reader = user_id(reader);
    let mut levels = BTreeMap::new();
    for id in ids {
        if let Some(level) = repo.get_document_access(id, Some(&reader)).await? {
            levels.insert(id.clone(), level);
        }
    }
    Ok(levels)
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("documents_access"))
)]
async fn batch_matches_one_at_a_time_for_every_reader(pool: PgPool) -> anyhow::Result<()> {
    let repo = PgAccessRepository::new(pool);
    let ids = requested_ids();
    for reader in READERS {
        let expected = one_at_a_time(&repo, &ids, reader).await?;
        let batched: BTreeMap<_, _> = repo
            .get_documents_access(&ids, &user_id(reader))
            .await?
            .into_iter()
            .collect();
        assert_eq!(batched, expected, "reader {reader}");
    }
    assert!(
        repo.get_documents_access(&[], &user_id(VIEWER))
            .await?
            .is_empty()
    );
    Ok(())
}

/// Pins what the viewer gets from each source, so the comparison above is
/// never between two empty answers.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("documents_access"))
)]
async fn batch_reaches_every_source(pool: PgPool) -> anyhow::Result<()> {
    let repo = PgAccessRepository::new(pool);
    let levels: BTreeMap<_, _> = repo
        .get_documents_access(&requested_ids(), &user_id(VIEWER))
        .await?
        .into_iter()
        .collect();

    let mut expected: BTreeMap<String, AccessLevel> = [
        (1, AccessLevel::Owner),
        (2, AccessLevel::View),
        (3, AccessLevel::Edit),
        (4, AccessLevel::Comment),
        (5, AccessLevel::Edit),
        (7, AccessLevel::Comment),
        (9, AccessLevel::View),
        (11, AccessLevel::Edit),
        (12, AccessLevel::Edit),
        (13, AccessLevel::View),
        (15, AccessLevel::View),
        (16, AccessLevel::View),
        (17, AccessLevel::View),
        (18, AccessLevel::View),
        (22, AccessLevel::Owner),
        (24, AccessLevel::View),
    ]
    .into_iter()
    .map(|(n, level)| (document(n), level))
    .collect();
    expected.insert("legacy-owned".into(), AccessLevel::Owner);
    expected.insert("legacy-public".into(), AccessLevel::View);
    expected.insert(document(3).to_uppercase(), AccessLevel::Edit);

    assert_eq!(levels, expected);
    Ok(())
}

/// The service's batched receipts are the receipts it hands out one at a time,
/// and a refused document gets none.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("documents_access"))
)]
async fn batched_receipts_match_single_receipts(pool: PgPool) -> anyhow::Result<()> {
    let service = EntityAccessServiceImpl::new(PgAccessRepository::new(pool));
    let ids = requested_ids();
    for reader in READERS {
        let reader_id = user_id(reader);
        let mut expected = BTreeMap::new();
        for id in &ids {
            match service
                .generate_entity_access_receipt::<ViewAccessLevel>(
                    &reader_id,
                    None,
                    id,
                    EntityType::Document,
                )
                .await
            {
                Ok(receipt) => {
                    expected.insert(id.clone(), format!("{receipt:?}"));
                }
                Err(AccessError::Unauthorized) => {}
                Err(error) => return Err(error.into()),
            }
        }
        let batched: BTreeMap<String, String> = service
            .generate_document_view_access_receipts(&reader_id, &ids)
            .await?
            .into_iter()
            .map(|(id, receipt)| (id, format!("{receipt:?}")))
            .collect();
        assert_eq!(batched, expected, "reader {reader}");
    }
    Ok(())
}

/// More documents than one statement checks: every batch's grants come back.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("documents_access"))
)]
async fn batch_spans_several_statements(pool: PgPool) -> anyhow::Result<()> {
    let ids: Vec<Uuid> = (0..2 * super::super::DOCUMENTS_PER_ACCESS_STATEMENT + 50)
        .map(|_| Uuid::now_v7())
        .collect();
    let granted: Vec<Uuid> = ids.iter().copied().step_by(7).collect();
    sqlx::query!(
        r#"INSERT INTO entity_access (entity_id, entity_type, source_id, source_type, access_level)
           SELECT id, 'document', $2, 'user', 'view' FROM unnest($1::uuid[]) AS id"#,
        &granted,
        VIEWER,
    )
    .execute(&pool)
    .await?;
    let repo = PgAccessRepository::new(pool);

    let mut requested: Vec<String> = ids.iter().map(Uuid::to_string).collect();
    requested.push(document(1));
    let levels: BTreeMap<_, _> = repo
        .get_documents_access(&requested, &user_id(VIEWER))
        .await?
        .into_iter()
        .collect();

    let mut expected: BTreeMap<String, AccessLevel> = granted
        .iter()
        .map(|id| (id.to_string(), AccessLevel::View))
        .collect();
    expected.insert(document(1), AccessLevel::Owner);
    assert_eq!(levels, expected);
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("documents_access"))
)]
async fn task_scope_uses_owner_team_and_effective_team_wide_grants(
    pool: PgPool,
) -> anyhow::Result<()> {
    let task_ids = [1, 3, 5, 7, 9, 10]
        .map(|n| Uuid::parse_str(&document(n)))
        .into_iter()
        .collect::<Result<Vec<_>, _>>()?;
    let scopes = sqlx::query!(
        r#"SELECT scope.owner_user_id, scope.owner_team_id,
                  scope.has_team_level_access AS "shared!"
           FROM unnest($1::uuid[]) WITH ORDINALITY requested(id, position)
           CROSS JOIN LATERAL resolve_task_access_scope(requested.id) scope
           ORDER BY requested.position"#,
        &task_ids,
    )
    .fetch_all(&pool)
    .await?;
    let alpha = Uuid::parse_str("b0000000-0000-0000-0000-00000000ea01")?;
    let beta = Uuid::parse_str("b0000000-0000-0000-0000-00000000ea02")?;
    assert_eq!(
        scopes
            .into_iter()
            .map(|row| (row.owner_user_id, row.owner_team_id, row.shared))
            .collect::<Vec<_>>(),
        vec![
            (Some(VIEWER.to_owned()), Some(alpha), false),
            (Some(STRANGER.to_owned()), Some(beta), false),
            (Some(TEAMMATE.to_owned()), Some(alpha), true),
            (Some(STRANGER.to_owned()), Some(beta), false),
            (Some(STRANGER.to_owned()), Some(beta), true),
            (Some(STRANGER.to_owned()), Some(beta), false),
        ],
    );

    // Team membership of channel participants does not make a private channel team-wide.
    // Only the canonical team channel audience changes that answer.
    sqlx::query!(
        "UPDATE comms_channels SET channel_type = 'team', team_id = $1, name = 'Scope channel'
         WHERE id = 'c0000000-0000-0000-0000-000000000001'",
        alpha,
    )
    .execute(&pool)
    .await?;
    let channel_scope = sqlx::query!(
        "SELECT owner_team_id, has_team_level_access AS \"shared!\"
         FROM resolve_task_access_scope($1)",
        Uuid::parse_str(&document(7))?,
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(channel_scope.owner_team_id, Some(beta));
    assert!(channel_scope.shared);

    // An inherited grant still counts, but the recipient team never replaces the owner team.
    let project = Uuid::now_v7().to_string();
    sqlx::query!(
        "INSERT INTO \"Project\" (id, name, \"userId\") VALUES ($1, 'Scope project', $2)",
        project,
        STRANGER,
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        "UPDATE entity_access SET granted_from_project_id = $2
         WHERE entity_id = $1 AND source_type = 'team'",
        Uuid::parse_str(&document(9))?,
        project,
    )
    .execute(&pool)
    .await?;
    let inherited = sqlx::query!(
        "SELECT owner_team_id, has_team_level_access AS \"shared!\"
         FROM resolve_task_access_scope($1)",
        Uuid::parse_str(&document(9))?,
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(inherited.owner_team_id, Some(beta));
    assert!(inherited.shared);

    // Sharing never requires a team membership for the owner.
    sqlx::query!(
        "UPDATE \"Document\" SET owner = $2 WHERE id = $1",
        document(26),
        OUTSIDER,
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        "INSERT INTO entity_access (entity_id, entity_type, source_id, source_type, access_level)
         VALUES ($1, 'document', $2, 'team', 'view')",
        Uuid::parse_str(&document(26))?,
        alpha.to_string(),
    )
    .execute(&pool)
    .await?;
    let teamless = sqlx::query!(
        "SELECT owner_user_id, owner_team_id, has_team_level_access AS \"shared!\"
         FROM resolve_task_access_scope($1)",
        Uuid::parse_str(&document(26))?,
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(teamless.owner_user_id.as_deref(), Some(OUTSIDER));
    assert_eq!(teamless.owner_team_id, None);
    assert!(teamless.shared);
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("documents_access"))
)]
async fn task_scope_never_treats_team_or_bot_principals_as_personal_users(
    pool: PgPool,
) -> anyhow::Result<()> {
    let team = Uuid::parse_str("b0000000-0000-0000-0000-00000000ea01")?;
    let bot = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO bots (id, kind, owner_user_id, name, handle)
         VALUES ($1, 'owned', $2, 'Scope bot', 'scope-bot')",
        bot,
        VIEWER,
    )
    .execute(&pool)
    .await?;
    for principal in [team.to_string(), format!("bot|{bot}")] {
        sqlx::query!(
            "UPDATE \"Document\" SET owner = $2 WHERE id = $1",
            document(1),
            principal,
        )
        .execute(&pool)
        .await?;
        let scope = sqlx::query!(
            "SELECT owner_user_id, owner_team_id FROM resolve_task_access_scope($1)",
            Uuid::parse_str(&document(1))?,
        )
        .fetch_one(&pool)
        .await?;
        assert_eq!(scope.owner_user_id, None);
        assert_eq!(scope.owner_team_id, Some(team));
    }
    Ok(())
}
