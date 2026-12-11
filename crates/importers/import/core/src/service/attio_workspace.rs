//! Attio CRM imports: read the workspace through Attio's REST API on the
//! user's Attio connection, convert it into the shared CRM inventory, and
//! plan and write it through `crm_workspace`.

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
use crate::service::ImportMcpTools;

pub(in crate::service) mod plan;

#[cfg(test)]
mod test;

const NOT_AVAILABLE: ImportError = ImportError::NotReady("Attio imports are not available here.");

impl<R, S, C, W, N> ImportServiceImpl<R, S, C, W, N>
where
    R: ImportRepo + CanonicalImportRepo + NotionPlanRepo + NotionRunRepo + WrittenObjects + Clone,
    S: McpConnectionsService,
    S::Tools: ImportMcpTools<ImportServiceImpl<R, S, C, W, N>>,
    C: EntityCreator + WorkspaceWriter,
    W: SlackWorkspaceSource,
    N: NotionConnections,
{
    /// Refuse when the user has not connected Attio.
    pub(super) async fn check_attio_connected(&self, user: &MacroUserIdStr<'static>) -> Result<()> {
        let reader = self.attio.as_ref().ok_or(NOT_AVAILABLE)?;
        if !reader.connected(user).await? {
            return Err(import_attio_core::AttioError::NotConnected.into());
        }
        Ok(())
    }

    #[tracing::instrument(name = "import.attio.plan", skip_all, fields(workspace, rows), err)]
    pub(super) async fn plan_attio(
        &self,
        user: &MacroUserIdStr<'static>,
        control: &JobControl,
    ) -> Result<()> {
        let reader = self.attio.clone().ok_or(NOT_AVAILABLE)?;
        let job = control.job_id();
        self.plan_crm(user, control, CrmKinds::ATTIO, |counts| async move {
            let found = reader
                .read(user, &job, &|read| {
                    let records = read.companies + read.people + read.deals;
                    counts.send_replace(ScanCounts {
                        pages: u32::try_from(records).unwrap_or(u32::MAX),
                        data_sources: 0,
                    });
                })
                .await;
            drop(counts);
            let import_attio_core::Read {
                inventory: found,
                connection,
            } = found?;
            tracing::Span::current()
                .record("workspace", tracing::field::display(found.workspace.id));
            let check: super::crm_workspace::BoxedStagingCheck =
                Box::new(AttioStillCurrent(connection));
            Ok((plan::inventory(&found), Some(check)))
        })
        .await
    }

    test_visible! {
    pub(super) async fn write_attio(
        &self,
        user: &MacroUserIdStr<'static>,
        review: uuid::Uuid,
        control: &JobControl,
    ) -> Result<usize> {
        self.write_crm(user, review, control, CrmKinds::ATTIO).await
    }
    }
}

/// The review card's Attio section, from the current plan's rows.
pub(in crate::service) fn report<'a>(
    review: Option<uuid::Uuid>,
    rows: impl IntoIterator<Item = &'a ImportEntity>,
) -> Option<CrmReport> {
    super::crm_workspace::report(review, rows, CrmKinds::ATTIO)
}

/// The Attio read's connection check, as the CRM planner's staging check.
struct AttioStillCurrent(Box<dyn import_attio_core::ConnectionCheck>);

#[async_trait::async_trait]
impl super::crm_workspace::StagingCheck for AttioStillCurrent {
    async fn still_current(&self) -> Result<()> {
        Ok(self.0.still_current().await?)
    }
}
