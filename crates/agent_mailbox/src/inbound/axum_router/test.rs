use std::sync::Mutex;

use axum::body::Body;
use axum::http::Request;
use macro_authorization::{InternalIdentityClaims, MacroAuthorizationError};
use model_user::UserContext;
use rootcause::Report;
use tower::ServiceExt;

use super::*;
use crate::domain::models::VendorMode;
use crate::domain::service::MailboxAddress;
use crate::wire::FAKE_VENDOR_NOTICE;
use uuid::Uuid;

const AGENT: &str = "macro|ada-1@agents.macro.invalid";
const INTERNAL_KEY: &str = "internal-key";

/// Records which use case was reached and answers with a canned result.
#[derive(Default)]
struct Recording {
    calls: Mutex<Vec<String>>,
    send_limit: bool,
}

impl Recording {
    fn record(&self, call: String) {
        self.calls.lock().unwrap().push(call);
    }

    fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }
}

fn address() -> MailboxAddress {
    MailboxAddress {
        address: "ada@example.net".to_owned(),
        vendor_mode: VendorMode::Fake,
    }
}

fn sent() -> SentMessage {
    SentMessage {
        id: ProviderMessageId("sent-1".to_owned()),
        thread_id: None,
    }
}

impl AgentMailboxUseCases for Recording {
    async fn address(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> Result<MailboxAddress, AgentMailboxError> {
        self.record(format!("address {agent}"));
        Ok(address())
    }
    async fn release(&self, agent: &MacroUserIdStr<'_>) -> Result<(), AgentMailboxError> {
        self.record(format!("release {agent}"));
        Ok(())
    }
    async fn wake_arrivals(
        &self,
        agent: &MacroUserIdStr<'_>,
        after: Option<Uuid>,
    ) -> Result<crate::domain::models::WakeArrivals, AgentMailboxError> {
        self.record(format!("arrivals {agent} {after:?}"));
        Ok(crate::domain::models::WakeArrivals { arrivals: vec![] })
    }
    async fn indexed_messages(
        &self,
        agent: &MacroUserIdStr<'_>,
        _: Option<&crate::domain::models::IndexCursor>,
    ) -> Result<crate::domain::models::IndexPage, AgentMailboxError> {
        self.record(format!("indexed {agent}"));
        Ok(crate::domain::models::IndexPage {
            messages: vec![],
            next: None,
        })
    }
    async fn indexed_message(
        &self,
        agent: &MacroUserIdStr<'_>,
        message: &ProviderMessageId,
    ) -> Result<crate::domain::models::IndexedMessage, AgentMailboxError> {
        self.record(format!("indexed {agent} {}", message.0));
        Err(AgentMailboxError::NotFound)
    }
    async fn backfill(
        &self,
        agent: &MacroUserIdStr<'_>,
        messages: &[MailMessage],
    ) -> Result<(), AgentMailboxError> {
        self.record(format!("backfill {agent} {}", messages.len()));
        Ok(())
    }
    async fn list_messages(
        &self,
        agent: &MacroUserIdStr<'_>,
        _: MessagePage,
    ) -> Result<MessageList, AgentMailboxError> {
        self.record(format!("list {agent}"));
        Ok(MessageList {
            messages: vec![],
            next_cursor: None,
        })
    }
    async fn read_message(
        &self,
        agent: &MacroUserIdStr<'_>,
        message: &ProviderMessageId,
    ) -> Result<MailMessage, AgentMailboxError> {
        self.record(format!("read {agent} {}", message.0));
        Err(AgentMailboxError::NotFound)
    }
    async fn send(
        &self,
        agent: &MacroUserIdStr<'_>,
        key: Uuid,
        _: OutgoingMessage,
    ) -> Result<SentMessage, AgentMailboxError> {
        self.record(format!("send {agent} {key}"));
        if self.send_limit {
            return Err(AgentMailboxError::SendLimit {
                retry_at: Utc::now() + chrono::Duration::minutes(10),
            });
        }
        Ok(sent())
    }
    async fn reply(
        &self,
        agent: &MacroUserIdStr<'_>,
        message: &ProviderMessageId,
        _: Uuid,
        _: ReplyMessage,
    ) -> Result<SentMessage, AgentMailboxError> {
        self.record(format!("reply {agent} {}", message.0));
        Ok(sent())
    }
}

#[derive(Clone, Default)]
struct FakeAuthorization;

impl MacroAuthorizationService for FakeAuthorization {
    async fn authorize(&self, jwt: &str) -> Result<UserContext, Report<MacroAuthorizationError>> {
        if jwt == "agent-key" {
            return Ok(UserContext {
                user_id: AGENT.to_owned(),
                fusion_user_id: "fusion-agent".to_owned(),
                organization_id: None,
                permissions: None,
            });
        }
        Err(Report::new(MacroAuthorizationError::InvalidCredentials))
    }

    async fn authorize_identity(
        &self,
        jwt: &str,
    ) -> Result<macro_authorization::ValidatedCredential, Report<MacroAuthorizationError>> {
        let context = self.authorize(jwt).await?;
        let mut credential = macro_authorization::ValidatedCredential::session(context);
        credential.origin = macro_authorization::CredentialOrigin::MacroApiJwt;
        Ok(credential)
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

fn state(service: Arc<Recording>) -> AgentMailboxRouterState<Recording, FakeAuthorization> {
    AgentMailboxRouterState {
        service,
        authorization_state: MacroAuthorizationState::new(Arc::new(FakeAuthorization)),
    }
}

fn agent_router_for(service: Arc<Recording>) -> Router {
    agent_mailbox_router(state(service))
}

fn internal_router_for(service: Arc<Recording>) -> Router {
    internal_agent_mailbox_router(state(service))
}

fn send_request(bearer: &str) -> Request<Body> {
    let body = serde_json::json!({
        "idempotencyKey": Uuid::from_u128(5),
        "to": ["person@example.com"],
        "subject": "Hi",
        "textBody": "Hello",
    });
    Request::post("/messages")
        .header(header::AUTHORIZATION, format!("Bearer {bearer}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body.to_string()))
        .unwrap()
}

async fn json_body(response: Response) -> serde_json::Value {
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

#[tokio::test]
async fn the_agent_sees_its_own_mailbox_labelled_as_a_fake_vendor() {
    let service = Arc::new(Recording::default());

    let response = agent_router_for(service.clone())
        .oneshot(
            Request::get("/")
                .header(header::AUTHORIZATION, "Bearer agent-key")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    let body = json_body(response).await;
    assert_eq!(body["address"], "ada@example.net");
    assert_eq!(body["vendorMode"], "fake");
    assert_eq!(body["notice"], FAKE_VENDOR_NOTICE);
    assert_eq!(service.calls(), vec![format!("address {AGENT}")]);
}

#[tokio::test]
async fn a_send_reaches_the_service_with_its_key() {
    let service = Arc::new(Recording::default());

    let response = agent_router_for(service.clone())
        .oneshot(send_request("agent-key"))
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::CREATED);
    assert_eq!(
        service.calls(),
        vec![format!("send {AGENT} {}", Uuid::from_u128(5))]
    );
}

#[tokio::test]
async fn a_malformed_message_id_never_reaches_the_service() {
    let service = Arc::new(Recording::default());

    let response = agent_router_for(service.clone())
        .oneshot(
            Request::get("/messages/..%2Fother")
                .header(header::AUTHORIZATION, "Bearer agent-key")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    assert!(service.calls().is_empty());
}

#[tokio::test]
async fn a_full_send_cap_answers_429_with_retry_after() {
    let service = Arc::new(Recording {
        send_limit: true,
        ..Recording::default()
    });

    let response = agent_router_for(service)
        .oneshot(send_request("agent-key"))
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
    assert!(response.headers().contains_key(header::RETRY_AFTER));
    let body = json_body(response).await;
    assert_eq!(body["code"], "send_limit");
    assert!(body["retryAt"].is_string());
}

#[tokio::test]
async fn a_message_outside_the_mailbox_is_not_found() {
    let service = Arc::new(Recording::default());

    let response = agent_router_for(service.clone())
        .oneshot(
            Request::get("/messages/m-other")
                .header(header::AUTHORIZATION, "Bearer agent-key")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    assert_eq!(service.calls(), vec![format!("read {AGENT} m-other")]);
}

#[tokio::test]
async fn release_admits_only_internal_callers() {
    let service = Arc::new(Recording::default());
    let path = format!("/user/{}", urlencoding::encode(AGENT));

    let as_agent = internal_router_for(service.clone())
        .oneshot(
            Request::delete(&path)
                .header(header::AUTHORIZATION, "Bearer agent-key")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let as_internal = internal_router_for(service.clone())
        .oneshot(
            Request::delete(&path)
                .header(macro_authorization::INTERNAL_API_KEY_HEADER, INTERNAL_KEY)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert!(as_agent.status().is_client_error());
    assert_eq!(as_internal.status(), StatusCode::NO_CONTENT);
    assert_eq!(service.calls(), vec![format!("release {AGENT}")]);
}
