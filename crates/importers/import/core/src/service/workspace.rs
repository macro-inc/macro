//! Shared reviewed workspace lifecycle. Sources implement only planning and
//! writing; leases, adoption, reviews, reporting and notifications are shared.

use crate::service::ImportMcpTools;
use agent_session_core::model::AgentSessionId;
use import_notion_core::{model::ImportScope, ports::NotionConnections};
use integrations_core::service::McpConnectionsService;
use macro_user_id::user_id::MacroUserIdStr;
use std::time::Duration;
use uuid::Uuid;

use super::{ImportServiceImpl, NotionWorkspaceImporter};
use crate::models::{ImportSource, NotionImportReport, NotionSharing, NotionWriteChoices};
use crate::ports::{
    CanonicalImportRepo, EntityCreator, ImportError, ImportRepo, NotionPlanRepo, NotionRunRepo,
    Result, SlackWorkspaceSource, WorkspaceWriter, WrittenObjects,
};

mod events;
#[cfg(not(any(test, feature = "test-utils")))]
pub(super) mod run;
#[cfg(any(test, feature = "test-utils"))]
#[doc(hidden)]
pub mod run;
pub(super) mod scan;

/// Source-independent entry points for reviewed workspace imports: Notion,
/// the issue trackers and the CRMs.
pub trait WorkspaceImporter: NotionWorkspaceImporter {
    /// Read a connected workspace and stage a plan. No Macro entities are
    /// created until the owner approves the resulting review.
    fn prepare_workspace_import(
        &self,
        user: &MacroUserIdStr<'static>,
        source: ImportSource,
        sharing: Option<NotionSharing>,
        wait: Duration,
    ) -> impl Future<Output = Result<NotionImportReport>> + Send;
    /// Whether `source`'s import is rolled out to `user`: planning and
    /// approving refuse while it is not; status and cancel keep working.
    fn workspace_import_rolled_out(
        &self,
        user: &MacroUserIdStr<'static>,
        source: ImportSource,
    ) -> impl Future<Output = bool> + Send;
    /// Read the current plan and resume an abandoned lease when needed.
    fn workspace_import_report(
        &self,
        user: &MacroUserIdStr<'static>,
        source: ImportSource,
    ) -> impl Future<Output = Result<NotionImportReport>> + Send;
    /// Tie the selected source's plan and future progress to its review.
    fn attach_workspace_review(
        &self,
        user: &MacroUserIdStr<'static>,
        source: ImportSource,
        review: Uuid,
        session: AgentSessionId,
    ) -> impl Future<Output = Result<u64>> + Send;
    /// Let go of a review the owner dismissed: the plan it held is free for
    /// the next review to present. Nothing else changes.
    fn release_workspace_review(
        &self,
        user: &MacroUserIdStr<'static>,
        source: ImportSource,
        review: Uuid,
    ) -> impl Future<Output = Result<()>> + Send;
    /// Start writing precisely the review the owner approved.
    fn start_workspace_write(
        &self,
        user: &MacroUserIdStr<'static>,
        source: ImportSource,
        review: Uuid,
        choices: NotionWriteChoices,
    ) -> impl Future<Output = Result<NotionImportReport>> + Send;
    /// Persist exactly the saved dependency selection being approved; later approvals replace it.
    fn approve_workspace_dependencies(
        &self,
        user: &MacroUserIdStr<'static>,
        source: ImportSource,
        review: Uuid,
        excluded: &[Uuid],
    ) -> impl Future<Output = Result<()>> + Send;
    /// Reconcile dependency defaults; `saved` acknowledges only a successfully saved draft.
    fn review_workspace_dependencies(
        &self,
        user: &MacroUserIdStr<'static>,
        source: ImportSource,
        review: Uuid,
        excluded: &[Uuid],
        saved: bool,
    ) -> impl Future<Output = Result<crate::models::NotionDependencyReview>> + Send;

    /// Cancel this source only; imported entities remain.
    fn cancel_workspace_import(
        &self,
        user: &MacroUserIdStr<'static>,
        source: ImportSource,
    ) -> impl Future<Output = Result<bool>> + Send;
}

/// The two source-specific phases hosted by the durable engine. The scope is
/// provider-specific; tracker plans cover every object visible to the grant.
pub trait Importer {
    type Scope;
    fn plan(
        &self,
        user: &MacroUserIdStr<'static>,
        scope: Self::Scope,
        sharing: NotionSharing,
        control: &run::JobControl,
    ) -> impl Future<Output = Result<()>> + Send;
    fn write(
        &self,
        user: &MacroUserIdStr<'static>,
        review: Uuid,
        control: &run::JobControl,
    ) -> impl Future<Output = Result<usize>> + Send;
}

impl<R, S, C, W, N> ImportServiceImpl<R, S, C, W, N>
where
    R: NotionRunRepo + Clone,
    W: SlackWorkspaceSource,
{
    test_visible! {
    /// A source-scoped service shares the host's jobs, connections and
    /// notifier, but every lease, team claim and root folder is isolated.
    pub(super) fn scoped(&self, source: ImportSource) -> Self {
        Self {
            repo: self.repo.for_source(source),
            workspace_source: source,
            ..self.clone()
        }
    }
    }
}

fn workspace_source(source: ImportSource) -> Result<()> {
    match source {
        ImportSource::Notion
        | ImportSource::Linear
        | ImportSource::Jira
        | ImportSource::Asana
        | ImportSource::Hubspot
        | ImportSource::Attio
        | ImportSource::Clickup
        | ImportSource::GoogleDrive => Ok(()),
        ImportSource::Slack => Err(ImportError::NotReady(
            "Slack uses channel discovery, not workspace plans.",
        )),
    }
}

impl<R, S, C, W, N> WorkspaceImporter for ImportServiceImpl<R, S, C, W, N>
where
    R: ImportRepo + CanonicalImportRepo + NotionPlanRepo + NotionRunRepo + WrittenObjects + Clone,
    S: McpConnectionsService,
    S::Tools: ImportMcpTools<ImportServiceImpl<R, S, C, W, N>>,
    C: EntityCreator + WorkspaceWriter,
    W: SlackWorkspaceSource,
    N: NotionConnections,
{
    async fn prepare_workspace_import(
        &self,
        user: &MacroUserIdStr<'static>,
        source: ImportSource,
        sharing: Option<NotionSharing>,
        wait: Duration,
    ) -> Result<NotionImportReport> {
        workspace_source(source)?;
        let scoped = self.scoped(source);
        // Before a run starts, so a source still being rolled out leaves no
        // failed import behind.
        scoped.check_rolled_out(user).await?;
        scoped
            .prepare_notion_import(user, ImportScope::Everything, sharing, wait)
            .await
    }
    async fn workspace_import_rolled_out(
        &self,
        user: &MacroUserIdStr<'static>,
        source: ImportSource,
    ) -> bool {
        self.rollout.enabled_for(user, source).await
    }
    async fn workspace_import_report(
        &self,
        user: &MacroUserIdStr<'static>,
        source: ImportSource,
    ) -> Result<NotionImportReport> {
        workspace_source(source)?;
        self.scoped(source).notion_import_report(user).await
    }
    async fn attach_workspace_review(
        &self,
        user: &MacroUserIdStr<'static>,
        source: ImportSource,
        review: Uuid,
        session: AgentSessionId,
    ) -> Result<u64> {
        workspace_source(source)?;
        self.scoped(source)
            .attach_notion_review(user, review, session)
            .await
    }
    async fn release_workspace_review(
        &self,
        user: &MacroUserIdStr<'static>,
        source: ImportSource,
        review: Uuid,
    ) -> Result<()> {
        workspace_source(source)?;
        self.repo.release_review(user, source, review).await
    }
    async fn start_workspace_write(
        &self,
        user: &MacroUserIdStr<'static>,
        source: ImportSource,
        review: Uuid,
        choices: NotionWriteChoices,
    ) -> Result<NotionImportReport> {
        workspace_source(source)?;
        let scoped = self.scoped(source);
        scoped.check_rolled_out(user).await?;
        scoped.start_notion_write(user, review, choices).await
    }
    async fn approve_workspace_dependencies(
        &self,
        user: &MacroUserIdStr<'static>,
        source: ImportSource,
        review: Uuid,
        excluded: &[Uuid],
    ) -> Result<()> {
        workspace_source(source)?;
        self.scoped(source)
            .approve_review_dependencies(user, review, excluded)
            .await
    }
    async fn review_workspace_dependencies(
        &self,
        user: &MacroUserIdStr<'static>,
        source: ImportSource,
        review: Uuid,
        excluded: &[Uuid],
        saved: bool,
    ) -> Result<crate::models::NotionDependencyReview> {
        workspace_source(source)?;
        self.scoped(source)
            .review_dependencies(user, review, excluded, saved)
            .await
    }

    async fn cancel_workspace_import(
        &self,
        user: &MacroUserIdStr<'static>,
        source: ImportSource,
    ) -> Result<bool> {
        workspace_source(source)?;
        self.scoped(source).cancel_notion_import(user).await
    }
}

impl<R, S, C, W, N> Importer for ImportServiceImpl<R, S, C, W, N>
where
    R: ImportRepo + CanonicalImportRepo + NotionPlanRepo + NotionRunRepo + WrittenObjects + Clone,
    S: McpConnectionsService,
    S::Tools: ImportMcpTools<ImportServiceImpl<R, S, C, W, N>>,
    C: EntityCreator + WorkspaceWriter,
    W: SlackWorkspaceSource,
    N: NotionConnections,
{
    type Scope = ImportScope;
    async fn plan(
        &self,
        user: &MacroUserIdStr<'static>,
        scope: ImportScope,
        sharing: NotionSharing,
        control: &run::JobControl,
    ) -> Result<()> {
        match self.workspace_source {
            ImportSource::Notion => self.try_plan_workspace(user, scope, sharing, control).await,
            ImportSource::Linear
            | ImportSource::Jira
            | ImportSource::Asana
            | ImportSource::Clickup => self.plan_tracker(user, sharing, control).await,
            ImportSource::Hubspot => self.plan_hubspot(user, control).await,
            ImportSource::GoogleDrive => self.plan_drive(user, control).await,
            ImportSource::Attio => self.plan_attio(user, control).await,
            ImportSource::Slack => workspace_source(self.workspace_source),
        }
    }
    async fn write(
        &self,
        user: &MacroUserIdStr<'static>,
        review: Uuid,
        control: &run::JobControl,
    ) -> Result<usize> {
        match self.workspace_source {
            ImportSource::Notion => {
                self.try_write_plan(user, &self.resumable_write(user, review).await?, control)
                    .await
            }
            ImportSource::Linear
            | ImportSource::Jira
            | ImportSource::Asana
            | ImportSource::Clickup => self.write_tracker(user, review, control).await,
            ImportSource::Hubspot => self.write_hubspot(user, review, control).await,
            ImportSource::GoogleDrive => self.write_drive(user, review, control).await,
            ImportSource::Attio => self.write_attio(user, review, control).await,
            ImportSource::Slack => Err(ImportError::NotReady("Slack uses channel discovery.")),
        }
    }
}
