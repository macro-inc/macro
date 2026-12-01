//! The Google Drive import's writes: folders through the project service,
//! Docs as markdown documents and files as file documents through the
//! document creator, as Macro AI acting for the importing user.

use std::str::FromStr as _;
use std::sync::Arc;

use documents::domain::content::DocumentContentState;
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

use crate::ToolEntityCreator;
use crate::tool_context::{ImportedContent, imported_link_share};

/// [`DriveImportWriter`] over the same entity creator the other imports use.
pub struct DriveDocumentWriter {
    creator: Arc<ToolEntityCreator>,
}

impl DriveDocumentWriter {
    /// Writes through `creator`.
    pub fn new(creator: Arc<ToolEntityCreator>) -> Self {
        Self { creator }
    }
}

/// What to do about what an earlier attempt left under an import's id.
#[derive(Debug, PartialEq, Eq)]
enum Earlier {
    /// Nothing there.
    Nothing,
    /// The user's document, content ready: the import is done.
    Done,
    /// The user's document whose content never became ready: remove it and
    /// write it again.
    Unfinished,
    /// Someone else's document holds the id; never touched.
    Foreign,
}

/// Classify a document found under the import's id.
fn earlier(
    user: &MacroUserIdStr<'static>,
    found: Option<(&DocumentBasic, DocumentContentState)>,
) -> Earlier {
    match found {
        None => Earlier::Nothing,
        Some((basic, _)) if !basic.owner.is_user(user) => Earlier::Foreign,
        Some((_, DocumentContentState::Ready)) => Earlier::Done,
        Some((_, DocumentContentState::Pending | DocumentContentState::Unknown)) => {
            Earlier::Unfinished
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
        let documents = &self.creator.document_service;
        let key = id.to_string();
        let basic = match documents.internal_get_basic_document(&key).await {
            Ok(basic) => Some(basic),
            Err(DocumentError::NotFound(_)) => None,
            Err(error) => return Err(error.into()),
        };
        let state = match &basic {
            Some(basic) => Some(documents.get_document_content(basic).await?.state),
            None => None,
        };
        let found = basic.as_ref().zip(state);
        let earlier = earlier(user, found);
        tracing::Span::current().record("earlier", tracing::field::debug(&earlier));
        match earlier {
            Earlier::Nothing => Ok(DriveTarget::Free),
            Earlier::Done => Ok(DriveTarget::Complete),
            Earlier::Unfinished => {
                // Its row was made by an attempt that died before the
                // content was ready; nothing else refers to it yet.
                documents.cleanup_created_document(&key).await;
                Ok(DriveTarget::Free)
            }
            Earlier::Foreign => {
                anyhow::bail!("another owner's document already has this import's id")
            }
        }
    }

    fn file_type(&self, name: &str) -> Option<FileType> {
        let (_, extension) = name.rsplit_once('.')?;
        let file_type = FileType::from_str(extension).ok()?;
        // A Doc is exported to markdown; an uploaded `.md` is a file like any other
        // text, but Macro only stores markdown as a document.
        NonMarkdownFileType::new(file_type)
            .ok()
            .map(|file_type| file_type.as_file_type())
    }

    async fn create_folder(
        &self,
        user: &MacroUserIdStr<'static>,
        name: &str,
        parent: Option<Uuid>,
        visibility: ImportVisibility,
    ) -> anyhow::Result<Uuid> {
        WorkspaceWriter::create_folder(self.creator.as_ref(), user, name, parent, visibility).await
    }

    async fn folder_has_explicit_grant(
        &self,
        user: &MacroUserIdStr<'static>,
        folder: Uuid,
    ) -> anyhow::Result<bool> {
        <ToolEntityCreator as WorkspaceWriter>::folder_has_explicit_grant(
            &self.creator,
            user,
            folder,
        )
        .await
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
        let created = self
            .creator
            .create_doc(
                user,
                Some(id),
                name,
                ImportedContent::Markdown(markdown.to_owned()),
                MarkdownSubtype::Note,
                folder,
                dates,
                visibility,
            )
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
        let created = self
            .creator
            .document_creator
            .create_file(
                &ToolEntityCreator::creation_principal(user),
                metadata.build(),
                kind,
                bytes,
            )
            .await;
        Ok(created?.document_id().parse()?)
    }
}

#[cfg(test)]
mod test {
    use super::{Earlier, earlier, without_extension};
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
            Earlier::Unfinished
        );
        assert_eq!(
            earlier(&me, Some((&mine, DocumentContentState::Unknown))),
            Earlier::Unfinished
        );
        assert_eq!(
            earlier(&me, Some((&theirs, DocumentContentState::Ready))),
            Earlier::Foreign
        );
        assert_eq!(
            earlier(&me, Some((&theirs, DocumentContentState::Pending))),
            Earlier::Foreign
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
