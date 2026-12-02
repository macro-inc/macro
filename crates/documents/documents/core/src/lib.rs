#![deny(missing_docs)]
//! Documents hexagonal architecture crate.
//!
//! Encapsulates document CRUD operations using a ports-and-adapters pattern.
//!
//! # Architecture
//!
//! - **domain**: Contains domain models, ports (traits), and the service implementation
//! - **outbound**: Contains adapters for external dependencies (PostgreSQL)
//! - **inbound**: Contains adapters for incoming requests (Axum handlers)
//!
//! Domain layer: models, ports (trait interfaces), and service implementation.

/// Event-to-activity mappings for this domain.
pub mod activity;
/// The adapters the document routes and tools go through.
#[cfg(feature = "ports")]
pub mod adapters;
/// Edits of markdown documents by instructions, for HTTP callers.
#[cfg(feature = "ai_tools")]
pub mod ai_edit;
#[cfg(feature = "ai_tools")]
pub mod ai_editing;
pub mod branch_name;
#[cfg(feature = "ai_tools")]
pub mod canvas;
/// A document's comment threads, read through the shared message service.
#[cfg(feature = "ai_tools")]
pub mod comments;
pub mod content;
pub mod docx_export;
/// Unified entity-mutation capability impls.
#[cfg(feature = "service")]
pub mod entity_mutation;
pub mod events;
#[cfg(feature = "ports")]
pub mod markdown_backfill;
/// Revision-checked reads and writes of a markdown document's body.
#[cfg(feature = "ai_tools")]
pub mod markdown_body;

#[cfg(feature = "document_create")]
pub mod create;

#[cfg(feature = "document_create")]
pub mod starter;

#[cfg(feature = "ports")]
pub mod upload_finalize;

/// Legacy Office (.doc/.ppt/.xls) upgrades to OpenXML.
#[cfg(feature = "ports")]
pub mod legacy_office_upgrade;

pub mod models;
/// Notion page bodies a document can be created from.
pub mod notion_markdown;
#[cfg(feature = "axum")]
pub mod permission_token;
pub mod response;
/// A skill's one-line routing description.
pub mod skill_description;
/// Comment threads anchored to quoted text, for the tool and HTTP callers.
#[cfg(feature = "ai_tools")]
pub mod text_comment;

/// Permission-scoped spreadsheet inspection, calculation, and mutation.
#[cfg(feature = "ai_tools")]
pub mod spreadsheet;

/// Reading and editing uploaded Word documents through their live copy.
#[cfg(feature = "ai_tools")]
pub mod word_document;

/// Reading and editing PowerPoint presentations with the native engine.
#[cfg(feature = "ai_tools")]
pub mod presentation;

/// Reading Figma designs with the native engine.
#[cfg(feature = "ai_tools")]
pub mod design;

/// Reading Photoshop documents with the native engine.
#[cfg(feature = "ai_tools")]
pub mod photoshop;

/// Reading Illustrator documents with the native engine.
#[cfg(feature = "ai_tools")]
pub mod illustrator;

#[cfg(feature = "ports")]
pub mod ports;

/// Trashing email attachments whose mail is gone.
#[cfg(feature = "ports")]
pub mod released_attachments;

#[cfg(feature = "service")]
pub mod service;

#[cfg(feature = "ports")]
pub mod purge;

/// Current Markdown and extracted text, authorized by document view capability.
#[cfg(feature = "ports")]
pub mod text;
