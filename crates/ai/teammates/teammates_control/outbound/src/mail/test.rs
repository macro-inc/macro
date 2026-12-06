//! The harness's `mail` area against a stand-in email_service: the command
//! goes out as is with the internal key, and an outcome or a refusal comes
//! back unchanged.

use wiremock::matchers::{body_json, header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::*;

const KEY: &str = "internal-key";

async fn email_service(answer: ResponseTemplate, command: &MailCommand) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path(MAIL_ADMIN_PATH))
        .and(header(INTERNAL_API_KEY_HEADER, KEY))
        .and(body_json(command))
        .respond_with(answer)
        .expect(1)
        .mount(&server)
        .await;
    server
}

fn delete_orphan() -> MailCommand {
    MailCommand::DeleteOrphan {
        mailbox: "inbox-1".to_owned(),
        confirm: "inbox-1".to_owned(),
    }
}

#[tokio::test]
async fn a_command_reaches_email_service_and_its_outcome_comes_back() {
    let outcome = MailOutcome::Deleted {
        mailbox: "inbox-1".to_owned(),
    };
    let server = email_service(
        ResponseTemplate::new(200).set_body_json(&outcome),
        &delete_orphan(),
    )
    .await;
    let mail = EmailServiceMail::new(&format!("{}/", server.uri()), KEY).unwrap();

    assert_eq!(mail.run(delete_orphan()).await, Ok(outcome));
}

#[tokio::test]
async fn a_refusal_keeps_its_kind_and_anything_else_is_upstream() {
    let refusal = AdminError::Refused {
        message: "inbox-1 is this-env, not an orphan of this environment: not deleted".to_owned(),
    };
    let refused = email_service(
        ResponseTemplate::new(422).set_body_json(&refusal),
        &delete_orphan(),
    )
    .await;
    let broken = email_service(
        ResponseTemplate::new(502).set_body_string("bad gateway"),
        &delete_orphan(),
    )
    .await;

    assert_eq!(
        EmailServiceMail::new(&refused.uri(), KEY)
            .unwrap()
            .run(delete_orphan())
            .await,
        Err(refusal)
    );
    assert_eq!(
        EmailServiceMail::new(&broken.uri(), KEY)
            .unwrap()
            .run(delete_orphan())
            .await,
        Err(AdminError::Upstream {
            message: "email_service answered 502 Bad Gateway".to_owned(),
        })
    );
}
