#![deny(missing_docs)]
//! Part of `documents`: the outbound adapters behind the core's ports: storage, queues and external clients.
//!
//! Outbound adapters for the documents domain.

/// The production adapters behind the document routes and tools.
#[cfg(feature = "ai_tools")]
pub mod adapters;
#[cfg(feature = "ai_tools")]
pub mod convert_word_pdf;
#[cfg(feature = "service")]
pub mod document_sync;

#[cfg(feature = "document_create_adapters")]
pub mod document_bytes_upload;
pub mod docx_live_flag;
pub mod editing_activity;
#[cfg(feature = "ai_tools")]
pub mod editing_worker_client;
/// Statements an import runs on its own Pending document copies inside the
/// import's transaction.
pub mod import_copies;
#[cfg(feature = "ai_tools")]
pub mod lexical_comment_marks;
#[cfg(feature = "markdown_init")]
pub mod markdown_init;
#[cfg(feature = "document_create_adapters")]
pub mod mention_tracker;
pub mod pg_document_repo;
pub mod pg_released_attachments;
pub mod pg_task_creation_leases;
#[cfg(feature = "ai_tools")]
pub mod s3_document_files;
pub mod s3_markdown_source;
pub mod s3_upload_url;
pub mod s3_utf8_object_reader;
pub mod scan_state_file;
#[cfg(feature = "ai_tools")]
pub mod static_file_images;
pub mod sync_service_probe;

#[cfg(feature = "purge")]
pub mod document_purge;

pub mod markdown_text;

/// Runtime signing-mode adapter.
pub mod signing_mode;

/// Owned document port adapters for existing client handles.
pub mod clients;
