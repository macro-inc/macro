use email_types::email::service::address::ContactInfo;
use email_types::email::service::attachment::AttachmentToSend;
use email_types::email::service::message::MessageToSend;
use mail_builder::MessageBuilder;
use mail_builder::headers::{address::Address, message_id::MessageId};
use mail_builder::mime::{BodyPart, MimePart};

use super::AccessToken;
use super::EmailApiError;

#[cfg(test)]
mod test;

/// The header a routine run's mail carries its signed cascade in; checked
/// by `email_core::cascade_header` on mail received.
pub const CASCADE_HEADER: &str = "X-Macro-Cascade";

/// Provider-neutral content and threading metadata for a message send.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct SendRequest {
    /// Stable RFC 5322 Message-ID without angle brackets, for delivery recovery.
    pub message_id: Option<String>,
    /// Message content prepared by the email service.
    pub message: MessageToSend,
    /// Sender shown in the message's `From` header.
    pub from: ContactInfo,
    /// Global message identifier of the direct parent, bare or enclosed in angle brackets.
    pub parent_message_id: Option<String>,
    /// Reply-chain identifiers, each bare or enclosed in angle brackets.
    pub references: Option<Vec<String>>,
    /// The signed `X-Macro-Cascade` value, when a routine run's work sent
    /// the message.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cascade_header: Option<String>,
}

impl SendRequest {
    /// Builds the RFC 5322 MIME representation consumed by provider adapters.
    pub fn build_mime(&self) -> Result<Vec<u8>, EmailApiError> {
        let from = from_header(&self.from)?;
        let mut builder = MessageBuilder::new()
            .to(contacts_to_address_list(self.message.to.as_deref()))
            .cc(contacts_to_address_list(self.message.cc.as_deref()))
            .bcc(contacts_to_address_list(self.message.bcc.as_deref()))
            .subject(&self.message.subject);

        if let Some(message_id) = &self.message_id {
            validate_message_id(message_id)?;
            builder = builder.message_id(message_id.as_str());
        }

        if let Some(parent_message_id) = &self.parent_message_id {
            builder = builder.in_reply_to(threading_message_id(parent_message_id));
        }
        // The value is base64url and dots, so it needs no encoding.
        if let Some(cascade) = &self.cascade_header {
            builder = builder.header(
                CASCADE_HEADER,
                mail_builder::headers::raw::Raw::new(cascade.as_str()),
            );
        }
        if let Some(references) = &self.references {
            builder = builder.references(MessageId::new_list(
                references.iter().map(|id| threading_message_id(id)),
            ));
        }
        if let Some(text_body) = &self.message.body_text {
            builder = builder.text_body(text_body);
        }
        if let Some(html_body) = &self.message.body_html {
            builder = builder.html_body(html_body);
        }
        let mut calendar_body = None;
        if let Some(attachments) = &self.message.attachments {
            for attachment in attachments {
                if is_calendar_body(attachment) {
                    calendar_body = Some(MimePart::new(
                        attachment.content_type.as_str(),
                        BodyPart::Text(String::from_utf8_lossy(&attachment.data)),
                    ));
                    continue;
                }
                // Borrow the attachment buffers: cloning them would double
                // peak memory for large-attachment sends.
                builder = if attachment.is_inline {
                    builder.inline(
                        attachment.content_type.as_str(),
                        attachment.content_id.as_deref().ok_or_else(|| {
                            EmailApiError::Permanent {
                                message: "Inline attachment requires a Content-ID".into(),
                            }
                        })?,
                        &attachment.data[..],
                    )
                } else {
                    builder.attachment(
                        attachment.content_type.as_str(),
                        attachment.file_name.as_str(),
                        &attachment.data[..],
                    )
                };
            }
        }

        if let Some(calendar) = calendar_body {
            builder.body = Some(with_calendar_body(&mut builder, calendar));
        }

        let mut mime = from.into_bytes();
        builder
            .write_to(&mut mime)
            .map_err(|error| EmailApiError::Permanent {
                message: format!("failed to build MIME message: {error}"),
            })?;
        Ok(mime)
    }
}

/// Longest encoded-word RFC 2047 allows: `=?utf-8?B?` + text + `?=`.
const MAX_ENCODED_WORD: usize = 75;
const ENCODED_WORD_OVERHEAD: usize = "=?utf-8?B??=".len();

/// The `From` header line, written here rather than by mail-builder, which
/// puts encoded-words inside a quoted-string (RFC 2047 section 5 forbids it)
/// and emits one encoded-word of any length. A printable ASCII name becomes a
/// quoted-string (RFC 5322 section 3.2.4); any other name becomes base64
/// encoded-words of at most 75 characters, folded onto their own lines.
fn from_header(contact: &ContactInfo) -> Result<String, EmailApiError> {
    let email = contact.email.trim();
    if email.is_empty()
        || email
            .chars()
            .any(|c| c.is_control() || matches!(c, '<' | '>'))
    {
        return Err(EmailApiError::Permanent {
            message: "invalid From address".to_string(),
        });
    }
    let name = contact
        .name
        .as_deref()
        .map(str::trim)
        .filter(|name| !name.is_empty());
    let Some(name) = name else {
        return Ok(format!("From: <{email}>\r\n"));
    };
    let words = if name.bytes().all(|byte| (b' '..=b'~').contains(&byte)) {
        let mut quoted = String::with_capacity(name.len() + 2);
        quoted.push('"');
        for c in name.chars() {
            if matches!(c, '"' | '\\') {
                quoted.push('\\');
            }
            quoted.push(c);
        }
        quoted.push('"');
        vec![quoted]
    } else {
        encoded_words(name)?
    };
    let mut header = String::from("From:");
    let mut line = header.len();
    for word in words
        .iter()
        .map(String::as_str)
        .chain([format!("<{email}>").as_str()])
    {
        // Fold before a word that would run past 78 characters, never inside one.
        if line > "From:".len() && line + 1 + word.len() > 78 {
            header.push_str("\r\n");
            line = 0;
        }
        header.push(' ');
        header.push_str(word);
        line += 1 + word.len();
    }
    header.push_str("\r\n");
    Ok(header)
}

/// Split on character boundaries so no encoded-word holds part of a character.
fn encoded_words(name: &str) -> Result<Vec<String>, EmailApiError> {
    // Four base64 characters carry three bytes.
    let max_bytes = (MAX_ENCODED_WORD - ENCODED_WORD_OVERHEAD) / 4 * 3;
    let mut words = Vec::new();
    let mut start = 0;
    let mut end = 0;
    for (index, c) in name.char_indices() {
        if index + c.len_utf8() - start > max_bytes {
            words.push(encoded_word(&name[start..end])?);
            start = end;
        }
        end = index + c.len_utf8();
    }
    words.push(encoded_word(&name[start..end])?);
    Ok(words)
}

fn encoded_word(text: &str) -> Result<String, EmailApiError> {
    let encoded =
        mail_builder::encoders::base64::base64_encode(text.as_bytes()).map_err(|error| {
            EmailApiError::Permanent {
                message: format!("failed to encode From name: {error}"),
            }
        })?;
    let encoded = String::from_utf8(encoded).map_err(|_| EmailApiError::Permanent {
        message: "failed to encode From name".to_string(),
    })?;
    Ok(format!("=?utf-8?B?{encoded}?="))
}

// Stored RFC headers retain their delimiters; mail-builder adds its own pair.
// Normalize only that surrounding pair so the identifier itself stays unchanged.
fn threading_message_id(id: &str) -> &str {
    let id = id.trim();
    id.strip_prefix('<')
        .and_then(|id| id.strip_suffix('>'))
        .unwrap_or(id)
}

/// Whether `attachment` is the message's calendar body rather than a file:
/// an inline `text/calendar` part with no Content-ID, which no HTML body
/// can reference. That is how an invitation (RFC 6047) is sent, and the
/// form Gmail and Outlook answer with Yes, Maybe and No.
fn is_calendar_body(attachment: &AttachmentToSend) -> bool {
    attachment.is_inline
        && attachment.content_id.is_none()
        && attachment
            .content_type
            .trim_start()
            .to_ascii_lowercase()
            .starts_with("text/calendar")
}

/// The body of a message carrying a calendar part: the calendar is the last
/// alternative to the text and HTML bodies, as Google's own invitations
/// send it, with any files after them.
fn with_calendar_body<'x>(
    builder: &mut MessageBuilder<'x>,
    calendar: MimePart<'x>,
) -> MimePart<'x> {
    let mut alternatives: Vec<MimePart<'x>> = [builder.text_body.take(), builder.html_body.take()]
        .into_iter()
        .flatten()
        .collect();
    alternatives.push(calendar);
    let alternative = MimePart::new("multipart/alternative", alternatives);
    match builder.attachments.take() {
        Some(files) if !files.is_empty() => {
            let mut parts = Vec::with_capacity(files.len() + 1);
            parts.push(alternative);
            parts.extend(files);
            MimePart::new("multipart/mixed", parts)
        }
        _ => alternative,
    }
}

/// Locally prepared delivery. Tokens and message contents cannot be logged via
/// `Debug`, and callers cannot construct it without completing preparation.
///
/// It holds the send's admission permit until dispatch finishes it; a delivery
/// dropped without dispatch releases the permit.
pub struct PreparedSendMessage {
    pub(crate) permit: super::RequestPermit,
    pub(crate) access_token: AccessToken,
    pub(crate) mime: Vec<u8>,
    pub(crate) provider_thread_id: Option<String>,
}

pub(crate) fn validate_message_id(message_id: &str) -> Result<(), EmailApiError> {
    let valid = message_id.split_once('@').is_some_and(|(local, domain)| {
        !local.is_empty() && !domain.is_empty() && !domain.contains('@')
    }) && message_id.bytes().all(|byte| {
        byte.is_ascii_alphanumeric() || matches!(byte, b'@' | b'.' | b'-' | b'_' | b'+')
    });
    if !valid {
        return Err(EmailApiError::Permanent {
            message: "invalid stable email Message-ID".to_string(),
        });
    }
    Ok(())
}

fn contact_to_address(contact: &ContactInfo) -> Address<'_> {
    Address::new_address(contact.name.as_deref(), contact.email.as_str())
}

fn contacts_to_address_list(contacts: Option<&[ContactInfo]>) -> Address<'_> {
    Address::new_list(
        contacts
            .unwrap_or_default()
            .iter()
            .map(contact_to_address)
            .collect(),
    )
}

/// Provider identifiers returned after a message is accepted for sending.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SentIds {
    /// Provider identifier assigned to the sent message.
    pub provider_message_id: String,
    /// Provider identifier of the containing thread.
    pub provider_thread_id: String,
}
