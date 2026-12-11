//! Part of `email`: the domain: models, ports and services. No I/O.

// Not every feature set uses `test_visible!`.
#[allow(unused_imports)]
#[macro_use]
extern crate test_visibility;

/// Event-to-activity mappings for this domain.
pub mod activity;
#[cfg(feature = "calendar_invitations")]
pub mod calendar_invitation_parser;
/// Mail's Draft reply: Macro's reply drafts, written on a click or ahead of time.
pub mod draft_reply;
#[cfg(feature = "calendar_invitations")]
pub mod event_forward;
pub mod events;
pub mod focus;
pub mod followup;
pub mod forwarded_attachments;
#[cfg(feature = "calendar_invitations")]
pub mod invitation_extraction;
#[cfg(feature = "calendar_invitations")]
pub mod invitation_import;
#[cfg(feature = "calendar_invitations")]
pub mod invitation_resolution;
#[cfg(feature = "calendar_invitations")]
pub mod invitations;
#[cfg(feature = "mailbox")]
pub mod mailbox;
pub mod markdown_body;
/// Current, authorized stored bodies for one email message.
pub mod message_body;
/// Optimistic message-label batches and provider-write compensation.
pub mod message_labels;
/// Synced message and thread reads with their legacy access and pagination policies.
#[cfg(feature = "mailbox")]
pub mod message_reads;
pub mod models;
pub mod read_receipts;
/// A user's newest inbox messages, read straight from the providers.
#[cfg(feature = "mailbox")]
pub mod recent_inbox;
pub mod senders;
pub mod shared_thread_replies;

pub mod assembler;
pub mod ports;
pub mod scheduled;
pub mod scheduled_delivery;
pub mod send_attempt;
pub mod service;

pub mod draft_attachments;

pub mod attachment_cleanup;

#[cfg(feature = "mailbox")]
pub mod attachment_access;

/// Authorized original-source (`.eml`) reads of synced messages.
#[cfg(feature = "mailbox")]
pub mod message_source;

/// Provider-neutral mailbox connection entitlements.
pub mod inbox_entitlement;

/// The token that binds finishing an inbox connect to the browser that consented.
pub mod inbox_link_completion;

/// Atomic sender changes and retirement of the original draft.
#[cfg(feature = "mailbox")]
pub mod draft_transfer;

/// Signature preparation and settings-patch policy.
#[cfg(feature = "mailbox")]
pub mod signature_settings;

/// Backfill-job access, cancellation, and initialization publication.
#[cfg(feature = "mailbox")]
pub mod backfill_jobs;

/// CRM contact population on its own queue, one population per mailbox at a time.
#[cfg(feature = "mailbox")]
pub mod crm_population;

/// Nightly CRM candidate cleanup and delivery disposition.
#[cfg(feature = "mailbox")]
pub mod crm_cleanup;

#[cfg(any(test, feature = "test-utils"))]
#[doc(hidden)]
#[allow(missing_docs)]
pub mod telemetry_capture;

/// Conversions from email models into their Soup wire shapes.
pub mod soup;
pub mod trace_context;
