//! Part of `email`: the outbound adapters behind the core's ports: storage, queues and external clients.

#[cfg(feature = "outbound")]
mod email_pg_repo;
#[cfg(feature = "http_client")]
mod email_service_http;
#[cfg(feature = "outbound")]
mod focus_pg;
#[cfg(feature = "gmail_senders")]
mod gmail_sender_provider;
#[cfg(feature = "gmail_token")]
mod gmail_token_provider;
#[cfg(feature = "outbound")]
pub mod invitation_pg;
#[cfg(feature = "outbound")]
pub mod read_receipts_pg;
#[cfg(feature = "s3")]
mod s3_draft_attachment_storage;
#[cfg(feature = "outbound")]
mod shared_thread_replies;
/// The SQS adapter for the email domain's message enqueuer port.
#[cfg(feature = "sqs")]
pub mod sqs_enqueuer;

#[cfg(feature = "outbound")]
pub use email_pg_repo::EmailPgRepo;
#[cfg(all(feature = "outbound", feature = "mailbox"))]
pub mod mailbox_pg;
#[cfg(feature = "http_client")]
pub use email_service_http::EmailServiceHttpClient;
#[cfg(feature = "outbound")]
pub use focus_pg::FocusPgRepository;
#[cfg(feature = "gmail_senders")]
pub use gmail_sender_provider::GmailSenderProvider;
#[cfg(feature = "gmail_token")]
pub use gmail_token_provider::GmailTokenProviderImpl;
#[cfg(feature = "s3")]
pub use s3_draft_attachment_storage::S3DraftAttachmentStorage;
#[cfg(feature = "outbound")]
pub use shared_thread_replies::EntityAccessSharedThreadReplies;

/// PostgreSQL statement adapters for label-state rules.
#[cfg(feature = "outbound")]
pub mod label_state_pg;

/// Statement adapters for durable delivery and retained deletion.
#[cfg(all(feature = "outbound", feature = "mailbox"))]
pub mod scheduled_delivery_pg;
