use std::sync::Mutex;

use axum::body::Body;
use axum::http::Request;
use macro_authorization::{InternalIdentityClaims, MacroAuthorizationError};
use model_user::UserContext;
use rootcause::Report;
use tower::ServiceExt;

use super::*;
use crate::domain::models::{
    IndexCursor, IndexPage, IndexRefresh, InjectionRisk, MessageDirection, VendorMode,
};
use crate::domain::service::MailboxAddress;
use crate::wire::{FAKE_VENDOR_NOTICE, index_cursor_token};
use uuid::Uuid;

const AGENT: &str = "macro|ada-1@agents.macro.invalid";
const INTERNAL_KEY: &str = "internal-key";

/// Records which use case was reached and answers with a canned result.
#[derive(Default)]
struct Recording {
    calls: Mutex<Vec<String>>,
    send_limit: bool,
    /// The index can't be read.
    index_down: bool,
    /// Told once a background refresh ran.
    refreshed: tokio::sync::Notify,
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

fn indexed() -> IndexedMessage {
    IndexedMessage {
        message_id: ProviderMessageId("m-1".to_owned()),
        thread_id: None,
        direction: MessageDirection::Inbound,
        from: "grace@example.com".to_owned(),
        to: vec!["ada@example.net".to_owned()],
        cc: vec![],
        subject: "Lunch?".to_owned(),
        preview: "Hello Ada".to_owned(),
        text_body: None,
        at: "2026-12-02T09:30:00.123456Z".parse().unwrap(),
        injection_risk: InjectionRisk::None,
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
    /// Empty without a cursor; after one, a page of `indexed()` with the
    /// cursor of its message.
    async fn indexed_messages(
        &self,
        agent: &MacroUserIdStr<'_>,
        after: Option<&IndexCursor>,
    ) -> Result<IndexPage, AgentMailboxError> {
        let after = after.map(index_cursor_token);
        self.record(format!("indexed list {agent} {after:?}"));
        if self.index_down {
            return Err(AgentMailboxError::Internal(rootcause::report!(
                "index down"
            )));
        }
        Ok(match after {
            None => IndexPage {
                messages: vec![],
                next: None,
            },
            Some(_) => IndexPage {
                messages: vec![indexed()],
                next: Some(IndexCursor {
                    at: indexed().at,
                    message_id: indexed().message_id,
                }),
            },
        })
    }
    async fn indexed_message(
        &self,
        agent: &MacroUserIdStr<'_>,
        message: &ProviderMessageId,
    ) -> Result<IndexedMessage, AgentMailboxError> {
        self.record(format!("indexed read {agent} {}", message.0));
        if message.0 == "m-1" {
            return Ok(IndexedMessage {
                text_body: Some("Hello Ada".to_owned()),
                ..indexed()
            });
        }
        Err(AgentMailboxError::NotFound)
    }
    async fn refresh_index(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> Result<IndexRefresh, AgentMailboxError> {
        self.record(format!("refresh {agent}"));
        self.refreshed.notify_one();
        Err(AgentMailboxError::Unavailable)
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
    async fn existing_address(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> Result<Option<MailboxAddress>, AgentMailboxError> {
        self.record(format!("existing address {agent}"));
        Ok(None)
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

/// The read-only views are keyed by any agent's user id, so only an internal
/// caller (team_agents, after its admin check) reaches them; an agent's own
/// key never does.
#[tokio::test]
async fn the_read_only_views_admit_only_internal_callers() {
    let agent = urlencoding::encode(AGENT).into_owned();
    for path in [
        format!("/user/{agent}"),
        format!("/user/{agent}/messages"),
        format!("/user/{agent}/messages/m-1"),
    ] {
        let service = Arc::new(Recording::default());

        let as_agent = internal_router_for(service.clone())
            .oneshot(
                Request::get(&path)
                    .header(header::AUTHORIZATION, "Bearer agent-key")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert!(as_agent.status().is_client_error(), "{path}");
        assert!(service.calls().is_empty(), "{path}");
    }
}

fn internal_get(path: String) -> Request<Body> {
    Request::get(path)
        .header(macro_authorization::INTERNAL_API_KEY_HEADER, INTERNAL_KEY)
        .body(Body::empty())
        .unwrap()
}

/// An empty index is an empty page, not an error, and listing it starts a
/// refresh in the background, whose failure never reaches the read.
#[tokio::test]
async fn an_agent_without_mail_reads_as_a_null_address_and_an_empty_page_and_a_refresh_starts() {
    let service = Arc::new(Recording::default());
    let agent = urlencoding::encode(AGENT).into_owned();

    let mailbox = internal_router_for(service.clone())
        .oneshot(internal_get(format!("/user/{agent}")))
        .await
        .unwrap();
    let messages = internal_router_for(service.clone())
        .oneshot(internal_get(format!("/user/{agent}/messages?limit=5")))
        .await
        .unwrap();
    service.refreshed.notified().await;
    let message = internal_router_for(service.clone())
        .oneshot(internal_get(format!("/user/{agent}/messages/m-2")))
        .await
        .unwrap();

    // "No mailbox yet" is a typed answer, so a missing route can't pass for it.
    assert_eq!(mailbox.status(), StatusCode::OK);
    assert_eq!(json_body(mailbox).await["address"], serde_json::Value::Null);
    assert_eq!(messages.status(), StatusCode::OK);
    assert_eq!(
        json_body(messages).await,
        serde_json::json!({"messages": [], "nextCursor": null})
    );
    assert_eq!(message.status(), StatusCode::NOT_FOUND);
    assert_eq!(json_body(message).await["code"], "not_found");
    assert_eq!(
        service.calls(),
        vec![
            format!("existing address {AGENT}"),
            format!("indexed list {AGENT} None"),
            format!("refresh {AGENT}"),
            format!("indexed read {AGENT} m-2"),
        ]
    );
}

/// The cursor goes out opaque and comes back as the same keyset position.
#[tokio::test]
async fn a_page_of_the_index_hands_back_its_cursor_and_a_message_its_body() {
    let service = Arc::new(Recording::default());
    let agent = urlencoding::encode(AGENT).into_owned();
    let cursor = index_cursor_token(&IndexCursor {
        at: indexed().at,
        message_id: indexed().message_id,
    });

    let page = internal_router_for(service.clone())
        .oneshot(internal_get(format!(
            "/user/{agent}/messages?cursor={}",
            urlencoding::encode(&cursor)
        )))
        .await
        .unwrap();
    let message = internal_router_for(service.clone())
        .oneshot(internal_get(format!("/user/{agent}/messages/m-1")))
        .await
        .unwrap();

    assert_eq!(page.status(), StatusCode::OK);
    let page = json_body(page).await;
    assert_eq!(page["nextCursor"], cursor);
    assert_eq!(page["messages"][0]["messageId"], "m-1");
    assert_eq!(page["messages"][0]["preview"], "Hello Ada");
    assert_eq!(page["messages"][0]["textBody"], serde_json::Value::Null);
    assert_eq!(message.status(), StatusCode::OK);
    let message = json_body(message).await;
    assert_eq!(message["textBody"], "Hello Ada");
    assert_eq!(message["direction"], "inbound");
    assert!(
        service
            .calls()
            .contains(&format!("indexed list {AGENT} Some({cursor:?})"))
    );
}

/// A cursor the index never made is refused before the index is read; an
/// index that can't be read fails the request and starts no refresh.
#[tokio::test]
async fn a_bad_cursor_is_refused_and_an_unreadable_index_fails_the_read() {
    let agent = urlencoding::encode(AGENT).into_owned();
    let service = Arc::new(Recording::default());
    let bad_cursor = internal_router_for(service.clone())
        .oneshot(internal_get(format!("/user/{agent}/messages?cursor=next")))
        .await
        .unwrap();
    assert_eq!(bad_cursor.status(), StatusCode::BAD_REQUEST);
    assert_eq!(json_body(bad_cursor).await["code"], "invalid");
    assert!(service.calls().is_empty());

    let down = Arc::new(Recording {
        index_down: true,
        ..Recording::default()
    });
    let failed = internal_router_for(down.clone())
        .oneshot(internal_get(format!("/user/{agent}/messages")))
        .await
        .unwrap();
    assert_eq!(failed.status(), StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(down.calls(), vec![format!("indexed list {AGENT} None")]);
}
