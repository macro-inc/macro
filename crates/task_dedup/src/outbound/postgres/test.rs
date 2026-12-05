use std::sync::Arc;

use embedding::embedding_provider::openai::DIMS;
use embedding::{
    Content, Embeddable, EmbeddingModel, LabeledEmbedding, RerankModel, Reranked, SearchResults,
};
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use sqlx::PgPool;

use super::*;
use crate::EmbeddingMarkdown;
use crate::domain::models::NewTask;
use crate::domain::ports::TaskDedupNotifier;
use crate::domain::service::{TaskDedupConfig, TaskDedupService};
use crate::outbound::judge::LocalDuplicateJudge;

const OWNER: &str = "macro|user@user.com";
const TEAM_ID: Uuid = uuid::uuid!("a0000000-0000-0000-0000-000000000001");
const TASK_ONE: &str = "d1000000-0000-0000-0000-000000000001";
const TASK_TWO: &str = "d1000000-0000-0000-0000-000000000002";
const TASK_THREE: &str = "d1000000-0000-0000-0000-000000000003";

type TestService = TaskDedupService<DIMS, LocalEmbedder, PgTaskVectorDb, NoOpReranker>;

/// Test-only reranker that preserves the upstream vector-similarity ordering,
/// carrying each candidate's best vector score through unchanged, so these
/// tests exercise the store rather than a reranking model.
#[derive(Clone, Copy)]
struct NoOpReranker;

impl<const D: usize> RerankModel<D> for NoOpReranker {
    async fn rerank<'a, T: Send>(
        &self,
        _query: Content<'a>,
        candidates: Vec<SearchResults<T, D>>,
    ) -> anyhow::Result<Vec<Reranked<T>>> {
        Ok(candidates
            .into_iter()
            .map(|result| {
                let score = result
                    .matches
                    .iter()
                    .map(|matched| matched.score)
                    .fold(f32::NEG_INFINITY, f32::max);
                Reranked {
                    item: result.metadata,
                    score,
                }
            })
            .collect())
    }
}

struct NoopNotifier;

#[async_trait::async_trait]
impl TaskDedupNotifier for NoopNotifier {
    async fn notify_matches_updated(&self, _document_id: &str) -> anyhow::Result<()> {
        Ok(())
    }
}

/// Deterministic, offline embedder so duplicate-detection logic can be exercised
/// without calling OpenAI. Each field is embedded independently with
/// [`local_embedding`].
struct LocalEmbedder;

impl EmbeddingModel<DIMS> for LocalEmbedder {
    async fn embed(
        &self,
        content: &(dyn Embeddable + Sync),
    ) -> anyhow::Result<Vec<LabeledEmbedding<'static, DIMS>>> {
        Ok(content
            .embedding_content()
            .into_iter()
            .map(|(search_key, text)| LabeledEmbedding {
                search_key,
                embedding: local_embedding(text.as_ref()),
                content: Content::Owned(text.into_owned()),
            })
            .collect())
    }
}

/// Deterministic local embedding used only by tests. Hashes each token into a
/// fixed bucket so semantically identical inputs produce identical vectors,
/// which is enough for the pgvector similarity tests.
fn local_embedding(text: &str) -> [f32; DIMS] {
    let mut vector = [0.0_f32; DIMS];
    for token in text
        .split(|ch: char| !ch.is_alphanumeric())
        .map(str::to_lowercase)
        .filter(|token| token.len() > 2)
    {
        let mut hash = 1469598103934665603_u64;
        for byte in token.as_bytes() {
            hash ^= u64::from(*byte);
            hash = hash.wrapping_mul(1099511628211);
        }
        let idx = (hash as usize) % DIMS;
        let sign = if hash & 1 == 0 { 1.0 } else { -1.0 };
        vector[idx] += sign;
    }

    let norm = vector
        .iter()
        .map(|value| value * value)
        .sum::<f32>()
        .sqrt()
        .max(1.0);
    for value in &mut vector {
        *value /= norm;
    }
    vector
}

fn service(pool: PgPool) -> TestService {
    TaskDedupService::new(
        LocalEmbedder,
        PgTaskVectorDb::new(pool.clone()),
        NoOpReranker,
        Arc::new(LocalDuplicateJudge::new()),
        Arc::new(NoopNotifier),
        Arc::new(PgTaskMatchRepo::new(pool)),
    )
}

async fn insert_task(pool: &PgPool, id: &str, name: &str, owner: &str) {
    sqlx::query!(
        r#"
        INSERT INTO "Document" (id, name, "fileType", owner)
        VALUES ($1, $2, 'md', $3)
        "#,
        id,
        name,
        owner,
    )
    .execute(pool)
    .await
    .unwrap();

    sqlx::query!(
        r#"
        INSERT INTO document_sub_type (document_id, sub_type)
        VALUES ($1, 'task')
        "#,
        id,
    )
    .execute(pool)
    .await
    .unwrap();
}

async fn insert_team_task(pool: &PgPool, document_id: &str, task_num: i32) {
    sqlx::query!(
        r#"
        INSERT INTO team_task (team_id, document_id, task_num)
        VALUES ($1, $2, $3)
        "#,
        TEAM_ID,
        document_id,
        task_num,
    )
    .execute(pool)
    .await
    .unwrap();
}

/// Seeds the two per-field embeddings (`title`, `body`) a task would have after
/// the live pipeline embedded it.
async fn insert_task_embedding(pool: &PgPool, document_id: &str, title: &str, body: &str) {
    for (search_key, text) in [("title", title), ("body", body)] {
        let embedding = vector_sql_literal(&local_embedding(text));
        sqlx::query!(
            r#"
            INSERT INTO task_duplicate_embedding (document_id, search_key, content, embedding)
            VALUES ($1, $2, $3, $4::text::vector)
            "#,
            document_id,
            search_key,
            text,
            embedding,
        )
        .execute(pool)
        .await
        .unwrap();
    }
}

/// Sets a task's Status system property the way the properties service stores
/// it: a single-element SelectOption array holding the option id.
async fn set_task_status(pool: &PgPool, document_id: &str, status: StatusOption) {
    sqlx::query!(
        r#"
        INSERT INTO entity_properties (id, entity_id, entity_type, property_definition_id, values)
        VALUES (
            $1,
            $2,
            'TASK',
            $3,
            jsonb_build_object('type', 'SelectOption', 'value', jsonb_build_array($4::text))
        )
        "#,
        Uuid::new_v4(),
        document_id,
        SystemPropertyKey::STATUS_UUID,
        status.uuid().to_string(),
    )
    .execute(pool)
    .await
    .unwrap();
}

async fn insert_match(pool: &PgPool, task_id: &str, duplicate_task_id: &str) -> Uuid {
    let id = Uuid::new_v4();
    let (task_id, duplicate_task_id) =
        crate::domain::service::ordered_pair(task_id, duplicate_task_id);
    sqlx::query!(
        r#"
        INSERT INTO task_duplicate_match (
            id,
            task_id,
            duplicate_task_id,
            status,
            vector_score,
            judge_model,
            judge_reason
        )
        VALUES ($1, $2, $3, 'active', 0.95, 'test', 'same implementation work')
        "#,
        id,
        task_id,
        duplicate_task_id,
    )
    .execute(pool)
    .await
    .unwrap();
    id
}

async fn setup_tasks(pool: &PgPool) {
    insert_task(pool, TASK_ONE, "Add duplicate task detection", OWNER).await;
    insert_task(pool, TASK_TWO, "Detect duplicate tasks", OWNER).await;
    insert_task(pool, TASK_THREE, "Fix unrelated billing copy", OWNER).await;
    insert_team_task(pool, TASK_ONE, 1).await;
    insert_team_task(pool, TASK_TWO, 2).await;
    insert_team_task(pool, TASK_THREE, 3).await;
}

const DETECTION_TITLE: &str = "Add duplicate task detection";
const DETECTION_BODY: &str =
    "Use pgvector embeddings to find duplicate task descriptions and show a duplicates pill.";

fn detection_task(document_id: &str) -> NewTask {
    NewTask {
        document_id: document_id.to_string(),
        owner: OWNER.to_string(),
        team_id: Some(TEAM_ID),
        title: DETECTION_TITLE.to_string(),
        markdown: EmbeddingMarkdown::from_client_trusted(DETECTION_BODY.to_string()),
    }
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../documents/fixtures",
        scripts("documents_test_data")
    )
)]
async fn upsert_embeddings_inserts_and_updates(pool: PgPool) {
    setup_tasks(&pool).await;
    let vector_db = PgTaskVectorDb::new(pool.clone());

    // Insert a task's two fields.
    vector_db
        .upsert_embeddings(
            TASK_ONE.to_string(),
            vec![
                LabeledEmbedding {
                    search_key: "title",
                    content: Content::Owned("first title".to_string()),
                    embedding: local_embedding("first title"),
                },
                LabeledEmbedding {
                    search_key: "body",
                    content: Content::Owned("first body".to_string()),
                    embedding: local_embedding("first body"),
                },
            ],
        )
        .await
        .unwrap();

    let count = sqlx::query_scalar!(
        r#"SELECT COUNT(*) AS "count!" FROM task_duplicate_embedding WHERE document_id = $1"#,
        TASK_ONE,
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(count, 2);

    // Re-upsert the title field with new content: updates in place per
    // (document_id, search_key), no duplicate row.
    vector_db
        .upsert_embeddings(
            TASK_ONE.to_string(),
            vec![LabeledEmbedding {
                search_key: "title",
                content: Content::Owned("first title updated".to_string()),
                embedding: local_embedding("first title updated"),
            }],
        )
        .await
        .unwrap();

    let count = sqlx::query_scalar!(
        r#"SELECT COUNT(*) AS "count!" FROM task_duplicate_embedding WHERE document_id = $1"#,
        TASK_ONE,
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(count, 2);

    let content = sqlx::query_scalar!(
        r#"SELECT content FROM task_duplicate_embedding WHERE document_id = $1 AND search_key = 'title'"#,
        TASK_ONE,
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(content, "first title updated");
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../documents/fixtures",
        scripts("documents_test_data")
    )
)]
async fn cross_field_match_query_title_to_stored_body(pool: PgPool) {
    setup_tasks(&pool).await;
    // TASK_TWO's BODY shares tokens only with the QUERY's TITLE. No same-key
    // overlap exists, so this only surfaces if the cross-product is OR'd.
    insert_task_embedding(
        &pool,
        TASK_TWO,
        "alpha bravo charlie delta",
        "echo foxtrot golf hotel",
    )
    .await;

    let service = service(pool.clone());
    let results = service
        .similarity_search(
            OWNER,
            Some(TEAM_ID),
            // query title == TASK_TWO body
            "echo foxtrot golf hotel",
            // query body matches nothing
            &EmbeddingMarkdown::from_client_trusted("india juliet kilo lima".to_string()),
        )
        .await
        .unwrap();

    assert_eq!(
        results
            .iter()
            .map(|r| r.task_id.as_str())
            .collect::<Vec<_>>(),
        vec![TASK_TWO],
        "query-title vs stored-body should be an OR hit"
    );
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../documents/fixtures",
        scripts("documents_test_data")
    )
)]
async fn lists_active_duplicates_for_either_side_of_pair(pool: PgPool) {
    setup_tasks(&pool).await;
    let match_id = insert_match(&pool, TASK_TWO, TASK_ONE).await;
    let service = service(pool.clone());

    let duplicates = service.active_duplicates(TASK_ONE).await.unwrap();
    assert_eq!(duplicates.len(), 1);
    assert_eq!(duplicates[0].id, match_id);
    assert_eq!(duplicates[0].task_id, TASK_TWO);
    assert_eq!(duplicates[0].task_name, "Detect duplicate tasks");
    assert_eq!(
        duplicates[0].judge_reason.as_deref(),
        Some("same implementation work")
    );

    let duplicates = service.active_duplicates(TASK_TWO).await.unwrap();
    assert_eq!(duplicates.len(), 1);
    assert_eq!(duplicates[0].task_id, TASK_ONE);
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../documents/fixtures",
        scripts("documents_test_data")
    )
)]
async fn dismissed_matches_are_hidden(pool: PgPool) {
    setup_tasks(&pool).await;
    let match_id = insert_match(&pool, TASK_ONE, TASK_TWO).await;
    let service = service(pool.clone());

    service
        .dismiss_matches(TASK_ONE, &[match_id], OWNER)
        .await
        .unwrap();

    let duplicates = service.active_duplicates(TASK_ONE).await.unwrap();
    assert!(duplicates.is_empty());
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../documents/fixtures",
        scripts("documents_test_data")
    )
)]
async fn deleted_duplicate_tasks_are_hidden(pool: PgPool) {
    setup_tasks(&pool).await;
    insert_match(&pool, TASK_ONE, TASK_TWO).await;
    let service = service(pool.clone());

    sqlx::query!(
        r#"
        UPDATE "Document"
        SET "deletedAt" = NOW()
        WHERE id = $1
        "#,
        TASK_TWO,
    )
    .execute(&pool)
    .await
    .unwrap();

    let duplicates = service.active_duplicates(TASK_ONE).await.unwrap();
    assert!(duplicates.is_empty());
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../documents/fixtures",
        scripts("documents_test_data")
    )
)]
async fn closed_duplicate_tasks_are_hidden(pool: PgPool) {
    setup_tasks(&pool).await;
    insert_match(&pool, TASK_ONE, TASK_TWO).await;
    insert_match(&pool, TASK_ONE, TASK_THREE).await;
    set_task_status(&pool, TASK_TWO, StatusOption::Completed).await;
    set_task_status(&pool, TASK_THREE, StatusOption::Canceled).await;

    let service = service(pool.clone());
    let duplicates = service.active_duplicates(TASK_ONE).await.unwrap();
    assert!(
        duplicates.is_empty(),
        "completed/canceled tasks should not be listed as duplicates"
    );
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../documents/fixtures",
        scripts("documents_test_data")
    )
)]
async fn open_duplicate_tasks_stay_visible(pool: PgPool) {
    setup_tasks(&pool).await;
    insert_match(&pool, TASK_ONE, TASK_TWO).await;
    set_task_status(&pool, TASK_TWO, StatusOption::InProgress).await;

    let service = service(pool.clone());
    let duplicates = service.active_duplicates(TASK_ONE).await.unwrap();
    assert_eq!(duplicates.len(), 1);
    assert_eq!(duplicates[0].task_id, TASK_TWO);
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../documents/fixtures",
        scripts("documents_test_data")
    )
)]
async fn similarity_search_excludes_closed_tasks(pool: PgPool) {
    setup_tasks(&pool).await;
    // Both tasks carry the identical searched-for text; only status differs.
    insert_task_embedding(&pool, TASK_ONE, DETECTION_TITLE, DETECTION_BODY).await;
    insert_task_embedding(&pool, TASK_TWO, DETECTION_TITLE, DETECTION_BODY).await;
    set_task_status(&pool, TASK_ONE, StatusOption::Completed).await;
    set_task_status(&pool, TASK_TWO, StatusOption::InProgress).await;

    let service = service(pool.clone());
    let results = service
        .similarity_search(
            OWNER,
            Some(TEAM_ID),
            DETECTION_TITLE,
            &EmbeddingMarkdown::from_client_trusted(DETECTION_BODY.to_string()),
        )
        .await
        .unwrap();

    assert_eq!(
        results
            .iter()
            .map(|r| r.task_id.as_str())
            .collect::<Vec<_>>(),
        vec![TASK_TWO],
        "the completed task should be excluded from similarity candidates"
    );
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../documents/fixtures",
        scripts("documents_test_data")
    )
)]
async fn detection_skips_closed_tasks(pool: PgPool) {
    setup_tasks(&pool).await;
    insert_task_embedding(&pool, TASK_TWO, DETECTION_TITLE, DETECTION_BODY).await;
    set_task_status(&pool, TASK_TWO, StatusOption::Canceled).await;

    let service = service(pool.clone());
    service
        .detect_new_task(detection_task(TASK_ONE))
        .await
        .unwrap();

    let duplicates = service.active_duplicates(TASK_ONE).await.unwrap();
    assert!(
        duplicates.is_empty(),
        "a canceled task should not be matched as a duplicate of a new task"
    );
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../documents/fixtures",
        scripts("documents_test_data")
    )
)]
async fn detection_inserts_match_for_similar_existing_task(pool: PgPool) {
    setup_tasks(&pool).await;
    insert_task_embedding(&pool, TASK_TWO, DETECTION_TITLE, DETECTION_BODY).await;

    let service = service(pool.clone());
    service
        .detect_new_task(detection_task(TASK_ONE))
        .await
        .unwrap();

    let duplicates = service.active_duplicates(TASK_ONE).await.unwrap();
    assert_eq!(duplicates.len(), 1);
    assert_eq!(duplicates[0].task_id, TASK_TWO);
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../documents/fixtures",
        scripts("documents_test_data")
    )
)]
async fn detection_closes_existing_duplicate_component(pool: PgPool) {
    setup_tasks(&pool).await;
    insert_match(&pool, TASK_TWO, TASK_THREE).await;
    insert_task_embedding(&pool, TASK_TWO, DETECTION_TITLE, DETECTION_BODY).await;

    let service = service(pool.clone());
    service
        .detect_new_task(detection_task(TASK_ONE))
        .await
        .unwrap();

    let mut duplicate_ids = service
        .active_duplicates(TASK_ONE)
        .await
        .unwrap()
        .into_iter()
        .map(|duplicate| duplicate.task_id)
        .collect::<Vec<_>>();
    duplicate_ids.sort();

    assert_eq!(duplicate_ids, vec![TASK_TWO, TASK_THREE]);
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../documents/fixtures",
        scripts("documents_test_data")
    )
)]
async fn similarity_search_returns_similar_without_persisting(pool: PgPool) {
    setup_tasks(&pool).await;
    insert_task_embedding(&pool, TASK_TWO, DETECTION_TITLE, DETECTION_BODY).await;
    insert_task_embedding(
        &pool,
        TASK_THREE,
        "Fix unrelated billing copy",
        "Update subscription receipt text.",
    )
    .await;

    let service = service(pool.clone());
    let results = service
        .similarity_search(
            OWNER,
            Some(TEAM_ID),
            DETECTION_TITLE,
            &EmbeddingMarkdown::from_client_trusted(DETECTION_BODY.to_string()),
        )
        .await
        .unwrap();

    // Only the similar task is surfaced; the unrelated one is filtered out.
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].task_id, TASK_TWO);
    assert_eq!(results[0].task_name, "Detect duplicate tasks");

    // Nothing was persisted for the unsaved task: only the seeded embeddings
    // (two fields per seeded task) and no match rows at all.
    let embedding_count =
        sqlx::query_scalar!(r#"SELECT COUNT(*) AS "count!" FROM task_duplicate_embedding"#)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(embedding_count, 4);

    let match_count =
        sqlx::query_scalar!(r#"SELECT COUNT(*) AS "count!" FROM task_duplicate_match"#)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(match_count, 0);
}

/// Seeds `count` identical title-only tasks whose active matches form one
/// connected component (each task matched to its next five), like the
/// component a burst of identical creates left behind.
async fn seed_identical_component(pool: &PgPool, count: u128) -> Vec<String> {
    let ids = (1..=count)
        .map(|index| Uuid::from_u128(0xe000_0000_0000_0000_0000_0000_0000_0000 + index).to_string())
        .collect::<Vec<_>>();
    let embedding = vector_sql_literal(&local_embedding("burger"));
    sqlx::query!(
        r#"
        WITH docs AS (SELECT unnest($1::text[]) AS id)
        INSERT INTO "Document" (id, name, "fileType", owner)
        SELECT id, 'burger', 'md', $2 FROM docs
        "#,
        &ids,
        OWNER,
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        r#"
        INSERT INTO document_sub_type (document_id, sub_type)
        SELECT unnest($1::text[]), 'task'
        "#,
        &ids,
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        r#"
        INSERT INTO task_duplicate_embedding (document_id, search_key, content, embedding)
        SELECT unnest($1::text[]), 'title', 'burger', $2::text::vector
        "#,
        &ids,
        embedding,
    )
    .execute(pool)
    .await
    .unwrap();
    let mut lefts = Vec::new();
    let mut rights = Vec::new();
    for (index, id) in ids.iter().enumerate() {
        for other in ids.iter().skip(index + 1).take(5) {
            let (left, right) = crate::domain::service::ordered_pair(id, other);
            lefts.push(left.to_string());
            rights.push(right.to_string());
        }
    }
    let match_ids = lefts.iter().map(|_| Uuid::now_v7()).collect::<Vec<_>>();
    sqlx::query!(
        r#"
        INSERT INTO task_duplicate_match (id, task_id, duplicate_task_id, status, vector_score)
        SELECT id, l, r, 'active', 1.0
        FROM unnest($1::uuid[], $2::text[], $3::text[]) AS t(id, l, r)
        "#,
        &match_ids,
        &lefts,
        &rights,
    )
    .execute(pool)
    .await
    .unwrap();
    ids
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../documents/fixtures",
        scripts("documents_test_data")
    )
)]
async fn a_large_component_gets_a_bounded_number_of_match_writes(pool: PgPool) {
    let existing = seed_identical_component(&pool, 600).await;
    insert_task(&pool, TASK_ONE, "burger", OWNER).await;
    let matches_before =
        sqlx::query_scalar!(r#"SELECT COUNT(*) AS "count!" FROM task_duplicate_match"#)
            .fetch_one(&pool)
            .await
            .unwrap();

    let config = TaskDedupConfig::default();
    let detection = service(pool.clone())
        .detect(NewTask {
            title: "burger".to_string(),
            markdown: EmbeddingMarkdown::empty(),
            team_id: None,
            ..detection_task(TASK_ONE)
        })
        .await
        .unwrap();

    // The component read stopped at the cap instead of walking all 600 tasks,
    // so only the new task's judged duplicates were linked.
    let duplicate_limit = usize::try_from(config.duplicate_limit).unwrap();
    assert_eq!(detection.stats.component_size, config.component_cap() + 1);
    assert_eq!(
        detection.stats.identical_matches,
        config.max_judge_candidates
    );
    assert_eq!(detection.stats.judge_calls, 0);
    assert!(detection.stats.pairs_upserted <= duplicate_limit);
    let matches_after =
        sqlx::query_scalar!(r#"SELECT COUNT(*) AS "count!" FROM task_duplicate_match"#)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(
        usize::try_from(matches_after - matches_before).unwrap(),
        detection.stats.pairs_upserted
    );
    let duplicates = service(pool.clone())
        .active_duplicates(TASK_ONE)
        .await
        .unwrap();
    assert_eq!(duplicates.len(), detection.stats.pairs_upserted);
    assert!(
        duplicates
            .iter()
            .all(|duplicate| existing.contains(&duplicate.task_id))
    );
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../documents/fixtures",
        scripts("documents_test_data")
    )
)]
async fn component_walk_returns_at_most_its_limit(pool: PgPool) {
    let existing = seed_identical_component(&pool, 300).await;
    let repo = PgTaskMatchRepo::new(pool.clone());

    let capped = repo
        .active_duplicate_component(&existing[..1], 22)
        .await
        .unwrap();
    let whole = repo
        .active_duplicate_component(&existing[..1], 1000)
        .await
        .unwrap();

    assert_eq!(capped.len(), 22);
    assert_eq!(capped[0], existing[0]);
    assert_eq!(whole.len(), 300);
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../documents/fixtures",
        scripts("documents_test_data")
    )
)]
async fn upsert_matches_writes_a_batch_and_keeps_dismissed_pairs_dismissed(pool: PgPool) {
    setup_tasks(&pool).await;
    let dismissed = insert_match(&pool, TASK_ONE, TASK_THREE).await;
    sqlx::query!(
        "UPDATE task_duplicate_match SET status = 'dismissed' WHERE id = $1",
        dismissed
    )
    .execute(&pool)
    .await
    .unwrap();
    let repo = PgTaskMatchRepo::new(pool.clone());
    let upsert = |left: &str, right: &str| MatchUpsert {
        task_id: left.to_string(),
        duplicate_task_id: right.to_string(),
        vector_score: 0.9,
        judge_model: None,
        judge_reason: Some("duplicate graph closure: identical title and body".to_string()),
    };

    repo.upsert_matches(&[
        upsert(TASK_ONE, TASK_TWO),
        upsert(TASK_ONE, TASK_THREE),
        upsert(TASK_TWO, TASK_THREE),
    ])
    .await
    .unwrap();

    let rows = sqlx::query!(
        r#"
        SELECT task_id, duplicate_task_id, status, judge_model, judge_reason
        FROM task_duplicate_match
        ORDER BY task_id, duplicate_task_id
        "#
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    let statuses = rows
        .iter()
        .map(|row| {
            (
                row.task_id.as_str(),
                row.duplicate_task_id.as_str(),
                row.status.as_str(),
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(
        statuses,
        vec![
            (TASK_ONE, TASK_TWO, "active"),
            (TASK_ONE, TASK_THREE, "dismissed"),
            (TASK_TWO, TASK_THREE, "active"),
        ]
    );
    assert_eq!(rows[0].judge_model, None);
    assert_eq!(
        rows[0].judge_reason.as_deref(),
        Some("duplicate graph closure: identical title and body")
    );
}
