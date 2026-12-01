//! The Google Drive import's writes: folders through the project service,
//! Docs as markdown documents and files as file documents through the
//! document creator, as Macro AI acting for the importing user.
//!
//! Every filing runs under a scope that may not share
//! ([`agent_correlation::scope::SessionScope::NoSend`]), so the filing guard
//! refuses, in the transaction that files, a destination whose grants would
//! reach anyone else; the refusal comes back as
//! [`PrivateFilingRefused`]. Markdown is created with an awaited snapshot
//! write, so a document reads Ready only once sync-service holds it.

use std::str::FromStr as _;
use std::sync::Arc;

use documents::domain::content::{DocumentContent, DocumentContentLocation, DocumentContentState};
use documents::domain::create::{MarkdownSubtype, NewDocumentMetadata, NonMarkdownFileType};
use documents::domain::models::DocumentError;
use documents::domain::ports::DocumentService as _;
use documents::domain::ports::create::DocumentCreationService as _;
use import::domain::ports::{
    DriveImportWriter, DriveTarget, ImportVisibility, SourceDates, WorkspaceWriter,
};
use macro_user_id::user_id::MacroUserIdStr;
use model::document::DocumentBasic;
use model::document::FileType;
use uuid::Uuid;

use import::domain::ports::PrivateFilingRefused;
use sync_service_client::SyncServiceClient;

use crate::ToolEntityCreator;
use crate::tool_context::{ImportedContent, imported_link_share};

/// [`DriveImportWriter`] over the entity creator the other imports use, with
/// an awaited markdown creator in place of the tools' detached one.
pub struct DriveDocumentWriter {
    creator: Arc<ToolEntityCreator>,
    sync: SyncServiceClient,
}

impl DriveDocumentWriter {
    /// Writes through `creator`, creating documents with `documents`, a
    /// creator whose markdown snapshot write is awaited
    /// ([`documents::inbound::toolset::DocumentToolContext::awaited_creator`]);
    /// `sync` clears a snapshot an interrupted attempt left.
    pub fn new(
        creator: Arc<ToolEntityCreator>,
        documents: documents::inbound::toolset::DefaultDocumentToolCreator<
            crate::tool_context::ToolDocumentService,
        >,
        sync: SyncServiceClient,
    ) -> Self {
        let creator = Arc::new(ToolEntityCreator {
            document_creator: documents,
            ..(*creator).clone()
        });
        Self { creator, sync }
    }
}

impl DriveDocumentWriter {
    /// What is under document `key`, read without changing anything;
    /// ownership and trash are decided before content is looked up.
    async fn earlier(&self, user: &MacroUserIdStr<'static>, key: &str) -> anyhow::Result<Earlier> {
        let documents = &self.creator.document_service;
        let basic = match documents.internal_get_basic_document(key).await {
            Ok(basic) => Some(basic),
            Err(DocumentError::NotFound(_)) => None,
            Err(error) => return Err(error.into()),
        };
        let state = match &basic {
            Some(basic) if basic.owner.is_user(user) && basic.deleted_at.is_none() => {
                Some(documents.get_document_content(basic).await?.state)
            }
            Some(_) => Some(DocumentContentState::Unknown),
            None => None,
        };
        Ok(earlier(user, basic.as_ref().zip(state)))
    }
}

/// Run a filing under a scope that may not share, so the guard that files
/// refuses a destination reachable by anyone else. A refusal is
/// [`PrivateFilingRefused`].
async fn filed_privately<T>(
    filing: impl std::future::Future<Output = anyhow::Result<T>>,
) -> anyhow::Result<T> {
    use agent_correlation::context;
    let scope = context::current_scope()
        .filter(|scope| !scope.allows_sharing())
        .unwrap_or(agent_correlation::scope::SessionScope::NoSend);
    let attribution = context::Attribution {
        correlation_id: context::current(),
        routine_id: context::current_routine(),
        program: context::by_program(),
        session_id: context::current_session(),
        scope: Some(scope),
        verb: context::current_verb(),
    };
    let (filed, refused) = context::recording_sharing_refusals(context::scope_attribution(
        attribution,
        context::filing_privately(filing),
    ))
    .await;
    match filed {
        Err(_) if refused => Err(PrivateFilingRefused.into()),
        filed => filed,
    }
}

/// What an earlier attempt left under an import's id.
#[derive(Debug, PartialEq, Eq)]
enum Earlier {
    /// Nothing there.
    Nothing,
    /// The user's document, content ready: the import is done.
    Done,
    /// The user's markdown document whose content never became ready.
    Pending,
    /// The user's file document whose content never became ready.
    PendingFile,
    /// Someone else's document holds the id; never touched.
    Foreign,
    /// The user's copy is in the trash; it is left there and the row waits
    /// until they restore it or empty the trash.
    Trashed,
}

/// Classify a document found under the import's id.
fn earlier(
    user: &MacroUserIdStr<'static>,
    found: Option<(&DocumentBasic, DocumentContentState)>,
) -> Earlier {
    match found {
        None => Earlier::Nothing,
        Some((basic, _)) if !basic.owner.is_user(user) => Earlier::Foreign,
        // A trashed copy, finished or not, is the user's to keep or restore.
        Some((basic, _)) if basic.deleted_at.is_some() => Earlier::Trashed,
        Some((_, DocumentContentState::Ready)) => Earlier::Done,
        Some((basic, DocumentContentState::Pending | DocumentContentState::Unknown)) => {
            if basic.file_type.as_deref() == Some(FileType::Md.as_str()) {
                Earlier::Pending
            } else {
                Earlier::PendingFile
            }
        }
    }
}

/// `name` without a trailing `.extension`, which Macro keeps as the file type.
fn without_extension<'a>(name: &'a str, extension: &str) -> &'a str {
    name.len()
        .checked_sub(extension.len() + 1)
        .filter(|&dot| {
            name.as_bytes()[dot] == b'.'
                && name[dot + 1..].eq_ignore_ascii_case(extension)
                && dot > 0
        })
        .map_or(name, |dot| &name[..dot])
}

#[async_trait::async_trait]
impl DriveImportWriter for DriveDocumentWriter {
    #[tracing::instrument(name = "import.drive.prepare_target", skip_all, fields(document_id = %id, earlier = tracing::field::Empty), err)]
    async fn prepare_target(
        &self,
        user: &MacroUserIdStr<'static>,
        id: Uuid,
    ) -> anyhow::Result<DriveTarget> {
        let key = id.to_string();
        let earlier = self.earlier(user, &key).await?;
        tracing::Span::current().record("earlier", tracing::field::debug(&earlier));
        Ok(match earlier {
            Earlier::Done => DriveTarget::Complete,
            Earlier::Trashed => DriveTarget::Trashed,
            Earlier::Foreign => {
                anyhow::bail!("another owner's document already has this import's id")
            }
            // Its snapshot is stored: the attempt stopped only before
            // marking it ready.
            Earlier::Pending if self.sync.exists(&key).await? => DriveTarget::Stored,
            Earlier::Pending | Earlier::PendingFile => DriveTarget::Unfinished,
            // A snapshot whose document is gone would refuse the new one.
            Earlier::Nothing if self.sync.exists(&key).await? => DriveTarget::Unfinished,
            Earlier::Nothing => DriveTarget::Free,
        })
    }

    #[tracing::instrument(name = "import.drive.finish_stored", skip_all, fields(document_id = %id), err)]
    async fn finish_stored(
        &self,
        user: &MacroUserIdStr<'static>,
        id: Uuid,
    ) -> anyhow::Result<bool> {
        let key = id.to_string();
        if self.earlier(user, &key).await? != Earlier::Pending || !self.sync.exists(&key).await? {
            return Ok(false);
        }
        self.creator
            .document_service
            .set_document_content(
                &key,
                DocumentContent::ready(DocumentContentLocation::SyncService),
            )
            .await?;
        Ok(true)
    }

    #[tracing::instrument(name = "import.drive.clear_unfinished", skip_all, fields(document_id = %id), err)]
    async fn clear_unfinished(
        &self,
        user: &MacroUserIdStr<'static>,
        id: Uuid,
    ) -> anyhow::Result<DriveTarget> {
        let documents = &self.creator.document_service;
        let key = id.to_string();
        match self.earlier(user, &key).await? {
            Earlier::Pending | Earlier::PendingFile => {
                documents.cleanup_created_document(&key).await;
                match documents.internal_get_basic_document(&key).await {
                    Err(DocumentError::NotFound(_)) => {}
                    Ok(_) => anyhow::bail!("an unfinished earlier copy could not be removed"),
                    Err(error) => return Err(error.into()),
                }
            }
            Earlier::Nothing => {}
            Earlier::Done => return Ok(DriveTarget::Complete),
            Earlier::Trashed => return Ok(DriveTarget::Trashed),
            Earlier::Foreign => {
                anyhow::bail!("another owner's document already has this import's id")
            }
        }
        // The id is this import's alone: a snapshot left under it belongs to
        // the removed copy and would refuse the new one.
        if self.sync.exists(&key).await? {
            self.sync.delete(&key).await?;
        }
        Ok(DriveTarget::Free)
    }

    fn file_type(&self, name: &str) -> Option<FileType> {
        let (_, extension) = name.rsplit_once('.')?;
        let file_type = FileType::from_str(extension).ok()?;
        match file_type {
            // A Doc is exported to markdown; Macro only stores markdown as a
            // document, not as an uploaded file.
            FileType::Md
            // Native workbooks are created blank, never from uploaded bytes.
            | FileType::Spreadsheet
            // Word files go through a conversion whose readiness this writer
            // cannot vouch for.
            | FileType::Docx => None,
            other => NonMarkdownFileType::new(other)
                .ok()
                .map(|file_type| file_type.as_file_type()),
        }
    }

    fn name_limit(&self, folder: bool) -> usize {
        if folder {
            projects::domain::service::MAX_PROJECT_NAME_GRAPHEMES
        } else {
            model::document::MAX_DOCUMENT_NAME_GRAPHEMES
        }
    }

    async fn create_folder(
        &self,
        user: &MacroUserIdStr<'static>,
        name: &str,
        parent: Option<Uuid>,
        visibility: ImportVisibility,
    ) -> anyhow::Result<Uuid> {
        filed_privately(WorkspaceWriter::create_folder(
            self.creator.as_ref(),
            user,
            name,
            parent,
            visibility,
        ))
        .await
    }

    async fn folder_is_shared(
        &self,
        user: &MacroUserIdStr<'static>,
        folder: Uuid,
    ) -> anyhow::Result<bool> {
        Ok(
            <ToolEntityCreator as WorkspaceWriter>::folder_has_explicit_grant(
                &self.creator,
                user,
                folder,
            )
            .await?
                || self.creator.folder_reached_by_link(user, folder).await?,
        )
    }

    async fn folder_exists(
        &self,
        user: &MacroUserIdStr<'static>,
        folder: Uuid,
    ) -> anyhow::Result<bool> {
        <ToolEntityCreator as WorkspaceWriter>::folder_exists(&self.creator, user, folder).await
    }

    #[tracing::instrument(name = "import.drive.create_markdown", skip_all, fields(document_id = %id), err)]
    async fn create_markdown(
        &self,
        user: &MacroUserIdStr<'static>,
        id: Uuid,
        name: &str,
        markdown: &str,
        folder: Option<Uuid>,
        dates: Option<SourceDates>,
        visibility: ImportVisibility,
    ) -> anyhow::Result<Uuid> {
        let created = filed_privately(self.creator.create_doc(
            user,
            Some(id),
            name,
            ImportedContent::Markdown(markdown.to_owned()),
            MarkdownSubtype::Note,
            folder,
            dates,
            visibility,
        ))
        .await?;
        Ok(created.document_id().parse()?)
    }

    #[tracing::instrument(name = "import.drive.create_file", skip_all, fields(document_id = %id, file_type, bytes = bytes.len()), err)]
    async fn create_file(
        &self,
        user: &MacroUserIdStr<'static>,
        id: Uuid,
        name: &str,
        file_type: FileType,
        bytes: Vec<u8>,
        folder: Option<Uuid>,
        dates: Option<SourceDates>,
        visibility: ImportVisibility,
    ) -> anyhow::Result<Uuid> {
        tracing::Span::current().record("file_type", file_type.as_str());
        let kind = NonMarkdownFileType::new(file_type)?;
        let mut metadata =
            NewDocumentMetadata::builder(without_extension(name, file_type.as_str())).id(id);
        if let models_permissions::share_permission::InitialLinkShare::Exact(state) =
            imported_link_share(visibility)
        {
            metadata = metadata.initial_link_share(state);
        }
        if let Some(dates) = dates {
            metadata = metadata
                .created_at(dates.created)
                .updated_at(dates.last_edited);
        }
        if let Some(folder) = folder {
            self.creator.authorize_folder(user, folder).await?;
            metadata = metadata.project_id(folder);
        }
        let created = filed_privately(async {
            Ok(self
                .creator
                .document_creator
                .create_file(
                    &ToolEntityCreator::creation_principal(user),
                    metadata.build(),
                    kind,
                    bytes,
                )
                .await?)
        })
        .await?;
        Ok(created.document_id().parse()?)
    }
}

#[cfg(test)]
mod test {
    use super::{Earlier, earlier, filed_privately, without_extension};
    use import::domain::ports::PrivateFilingRefused;

    #[tokio::test]
    async fn a_filing_runs_where_nothing_may_be_shared_and_a_refusal_is_typed() {
        assert!(agent_correlation::context::may_share());

        let inside = filed_privately(async { Ok(agent_correlation::context::may_share()) })
            .await
            .unwrap();
        // What the filing guard does when the destination would add access.
        let refused = filed_privately(async {
            agent_correlation::context::refuse_sharing(true)?;
            Ok(())
        })
        .await
        .unwrap_err();
        let other = filed_privately(async { anyhow::bail!("project service down") })
            .await
            .map(|(): ()| ())
            .unwrap_err();

        assert!(!inside);
        assert!(refused.downcast_ref::<PrivateFilingRefused>().is_some());
        assert!(other.downcast_ref::<PrivateFilingRefused>().is_none());
        assert!(agent_correlation::context::may_share());
    }
    use documents::domain::content::DocumentContentState;
    use macro_user_id::user_id::MacroUserIdStr;
    use model::document::DocumentBasic;

    fn user(email: &str) -> MacroUserIdStr<'static> {
        MacroUserIdStr::try_from_email(email).unwrap()
    }

    fn owned_by(owner: &MacroUserIdStr<'static>) -> DocumentBasic {
        DocumentBasic {
            document_id: "019a0000-0000-7000-8000-000000000001".to_owned(),
            document_name: "Launch plan".to_owned(),
            owner: owner.clone().into(),
            file_type: Some("md".to_owned()),
            sub_type: None,
            branched_from_id: None,
            branched_from_version_id: None,
            document_family_id: None,
            project_id: None,
            deleted_at: None,
        }
    }

    #[test]
    fn only_the_users_own_ready_document_counts_as_imported() {
        let me = user("owner@example.com");
        let mine = owned_by(&me);
        let theirs = owned_by(&user("other@example.com"));

        assert_eq!(earlier(&me, None), Earlier::Nothing);
        assert_eq!(
            earlier(&me, Some((&mine, DocumentContentState::Ready))),
            Earlier::Done
        );
        // Died between creating the row and making its content ready.
        assert_eq!(
            earlier(&me, Some((&mine, DocumentContentState::Pending))),
            Earlier::Pending
        );
        assert_eq!(
            earlier(&me, Some((&mine, DocumentContentState::Unknown))),
            Earlier::Pending
        );
        let file = DocumentBasic {
            file_type: Some("pdf".to_owned()),
            ..mine.clone()
        };
        assert_eq!(
            earlier(&me, Some((&file, DocumentContentState::Pending))),
            Earlier::PendingFile
        );
        assert_eq!(
            earlier(&me, Some((&theirs, DocumentContentState::Ready))),
            Earlier::Foreign
        );
        assert_eq!(
            earlier(&me, Some((&theirs, DocumentContentState::Pending))),
            Earlier::Foreign
        );
        // A trashed copy, finished or not, is left alone.
        let trashed = DocumentBasic {
            deleted_at: Some(chrono::Utc::now()),
            ..mine.clone()
        };
        assert_eq!(
            earlier(&me, Some((&trashed, DocumentContentState::Ready))),
            Earlier::Trashed
        );
        assert_eq!(
            earlier(&me, Some((&trashed, DocumentContentState::Pending))),
            Earlier::Trashed
        );
    }

    #[test]
    fn only_the_matching_extension_is_dropped() {
        assert_eq!(without_extension("Brief.pdf", "pdf"), "Brief");
        assert_eq!(without_extension("Brief.PDF", "pdf"), "Brief");
        assert_eq!(without_extension("Budget", "xlsx"), "Budget");
        assert_eq!(without_extension("notes.pdf.txt", "pdf"), "notes.pdf.txt");
        assert_eq!(without_extension(".pdf", "pdf"), ".pdf");
    }
}
