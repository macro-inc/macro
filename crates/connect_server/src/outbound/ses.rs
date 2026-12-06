//! Delivers Connect's mail through Amazon SES: `/admin` sign-in codes, and
//! the links self-serve customers prove their billing email with.

use async_trait::async_trait;
use aws_sdk_sesv2::{
    Client,
    error::DisplayErrorContext,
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
