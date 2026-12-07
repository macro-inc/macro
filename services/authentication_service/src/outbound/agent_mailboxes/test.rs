use std::sync::Mutex;

use email_service_rpc::api::{
    ExistingMailbox, IndexCursor, IndexPage, IndexedMessage, MessageList, MessagePage,
    OverseenMessage,
};
use email_service_rpc::{ErrorCode, ErrorResponse};

use super::*;

const AGENT: &str = "macro|ada-1@agents.macro.invalid";

fn ada() -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str(AGENT).unwrap().into_owned()
}

/// email_service's agent mailboxes: answers every make and delete with
/// `answer` and remembers what it was asked.
struct FakeMailboxes {
    answer: Result<(), ErrorResponse>,
    asked: Mutex<Vec<String>>,
}

impl FakeMailboxes {
    fn answering(answer: Result<(), ErrorResponse>) -> EmailServiceAgentMailboxes<Self> {
        EmailServiceAgentMailboxes::new(Self {
            answer,
            asked: Mutex::default(),
        })
    }
}

impl email_service_rpc::AgentMailboxes for FakeMailboxes {
    type Error = ErrorResponse;

    async fn mailbox(
        &self,
        _agent: MacroUserIdStr<'static>,
    ) -> Result<ExistingMailbox, ErrorResponse> {
        unreachable!("the authentication service never reads a mailbox")
    }

    async fn messages(
        &self,
        _agent: MacroUserIdStr<'static>,
        _page: MessagePage,
    ) -> Result<MessageList, ErrorResponse> {
        unreachable!("the authentication service never reads a mailbox")
    }

    async fn message(
        &self,
        _agent: MacroUserIdStr<'static>,
        _message_id: String,
    ) -> Result<OverseenMessage, ErrorResponse> {
        unreachable!("the authentication service never reads a mailbox")
    }

    async fn indexed_messages(
        &self,
        _agent: MacroUserIdStr<'static>,
        _after: Option<IndexCursor>,
    ) -> Result<IndexPage, ErrorResponse> {
        unreachable!("the authentication service never reads a mailbox")
    }

    async fn indexed_message(
        &self,
        _agent: MacroUserIdStr<'static>,
        _message_id: String,
    ) -> Result<IndexedMessage, ErrorResponse> {
        unreachable!("the authentication service never reads a mailbox")
    }

    async fn provision(&self, agent: MacroUserIdStr<'static>) -> Result<(), ErrorResponse> {
        self.asked
            .lock()
            .unwrap()
            .push(format!("provision {}", agent.as_ref()));
        self.answer.clone()
    }

    async fn release(&self, agent: MacroUserIdStr<'static>) -> Result<(), ErrorResponse> {
        self.asked
            .lock()
            .unwrap()
            .push(format!("release {}", agent.as_ref()));
        self.answer.clone()
    }
}

#[tokio::test]
async fn makes_and_releases_the_agents_mailbox() {
    let mailboxes = FakeMailboxes::answering(Ok(()));

    mailboxes.provision(&ada()).await.unwrap();
    mailboxes.release(&ada()).await.unwrap();

    assert_eq!(
        *mailboxes.mailboxes.asked.lock().unwrap(),
        vec![format!("provision {AGENT}"), format!("release {AGENT}")]
    );
}

#[tokio::test]
async fn a_refusal_is_an_error() {
    let mailboxes = FakeMailboxes::answering(Err(ErrorResponse::new(
        ErrorCode::Unavailable,
        "the mail provider failed",
    )));

    assert!(mailboxes.provision(&ada()).await.is_err());
    assert!(mailboxes.release(&ada()).await.is_err());
}
