//! Delivers Connect's mail through Amazon SES: `/admin` sign-in codes, and
//! the links self-serve customers prove their billing email with.

use async_trait::async_trait;
use aws_sdk_sesv2::{
    Client,
    error::DisplayErrorContext,
    types::{Body, Content, Destination, EmailContent, Message},
};

use crate::admin::{MailError, Mailer};

const SUBJECT: &str = "Macro Connect admin code";
const VERIFICATION_SUBJECT: &str = "Confirm your email for Macro Connect";

pub struct SesMailer {
    client: Client,
    from: String,
}

impl SesMailer {
    pub fn new(client: Client, from: String) -> Self {
        Self { client, from }
    }
}

fn body(code: &str) -> String {
    format!(
        "Your Macro Connect admin code is {code}\n\n\
         It expires in 10 minutes. If you didn't request it, ignore this message.\n"
    )
}

fn verification_body(link: &str) -> String {
    format!(
        "Confirm this address for your Macro Connect account:\n\n{link}\n\n\
         The link expires in 24 hours and works once. Until it's followed, your \
         API key can't create connect sessions or reach the MCP gateway.\n\n\
         If you didn't sign up, ignore this message.\n"
    )
}

fn content(data: impl Into<String>) -> Result<Content, MailError> {
    Content::builder()
        .data(data)
        .charset("UTF-8")
        .build()
        .map_err(|error| MailError(error.to_string()))
}

impl SesMailer {
    /// Sends a plain-text message. A refusal's error is SES's, which doesn't
    /// echo the message body.
    async fn send(&self, to: &str, subject: &str, text: String) -> Result<(), MailError> {
        let message = Message::builder()
            .subject(content(subject)?)
            .body(Body::builder().text(content(text)?).build())
            .build();
        self.client
            .send_email()
            .from_email_address(&self.from)
            .destination(Destination::builder().to_addresses(to).build())
            .content(EmailContent::builder().simple(message).build())
            .send()
            .await
            .map_err(|error| MailError(DisplayErrorContext(&error).to_string()))?;
        Ok(())
    }
}

#[async_trait]
impl Mailer for SesMailer {
    async fn deliver_code(&self, to: &str, code: &str) -> Result<(), MailError> {
        self.send(to, SUBJECT, body(code)).await
    }

    async fn deliver_verification(&self, to: &str, link: &str) -> Result<(), MailError> {
        self.send(to, VERIFICATION_SUBJECT, verification_body(link))
            .await
    }
}

#[cfg(test)]
mod test {
    use super::*;

    const LINK: &str = "https://connect.example/verify?token=secret-token";

    /// A mailer whose SES is `server`.
    fn mailer(server: &wiremock::MockServer) -> SesMailer {
        let config = aws_sdk_sesv2::Config::builder()
            .behavior_version(aws_sdk_sesv2::config::BehaviorVersion::latest())
            .region(aws_sdk_sesv2::config::Region::new("us-east-1"))
            .credentials_provider(aws_sdk_sesv2::config::Credentials::for_tests())
            .endpoint_url(server.uri())
            .build();
        SesMailer::new(Client::from_conf(config), "connect@macro.com".to_owned())
    }

    async fn accepting() -> wiremock::MockServer {
        let server = wiremock::MockServer::start().await;
        wiremock::Mock::given(wiremock::matchers::method("POST"))
            .respond_with(
                wiremock::ResponseTemplate::new(200)
                    .set_body_json(serde_json::json!({"MessageId": "id"})),
            )
            .expect(1)
            .mount(&server)
            .await;
        server
    }

    async fn refusing() -> wiremock::MockServer {
        let server = wiremock::MockServer::start().await;
        wiremock::Mock::given(wiremock::matchers::method("POST"))
            .respond_with(wiremock::ResponseTemplate::new(400))
            .mount(&server)
            .await;
        server
    }

    /// The one request's simple message, after checking its sender and recipient.
    async fn sent_message(server: &wiremock::MockServer) -> serde_json::Value {
        let requests = server.received_requests().await.unwrap();
        let body: serde_json::Value = serde_json::from_slice(&requests[0].body).unwrap();
        assert_eq!(body["FromEmailAddress"], "connect@macro.com");
        assert_eq!(body["Destination"]["ToAddresses"][0], "a@macro.com");
        let message = body["Content"]["Simple"].clone();
        assert!(message["Body"]["Html"].is_null());
        message
    }

    #[test]
    fn body_says_what_the_code_is_and_when_it_dies() {
        let text = body("ABCD2345");
        assert!(text.contains("ABCD2345"));
        assert!(text.contains("expires in 10 minutes"));
        assert!(text.contains("ignore this message"));
    }

    #[test]
    fn verification_body_has_the_link_and_when_it_dies() {
        let text = verification_body(LINK);
        assert!(text.contains(LINK));
        assert!(text.contains("expires in 24 hours"));
        assert!(text.contains("If you didn't sign up, ignore this message."));
    }

    #[tokio::test]
    async fn request_names_the_sender_recipient_subject_and_code() {
        let server = accepting().await;
        mailer(&server)
            .deliver_code("a@macro.com", "ABCD2345")
            .await
            .unwrap();
        let message = sent_message(&server).await;
        assert_eq!(message["Subject"]["Data"], SUBJECT);
        let text = message["Body"]["Text"]["Data"].as_str().unwrap();
        assert!(text.contains("ABCD2345"));
    }

    #[tokio::test]
    async fn request_names_the_sender_recipient_subject_and_link() {
        let server = accepting().await;
        mailer(&server)
            .deliver_verification("a@macro.com", LINK)
            .await
            .unwrap();
        let message = sent_message(&server).await;
        assert_eq!(
            message["Subject"]["Data"],
            "Confirm your email for Macro Connect"
        );
        let text = message["Body"]["Text"]["Data"].as_str().unwrap();
        assert!(text.contains(LINK));
    }

    #[tokio::test]
    async fn a_refused_request_is_an_error() {
        let server = refusing().await;
        let error = mailer(&server)
            .deliver_code("a@macro.com", "ABCD2345")
            .await
            .unwrap_err();
        assert!(!error.to_string().contains("ABCD2345"));
    }

    #[tokio::test]
    async fn a_refused_verification_is_an_error_without_the_link() {
        let server = refusing().await;
        let error = mailer(&server)
            .deliver_verification("a@macro.com", LINK)
            .await
            .unwrap_err();
        assert!(!error.to_string().contains("secret-token"));
    }
}
