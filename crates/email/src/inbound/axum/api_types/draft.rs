use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value as JsonValue;
use utoipa::ToSchema;
use uuid::Uuid;

use macro_user_id::email::EmailStr;

use crate::domain::models::{ContactInfo, CreateDraftInput, CreatedDraft, EmailErr};

/// Preconditions captured with a draft edit, including attachment changes.
#[derive(Debug, Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct DraftEditPrecondition {
    /// Generation from the last loaded draft. Legacy clients use zero.
    #[serde(default)]
    pub draft_generation: i32,
}

/// Contact info for draft request/response (backward-compatible with MessageToSend shape).
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ApiDraftContactInfo {
    /// Email address.
    pub email: String,
    /// Display name.
    pub name: Option<String>,
    /// Profile photo URL.
    pub photo_url: Option<String>,
}

impl From<ApiDraftContactInfo> for ContactInfo {
    fn from(c: ApiDraftContactInfo) -> Self {
        ContactInfo {
            email: c.email,
            name: c.name,
            photo_url: c.photo_url,
        }
    }
}

impl From<ContactInfo> for ApiDraftContactInfo {
    fn from(c: ContactInfo) -> Self {
        ApiDraftContactInfo {
            email: c.email,
            name: c.name,
            photo_url: c.photo_url,
        }
    }
}

/// The draft input matching the current `MessageToSend` JSON shape for backward compat.
#[derive(Debug, Deserialize, ToSchema)]
pub struct ApiDraftInput {
    /// Generation from the last loaded draft; legacy clients begin at zero.
    #[serde(default)]
    pub draft_generation: i32,
    /// Existing message DB ID (for updating an existing draft).
    pub db_id: Option<Uuid>,
    /// Provider message ID.
    pub provider_id: Option<String>,
    /// ID of the message this draft is replying to.
    pub replying_to_id: Option<Uuid>,
    /// Provider thread ID.
    pub provider_thread_id: Option<String>,
    /// Thread DB ID.
    pub thread_db_id: Option<Uuid>,
    /// The address to send from: the selected inbox's own address or one of
    /// its verified Gmail send-as aliases, which sends under the alias's
    /// display name. Omit it to send from the inbox's own address.
    #[serde(default)]
    pub from: Option<String>,
    /// Subject line.
    pub subject: String,
    /// To recipients.
    pub to: Option<Vec<ApiDraftContactInfo>>,
    /// Cc recipients.
    pub cc: Option<Vec<ApiDraftContactInfo>>,
    /// Bcc recipients.
    pub bcc: Option<Vec<ApiDraftContactInfo>>,
    /// Plain text body, stored and sent verbatim: Markdown in it goes out as
    /// typed.
    pub body_text: Option<String>,
    /// HTML body (base64 URL_SAFE_NO_PAD encoded). Sanitized before storage.
    pub body_html: Option<String>,
    /// Macro body format.
    pub body_macro: Option<String>,
    /// The body written as Markdown, rendered into the HTML and plain-text
    /// parts before it is stored, the way a confirmed send renders its body.
    /// Leave `body_text`, `body_html` and `body_macro` out with it.
    #[serde(default)]
    pub body_markdown: Option<String>,
    /// Headers JSON.
    pub headers_json: Option<JsonValue>,
    /// Per-message override for whether to include the signature on send:
    /// `Some(false)` to exclude (user dismissed it). Omit to use the inbox's
    /// default policy. Ignored for drafts.
    #[serde(default)]
    pub include_signature: Option<bool>,
}

/// Request body for creating a draft.
#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateDraftRequest {
    /// The draft content.
    pub draft: ApiDraftInput,
    /// Scheduled send time.
    pub send_time: Option<DateTime<Utc>>,
}

/// The draft output matching the current `MessageToSend` JSON shape for backward compat.
#[derive(Debug, Serialize, ToSchema)]
pub struct ApiDraftOutput {
    /// Generation required for subsequent edits.
    pub draft_generation: i32,
    /// Message DB ID.
    pub db_id: Option<Uuid>,
    /// Provider message ID.
    pub provider_id: Option<String>,
    /// ID of the message this draft is replying to.
    pub replying_to_id: Option<Uuid>,
    /// Provider thread ID.
    pub provider_thread_id: Option<String>,
    /// Thread DB ID.
    pub thread_db_id: Option<Uuid>,
    /// Link ID.
    pub link_id: Uuid,
    /// Subject line.
    pub subject: String,
    /// To recipients.
    pub to: Option<Vec<ApiDraftContactInfo>>,
    /// Cc recipients.
    pub cc: Option<Vec<ApiDraftContactInfo>>,
    /// Bcc recipients.
    pub bcc: Option<Vec<ApiDraftContactInfo>>,
    /// Plain text body.
    pub body_text: Option<String>,
    /// HTML body (decoded).
    pub body_html: Option<String>,
    /// Macro body.
    pub body_macro: Option<String>,
    /// Headers JSON.
    pub headers_json: Option<JsonValue>,
    /// Send time.
    pub send_time: Option<DateTime<Utc>>,
}

/// Response body for creating a draft.
#[derive(Debug, Serialize, ToSchema)]
pub struct CreateDraftResponse {
    /// The created draft.
    pub draft: ApiDraftOutput,
}

impl ApiDraftInput {
    /// The requested `from` address, refused as an invalid sender when it is
    /// not an email address rather than dropped, so a typo never sends from
    /// the inbox's own address instead.
    pub(crate) fn sender_email(&self) -> Result<Option<EmailStr<'static>>, EmailErr> {
        let Some(from) = self
            .from
            .as_deref()
            .map(str::trim)
            .filter(|from| !from.is_empty())
        else {
            return Ok(None);
        };
        EmailStr::try_from(from.to_owned())
            .map(Some)
            .map_err(|_| EmailErr::InvalidSender)
    }
}

impl CreateDraftRequest {
    /// Convert the API request into a domain `CreateDraftInput`.
    pub fn into_domain(self) -> Result<CreateDraftInput, EmailErr> {
        let draft = self.draft;
        let sender_email = draft.sender_email()?;

        Ok(CreateDraftInput {
            frozen_signature_html: None,
            draft_generation: draft.draft_generation,
            sender_email,
            db_id: draft.db_id,
            provider_id: draft.provider_id,
            replying_to_id: draft.replying_to_id,
            provider_thread_id: draft.provider_thread_id,
            thread_db_id: draft.thread_db_id,
            subject: draft.subject,
            to: draft
                .to
                .unwrap_or_default()
                .into_iter()
                .map(ContactInfo::from)
                .collect(),
            cc: draft
                .cc
                .unwrap_or_default()
                .into_iter()
                .map(ContactInfo::from)
                .collect(),
            bcc: draft
                .bcc
                .unwrap_or_default()
                .into_iter()
                .map(ContactInfo::from)
                .collect(),
            body_text: draft.body_text,
            body_html: draft.body_html,
            body_macro: draft.body_macro,
            body_markdown: draft.body_markdown,
            headers_json: draft.headers_json,
            send_time: self.send_time,
            include_signature: draft.include_signature,
            // Drafts carry no actor; attribution happens when the draft is
            // actually sent.
            actor: None,
            draft_client_binding: None,
            thread_client_binding: None,
        })
    }
}

impl From<CreatedDraft> for ApiDraftOutput {
    fn from(d: CreatedDraft) -> Self {
        let to: Vec<ApiDraftContactInfo> =
            d.to.into_iter().map(ApiDraftContactInfo::from).collect();
        let cc: Vec<ApiDraftContactInfo> =
            d.cc.into_iter().map(ApiDraftContactInfo::from).collect();
        let bcc: Vec<ApiDraftContactInfo> =
            d.bcc.into_iter().map(ApiDraftContactInfo::from).collect();

        ApiDraftOutput {
            draft_generation: d.draft_generation,
            db_id: Some(d.db_id),
            provider_id: d.provider_id,
            replying_to_id: d.replying_to_id,
            provider_thread_id: d.provider_thread_id,
            thread_db_id: Some(d.thread_db_id),
            link_id: d.link_id,
            subject: d.subject,
            to: if to.is_empty() { None } else { Some(to) },
            cc: if cc.is_empty() { None } else { Some(cc) },
            bcc: if bcc.is_empty() { None } else { Some(bcc) },
            body_text: d.body_text,
            body_html: d.body_html,
            body_macro: d.body_macro,
            headers_json: d.headers_json,
            send_time: d.send_time,
        }
    }
}
