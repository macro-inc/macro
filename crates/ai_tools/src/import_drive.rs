//! The Google Drive import's writes: folders through the project service,
//! Docs as markdown documents and files as file documents through the
//! document creator, as Macro AI acting for the importing user.

use std::str::FromStr as _;
use std::sync::Arc;

use documents::domain::create::{MarkdownSubtype, NewDocumentMetadata, NonMarkdownFileType};
use documents::domain::models::DocumentError;
use import::domain::ports::{DriveImportWriter, ImportVisibility, SourceDates, WorkspaceWriter};
use macro_user_id::user_id::MacroUserIdStr;
use model::document::FileType;
use uuid::Uuid;

use crate::ToolEntityCreator;
use crate::import_workspace::already_created;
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
    fn file_type(&self, name: &str, _mime_type: &str) -> Option<String> {
        let (_, extension) = name.rsplit_once('.')?;
        let file_type = FileType::from_str(extension).ok()?;
        // A Doc is exported to markdown; an uploaded `.md` is a file like any other
        // text, but Macro only stores markdown as a document.
        NonMarkdownFileType::new(file_type)
            .ok()
            .map(|file_type| file_type.as_file_type().as_str().to_owned())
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
            .await
            .map(|created| created.document_id().to_owned());
        Ok(already_created(created, id)?.parse()?)
    }

    #[tracing::instrument(name = "import.drive.create_file", skip_all, fields(document_id = %id, file_type, bytes = bytes.len()), err)]
    async fn create_file(
        &self,
        user: &MacroUserIdStr<'static>,
        id: Uuid,
        name: &str,
        file_type: &str,
        bytes: Vec<u8>,
        folder: Option<Uuid>,
        dates: Option<SourceDates>,
        visibility: ImportVisibility,
    ) -> anyhow::Result<Uuid> {
        tracing::Span::current().record("file_type", file_type);
        let kind = NonMarkdownFileType::new(
            FileType::from_str(file_type).map_err(|_| anyhow::anyhow!("unknown file type"))?,
        )?;
        let mut metadata = NewDocumentMetadata::builder(without_extension(name, file_type)).id(id);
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
        match created {
            Ok(created) => Ok(created.document_id().parse()?),
            // An interrupted earlier attempt made it already.
            Err(DocumentError::Conflict(_)) => {
                tracing::info!(document_id = %id, "imported file already exists");
                Ok(id)
            }
            Err(error) => Err(error.into()),
        }
    }
}

#[cfg(test)]
mod test {
    use super::without_extension;

    #[test]
    fn only_the_matching_extension_is_dropped() {
        assert_eq!(without_extension("Brief.pdf", "pdf"), "Brief");
        assert_eq!(without_extension("Brief.PDF", "pdf"), "Brief");
        assert_eq!(without_extension("Budget", "xlsx"), "Budget");
        assert_eq!(without_extension("notes.pdf.txt", "pdf"), "notes.pdf.txt");
        assert_eq!(without_extension(".pdf", "pdf"), ".pdf");
    }
}
