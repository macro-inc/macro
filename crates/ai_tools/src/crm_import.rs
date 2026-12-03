//! CRM imports' writes, through the CRM's own record and
//! pipeline services as Macro AI acting for the importing user.

use std::sync::Arc;

use bot_id::BotId;
use crm::domain::crm_transfer::TransferError;
use crm::domain::import_requests::{ImportRecordKind, ImportRequest};
use crm::domain::model::CrmError;
use crm::domain::pipeline_workflows::WorkflowError;
use crm::domain::pipelines::PipelineError;
use crm::domain::record_import::{
    CrmRecordImports, ImportTarget, Imported, ImportedDeal, ImportedOutcome, Requested, Resolved,
};
use databases::domain::models::Viewer;
use import::domain::ports::{
    CrmContended, CrmCreateRequest, CrmCreated, CrmImportWriter, CrmMatch, CrmMember,
    CrmRecordKind, CrmRequested, CrmResolved, CrmTarget, CrmTeam, DealOutcome, NewCrmContact,
    NewCrmNote, NewDealEntry, WorkspaceWriter,
};
use macro_user_id::user_id::MacroUserIdStr;
use uuid::Uuid;

use crate::tool_context::{
    ToolCrmToolContext, ToolEntityAccessService, ToolEntityCreator, ToolPipelineToolContext,
    ToolPipelineWorkflows,
};

/// [`CrmImportWriter`] over the team CRM.
pub struct CrmRecordWriter {
    records: CrmRecordImports<
        crate::tool_context::ToolCrmService,
        ToolEntityAccessService,
        ToolPipelineWorkflows,
    >,
    /// The team roster owners are matched against.
    roster: Arc<ToolEntityCreator>,
    actor: BotId,
}

impl CrmRecordWriter {
    /// Writes through the CRM tools' records and the pipeline tools' workflows.
    pub fn new(
        crm: &ToolCrmToolContext,
        pipelines: &ToolPipelineToolContext,
        roster: Arc<ToolEntityCreator>,
    ) -> Self {
        Self {
            records: CrmRecordImports::new(
                crm.service.clone(),
                crm.entity_access_service.clone(),
                pipelines.service.clone(),
            ),
            roster,
            actor: pipelines.actor,
        }
    }

    fn viewer(&self, user: &MacroUserIdStr<'static>) -> Viewer {
        Viewer {
            user_id: user.clone(),
            acting_bot: Some(self.actor),
        }
    }
}

#[async_trait::async_trait]
impl CrmImportWriter for CrmRecordWriter {
    async fn crm_team(&self, user: &MacroUserIdStr<'static>) -> anyhow::Result<Option<CrmTeam>> {
        let Some(team_id) = self.records.crm_team(&self.viewer(user)).await? else {
            return Ok(None);
        };
        let members = self
            .roster
            .team_members(user)
            .await?
            .into_iter()
            .map(|member| CrmMember {
                email: member.email.to_lowercase(),
                user_id: member.user_id.as_ref().to_owned(),
            })
            .collect();
        Ok(Some(CrmTeam { team_id, members }))
    }

    fn company_domain(&self, raw: &str) -> Option<String> {
        crm::domain::record_import::company_domain(raw)
    }

    fn supports_currency(&self, code: &str) -> bool {
        crm::domain::record_import::supports_currency(code)
    }

    async fn company_by_domain(
        &self,
        user: &MacroUserIdStr<'static>,
        team: Uuid,
        domain: &str,
    ) -> anyhow::Result<CrmMatch> {
        Ok(
            match self
                .records
                .company_by_domain(&self.viewer(user), team, domain)
                .await
            {
                Ok(Some(id)) => CrmMatch::Existing(id),
                Ok(None) => CrmMatch::Missing,
                Err(error) if error.team_changed() => CrmMatch::TeamChanged,
                Err(error) => return Err(crm_error(error)),
            },
        )
    }

    async fn create_company(
        &self,
        user: &MacroUserIdStr<'static>,
        name: &str,
        domain: Option<&str>,
        request: CrmCreateRequest,
    ) -> anyhow::Result<CrmCreated> {
        created(
            self.records
                .create_company(&self.viewer(user), name, domain, import_request(request))
                .await,
        )
    }

    async fn contact_by_email(
        &self,
        user: &MacroUserIdStr<'static>,
        team: Uuid,
        email: &str,
    ) -> anyhow::Result<CrmMatch> {
        Ok(
            match self
                .records
                .contact_by_email(&self.viewer(user), team, email)
                .await
            {
                Ok(Some(id)) => CrmMatch::Existing(id),
                Ok(None) => CrmMatch::Missing,
                Err(error) if error.team_changed() => CrmMatch::TeamChanged,
                Err(error) => return Err(crm_error(error)),
            },
        )
    }

    async fn create_contact(
        &self,
        user: &MacroUserIdStr<'static>,
        contact: &NewCrmContact,
        request: CrmCreateRequest,
    ) -> anyhow::Result<CrmCreated> {
        created(
            self.records
                .create_contact(
                    &self.viewer(user),
                    &contact.name,
                    &contact.emails,
                    contact.company,
                    import_request(request),
                )
                .await,
        )
    }

    async fn create_deal_pipeline(
        &self,
        user: &MacroUserIdStr<'static>,
        name: &str,
        stages: &[String],
        request: CrmCreateRequest,
    ) -> anyhow::Result<CrmCreated> {
        created(
            self.records
                .create_deal_pipeline(&self.viewer(user), name, stages, import_request(request))
                .await,
        )
    }

    async fn deal_entries(
        &self,
        user: &MacroUserIdStr<'static>,
        pipeline: Uuid,
        company: Uuid,
    ) -> anyhow::Result<std::collections::HashMap<String, Uuid>> {
        Ok(self
            .records
            .deal_entries(&self.viewer(user), pipeline, company)
            .await?)
    }

    async fn add_deal_entry(
        &self,
        user: &MacroUserIdStr<'static>,
        pipeline: Uuid,
        deal: &NewDealEntry,
        request: CrmCreateRequest,
    ) -> anyhow::Result<CrmCreated> {
        let entry = ImportedDeal {
            company: deal.company,
            name: deal.name.clone(),
            stage: deal.stage.clone(),
            outcome: match deal.outcome {
                DealOutcome::Open => ImportedOutcome::Open,
                DealOutcome::Won => ImportedOutcome::Won,
                DealOutcome::Lost => ImportedOutcome::Lost,
            },
            amount: deal.amount.zip(deal.currency.clone()),
            close_date: deal.close_date.clone(),
            owner: deal.owner.clone(),
            link: deal.link.clone(),
        };
        created(
            self.records
                .add_deal_entry(
                    &self.viewer(user),
                    pipeline,
                    &entry,
                    import_request(request),
                )
                .await,
        )
    }

    async fn create_note(
        &self,
        user: &MacroUserIdStr<'static>,
        note: &NewCrmNote,
        request: CrmCreateRequest,
    ) -> anyhow::Result<CrmCreated> {
        // As for every CRM create: the request's team must still be the
        // user's, and they must still have its CRM.
        if self.records.crm_team(&self.viewer(user)).await? != Some(request.team()) {
            return Ok(CrmCreated::TeamChanged);
        }
        let id = request.as_uuid();
        Ok(match self.roster.create_crm_note(user, id, note).await? {
            true => CrmCreated::Created(id),
            false => CrmCreated::Replayed(id),
        })
    }

    async fn requested(
        &self,
        user: &MacroUserIdStr<'static>,
        kind: CrmRecordKind,
        request: CrmCreateRequest,
        pipeline: Option<Uuid>,
    ) -> anyhow::Result<CrmRequested> {
        let kind = match kind {
            CrmRecordKind::Company => ImportRecordKind::Company,
            CrmRecordKind::Contact => ImportRecordKind::Contact,
            CrmRecordKind::DealEntry => ImportRecordKind::DealEntry,
        };
        Ok(
            match self
                .records
                .requested(&self.viewer(user), kind, import_request(request), pipeline)
                .await
            {
                Ok(Requested::Fresh) => CrmRequested::Fresh,
                Ok(Requested::Unfinished(id)) => CrmRequested::Unfinished(id),
                Ok(Requested::Made(id)) => CrmRequested::Made(id),
                Ok(Requested::Unavailable) => CrmRequested::Unavailable,
                Err(error) if error.team_changed() => CrmRequested::TeamChanged,
                Err(error) => return Err(crm_error(error)),
            },
        )
    }

    async fn resolve(
        &self,
        user: &MacroUserIdStr<'static>,
        team: Uuid,
        target: CrmTarget,
    ) -> anyhow::Result<CrmResolved> {
        let target = match target {
            CrmTarget::Company(id) => ImportTarget::Company(id),
            CrmTarget::Contact(id) => ImportTarget::Contact(id),
            CrmTarget::Pipeline(id) => ImportTarget::Pipeline(id),
            CrmTarget::DealEntry { pipeline, entry } => ImportTarget::DealEntry {
                pipeline,
                row: entry,
            },
        };
        Ok(
            match self.records.resolve(&self.viewer(user), team, target).await {
                Ok(Resolved::Live(id)) => CrmResolved::Live(id),
                Ok(Resolved::Unavailable) => CrmResolved::Unavailable,
                Err(error) if error.team_changed() => CrmResolved::TeamChanged,
                Err(error) => return Err(crm_error(error)),
            },
        )
    }
}

fn import_request(request: CrmCreateRequest) -> ImportRequest {
    ImportRequest {
        team_id: request.team(),
        id: request.as_uuid(),
    }
}

/// A CRM create's result as the import port reads it: a refusal because the
/// user's team changed is a typed answer, so the import reports it as such.
fn created(imported: Result<Imported, TransferError>) -> anyhow::Result<CrmCreated> {
    Ok(match imported {
        Ok(Imported::Created(id)) => CrmCreated::Created(id),
        Ok(Imported::Replayed(id)) => CrmCreated::Replayed(id),
        Ok(Imported::Resumed(id)) => CrmCreated::Resumed(id),
        Ok(Imported::Matched(id)) => CrmCreated::Matched(id),
        Ok(Imported::Unavailable) => CrmCreated::Unavailable,
        Err(error) if error.team_changed() => CrmCreated::TeamChanged,
        Err(error) => return Err(crm_error(error)),
    })
}

/// CRM's error as the import reads it: contention becomes the port's typed
/// [`CrmContended`], so the import can tell it from other CRM failures.
fn crm_error(error: TransferError) -> anyhow::Error {
    let contended = matches!(
        &error,
        TransferError::Crm(CrmError::Contended)
            | TransferError::Workflow(WorkflowError::Crm(CrmError::Contended))
            | TransferError::Workflow(WorkflowError::Pipeline(PipelineError::Crm(
                CrmError::Contended
            )))
    );
    if contended {
        CrmContended.into()
    } else {
        error.into()
    }
}
