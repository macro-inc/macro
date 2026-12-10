//! The harness's `mail` area against a stand-in email_service: the command
//! goes out as is, and an outcome or a refusal comes back unchanged.

use std::sync::Mutex;

use email_service_rpc::EmailRpcError;

use super::*;

/// email_service's `MailAdmin`: answers every command with `answer` and
/// remembers the commands.
struct FakeAdmin {
    answer: fn() -> Result<api::MailOutcome, EmailRpcError>,
    commands: Mutex<Vec<api::MailCommand>>,
}

impl FakeAdmin {
    fn answering(
        answer: fn() -> Result<api::MailOutcome, EmailRpcError>,
    ) -> EmailServiceMail<Self> {
        EmailServiceMail::new(Self {
            answer,
            commands: Mutex::default(),
        })
    }
}

impl MailAdmin for FakeAdmin {
    type Error = EmailRpcError;

    async fn run(&self, command: api::MailCommand) -> Result<api::MailOutcome, EmailRpcError> {
        self.commands.lock().unwrap().push(command);
        (self.answer)()
    }
}

fn delete_orphan() -> MailCommand {
    MailCommand::DeleteOrphan {
        mailbox: "inbox-1".to_owned(),
        confirm: "inbox-1".to_owned(),
    }
}

#[tokio::test]
async fn a_command_reaches_email_service_and_its_outcome_comes_back() {
    let mail = FakeAdmin::answering(|| {
        Ok(api::MailOutcome::Deleted {
            mailbox: "inbox-1".to_owned(),
        })
    });

    assert_eq!(
        mail.run(delete_orphan()).await,
        Ok(MailOutcome::Deleted {
            mailbox: "inbox-1".to_owned(),
        })
    );
    assert_eq!(
        *mail.admin.commands.lock().unwrap(),
        vec![api::MailCommand::DeleteOrphan {
            mailbox: "inbox-1".to_owned(),
            confirm: "inbox-1".to_owned(),
        }]
    );
}

#[tokio::test]
async fn a_listing_comes_back_with_every_mailbox() {
    let mail = FakeAdmin::answering(|| {
        Ok(api::MailOutcome::Mailboxes {
            environment: "dev".to_owned(),
            mailboxes: vec![api::MailboxView {
                id: "inbox-1".to_owned(),
                ownership: api::MailboxOwnership::OtherEnvironment {
                    environment: "prd".to_owned(),
                },
                created_at: Some("2026-11-30T09:00:00Z".parse().unwrap()),
                message_count: Some(3),
                newest_mail: api::NewestMail::At("2026-12-01T09:00:00Z".parse().unwrap()),
            }],
        })
    });

    assert_eq!(
        mail.run(MailCommand::List {}).await,
        Ok(MailOutcome::Mailboxes {
            environment: "dev".to_owned(),
            mailboxes: vec![MailboxView {
                id: "inbox-1".to_owned(),
                ownership: MailboxOwnership::OtherEnvironment {
                    environment: "prd".to_owned(),
                },
                created_at: Some("2026-11-30T09:00:00Z".parse().unwrap()),
                message_count: Some(3),
                newest_mail: NewestMail::At {
                    at: "2026-12-01T09:00:00Z".parse().unwrap(),
                },
            }],
        })
    );
    assert_eq!(
        *mail.admin.commands.lock().unwrap(),
        vec![api::MailCommand::List]
    );
}

#[tokio::test]
async fn a_refusal_keeps_its_kind_and_anything_else_is_upstream() {
    let refused = FakeAdmin::answering(|| {
        Err(EmailRpcError::Service {
            code: ErrorCode::Refused,
            message: "inbox-1 is this-env, not an orphan of this environment: not deleted"
                .to_owned(),
        })
    });
    let failed = FakeAdmin::answering(|| {
        Err(EmailRpcError::Service {
            code: ErrorCode::Internal,
            message: "email_service failed".to_owned(),
        })
    });
    let unreachable =
        FakeAdmin::answering(|| Err(EmailRpcError::Unavailable("connection refused".to_owned())));

    assert_eq!(
        refused.run(delete_orphan()).await,
        Err(AdminError::Refused {
            message: "inbox-1 is this-env, not an orphan of this environment: not deleted"
                .to_owned(),
        })
    );
    assert_eq!(failed.run(delete_orphan()).await, Err(AdminError::Internal));
    assert_eq!(
        unreachable.run(delete_orphan()).await,
        Err(AdminError::Upstream {
            message: "email_service could not be reached".to_owned(),
        })
    );
}
