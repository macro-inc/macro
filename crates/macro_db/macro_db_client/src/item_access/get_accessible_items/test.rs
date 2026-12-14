use super::*;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use uuid::Uuid;

const DOCUMENTS_BY_ID_SQL: &str = include_str!("documents_by_id.sql");
const TRASHED_BY_ID_SQL: &str = include_str!("trashed_by_id.sql");
const SHARED_DOCUMENTS_BY_SOURCE_SQL: &str = include_str!("shared_documents_by_source.sql");

const TEAM: &str = "7ea30000-0000-0000-0000-000000000002";
const TEAM_MEMBER: &str = "macro|plan-caller@example.test";

/// `documents` documents, each granted to the caller's team: the caller's
/// sources hold every document grant in the table.
async fn seed_team_documents(pool: &Pool<Postgres>, documents: i64) -> sqlx::Result<()> {
    sqlx::raw_sql(&format!(
        r#"
        BEGIN;
        SET LOCAL session_replication_role = 'replica';
        INSERT INTO team_user (team_id, user_id, team_role)
        VALUES ('{TEAM}', '{TEAM_MEMBER}', 'member');
        INSERT INTO "Document" (id, name, owner)
        SELECT md5('plan-doc' || n)::uuid::text, 'Document ' || n, 'macro|plan-owner@example.test'
        FROM generate_series(1, {documents}) n;
        INSERT INTO entity_access (entity_id, entity_type, source_id, source_type, access_level)
        SELECT md5('plan-doc' || n)::uuid, 'document', '{TEAM}', 'team', 'view'
        FROM generate_series(1, {documents}) n;
        COMMIT;
        ANALYZE "Document";
        ANALYZE entity_access;
        "#
    ))
    .execute(pool)
    .await?;

    Ok(())
}

async fn team_member_documents(pool: &Pool<Postgres>) -> anyhow::Result<usize> {
    let items = get_user_accessible_items(
        pool,
        TEAM_MEMBER,
        Some("document".to_string()),
        OwnItems::Included,
    )
    .await?;

    Ok(items.len())
}

/// With a grant on every document, scanning the documents and hash-joining the
/// grants is the cheapest plan on paper. It is also the plan the planner picks,
/// wrongly, for a caller with many small sources. The statements may run as
/// cached prepared statements, so their generic plans must keep the shape too.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn documents_are_looked_up_by_granted_id_not_scanned(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    seed_team_documents(&pool, DOCUMENT_GRANTS_LOOKED_UP_BY_ID).await?;
    // Other people's documents in the Trash, as production has: with none, every
    // index of trashed rows is empty and the planner has nothing to tell apart.
    sqlx::raw_sql(
        r#"
        BEGIN;
        SET LOCAL session_replication_role = 'replica';
        INSERT INTO "Document" (id, name, owner, "deletedAt")
        SELECT md5('trashed-doc' || n)::uuid::text, 'Trashed ' || n,
               'macro|trash-owner-' || (n % 500) || '@example.test', now()
        FROM generate_series(1, 5000) n;
        COMMIT;
        ANALYZE "Document";
        "#,
    )
    .execute(&pool)
    .await?;
    let granted: Vec<Uuid> =
        sqlx::query_scalar("SELECT entity_id FROM entity_access WHERE source_id = $1")
            .bind(TEAM)
            .fetch_all(&pool)
            .await?;

    for (statement, sql) in [
        ("documents_by_id", DOCUMENTS_BY_ID_SQL),
        ("trashed_by_id", TRASHED_BY_ID_SQL),
    ] {
        for plan_cache_mode in ["force_custom_plan", "force_generic_plan"] {
            let mut connection = pool.acquire().await?;
            sqlx::raw_sql(&format!("SET plan_cache_mode = {plan_cache_mode}"))
                .execute(&mut *connection)
                .await?;
            let plan: Vec<String> = sqlx::query_scalar(&format!("EXPLAIN (COSTS OFF) {sql}"))
                .bind(&granted)
                .fetch_all(&mut *connection)
                .await?;
            let plan_text = plan.join("\n");
            let case = format!("{statement}, {plan_cache_mode}");

            let document_nodes: Vec<&str> = plan
                .iter()
                .map(|line| line.trim_start().trim_start_matches("->").trim_start())
                .filter(|line| line.contains(r#"on "Document""#))
                .collect();
            assert!(
                !document_nodes.is_empty()
                    && document_nodes
                        .iter()
                        .all(|node| node.starts_with("Index Only Scan")),
                "every read of Document is index-only ({case}):\n{plan_text}"
            );
            assert!(
                plan_text.contains("Index Cond: (id = ("),
                "Document is read one granted id at a time ({case}):\n{plan_text}"
            );
            assert!(
                !plan_text.contains("Hash") && !plan_text.contains("Merge"),
                "the ids drive a nested loop ({case}):\n{plan_text}"
            );
        }
    }

    let mut connection = pool.acquire().await?;
    let plan: Vec<String> = sqlx::query_scalar(&format!("EXPLAIN (COSTS OFF) {TRASHED_BY_ID_SQL}"))
        .bind(&granted)
        .fetch_all(&mut *connection)
        .await?;
    let plan_text = plan.join("\n");
    assert!(
        plan_text.contains("Index Only Scan using idx_document_trashed_id_owner"),
        "the Trash check reads only the trashed-document index, by id:\n{plan_text}"
    );

    assert_eq!(
        team_member_documents(&pool).await?,
        usize::try_from(DOCUMENT_GRANTS_LOOKED_UP_BY_ID)?
    );

    Ok(())
}

const CHECK_TEAM: &str = "7ea30000-0000-0000-0000-000000000003";
const CHECK_CALLER: &str = "macro|check-caller@example.test";

async fn caller_documents(
    pool: &Pool<Postgres>,
    own_items: OwnItems,
) -> anyhow::Result<Vec<String>> {
    let items =
        get_user_accessible_items(pool, CHECK_CALLER, Some("document".to_string()), own_items)
            .await?;
    let mut ids: Vec<String> = items.into_iter().map(|item| item.item_id).collect();
    ids.sort();

    Ok(ids)
}

/// Three documents shared with the caller's team (one of them theirs, one in
/// the Trash) and one shared with nobody yet.
async fn seed_checked_documents(pool: &Pool<Postgres>) -> sqlx::Result<()> {
    sqlx::raw_sql(&format!(
        r#"
        BEGIN;
        SET LOCAL session_replication_role = 'replica';
        INSERT INTO team_user (team_id, user_id, team_role)
        VALUES ('{CHECK_TEAM}', '{CHECK_CALLER}', 'member');
        INSERT INTO "Document" (id, name, owner) VALUES
            ('c4ec0000-0000-0000-0000-000000000001', 'Shared', 'macro|check-owner@example.test'),
            ('c4ec0000-0000-0000-0000-000000000002', 'Own', '{CHECK_CALLER}'),
            ('c4ec0000-0000-0000-0000-000000000003', 'Not shared yet', 'macro|check-owner@example.test');
        INSERT INTO "Document" (id, name, owner, "deletedAt") VALUES
            ('c4ec0000-0000-0000-0000-000000000004', 'In the Trash', 'macro|check-owner@example.test', now());
        INSERT INTO entity_access (entity_id, entity_type, source_id, source_type, access_level) VALUES
            ('c4ec0000-0000-0000-0000-000000000001', 'document', '{CHECK_TEAM}', 'team', 'view'),
            ('c4ec0000-0000-0000-0000-000000000002', 'document', '{CHECK_TEAM}', 'team', 'view'),
            ('c4ec0000-0000-0000-0000-000000000004', 'document', '{CHECK_TEAM}', 'team', 'view');
        COMMIT;
        "#
    ))
    .execute(pool)
    .await?;

    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_lookup_reads_only_the_documents_its_caller_has_not_had_checked(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    seed_checked_documents(&pool).await?;
    let granted = |ids: &[&str]| -> anyhow::Result<Vec<Uuid>> {
        Ok(ids
            .iter()
            .map(|id| Uuid::parse_str(id))
            .collect::<Result<_, _>>()?)
    };
    let first_two = granted(&[
        "c4ec0000-0000-0000-0000-000000000001",
        "c4ec0000-0000-0000-0000-000000000002",
    ])?;

    let mut connection = pool.acquire().await?;
    let (ids, counts) = checked_documents::accessible_document_ids(
        &mut connection,
        DatabaseKey::of(&pool),
        CHECK_CALLER,
        first_two.clone(),
        false,
    )
    .await?;
    assert_eq!(
        ids,
        vec![
            "c4ec0000-0000-0000-0000-000000000001",
            "c4ec0000-0000-0000-0000-000000000002",
        ]
    );
    assert_eq!(
        counts,
        checked_documents::CheckCounts {
            checked: 2,
            reused: 0
        }
    );

    // The other variant of the lookup answers from the same checks.
    let (ids, counts) = checked_documents::accessible_document_ids(
        &mut connection,
        DatabaseKey::of(&pool),
        CHECK_CALLER,
        first_two.clone(),
        true,
    )
    .await?;
    assert_eq!(ids, vec!["c4ec0000-0000-0000-0000-000000000001"]);
    assert_eq!(
        counts,
        checked_documents::CheckCounts {
            checked: 0,
            reused: 2
        }
    );

    let mut all_three = first_two;
    all_three.extend(granted(&["c4ec0000-0000-0000-0000-000000000003"])?);
    let (ids, counts) = checked_documents::accessible_document_ids(
        &mut connection,
        DatabaseKey::of(&pool),
        CHECK_CALLER,
        all_three,
        true,
    )
    .await?;
    assert_eq!(
        ids,
        vec![
            "c4ec0000-0000-0000-0000-000000000001",
            "c4ec0000-0000-0000-0000-000000000003",
        ]
    );
    assert_eq!(
        counts,
        checked_documents::CheckCounts {
            checked: 1,
            reused: 2
        }
    );

    Ok(())
}

/// Grants and Trash state are read on every lookup, so a revoked share, a
/// document moved to or restored from the Trash, and a new share count at once.
/// Who owns a checked document counts only once its check expires.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn grants_and_the_trash_count_at_once_and_owners_are_reused(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    seed_checked_documents(&pool).await?;
    assert_eq!(
        caller_documents(&pool, OwnItems::Excluded).await?,
        vec!["c4ec0000-0000-0000-0000-000000000001"]
    );

    sqlx::raw_sql(&format!(
        r#"
        BEGIN;
        SET LOCAL session_replication_role = 'replica';
        UPDATE "Document" SET "deletedAt" = now() WHERE id = 'c4ec0000-0000-0000-0000-000000000001';
        UPDATE "Document" SET owner = 'macro|check-owner@example.test' WHERE id = 'c4ec0000-0000-0000-0000-000000000002';
        UPDATE "Document" SET "deletedAt" = NULL WHERE id = 'c4ec0000-0000-0000-0000-000000000004';
        INSERT INTO entity_access (entity_id, entity_type, source_id, source_type, access_level)
        VALUES ('c4ec0000-0000-0000-0000-000000000003', 'document', '{CHECK_TEAM}', 'team', 'view');
        COMMIT;
        "#
    ))
    .execute(&pool)
    .await?;

    // The trashed document is gone, the newly shared and the restored ones are
    // listed, and the one given away is still counted as the caller's own.
    assert_eq!(
        caller_documents(&pool, OwnItems::Excluded).await?,
        vec![
            "c4ec0000-0000-0000-0000-000000000003",
            "c4ec0000-0000-0000-0000-000000000004",
        ]
    );

    sqlx::raw_sql(
        "DELETE FROM entity_access WHERE entity_id = 'c4ec0000-0000-0000-0000-000000000003'",
    )
    .execute(&pool)
    .await?;
    assert_eq!(
        caller_documents(&pool, OwnItems::Excluded).await?,
        vec!["c4ec0000-0000-0000-0000-000000000004"]
    );

    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_caller_over_the_lookup_limit_gets_every_document(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let documents = DOCUMENT_GRANTS_LOOKED_UP_BY_ID + 500;
    seed_team_documents(&pool, documents).await?;

    assert_eq!(
        team_member_documents(&pool).await?,
        usize::try_from(documents)?
    );
    let shared = get_user_accessible_items(
        &pool,
        TEAM_MEMBER,
        Some("document".to_string()),
        OwnItems::MatchedByOwner,
    )
    .await?;
    assert_eq!(shared.len(), usize::try_from(documents)?);

    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_document_granted_through_several_sources_is_listed_once(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    sqlx::raw_sql(
        r#"
        BEGIN;
        SET LOCAL session_replication_role = 'replica';
        INSERT INTO team_user (team_id, user_id, team_role)
        VALUES ('7ea30000-0000-0000-0000-000000000001', 'macro|dup-caller@example.test', 'member');
        INSERT INTO "Document" (id, name, owner, "deletedAt") VALUES
            ('d0c00000-0000-0000-0000-000000000001', 'Shared twice', 'macro|dup-owner@example.test', NULL),
            ('d0c00000-0000-0000-0000-000000000002', 'Own, shared to the team', 'macro|dup-caller@example.test', NULL),
            ('d0c00000-0000-0000-0000-000000000003', 'Deleted', 'macro|dup-owner@example.test', now());
        INSERT INTO entity_access (entity_id, entity_type, source_id, source_type, access_level) VALUES
            ('d0c00000-0000-0000-0000-000000000001', 'document', 'macro|dup-caller@example.test', 'user', 'view'),
            ('d0c00000-0000-0000-0000-000000000001', 'document', '7ea30000-0000-0000-0000-000000000001', 'team', 'edit'),
            ('d0c00000-0000-0000-0000-000000000002', 'document', 'macro|dup-caller@example.test', 'user', 'owner'),
            ('d0c00000-0000-0000-0000-000000000002', 'document', '7ea30000-0000-0000-0000-000000000001', 'team', 'view'),
            ('d0c00000-0000-0000-0000-000000000003', 'document', 'macro|dup-caller@example.test', 'user', 'view'),
            ('d0c00000-0000-0000-0000-000000000003', 'document', '7ea30000-0000-0000-0000-000000000001', 'team', 'view'),
            ('d0c00000-0000-0000-0000-000000000004', 'document', '7ea30000-0000-0000-0000-000000000001', 'team', 'view'),
            ('d0c00000-0000-0000-0000-000000000001', 'chat', '7ea30000-0000-0000-0000-000000000001', 'team', 'view');
        COMMIT;
        "#,
    )
    .execute(&pool)
    .await?;

    let ids = |items: Vec<UserAccessibleItem>| {
        let mut ids: Vec<String> = items.into_iter().map(|item| item.item_id).collect();
        ids.sort();
        ids
    };

    let all = get_user_accessible_items(
        &pool,
        "macro|dup-caller@example.test",
        Some("document".to_string()),
        OwnItems::Included,
    )
    .await?;
    assert_eq!(
        ids(all),
        vec![
            "d0c00000-0000-0000-0000-000000000001",
            "d0c00000-0000-0000-0000-000000000002",
        ]
    );

    let not_owned = get_user_accessible_items(
        &pool,
        "macro|dup-caller@example.test",
        Some("document".to_string()),
        OwnItems::Excluded,
    )
    .await?;
    assert_eq!(ids(not_owned), vec!["d0c00000-0000-0000-0000-000000000001"]);

    Ok(())
}

const SEARCH_CALLER: &str = "macro|search-caller@example.test";
const SEARCH_TEAM: &str = "7ea30000-0000-0000-0000-000000000010";

fn search_document(n: u8) -> String {
    format!("5ea00000-0000-0000-0000-0000000000{n:02}")
}

async fn search_caller_documents(
    pool: &Pool<Postgres>,
    own_items: OwnItems,
) -> anyhow::Result<Vec<String>> {
    let items =
        get_user_accessible_items(pool, SEARCH_CALLER, Some("document".to_string()), own_items)
            .await?;
    let mut ids: Vec<String> = items.into_iter().map(|item| item.item_id).collect();
    ids.sort();

    Ok(ids)
}

/// Documents reaching the caller every way a grant can, owned by someone else
/// (`5ea…01` to `07`, `12`) or by the caller (`08` to `10`, `13`), and a grant
/// whose document row is gone (`11`).
async fn seed_search_documents(pool: &Pool<Postgres>) -> sqlx::Result<()> {
    sqlx::raw_sql(&format!(
        r#"
        BEGIN;
        SET LOCAL session_replication_role = 'replica';
        INSERT INTO team_user (team_id, user_id, team_role)
        VALUES ('{SEARCH_TEAM}', '{SEARCH_CALLER}', 'member');
        INSERT INTO comms_channel_participants (channel_id, user_id, role, left_at) VALUES
            ('c4a00000-0000-0000-0000-000000000001', '{SEARCH_CALLER}', 'member', NULL),
            ('c4a00000-0000-0000-0000-000000000002', '{SEARCH_CALLER}', 'member', now());
        INSERT INTO "Document" (id, name, owner, "deletedAt") VALUES
            ('5ea00000-0000-0000-0000-000000000001', 'Shared with the caller', 'macro|search-owner@example.test', NULL),
            ('5ea00000-0000-0000-0000-000000000002', 'Shared with their team', 'macro|search-owner@example.test', NULL),
            ('5ea00000-0000-0000-0000-000000000003', 'Shared in their channel', 'macro|search-owner@example.test', NULL),
            ('5ea00000-0000-0000-0000-000000000004', 'Shared in a channel they left', 'macro|search-owner@example.test', NULL),
            ('5ea00000-0000-0000-0000-000000000005', 'Not shared yet', 'macro|search-owner@example.test', NULL),
            ('5ea00000-0000-0000-0000-000000000006', 'Shared, in the Trash', 'macro|search-owner@example.test', now()),
            ('5ea00000-0000-0000-0000-000000000007', 'In the caller''s folder', 'macro|search-owner@example.test', NULL),
            ('5ea00000-0000-0000-0000-000000000008', 'Their own', '{SEARCH_CALLER}', NULL),
            ('5ea00000-0000-0000-0000-000000000009', 'Their own, shared in their channel', '{SEARCH_CALLER}', NULL),
            ('5ea00000-0000-0000-0000-000000000010', 'Their own, in their folder', '{SEARCH_CALLER}', NULL),
            ('5ea00000-0000-0000-0000-000000000012', 'Their team''s', '{SEARCH_TEAM}', NULL),
            ('5ea00000-0000-0000-0000-000000000013', 'Their own, shared with their team, in the Trash', '{SEARCH_CALLER}', now());
        INSERT INTO entity_access (entity_id, entity_type, source_id, source_type, access_level, granted_from_project_id) VALUES
            ('5ea00000-0000-0000-0000-000000000001', 'document', 'macro|search-owner@example.test', 'user', 'owner', NULL),
            ('5ea00000-0000-0000-0000-000000000001', 'document', '{SEARCH_CALLER}', 'user', 'view', NULL),
            ('5ea00000-0000-0000-0000-000000000002', 'document', '{SEARCH_TEAM}', 'team', 'edit', NULL),
            ('5ea00000-0000-0000-0000-000000000003', 'document', 'c4a00000-0000-0000-0000-000000000001', 'channel', 'view', NULL),
            ('5ea00000-0000-0000-0000-000000000004', 'document', 'c4a00000-0000-0000-0000-000000000002', 'channel', 'view', NULL),
            ('5ea00000-0000-0000-0000-000000000006', 'document', '{SEARCH_CALLER}', 'user', 'view', NULL),
            ('5ea00000-0000-0000-0000-000000000007', 'document', 'macro|search-owner@example.test', 'user', 'owner', NULL),
            ('5ea00000-0000-0000-0000-000000000007', 'document', '{SEARCH_CALLER}', 'user', 'owner', 'f0000000-0000-0000-0000-000000000001'),
            ('5ea00000-0000-0000-0000-000000000008', 'document', '{SEARCH_CALLER}', 'user', 'owner', NULL),
            ('5ea00000-0000-0000-0000-000000000009', 'document', '{SEARCH_CALLER}', 'user', 'owner', NULL),
            ('5ea00000-0000-0000-0000-000000000009', 'document', 'c4a00000-0000-0000-0000-000000000001', 'channel', 'view', NULL),
            ('5ea00000-0000-0000-0000-000000000010', 'document', '{SEARCH_CALLER}', 'user', 'owner', NULL),
            ('5ea00000-0000-0000-0000-000000000010', 'document', '{SEARCH_CALLER}', 'user', 'owner', 'f0000000-0000-0000-0000-000000000002'),
            ('5ea00000-0000-0000-0000-000000000011', 'document', '{SEARCH_CALLER}', 'user', 'view', NULL),
            ('5ea00000-0000-0000-0000-000000000012', 'document', '{SEARCH_TEAM}', 'team', 'owner', NULL),
            ('5ea00000-0000-0000-0000-000000000013', 'document', '{SEARCH_CALLER}', 'user', 'owner', NULL),
            ('5ea00000-0000-0000-0000-000000000013', 'document', '{SEARCH_TEAM}', 'team', 'view', NULL);
        COMMIT;
        "#
    ))
    .execute(pool)
    .await?;

    Ok(())
}

/// Search matches the caller's own documents by owner, so its lookup may list
/// some of them, but it lists every document the caller can open and does not
/// own, as the lookup that checks owners does, with grants, membership and the
/// Trash counting at once.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn search_lists_every_document_the_caller_can_open_and_does_not_own(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    seed_search_documents(&pool).await?;
    let documents = |numbers: &[u8]| -> Vec<String> {
        let mut ids: Vec<String> = numbers.iter().copied().map(search_document).collect();
        ids.sort();
        ids
    };

    assert_eq!(
        search_caller_documents(&pool, OwnItems::Excluded).await?,
        documents(&[1, 2, 3, 7, 12])
    );
    // Also their own documents a channel or a folder reaches, and the grant
    // whose document is gone: search finds nothing for it.
    assert_eq!(
        search_caller_documents(&pool, OwnItems::MatchedByOwner).await?,
        documents(&[1, 2, 3, 7, 9, 10, 11, 12])
    );

    sqlx::raw_sql(&format!(
        r#"
        BEGIN;
        SET LOCAL session_replication_role = 'replica';
        DELETE FROM team_user WHERE user_id = '{SEARCH_CALLER}';
        DELETE FROM entity_access
        WHERE entity_id = '5ea00000-0000-0000-0000-000000000001' AND source_id = '{SEARCH_CALLER}';
        UPDATE "Document" SET "deletedAt" = now() WHERE id = '5ea00000-0000-0000-0000-000000000003';
        UPDATE "Document" SET "deletedAt" = NULL WHERE id = '5ea00000-0000-0000-0000-000000000006';
        INSERT INTO entity_access (entity_id, entity_type, source_id, source_type, access_level)
        VALUES ('5ea00000-0000-0000-0000-000000000005', 'document', '{SEARCH_CALLER}', 'user', 'comment');
        COMMIT;
        "#
    ))
    .execute(&pool)
    .await?;

    // The share revoked, the team left and the document trashed are gone; the
    // new share and the restored document are listed.
    assert_eq!(
        search_caller_documents(&pool, OwnItems::Excluded).await?,
        documents(&[5, 6, 7])
    );
    assert_eq!(
        search_caller_documents(&pool, OwnItems::MatchedByOwner).await?,
        documents(&[5, 6, 7, 9, 10, 11])
    );

    Ok(())
}

/// The caller's own documents hold most of their grants, so the shares are
/// read from their own small index, generic plan or not, and never from
/// Document or a scan.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn search_reads_shares_from_their_index(pool: Pool<Postgres>) -> anyhow::Result<()> {
    seed_team_documents(&pool, 2_000).await?;
    sqlx::raw_sql(&format!(
        r#"
        BEGIN;
        SET LOCAL session_replication_role = 'replica';
        INSERT INTO "Document" (id, name, owner)
        SELECT md5('own-doc' || n)::uuid::text, 'Own ' || n,
               'macro|own-' || (n % 200) || '@example.test'
        FROM generate_series(1, 40000) n;
        INSERT INTO entity_access (entity_id, entity_type, source_id, source_type, access_level)
        SELECT md5('own-doc' || n)::uuid, 'document', 'macro|own-' || (n % 200) || '@example.test', 'user', 'owner'
        FROM generate_series(1, 40000) n;
        INSERT INTO "Document" (id, name, owner)
        SELECT md5('member-doc' || n)::uuid::text, 'Member ' || n, '{TEAM_MEMBER}'
        FROM generate_series(1, 5000) n;
        INSERT INTO entity_access (entity_id, entity_type, source_id, source_type, access_level)
        SELECT md5('member-doc' || n)::uuid, 'document', '{TEAM_MEMBER}', 'user', 'owner'
        FROM generate_series(1, 5000) n;
        COMMIT;
        "#
    ))
    .execute(&pool)
    .await?;
    sqlx::raw_sql("VACUUM (ANALYZE) entity_access")
        .execute(&pool)
        .await?;
    let source_ids = vec![TEAM.to_string(), TEAM_MEMBER.to_string()];

    for plan_cache_mode in ["force_custom_plan", "force_generic_plan"] {
        let mut connection = pool.acquire().await?;
        sqlx::raw_sql(&format!("SET plan_cache_mode = {plan_cache_mode}"))
            .execute(&mut *connection)
            .await?;
        let plan: Vec<String> = sqlx::query_scalar(&format!(
            "EXPLAIN (COSTS OFF) {SHARED_DOCUMENTS_BY_SOURCE_SQL}"
        ))
        .bind(&source_ids)
        .bind(DOCUMENT_GRANTS_LOOKED_UP_BY_ID + 1)
        .fetch_all(&mut *connection)
        .await?;
        let plan_text = plan.join("\n");
        assert!(
            plan_text.contains("Index Only Scan using idx_entity_access_document_shares"),
            "the shares come from their index alone ({plan_cache_mode}):\n{plan_text}"
        );
        assert!(
            !plan_text.contains("Seq Scan") && !plan_text.contains(r#""Document""#),
            "nothing else is read ({plan_cache_mode}):\n{plan_text}"
        );
    }

    let shared = get_user_accessible_items(
        &pool,
        TEAM_MEMBER,
        Some("document".to_string()),
        OwnItems::MatchedByOwner,
    )
    .await?;
    assert_eq!(shared.len(), 2_000);

    Ok(())
}

/// Every span name, span field and event field recorded while it is installed.
#[derive(Clone, Default)]
struct RecordedFields(Arc<std::sync::Mutex<Vec<String>>>);

struct FieldText<'a>(&'a mut Vec<String>);

impl tracing::field::Visit for FieldText<'_> {
    fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
        self.0.push(format!("{}={value:?}", field.name()));
    }
}

impl<S: tracing::Subscriber> tracing_subscriber::Layer<S> for RecordedFields {
    fn on_new_span(
        &self,
        attrs: &tracing::span::Attributes<'_>,
        _: &tracing::span::Id,
        _: tracing_subscriber::layer::Context<'_, S>,
    ) {
        let mut recorded = self.0.lock().unwrap();
        recorded.push(format!("span={}", attrs.metadata().name()));
        attrs.record(&mut FieldText(&mut recorded));
    }

    fn on_record(
        &self,
        _: &tracing::span::Id,
        values: &tracing::span::Record<'_>,
        _: tracing_subscriber::layer::Context<'_, S>,
    ) {
        values.record(&mut FieldText(&mut self.0.lock().unwrap()));
    }

    fn on_event(&self, event: &tracing::Event<'_>, _: tracing_subscriber::layer::Context<'_, S>) {
        event.record(&mut FieldText(&mut self.0.lock().unwrap()));
    }
}

/// A caller's id is their email address, and spans leave the service for the
/// trace store: nothing search's access lookups record may carry it.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn access_lookups_never_record_the_callers_address(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    use tracing_subscriber::layer::SubscriberExt as _;

    seed_search_documents(&pool).await?;
    let recorded = RecordedFields::default();
    let _installed =
        tracing::subscriber::set_default(tracing_subscriber::registry().with(recorded.clone()));
    // While one subscriber exists, tracing decides whether a span is on from
    // the thread that reaches it first, and another test's thread has none. A
    // second subscriber makes it ask every subscriber.
    let _second = tracing::Dispatch::new(tracing_subscriber::registry());

    for own_items in [
        OwnItems::Included,
        OwnItems::Excluded,
        OwnItems::MatchedByOwner,
    ] {
        get_user_accessible_items(
            &pool,
            SEARCH_CALLER,
            Some("document".to_string()),
            own_items,
        )
        .await?;
        get_user_accessible_items(&pool, SEARCH_CALLER, None, own_items).await?;
    }
    let named = [1, 5, 8]
        .map(|n| shared_types::item::ShareableItem {
            item_id: search_document(n),
            item_type: shared_types::item::ShareableItemType::Document,
        })
        .to_vec();
    crate::item_access::validate_user_accessible_items(&pool, SEARCH_CALLER, named).await?;

    let recorded = recorded.0.lock().unwrap().clone();
    for span in [
        "span=get_user_accessible_items",
        "span=accessible_documents",
        "span=validate_user_accessible_items",
    ] {
        assert!(
            recorded.iter().any(|field| field == span),
            "{span} not recorded: {:?}",
            recorded
                .iter()
                .filter(|field| field.starts_with("span="))
                .collect::<Vec<_>>()
        );
    }
    let address = SEARCH_CALLER.trim_start_matches("macro|");
    let leaked: Vec<&String> = recorded
        .iter()
        .filter(|field| field.contains(address))
        .collect();
    assert!(leaked.is_empty(), "{leaked:?}");

    Ok(())
}
