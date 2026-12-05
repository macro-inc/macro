mod events;
mod index;
mod initialization;
mod refresh;
use std::convert::Infallible;
use std::sync::{Arc, Mutex};

use chrono::{DateTime, Utc};
use entity_access::domain::models::{
    EntityAccessReceipt, EntityType, MemberTeamRole, ViewAccessLevel,
};
use filter_ast::Expr;
use foreign_entity::domain::{
    models::{
        CreateForeignEntity, ForeignEntity, ForeignEntityError, PatchForeignEntity, SourceId,
    },
    ports::{ForeignEntityListQuery, ForeignEntityService},
};
use item_filters::ast::{LiteralTree, github_pull_request::GithubPullRequestLiteral};
use macro_user_id::user_id::MacroUserIdStr;
use models_pagination::{Cursor, CursorVal, Query, SimpleSortMethod};
use uuid::Uuid;

use super::GithubPullRequestServiceImpl;
use crate::domain::{
    models::{
        EnrichedGithubPullRequest, GITHUB_PULL_REQUEST_FOREIGN_ENTITY_SOURCE,
        GithubPullRequestError, GithubPullRequestFacets, GithubPullRequestLabel,
        GithubPullRequestReviewDecision, GithubPullRequestRow, GithubPullRequestSortDirection,
        GithubPullRequestStatus, GithubPullRequestWrite, GithubRepositoryIdentity,
        PullRequestIndexOutcome, PullRequestIndexRecord, UpsertGithubPullRequest,
    },
    ports::{
        GithubPullRequestFacetRepository, GithubPullRequestFacetService,
        GithubPullRequestIndexRepository, GithubPullRequestIndexer, GithubPullRequestListing,
        GithubPullRequestListingRepository, GithubPullRequestRepository, GithubPullRequestService,
    },
};

const GITHUB_KEY: &str = "macro/app/pull/7";
const USER_ID: &str = "macro|user@example.com";
const TEAM_ID: &str = "aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa";

#[derive(Clone, Default)]
struct StubForeignEntityService {
    state: Arc<Mutex<StubState>>,
}

#[derive(Default)]
struct StubState {
    records: Vec<ForeignEntity>,
    creates: Vec<CreateForeignEntity>,
    patches: Vec<(Uuid, PatchForeignEntity)>,
    failing_patches: Vec<Uuid>,
}

impl StubForeignEntityService {
    fn with_records(records: Vec<ForeignEntity>) -> Self {
        let service = Self::default();
        service.state.lock().unwrap().records = records;
        service
    }

    fn records(&self) -> Vec<ForeignEntity> {
        self.state.lock().unwrap().records.clone()
    }

    fn creates(&self) -> Vec<CreateForeignEntity> {
        self.state.lock().unwrap().creates.clone()
    }

    fn patches(&self) -> Vec<(Uuid, PatchForeignEntity)> {
        self.state.lock().unwrap().patches.clone()
    }
}

impl ForeignEntityService for StubForeignEntityService {
    async fn get_foreign_entity(
        &self,
        receipt: EntityAccessReceipt<ViewAccessLevel>,
    ) -> Result<ForeignEntity, ForeignEntityError> {
        let id = Uuid::parse_str(&receipt.entity().entity_id).unwrap();
        self.get_foreign_entity_by_id(id).await
    }

    async fn get_foreign_entity_by_id(
        &self,
        id: Uuid,
    ) -> Result<ForeignEntity, ForeignEntityError> {
        self.records()
            .into_iter()
            .find(|record| record.id == id)
            .ok_or(ForeignEntityError::NotFound(id))
    }

    async fn get_foreign_entities_by_foreign_entity_id(
        &self,
        foreign_entity_id: &str,
        foreign_entity_source: Option<&str>,
    ) -> Result<Vec<ForeignEntity>, ForeignEntityError> {
        Ok(self
            .records()
            .into_iter()
            .filter(|record| {
                record.foreign_entity_id == foreign_entity_id
                    && foreign_entity_source
                        .is_none_or(|source| record.foreign_entity_source == source)
            })
            .collect())
    }

    async fn get_foreign_entities_for_user(
        &self,
        _requesting_user: Option<String>,
        _source_ids: Vec<SourceId>,
        _limit: u32,
        _query: ForeignEntityListQuery,
    ) -> Result<Vec<ForeignEntity>, ForeignEntityError> {
        unreachable!("pull request storage does not list records")
    }

    async fn create_foreign_entity(
        &self,
        create: CreateForeignEntity,
    ) -> Result<ForeignEntity, ForeignEntityError> {
        let now = Utc::now();
        let record = ForeignEntity {
            id: Uuid::new_v4(),
            foreign_entity_id: create.foreign_entity_id.clone(),
            foreign_entity_source: create.foreign_entity_source.clone(),
            metadata: create.metadata.clone(),
            stored_for_id: create.stored_for_id.clone(),
            stored_for_auth_entity: create.stored_for_auth_entity.clone(),
            created_at: now,
            updated_at: now,
        };
        let mut state = self.state.lock().unwrap();
        state.creates.push(create);
        state.records.push(record.clone());
        Ok(record)
    }

    async fn delete_foreign_entity(&self, _id: Uuid) -> Result<(), ForeignEntityError> {
        unreachable!("pull request storage does not delete records")
    }

    async fn patch_foreign_entity(
        &self,
        id: Uuid,
        patch: PatchForeignEntity,
    ) -> Result<ForeignEntity, ForeignEntityError> {
        let mut state = self.state.lock().unwrap();
        state.patches.push((id, patch.clone()));
        if state.failing_patches.contains(&id) {
            return Err(ForeignEntityError::NotFound(id));
        }
        let record = state
            .records
            .iter_mut()
            .find(|record| record.id == id)
            .ok_or(ForeignEntityError::NotFound(id))?;
        if let Some(foreign_entity_id) = patch.foreign_entity_id {
            record.foreign_entity_id = foreign_entity_id;
        }
        if let Some(metadata) = patch.metadata {
            record.metadata = metadata;
        }
        record.updated_at = Utc::now();
        Ok(record.clone())
    }
}

#[derive(Clone, Default)]
struct StubPullRequestRows {
    rows: Arc<Mutex<Vec<GithubPullRequestRow>>>,
    stored: Arc<Mutex<Vec<PullRequestIndexRecord>>>,
    index_read_failures: Arc<Mutex<Vec<String>>>,
    index_write_failures: Arc<Mutex<Vec<i64>>>,
    listing_calls: Arc<Mutex<Vec<ListingCall>>>,
    fail_listings: Arc<Mutex<bool>>,
    facet_requests: Arc<Mutex<Vec<Vec<SourceId>>>>,
    people_requests: Arc<Mutex<Vec<(Vec<String>, SourceId)>>>,
    stacks: Arc<
        Mutex<std::collections::BTreeMap<String, Option<crate::domain::models::CodeReviewStack>>>,
    >,
    stack_ids: Arc<Mutex<std::collections::BTreeMap<String, Uuid>>>,
    stack_changes: Arc<Mutex<std::collections::BTreeMap<String, Vec<Uuid>>>>,
    review_thread_changes: Arc<Mutex<std::collections::BTreeMap<String, Vec<Uuid>>>>,
    review_thread_visible: Arc<Mutex<bool>>,
    fail_stack_read: Arc<Mutex<bool>>,
}

#[derive(Debug, Clone, PartialEq)]
struct ListingCall {
    requesting_user: Option<String>,
    source_ids: Vec<SourceId>,
    limit: u32,
    sort_method: String,
    cursor_id: Option<Uuid>,
    cursor_value: Option<DateTime<Utc>>,
    github_pull_request_filter: Option<String>,
    sort_direction: GithubPullRequestSortDirection,
}

impl StubPullRequestRows {
    fn rows(&self) -> Vec<GithubPullRequestRow> {
        self.rows.lock().unwrap().clone()
    }

    fn listing_calls(&self) -> Vec<ListingCall> {
        self.listing_calls.lock().unwrap().clone()
    }
}

impl GithubPullRequestRepository for StubPullRequestRows {
    type Err = anyhow::Error;

    async fn stored_sources(&self, _: &str) -> Result<Vec<SourceId>, Self::Err> {
        Ok(Vec::new())
    }

    async fn lock_review_thread_sync(&self, _: i64, _: i64) -> Result<Box<dyn Send>, Self::Err> {
        Ok(Box::new(()))
    }
    async fn update_review_threads(
        &self,
        _: i64,
        _: i64,
        _: i64,
        _: &[crate::domain::models::GithubPullRequestReviewThread],
        _: &[crate::domain::models::GithubPullRequestComment],
        _: chrono::DateTime<chrono::Utc>,
    ) -> Result<std::collections::BTreeMap<String, Vec<Uuid>>, Self::Err> {
        Ok(self.review_thread_changes.lock().unwrap().clone())
    }

    async fn acknowledge_review_threads(
        &self,
        _: i64,
        _: i64,
        _: i64,
        _: DateTime<Utc>,
    ) -> Result<(), Self::Err> {
        Ok(())
    }

    async fn review_thread_source_visible(
        &self,
        _: i64,
        _: &SourceId,
        _: &MacroUserIdStr<'static>,
    ) -> Result<bool, Self::Err> {
        Ok(*self.review_thread_visible.lock().unwrap())
    }

    async fn lock_stack_sync(&self, _repository: &str) -> Result<Box<dyn Send>, Self::Err> {
        Ok(Box::new(()))
    }

    async fn stored_stack(
        &self,
        github_key: &str,
    ) -> Result<Option<crate::domain::models::CodeReviewStack>, Self::Err> {
        if *self.fail_stack_read.lock().unwrap() {
            anyhow::bail!("stack read unavailable");
        }
        Ok(self
            .stacks
            .lock()
            .unwrap()
            .get(github_key)
            .cloned()
            .flatten())
    }

    async fn stored_stacks(
        &self,
        _repository_id: i64,
        keys: &[String],
    ) -> Result<
        std::collections::BTreeMap<String, Option<crate::domain::models::CodeReviewStack>>,
        Self::Err,
    > {
        let stacks = self.stacks.lock().unwrap();
        Ok(stacks
            .iter()
            .filter(|(key, _)| keys.iter().any(|asked| asked.eq_ignore_ascii_case(key)))
            .map(|(key, stack)| (key.clone(), stack.clone()))
            .collect())
    }

    async fn update_stacks(
        &self,
        _repository_id: i64,
        updates: &[crate::domain::models::GithubPullRequestStackUpdate],
    ) -> Result<std::collections::BTreeMap<String, Vec<Uuid>>, Self::Err> {
        let mut stacks = self.stacks.lock().unwrap();
        for update in updates {
            stacks.insert(update.github_key.clone(), update.stack.clone());
        }
        Ok(self.stack_changes.lock().unwrap().clone())
    }

    async fn stack_pr_ids(
        &self,
        keys: &[String],
        _source: &foreign_entity::domain::models::SourceId,
        _viewer: &macro_user_id::user_id::MacroUserIdStr<'static>,
    ) -> Result<std::collections::BTreeMap<String, uuid::Uuid>, Self::Err> {
        let ids = self.stack_ids.lock().unwrap();
        Ok(keys
            .iter()
            .filter_map(|key| ids.get(key).map(|id| (key.clone(), *id)))
            .collect())
    }

    async fn github_key_for(
        &self,
        repository_id: i64,
        number: i64,
    ) -> Result<Option<String>, Self::Err> {
        Ok(self
            .rows()
            .into_iter()
            .find(|row| row.repository_id == Some(repository_id) && row.number == number)
            .map(|row| row.github_key))
    }

    async fn upsert_row(&self, row: &GithubPullRequestWrite) -> Result<(), Self::Err> {
        let mut rows = self.rows.lock().unwrap();
        if let Some(existing) = rows
            .iter_mut()
            .find(|existing| existing.github_key == row.github_key)
        {
            *existing = row.merge(Some(existing.clone()));
        } else {
            rows.push(row.merge(None));
        }
        Ok(())
    }

    async fn rename_row(&self, from: &str, to: &str) -> Result<(), Self::Err> {
        let mut rows = self.rows.lock().unwrap();
        if rows.iter().any(|row| row.github_key == to) {
            rows.retain(|row| row.github_key != from);
        } else if let Some(row) = rows.iter_mut().find(|row| row.github_key == from) {
            row.github_key = to.to_owned();
        }
        Ok(())
    }

    async fn linked_macro_users(
        &self,
        github_user_ids: &[String],
        source: &SourceId,
        _viewer: &MacroUserIdStr<'static>,
    ) -> Result<std::collections::BTreeMap<String, String>, Self::Err> {
        self.people_requests
            .lock()
            .unwrap()
            .push((github_user_ids.to_vec(), source.clone()));
        Ok(std::collections::BTreeMap::new())
    }

    async fn pull_request_row(
        &self,
        github_key: &str,
    ) -> Result<Option<GithubPullRequestRow>, Self::Err> {
        Ok(self
            .rows()
            .into_iter()
            .find(|row| row.github_key == github_key))
    }
}

impl GithubPullRequestIndexRepository for StubPullRequestRows {
    type Err = anyhow::Error;

    async fn pull_request_index_records(
        &self,
        owner: &str,
        name: &str,
    ) -> Result<Vec<PullRequestIndexRecord>, Self::Err> {
        let prefix = format!("{owner}/{name}/pull/").to_ascii_lowercase();
        if self.index_read_failures.lock().unwrap().contains(&prefix) {
            anyhow::bail!("source read failed");
        }
        Ok(self
            .stored
            .lock()
            .unwrap()
            .iter()
            .filter(|record| record.github_key.to_ascii_lowercase().starts_with(&prefix))
            .cloned()
            .collect())
    }

    async fn initialize_indexed_row(
        &self,
        row: &GithubPullRequestRow,
    ) -> Result<PullRequestIndexOutcome, Self::Err> {
        if self
            .index_write_failures
            .lock()
            .unwrap()
            .contains(&row.number)
        {
            anyhow::bail!("initialization failed");
        }
        let mut rows = self.rows.lock().unwrap();
        let existing: Vec<_> = rows
            .iter()
            .filter(|stored| {
                stored.github_key.eq_ignore_ascii_case(&row.github_key)
                    || (stored.repository_id == row.repository_id && stored.number == row.number)
            })
            .collect();
        if existing.is_empty() {
            rows.push(row.clone());
            return Ok(PullRequestIndexOutcome::Inserted);
        }
        Ok(
            if existing.len() == 1
                && existing[0].github_key.eq_ignore_ascii_case(&row.github_key)
                && existing[0].repository_id == row.repository_id
                && existing[0].number == row.number
            {
                PullRequestIndexOutcome::AlreadyPresent
            } else {
                PullRequestIndexOutcome::IdentityConflict
            },
        )
    }
}

impl GithubPullRequestListingRepository for StubPullRequestRows {
    type Err = anyhow::Error;

    async fn list_pull_requests(
        &self,
        requesting_user: Option<String>,
        source_ids: Vec<SourceId>,
        limit: u32,
        query: ForeignEntityListQuery,
        github_pull_request_filter: LiteralTree<GithubPullRequestLiteral>,
        sort_direction: GithubPullRequestSortDirection,
    ) -> Result<Vec<ForeignEntity>, Self::Err> {
        if *self.fail_listings.lock().unwrap() {
            anyhow::bail!("listing failed");
        }
        let (cursor_id, cursor_value) = query.vals();
        self.listing_calls.lock().unwrap().push(ListingCall {
            requesting_user,
            source_ids,
            limit,
            sort_method: query.sort_method().to_string(),
            cursor_id: cursor_id.copied(),
            cursor_value: cursor_value.copied(),
            github_pull_request_filter: github_pull_request_filter
                .map(|filter| format!("{filter:?}")),
            sort_direction,
        });
        Ok(Vec::new())
    }
}

impl GithubPullRequestFacetRepository for StubPullRequestRows {
    type Err = Infallible;

    async fn github_pull_request_facets(
        &self,
        source_ids: Vec<SourceId>,
    ) -> Result<GithubPullRequestFacets, Self::Err> {
        self.facet_requests.lock().unwrap().push(source_ids);
        Ok(GithubPullRequestFacets::default())
    }
}

type TestService = GithubPullRequestServiceImpl<StubForeignEntityService, StubPullRequestRows>;

fn service(foreign_entities: &StubForeignEntityService, rows: &StubPullRequestRows) -> TestService {
    GithubPullRequestServiceImpl::new(foreign_entities.clone(), rows.clone())
}

fn pull_request(status: GithubPullRequestStatus) -> EnrichedGithubPullRequest {
    EnrichedGithubPullRequest {
        review_threads: None,
        github_key: GITHUB_KEY.to_string(),
        owner: "macro".to_string(),
        repo: "app".to_string(),
        repository_id: None,
        number: 7,
        url: "https://github.com/macro/app/pull/7".to_string(),
        display_name: "macro/app#7".to_string(),
        name: Some("Add pull request storage".to_string()),
        status: Some(status),
        additions: Some(10),
        deletions: Some(2),
        author_login: None,
        author_id: None,
        description: None,
        comments: None,
        checks: None,
        participant_github_user_ids: Some(vec!["42".to_string()]),
        draft: None,
        requested_reviewer_github_user_ids: None,
        github_updated_at: None,
        github_created_at: None,
        requested_reviewers: None,
        default_branch: None,
        assignees: None,
        labels: None,
        reviews: None,
        base: None,
        head: None,
        merged_by: None,
        closed_by: None,
        closed_at: None,
        merged_at: None,
    }
}

fn stored_record(stored_for: &SourceId, metadata: serde_json::Value) -> ForeignEntity {
    let now = Utc::now();
    ForeignEntity {
        id: Uuid::new_v4(),
        foreign_entity_id: GITHUB_KEY.to_string(),
        foreign_entity_source: GITHUB_PULL_REQUEST_FOREIGN_ENTITY_SOURCE.to_string(),
        metadata,
        stored_for_id: stored_for.id.clone(),
        stored_for_auth_entity: stored_for.auth_entity.clone(),
        created_at: now,
        updated_at: now,
    }
}

fn team() -> SourceId {
    SourceId::new(TEAM_ID, "team")
}

fn user() -> SourceId {
    SourceId::user(USER_ID)
}

#[tokio::test]
async fn upsert_creates_the_record_for_a_source_without_one() {
    let foreign_entities = StubForeignEntityService::default();
    let rows = StubPullRequestRows::default();
    let service = service(&foreign_entities, &rows);

    let upserted = service
        .upsert_pull_request(UpsertGithubPullRequest {
            pull_request: pull_request(GithubPullRequestStatus::Open),
            stored_for: team(),
        })
        .await
        .unwrap();

    let creates = foreign_entities.creates();
    assert_eq!(creates.len(), 1);
    assert_eq!(creates[0].foreign_entity_id, GITHUB_KEY);
    assert_eq!(
        creates[0].foreign_entity_source,
        GITHUB_PULL_REQUEST_FOREIGN_ENTITY_SOURCE
    );
    assert_eq!(creates[0].stored_for_id, TEAM_ID);
    assert_eq!(creates[0].stored_for_auth_entity, "team");
    assert_eq!(upserted.previous_status, None);
    assert_eq!(upserted.participant_github_user_ids, vec!["42".to_string()]);
    assert_eq!(foreign_entities.records(), vec![upserted.foreign_entity]);
}

#[tokio::test]
async fn upsert_merges_into_the_sources_own_record() {
    let team_record = stored_record(
        &team(),
        serde_json::json!({
            "status": "open",
            "comments": [{ "id": 1, "body": "kept", "source": "issue_comment" }],
            "participantGithubUserIds": ["7"],
        }),
    );
    let user_record = stored_record(&user(), serde_json::json!({ "status": "closed" }));
    let foreign_entities =
        StubForeignEntityService::with_records(vec![user_record.clone(), team_record.clone()]);
    let rows = StubPullRequestRows::default();
    let service = service(&foreign_entities, &rows);

    let upserted = service
        .upsert_pull_request(UpsertGithubPullRequest {
            pull_request: pull_request(GithubPullRequestStatus::Merged),
            stored_for: team(),
        })
        .await
        .unwrap();

    assert!(foreign_entities.creates().is_empty());
    assert_eq!(upserted.foreign_entity.id, team_record.id);
    assert_eq!(
        upserted.previous_status,
        Some(GithubPullRequestStatus::Open)
    );
    assert_eq!(
        upserted.participant_github_user_ids,
        vec!["42".to_string(), "7".to_string()]
    );
    assert_eq!(upserted.foreign_entity.metadata["status"], "merged");
    assert_eq!(
        upserted.foreign_entity.metadata["comments"],
        team_record.metadata["comments"]
    );
    let patches = foreign_entities.patches();
    assert_eq!(patches.len(), 1);
    assert_eq!(patches[0].0, team_record.id);
}

#[tokio::test]
async fn a_sources_first_record_starts_from_another_sources_metadata() {
    let team_record = stored_record(
        &team(),
        serde_json::json!({
            "status": "open",
            "participantGithubUserIds": ["7"],
        }),
    );
    let foreign_entities = StubForeignEntityService::with_records(vec![team_record]);
    let rows = StubPullRequestRows::default();
    let service = service(&foreign_entities, &rows);

    let upserted = service
        .upsert_pull_request(UpsertGithubPullRequest {
            pull_request: pull_request(GithubPullRequestStatus::Open),
            stored_for: user(),
        })
        .await
        .unwrap();

    assert_eq!(foreign_entities.creates().len(), 1);
    assert_eq!(upserted.foreign_entity.stored_for_id, USER_ID);
    assert_eq!(upserted.previous_status, None);
    assert_eq!(
        upserted.participant_github_user_ids,
        vec!["42".to_string(), "7".to_string()]
    );
}

#[tokio::test]
async fn refresh_updates_every_stored_record() {
    let team_record = stored_record(&team(), serde_json::json!({ "status": "open" }));
    let user_record = stored_record(&user(), serde_json::json!({ "status": "open" }));
    let foreign_entities =
        StubForeignEntityService::with_records(vec![team_record.clone(), user_record.clone()]);
    let rows = StubPullRequestRows::default();
    let service = service(&foreign_entities, &rows);

    let refreshed = service
        .refresh_pull_request(&pull_request(GithubPullRequestStatus::Closed))
        .await
        .unwrap();

    assert_eq!(
        refreshed.iter().map(|record| record.id).collect::<Vec<_>>(),
        vec![team_record.id, user_record.id]
    );
    assert!(
        refreshed
            .iter()
            .all(|record| record.metadata["status"] == "closed")
    );
    assert!(foreign_entities.creates().is_empty());
}

#[tokio::test]
async fn refresh_without_stored_records_does_nothing() {
    let foreign_entities = StubForeignEntityService::default();
    let rows = StubPullRequestRows::default();
    let service = service(&foreign_entities, &rows);

    let refreshed = service
        .refresh_pull_request(&pull_request(GithubPullRequestStatus::Open))
        .await
        .unwrap();

    assert!(refreshed.is_empty());
    assert!(foreign_entities.patches().is_empty());
}

#[tokio::test]
async fn refresh_attempts_later_records_after_a_patch_failure() {
    let team_record = stored_record(&team(), serde_json::json!({ "status": "open" }));
    let user_record = stored_record(&user(), serde_json::json!({ "status": "open" }));
    let foreign_entities =
        StubForeignEntityService::with_records(vec![team_record.clone(), user_record.clone()]);
    foreign_entities.state.lock().unwrap().failing_patches = vec![team_record.id];
    let rows = StubPullRequestRows::default();
    let original_metadata = pull_request(GithubPullRequestStatus::Open)
        .foreign_entity_metadata(None)
        .unwrap();
    let original_row = GithubPullRequestRow::from_metadata(&original_metadata).unwrap();
    rows.rows.lock().unwrap().push(original_row.clone());
    let service = service(&foreign_entities, &rows);

    let result = service
        .refresh_pull_request(&pull_request(GithubPullRequestStatus::Closed))
        .await;

    assert!(matches!(
        result,
        Err(crate::domain::models::GithubPullRequestError::ForeignEntity(
            ForeignEntityError::NotFound(id)
        )) if id == team_record.id
    ));
    assert_eq!(
        foreign_entities
            .patches()
            .iter()
            .map(|(id, _)| *id)
            .collect::<Vec<_>>(),
        vec![team_record.id, user_record.id]
    );
    let records = foreign_entities.records();
    assert_eq!(records[0].metadata["status"], "open");
    assert_eq!(records[1].metadata["status"], "closed");
    assert!(foreign_entities.creates().is_empty());
    assert_eq!(rows.rows(), vec![original_row]);
}

#[tokio::test]
async fn refresh_attempts_every_record_when_all_patches_fail() {
    let records = vec![
        stored_record(&team(), serde_json::json!({ "status": "open" })),
        stored_record(&user(), serde_json::json!({ "status": "open" })),
    ];
    let ids = records.iter().map(|record| record.id).collect::<Vec<_>>();
    let foreign_entities = StubForeignEntityService::with_records(records.clone());
    foreign_entities.state.lock().unwrap().failing_patches = ids.clone();
    let rows = StubPullRequestRows::default();
    let service = service(&foreign_entities, &rows);

    assert!(
        service
            .refresh_pull_request(&pull_request(GithubPullRequestStatus::Closed))
            .await
            .is_err()
    );
    assert_eq!(
        foreign_entities
            .patches()
            .iter()
            .map(|(id, _)| *id)
            .collect::<Vec<_>>(),
        ids
    );
    assert_eq!(foreign_entities.records(), records);
    assert!(rows.rows().is_empty());
}

#[tokio::test]
async fn upsert_writes_the_row_from_the_merged_metadata() {
    let foreign_entities = StubForeignEntityService::default();
    let rows = StubPullRequestRows::default();
    let service = service(&foreign_entities, &rows);

    service
        .upsert_pull_request(UpsertGithubPullRequest {
            pull_request: EnrichedGithubPullRequest {
                repository_id: Some(99),
                draft: Some(true),
                requested_reviewer_github_user_ids: Some(vec!["8".to_string()]),
                ..pull_request(GithubPullRequestStatus::Open)
            },
            stored_for: user(),
        })
        .await
        .unwrap();

    assert_eq!(
        rows.rows(),
        vec![GithubPullRequestRow {
            review_thread_comments: None,
            review_threads: None,
            review_threads_observed_at: None,
            review_threads_installation_id: None,
            github_key: GITHUB_KEY.to_string(),
            repository_id: Some(99),
            number: 7,
            owner: "macro".to_string(),
            repo: "app".to_string(),
            title: Some("Add pull request storage".to_string()),
            status: Some(GithubPullRequestStatus::Open),
            draft: true,
            author_github_user_id: None,
            author_login: None,
            requested_reviewer_github_user_ids: vec!["8".to_string()],
            participant_github_user_ids: vec!["42".to_string()],
            github_updated_at: None,
            github_created_at: None,
            requested_reviewers: Vec::new(),
            default_branch: None,
            assignees: Vec::new(),
            labels: Vec::new(),
            reviews: Vec::new(),
            review_decision: Some(GithubPullRequestReviewDecision::ReviewRequired),
            base: None,
            head: None,
        }]
    );
}

#[tokio::test]
async fn upsert_after_a_repository_rename_moves_every_record_and_the_row() {
    let old_metadata = serde_json::to_value(EnrichedGithubPullRequest {
        repository_id: Some(99),
        ..pull_request(GithubPullRequestStatus::Open)
    })
    .unwrap();
    let team_record = stored_record(&team(), old_metadata.clone());
    let user_record = stored_record(&user(), old_metadata.clone());
    let foreign_entities =
        StubForeignEntityService::with_records(vec![team_record.clone(), user_record.clone()]);
    let rows = StubPullRequestRows::default();
    rows.rows
        .lock()
        .unwrap()
        .push(GithubPullRequestRow::from_metadata(&old_metadata).unwrap());
    let service = service(&foreign_entities, &rows);

    let upserted = service
        .upsert_pull_request(UpsertGithubPullRequest {
            pull_request: EnrichedGithubPullRequest {
                github_key: "macro/renamed/pull/7".to_string(),
                repo: "renamed".to_string(),
                url: "https://github.com/macro/renamed/pull/7".to_string(),
                display_name: "macro/renamed#7".to_string(),
                repository_id: Some(99),
                ..pull_request(GithubPullRequestStatus::Merged)
            },
            stored_for: team(),
        })
        .await
        .unwrap();

    assert!(foreign_entities.creates().is_empty());
    assert_eq!(upserted.foreign_entity.id, team_record.id);
    assert_eq!(
        upserted.previous_status,
        Some(GithubPullRequestStatus::Open)
    );
    assert!(
        foreign_entities
            .records()
            .iter()
            .all(|record| record.foreign_entity_id == "macro/renamed/pull/7")
    );
    let stored_rows = rows.rows();
    assert_eq!(stored_rows.len(), 1);
    assert_eq!(stored_rows[0].github_key, "macro/renamed/pull/7");
    assert_eq!(stored_rows[0].repo, "renamed");
    assert_eq!(stored_rows[0].status, Some(GithubPullRequestStatus::Merged));
}

fn listing_query() -> ForeignEntityListQuery {
    Query::Sort(SimpleSortMethod::UpdatedAt, None)
}

#[tokio::test]
async fn listing_without_sources_skips_the_repository() {
    let rows = StubPullRequestRows::default();
    let service = service(&StubForeignEntityService::default(), &rows);

    let listed = service
        .list_pull_requests(
            Some(USER_ID.to_string()),
            Vec::new(),
            10,
            listing_query(),
            None,
            GithubPullRequestSortDirection::Desc,
        )
        .await
        .unwrap();

    assert!(listed.is_empty());
    assert!(rows.listing_calls().is_empty());
}

#[tokio::test]
async fn listing_forwards_the_caller_sources_limit_query_filter_and_direction() {
    let rows = StubPullRequestRows::default();
    let service = service(&StubForeignEntityService::default(), &rows);
    let cursor_id = Uuid::new_v4();
    let cursor_value = Utc::now();
    let draft = Arc::new(Expr::val(GithubPullRequestLiteral::Draft(true)));

    service
        .list_pull_requests(
            Some(USER_ID.to_string()),
            vec![user(), team()],
            37,
            Query::Cursor(Cursor {
                id: cursor_id,
                limit: 37,
                val: CursorVal {
                    sort_type: SimpleSortMethod::CreatedAt,
                    last_val: cursor_value,
                },
                filter: None,
            }),
            Some(draft.clone()),
            GithubPullRequestSortDirection::Asc,
        )
        .await
        .unwrap();

    assert_eq!(
        rows.listing_calls(),
        vec![ListingCall {
            requesting_user: Some(USER_ID.to_string()),
            source_ids: vec![user(), team()],
            limit: 37,
            sort_method: "created_at".to_string(),
            cursor_id: Some(cursor_id),
            cursor_value: Some(cursor_value),
            github_pull_request_filter: Some(format!("{draft:?}")),
            sort_direction: GithubPullRequestSortDirection::Asc,
        }]
    );
}

#[tokio::test]
async fn listing_rejects_blank_sources() {
    let rows = StubPullRequestRows::default();
    let service = service(&StubForeignEntityService::default(), &rows);

    let error = service
        .list_pull_requests(
            None,
            vec![SourceId::new(" ", "user")],
            10,
            listing_query(),
            None,
            GithubPullRequestSortDirection::Desc,
        )
        .await
        .unwrap_err();

    assert!(
        matches!(
            error,
            GithubPullRequestError::ForeignEntity(ForeignEntityError::BadRequest(_))
        ),
        "{error:?}"
    );
    assert!(rows.listing_calls().is_empty());
}

#[tokio::test]
async fn listing_reports_repository_failures() {
    let rows = StubPullRequestRows::default();
    *rows.fail_listings.lock().unwrap() = true;
    let service = service(&StubForeignEntityService::default(), &rows);

    let error = service
        .list_pull_requests(
            None,
            vec![user()],
            10,
            listing_query(),
            None,
            GithubPullRequestSortDirection::Desc,
        )
        .await
        .unwrap_err();

    let GithubPullRequestError::Repository(error) = error else {
        panic!("expected a repository error, got {error:?}");
    };
    assert!(error.to_string().contains("listing failed"));
}

fn facet_user() -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str(USER_ID).unwrap()
}

#[tokio::test]
async fn facets_cover_the_users_pull_requests() {
    let rows = StubPullRequestRows::default();
    let service = service(&StubForeignEntityService::default(), &rows);

    service
        .github_pull_request_facets(facet_user(), None)
        .await
        .unwrap();

    assert_eq!(*rows.facet_requests.lock().unwrap(), vec![vec![user()]]);
}

#[tokio::test]
async fn facets_add_the_team_in_context() {
    let rows = StubPullRequestRows::default();
    let service = service(&StubForeignEntityService::default(), &rows);
    let team_receipt = EntityAccessReceipt::<MemberTeamRole>::dangerously_assert_authenticated_user(
        facet_user(),
        TEAM_ID,
        EntityType::Team,
    );

    service
        .github_pull_request_facets(facet_user(), Some(team_receipt))
        .await
        .unwrap();

    assert_eq!(
        *rows.facet_requests.lock().unwrap(),
        vec![vec![user(), team()]]
    );
}

#[tokio::test]
async fn facets_reject_a_receipt_for_anything_but_a_team() {
    let rows = StubPullRequestRows::default();
    let service = service(&StubForeignEntityService::default(), &rows);
    let not_a_team = EntityAccessReceipt::<MemberTeamRole>::dangerously_assert_authenticated_user(
        facet_user(),
        &Uuid::new_v4().to_string(),
        EntityType::Document,
    );

    let result = service
        .github_pull_request_facets(facet_user(), Some(not_a_team))
        .await;

    assert!(matches!(result, Err(GithubPullRequestError::BadRequest(_))));
    assert!(rows.facet_requests.lock().unwrap().is_empty());
}

fn view_receipt(record: &ForeignEntity) -> EntityAccessReceipt<ViewAccessLevel> {
    EntityAccessReceipt::<ViewAccessLevel>::dangerously_assert_authenticated_user(
        facet_user(),
        &record.id.to_string(),
        EntityType::ForeignEntity,
    )
}

#[tokio::test]
async fn lookup_takes_typed_fields_from_the_row_and_the_rest_from_the_record() {
    let mut stale = pull_request(GithubPullRequestStatus::Open);
    stale.description = Some("Adds storage".to_string());
    let record = stored_record(&user(), serde_json::to_value(&stale).unwrap());
    let foreign_entities = StubForeignEntityService::with_records(vec![record.clone()]);
    let rows = StubPullRequestRows::default();
    let mut row = GithubPullRequestRow::from_metadata(&record.metadata).unwrap();
    row.status = Some(GithubPullRequestStatus::Merged);
    row.labels = vec![GithubPullRequestLabel {
        name: "bug".to_string(),
        color: None,
    }];
    rows.rows.lock().unwrap().push(row);

    let stored = service(&foreign_entities, &rows)
        .get_pull_request(view_receipt(&record))
        .await
        .unwrap();

    assert_eq!(stored.id, record.id);
    assert_eq!(stored.status, Some(GithubPullRequestStatus::Merged));
    assert_eq!(stored.labels[0].name, "bug");
    assert_eq!(stored.description.as_deref(), Some("Adds storage"));
    assert_eq!(stored.additions, Some(10));
}

#[tokio::test]
async fn lookup_without_a_row_reads_the_record() {
    let record = stored_record(
        &user(),
        serde_json::to_value(pull_request(GithubPullRequestStatus::Closed)).unwrap(),
    );
    let foreign_entities = StubForeignEntityService::with_records(vec![record.clone()]);

    let stored = service(&foreign_entities, &StubPullRequestRows::default())
        .get_pull_request(view_receipt(&record))
        .await
        .unwrap();

    assert_eq!(stored.status, Some(GithubPullRequestStatus::Closed));
    assert_eq!(stored.github_key, GITHUB_KEY);
}

#[tokio::test]
async fn lookup_does_not_find_records_from_other_sources() {
    let record = ForeignEntity {
        foreign_entity_source: "linear_issue".to_string(),
        ..stored_record(&user(), serde_json::json!({}))
    };
    let foreign_entities = StubForeignEntityService::with_records(vec![record.clone()]);

    let result = service(&foreign_entities, &StubPullRequestRows::default())
        .get_pull_request(view_receipt(&record))
        .await;

    assert!(matches!(result, Err(GithubPullRequestError::NotFound(id)) if id == record.id));
}

#[tokio::test]
async fn lookup_gates_shared_thread_bodies_by_current_source_membership() {
    let mut stale = pull_request(GithubPullRequestStatus::Open);
    stale.comments = Some(
        serde_json::from_value(serde_json::json!([
            {"id": 1, "body": "Frozen comment", "source": "review_comment"}
        ]))
        .unwrap(),
    );
    let record = stored_record(&user(), serde_json::to_value(&stale).unwrap());
    let foreign = StubForeignEntityService::with_records(vec![record.clone()]);
    let rows = StubPullRequestRows::default();
    let mut row = GithubPullRequestRow::from_metadata(&record.metadata).unwrap();
    row.review_threads_installation_id = Some(123);
    row.review_threads = Some(Vec::new());
    row.review_thread_comments = Some(
        serde_json::from_value(serde_json::json!([
            {"id": 2, "body": "Shared comment", "source": "review_comment"}
        ]))
        .unwrap(),
    );
    rows.rows.lock().unwrap().push(row);

    let excluded = service(&foreign, &rows)
        .get_pull_request(view_receipt(&record))
        .await
        .unwrap();
    assert!(excluded.review_threads.is_none());
    assert_eq!(excluded.comments.len(), 1);
    assert_eq!(excluded.comments[0].body, "Frozen comment");

    *rows.review_thread_visible.lock().unwrap() = true;
    let member = service(&foreign, &rows)
        .get_pull_request(view_receipt(&record))
        .await
        .unwrap();
    assert_eq!(member.review_threads, Some(Vec::new()));
    assert_eq!(member.comments.len(), 1);
    assert_eq!(member.comments[0].body, "Shared comment");
}
