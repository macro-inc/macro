use std::sync::Mutex;

use axum::body::Body;
use axum::http::{Request, header};
use model_user::UserContext;
use rootcause::Report;
use tower::ServiceExt;
use {
    macro_authorization_core::models::InternalIdentityClaims,
    macro_authorization_core::models::MacroAuthorizationError,
};

use super::*;
use crate::wire::FAKE_VENDOR_NOTICE;
use agent_mailbox_core::models::VendorMode;
use agent_mailbox_core::service::MailboxAddress;
use uuid::Uuid;

const AGENT: &str = "macro|ada-1@agents.macro.invalid";
/// A person in the agent's channel.
const VIEWER: &str = "macro|grace@example.com";
/// A person outside it.
const OUTSIDER: &str = "macro|eve@example.com";
const INTERNAL_KEY: &str = "internal-key";

/// How the fake answers a send.
#[derive(Clone, Copy, Default)]
enum SendAnswer {
    #[default]
    Sent,
    Queued,
    QueueFull,
}

/// Records which use case was reached and answers with a canned result.
#[derive(Default)]
struct Recording {
    calls: Mutex<Vec<String>>,
    send_answer: SendAnswer,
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

/// The id of the one message the fake reads: mail with an HTML body.
const HTML_MESSAGE: &str = "m-html";

fn html_message() -> MailMessage {
    MailMessage {
        id: ProviderMessageId(HTML_MESSAGE.to_owned()),
        mailbox: agent_mailbox_core::models::ProviderMailboxId("inbox-1".to_owned()),
        thread_id: None,
        direction: agent_mailbox_core::models::MessageDirection::Inbound,
        from: "digest@example.com".to_owned(),
        to: vec!["ada@example.net".to_owned()],
        cc: vec![],
        subject: "Re: Weekly digest".to_owned(),
        text_body: Some("Spend is up.".to_owned()),
        html_body: Some(
            "<p onclick=\"steal()\">Spend is up.</p><script>steal()</script>\
             <div class=\"gmail_quote\">On Monday, Ada wrote:<blockquote>Add NAT?</blockquote></div>"
                .to_owned(),
        ),
        created_at: None,
        injection_risk: agent_mailbox_core::models::InjectionRisk::None,
        headers: std::collections::BTreeMap::new(),
        attachment_count: 0,
    }
}

fn sent() -> SendOutcome {
    SendOutcome::Sent(agent_mailbox_core::models::SentMessage {
        id: ProviderMessageId("sent-1".to_owned()),
        thread_id: Some("thread-1".to_owned()),
    })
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
    async fn provision(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> Result<MailboxAddress, AgentMailboxError> {
        self.record(format!("provision {agent}"));
        Ok(address())
    }
    async fn setup(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> Result<agent_mailbox_core::models::MailboxSetup, AgentMailboxError> {
        self.record(format!("setup {agent}"));
        Ok(agent_mailbox_core::models::MailboxSetup::Failed {
            reason: agent_mailbox_core::models::ProvisionFailure::MailboxLimit,
            attempts: 2,
            retry_at: "2026-12-02T10:00:00Z".parse().unwrap(),
        })
    }
    async fn wake_arrivals(
        &self,
        agent: &MacroUserIdStr<'_>,
        after: Option<Uuid>,
    ) -> Result<agent_mailbox_core::models::WakeArrivals, AgentMailboxError> {
        self.record(format!("arrivals {agent} {after:?}"));
        Ok(agent_mailbox_core::models::WakeArrivals { arrivals: vec![] })
    }
    async fn indexed_messages(
        &self,
        agent: &MacroUserIdStr<'_>,
        after: Option<&agent_mailbox_core::models::IndexCursor>,
    ) -> Result<agent_mailbox_core::models::IndexPage, AgentMailboxError> {
        self.record(match after {
            None => format!("indexed {agent}"),
            Some(after) => format!("indexed {agent} after {} {}", after.at, after.message_id.0),
        });
        Ok(agent_mailbox_core::models::IndexPage {
            messages: vec![],
            next: None,
        })
    }
    async fn indexed_message(
        &self,
        agent: &MacroUserIdStr<'_>,
        message: &ProviderMessageId,
    ) -> Result<agent_mailbox_core::models::IndexedMessage, AgentMailboxError> {
        self.record(format!("indexed {agent} {}", message.0));
        Err(AgentMailboxError::NotFound)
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
        if message.0 == HTML_MESSAGE {
            return Ok(html_message());
        }
        Err(AgentMailboxError::NotFound)
    }
    async fn existing_address(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> Result<Option<MailboxAddress>, AgentMailboxError> {
        self.record(format!("existing address {agent}"));
        Ok(None)
    }
    async fn existing_messages(
        &self,
        agent: &MacroUserIdStr<'_>,
        _: MessagePage,
    ) -> Result<MessageList, AgentMailboxError> {
        self.record(format!("existing list {agent}"));
        Ok(MessageList {
            messages: vec![],
            next_cursor: None,
        })
    }
    async fn existing_message(
        &self,
        agent: &MacroUserIdStr<'_>,
        message: &ProviderMessageId,
    ) -> Result<OverseenMailMessage, AgentMailboxError> {
        self.record(format!("existing read {agent} {}", message.0));
        if message.0 == HTML_MESSAGE {
            return Ok(OverseenMailMessage::from(html_message()));
        }
        Err(AgentMailboxError::NotFound)
    }
    async fn send(
        &self,
        agent: &MacroUserIdStr<'_>,
        key: Uuid,
        _: OutgoingMessage,
    ) -> Result<SendOutcome, AgentMailboxError> {
        self.record(format!("send {agent} {key}"));
        match self.send_answer {
            SendAnswer::Sent => Ok(sent()),
            SendAnswer::Queued => Ok(SendOutcome::Queued(
                agent_mailbox_core::models::QueuedSend {
                    id: ProviderMessageId(format!("queued-{key}")),
                    send_at: "2026-12-02T11:00:00Z".parse().unwrap(),
                },
            )),
            SendAnswer::QueueFull => Err(AgentMailboxError::QueueFull),
        }
    }
    async fn cancel_queued(
        &self,
        agent: &MacroUserIdStr<'_>,
        queued: &ProviderMessageId,
    ) -> Result<(), AgentMailboxError> {
        self.record(format!("cancel {agent} {}", queued.0));
        match queued.0.as_str() {
            "queued-1" => Ok(()),
            "queued-2" => Err(AgentMailboxError::SendInProgress),
            _ => Err(AgentMailboxError::NotFound),
        }
    }
    async fn expect(
        &self,
        agent: &MacroUserIdStr<'_>,
        from_domain: &str,
        until: DateTime<Utc>,
    ) -> Result<MailExpectation, AgentMailboxError> {
        self.record(format!("expect {agent} {from_domain} {until}"));
        let from_domain = agent_mailbox_core::expectations::ExpectedDomain::parse(from_domain)
            .map_err(|error| AgentMailboxError::Invalid(error.to_string()))?;
        Ok(MailExpectation { from_domain, until })
    }
    async fn send_caps(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> Result<agent_mailbox_core::models::SendCaps, AgentMailboxError> {
        use agent_mailbox_core::models::{CapUse, QueueUse, SendCaps};
        self.record(format!("caps {agent}"));
        Ok(SendCaps {
            hour: CapUse {
                used: 10,
                limit: 10,
                resets_at: Some("2026-12-02T11:00:00Z".parse().unwrap()),
            },
            day: CapUse {
                used: 12,
                limit: 40,
                resets_at: Some("2026-12-03T09:00:00Z".parse().unwrap()),
            },
            queued: QueueUse {
                count: 3,
                limit: 100,
            },
        })
    }
    async fn reply(
        &self,
        agent: &MacroUserIdStr<'_>,
        message: &ProviderMessageId,
        _: Uuid,
        _: ReplyMessage,
    ) -> Result<SendOutcome, AgentMailboxError> {
        self.record(format!("reply {agent} {}", message.0));
        Ok(sent())
    }
}

#[derive(Clone, Default)]
struct FakeAuthorization;

impl MacroAuthorizationService for FakeAuthorization {
    async fn authorize(&self, jwt: &str) -> Result<UserContext, Report<MacroAuthorizationError>> {
        let user_id = match jwt {
            "agent-key" => AGENT,
            "viewer-key" => VIEWER,
            "outsider-key" => OUTSIDER,
            _ => return Err(Report::new(MacroAuthorizationError::InvalidCredentials)),
        };
        Ok(UserContext {
            user_id: user_id.to_owned(),
            fusion_user_id: format!("fusion-{jwt}"),
            organization_id: None,
            permissions: None,
        })
    }

    async fn authorize_identity(
        &self,
        jwt: &str,
    ) -> Result<
        macro_authorization_core::models::ValidatedCredential,
        Report<MacroAuthorizationError>,
    > {
        let context = self.authorize(jwt).await?;
        let mut credential =
            macro_authorization_core::models::ValidatedCredential::session(context);
        credential.origin = macro_authorization_core::models::CredentialOrigin::MacroApiJwt;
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

    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        json_body(response).await,
        serde_json::json!({ "status": "sent", "id": "sent-1", "threadId": "thread-1" })
    );
    assert_eq!(
        service.calls(),
        vec![format!("send {AGENT} {}", Uuid::from_u128(5))]
    );
}

#[tokio::test]
async fn a_send_past_a_cap_answers_202_with_its_queued_id_and_send_time() {
    let service = Arc::new(Recording {
        send_answer: SendAnswer::Queued,
        ..Recording::default()
    });

    let response = agent_router_for(service)
        .oneshot(send_request("agent-key"))
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::ACCEPTED);
    assert_eq!(
        json_body(response).await,
        serde_json::json!({
            "status": "queued",
            "id": format!("queued-{}", Uuid::from_u128(5)),
            "sendAt": "2026-12-02T11:00:00Z",
        })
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
async fn a_full_send_queue_answers_429_send_queue_full() {
    let service = Arc::new(Recording {
        send_answer: SendAnswer::QueueFull,
        ..Recording::default()
    });

    let response = agent_router_for(service)
        .oneshot(send_request("agent-key"))
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(
        json_body(response).await,
        serde_json::json!({
            "code": "send_queue_full",
            "message": "the send queue is full; cancel a queued send or wait for the queue to drain",
        })
    );
}

#[tokio::test]
async fn a_queued_send_is_cancelled_by_its_id_one_being_sent_conflicts_and_one_gone_is_not_found() {
    let service = Arc::new(Recording::default());
    let cancel = |id: &str| {
        Request::delete(format!("/queued/{id}"))
            .header(header::AUTHORIZATION, "Bearer agent-key")
            .body(Body::empty())
            .unwrap()
    };

    let cancelled = agent_router_for(service.clone())
        .oneshot(cancel("queued-1"))
        .await
        .unwrap();
    let sending = agent_router_for(service.clone())
        .oneshot(cancel("queued-2"))
        .await
        .unwrap();
    let gone = agent_router_for(service.clone())
        .oneshot(cancel("sent-1"))
        .await
        .unwrap();
    let malformed = agent_router_for(service.clone())
        .oneshot(cancel("..%2Fother"))
        .await
        .unwrap();

    assert_eq!(cancelled.status(), StatusCode::NO_CONTENT);
    assert_eq!(sending.status(), StatusCode::CONFLICT);
    assert_eq!(
        json_body(sending).await,
        serde_json::json!({
            "code": "send_in_progress",
            "message": "the queued send is being sent now and can no longer be cancelled",
        })
    );
    assert_eq!(gone.status(), StatusCode::NOT_FOUND);
    assert_eq!(malformed.status(), StatusCode::BAD_REQUEST);
    assert_eq!(
        service.calls(),
        vec![
            format!("cancel {AGENT} queued-1"),
            format!("cancel {AGENT} queued-2"),
            format!("cancel {AGENT} sent-1"),
        ]
    );
}

#[tokio::test]
async fn the_caps_route_answers_both_windows_and_the_queue() {
    let service = Arc::new(Recording::default());

    let response = agent_router_for(service.clone())
        .oneshot(
            Request::get("/caps")
                .header(header::AUTHORIZATION, "Bearer agent-key")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        json_body(response).await,
        serde_json::json!({
            "hour": { "used": 10, "limit": 10, "resetsAt": "2026-12-02T11:00:00Z" },
            "day": { "used": 12, "limit": 40, "resetsAt": "2026-12-03T09:00:00Z" },
            "queued": { "count": 3, "limit": 100 },
        })
    );
    assert_eq!(service.calls(), vec![format!("caps {AGENT}")]);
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
                .header(
                    macro_authorization_inbound::INTERNAL_API_KEY_HEADER,
                    INTERNAL_KEY,
                )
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
        format!("/user/{agent}/index"),
        format!("/user/{agent}/index/m-1"),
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

#[tokio::test]
async fn an_agent_without_a_mailbox_reads_as_a_null_address_and_an_empty_page() {
    let service = Arc::new(Recording::default());
    let agent = urlencoding::encode(AGENT).into_owned();
    let get = |path: String| {
        Request::get(path)
            .header(
                macro_authorization_inbound::INTERNAL_API_KEY_HEADER,
                INTERNAL_KEY,
            )
            .body(Body::empty())
            .unwrap()
    };

    let mailbox = internal_router_for(service.clone())
        .oneshot(get(format!("/user/{agent}")))
        .await
        .unwrap();
    let messages = internal_router_for(service.clone())
        .oneshot(get(format!("/user/{agent}/messages?limit=5")))
        .await
        .unwrap();
    let message = internal_router_for(service.clone())
        .oneshot(get(format!("/user/{agent}/messages/m-1")))
        .await
        .unwrap();

    // "No mailbox yet" is a typed answer, so a missing route can't pass for it.
    assert_eq!(mailbox.status(), StatusCode::OK);
    let mailbox = json_body(mailbox).await;
    assert_eq!(mailbox["address"], serde_json::Value::Null);
    assert_eq!(
        mailbox["setup"],
        serde_json::json!({
            "state": "failed",
            "reason": "mailbox_limit",
            "attempts": 2,
            "retryAt": "2026-12-02T10:00:00Z",
        }),
        "a mailbox not made yet says why and when it is tried again"
    );
    assert_eq!(messages.status(), StatusCode::OK);
    assert_eq!(json_body(messages).await["messages"], serde_json::json!([]));
    assert_eq!(message.status(), StatusCode::NOT_FOUND);
    assert_eq!(json_body(message).await["code"], "not_found");
    assert_eq!(
        service.calls(),
        vec![
            format!("existing address {AGENT}"),
            format!("setup {AGENT}"),
            format!("existing list {AGENT}"),
            format!("existing read {AGENT} m-1"),
        ]
    );
}

/// The agent's mailbox, holding one message, `m-1`.
struct OneMessageMailbox;

impl agent_mailbox_core::ports::OwnMail for OneMessageMailbox {
    async fn read_own_message(
        &self,
        agent: &MacroUserIdStr<'_>,
        message: &ProviderMessageId,
    ) -> Result<MailMessage, AgentMailboxError> {
        if agent.as_ref() != AGENT {
            return Err(AgentMailboxError::NotAnAgent);
        }
        if message.0 != "m-1" {
            return Err(AgentMailboxError::NotFound);
        }
        Ok(MailMessage {
            id: message.clone(),
            mailbox: agent_mailbox_core::models::ProviderMailboxId("inbox-ada".to_owned()),
            thread_id: None,
            direction: agent_mailbox_core::models::MessageDirection::Inbound,
            from: "sender@example.com".to_owned(),
            to: vec!["ada@agents.example.com".to_owned()],
            cc: vec![],
            subject: "Quarterly numbers".to_owned(),
            text_body: Some("Hi Ada,\nthe numbers are in.".to_owned()),
            created_at: Some("2026-12-03T09:00:00Z".parse().unwrap()),
            injection_risk: agent_mailbox_core::models::InjectionRisk::None,
            headers: std::collections::BTreeMap::new(),
            attachment_count: 1,
            html_body: None,
        })
    }
}

#[derive(Debug, thiserror::Error)]
#[error("fake storage failed")]
struct FakeStorageError;

/// Snapshots in memory, one per agent, message and channel.
#[derive(Default)]
struct MemorySnapshots(Mutex<Vec<agent_mailbox_core::snapshots::MailSnapshot>>);

impl agent_mailbox_core::ports::MailSnapshotRepository for MemorySnapshots {
    type Err = FakeStorageError;

    async fn store(&self, snapshot: &MailSnapshot) -> Result<StoredSnapshot, FakeStorageError> {
        let mut rows = self.0.lock().unwrap();
        let existing = rows.iter().find(|row| {
            row.agent_user_id == snapshot.agent_user_id
                && row.message_id == snapshot.message_id
                && row.channel_id == snapshot.channel_id
        });
        if let Some(existing) = existing {
            return Ok(StoredSnapshot::Existing(existing.snapshot_id));
        }
        rows.push(snapshot.clone());
        Ok(StoredSnapshot::Created(snapshot.snapshot_id))
    }

    async fn snapshot(&self, id: MailSnapshotId) -> Result<Option<MailSnapshot>, FakeStorageError> {
        let rows = self.0.lock().unwrap();
        Ok(rows.iter().find(|row| row.snapshot_id == id).cloned())
    }
}

/// Channel 7 holds the agent and the viewer, not the outsider.
struct ChannelSeven;

impl agent_mailbox_core::ports::ChannelParticipants for ChannelSeven {
    type Err = FakeStorageError;

    async fn is_participant(
        &self,
        channel: Uuid,
        user: &MacroUserIdStr<'_>,
    ) -> Result<bool, FakeStorageError> {
        Ok(channel == Uuid::from_u128(7) && [AGENT, VIEWER].contains(&user.as_ref()))
    }
}

type Snapshots =
    agent_mailbox_core::snapshots::MailSnapshots<OneMessageMailbox, MemorySnapshots, ChannelSeven>;

fn snapshot_router_for(snapshots: Arc<Snapshots>) -> Router {
    mail_snapshot_router(MailSnapshotRouterState {
        snapshots,
        authorization_state: MacroAuthorizationState::new(Arc::new(FakeAuthorization)),
    })
}

fn snapshot_service() -> Arc<Snapshots> {
    Arc::new(agent_mailbox_core::snapshots::MailSnapshots::new(
        OneMessageMailbox,
        MemorySnapshots::default(),
        ChannelSeven,
    ))
}

fn take_request(bearer: &str, message_id: &str, channel_id: Uuid) -> Request<Body> {
    let body = serde_json::json!({ "messageId": message_id, "channelId": channel_id });
    Request::post("/me/snapshots")
        .header(header::AUTHORIZATION, format!("Bearer {bearer}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body.to_string()))
        .unwrap()
}

fn read_request(bearer: &str, snapshot_id: &str) -> Request<Body> {
    Request::get(format!("/snapshots/{snapshot_id}"))
        .header(header::AUTHORIZATION, format!("Bearer {bearer}"))
        .body(Body::empty())
        .unwrap()
}

#[tokio::test]
async fn the_agent_snapshots_its_mail_once_and_a_channel_member_reads_it() {
    let snapshots = snapshot_service();

    let created = snapshot_router_for(snapshots.clone())
        .oneshot(take_request("agent-key", "m-1", Uuid::from_u128(7)))
        .await
        .unwrap();
    assert_eq!(created.status(), StatusCode::CREATED);
    let snapshot_id = json_body(created).await["snapshotId"]
        .as_str()
        .unwrap()
        .to_owned();

    let again = snapshot_router_for(snapshots.clone())
        .oneshot(take_request("agent-key", "m-1", Uuid::from_u128(7)))
        .await
        .unwrap();
    assert_eq!(again.status(), StatusCode::OK);
    assert_eq!(json_body(again).await["snapshotId"], snapshot_id.as_str());

    let read = snapshot_router_for(snapshots)
        .oneshot(read_request("viewer-key", &snapshot_id))
        .await
        .unwrap();
    assert_eq!(read.status(), StatusCode::OK);
    let mut body = json_body(read).await;
    assert!(body["createdAt"].is_string());
    body["createdAt"] = serde_json::Value::Null;
    assert_eq!(
        body,
        serde_json::json!({
            "snapshotId": snapshot_id,
            "agentUserId": AGENT,
            "channelId": Uuid::from_u128(7),
            "messageId": "m-1",
            "subject": "Quarterly numbers",
            "from": "sender@example.com",
            "to": ["ada@agents.example.com"],
            "date": "2026-12-03T09:00:00Z",
            "excerpt": "Hi Ada, the numbers are in.",
            "attachmentCount": 1,
            "createdAt": null,
        })
    );
}

#[tokio::test]
async fn a_viewer_outside_the_channel_gets_404_not_403() {
    let snapshots = snapshot_service();
    let created = snapshot_router_for(snapshots.clone())
        .oneshot(take_request("agent-key", "m-1", Uuid::from_u128(7)))
        .await
        .unwrap();
    let snapshot_id = json_body(created).await["snapshotId"]
        .as_str()
        .unwrap()
        .to_owned();

    let outsider = snapshot_router_for(snapshots.clone())
        .oneshot(read_request("outsider-key", &snapshot_id))
        .await
        .unwrap();
    let missing = snapshot_router_for(snapshots.clone())
        .oneshot(read_request("viewer-key", &Uuid::from_u128(99).to_string()))
        .await
        .unwrap();
    let anonymous = snapshot_router_for(snapshots)
        .oneshot(read_request("no-such-key", &snapshot_id))
        .await
        .unwrap();

    assert_eq!(outsider.status(), StatusCode::NOT_FOUND);
    assert_eq!(
        json_body(outsider).await,
        json_body(missing).await,
        "an outsider can't tell a snapshot it may not see from one that doesn't exist"
    );
    assert_eq!(anonymous.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn a_snapshot_is_refused_for_another_mailboxs_message_or_a_channel_the_agent_is_not_in() {
    let snapshots = snapshot_service();

    let foreign = snapshot_router_for(snapshots.clone())
        .oneshot(take_request("agent-key", "m-2", Uuid::from_u128(7)))
        .await
        .unwrap();
    let elsewhere = snapshot_router_for(snapshots.clone())
        .oneshot(take_request("agent-key", "m-1", Uuid::from_u128(8)))
        .await
        .unwrap();
    let malformed = snapshot_router_for(snapshots.clone())
        .oneshot(take_request("agent-key", "../m-1", Uuid::from_u128(7)))
        .await
        .unwrap();
    let person = snapshot_router_for(snapshots)
        .oneshot(take_request("viewer-key", "m-1", Uuid::from_u128(7)))
        .await
        .unwrap();

    assert_eq!(foreign.status(), StatusCode::NOT_FOUND);
    assert_eq!(elsewhere.status(), StatusCode::FORBIDDEN);
    assert_eq!(json_body(elsewhere).await["code"], "not_in_channel");
    assert_eq!(malformed.status(), StatusCode::BAD_REQUEST);
    assert_eq!(person.status(), StatusCode::FORBIDDEN);
    assert_eq!(json_body(person).await["code"], "not_an_agent");
}

/// The agent reads its mail as text, so its context never grows by a
/// message's markup; only its team admins' read carries the HTML, sanitized,
/// with the quoted thread cut from a copy.
#[tokio::test]
async fn only_the_team_admins_read_carries_html() {
    let service = Arc::new(Recording::default());
    let agent = urlencoding::encode(AGENT).into_owned();

    let as_agent = agent_router_for(service.clone())
        .oneshot(
            Request::get(format!("/messages/{HTML_MESSAGE}"))
                .header(header::AUTHORIZATION, "Bearer agent-key")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let as_admins = internal_router_for(service.clone())
        .oneshot(
            Request::get(format!("/user/{agent}/messages/{HTML_MESSAGE}"))
                .header(
                    macro_authorization_inbound::INTERNAL_API_KEY_HEADER,
                    INTERNAL_KEY,
                )
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(as_agent.status(), StatusCode::OK);
    let as_agent = json_body(as_agent).await;
    assert_eq!(as_agent["textBody"], "Spend is up.");
    assert_eq!(as_agent.get("htmlBody"), None);
    assert_eq!(as_agent.get("replylessHtmlBody"), None);

    assert_eq!(as_admins.status(), StatusCode::OK);
    let as_admins = json_body(as_admins).await;
    assert_eq!(as_admins["textBody"], "Spend is up.");
    let html = as_admins["htmlBody"].as_str().unwrap();
    assert!(html.contains("Spend is up."), "{html}");
    assert!(html.contains("Add NAT?"), "{html}");
    assert!(!html.contains("script"), "{html}");
    assert!(!html.contains("onclick"), "{html}");
    let replyless = as_admins["replylessHtmlBody"].as_str().unwrap();
    assert!(replyless.contains("Spend is up."), "{replyless}");
    assert!(!replyless.contains("Add NAT?"), "{replyless}");
}

/// The index views page by the last message's time and id, both or neither,
/// and an unknown message is a typed not found.
#[tokio::test]
async fn the_index_pages_after_a_message_and_reads_one() {
    let service = Arc::new(Recording::default());
    let agent = urlencoding::encode(AGENT).into_owned();
    let get = |path: String| {
        Request::get(path)
            .header(
                macro_authorization_inbound::INTERNAL_API_KEY_HEADER,
                INTERNAL_KEY,
            )
            .body(Body::empty())
            .unwrap()
    };

    let first = internal_router_for(service.clone())
        .oneshot(get(format!("/user/{agent}/index")))
        .await
        .unwrap();
    let next = internal_router_for(service.clone())
        .oneshot(get(format!(
            "/user/{agent}/index?afterAt=2026-12-02T10:00:00Z&afterId=m-9"
        )))
        .await
        .unwrap();
    let half = internal_router_for(service.clone())
        .oneshot(get(format!("/user/{agent}/index?afterId=m-9")))
        .await
        .unwrap();
    let one = internal_router_for(service.clone())
        .oneshot(get(format!("/user/{agent}/index/m-1")))
        .await
        .unwrap();

    assert_eq!(first.status(), StatusCode::OK);
    assert_eq!(
        json_body(first).await,
        serde_json::json!({ "messages": [], "next": null })
    );
    assert_eq!(next.status(), StatusCode::OK);
    assert_eq!(half.status(), StatusCode::BAD_REQUEST);
    assert_eq!(one.status(), StatusCode::NOT_FOUND);
    assert_eq!(json_body(one).await["code"], "not_found");
    assert_eq!(
        service.calls(),
        vec![
            format!("indexed {AGENT}"),
            format!("indexed {AGENT} after 2026-12-02 10:00:00 UTC m-9"),
            format!("indexed {AGENT} m-1"),
        ]
    );
}

#[tokio::test]
async fn an_expectation_reaches_the_service_from_camel_case_and_answers_the_one_recorded() {
    let service = Arc::new(Recording::default());
    let expect = |domain: &str| {
        let body = serde_json::json!({
            "fromDomain": domain,
            "until": "2026-12-04T17:00:00Z",
        });
        Request::post("/expectations")
            .header(header::AUTHORIZATION, "Bearer agent-key")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string()))
            .unwrap()
    };

    let expected = agent_router_for(service.clone())
        .oneshot(expect("www.Example.com"))
        .await
        .unwrap();
    let refused = agent_router_for(service.clone())
        .oneshot(expect("localhost"))
        .await
        .unwrap();

    assert_eq!(expected.status(), StatusCode::OK);
    assert_eq!(
        json_body(expected).await,
        serde_json::json!({ "fromDomain": "example.com", "until": "2026-12-04T17:00:00Z" })
    );
    assert_eq!(refused.status(), StatusCode::BAD_REQUEST);
    assert_eq!(json_body(refused).await["code"], "invalid");
    assert_eq!(
        service.calls(),
        vec![
            format!("expect {AGENT} www.Example.com 2026-12-04 17:00:00 UTC"),
            format!("expect {AGENT} localhost 2026-12-04 17:00:00 UTC"),
        ]
    );
}
