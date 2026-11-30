//! Packet mail, written here and sent through the shared SES client.

mod wording;

use async_trait::async_trait;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use rootcause::{Report, compat::IntoRootcause};
use ses_client::Ses;
use sqlx::PgPool;

use crate::domain::ports::{Delivery, MailMessage, Mailer};

/// The address packet mail is sent from. Replies go to the packet's sender.
const FROM_ADDRESS: &str = "contracts@macro.com";
/// The whole message.
const TEMPLATE: &str = include_str!("mail.html");
/// The button a message with a link carries.
const ACTION_TEMPLATE: &str = include_str!("mail_action.html");
/// Bytes of a display name one encoded word carries; a word's encoded form
/// stays within the 75 characters a header allows it.
const ENCODED_WORD_BYTES: usize = 39;
/// Longest display name put on a message.
const MAX_DISPLAY_NAME: usize = 60;

/// Sends packet mail.
pub struct SesMailer {
    ses: Ses,
    pool: PgPool,
    app_origin: String,
}

impl SesMailer {
    /// A mailer whose links point at `app_origin`, the web app's address.
    pub fn new(ses: Ses, pool: PgPool, app_origin: String) -> Self {
        Self {
            ses,
            pool,
            app_origin: app_origin.trim_end_matches('/').to_owned(),
        }
    }
}

#[async_trait]
impl Mailer for SesMailer {
    #[tracing::instrument(name = "contracts.mail.deliver", skip_all, fields(suppressed = tracing::field::Empty), err)]
    async fn deliver(&self, message: &MailMessage) -> Result<Delivery, Report> {
        // An address that bounced or complained is never written to again.
        let blocked =
            macro_db_client::blocked_email::get_blocked_emails(&self.pool, &[&message.to_email])
                .await
                .map_err(|error| error.into_rootcause())?;
        let suppressed = !blocked.is_empty();
        tracing::Span::current().record("suppressed", suppressed);
        if suppressed {
            return Ok(Delivery::Suppressed);
        }

        let words = wording::of(message, &self.app_origin);
        let html = render(&words);
        let from = format!(
            "{} <{FROM_ADDRESS}>",
            display_name(&format!("{} via Macro", message.sender_name))
        );
        self.ses
            .send_email_with_reply_to(
                &from,
                &message.to_email,
                &message.sender_email,
                &words.subject,
                &html,
            )
            .await
            .map_err(|error| error.into_rootcause())?;
        Ok(Delivery::Sent)
    }
}

/// Fill the template. Every value is escaped; none of it is trusted.
fn render(words: &wording::Words) -> String {
    // Braces are written as entities too, so text a person wrote can never
    // spell one of the template's own placeholders.
    let escape = |text: &str| {
        html_escape::encode_text(text)
            .replace('{', "&#123;")
            .replace('}', "&#125;")
    };
    let action = match &words.action {
        Some(action) => ACTION_TEMPLATE
            .replace(
                "{{BUTTON_URL}}",
                &html_escape::encode_double_quoted_attribute(&action.url),
            )
            .replace("{{BUTTON_LABEL}}", &escape(&action.label)),
        None => String::new(),
    };
    let body = words
        .paragraphs
        .iter()
        .map(|paragraph| escape(paragraph))
        .collect::<Vec<_>>()
        .join("<br /><br />");

    TEMPLATE
        .replace("{{HEADING}}", &escape(&words.heading))
        .replace("{{PREHEADER}}", &escape(&words.subject))
        .replace("{{BODY}}", &body)
        .replace("{{ACTION}}", &action)
        .replace("{{NOTE}}", &escape(&words.note))
}

/// A display name safe to put in a `From` header: plain names are quoted,
/// and anything else is sent as RFC 2047 encoded words, so a name can never
/// add a header or an address of its own.
fn display_name(name: &str) -> String {
    let name: String = name
        .chars()
        .filter(|character| !character.is_control())
        .take(MAX_DISPLAY_NAME)
        .collect();
    let plain = name
        .chars()
        .all(|character| character.is_ascii_alphanumeric() || " .-'".contains(character));
    if plain {
        return format!("\"{name}\"");
    }

    let mut words = Vec::new();
    let mut word = String::new();
    for character in name.chars() {
        if word.len() + character.len_utf8() > ENCODED_WORD_BYTES {
            words.push(std::mem::take(&mut word));
        }
        word.push(character);
    }
    words.push(word);
    words
        .iter()
        .map(|word| format!("=?UTF-8?B?{}?=", STANDARD.encode(word)))
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod test;
