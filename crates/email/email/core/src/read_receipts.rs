//! Per-inbox open tracking, on by default: a per-message pixel added at provider delivery.
//!
//! Opens are approximate. Image proxies and privacy features fetch pixels on
//! delivery, and clients that block images never fetch them.

use chrono::{DateTime, Utc};
use entity_access_core::models::{EntityAccessReceipt, EntityType, ViewAccessLevel};
use lol_html::{HtmlRewriter, Settings, element};
use macro_user_id::user_id::MacroUserIdStr;
use rand::Rng;
use rootcause::Report;
use std::future::Future;
use uuid::Uuid;

#[cfg(test)]
mod test;

/// Path of the public pixel route, relative to the email service base URL.
pub const PIXEL_PATH: &str = "/opens/";
/// Repeat fetches inside this window count as one open; clients often load an image twice.
const OPEN_DEBOUNCE_SECS: i64 = 5;
/// Upper bound on receipts returned for one thread.
pub const MAX_THREAD_RECEIPTS: i64 = 200;
/// A bounded page of detailed receipt activity.
pub const READ_RECEIPT_PAGE_SIZE: usize = 50;
const TOKEN_BYTES: usize = 32;
/// Base64url without padding of [`TOKEN_BYTES`].
const TOKEN_LEN: usize = 43;

/// A coarse device hint; proxies and ambiguous clients reveal no device.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, utoipa::ToSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum ReadReceiptDevice {
    /// A recognizable desktop client.
    Computer,
    /// A recognizable phone client.
    Phone,
    /// No reliable device hint, including tablets and image proxies.
    Unknown,
}

/// What the image request tells us, never proof that a person read the message.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, utoipa::ToSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum ReadReceiptSource {
    /// An image request that may have been caused by a person opening the message.
    Image,
    /// A known proxy or automated image fetch.
    Proxy,
    /// A message visibly opened by an authenticated person in Macro.
    Macro,
}

/// Minimal request metadata. Raw user agents and IP addresses are never retained.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReadReceiptRequest {
    /// Coarse client hint.
    pub device: ReadReceiptDevice,
    /// Whether a recognizable intermediary fetched the image.
    pub source: ReadReceiptSource,
}

impl ReadReceiptRequest {
    /// Classify only recognizable hints. A proxy's browser-like agent describes
    /// its server, so proxy detection must run before device detection.
    pub fn from_user_agent(user_agent: Option<&str>) -> Self {
        let agent = user_agent.unwrap_or_default().to_ascii_lowercase();
        let proxy = [
            "googleimageproxy",
            "macroimageproxy",
            "yahoo-mail",
            "yahoocachesystem",
            "bingpreview",
            "prefetch",
            "crawler",
            "bot",
        ]
        .iter()
        .any(|marker| agent.contains(marker));
        if proxy {
            return Self {
                device: ReadReceiptDevice::Unknown,
                source: ReadReceiptSource::Proxy,
            };
        }

        let device =
            if agent.contains("ipad") || (agent.contains("android") && !agent.contains("mobile")) {
                ReadReceiptDevice::Unknown
            } else if agent.contains("iphone")
                || agent.contains("windows phone")
                || (agent.contains("android") && agent.contains("mobile"))
            {
                ReadReceiptDevice::Phone
            } else if agent.contains("windows nt")
                || agent.contains("macintosh")
                || agent.contains("x11")
            {
                ReadReceiptDevice::Computer
            } else {
                ReadReceiptDevice::Unknown
            };
        Self {
            device,
            source: ReadReceiptSource::Image,
        }
    }
}

/// Unguessable pixel token: URL-path-safe base64url without padding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadReceiptToken(String);

impl ReadReceiptToken {
    /// A fresh random token.
    pub fn generate() -> Self {
        use base64::Engine;
        let mut bytes = [0_u8; TOKEN_BYTES];
        rand::rng().fill_bytes(&mut bytes);
        Self(base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes))
    }

    /// Accept only the shape [`Self::generate`] produces.
    pub fn parse(raw: &str) -> Option<Self> {
        (raw.len() == TOKEN_LEN
            && raw
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'))
        .then(|| Self(raw.to_owned()))
    }

    /// The token as stored and embedded in the pixel URL.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Absolute URL every Macro pixel starts with, e.g. `https://gateway.macro.com/email/opens/`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PixelUrlPrefix(String);

impl PixelUrlPrefix {
    /// Only our actual image URLs authorize an event; text and links do not.
    fn token_in_html(&self, html: &str) -> Result<Option<ReadReceiptToken>, Report> {
        let mut token = None;
        let mut rewriter = HtmlRewriter::new(
            Settings {
                element_content_handlers: vec![element!("img[src]", |element| {
                    if token.is_none() {
                        token = element.get_attribute("src").and_then(|src| {
                            src.strip_prefix(&self.0).and_then(ReadReceiptToken::parse)
                        });
                    }
                    Ok(())
                })],
                ..Settings::default()
            },
            |_: &[u8]| {},
        );
        rewriter.write(html.as_bytes())?;
        rewriter.end()?;
        Ok(token)
    }

    /// Build from the email service's public base URL.
    pub fn new(email_service_base: &str) -> Self {
        Self(format!(
            "{}{PIXEL_PATH}",
            email_service_base.trim_end_matches('/')
        ))
    }

    /// The prefix as a string, for clients that hide Macro's own pixels.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    fn url(&self, token: &ReadReceiptToken) -> String {
        format!("{}{}", self.0, token.as_str())
    }
}

/// Open state of one tracked, sent message.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, utoipa::ToSchema)]
pub struct MessageReadReceipt {
    /// The tracked message.
    pub message_id: Uuid,
    /// Counted pixel fetches.
    pub open_count: u32,
    /// First counted fetch.
    pub first_opened_at: Option<DateTime<Utc>>,
    /// Latest counted fetch.
    pub last_opened_at: Option<DateTime<Utc>>,
    /// Approximate fetches recorded before detailed history was available.
    pub historical_open_count: u32,
}

/// One observed image load. Its timestamp is not a verified human read time.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, utoipa::ToSchema)]
pub struct ReadReceiptEvent {
    /// Stable event identity and pagination tiebreaker.
    pub id: Uuid,
    /// Sent message carrying the tracking image.
    pub message_id: Uuid,
    /// Time the tracking request reached the service.
    pub observed_at: DateTime<Utc>,
    /// Coarse device hint, if the request exposes one.
    pub device: ReadReceiptDevice,
    /// Whether an intermediary is known to have fetched the image.
    pub source: ReadReceiptSource,
    /// Authenticated reader; anonymous image fetches never infer an identity.
    pub user_id: Option<Uuid>,
    /// Current display name, falling back to the authenticated account address.
    pub reader_name: Option<String>,
}

/// Recent activity with the existing thread destination and display name.
#[derive(Debug, Clone, serde::Serialize, utoipa::ToSchema)]
pub struct RecentReadReceipt {
    /// The image load.
    pub event: ReadReceiptEvent,
    /// Thread to open from Mail's activity list.
    pub thread_id: Uuid,
    /// Inbox that owns the sent message.
    pub link_id: Uuid,
}

/// Stable keyset position, ordered newest first.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, utoipa::ToSchema)]
pub struct ReadReceiptCursor {
    /// Time of the last event on the preceding page.
    pub observed_at: DateTime<Utc>,
    /// Tiebreaker for events with the same timestamp.
    pub id: Uuid,
}

/// A page of per-message image loads.
#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct ReadReceiptEventPage {
    /// Events ordered newest first.
    pub events: Vec<ReadReceiptEvent>,
    /// Present only when another page exists.
    pub next_cursor: Option<ReadReceiptCursor>,
}

/// A page of activity across accessible sending inboxes.
#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct RecentReadReceiptPage {
    /// Events and their thread destinations.
    pub events: Vec<RecentReadReceipt>,
    /// Present only when another page exists.
    pub next_cursor: Option<ReadReceiptCursor>,
}

/// Failures of the thread read path.
#[derive(Debug, thiserror::Error)]
pub enum ReadReceiptError {
    /// The receipt carries no user identity.
    #[error("authentication required")]
    Unauthorized,
    /// Persistence failed.
    #[error("internal error")]
    Internal(Report),
}

impl From<Report> for ReadReceiptError {
    fn from(report: Report) -> Self {
        Self::Internal(report)
    }
}

/// Stored received message used to verify authenticated attribution.
pub struct ReadReceiptMessage {
    /// Inbox holding the received copy; only its owner or delegate can be the reader.
    pub link_id: Uuid,
    /// Sanitized source containing the tracking image.
    pub html: String,
    /// RFC Message-ID, shared by the sent and received copies.
    pub global_id: String,
}

/// The image token and message identity must both identify the tracked message.
pub struct ReadReceiptTarget {
    /// Opaque token from the stored received body.
    pub token: ReadReceiptToken,
    /// Identity of the received copy, not an ancestor quoted inside it.
    pub global_id: String,
}

/// Persisted facts for open tracking.
pub trait ReadReceiptRepository: Send + Sync + 'static {
    /// Stored body of an authorized received message, excluding sent/draft copies.
    fn received_html(
        &self,
        thread_id: Uuid,
        message_id: Uuid,
    ) -> impl Future<Output = Result<Option<ReadReceiptMessage>, Report>> + Send;
    /// Record an authenticated reader, rejecting the sender's own inboxes.
    fn record_authenticated(
        &self,
        target: &ReadReceiptTarget,
        viewer: &MacroUserIdStr<'_>,
        sender_inboxes: &[Uuid],
        at: DateTime<Utc>,
        debounce_after: DateTime<Utc>,
        device: ReadReceiptDevice,
    ) -> impl Future<Output = Result<bool, Report>> + Send;
    /// Whether the inbox has tracking on; a missing settings row means yes.
    fn tracking_enabled(&self, link_id: Uuid) -> impl Future<Output = Result<bool, Report>> + Send;
    /// Store `candidate` unless the message already has a token; return the stored token.
    fn message_token(
        &self,
        message_id: Uuid,
        candidate: &ReadReceiptToken,
    ) -> impl Future<Output = Result<ReadReceiptToken, Report>> + Send;
    /// Count an open at `at` for a sent message, unless its last counted open is
    /// after `debounce_after`. Returns whether an open was counted.
    fn record_open(
        &self,
        token: &ReadReceiptToken,
        at: DateTime<Utc>,
        debounce_after: DateTime<Utc>,
        request: ReadReceiptRequest,
    ) -> impl Future<Output = Result<bool, Report>> + Send;
    /// The user's own and delegated inboxes.
    fn accessible_inboxes(
        &self,
        user: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Vec<Uuid>, Report>> + Send;
    /// Receipts of sent messages in the thread that belong to `link_ids`, newest first.
    fn thread_receipts(
        &self,
        thread_id: Uuid,
        limit: i64,
    ) -> impl Future<Output = Result<Vec<MessageReadReceipt>, Report>> + Send;
    /// Bounded history for a message in the authorized thread and inboxes.
    fn message_events(
        &self,
        thread_id: Uuid,
        message_id: Uuid,
        before: Option<&ReadReceiptCursor>,
        limit: i64,
    ) -> impl Future<Output = Result<Vec<ReadReceiptEvent>, Report>> + Send;
    /// Bounded recent events in the viewer's inboxes, newest first.
    fn recent_events(
        &self,
        link_ids: &[Uuid],
        before: Option<&ReadReceiptCursor>,
        limit: i64,
    ) -> impl Future<Output = Result<Vec<RecentReadReceipt>, Report>> + Send;
}

/// Open tracking policy shared by every delivery path and the read API.
#[derive(Debug, Clone)]
pub struct ReadReceiptService<R> {
    repo: R,
    prefix: PixelUrlPrefix,
}

impl<R: ReadReceiptRepository> ReadReceiptService<R> {
    /// Construct with the repository adapter and the public pixel URL prefix.
    pub fn new(repo: R, prefix: PixelUrlPrefix) -> Self {
        Self { repo, prefix }
    }

    /// The HTML body to hand the provider. Macro pixels quoted from earlier
    /// messages are always removed so a reply never reports opens of its
    /// ancestors. When the inbox has tracking on, this message's pixel is appended.
    /// Plain-text-only messages are not tracked, and tracking failures never
    /// block delivery.
    #[tracing::instrument(skip(self, html), fields(tracked = tracing::field::Empty))]
    pub async fn tracked_html(
        &self,
        link_id: Uuid,
        message_id: Uuid,
        html: Option<&str>,
    ) -> Option<String> {
        let stripped = self.untracked_html(html)?;
        let token = async {
            if !self.repo.tracking_enabled(link_id).await? {
                return Ok(None);
            }
            self.repo
                .message_token(message_id, &ReadReceiptToken::generate())
                .await
                .map(Some)
        }
        .await
        .inspect_err(|error: &Report| {
            tracing::warn!(error = ?error, "read receipt unavailable; sending untracked");
        })
        .ok()
        .flatten();
        tracing::Span::current().record("tracked", token.is_some());
        Some(match token {
            Some(token) => append_pixel(&stripped, &self.prefix.url(&token)),
            None => stripped,
        })
    }

    /// The HTML body with any Macro pixel removed, for drafts that are not being sent.
    pub fn untracked_html(&self, html: Option<&str>) -> Option<String> {
        html.map(|html| strip_pixels(html, &self.prefix))
    }

    /// Count a pixel fetch. Malformed, unknown, and unsent tokens are ignored
    /// so the public route reveals nothing about the token.
    #[tracing::instrument(skip_all, fields(counted = tracing::field::Empty), err)]
    pub async fn record_open(
        &self,
        raw_token: &str,
        request: ReadReceiptRequest,
    ) -> Result<(), Report> {
        let Some(token) = ReadReceiptToken::parse(raw_token) else {
            return Ok(());
        };
        let now = Utc::now();
        let counted = self
            .repo
            .record_open(
                &token,
                now,
                now - chrono::Duration::seconds(OPEN_DEBOUNCE_SECS),
                request,
            )
            .await?;
        tracing::Span::current().record("counted", counted);
        Ok(())
    }

    /// The caller cannot supply a reader or token: both come from authenticated
    /// access and the stored message. Opening sent copies never counts.
    #[tracing::instrument(skip_all, err, fields(message_id = %message_id, counted = tracing::field::Empty))]
    pub async fn record_authenticated(
        &self,
        receipt: EntityAccessReceipt<ViewAccessLevel>,
        message_id: Uuid,
        request: ReadReceiptRequest,
    ) -> Result<(), ReadReceiptError> {
        let thread_id = receipt_thread(&receipt)?;
        let viewer = receipt
            .get_authenticated_user()
            .map_err(|_| ReadReceiptError::Unauthorized)?;
        let Some(message) = self.repo.received_html(thread_id, message_id).await? else {
            return Ok(());
        };
        let Some(token) = self.prefix.token_in_html(&message.html)? else {
            return Ok(());
        };
        let inboxes = self.repo.accessible_inboxes(viewer).await?;
        if !inboxes.contains(&message.link_id) {
            return Err(ReadReceiptError::Unauthorized);
        }
        let now = Utc::now();
        let counted = self
            .repo
            .record_authenticated(
                &ReadReceiptTarget {
                    token,
                    global_id: message.global_id,
                },
                viewer,
                &inboxes,
                now,
                now - chrono::Duration::seconds(OPEN_DEBOUNCE_SECS),
                request.device,
            )
            .await?;
        tracing::Span::current().record("counted", counted);
        Ok(())
    }

    /// Current thread access authorizes its receipts, including shared threads.
    #[tracing::instrument(skip_all, err)]
    pub async fn thread_receipts(
        &self,
        receipt: EntityAccessReceipt<ViewAccessLevel>,
    ) -> Result<Vec<MessageReadReceipt>, ReadReceiptError> {
        let thread_id = receipt_thread(&receipt)?;
        Ok(self
            .repo
            .thread_receipts(thread_id, MAX_THREAD_RECEIPTS)
            .await?)
    }

    /// Detailed history requires current access to the same thread as totals.
    #[tracing::instrument(skip_all, err, fields(message_id = %message_id))]
    pub async fn message_events(
        &self,
        receipt: EntityAccessReceipt<ViewAccessLevel>,
        message_id: Uuid,
        before: Option<&ReadReceiptCursor>,
    ) -> Result<ReadReceiptEventPage, ReadReceiptError> {
        let thread_id = receipt_thread(&receipt)?;
        let mut events = self
            .repo
            .message_events(
                thread_id,
                message_id,
                before,
                READ_RECEIPT_PAGE_SIZE as i64 + 1,
            )
            .await?;
        let has_more = events.len() > READ_RECEIPT_PAGE_SIZE;
        events.truncate(READ_RECEIPT_PAGE_SIZE);
        let next_cursor = events
            .last()
            .filter(|_| has_more)
            .map(|event| ReadReceiptCursor {
                observed_at: event.observed_at,
                id: event.id,
            });
        Ok(ReadReceiptEventPage {
            events,
            next_cursor,
        })
    }

    /// List only owned/delegated inboxes. Requested inbox ids can narrow access,
    /// never grant it; an explicitly empty selection returns no activity.
    #[tracing::instrument(skip_all, err)]
    pub async fn recent_events(
        &self,
        viewer: &MacroUserIdStr<'_>,
        selected_inboxes: Option<&[Uuid]>,
        before: Option<&ReadReceiptCursor>,
    ) -> Result<RecentReadReceiptPage, ReadReceiptError> {
        let mut inboxes = self.repo.accessible_inboxes(viewer).await?;
        if let Some(selected) = selected_inboxes {
            inboxes.retain(|id| selected.contains(id));
        }
        let mut events = self
            .repo
            .recent_events(&inboxes, before, READ_RECEIPT_PAGE_SIZE as i64 + 1)
            .await?;
        let has_more = events.len() > READ_RECEIPT_PAGE_SIZE;
        events.truncate(READ_RECEIPT_PAGE_SIZE);
        let next_cursor = events
            .last()
            .filter(|_| has_more)
            .map(|item| ReadReceiptCursor {
                observed_at: item.event.observed_at,
                id: item.event.id,
            });
        Ok(RecentReadReceiptPage {
            events,
            next_cursor,
        })
    }
}

fn receipt_thread(
    receipt: &EntityAccessReceipt<ViewAccessLevel>,
) -> Result<Uuid, ReadReceiptError> {
    if receipt.entity().entity_type != EntityType::EmailThread || receipt.acting_user_id().is_none()
    {
        return Err(ReadReceiptError::Unauthorized);
    }
    Uuid::parse_str(&receipt.entity().entity_id)
        .map_err(|error| rootcause::report!("invalid thread id: {error}").into())
}

fn pixel_tag(url: &str) -> String {
    format!(
        r#"<img src="{url}" width="1" height="1" alt="" style="display:block;width:1px;height:1px;border:0;margin:0;padding:0" />"#
    )
}

/// Insert the pixel before the closing `</body>`, or append it to a fragment.
pub(crate) fn append_pixel(html: &str, url: &str) -> String {
    let pixel = pixel_tag(url);
    match html.to_ascii_lowercase().rfind("</body>") {
        Some(at) => format!("{}{pixel}{}", &html[..at], &html[at..]),
        None => format!("{html}{pixel}"),
    }
}

/// Remove every `<img>` whose source is a Macro pixel; any other content is untouched.
pub(crate) fn strip_pixels(html: &str, prefix: &PixelUrlPrefix) -> String {
    if !html.contains(prefix.as_str()) {
        return html.to_owned();
    }
    let selector = format!(r#"img[src^="{}"]"#, prefix.as_str());
    let mut output = Vec::with_capacity(html.len());
    let mut rewriter = HtmlRewriter::new(
        Settings {
            element_content_handlers: vec![element!(selector.as_str(), |el| {
                el.remove();
                Ok(())
            })],
            ..Settings::default()
        },
        |chunk: &[u8]| output.extend_from_slice(chunk),
    );
    if rewriter.write(html.as_bytes()).is_err() || rewriter.end().is_err() {
        return html.to_owned();
    }
    String::from_utf8(output).unwrap_or_else(|_| html.to_owned())
}

#[cfg(feature = "mailbox")]
mod outlook {
    use super::{ReadReceiptRepository, ReadReceiptService};
    use crate::mailbox::MailboxError;
    use crate::mailbox::drafts::models::{DraftFile, DraftLease, PreparedDraft};
    use crate::mailbox::drafts::ports::DraftMaterializer;

    /// Adds the read receipt pixel to Outlook drafts that are scheduled to send.
    /// A checkpoint freezes the prepared body per revision and the token is
    /// stable per message, so draft revisions rebuild the same body.
    pub struct ReadReceiptMaterializer<M, R> {
        inner: M,
        receipts: ReadReceiptService<R>,
    }

    impl<M, R> ReadReceiptMaterializer<M, R> {
        /// Wrap the content materializer.
        pub fn new(inner: M, receipts: ReadReceiptService<R>) -> Self {
            Self { inner, receipts }
        }
    }

    impl<M: DraftMaterializer, R: ReadReceiptRepository> DraftMaterializer
        for ReadReceiptMaterializer<M, R>
    {
        async fn prepare_draft(&self, lease: &DraftLease) -> Result<PreparedDraft, MailboxError> {
            let mut prepared = self.inner.prepare_draft(lease).await?;
            if lease.delete_requested {
                return Ok(prepared);
            }
            let message = &mut prepared.request.message;
            message.body_html = if lease.input.send_time.is_some() {
                self.receipts
                    .tracked_html(
                        lease.mailbox.link_id,
                        lease.message_id,
                        message.body_html.as_deref(),
                    )
                    .await
            } else {
                self.receipts.untracked_html(message.body_html.as_deref())
            };
            Ok(prepared)
        }

        async fn draft_file_bytes(
            &self,
            lease: &DraftLease,
            file: &DraftFile,
        ) -> Result<Vec<u8>, MailboxError> {
            self.inner.draft_file_bytes(lease, file).await
        }
    }
}

#[cfg(feature = "mailbox")]
pub use outlook::ReadReceiptMaterializer;
