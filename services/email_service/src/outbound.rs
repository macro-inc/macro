//! Outbound infrastructure adapters.
/// Authentication service call errors shared by the link adapters.
pub mod auth_call;
/// Nightly CRM cleanup effects.
pub mod crm_cleanup;
/// CRM population's pending entries, queue, slots and mailbox reads.
pub mod crm_population;
/// Email-owned invitation extraction.
pub mod invitation_extraction;

/// Draft reply's harness writer and rollout flag.
pub mod draft_reply;
/// Email provider API adapters and composition types.
pub mod email_api;
/// Verified-address IMAP connection reservations.
pub mod imap_connection;
pub mod imap_notifier;
pub mod imap_settings;
/// Frozen content and attachment inputs for durable Outlook draft work.
pub mod mailbox_drafts;
/// Verified mailbox setup storage and authentication adapters.
pub mod mailbox_init;
/// Durable email projections to search, notifications, contacts and storage.
pub mod mailbox_projection;
/// Persistence and provider adapters for scheduled-delivery claims.
pub mod scheduled_delivery;

/// Presigned draft uploads with provider-independent validation.
pub mod draft_attachment_storage;

/// Authorized provider attachment downloads and document storage.
pub mod attachment_access;

pub mod contact_photos;
pub mod inbox_catalog;
pub mod inbox_health;
pub mod inbox_lifecycle;
/// Authorized provider downloads of original message source (`.eml`).
pub mod message_source;

/// Forwarded-attachment persistence facts.
pub mod forwarded_attachments;
pub(crate) mod label_catalog_look;
pub(crate) mod label_rename;
pub mod mailbox_settings;
/// Provider reads of a user's newest inbox messages.
pub mod recent_inbox;

/// Atomic message-label batch persistence and undo.
pub mod message_labels;
/// Stored facts for the legacy message and thread read use cases.
pub mod message_reads;

/// Calendar-domain removal of an authorized inbox's calendar.
pub mod calendar_disconnect;
/// Basic inbox and delegation facts.
pub mod inbox_access;
/// Stored sent-message contacts for an inbox.
pub mod inbox_contacts;
/// The inbox a directory's Gmail or Outlook contacts are recorded under.
pub mod inbox_source;
/// Original legacy operation errors retained across domain ports.
pub mod persistence_error;
/// Stored scheduled drafts for an inbox.
pub mod scheduled_drafts;
/// Existing settings, signature image, and Gmail alias effects.
pub mod signature_settings;

/// Backfill-job persistence and initialization publication.
pub mod backfill_jobs;
pub mod gmail_push;
pub mod inbox_connection;
/// The lock timeout of the writes that connect an inbox.
pub(crate) mod link_lock;
/// File-service and stored attachment deletion.
pub mod sfs_deletion;
/// URL-backed contact photos and self-contact refresh effects.
pub mod sfs_upload;
pub(crate) mod thread_reindex;

/// Link-maintenance persistence, notifications, and temporary physical deletion.
pub(crate) mod link_manager;
