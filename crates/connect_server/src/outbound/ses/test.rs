use super::*;
use connect_accounts::domain::Mailer as _;

const LINK: &str = "https://connect.example/verify?token=secret-token";

/// A mailer whose SES is `server`.
fn mailer(server: &wiremock::MockServer) -> SesMailer {
    mailer_at(&server.uri())
}

/// A mailer whose SES is at `endpoint`.
fn mailer_at(endpoint: &str) -> SesMailer {
    let config = aws_sdk_sesv2::Config::builder()
        .behavior_version(aws_sdk_sesv2::config::BehaviorVersion::latest())
        .region(aws_sdk_sesv2::config::Region::new("us-east-1"))
        .credentials_provider(aws_sdk_sesv2::config::Credentials::for_tests())
        .retry_config(aws_sdk_sesv2::config::retry::RetryConfig::disabled())
        .endpoint_url(endpoint)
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

/// A log line's worth of output, captured from everything the closure's
/// thread logs at any level.
#[derive(Clone, Default)]
struct Captured(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);

impl std::io::Write for Captured {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Captured {
    fn text(&self) -> String {
        String::from_utf8(self.0.lock().unwrap().clone()).unwrap()
    }
}

#[test]
fn a_refusal_naming_the_recipient_is_reported_by_its_code_alone() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let server = runtime.block_on(async {
        let server = wiremock::MockServer::start().await;
        wiremock::Mock::given(wiremock::matchers::method("POST"))
            .respond_with(
                wiremock::ResponseTemplate::new(400)
                    .insert_header("x-amzn-ErrorType", "MessageRejected")
                    .set_body_json(serde_json::json!({
                        "__type": "MessageRejected",
                        "message": "Email address is not verified. The following identities \
                                    failed the check in region US-EAST-1: refused.person@example.com",
                    })),
            )
            .mount(&server)
            .await;
        server
    });
    let captured = Captured::default();
    let writer = captured.clone();
    let subscriber = tracing_subscriber::fmt()
        // Connect's own logs at every level. The AWS SDK's own trace output
        // prints whole responses, and production doesn't run it at that level.
        .with_env_filter("info,connect_server=trace")
        .with_ansi(false)
        .with_writer(move || writer.clone())
        .finish();
    let error = tracing::subscriber::with_default(subscriber, || {
        runtime.block_on(async {
            mailer(&server)
                .deliver_code("refused.person@example.com", "ABCD2345")
                .await
                .unwrap_err()
        })
    });
    let log = captured.text();
    assert_eq!(error.0, "MessageRejected");
    assert!(log.contains("SES refused a message"), "{log}");
    assert!(log.contains("MessageRejected"), "{log}");
    for secret in ["refused.person", "example.com", "ABCD2345"] {
        assert!(!error.to_string().contains(secret), "{error}");
        assert!(!log.contains(secret), "{log}");
    }
}

#[tokio::test]
async fn an_unreachable_ses_is_a_dispatch_failure() {
    // Nothing listens on port 1.
    let error = mailer_at("http://127.0.0.1:1")
        .deliver_verification("a@macro.com", LINK)
        .await
        .unwrap_err();
    assert_eq!(error.0, "dispatch");
}
