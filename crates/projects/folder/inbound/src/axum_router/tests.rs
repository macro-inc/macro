use entity_access_core::models::TeamRole;
use entity_access_core::preview::MAX_PREVIEW_IDS;
use project_id::ProjectId;
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use axum::{
    Router,
    body::Body,
    http::{Request, StatusCode, request::Builder},
    response::IntoResponse,
};
use bot_id::NonSystemBotId;
use bulk_upload_types::{
    UploadExtractFolderRequest, UploadExtractFolderResponseData, UploadExtractStatusResponseData,
    UploadFolderProgress, UploadFolderStatus,
};
use entity_registry_core::NonUserOwners;
use http_body_util::BodyExt;
use macro_user_id::{lowercased::Lowercase, user_id::MacroUserId, user_id::MacroUserIdStr};
use model_owner::{CreationPrincipal, Owner};
use model_user::UserContext;
use permissions_types::share_permission::{
    SharePermissionV2, access_level::AccessLevel as ShareAccessLevel,
};
use rootcause::Report;
use serde_json::{Value, json};
use shared_types::{
    folder::{FileSystemNodeWithIds, UploadFolderRequest, UploadFolderResponseData},
    item::ItemWithUserAccessLevel,
    project::{
        BasicProject, PendingProject, Project, ProjectPreview, ProjectPreviewData, WithProjectId,
        request::{CreateProjectRequest, PatchProjectRequestV2},
        response::GetProjectResponseData,
    },
};
use tokio::sync::{Notify, oneshot};
use tower::ServiceExt;
use uuid::Uuid;
use {
    entity_access_core::models::AccessError, entity_access_core::models::AccessLevel,
    entity_access_core::models::BotAccessScope, entity_access_core::models::BotId,
    entity_access_core::models::CallChannelInfo, entity_access_core::models::EntityAccessReceipt,
    entity_access_core::models::EntityPermission, entity_access_core::models::EntityType,
    entity_access_core::models::RequiredPermission, entity_access_core::models::UserTeamInfo,
    entity_access_core::ports::EntityAccessService,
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
    macro_authorization_inbound::MacroAuthorizationState,
};

use super::{ProjectRouterState, internal_upload_router, projects_router};
use folder_core::{
    models::{ProjectError, PurgedProjectTree, RevertDeleteResult, SoftDeleteResult},
    ports::ProjectService,
};

const TOKEN: &str = "valid-token";
const INTERNAL_KEY: &str = "internal-key";
const BOT_TOKEN: &str = "valid-bot-token";
const USER_ID: &str = "macro|router@example.com";
const PROJECT_ID: &str = "project-1";
const TEAM_ID: Uuid = Uuid::from_u128(0x7ea4);

#[derive(Clone)]
struct FakeProjectService {
    basic_project: Arc<Mutex<Result<BasicProject, String>>>,
    mutations: Arc<Mutex<Vec<&'static str>>>,
    permanently_deleted_projects: Arc<Mutex<Vec<BasicProject>>>,
    upload_internal_flags: Arc<Mutex<Vec<bool>>>,
    create_principals: Arc<Mutex<Vec<CreationPrincipal>>>,
    purge_gate: Arc<Mutex<Option<PurgeGate>>>,
}

/// Holds a purge open so a test can drop the request while it runs.
struct PurgeGate {
    started: oneshot::Sender<()>,
    release: Arc<Notify>,
    finished: oneshot::Sender<()>,
}

impl FakeProjectService {
    fn with_project(owner: &str, deleted: bool) -> Self {
        Self {
            basic_project: Arc::new(Mutex::new(Ok(BasicProject {
                id: PROJECT_ID.to_string(),
                user_id: Owner::from_principal_str(owner).expect("owner id should be valid"),
                parent_id: None,
                name: "Project".to_string(),
                deleted_at: deleted.then(chrono::Utc::now),
                initiative_id: None,
            }))),
            mutations: Arc::new(Mutex::new(Vec::new())),
            permanently_deleted_projects: Arc::new(Mutex::new(Vec::new())),
            upload_internal_flags: Arc::new(Mutex::new(Vec::new())),
            create_principals: Arc::new(Mutex::new(Vec::new())),
            purge_gate: Arc::new(Mutex::new(None)),
        }
    }

    fn missing() -> Self {
        Self {
            basic_project: Arc::new(Mutex::new(Err("missing".to_string()))),
            mutations: Arc::new(Mutex::new(Vec::new())),
            permanently_deleted_projects: Arc::new(Mutex::new(Vec::new())),
            upload_internal_flags: Arc::new(Mutex::new(Vec::new())),
            create_principals: Arc::new(Mutex::new(Vec::new())),
            purge_gate: Arc::new(Mutex::new(None)),
        }
    }
}

impl ProjectService for FakeProjectService {
    async fn list_projects(
        &self,
        _user_id: MacroUserIdStr<'static>,
    ) -> Result<Vec<Project>, ProjectError> {
        Ok(vec![project()])
    }

    async fn list_accessible_projects(
        &self,
        _user_id: MacroUserIdStr<'static>,
    ) -> Result<Vec<Project>, ProjectError> {
        Ok(vec![project()])
    }

    async fn list_pending_projects(
        &self,
        _user_id: MacroUserIdStr<'static>,
    ) -> Result<Vec<PendingProject>, ProjectError> {
        Ok(Vec::new())
    }

    async fn get_project(
        &self,
        _receipt: EntityAccessReceipt<entity_access_core::models::ViewAccessLevel>,
    ) -> Result<GetProjectResponseData, ProjectError> {
        Ok(GetProjectResponseData {
            project_metadata: project(),
            user_access_level: ShareAccessLevel::Owner,
        })
    }

    async fn get_project_content(
        &self,
        _receipt: EntityAccessReceipt<entity_access_core::models::ViewAccessLevel>,
    ) -> Result<Vec<ItemWithUserAccessLevel>, ProjectError> {
        Ok(Vec::new())
    }

    async fn get_project_tree(
        &self,
        _receipt: EntityAccessReceipt<entity_access_core::models::ViewAccessLevel>,
        _limit: usize,
    ) -> Result<folder_core::models::ProjectTree, ProjectError> {
        unreachable!("no HTTP route loads a project tree")
    }

    async fn get_project_permissions(
        &self,
        _receipt: EntityAccessReceipt<entity_access_core::models::OwnerAccessLevel>,
    ) -> Result<SharePermissionV2, ProjectError> {
        panic!("permissions are not used by these tests")
    }

    async fn get_project_access_level(
        &self,
        _receipt: EntityAccessReceipt<entity_access_core::models::ViewAccessLevel>,
    ) -> Result<ShareAccessLevel, ProjectError> {
        Ok(ShareAccessLevel::Owner)
    }

    async fn create_project(
        &self,
        principal: &CreationPrincipal,
        _args: CreateProjectRequest,
    ) -> Result<Project, ProjectError> {
        self.mutations
            .lock()
            .expect("mutation lock poisoned")
            .push("create");
        self.create_principals
            .lock()
            .expect("create principal lock poisoned")
            .push(principal.clone());
        Ok(project())
    }

    async fn folder_has_explicit_grant(
        &self,
        _: EntityAccessReceipt<entity_access_core::models::EditAccessLevel>,
    ) -> Result<bool, ProjectError> {
        unreachable!("import-only grant check")
    }

    async fn folder_reached_by_link(
        &self,
        _: EntityAccessReceipt<entity_access_core::models::EditAccessLevel>,
    ) -> Result<bool, ProjectError> {
        unreachable!("import-only link check")
    }

    async fn folder_has_team_edit_grant(
        &self,
        _: EntityAccessReceipt<entity_access_core::models::EditAccessLevel>,
    ) -> Result<bool, ProjectError> {
        unreachable!("import-only grant check")
    }

    async fn create_project_dated_by_contents(
        &self,
        _principal: &CreationPrincipal,
        _args: CreateProjectRequest,
        _initial_link_share: permissions_types::share_permission::InitialLinkShare,
    ) -> Result<Project, ProjectError> {
        panic!("dated projects are not created by these tests")
    }

    async fn edit_project(
        &self,
        _receipt: EntityAccessReceipt<entity_access_core::models::EditAccessLevel>,
        _project: BasicProject,
        _args: PatchProjectRequestV2,
    ) -> Result<(), ProjectError> {
        if _project.deleted_at.is_some() {
            return Err(ProjectError::CannotModifyDeleted);
        }
        self.mutations
            .lock()
            .expect("mutation lock poisoned")
            .push("edit");
        Ok(())
    }

    async fn soft_delete_project(
        &self,
        _receipt: EntityAccessReceipt<entity_access_core::models::OwnerAccessLevel>,
        _project: BasicProject,
        _actor_user_id: String,
    ) -> Result<SoftDeleteResult, ProjectError> {
        self.mutations
            .lock()
            .expect("mutation lock poisoned")
            .push("delete");
        Ok(SoftDeleteResult {
            project_ids: vec![PROJECT_ID.to_string()],
            document_ids: vec!["document-1".to_string()],
            chat_ids: vec!["chat-1".to_string()],
            detached_initiative_folders: Vec::new(),
        })
    }

    async fn permanently_delete_project(
        &self,
        _receipt: EntityAccessReceipt<entity_access_core::models::OwnerAccessLevel>,
        project: BasicProject,
    ) -> Result<PurgedProjectTree, ProjectError> {
        let gate = self
            .purge_gate
            .lock()
            .expect("purge gate lock poisoned")
            .take();
        let finished = match gate {
            Some(gate) => {
                let _ = gate.started.send(());
                gate.release.notified().await;
                Some(gate.finished)
            }
            None => None,
        };
        self.mutations
            .lock()
            .expect("mutation lock poisoned")
            .push("permanent_delete");
        if let Some(finished) = finished {
            let _ = finished.send(());
        }
        self.permanently_deleted_projects
            .lock()
            .expect("permanently deleted project lock poisoned")
            .push(project);
        Ok(PurgedProjectTree {
            project_ids: vec![PROJECT_ID.to_string()],
            chat_ids: Vec::new(),
            documents: Vec::new(),
            bom_shas: Vec::new(),
        })
    }

    async fn revert_delete_project(
        &self,
        _receipt: EntityAccessReceipt<entity_access_core::models::OwnerAccessLevel>,
        _project: BasicProject,
    ) -> Result<RevertDeleteResult, ProjectError> {
        self.mutations
            .lock()
            .expect("mutation lock poisoned")
            .push("revert");
        Ok(RevertDeleteResult {
            project_ids: vec![PROJECT_ID.to_string()],
            document_ids: Vec::new(),
            chat_ids: Vec::new(),
        })
    }

    async fn upload_folder(
        &self,
        _actor: MacroUserIdStr<'static>,
        internal: bool,
        _args: UploadFolderRequest,
    ) -> Result<UploadFolderResponseData, ProjectError> {
        self.upload_internal_flags
            .lock()
            .expect("upload flag lock poisoned")
            .push(internal);
        Ok(UploadFolderResponseData {
            file_system: FileSystemNodeWithIds::Folder {
                content: HashMap::new(),
                project_id: PROJECT_ID.to_string(),
            },
            destination_map: HashMap::new(),
        })
    }

    async fn create_upload_extract_request(
        &self,
        _actor: MacroUserIdStr<'static>,
        _args: UploadExtractFolderRequest,
    ) -> Result<UploadExtractFolderResponseData, ProjectError> {
        panic!("upload extraction is not used by these tests")
    }

    async fn get_upload_extract_status(
        &self,
        actor: MacroUserIdStr<'static>,
        upload_request_id: &str,
    ) -> Result<UploadExtractStatusResponseData, ProjectError> {
        if actor.as_ref() != USER_ID || upload_request_id != "request-1" {
            return Err(ProjectError::NotFound(upload_request_id.to_string()));
        }
        Ok(UploadExtractStatusResponseData {
            status: UploadFolderStatus::Processing,
            project_id: Some(PROJECT_ID.to_string()),
            progress: Some(UploadFolderProgress {
                files_total: 10_000,
                files_stored: 4_000,
                files_failed: 2,
            }),
        })
    }

    async fn mark_projects_uploaded(
        &self,
        _root_project_id: &ProjectId,
    ) -> Result<Vec<String>, ProjectError> {
        Ok(vec![PROJECT_ID.to_string(), "project-child".to_string()])
    }

    /// Previews only the one project this fake holds; any other id is missing.
    async fn get_batch_preview(
        &self,
        _actor: Option<MacroUserIdStr<'static>>,
        project_ids: Vec<String>,
    ) -> Result<Vec<ProjectPreview>, ProjectError> {
        let project = self
            .basic_project
            .lock()
            .expect("basic project lock poisoned")
            .clone()
            .ok();
        Ok(project_ids
            .into_iter()
            .map(|id| match &project {
                Some(project) if project.id == id => ProjectPreview::Access(ProjectPreviewData {
                    id,
                    name: project.name.clone(),
                    owner: project.user_id.clone(),
                    path: vec![PARENT_FOLDER.to_owned(), project.name.clone()],
                    updated_at: None,
                }),
                _ => ProjectPreview::DoesNotExist(WithProjectId { id }),
            })
            .collect())
    }

    async fn internal_get_basic_project(
        &self,
        _project_id: &ProjectId,
    ) -> Result<BasicProject, ProjectError> {
        self.basic_project
            .lock()
            .expect("basic project lock poisoned")
            .clone()
            .map_err(ProjectError::NotFound)
    }
}

#[derive(Clone)]
struct FakeEntityAccessService {
    access_level: Option<AccessLevel>,
}

impl EntityAccessService for FakeEntityAccessService {
    async fn generate_entity_access_receipt<T: RequiredPermission>(
        &self,
        _user_id: &MacroUserId<Lowercase<'_>>,
        _user_org_id: Option<i64>,
        _entity_id: &str,
        _entity_type: EntityType,
    ) -> Result<EntityAccessReceipt<T>, AccessError> {
        Err(AccessError::Unauthorized)
    }

    async fn generate_bot_entity_access_receipt<T: RequiredPermission>(
        &self,
        _bot_id: BotId,
        _scope: BotAccessScope,
        _entity_id: &str,
        _entity_type: EntityType,
    ) -> Result<EntityAccessReceipt<T>, AccessError> {
        panic!("unexpected bot receipt generation")
    }

    async fn get_access_level(
        &self,
        _user_id: Option<&MacroUserId<Lowercase<'_>>>,
        _entity_id: &str,
        _entity_type: EntityType,
    ) -> Result<Option<AccessLevel>, AccessError> {
        Ok(self.access_level)
    }

    async fn check_access(
        &self,
        _user_id: Option<&MacroUserId<Lowercase<'_>>>,
        _entity_id: &str,
        _entity_type: EntityType,
        _required_level: AccessLevel,
    ) -> Result<AccessLevel, AccessError> {
        panic!("unexpected access check")
    }

    async fn check_public_access(
        &self,
        _entity_id: &str,
        _entity_type: EntityType,
        _required_level: AccessLevel,
    ) -> Result<AccessLevel, AccessError> {
        panic!("unexpected public access check")
    }

    async fn get_entity_permission(
        &self,
        _user_id: Option<&MacroUserId<Lowercase<'_>>>,
        _entity_id: &str,
        _entity_type: EntityType,
        _user_org_id: Option<i64>,
    ) -> Result<EntityPermission, AccessError> {
        panic!("unexpected permission lookup")
    }

    async fn get_crm_entity_permission_with_team(
        &self,
        _user_id: Option<&MacroUserId<Lowercase<'_>>>,
        _entity_id: &str,
        _entity_type: EntityType,
    ) -> Result<(EntityPermission, Uuid, TeamRole), AccessError> {
        panic!("unexpected CRM permission lookup")
    }

    async fn get_users_by_entity(
        &self,
        _entity_id: &str,
        _entity_type: EntityType,
    ) -> Result<Vec<MacroUserIdStr<'static>>, AccessError> {
        panic!("unexpected user lookup")
    }

    async fn get_call_channel(
        &self,
        _call_id: &Uuid,
    ) -> Result<Option<CallChannelInfo>, AccessError> {
        panic!("unexpected call lookup")
    }

    async fn get_call_channel_by_channel_id(
        &self,
        _channel_id: &Uuid,
    ) -> Result<Option<CallChannelInfo>, AccessError> {
        panic!("unexpected channel lookup")
    }

    async fn get_user_team(
        &self,
        _user_id: &MacroUserId<Lowercase<'_>>,
    ) -> Result<Option<UserTeamInfo>, AccessError> {
        panic!("unexpected team lookup")
    }
}

#[derive(Clone, Default)]
struct FakeAuthorizationService;

impl MacroAuthorizationService for FakeAuthorizationService {
    async fn authorize(&self, token: &str) -> Result<UserContext, Report<MacroAuthorizationError>> {
        if token != TOKEN {
            return Err(Report::new(MacroAuthorizationError::InvalidCredentials));
        }
        Ok(user_context(USER_ID))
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
        if provided_key != INTERNAL_KEY {
            return Err(Report::new(MacroAuthorizationError::InvalidCredentials));
        }
        Ok(claims.user_id.map(|user_id| user_context(&user_id)))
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

fn router(service: FakeProjectService, access_level: Option<AccessLevel>) -> Router {
    router_with(service, access_level, NonUserOwners::Disabled)
}

fn router_with(
    service: FakeProjectService,
    access_level: Option<AccessLevel>,
    non_user_owners: NonUserOwners,
) -> Router {
    projects_router::<FakeProjectService, FakeEntityAccessService, FakeAuthorizationService, ()>(
        ProjectRouterState {
            service: Arc::new(service),
            access_service: Arc::new(FakeEntityAccessService { access_level }),
            authorization_state: MacroAuthorizationState::new(Arc::new(FakeAuthorizationService)),
            non_user_owners,
        },
    )
}

fn user(user_id: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from(user_id.to_string()).expect("test user id should be valid")
}

fn user_context(value: &str) -> UserContext {
    UserContext {
        user_id: value.to_string(),
        fusion_user_id: "fusion-user".to_string(),
        permissions: None,
        organization_id: None,
    }
}

fn project() -> Project {
    Project {
        id: PROJECT_ID.to_string(),
        name: "Project".to_string(),
        user_id: Owner::from_principal_str(USER_ID).expect("user id should be valid"),
        parent_id: None,
        created_at: None,
        updated_at: None,
        deleted_at: None,
        initiative_id: None,
    }
}

fn authenticated_request(uri: &str) -> Request<Body> {
    Request::get(uri)
        .header("authorization", format!("Bearer {TOKEN}"))
        .body(Body::empty())
        .expect("request should be valid")
}

fn authenticated_json_request(method: &str, uri: &str, body: Value) -> Request<Body> {
    Request::builder()
        .method(method)
        .uri(uri)
        .header("authorization", format!("Bearer {TOKEN}"))
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
        .expect("request should be valid")
}

fn internal_json_request(method: &str, uri: &str, body: Value) -> Request<Body> {
    Request::builder()
        .method(method)
        .uri(uri)
        .header("x-internal-auth-key", INTERNAL_KEY)
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
        .expect("request should be valid")
}

fn internal_identity_json_request(method: &str, uri: &str, body: Value) -> Request<Body> {
    Request::builder()
        .method(method)
        .uri(uri)
        .header("x-internal-auth-key", INTERNAL_KEY)
        .header("x-internal-macro-user-id", USER_ID)
        .header("x-internal-fusionauth-user-id", "fusion-user")
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
        .expect("request should be valid")
}

type Authenticate = fn(Builder) -> Builder;

fn with_jwt(builder: Builder) -> Builder {
    builder.header("authorization", format!("Bearer {TOKEN}"))
}

fn with_internal_user(builder: Builder) -> Builder {
    builder
        .header("x-internal-auth-key", INTERNAL_KEY)
        .header("x-internal-macro-user-id", USER_ID)
}

fn with_internal_service(builder: Builder) -> Builder {
    builder.header("x-internal-auth-key", INTERNAL_KEY)
}

fn with_user_bot(builder: Builder) -> Builder {
    builder
        .header(BOT_TOKEN_HEADER, BOT_TOKEN)
        .header(BOT_SCOPE_HEADER, "user")
        .header(BOT_FOR_MACRO_USER_ID_HEADER, USER_ID)
}

fn with_user_bot_without_acting_user(builder: Builder) -> Builder {
    builder
        .header(BOT_TOKEN_HEADER, BOT_TOKEN)
        .header(BOT_SCOPE_HEADER, "user")
}

fn with_team_bot(builder: Builder) -> Builder {
    builder
        .header(BOT_TOKEN_HEADER, BOT_TOKEN)
        .header(BOT_SCOPE_HEADER, "team")
}

fn creating_callers() -> [(Authenticate, NonUserOwners, CreationPrincipal); 4] {
    [
        (
            with_jwt,
            NonUserOwners::Disabled,
            CreationPrincipal::User(user(USER_ID)),
        ),
        (
            with_internal_user,
            NonUserOwners::Disabled,
            CreationPrincipal::User(user(USER_ID)),
        ),
        (
            with_user_bot,
            NonUserOwners::Disabled,
            CreationPrincipal::BotForUser {
                bot: BotId::TEST_A,
                user: user(USER_ID),
            },
        ),
        (
            with_team_bot,
            NonUserOwners::Enabled,
            CreationPrincipal::TeamBot {
                bot: NonSystemBotId::new(BotId::TEST_A).expect("test bot is not a system bot"),
                team: TEAM_ID,
            },
        ),
    ]
}

fn create_request(authenticate: Authenticate, body: impl Into<Body>) -> Request<Body> {
    authenticate(Request::post("/").header("content-type", "application/json"))
        .body(body.into())
        .expect("request should be valid")
}

async fn json_body(response: axum::response::Response) -> Value {
    let bytes = response
        .into_body()
        .collect()
        .await
        .expect("response body should be readable")
        .to_bytes();
    serde_json::from_slice(&bytes).expect("response should be JSON")
}

#[tokio::test]
async fn list_projects_returns_exact_success_envelope() {
    let response = router(FakeProjectService::with_project(USER_ID, false), None)
        .oneshot(authenticated_request("/"))
        .await
        .expect("router should respond");

    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        json_body(response).await,
        json!({
            "error": false,
            "data": [{
                "id": PROJECT_ID,
                "name": "Project",
                "userId": USER_ID,
                "createdAt": null,
                "updatedAt": null,
                "deletedAt": null
            }]
        })
    );
}

#[tokio::test]
async fn required_route_rejects_missing_credentials() {
    let request = Request::get("/")
        .body(Body::empty())
        .expect("valid request");
    let response = router(FakeProjectService::with_project(USER_ID, false), None)
        .oneshot(request)
        .await
        .expect("router should respond");

    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

fn preview_request(authenticate: Authenticate) -> Request<Body> {
    authenticate(Request::post("/preview"))
        .header("content-type", "application/json")
        .body(Body::from(
            json!({ "projectIds": [PROJECT_ID, "missing"] }).to_string(),
        ))
        .expect("valid request")
}

fn without_credential(builder: Builder) -> Builder {
    builder
}

/// The folder the fake service puts above every project.
const PARENT_FOLDER: &str = "Parent folder";

/// The preview of the caller's own project, folders above it included.
fn previewed(name: &str) -> Value {
    json!({
        "access": "access",
        "id": PROJECT_ID,
        "name": name,
        "owner": USER_ID,
        "path": [PARENT_FOLDER, name],
        "updatedAt": null,
    })
}

/// A public project's preview for a caller with no credential: the project alone.
fn previewed_alone(name: &str) -> Value {
    json!({
        "access": "access",
        "id": PROJECT_ID,
        "name": name,
        "owner": USER_ID,
        "path": [name],
        "updatedAt": null,
    })
}

/// Each caller gets the project's preview only when it may read the project,
/// and a caller with no credential can't tell a hidden project from a missing one.
#[tokio::test]
async fn preview_describes_only_projects_the_caller_may_read() {
    let hidden = json!({ "access": "no_access", "id": PROJECT_ID });
    let missing = json!({ "access": "does_not_exist", "id": "missing" });
    let missing_hidden = json!({ "access": "no_access", "id": "missing" });
    let cases: [(&str, Authenticate, &str, Option<AccessLevel>, Value); 8] = [
        (
            "anonymous, private",
            without_credential,
            "macro|other@example.com",
            None,
            json!([hidden, missing_hidden]),
        ),
        (
            "anonymous, own id",
            without_credential,
            USER_ID,
            None,
            json!([hidden, missing_hidden]),
        ),
        (
            "anonymous, public",
            without_credential,
            USER_ID,
            Some(AccessLevel::View),
            json!([previewed_alone("Project"), missing_hidden]),
        ),
        (
            "user, not shared",
            with_jwt,
            "macro|other@example.com",
            None,
            json!([hidden, missing]),
        ),
        (
            "user, shared",
            with_jwt,
            "macro|other@example.com",
            Some(AccessLevel::View),
            json!([
                {
                    "access": "access",
                    "id": PROJECT_ID,
                    "name": "Project",
                    "owner": "macro|other@example.com",
                    "path": [PARENT_FOLDER, "Project"],
                    "updatedAt": null,
                },
                missing,
            ]),
        ),
        (
            "user, owner",
            with_jwt,
            USER_ID,
            None,
            json!([previewed("Project"), missing]),
        ),
        (
            "internal for user, owner",
            with_internal_user,
            USER_ID,
            None,
            json!([previewed("Project"), missing]),
        ),
        (
            "internal service",
            with_internal_service,
            "macro|other@example.com",
            None,
            json!([
                {
                    "access": "access",
                    "id": PROJECT_ID,
                    "name": "Project",
                    "owner": "macro|other@example.com",
                    "path": [PARENT_FOLDER, "Project"],
                    "updatedAt": null,
                },
                missing,
            ]),
        ),
    ];
    for (case, authenticate, owner, access_level, expected) in cases {
        let response = router(FakeProjectService::with_project(owner, false), access_level)
            .oneshot(preview_request(authenticate))
            .await
            .expect("router should respond");

        assert_eq!(response.status(), StatusCode::OK, "{case}");
        assert_eq!(
            json_body(response).await,
            json!({ "previews": expected }),
            "{case}"
        );
    }
}

/// A request naming more ids than one batch may is refused before any lookup.
#[tokio::test]
async fn preview_refuses_more_ids_than_one_batch_may_name() {
    let project_ids: Vec<String> = (0..=MAX_PREVIEW_IDS).map(|i| format!("id-{i}")).collect();
    let response = router(FakeProjectService::with_project(USER_ID, false), None)
        .oneshot(
            with_jwt(Request::post("/preview"))
                .header("content-type", "application/json")
                .body(Body::from(json!({ "projectIds": project_ids }).to_string()))
                .expect("valid request"),
        )
        .await
        .expect("router should respond");

    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn middleware_returns_generic_404_envelope() {
    let response = router(FakeProjectService::missing(), None)
        .oneshot(authenticated_request(&format!("/{PROJECT_ID}")))
        .await
        .expect("router should respond");

    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    assert_eq!(
        json_body(response).await,
        json!({ "error": true, "message": "project not found: missing" })
    );
}

#[tokio::test]
async fn access_extractor_denial_prevents_handler() {
    let response = router(
        FakeProjectService::with_project("macro|owner@example.com", false),
        None,
    )
    .oneshot(authenticated_request(&format!("/{PROJECT_ID}")))
    .await
    .expect("router should respond");

    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn create_returns_project_success_envelope() {
    let response = router(FakeProjectService::with_project(USER_ID, false), None)
        .oneshot(authenticated_json_request(
            "POST",
            "/",
            json!({ "name": "Created", "projectParentId": null }),
        ))
        .await
        .expect("router should respond");

    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        json_body(response).await,
        json!({
            "error": false,
            "data": {
                "id": PROJECT_ID,
                "name": "Project",
                "userId": USER_ID,
                "createdAt": null,
                "updatedAt": null,
                "deletedAt": null
            }
        })
    );
}

#[tokio::test]
async fn create_records_the_resolved_creation_principal() {
    for (authenticate, non_user_owners, principal) in creating_callers() {
        let service = FakeProjectService::with_project(USER_ID, false);
        let create_principals = service.create_principals.clone();

        let response = router_with(service, None, non_user_owners)
            .oneshot(create_request(
                authenticate,
                json!({ "name": "Created", "projectParentId": null }).to_string(),
            ))
            .await
            .expect("router should respond");

        assert_eq!(response.status(), StatusCode::OK, "{principal:?}");
        assert_eq!(
            *create_principals
                .lock()
                .expect("create principal lock poisoned"),
            [principal]
        );
    }
}

#[tokio::test]
async fn create_rejects_callers_that_cannot_create_before_reading_the_body() {
    let callers: [(&str, Authenticate, NonUserOwners); 3] = [
        ("team bot", with_team_bot, NonUserOwners::Disabled),
        (
            "user-scoped bot without an acting user",
            with_user_bot_without_acting_user,
            NonUserOwners::Enabled,
        ),
        (
            "internal caller without a user",
            with_internal_service,
            NonUserOwners::Enabled,
        ),
    ];

    for (caller, authenticate, non_user_owners) in callers {
        let service = FakeProjectService::with_project(USER_ID, false);
        let create_principals = service.create_principals.clone();

        let response = router_with(service, None, non_user_owners)
            .oneshot(create_request(authenticate, "not json"))
            .await
            .expect("router should respond");

        assert_eq!(
            (response.status(), json_body(response).await),
            (StatusCode::FORBIDDEN, json!({ "message": "forbidden" })),
            "{caller}"
        );
        assert!(
            create_principals
                .lock()
                .expect("create principal lock poisoned")
                .is_empty(),
            "{caller} must not reach the service"
        );
    }
}

#[tokio::test]
async fn edit_permission_denial_prevents_mutation() {
    let response = router(
        FakeProjectService::with_project("macro|owner@example.com", false),
        Some(AccessLevel::View),
    )
    .oneshot(authenticated_json_request(
        "PATCH",
        &format!("/{PROJECT_ID}"),
        json!({ "name": "Edited" }),
    ))
    .await
    .expect("router should respond");

    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn owner_can_edit_with_exact_success_response() {
    let response = router(FakeProjectService::with_project(USER_ID, false), None)
        .oneshot(authenticated_json_request(
            "PATCH",
            &format!("/{PROJECT_ID}"),
            json!({ "name": "Edited" }),
        ))
        .await
        .expect("router should respond");

    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        json_body(response).await,
        json!({ "error": false, "data": { "success": true } })
    );
}

#[tokio::test]
async fn edit_rejects_deleted_project() {
    let response = router(FakeProjectService::with_project(USER_ID, true), None)
        .oneshot(authenticated_json_request(
            "PATCH",
            &format!("/{PROJECT_ID}"),
            json!({ "name": "Edited" }),
        ))
        .await
        .expect("router should respond");

    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    assert_eq!(
        json_body(response).await,
        json!({ "error": true, "message": "cannot modify deleted project" })
    );
}

/// A scoped session renames a project but never changes who it's shared with.
#[tokio::test]
async fn a_scoped_session_edits_a_project_but_not_its_sharing() {
    use agent_attribution::scope::SessionScope;
    use {agent_attribution::context::Attribution, agent_attribution::context::scope_attribution};

    let service = FakeProjectService::with_project(USER_ID, false);
    let mutations = service.mutations.clone();
    let router = router(service, None);
    let edit = |body: Value| authenticated_json_request("PATCH", &format!("/{PROJECT_ID}"), body);
    let no_send = Attribution {
        scope: Some(SessionScope::NoSend),
        ..Attribution::default()
    };
    let share = json!({ "sharePermission": { "teamShareAccessLevel": "view" } });
    let response = scope_attribution(no_send, router.clone().oneshot(edit(share.clone())))
        .await
        .expect("router should respond");
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    let response = scope_attribution(
        no_send,
        router.clone().oneshot(edit(json!({ "name": "Edited" }))),
    )
    .await
    .expect("router should respond");
    assert_eq!(response.status(), StatusCode::OK);
    let response = router
        .oneshot(edit(share))
        .await
        .expect("router should respond");
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        *mutations.lock().expect("mutation lock poisoned"),
        ["edit", "edit"]
    );
}

#[tokio::test]
async fn edit_body_parent_denial_prevents_handler() {
    let response = router(FakeProjectService::with_project(USER_ID, false), None)
        .oneshot(authenticated_json_request(
            "PATCH",
            &format!("/{PROJECT_ID}"),
            json!({ "projectParentId": Uuid::new_v4().to_string() }),
        ))
        .await
        .expect("router should respond");

    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn owner_can_delete_with_exact_response_body() {
    let response = router(FakeProjectService::with_project(USER_ID, false), None)
        .oneshot(authenticated_json_request(
            "DELETE",
            &format!("/{PROJECT_ID}"),
            json!({}),
        ))
        .await
        .expect("router should respond");

    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        json_body(response).await,
        json!({
            "error": false,
            "data": {
                "project_ids": [PROJECT_ID],
                "document_ids": ["document-1"],
                "chat_ids": ["chat-1"]
            }
        })
    );
}

#[tokio::test]
async fn deleted_project_creator_can_revert() {
    let response = router(FakeProjectService::with_project(USER_ID, true), None)
        .oneshot(authenticated_json_request(
            "PUT",
            &format!("/{PROJECT_ID}/revert_delete"),
            json!({}),
        ))
        .await
        .expect("router should respond");

    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        json_body(response).await,
        json!({ "error": false, "data": { "success": true } })
    );
}

#[tokio::test]
async fn internal_actor_can_revert_deleted_project() {
    let response = router(
        FakeProjectService::with_project("macro|owner@example.com", true),
        None,
    )
    .oneshot(internal_json_request(
        "PUT",
        &format!("/{PROJECT_ID}/revert_delete"),
        json!({}),
    ))
    .await
    .expect("router should respond");

    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        json_body(response).await,
        json!({ "error": false, "data": { "success": true } })
    );
}

#[tokio::test]
async fn soft_deleted_project_rejects_non_owner_even_with_shared_access() {
    let response = router(
        FakeProjectService::with_project("macro|owner@example.com", true),
        Some(AccessLevel::View),
    )
    .oneshot(authenticated_request(&format!(
        "/{PROJECT_ID}/access_level"
    )))
    .await
    .expect("router should respond");

    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(
        json_body(response).await,
        json!({ "message": "only owner can access deleted resource" })
    );
}

#[tokio::test]
async fn upload_with_parent_denial_prevents_service_call() {
    let service = FakeProjectService::with_project(USER_ID, false);
    let calls = service.upload_internal_flags.clone();
    let response = router(service, None)
        .oneshot(authenticated_json_request(
            "POST",
            "/upload",
            json!({
                "content": [],
                "rootFolderName": "Folder",
                "uploadRequestId": "request-1",
                "parentId": Uuid::new_v4().to_string()
            }),
        ))
        .await
        .expect("router should respond");

    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    assert!(calls.lock().expect("upload flag lock poisoned").is_empty());
}

#[tokio::test]
async fn upload_extract_with_parent_denial_prevents_service_call() {
    let response = router(FakeProjectService::with_project(USER_ID, false), None)
        .oneshot(authenticated_json_request(
            "POST",
            "/upload_extract",
            json!({
                "sha": "archive-sha",
                "parentId": Uuid::new_v4().to_string()
            }),
        ))
        .await
        .expect("router should respond");

    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn anonymous_upload_is_rejected() {
    let request = Request::post("/upload")
        .header("content-type", "application/json")
        .body(Body::from(
            json!({
                "content": [],
                "rootFolderName": "Folder",
                "uploadRequestId": "request-1"
            })
            .to_string(),
        ))
        .expect("request should be valid");
    let response = router(FakeProjectService::with_project(USER_ID, false), None)
        .oneshot(request)
        .await
        .expect("router should respond");

    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn internal_upload_selects_internal_destinations_with_exact_lambda_json() {
    let service = FakeProjectService::with_project(USER_ID, false);
    let flags = service.upload_internal_flags.clone();
    let response = router(service, None)
        .oneshot(internal_identity_json_request(
            "POST",
            "/upload",
            json!({
                "content": [],
                "rootFolderName": "Folder",
                "uploadRequestId": "lambda-request"
            }),
        ))
        .await
        .expect("router should respond");

    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(&*flags.lock().expect("upload flag lock poisoned"), &[true]);
    assert_eq!(
        json_body(response).await,
        json!({
            "error": false,
            "data": {
                "fileSystem": {
                    "type": "folder",
                    "content": {},
                    "project_id": PROJECT_ID
                },
                "destinationMap": {}
            }
        })
    );
}

fn ten_thousand_file_folder() -> Value {
    let content: Vec<Value> = (0..10_000)
        .map(|index| {
            json!({
                "name": format!("Inspection report 2024-03-18 north wing {index:05}"),
                "fullName": format!("Inspection report 2024-03-18 north wing {index:05}.pdf"),
                "fileType": "pdf",
                "relativePath": format!("Client Archive/Site Inspections/2024/Building {}", index % 40),
                "sha": "a".repeat(64),
            })
        })
        .collect();
    let body = json!({
        "content": content,
        "rootFolderName": "Client Archive",
        "uploadRequestId": "lambda-request"
    });
    assert!(body.to_string().len() > 2 * 1024 * 1024);
    body
}

#[tokio::test]
async fn internal_upload_accepts_a_ten_thousand_file_folder() {
    let service = FakeProjectService::with_project(USER_ID, false);
    let flags = service.upload_internal_flags.clone();
    let router = internal_upload_router::<
        FakeProjectService,
        FakeEntityAccessService,
        FakeAuthorizationService,
        (),
    >(ProjectRouterState {
        service: Arc::new(service),
        access_service: Arc::new(FakeEntityAccessService { access_level: None }),
        authorization_state: MacroAuthorizationState::new(Arc::new(FakeAuthorizationService)),
        non_user_owners: NonUserOwners::Disabled,
    });

    let response = router
        .oneshot(internal_identity_json_request(
            "POST",
            "/upload",
            ten_thousand_file_folder(),
        ))
        .await
        .expect("router should respond");

    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(&*flags.lock().expect("upload flag lock poisoned"), &[true]);
}

#[tokio::test]
async fn user_upload_keeps_the_default_body_limit() {
    let service = FakeProjectService::with_project(USER_ID, false);
    let flags = service.upload_internal_flags.clone();
    let response = router(service, None)
        .oneshot(authenticated_json_request(
            "POST",
            "/upload",
            ten_thousand_file_folder(),
        ))
        .await
        .expect("router should respond");

    assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);
    assert!(flags.lock().expect("upload flag lock poisoned").is_empty());
}

#[tokio::test]
async fn upload_extract_status_reports_progress_to_its_owner() {
    let response = router(FakeProjectService::with_project(USER_ID, false), None)
        .oneshot(authenticated_request("/upload_extract/request-1"))
        .await
        .expect("router should respond");

    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        json_body(response).await,
        json!({
            "error": false,
            "data": {
                "status": "processing",
                "projectId": PROJECT_ID,
                "progress": { "filesTotal": 10_000, "filesStored": 4_000, "filesFailed": 2 }
            }
        })
    );
}

#[tokio::test]
async fn upload_extract_status_of_an_unknown_request_is_not_found() {
    let response = router(FakeProjectService::with_project(USER_ID, false), None)
        .oneshot(authenticated_request("/upload_extract/request-2"))
        .await
        .expect("router should respond");

    assert_eq!(response.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn permanent_delete_forwards_loaded_project() {
    let service = FakeProjectService::with_project(USER_ID, true);
    let expected_project = service
        .basic_project
        .lock()
        .expect("basic project lock poisoned")
        .as_ref()
        .expect("project should exist")
        .clone();
    let deleted_projects = service.permanently_deleted_projects.clone();
    let response = router(service, Some(AccessLevel::Owner))
        .oneshot(
            Request::delete(format!("/{PROJECT_ID}/permanent"))
                .header("authorization", format!("Bearer {TOKEN}"))
                .body(Body::empty())
                .expect("request should be valid"),
        )
        .await
        .expect("router should respond");

    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        *deleted_projects
            .lock()
            .expect("permanently deleted project lock poisoned"),
        vec![expected_project]
    );
}

/// A client that goes away mid-purge (a closed tab, a network change, a
/// deploy) must not cancel it: the purge still finishes.
#[tokio::test]
async fn permanent_delete_finishes_after_the_request_is_dropped() {
    let service = FakeProjectService::with_project(USER_ID, true);
    let (started_tx, started_rx) = oneshot::channel();
    let (finished_tx, finished_rx) = oneshot::channel();
    let release = Arc::new(Notify::new());
    *service.purge_gate.lock().expect("purge gate lock poisoned") = Some(PurgeGate {
        started: started_tx,
        release: Arc::clone(&release),
        finished: finished_tx,
    });
    let request = tokio::spawn(
        router(service, Some(AccessLevel::Owner)).oneshot(
            Request::delete(format!("/{PROJECT_ID}/permanent"))
                .header("authorization", format!("Bearer {TOKEN}"))
                .body(Body::empty())
                .expect("request should be valid"),
        ),
    );

    started_rx.await.expect("purge should start");
    request.abort();
    assert!(
        request
            .await
            .expect_err("request should be cancelled")
            .is_cancelled()
    );
    release.notify_one();

    assert_eq!(finished_rx.await, Ok(()));
}

/// Events a folder operation publishes carry the agent attribution of the
/// request that started it, so the spawned task must keep it.
#[tokio::test]
async fn run_on_own_task_keeps_the_agent_attribution() {
    let agent_correlation_id = Uuid::from_u128(0xa6e7);

    let seen = agent_attribution::context::scope(
        Some(agent_correlation_id),
        super::delete_project::run_on_own_task(async {
            Ok::<_, ProjectError>(agent_attribution::context::current())
        }),
    )
    .await
    .expect("work should succeed");

    assert_eq!(seen, Some(agent_correlation_id));
}

#[tokio::test]
async fn permanent_delete_requires_owner_access() {
    let service = FakeProjectService::with_project("macro|owner@example.com", true);
    let mutations = service.mutations.clone();
    let response = router(service, Some(AccessLevel::Edit))
        .oneshot(
            Request::delete(format!("/{PROJECT_ID}/permanent"))
                .header("authorization", format!("Bearer {TOKEN}"))
                .body(Body::empty())
                .expect("request should be valid"),
        )
        .await
        .expect("router should respond");

    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    assert!(mutations.lock().expect("mutation lock poisoned").is_empty());
}

#[tokio::test]
async fn mark_uploaded_preserves_exact_lambda_request_and_response_json() {
    let state = ProjectRouterState {
        service: Arc::new(FakeProjectService::with_project(USER_ID, false)),
        access_service: Arc::new(FakeEntityAccessService { access_level: None }),
        authorization_state: MacroAuthorizationState::new(Arc::new(FakeAuthorizationService)),
        non_user_owners: NonUserOwners::Disabled,
    };
    let router = Router::new()
        .route(
            "/mark_uploaded",
            axum::routing::post(|state, user, request| async move {
                super::upload_folder::mark_uploaded_handler::<
                    FakeProjectService,
                    FakeEntityAccessService,
                    FakeAuthorizationService,
                >(state, user, request)
                .await
                .map_err(super::ProjectApiError)
            }),
        )
        .with_state(state);
    let response = router
        .oneshot(internal_identity_json_request(
            "POST",
            "/mark_uploaded",
            json!({ "projectId": PROJECT_ID }),
        ))
        .await
        .expect("router should respond");

    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        json_body(response).await,
        json!({ "projectIds": [PROJECT_ID, "project-child"] })
    );
}

#[test]
fn project_error_conflict_maps_to_409() {
    let response = super::ProjectApiError(ProjectError::Conflict("stale".into())).into_response();
    assert_eq!(response.status(), StatusCode::CONFLICT);
}
