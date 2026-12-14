#[cfg(not(test))]
use cached::proc_macro::cached;

use std::sync::{Arc, LazyLock};

use shared_types::item::UserAccessibleItem;
use single_flight::{DatabaseKey, SingleFlight};
use sqlx::{Connection, PgConnection, Pool, Postgres};

mod checked_documents;

type AccessibleItemsKey = (DatabaseKey, String, Option<String>, OwnItems);
type AccessibleItems = Result<Arc<Vec<UserAccessibleItem>>, Arc<sqlx::Error>>;

static RUNNING_LOOKUPS: LazyLock<SingleFlight<AccessibleItemsKey, AccessibleItems>> =
    LazyLock::new(SingleFlight::new);

/// Which of the caller's own items a lookup lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OwnItems {
    /// Listed with the rest.
    Included,
    /// Left out.
    Excluded,
    /// Left to the caller, who finds its own items by owner: some may be
    /// listed, and so may a granted document whose row is gone. Every item
    /// the caller can open and does not own is listed, as with `Excluded`.
    MatchedByOwner,
}

/// Gets all accessible items for a user by querying entity_access with the user's source IDs
/// (user ID, team memberships, and channel participations). Soft-deleted items and grants
/// whose item row no longer exists are excluded.
///
/// Callers that miss the cache at the same time for the same database, user and
/// filters share one run of the queries. A failure reaches all of them as an
/// `Arc<sqlx::Error>`. A run whose callers all go away (searches cancelled as
/// the user keeps typing) still finishes, so the document checks it reads are
/// there for the next search, and a caller arriving meanwhile joins it.
pub async fn get_user_accessible_items(
    db: &Pool<Postgres>,
    user_id: &str,
    item_type_filter: Option<String>,
    own_items: OwnItems,
) -> anyhow::Result<Vec<UserAccessibleItem>> {
    let items = shared_accessible_items(db, user_id, item_type_filter, own_items).await?;

    // The caller's own copy is made here, after the cache lock is released.
    Ok(Arc::unwrap_or_clone(items))
}

/// The list every caller of one lookup shares. The cache keeps it behind a
/// pointer because it has one lock for all users, and a hit or a store that
/// copied the list would hold that lock for the length of the list.
///
/// The span keeps the public function's name and, sitting above the cache,
/// is opened only when the cache misses.
#[tracing::instrument(
    name = "get_user_accessible_items",
    skip(db, user_id),
    err,
    fields(coalesced = tracing::field::Empty)
)]
#[cfg_attr(
    not(test),
    cached(
        time = 10,
        result = true,
        key = "String",
        convert = r#"{ format!("{}-{}-{:?}", user_id, item_type_filter.as_deref().unwrap_or("all"), own_items) }"#
    )
)]
async fn shared_accessible_items(
    db: &Pool<Postgres>,
    user_id: &str,
    item_type_filter: Option<String>,
    own_items: OwnItems,
) -> anyhow::Result<Arc<Vec<UserAccessibleItem>>> {
    let key = (
        DatabaseKey::of(db),
        user_id.to_string(),
        item_type_filter.clone(),
        own_items,
    );
    let lookup = || {
        let db = db.clone();
        let user_id = user_id.to_string();
        let item_type_filter = item_type_filter.clone();

        async move {
            query_accessible_items(&db, &user_id, item_type_filter.as_deref(), own_items)
                .await
                .map(Arc::new)
                .map_err(Arc::new)
        }
    };

    // Boxed so the lookup adds one pointer, not its whole state machine, to
    // the future of every caller up the stack: services near rustc's layout
    // depth limit stop compiling otherwise.
    Ok(Box::pin(RUNNING_LOOKUPS.run_to_completion(key, lookup)).await?)
}

async fn query_accessible_items(
    db: &Pool<Postgres>,
    user_id: &str,
    item_type_filter: Option<&str>,
    own_items: OwnItems,
) -> sqlx::Result<Vec<UserAccessibleItem>> {
    let source_ids = user_source_ids(db, user_id).await?;
    let exclude_owned = own_items != OwnItems::Included;
    match item_type_filter {
        Some("document") => accessible_documents(db, user_id, &source_ids, own_items).await,
        Some("chat") => accessible_chats(db, user_id, &source_ids, exclude_owned).await,
        Some("project") => accessible_projects(db, user_id, &source_ids, exclude_owned).await,
        Some(_) => Ok(vec![]),
        None => {
            let mut items = accessible_documents(db, user_id, &source_ids, own_items).await?;
            items.extend(accessible_chats(db, user_id, &source_ids, exclude_owned).await?);
            items.extend(accessible_projects(db, user_id, &source_ids, exclude_owned).await?);
            Ok(items)
        }
    }
}

fn to_items(ids: Vec<String>, item_type: &str) -> Vec<UserAccessibleItem> {
    ids.into_iter()
        .map(|item_id| UserAccessibleItem {
            item_id,
            item_type: item_type.to_string(),
        })
        .collect()
}

/// The user's active channels, team, and the user id itself: every
/// `entity_access.source_id` that grants them access.
///
/// The per-type queries bind these as a constant `source_id = ANY($2)` rather
/// than joining the same union as a CTE. Postgres costs a CTE join at the
/// average source's grant count, so it planned users holding hundreds of
/// thousands of grants with one item-table probe per grant; a constant array
/// is estimated from `entity_access.source_id` statistics, which picks a hash
/// join for them. The per-type queries run as unnamed statements because a
/// cached prepared statement switches every user to one generic plan after
/// five calls.
///
/// Those statistics list only the largest sources and give every other one
/// the table's average, which `accessible_documents` corrects for.
async fn user_source_ids(db: &Pool<Postgres>, user_id: &str) -> sqlx::Result<Vec<String>> {
    let source_ids = sqlx::query_scalar!(
        r#"
        SELECT cp.channel_id::text FROM comms_channel_participants cp
            WHERE cp.user_id = $1 AND cp.left_at IS NULL
        UNION ALL
        SELECT t.team_id::text FROM team_user t
            WHERE t.user_id = $1
        UNION ALL
        SELECT $1
        "#,
        user_id
    )
    .fetch_all(db)
    .await?;

    Ok(source_ids.into_iter().flatten().collect())
}

/// Callers holding at most this many document grants get their documents
/// looked up one granted id at a time: about a third of a second of lookups
/// at the limit when the pages are cached. Above it, one scan of the live
/// documents can be cheaper than that many random reads, so the planner
/// chooses. The limit sits above what callers with hundreds of sources hold,
/// the callers the planner's estimate is most wrong for.
const DOCUMENT_GRANTS_LOOKED_UP_BY_ID: i64 = 50_000;

/// The planner cannot be left to choose for every caller. It estimates each
/// source it has no statistics for at the table's average grant count, so a
/// caller with a few hundred sources (every direct message is one) looks like
/// a holder of hundreds of thousands of grants and gets a hash join over a scan
/// of every live document: seconds of work that grows with the table, for a
/// caller holding a few thousand grants. Reading the grants first, up to the
/// limit, replaces that estimate with a fact.
#[tracing::instrument(
    skip_all,
    err,
    fields(
        path = tracing::field::Empty,
        looked_up_by_grant = tracing::field::Empty,
        grants = tracing::field::Empty,
        shares = tracing::field::Empty,
        document_checks = tracing::field::Empty,
        documents_checked = tracing::field::Empty,
        documents_reused = tracing::field::Empty,
        documents_listed = tracing::field::Empty,
    )
)]
async fn accessible_documents(
    db: &Pool<Postgres>,
    user_id: &str,
    source_ids: &[String],
    own_items: OwnItems,
) -> sqlx::Result<Vec<UserAccessibleItem>> {
    // One connection for the grants and the documents: a second checkout
    // would double this lookup's share of the pool.
    let mut connection = db.acquire().await?;
    let span = tracing::Span::current();

    let looked_up = match own_items {
        OwnItems::MatchedByOwner => {
            let shared = shared_documents(&mut connection, source_ids).await?;
            span.record("shares", shared.grants);
            shared.ids.map(|ids| (DocumentsPath::Shares, ids))
        }
        OwnItems::Included | OwnItems::Excluded => {
            let granted = sqlx::query_scalar!(
                r#"
                SELECT ea.entity_id
                FROM entity_access ea
                WHERE ea.source_id = ANY($1)
                    AND ea.entity_type = 'document'
                LIMIT $2
                "#,
                source_ids,
                DOCUMENT_GRANTS_LOOKED_UP_BY_ID + 1
            )
            .persistent(false)
            .fetch_all(&mut *connection)
            .await?;
            span.record("grants", granted.len());

            if within_lookup_limit(granted.len()) {
                let (ids, counts) = checked_documents::accessible_document_ids(
                    &mut connection,
                    DatabaseKey::of(db),
                    user_id,
                    granted,
                    own_items == OwnItems::Excluded,
                )
                .await?;
                span.record("document_checks", counts.outcome());
                span.record("documents_checked", counts.checked);
                span.record("documents_reused", counts.reused);
                Some((DocumentsPath::OwnerChecks, ids))
            } else {
                None
            }
        }
    };
    span.record("looked_up_by_grant", looked_up.is_some());

    let (path, ids) = match looked_up {
        Some(looked_up) => looked_up,
        None => (
            DocumentsPath::PlannerChoice,
            documents_by_planner_choice(
                &mut connection,
                user_id,
                source_ids,
                own_items != OwnItems::Included,
            )
            .await?,
        ),
    };
    span.record("path", path.as_str());
    span.record("documents_listed", ids.len());

    Ok(to_items(ids, "document"))
}

fn within_lookup_limit(grants: usize) -> bool {
    i64::try_from(grants).is_ok_and(|grants| grants <= DOCUMENT_GRANTS_LOOKED_UP_BY_ID)
}

/// How `accessible_documents` found the documents, recorded on its span.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DocumentsPath {
    /// Every grant read, and each granted document's owner checked.
    OwnerChecks,
    /// Only the grants that can reach someone else's document read.
    Shares,
    /// Over the lookup limit: one query, its plan left to the planner.
    PlannerChoice,
}

impl DocumentsPath {
    fn as_str(self) -> &'static str {
        match self {
            DocumentsPath::OwnerChecks => "owner_checks",
            DocumentsPath::Shares => "shares",
            DocumentsPath::PlannerChoice => "planner_choice",
        }
    }
}

struct SharedDocuments {
    /// Grants read, up to one past the lookup limit.
    grants: usize,
    /// `None` over the lookup limit.
    ids: Option<Vec<String>>,
}

/// The documents the caller reaches through any grant but a direct owner grant
/// to a user, less those in the Trash. Every writer of owner grants writes
/// that grant only for the document's owner, so this lists every document the
/// caller can open and does not own, and those of their own that a folder,
/// channel or team also reaches. A grant whose document row was deleted
/// without it is listed too; search finds nothing for it.
///
/// No owner is read: finding owners was most of the lookup's time, since the
/// live-document pages it needs go cold minutes after a caller's last search.
/// The grants come from `idx_entity_access_document_shares`, and the Trash
/// state from `idx_document_trashed_id_owner`, which holds only trashed rows.
async fn shared_documents(
    connection: &mut PgConnection,
    source_ids: &[String],
) -> sqlx::Result<SharedDocuments> {
    let mut transaction = connection.begin().await?;
    // Both reads are bounded by the caller's grants and the limit and take
    // milliseconds; one that runs this long has lost its index.
    sqlx::query!("SET LOCAL statement_timeout = '15s'")
        .execute(&mut *transaction)
        .await?;

    let mut shared = sqlx::query_file_scalar!(
        "src/item_access/get_accessible_items/shared_documents_by_source.sql",
        source_ids,
        DOCUMENT_GRANTS_LOOKED_UP_BY_ID + 1
    )
    .persistent(false)
    .fetch_all(&mut *transaction)
    .await?;
    let grants = shared.len();
    if !within_lookup_limit(grants) {
        transaction.commit().await?;
        return Ok(SharedDocuments { grants, ids: None });
    }

    shared.sort_unstable();
    shared.dedup();
    let trashed = checked_documents::trashed_documents(&mut transaction, &shared).await?;
    transaction.commit().await?;

    let ids = shared
        .into_iter()
        .filter(|id| !trashed.contains(id))
        .map(|id| id.to_string())
        .collect();
    Ok(SharedDocuments {
        grants,
        ids: Some(ids),
    })
}

async fn documents_by_planner_choice(
    connection: &mut PgConnection,
    user_id: &str,
    source_ids: &[String],
    exclude_owned: bool,
) -> sqlx::Result<Vec<String>> {
    sqlx::query_scalar!(
        r#"
        SELECT d.id
        FROM "Document" d
        WHERE d.id IN (
                SELECT ea.entity_id::text
                FROM entity_access ea
                WHERE ea.source_id = ANY($2)
                    AND ea.entity_type = 'document'
            )
            AND d."deletedAt" IS NULL
            AND (NOT $3 OR d.owner != $1)
        "#,
        user_id,
        source_ids,
        exclude_owned
    )
    .persistent(false)
    .fetch_all(connection)
    .await
}

async fn accessible_chats(
    db: &Pool<Postgres>,
    user_id: &str,
    source_ids: &[String],
    exclude_owned: bool,
) -> sqlx::Result<Vec<UserAccessibleItem>> {
    let ids = sqlx::query_scalar!(
        r#"
        SELECT c.id
        FROM "Chat" c
        WHERE c.id IN (
                SELECT ea.entity_id::text
                FROM entity_access ea
                WHERE ea.source_id = ANY($2)
                    AND ea.entity_type = 'chat'
            )
            AND c."deletedAt" IS NULL
            AND (NOT $3 OR c."userId" != $1)
        "#,
        user_id,
        source_ids,
        exclude_owned
    )
    .persistent(false)
    .fetch_all(db)
    .await?;

    Ok(to_items(ids, "chat"))
}

async fn accessible_projects(
    db: &Pool<Postgres>,
    user_id: &str,
    source_ids: &[String],
    exclude_owned: bool,
) -> sqlx::Result<Vec<UserAccessibleItem>> {
    let ids = sqlx::query_scalar!(
        r#"
        SELECT p.id
        FROM "Project" p
        WHERE p.id IN (
                SELECT ea.entity_id::text
                FROM entity_access ea
                WHERE ea.source_id = ANY($2)
                    AND ea.entity_type = 'project'
            )
            AND p."deletedAt" IS NULL
            AND (NOT $3 OR p."userId" != $1)
        "#,
        user_id,
        source_ids,
        exclude_owned
    )
    .persistent(false)
    .fetch_all(db)
    .await?;

    Ok(to_items(ids, "project"))
}

#[cfg(test)]
mod test;

#[cfg(test)]
mod tests {
    use super::*;
    use macro_db_migrator::MACRO_DB_MIGRATIONS;
    use std::collections::HashSet;

    // testing correct items get returned for items that user has explicit permission for
    #[sqlx::test(
        migrator = "MACRO_DB_MIGRATIONS",
        fixtures(path = "../../fixtures", scripts("get_user_accessible_items_explicit"))
    )]
    async fn test_accessible_items_explicit(pool: Pool<Postgres>) -> anyhow::Result<()> {
        let user_id = "user-1";

        // --- Core Function: include_owned ---
        {
            let items = get_user_accessible_items(&pool, user_id, None, OwnItems::Included).await?;
            let item_ids: HashSet<String> = items.into_iter().map(|item| item.item_id).collect();
            let expected_ids: HashSet<String> = [
                "a0000000-0000-0000-0000-0000000e0001",
                "a0000000-0000-0000-0000-0000000e0002",
                "a0000000-0000-0000-0000-0000000e0003",
                "a0000000-0000-0000-0000-0000000e0004",
                "a0000000-0000-0000-0000-0000000e0005",
                "a0000000-0000-0000-0000-0000000e0006",
            ]
            .into_iter()
            .map(String::from)
            .collect();
            assert_eq!(
                item_ids, expected_ids,
                "Core function (include owned) failed"
            );
        }

        // --- Core Function: exclude_owned ---
        {
            let items = get_user_accessible_items(&pool, user_id, None, OwnItems::Excluded).await?;
            let item_ids: HashSet<String> = items.into_iter().map(|item| item.item_id).collect();
            let expected_ids: HashSet<String> = [
                "a0000000-0000-0000-0000-0000000e0004",
                "a0000000-0000-0000-0000-0000000e0005",
                "a0000000-0000-0000-0000-0000000e0006",
            ]
            .into_iter()
            .map(String::from)
            .collect();
            assert_eq!(
                item_ids, expected_ids,
                "Core function (exclude owned) failed"
            );
        }

        // --- Documents Wrapper: include_owned ---
        {
            let items = get_user_accessible_items(
                &pool,
                user_id,
                Some("document".to_string()),
                OwnItems::Included,
            )
            .await?;
            let id_set: HashSet<String> = items.into_iter().map(|item| item.item_id).collect();
            let expected_ids: HashSet<String> = [
                "a0000000-0000-0000-0000-0000000e0003",
                "a0000000-0000-0000-0000-0000000e0006",
            ]
            .into_iter()
            .map(String::from)
            .collect();
            assert_eq!(
                id_set, expected_ids,
                "Documents wrapper (include owned) failed"
            );
        }

        // --- Documents Wrapper: exclude_owned ---
        {
            let items = get_user_accessible_items(
                &pool,
                user_id,
                Some("document".to_string()),
                OwnItems::Excluded,
            )
            .await?;
            let ids: Vec<String> = items.into_iter().map(|item| item.item_id).collect();
            assert_eq!(
                ids,
                vec!["a0000000-0000-0000-0000-0000000e0006"],
                "Documents wrapper (exclude owned) failed"
            );
        }

        // --- Chats Wrapper: include_owned ---
        {
            let items = get_user_accessible_items(
                &pool,
                user_id,
                Some("chat".to_string()),
                OwnItems::Included,
            )
            .await?;
            let id_set: HashSet<String> = items.into_iter().map(|item| item.item_id).collect();
            let expected_ids: HashSet<String> = [
                "a0000000-0000-0000-0000-0000000e0002",
                "a0000000-0000-0000-0000-0000000e0005",
            ]
            .into_iter()
            .map(String::from)
            .collect();
            assert_eq!(id_set, expected_ids, "Chats wrapper (include owned) failed");
        }

        // --- Chats Wrapper: exclude_owned ---
        {
            let items = get_user_accessible_items(
                &pool,
                user_id,
                Some("chat".to_string()),
                OwnItems::Excluded,
            )
            .await?;
            let ids: Vec<String> = items.into_iter().map(|item| item.item_id).collect();
            assert_eq!(
                ids,
                vec!["a0000000-0000-0000-0000-0000000e0005"],
                "Chats wrapper (exclude owned) failed"
            );
        }

        // --- Projects Wrapper: include_owned ---
        {
            let items = get_user_accessible_items(
                &pool,
                user_id,
                Some("project".to_string()),
                OwnItems::Included,
            )
            .await?;
            let id_set: HashSet<String> = items.into_iter().map(|item| item.item_id).collect();
            let expected_ids: HashSet<String> = [
                "a0000000-0000-0000-0000-0000000e0001",
                "a0000000-0000-0000-0000-0000000e0004",
            ]
            .into_iter()
            .map(String::from)
            .collect();
            assert_eq!(
                id_set, expected_ids,
                "Projects wrapper (include owned) failed"
            );
        }

        // --- Projects Wrapper: exclude_owned ---
        {
            let items = get_user_accessible_items(
                &pool,
                user_id,
                Some("project".to_string()),
                OwnItems::Excluded,
            )
            .await?;
            let ids: Vec<String> = items.into_iter().map(|item| item.item_id).collect();
            assert_eq!(
                ids,
                vec!["a0000000-0000-0000-0000-0000000e0004"],
                "Projects wrapper (exclude owned) failed"
            );
        }

        Ok(())
    }
    #[sqlx::test(
        migrator = "MACRO_DB_MIGRATIONS",
        fixtures(path = "../../fixtures", scripts("get_user_accessible_items_implicit"))
    )]
    async fn test_accessible_items_hierarchical(pool: Pool<Postgres>) -> anyhow::Result<()> {
        let user_id = "user-1"; // This user has implicit access to items owned by user-2

        // --- Core Function: include_owned ---
        // Since user-1 owns nothing, this should return all 4 accessible items.
        {
            let items = get_user_accessible_items(&pool, user_id, None, OwnItems::Included).await?;
            let item_ids: HashSet<String> = items.into_iter().map(|item| item.item_id).collect();
            let expected_ids: HashSet<String> = [
                "b0000000-0000-0000-0000-0000000e0001",
                "b0000000-0000-0000-0000-0000000e0002",
                "b0000000-0000-0000-0000-0000000e0003",
                "b0000000-0000-0000-0000-0000000e0004",
            ]
            .into_iter()
            .map(String::from)
            .collect();
            assert_eq!(
                item_ids, expected_ids,
                "Core function (include owned) failed on hierarchical permissions"
            );
        }

        // --- Core Function: exclude_owned ---
        // Since user-1 owns nothing, excluding their items should have no effect.
        {
            let items = get_user_accessible_items(&pool, user_id, None, OwnItems::Excluded).await?;
            let item_ids: HashSet<String> = items.into_iter().map(|item| item.item_id).collect();
            let expected_ids: HashSet<String> = [
                "b0000000-0000-0000-0000-0000000e0001",
                "b0000000-0000-0000-0000-0000000e0002",
                "b0000000-0000-0000-0000-0000000e0003",
                "b0000000-0000-0000-0000-0000000e0004",
            ]
            .into_iter()
            .map(String::from)
            .collect();
            assert_eq!(
                item_ids, expected_ids,
                "Core function (exclude owned) should not change the result when the user owns nothing"
            );
        }

        // --- Documents Wrapper: include_owned ---
        {
            let items = get_user_accessible_items(
                &pool,
                user_id,
                Some("document".to_string()),
                OwnItems::Included,
            )
            .await?;
            let ids: Vec<String> = items.into_iter().map(|item| item.item_id).collect();
            assert_eq!(
                ids,
                vec!["b0000000-0000-0000-0000-0000000e0004"],
                "Documents wrapper (include owned) failed on hierarchical"
            );
        }

        // --- Documents Wrapper: exclude_owned ---
        {
            let items = get_user_accessible_items(
                &pool,
                user_id,
                Some("document".to_string()),
                OwnItems::Excluded,
            )
            .await?;
            let ids: Vec<String> = items.into_iter().map(|item| item.item_id).collect();
            assert_eq!(
                ids,
                vec!["b0000000-0000-0000-0000-0000000e0004"],
                "Documents wrapper (exclude owned) failed on hierarchical"
            );
        }

        // --- Chats Wrapper: include_owned ---
        {
            let items = get_user_accessible_items(
                &pool,
                user_id,
                Some("chat".to_string()),
                OwnItems::Included,
            )
            .await?;
            let ids: Vec<String> = items.into_iter().map(|item| item.item_id).collect();
            assert_eq!(
                ids,
                vec!["b0000000-0000-0000-0000-0000000e0003"],
                "Chats wrapper (include owned) failed on hierarchical"
            );
        }

        // --- Chats Wrapper: exclude_owned ---
        {
            let items = get_user_accessible_items(
                &pool,
                user_id,
                Some("chat".to_string()),
                OwnItems::Excluded,
            )
            .await?;
            let ids: Vec<String> = items.into_iter().map(|item| item.item_id).collect();
            assert_eq!(
                ids,
                vec!["b0000000-0000-0000-0000-0000000e0003"],
                "Chats wrapper (exclude owned) failed on hierarchical"
            );
        }

        // --- Projects Wrapper: include_owned ---
        {
            let items = get_user_accessible_items(
                &pool,
                user_id,
                Some("project".to_string()),
                OwnItems::Included,
            )
            .await?;
            let id_set: HashSet<String> = items.into_iter().map(|item| item.item_id).collect();
            let expected_ids: HashSet<String> = [
                "b0000000-0000-0000-0000-0000000e0001",
                "b0000000-0000-0000-0000-0000000e0002",
            ]
            .into_iter()
            .map(String::from)
            .collect();
            assert_eq!(
                id_set, expected_ids,
                "Projects wrapper (include owned) failed on hierarchical"
            );
        }

        // --- Projects Wrapper: exclude_owned ---
        {
            let items = get_user_accessible_items(
                &pool,
                user_id,
                Some("project".to_string()),
                OwnItems::Excluded,
            )
            .await?;
            let id_set: HashSet<String> = items.into_iter().map(|item| item.item_id).collect();
            let expected_ids: HashSet<String> = [
                "b0000000-0000-0000-0000-0000000e0001",
                "b0000000-0000-0000-0000-0000000e0002",
            ]
            .into_iter()
            .map(String::from)
            .collect();
            assert_eq!(
                id_set, expected_ids,
                "Projects wrapper (exclude owned) failed on hierarchical"
            );
        }

        Ok(())
    }

    #[sqlx::test(
        migrator = "MACRO_DB_MIGRATIONS",
        fixtures(path = "../../fixtures", scripts("get_user_accessible_items_nested"))
    )]
    async fn test_accessible_items_deep_hierarchy(pool: Pool<Postgres>) -> anyhow::Result<()> {
        let user_id = "user-1"; // This user has implicit access via the top-level project

        // --- Core Function: include_owned ---
        // Should discover all 5 items in the hierarchy (3 projects, 1 chat, 1 document).
        {
            let items = get_user_accessible_items(&pool, user_id, None, OwnItems::Included).await?;
            let item_ids: HashSet<String> = items.into_iter().map(|item| item.item_id).collect();
            let expected_ids: HashSet<String> = [
                "c0000000-0000-0000-0000-0000000e0001",
                "c0000000-0000-0000-0000-0000000e0002",
                "c0000000-0000-0000-0000-0000000e0003",
                "c0000000-0000-0000-0000-0000000e0004",
                "c0000000-0000-0000-0000-0000000e0005",
            ]
            .into_iter()
            .map(String::from)
            .collect();
            assert_eq!(
                item_ids, expected_ids,
                "Core function (include owned) failed on deep hierarchy"
            );
        }

        // --- Core Function: exclude_owned ---
        // Since user-1 owns none of the items, the result should be identical.
        {
            let items = get_user_accessible_items(&pool, user_id, None, OwnItems::Excluded).await?;
            let item_ids: HashSet<String> = items.into_iter().map(|item| item.item_id).collect();
            let expected_ids: HashSet<String> = [
                "c0000000-0000-0000-0000-0000000e0001",
                "c0000000-0000-0000-0000-0000000e0002",
                "c0000000-0000-0000-0000-0000000e0003",
                "c0000000-0000-0000-0000-0000000e0004",
                "c0000000-0000-0000-0000-0000000e0005",
            ]
            .into_iter()
            .map(String::from)
            .collect();
            assert_eq!(
                item_ids, expected_ids,
                "Core function (exclude owned) failed on deep hierarchy"
            );
        }

        // --- Documents Wrapper: include_owned ---
        {
            let items = get_user_accessible_items(
                &pool,
                user_id,
                Some("document".to_string()),
                OwnItems::Included,
            )
            .await?;
            let ids: Vec<String> = items.into_iter().map(|item| item.item_id).collect();
            assert_eq!(
                ids,
                vec!["c0000000-0000-0000-0000-0000000e0005"],
                "Documents wrapper (include owned) failed on deep hierarchy"
            );
        }

        // --- Documents Wrapper: exclude_owned ---
        {
            let items = get_user_accessible_items(
                &pool,
                user_id,
                Some("document".to_string()),
                OwnItems::Excluded,
            )
            .await?;
            let ids: Vec<String> = items.into_iter().map(|item| item.item_id).collect();
            assert_eq!(
                ids,
                vec!["c0000000-0000-0000-0000-0000000e0005"],
                "Documents wrapper (exclude owned) failed on deep hierarchy"
            );
        }

        // --- Chats Wrapper: include_owned ---
        {
            let items = get_user_accessible_items(
                &pool,
                user_id,
                Some("chat".to_string()),
                OwnItems::Included,
            )
            .await?;
            let ids: Vec<String> = items.into_iter().map(|item| item.item_id).collect();
            assert_eq!(
                ids,
                vec!["c0000000-0000-0000-0000-0000000e0004"],
                "Chats wrapper (include owned) failed on deep hierarchy"
            );
        }

        // --- Chats Wrapper: exclude_owned ---
        {
            let items = get_user_accessible_items(
                &pool,
                user_id,
                Some("chat".to_string()),
                OwnItems::Excluded,
            )
            .await?;
            let ids: Vec<String> = items.into_iter().map(|item| item.item_id).collect();
            assert_eq!(
                ids,
                vec!["c0000000-0000-0000-0000-0000000e0004"],
                "Chats wrapper (exclude owned) failed on deep hierarchy"
            );
        }

        // --- Projects Wrapper: include_owned ---
        {
            let items = get_user_accessible_items(
                &pool,
                user_id,
                Some("project".to_string()),
                OwnItems::Included,
            )
            .await?;
            let id_set: HashSet<String> = items.into_iter().map(|item| item.item_id).collect();
            let expected_ids: HashSet<String> = [
                "c0000000-0000-0000-0000-0000000e0001",
                "c0000000-0000-0000-0000-0000000e0002",
                "c0000000-0000-0000-0000-0000000e0003",
            ]
            .into_iter()
            .map(String::from)
            .collect();
            assert_eq!(
                id_set, expected_ids,
                "Projects wrapper (include owned) failed on deep hierarchy"
            );
        }

        // --- Projects Wrapper: exclude_owned ---
        {
            let items = get_user_accessible_items(
                &pool,
                user_id,
                Some("project".to_string()),
                OwnItems::Excluded,
            )
            .await?;
            let id_set: HashSet<String> = items.into_iter().map(|item| item.item_id).collect();
            let expected_ids: HashSet<String> = [
                "c0000000-0000-0000-0000-0000000e0001",
                "c0000000-0000-0000-0000-0000000e0002",
                "c0000000-0000-0000-0000-0000000e0003",
            ]
            .into_iter()
            .map(String::from)
            .collect();
            assert_eq!(
                id_set, expected_ids,
                "Projects wrapper (exclude owned) failed on deep hierarchy"
            );
        }

        Ok(())
    }

    // ensure a user doesn't get access to items they shouldn't.
    #[sqlx::test(
        migrator = "MACRO_DB_MIGRATIONS",
        fixtures(
            path = "../../fixtures",
            scripts("get_user_accessible_items_unaccessible")
        )
    )]
    async fn test_accessible_items_isolation(pool: Pool<Postgres>) -> anyhow::Result<()> {
        let user_id = "user-3"; // This user has no permissions to any items in the fixture.

        // --- Core Function: include_owned ---
        {
            let items = get_user_accessible_items(&pool, user_id, None, OwnItems::Included).await?;
            assert!(
                items.is_empty(),
                "Core (include owned) should return no items for an isolated user"
            );
        }

        // --- Core Function: exclude_owned ---
        {
            let items = get_user_accessible_items(&pool, user_id, None, OwnItems::Excluded).await?;
            assert!(
                items.is_empty(),
                "Core (exclude owned) should return no items for an isolated user"
            );
        }

        // --- Documents Wrapper: include_owned ---
        {
            let items = get_user_accessible_items(
                &pool,
                user_id,
                Some("document".to_string()),
                OwnItems::Included,
            )
            .await?;
            assert!(
                items.is_empty(),
                "Documents (include owned) should be empty for an isolated user"
            );
        }

        // --- Documents Wrapper: exclude_owned ---
        {
            let items = get_user_accessible_items(
                &pool,
                user_id,
                Some("document".to_string()),
                OwnItems::Excluded,
            )
            .await?;
            assert!(
                items.is_empty(),
                "Documents (exclude owned) should be empty for an isolated user"
            );
        }

        // --- Chats Wrapper: include_owned ---
        {
            let items = get_user_accessible_items(
                &pool,
                user_id,
                Some("chat".to_string()),
                OwnItems::Included,
            )
            .await?;
            assert!(
                items.is_empty(),
                "Chats (include owned) should be empty for an isolated user"
            );
        }

        // --- Chats Wrapper: exclude_owned ---
        {
            let items = get_user_accessible_items(
                &pool,
                user_id,
                Some("chat".to_string()),
                OwnItems::Excluded,
            )
            .await?;
            assert!(
                items.is_empty(),
                "Chats (exclude owned) should be empty for an isolated user"
            );
        }

        // --- Projects Wrapper: include_owned ---
        {
            let items = get_user_accessible_items(
                &pool,
                user_id,
                Some("project".to_string()),
                OwnItems::Included,
            )
            .await?;
            assert!(
                items.is_empty(),
                "Projects (include owned) should be empty for an isolated user"
            );
        }

        // --- Projects Wrapper: exclude_owned ---
        {
            let items = get_user_accessible_items(
                &pool,
                user_id,
                Some("project".to_string()),
                OwnItems::Excluded,
            )
            .await?;
            assert!(
                items.is_empty(),
                "Projects (exclude owned) should be empty for an isolated user"
            );
        }

        Ok(())
    }
}
