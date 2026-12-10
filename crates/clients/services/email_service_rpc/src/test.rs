//! The SDK client against the real server stack (`macro_rpc`'s server) over
//! an in-memory connection, backed by a fake email service: every call
//! answers over the wire what the fake answers directly, errors keep their
//! code, a request the client never sends is refused, and a caller the
//! policy does not list never reaches the service.

use std::sync::{Arc, Mutex};

use hyper_util::rt::TokioIo;
use macro_rpc::error::RpcError;
use macro_rpc::server::{PeerIdentity, ServerBuilder, ServerSettings};
use pretty_assertions::assert_eq;
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;
use uuid::Uuid;

use crate::api::{
    ContactInfo, DraftAheadOutcome, ExistingMailbox, InboxWindow, IndexCursor, IndexPage,
    IndexedMessage, InjectionRisk, MacroUserIdStr, MailCommand, MailMessage, MailOutcome,
    MailboxSetup, MessageDirection, MessageList, MessagePage, OverseenMessage, RecentInboxMessage,
    RecentInboxMessagesResponse, RecentMailFolder, RecentRead, UnreadableMailbox,
    UnreadableMailboxReason,
};
use crate::client::EmailRpcClient;
use crate::errors::{ErrorCode, ErrorResponse};
use crate::service::{AgentMailboxes, DraftReplies, MailAdmin, RecentMail};

const AGENT: &str = "macro|ada-1@agents.macro.invalid";
const OWNER: &str = "macro|ada@example.com";
const THREAD: &str = "0195f1a2-0000-7000-8000-000000000001";
const DRAFT: &str = "0195f1a2-0000-7000-8000-000000000002";

const AUTH: &str = "spiffe://macro.com/local/authentication-service";
const HARNESS: &str = "spiffe://macro.com/local/agent-harness-service";
const EMAIL: &str = "spiffe://macro.com/local/email-service";

fn user(id: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from(id.to_owned()).unwrap()
}

fn at(value: &str) -> chrono::DateTime<chrono::Utc> {
    value.parse().unwrap()
}

fn recent() -> RecentInboxMessagesResponse {
    RecentInboxMessagesResponse {
        messages: vec![RecentInboxMessage {
            inbox: "ada@example.com".to_owned(),
            from: Some(ContactInfo {
                email: "bob@example.com".to_owned(),
                name: Some("Bob".to_owned()),
                photo_url: None,
            }),
            to: vec!["ada@example.com".to_owned()],
            cc: vec![],
            subject: Some("Lunch".to_owned()),
            snippet: Some("Are you free".to_owned()),
            received_at: Some(at("2026-12-01T10:00:00Z")),
            labels: vec!["INBOX".to_owned()],
            body: None,
        }],
        unreadable_mailboxes: vec![UnreadableMailbox {
            link_id: THREAD.parse().unwrap(),
            reason: UnreadableMailboxReason::ProviderError,
        }],
    }
}

fn message() -> MailMessage {
    MailMessage {
        id: "msg-1".to_owned(),
        thread_id: None,
        direction: MessageDirection::Inbound,
        from: "bob@example.com".to_owned(),
        to: vec![],
        cc: vec![],
        subject: "Hi".to_owned(),
        text_body: Some("Hello".to_owned()),
        created_at: None,
        injection_risk: InjectionRisk::High,
    }
}

fn indexed() -> IndexedMessage {
    IndexedMessage {
        message_id: "msg-1".to_owned(),
        thread_id: None,
        direction: MessageDirection::Inbound,
        from: "bob@example.com".to_owned(),
        to: vec![],
        cc: vec![],
        subject: "Hi".to_owned(),
        preview: "Hello".to_owned(),
        text_body: Some("Hello".to_owned()),
        at: at("2026-12-01T10:00:00Z"),
        injection_risk: InjectionRisk::None,
        send_state: None,
        send_at: None,
    }
}

/// What the fake was asked, in order.
#[derive(Default)]
struct FakeEmail {
    calls: Mutex<Vec<String>>,
}

impl FakeEmail {
    fn record(&self, call: String) {
        self.calls.lock().unwrap().push(call);
    }

    fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }
}

impl RecentMail for FakeEmail {
    type Error = ErrorResponse;

    async fn recent_messages(
        &self,
        user: MacroUserIdStr<'static>,
        read: RecentRead,
    ) -> Result<RecentInboxMessagesResponse, ErrorResponse> {
        self.record(format!("recent {} {read:?}", user.as_ref()));
        Ok(recent())
    }
}

impl AgentMailboxes for FakeEmail {
    type Error = ErrorResponse;

    async fn mailbox(
        &self,
        agent: MacroUserIdStr<'static>,
    ) -> Result<ExistingMailbox, ErrorResponse> {
        self.record(format!("mailbox {}", agent.as_ref()));
        Ok(ExistingMailbox {
            address: None,
            notice: None,
            setup: MailboxSetup::Pending,
        })
    }

    async fn messages(
        &self,
        agent: MacroUserIdStr<'static>,
        page: MessagePage,
    ) -> Result<MessageList, ErrorResponse> {
        self.record(format!("messages {} {page:?}", agent.as_ref()));
        if page.cursor.as_deref() == Some("bad") {
            return Err(ErrorResponse::new(ErrorCode::InvalidRequest, "bad cursor"));
        }
        Ok(MessageList {
            messages: vec![message()],
            next_cursor: None,
        })
    }

    async fn message(
        &self,
        agent: MacroUserIdStr<'static>,
        message_id: String,
    ) -> Result<OverseenMessage, ErrorResponse> {
        self.record(format!("message {} {message_id}", agent.as_ref()));
        if message_id == "gone" {
            return Err(ErrorResponse::new(ErrorCode::NotFound, "not found"));
        }
        Ok(OverseenMessage {
            message: message(),
            html_body: Some("<p>Hello</p>".to_owned()),
            replyless_html_body: Some("<p>Hello</p>".to_owned()),
        })
    }

    async fn indexed_messages(
        &self,
        agent: MacroUserIdStr<'static>,
        after: Option<IndexCursor>,
    ) -> Result<IndexPage, ErrorResponse> {
        self.record(format!("index {} {after:?}", agent.as_ref()));
        Ok(IndexPage {
            messages: vec![indexed()],
            next: None,
        })
    }

    async fn indexed_message(
        &self,
        agent: MacroUserIdStr<'static>,
        message_id: String,
    ) -> Result<IndexedMessage, ErrorResponse> {
        self.record(format!("indexed {} {message_id}", agent.as_ref()));
        Ok(indexed())
    }

    async fn provision(&self, agent: MacroUserIdStr<'static>) -> Result<(), ErrorResponse> {
        self.record(format!("provision {}", agent.as_ref()));
        Ok(())
    }

    async fn release(&self, agent: MacroUserIdStr<'static>) -> Result<(), ErrorResponse> {
        self.record(format!("release {}", agent.as_ref()));
        Ok(())
    }
}

impl MailAdmin for FakeEmail {
    type Error = ErrorResponse;

    async fn run(&self, command: MailCommand) -> Result<MailOutcome, ErrorResponse> {
        self.record(format!("run {command:?}"));
        match command {
            MailCommand::List => Ok(MailOutcome::Mailboxes {
                environment: "local".to_owned(),
                mailboxes: vec![],
            }),
            MailCommand::Release { .. } => Err(ErrorResponse::new(
                ErrorCode::Refused,
                "the agent is still seated",
            )),
            MailCommand::DeleteOrphan { mailbox, .. } => Ok(MailOutcome::Deleted { mailbox }),
        }
    }
}

impl DraftReplies for FakeEmail {
    type Error = ErrorResponse;

    async fn draft_ahead(
        &self,
        owner: MacroUserIdStr<'static>,
        thread_id: Uuid,
    ) -> Result<DraftAheadOutcome, ErrorResponse> {
        self.record(format!("draft {} {thread_id}", owner.as_ref()));
        Ok(DraftAheadOutcome::Created {
            draft_id: DRAFT.parse().unwrap(),
        })
    }
}

/// A client of `email` over an in-memory connection whose certificate named
/// `identity` (none: a connection that established no caller), and the raw
/// channel for calls the SDK never makes.
async fn connect(
    email: Arc<FakeEmail>,
    identity: Option<&str>,
) -> (EmailRpcClient, tonic::transport::Channel) {
    let server = crate::server::add_services(
        ServerBuilder::new(ServerSettings::default()),
        Arc::clone(&email),
        Arc::clone(&email),
        Arc::clone(&email),
        email,
    )
    .build()
    .await
    .unwrap();
    let (client_io, server_io) = tokio::io::duplex(1024 * 1024);
    let peer = identity.map(PeerIdentity::new);
    tokio::spawn(async move {
        server
            .serve_connection_from(
                server_io,
                peer,
                TaskTracker::new(),
                CancellationToken::new(),
            )
            .await
    });

    let mut client_io = Some(client_io);
    let channel = tonic::transport::Endpoint::from_static("http://in-process")
        .connect_with_connector(tower::service_fn(move |_| {
            let io = client_io.take();
            async move {
                io.map(TokioIo::new)
                    .ok_or(std::io::Error::other("one connection"))
            }
        }))
        .await
        .unwrap();
    (EmailRpcClient::over_channel(channel.clone()), channel)
}

fn code<Value: std::fmt::Debug>(result: Result<Value, crate::EmailRpcError>) -> Option<ErrorCode> {
    result.unwrap_err().code()
}

#[tokio::test]
async fn recent_mail_answers_over_the_wire_what_the_service_answers() {
    let email = Arc::new(FakeEmail::default());
    let (harness, _) = connect(Arc::clone(&email), Some(HARNESS)).await;
    let read = RecentRead::Window(InboxWindow {
        folder: RecentMailFolder::Sent,
        days: 7,
        limit: 200,
        texts: 20,
        snippet_chars: 300,
    });

    let answer = harness.recent_messages(user(OWNER), read).await.unwrap();

    // `RecentInboxMessage` has no `PartialEq`: compare what it prints.
    assert_eq!(format!("{answer:?}"), format!("{:?}", recent()));
    assert_eq!(email.calls(), vec![format!("recent {OWNER} {read:?}")]);
}

#[tokio::test]
async fn every_agent_mailbox_call_answers_over_the_wire_what_the_service_answers() {
    let email = Arc::new(FakeEmail::default());
    let (auth, _) = connect(Arc::clone(&email), Some(AUTH)).await;
    let agent = user(AGENT);
    let page = MessagePage {
        cursor: Some("next".to_owned()),
        limit: Some(20),
    };
    let after = IndexCursor {
        at: at("2026-12-01T09:00:00Z"),
        message_id: "msg-0".to_owned(),
    };

    assert_eq!(
        auth.mailbox(agent.clone()).await.unwrap(),
        ExistingMailbox {
            address: None,
            notice: None,
            setup: MailboxSetup::Pending,
        }
    );
    assert_eq!(
        auth.messages(agent.clone(), page.clone()).await.unwrap(),
        MessageList {
            messages: vec![message()],
            next_cursor: None,
        }
    );
    assert_eq!(
        auth.message(agent.clone(), "msg-1".to_owned())
            .await
            .unwrap()
            .html_body
            .as_deref(),
        Some("<p>Hello</p>")
    );
    assert_eq!(
        auth.indexed_messages(agent.clone(), Some(after.clone()))
            .await
            .unwrap(),
        IndexPage {
            messages: vec![indexed()],
            next: None,
        }
    );
    assert_eq!(
        auth.indexed_message(agent.clone(), "msg-1".to_owned())
            .await
            .unwrap(),
        indexed()
    );
    auth.provision(agent.clone()).await.unwrap();
    auth.release(agent).await.unwrap();

    assert_eq!(
        email.calls(),
        vec![
            format!("mailbox {AGENT}"),
            format!("messages {AGENT} {page:?}"),
            format!("message {AGENT} msg-1"),
            format!("index {AGENT} {:?}", Some(after)),
            format!("indexed {AGENT} msg-1"),
            format!("provision {AGENT}"),
            format!("release {AGENT}"),
        ]
    );
}

#[tokio::test]
async fn mail_commands_and_drafts_answer_over_the_wire_what_the_service_answers() {
    let email = Arc::new(FakeEmail::default());
    let (harness, _) = connect(Arc::clone(&email), Some(HARNESS)).await;
    let (focus, _) = connect(Arc::clone(&email), Some(EMAIL)).await;

    assert_eq!(
        harness.run(MailCommand::List).await.unwrap(),
        MailOutcome::Mailboxes {
            environment: "local".to_owned(),
            mailboxes: vec![],
        }
    );
    assert_eq!(
        harness
            .run(MailCommand::DeleteOrphan {
                mailbox: "mbx-1".to_owned(),
                confirm: "mbx-1".to_owned(),
            })
            .await
            .unwrap(),
        MailOutcome::Deleted {
            mailbox: "mbx-1".to_owned(),
        }
    );
    assert_eq!(
        focus
            .draft_ahead(user(OWNER), THREAD.parse().unwrap())
            .await
            .unwrap(),
        DraftAheadOutcome::Created {
            draft_id: DRAFT.parse().unwrap(),
        }
    );
    assert_eq!(email.calls().len(), 3);
}

#[tokio::test]
async fn a_service_error_reaches_the_caller_with_its_code_and_message() {
    let email = Arc::new(FakeEmail::default());
    let (auth, _) = connect(Arc::clone(&email), Some(AUTH)).await;
    let (harness, _) = connect(Arc::clone(&email), Some(HARNESS)).await;

    assert_eq!(
        code(auth.message(user(AGENT), "gone".to_owned()).await),
        Some(ErrorCode::NotFound)
    );
    assert_eq!(
        code(
            auth.messages(
                user(AGENT),
                MessagePage {
                    cursor: Some("bad".to_owned()),
                    limit: None,
                },
            )
            .await
        ),
        Some(ErrorCode::InvalidRequest)
    );
    let refused = harness
        .run(MailCommand::Release {
            agent: user(AGENT),
            confirm: user(AGENT),
        })
        .await
        .unwrap_err();
    match refused {
        RpcError::Service { code, message } => {
            assert_eq!(code, ErrorCode::Refused);
            assert_eq!(message, "the agent is still seated");
        }
        other => panic!("expected a service error, got {other:?}"),
    }
}

#[tokio::test]
async fn a_malformed_request_is_refused_as_invalid_without_reaching_the_service() {
    let email = Arc::new(FakeEmail::default());
    let (_, channel) = connect(Arc::clone(&email), Some(EMAIL)).await;
    let mut raw = crate::generated::draft_replies_client::DraftRepliesClient::new(channel);

    let status = raw
        .draft_ahead(crate::generated::DraftAheadRequest {
            owner: OWNER.to_owned(),
            thread_id: "not a uuid".to_owned(),
        })
        .await
        .unwrap_err();

    assert_eq!(
        RpcError::<crate::EmailErrors>::from_status(&status, false).code(),
        Some(ErrorCode::InvalidRequest)
    );
    assert!(email.calls().is_empty());
}

#[tokio::test]
async fn a_caller_the_policy_does_not_list_is_refused_without_reaching_the_service() {
    let email = Arc::new(FakeEmail::default());
    let (harness, _) = connect(Arc::clone(&email), Some(HARNESS)).await;
    let (focus, _) = connect(Arc::clone(&email), Some(EMAIL)).await;
    let (unknown, _) = connect(
        Arc::clone(&email),
        Some("spiffe://macro.com/local/calendar-service"),
    )
    .await;
    let (anonymous, _) = connect(Arc::clone(&email), None).await;

    for refused in [
        focus
            .recent_messages(
                user(OWNER),
                RecentRead::Newest {
                    limit: 5,
                    snippet_chars: None,
                },
            )
            .await
            .unwrap_err(),
        focus.mailbox(user(AGENT)).await.unwrap_err(),
        focus
            .messages(user(AGENT), MessagePage::default())
            .await
            .unwrap_err(),
        focus
            .message(user(AGENT), "msg-1".to_owned())
            .await
            .unwrap_err(),
        focus.indexed_messages(user(AGENT), None).await.unwrap_err(),
        focus
            .indexed_message(user(AGENT), "msg-1".to_owned())
            .await
            .unwrap_err(),
        harness.provision(user(AGENT)).await.unwrap_err(),
        harness.release(user(AGENT)).await.unwrap_err(),
        focus.run(MailCommand::List).await.unwrap_err(),
        harness
            .draft_ahead(user(OWNER), THREAD.parse().unwrap())
            .await
            .unwrap_err(),
        unknown.mailbox(user(AGENT)).await.unwrap_err(),
        anonymous.provision(user(AGENT)).await.unwrap_err(),
    ] {
        // No domain code: callers must not read it as the user's refusal.
        assert_eq!(refused.code(), None);
        assert_eq!(refused.grpc_code(), tonic::Code::PermissionDenied);
    }
    assert!(email.calls().is_empty());
}
