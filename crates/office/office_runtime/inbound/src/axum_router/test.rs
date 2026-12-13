use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use axum::body::Body;
use axum::http::header::{
    AUTHORIZATION, CACHE_CONTROL, CONTENT_DISPOSITION, CONTENT_SECURITY_POLICY, CONTENT_TYPE,
    X_CONTENT_TYPE_OPTIONS,
};
use axum::http::{Request, StatusCode};
use documents_core::content::DocumentContentLocation;
use documents_core::models::DocumentError;
use entity_access_core::models::{
    AccessError, AccessLevel, BotAccessScope, BotId, BotReceiptScope, CallChannelInfo,
    EditAccessLevel, Entity, EntityAccessReceipt, EntityPermission, EntityType, RequiredPermission,
    TeamRole, UserTeamInfo, ViewAccessLevel,
};
use entity_access_core::ports::EntityAccessService;
use entity_basic_types::DocumentBasic;
use http_body_util::BodyExt;
use macro_authorization_core::models::{
    AuthorizedUserApiKey, BotActingUserClaims, BotAuthentication, BotScope, InternalIdentityClaims,
    MacroAuthorizationError, ValidatedCredential,
};
use macro_authorization_core::ports::MacroAuthorizationService;
use macro_authorization_inbound::MacroAuthorizationState;
use macro_sync_service_jwt::DocumentPermissionToken;
use macro_user_id::lowercased::Lowercase;
use macro_user_id::user_id::{MacroUserId, MacroUserIdStr};
use model_owner::Owner;
use model_user::UserContext;
use office_assets_core::{AssetDocumentScope, OfficeAssetError, VerifiedAssetBlob};
use office_runtime_core::{
    AppliedOfficeEdit, OfficeEditOp, OfficeFormat, OfficeProjection, OfficeRuntimeError,
    OfficeRuntimeService, OpenedOfficeDocument, ProjectedOfficeDocument, UpgradeOutcome,
};
use opc_core::{AssetDescriptor, BlobRef, ContentType, EditSummary, PartPath, Sha256Hex};
use rootcause::Report;
use serde_json::json;
use tower::ServiceExt;
use uuid::Uuid;

use super::{
    ApplyOfficeEditResponse, OfficeDocumentFormatDto, OfficeDocumentLookup, OfficeOpenOutcomeDto,
    OfficeRuntimeRouterState, OpenOfficeDocumentResponse, UploadOfficeAssetResponse,
    office_runtime_router,
};
use crate::media_policy::{ASSET_CACHE_CONTROL, ASSET_CONTENT_SECURITY_POLICY, ASSET_NOSNIFF};

const EDITOR_JWT: &str = "editor-jwt";
const VIEWER_JWT: &str = "viewer-jwt";
const OUTSIDER_JWT: &str = "outsider-jwt";
const EDITOR_ID: &str = "macro|editor@example.com";
const VIEWER_ID: &str = "macro|viewer@example.com";
const OUTSIDER_ID: &str = "macro|outsider@example.com";
const TEST_JWT_SECRET: &str = "office-runtime-inbound-test-secret";

#[derive(Clone, Default)]
struct FakeDocuments {
    docs: Arc<Mutex<HashMap<String, DocumentBasic>>>,
}

impl FakeDocuments {
    fn insert(&self, doc_id: &str, file_type: &str) {
        self.docs.lock().expect("lock").insert(
            doc_id.to_owned(),
            DocumentBasic {
                document_id: doc_id.to_owned(),
                document_name: format!("{doc_id}.{file_type}"),
                owner: Owner::User(MacroUserIdStr::try_from(EDITOR_ID.to_owned()).expect("valid")),
                file_type: Some(file_type.to_owned()),
                project_id: None,
                deleted_at: None,
                sub_type: None,
                branched_from_id: None,
                branched_from_version_id: None,
                document_family_id: None,
            },
        );
    }
}

impl OfficeDocumentLookup for FakeDocuments {
    async fn get_basic_document(
        &self,
        document_id: &str,
    ) -> Result<Option<DocumentBasic>, DocumentError> {
        Ok(self.docs.lock().expect("lock").get(document_id).cloned())
    }
}

#[derive(Clone, Default)]
struct FakeAccess {
    grants: Arc<Mutex<HashMap<(String, String), AccessLevel>>>,
}

impl FakeAccess {
    fn grant(&self, user_id: &str, doc_id: &str, level: AccessLevel) {
        self.grants
            .lock()
            .expect("lock")
            .insert((user_id.to_ascii_lowercase(), doc_id.to_owned()), level);
    }
}

impl EntityAccessService for FakeAccess {
    async fn generate_entity_access_receipt<T: RequiredPermission>(
        &self,
        user_id: &MacroUserId<Lowercase<'_>>,
        _user_org_id: Option<i64>,
        entity_id: &str,
        entity_type: EntityType,
    ) -> Result<EntityAccessReceipt<T>, AccessError> {
        let level = self
            .grants
            .lock()
            .expect("lock")
            .get(&(user_id.as_ref().to_ascii_lowercase(), entity_id.to_owned()))
            .copied()
            .ok_or(AccessError::Unauthorized)?;

        EntityAccessReceipt::try_new_authenticated_user(
            MacroUserIdStr::try_from(user_id.as_ref().to_owned()).expect("valid"),
            Entity {
                entity_id: entity_id.to_owned(),
                entity_type,
            },
            EntityPermission::AccessLevel {
                access_level: level,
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
            Entity {
                entity_id: entity_id.to_owned(),
                entity_type,
            },
            EntityPermission::AccessLevel {
                access_level: AccessLevel::Edit,
            },
        )
    }

    async fn get_access_level(
        &self,
        user_id: Option<&MacroUserId<Lowercase<'_>>>,
        entity_id: &str,
        _entity_type: EntityType,
    ) -> Result<Option<AccessLevel>, AccessError> {
        let Some(user_id) = user_id else {
            return Ok(None);
        };
        Ok(self
            .grants
            .lock()
            .expect("lock")
            .get(&(user_id.as_ref().to_ascii_lowercase(), entity_id.to_owned()))
            .copied())
    }

    async fn check_access(
        &self,
        _user_id: Option<&MacroUserId<Lowercase<'_>>>,
        _entity_id: &str,
        _entity_type: EntityType,
        _required_level: AccessLevel,
    ) -> Result<AccessLevel, AccessError> {
        Err(AccessError::Unauthorized)
    }

    async fn check_public_access(
        &self,
        _entity_id: &str,
        _entity_type: EntityType,
        _required_level: AccessLevel,
    ) -> Result<AccessLevel, AccessError> {
        Err(AccessError::Unauthorized)
    }

    async fn get_entity_permission(
        &self,
        _user_id: Option<&MacroUserId<Lowercase<'_>>>,
        _entity_id: &str,
        _entity_type: EntityType,
        _user_org_id: Option<i64>,
    ) -> Result<EntityPermission, AccessError> {
        Err(AccessError::Unauthorized)
    }

    async fn get_crm_entity_permission_with_team(
        &self,
        _user_id: Option<&MacroUserId<Lowercase<'_>>>,
        _entity_id: &str,
        _entity_type: EntityType,
    ) -> Result<(EntityPermission, Uuid, TeamRole), AccessError> {
        Err(AccessError::Unauthorized)
    }

    async fn get_users_by_entity(
        &self,
        _entity_id: &str,
        _entity_type: EntityType,
    ) -> Result<Vec<MacroUserIdStr<'static>>, AccessError> {
        Ok(Vec::new())
    }

    async fn get_call_channel(
        &self,
        _call_id: &Uuid,
    ) -> Result<Option<CallChannelInfo>, AccessError> {
        Ok(None)
    }

    async fn get_call_channel_by_channel_id(
        &self,
        _channel_id: &Uuid,
    ) -> Result<Option<CallChannelInfo>, AccessError> {
        Ok(None)
    }

    async fn get_user_team(
        &self,
        _user_id: &MacroUserId<Lowercase<'_>>,
    ) -> Result<Option<UserTeamInfo>, AccessError> {
        Ok(None)
    }
}

#[derive(Clone, Default)]
struct FakeAuth;

impl MacroAuthorizationService for FakeAuth {
    async fn authorize(&self, jwt: &str) -> Result<UserContext, Report<MacroAuthorizationError>> {
        let user_id = match jwt {
            EDITOR_JWT => EDITOR_ID,
            VIEWER_JWT => VIEWER_ID,
            OUTSIDER_JWT => OUTSIDER_ID,
            _ => return Err(Report::new(MacroAuthorizationError::InvalidCredentials)),
        };
        Ok(UserContext {
            user_id: user_id.to_owned(),
            fusion_user_id: "fusion-1".to_owned(),
            permissions: None,
            organization_id: Some(1),
        })
    }

    async fn authorize_identity(
        &self,
        jwt: &str,
    ) -> Result<ValidatedCredential, Report<MacroAuthorizationError>> {
        self.authorize(jwt).await.map(ValidatedCredential::session)
    }

    async fn authorize_internal(
        &self,
        _provided_key: &str,
        _claims: InternalIdentityClaims,
    ) -> Result<Option<UserContext>, Report<MacroAuthorizationError>> {
        Err(Report::new(MacroAuthorizationError::InvalidCredentials))
    }

    async fn authorize_user_api_key(
        &self,
        _api_key: &str,
    ) -> Result<AuthorizedUserApiKey, Report<MacroAuthorizationError>> {
        Err(Report::new(MacroAuthorizationError::InvalidCredentials))
    }

    async fn authorize_bot(
        &self,
        _bot_token: &str,
        _bot_scope: BotScope,
        _acting_user: Option<BotActingUserClaims>,
    ) -> Result<BotAuthentication, Report<MacroAuthorizationError>> {
        Err(Report::new(MacroAuthorizationError::InvalidCredentials))
    }
}

type FakeBlobMap = HashMap<(String, String), (ContentType, Vec<u8>)>;

#[derive(Clone)]
struct FakeRuntime {
    max_asset_bytes: usize,
    blobs: Arc<Mutex<FakeBlobMap>>,
    last_edit_tokens: Arc<Mutex<Vec<String>>>,
}

impl Default for FakeRuntime {
    fn default() -> Self {
        Self {
            max_asset_bytes: 64,
            blobs: Arc::new(Mutex::new(HashMap::new())),
            last_edit_tokens: Arc::new(Mutex::new(Vec::new())),
        }
    }
}

impl OfficeRuntimeService for FakeRuntime {
    fn max_asset_bytes(&self) -> usize {
        self.max_asset_bytes
    }

    async fn open_office_document(
        &self,
        access: &EntityAccessReceipt<ViewAccessLevel>,
    ) -> Result<OpenedOfficeDocument, OfficeRuntimeError> {
        let doc_id = access.entity().entity_id.as_str();
        let (format, extension) = if doc_id.contains("xlsm") {
            (OfficeFormat::Sheets, "xlsm")
        } else {
            (OfficeFormat::Word, "docx")
        };
        Ok(OpenedOfficeDocument {
            outcome: UpgradeOutcome::Upgraded {
                format,
                staged_assets: 2,
            },
            format,
            extension,
            content_location: DocumentContentLocation::SyncService,
        })
    }

    async fn project_office_document(
        &self,
        access: &EntityAccessReceipt<ViewAccessLevel>,
    ) -> Result<ProjectedOfficeDocument, OfficeRuntimeError> {
        if access.entity().entity_id.contains("xlsm") {
            return Ok(ProjectedOfficeDocument {
                format: OfficeFormat::Sheets,
                extension: "xlsm",
                projection: OfficeProjection::Sheets(sheets_core::WorkbookProjection {
                    main_part: PartPath::parse("/xl/workbook.xml").expect("valid"),
                    sheets: Vec::new(),
                    assets: Vec::new(),
                }),
            });
        }
        Ok(ProjectedOfficeDocument {
            format: OfficeFormat::Word,
            extension: "docx",
            projection: OfficeProjection::Word(word_core::WordProjection {
                main_part: PartPath::parse("/word/document.xml").expect("valid"),
                lexical: word_core::LexicalDocument { blocks: Vec::new() },
                blocks: Vec::new(),
                assets: Vec::new(),
            }),
        })
    }

    async fn apply_office_edit(
        &self,
        _access: &EntityAccessReceipt<EditAccessLevel>,
        token: &DocumentPermissionToken,
        op: &OfficeEditOp,
        _media_uploads: &[(Option<String>, ContentType, Vec<u8>)],
    ) -> Result<AppliedOfficeEdit, OfficeRuntimeError> {
        self.last_edit_tokens
            .lock()
            .expect("lock")
            .push(token.as_str().to_owned());
        Ok(AppliedOfficeEdit {
            format: op.format(),
            extension: op.format().extension(),
            summary: EditSummary {
                touched_parts: vec![PartPath::parse("/word/document.xml").expect("valid")],
                version: "v2".to_owned(),
            },
            revision: vec![1, 2, 3, 4],
        })
    }

    async fn get_office_asset(
        &self,
        access: &EntityAccessReceipt<ViewAccessLevel>,
        blob_id: &str,
    ) -> Result<VerifiedAssetBlob, OfficeRuntimeError> {
        let doc_id = &access.entity().entity_id;
        let _scope = AssetDocumentScope::parse(doc_id)
            .map_err(|err| OfficeRuntimeError::InvalidAsset(err.to_string()))?;
        let sha = Sha256Hex::parse(blob_id)
            .map_err(|err| OfficeRuntimeError::InvalidAsset(err.to_string()))?;
        let blob_ref = BlobRef::from_document_sha256(&sha);
        let guard = self.blobs.lock().expect("lock");
        let Some((ct, bytes)) = guard.get(&(doc_id.clone(), sha.as_str().to_owned())) else {
            return Err(OfficeRuntimeError::Asset(OfficeAssetError::NotFound(
                blob_ref,
            )));
        };
        Ok(VerifiedAssetBlob {
            blob_ref,
            sha256: sha,
            content_type: ct.clone(),
            bytes: bytes.clone(),
        })
    }

    async fn put_office_asset(
        &self,
        access: &EntityAccessReceipt<EditAccessLevel>,
        content_type: &str,
        bytes: Vec<u8>,
    ) -> Result<AssetDescriptor, OfficeRuntimeError> {
        let doc_id = &access.entity().entity_id;
        let _scope = AssetDocumentScope::parse(doc_id)
            .map_err(|err| OfficeRuntimeError::InvalidAsset(err.to_string()))?;
        if bytes.is_empty() {
            return Err(OfficeRuntimeError::InvalidAsset(
                "office asset payload must not be empty".to_owned(),
            ));
        }
        let ct = ContentType::parse(content_type.trim())
            .map_err(|err| OfficeRuntimeError::InvalidAsset(err.to_string()))?;
        let sha = Sha256Hex::digest(&bytes);
        let blob_ref = BlobRef::from_document_sha256(&sha);
        let byte_len = bytes.len() as u64;
        self.blobs.lock().expect("lock").insert(
            (doc_id.clone(), sha.as_str().to_owned()),
            (ct.clone(), bytes),
        );
        Ok(AssetDescriptor {
            blob_ref,
            sha256: sha,
            content_type: ct,
            byte_len,
        })
    }
}

fn build_app() -> (axum::Router, FakeRuntime) {
    let docs = Arc::new(FakeDocuments::default());
    docs.insert("doc-a", "docx");
    docs.insert("doc-b", "docx");
    docs.insert("doc-xlsm", "xlsm");

    let access = Arc::new(FakeAccess::default());
    access.grant(EDITOR_ID, "doc-a", AccessLevel::Edit);
    access.grant(VIEWER_ID, "doc-a", AccessLevel::View);
    access.grant(EDITOR_ID, "doc-b", AccessLevel::Edit);
    access.grant(VIEWER_ID, "doc-xlsm", AccessLevel::View);

    let runtime = FakeRuntime::default();
    let state = OfficeRuntimeRouterState {
        runtime: Arc::new(runtime.clone()),
        documents: docs,
        access_service: access,
        authorization_state: MacroAuthorizationState::new(Arc::new(FakeAuth)),
        sync_service_jwt_secret: Arc::new(TEST_JWT_SECRET.to_owned()),
    };

    (office_runtime_router(state), runtime)
}

#[tokio::test]
async fn open_projection_and_edits_enforce_authz_and_preserve_xlsm() {
    let (app, runtime) = build_app();

    // Unauthenticated -> 401.
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/doc-a/office/open")
                .body(Body::empty())
                .expect("req"),
        )
        .await
        .expect("resp");
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);

    // Outsider -> 401 (DocumentAccessExtractor rejects unauthorized document access with 401).
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/doc-a/office/open")
                .header(AUTHORIZATION, format!("Bearer {OUTSIDER_JWT}"))
                .body(Body::empty())
                .expect("req"),
        )
        .await
        .expect("resp");
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);

    // Viewer can open .xlsm and receives preserved format="xlsm".
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/doc-xlsm/office/open")
                .header(AUTHORIZATION, format!("Bearer {VIEWER_JWT}"))
                .body(Body::empty())
                .expect("req"),
        )
        .await
        .expect("resp");
    assert_eq!(resp.status(), StatusCode::OK);
    let body = resp.into_body().collect().await.expect("body").to_bytes();
    let opened: OpenOfficeDocumentResponse = serde_json::from_slice(&body).expect("json");
    assert_eq!(opened.outcome, OfficeOpenOutcomeDto::Upgraded);
    assert_eq!(opened.format, OfficeDocumentFormatDto::Xlsm);
    assert_eq!(
        opened.content_location,
        DocumentContentLocation::SyncService
    );
    assert_eq!(opened.staged_assets, Some(2));

    // Viewer can read projection for both .docx and .xlsm (preserving format="xlsm").
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("GET")
                .uri("/doc-a/office/projection")
                .header(AUTHORIZATION, format!("Bearer {VIEWER_JWT}"))
                .body(Body::empty())
                .expect("req"),
        )
        .await
        .expect("resp");
    assert_eq!(resp.status(), StatusCode::OK);
    let body = resp.into_body().collect().await.expect("body").to_bytes();
    let docx_proj: serde_json::Value = serde_json::from_slice(&body).expect("json");
    assert_eq!(docx_proj["format"], "docx");

    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("GET")
                .uri("/doc-xlsm/office/projection")
                .header(AUTHORIZATION, format!("Bearer {VIEWER_JWT}"))
                .body(Body::empty())
                .expect("req"),
        )
        .await
        .expect("resp");
    assert_eq!(resp.status(), StatusCode::OK);
    let body = resp.into_body().collect().await.expect("body").to_bytes();
    let xlsm_proj: serde_json::Value = serde_json::from_slice(&body).expect("json");
    assert_eq!(xlsm_proj["format"], "xlsm");

    // Viewer is denied edit access (401 from DocumentAccessExtractor).
    let edit_payload = serde_json::to_vec(&json!({
        "operation": {
            "format": "word",
            "op": {
                "DeleteBlock": { "block_id": "b1" }
            }
        }
    }))
    .expect("json");
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/doc-a/office/edits")
                .header(AUTHORIZATION, format!("Bearer {VIEWER_JWT}"))
                .header(CONTENT_TYPE, "application/json")
                .body(Body::from(edit_payload.clone()))
                .expect("req"),
        )
        .await
        .expect("resp");
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);

    // Editor succeeds and a scoped DocumentPermissionToken is minted.
    let resp = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/doc-a/office/edits")
                .header(AUTHORIZATION, format!("Bearer {EDITOR_JWT}"))
                .header(CONTENT_TYPE, "application/json")
                .body(Body::from(edit_payload))
                .expect("req"),
        )
        .await
        .expect("resp");
    assert_eq!(resp.status(), StatusCode::OK);
    let body = resp.into_body().collect().await.expect("body").to_bytes();
    let edited: ApplyOfficeEditResponse = serde_json::from_slice(&body).expect("json");
    assert_eq!(edited.format, OfficeDocumentFormatDto::Docx);
    assert_eq!(edited.touched_parts, vec!["/word/document.xml"]);
    assert_eq!(runtime.last_edit_tokens.lock().expect("lock").len(), 1);
}

#[tokio::test]
async fn asset_routes_enforce_xss_headers_svg_downgrade_size_limit_and_cross_doc_idor() {
    let (app, _runtime) = build_app();

    // 1. Viewer cannot upload assets (401 from DocumentAccessExtractor).
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/doc-a/office/assets")
                .header(AUTHORIZATION, format!("Bearer {VIEWER_JWT}"))
                .header(CONTENT_TYPE, "image/png")
                .body(Body::from(b"png-bytes".to_vec()))
                .expect("req"),
        )
        .await
        .expect("resp");
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);

    // 2. Empty body -> 400; missing Content-Type -> 400; oversized body (>64 bytes) -> 413.
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/doc-a/office/assets")
                .header(AUTHORIZATION, format!("Bearer {EDITOR_JWT}"))
                .header(CONTENT_TYPE, "image/png")
                .body(Body::empty())
                .expect("req"),
        )
        .await
        .expect("resp");
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);

    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/doc-a/office/assets")
                .header(AUTHORIZATION, format!("Bearer {EDITOR_JWT}"))
                .body(Body::from(b"abc".to_vec()))
                .expect("req"),
        )
        .await
        .expect("resp");
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);

    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/doc-a/office/assets")
                .header(AUTHORIZATION, format!("Bearer {EDITOR_JWT}"))
                .header(CONTENT_TYPE, "image/png")
                .body(Body::from(vec![0_u8; 65]))
                .expect("req"),
        )
        .await
        .expect("resp");
    assert_eq!(resp.status(), StatusCode::PAYLOAD_TOO_LARGE);

    // 3. Upload safe raster PNG -> viewer downloads inline with hardened security headers.
    let png_bytes = b"\x89PNG\r\n\x1a\nhello".to_vec();
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/doc-a/office/assets")
                .header(AUTHORIZATION, format!("Bearer {EDITOR_JWT}"))
                .header(CONTENT_TYPE, "image/png")
                .body(Body::from(png_bytes.clone()))
                .expect("req"),
        )
        .await
        .expect("resp");
    assert_eq!(resp.status(), StatusCode::OK);
    let body = resp.into_body().collect().await.expect("body").to_bytes();
    let uploaded_png: UploadOfficeAssetResponse = serde_json::from_slice(&body).expect("json");
    assert_eq!(
        uploaded_png.blob_ref,
        format!("doc:{}", uploaded_png.sha256)
    );
    assert_eq!(uploaded_png.byte_len, png_bytes.len() as u64);

    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("GET")
                .uri(format!("/doc-a/office/assets/{}", uploaded_png.sha256))
                .header(AUTHORIZATION, format!("Bearer {VIEWER_JWT}"))
                .body(Body::empty())
                .expect("req"),
        )
        .await
        .expect("resp");
    assert_eq!(resp.status(), StatusCode::OK);
    assert_eq!(resp.headers().get(CONTENT_TYPE).unwrap(), "image/png");
    assert_eq!(resp.headers().get(CONTENT_DISPOSITION).unwrap(), "inline");
    assert_eq!(
        resp.headers().get(CACHE_CONTROL).unwrap(),
        ASSET_CACHE_CONTROL
    );
    assert_eq!(
        resp.headers().get(X_CONTENT_TYPE_OPTIONS).unwrap(),
        ASSET_NOSNIFF
    );
    assert_eq!(
        resp.headers().get(CONTENT_SECURITY_POLICY).unwrap(),
        ASSET_CONTENT_SECURITY_POLICY
    );
    let downloaded = resp.into_body().collect().await.expect("body").to_bytes();
    assert_eq!(downloaded.as_ref(), png_bytes.as_slice());

    // 4. Cross-document IDOR: editor of doc-b cannot read doc-a's blob -> 404.
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("GET")
                .uri(format!("/doc-b/office/assets/{}", uploaded_png.sha256))
                .header(AUTHORIZATION, format!("Bearer {EDITOR_JWT}"))
                .body(Body::empty())
                .expect("req"),
        )
        .await
        .expect("resp");
    assert_eq!(resp.status(), StatusCode::NOT_FOUND);

    // 5. Invalid blob_id -> 400.
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("GET")
                .uri("/doc-a/office/assets/not-a-sha256")
                .header(AUTHORIZATION, format!("Bearer {VIEWER_JWT}"))
                .body(Body::empty())
                .expect("req"),
        )
        .await
        .expect("resp");
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);

    // 6. Upload SVG & HTML -> forced to application/octet-stream + Content-Disposition: attachment!
    for (ct, payload) in [
        ("image/svg+xml", b"<svg onload=alert(1)/>".as_slice()),
        ("text/html", b"<script>alert(1)</script>".as_slice()),
    ] {
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/doc-a/office/assets")
                    .header(AUTHORIZATION, format!("Bearer {EDITOR_JWT}"))
                    .header(CONTENT_TYPE, ct)
                    .body(Body::from(payload.to_vec()))
                    .expect("req"),
            )
            .await
            .expect("resp");
        assert_eq!(resp.status(), StatusCode::OK);
        let body = resp.into_body().collect().await.expect("body").to_bytes();
        let uploaded: UploadOfficeAssetResponse = serde_json::from_slice(&body).expect("json");

        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("GET")
                    .uri(format!("/doc-a/office/assets/{}", uploaded.sha256))
                    .header(AUTHORIZATION, format!("Bearer {VIEWER_JWT}"))
                    .body(Body::empty())
                    .expect("req"),
            )
            .await
            .expect("resp");
        assert_eq!(resp.status(), StatusCode::OK);
        assert_eq!(
            resp.headers().get(CONTENT_TYPE).unwrap(),
            "application/octet-stream",
            "{ct} must never be served inline"
        );
        assert_eq!(
            resp.headers().get(CONTENT_DISPOSITION).unwrap(),
            "attachment",
            "{ct} must force attachment disposition"
        );
        assert_eq!(
            resp.headers().get(CACHE_CONTROL).unwrap(),
            ASSET_CACHE_CONTROL
        );
        assert_eq!(
            resp.headers().get(X_CONTENT_TYPE_OPTIONS).unwrap(),
            ASSET_NOSNIFF
        );
        assert_eq!(
            resp.headers().get(CONTENT_SECURITY_POLICY).unwrap(),
            ASSET_CONTENT_SECURITY_POLICY
        );
    }
}
