use std::sync::Mutex;

use agent_fold::domain::log::AgentSessionId;
use axum::body::Body;
use axum::http::{Method, Request, header};
use chrono::{TimeZone, Utc};
use http_body_util::BodyExt;
use macro_authorization::{
    CredentialOrigin, InternalIdentityClaims, MacroAuthorizationError, ValidatedCredential,
};
use macro_user_id::user_id::MacroUserIdStr;
use model_user::UserContext;
use rootcause::Report;
use serde_json::{Value, json};
use tower::ServiceExt;

use super::*;
use crate::domain::model::{
    EntryChanges, EntrySet, Kind, PermissionState, PolicyEntry, Resolution, ResolveScope,
};

const USER_ID: &str = "macro|router@macro.com";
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

fn app(service: Arc<FakeService>) -> Router {
    router(AgentPermissionsRouterState::new(
        service,
        MacroAuthorizationState::new(Arc::new(FakeAuthorizationService)),
    ))
}

async fn call(
    service: &Arc<FakeService>,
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
    let response = app(Arc::clone(service))
        .oneshot(request.body(body).unwrap())
        .await
        .unwrap();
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

#[tokio::test]
async fn every_route_needs_a_signed_in_caller() {
    let service = Arc::new(FakeService::default());
    let agent = BotId::TEST_A;
    for (method, uri, body) in [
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
    ] {
        let (status, _) = call(&service, method.clone(), &uri, None, body.clone()).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{method} {uri}");
        let (status, _) = call(&service, method.clone(), &uri, Some("forged"), body).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{method} {uri}");
    }
    assert_eq!(service.calls(), Vec::new());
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
