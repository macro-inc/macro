//! Autodesk Fusion imports: read the user's hubs, projects and folders
//! through APS on their Autodesk connection, plan one Macro folder per node
//! and one file document per file Macro can open (its latest version), and
//! write them: folders first, then each file downloaded and created in its
//! folder. The shared workspace engine owns jobs, leases, approval,
//! cancellation, adoption and session notifications.

use std::collections::HashMap;

use connectors::McpConnectionsService;
use import_fusion::domain::{FusionConnections, FusionError};
use import_notion::domain::ports::NotionConnections;
use macro_user_id::user_id::MacroUserIdStr;
use tracing::Instrument;
use uuid::Uuid;

use super::ImportServiceImpl;
use super::tracker_workspace::{claim, values};
use super::workspace::run::JobControl;
use crate::domain::models::{
    FUSION_FILE_ENTITY, ImportEntity, ImportSource, ImportStatus, NotionSharing, ScanCounts,
    TeamClaim,
};
use crate::domain::ports::{
    CanonicalImportRepo, EntityCreator, ImportError, ImportRepo, ImportVisibility, NotionPlanRepo,
    NotionRunRepo, Result, SharedEntity, SlackWorkspaceSource, WorkspaceWriter, WrittenObjects,
};

pub(in crate::domain::service) mod plan;

#[cfg(test)]
mod test;

use plan::{FusionMeta, FusionObject};

const NOT_AVAILABLE: ImportError =
    ImportError::NotReady("Autodesk Fusion imports are not available here.");

/// The ledger's entity type for a folder.
const FOLDER_ENTITY: &str = "project";

impl<R, S, C, W, N> ImportServiceImpl<R, S, C, W, N>
where
    R: ImportRepo + CanonicalImportRepo + NotionPlanRepo + NotionRunRepo + WrittenObjects + Clone,
    S: McpConnectionsService,
    C: EntityCreator + WorkspaceWriter,
    W: SlackWorkspaceSource,
    N: NotionConnections,
{
    /// The Fusion reader, for hosts that wired one.
    fn fusion_reader(&self) -> Result<std::sync::Arc<dyn FusionConnections>> {
        self.fusion.clone().ok_or(NOT_AVAILABLE)
    }

    /// Refuse before a run starts when the user has not connected Autodesk,
    /// so it leaves no failed import.
    pub(super) async fn check_fusion_connected(
        &self,
        user: &MacroUserIdStr<'static>,
    ) -> Result<()> {
        if !self.fusion_reader()?.connected(user).await? {
            return Err(FusionError::NotConnected.into());
        }
        Ok(())
    }

    #[tracing::instrument(
        name = "import.fusion.plan",
        skip_all,
        fields(folders, files, rows),
        err
    )]
    pub(super) async fn plan_fusion(
        &self,
        user: &MacroUserIdStr<'static>,
        sharing: NotionSharing,
        control: &JobControl,
    ) -> Result<()> {
        self.check_rolled_out(user).await?;
        let reader = self.fusion_reader()?;
        let (counts, scanned) = tokio::sync::watch::channel(ScanCounts::default());
        let read = async {
            let found = reader
                .read(user, &|read| {
                    counts.send_replace(ScanCounts {
                        pages: u32::try_from(read.files).unwrap_or(u32::MAX),
                        data_sources: u32::try_from(read.folders).unwrap_or(u32::MAX),
                    });
                })
                .await;
            drop(counts);
            found
        };
        let (found, ()) = tokio::join!(
            read,
            super::workspace::scan::record_scan(&self.repo, user, scanned, self.workspace_source)
        );
        let import_fusion::domain::Read {
            inventory,
            connection,
        } = found?;
        if control.reason().is_some() {
            return Ok(());
        }
        let span = tracing::Span::current();
        span.record("folders", inventory.folders.len());
        span.record("files", inventory.files.len());
        // Kept on the run, not on a row: a plan can have no rows.
        self.repo
            .set_plan_warnings(user, self.workspace_source, &inventory.warnings)
            .await?;
        let on_team = self.repo.user_team_id(user).await?.is_some();
        let mut rows = plan::rows(&inventory, sharing, on_team)?;
        span.record("rows", rows.len());
        let copies = super::lifecycle::team_copies(
            &self.repo,
            self.creator.as_ref(),
            user,
            &rows
                .iter()
                .map(|row| row.foreign_id.clone())
                .collect::<Vec<_>>(),
        )
        .instrument(tracing::info_span!("import.fusion.plan.team_copies"))
        .await?;
        plan::link_existing(&mut rows, &copies)?;
        async {
            super::lifecycle::prepare_replace(
                &self.repo,
                self.creator.as_ref(),
                user,
                self.workspace_source,
                &rows,
            )
            .await?;
            // Last await before the rows are staged: the user must still
            // read through an Autodesk connection, after every ledger lookup.
            connection
                .still_current()
                .instrument(tracing::info_span!("import.fusion.plan.connection_check"))
                .await?;
            self.repo
                .replace_plan(user, self.workspace_source, &rows)
                .await
        }
        .instrument(tracing::info_span!("import.fusion.plan.stage"))
        .await?;
        self.notify(user).await;
        Ok(())
    }

    #[tracing::instrument(name = "import.fusion.write", skip_all, fields(%review, written, failed), err)]
    pub(super) async fn write_fusion(
        &self,
        user: &MacroUserIdStr<'static>,
        review: Uuid,
        control: &JobControl,
    ) -> Result<usize> {
        self.check_rolled_out(user).await?;
        let reader = self.fusion_reader()?;
        let team = self.repo.user_team_id(user).await?;
        let rows = self
            .repo
            .list(user, Some(self.workspace_source), None)
            .await?;
        // Folders earlier imports made, by key; each folder this write makes
        // or links joins them, so what sits in it finds it.
        let mut folders: HashMap<String, Uuid> = rows
            .iter()
            .filter(|row| row.user_id == user.as_ref() && row.status == ImportStatus::Imported)
            .filter_map(|row| {
                Some((
                    row.foreign_id.clone(),
                    row.entity_id.as_deref()?.parse().ok()?,
                ))
            })
            .collect();
        let mut todo: Vec<(&ImportEntity, FusionMeta)> = Vec::new();
        for row in rows.iter().filter(|row| {
            row.user_id == user.as_ref()
                && row.review_id == Some(review)
                && row.status == ImportStatus::Importing
                && row.waiting_on.is_none()
        }) {
            todo.push((row, serde_json::from_value(row.metadata.clone())?));
        }
        // Stable: rows of one depth keep the order they were staged in.
        todo.sort_by_key(|(_, meta)| plan::write_order(meta));
        let mut written = 0;
        let mut failed = 0;
        for (row, meta) in todo {
            if control.reason().is_some() {
                break;
            }
            match self
                .write_fusion_object(
                    user,
                    row,
                    &meta,
                    team,
                    &mut folders,
                    reader.as_ref(),
                    control,
                )
                .await
            {
                Ok(Some(id)) => {
                    written += 1;
                    if matches!(meta.object, FusionObject::Folder(_)) {
                        folders.insert(row.foreign_id.clone(), id);
                    }
                }
                Ok(None) => {}
                // Cut short by shutdown: the row stays importing for the
                // process that adopts the run.
                Err(_) if control.handed_over() => break,
                Err(error) => {
                    tracing::warn!(
                        error.kind = fusion_error_kind(&error),
                        "the Fusion object was not imported"
                    );
                    failed += 1;
                    self.repo
                        .mark_import_failed(user, row.id, &write_failure_text(&error))
                        .await?;
                }
            }
            self.notify(user).await;
        }
        let span = tracing::Span::current();
        span.record("written", written);
        span.record("failed", failed);
        Ok(failed)
    }

    /// Write one folder or file: link a teammate's copy, wait on theirs, or
    /// make it. Returns what it became, `None` while it waits.
    #[expect(
        clippy::too_many_arguments,
        reason = "one write needs the row, its plan, the team, the folders so far and the reader"
    )]
    #[tracing::instrument(
        name = "import.fusion.write_object",
        skip_all,
        fields(entity_id = %row.id, kind = row.kind.as_ref(), outcome = tracing::field::Empty)
    )]
    async fn write_fusion_object(
        &self,
        user: &MacroUserIdStr<'static>,
        row: &ImportEntity,
        meta: &FusionMeta,
        team: Option<Uuid>,
        folders: &mut HashMap<String, Uuid>,
        reader: &dyn FusionConnections,
        control: &JobControl,
    ) -> Result<Option<Uuid>> {
        let span = tracing::Span::current();
        let shared_team = team.filter(|_| meta.plan.shared);
        if let Some(team) = shared_team {
            let resolved = claim::resolve(
                || async {
                    if control.reason().is_some() {
                        return Err(ImportError::NotReady("The import stopped."));
                    }
                    super::lifecycle::claim_team_object(
                        &self.repo,
                        self.creator.as_ref(),
                        user,
                        row.id,
                        team,
                        true,
                    )
                    .await
                },
                |holder| self.repo.wait_on(user, row.id, holder),
            )
            .await?;
            match resolved {
                TeamClaim::Linked {
                    entity_id,
                    entity_type,
                } => {
                    span.record("outcome", "linked");
                    let marked = self
                        .repo
                        .mark_imported(user, row.id, &entity_id, &entity_type, None)
                        .await?;
                    return Ok(marked.and_then(|_| entity_id.parse().ok()));
                }
                TeamClaim::Waiting { .. } => {
                    span.record("outcome", "waiting");
                    return Ok(None);
                }
                TeamClaim::Held | TeamClaim::Free => {}
            }
        }
        let parent = match &meta.parent {
            None => None,
            Some(key) => Some(self.fusion_folder(user, key, folders).await?.ok_or(
                ImportError::NotReady(
                    "The folder it sits in has not been imported. Plan again to retry it.",
                ),
            )?),
        };
        let visibility = ImportVisibility::from_shared(meta.plan.shared);
        let (id, entity_type, shared) = match &meta.object {
            FusionObject::Folder(folder) => {
                let id = self
                    .creator
                    .create_folder(user, &folder.name, parent, visibility)
                    .await?;
                (id, FOLDER_ENTITY, SharedEntity::Folder(id))
            }
            FusionObject::File(file) => {
                let file_type = plan::file_verdict(file)
                    .map_err(|skipped| ImportError::NotReady(skipped.reason()))?;
                let bytes = reader.download(user, file).await?;
                let id = values::target_id(row.id);
                let created = self
                    .creator
                    .create_file(
                        user,
                        id,
                        &plan::document_name(&file.name, file_type),
                        file_type,
                        bytes,
                        parent,
                        visibility,
                    )
                    .await?;
                let id = created
                    .parse()
                    .map_err(|_| ImportError::NotReady("The file document was not created."))?;
                (id, FUSION_FILE_ENTITY, SharedEntity::Document(id))
            }
        };
        if shared_team.is_some() {
            self.creator.share_with_team(user, shared).await?;
        }
        span.record("outcome", "created");
        let marked = self
            .repo
            .mark_imported(user, row.id, &id.to_string(), entity_type, shared_team)
            .await?;
        Ok(marked.map(|_| id))
    }

    /// The Macro folder the Fusion node `key` became: one this write made,
    /// one an earlier import made, or one a teammate's write linked since
    /// this write read the ledger.
    async fn fusion_folder(
        &self,
        user: &MacroUserIdStr<'static>,
        key: &str,
        folders: &mut HashMap<String, Uuid>,
    ) -> Result<Option<Uuid>> {
        if let Some(folder) = folders.get(key) {
            return Ok(Some(*folder));
        }
        let Some(row) = self
            .repo
            .get_own_by_foreign_id(user, ImportSource::Fusion, key)
            .await?
        else {
            return Ok(None);
        };
        let folder = (row.status == ImportStatus::Imported)
            .then_some(row.entity_id)
            .flatten()
            .and_then(|id| id.parse().ok());
        if let Some(folder) = folder {
            folders.insert(key.to_owned(), folder);
        }
        Ok(folder)
    }
}

/// A failed object's text on its row, written by Macro: a file Fusion keeps
/// no bytes for, or one too large, says so; anything else reads from its
/// kind.
fn write_failure_text(error: &ImportError) -> String {
    match error {
        ImportError::Fusion(FusionError::TooLarge) => plan::Skipped::TooLarge.reason().to_owned(),
        ImportError::Fusion(FusionError::NoStorage) => plan::Skipped::NoStorage.reason().to_owned(),
        ImportError::NotReady(reason) => (*reason).to_owned(),
        error => super::notion_workspace::failure_text(error, ImportSource::Fusion),
    }
}

/// The kind of a failed object write, for telemetry: never its text.
fn fusion_error_kind(error: &ImportError) -> &'static str {
    match error {
        ImportError::Fusion(FusionError::TooLarge) => "too_large",
        ImportError::Fusion(FusionError::NoStorage) => "no_storage",
        ImportError::Fusion(_) => "autodesk",
        ImportError::NotReady(_) => "not_ready",
        ImportError::Metadata(_) => "metadata",
        ImportError::Db(_) => "ledger",
        ImportError::Other(_) => "macro",
        _ => "other",
    }
}
