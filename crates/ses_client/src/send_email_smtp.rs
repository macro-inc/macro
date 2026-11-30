//! SMTP delivery for local mode. Sends to a plaintext SMTP sink (Mailpit) so
//! local email flows are inspectable without SES or real credentials.

use anyhow::{Context, Result};
use lettre::message::Mailbox;
use lettre::message::header::ContentType;
use lettre::{AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor};

/// Send an HTML email over plaintext SMTP (no TLS/auth — Mailpit accepts any).
pub async fn send_email_smtp(
    host: &str,
    port: u16,
    from_email: &str,
    to_email: &str,
    reply_to: Option<&str>,
    subject: &str,
    content: &str,
) -> Result<()> {
    let from = mailbox(from_email).context("parsing from address")?;
    let to = mailbox(to_email).context("parsing to address")?;

    let mut builder = Message::builder().from(from).to(to);
    if let Some(reply_to) = reply_to {
        builder = builder.reply_to(mailbox(reply_to).context("parsing reply-to address")?);
    }
    let email = builder
        .subject(subject)
        .header(ContentType::TEXT_HTML)
        .body(content.to_string())
        .context("building SMTP message")?;

    let mailer: AsyncSmtpTransport<Tokio1Executor> =
        AsyncSmtpTransport::<Tokio1Executor>::builder_dangerous(host)
            .port(port)
            .build();

    mailer.send(email).await.context("sending via SMTP")?;
    Ok(())
}

/// A bare address, or an address with a display name (`Name <address>`).
fn mailbox(email: &str) -> Result<Mailbox> {
    email.parse().context("invalid email address")
}
