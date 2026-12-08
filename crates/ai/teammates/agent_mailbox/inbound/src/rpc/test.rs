//! The gRPC `MailAdmin` over the real mail admin: a command reaches it, its
//! outcome comes back in the RPC's types, and a refusal keeps the
//! operator's message under the RPC's code. Mailbox errors answer the codes
//! the HTTP routes answer.

use std::sync::Arc;

use agent_mailbox_core::admin::test::{admin, agent};
use agent_mailbox_core::models::AgentMailboxError;
use email_service_rpc::api as rpc;
use email_service_rpc::{ErrorCode, MailAdmin};

use super::{MailAdminRpc, mailbox_error};

#[tokio::test]
async fn a_release_runs_once_and_answers_its_outcome() {
    let admin = Arc::new(admin());
    let rpc = MailAdminRpc {
        admin: Arc::clone(&admin),
    };

    let outcome = rpc
        .run(rpc::MailCommand::Release {
            agent: agent("ada"),
            confirm: agent("ada"),
        })
        .await
        .unwrap();

    assert_eq!(
        outcome,
        rpc::MailOutcome::Released {
            mailbox: "inbox-ada".to_owned(),
        }
    );
    assert_eq!(
        *admin.records().released.lock().unwrap(),
        vec![agent("ada")]
    );
}

#[tokio::test]
async fn a_refusal_keeps_its_message_under_the_rpc_code() {
    let rpc = MailAdminRpc {
        admin: Arc::new(admin()),
    };

    let seated = rpc
        .run(rpc::MailCommand::Release {
            agent: agent("ben"),
            confirm: agent("ben"),
        })
        .await
        .unwrap_err();
    let unconfirmed = rpc
        .run(rpc::MailCommand::DeleteOrphan {
            mailbox: "lost".to_owned(),
            confirm: "inbox-ada".to_owned(),
        })
        .await
        .unwrap_err();
    let missing = rpc
        .run(rpc::MailCommand::DeleteOrphan {
            mailbox: "gone".to_owned(),
            confirm: "gone".to_owned(),
        })
        .await
        .unwrap_err();

    assert_eq!(seated.code, ErrorCode::Refused);
    assert!(
        !seated.message.contains("ben@"),
        "a refusal never names the agent's email: {}",
        seated.message
    );
    assert_eq!(unconfirmed.code, ErrorCode::InvalidRequest);
    assert_eq!(missing.code, ErrorCode::NotFound);
}

#[test]
fn a_mailbox_error_answers_the_code_its_http_status_meant() {
    let cases = [
        (AgentMailboxError::NotFound, ErrorCode::NotFound),
        (AgentMailboxError::NotAnAgent, ErrorCode::Forbidden),
        (AgentMailboxError::QueueFull, ErrorCode::LimitReached),
        (AgentMailboxError::SendInProgress, ErrorCode::Refused),
        (
            AgentMailboxError::Invalid("limit".to_owned()),
            ErrorCode::InvalidRequest,
        ),
        (AgentMailboxError::Rejected, ErrorCode::Upstream),
        (AgentMailboxError::Unavailable, ErrorCode::Unavailable),
        (AgentMailboxError::MailboxLimit, ErrorCode::Unavailable),
        (AgentMailboxError::KeyRefused, ErrorCode::Internal),
    ];
    for (error, code) in cases {
        assert_eq!(mailbox_error(error).code, code);
    }
    let internal = mailbox_error(AgentMailboxError::Internal(rootcause::report!(
        "the database holds secret@example.com"
    )));
    assert_eq!(internal.code, ErrorCode::Internal);
    assert_eq!(internal.message, "internal error");
}
