//! Shared API models for the Soup feed.

#![deny(missing_docs)]

/// Agent session models for Soup responses.
pub mod agent_session;
/// Calendar event models for Soup responses.
pub mod calendar_event;
/// Call record models for Soup responses.
pub mod call_record;
/// Chat models for Soup responses.
pub mod chat;
/// Channel and channel message models for Soup responses.
pub mod comms;
/// CRM company models for Soup responses.
pub mod crm_company;
/// CRM contact rows.
pub mod crm_contact;
/// Database models for Soup responses.
pub mod database;
/// Database row models for Soup responses.
pub mod database_row;
/// Document models for Soup responses.
pub mod document;
/// Email thread models for Soup responses.
pub mod email_thread;
/// Foreign entity models for Soup responses.
pub mod foreign_entity;
/// Form models for Soup responses.
pub mod form;
/// Paired runtime models for attention feeds.
pub mod harness;
/// Initiative models for Soup responses.
pub mod initiative;
/// Unified Soup feed item model.
pub mod item;
/// Project models for Soup responses.
pub mod project;
/// Property models attached to Soup items.
pub mod properties;
/// Team models for attention feeds.
pub mod team;

pub use properties::SoupProperty;
