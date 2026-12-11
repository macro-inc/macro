use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use axum::{
    Router,
    body::Body,
    http::{Request, StatusCode, request::Builder},
};
use bot_id::NonSystemBotId;
use entity_kind::Entity;
use entity_registry_core::NonUserOwners;
use http_body_util::BodyExt;
use lexical_client::{LexicalClient, parse_markdown::EmbeddingMarkdown};
use macro_user_id::{lowercased::Lowercase, user_id::MacroUserId, user_id::MacroUserIdStr};
use model_owner::{CreationPrincipal, Owner};
use model_user::UserContext;
use rootcause::Report;
use serde_json::{Value, json};
use shared_types::{
    document::{DocumentBasic, DocumentMetadata, FileType, response::DocumentResponseMetadata},
    sync_service::SyncServiceVersionID,
};
use sqlx::postgres::PgPoolOptions;
use sync_service_client::SyncServiceClient;
use task_dedup_core::{
    models::{NewTask, TaskDedupError, TaskDuplicate, TaskSimilarityResult},
    service::TaskDuplicateDetection,
};
use tower::ServiceExt;
use uuid::Uuid;
use {
    entity_access_core::models::AccessError, entity_access_core::models::AccessLevel,
    entity_access_core::models::BotAccessScope, entity_access_core::models::BotId,
    entity_access_core::models::BotReceiptScope, entity_access_core::models::CallChannelInfo,
    entity_access_core::models::EntityAccessReceipt, entity_access_core::models::EntityPermission,
    entity_access_core::models::EntityType, entity_access_core::models::MemberTeamRole,
    entity_access_core::models::RequiredPermission, entity_access_core::models::TeamRole,
    entity_access_core::models::UserTeamInfo, entity_access_core::ports::EntityAccessService,
};
use {
    macro_authorization_core::models::BotActingUserClaims,
    macro_authorization_core::models::BotAuthentication,
    macro_authorization_core::models::BotScope,
    macro_authorization_core::models::InternalIdentityClaims,
    macro_authorization_core::models::MacroAuthorizationError,
    macro_authorization_core::models::MacroUserAuthentication,
    macro_authorization_core::ports::MacroAuthorizationService,
    macro_authorization_inbound::BOT_FOR_MACRO_USER_ID_HEADER,
    macro_authorization_inbound::BOT_SCOPE_HEADER, macro_authorization_inbound::BOT_TOKEN_HEADER,
    macro_authorization_inbound::INTERNAL_API_KEY_HEADER,
    macro_authorization_inbound::INTERNAL_MACRO_USER_ID_HEADER,
    macro_authorization_inbound::MacroAuthorizationState,
};

use super::{
    DocumentRejection, DocumentRouterState, content_uploaded::content_uploaded_handler,
    create_document::create_document_internal_handler, documents_router,
};

#[cfg(feature = "ai_tools")]
mod design_files;
#[cfg(feature = "ai_tools")]
mod presentation;
mod sync_content;
mod upload_file;
#[cfg(feature = "ai_tools")]
mod word_document;
use documents_core::{
    content::{DocumentContent, DocumentContentLocation},
    create::DocumentCreator,
    events::InteractionReason,
    models::{
        CreateTaskRequest, DocumentError, DocumentTeamShareResponse, EditDocumentServiceArgs,
        GithubPullRequestsResponse, ImportEmailAttachmentRepoArgs, LocationQueryParams,
        NewDocument, TaskBranchName,
    },
    ports::{
        DocumentContentEventService, DocumentService, DocumentUploadReadyService,
        create::DocumentCreationService,
    },
    response::{
        CreateDocumentResponseData, DocumentMetadataWithContent, DocumentResponse,
        DocumentResponseMetadataWithContent, GetDocumentResponseData, LocationResponseV3,
    },
    upload_finalize::UploadReadyOutcome,
};
use documents_outbound::adapters::ClientDocumentAdapters;
use documents_outbound::{
    document_bytes_upload::ReqwestDocumentBytesUploader,
    markdown_init::LexicalSyncMarkdownInitializer, mention_tracker::LexicalCommsMentionTracker,
};

const JWT_TOKEN: &str = "valid-jwt";
const JWT_USER_ID: &str = "macro|jwt-user@example.com";
const STANDARD_INTERNAL_KEY: &str = "standard-internal-key";
const STANDARD_INTERNAL_USER_ID: &str = "macro|standard-internal@example.com";
const LEGACY_INTERNAL_KEY: &str = "legacy-internal-key";
const LEGACY_INTERNAL_USER_ID: &str = "macro|legacy-internal@example.com";
const LEGACY_INTERNAL_API_KEY_HEADER: &str = "x-document-storage-service-auth-key";
const LEGACY_INTERNAL_USER_ID_HEADER: &str = "x-document-storage-service-user-id";
const TEST_ORGANIZATION_ID: i32 = 42;
const TEAM_ID: Uuid = Uuid::from_u128(0x82c6f359_691f_4ff3_965a_016a2970b1a2);
const RESOLVED_DOCUMENT_ID: &str = "resolved-document";
const BOT_TOKEN: &str = "valid-bot-token";
/// An account manager's key for `JWT_USER_ID`'s account.
const MANAGER_API_KEY: &str = "mak_manager";

#[derive(Clone, Debug, Eq, PartialEq)]
struct CreateDocumentCall {
    principal: CreationPrincipal,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct ImportEmailAttachmentCall {
    user_id: String,
    email_attachment_id: Uuid,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct UploadSnapshotCall {
    document_id: String,
    bytes: Vec<u8>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct ContentUploadedCall {
    document_id: String,
    file_type: FileType,
    document_version_id: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct SyncContentCall {
    document_id: String,
    editors: Vec<documents_core::events::DocumentSyncEditor>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct TeamSlugCall {
    team_id: String,
    user_id: String,
    slug: String,
}

#[derive(Clone, Debug)]
enum TeamSlugResult {
    Success(String),
    BadRequest(String),
    NotFound(String),
}

#[derive(Default)]
struct FakeDocumentService {
    create_calls: Mutex<Vec<CreateDocumentCall>>,
    import_calls: Mutex<Vec<ImportEmailAttachmentCall>>,
    upload_snapshot_calls: Mutex<Vec<UploadSnapshotCall>>,
    content_uploaded_calls: Mutex<Vec<ContentUploadedCall>>,
    upload_ready_calls: Mutex<Vec<String>>,
    /// What marking an upload ready answers; ready when unset.
    upload_ready_outcome: Mutex<Option<UploadReadyOutcome>>,
    sync_content_calls: Mutex<Vec<SyncContentCall>>,
    internal_get_calls: Mutex<Vec<String>>,
    team_slug_calls: Mutex<Vec<TeamSlugCall>>,
    team_slug_result: Mutex<Option<TeamSlugResult>>,
    get_document_calls: Mutex<Vec<String>>,
    get_text_calls: Mutex<Vec<String>>,
    /// Whether each edit asked to change sharing.
    edit_calls: Mutex<Vec<bool>>,
    document_owner: Mutex<Option<Owner>>,
    copy_calls: Mutex<Vec<CreationPrincipal>>,
    created_documents: Mutex<Vec<CreatedDocumentCall>>,
    upload_url: Mutex<Option<String>>,
    /// The file type documents report; PDF when unset.
    file_type: Mutex<Option<FileType>>,
    /// Whether every document id is missing.
    documents_missing: Mutex<bool>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct CreatedDocumentCall {
    document_name: String,
    file_type: Option<FileType>,
    project_id: Option<Uuid>,
}

impl FakeDocumentService {
    fn create_calls(&self) -> Vec<CreateDocumentCall> {
        self.create_calls
            .lock()
            .expect("create calls lock poisoned")
            .clone()
    }

    fn copy_calls(&self) -> Vec<CreationPrincipal> {
        self.copy_calls
            .lock()
            .expect("copy calls lock poisoned")
            .clone()
    }

    fn import_calls(&self) -> Vec<ImportEmailAttachmentCall> {
        self.import_calls
            .lock()
            .expect("import calls lock poisoned")
            .clone()
    }

    fn upload_snapshot_calls(&self) -> Vec<UploadSnapshotCall> {
        self.upload_snapshot_calls
            .lock()
            .expect("upload snapshot calls lock poisoned")
            .clone()
    }

    fn content_uploaded_calls(&self) -> Vec<ContentUploadedCall> {
        self.content_uploaded_calls
            .lock()
            .expect("content uploaded calls lock poisoned")
            .clone()
    }

    fn set_team_slug_result(&self, result: TeamSlugResult) {
        *self
            .team_slug_result
            .lock()
            .expect("team slug result lock poisoned") = Some(result);
    }

    fn internal_get_calls(&self) -> Vec<String> {
        self.internal_get_calls
            .lock()
            .expect("internal get calls lock poisoned")
            .clone()
    }

    fn team_slug_calls(&self) -> Vec<TeamSlugCall> {
        self.team_slug_calls
            .lock()
            .expect("team slug calls lock poisoned")
            .clone()
    }

    fn get_document_calls(&self) -> Vec<String> {
        self.get_document_calls
            .lock()
            .expect("get document calls lock poisoned")
            .clone()
    }
}

impl DocumentService for FakeDocumentService {
    async fn set_appearance(
        &self,
        _receipt: entity_access_core::models::EntityAccessReceipt<
            permissions_types::share_permission::access_level::EditAccessLevel,
        >,
        appearance: entity_kind::EntityAppearance,
    ) -> Result<entity_kind::EntityAppearance, DocumentError> {
        appearance.validate().map_err(DocumentError::BadRequest)?;
        Ok(appearance)
    }

    async fn internal_get_basic_document(
        &self,
        document_id: &str,
    ) -> Result<DocumentBasic, DocumentError> {
        self.internal_get_calls
            .lock()
            .expect("internal get calls lock poisoned")
            .push(document_id.to_string());
        if *self.documents_missing.lock().unwrap() {
            return Err(DocumentError::NotFound(document_id.to_string()));
        }

        Ok(DocumentBasic {
            document_id: document_id.to_string(),
            document_name: "test document".to_string(),
            owner: self
                .document_owner
                .lock()
                .unwrap()
                .clone()
                .unwrap_or_else(|| {
                    Owner::from_principal_str(JWT_USER_ID).expect("test user id should be valid")
                }),
            file_type: Some(
                self.file_type
                    .lock()
                    .unwrap()
                    .unwrap_or(FileType::Pdf)
                    .as_str()
                    .to_string(),
            ),
            sub_type: None,
            branched_from_id: None,
            branched_from_version_id: None,
            document_family_id: None,
            project_id: None,
            deleted_at: None,
        })
    }

    async fn internal_get_user_display_name(
        &self,
        _user_id: &str,
    ) -> Result<Option<String>, DocumentError> {
        Ok(None)
    }

    async fn get_document_by_team_slug(
        &self,
        team_receipt: EntityAccessReceipt<MemberTeamRole>,
        slug: &str,
    ) -> Result<String, DocumentError> {
        self.team_slug_calls
            .lock()
            .expect("team slug calls lock poisoned")
            .push(TeamSlugCall {
                team_id: team_receipt.entity().entity_id.clone(),
                user_id: team_receipt
                    .get_authenticated_user()
                    .expect("team receipt should have an authenticated user")
                    .as_ref()
                    .to_string(),
                slug: slug.to_string(),
            });

        match self
            .team_slug_result
            .lock()
            .expect("team slug result lock poisoned")
            .clone()
            .expect("team slug result should be configured")
        {
            TeamSlugResult::Success(document_id) => Ok(document_id),
            TeamSlugResult::BadRequest(message) => Err(DocumentError::BadRequest(message)),
            TeamSlugResult::NotFound(message) => Err(DocumentError::NotFound(message)),
        }
    }

    async fn get_document(
        &self,
        entity_access_receipt: EntityAccessReceipt<entity_access_core::models::ViewAccessLevel>,
    ) -> Result<GetDocumentResponseData, DocumentError> {
        let document_id = entity_access_receipt.entity().entity_id.clone();
        self.get_document_calls
            .lock()
            .expect("get document calls lock poisoned")
            .push(document_id.clone());

        Ok(get_document_response(&document_id))
    }

    async fn get_document_location(
        &self,
        _document_context: &DocumentBasic,
        _entity_access_receipt: EntityAccessReceipt<entity_access_core::models::ViewAccessLevel>,
        _params: LocationQueryParams,
    ) -> Result<LocationResponseV3, DocumentError> {
        panic!("unexpected get_document_location call")
    }

    async fn delete_document(
        &self,
        _entity_access_receipt: EntityAccessReceipt<entity_access_core::models::OwnerAccessLevel>,
        _project_id: Option<String>,
    ) -> Result<(), DocumentError> {
        panic!("unexpected delete_document call")
    }

    async fn get_document_text(
        &self,
        entity_access_receipt: EntityAccessReceipt<entity_access_core::models::ViewAccessLevel>,
    ) -> Result<String, DocumentError> {
        self.get_text_calls
            .lock()
            .unwrap()
            .push(entity_access_receipt.entity().entity_id.clone());
        Ok("Extracted PDF text".into())
    }

    async fn live_word_pdf(
        &self,
        _entity_access_receipt: EntityAccessReceipt<entity_access_core::models::ViewAccessLevel>,
    ) -> Result<Option<Vec<u8>>, DocumentError> {
        Ok(None)
    }

    async fn create_document(
        &self,
        principal: &CreationPrincipal,
        document: NewDocument,
        _job_id: Option<String>,
    ) -> Result<CreateDocumentResponseData, DocumentError> {
        self.create_calls
            .lock()
            .expect("create calls lock poisoned")
            .push(CreateDocumentCall {
                principal: principal.clone(),
            });
        self.created_documents
            .lock()
            .expect("created documents lock poisoned")
            .push(CreatedDocumentCall {
                document_name: document.document_name,
                file_type: document.file_type,
                project_id: document.project_id,
            });

        let mut response = create_document_response(principal.owner());
        response.document_response.presigned_url = self
            .upload_url
            .lock()
            .expect("upload url lock poisoned")
            .clone();
        Ok(response)
    }

    async fn import_email_attachment(
        &self,
        args: ImportEmailAttachmentRepoArgs,
    ) -> Result<CreateDocumentResponseData, DocumentError> {
        self.import_calls
            .lock()
            .expect("import calls lock poisoned")
            .push(ImportEmailAttachmentCall {
                user_id: args.owner.as_ref().to_string(),
                email_attachment_id: args.email_attachment_id,
            });

        Ok(create_document_response(Owner::User(args.owner)))
    }

    async fn get_document_content(
        &self,
        _document_context: &DocumentBasic,
    ) -> Result<DocumentContent, DocumentError> {
        panic!("unexpected get_document_content call")
    }

    async fn get_short_id(
        &self,
        _entity_access_receipt: EntityAccessReceipt<entity_access_core::models::ViewAccessLevel>,
    ) -> Result<String, DocumentError> {
        panic!("unexpected get_short_id call")
    }

    async fn get_task_branch_name(
        &self,
        _entity_access_receipt: EntityAccessReceipt<entity_access_core::models::ViewAccessLevel>,
        _document_name: String,
    ) -> Result<TaskBranchName, DocumentError> {
        panic!("unexpected get_task_branch_name call")
    }

    async fn get_task_identity(
        &self,
        _entity_access_receipt: EntityAccessReceipt<entity_access_core::models::ViewAccessLevel>,
        _document_context: &DocumentBasic,
    ) -> Result<documents_core::models::TaskIdentity, DocumentError> {
        panic!("unexpected get_task_identity call")
    }

    async fn get_task_github_pull_requests(
        &self,
        _entity_access_receipt: EntityAccessReceipt<entity_access_core::models::ViewAccessLevel>,
        _document_context: &DocumentBasic,
    ) -> Result<GithubPullRequestsResponse, DocumentError> {
        panic!("unexpected get_task_github_pull_requests call")
    }
    async fn get_github_pull_request_tasks(
        &self,
        _user_id: &str,
        _github_keys: Vec<String>,
    ) -> Result<documents_core::models::GithubPullRequestTasksResponse, DocumentError> {
        panic!("unexpected get_github_pull_request_tasks call")
    }

    async fn edit_document(
        &self,
        _entity_access_receipt: EntityAccessReceipt<entity_access_core::models::EditAccessLevel>,
        _document_context: DocumentBasic,
        args: EditDocumentServiceArgs,
    ) -> Result<(), DocumentError> {
        self.edit_calls
            .lock()
            .unwrap()
            .push(args.share_permission.is_some());
        Ok(())
    }

    async fn update_task_status(
        &self,
        _entity_access_receipt: EntityAccessReceipt<entity_access_core::models::EditAccessLevel>,
        _credited_user: Option<MacroUserIdStr<'static>>,
        _source: Option<properties_types::service::property_change_source::PropertyChangeSource>,
        _status: &str,
    ) -> Result<(), DocumentError> {
        panic!("unexpected update_task_status call")
    }

    async fn copy_document(
        &self,
        _entity_access_receipt: EntityAccessReceipt<entity_access_core::models::ViewAccessLevel>,
        _document_context: DocumentBasic,
        principal: &CreationPrincipal,
        _document_name: String,
        _query_version_id: Option<i64>,
        _sync_version_id: Option<SyncServiceVersionID>,
    ) -> Result<DocumentResponse, DocumentError> {
        self.copy_calls
            .lock()
            .expect("copy calls lock poisoned")
            .push(principal.clone());

        Ok(create_document_response(principal.owner()).document_response)
    }

    async fn get_project_name(&self, _project_id: &str) -> Result<String, DocumentError> {
        panic!("unexpected get_project_name call")
    }

    async fn get_project_children(
        &self,
        _project_id: &str,
    ) -> Result<Vec<Entity<'static>>, DocumentError> {
        panic!("unexpected get_project_children call")
    }

    async fn handle_task_properties(
        &self,
        _principal: &CreationPrincipal,
        _document_id: &str,
        _request: &CreateTaskRequest,
    ) -> Result<(), DocumentError> {
        panic!("unexpected handle_task_properties call")
    }

    async fn get_snapshot(&self, _document_id: &str) -> anyhow::Result<Option<Vec<u8>>> {
        panic!("unexpected get_snapshot call")
    }

    async fn upload_snapshot(&self, document_id: &str, bytes: Vec<u8>) -> anyhow::Result<()> {
        self.upload_snapshot_calls
            .lock()
            .expect("upload snapshot calls lock poisoned")
            .push(UploadSnapshotCall {
                document_id: document_id.to_string(),
                bytes,
            });
        Ok(())
    }

    async fn record_interaction(
        &self,
        _document_id: &str,
        _reason: InteractionReason,
    ) -> anyhow::Result<()> {
        panic!("unexpected record_interaction call")
    }

    async fn get_team_share(
        &self,
        _entity_access_receipt: EntityAccessReceipt<entity_access_core::models::ViewAccessLevel>,
    ) -> Result<DocumentTeamShareResponse, DocumentError> {
        panic!("unexpected get_team_share call")
    }

    async fn set_team_share(
        &self,
        _entity_access_receipt: EntityAccessReceipt<entity_access_core::models::EditAccessLevel>,
        _share: bool,
    ) -> Result<DocumentTeamShareResponse, DocumentError> {
        panic!("unexpected set_team_share call")
    }

    async fn set_skill_description(
        &self,
        _entity_access_receipt: entity_access_core::models::EntityAccessReceipt<
            permissions_types::share_permission::access_level::EditAccessLevel,
        >,
        _description: documents_core::skill_description::SkillDescription,
    ) -> Result<(), DocumentError> {
        panic!("unexpected set_skill_description call")
    }

    async fn describe_new_skill(
        &self,
        _document_id: &str,
        _description: documents_core::skill_description::SkillDescription,
    ) -> Result<(), DocumentError> {
        Ok(())
    }

    async fn skill_descriptions(
        &self,
        _document_ids: &[String],
    ) -> Result<
        std::collections::HashMap<String, documents_core::skill_description::SkillDescription>,
        DocumentError,
    > {
        Ok(std::collections::HashMap::new())
    }
}

impl DocumentUploadReadyService for FakeDocumentService {
    async fn mark_upload_ready(
        &self,
        document_id: &str,
    ) -> Result<UploadReadyOutcome, DocumentError> {
        self.upload_ready_calls
            .lock()
            .unwrap()
            .push(document_id.to_string());
        Ok(self
            .upload_ready_outcome
            .lock()
            .unwrap()
            .unwrap_or(UploadReadyOutcome::Ready))
    }
}

impl DocumentContentEventService for FakeDocumentService {
    async fn publish_sync_content_updated(
        &self,
        document_id: &str,
        editors: Vec<documents_core::events::DocumentSyncEditor>,
    ) -> Result<(), DocumentError> {
        self.sync_content_calls
            .lock()
            .unwrap()
            .push(SyncContentCall {
                document_id: document_id.to_string(),
                editors,
            });
        Ok(())
    }

    async fn publish_content_uploaded(
        &self,
        document_id: &str,
        file_type: FileType,
        document_version_id: Option<String>,
    ) -> Result<(), DocumentError> {
        self.content_uploaded_calls
            .lock()
            .expect("content uploaded calls lock poisoned")
            .push(ContentUploadedCall {
                document_id: document_id.to_string(),
                file_type,
                document_version_id,
            });
        Ok(())
    }
}

impl DocumentCreationService for FakeDocumentService {
    async fn create_document(
        &self,
        principal: &CreationPrincipal,
        document: NewDocument,
        job_id: Option<String>,
    ) -> Result<CreateDocumentResponseData, DocumentError> {
        DocumentService::create_document(self, principal, document, job_id).await
    }

    async fn existing_task(
        &self,
        _: &CreationPrincipal,
        _: &str,
    ) -> Result<Option<CreateDocumentResponseData>, DocumentError> {
        panic!("unexpected existing_task call")
    }

    async fn task_content_exists(&self, _: &str) -> Result<bool, DocumentError> {
        panic!("unexpected task_content_exists call")
    }

    async fn check_task_property_values(
        &self,
        _: &CreationPrincipal,
        _: Option<&[documents_core::models::PropertyInput]>,
    ) -> Result<(), DocumentError> {
        Ok(())
    }

    async fn apply_task_properties_strict(
        &self,
        _: &CreationPrincipal,
        _: &str,
        _: &CreateTaskRequest,
    ) -> Result<(), DocumentError> {
        panic!("unexpected apply_task_properties_strict call")
    }

    async fn initialize_canvas(&self, _document_id: &str) -> Result<(), DocumentError> {
        panic!("unexpected Canvas initialization")
    }

    async fn handle_task_properties(
        &self,
        _principal: &CreationPrincipal,
        _document_id: &str,
        _request: &CreateTaskRequest,
    ) -> Result<(), DocumentError> {
        panic!("unexpected creation handle_task_properties call")
    }

    async fn mark_document_uploaded(&self, _document_id: &str) -> Result<(), DocumentError> {
        panic!("unexpected mark_document_uploaded call")
    }

    async fn ready_imported_document(
        &self,
        document_id: &str,
        _edited_at: chrono::DateTime<chrono::Utc>,
    ) -> Result<(), DocumentError> {
        self.set_document_content(
            document_id,
            DocumentContent::ready(DocumentContentLocation::SyncService),
        )
        .await
    }

    async fn set_document_content(
        &self,
        _document_id: &str,
        _content: DocumentContent,
    ) -> Result<(), DocumentError> {
        Ok(())
    }

    async fn cleanup_created_document(&self, _document_id: &str) {
        panic!("unexpected cleanup_created_document call")
    }
}

fn create_document_response(owner: Owner) -> CreateDocumentResponseData {
    CreateDocumentResponseData {
        document_response: DocumentResponse {
            document_metadata: DocumentResponseMetadataWithContent::new(
                DocumentResponseMetadata {
                    appearance: None,
                    document_id: "created-document".to_string(),
                    document_version_id: 1,
                    owner,
                    document_name: "test document".to_string(),
                    file_type: Some("pdf".to_string()),
                    sha: Some("test-sha".to_string()),
                    branched_from_id: None,
                    branched_from_version_id: None,
                    document_family_id: None,
                    document_bom: None,
                    modification_data: None,
                    created_at: None,
                    updated_at: None,
                    sub_type: None,
                },
                DocumentContent::pending(),
            ),
            presigned_url: None,
        },
        content_type: "application/pdf".to_string(),
        file_type: Some("pdf".to_string()),
    }
}

fn get_document_response(document_id: &str) -> GetDocumentResponseData {
    GetDocumentResponseData {
        document_metadata: DocumentMetadataWithContent::new(
            DocumentMetadata {
                appearance: None,
                document_id: document_id.to_string(),
                document_version_id: 1,
                owner: Owner::from_principal_str(JWT_USER_ID)
                    .expect("test user id should be valid"),
                document_name: "resolved document".to_string(),
                file_type: Some("pdf".to_string()),
                sha: Some("test-sha".to_string()),
                project_id: None,
                project_name: None,
                branched_from_id: None,
                branched_from_version_id: None,
                document_family_id: None,
                document_bom: None,
                modification_data: None,
                created_at: None,
                updated_at: None,
                deleted_at: None,
                sub_type: None,
            },
            DocumentContent::pending(),
        ),
        user_access_level: AccessLevel::View,
        view_location: None,
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct DocumentAccessCall {
    user_id: String,
    organization_id: Option<i64>,
    entity_id: String,
    entity_type: EntityType,
}

#[derive(Clone)]
struct FakeEntityAccessService {
    team_info: Arc<Mutex<Option<UserTeamInfo>>>,
    deny_document_access: Arc<Mutex<bool>>,
    denied_entity_type: Arc<Mutex<Option<EntityType>>>,
    document_access_calls: Arc<Mutex<Vec<DocumentAccessCall>>>,
}

impl Default for FakeEntityAccessService {
    fn default() -> Self {
        Self {
            team_info: Arc::new(Mutex::new(None)),
            deny_document_access: Arc::new(Mutex::new(false)),
            denied_entity_type: Arc::new(Mutex::new(None)),
            document_access_calls: Arc::new(Mutex::new(Vec::new())),
        }
    }
}

impl FakeEntityAccessService {
    fn set_team(&self, team_info: Option<UserTeamInfo>) {
        *self.team_info.lock().expect("team info lock poisoned") = team_info;
    }

    fn deny_document_access(&self) {
        *self
            .deny_document_access
            .lock()
            .expect("document access result lock poisoned") = true;
    }

    /// Deny access to every entity of one type, granting the rest.
    fn deny_access_to(&self, entity_type: EntityType) {
        *self.denied_entity_type.lock().unwrap() = Some(entity_type);
    }

    fn document_access_calls(&self) -> Vec<DocumentAccessCall> {
        self.document_access_calls
            .lock()
            .expect("document access calls lock poisoned")
            .clone()
    }
}

impl EntityAccessService for FakeEntityAccessService {
    async fn generate_entity_access_receipt<T: RequiredPermission>(
        &self,
        user_id: &MacroUserId<Lowercase<'_>>,
        user_org_id: Option<i64>,
        entity_id: &str,
        entity_type: EntityType,
    ) -> Result<EntityAccessReceipt<T>, AccessError> {
        self.document_access_calls
            .lock()
            .expect("document access calls lock poisoned")
            .push(DocumentAccessCall {
                user_id: user_id.as_ref().to_string(),
                organization_id: user_org_id,
                entity_id: entity_id.to_string(),
                entity_type,
            });

        if *self
            .deny_document_access
            .lock()
            .expect("document access result lock poisoned")
            || *self.denied_entity_type.lock().unwrap() == Some(entity_type)
        {
            return Err(AccessError::Unauthorized);
        }

        EntityAccessReceipt::try_new_authenticated_user(
            MacroUserIdStr::try_from(user_id.as_ref().to_string())
                .expect("test user id should be valid"),
            entity_access_core::models::Entity {
                entity_id: entity_id.to_string(),
                entity_type,
            },
            EntityPermission::AccessLevel {
                access_level: AccessLevel::Owner,
            },
        )
    }

    async fn generate_bot_entity_access_receipt<T: RequiredPermission>(
        &self,
        bot_id: BotId,
        scope: BotAccessScope,
        entity_id: &str,
        entity_type: EntityType,
    ) -> Result<EntityAccessReceipt<T>, AccessError> {
        let scope = match scope {
            BotAccessScope::User { user_id, .. } => BotReceiptScope::User {
                acting_user: user_id,
            },
            BotAccessScope::Team { team_id } => BotReceiptScope::Team { team_id },
        };
        EntityAccessReceipt::try_new_bot(
            bot_id.into_storage_id(),
            scope,
            entity_access_core::models::Entity {
                entity_id: entity_id.to_string(),
                entity_type,
            },
            EntityPermission::AccessLevel {
                access_level: AccessLevel::Owner,
            },
        )
    }

    async fn get_access_level(
        &self,
        user_id: Option<&MacroUserId<Lowercase<'_>>>,
        entity_id: &str,
        entity_type: EntityType,
    ) -> Result<Option<AccessLevel>, AccessError> {
        if let Some(user_id) = user_id {
            self.document_access_calls
                .lock()
                .expect("document access calls lock poisoned")
                .push(DocumentAccessCall {
                    user_id: user_id.as_ref().to_string(),
                    organization_id: None,
                    entity_id: entity_id.to_string(),
                    entity_type,
                });
        }
        if *self.deny_document_access.lock().unwrap() {
            return Ok(None);
        }
        Ok(Some(AccessLevel::Owner))
    }

    async fn check_access(
        &self,
        _user_id: Option<&MacroUserId<Lowercase<'_>>>,
        _entity_id: &str,
        _entity_type: EntityType,
        _required_level: AccessLevel,
    ) -> Result<AccessLevel, AccessError> {
        panic!("unexpected check_access call")
    }

    async fn check_public_access(
        &self,
        _entity_id: &str,
        _entity_type: EntityType,
        _required_level: AccessLevel,
    ) -> Result<AccessLevel, AccessError> {
        panic!("unexpected check_public_access call")
    }

    async fn get_entity_permission(
        &self,
        _user_id: Option<&MacroUserId<Lowercase<'_>>>,
        _entity_id: &str,
        _entity_type: EntityType,
        _user_org_id: Option<i64>,
    ) -> Result<EntityPermission, AccessError> {
        panic!("unexpected get_entity_permission call")
    }

    async fn get_crm_entity_permission_with_team(
        &self,
        _user_id: Option<&MacroUserId<Lowercase<'_>>>,
        _entity_id: &str,
        _entity_type: EntityType,
    ) -> Result<(EntityPermission, Uuid, TeamRole), AccessError> {
        panic!("unexpected get_crm_entity_permission_with_team call")
    }

    async fn get_users_by_entity(
        &self,
        _entity_id: &str,
        _entity_type: EntityType,
    ) -> Result<Vec<MacroUserIdStr<'static>>, AccessError> {
        panic!("unexpected get_users_by_entity call")
    }

    async fn get_call_channel(
        &self,
        _call_id: &Uuid,
    ) -> Result<Option<CallChannelInfo>, AccessError> {
        panic!("unexpected get_call_channel call")
    }

    async fn get_call_channel_by_channel_id(
        &self,
        _channel_id: &Uuid,
    ) -> Result<Option<CallChannelInfo>, AccessError> {
        panic!("unexpected get_call_channel_by_channel_id call")
    }

    async fn get_user_team(
        &self,
        _user_id: &MacroUserId<Lowercase<'_>>,
    ) -> Result<Option<UserTeamInfo>, AccessError> {
        Ok(*self.team_info.lock().expect("team info lock poisoned"))
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
enum AuthorizationCall {
    Jwt(String),
    Internal {
        provided_key: String,
        claims: InternalIdentityClaims,
    },
}

#[derive(Clone, Default)]
struct FakeAuthorizationService {
    calls: Arc<Mutex<Vec<AuthorizationCall>>>,
}

impl FakeAuthorizationService {
    fn calls(&self) -> Vec<AuthorizationCall> {
        self.calls.lock().expect("auth calls lock poisoned").clone()
    }
}

impl MacroAuthorizationService for FakeAuthorizationService {
    async fn authorize(&self, jwt: &str) -> Result<UserContext, Report<MacroAuthorizationError>> {
        self.calls
            .lock()
            .expect("auth calls lock poisoned")
            .push(AuthorizationCall::Jwt(jwt.to_string()));

        if jwt != JWT_TOKEN {
            return Err(Report::new(MacroAuthorizationError::InvalidCredentials));
        }

        Ok(user_context(JWT_USER_ID))
    }

    async fn authorize_identity(
        &self,
        jwt: &str,
    ) -> Result<
        macro_authorization_core::models::ValidatedCredential,
        Report<MacroAuthorizationError>,
    > {
        self.authorize(jwt)
            .await
            .map(macro_authorization_core::models::ValidatedCredential::session)
    }

    async fn authorize_internal(
        &self,
        provided_key: &str,
        claims: InternalIdentityClaims,
    ) -> Result<Option<UserContext>, Report<MacroAuthorizationError>> {
        self.calls
            .lock()
            .expect("auth calls lock poisoned")
            .push(AuthorizationCall::Internal {
                provided_key: provided_key.to_string(),
                claims: claims.clone(),
            });

        if !matches!(provided_key, STANDARD_INTERNAL_KEY | LEGACY_INTERNAL_KEY) {
            return Err(Report::new(MacroAuthorizationError::InvalidCredentials));
        }

        Ok(claims.user_id.as_deref().map(user_context))
    }

    async fn authorize_user_api_key(
        &self,
        api_key: &str,
    ) -> Result<
        macro_authorization_core::models::AuthorizedUserApiKey,
        Report<MacroAuthorizationError>,
    > {
        if api_key != MANAGER_API_KEY {
            return Err(Report::new(MacroAuthorizationError::InvalidCredentials));
        }
        Ok(macro_authorization_core::models::AuthorizedUserApiKey {
            user_context: user_context(JWT_USER_ID),
            account_manager: Some(macro_authorization_core::models::AccountManagerCredential {
                grant_id: Uuid::nil(),
                manager_user_id: user("macro|agent@example.com"),
                via: macro_authorization_core::models::AccountManagerVia::LegacyKey,
                scopes: macro_authorization_core::models::ScopeSet::ALL,
            }),
        })
    }

    async fn authorize_bot(
        &self,
        bot_token: &str,
        bot_scope: BotScope,
        acting_user: Option<BotActingUserClaims>,
    ) -> Result<BotAuthentication, Report<MacroAuthorizationError>> {
        if bot_token != BOT_TOKEN {
            return Err(Report::new(MacroAuthorizationError::InvalidCredentials));
        }

        Ok(BotAuthentication {
            bot_id: BotId::TEST_A,
            token_id: Uuid::nil(),
            bot_scope,
            team_id: Some(TEAM_ID),
            acting_user: acting_user
                .and_then(|claims| claims.user_id)
                .map(|user_id| MacroUserAuthentication {
                    origin: macro_authorization_core::models::CredentialOrigin::Bot,
                    agent_id: None,
                    agent_via: None,
                    routine_id: None,
                    artifact_id: None,
                    macro_user_id: user(&user_id),
                    user_context: user_context(&user_id),
                }),
        })
    }
}

fn user(user_id: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from(user_id.to_string()).expect("test user id should be valid")
}

fn team_bot() -> CreationPrincipal {
    CreationPrincipal::TeamBot {
        bot: NonSystemBotId::new(BotId::TEST_A).expect("test bot is not a system bot"),
        team: TEAM_ID,
    }
}

fn user_context(user_id: &str) -> UserContext {
    UserContext {
        user_id: user_id.to_string(),
        fusion_user_id: "test-fusion-user".to_string(),
        permissions: None,
        organization_id: Some(TEST_ORGANIZATION_ID),
    }
}

/// Records nothing: these routes never reach mention tracking.
struct NoEntityMentions;

#[async_trait]
impl messages_core::entity_mentions::EntityMentions for NoEntityMentions {
    async fn record_mentions(
        &self,
        _source_entity_type: &str,
        _source_entity_id: &str,
        _user_id: Option<&str>,
        mentions: &[messages_core::entity_mentions::NewEntityMention],
    ) -> Result<u64, rootcause::Report> {
        Ok(mentions.len() as u64)
    }

    async fn delete_mentions_by_source(
        &self,
        _source_entity_ids: &[String],
    ) -> Result<u64, rootcause::Report> {
        Ok(0)
    }
}

struct UnexpectedTaskDedup;

#[async_trait]
impl TaskDuplicateDetection for UnexpectedTaskDedup {
    async fn active_duplicates(
        &self,
        _document_id: &str,
    ) -> Result<Vec<TaskDuplicate>, TaskDedupError> {
        panic!("unexpected duplicate lookup")
    }

    async fn dismiss_matches(
        &self,
        _document_id: &str,
        _match_ids: &[Uuid],
        _dismissed_by: &str,
    ) -> Result<(), TaskDedupError> {
        panic!("unexpected duplicate dismissal")
    }

    async fn ensure_match_contains(
        &self,
        _document_id: &str,
        _match_id: Uuid,
    ) -> Result<(), TaskDedupError> {
        panic!("unexpected duplicate match validation")
    }

    async fn dismiss_match_by_id(&self, _match_id: Uuid) -> Result<(), TaskDedupError> {
        panic!("unexpected duplicate dismissal by id")
    }

    async fn similarity_search(
        &self,
        _owner: &str,
        _team_id: Option<Uuid>,
        _title: &str,
        _markdown: &EmbeddingMarkdown,
    ) -> Result<Vec<TaskSimilarityResult>, TaskDedupError> {
        panic!("unexpected task similarity search")
    }

    async fn detect_new_task(&self, _task: NewTask) -> Result<Vec<String>, TaskDedupError> {
        panic!("unexpected duplicate detection")
    }
}

/// Building the router registers every route once: axum panics on a second
/// handler for the same method and path, which compiles but kills document
/// storage at startup.
#[tokio::test]
async fn the_documents_router_builds_with_every_route_registered_once() {
    let (_router, _documents, _access, _authorization) = test_router();
}

fn test_router() -> (
    Router,
    Arc<FakeDocumentService>,
    FakeEntityAccessService,
    FakeAuthorizationService,
) {
    test_router_with(NonUserOwners::Disabled)
}

fn test_router_with(
    non_user_owners: NonUserOwners,
) -> (
    Router,
    Arc<FakeDocumentService>,
    FakeEntityAccessService,
    FakeAuthorizationService,
) {
    let (state, document_service, access_service, authorization_service) =
        test_state(non_user_owners);
    (
        router_for(state),
        document_service,
        access_service,
        authorization_service,
    )
}

#[cfg(feature = "ai_tools")]
fn canvas_routes(
    worker_url: &str,
) -> super::CanvasRouteDeps<documents_outbound::editing_worker_client::ReqwestEditingWorkerClient> {
    super::CanvasRouteDeps {
        worker: Arc::new(
            documents_outbound::editing_worker_client::ReqwestEditingWorkerClient::from_url(
                worker_url.to_string(),
            ),
        ),
        admission: Arc::new(ai_billing_core::admission::DisabledAiAdmissionService),
        recorder: Arc::new(ai_usage_core::NoOpUsageRecorder),
        images: Arc::new(documents_core::rendered_images::fake::FakeRenderedImages::default()),
    }
}

type TestState = DocumentRouterState<
    FakeDocumentService,
    FakeEntityAccessService,
    FakeAuthorizationService,
    ClientDocumentAdapters,
>;

/// Router state whose file stores and upstream services are unreachable;
/// file-document tests replace them.
fn test_state(
    non_user_owners: NonUserOwners,
) -> (
    TestState,
    Arc<FakeDocumentService>,
    FakeEntityAccessService,
    FakeAuthorizationService,
) {
    let pool = PgPoolOptions::new()
        .connect_lazy("postgres://postgres:postgres@localhost/documents-router-test")
        .expect("test database URL should be valid");
    let document_service = Arc::new(FakeDocumentService::default());
    let authorization_service = FakeAuthorizationService::default();
    let access_service = FakeEntityAccessService::default();
    let lexical_client = Arc::new(LexicalClient::new(
        "unused-internal-key".to_string(),
        "http://localhost/lexical".to_string(),
    ));
    let creator = DocumentCreator::new(
        document_service.clone(),
        LexicalSyncMarkdownInitializer::new(
            documents_outbound::clients::LexicalDocuments::new(lexical_client.as_ref().clone()),
            documents_outbound::clients::SyncServiceDocuments::new(SyncServiceClient::new(
                "unused-internal-key".to_string(),
                "http://localhost/sync".to_string(),
            )),
        ),
        ReqwestDocumentBytesUploader::default(),
        LexicalCommsMentionTracker::new(Arc::new(NoEntityMentions), lexical_client.clone()),
    );
    let state = DocumentRouterState {
        service: document_service.clone(),
        access_service: Arc::new(access_service.clone()),
        authorization_state: MacroAuthorizationState::new(Arc::new(authorization_service.clone())),
        pool,
        task_dedup_service: Arc::new(UnexpectedTaskDedup),
        lexical_client,
        creator,
        #[cfg(feature = "ai_tools")]
        ai_editing: Arc::new(documents_core::ai_editing::AiEditingService::new(
            Arc::new(
                documents_outbound::editing_worker_client::ReqwestEditingWorkerClient::from_url(
                    "http://localhost/unused-editing-worker".to_string(),
                ),
            ),
            Arc::new(ai_billing_core::admission::DisabledAiAdmissionService),
            Arc::new(ai_usage_core::NoOpUsageRecorder),
        )),
        #[cfg(feature = "ai_tools")]
        editing_worker: Arc::new(
            documents_outbound::editing_worker_client::ReqwestEditingWorkerClient::from_url(
                "http://localhost/unused-editing-worker".to_string(),
            ),
        ),
        #[cfg(feature = "ai_tools")]
        messages: Arc::new(messages_core::api::MockMessageServiceApi::new()),
        spreadsheet: Arc::new(documents_core::spreadsheet::SpreadsheetService::new(
            document_service.clone(),
            Arc::new(
                documents_outbound::editing_worker_client::ReqwestEditingWorkerClient::from_url(
                    "http://localhost/unused-editing-worker".to_string(),
                ),
            ),
            "unused-jwt-secret".to_string(),
        )),
        #[cfg(feature = "ai_tools")]
        canvas: canvas_routes("http://localhost/unused-editing-worker"),
        #[cfg(feature = "ai_tools")]
        spreadsheet_ai_edit: Arc::new(documents_core::spreadsheet::SpreadsheetAiEditService::new(
            document_service.clone(),
            Arc::new(
                documents_outbound::editing_worker_client::ReqwestEditingWorkerClient::from_url(
                    "http://localhost/unused-editing-worker".to_string(),
                ),
            ),
            "unused-jwt-secret".to_string(),
            Arc::new(ai_billing_core::admission::DisabledAiAdmissionService),
            Arc::new(ai_usage_core::NoOpUsageRecorder),
        )),
        #[cfg(feature = "ai_tools")]
        presentations: Arc::new(documents_core::presentation::PresentationService::new(
            Arc::new(documents_core::presentation::NoPresentationFiles),
        )),
        #[cfg(feature = "ai_tools")]
        word_documents: Arc::new(documents_core::word_document::WordDocumentService::new(
            document_service.clone(),
            Arc::new(
                documents_outbound::editing_worker_client::ReqwestEditingWorkerClient::from_url(
                    "http://localhost/unused-editing-worker".to_string(),
                ),
            ),
            Arc::new(documents_outbound::clients::SyncServiceDocuments::new(
                Arc::new(SyncServiceClient::new(
                    "unused-internal-key".to_string(),
                    "http://localhost/sync".to_string(),
                )),
            )),
            Arc::new(documents_core::word_document::NoWordDocumentFiles),
            "unused-jwt-secret".to_string(),
        )),
        #[cfg(feature = "ai_tools")]
        designs: Arc::new(documents_core::design::DesignService::new(Arc::new(
            documents_core::design::NoDesignFiles,
        ))),
        #[cfg(feature = "ai_tools")]
        photoshop_documents: Arc::new(documents_core::photoshop::PhotoshopService::new(Arc::new(
            documents_core::photoshop::NoPhotoshopFiles,
        ))),
        #[cfg(feature = "ai_tools")]
        illustrator_documents: Arc::new(documents_core::illustrator::IllustratorService::new(
            Arc::new(documents_core::illustrator::NoIllustratorFiles),
        )),
        document_permission_jwt_secret: "unused-jwt-secret".to_string(),
        non_user_owners,
        adapters: ClientDocumentAdapters::new(
            LexicalClient::new(
                "unused-internal-key".to_string(),
                "http://localhost/lexical".to_string(),
            ),
            SyncServiceClient::new(
                "unused-internal-key".to_string(),
                "http://localhost/sync".to_string(),
            ),
        ),
    };
    (
        state,
        document_service,
        access_service,
        authorization_service,
    )
}

fn router_for(state: TestState) -> Router {
    documents_router::<
        FakeDocumentService,
        FakeEntityAccessService,
        FakeAuthorizationService,
        TestState,
        ClientDocumentAdapters,
    >(state.clone())
    .route(
        "/{document_id}/content-uploaded",
        axum::routing::post(
            content_uploaded_handler::<
                FakeDocumentService,
                FakeEntityAccessService,
                FakeAuthorizationService,
                ClientDocumentAdapters,
            >,
        ),
    )
    .route(
        "/{document_id}/upload-ready",
        axum::routing::post(
            super::upload_ready::upload_ready_handler::<
                FakeDocumentService,
                FakeEntityAccessService,
                FakeAuthorizationService,
                ClientDocumentAdapters,
            >,
        ),
    )
    .route(
        "/{document_id}/sync-content-updated",
        axum::routing::post(
            super::sync_content_updated::sync_content_updated_handler::<
                FakeDocumentService,
                FakeEntityAccessService,
                FakeAuthorizationService,
                ClientDocumentAdapters,
            >,
        ),
    )
    .route(
        "/internal",
        axum::routing::post(
            create_document_internal_handler::<
                FakeDocumentService,
                FakeEntityAccessService,
                FakeAuthorizationService,
                ClientDocumentAdapters,
            >,
        ),
    )
    .with_state(state)
}

fn create_request() -> Builder {
    Request::post("/").header("content-type", "application/json")
}

fn internal_create_request() -> Builder {
    Request::post("/internal").header("content-type", "application/json")
}

fn with_user_bot(builder: Builder) -> Builder {
    builder
        .header(BOT_TOKEN_HEADER, BOT_TOKEN)
        .header(BOT_SCOPE_HEADER, "user")
        .header(BOT_FOR_MACRO_USER_ID_HEADER, JWT_USER_ID)
}

fn with_team_bot(builder: Builder) -> Builder {
    builder
        .header(BOT_TOKEN_HEADER, BOT_TOKEN)
        .header(BOT_SCOPE_HEADER, "team")
}

fn with_user_bot_without_acting_user(builder: Builder) -> Builder {
    builder
        .header(BOT_TOKEN_HEADER, BOT_TOKEN)
        .header(BOT_SCOPE_HEADER, "user")
}

fn with_jwt(builder: Builder) -> Builder {
    builder.header("authorization", format!("Bearer {JWT_TOKEN}"))
}

fn with_manager_key(builder: Builder) -> Builder {
    builder.header(
        macro_authorization_inbound::USER_API_KEY_HEADER,
        MANAGER_API_KEY,
    )
}

fn with_internal_caller(builder: Builder) -> Builder {
    builder
        .header(INTERNAL_API_KEY_HEADER, STANDARD_INTERNAL_KEY)
        .header(INTERNAL_MACRO_USER_ID_HEADER, STANDARD_INTERNAL_USER_ID)
}

type Authenticate = fn(Builder) -> Builder;

fn creating_callers() -> [(Authenticate, NonUserOwners, CreationPrincipal); 4] {
    [
        (
            with_jwt,
            NonUserOwners::Disabled,
            CreationPrincipal::User(user(JWT_USER_ID)),
        ),
        (
            with_user_bot,
            NonUserOwners::Disabled,
            CreationPrincipal::BotForUser {
                bot: BotId::TEST_A,
                user: user(JWT_USER_ID),
            },
        ),
        (with_team_bot, NonUserOwners::Enabled, team_bot()),
        (
            with_internal_caller,
            NonUserOwners::Disabled,
            CreationPrincipal::User(user(STANDARD_INTERNAL_USER_ID)),
        ),
    ]
}

fn request_body(email_attachment_id: Option<Uuid>) -> Body {
    Body::from(
        serde_json::to_vec(&json!({
            "sha": "test-sha",
            "documentName": "test document.pdf",
            "fileType": "pdf",
            "emailAttachmentId": email_attachment_id,
        }))
        .expect("request should serialize"),
    )
}

fn finish_request(builder: Builder, email_attachment_id: Option<Uuid>) -> Request<Body> {
    builder
        .body(request_body(email_attachment_id))
        .expect("request should build")
}

async fn send(router: &Router, request: Request<Body>) -> (StatusCode, Value) {
    let response = router.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = response
        .into_body()
        .collect()
        .await
        .expect("response body should collect")
        .to_bytes();
    let body = serde_json::from_slice(&bytes).expect("response should contain JSON");

    (status, body)
}

async fn send_status(router: &Router, request: Request<Body>) -> StatusCode {
    router.clone().oneshot(request).await.unwrap().status()
}

fn team_slug_request(slug: &str) -> Builder {
    Request::get(format!("/slug/{slug}"))
}

fn team_member() -> UserTeamInfo {
    UserTeamInfo {
        team_id: TEAM_ID,
        role: TeamRole::Member,
    }
}

#[tokio::test]
async fn get_document_by_team_slug_succeeds_without_document_id_middleware() {
    let (router, document_service, access_service, _authorization_service) = test_router();
    access_service.set_team(Some(team_member()));
    document_service
        .set_team_slug_result(TeamSlugResult::Success(RESOLVED_DOCUMENT_ID.to_string()));
    let request = team_slug_request("ENG-42")
        .header("authorization", format!("Bearer {JWT_TOKEN}"))
        .body(Body::empty())
        .expect("request should build");

    assert_eq!(send_status(&router, request).await, StatusCode::OK);
    assert_eq!(
        document_service.team_slug_calls(),
        [TeamSlugCall {
            team_id: TEAM_ID.to_string(),
            user_id: JWT_USER_ID.to_string(),
            slug: "ENG-42".to_string(),
        }]
    );
    assert_eq!(
        access_service.document_access_calls(),
        [DocumentAccessCall {
            user_id: JWT_USER_ID.to_string(),
            organization_id: Some(i64::from(TEST_ORGANIZATION_ID)),
            entity_id: RESOLVED_DOCUMENT_ID.to_string(),
            entity_type: EntityType::Document,
        }]
    );
    assert_eq!(
        document_service.get_document_calls(),
        [RESOLVED_DOCUMENT_ID.to_string()]
    );
    assert!(document_service.internal_get_calls().is_empty());
}

#[tokio::test]
async fn get_document_by_team_slug_requires_credentials_and_team_membership() {
    let (router, document_service, _access_service, _authorization_service) = test_router();
    let missing_credentials = team_slug_request("ENG-42")
        .body(Body::empty())
        .expect("request should build");

    assert_eq!(
        send_status(&router, missing_credentials).await,
        StatusCode::UNAUTHORIZED
    );
    assert!(document_service.team_slug_calls().is_empty());
    assert!(document_service.internal_get_calls().is_empty());

    let (router, document_service, _access_service, _authorization_service) = test_router();
    let missing_team = team_slug_request("ENG-42")
        .header("authorization", format!("Bearer {JWT_TOKEN}"))
        .body(Body::empty())
        .expect("request should build");

    assert_eq!(
        send_status(&router, missing_team).await,
        StatusCode::UNAUTHORIZED
    );
    assert!(document_service.team_slug_calls().is_empty());
    assert!(document_service.internal_get_calls().is_empty());
}

#[tokio::test]
async fn get_document_by_team_slug_preserves_document_access_denial() {
    let (router, document_service, access_service, _authorization_service) = test_router();
    access_service.set_team(Some(team_member()));
    access_service.deny_document_access();
    document_service
        .set_team_slug_result(TeamSlugResult::Success(RESOLVED_DOCUMENT_ID.to_string()));
    let request = team_slug_request("ENG-42")
        .header("authorization", format!("Bearer {JWT_TOKEN}"))
        .body(Body::empty())
        .expect("request should build");

    assert_eq!(
        send_status(&router, request).await,
        StatusCode::UNAUTHORIZED
    );
    assert!(document_service.get_document_calls().is_empty());
    assert!(document_service.internal_get_calls().is_empty());
}

#[tokio::test]
async fn get_document_by_team_slug_preserves_domain_error_statuses() {
    let (router, document_service, access_service, _authorization_service) = test_router();
    access_service.set_team(Some(team_member()));
    document_service.set_team_slug_result(TeamSlugResult::BadRequest(
        "invalid team-task slug".to_string(),
    ));
    let malformed_request = team_slug_request("invalid")
        .header("authorization", format!("Bearer {JWT_TOKEN}"))
        .body(Body::empty())
        .expect("request should build");

    assert_eq!(
        send_status(&router, malformed_request).await,
        StatusCode::BAD_REQUEST
    );

    document_service.set_team_slug_result(TeamSlugResult::NotFound("ENG-999".to_string()));
    let missing_request = team_slug_request("ENG-999")
        .header("authorization", format!("Bearer {JWT_TOKEN}"))
        .body(Body::empty())
        .expect("request should build");

    assert_eq!(
        send_status(&router, missing_request).await,
        StatusCode::NOT_FOUND
    );
    assert!(access_service.document_access_calls().is_empty());
    assert!(document_service.get_document_calls().is_empty());
    assert!(document_service.internal_get_calls().is_empty());
}

#[tokio::test]
async fn content_uploaded_requires_internal_authentication_and_forwards_request() {
    let (router, document_service, _access_service, authorization_service) = test_router();
    let body = || {
        Body::from(
            serde_json::to_vec(&json!({
                "file_type": "pdf",
                "document_version_id": "convert",
            }))
            .expect("request should serialize"),
        )
    };

    let jwt_request = Request::post("/content-document/content-uploaded")
        .header("authorization", format!("Bearer {JWT_TOKEN}"))
        .header("content-type", "application/json")
        .body(body())
        .expect("request should build");
    assert_eq!(
        send_status(&router, jwt_request).await,
        StatusCode::FORBIDDEN
    );
    assert!(document_service.content_uploaded_calls().is_empty());

    let internal_request = Request::post("/content-document/content-uploaded")
        .header(INTERNAL_API_KEY_HEADER, STANDARD_INTERNAL_KEY)
        .header("content-type", "application/json")
        .body(body())
        .expect("request should build");
    assert_eq!(send_status(&router, internal_request).await, StatusCode::OK);
    assert_eq!(
        document_service.content_uploaded_calls(),
        [ContentUploadedCall {
            document_id: "content-document".to_string(),
            file_type: FileType::Pdf,
            document_version_id: Some("convert".to_string()),
        }]
    );
    assert_eq!(
        authorization_service.calls(),
        [
            AuthorizationCall::Jwt(JWT_TOKEN.to_string()),
            AuthorizationCall::Internal {
                provided_key: STANDARD_INTERNAL_KEY.to_string(),
                claims: InternalIdentityClaims::default(),
            },
        ]
    );
}

#[tokio::test]
async fn upload_ready_requires_internal_authentication() {
    let (router, document_service, _access_service, _authorization_service) = test_router();

    let jwt_request = Request::post("/uploaded-document/upload-ready")
        .header("authorization", format!("Bearer {JWT_TOKEN}"))
        .body(Body::empty())
        .expect("request should build");
    assert_eq!(
        send_status(&router, jwt_request).await,
        StatusCode::FORBIDDEN
    );
    assert!(
        document_service
            .upload_ready_calls
            .lock()
            .unwrap()
            .is_empty()
    );

    let internal_request = Request::post("/uploaded-document/upload-ready")
        .header(INTERNAL_API_KEY_HEADER, STANDARD_INTERNAL_KEY)
        .body(Body::empty())
        .expect("request should build");
    assert_eq!(send_status(&router, internal_request).await, StatusCode::OK);
    assert_eq!(
        *document_service.upload_ready_calls.lock().unwrap(),
        ["uploaded-document"]
    );
}

#[tokio::test]
async fn upload_ready_answers_conflict_while_storage_lacks_the_upload() {
    let (router, document_service, _access_service, _authorization_service) = test_router();
    *document_service.upload_ready_outcome.lock().unwrap() = Some(UploadReadyOutcome::NotUploaded);

    let request = Request::post("/uploaded-document/upload-ready")
        .header(INTERNAL_API_KEY_HEADER, STANDARD_INTERNAL_KEY)
        .body(Body::empty())
        .expect("request should build");
    assert_eq!(send_status(&router, request).await, StatusCode::CONFLICT);
}

#[tokio::test]
async fn snapshot_upload_requires_internal_api_key() {
    let snapshot = b"snapshot bytes";
    let (router, document_service, _access_service, authorization_service) = test_router();

    let jwt_request = Request::put("/snapshot-document/snapshot")
        .header("authorization", format!("Bearer {JWT_TOKEN}"))
        .body(Body::from(snapshot.as_slice()))
        .expect("request should build");
    assert_eq!(
        send_status(&router, jwt_request).await,
        StatusCode::FORBIDDEN
    );
    assert!(document_service.upload_snapshot_calls().is_empty());
    assert_eq!(
        authorization_service.calls(),
        [AuthorizationCall::Jwt(JWT_TOKEN.to_string())]
    );

    let internal_request = Request::put("/snapshot-document/snapshot")
        .header(INTERNAL_API_KEY_HEADER, STANDARD_INTERNAL_KEY)
        .body(Body::from(snapshot.as_slice()))
        .expect("request should build");
    assert_eq!(send_status(&router, internal_request).await, StatusCode::OK);
    assert_eq!(
        document_service.upload_snapshot_calls(),
        [UploadSnapshotCall {
            document_id: "snapshot-document".to_string(),
            bytes: snapshot.to_vec(),
        }]
    );
    assert_eq!(
        authorization_service.calls(),
        [
            AuthorizationCall::Jwt(JWT_TOKEN.to_string()),
            AuthorizationCall::Internal {
                provided_key: STANDARD_INTERNAL_KEY.to_string(),
                claims: InternalIdentityClaims::default(),
            }
        ]
    );
}

#[tokio::test]
async fn legacy_internal_headers_reach_the_internal_only_creation_path() {
    let email_attachment_id = Uuid::new_v4();
    let (router, document_service, _access_service, authorization_service) = test_router();
    let request = finish_request(
        internal_create_request()
            .header(LEGACY_INTERNAL_API_KEY_HEADER, LEGACY_INTERNAL_KEY)
            .header(LEGACY_INTERNAL_USER_ID_HEADER, LEGACY_INTERNAL_USER_ID),
        Some(email_attachment_id),
    );

    let (status, _body) = send(&router, request).await;

    assert_eq!(status, StatusCode::OK);
    assert!(document_service.create_calls().is_empty());
    assert_eq!(
        document_service.import_calls(),
        [ImportEmailAttachmentCall {
            user_id: LEGACY_INTERNAL_USER_ID.to_string(),
            email_attachment_id,
        }]
    );
    assert!(!authorization_service.calls().is_empty());
    assert!(authorization_service.calls().iter().all(|call| matches!(
        call,
        AuthorizationCall::Internal { provided_key, .. }
            if provided_key == LEGACY_INTERNAL_KEY
    )));
}

#[tokio::test]
async fn standard_internal_headers_reach_the_document_service() {
    let (router, document_service, _access_service, authorization_service) = test_router();
    let request = finish_request(
        internal_create_request()
            .header(INTERNAL_API_KEY_HEADER, STANDARD_INTERNAL_KEY)
            .header(INTERNAL_MACRO_USER_ID_HEADER, STANDARD_INTERNAL_USER_ID),
        None,
    );

    let (status, _body) = send(&router, request).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        document_service.create_calls(),
        [CreateDocumentCall {
            principal: CreationPrincipal::User(user(STANDARD_INTERNAL_USER_ID)),
        }]
    );
    assert!(document_service.import_calls().is_empty());
    assert!(!authorization_service.calls().is_empty());
    assert!(authorization_service.calls().iter().all(|call| matches!(
        call,
        AuthorizationCall::Internal { provided_key, .. }
            if provided_key == STANDARD_INTERNAL_KEY
    )));
}

/// Different internal keys under the standard and legacy headers are two
/// credentials, and which one the request acts with can't be told: refused
/// before any is authorized.
#[tokio::test]
async fn different_keys_under_the_standard_and_legacy_headers_are_refused() {
    let (router, document_service, _access_service, authorization_service) = test_router();
    let request = finish_request(
        internal_create_request()
            .header(INTERNAL_API_KEY_HEADER, STANDARD_INTERNAL_KEY)
            .header(INTERNAL_MACRO_USER_ID_HEADER, STANDARD_INTERNAL_USER_ID)
            .header(LEGACY_INTERNAL_API_KEY_HEADER, LEGACY_INTERNAL_KEY)
            .header(LEGACY_INTERNAL_USER_ID_HEADER, LEGACY_INTERNAL_USER_ID),
        None,
    );

    let (status, _body) = send(&router, request).await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(document_service.create_calls().is_empty());
    assert!(authorization_service.calls().is_empty());
}

#[tokio::test]
async fn jwt_user_cannot_create_a_document_for_an_email_attachment() {
    let email_attachment_id = Uuid::new_v4();
    let (router, document_service, _access_service, _authorization_service) = test_router();
    let request = finish_request(
        create_request().header("authorization", format!("Bearer {JWT_TOKEN}")),
        Some(email_attachment_id),
    );

    let (status, body) = send(&router, request).await;

    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body, json!({ "message": "unauthorized" }));
    assert!(document_service.create_calls().is_empty());
    assert!(document_service.import_calls().is_empty());
}

#[tokio::test]
async fn public_create_records_the_resolved_creation_principal() {
    for (authenticate, non_user_owners, principal) in creating_callers() {
        let (router, document_service, _access_service, _authorization_service) =
            test_router_with(non_user_owners);
        let request = finish_request(authenticate(create_request()), None);

        let (status, _body) = send(&router, request).await;

        assert_eq!(status, StatusCode::OK, "{principal:?}");
        assert_eq!(
            document_service.create_calls(),
            [CreateDocumentCall { principal }]
        );
    }
}

#[tokio::test]
async fn copy_records_the_resolved_creation_principal() {
    for (authenticate, non_user_owners, principal) in creating_callers() {
        let (router, document_service, _access_service, _authorization_service) =
            test_router_with(non_user_owners);
        let request = authenticate(
            Request::post("/copy-source/copy").header("content-type", "application/json"),
        )
        .body(Body::from(json!({ "documentName": "copy" }).to_string()))
        .expect("request should build");

        let (status, _body) = send(&router, request).await;

        assert_eq!(status, StatusCode::OK, "{principal:?}");
        assert_eq!(document_service.copy_calls(), [principal]);
    }
}

#[tokio::test]
async fn create_routes_reject_callers_that_cannot_create_before_reading_the_body() {
    let callers: [Authenticate; 2] = [with_team_bot, with_user_bot_without_acting_user];

    for path in [
        "/",
        "/create_markdown",
        "/create_canvas",
        "/create_task",
        "/create_snippet",
        "/create_skill",
        "/upload?fileName=notes.txt",
    ] {
        for authenticate in callers {
            let (router, document_service, _access_service, _authorization_service) = test_router();
            let request =
                authenticate(Request::post(path).header("content-type", "application/json"))
                    .body(Body::from("not json"))
                    .expect("request should build");

            let (status, body) = send(&router, request).await;

            assert_eq!(
                (status, body),
                (StatusCode::FORBIDDEN, json!({ "message": "forbidden" })),
                "{path}"
            );
            assert!(document_service.create_calls().is_empty());
            assert!(document_service.copy_calls().is_empty());
        }
    }

    // Copy checks access to the source first, so a missing source and one the
    // caller can't open answer alike; a bot with no acting user fails there.
    let copy_rejections: [(Authenticate, StatusCode, &str); 2] = [
        (with_team_bot, StatusCode::FORBIDDEN, "forbidden"),
        (
            with_user_bot_without_acting_user,
            StatusCode::UNAUTHORIZED,
            "bot user scope requires an acting user",
        ),
    ];
    for (authenticate, status, message) in copy_rejections {
        let (router, document_service, _access_service, _authorization_service) = test_router();
        let request = authenticate(
            Request::post("/copy-source/copy").header("content-type", "application/json"),
        )
        .body(Body::from("not json"))
        .expect("request should build");

        assert_eq!(
            send(&router, request).await,
            (status, json!({ "message": message }))
        );
        assert!(document_service.copy_calls().is_empty());
    }
}

#[tokio::test]
async fn internal_create_routes_reach_body_extraction() {
    for path in [
        "/",
        "/create_markdown",
        "/create_canvas",
        "/create_task",
        "/create_snippet",
        "/create_skill",
        "/copy-source/copy",
    ] {
        let (router, document_service, _access_service, _authorization_service) = test_router();
        let request =
            with_internal_caller(Request::post(path).header("content-type", "application/json"))
                .body(Body::from("not json"))
                .expect("request should build");

        assert_eq!(
            send_status(&router, request).await,
            StatusCode::BAD_REQUEST,
            "{path}"
        );
        assert!(document_service.create_calls().is_empty());
        assert!(document_service.copy_calls().is_empty());
    }
}

#[tokio::test]
async fn internal_create_makes_the_calling_user_the_owner() {
    let (router, document_service, _access_service, _authorization_service) = test_router();
    let request = finish_request(with_jwt(internal_create_request()), None);

    let (status, _body) = send(&router, request).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        document_service.create_calls(),
        [CreateDocumentCall {
            principal: CreationPrincipal::User(user(JWT_USER_ID)),
        }]
    );
}

#[tokio::test]
async fn internal_create_imports_email_attachments_only_for_internal_callers() {
    let email_attachment_id = Uuid::new_v4();
    let (router, document_service, _access_service, _authorization_service) = test_router();

    let from_user = finish_request(
        with_jwt(internal_create_request()),
        Some(email_attachment_id),
    );
    assert_eq!(
        send(&router, from_user).await,
        (
            StatusCode::UNAUTHORIZED,
            json!({ "message": "unauthorized" })
        )
    );
    assert!(document_service.import_calls().is_empty());

    let from_internal = finish_request(
        with_internal_caller(internal_create_request()),
        Some(email_attachment_id),
    );
    let (status, _body) = send(&router, from_internal).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        document_service.import_calls(),
        [ImportEmailAttachmentCall {
            user_id: STANDARD_INTERNAL_USER_ID.to_string(),
            email_attachment_id,
        }]
    );
    assert!(document_service.create_calls().is_empty());
}

#[tokio::test]
async fn internal_create_rejects_bots() {
    let (router, document_service, _access_service, _authorization_service) =
        test_router_with(NonUserOwners::Enabled);

    for authenticate in [with_user_bot as Authenticate, with_team_bot] {
        let request = finish_request(authenticate(internal_create_request()), None);

        assert_eq!(
            send(&router, request).await,
            (StatusCode::FORBIDDEN, json!({ "message": "forbidden" }))
        );
    }
    assert!(document_service.create_calls().is_empty());
}

#[tokio::test]
async fn document_text_endpoint_uses_the_authenticated_view_capability() {
    let (router, documents, access, _) = test_router();
    *documents.document_owner.lock().unwrap() =
        Some(Owner::from_principal_str("macro|different-owner@example.com").unwrap());
    let request = with_jwt(Request::get("/text-document/text-content"))
        .body(Body::empty())
        .unwrap();
    assert_eq!(
        send(&router, request).await,
        (StatusCode::OK, json!({"text":"Extracted PDF text"}))
    );
    assert_eq!(*documents.get_text_calls.lock().unwrap(), ["text-document"]);
    assert_eq!(access.document_access_calls()[0].entity_id, "text-document");
}

#[tokio::test]
async fn document_text_endpoint_does_not_read_when_view_access_is_denied() {
    let (router, documents, access, _) = test_router();
    *documents.document_owner.lock().unwrap() =
        Some(Owner::from_principal_str("macro|different-owner@example.com").unwrap());
    access.deny_document_access();
    let request = with_jwt(Request::get("/text-document/text-content"))
        .body(Body::empty())
        .unwrap();
    assert!(send_status(&router, request).await.is_client_error());
    assert!(documents.get_text_calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn document_text_reads_live_markdown_and_propagates_live_source_failures() {
    use documents_core::text::{LiveMarkdownReader, read_text};
    struct LiveReader(bool);
    impl LiveMarkdownReader for LiveReader {
        async fn markdown(&self, document_id: &str) -> Result<String, DocumentError> {
            assert_eq!(document_id, "live-document");
            if self.0 {
                Ok("# Latest collaborative edit".into())
            } else {
                Err(DocumentError::Gone)
            }
        }
    }
    let documents = FakeDocumentService::default();
    let mut document = documents
        .internal_get_basic_document("live-document")
        .await
        .unwrap();
    document.file_type = Some("md".into());
    let receipt = || {
        EntityAccessReceipt::dangerously_assert_authenticated_user(
            user(JWT_USER_ID),
            "live-document",
            EntityType::Document,
        )
    };
    let result = read_text(&documents, &LiveReader(true), receipt(), &document)
        .await
        .unwrap();
    assert_eq!(result.text.as_deref(), Some("# Latest collaborative edit"));
    assert!(matches!(
        read_text(&documents, &LiveReader(false), receipt(), &document).await,
        Err(DocumentError::Gone)
    ));
    assert!(documents.get_text_calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn document_text_content_route_coexists_with_legacy_extracted_text_route() {
    let (router, _, _, _) = test_router();
    // DSS merges its existing extracted-text router with the documents domain router.
    // A duplicate GET path panics during merge, before the service can start.
    let legacy = Router::new().route(
        "/{document_id}/text",
        axum::routing::get(|| async { axum::Json(json!({"text": "legacy extracted text"})) }),
    );
    let merged = legacy.merge(router);
    let legacy_request = Request::get("/text-document/text")
        .body(Body::empty())
        .unwrap();
    assert_eq!(
        send(&merged, legacy_request).await,
        (StatusCode::OK, json!({"text":"legacy extracted text"}))
    );
    let current_request = with_jwt(Request::get("/text-document/text-content"))
        .body(Body::empty())
        .unwrap();
    assert_eq!(
        send(&merged, current_request).await,
        (StatusCode::OK, json!({"text":"Extracted PDF text"}))
    );
}

#[tokio::test]
async fn canvas_creation_requires_project_edit_access_before_metadata_creation() {
    let (router, documents, access, _) = test_router();
    access.deny_document_access();
    let request = with_jwt(
        Request::post("/create_canvas").header("content-type", "application/json"),
    )
    .body(Body::from(
        json!({ "documentName": "Board", "projectId": "00000000-0000-0000-0000-000000000123" })
            .to_string(),
    ))
    .unwrap();
    let status = send_status(&router, request).await;
    assert!(status.is_client_error());
    assert!(documents.create_calls().is_empty());
    assert_eq!(
        access.document_access_calls()[0].entity_type,
        EntityType::Project
    );
}

#[tokio::test]
async fn a_skill_without_a_use_when_description_is_rejected_before_it_is_created() {
    for description in ["", "Drafts release notes", "Use when one\nand two"] {
        let (router, document_service, _access_service, _authorization_service) = test_router();
        let request =
            with_jwt(Request::post("/create_skill").header("content-type", "application/json"))
                .body(Body::from(
                    json!({ "skillName": "Release notes", "description": description }).to_string(),
                ))
                .expect("request should build");

        assert_eq!(
            send_status(&router, request).await,
            StatusCode::BAD_REQUEST,
            "{description:?}"
        );
        assert!(document_service.create_calls().is_empty());
    }
}

/// An editing worker on a local port that answers each `/canvas` call with the
/// next canned `(status, body)` and records the requests it got.
#[cfg(feature = "ai_tools")]
async fn stub_canvas_worker(answers: Vec<(u16, Value)>) -> (String, Arc<Mutex<Vec<Value>>>) {
    let requests: Arc<Mutex<Vec<Value>>> = Arc::default();
    let answers = Arc::new(Mutex::new(answers.into_iter()));
    let seen = requests.clone();
    let app = Router::new().route(
        "/canvas",
        axum::routing::post(move |axum::Json(body): axum::Json<Value>| {
            let seen = seen.clone();
            let answers = answers.clone();
            async move {
                seen.lock().unwrap().push(body);
                let (status, body) = answers.lock().unwrap().next().unwrap();
                (StatusCode::from_u16(status).unwrap(), axum::Json(body))
            }
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (format!("http://{address}"), requests)
}

#[cfg(feature = "ai_tools")]
fn canvas_request(path: &str, body: Value) -> Request<Body> {
    Request::post(format!("/{RESOLVED_DOCUMENT_ID}/canvas/{path}"))
        .header("authorization", format!("Bearer {JWT_TOKEN}"))
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
        .unwrap()
}

#[cfg(feature = "ai_tools")]
fn canvas_router(worker_url: &str) -> (Router, Arc<FakeDocumentService>) {
    let (mut state, documents, _, _) = test_state(NonUserOwners::Disabled);
    state.canvas = canvas_routes(worker_url);
    *documents.file_type.lock().unwrap() = Some(FileType::Canvas);
    (router_for(state), documents)
}

#[cfg(feature = "ai_tools")]
#[tokio::test]
async fn canvas_scene_reads_the_live_scene_for_the_caller_without_a_bot() {
    let (worker, requests) = stub_canvas_worker(vec![(
        200,
        json!({
            "canvas": "{\"rootId\":\"root\",\"items\":[{\"id\":\"box\"}],\"revision\":\"r1\"}",
            "operationsApplied": 0,
            "summary": "Read the current canvas.",
        }),
    )])
    .await;
    let (router, _) = canvas_router(&worker);

    let (status, body) = send(
        &router,
        canvas_request("scene", json!({ "itemIds": ["box"], "format": "scene" })),
    )
    .await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        body,
        json!({
            "revision": "r1",
            "scene": { "rootId": "root", "items": [{ "id": "box" }], "revision": "r1" },
        })
    );
    let requests = requests.lock().unwrap();
    assert_eq!(
        requests[0]["request"],
        json!({ "action": "read", "itemIds": ["box"], "format": "scene" })
    );
    let token = requests[0]["documentToken"].as_str().unwrap();
    let claims: Value = macro_sync_service_jwt::decode(token, "unused-jwt-secret").unwrap();
    assert_eq!(claims["access_level"], "view");
    assert_eq!(claims["user_id"], JWT_USER_ID);
    assert!(claims.get("actor").is_none_or(Value::is_null));
}

#[cfg(feature = "ai_tools")]
#[tokio::test]
async fn canvas_routes_refuse_other_document_types_before_the_worker() {
    let (worker, requests) = stub_canvas_worker(vec![]).await;
    let (router, documents) = canvas_router(&worker);
    *documents.file_type.lock().unwrap() = Some(FileType::Md);

    let (status, body) = send(&router, canvas_request("scene", json!({}))).await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["error"], "invalid_request");
    assert!(requests.lock().unwrap().is_empty());
}

#[cfg(feature = "ai_tools")]
#[tokio::test]
async fn canvas_edits_say_whether_a_failed_batch_committed_anything() {
    let (worker, requests) = stub_canvas_worker(vec![
        (
            200,
            json!({
                "canvas": "{\"items\":[],\"revision\":\"r2\",\"textLayout\":[]}",
                "operationsApplied": 1,
                "summary": "Applied 1 acknowledged Canvas operations.",
            }),
        ),
        (
            409,
            json!({ "error": "Canvas revision changed.", "outcome": "conflict" }),
        ),
        (
            422,
            json!({ "error": "Item box no longer exists.", "outcome": "rejected" }),
        ),
        (
            502,
            json!({ "error": "Canvas write acknowledgement was lost." }),
        ),
    ])
    .await;
    let (router, _) = canvas_router(&worker);
    let batch = json!({
        "expectedRevision": "a".repeat(64),
        "code": "editor.move(['box'],0,20)",
        "snippets": { "label": "Ready" },
    });

    let (status, body) = send(&router, canvas_request("edits", batch.clone())).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["operationsApplied"], 1);
    assert_eq!(body["revision"], "r2");
    assert_eq!(body["scene"]["textLayout"], json!([]));

    let (status, body) = send(&router, canvas_request("edits", batch.clone())).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(
        body,
        json!({ "error": "revision_conflict", "message": "Canvas revision changed." })
    );

    let (status, body) = send(&router, canvas_request("edits", batch.clone())).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        body,
        json!({ "error": "edit_rejected", "message": "Item box no longer exists." })
    );

    let (status, body) = send(&router, canvas_request("edits", batch)).await;
    assert_eq!(status, StatusCode::BAD_GATEWAY);
    assert_eq!(body["error"], "edit_failed");

    let requests = requests.lock().unwrap();
    assert_eq!(
        requests[0]["request"],
        json!({
            "action": "apply",
            "expectedRevision": "a".repeat(64),
            "code": "editor.move(['box'],0,20)",
            "snippets": { "label": "Ready" },
        })
    );
    let token = requests[0]["documentToken"].as_str().unwrap();
    let claims: Value = macro_sync_service_jwt::decode(token, "unused-jwt-secret").unwrap();
    assert_eq!(claims["access_level"], "edit");
}

#[cfg(feature = "ai_tools")]
#[tokio::test]
async fn canvas_render_keeps_the_png_as_the_callers_static_file() {
    let (worker, _) = stub_canvas_worker(vec![(
        200,
        json!({
            "render": {
                "revision": "r1",
                "clock": {},
                "crop": { "x": 0.0, "y": 0.0, "width": 100.0, "height": 80.0 },
                "width": 200,
                "height": 160,
                "objects": [{ "id": "box", "bounds": { "x": 0.0, "y": 0.0, "width": 10.0, "height": 10.0 } }],
                "unavailable": [],
                "textLayout": [],
                "modelMedia": [{ "type": "image", "mediaType": "image/png", "data": "iVBORw0KGgo=" }],
            },
            "canvas": null,
            "operationsApplied": 0,
            "summary": "Rendered an immutable Canvas snapshot.",
        }),
    )])
    .await;
    let images = Arc::new(documents_core::rendered_images::fake::FakeRenderedImages::default());
    let mut canvas = canvas_routes(&worker);
    canvas.images = images.clone();
    let (mut state, documents, _, _) = test_state(NonUserOwners::Disabled);
    state.canvas = canvas;
    *documents.file_type.lock().unwrap() = Some(FileType::Canvas);
    let router = router_for(state);

    let (status, body) = send(
        &router,
        canvas_request("render", json!({ "itemIds": ["box"] })),
    )
    .await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        body,
        json!({
            "fileId": "file-0",
            "url": "https://static.test/file/file-0",
            "revision": "r1",
            "crop": { "x": 0.0, "y": 0.0, "width": 100.0, "height": 80.0 },
            "width": 200,
            "height": 160,
            "objects": [{ "id": "box", "bounds": { "x": 0.0, "y": 0.0, "width": 10.0, "height": 10.0 } }],
            "unavailable": [],
            "textLayout": [],
        })
    );
    let saved = images.saved();
    assert_eq!(saved[0].owner, JWT_USER_ID);
    assert_eq!(saved[0].png, b"\x89PNG\r\n\x1a\n");
}

#[cfg(feature = "ai_tools")]
#[tokio::test]
async fn canvas_ai_edit_refuses_when_the_editor_applied_nothing_and_asked_back() {
    let (worker, requests) = stub_canvas_worker(vec![
        (
            200,
            json!({
                "operationsApplied": 0,
                "summary": "Need more detail.",
                "clarification": "Which of the two boxes?",
                "usage": [],
            }),
        ),
        (
            200,
            json!({
                "operationsApplied": 2,
                "summary": "Moved one box.",
                "clarification": "Which colour for the other?",
                "usage": [],
            }),
        ),
    ])
    .await;
    let (router, _) = canvas_router(&worker);
    let instructions = json!({ "instructions": "Line the boxes up." });

    let (status, body) = send(&router, canvas_request("ai-edit", instructions.clone())).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        body,
        json!({ "error": "edit_refused", "message": "Which of the two boxes?" })
    );

    let (status, body) = send(&router, canvas_request("ai-edit", instructions)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        body,
        json!({
            "operationsApplied": 2,
            "summary": "Moved one box.",
            "clarification": "Which colour for the other?",
        })
    );
    assert_eq!(
        requests.lock().unwrap()[0]["request"],
        json!({ "action": "edit", "instructions": "Line the boxes up." })
    );
}

#[tokio::test]
async fn missing_email_attachment_is_a_coded_not_found() {
    let response = axum::response::IntoResponse::into_response(DocumentRejection(
        DocumentError::EmailAttachmentNotFound,
    ));
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let body: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(
        body["code"],
        shared_types::document::response::EMAIL_ATTACHMENT_NOT_FOUND_CODE
    );
}

/// A scoped session edits a document but never changes who it's shared with:
/// the path is the same either way, so the handler reads the body.
#[tokio::test]
async fn a_scoped_session_edits_a_document_but_not_its_sharing() {
    use agent_attribution::scope::SessionScope;
    use {agent_attribution::context::Attribution, agent_attribution::context::scope_attribution};

    let (router, documents, _, _) = test_router();
    let edit = |body: Value| {
        with_jwt(Request::patch("/text-document"))
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))
            .unwrap()
    };
    let no_send = Attribution {
        scope: Some(SessionScope::NoSend),
        ..Attribution::default()
    };
    let share = json!({"sharePermission": {"teamShareAccessLevel": "view"}});
    let (status, _) = scope_attribution(no_send, send(&router, edit(share.clone()))).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let rename = json!({"documentName": "Renamed"});
    let (status, _) = scope_attribution(no_send, send(&router, edit(rename))).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = send(&router, edit(share)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(*documents.edit_calls.lock().unwrap(), [false, true]);
}

/// A public link outlasts an account manager's access and reaches anybody,
/// so a manager's key may edit a document and share it with the team, but
/// not open a public link; the owner's session may.
#[tokio::test]
async fn an_account_manager_edits_a_document_but_opens_no_public_link() {
    let (router, documents, _, _) = test_router();
    // Mounted where the service mounts it, so the scope check sees the
    // route's real path (`PATCH /documents/{document_id}`).
    let router = Router::new().nest("/documents", router);
    let edit = |manager: bool, body: Value| {
        let request = Request::patch("/documents/text-document");
        let request = if manager {
            with_manager_key(request)
        } else {
            with_jwt(request)
        };
        request
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))
            .unwrap()
    };
    let public = json!({"sharePermission": {"linkShare": "PUBLIC"}});
    let team = json!({"sharePermission": {"linkShare": "TEAM"}});

    let (status, body) = send(&router, edit(true, public.clone())).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert!(
        body["message"].as_str().is_some_and(
            |message| message.contains(macro_authorization_inbound::ACCOUNT_MANAGER_REFUSAL)
        ),
        "{body}"
    );
    let (status, _) = send(&router, edit(true, team)).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = send(&router, edit(true, json!({"documentName": "Renamed"}))).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = send(&router, edit(false, public)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(*documents.edit_calls.lock().unwrap(), [true, false, true]);
}

/// What a caller gets for `request` on a missing document, next to what it
/// gets on an existing document it has no access to.
async fn missing_and_private(
    request: impl Fn() -> Request<Body>,
) -> (
    (StatusCode, axum::body::Bytes),
    (StatusCode, axum::body::Bytes),
) {
    async fn answer(router: &Router, request: Request<Body>) -> (StatusCode, axum::body::Bytes) {
        let response = router.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let body = response
            .into_body()
            .collect()
            .await
            .expect("response body should collect")
            .to_bytes();
        (status, body)
    }

    // A missing document has no grants either.
    let (router, documents, access, _) = test_router();
    *documents.documents_missing.lock().unwrap() = true;
    access.deny_document_access();
    let missing = answer(&router, request()).await;

    let (router, documents, access, _) = test_router();
    *documents.document_owner.lock().unwrap() =
        Some(Owner::from_principal_str("macro|different-owner@example.com").unwrap());
    access.deny_document_access();
    let private = answer(&router, request()).await;

    (missing, private)
}

#[tokio::test]
async fn a_missing_document_answers_like_one_the_caller_cannot_open() {
    let callers: [(&str, Authenticate); 4] = [
        ("anonymous", |builder| builder),
        ("signed in", with_jwt),
        ("bad credential", |builder| {
            builder.header("authorization", "Bearer not-a-valid-token")
        }),
        ("bot", with_user_bot),
    ];
    for (caller, authenticate) in callers {
        let (missing, private) = missing_and_private(|| {
            authenticate(Request::get("/probe-document/text-content"))
                .body(Body::empty())
                .unwrap()
        })
        .await;
        assert!(missing.0.is_client_error(), "{caller}: {missing:?}");
        assert_ne!(missing.0, StatusCode::NOT_FOUND, "{caller}");
        if caller != "bot" {
            assert_eq!(missing, private, "{caller}");
        }
    }
}

#[tokio::test]
async fn a_missing_document_is_not_found_for_internal_callers() {
    let (router, documents, _access, _) = test_router();
    *documents.documents_missing.lock().unwrap() = true;
    let request = with_internal_caller(Request::get("/probe-document/text-content"))
        .body(Body::empty())
        .unwrap();
    assert_eq!(send_status(&router, request).await, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn copying_a_missing_document_answers_like_one_the_caller_cannot_open() {
    let (missing, private) = missing_and_private(|| {
        with_jwt(Request::post("/probe-document/copy").header("content-type", "application/json"))
            .body(Body::from(json!({ "documentName": "copy" }).to_string()))
            .unwrap()
    })
    .await;
    assert_eq!(missing, private);
    assert_eq!(missing.0, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn snapshot_upload_checks_the_document_only_for_internal_callers() {
    let (missing, private) = missing_and_private(|| {
        with_jwt(Request::put("/probe-document/snapshot"))
            .body(Body::from("snapshot bytes"))
            .unwrap()
    })
    .await;
    assert_eq!(missing, private);
    assert_eq!(missing.0, StatusCode::FORBIDDEN);

    let (router, documents, _access, _) = test_router();
    *documents.documents_missing.lock().unwrap() = true;
    let request = Request::put("/probe-document/snapshot")
        .header(INTERNAL_API_KEY_HEADER, STANDARD_INTERNAL_KEY)
        .body(Body::from("snapshot bytes"))
        .unwrap();
    assert_eq!(send_status(&router, request).await, StatusCode::NOT_FOUND);
    assert!(documents.upload_snapshot_calls().is_empty());
}

#[cfg(feature = "ai_tools")]
#[tokio::test]
async fn commenting_on_a_missing_document_answers_like_one_the_caller_cannot_open() {
    let (missing, private) = missing_and_private(|| {
        with_jwt(
            Request::post("/probe-document/comments/text")
                .header("content-type", "application/json"),
        )
        .body(Body::from(
            json!({ "quote": "some text", "content": "a comment" }).to_string(),
        ))
        .unwrap()
    })
    .await;
    assert_eq!(missing, private);
    assert_eq!(missing.0, StatusCode::FORBIDDEN);
}
