//! The operator routes over in-memory channels, catalog and updates: only an
//! internal caller is served, and answers carry ids, versions and counts.

use std::sync::Mutex;

use axum::body::Body;
use axum::http::{Request, header};
use macro_authorization_core::models::{
    InternalIdentityClaims, MacroAuthorizationError, ValidatedCredential,
};
use model_user::UserContext;
use rootcause::Report;
use tower::ServiceExt;

use super::*;
use hosted_runtimes_core::fakes::{FakeReleaseCatalog, FakeReleaseChannels, FixedClock};
use hosted_runtimes_core::runtime_release::release_key;
use hosted_runtimes_core::runtime_update::{RuntimeUpdateAbandoned, RuntimeUpdateResult};

const INTERNAL_KEY: &str = "internal-key";
const PRESIGNED: &str = "https://fixture.s3.amazonaws.com/agent-runtime-bundles/cccccccccccccccccccccccccccccccccccccccc/runtime.tar.zst?X-Amz-Signature=secret-signature";

/// Admits the internal key, and a session that is no internal caller.
#[derive(Clone, Default)]
struct FakeAuthorization;

impl MacroAuthorizationService for FakeAuthorization {
    async fn authorize(&self, jwt: &str) -> Result<UserContext, Report<MacroAuthorizationError>> {
        if jwt == "person" {
            return Ok(UserContext {
                user_id: "macro|person@example.com".to_owned(),
                fusion_user_id: "fusion-person".to_owned(),
                organization_id: None,
                permissions: None,
            });
        }
        Err(Report::new(MacroAuthorizationError::InvalidCredentials))
    }

    async fn authorize_identity(
        &self,
        jwt: &str,
    ) -> Result<ValidatedCredential, Report<MacroAuthorizationError>> {
        self.authorize(jwt).await.map(ValidatedCredential::session)
    }

    async fn authorize_internal(
        &self,
        key: &str,
        _: InternalIdentityClaims,
    ) -> Result<Option<UserContext>, Report<MacroAuthorizationError>> {
        if key == INTERNAL_KEY {
            return Ok(None);
        }
        Err(Report::new(MacroAuthorizationError::InvalidCredentials))
    }
}

fn channels() -> Router {
    let catalog = FakeReleaseCatalog::default();
    for released in ["1.1.0", "1.2.0"] {
        let version = Version::parse(released).unwrap();
        catalog.put(
            &release_key(&version),
            serde_json::json!({
                "version": released,
                "sourceSha": "1111111111111111111111111111111111111111",
                "digest": "0b1c2d3e4f5a6b7c8d9e0f1a2b3c4d5e6f7a8b9c0d1e2f3a4b5c6d7e8f9a0b1c",
                "muppetApi": 5,
                "major": 1,
                "drvPath": "/nix/store/aaaaaaaa-macro-agent-runtime.drv",
            })
            .to_string(),
        );
    }
    release_channels_router(ReleaseChannelsRouterState {
        admin: Arc::new(ChannelAdmin::new(
            FakeReleaseChannels::default(),
            catalog,
            FixedClock,
        )),
        authorization_state: MacroAuthorizationState::new(Arc::new(FakeAuthorization)),
    })
}

fn internal(method: &str, uri: &str, body: Option<serde_json::Value>) -> Request<Body> {
    let request = Request::builder()
        .method(method)
        .uri(uri)
        .header(
            macro_authorization_inbound::INTERNAL_API_KEY_HEADER,
            INTERNAL_KEY,
        )
        .header(header::CONTENT_TYPE, "application/json");
    request
        .body(body.map_or_else(Body::empty, |body| Body::from(body.to_string())))
        .unwrap()
}

async fn send(router: &Router, request: Request<Body>) -> (StatusCode, serde_json::Value) {
    let response = router.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let body = serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null);
    (status, body)
}

fn settings(batches: &[u8], is_default: bool) -> serde_json::Value {
    serde_json::json!({ "batches": batches, "pauseOnRollback": true, "isDefault": is_default, "followNewest": false })
}

#[tokio::test]
async fn only_an_internal_caller_reaches_the_channels() {
    let router = channels();
    for (name, value) in [
        (header::AUTHORIZATION.as_str(), "Bearer person"),
        (
            macro_authorization_inbound::INTERNAL_API_KEY_HEADER,
            "wrong-key",
        ),
    ] {
        let response = router
            .clone()
            .oneshot(
                Request::get("/internal/release-channels")
                    .header(name, value)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert!(response.status().is_client_error(), "{name}");
    }
    let (status, body) = send(&router, internal("GET", "/internal/release-channels", None)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, serde_json::json!([]));
}

/// The guard answers before the path is parsed or the method matched, so an
/// outside caller learns neither which channels exist nor which methods a
/// route takes.
#[tokio::test]
async fn an_outside_caller_is_refused_before_routing() {
    let router = channels();
    for (method, uri, internal_answer) in [
        (
            "DELETE",
            "/internal/release-channels",
            StatusCode::METHOD_NOT_ALLOWED,
        ),
        (
            "GET",
            "/internal/release-channels/no-such-channel",
            StatusCode::NOT_FOUND,
        ),
        (
            "PUT",
            "/internal/release-channels/computers/not-a-computer",
            StatusCode::BAD_REQUEST,
        ),
    ] {
        for (credential, expected) in [
            (None, StatusCode::UNAUTHORIZED),
            (
                Some((header::AUTHORIZATION.as_str(), "Bearer person")),
                StatusCode::FORBIDDEN,
            ),
        ] {
            let mut request = Request::builder().method(method).uri(uri);
            if let Some((name, value)) = credential {
                request = request.header(name, value);
            }
            let response = router
                .clone()
                .oneshot(request.body(Body::empty()).unwrap())
                .await
                .unwrap();
            assert_eq!(response.status(), expected, "{method} {uri} {credential:?}");
        }
        let (status, _) = send(&router, internal(method, uri, None)).await;
        assert_eq!(status, internal_answer, "{method} {uri}");
    }
}

/// Merged into a service with public routes, the nested tree leaves the
/// service's 404 alone: a path outside it, or one under it that names no
/// route, answers 404 to any caller.
#[tokio::test]
async fn merged_into_a_service_the_tree_keeps_its_404() {
    let router = Router::new()
        .route("/health", axum::routing::get(|| async { "ok" }))
        .merge(channels());
    for uri in ["/no-such-path", "/internal/release-channels/a/b/c"] {
        let response = router
            .clone()
            .oneshot(Request::get(uri).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::NOT_FOUND, "{uri}");
    }
    let response = router
        .clone()
        .oneshot(Request::get("/health").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
}

#[tokio::test]
async fn an_operator_creates_rolls_promotes_and_pauses_a_channel() {
    let router = channels();
    let (status, created) = send(
        &router,
        internal(
            "POST",
            "/internal/release-channels",
            Some(serde_json::json!({ "name": "stable", "major": 1, "settings": settings(&[10, 100], true) })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(created["settings"], settings(&[10, 100], true));
    assert_eq!(created["target"], serde_json::Value::Null);

    // Only a released version of the channel's major is rolled.
    let (status, _) = send(
        &router,
        internal(
            "PUT",
            "/internal/release-channels/stable/candidate",
            Some(serde_json::json!({ "version": "1.3.0" })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, rolling) = send(
        &router,
        internal(
            "PUT",
            "/internal/release-channels/stable/candidate",
            Some(serde_json::json!({ "version": "1.2.0" })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(rolling["candidate"], "1.2.0");

    let (_, promoted) = send(
        &router,
        internal(
            "POST",
            "/internal/release-channels/stable/promote",
            Some(serde_json::json!({ "version": "1.2.0" })),
        ),
    )
    .await;
    assert_eq!(promoted, serde_json::json!({ "changed": true }));
    let (_, shown) = send(
        &router,
        internal("GET", "/internal/release-channels/stable", None),
    )
    .await;
    assert_eq!(shown["target"], "1.2.0");
    assert_eq!(shown["candidate"], serde_json::Value::Null);

    // A direct target, then a pause and a resume.
    let (_, rolled_back) = send(
        &router,
        internal(
            "PUT",
            "/internal/release-channels/stable/target",
            Some(serde_json::json!({ "version": "1.1.0" })),
        ),
    )
    .await;
    assert_eq!(rolled_back["target"], "1.1.0");
    let (_, paused) = send(
        &router,
        internal(
            "POST",
            "/internal/release-channels/stable/pause",
            Some(serde_json::json!({ "reason": "checking a canary" })),
        ),
    )
    .await;
    assert_eq!(paused, serde_json::json!({ "changed": true }));
    let (_, shown) = send(
        &router,
        internal("GET", "/internal/release-channels/stable", None),
    )
    .await;
    assert_eq!(shown["pause"]["reason"], "checking a canary");
    let (_, resumed) = send(
        &router,
        internal("POST", "/internal/release-channels/stable/resume", None),
    )
    .await;
    assert_eq!(resumed, serde_json::json!({ "changed": true }));

    let (status, _) = send(
        &router,
        internal("GET", "/internal/release-channels/missing", None),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn an_edit_from_settings_that_changed_since_is_refused() {
    let router = channels();
    send(
        &router,
        internal(
            "POST",
            "/internal/release-channels",
            Some(serde_json::json!({ "name": "stable", "major": 1, "settings": settings(&[100], false) })),
        ),
    )
    .await;
    let edit = |read: serde_json::Value, write: serde_json::Value| {
        internal(
            "PUT",
            "/internal/release-channels/stable/settings",
            Some(serde_json::json!({ "read": read, "settings": write })),
        )
    };
    let (status, edited) = send(
        &router,
        edit(settings(&[100], false), settings(&[10, 100], false)),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(edited["settings"], settings(&[10, 100], false));

    // Made from the view before that edit: refused, not undone.
    let (status, _) = send(
        &router,
        edit(settings(&[100], false), settings(&[100], true)),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    // Settings that are no batch plan are a bad request.
    let (status, _) = send(
        &router,
        edit(settings(&[10, 100], false), settings(&[50], false)),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

/// Runtime update requests, recorded.
#[derive(Default)]
struct Updates {
    requested: Mutex<Vec<(ComputerId, String)>>,
}

impl RuntimeUpdateAdmin for Updates {
    async fn request(
        &self,
        computer: ComputerId,
        bundle: &RuntimeBundle,
    ) -> Result<RuntimeUpdateRequested, ComputerError> {
        self.requested
            .lock()
            .unwrap()
            .push((computer, bundle.version.clone()));
        Ok(RuntimeUpdateRequested::Recorded(Uuid::from_u128(7)))
    }

    async fn outcome(&self, id: Uuid) -> Result<Option<RuntimeUpdateResult>, ComputerError> {
        Ok((id == Uuid::from_u128(7)).then_some(RuntimeUpdateOutcome::Applied.into()))
    }

    async fn abandon(&self, _id: Uuid) -> Result<RuntimeUpdateAbandoned, ComputerError> {
        Ok(RuntimeUpdateAbandoned::NotFound)
    }

    async fn clear_hold(
        &self,
        _id: Uuid,
    ) -> Result<hosted_runtimes_core::runtime_update::RuntimeUpdateHoldCleared, ComputerError> {
        Ok(hosted_runtimes_core::runtime_update::RuntimeUpdateHoldCleared::NotFound)
    }
}

#[tokio::test]
async fn a_runtime_update_is_requested_and_its_outcome_read_without_echoing_its_url() {
    let updates = Arc::new(Updates::default());
    let router = runtime_updates_router(RuntimeUpdatesRouterState {
        updates: Arc::clone(&updates),
        authorization_state: MacroAuthorizationState::new(Arc::new(FakeAuthorization)),
    });
    let computer = ComputerId::new_from_uuid(Uuid::from_u128(1));
    let request = |bundle: serde_json::Value| {
        internal(
            "POST",
            "/internal/runtime-updates",
            Some(serde_json::json!({ "computer": computer, "bundle": bundle })),
        )
    };
    let bundle = serde_json::json!({
        "version": "c".repeat(40),
        "digest": "d".repeat(64),
        "url": PRESIGNED,
    });

    let (status, recorded) = send(&router, request(bundle.clone())).await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(recorded, serde_json::json!({ "id": Uuid::from_u128(7) }));
    assert!(!recorded.to_string().contains("secret-signature"));
    assert_eq!(
        *updates.requested.lock().unwrap(),
        vec![(computer, "c".repeat(40))]
    );

    // A malformed bundle is refused before anything is recorded.
    let (status, refused) = send(
        &router,
        request(
            serde_json::json!({ "version": "c".repeat(40), "digest": "short", "url": PRESIGNED }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(!refused.to_string().contains("secret-signature"));
    assert_eq!(updates.requested.lock().unwrap().len(), 1);

    let (_, outcome) = send(
        &router,
        internal(
            "GET",
            &format!("/internal/runtime-updates/{}", Uuid::from_u128(7)),
            None,
        ),
    )
    .await;
    assert_eq!(
        outcome,
        serde_json::json!({ "outcome": "applied", "refusal": null })
    );
    let (_, pending) = send(
        &router,
        internal(
            "GET",
            &format!("/internal/runtime-updates/{}", Uuid::from_u128(8)),
            None,
        ),
    )
    .await;
    assert_eq!(
        pending,
        serde_json::json!({ "outcome": null, "refusal": null })
    );
}
