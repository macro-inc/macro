//! Backend-owned document creation orchestration.
//!
//! This module keeps creation policy in one place. It intentionally exposes
//! explicit creation methods rather than a generic document-kind dispatcher:
//! call sites should choose the lifecycle they need (`create_markdown_text` or
//! `create_text_file`).

#[cfg(test)]
mod test;

pub mod upload;

use anyhow::Context;
use base64::Engine;
use model_owner::CreationPrincipal;
use sha2::{Digest, Sha256};
use shared_types::document::FileType;

use permissions_types::share_permission::LinkShareState;

use crate::content::{DocumentContent, DocumentContentLocation, DocumentContentState};
use crate::models::{
    CreateTaskRequest, DocumentError, EMPTY_SHA256, InitialLinkShare, NewDocument, PropertyInput,
};
use crate::notion_markdown::NotionMarkdown;
use crate::ports::create::{DocumentBytesUpload, DocumentBytesUploadPort, DocumentCreationService};
use crate::ports::markdown::{
    MarkdownInitializationOptions, MarkdownInitializationPort, MarkdownSnapshot,
};
use crate::ports::mentions::DocumentMentionTrackingPort;
use crate::response::CreateDocumentResponseData;

/// Common metadata for a document that has not been created yet.
#[derive(Debug, Clone)]
pub struct NewDocumentMetadata {
    id: Option<uuid::Uuid>,
    document_name: String,
    project_id: Option<uuid::Uuid>,
    created_at: Option<chrono::DateTime<chrono::Utc>>,
    updated_at: Option<chrono::DateTime<chrono::Utc>>,
    skip_history: bool,
    initial_link_share: InitialLinkShare,
}

impl NewDocumentMetadata {
    /// Construct metadata with default optional fields.
    pub fn new(document_name: impl Into<String>) -> Self {
        Self::builder(document_name).build()
    }

    /// Build document metadata with optional fields.
    pub fn builder(document_name: impl Into<String>) -> NewDocumentMetadataBuilder {
        NewDocumentMetadataBuilder {
            metadata: Self {
                id: None,
                document_name: document_name.into(),
                project_id: None,
                created_at: None,
                updated_at: None,
                skip_history: false,
                initial_link_share: InitialLinkShare::EntityDefault,
            },
        }
    }

    fn into_new_document(self, kind: RepoDocumentKind) -> NewDocument {
        NewDocument {
            id: self.id,
            sha: kind.sha,
            document_name: self.document_name,
            file_type: kind.file_type,
            project_id: self.project_id,
            team_id: kind.team_id,
            share_with_team: kind.share_with_team,
            created_at: self.created_at,
            updated_at: self.updated_at,
            sub_type: kind.subtype.sub_type(),
            skip_history: self.skip_history,
            initial_link_share: self.initial_link_share,
        }
    }
}

/// Builder for [`NewDocumentMetadata`].
#[derive(Debug, Clone)]
pub struct NewDocumentMetadataBuilder {
    metadata: NewDocumentMetadata,
}

impl NewDocumentMetadataBuilder {
    /// Set a caller-provided document id.
    pub fn id(mut self, id: uuid::Uuid) -> Self {
        self.metadata.id = Some(id);
        self
    }

    /// Set the project to associate with the document.
    pub fn project_id(mut self, project_id: uuid::Uuid) -> Self {
        self.metadata.project_id = Some(project_id);
        self
    }

    /// Set a custom creation timestamp.
    pub fn created_at(mut self, created_at: chrono::DateTime<chrono::Utc>) -> Self {
        self.metadata.created_at = Some(created_at);
        self
    }

    /// Set a custom last-edit timestamp; defaults to the creation timestamp.
    pub fn updated_at(mut self, updated_at: chrono::DateTime<chrono::Utc>) -> Self {
        self.metadata.updated_at = Some(updated_at);
        self
    }

    /// Skip adding this document to user history.
    pub fn skip_history(mut self) -> Self {
        self.metadata.skip_history = true;
        self
    }

    /// Initialize link share to exactly `state` instead of the owner's team default.
    pub fn initial_link_share(mut self, state: LinkShareState) -> Self {
        self.metadata.initial_link_share = InitialLinkShare::Exact(state);
        self
    }

    /// Build the metadata value.
    pub fn build(self) -> NewDocumentMetadata {
        self.metadata
    }
}

struct RepoDocumentKind {
    file_type: Option<FileType>,
    sha: String,
    subtype: RepoDocumentSubtype,
    team_id: Option<uuid::Uuid>,
    share_with_team: bool,
}

enum RepoDocumentSubtype {
    Regular,
    MarkdownTask,
    MarkdownSnippet,
    MarkdownSkill,
    MarkdownInitiativeDescription,
}

impl RepoDocumentSubtype {
    fn sub_type(&self) -> Option<document_sub_type::DocumentSubType> {
        match self {
            RepoDocumentSubtype::Regular => None,
            RepoDocumentSubtype::MarkdownTask => Some(document_sub_type::DocumentSubType::Task),
            RepoDocumentSubtype::MarkdownSnippet => {
                Some(document_sub_type::DocumentSubType::Snippet)
            }
            RepoDocumentSubtype::MarkdownSkill => Some(document_sub_type::DocumentSubType::Skill),
            RepoDocumentSubtype::MarkdownInitiativeDescription => {
                Some(document_sub_type::DocumentSubType::InitiativeDescription)
            }
        }
    }
}

/// Markdown-specific subtype. Task-ness and snippet-ness only exist for
/// markdown documents.
#[derive(Debug, Clone)]
pub enum MarkdownSubtype {
    /// A regular markdown note.
    Note,
    /// A task document.
    Task {
        /// Optional property values to assign. Defaults are used when omitted.
        property_values: Option<Vec<PropertyInput>>,
        /// Definition IDs to pin in the initial collaborative snapshot.
        pinned_property_definition_ids: Option<Vec<String>>,
        /// Consent to share the task with the creator's team. The persisted owner's
        /// membership, not `team_id`, decides which team receives access.
        share_with_team: bool,
        /// Team to assign the task number within. If omitted, it is inferred only
        /// when the creator belongs to exactly one team.
        team_id: Option<uuid::Uuid>,
    },
    /// A snippet document — reusable markdown insertable in any markdown area.
    /// Snippets are created personal; team sharing is toggled separately.
    Snippet,
    /// A skill document — markdown instructions that AI reads and follows when
    /// the skill is referenced in an AI input.
    Skill,
    /// An initiative's description document.
    InitiativeDescription,
}

impl MarkdownSubtype {
    /// Convert a simple task flag into the default markdown subtype. A task is
    /// shared with the team only when the caller resolved one; teamless creators
    /// get a private task instead of a failed create, and so does an agent
    /// session that may not share.
    pub fn from_task_flag(is_task: bool, team_id: Option<uuid::Uuid>) -> Self {
        if is_task {
            Self::Task {
                property_values: None,
                pinned_property_definition_ids: None,
                share_with_team: team_id.is_some() && agent_attribution::context::may_share(),
                team_id,
            }
        } else {
            Self::Note
        }
    }
}

/// A backend-created markdown document.
///
/// Creation writes document metadata, initializes sync-service from `markdown`,
/// and applies task properties when `subtype` is [`MarkdownSubtype::Task`].
#[derive(Debug, Clone)]
pub struct NewMarkdownTextDocument {
    /// Common document metadata.
    pub metadata: NewDocumentMetadata,
    /// Markdown source text.
    pub markdown: String,
    /// Markdown subtype.
    pub subtype: MarkdownSubtype,
}

impl NewMarkdownTextDocument {
    /// Construct an empty markdown note.
    pub fn empty_note(metadata: NewDocumentMetadata) -> Self {
        Self {
            metadata,
            markdown: String::new(),
            subtype: MarkdownSubtype::Note,
        }
    }
}

/// A backend-created markdown document whose content comes from a Notion
/// page: lexical-service converts the page, resolving its references
/// through the links it carries.
#[derive(Debug, Clone)]
pub struct NewNotionDocument {
    /// Common document metadata.
    pub metadata: NewDocumentMetadata,
    /// The Notion page body and its links.
    pub notion: NotionMarkdown,
    /// Markdown subtype.
    pub subtype: MarkdownSubtype,
}

/// Where a new markdown document's content comes from.
enum MarkdownContent {
    Markdown(String),
    Notion(NotionMarkdown),
}

/// A backend-created plaintext document whose file type determines the
/// creation lifecycle.
#[derive(Debug, Clone)]
pub struct NewPlainTextDocument {
    metadata: NewDocumentMetadata,
    text: String,
    kind: PlainTextDocumentKind,
}

#[derive(Debug, Clone)]
enum PlainTextDocumentKind {
    Markdown(MarkdownSubtype),
    Canvas,
    Text(NonMarkdownFileType),
}

/// Marker for a plaintext document builder missing a file type.
#[derive(Debug, Clone)]
pub struct MissingPlainTextFileType;

/// Marker for a plaintext document builder missing text content.
#[derive(Debug, Clone)]
pub struct MissingPlainTextContent;

/// Builder for [`NewPlainTextDocument`].
#[derive(Debug, Clone)]
pub struct NewPlainTextDocumentBuilder<FileTypeState, TextState> {
    metadata: NewDocumentMetadata,
    file_type: FileTypeState,
    text: TextState,
    markdown_subtype: MarkdownSubtype,
}

impl NewPlainTextDocument {
    /// Start building a plaintext document.
    pub fn builder(
        metadata: NewDocumentMetadata,
    ) -> NewPlainTextDocumentBuilder<MissingPlainTextFileType, MissingPlainTextContent> {
        NewPlainTextDocumentBuilder {
            metadata,
            file_type: MissingPlainTextFileType,
            text: MissingPlainTextContent,
            markdown_subtype: MarkdownSubtype::Note,
        }
    }

    /// Construct a plaintext document from a file type, rejecting impossible
    /// combinations like task documents with non-markdown file types.
    pub fn new(
        metadata: NewDocumentMetadata,
        file_type: FileType,
        text: String,
        markdown_subtype: MarkdownSubtype,
    ) -> Result<Self, DocumentError> {
        Self::builder(metadata)
            .file_type(file_type)
            .text(text)
            .markdown_subtype(markdown_subtype)
            .build()
    }
}

impl<TextState> NewPlainTextDocumentBuilder<MissingPlainTextFileType, TextState> {
    /// Set the document file type.
    pub fn file_type(
        self,
        file_type: FileType,
    ) -> NewPlainTextDocumentBuilder<FileType, TextState> {
        NewPlainTextDocumentBuilder {
            metadata: self.metadata,
            file_type,
            text: self.text,
            markdown_subtype: self.markdown_subtype,
        }
    }
}

impl<FileTypeState> NewPlainTextDocumentBuilder<FileTypeState, MissingPlainTextContent> {
    /// Set the text content.
    pub fn text(
        self,
        text: impl Into<String>,
    ) -> NewPlainTextDocumentBuilder<FileTypeState, String> {
        NewPlainTextDocumentBuilder {
            metadata: self.metadata,
            file_type: self.file_type,
            text: text.into(),
            markdown_subtype: self.markdown_subtype,
        }
    }
}

impl<FileTypeState, TextState> NewPlainTextDocumentBuilder<FileTypeState, TextState> {
    /// Set the markdown subtype used when `file_type` is markdown.
    pub fn markdown_subtype(mut self, markdown_subtype: MarkdownSubtype) -> Self {
        self.markdown_subtype = markdown_subtype;
        self
    }

    /// Set the markdown subtype from a simple task flag.
    pub fn task_flag(self, is_task: bool, team_id: Option<uuid::Uuid>) -> Self {
        self.markdown_subtype(MarkdownSubtype::from_task_flag(is_task, team_id))
    }
}

impl NewPlainTextDocumentBuilder<FileType, String> {
    /// Build the document description.
    pub fn build(self) -> Result<NewPlainTextDocument, DocumentError> {
        let kind = if self.file_type == FileType::Md {
            PlainTextDocumentKind::Markdown(self.markdown_subtype)
        } else {
            match self.markdown_subtype {
                MarkdownSubtype::Task { .. } => {
                    return Err(DocumentError::BadRequest(
                        "tasks must be markdown documents".to_string(),
                    ));
                }
                MarkdownSubtype::Snippet => {
                    return Err(DocumentError::BadRequest(
                        "snippets must be markdown documents".to_string(),
                    ));
                }
                MarkdownSubtype::Skill => {
                    return Err(DocumentError::BadRequest(
                        "skills must be markdown documents".to_string(),
                    ));
                }
                MarkdownSubtype::InitiativeDescription => {
                    return Err(DocumentError::BadRequest(
                        "initiative descriptions must be markdown documents".to_string(),
                    ));
                }
                MarkdownSubtype::Note => {}
            }
            if self.file_type == FileType::Canvas && self.text.trim().is_empty() {
                PlainTextDocumentKind::Canvas
            } else {
                PlainTextDocumentKind::Text(NonMarkdownFileType::new(self.file_type)?)
            }
        };

        Ok(NewPlainTextDocument {
            metadata: self.metadata,
            text: self.text,
            kind,
        })
    }
}

/// A file type that is known not to be markdown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NonMarkdownFileType(FileType);

impl NonMarkdownFileType {
    /// Create a non-markdown file type, rejecting [`FileType::Md`].
    pub fn new(file_type: FileType) -> Result<Self, DocumentError> {
        if file_type == FileType::Md {
            return Err(DocumentError::BadRequest(
                "md documents must use NewMarkdownTextDocument".to_string(),
            ));
        }

        Ok(Self(file_type))
    }

    /// Get the underlying file type.
    pub fn as_file_type(&self) -> FileType {
        self.0
    }

    fn into_file_type(self) -> FileType {
        self.0
    }
}

impl TryFrom<FileType> for NonMarkdownFileType {
    type Error = DocumentError;

    fn try_from(file_type: FileType) -> Result<Self, Self::Error> {
        Self::new(file_type)
    }
}

/// A backend-created non-markdown text file.
///
/// Creation writes document metadata and uploads `text` to the presigned
/// document-storage URL returned by the document service.
#[derive(Debug, Clone)]
pub struct NewTextFileDocument {
    /// Common document metadata.
    pub metadata: NewDocumentMetadata,
    /// Text document file type. Markdown is excluded by construction.
    pub file_type: NonMarkdownFileType,
    /// Text content to upload.
    pub text: String,
}

impl NewTextFileDocument {
    /// Construct a text file document, rejecting markdown file types.
    pub fn new(
        metadata: NewDocumentMetadata,
        file_type: FileType,
        text: String,
    ) -> Result<Self, DocumentError> {
        Ok(Self {
            metadata,
            file_type: NonMarkdownFileType::new(file_type)?,
            text,
        })
    }
}

/// A fully created document.
#[derive(Debug)]
pub struct CreatedDocument {
    response: CreateDocumentResponseData,
    initial_snapshot: Option<Vec<u8>>,
}

impl CreatedDocument {
    fn new(response: CreateDocumentResponseData) -> Self {
        Self {
            response,
            initial_snapshot: None,
        }
    }

    fn new_markdown(response: CreateDocumentResponseData, initial_snapshot: Vec<u8>) -> Self {
        Self {
            response,
            initial_snapshot: Some(initial_snapshot),
        }
    }

    /// The created document id.
    pub fn document_id(&self) -> &str {
        &self
            .response
            .document_response
            .document_metadata
            .metadata
            .document_id
    }

    /// Get the underlying create response.
    pub fn response(&self) -> &CreateDocumentResponseData {
        &self.response
    }

    /// Get the canonical snapshot used to initialize a markdown document.
    pub fn initial_snapshot(&self) -> Option<&[u8]> {
        self.initial_snapshot.as_deref()
    }

    /// Consume into the raw create response.
    pub fn into_response(self) -> CreateDocumentResponseData {
        self.response
    }
}

/// Service for creating backend-owned document content.
#[derive(Clone)]
pub struct DocumentCreator<Svc, MarkdownInit, BytesUpload, MentionTracker> {
    document_service: Svc,
    markdown_initializer: MarkdownInit,
    bytes_uploader: BytesUpload,
    mention_tracker: MentionTracker,
}

impl<Svc, MarkdownInit, BytesUpload, MentionTracker>
    DocumentCreator<Svc, MarkdownInit, BytesUpload, MentionTracker>
{
    /// Construct a document creator.
    pub fn new(
        document_service: Svc,
        markdown_initializer: MarkdownInit,
        bytes_uploader: BytesUpload,
        mention_tracker: MentionTracker,
    ) -> Self {
        Self {
            document_service,
            markdown_initializer,
            bytes_uploader,
            mention_tracker,
        }
    }
}

impl<Svc, MarkdownInit, BytesUpload, MentionTracker>
    DocumentCreator<Svc, MarkdownInit, BytesUpload, MentionTracker>
where
    Svc: DocumentCreationService,
    MarkdownInit: MarkdownInitializationPort,
    BytesUpload: DocumentBytesUploadPort,
    MentionTracker: DocumentMentionTrackingPort,
{
    /// Create a blank native workbook. The document service initializes its shared
    /// sync room before returning; no browser or object-storage upload is needed.
    pub async fn create_spreadsheet(
        &self,
        principal: &CreationPrincipal,
        metadata: NewDocumentMetadata,
    ) -> Result<CreatedDocument, DocumentError> {
        let document = metadata.into_new_document(RepoDocumentKind {
            file_type: Some(FileType::Spreadsheet),
            sha: EMPTY_SHA256.to_string(),
            subtype: RepoDocumentSubtype::Regular,
            team_id: None,
            share_with_team: false,
        });
        self.document_service
            .create_document(principal, document, None)
            .await
            .map(CreatedDocument::new)
    }

    /// Create the document of an artifact. Its content is its versions, which
    /// the artifact domain saves, so there is nothing to upload. Link sharing
    /// starts exactly off, whatever the team's default: an artifact made in a
    /// private conversation stays private until someone shares it.
    #[tracing::instrument(skip(self, principal, metadata), err)]
    pub async fn create_artifact(
        &self,
        principal: &CreationPrincipal,
        metadata: NewDocumentMetadata,
    ) -> Result<CreatedDocument, DocumentError> {
        let mut document = metadata.into_new_document(RepoDocumentKind {
            file_type: Some(FileType::Artifact),
            sha: EMPTY_SHA256.to_string(),
            subtype: RepoDocumentSubtype::Regular,
            team_id: None,
            share_with_team: false,
        });
        document.initial_link_share = InitialLinkShare::Exact(LinkShareState::Off);
        let response = self
            .document_service
            .create_document(principal, document, None)
            .await?;
        let id = response
            .document_response
            .document_metadata
            .metadata
            .document_id
            .clone();
        if let Err(error) = self.document_service.mark_document_uploaded(&id).await {
            self.cleanup_created_document(&id).await;
            return Err(error);
        }
        Ok(CreatedDocument::new(response))
    }

    /// Create a plaintext document using the lifecycle implied by its file type.
    // The principal names a user, whose id is an email: never recorded.
    #[tracing::instrument(skip(self, principal, document), err)]
    pub async fn create_plain_text(
        &self,
        principal: &CreationPrincipal,
        document: NewPlainTextDocument,
    ) -> Result<CreatedDocument, DocumentError> {
        let NewPlainTextDocument {
            metadata,
            text,
            kind,
        } = document;

        match kind {
            PlainTextDocumentKind::Markdown(subtype) => {
                self.create_markdown_text(
                    principal,
                    NewMarkdownTextDocument {
                        metadata,
                        markdown: text,
                        subtype,
                    },
                )
                .await
            }
            PlainTextDocumentKind::Canvas => self.create_canvas(principal, metadata).await,
            PlainTextDocumentKind::Text(file_type) => {
                self.create_text_file(
                    principal,
                    NewTextFileDocument {
                        metadata,
                        file_type,
                        text,
                    },
                )
                .await
            }
        }
    }

    /// Create an empty native Canvas whose shared content is ready before returning.
    #[tracing::instrument(skip(self, metadata), err)]
    pub async fn create_canvas(
        &self,
        principal: &CreationPrincipal,
        metadata: NewDocumentMetadata,
    ) -> Result<CreatedDocument, DocumentError> {
        let document = metadata.into_new_document(RepoDocumentKind {
            file_type: Some(FileType::Canvas),
            sha: EMPTY_SHA256.to_string(),
            subtype: RepoDocumentSubtype::Regular,
            team_id: None,
            share_with_team: false,
        });
        let mut response = self
            .document_service
            .create_document(principal, document, None)
            .await?;
        let id = response
            .document_response
            .document_metadata
            .metadata
            .document_id
            .clone();
        if let Err(error) = self.document_service.initialize_canvas(&id).await {
            self.cleanup_created_document(&id).await;
            return Err(error);
        }
        response.document_response.document_metadata.content =
            DocumentContent::ready(DocumentContentLocation::SyncService);
        response.document_response.presigned_url = None;
        Ok(CreatedDocument::new(response))
    }

    /// Create a markdown text document and initialize sync-service.
    // The principal names a user, whose id is an email: never recorded.
    #[tracing::instrument(skip(self, principal, document), err)]
    pub async fn create_markdown_text(
        &self,
        principal: &CreationPrincipal,
        document: NewMarkdownTextDocument,
    ) -> Result<CreatedDocument, DocumentError> {
        let NewMarkdownTextDocument {
            metadata,
            markdown,
            subtype,
        } = document;
        self.create_markdown_as(
            principal,
            metadata,
            subtype,
            MarkdownContent::Markdown(markdown),
            Publish::Ready,
        )
        .await
    }

    /// [`create_markdown_text`](Self::create_markdown_text) for an import
    /// that publishes the document itself: the snapshot is stored (awaited
    /// when the initializer awaits) but the document stays Pending, and a
    /// failure leaves the Pending row for the import's recovery instead of
    /// removing it, so a failed attempt never deletes what another attempt
    /// may since have published.
    #[tracing::instrument(skip(self, principal, document), err)]
    pub async fn create_markdown_text_pending(
        &self,
        principal: &CreationPrincipal,
        document: NewMarkdownTextDocument,
    ) -> Result<CreatedDocument, DocumentError> {
        let NewMarkdownTextDocument {
            metadata,
            markdown,
            subtype,
        } = document;
        self.create_markdown_as(
            principal,
            metadata,
            subtype,
            MarkdownContent::Markdown(markdown),
            Publish::LeavePending,
        )
        .await
    }

    /// Create or resume a task with a stable ID. A ready task is never reset on replay.
    /// The caller serializes attempts for this ID.
    #[tracing::instrument(skip(self, principal, document), err)]
    pub async fn create_task_replay_safe(
        &self,
        principal: &CreationPrincipal,
        document: NewMarkdownTextDocument,
    ) -> Result<CreatedDocument, DocumentError> {
        let NewMarkdownTextDocument {
            metadata,
            markdown,
            subtype,
        } = document;
        let id = metadata.id.ok_or_else(|| {
            DocumentError::BadRequest(
                "replay-safe task creation requires a document ID".to_string(),
            )
        })?;
        let MarkdownSubtype::Task {
            property_values,
            pinned_property_definition_ids,
            share_with_team,
            team_id,
        } = subtype
        else {
            return Err(DocumentError::BadRequest(
                "expected a task subtype".to_string(),
            ));
        };
        let document_id = id.to_string();
        let request = CreateTaskRequest {
            task_name: metadata.document_name.clone(),
            markdown: None,
            project_id: metadata.project_id,
            team_id,
            property_values,
            pinned_property_definition_ids,
            share_with_team,
        };
        let existing = self
            .document_service
            .existing_task(principal, &document_id)
            .await?;
        if existing.is_none() {
            self.document_service
                .check_task_property_values(principal, request.property_values.as_deref())
                .await?;
        }
        let mut response = match existing {
            Some(response) => response,
            None => {
                let new_document = metadata.into_new_document(RepoDocumentKind {
                    file_type: Some(FileType::Md),
                    sha: EMPTY_SHA256.to_string(),
                    subtype: RepoDocumentSubtype::MarkdownTask,
                    team_id,
                    share_with_team,
                });
                match self
                    .document_service
                    .create_document(principal, new_document, None)
                    .await
                {
                    Ok(response) => response,
                    Err(error @ DocumentError::Conflict(_)) => self
                        .document_service
                        .existing_task(principal, &document_id)
                        .await?
                        .ok_or(error)?,
                    Err(error) => return Err(error),
                }
            }
        };
        if response.document_response.document_metadata.content.state == DocumentContentState::Ready
        {
            return Ok(CreatedDocument::new(response));
        }

        // Pending is the recovery marker: only mark content ready after all
        // property writes succeed, so acknowledged retries leave later edits intact.
        let snapshot = if self
            .document_service
            .task_content_exists(&document_id)
            .await?
        {
            None
        } else {
            Some(
                self.markdown_initializer
                    .initialize_existing_markdown(
                        &document_id,
                        &markdown,
                        MarkdownInitializationOptions {
                            initial_pins: request.pinned_property_definition_ids.clone(),
                            await_persistence: true,
                        },
                    )
                    .await?,
            )
        };
        self.document_service
            .apply_task_properties_strict(principal, &document_id, &request)
            .await?;
        self.document_service
            .set_document_content(
                &document_id,
                DocumentContent::ready(DocumentContentLocation::SyncService),
            )
            .await?;
        if let Err(error) = self
            .mention_tracker
            .track_document_mentions(&document_id, principal.user(), &markdown)
            .await
        {
            tracing::error!(?error, %document_id, "unable to track document mentions");
        }
        response.document_response.document_metadata.content =
            DocumentContent::ready(DocumentContentLocation::SyncService);
        Ok(match snapshot {
            Some(snapshot) => CreatedDocument::new_markdown(response, snapshot),
            None => CreatedDocument::new(response),
        })
    }
    /// Create a markdown document from a Notion page and initialize
    /// sync-service.
    #[tracing::instrument(skip(self, document), err)]
    pub async fn create_notion_markdown(
        &self,
        principal: &CreationPrincipal,
        document: NewNotionDocument,
    ) -> Result<CreatedDocument, DocumentError> {
        let NewNotionDocument {
            metadata,
            notion,
            subtype,
        } = document;
        self.create_markdown_as(
            principal,
            metadata,
            subtype,
            MarkdownContent::Notion(notion),
            Publish::Ready,
        )
        .await
    }

    async fn create_markdown_as(
        &self,
        principal: &CreationPrincipal,
        metadata: NewDocumentMetadata,
        subtype: MarkdownSubtype,
        content: MarkdownContent,
        publish: Publish,
    ) -> Result<CreatedDocument, DocumentError> {
        let task = match &subtype {
            MarkdownSubtype::Note
            | MarkdownSubtype::Snippet
            | MarkdownSubtype::Skill
            | MarkdownSubtype::InitiativeDescription => None,
            MarkdownSubtype::Task {
                property_values,
                pinned_property_definition_ids,
                share_with_team,
                team_id,
            } => Some((
                property_values.clone(),
                pinned_property_definition_ids.clone(),
                *share_with_team,
                *team_id,
            )),
        };

        if let Some((property_values, ..)) = &task {
            self.document_service
                .check_task_property_values(principal, property_values.as_deref())
                .await?;
        }

        let task_name = metadata.document_name.clone();
        let source_edited = match &content {
            MarkdownContent::Notion(_) => metadata.updated_at,
            MarkdownContent::Markdown(_) => None,
        };
        let project_id = metadata.project_id;
        let team_id = if let Some((_, _, _, team_id)) = task.as_ref() {
            *team_id
        } else {
            None
        };

        let new_document = metadata.into_new_document(RepoDocumentKind {
            file_type: Some(FileType::Md),
            sha: EMPTY_SHA256.to_string(),
            subtype: match &subtype {
                MarkdownSubtype::Note => RepoDocumentSubtype::Regular,
                MarkdownSubtype::Task { .. } => RepoDocumentSubtype::MarkdownTask,
                MarkdownSubtype::Snippet => RepoDocumentSubtype::MarkdownSnippet,
                MarkdownSubtype::Skill => RepoDocumentSubtype::MarkdownSkill,
                MarkdownSubtype::InitiativeDescription => {
                    RepoDocumentSubtype::MarkdownInitiativeDescription
                }
            },
            team_id,
            share_with_team: task.as_ref().is_some_and(|(_, _, share, _)| *share),
        });

        let mut response = self
            .document_service
            .create_document(principal, new_document, None)
            .await?;

        let document_id = response
            .document_response
            .document_metadata
            .metadata
            .document_id
            .clone();

        // Only task creation supplies explicit pins. Other markdown callers retain
        // their existing implicit editor defaults.
        let options = MarkdownInitializationOptions {
            initial_pins: task.as_ref().and_then(|(_, pins, _, _)| pins.clone()),
            ..Default::default()
        };
        let finalize_result = async {
            let initialized = match &content {
                MarkdownContent::Markdown(markdown) => MarkdownSnapshot {
                    snapshot: self
                        .markdown_initializer
                        .initialize_existing_markdown(&document_id, markdown, options)
                        .await?,
                    markdown: markdown.clone(),
                },
                MarkdownContent::Notion(notion) => {
                    self.markdown_initializer
                        .initialize_existing_notion(&document_id, notion)
                        .await?
                }
            };

            if publish == Publish::LeavePending {
                // The importer publishes it.
            } else if let Some(edited_at) = source_edited {
                self.document_service
                    .ready_imported_document(&document_id, edited_at)
                    .await?;
            } else {
                self.document_service
                    .set_document_content(
                        &document_id,
                        DocumentContent::ready(DocumentContentLocation::SyncService),
                    )
                    .await?;
            }

            // Assignments publish events that can start agents immediately.
            // Make the task body readable before applying its properties.
            if let Some((
                property_values,
                pinned_property_definition_ids,
                share_with_team,
                team_id,
            )) = task
            {
                self.document_service
                    .handle_task_properties(
                        principal,
                        &document_id,
                        &CreateTaskRequest {
                            task_name,
                            markdown: None,
                            project_id,
                            team_id,
                            property_values,
                            pinned_property_definition_ids,
                            share_with_team,
                        },
                    )
                    .await?;
            }

            Ok(initialized)
        }
        .await;

        let MarkdownSnapshot {
            snapshot: initial_snapshot,
            markdown,
        } = match finalize_result {
            Ok(initialized) => initialized,
            Err(error) => {
                if publish == Publish::Ready {
                    self.cleanup_created_document(&document_id).await;
                }
                return Err(error);
            }
        };

        if let Err(error) = self
            .mention_tracker
            .track_document_mentions(&document_id, principal.user(), &markdown)
            .await
        {
            tracing::error!(error=?error, document_id=%document_id, "unable to track document mentions");
        }

        response.document_response.document_metadata.content = match publish {
            Publish::Ready => DocumentContent::ready(DocumentContentLocation::SyncService),
            Publish::LeavePending => {
                DocumentContent::pending_at(DocumentContentLocation::SyncService)
            }
        };

        Ok(CreatedDocument::new_markdown(response, initial_snapshot))
    }

    /// Create a text file and upload it to document storage.
    #[tracing::instrument(skip(self, document), err)]
    pub async fn create_text_file(
        &self,
        principal: &CreationPrincipal,
        document: NewTextFileDocument,
    ) -> Result<CreatedDocument, DocumentError> {
        let NewTextFileDocument {
            metadata,
            file_type,
            text,
        } = document;
        self.create_file(principal, metadata, file_type, text.into_bytes())
            .await
    }

    /// Create a file document from its bytes (a PowerPoint deck, an image, or
    /// any other non-markdown file) and upload it to document storage.
    #[tracing::instrument(skip(self, metadata, bytes), fields(bytes = bytes.len()), err)]
    pub async fn create_file(
        &self,
        principal: &CreationPrincipal,
        metadata: NewDocumentMetadata,
        file_type: NonMarkdownFileType,
        bytes: Vec<u8>,
    ) -> Result<CreatedDocument, DocumentError> {
        self.create_file_as(principal, metadata, file_type, bytes, Publish::Ready)
            .await
    }

    /// [`create_file`](Self::create_file) for an import that publishes the
    /// document itself: the bytes are uploaded but the document stays
    /// Pending, and a failure leaves the Pending row for the import's
    /// recovery instead of removing it.
    #[tracing::instrument(skip(self, principal, metadata, bytes), fields(bytes = bytes.len()), err)]
    pub async fn create_file_pending(
        &self,
        principal: &CreationPrincipal,
        metadata: NewDocumentMetadata,
        file_type: NonMarkdownFileType,
        bytes: Vec<u8>,
    ) -> Result<CreatedDocument, DocumentError> {
        self.create_file_as(principal, metadata, file_type, bytes, Publish::LeavePending)
            .await
    }

    async fn create_file_as(
        &self,
        principal: &CreationPrincipal,
        metadata: NewDocumentMetadata,
        file_type: NonMarkdownFileType,
        bytes: Vec<u8>,
        publish: Publish,
    ) -> Result<CreatedDocument, DocumentError> {
        let hashes = file_shas(&bytes);
        let new_document = metadata.into_new_document(RepoDocumentKind {
            file_type: Some(file_type.into_file_type()),
            sha: hashes.hex,
            subtype: RepoDocumentSubtype::Regular,
            team_id: None,
            share_with_team: false,
        });

        let mut response = self
            .document_service
            .create_document(principal, new_document, None)
            .await?;

        let document_id = response
            .document_response
            .document_metadata
            .metadata
            .document_id
            .clone();

        let finalize_result = async {
            let presigned_url = response
                .document_response
                .presigned_url
                .as_ref()
                .context("expected presigned url")
                .map_err(DocumentError::Internal)?;

            self.bytes_uploader
                .upload_document_bytes(DocumentBytesUpload {
                    presigned_url: presigned_url.clone(),
                    content_type: response.content_type.clone(),
                    base64_sha256: hashes.base64,
                    bytes,
                })
                .await?;

            if publish == Publish::Ready {
                self.document_service
                    .set_document_content(
                        &document_id,
                        DocumentContent::ready(DocumentContentLocation::ObjectStorage),
                    )
                    .await?;
            }

            Ok(())
        }
        .await;

        if let Err(error) = finalize_result {
            if publish == Publish::Ready {
                self.cleanup_created_document(&document_id).await;
            }
            return Err(error);
        }

        response.document_response.document_metadata.content = match publish {
            Publish::Ready => DocumentContent::ready(DocumentContentLocation::ObjectStorage),
            Publish::LeavePending => {
                DocumentContent::pending_at(DocumentContentLocation::ObjectStorage)
            }
        };

        Ok(CreatedDocument::new(response))
    }

    async fn cleanup_created_document(&self, document_id: &str) {
        self.document_service
            .cleanup_created_document(document_id)
            .await;
    }
}

/// Whether a create publishes the document (Ready) and removes it on
/// failure, or leaves both to a caller that publishes it itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Publish {
    Ready,
    LeavePending,
}

#[derive(Debug)]
struct FileShas {
    hex: String,
    base64: String,
}

fn file_shas(file_content: &[u8]) -> FileShas {
    let mut hasher = Sha256::new();
    hasher.update(file_content);
    let file_hash_result = hasher.finalize();
    let hex = format!("{file_hash_result:x}");
    let base64 = base64::engine::general_purpose::STANDARD.encode(file_hash_result);

    FileShas { hex, base64 }
}
