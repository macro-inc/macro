//! HubSpot CRM imports: read the portal, convert it into the shared CRM
//! inventory, and plan and write it through `crm_workspace`.

use crate::service::ImportMcpTools;
use import_notion_core::ports::NotionConnections;
use integrations_core::service::McpConnectionsService;
use macro_user_id::user_id::MacroUserIdStr;

use super::ImportServiceImpl;
use super::crm_workspace::CrmKinds;
use super::workspace::run::JobControl;
use crate::models::{CrmReport, ImportEntity, ScanCounts};
use crate::ports::{
    CanonicalImportRepo, EntityCreator, ImportError, ImportRepo, NotionPlanRepo, NotionRunRepo,
    Result, SlackWorkspaceSource, WorkspaceWriter, WrittenObjects,
};

pub(in crate::service) mod plan;

#[cfg(test)]
use {
    super::crm_workspace::{CrmMeta, CrmObject, PlanSummary},
    crate::models::{CrmLoss, ImportKind, ImportStatus},
    crate::ports::{CrmImportWriter, DealOutcome, NewCrmContact, NewDealEntry},
    std::collections::HashMap,
    uuid::Uuid,
};

#[cfg(test)]
mod test;

const NOT_AVAILABLE: ImportError = ImportError::NotReady("HubSpot imports are not available here.");

impl<R, S, C, W, N> ImportServiceImpl<R, S, C, W, N>
where
    R: ImportRepo + CanonicalImportRepo + NotionPlanRepo + NotionRunRepo + WrittenObjects + Clone,
    S: McpConnectionsService,
    S::Tools: ImportMcpTools<ImportServiceImpl<R, S, C, W, N>>,
    C: EntityCreator + WorkspaceWriter,
    W: SlackWorkspaceSource,
    N: NotionConnections,
{
    /// Refuse when the user has not connected HubSpot.
    pub(super) async fn check_hubspot_connected(
        &self,
        user: &MacroUserIdStr<'static>,
    ) -> Result<()> {
        let reader = self.hubspot.as_ref().ok_or(NOT_AVAILABLE)?;
        if !reader.connected(user).await? {
            return Err(import_hubspot_core::HubspotError::NotConnected.into());
        }
        Ok(())
    }

    #[tracing::instrument(name = "import.hubspot.plan", skip_all, fields(portal, rows), err)]
    pub(super) async fn plan_hubspot(
        &self,
        user: &MacroUserIdStr<'static>,
        control: &JobControl,
    ) -> Result<()> {
        let reader = self.hubspot.clone().ok_or(NOT_AVAILABLE)?;
        let job = control.job_id();
        self.plan_crm(user, control, CrmKinds::HUBSPOT, |counts| async move {
            let found = reader
                .inventory(user, &job, &|read| {
                    let records = read.companies + read.contacts + read.deals;
                    counts.send_replace(ScanCounts {
                        pages: u32::try_from(records).unwrap_or(u32::MAX),
                        data_sources: 0,
                    });
                })
                .await;
            drop(counts);
            let found = found?;
            tracing::Span::current().record("portal", found.portal.id);
            Ok((plan::inventory(&found), None))
        })
        .await
    }

    test_visible! {
    pub(super) async fn write_hubspot(
        &self,
        user: &MacroUserIdStr<'static>,
        review: uuid::Uuid,
        control: &JobControl,
    ) -> Result<usize> {
        self.write_crm(user, review, control, CrmKinds::HUBSPOT)
            .await
    }
    }
}

/// The review card's HubSpot section, from the current plan's rows.
pub(in crate::service) fn report<'a>(
    review: Option<uuid::Uuid>,
    rows: impl IntoIterator<Item = &'a ImportEntity>,
) -> Option<CrmReport> {
    super::crm_workspace::report(review, rows, CrmKinds::HUBSPOT)
}

/// Withdraws the HubSpot section's planned losses the write did not incur.
pub(in crate::service) fn withdraw_kept_companies<'a>(
    report: &mut CrmReport,
    review: Option<uuid::Uuid>,
    rows: impl IntoIterator<Item = &'a ImportEntity>,
    created: &std::collections::HashSet<uuid::Uuid>,
) {
    super::crm_workspace::withdraw_kept_companies(report, review, rows, created, CrmKinds::HUBSPOT);
}
