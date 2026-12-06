//! deadsimple.email over its REST API (`https://api.deadsimple.email/v1`).
//!
//! One server-side key creates, reads from, sends from and deletes every
//! agent's mailbox; the service alone decides which mailbox a call names.
//! Response shapes follow the
//! provider's OpenAPI document and its TypeScript SDK (`{ "data": ... }`
//! envelopes, `{ "error": { "code", "message" } }` failures).
//!
//! The adapter never pays: a `402 Payment Required` (the provider offers
//! per-call payment when a key is missing or invalid) is `KeyRefused`, and
//! no payment header is ever sent.

#[cfg(test)]
mod test;
pub mod webhooks;

use std::time::Duration;

use reqwest::{Method, RequestBuilder, Response, StatusCode};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use uuid::Uuid;

use std::collections::BTreeMap;

use crate::domain::models::{
    CreateMailbox, InjectionRisk, MailMessage, MessageDirection, MessageList, MessagePage,
    OutgoingMessage, ProviderMailbox, ProviderMailboxId, ProviderMessageId, ProvisionedMailbox,
    ReplyMessage, SentMessage, VendorMode,
};
use crate::domain::ports::{MailProvider, MailboxInventory, ProviderError};

/// How long one provider call may take.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(20);

/// Largest attachment the provider guardrail lets through.
const GUARDRAIL_MAX_ATTACHMENT_MB: u32 = 10;

/// An id as one URL path segment, so no id can reach another route.
fn segment(id: &str) -> std::borrow::Cow<'_, str> {
    urlencoding::encode(id)
}

/// The provider credential. Redacts `Debug`.
#[derive(Clone)]
pub struct ApiKey(String);

impl ApiKey {
    /// Wrap the configured key.
    #[must_use]
    pub fn new(value: String) -> Self {
        Self(value)
    }
}

impl std::fmt::Debug for ApiKey {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("ApiKey(redacted)")
    }
}

/// The deadsimple.email adapter.
#[derive(Clone)]
pub struct DeadSimple {
    client: reqwest::Client,
    base_url: String,
    api_key: ApiKey,
    owner: MailboxOwner,
}

/// The environment whose mailboxes this adapter makes: every mailbox it
/// makes carries its tag, since one provider account serves every
/// environment and only the tag says whose a mailbox no database knows is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MailboxOwner {
    environment: &'static str,
    tag: String,
}

impl MailboxOwner {
    /// Mailboxes `environment` makes.
    #[must_use]
    pub fn of(environment: macro_service_urls::macro_env::Environment) -> Self {
        use macro_service_urls::macro_env::Environment;
        let environment = match environment {
            Environment::Production => "prod",
            Environment::Develop => "dev",
            Environment::Local => "local",
        };
        Self {
            environment,
            tag: format!("{OWNER_TAG_PREFIX}{environment}"),
        }
    }

    /// The environment's name in its tag: `dev`, `prod` or `local`.
    #[must_use]
    pub fn environment(&self) -> &'static str {
        self.environment
    }

    /// The tag on its mailboxes.
    #[must_use]
    pub fn tag(&self) -> &str {
        &self.tag
    }
}

/// The start of every owner tag: `macro-env:<environment>`.
pub const OWNER_TAG_PREFIX: &str = "macro-env:";

/// The HTTP client could not be built.
#[derive(Debug, thiserror::Error)]
#[error("could not build the deadsimple.email HTTP client")]
pub struct DeadSimpleClientError(#[from] reqwest::Error);

impl DeadSimple {
    /// An adapter for `base_url` (from `macro_service_urls::DeadSimpleApiUrl`)
    /// that tags every mailbox it makes as `owner`'s.
    pub fn new(
        base_url: &str,
        api_key: ApiKey,
        owner: MailboxOwner,
    ) -> Result<Self, DeadSimpleClientError> {
        let client = reqwest::Client::builder()
            .timeout(REQUEST_TIMEOUT)
            .build()?;
        Ok(Self {
            client,
            base_url: base_url.trim_end_matches('/').to_owned(),
            api_key,
            owner,
        })
    }

    /// Whether `base_url` is the provider's real API rather than a fake.
    #[must_use]
    pub fn vendor_mode(base_url: &str) -> VendorMode {
        // Compared as origins, so `https://api.deadsimple.email:443` is the
        // real API too.
        let origin = |url: &str| {
            macro_service_urls::Url::parse(url)
                .ok()
                .map(|url| url.origin())
        };
        let real = origin(macro_service_urls::DeadSimpleApiUrl::PROD);
        if real.is_some() && origin(base_url) == real {
            VendorMode::Live
        } else {
            VendorMode::Fake
        }
    }

    fn request(&self, method: Method, path: &str) -> RequestBuilder {
        let mut trace_headers = http::HeaderMap::new();
        macro_tower_layers::inject_trace_headers(&mut trace_headers);
        self.client
            .request(method, format!("{}{path}", self.base_url))
            .bearer_auth(&self.api_key.0)
            .headers(trace_headers)
    }
}

#[derive(Deserialize)]
struct Envelope<Data> {
    data: Data,
}

#[derive(Deserialize)]
struct ErrorEnvelope {
    error: Option<ErrorBody>,
}

#[derive(Deserialize)]
struct ErrorBody {
    code: Option<String>,
}

#[derive(Deserialize)]
struct Inbox {
    inbox_id: String,
    email: String,
}

impl From<Inbox> for ProvisionedMailbox {
    fn from(inbox: Inbox) -> Self {
        Self {
            id: ProviderMailboxId(inbox.inbox_id),
            address: inbox.email,
        }
    }
}

#[derive(Deserialize)]
struct Message {
    message_id: String,
    inbox_id: String,
    thread_id: Option<String>,
    direction: String,
    from_email: Option<String>,
    #[serde(default)]
    to: Vec<String>,
    #[serde(default)]
    cc: Vec<String>,
    #[serde(default)]
    subject: String,
    text_body: Option<String>,
    html_body: Option<String>,
    created_at: Option<chrono::DateTime<chrono::Utc>>,
    /// `none`, `low`, `medium` or `high` on inbound mail; absent on outbound
    /// mail, which the provider does not scan.
    #[serde(default)]
    injection_risk: Option<String>,
    /// Header name to value (a string, or a list for a repeated header).
    #[serde(default)]
    headers: serde_json::Map<String, serde_json::Value>,
    /// Its files; only whether each is shown inline is read.
    #[serde(default)]
    attachments: Vec<Attachment>,
}

#[derive(Deserialize)]
struct Attachment {
    /// True for a file the HTML body shows in place (a logo, a signature
    /// image) rather than one offered as a download.
    #[serde(default)]
    inline: bool,
}

/// How many of a message's files are offered as downloads.
fn attachment_count(attachments: &[Attachment]) -> u16 {
    let count = attachments
        .iter()
        .filter(|attachment| !attachment.inline)
        .count();
    u16::try_from(count).unwrap_or(u16::MAX)
}

/// Header values by lowercase name; a repeated header's values joined. Values
/// of any other shape are left out.
fn headers(raw: serde_json::Map<String, serde_json::Value>) -> BTreeMap<String, String> {
    raw.into_iter()
        .filter_map(|(name, value)| {
            let value = match value {
                serde_json::Value::String(value) => value,
                serde_json::Value::Array(values) => values
                    .iter()
                    .filter_map(serde_json::Value::as_str)
                    .collect::<Vec<_>>()
                    .join(", "),
                _ => return None,
            };
            Some((name.to_lowercase(), value))
        })
        .collect()
}

/// The provider's verdict. It scans inbound mail only, so outbound mail has
/// none and reads as no risk; inbound mail without one, or with an unknown
/// level, counts as the riskiest, so neither an unscanned message nor a
/// renamed level lets mail through the screen.
fn injection_risk(direction: MessageDirection, raw: Option<&str>) -> InjectionRisk {
    match (direction, raw) {
        (_, Some("none")) | (MessageDirection::Outbound, None) => InjectionRisk::None,
        (_, Some("low")) => InjectionRisk::Low,
        (_, Some("medium")) => InjectionRisk::Medium,
        (MessageDirection::Inbound, None) | (_, Some(_)) => InjectionRisk::High,
    }
}

impl TryFrom<Message> for MailMessage {
    type Error = ProviderError;

    fn try_from(message: Message) -> Result<Self, Self::Error> {
        let direction = message
            .direction
            .parse::<MessageDirection>()
            .map_err(|_| ProviderError::Unavailable)?;
        Ok(Self {
            id: ProviderMessageId(message.message_id),
            mailbox: ProviderMailboxId(message.inbox_id),
            thread_id: message.thread_id,
            direction,
            from: message.from_email.unwrap_or_default(),
            to: message.to,
            cc: message.cc,
            subject: message.subject,
            text_body: message.text_body,
            html_body: message.html_body,
            created_at: message.created_at,
            injection_risk: injection_risk(direction, message.injection_risk.as_deref()),
            headers: headers(message.headers),
            attachment_count: attachment_count(&message.attachments),
        })
    }
}

#[derive(Deserialize)]
struct ProviderMessageList {
    messages: Vec<Message>,
    cursor: Option<String>,
}

#[derive(Deserialize)]
struct SendResult {
    message_id: String,
    thread_id: Option<String>,
}

#[derive(Serialize)]
struct CreateInboxBody<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    local_part: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    display_name: Option<&'a str>,
    tags: [&'a str; 1],
}

#[derive(Serialize)]
struct GuardrailsBody {
    max_sends_per_hour: u32,
    max_attachment_size_mb: u32,
}

#[derive(Serialize)]
struct SendBody<'a> {
    to: &'a [String],
    #[serde(skip_serializing_if = "<[String]>::is_empty")]
    cc: &'a [String],
    subject: &'a str,
    text_body: &'a str,
}

#[derive(Serialize)]
struct ReplyBody<'a> {
    text_body: &'a str,
}

/// Which call a failure came from, where the same status means different things.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Operation {
    CreateInbox,
    Send,
    Other,
}

/// Classify a failed response. `404` and `409` are left to the caller where
/// they are an outcome rather than a failure.
async fn failure(response: Response, operation: Operation) -> ProviderError {
    let status = response.status();
    let code = response
        .json::<ErrorEnvelope>()
        .await
        .ok()
        .and_then(|envelope| envelope.error)
        .and_then(|error| error.code)
        .unwrap_or_default();
    let error = match status {
        StatusCode::UNAUTHORIZED | StatusCode::PAYMENT_REQUIRED => ProviderError::KeyRefused,
        StatusCode::FORBIDDEN
            if operation == Operation::Send
                && (code.contains("limit") || code.contains("quota")) =>
        {
            ProviderError::SendLimit
        }
        // The account's mailbox cap: its plan holds no more mailboxes.
        StatusCode::FORBIDDEN
            if operation == Operation::CreateInbox
                && (code.contains("limit") || code.contains("quota")) =>
        {
            ProviderError::MailboxLimit
        }
        StatusCode::FORBIDDEN if code.contains("limit") || code.contains("quota") => {
            ProviderError::Rejected
        }
        StatusCode::FORBIDDEN => ProviderError::KeyRefused,
        StatusCode::NOT_FOUND => ProviderError::NotFound,
        // Only a conflict the provider names as the address is a taken
        // address. Any other (an idempotent create still in flight) is
        // retried under the same key: reading it as taken would make a
        // second, suffixed mailbox and orphan the first.
        StatusCode::CONFLICT if operation == Operation::CreateInbox && names_the_address(&code) => {
            ProviderError::AddressTaken
        }
        StatusCode::CONFLICT if operation == Operation::CreateInbox => ProviderError::Unavailable,
        // An idempotent request still in flight: retry under the same key.
        StatusCode::CONFLICT if operation == Operation::Send => ProviderError::Unavailable,
        StatusCode::TOO_MANY_REQUESTS if operation == Operation::Send => ProviderError::SendLimit,
        StatusCode::TOO_MANY_REQUESTS => ProviderError::Unavailable,
        status if status.is_server_error() => ProviderError::Unavailable,
        _ => ProviderError::Rejected,
    };
    tracing::warn!(
        http.status = status.as_u16(),
        provider.error_code = code,
        "deadsimple.email refused a request"
    );
    error
}

/// Create-conflict codes that mean the address itself is taken. The
/// provider's documentation lists no `409` for `POST /v1/inboxes`, so this
/// holds only the code the fake vendor uses; add a code only once the provider
/// confirms it. Every other conflict is retried under the same key.
const ADDRESS_TAKEN_CODES: [&str; 1] = ["address_taken"];

/// Whether a create conflict's error code says the address is taken.
fn names_the_address(code: &str) -> bool {
    ADDRESS_TAKEN_CODES.contains(&code)
}

async fn send_request(request: RequestBuilder) -> Result<Response, ProviderError> {
    request.send().await.map_err(|error| {
        tracing::warn!(error = %error, "deadsimple.email unreachable");
        ProviderError::Unavailable
    })
}

/// Decode a provider body, naming the JSON path that broke (never the
/// value, which can be mail) so a changed field is found from its span.
fn decode<Data: DeserializeOwned>(body: &[u8]) -> Result<Data, ProviderError> {
    let mut deserializer = serde_json::Deserializer::from_slice(body);
    serde_path_to_error::deserialize(&mut deserializer).map_err(|error| {
        tracing::warn!(
            path = %error.path(),
            category = ?error.inner().classify(),
            "deadsimple.email response did not decode"
        );
        ProviderError::Unavailable
    })
}

/// Send and decode `{ "data": ... }`, classifying failures.
async fn data<Data: DeserializeOwned>(
    request: RequestBuilder,
    operation: Operation,
) -> Result<Data, ProviderError> {
    let response = send_request(request).await?;
    if !response.status().is_success() {
        return Err(failure(response, operation).await);
    }
    let body = response.bytes().await.map_err(|error| {
        tracing::warn!(error = %error, "deadsimple.email response was cut off");
        ProviderError::Unavailable
    })?;
    let envelope: Envelope<Data> = decode(&body)?;
    Ok(envelope.data)
}

/// Send a request whose success has no body; `404` counts as already done.
async fn idempotent_delete(request: RequestBuilder) -> Result<(), ProviderError> {
    let response = send_request(request).await?;
    match response.status() {
        status if status.is_success() => Ok(()),
        StatusCode::NOT_FOUND => Ok(()),
        _ => Err(failure(response, Operation::Other).await),
    }
}

impl MailProvider for DeadSimple {
    #[tracing::instrument(name = "agent_mailbox.deadsimple.create_inbox", skip_all, err)]
    async fn create_mailbox(
        &self,
        request: &CreateMailbox,
    ) -> Result<ProvisionedMailbox, ProviderError> {
        let body = CreateInboxBody {
            local_part: request
                .local_part
                .as_ref()
                .map(|local_part| local_part.as_str()),
            display_name: request.display_name.as_deref(),
            tags: [self.owner.tag()],
        };
        let inbox: Inbox = data(
            self.request(Method::POST, "/v1/inboxes")
                .header("Idempotency-Key", request.idempotency_key.to_string())
                .json(&body),
            Operation::CreateInbox,
        )
        .await?;

        Ok(inbox.into())
    }

    #[tracing::instrument(name = "agent_mailbox.deadsimple.set_guardrails", skip_all, err)]
    async fn limit_sends_per_hour(
        &self,
        mailbox: &ProviderMailboxId,
        max_sends_per_hour: u32,
    ) -> Result<(), ProviderError> {
        let guardrails = GuardrailsBody {
            max_sends_per_hour,
            max_attachment_size_mb: GUARDRAIL_MAX_ATTACHMENT_MB,
        };
        let path = format!("/v1/inboxes/{}/guardrails", segment(&mailbox.0));
        let response = send_request(self.request(Method::PUT, &path).json(&guardrails)).await?;
        if !response.status().is_success() {
            return Err(failure(response, Operation::Other).await);
        }
        Ok(())
    }

    #[tracing::instrument(name = "agent_mailbox.deadsimple.delete_inbox", skip_all, err)]
    async fn delete_mailbox(&self, mailbox: &ProviderMailboxId) -> Result<(), ProviderError> {
        idempotent_delete(self.request(
            Method::DELETE,
            &format!("/v1/inboxes/{}", segment(&mailbox.0)),
        ))
        .await
    }

    #[tracing::instrument(name = "agent_mailbox.deadsimple.list_messages", skip_all, err)]
    async fn list_messages(
        &self,
        mailbox: &ProviderMailboxId,
        page: &MessagePage,
    ) -> Result<MessageList, ProviderError> {
        let limit = page.limit.unwrap_or(20).to_string();
        let mut query = vec![("limit", limit.as_str())];
        if let Some(cursor) = &page.cursor {
            query.push(("cursor", cursor.as_str()));
        }
        let path = format!("/v1/inboxes/{}/messages", segment(&mailbox.0));
        let list: ProviderMessageList = data(
            self.request(Method::GET, &path).query(&query),
            Operation::Other,
        )
        .await?;
        let messages = list
            .messages
            .into_iter()
            .map(MailMessage::try_from)
            .collect::<Result<_, _>>()?;
        Ok(MessageList {
            messages,
            next_cursor: list.cursor,
        })
    }

    #[tracing::instrument(name = "agent_mailbox.deadsimple.read_message", skip_all, err)]
    async fn read_message(
        &self,
        mailbox: &ProviderMailboxId,
        message: &ProviderMessageId,
    ) -> Result<MailMessage, ProviderError> {
        let path = format!(
            "/v1/inboxes/{}/messages/{}",
            segment(&mailbox.0),
            segment(&message.0)
        );
        let found: Message = data(self.request(Method::GET, &path), Operation::Other).await?;
        found.try_into()
    }

    #[tracing::instrument(name = "agent_mailbox.deadsimple.send", skip_all, err)]
    async fn send(
        &self,
        mailbox: &ProviderMailboxId,
        message: &OutgoingMessage,
        idempotency_key: Uuid,
    ) -> Result<SentMessage, ProviderError> {
        let body = SendBody {
            to: &message.to,
            cc: &message.cc,
            subject: &message.subject,
            text_body: &message.text_body,
        };
        let path = format!("/v1/inboxes/{}/messages", segment(&mailbox.0));
        let sent: SendResult = data(
            self.request(Method::POST, &path)
                .header("Idempotency-Key", idempotency_key.to_string())
                .json(&body),
            Operation::Send,
        )
        .await?;
        Ok(SentMessage {
            id: ProviderMessageId(sent.message_id),
            thread_id: sent.thread_id,
        })
    }

    #[tracing::instrument(name = "agent_mailbox.deadsimple.reply", skip_all, err)]
    async fn reply(
        &self,
        mailbox: &ProviderMailboxId,
        message: &ProviderMessageId,
        reply: &ReplyMessage,
        idempotency_key: Uuid,
    ) -> Result<SentMessage, ProviderError> {
        let path = format!(
            "/v1/inboxes/{}/messages/{}/reply",
            segment(&mailbox.0),
            segment(&message.0)
        );
        let sent: SendResult = data(
            self.request(Method::POST, &path)
                .header("Idempotency-Key", idempotency_key.to_string())
                .json(&ReplyBody {
                    text_body: &reply.text_body,
                }),
            Operation::Send,
        )
        .await?;
        Ok(SentMessage {
            id: ProviderMessageId(sent.message_id),
            thread_id: sent.thread_id,
        })
    }
}

#[derive(Deserialize)]
struct ListedInbox {
    inbox_id: String,
    #[serde(default)]
    tags: Vec<String>,
    created_at: Option<chrono::DateTime<chrono::Utc>>,
    #[serde(default, deserialize_with = "count")]
    message_count: Option<u64>,
}

/// A count the provider sends as a number or, since December 2026, as a
/// numeric string. It is display-only, so anything else reads as unknown
/// rather than failing the whole listing.
fn count<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<Option<u64>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Count {
        Number(u64),
        Text(String),
        Other(serde::de::IgnoredAny),
    }
    Ok(match Option::<Count>::deserialize(deserializer)? {
        Some(Count::Number(count)) => Some(count),
        Some(Count::Text(text)) => text.trim().parse().ok(),
        Some(Count::Other(_)) | None => None,
    })
}

#[derive(Deserialize)]
struct InboxList {
    inboxes: Vec<ListedInbox>,
    cursor: Option<String>,
}

/// Most inbox pages one listing reads.
const MAX_INBOX_PAGES: u8 = 20;

impl MailboxInventory for DeadSimple {
    #[tracing::instrument(
        name = "agent_mailbox.deadsimple.list_inboxes",
        skip_all,
        fields(agent_mailbox.mailbox_count = tracing::field::Empty),
        err
    )]
    async fn mailboxes(&self) -> Result<Vec<ProviderMailbox>, ProviderError> {
        let mut mailboxes = Vec::new();
        let mut cursor: Option<String> = None;
        let mut complete = false;
        for _ in 0..MAX_INBOX_PAGES {
            let mut request = self
                .request(Method::GET, "/v1/inboxes")
                .query(&[("limit", "100")]);
            if let Some(cursor) = &cursor {
                request = request.query(&[("cursor", cursor.as_str())]);
            }
            let page: InboxList = data(request, Operation::Other).await?;
            mailboxes.extend(page.inboxes.into_iter().map(|inbox| {
                ProviderMailbox {
                    id: ProviderMailboxId(inbox.inbox_id),
                    owner: inbox
                        .tags
                        .iter()
                        .find_map(|tag| tag.strip_prefix(OWNER_TAG_PREFIX))
                        .map(str::to_owned),
                    created_at: inbox.created_at,
                    message_count: inbox.message_count,
                }
            }));
            match page.cursor {
                Some(next) => cursor = Some(next),
                None => {
                    complete = true;
                    break;
                }
            }
        }
        if !complete {
            tracing::warn!(
                agent_mailbox.mailbox_count = mailboxes.len(),
                "the provider lists more mailboxes than one listing reads; the rest are left out"
            );
        }
        tracing::Span::current().record("agent_mailbox.mailbox_count", mailboxes.len());
        Ok(mailboxes)
    }
}
