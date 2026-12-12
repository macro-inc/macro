use super::http::{OwnerToken, SavedFiles, call};
use super::*;
use std::sync::Mutex;

use axum::{Router, http::StatusCode};
use serde_json::json;
use {crm_core::crm_transfer::CrmTransferRecords, crm_core::crm_transfer::CrmTransferServiceImpl};
use {
    crm_inbound::pipeline_workflows, crm_inbound::pipeline_workflows::PipelineWorkflowRouterState,
    crm_inbound::pipelines, crm_inbound::pipelines::PipelineRouterState,
};
use {
    macro_authorization_core::models::InternalAuthConfig,
    macro_authorization_core::ports::NoBotAuthorizer,
    macro_authorization_core::ports::NoUserApiKeyAuthorizer,
    macro_authorization_core::service::MacroAuthorizationServiceImpl,
    macro_authorization_inbound::MacroAuthorizationState,
};

/// Injects one real write right before `apply_ops` so `edit` races a concurrent change.
struct BeforeApplyPipelines {
    inner: Arc<Pipelines>,
    before_apply: Mutex<Option<databases_core::models::OpBatch>>,
}

impl PipelineService for BeforeApplyPipelines {
    async fn stage_requirements(
        &self,
        receipt: EntityAccessReceipt<ViewAccessLevel>,
    ) -> Result<Vec<crm_core::pipelines::requirements::StageRequirement>, PipelineError> {
        self.inner.stage_requirements(receipt).await
    }
    async fn set_stage_requirement(
        &self,
        receipt: EntityAccessReceipt<EditAccessLevel>,
        rule: crm_core::pipelines::requirements::StageRequirement,
    ) -> Result<(), PipelineError> {
        self.inner.set_stage_requirement(receipt, rule).await
    }
    async fn view_positions(
        &self,
        receipt: EntityAccessReceipt<ViewAccessLevel>,
        view: databases_types::ViewId,
    ) -> Result<Vec<databases_core::models::CardPosition>, PipelineError> {
        self.inner.view_positions(receipt, view).await
    }
    async fn create(
        &self,
        team: CrmTeamReceipt<MemberTeamRole>,
        input: crm_core::pipelines::CreatePipeline,
    ) -> Result<crm_core::pipelines::AccessiblePipeline, PipelineError> {
        self.inner.create(team, input).await
    }
    async fn list(
        &self,
        team: CrmTeamReceipt<MemberTeamRole>,
    ) -> Result<Vec<crm_core::pipelines::AccessiblePipeline>, PipelineError> {
        self.inner.list(team).await
    }
    async fn trashed(
        &self,
        team: CrmTeamReceipt<MemberTeamRole>,
    ) -> Result<Vec<crm_core::pipelines::AccessiblePipeline>, PipelineError> {
        self.inner.trashed(team).await
    }
    async fn entries(
        &self,
        viewer: &MacroUserIdStr<'static>,
        record_type: PipelineRecordType,
        records: &[Uuid],
    ) -> Result<Vec<crm_core::pipelines::PipelineEntry>, PipelineError> {
        self.inner.entries(viewer, record_type, records).await
    }
    async fn rows_referencing(
        &self,
        viewer: &MacroUserIdStr<'static>,
        kind: databases_types::EntityKind,
        entity_ids: &[String],
    ) -> Result<Vec<crm_core::pipelines::PipelineRowReference>, PipelineError> {
        self.inner.rows_referencing(viewer, kind, entity_ids).await
    }
    async fn get(
        &self,
        receipt: EntityAccessReceipt<ViewAccessLevel>,
    ) -> Result<crm_core::pipelines::AccessiblePipeline, PipelineError> {
        self.inner.get(receipt).await
    }
    async fn table(
        &self,
        receipt: EntityAccessReceipt<ViewAccessLevel>,
    ) -> Result<databases_core::models::TableDetail, PipelineError> {
        self.inner.table(receipt).await
    }
    async fn rows(
        &self,
        receipt: EntityAccessReceipt<ViewAccessLevel>,
        after: Option<databases_types::RowId>,
    ) -> Result<databases_core::storage::StorageRows, PipelineError> {
        self.inner.rows(receipt, after).await
    }
    async fn query_rows(
        &self,
        receipt: EntityAccessReceipt<ViewAccessLevel>,
        query: databases_core::storage::StorageRowsQuery,
    ) -> Result<databases_core::storage::StorageRows, PipelineError> {
        self.inner.query_rows(receipt, query).await
    }
    async fn read_stored_rows(
        &self,
        receipt: EntityAccessReceipt<ViewAccessLevel>,
        rows: &[databases_types::RowId],
    ) -> Result<Vec<databases_core::storage::StorageRow>, PipelineError> {
        self.inner.read_stored_rows(receipt, rows).await
    }
    async fn read_rows(
        &self,
        receipt: EntityAccessReceipt<ViewAccessLevel>,
        rows: &[databases_types::RowId],
    ) -> Result<Vec<databases_core::storage::StorageRow>, PipelineError> {
        self.inner.read_rows(receipt, rows).await
    }
    async fn record_rows(
        &self,
        receipt: EntityAccessReceipt<ViewAccessLevel>,
        records: &[Uuid],
    ) -> Result<Vec<crm_core::pipelines::PipelineReference>, PipelineError> {
        self.inner.record_rows(receipt, records).await
    }
    async fn record_previews(
        &self,
        receipt: EntityAccessReceipt<ViewAccessLevel>,
        records: &[Uuid],
    ) -> Result<Vec<crm_core::pipelines::records::PipelineRecord>, PipelineError> {
        self.inner.record_previews(receipt, records).await
    }
    async fn row_records(
        &self,
        receipt: EntityAccessReceipt<ViewAccessLevel>,
        rows: &[&databases_core::storage::StorageRow],
    ) -> Result<Vec<crm_core::pipelines::records::PipelineRecord>, PipelineError> {
        self.inner.row_records(receipt, rows).await
    }
    async fn ranked_row_records(
        &self,
        receipt: EntityAccessReceipt<ViewAccessLevel>,
        rows: &[&databases_core::storage::StorageRow],
    ) -> Result<crm_core::pipelines::records::RankedPipelineRecords, PipelineError> {
        self.inner.ranked_row_records(receipt, rows).await
    }
    async fn entry_records(
        &self,
        viewer: &MacroUserIdStr<'static>,
        record_type: PipelineRecordType,
        entries: &[crm_core::pipelines::PipelineEntry],
    ) -> Result<Vec<crm_core::pipelines::records::PipelineRecord>, PipelineError> {
        self.inner.entry_records(viewer, record_type, entries).await
    }
    async fn apply_ops(
        &self,
        receipt: EntityAccessReceipt<EditAccessLevel>,
        acting_bot: Option<bot_id::BotId>,
        batch: databases_core::models::OpBatch,
    ) -> Result<databases_core::models::AppliedOps, PipelineError> {
        let concurrent = self.before_apply.lock().unwrap().take();
        if let Some(concurrent) = concurrent {
            self.inner
                .apply_ops(receipt.clone(), None, concurrent)
                .await
                .unwrap();
        }
        self.inner.apply_ops(receipt, acting_bot, batch).await
    }
    async fn rename(
        &self,
        receipt: EntityAccessReceipt<EditAccessLevel>,
        name: String,
    ) -> Result<(), PipelineError> {
        self.inner.rename(receipt, name).await
    }
    async fn share(
        &self,
        receipt: EntityAccessReceipt<OwnerAccessLevel>,
        sharing: PipelineSharing,
    ) -> Result<(), PipelineError> {
        self.inner.share(receipt, sharing).await
    }
    async fn share_permissions(
        &self,
        receipt: EntityAccessReceipt<EditAccessLevel>,
    ) -> Result<permissions_types::share_permission::SharePermissionV2, PipelineError> {
        self.inner.share_permissions(receipt).await
    }
    async fn update_share_permissions(
        &self,
        receipt: EntityAccessReceipt<EditAccessLevel>,
        request: permissions_types::share_permission::UpdateSharePermissionRequestV2,
    ) -> Result<permissions_types::share_permission::SharePermissionV2, PipelineError> {
        self.inner.update_share_permissions(receipt, request).await
    }
    async fn set_trashed(
        &self,
        receipt: EntityAccessReceipt<OwnerAccessLevel>,
        trashed: bool,
    ) -> Result<(), PipelineError> {
        self.inner.set_trashed(receipt, trashed).await
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn edit_sort_refuses_concurrent_view_change_without_overwriting_it(pool: PgPool) {
    let Fixture {
        workflows,
        pipelines: pipeline_service,
        crm,
        access,
        ..
    } = fixture(&pool).await;
    let sales = sales(&workflows, PipelineSharing::Private).await;
    let id = sales.pipeline.pipeline.id;
    let table_id = sales.pipeline.pipeline.table_id;
    let stage_id = sales.field("Stage").unwrap().id;
    let saved_view = Uuid::now_v7();
    let initial_filter = json!({
        "conjunction": "and",
        "conditions": [{
            "kind": "condition",
            "column": stage_id,
            "test": {"kind": "presence", "operator": "isNotEmpty"}
        }]
    });
    let concurrent_filter = json!({
        "conjunction": "and",
        "conditions": [{
            "kind": "condition",
            "column": stage_id,
            "test": {"kind": "presence", "operator": "isEmpty"}
        }]
    });

    let edit_receipt = access
        .generate_entity_access_receipt::<EditAccessLevel>(
            &MacroUserIdStr::parse_from_str(OWNER).unwrap(),
            None,
            &id.to_string(),
            EntityType::CrmPipeline,
        )
        .await
        .unwrap();
    let create_view: databases_core::models::OpBatch = serde_json::from_value(json!({
        "ops": [{
            "kind": "view",
            "table": table_id,
            "view": saved_view,
            "change": {
                "kind": "create",
                "view": {
                    "name": "Active",
                    "query": {"filter": initial_filter, "sort": []},
                    "layout": {"kind": "table", "columns": []}
                }
            }
        }]
    }))
    .unwrap();
    pipeline_service
        .apply_ops(edit_receipt, None, create_view)
        .await
        .unwrap();

    // Another editor changes the saved view's filter between edit's overview read and apply.
    let concurrent_batch: databases_core::models::OpBatch = serde_json::from_value(json!({
        "ops": [{
            "kind": "view",
            "table": table_id,
            "view": saved_view,
            "change": {
                "kind": "update",
                "query": {"filter": concurrent_filter, "sort": []}
            }
        }]
    }))
    .unwrap();
    let racing_pipelines = Arc::new(BeforeApplyPipelines {
        inner: pipeline_service.clone(),
        before_apply: Mutex::new(Some(concurrent_batch)),
    });
    let racing_workflows = Arc::new(PipelineWorkflowServiceImpl::new(
        racing_pipelines,
        crm.clone(),
        access.clone(),
    ));
    let authorization = MacroAuthorizationState::new(Arc::new(MacroAuthorizationServiceImpl::new(
        OwnerToken,
        InternalAuthConfig {
            api_key: "test-only".into(),
            default_user_id: None,
        },
        NoBotAuthorizer,
        NoUserApiKeyAuthorizer,
    )));
    let app = Router::new().nest(
        "/crm",
        Router::new()
            .nest(
                "/pipelines",
                pipelines::router(PipelineRouterState {
                    service: pipeline_service,
                    access: access.clone(),
                    authorization: authorization.clone(),
                }),
            )
            .merge(pipeline_workflows::router(PipelineWorkflowRouterState {
                workflows: racing_workflows.clone(),
                transfer: Arc::new(CrmTransferServiceImpl::new(
                    racing_workflows,
                    CrmTransferRecords::new(crm, access),
                    SavedFiles::default(),
                )),
                authorization,
            })),
    );

    // The /edit call does not pass baseVersions; edit must guard the view using its read version.
    let sort_body = json!({
        "viewSort": {
            "viewId": saved_view,
            "sort": [{"field": "Stage", "direction": "descending"}]
        }
    });
    let (status, conflict) = call(
        &app,
        "POST",
        &format!("/crm/pipelines/{id}/edit"),
        Some(sort_body.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{conflict}");

    let (status, after_conflict) =
        call(&app, "GET", &format!("/crm/pipelines/{id}/table"), None).await;
    assert_eq!(status, StatusCode::OK, "{after_conflict}");
    let preserved = after_conflict["views"]
        .as_array()
        .unwrap()
        .iter()
        .find(|view| view["id"] == json!(saved_view))
        .unwrap();
    assert_eq!(
        preserved["query"],
        json!({"filter": concurrent_filter, "sort": []})
    );

    // Retrying with no concurrent write succeeds and keeps the concurrent editor's filter.
    let (status, retried) = call(
        &app,
        "POST",
        &format!("/crm/pipelines/{id}/edit"),
        Some(sort_body),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{retried}");
    let (status, after_retry) =
        call(&app, "GET", &format!("/crm/pipelines/{id}/table"), None).await;
    assert_eq!(status, StatusCode::OK, "{after_retry}");
    let updated = after_retry["views"]
        .as_array()
        .unwrap()
        .iter()
        .find(|view| view["id"] == json!(saved_view))
        .unwrap();
    assert_eq!(
        updated["query"],
        json!({
            "filter": concurrent_filter,
            "sort": [{"column": stage_id, "direction": "descending"}]
        })
    );
}
