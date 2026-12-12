use permissions_types::share_permission::{SharePermissionV2, UpdateSharePermissionRequestV2};
use soup_types::crm_company::SoupCrmCompany;
use {::crm_core::auth::CrmTeamReceipt, ::crm_core::pipelines::*};
use {
    databases_core::models::AppliedOps, databases_core::models::OpBatch,
    databases_core::models::RowId, databases_core::models::TableDetail,
    databases_core::storage::StorageRow, databases_core::storage::StorageRows,
    databases_core::storage::StorageRowsQuery,
};
use {
    entity_access_core::models::EditAccessLevel, entity_access_core::models::MemberTeamRole,
    entity_access_core::models::OwnerAccessLevel, entity_access_core::models::ViewAccessLevel,
};

use super::*;

#[tokio::test]
async fn crm_edit_mutations_require_an_authenticated_actor() {
    let schema = crate::build_schema();
    let company = "b6ed8d66-e5ed-4656-9130-2abfaf7a7ba0";
    let source = "71825bff-4ec8-4334-84a6-0bdf9fbc6b34";
    for field in [
        format!(
            r#"setCrmCompanyLogo(input: {{companyId: "{company}", fileId: null}}) {{ companyId }}"#
        ),
        format!(
            r#"renameCrmCompany(input: {{companyId: "{company}", name: "New"}}) {{ companyId }}"#
        ),
        format!(
            r#"editCrmCompanyDomain(input: {{companyId: "{company}", change: ADD, domain: "example.org"}}) {{ companyId }}"#
        ),
        format!(
            r#"commitCrmMerge(input: {{recordType: COMPANY, survivorId: "{company}", sourceIds: ["{source}"], revision: "rev", requestKey: "{source}", sharingRules: KEEP}}) {{ survivorId }}"#
        ),
        format!(
            r#"insertCrmPipelineRows(input: {{pipelineId: "{company}", tableId: "{source}", rows: [], optionGroups: []}}) {{ rowIds }}"#
        ),
    ] {
        let response = schema.execute(format!("mutation {{ {field} }}")).await;
        assert_eq!(response.errors.len(), 1);
        assert_eq!(response.errors[0].message, "authentication required");
    }
}

#[tokio::test]
async fn crm_create_mutations_require_authentication_and_team_membership() {
    let schema = crate::build_schema();
    for field in ["createCrmCompany", "createCrmContact"] {
        let mutation = format!(
            r#"mutation {{ {field}(input: {{requestId: "b6ed8d66-e5ed-4656-9130-2abfaf7a7ba0", name: "Draft"}}) {{ recordId }} }}"#
        );
        let anonymous = schema.execute(mutation.as_str()).await;
        assert_eq!(anonymous.errors.len(), 1);
        assert_eq!(anonymous.errors[0].message, "authentication required");

        let request = async_graphql::Request::new(mutation)
            .data(MacroUserIdStr::parse_from_str(VALID_USER_ID).unwrap())
            .data(graphql_crm::CrmMutationContext::new(
                Arc::new(::crm_core::service::NoOpCrmService),
                Arc::new(NoOpEntityAccessService),
            ));
        let no_team = schema.execute(request).await;
        assert_eq!(no_team.errors.len(), 1);
        assert_eq!(
            no_team.errors[0].extensions.as_ref().unwrap().get("code"),
            Some(&async_graphql::Value::from("FORBIDDEN"))
        );
    }
}

/// Records the records it is asked about; every other use case is out of scope.
#[derive(Default)]
struct RecordingPipelines {
    asked: Mutex<Vec<(PipelineRecordType, Vec<Uuid>)>>,
}

impl PipelineService for RecordingPipelines {
    async fn stage_requirements(
        &self,
        _: EntityAccessReceipt<ViewAccessLevel>,
    ) -> Result<Vec<requirements::StageRequirement>, PipelineError> {
        unimplemented!()
    }
    async fn set_stage_requirement(
        &self,
        _: EntityAccessReceipt<EditAccessLevel>,
        _: requirements::StageRequirement,
    ) -> Result<(), PipelineError> {
        unimplemented!()
    }
    async fn view_positions(
        &self,
        _: EntityAccessReceipt<ViewAccessLevel>,
        _: databases_core::models::ViewId,
    ) -> Result<Vec<databases_core::models::CardPosition>, PipelineError> {
        unimplemented!()
    }
    async fn create(
        &self,
        _: CrmTeamReceipt<MemberTeamRole>,
        _: CreatePipeline,
    ) -> Result<AccessiblePipeline, PipelineError> {
        unimplemented!()
    }
    async fn list(
        &self,
        _: CrmTeamReceipt<MemberTeamRole>,
    ) -> Result<Vec<AccessiblePipeline>, PipelineError> {
        unimplemented!()
    }
    async fn trashed(
        &self,
        _: CrmTeamReceipt<MemberTeamRole>,
    ) -> Result<Vec<AccessiblePipeline>, PipelineError> {
        unimplemented!()
    }
    async fn entries(
        &self,
        _: &MacroUserIdStr<'static>,
        record_type: PipelineRecordType,
        records: &[Uuid],
    ) -> Result<Vec<PipelineEntry>, PipelineError> {
        self.asked
            .lock()
            .unwrap()
            .push((record_type, records.to_vec()));
        Ok(Vec::new())
    }
    async fn rows_referencing(
        &self,
        _: &MacroUserIdStr<'static>,
        _: databases_types::EntityKind,
        _: &[String],
    ) -> Result<Vec<PipelineRowReference>, PipelineError> {
        unimplemented!()
    }
    async fn get(
        &self,
        _: EntityAccessReceipt<ViewAccessLevel>,
    ) -> Result<AccessiblePipeline, PipelineError> {
        unimplemented!()
    }
    async fn table(
        &self,
        _: EntityAccessReceipt<ViewAccessLevel>,
    ) -> Result<TableDetail, PipelineError> {
        unimplemented!()
    }
    async fn rows(
        &self,
        _: EntityAccessReceipt<ViewAccessLevel>,
        _: Option<RowId>,
    ) -> Result<StorageRows, PipelineError> {
        unimplemented!()
    }
    async fn query_rows(
        &self,
        _: EntityAccessReceipt<ViewAccessLevel>,
        _: StorageRowsQuery,
    ) -> Result<StorageRows, PipelineError> {
        unimplemented!()
    }
    async fn read_stored_rows(
        &self,
        _: EntityAccessReceipt<ViewAccessLevel>,
        _: &[RowId],
    ) -> Result<Vec<StorageRow>, PipelineError> {
        unimplemented!()
    }
    async fn read_rows(
        &self,
        _: EntityAccessReceipt<ViewAccessLevel>,
        _: &[RowId],
    ) -> Result<Vec<StorageRow>, PipelineError> {
        unimplemented!()
    }
    async fn record_rows(
        &self,
        _: EntityAccessReceipt<ViewAccessLevel>,
        _: &[Uuid],
    ) -> Result<Vec<PipelineReference>, PipelineError> {
        unimplemented!()
    }
    async fn record_previews(
        &self,
        _: EntityAccessReceipt<ViewAccessLevel>,
        _: &[Uuid],
    ) -> Result<Vec<records::PipelineRecord>, PipelineError> {
        unimplemented!()
    }
    async fn row_records(
        &self,
        _: EntityAccessReceipt<ViewAccessLevel>,
        _: &[&StorageRow],
    ) -> Result<Vec<records::PipelineRecord>, PipelineError> {
        unimplemented!()
    }
    async fn entry_records(
        &self,
        _: &MacroUserIdStr<'static>,
        _: PipelineRecordType,
        _: &[PipelineEntry],
    ) -> Result<Vec<records::PipelineRecord>, PipelineError> {
        unimplemented!()
    }
    async fn apply_ops(
        &self,
        _: EntityAccessReceipt<EditAccessLevel>,
        _: Option<bot_id::BotId>,
        _: OpBatch,
    ) -> Result<AppliedOps, PipelineError> {
        unimplemented!()
    }
    async fn rename(
        &self,
        _: EntityAccessReceipt<EditAccessLevel>,
        _: String,
    ) -> Result<(), PipelineError> {
        unimplemented!()
    }
    async fn share(
        &self,
        _: EntityAccessReceipt<OwnerAccessLevel>,
        _: PipelineSharing,
    ) -> Result<(), PipelineError> {
        unimplemented!()
    }
    async fn share_permissions(
        &self,
        _: EntityAccessReceipt<EditAccessLevel>,
    ) -> Result<SharePermissionV2, PipelineError> {
        unimplemented!()
    }
    async fn update_share_permissions(
        &self,
        _: EntityAccessReceipt<EditAccessLevel>,
        _: UpdateSharePermissionRequestV2,
    ) -> Result<SharePermissionV2, PipelineError> {
        unimplemented!()
    }
    async fn set_trashed(
        &self,
        _: EntityAccessReceipt<OwnerAccessLevel>,
        _: bool,
    ) -> Result<(), PipelineError> {
        unimplemented!()
    }
}

fn soup_crm_company(id: Uuid) -> SoupItem<()> {
    SoupItem::CrmCompany(SoupCrmCompany {
        id,
        team_id: Uuid::from_u128(7),
        name: Some("Acme".to_string()),
        description: Some("Builds anvils.".to_string()),
        icon_url: Some("https://example.com/logo.png".to_string()),
        custom_logo_file_id: None,
        email_sync: true,
        hidden: false,
        private: false,
        created_at: Default::default(),
        updated_at: Default::default(),
        viewed_at: None,
        domains: Vec::new(),
        extra: (),
    })
}

#[tokio::test]
async fn a_soup_crm_company_resolves_its_pipeline_entries() {
    let harness = harness();
    let id = Uuid::from_u128(42);
    harness
        .soup_service
        .set_raw_response(vec![soup_crm_company(id)]);
    let pipelines = Arc::new(RecordingPipelines::default());
    let viewer = MacroUserIdStr::parse_from_str(VALID_USER_ID).unwrap();
    let response = harness
        .schema
        .execute(
            harness
                .request(
                    &format!(
                        r#"{{ user {{ soup(input: {{ initial: {{ filters: {{ crmCompanyFilter: {{ literal: {{ id: "{id}" }} }} }} }} }}) {{
                            items {{ ... on GraphqlSoupCrmCompany {{
                                __typename id name description iconUrl
                                pipelineEntries {{ id cells {{ column {{ name }} }} }}
                            }} }}
                        }} }} }}"#
                    ),
                    authenticated_parts(),
                )
                .data(graphql_crm::pipeline_entries_loader(
                    graphql_crm::CrmGraphqlContext::new(pipelines.clone()),
                    viewer,
                )),
        )
        .await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let data = response.data.into_json().unwrap();
    let company = &data["user"]["soup"]["items"][0];
    assert_eq!(company["__typename"], "GraphqlSoupCrmCompany");
    assert_eq!(company["id"], id.to_string());
    assert_eq!(company["description"], "Builds anvils.");
    assert_eq!(company["iconUrl"], "https://example.com/logo.png");
    assert_eq!(company["pipelineEntries"], serde_json::json!([]));
    assert_eq!(
        *pipelines.asked.lock().unwrap(),
        vec![(PipelineRecordType::Company, vec![id])]
    );
}

mod archived_company;
