//! A Notion write outliving its process, against the real ledger: handing
//! the run over on shutdown, and adopting and finishing a stalled write.

use std::sync::{Arc, Mutex};

use chrono::{DateTime, TimeZone, Utc};

use agent_session_core::model::AgentSessionId;
use agent_session_core::notifications::{
    NotificationFuture, NotificationWriter, PendingNotification,
};
use import_notion_core::model::{
    NotionDataSource, NotionId, NotionPage, NotionUser, PageMarkdown, Paged, RowsPage, SearchHit,
    SearchObject,
};
use import_notion_core::ports::{NotionApi, NotionError};
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_user_id::cowlike::CowLike;
use sqlx::{PgConnection, PgPool};
use tokio::sync::Notify;
use tokio_util::task::TaskTracker;
use {
    agent_runtime_protocol_core::notification::ImportOutcome,
    agent_runtime_protocol_core::notification::ImportWorkspace,
    agent_runtime_protocol_core::notification::NotificationEvent,
    agent_runtime_protocol_core::notification::ReviewSettlement,
};

use crate::pg_import_repo::PgImportRepo;
#[allow(unused_imports)]
use import_core::models::{
    AdoptedRun, ImportSource, ImportStatus, NotionDecision, NotionJob, RunStatus,
};
use import_core::models::{
    ImportKind, ImportTargetReservation, NotionDocMeta, NotionPlanItem, NotionSharing,
    NotionWriteChoices, RunErrorKind,
};
#[allow(unused_imports)]
use import_core::ports::{
    CanonicalImportRepo, EntityCreator, ImportRepo, NotionPlanRepo, NotionRunRepo, Result,
    SlackWorkspaceSource, WorkspaceWriter, WrittenObjects,
};
use import_core::ports::{
    ImportError, ImportedDocumentProperties, ImportedTaskProperties, NewDatabase, NotionLinks,
    PlanRow, SharedEntity, SourceDates, TeamMember, UnreviewableRun,
};
use import_core::service::NotionWorkspaceImporter;
#[allow(unused_imports)]
use import_core::service::notion_workspace::write;
#[allow(unused_imports)]
use import_core::service::workspace::run::*;
#[allow(unused_imports)]
use import_core::service::{AbortOnDrop, IMPORT_HEARTBEAT, ImportServiceImpl};
#[allow(unused_imports)]
use import_notion_core::ports::NotionConnections;
#[allow(unused_imports)]
use macro_user_id::user_id::MacroUserIdStr;
#[allow(unused_imports)]
use std::time::Duration;
#[allow(unused_imports)]
use tokio_util::sync::CancellationToken;
#[allow(unused_imports)]
use uuid::Uuid;

fn page_id(hex: char) -> NotionId {
    NotionId::parse(&hex.to_string().repeat(32)).unwrap()
}

/// When page `e` (the wiki) and `f` (a page under it) were created and last
/// edited; other pages cannot be read.
fn page_times(id: &NotionId) -> Option<(DateTime<Utc>, DateTime<Utc>)> {
    let at = |month| Utc.with_ymd_and_hms(2024, month, 1, 0, 0, 0).unwrap();
    if *id == page_id('e') {
        Some((at(1), at(3)))
    } else if *id == page_id('f') {
        Some((at(2), at(6)))
    } else {
        None
    }
}

/// A workspace of plain pages, each with a body.
#[derive(Default)]
struct Pages {
    after_replacement: Option<Arc<Notify>>,
}

impl NotionApi for Pages {
    async fn list_views(
        &self,
        _scope: &import_notion_core::views::ViewScope,
        _cursor: Option<String>,
    ) -> std::result::Result<Paged<NotionId>, NotionError> {
        Err(NotionError::NotFound)
    }

    async fn retrieve_view(
        &self,
        id: &NotionId,
    ) -> std::result::Result<import_notion_core::views::NotionView, NotionError> {
        if *id != page_id('1') && *id != page_id('2') {
            return Err(NotionError::NotFound);
        }
        Ok(import_notion_core::views::NotionView {
            id: id.clone(),
            parent: import_notion_core::views::ViewParent {
                database_id: page_id('6'),
            },
            name: "Work Board".to_owned(),
            data_source_id: Some(page_id('5')),
            kind: import_notion_core::views::ViewType::Board,
            filter: None,
            sorts: None,
            configuration: None,
            extra: Default::default(),
        })
    }

    async fn search(
        &self,
        _: SearchObject,
        _: Option<String>,
    ) -> std::result::Result<Paged<SearchHit>, NotionError> {
        unimplemented!("writing never searches")
    }

    async fn page(&self, id: &NotionId) -> std::result::Result<NotionPage, NotionError> {
        let (created, last_edited) = page_times(id).ok_or(NotionError::NotFound)?;
        Ok(NotionPage {
            id: id.clone(),
            title: String::new(),
            url: id.url(),
            parent: import_notion_core::model::NotionParent::Workspace,
            last_edited,
            created,
            in_trash: false,
            properties: Default::default(),
        })
    }

    async fn page_markdown(&self, id: &NotionId) -> std::result::Result<PageMarkdown, NotionError> {
        if *id == page_id('f')
            && let Some(ready) = &self.after_replacement
        {
            ready.notified().await;
            return Ok(PageMarkdown {
                markdown: format!(
                    "See [Wiki]({}) and [Live]({})",
                    page_id('e').url(),
                    page_id('a').url()
                ),
                unknown_block_ids: Vec::new(),
            });
        }
        Ok(PageMarkdown {
            markdown: format!("Body of {id}"),
            unknown_block_ids: Vec::new(),
        })
    }

    async fn data_source(
        &self,
        id: &NotionId,
    ) -> std::result::Result<NotionDataSource, NotionError> {
        Ok(NotionDataSource {
            id: id.clone(),
            database_id: page_id('d'),
            title: "Rows".into(),
            database_parent: import_notion_core::model::NotionParent::Workspace,
            in_trash: false,
            properties: Vec::new(),
        })
    }

    async fn database_sources(
        &self,
        _: &NotionId,
    ) -> std::result::Result<Vec<NotionId>, NotionError> {
        Ok(Vec::new())
    }

    async fn query_data_source(
        &self,
        _: &NotionId,
        _: Option<String>,
    ) -> std::result::Result<RowsPage, NotionError> {
        Ok(RowsPage {
            unread: 0,
            cut: Vec::new(),
            rows: vec![self.page(&page_id('f')).await?],
            next: import_notion_core::model::RowsNext::End,
        })
    }

    async fn users(
        &self,
        _: Option<String>,
    ) -> std::result::Result<Paged<NotionUser>, NotionError> {
        Ok(Paged {
            results: Vec::new(),
            next_cursor: None,
        })
    }
}

struct Connected;

impl NotionConnections for Connected {
    type Api = Pages;

    async fn for_user(
        &self,
        _: &MacroUserIdStr<'static>,
        _: &str,
    ) -> std::result::Result<Option<Pages>, NotionError> {
        Ok(Some(Pages::default()))
    }
}

/// Notion answering with an error whose body must never reach the agent.
struct Upstream;

impl NotionConnections for Upstream {
    type Api = Pages;

    async fn for_user(
        &self,
        _: &MacroUserIdStr<'static>,
        _: &str,
    ) -> std::result::Result<Option<Pages>, NotionError> {
        Err(NotionError::Upstream {
            status: 400,
            body: "provider-secret-body".into(),
        })
    }
}

/// Notion refusing the connection, as it does a revoked token.
struct Revoked;

impl NotionConnections for Revoked {
    type Api = Pages;

    async fn for_user(
        &self,
        _: &MacroUserIdStr<'static>,
        _: &str,
    ) -> std::result::Result<Option<Pages>, NotionError> {
        Err(NotionError::AccessLost)
    }
}

struct AfterReplacement(Arc<Notify>);

impl NotionConnections for AfterReplacement {
    type Api = Pages;

    async fn for_user(
        &self,
        _: &MacroUserIdStr<'static>,
        _: &str,
    ) -> std::result::Result<Option<Pages>, NotionError> {
        Ok(Some(Pages {
            after_replacement: Some(Arc::clone(&self.0)),
        }))
    }
}

mod links;
mod writer;
use writer::Writer;

type Service = ImportServiceImpl<
    PgImportRepo,
    NoConnector,
    Writer,
    import_core::service::NoSlackSource,
    Connected,
>;

fn service(
    pool: &PgPool,
    writer: Writer,
    shutdown: tokio_util::sync::CancellationToken,
    tracker: TaskTracker,
) -> Service {
    ImportServiceImpl::new(
        PgImportRepo::new(pool.clone()),
        no_connections(),
        Arc::new(writer),
        Arc::new(ai_usage_core::NoOpUsageRecorder),
    )
    .with_notion_connections(Arc::new(Connected))
    .with_job_shutdown(shutdown, tracker)
}

fn user(label: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str(&format!("macro|{label}@example.com"))
        .unwrap()
        .into_owned()
}

fn page(hex: char, title: &str) -> PlanRow {
    planned_page(hex, title, false)
}

/// A page planned as a document, shared with the team or not.
fn planned_page(hex: char, title: &str, shared: bool) -> PlanRow {
    let plan = NotionPlanItem {
        dependency_of: Vec::new(),
        inline_on: Vec::new(),
        decision: Some(NotionDecision::Copy),
        reason: None,
        path: Vec::new(),
        rows: None,
        sample_titles: Vec::new(),
        task_fields: None,
        shared,
        shared_reason: None,
        shareable: true,
        already_imported: None,
    };
    PlanRow {
        kind: ImportKind::Page,
        foreign_id: page_id(hex).as_str().to_string(),
        parent_foreign_id: None,
        metadata: serde_json::to_value(NotionDocMeta::for_plan(
            title.to_string(),
            page_id(hex).url(),
            plan,
        ))
        .unwrap(),
    }
}

/// A user with an approved two-page plan.
async fn approved_plan(pool: &PgPool, owner: &MacroUserIdStr<'static>) -> (Uuid, Vec<Uuid>) {
    approved(pool, owner, &[page('a', "Roadmap"), page('b', "Spec")]).await
}

/// A user with an approved plan of `rows`.
async fn approved(
    pool: &PgPool,
    owner: &MacroUserIdStr<'static>,
    rows: &[PlanRow],
) -> (Uuid, Vec<Uuid>) {
    approved_source(pool, owner, rows, ImportSource::Notion).await
}

async fn approved_source(
    pool: &PgPool,
    owner: &MacroUserIdStr<'static>,
    rows: &[PlanRow],
    source: ImportSource,
) -> (Uuid, Vec<Uuid>) {
    let repo = PgImportRepo::new(pool.clone());
    // A review is presented while its plan is being made. A user approving
    // again plans again, which replaces the earlier run and the review that
    // held it (each review holds its own plan), before the new plan is staged.
    repo.start_run(
        owner,
        source,
        &[
            RunStatus::Running,
            RunStatus::Ready,
            RunStatus::Completed,
            RunStatus::Failed,
            RunStatus::Dismissed,
        ],
    )
    .await
    .unwrap();
    let staged = repo.replace_plan(owner, source, rows).await.unwrap();
    let session = Uuid::now_v7();
    sqlx::query!(
        r#"INSERT INTO agent_session (id, owner_id, bot_id, harness, model, workspace, for_warming) VALUES ($1, $2, '00000000-0000-0000-0000-00000000a2a2', 'macro-inmem', 'test-model', '/workspace', false)"#,
        session,
        owner.as_ref(),
    )
    .execute(pool)
    .await
    .unwrap();
    let review = Uuid::now_v7();
    sqlx::query!(
        r#"INSERT INTO agent_session_review (id, agent_session_id, record) VALUES ($1, $2, '{}'::jsonb)"#,
        review,
        session,
    )
    .execute(pool)
    .await
    .unwrap();
    repo.attach_review(
        owner,
        source,
        review,
        AgentSessionId::new_from_uuid(session),
    )
    .await
    .unwrap();
    (review, staged.iter().map(|row| row.id).collect())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_write_cut_off_by_shutdown_hands_its_run_over(pool: PgPool) {
    let owner = user("handover");
    let (review, rows) = approved_plan(&pool, &owner).await;
    let shutdown = tokio_util::sync::CancellationToken::new();
    let tracker = TaskTracker::new();
    let entered = Arc::new(Notify::new());
    let writer = Writer {
        hold: Some((Arc::clone(&entered), shutdown.clone())),
        ..Writer::default()
    };
    let service = service(&pool, writer, shutdown.clone(), tracker.clone());
    let repo = PgImportRepo::new(pool.clone());
    // Planned: the run is ready.
    repo.start_run(&owner, ImportSource::Notion, &[])
        .await
        .unwrap();
    repo.transition_run(
        &owner,
        ImportSource::Notion,
        &[RunStatus::Running],
        RunStatus::Ready,
        None,
    )
    .await
    .unwrap();

    service
        .start_notion_write(&owner, review, NotionWriteChoices::default())
        .await
        .unwrap();
    entered.notified().await;
    shutdown.cancel();
    tracker.close();
    tracker.wait().await;

    let runs = repo.list_runs(&owner).await.unwrap();
    assert_eq!(runs[0].status, RunStatus::Importing, "the run is not over");
    for row in &rows {
        let row = repo.get(&owner, *row).await.unwrap().unwrap();
        assert_eq!(
            row.status,
            ImportStatus::Importing,
            "left for the next process"
        );
        assert_eq!(row.last_error, None);
    }
    let adopted = repo
        .adopt_stalled_runs(Some(&owner), Uuid::now_v7(), LEASE, STALE_UNLEASED, 1)
        .await
        .unwrap();
    assert_eq!(
        adopted.len(),
        1,
        "the lease was given up, so it is adopted at once"
    );
    assert_eq!(adopted[0].job, Some(NotionJob::Write { review_id: review }));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_failed_database_keeps_confirmed_rows_without_counting_a_completed_copy(pool: PgPool) {
    use import_core::models::{WrittenKind, WrittenObject};

    let owner = user("partial-database");
    let mut source = planned_page('c', "Projects", false);
    source.kind = ImportKind::DataSource;
    source.metadata["plan"]["rows"] = serde_json::json!(99);
    let repo = PgImportRepo::new(pool.clone());
    repo.start_run(&owner, ImportSource::Notion, &[])
        .await
        .unwrap();
    let (review, rows) = approved(&pool, &owner, &[source]).await;
    let id = rows[0];
    repo.transition_run(
        &owner,
        ImportSource::Notion,
        &[RunStatus::Running],
        RunStatus::Importing,
        None,
    )
    .await
    .unwrap();
    repo.mark_importing(&owner, &rows).await.unwrap();
    let first = WrittenObject::for_row(id, WrittenKind::Row, &page_id('e'), Uuid::now_v7());
    repo.record_written(
        &owner,
        &[
            WrittenObject::own(id, WrittenKind::Database, Uuid::now_v7()),
            first.clone(),
            first,
            WrittenObject::for_row(id, WrittenKind::Row, &page_id('f'), Uuid::now_v7()),
        ],
    )
    .await
    .unwrap();
    assert!(
        repo.mark_import_failed(&owner, id, "Database write stopped")
            .await
            .unwrap()
    );
    let service = ImportServiceImpl::new(
        repo,
        no_connections(),
        Arc::new(Writer::default()),
        Arc::new(ai_usage_core::NoOpUsageRecorder),
    )
    .with_notion_connections(Arc::new(Connected));

    // A per-source failure still lets the writer account for the remaining plan.
    assert!(
        service
            .end_write(&owner, RunStatus::Completed, None, None, None)
            .await
            .unwrap()
    );
    let report = service.current_report(&owner).await.unwrap();
    assert_eq!(report.review_id, Some(review));
    assert_eq!(report.failures.len(), 1);
    assert_eq!(report.database_rows, 2);
    assert_eq!(report.imported, 0);
    assert_eq!(report.databases, 0);
    assert_eq!(
        serde_json::to_value(report.confirmed.unwrap()).unwrap()["partialDatabaseRows"],
        2,
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_stalled_write_is_adopted_on_read_and_finishes_without_duplicates(pool: PgPool) {
    use import_core::models::{WrittenKind, WrittenObject};

    let owner = user("adopt");
    let mut source = planned_page('c', "Tasks", false);
    source.kind = ImportKind::DataSource;
    source.metadata["plan"]["rows"] = serde_json::json!(99);
    let (review, rows) = approved(
        &pool,
        &owner,
        &[page('a', "Roadmap"), page('b', "Spec"), source],
    )
    .await;
    let repo = PgImportRepo::new(pool.clone());
    // The first process finished Roadmap and Tasks before its lease lapsed.
    repo.start_run(&owner, ImportSource::Notion, &[])
        .await
        .unwrap();
    repo.transition_run(
        &owner,
        ImportSource::Notion,
        &[RunStatus::Running],
        RunStatus::Importing,
        None,
    )
    .await
    .unwrap();
    repo.take_run(
        &owner,
        Uuid::now_v7(),
        std::time::Duration::ZERO,
        &NotionJob::Write { review_id: review },
    )
    .await
    .unwrap();
    let root = Uuid::now_v7();
    repo.set_root_folder(&owner, root).await.unwrap();
    repo.mark_importing(&owner, &rows).await.unwrap();
    let roadmap = write::document_id(rows[0]);
    let database = Uuid::now_v7();
    let table = Uuid::now_v7();
    repo.record_written(
        &owner,
        &[
            WrittenObject::for_row(rows[0], WrittenKind::Document, &page_id('a'), roadmap),
            WrittenObject::own(rows[2], WrittenKind::Database, database),
            WrittenObject::own(rows[2], WrittenKind::Table, table),
            WrittenObject::for_row(rows[2], WrittenKind::Row, &page_id('e'), Uuid::now_v7()),
        ],
    )
    .await
    .unwrap();
    repo.mark_imported(&owner, rows[0], &roadmap.to_string(), "md", None)
        .await
        .unwrap();
    repo.mark_imported(&owner, rows[2], &database.to_string(), "database", None)
        .await
        .unwrap();

    let tracker = TaskTracker::new();
    let writer = Arc::new(Writer {
        link_inputs: [(
            write::document_id(rows[1]),
            vec![import_core::ports::NotionLinkReference {
                id: page_id('a'),
                view_id: None,
            }],
        )]
        .into(),
        ..Default::default()
    });
    let service = ImportServiceImpl::new(
        PgImportRepo::new(pool.clone()),
        no_connections(),
        Arc::clone(&writer),
        Arc::new(ai_usage_core::NoOpUsageRecorder),
    )
    .with_notion_connections(Arc::new(Connected))
    .with_job_shutdown(tokio_util::sync::CancellationToken::new(), tracker.clone());

    service.notion_import_report(&owner).await.unwrap();
    tracker.close();
    tracker.wait().await;

    let documents = writer.documents.lock().unwrap();
    assert_eq!(documents.len(), 1, "only Spec is written: {documents:?}");
    let (spec, name, links) = &documents[0];
    assert_eq!(name, "Spec");
    assert_eq!(*spec, write::document_id(rows[1]));
    assert!(links.pages.is_empty());
    assert_eq!(
        writer.replaced_links.lock().unwrap()[spec],
        vec![(
            import_core::ports::NotionLinkReference {
                id: page_id('a'),
                view_id: None
            },
            import_core::ports::NotionLinkDestination::Page(roadmap),
        )],
        "Spec links to the Roadmap written before the lease was adopted"
    );
    assert!(
        writer.folders.lock().unwrap().is_empty(),
        "the Notion folder is reused"
    );
    let report = service.notion_import_report(&owner).await.unwrap();
    assert_eq!(report.status, Some(RunStatus::Completed));
    assert_eq!(report.imported, 3);
    let confirmed = report.confirmed.unwrap();
    assert_eq!(
        (
            confirmed.documents,
            confirmed.databases,
            confirmed.database_rows
        ),
        (2, 1, 1),
        "count the writes from before adoption once, ignoring the 99-row estimate"
    );
    assert_eq!(report.writing, 0);
    let spec_row = repo.get(&owner, rows[1]).await.unwrap().unwrap();
    assert_eq!(spec_row.entity_id, Some(spec.to_string()));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_run_that_keeps_stopping_is_given_up_with_its_rows_back_in_staged(pool: PgPool) {
    let owner = user("give-up");
    let (review, rows) = approved_plan(&pool, &owner).await;
    let repo = PgImportRepo::new(pool.clone());
    repo.start_run(&owner, ImportSource::Notion, &[])
        .await
        .unwrap();
    repo.transition_run(
        &owner,
        ImportSource::Notion,
        &[RunStatus::Running],
        RunStatus::Importing,
        None,
    )
    .await
    .unwrap();
    repo.take_run(
        &owner,
        Uuid::now_v7(),
        std::time::Duration::ZERO,
        &NotionJob::Write { review_id: review },
    )
    .await
    .unwrap();
    repo.mark_importing(&owner, &rows).await.unwrap();
    sqlx::query!(
        "UPDATE import_run SET adoptions = $2 WHERE user_id = $1",
        owner.as_ref(),
        i16::try_from(MAX_ADOPTIONS).unwrap(),
    )
    .execute(&pool)
    .await
    .unwrap();

    let tracker = TaskTracker::new();
    let service = service(
        &pool,
        Writer::default(),
        tokio_util::sync::CancellationToken::new(),
        tracker.clone(),
    );
    let report = service.notion_import_report(&owner).await.unwrap();
    tracker.close();
    tracker.wait().await;

    assert_eq!(report.status, Some(RunStatus::Failed));
    assert_eq!(report.error.as_deref(), Some(IMPORT_STOPPED));
    assert_eq!(report.error_kind, Some(RunErrorKind::Interrupted));
    assert_eq!(report.writing, 0);
    assert_eq!(report.waiting, 2, "both can be imported again");
}

/// A Macro user on `team`, which is made on first use.
async fn teammate(pool: &PgPool, label: &str, team: Uuid) -> MacroUserIdStr<'static> {
    let id = Uuid::now_v7();
    let email = format!("{label}@example.com");
    let user_id = format!("macro|{email}");
    sqlx::query!(
        "INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES ($1, $2, $3, $2)",
        id,
        label,
        email,
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        "INSERT INTO \"User\" (id, email, macro_user_id) VALUES ($1, $2, $3)",
        user_id,
        email,
        id,
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        "INSERT INTO team (id, name, owner_id) VALUES ($1, 'Sharing', $2) ON CONFLICT (id) DO NOTHING",
        team,
        user_id,
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        "INSERT INTO team_user (user_id, team_id, team_role) VALUES ($1, $2, 'member')",
        user_id,
        team,
    )
    .execute(pool)
    .await
    .unwrap();
    MacroUserIdStr::parse_from_str(&user_id)
        .unwrap()
        .into_owned()
}

/// Move `owner`'s run to `ready`, as planning leaves it.
async fn planned(repo: &PgImportRepo, owner: &MacroUserIdStr<'static>) {
    repo.start_run(owner, ImportSource::Notion, &[])
        .await
        .unwrap();
    repo.transition_run(
        owner,
        ImportSource::Notion,
        &[RunStatus::Running],
        RunStatus::Ready,
        None,
    )
    .await
    .unwrap();
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_write_shares_what_the_plan_shares_and_keeps_the_rest_with_the_owner(pool: PgPool) {
    let team = Uuid::now_v7();
    let owner = teammate(&pool, "share-owner", team).await;
    let (review, rows) = approved(
        &pool,
        &owner,
        &[
            planned_page('a', "Wiki", true),
            planned_page('b', "Journal", false),
            planned_page('c', "Roadmap", true),
        ],
    )
    .await;
    let repo = PgImportRepo::new(pool.clone());
    planned(&repo, &owner).await;
    let tracker = TaskTracker::new();
    let writer = Arc::new(Writer::default());
    let service = ImportServiceImpl::new(
        PgImportRepo::new(pool.clone()),
        no_connections(),
        Arc::clone(&writer),
        Arc::new(ai_usage_core::NoOpUsageRecorder),
    )
    .with_notion_connections(Arc::new(Connected))
    .with_job_shutdown(tokio_util::sync::CancellationToken::new(), tracker.clone());

    // The owner keeps the Roadmap to themselves on the card.
    service
        .start_notion_write(
            &owner,
            review,
            NotionWriteChoices {
                personal: vec![rows[2]],
                ..NotionWriteChoices::default()
            },
        )
        .await
        .unwrap();
    tracker.close();
    tracker.wait().await;

    assert_eq!(
        *writer.shares.lock().unwrap(),
        [SharedEntity::Document(write::document_id(rows[0]))],
        "only the Wiki is shared"
    );
    assert_eq!(
        *writer.folder_visibilities.lock().unwrap(),
        vec![(
            "Notion".to_string(),
            import_core::ports::ImportVisibility::Personal
        )],
    );
    let policies = writer.visibilities.lock().unwrap();
    for (row, expected) in [
        (rows[0], import_core::ports::ImportVisibility::Shared),
        (rows[1], import_core::ports::ImportVisibility::Personal),
        (rows[2], import_core::ports::ImportVisibility::Personal),
    ] {
        assert!(policies.contains(&(write::document_id(row), expected)));
    }
    let wiki = repo.get(&owner, rows[0]).await.unwrap().unwrap();
    assert_eq!(wiki.status, ImportStatus::Imported);
    assert_eq!(wiki.team_id, Some(team), "the team's copy of the Wiki");
    let roadmap = repo.get(&owner, rows[2]).await.unwrap().unwrap();
    assert_eq!(roadmap.team_id, None);
    assert_eq!(
        roadmap.metadata["plan"]["shared"], false,
        "the owner's choice is on the row, for a resumed write"
    );
    assert_eq!(writer.documents.lock().unwrap().len(), 3);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_teammate_writing_the_same_page_waits_and_links_to_the_first_copy(pool: PgPool) {
    let team = Uuid::now_v7();
    let ana = teammate(&pool, "first-ana", team).await;
    let bo = teammate(&pool, "second-bo", team).await;
    let repo = PgImportRepo::new(pool.clone());
    // Ana claimed the Wiki and is writing it in a live process.
    let (_, anas) = approved(&pool, &ana, &[planned_page('a', "Wiki", true)]).await;
    repo.start_run(&ana, ImportSource::Notion, &[])
        .await
        .unwrap();
    repo.transition_run(
        &ana,
        ImportSource::Notion,
        &[RunStatus::Running],
        RunStatus::Importing,
        None,
    )
    .await
    .unwrap();
    repo.take_run(
        &ana,
        Uuid::now_v7(),
        LEASE,
        &NotionJob::Plan {
            scope: import_notion_core::model::ImportScope::Everything,
            sharing: NotionSharing::Team,
        },
    )
    .await
    .unwrap();
    repo.claim_importing(&ana, &anas, &anas, Some(team))
        .await
        .unwrap();
    // Bo approves the same page, shared, while Ana is still writing.
    let (review, bos) = approved(&pool, &bo, &[planned_page('a', "Wiki", true)]).await;
    planned(&repo, &bo).await;
    let tracker = TaskTracker::new();
    let writer = Arc::new(Writer::default());
    let service = ImportServiceImpl::new(
        PgImportRepo::new(pool.clone()),
        no_connections(),
        Arc::clone(&writer),
        Arc::new(ai_usage_core::NoOpUsageRecorder),
    )
    .with_notion_connections(Arc::new(Connected))
    .with_job_shutdown(tokio_util::sync::CancellationToken::new(), tracker.clone());

    service
        .start_notion_write(&bo, review, NotionWriteChoices::default())
        .await
        .unwrap();
    tracker.close();
    tracker.wait().await;

    assert!(
        writer.documents.lock().unwrap().is_empty(),
        "Bo writes no second copy"
    );
    let waiting = repo.get(&bo, bos[0]).await.unwrap().unwrap();
    assert_eq!(waiting.status, ImportStatus::Importing);
    assert_eq!(waiting.waiting_on, Some(anas[0]));
    let report = service.notion_import_report(&bo).await.unwrap();
    assert_eq!(report.status, Some(RunStatus::Completed));
    assert_eq!(report.waiting_on_teammates, 1);

    // Ana finishes: Bo's row links to her copy.
    let wiki = write::document_id(anas[0]).to_string();
    repo.mark_imported(&ana, anas[0], &wiki, "md", None)
        .await
        .unwrap();
    let linked = repo.get(&bo, bos[0]).await.unwrap().unwrap();
    assert_eq!(linked.status, ImportStatus::Imported);
    assert_eq!(linked.entity_id, Some(wiki));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_page_a_teammate_already_shared_is_linked_without_writing(pool: PgPool) {
    let team = Uuid::now_v7();
    let ana = teammate(&pool, "done-ana", team).await;
    let bo = teammate(&pool, "linking-bo", team).await;
    let repo = PgImportRepo::new(pool.clone());
    let (_, anas) = approved(&pool, &ana, &[planned_page('a', "Wiki", true)]).await;
    repo.claim_importing(&ana, &anas, &anas, Some(team))
        .await
        .unwrap();
    repo.mark_imported(&ana, anas[0], "doc-wiki", "md", None)
        .await
        .unwrap();
    // Bo planned the Wiki privately: the team's copy still stands in for it.
    let (review, bos) = approved(&pool, &bo, &[planned_page('a', "Wiki", false)]).await;
    let row = repo.get(&bo, bos[0]).await.unwrap().unwrap();
    let mut meta: NotionDocMeta = serde_json::from_value(row.metadata).unwrap();
    meta.plan.as_mut().unwrap().already_imported =
        Some(import_core::models::NotionAlreadyImported {
            by: "done-ana@example.com".to_string(),
            entity_id: "doc-wiki".to_string(),
            entity_type: "md".to_string(),
        });
    sqlx::query!(
        "UPDATE import_entity SET metadata = $2 WHERE id = $1",
        bos[0],
        serde_json::to_value(meta).unwrap(),
    )
    .execute(&pool)
    .await
    .unwrap();
    planned(&repo, &bo).await;
    let tracker = TaskTracker::new();
    let writer = Arc::new(Writer::default());
    let service = ImportServiceImpl::new(
        PgImportRepo::new(pool.clone()),
        no_connections(),
        Arc::clone(&writer),
        Arc::new(ai_usage_core::NoOpUsageRecorder),
    )
    .with_notion_connections(Arc::new(Connected))
    .with_job_shutdown(tokio_util::sync::CancellationToken::new(), tracker.clone());

    service
        .start_notion_write(&bo, review, NotionWriteChoices::default())
        .await
        .unwrap();
    tracker.close();
    tracker.wait().await;

    assert!(writer.documents.lock().unwrap().is_empty());
    let linked = repo.get(&bo, bos[0]).await.unwrap().unwrap();
    assert_eq!(linked.status, ImportStatus::Imported);
    assert_eq!(linked.entity_id.as_deref(), Some("doc-wiki"));
    assert_eq!(linked.team_id, None);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_plan_presented_while_planning_fills_in_batch_by_batch_and_restages_on_resume(
    pool: PgPool,
) {
    use import_core::service::notion_workspace::plan::PlanTree;
    use import_core::service::notion_workspace::triage::Verdict;
    use import_notion_core::model::{Inventory, NotionParent};

    let owner = user("filling");
    let service = service(
        &pool,
        Writer::default(),
        tokio_util::sync::CancellationToken::new(),
        TaskTracker::new(),
    );
    let repo = PgImportRepo::new(pool.clone());
    repo.start_run(&owner, ImportSource::Notion, &[])
        .await
        .unwrap();
    assert!(
        service
            .take_run(
                &owner,
                &NotionJob::Plan {
                    scope: import_notion_core::model::ImportScope::Everything,
                    sharing: NotionSharing::Personal,
                },
            )
            .await
            .unwrap()
            .is_some()
    );
    // The agent presents the plan before planning has staged anything.
    let (review, _) = approved(&pool, &owner, &[]).await;
    let report = service.notion_import_report(&owner).await.unwrap();
    assert_eq!(report.status, Some(RunStatus::Running));
    assert_eq!(report.review_id, Some(review));

    let page = |hex: char, title: &str, parent: NotionParent| NotionPage {
        id: page_id(hex),
        title: title.to_string(),
        url: page_id(hex).url(),
        parent,
        last_edited: chrono::Utc::now(),
        created: chrono::Utc::now(),
        in_trash: false,
        properties: Default::default(),
    };
    let tree = PlanTree::new(&Inventory {
        pages: vec![
            page('a', "Engineering", NotionParent::Workspace),
            page('b', "Spec", NotionParent::Page { id: page_id('a') }),
        ],
        data_sources: Vec::new(),
    });
    let items = tree.triage_items(&std::collections::HashMap::new());
    let verdict = |hex: char, decision: NotionDecision| {
        (
            page_id(hex).to_string(),
            Verdict {
                key: page_id(hex).to_string(),
                decision,
                reason: None,
                task_fields: None,
                shared: None,
                shared_reason: None,
            },
        )
    };
    let control = JobControl::new(
        tokio_util::sync::CancellationToken::new(),
        import_core::ports::RunLease {
            owner: Uuid::nil(),
            epoch: 0,
            review: None,
            attempt: uuid::Uuid::nil(),
        },
    );

    // Planning: the tree is staged undecided, then one batch at a time.
    for attempt in ["first", "resumed"] {
        repo.replace_plan(
            &owner,
            ImportSource::Notion,
            &tree.staged_rows(
                NotionSharing::Personal,
                false,
                &std::collections::HashMap::new(),
            ),
        )
        .await
        .unwrap();
        let staged = service.notion_import_report(&owner).await.unwrap();
        assert_eq!(staged.review_id, Some(review), "{attempt}");
        assert_eq!((staged.pages, staged.deciding), (2, 2), "{attempt}");

        let between = Mutex::new(None);
        let batches = futures::stream::unfold(0, |batch| {
            let service = &service;
            let owner = &owner;
            let between = &between;
            async move {
                match batch {
                    0 => Some((
                        [verdict('a', NotionDecision::Copy)].into_iter().collect(),
                        1,
                    )),
                    1 => {
                        // Read once the first batch is written.
                        *between.lock().unwrap() =
                            Some(service.notion_import_report(owner).await.unwrap());
                        Some((
                            [verdict('b', NotionDecision::Skip)].into_iter().collect(),
                            2,
                        ))
                    }
                    _ => None,
                }
            }
        });
        service
            .stage_verdicts(
                &owner,
                &tree,
                &items,
                batches,
                NotionSharing::Personal,
                false,
                &control,
            )
            .await
            .unwrap();

        let between = between.into_inner().unwrap().unwrap();
        assert_eq!(
            (between.deciding, between.copy, between.skip),
            (1, 1, 0),
            "{attempt}: the first batch shows before the second is answered"
        );
        let decided = service.notion_import_report(&owner).await.unwrap();
        assert_eq!(
            (decided.pages, decided.deciding, decided.copy, decided.skip),
            (2, 0, 1, 1),
            "{attempt}"
        );
        let rows = repo
            .list(&owner, Some(ImportSource::Notion), None)
            .await
            .unwrap();
        assert_eq!(rows.len(), 2, "{attempt}: staging again duplicates nothing");
        assert!(
            rows.iter().all(|row| row.review_id == Some(review)),
            "{attempt}: rows staged after the review was presented are tied to it"
        );
    }
}

mod attio;
mod drive;
mod events;
mod hubspot;
mod inline;
mod reimport;
mod rollout;
/// The session events the import produces, in order.
mod root;
mod tracker;

mod dates;
mod folders;

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_approval_after_the_plan_failed_writes_nothing(pool: PgPool) {
    let owner = user("approved-after-failure");
    // The plan was presented while it was being made; the card still shows it.
    let (review, rows) = approved_plan(&pool, &owner).await;
    let repo = PgImportRepo::new(pool.clone());
    // Planning then failed (the chat approved it before it heard).
    assert!(
        repo.transition_run(
            &owner,
            ImportSource::Notion,
            &[RunStatus::Running],
            RunStatus::Failed,
            Some("Notion was unreachable"),
        )
        .await
        .unwrap()
    );
    let tracker = TaskTracker::new();
    let writer = Writer::default();
    let service = service(
        &pool,
        writer,
        tokio_util::sync::CancellationToken::new(),
        tracker.clone(),
    );

    let refused = service
        .start_notion_write(&owner, review, NotionWriteChoices::default())
        .await;
    tracker.close();
    tracker.wait().await;

    assert!(
        matches!(
            refused,
            Err(ImportError::RunNotReviewable(
                UnreviewableRun::Failed { .. }
            ))
        ),
        "{refused:?}"
    );
    let runs = repo.list_runs(&owner).await.unwrap();
    assert_eq!(runs[0].status, RunStatus::Failed);
    for row in rows {
        let row = repo.get(&owner, row).await.unwrap().unwrap();
        assert_eq!(row.status, ImportStatus::Staged, "nothing was claimed");
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_failed_replan_leaves_the_old_card_unable_to_write(pool: PgPool) {
    let owner = user("failed-replan");
    let (review, _) = approved_plan(&pool, &owner).await;
    let repo = PgImportRepo::new(pool.clone());
    assert!(
        repo.transition_run(
            &owner,
            ImportSource::Notion,
            &[RunStatus::Running],
            RunStatus::Ready,
            None
        )
        .await
        .unwrap()
    );
    // A new plan starts (clearing the run's review) and fails; review A's
    // card still shows the old plan.
    assert!(
        repo.start_run(&owner, ImportSource::Notion, &[RunStatus::Ready])
            .await
            .unwrap()
    );
    assert!(
        repo.transition_run(
            &owner,
            ImportSource::Notion,
            &[RunStatus::Running],
            RunStatus::Failed,
            Some("Notion was unreachable"),
        )
        .await
        .unwrap()
    );
    let tracker = TaskTracker::new();
    let service = service(
        &pool,
        Writer::default(),
        tokio_util::sync::CancellationToken::new(),
        tracker.clone(),
    );

    let refused = service
        .start_notion_write(&owner, review, NotionWriteChoices::default())
        .await;
    tracker.close();
    tracker.wait().await;

    assert!(
        matches!(
            refused,
            Err(ImportError::RunNotReviewable(
                UnreviewableRun::Failed { .. }
            ))
        ),
        "{refused:?}"
    );
    assert_eq!(
        repo.list_runs(&owner).await.unwrap()[0].status,
        RunStatus::Failed
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_write_that_loses_the_connection_records_why(pool: PgPool) {
    let owner = user("write-revoked");
    let (review, _) = approved_plan(&pool, &owner).await;
    let repo = PgImportRepo::new(pool.clone());
    assert!(
        repo.transition_run(
            &owner,
            ImportSource::Notion,
            &[RunStatus::Running],
            RunStatus::Ready,
            None
        )
        .await
        .unwrap()
    );
    let tracker = TaskTracker::new();
    let service = ImportServiceImpl::new(
        PgImportRepo::new(pool.clone()),
        no_connections(),
        Arc::new(Writer::default()),
        Arc::new(ai_usage_core::NoOpUsageRecorder),
    )
    .with_notion_connections(Arc::new(Revoked))
    .with_job_shutdown(tokio_util::sync::CancellationToken::new(), tracker.clone());

    service
        .start_notion_write(&owner, review, NotionWriteChoices::default())
        .await
        .unwrap();
    tracker.close();
    tracker.wait().await;

    let runs = repo.list_runs(&owner).await.unwrap();
    assert_eq!(runs[0].status, RunStatus::Failed);
    assert_eq!(runs[0].error_kind, Some(RunErrorKind::AccessLost));
}

#[test]
fn a_failure_reads_from_its_kind_never_the_providers_text() {
    let text = import_core::service::notion_workspace::failure_text(
        &ImportError::Notion(NotionError::Upstream {
            status: 400,
            body: "provider-secret-body".into(),
        }),
        ImportSource::Notion,
    );
    // Notion's own failures keep Macro's finer copy (from #11655).
    assert_eq!(text, "Notion couldn’t return this item’s content.");
    assert!(!text.contains("provider-secret-body"));
    // A lost connection reads from its kind, which says how to fix it.
    let lost = import_core::service::notion_workspace::failure_text(
        &ImportError::Notion(NotionError::AccessLost),
        ImportSource::Notion,
    );
    assert!(lost.contains("Notion no longer accepts Macro"), "{lost}");
}

/// A yes the chat sends while the plan is being made approves nothing, and
/// the review it was said about can never start the plan that replaces it.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_approval_before_the_plan_is_ready_never_reaches_it_or_a_replan(pool: PgPool) {
    let owner = user("approved-while-planning");
    let (review, rows) = approved_plan(&pool, &owner).await;
    let repo = PgImportRepo::new(pool.clone());
    let tracker = TaskTracker::new();
    let service = service(
        &pool,
        Writer::default(),
        tokio_util::sync::CancellationToken::new(),
        tracker.clone(),
    );

    // The early yes: refused, nothing queued.
    let early = service
        .start_notion_write(&owner, review, NotionWriteChoices::default())
        .await;
    assert!(
        matches!(
            early,
            Err(ImportError::RunNotReviewable(
                UnreviewableRun::StillPlanning
            ))
        ),
        "{early:?}"
    );

    // The plan becomes ready: it waits for an approval of its own.
    assert!(
        repo.transition_run(
            &owner,
            ImportSource::Notion,
            &[RunStatus::Running],
            RunStatus::Ready,
            None
        )
        .await
        .unwrap()
    );
    assert_eq!(
        repo.list_runs(&owner).await.unwrap()[0].status,
        RunStatus::Ready
    );
    for row in &rows {
        let row = repo.get(&owner, *row).await.unwrap().unwrap();
        assert_eq!(row.status, ImportStatus::Staged, "nothing was claimed");
    }

    // The plan is made again, differently, and is ready: the first review
    // cannot start it. (That a fresh approval of a ready plan starts it is
    // `only_the_ready_plan_a_review_holds_can_start_writing`'s job.)
    assert!(
        repo.start_run(&owner, ImportSource::Notion, &[RunStatus::Ready])
            .await
            .unwrap()
    );
    let replanned = repo
        .replace_plan(&owner, ImportSource::Notion, &[page('c', "Changed")])
        .await
        .unwrap();
    assert!(
        repo.transition_run(
            &owner,
            ImportSource::Notion,
            &[RunStatus::Running],
            RunStatus::Ready,
            None
        )
        .await
        .unwrap()
    );
    let stale = service
        .start_notion_write(&owner, review, NotionWriteChoices::default())
        .await;
    tracker.close();
    tracker.wait().await;

    // None of the plan it was said about is left to write.
    assert!(
        matches!(
            stale,
            Err(ImportError::RunNotReviewable(UnreviewableRun::NothingLeft))
        ),
        "{stale:?}"
    );
    assert_eq!(
        repo.list_runs(&owner).await.unwrap()[0].status,
        RunStatus::Ready
    );
    let changed = repo.get(&owner, replanned[0].id).await.unwrap().unwrap();
    assert_eq!(changed.status, ImportStatus::Staged);
}

/// A Notion plan presented before runs recorded their review is fenced
/// before the owner's choices and exclusions are saved. A process that stops
/// right after that fence leaves a run the stalled-run sweep gives up on: it
/// creates and shares nothing, rather than writing a plan whose choices were
/// never saved.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_legacy_notion_write_stopped_after_its_fence_writes_nothing(pool: PgPool) {
    let owner = user("legacy-notion-fence");
    let mut child = planned_page('b', "Spec", true);
    child.parent_foreign_id = Some(page_id('a').as_str().to_string());
    let (review, rows) =
        approved(&pool, &owner, &[planned_page('a', "Roadmap", true), child]).await;
    let repo = PgImportRepo::new(pool.clone());
    repo.finish_run(&owner, ImportSource::Notion, RunStatus::Ready, None)
        .await
        .unwrap();
    // Presented before runs recorded their review: only the rows name it.
    sqlx::query!(
        "UPDATE import_run SET review_id = NULL, review_session_id = NULL WHERE user_id = $1",
        owner.as_ref(),
    )
    .execute(&pool)
    .await
    .unwrap();
    repo.start_reviewed_write(&owner, ImportSource::Notion, review)
        .await
        .unwrap();
    sqlx::query!(
        "UPDATE import_run SET updated_at = NOW() - interval '1 hour' WHERE user_id = $1",
        owner.as_ref(),
    )
    .execute(&pool)
    .await
    .unwrap();
    let tracker = TaskTracker::new();
    let service = service(
        &pool,
        Writer::default(),
        tokio_util::sync::CancellationToken::new(),
        tracker.clone(),
    );

    service.adopt_stalled(Some(&owner)).await;
    tracker.close();
    tracker.wait().await;

    assert!(service.creator().folders.lock().unwrap().is_empty());
    assert!(service.creator().shares.lock().unwrap().is_empty());
    assert!(
        service
            .creator()
            .folder_visibilities
            .lock()
            .unwrap()
            .is_empty()
    );
    let runs = repo.list_runs(&owner).await.unwrap();
    assert_eq!(runs[0].status, RunStatus::Failed, "given up");
    for row in rows {
        assert_eq!(
            repo.get(&owner, row).await.unwrap().unwrap().status,
            ImportStatus::Staged
        );
    }
}

/// Connectors for a user with no connections: these paths never read one.
type NoConnector = integrations_core::mcp_runtime::Connectors;

fn no_connections() -> Arc<NoConnector> {
    Arc::new(integration_catalog::fake::FakeConnectors::new().build())
}
