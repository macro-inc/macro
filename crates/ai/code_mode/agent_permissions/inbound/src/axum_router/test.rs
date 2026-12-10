use std::sync::Mutex;

use agent_session_id::AgentSessionId;
use axum::body::Body;
use axum::http::{Method, Request, header};
use chrono::{TimeZone, Utc};
use http_body_util::BodyExt;
use macro_authorization_core::models::{
    CredentialOrigin, InternalIdentityClaims, MacroAuthorizationError, ValidatedCredential,
};
use macro_user_id::user_id::MacroUserIdStr;
use model_user::UserContext;
use rootcause::Report;
use serde_json::{Value, json};
use tower::ServiceExt;

use super::*;
use agent_permissions_core::model::{
    EntryChanges, EntrySet, Kind, PermissionState, PolicyEntry, Resolution, ResolveScope,
};

const USER_ID: &str = "macro|router@example.com";
const PERSON_JWT: &str = "person";
const AGENT_JWT: &str = "agent";
const POLICY: Uuid = Uuid::from_u128(0x9);
const OTHERS_POLICY: Uuid = Uuid::from_u128(0x10);

#[derive(Clone)]
struct FakeAuthorizationService;

fn context() -> UserContext {
    UserContext {
        user_id: USER_ID.to_owned(),
        fusion_user_id: "bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb".to_owned(),
        permissions: None,
        organization_id: None,
    }
}

impl MacroAuthorizationService for FakeAuthorizationService {
    async fn authorize(&self, jwt: &str) -> Result<UserContext, Report<MacroAuthorizationError>> {
        if jwt == PERSON_JWT || jwt == AGENT_JWT {
            Ok(context())
        } else {
            Err(Report::new(MacroAuthorizationError::InvalidCredentials))
        }
    }

    async fn authorize_identity(
        &self,
        jwt: &str,
    ) -> Result<ValidatedCredential, Report<MacroAuthorizationError>> {
        match jwt {
            PERSON_JWT => Ok(ValidatedCredential::session(context())),
            AGENT_JWT => {
                let mut credential = ValidatedCredential::session(context());
                credential.origin = CredentialOrigin::MacroApiJwt;
                credential.identity.agent_id = Some(BotId::TEST_A);
                Ok(credential)
            }
            _ => Err(Report::new(MacroAuthorizationError::InvalidCredentials)),
        }
    }

    async fn authorize_internal(
        &self,
        _provided_key: &str,
        _claims: InternalIdentityClaims,
    ) -> Result<Option<UserContext>, Report<MacroAuthorizationError>> {
        Err(Report::new(MacroAuthorizationError::InvalidCredentials))
    }
}

/// Records who asked for what; the service's rules are tested in its own
/// tests. Policy [`POLICY`] is the caller's, anything else isn't.
#[derive(Default)]
struct FakeService {
    calls: Mutex<Vec<(String, SetBy, String)>>,
}

impl FakeService {
    fn calls(&self) -> Vec<(String, SetBy, String)> {
        self.calls.lock().unwrap().clone()
    }

    fn record(&self, user: &MacroUserIdStr<'static>, set_by: SetBy, what: String) {
        self.calls
            .lock()
            .unwrap()
            .push((user.to_string(), set_by, what));
    }
}

fn view(agent: BotId) -> AgentPolicyView {
    AgentPolicyView {
        agent_id: agent,
        policy_id: PolicyId(POLICY),
        entries: vec![PolicyEntry {
            target: Target::Kind { kind: Kind::Send },
            state: PermissionState::Ask,
            set_by: SetBy::Person,
            updated_at: Utc.with_ymd_and_hms(2026, 12, 4, 12, 0, 0).unwrap(),
        }],
        shared_with: vec![BotId::TEST_B],
        follows_agent_id: Some(BotId::TEST_B),
    }
}

impl AgentPermissions for FakeService {
    fn catalog(&self) -> CatalogView {
        CatalogView {
            kinds: vec![Kind::Read, Kind::Write, Kind::Send, Kind::Delete],
            entities: Vec::new(),
        }
    }

    async fn resolve(
        &self,
        _user: &MacroUserIdStr<'static>,
        _scope: ResolveScope,
        _methods: &[String],
    ) -> Result<Vec<Resolution>, PermissionError> {
        Ok(Vec::new())
    }

    async fn allow_for_session(
        &self,
        _user: &MacroUserIdStr<'static>,
        _session: AgentSessionId,
        _methods: &[String],
    ) -> Result<(), PermissionError> {
        Ok(())
    }

    async fn tighten(
        &self,
        _user: &MacroUserIdStr<'static>,
        _agent: BotId,
        _entries: Vec<EntrySet>,
    ) -> Result<PolicyView, PermissionError> {
        Err(PermissionError::NotFound)
    }

    async fn agent_policy(
        &self,
        user: &MacroUserIdStr<'static>,
        agent: BotId,
    ) -> Result<AgentPolicyView, PermissionError> {
        self.record(user, SetBy::Person, format!("read {agent}"));
        Ok(view(agent))
    }

    async fn edit_policy(
        &self,
        user: &MacroUserIdStr<'static>,
        set_by: SetBy,
        policy: PolicyId,
        changes: EntryChanges,
    ) -> Result<PolicyView, PermissionError> {
        self.record(
            user,
            set_by,
            format!(
                "edit {policy} {}+{}",
                changes.set.len(),
                changes.clear.len()
            ),
        );
        if policy.0 != POLICY {
            return Err(PermissionError::NotFound);
        }
        if set_by == SetBy::Agent && !changes.clear.is_empty() {
            return Err(PermissionError::NeedsPerson);
        }
        if changes
            .set
            .iter()
            .any(|entry| entry.state == PermissionState::Allow)
            && set_by == SetBy::Agent
        {
            return Err(PermissionError::WouldLoosen(
                changes.set.into_iter().map(|entry| entry.target).collect(),
            ));
        }
        Ok(PolicyView {
            policy_id: policy,
            entries: Vec::new(),
        })
    }

    async fn choose_policy(
        &self,
        user: &MacroUserIdStr<'static>,
        set_by: SetBy,
        agent: BotId,
        choice: PolicyChoice,
    ) -> Result<AgentPolicyView, PermissionError> {
        self.record(user, set_by, format!("choose {agent} {choice:?}"));
        if set_by == SetBy::Agent {
            return Err(PermissionError::NeedsPerson);
        }
        Ok(view(agent))
    }
}

/// The flag, the same for every caller; counts how often it is read.
#[derive(Default)]
struct Rollout {
    on: bool,
    reads: std::sync::atomic::AtomicUsize,
}

impl PermissionsRollout for Rollout {
    async fn enabled(&self, _: &MacroUserIdStr<'static>) -> bool {
        self.reads.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        self.on
    }
}

fn app_with(service: Option<Arc<FakeService>>, rollout: Arc<Rollout>) -> Router {
    router(AgentPermissionsRouterState::new(
        service,
        MacroAuthorizationState::new(Arc::new(FakeAuthorizationService)),
        rollout,
    ))
}

fn app(service: Arc<FakeService>) -> Router {
    app_with(
        Some(service),
        Arc::new(Rollout {
            on: true,
            ..Rollout::default()
        }),
    )
}

async fn call(
    service: &Arc<FakeService>,
    method: Method,
    uri: &str,
    jwt: Option<&str>,
    body: Option<Value>,
) -> (StatusCode, Value) {
    call_app(app(Arc::clone(service)), method, uri, jwt, body).await
}

async fn call_app(
    app: Router,
    method: Method,
    uri: &str,
    jwt: Option<&str>,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let mut request = Request::builder().method(method).uri(uri);
    if let Some(jwt) = jwt {
        request = request.header(header::AUTHORIZATION, format!("Bearer {jwt}"));
    }
    let body = match body {
        Some(body) => {
            request = request.header(header::CONTENT_TYPE, "application/json");
            Body::from(body.to_string())
        }
        None => Body::empty(),
    };
    let response = app.oneshot(request.body(body).unwrap()).await.unwrap();
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let json = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).unwrap_or(Value::Null)
    };
    (status, json)
}

fn entries_uri(policy: Uuid) -> String {
    format!("/agent-permissions/policies/{policy}/entries")
}

/// Every route, with a body that would pass.
fn every_route() -> Vec<(Method, String, Option<Value>)> {
    let agent = BotId::TEST_A;
    vec![
        (Method::GET, "/agent-permissions/catalog".to_owned(), None),
        (
            Method::GET,
            format!("/agent-permissions/agents/{agent}"),
            None,
        ),
        (
            Method::PUT,
            format!("/agent-permissions/agents/{agent}/policy"),
            Some(json!({ "own": true })),
        ),
        (
            Method::PUT,
            entries_uri(POLICY),
            Some(json!({ "set": [{ "target": { "kind": "send" }, "state": "deny" }] })),
        ),
    ]
}

/// A caller who isn't signed in can't have the flag on: every route is the
/// plain 404 of a route that doesn't exist.
#[tokio::test]
async fn every_route_needs_a_signed_in_caller() {
    let service = Arc::new(FakeService::default());
    for (method, uri, body) in every_route() {
        let (status, json) = call(&service, method.clone(), &uri, None, body.clone()).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{method} {uri}");
        assert_eq!(json, Value::Null, "{method} {uri}");
        let (status, _) = call(&service, method.clone(), &uri, Some("forged"), body).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{method} {uri}");
    }
    assert_eq!(service.calls(), Vec::new());
}

/// Flag off, every route answers exactly what an unknown route does (as
/// before agent permissions), for a person and an agent alike, and the
/// service (and so the store) is never reached: a GET writes nothing.
#[tokio::test]
async fn flag_off_every_route_is_not_found_and_reaches_nothing() {
    let service = Arc::new(FakeService::default());
    let rollout = Arc::new(Rollout::default());
    let unknown = call_app(
        app_with(Some(Arc::clone(&service)), Arc::clone(&rollout)),
        Method::GET,
        "/agent-permissions/nothing-here",
        Some(PERSON_JWT),
        None,
    )
    .await;
    assert_eq!(unknown, (StatusCode::NOT_FOUND, Value::Null));
    for jwt in [PERSON_JWT, AGENT_JWT] {
        for (method, uri, body) in every_route() {
            let answer = call_app(
                app_with(Some(Arc::clone(&service)), Arc::clone(&rollout)),
                method.clone(),
                &uri,
                Some(jwt),
                body,
            )
            .await;
            assert_eq!(answer, unknown, "{jwt} {method} {uri}");
        }
    }
    assert_eq!(service.calls(), Vec::new());
    assert_eq!(
        rollout.reads.load(std::sync::atomic::Ordering::SeqCst),
        2 * every_route().len()
    );
}

/// A service's router, `routes` merged in: like DSS, its routes are served
/// at the root and under a versioned nest whose version check answers a path
/// that only looks versioned (as some agent-permissions paths do), and an
/// unknown path gets an empty 404.
fn a_service(routes: Router) -> Router {
    let routes = Router::new()
        .route("/agents/{agent_id}", get(|| async { "an agent" }))
        .merge(routes);
    let versioned =
        routes.clone().layer(axum::middleware::from_fn(
            |Path(params): Path<Vec<(String, String)>>,
             request: axum::extract::Request,
             next: Next| async move {
                match params.iter().find(|(name, _)| name == "version") {
                    Some((_, version)) if version != "v2" => (
                        StatusCode::NOT_FOUND,
                        format!("invalid api version {version}"),
                    )
                        .into_response(),
                    _ => next.run(request).await,
                }
            },
        ));
    Router::new()
        .nest("/{version}", versioned)
        .merge(routes)
        .route("/healthy", get(|| async { "ok" }))
}

/// The service before agent permissions.
fn service_without() -> Router {
    a_service(Router::new())
}

async fn raw_call(
    app: Router,
    method: Method,
    uri: &str,
    jwt: Option<&str>,
    body: Option<Value>,
) -> (StatusCode, Option<String>, Vec<u8>) {
    let mut request = Request::builder().method(method).uri(uri);
    if let Some(jwt) = jwt {
        request = request.header(header::AUTHORIZATION, format!("Bearer {jwt}"));
    }
    let body = match body {
        Some(body) => {
            request = request.header(header::CONTENT_TYPE, "application/json");
            Body::from(body.to_string())
        }
        None => Body::empty(),
    };
    let response = app.oneshot(request.body(body).unwrap()).await.unwrap();
    let status = response.status();
    let content_type = response
        .headers()
        .get(header::CONTENT_TYPE)
        .map(|value| value.to_str().unwrap().to_owned());
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    (status, content_type, bytes.to_vec())
}

fn split_app(service: &Arc<FakeService>, rollout: &Arc<Rollout>) -> Router {
    let state = AgentPermissionsRouterState::new(
        Some(Arc::clone(service)),
        MacroAuthorizationState::new(Arc::new(FakeAuthorizationService)),
        Arc::clone(rollout),
    );
    split_by_flag(state.clone(), a_service(router(state)), service_without())
}

/// Behind `split_by_flag`, flag off (or signed out), every agent-permissions
/// path, with its own method or a wrong one, gets byte for byte what the
/// service without agent permissions answers (status, content type, body),
/// and the service is never reached. Paths that can't be these routes don't
/// read the flag.
#[tokio::test]
async fn split_flag_off_answers_what_the_service_did_before() {
    let service = Arc::new(FakeService::default());
    let rollout = Arc::new(Rollout::default());
    let mut requests = Vec::new();
    for (method, uri, body) in every_route() {
        for method in [method, Method::DELETE, Method::POST] {
            requests.push((method.clone(), uri.clone(), body.clone()));
            requests.push((method.clone(), format!("/v2{uri}"), body.clone()));
        }
    }
    let mut reads = 0;
    for jwt in [Some(PERSON_JWT), Some(AGENT_JWT), None] {
        for (method, uri, body) in &requests {
            let before = raw_call(service_without(), method.clone(), uri, jwt, body.clone()).await;
            let now = raw_call(
                split_app(&service, &rollout),
                method.clone(),
                uri,
                jwt,
                body.clone(),
            )
            .await;
            assert_eq!(now, before, "{jwt:?} {method} {uri}");
            if jwt.is_some() {
                reads += 1;
            }
        }
    }
    // The versioned route some of them match answers its version check.
    let agent = BotId::TEST_A;
    let (status, _, body) = raw_call(
        split_app(&service, &rollout),
        Method::GET,
        &format!("/agent-permissions/agents/{agent}"),
        Some(PERSON_JWT),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body, b"invalid api version agent-permissions");
    reads += 1;
    assert_eq!(service.calls(), Vec::new());
    assert_eq!(
        rollout.reads.load(std::sync::atomic::Ordering::SeqCst),
        reads
    );

    let (status, _, body) = raw_call(
        split_app(&service, &rollout),
        Method::GET,
        "/healthy",
        Some(PERSON_JWT),
        None,
    )
    .await;
    assert_eq!(
        (status, body.as_slice()),
        (StatusCode::OK, b"ok".as_slice())
    );
    assert_eq!(
        rollout.reads.load(std::sync::atomic::Ordering::SeqCst),
        reads
    );
}

/// Flag on, `split_by_flag` serves the routes, at the root and under a
/// version, and the rest of the service as before.
#[tokio::test]
async fn split_flag_on_serves_the_routes() {
    let service = Arc::new(FakeService::default());
    let rollout = Arc::new(Rollout {
        on: true,
        ..Rollout::default()
    });
    for uri in [
        "/agent-permissions/catalog",
        "/v2/agent-permissions/catalog",
    ] {
        let (status, _, _) = raw_call(
            split_app(&service, &rollout),
            Method::GET,
            uri,
            Some(PERSON_JWT),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{uri}");
    }
    let agent = BotId::TEST_A;
    let (status, _, body) = raw_call(
        split_app(&service, &rollout),
        Method::GET,
        &format!("/v2/agents/{agent}"),
        Some(PERSON_JWT),
        None,
    )
    .await;
    assert_eq!(
        (status, body.as_slice()),
        (StatusCode::OK, b"an agent".as_slice())
    );
}

/// Flag on but the service couldn't be built at startup: 503, not a crash
/// at boot.
#[tokio::test]
async fn flag_on_without_a_service_every_route_is_unavailable() {
    for (method, uri, body) in every_route() {
        let (status, json) = call_app(
            app_with(
                None,
                Arc::new(Rollout {
                    on: true,
                    ..Rollout::default()
                }),
            ),
            method.clone(),
            &uri,
            Some(PERSON_JWT),
            body,
        )
        .await;
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{method} {uri}");
        assert_eq!(json["code"], "unavailable", "{method} {uri}");
    }
}

#[tokio::test]
async fn a_persons_session_edits_as_a_person_and_anything_else_as_an_agent() {
    let service = Arc::new(FakeService::default());
    let body = json!({
        "set": [{ "target": { "entity": "crm", "kind": "read" }, "state": "deny" }],
        "clear": [{ "method": "Task.rename" }],
    });

    let (status, json) = call(
        &service,
        Method::PUT,
        &entries_uri(POLICY),
        Some(PERSON_JWT),
        Some(body.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json["policyId"], POLICY.to_string());

    let (status, json) = call(
        &service,
        Method::PUT,
        &entries_uri(POLICY),
        Some(AGENT_JWT),
        Some(body),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(json["code"], "needs_person");

    let (status, json) = call(
        &service,
        Method::PUT,
        &entries_uri(POLICY),
        Some(AGENT_JWT),
        Some(json!({ "set": [{ "target": { "method": "Task.rename" }, "state": "allow" }] })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(json["code"], "would_loosen");
    assert_eq!(json["targets"], json!([{ "method": "Task.rename" }]));

    let policy = PolicyId(POLICY);
    assert_eq!(
        service.calls(),
        vec![
            (
                USER_ID.to_owned(),
                SetBy::Person,
                format!("edit {policy} 1+1")
            ),
            (
                USER_ID.to_owned(),
                SetBy::Agent,
                format!("edit {policy} 1+1")
            ),
            (
                USER_ID.to_owned(),
                SetBy::Agent,
                format!("edit {policy} 1+0")
            ),
        ]
    );
}

#[tokio::test]
async fn someone_elses_policy_is_not_found() {
    let service = Arc::new(FakeService::default());
    let (status, json) = call(
        &service,
        Method::PUT,
        &entries_uri(OTHERS_POLICY),
        Some(PERSON_JWT),
        Some(json!({ "set": [{ "target": { "kind": "send" }, "state": "deny" }] })),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(json["code"], "not_found");
}

#[tokio::test]
async fn malformed_targets_and_choices_are_refused_before_the_service() {
    let service = Arc::new(FakeService::default());
    for body in [
        json!({ "set": [{ "target": { "kind": "send", "method": "messages.send" }, "state": "deny" }] }),
        json!({ "set": [{ "target": { "kind": "create" }, "state": "deny" }] }),
        json!({ "set": [{ "target": { "method": "Task.rename" }, "state": "never" }] }),
        json!({ "add": [] }),
    ] {
        let (status, _) = call(
            &service,
            Method::PUT,
            &entries_uri(POLICY),
            Some(PERSON_JWT),
            Some(body.clone()),
        )
        .await;
        assert!(status.is_client_error(), "{body}: {status}");
    }

    let uri = format!("/agent-permissions/agents/{}/policy", BotId::TEST_A);
    for body in [
        json!({}),
        json!({ "own": false }),
        json!({ "own": true, "followAgentId": BotId::TEST_B.to_string() }),
    ] {
        let (status, json) = call(
            &service,
            Method::PUT,
            &uri,
            Some(PERSON_JWT),
            Some(body.clone()),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
        assert_eq!(json["code"], "invalid", "{body}");
    }
    assert_eq!(service.calls(), Vec::new());
}

#[tokio::test]
async fn choosing_a_policy_passes_the_choice_and_who_made_it() {
    let service = Arc::new(FakeService::default());
    let uri = format!("/agent-permissions/agents/{}/policy", BotId::TEST_A);

    let (status, json) = call(
        &service,
        Method::PUT,
        &uri,
        Some(PERSON_JWT),
        Some(json!({ "followAgentId": BotId::TEST_B.to_string() })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json["followsAgentId"], BotId::TEST_B.to_string());

    let (status, _) = call(
        &service,
        Method::PUT,
        &uri,
        Some(AGENT_JWT),
        Some(json!({ "own": true })),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    assert_eq!(
        service.calls(),
        vec![
            (
                USER_ID.to_owned(),
                SetBy::Person,
                format!("choose {} Follow({:?})", BotId::TEST_A, BotId::TEST_B)
            ),
            (
                USER_ID.to_owned(),
                SetBy::Agent,
                format!("choose {} Own", BotId::TEST_A)
            ),
        ]
    );
}

#[tokio::test]
async fn reads_return_the_contract_shapes() {
    let service = Arc::new(FakeService::default());

    let (status, json) = call(
        &service,
        Method::GET,
        "/agent-permissions/catalog",
        Some(AGENT_JWT),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        json,
        json!({ "kinds": ["read", "write", "send", "delete"], "entities": [] })
    );

    let agent = BotId::TEST_A;
    let (status, json) = call(
        &service,
        Method::GET,
        &format!("/agent-permissions/agents/{agent}"),
        Some(PERSON_JWT),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        json,
        json!({
            "agentId": agent.to_string(),
            "policyId": POLICY.to_string(),
            "entries": [{
                "target": { "kind": "send" },
                "state": "ask",
                "setBy": "person",
                "updatedAt": "2026-12-04T12:00:00Z",
            }],
            "sharedWith": [BotId::TEST_B.to_string()],
            "followsAgentId": BotId::TEST_B.to_string(),
        })
    );
}
