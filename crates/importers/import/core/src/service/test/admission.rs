use super::*;
use ai_billing_core::{AiAdmissionError, AiAdmissionService, DenyReason};
use integrations_core::models::{
    McpConnections, McpHandle, Permitted, Result as ConnectorResult, Sought, Upstream,
};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

pub(in crate::service) fn user() -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str("macro|import@example.com").unwrap()
}

fn denied() -> AiAdmissionError {
    AiAdmissionError::Denied(DenyReason::AllowanceExhausted)
}

struct Admission {
    error: Mutex<Option<AiAdmissionError>>,
    calls: AtomicUsize,
}

impl Admission {
    fn refusing(error: AiAdmissionError) -> Arc<Self> {
        Arc::new(Self {
            error: Mutex::new(Some(error)),
            calls: AtomicUsize::new(0),
        })
    }
}

impl AiAdmissionService for Admission {
    fn admit<'a>(
        &'a self,
        caller: &'a MacroUserIdStr<'_>,
        feature: ai_usage_core::AiFeature,
    ) -> ai_billing_core::admission::AdmissionFuture<'a> {
        assert_eq!(caller, &user());
        assert_eq!(feature, ai_usage_core::AiFeature::Import);
        self.calls.fetch_add(1, Ordering::SeqCst);
        let error = *self.error.lock().unwrap();
        Box::pin(async move { error.map_or(Ok(()), Err) })
    }
}

#[derive(Default, Clone)]
pub(in crate::service) struct Repo(Arc<Mutex<Ledger>>);

#[derive(Default)]
struct Ledger {
    rows: Vec<ImportEntity>,
    runs: Vec<ImportRun>,
    team_id: Option<Uuid>,
    roster: Vec<MacroUserIdStr<'static>>,
    target: Option<ImportTargetReservation>,
}

impl Repo {
    pub(in crate::service) fn with_roster(roster: Vec<MacroUserIdStr<'static>>) -> Self {
        Self(Arc::new(Mutex::new(Ledger {
            team_id: Some(Uuid::now_v7()),
            roster,
            ..Ledger::default()
        })))
    }

    fn seed(&self, source: ImportSource) -> ImportEntity {
        let row = ImportEntity {
            id: Uuid::now_v7(),
            user_id: user().to_string(),
            team_id: None,
            source,
            kind: source.default_kind(),
            foreign_id: if source == ImportSource::Slack {
                "C0123456789".into()
            } else {
                Uuid::now_v7().to_string()
            },
            parent_id: None,
            review_id: None,
            status: ImportStatus::Staged,
            initiator: Initiator::Chat,
            metadata: serde_json::json!({"title": "A page", "name": "general"}),
            entity_id: None,
            entity_type: None,
            last_error: None,
            waiting_on: None,
            created_at: chrono::Utc::now(),
            updated_at: chrono::Utc::now(),
        };
        self.0.lock().unwrap().rows.push(row.clone());
        row
    }
}

// Mixed imports still reserve and complete Slack targets when AI admission is
// denied. Binding an archive source is outside these billing-policy tests.
impl CanonicalImportRepo for Repo {
    async fn source_binding(&self, _: Uuid) -> Result<Option<ImportSourceBinding>> {
        panic!("admission fixtures must not read canonical bindings")
    }

    async fn bind_source(
        &self,
        _: Uuid,
        _: Option<&SlackWorkspaceId>,
        _: bool,
    ) -> Result<ImportSourceBinding> {
        panic!("admission fixtures must not bind canonical sources")
    }

    async fn reserve_target(
        &self,
        caller: &MacroUserIdStr<'static>,
        key: &ImportTargetKey,
        kind: ImportTargetKind,
        existing: Option<Uuid>,
    ) -> Result<ImportTargetReservation> {
        assert_eq!(caller, &user());
        assert_eq!(kind, ImportTargetKind::Team);
        assert_eq!(existing, None);
        let mut ledger = self.0.lock().unwrap();
        assert_eq!(Some(key.team_id), ledger.team_id);
        let target = ledger
            .target
            .get_or_insert_with(|| ImportTargetReservation {
                key: key.clone(),
                channel_id: Uuid::now_v7(),
                ready: false,
            });
        assert_eq!(&target.key, key);
        Ok(target.clone())
    }

    async fn complete_target(
        &self,
        key: &ImportTargetKey,
        channel_id: Uuid,
        kind: ImportTargetKind,
    ) -> Result<ImportTargetReservation> {
        assert_eq!(kind, ImportTargetKind::Team);
        let mut ledger = self.0.lock().unwrap();
        let target = ledger.target.as_mut().unwrap();
        assert_eq!(&target.key, key);
        assert_eq!(target.channel_id, channel_id);
        target.ready = true;
        Ok(target.clone())
    }
}

impl ImportRepo for Repo {
    async fn list_runs(&self, caller: &MacroUserIdStr<'static>) -> Result<Vec<ImportRun>> {
        assert_eq!(caller, &user());
        Ok(self.0.lock().unwrap().runs.clone())
    }
    async fn start_run(
        &self,
        _: &MacroUserIdStr<'static>,
        source: ImportSource,
        from: &[RunStatus],
    ) -> Result<bool> {
        let mut ledger = self.0.lock().unwrap();
        if let Some(run) = ledger.runs.iter_mut().find(|run| run.source == source) {
            if !from.contains(&run.status) {
                return Ok(false);
            }
            run.status = RunStatus::Running;
            run.error = None;
        } else {
            ledger.runs.push(ImportRun {
                source,
                status: RunStatus::Running,
                error: None,
                error_kind: None,
                updated_at: chrono::Utc::now(),
                scanned: None,
                review_id: None,
                review_session_id: None,
                plan_summary: None,
                plan_warnings: Vec::new(),
            });
        }
        Ok(true)
    }
    async fn finish_run(
        &self,
        _: &MacroUserIdStr<'static>,
        source: ImportSource,
        to: RunStatus,
        error: Option<&str>,
    ) -> Result<bool> {
        let mut ledger = self.0.lock().unwrap();
        let run = ledger
            .runs
            .iter_mut()
            .find(|run| run.source == source)
            .unwrap();
        if run.status != RunStatus::Running {
            return Ok(false);
        }
        run.status = to;
        run.error = error.map(str::to_string);
        Ok(true)
    }
    async fn get(
        &self,
        caller: &MacroUserIdStr<'static>,
        id: Uuid,
    ) -> Result<Option<ImportEntity>> {
        Ok(self
            .0
            .lock()
            .unwrap()
            .rows
            .iter()
            .find(|row| row.id == id && row.user_id == caller.as_ref())
            .cloned())
    }
    async fn list(
        &self,
        _: &MacroUserIdStr<'static>,
        _: Option<ImportSource>,
        _: Option<ImportStatus>,
    ) -> Result<Vec<ImportEntity>> {
        Ok(self.0.lock().unwrap().rows.clone())
    }
    async fn mark_importing(
        &self,
        _: &MacroUserIdStr<'static>,
        ids: &[Uuid],
    ) -> Result<Vec<ImportEntity>> {
        let mut ledger = self.0.lock().unwrap();
        Ok(ledger
            .rows
            .iter_mut()
            .filter(|row| ids.contains(&row.id) && row.status == ImportStatus::Staged)
            .map(|row| {
                row.status = ImportStatus::Importing;
                row.clone()
            })
            .collect())
    }
    async fn mark_imported(
        &self,
        _: &MacroUserIdStr<'static>,
        id: Uuid,
        entity_id: &str,
        entity_type: &str,
        _: Option<Uuid>,
    ) -> Result<Option<ImportEntity>> {
        let mut ledger = self.0.lock().unwrap();
        let row = ledger.rows.iter_mut().find(|row| row.id == id).unwrap();
        if row.status != ImportStatus::Importing {
            return Ok(None);
        }
        row.status = ImportStatus::Imported;
        row.entity_id = Some(entity_id.into());
        row.entity_type = Some(entity_type.into());
        Ok(Some(row.clone()))
    }
    async fn mark_import_failed(
        &self,
        _: &MacroUserIdStr<'static>,
        id: Uuid,
        error: &str,
    ) -> Result<bool> {
        let mut ledger = self.0.lock().unwrap();
        let row = ledger.rows.iter_mut().find(|row| row.id == id).unwrap();
        if row.status != ImportStatus::Importing {
            return Ok(false);
        }
        row.status = ImportStatus::Staged;
        row.last_error = Some(error.into());
        Ok(true)
    }
    async fn discard(&self, _: &MacroUserIdStr<'static>, id: Uuid) -> Result<bool> {
        let mut ledger = self.0.lock().unwrap();
        let row = ledger.rows.iter_mut().find(|row| row.id == id).unwrap();
        if row.status != ImportStatus::Staged {
            return Ok(false);
        }
        row.status = ImportStatus::Discarded;
        Ok(true)
    }
    async fn user_team_id(&self, _: &MacroUserIdStr<'static>) -> Result<Option<Uuid>> {
        Ok(self.0.lock().unwrap().team_id)
    }
    async fn team_members(&self, team: Uuid) -> Result<Vec<MacroUserIdStr<'static>>> {
        let ledger = self.0.lock().unwrap();
        assert_eq!(Some(team), ledger.team_id);
        Ok(ledger.roster.clone())
    }
    async fn fail_stale_importing(&self, _: &MacroUserIdStr<'static>, _: i64) -> Result<u64> {
        Ok(0)
    }
    async fn fail_stale_runs(&self, _: &MacroUserIdStr<'static>, _: i64) -> Result<u64> {
        Ok(0)
    }
    async fn touch_importing(&self, _: &MacroUserIdStr<'static>, _: &[Uuid]) -> Result<u64> {
        Ok(0)
    }
    async fn get_own_by_foreign_id(
        &self,
        _: &MacroUserIdStr<'static>,
        source: ImportSource,
        foreign_id: &str,
    ) -> Result<Option<ImportEntity>> {
        Ok(self
            .0
            .lock()
            .unwrap()
            .rows
            .iter()
            .find(|row| row.source == source && row.foreign_id == foreign_id)
            .cloned())
    }
    async fn find_team_imported(
        &self,
        _: &MacroUserIdStr<'static>,
        _: ImportSource,
        _: &str,
    ) -> Result<Option<ImportEntity>> {
        Ok(None)
    }
    async fn upsert_staged(
        &self,
        _: &MacroUserIdStr<'static>,
        source: ImportSource,
        _: ImportKind,
        initiator: Initiator,
        foreign_id: &str,
        metadata: &serde_json::Value,
    ) -> Result<Option<ImportEntity>> {
        {
            let mut ledger = self.0.lock().unwrap();
            if let Some(row) = ledger
                .rows
                .iter_mut()
                .find(|row| row.source == source && row.foreign_id == foreign_id)
            {
                if row.status != ImportStatus::Staged {
                    return Ok(None);
                }
                row.metadata = metadata.clone();
                return Ok(Some(row.clone()));
            }
        }
        let mut row = self.seed(source);
        row.foreign_id = foreign_id.into();
        row.initiator = initiator;
        row.metadata = metadata.clone();
        *self.0.lock().unwrap().rows.last_mut().unwrap() = row.clone();
        Ok(Some(row))
    }
    async fn upsert_imported(
        &self,
        _: &MacroUserIdStr<'static>,
        source: ImportSource,
        _: ImportKind,
        _: Initiator,
        foreign_id: &str,
        metadata: &serde_json::Value,
        entity_id: &str,
        entity_type: &str,
        _: Option<Uuid>,
    ) -> Result<ImportEntity> {
        let mut row = self.seed(source);
        row.foreign_id = foreign_id.into();
        row.status = ImportStatus::Imported;
        row.metadata = metadata.clone();
        row.entity_id = Some(entity_id.into());
        row.entity_type = Some(entity_type.into());
        *self.0.lock().unwrap().rows.last_mut().unwrap() = row.clone();
        Ok(row)
    }
}

/// These admission paths must finish without reaching the connectors service.
pub(in crate::service) struct NoConnector;

impl McpConnectionsService for NoConnector {
    type Server = ();
    type Tools = Tools;

    async fn connections(
        &self,
        _: &MacroUserIdStr<'static>,
        _: integrations_core::served::Actor,
    ) -> ConnectorResult<McpConnections<()>> {
        panic!("unexpected connection lookup")
    }

    async fn connections_to(
        &self,
        _: &MacroUserIdStr<'static>,
        _: Sought<'_>,
        _: integrations_core::served::Actor,
    ) -> ConnectorResult<McpConnections<()>> {
        panic!("unexpected scoped connection lookup")
    }

    async fn toolset(&self, _: &[McpHandle<()>]) -> Tools {
        panic!("unexpected toolset lookup")
    }

    async fn upstream(&self, _: Permitted<'_, ()>) -> ConnectorResult<Upstream> {
        panic!("unexpected upstream lookup")
    }
}

pub(in crate::service) fn no_connections() -> Arc<NoConnector> {
    Arc::new(NoConnector)
}

#[derive(Default)]
pub(in crate::service) struct Creator {
    pub(in crate::service) created: AtomicUsize,
    pub(in crate::service) hidden_from_caller: bool,
}

impl EntityCreator for Creator {
    async fn can_view(
        &self,
        _: &MacroUserIdStr<'static>,
        _: ImportSource,
        _: &str,
    ) -> anyhow::Result<bool> {
        Ok(!self.hidden_from_caller)
    }
    async fn create_task(
        &self,
        _: &MacroUserIdStr<'static>,
        _: &str,
        _: &str,
        _: &ImportedTaskProperties,
    ) -> anyhow::Result<String> {
        self.created.fetch_add(1, Ordering::SeqCst);
        Ok(Uuid::now_v7().to_string())
    }
    async fn create_notion_document(
        &self,
        _: &MacroUserIdStr<'static>,
        _: &str,
        _: &str,
        _: &NotionLinks,
        _: &ImportedDocumentProperties,
    ) -> anyhow::Result<String> {
        self.created.fetch_add(1, Ordering::SeqCst);
        Ok(Uuid::now_v7().to_string())
    }
    async fn create_channel(
        &self,
        _: &MacroUserIdStr<'static>,
        _: &str,
        target: &ImportTargetReservation,
        _: &[String],
    ) -> anyhow::Result<Uuid> {
        self.created.fetch_add(1, Ordering::SeqCst);
        Ok(target.channel_id)
    }
}

type Service<W = NoSlackSource> = ImportServiceImpl<Repo, NoConnector, Creator, W>;
fn service(admission: Arc<Admission>) -> Service {
    ImportServiceImpl::new(
        Repo::default(),
        no_connections(),
        Arc::new(Creator::default()),
        Arc::new(ai_usage_core::NoOpUsageRecorder),
    )
    .with_admission(admission)
}

pub(in crate::service) struct Tools {
    name: &'static str,
    result: serde_json::Value,
    calls: AtomicUsize,
}
impl UserToolset for Tools {
    fn is_empty(&self) -> bool {
        false
    }
}

impl<Context: Send> ToolSet<Context> for Tools {
    fn dispatch_tool_call<'a>(
        &'a self,
        _: Context,
        caller: RequestContext,
        _: &'a str,
        _: &'a serde_json::Value,
    ) -> Pin<
        Box<
            dyn Future<Output = std::result::Result<ToolResult<serde_json::Value>, ToolSetError>>
                + Send
                + 'a,
        >,
    > {
        assert_eq!(caller.user_id, user());
        self.calls.fetch_add(1, Ordering::SeqCst);
        Box::pin(async { Ok(Ok(self.result.clone())) })
    }
    fn request_schemas(&self) -> Option<Vec<ai_toolset::RequestSchema>> {
        Some(vec![ai_toolset::RequestSchema {
            name: self.name.into(),
            description: String::new(),
            schema: schemars::schema_for!(serde_json::Value),
        }])
    }
}
fn notion_tools(truncated: bool) -> Arc<Tools> {
    Arc::new(Tools {
        name: "mcp__Notion__notion-fetch",
        result: serde_json::json!({"title": "A page", "text": "A complete page", "truncated": truncated}),
        calls: AtomicUsize::new(0),
    })
}

#[tokio::test]
async fn default_constructor_keeps_admission_disabled() {
    let service = ImportServiceImpl::new(
        Repo::default(),
        no_connections(),
        Arc::new(Creator::default()),
        Arc::new(ai_usage_core::NoOpUsageRecorder),
    );
    service.admit_ai(&user()).await.unwrap();
}

#[tokio::test]
async fn notion_direct_import_succeeds_and_denied_fallback_releases_claim() {
    for error in [denied(), AiAdmissionError::Unavailable] {
        let admission = Admission::refusing(error);
        let service = service(admission.clone());
        let direct = service.repo.seed(ImportSource::Notion);
        let fallback = service.repo.seed(ImportSource::Notion);
        let rows = service
            .repo
            .mark_importing(&user(), &[direct.id, fallback.id])
            .await
            .unwrap();
        service
            .process_notion_page(&user(), notion_tools(false), &rows[0])
            .await
            .unwrap();
        assert_eq!(admission.calls.load(Ordering::SeqCst), 0);
        let result = service
            .process_notion_page(&user(), notion_tools(true), &rows[1])
            .await
            .unwrap_err();
        assert_eq!(result.downcast_ref::<AiAdmissionError>(), Some(&error));
        let failed = service
            .repo
            .get(&user(), fallback.id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(failed.status, ImportStatus::Staged);
        assert!(failed.last_error.unwrap().starts_with(error.code()));
        assert_eq!(
            service
                .repo
                .get(&user(), direct.id)
                .await
                .unwrap()
                .unwrap()
                .status,
            ImportStatus::Imported
        );
        assert_eq!(service.creator.created.load(Ordering::SeqCst), 1);
    }
}

#[tokio::test]
async fn delayed_notion_work_rechecks_current_allowance_and_mixed_work_survives() {
    let admission = Admission::refusing(denied());
    *admission.error.lock().unwrap() = None;
    let service = service(admission.clone());
    service.admit_ai(&user()).await.unwrap();
    service.repo.0.lock().unwrap().team_id = Some(Uuid::now_v7());
    let notion = service.repo.seed(ImportSource::Notion);
    let linear = service.repo.seed(ImportSource::Linear);
    let slack = service.repo.seed(ImportSource::Slack);
    let discard = service.repo.seed(ImportSource::Notion);
    // Claim before the quota changes, as when waiting behind a concurrency cap.
    let rows = service
        .repo
        .mark_importing(&user(), &[notion.id])
        .await
        .unwrap();
    *admission.error.lock().unwrap() = Some(denied());
    let outcome = service
        .run_import(user(), vec![linear.id, slack.id], vec![discard.id])
        .await
        .unwrap();
    assert_eq!(outcome.importing, 2);
    assert_eq!(outcome.discarded, 1);
    let error = service
        .process_notion_page(&user(), notion_tools(true), &rows[0])
        .await
        .unwrap_err();
    assert_eq!(error.downcast_ref::<AiAdmissionError>(), Some(&denied()));
    tokio::time::timeout(Duration::from_secs(2), async {
        while service.creator.created.load(Ordering::SeqCst) < 2 {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    assert_eq!(
        service
            .repo
            .get(&user(), notion.id)
            .await
            .unwrap()
            .unwrap()
            .status,
        ImportStatus::Staged
    );
    assert_eq!(admission.calls.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn recording_an_import_refuses_an_entity_the_caller_cannot_see() {
    let repo = Repo::default();
    let service = ImportServiceImpl::new(
        repo.clone(),
        no_connections(),
        Arc::new(Creator {
            created: AtomicUsize::new(0),
            hidden_from_caller: true,
        }),
        Arc::new(ai_usage_core::NoOpUsageRecorder),
    );

    let result = service
        .record_imported(
            &user(),
            Initiator::Chat,
            ImportSource::Notion,
            "0123456789abcdef0123456789abcdef",
            serde_json::json!({"title": "A page"}),
            "01a1d1b4-61e8-7257-847a-0581a7c45b83",
        )
        .await;

    assert!(
        matches!(
            &result,
            Err(ImportError::EntityNotAccessible(id)) if id == "01a1d1b4-61e8-7257-847a-0581a7c45b83"
        ),
        "{result:?}"
    );
    assert!(repo.0.lock().unwrap().rows.is_empty());
}

#[tokio::test]
async fn recording_an_import_of_a_visible_entity_writes_the_row() {
    let repo = Repo::default();
    let service = ImportServiceImpl::new(
        repo.clone(),
        no_connections(),
        Arc::new(Creator::default()),
        Arc::new(ai_usage_core::NoOpUsageRecorder),
    );

    let row = service
        .record_imported(
            &user(),
            Initiator::Chat,
            ImportSource::Notion,
            "0123456789abcdef0123456789abcdef",
            serde_json::json!({"title": "A page"}),
            "01a1d1b4-61e8-7257-847a-0581a7c45b83",
        )
        .await
        .unwrap();

    assert_eq!(row.status, ImportStatus::Imported);
    assert_eq!(
        row.entity_id.as_deref(),
        Some("01a1d1b4-61e8-7257-847a-0581a7c45b83")
    );
    assert_eq!(row.entity_type.as_deref(), Some("md"));
    assert_eq!(repo.0.lock().unwrap().rows.len(), 1);
}

#[tokio::test]
async fn refused_generic_drive_writes_never_trace_the_drive_file_id() {
    const FILE: &str = "1DriveFileTraceProbeZq9";
    let repo = Repo::default();
    let service = ImportServiceImpl::new(
        repo.clone(),
        no_connections(),
        Arc::new(Creator::default()),
        Arc::new(ai_usage_core::NoOpUsageRecorder),
    );

    let (fields, _guard) = crate::span_capture::SpanFields::capture();
    let staged = service
        .stage(
            &user(),
            Initiator::Chat,
            ImportSource::GoogleDrive,
            FILE,
            serde_json::json!({"title": "A Doc"}),
        )
        .await;
    assert!(staged.is_err(), "{staged:?}");
    let recorded = service
        .record_imported(
            &user(),
            Initiator::Chat,
            ImportSource::GoogleDrive,
            FILE,
            serde_json::json!({"title": "A Doc"}),
            "01a1d1b4-61e8-7257-847a-0581a7c45b83",
        )
        .await;
    assert!(recorded.is_err(), "{recorded:?}");

    let fields = fields.recorded();
    assert_eq!(
        fields
            .iter()
            .filter(|field| *field == &("source".to_string(), "GoogleDrive".to_string()))
            .count(),
        2,
        "both spans were captured: {fields:?}"
    );
    assert!(
        fields.iter().all(|(_, value)| !value.contains(FILE)),
        "{fields:?}"
    );
    assert!(repo.0.lock().unwrap().rows.is_empty());
}
