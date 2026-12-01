//! The artifact domain's view of documents, through the documents domain:
//! an artifact is a document of file type `artifact`.

use std::sync::Arc;

use artifacts::domain::error::ArtifactError;
use artifacts::domain::origins::ContentOrigins;
use artifacts::domain::ports::{ArtifactDocument, ArtifactDocuments};
use artifacts::inbound::axum_router::ArtifactDocumentContext;
use documents_hex::domain::create::NewDocumentMetadata;
use documents_hex::domain::models::DocumentError;
use documents_hex::domain::ports::DocumentService as _;
use documents_hex::domain::ports::create::DocumentCreationService as _;
use documents_hex::inbound::axum_router::DefaultDocumentCreator;
use macro_env::Environment;
use macro_service_urls::{AppServiceUrl, ArtifactContentUrl};
use model::document::DocumentBasic;
use model::document::FileType;
use model_owner::CreationPrincipal;

use crate::api::context::DocumentService;

fn artifact_error(error: DocumentError) -> ArtifactError {
    match error {
        DocumentError::NotFound(_) => ArtifactError::NotFound,
        DocumentError::NameTooLong { max } => {
            ArtifactError::InvalidPage(format!("the name has at most {max} characters"))
        }
        DocumentError::BadRequest(message) => ArtifactError::InvalidPage(message),
        other => ArtifactError::Internal(anyhow::anyhow!(other)),
    }
}

/// Artifact documents created and read through the documents domain.
#[derive(Clone)]
pub(crate) struct DssArtifactDocuments {
    creator: DefaultDocumentCreator<DocumentService>,
    documents: Arc<DocumentService>,
}

impl DssArtifactDocuments {
    pub(crate) fn new(
        creator: DefaultDocumentCreator<DocumentService>,
        documents: Arc<DocumentService>,
    ) -> Self {
        Self { creator, documents }
    }
}

impl ArtifactDocuments for DssArtifactDocuments {
    async fn create(
        &self,
        principal: &CreationPrincipal,
        name: &str,
        project_id: Option<uuid::Uuid>,
    ) -> Result<ArtifactDocument, ArtifactError> {
        let mut metadata = NewDocumentMetadata::builder(name);
        if let Some(project_id) = project_id {
            metadata = metadata.project_id(project_id);
        }
        let created = self
            .creator
            .create_artifact(principal, metadata.build())
            .await
            .map_err(artifact_error)?;
        let document = &created
            .response()
            .document_response
            .document_metadata
            .metadata;
        Ok(ArtifactDocument {
            document_id: document.document_id.clone(),
            name: document.document_name.clone(),
            owner: principal.user().cloned(),
        })
    }

    async fn discard(&self, document_id: &str) {
        self.documents.cleanup_created_document(document_id).await;
    }

    async fn get(&self, document_id: &str) -> Result<Option<ArtifactDocument>, ArtifactError> {
        let Some(document) = self.load(document_id).await? else {
            return Ok(None);
        };
        if document.file_type.as_deref() != Some(FileType::Artifact.as_str()) {
            return Ok(None);
        }
        Ok(Some(ArtifactDocument {
            owner: document.owner.as_user().cloned(),
            document_id: document.document_id,
            name: document.document_name,
        }))
    }
}

impl ArtifactDocumentContext for DssArtifactDocuments {
    async fn load(&self, document_id: &str) -> Result<Option<DocumentBasic>, ArtifactError> {
        match self
            .documents
            .internal_get_basic_document(document_id)
            .await
        {
            Ok(document) => Ok(Some(document)),
            Err(DocumentError::NotFound(_)) => Ok(None),
            Err(error) => Err(artifact_error(error)),
        }
    }
}

/// The content domain for this environment, framed only by the Macro app:
/// the web origin, the desktop and mobile shells, and local frontends
/// outside production.
pub(crate) fn content_origins(environment: Environment) -> anyhow::Result<ContentOrigins> {
    let content = ArtifactContentUrl::new()?.parse_url()?;
    let host = content
        .host_str()
        .ok_or_else(|| anyhow::anyhow!("the artifact content URL has no host"))?;
    let host = match content.port() {
        Some(port) => format!("{host}:{port}"),
        None => host.to_owned(),
    };

    let app = AppServiceUrl::new()?.parse_url()?;
    let mut app_origins = vec![
        app.origin().ascii_serialization(),
        "tauri://localhost".to_owned(),
        "http://tauri.localhost".to_owned(),
        "https://tauri.localhost".to_owned(),
    ];
    if !matches!(environment, Environment::Production) {
        app_origins.extend([
            "http://localhost:*".to_owned(),
            "http://*.localhost:*".to_owned(),
        ]);
    }
    Ok(ContentOrigins::new(content.scheme(), &host, app_origins))
}
