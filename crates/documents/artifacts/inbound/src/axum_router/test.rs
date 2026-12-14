//! The document routes must not tell a caller which ids exist before it has
//! been authorized.

use std::collections::HashMap;
use std::sync::Arc;

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode, header};
use chrono::{DateTime, Utc};
use document_sub_type::DocumentSubType;
use entity_access_core::models::{
    AccessError, AccessLevel, BotAccessScope, BotId, CallChannelInfo, EntityAccessReceipt,
    EntityPermission, EntityType, RequiredPermission, TeamRole, UserTeamInfo,
};
use entity_access_core::ports::EntityAccessService;
use entity_basic_types::DocumentBasic;
use entity_registry_core::creation_principal::NonUserOwners;
use macro_authorization_core::models::{
    AccountManagerCredential, AccountManagerScope, AccountManagerVia, AuthorizedUserApiKey,
    BotActingUserClaims, BotAuthentication, BotScope, InternalIdentityClaims,
    MacroAuthorizationError, ScopeSet, ValidatedCredential,
};
use macro_authorization_core::ports::MacroAuthorizationService;
use macro_authorization_inbound::{
    BOT_SCOPE_HEADER, BOT_TOKEN_HEADER, INTERNAL_API_KEY_HEADER, MacroAuthorizationState,
    USER_API_KEY_HEADER,
};
use macro_user_id::cowlike::CowLike;
use macro_user_id::lowercased::Lowercase;
use macro_user_id::user_id::{MacroUserId, MacroUserIdStr};
use model_owner::{CreationPrincipal, Owner};
use model_user::UserContext;
use permissions_types::share_permission::access_level::{EditAccessLevel, ViewAccessLevel};
use rootcause::Report;
use tower::ServiceExt;
use uuid::Uuid;

use artifacts_core::api::ArtifactsApi;
use artifacts_core::error::ArtifactError;
use artifacts_core::models::{
    Artifact, ArtifactVersion, ArtifactView, CreateArtifact, FileContent, PageInput, ServedFile,
    VersionNumber, VersionSummary,
};
use artifacts_core::origins::ContentOrigins;
use artifacts_core::ports::ArtifactDocumentContext;

use super::{ArtifactsRouterState, artifacts_router};

const OWNER_ID: &str = "macro|owner@example.com";
const USER_ID: &str = "macro|user@example.com";
const USER_TOKEN: &str = "user-token";
const OWNER_TOKEN: &str = "owner-token";
const BOT_TOKEN: &str = "bot-token";
const INTERNAL_KEY: &str = "internal-key";
const BOT_ID: BotId = BotId::new_from_uuid(Uuid::from_u128(1));

const ARTIFACT_ID: &str = "an-artifact";
const MISSING_ID: &str = "no-such-document";
const NOTE_ID: &str = "a-note";
const TASK_ID: &str = "a-task";

/// What a handler answers once a request gets past access: a marker, so a
/// test can tell "reached the use case" from every middleware answer.
const REACHED: &str = "reached the use case";

#[derive(Clone)]
struct FakeArtifacts;

impl ArtifactsApi for FakeArtifacts {
    fn origins(&self) -> &ContentOrigins {
        unreachable!("the document routes don't read origins")
    }

    async fn create(
        &self,
        _: &CreationPrincipal,
        _: CreateArtifact,
        _: DateTime<Utc>,
    ) -> Result<Artifact, ArtifactError> {
        Err(ArtifactError::NotYetSupported(REACHED))
    }

    async fn publish(
        &self,
        _: &EntityAccessReceipt<EditAccessLevel>,
        _: VersionNumber,
        _: PageInput,
        _: DateTime<Utc>,
    ) -> Result<ArtifactVersion, ArtifactError> {
        Err(ArtifactError::NotYetSupported(REACHED))
    }

    async fn restore(
        &self,
        _: &EntityAccessReceipt<EditAccessLevel>,
        _: VersionNumber,
        _: VersionNumber,
        _: Option<String>,
        _: DateTime<Utc>,
    ) -> Result<ArtifactVersion, ArtifactError> {
        Err(ArtifactError::NotYetSupported(REACHED))
    }

    async fn artifact(
        &self,
        _: &EntityAccessReceipt<ViewAccessLevel>,
    ) -> Result<Artifact, ArtifactError> {
        Err(ArtifactError::NotYetSupported(REACHED))
    }

    async fn versions(
        &self,
        _: &EntityAccessReceipt<ViewAccessLevel>,
    ) -> Result<Vec<VersionSummary>, ArtifactError> {
        Err(ArtifactError::NotYetSupported(REACHED))
    }

    async fn version(
        &self,
        _: &EntityAccessReceipt<ViewAccessLevel>,
        _: VersionNumber,
    ) -> Result<ArtifactVersion, ArtifactError> {
        Err(ArtifactError::NotYetSupported(REACHED))
    }

    async fn files(
        &self,
        _: &EntityAccessReceipt<ViewAccessLevel>,
        _: VersionNumber,
    ) -> Result<Vec<FileContent>, ArtifactError> {
        Err(ArtifactError::NotYetSupported(REACHED))
    }

    async fn view(
        &self,
        _: &EntityAccessReceipt<ViewAccessLevel>,
        _: Option<VersionNumber>,
        _: Option<String>,
        _: DateTime<Utc>,
    ) -> Result<ArtifactView, ArtifactError> {
        Err(ArtifactError::NotYetSupported(REACHED))
    }

    async fn content(
        &self,
        _: &str,
        _: &str,
        _: &str,
        _: DateTime<Utc>,
    ) -> Result<ServedFile, ArtifactError> {
        unreachable!("content is served by the content router")
    }
}

/// An artifact, a note and a task, all owned by `OWNER_ID`.
struct FakeDocuments(HashMap<&'static str, DocumentBasic>);

impl FakeDocuments {
    fn new() -> Self {
        let document = |document_id: &str, file_type: &str| DocumentBasic {
            document_id: document_id.to_owned(),
            document_name: "name".to_owned(),
            owner: Owner::from_principal_str(OWNER_ID).expect("valid owner"),
            file_type: Some(file_type.to_owned()),
            sub_type: None,
            branched_from_id: None,
            branched_from_version_id: None,
            document_family_id: None,
            project_id: None,
            deleted_at: None,
        };
        Self(HashMap::from([
            (ARTIFACT_ID, document(ARTIFACT_ID, "artifact")),
            (NOTE_ID, document(NOTE_ID, "md")),
            (
                TASK_ID,
                DocumentBasic {
                    sub_type: Some(DocumentSubType::Task),
                    ..document(TASK_ID, "md")
                },
            ),
        ]))
    }
}

impl ArtifactDocumentContext for FakeDocuments {
    async fn load(&self, document_id: &str) -> Result<Option<DocumentBasic>, ArtifactError> {
        Ok(self.0.get(document_id).cloned())
    }
}

/// Grants nobody but the recorded owner anything, unless `viewer_can_view`
/// gives `USER_ID` view access to every document.
#[derive(Clone)]
struct FakeAccess {
    viewer_can_view: bool,
}

impl EntityAccessService for FakeAccess {
    async fn get_user_team(
        &self,
        _: &MacroUserId<Lowercase<'_>>,
    ) -> Result<Option<UserTeamInfo>, AccessError> {
        unreachable!()
    }

    async fn generate_entity_access_receipt<P: RequiredPermission>(
        &self,
        _: &MacroUserId<Lowercase<'_>>,
        _: Option<i64>,
        _: &str,
        _: EntityType,
    ) -> Result<EntityAccessReceipt<P>, AccessError> {
        unreachable!()
    }

    async fn generate_bot_entity_access_receipt<P: RequiredPermission>(
        &self,
        _: BotId,
        _: BotAccessScope,
        _: &str,
        _: EntityType,
    ) -> Result<EntityAccessReceipt<P>, AccessError> {
        Err(AccessError::Unauthorized)
    }

    async fn get_access_level(
        &self,
        user_id: Option<&MacroUserId<Lowercase<'_>>>,
        _: &str,
        _: EntityType,
    ) -> Result<Option<AccessLevel>, AccessError> {
        let is_viewer = user_id.is_some_and(|user_id| user_id.as_ref() == USER_ID);
        Ok((self.viewer_can_view && is_viewer).then_some(AccessLevel::View))
    }

    async fn check_access(
        &self,
        _: Option<&MacroUserId<Lowercase<'_>>>,
        _: &str,
        _: EntityType,
        _: AccessLevel,
    ) -> Result<AccessLevel, AccessError> {
        unreachable!()
    }

    async fn check_public_access(
        &self,
        _: &str,
        _: EntityType,
        _: AccessLevel,
    ) -> Result<AccessLevel, AccessError> {
        unreachable!()
    }

    async fn get_entity_permission(
        &self,
        _: Option<&MacroUserId<Lowercase<'_>>>,
        _: &str,
        _: EntityType,
        _: Option<i64>,
    ) -> Result<EntityPermission, AccessError> {
        unreachable!()
    }

    async fn get_crm_entity_permission_with_team(
        &self,
        _: Option<&MacroUserId<Lowercase<'_>>>,
        _: &str,
        _: EntityType,
    ) -> Result<(EntityPermission, Uuid, TeamRole), AccessError> {
        unreachable!()
    }

    async fn get_users_by_entity(
        &self,
        _: &str,
        _: EntityType,
    ) -> Result<Vec<MacroUserIdStr<'static>>, AccessError> {
        unreachable!()
    }

    async fn get_call_channel(&self, _: &Uuid) -> Result<Option<CallChannelInfo>, AccessError> {
        unreachable!()
    }

    async fn get_call_channel_by_channel_id(
        &self,
        _: &Uuid,
    ) -> Result<Option<CallChannelInfo>, AccessError> {
        unreachable!()
    }
}

#[derive(Clone)]
struct FakeAuthorization;

fn user_context(user_id: &str) -> UserContext {
    UserContext {
        user_id: user_id.to_owned(),
        fusion_user_id: "fusion".to_owned(),
        permissions: None,
        organization_id: None,
    }
}

impl MacroAuthorizationService for FakeAuthorization {
    async fn authorize(&self, jwt: &str) -> Result<UserContext, Report<MacroAuthorizationError>> {
        match jwt {
            USER_TOKEN => Ok(user_context(USER_ID)),
            OWNER_TOKEN => Ok(user_context(OWNER_ID)),
            _ => Err(Report::new(MacroAuthorizationError::InvalidCredentials)),
        }
    }

    async fn authorize_identity(
        &self,
        jwt: &str,
    ) -> Result<ValidatedCredential, Report<MacroAuthorizationError>> {
        self.authorize(jwt).await.map(ValidatedCredential::session)
    }

    async fn authorize_bot(
        &self,
        token: &str,
        bot_scope: BotScope,
        _: Option<BotActingUserClaims>,
    ) -> Result<BotAuthentication, Report<MacroAuthorizationError>> {
        if token != BOT_TOKEN {
            return Err(Report::new(MacroAuthorizationError::InvalidCredentials));
        }
        Ok(BotAuthentication {
            bot_id: BOT_ID,
            token_id: Uuid::from_u128(2),
            bot_scope,
            team_id: Some(Uuid::from_u128(3)),
            acting_user: None,
        })
    }

    /// `mak_<scope>` is an account manager's credential for `USER_ID` whose
    /// grant reaches only that scope.
    async fn authorize_user_api_key(
        &self,
        api_key: &str,
    ) -> Result<AuthorizedUserApiKey, Report<MacroAuthorizationError>> {
        let scope = api_key
            .strip_prefix("mak_")
            .and_then(|scope| scope.parse::<AccountManagerScope>().ok())
            .ok_or_else(|| Report::new(MacroAuthorizationError::InvalidCredentials))?;
        Ok(AuthorizedUserApiKey {
            user_context: user_context(USER_ID),
            account_manager: Some(AccountManagerCredential {
                grant_id: Uuid::nil(),
                manager_user_id: MacroUserIdStr::parse_from_str("macro|agent@example.com")
                    .expect("valid id")
                    .into_owned(),
                scopes: ScopeSet::of(&[scope]),
                via: AccountManagerVia::LegacyKey,
            }),
        })
    }

    async fn authorize_internal(
        &self,
        provided_key: &str,
        claims: InternalIdentityClaims,
    ) -> Result<Option<UserContext>, Report<MacroAuthorizationError>> {
        if provided_key != INTERNAL_KEY {
            return Err(Report::new(MacroAuthorizationError::InvalidCredentials));
        }
        Ok(claims.user_id.as_deref().map(user_context))
    }
}

fn router(viewer_can_view: bool) -> Router {
    artifacts_router(ArtifactsRouterState {
        service: Arc::new(FakeArtifacts),
        documents: Arc::new(FakeDocuments::new()),
        access_service: Arc::new(FakeAccess { viewer_can_view }),
        authorization_state: MacroAuthorizationState::new(Arc::new(FakeAuthorization)),
        non_user_owners: NonUserOwners::Disabled,
    })
}

#[derive(Clone, Copy, Debug)]
enum Caller {
    Anonymous,
    SignedIn,
    Owner,
    BadCredential,
    Bot,
    Internal,
    /// An account manager acting as `USER_ID` with only the documents scope.
    DocumentsManager,
    /// An account manager acting as `USER_ID` with only the tasks scope.
    TasksManager,
}

/// Every document route, as (method, path under the document, JSON body).
const ROUTES: [(&str, &str, &str); 7] = [
    ("GET", "", ""),
    ("GET", "/versions", ""),
    ("POST", "/versions", r#"{"baseVersion":1,"files":[]}"#),
    ("GET", "/versions/1", ""),
    ("GET", "/versions/1/files", ""),
    ("POST", "/versions/1/restore", r#"{"baseVersion":2}"#),
    ("POST", "/view", "{}"),
];

/// Version routes whose path does not parse, which must not be rejected
/// before the caller is: that would answer only for a real artifact.
const MALFORMED_ROUTES: [(&str, &str, &str); 3] = [
    ("GET", "/versions/x", ""),
    ("GET", "/versions/x/files", ""),
    ("POST", "/versions/x/restore", r#"{"baseVersion":2}"#),
];

fn request(caller: Caller, method: &str, path: &str, body: &str) -> Request<Body> {
    let builder = Request::builder()
        .method(method)
        .uri(path)
        .header(header::CONTENT_TYPE, "application/json");
    let builder = match caller {
        Caller::Anonymous => builder,
        Caller::SignedIn => builder.header(header::AUTHORIZATION, format!("Bearer {USER_TOKEN}")),
        Caller::Owner => builder.header(header::AUTHORIZATION, format!("Bearer {OWNER_TOKEN}")),
        Caller::BadCredential => builder.header(header::AUTHORIZATION, "Bearer forged"),
        Caller::Bot => builder
            .header(BOT_TOKEN_HEADER, BOT_TOKEN)
            .header(BOT_SCOPE_HEADER, BotScope::Team.as_str()),
        Caller::Internal => builder.header(INTERNAL_API_KEY_HEADER, INTERNAL_KEY),
        Caller::DocumentsManager => builder.header(USER_API_KEY_HEADER, "mak_documents"),
        Caller::TasksManager => builder.header(USER_API_KEY_HEADER, "mak_tasks"),
    };
    builder
        .body(Body::from(body.to_owned()))
        .expect("request builds")
}

async fn send(router: &Router, request: Request<Body>) -> (StatusCode, String) {
    let response = router.clone().oneshot(request).await.expect("infallible");
    let status = response.status();
    let body = to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("body reads");
    (status, String::from_utf8_lossy(&body).into_owned())
}

async fn answer(router: &Router, caller: Caller, document_id: &str) -> Vec<(StatusCode, String)> {
    answer_on(router, caller, document_id, &ROUTES).await
}

async fn answer_on(
    router: &Router,
    caller: Caller,
    document_id: &str,
    routes: &[(&str, &str, &str)],
) -> Vec<(StatusCode, String)> {
    let mut answers = Vec::new();
    for &(method, suffix, body) in routes {
        let path = format!("/{document_id}{suffix}");
        answers.push(send(router, request(caller, method, &path, body)).await);
    }
    answers
}

#[tokio::test]
async fn a_missing_artifact_answers_like_one_the_caller_cannot_open() {
    let router = router(false);
    for caller in [
        Caller::Anonymous,
        Caller::SignedIn,
        Caller::BadCredential,
        Caller::Bot,
        Caller::DocumentsManager,
        Caller::TasksManager,
    ] {
        let routes = [ROUTES.as_slice(), MALFORMED_ROUTES.as_slice()].concat();
        let private = answer_on(&router, caller, ARTIFACT_ID, &routes).await;
        let missing = answer_on(&router, caller, MISSING_ID, &routes).await;
        let note = answer_on(&router, caller, NOTE_ID, &routes).await;
        let task = answer_on(&router, caller, TASK_ID, &routes).await;

        assert_eq!(missing, private, "{caller:?}: missing vs private artifact");
        assert_eq!(
            note, private,
            "{caller:?}: other document vs private artifact"
        );
        assert_eq!(task, private, "{caller:?}: task vs private artifact");
        for (status, body) in &private {
            assert!(
                matches!(status, &StatusCode::UNAUTHORIZED | &StatusCode::FORBIDDEN),
                "{caller:?}: {status} {body}"
            );
        }
    }
}

#[tokio::test]
async fn a_missing_artifact_is_not_found_for_internal_callers() {
    let router = router(false);
    for (status, body) in answer(&router, Caller::Internal, MISSING_ID).await {
        assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    }
}

#[tokio::test]
async fn another_document_is_not_an_artifact_to_a_caller_who_can_open_it() {
    let router = router(true);
    for (status, body) in answer(&router, Caller::SignedIn, NOTE_ID).await {
        assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    }
}

#[tokio::test]
async fn the_owner_of_an_artifact_reaches_its_use_cases() {
    let router = router(false);
    for (status, body) in answer(&router, Caller::Owner, ARTIFACT_ID).await {
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
        assert!(body.contains(REACHED), "{body}");
    }
}
