//! Delivers Connect's mail through Amazon SES: `/admin` sign-in codes, and
//! the links self-serve customers prove their account email with.

use async_trait::async_trait;
use aws_sdk_sesv2::{
    Client,
    error::{ProvideErrorMetadata as _, SdkError},
    types::{Body, Content, Destination, EmailContent, Message},
};

use connect_admin::domain::ports::Mailer;
use connect_core::domain::MailError;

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

/// The longest SES error code kept; real ones are short identifiers.
const MAX_ERROR_CODE_LEN: usize = 64;

fn content(data: impl Into<String>) -> Result<Content, MailError> {
    Content::builder()
        .data(data)
        .charset("UTF-8")
        .build()
        .map_err(|_| {
            tracing::warn!(ses.error_code = "content", "SES message could not be built");
            MailError("content".to_owned())
        })
}

/// What kind of failure `error` is, and nothing else: SES's error code
/// (`MessageRejected`, `AccountSendingPausedException`, ...) for an answer,
/// or the stage that failed. SES's message is left out, because a refusal's
/// message can quote the recipient's address.
fn error_kind<E: aws_sdk_sesv2::error::ProvideErrorMetadata, R>(error: &SdkError<E, R>) -> String {
    let kind = match error {
        SdkError::ConstructionFailure(_) => "construction",
        SdkError::TimeoutError(_) => "timeout",
        SdkError::DispatchFailure(_) => "dispatch",
        SdkError::ResponseError(_) => "response",
        SdkError::ServiceError(_) => error
            .code()
            .filter(|code| {
                !code.is_empty()
                    && code.len() <= MAX_ERROR_CODE_LEN
                    && code
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'.'))
            })
            .unwrap_or("service"),
        _ => "unknown",
    };
    kind.to_owned()
}

impl SesMailer {
    /// Sends a plain-text message. A failure is named by its kind only
    /// (`error_kind`), in the error and in this adapter's one log line.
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
            .map_err(|error| {
                let kind = error_kind(&error);
                tracing::warn!(ses.error_code = %kind, "SES refused a message");
                MailError(kind)
            })?;
        Ok(())
    }
}

#[async_trait]
impl Mailer for SesMailer {
    async fn deliver_code(&self, to: &str, code: &str) -> Result<(), MailError> {
        self.send(to, SUBJECT, body(code)).await
    }
}

#[async_trait]
impl connect_accounts::domain::Mailer for SesMailer {
    async fn deliver_verification(&self, to: &str, link: &str) -> Result<(), MailError> {
        self.send(to, VERIFICATION_SUBJECT, verification_body(link))
            .await
    }
}

#[cfg(test)]
mod test;
