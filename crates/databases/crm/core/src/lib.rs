#![deny(missing_docs)]
// A company merge's commit, spawned by its tests, folds each group's people
// merge and moves pipeline cells through the databases service: its future
// is deep.
#![cfg_attr(test, recursion_limit = "256")]
//! CRM hexagonal architecture crate.
//!
//! Encapsulates CRM-style records (external organizations, their domains and
//! contacts) tracked by a team, using a ports-and-adapters pattern.
//!
//! # Architecture
//!
//! - **domain**: Contains domain models, ports (traits), and the service implementation
//! - **inbound**: Contains adapters for incoming requests (Axum handlers, Kafka)
//! - **outbound**: Contains adapters for external dependencies (PostgreSQL)

/// Domain models for CRM records
pub mod model;

/// Individual mailbox consent and domain exclusions for CRM contributions.
pub mod email_privacy;

/// Bounded rule definitions and audit vocabulary for selected contribution.
pub mod email_rules;

/// Bounded live-rule discovery shared by authoring and email reads.
pub mod email_rule_discovery;

/// A mailbox's recent correspondents by domain, for choosing what to share.
pub mod email_correspondents;
/// Consent-generation storage for policy APIs and background work.
pub mod email_policy;
/// Own-member rule authoring, consent CAS and verified provenance.
pub mod email_policy_api;
/// Bounded asynchronous own-mailbox count previews.
pub mod email_policy_preview;

/// Generation-bound history and live-source reconciliation contracts.
pub mod email_policy_work;

/// Static list of generic/personal email-provider domains to exclude
/// from CRM populate
pub mod generic_email_domains;

/// Persistence port for CRM companies
pub mod companies_repo;
/// Custom company logos and their static-image storage port.
pub mod company_logo;
/// Outbound port for resolving company metadata from a domain
pub mod company_metadata_resolver;
/// The CRM service trait and implementation
pub mod service;
/// The team's default stages for new pipelines, behind `edit_stages_role` for writes.
pub mod stages;

/// Operator-run filing of manual contacts under their email domain's company
pub mod contact_filing;

/// Capability-token receipt wrappers gating per-entity CRM service calls
pub mod auth;

/// Links archived calls to the CRM records of the people on them
#[cfg(feature = "call_link")]
pub mod call_links;

/// Port + domain types for CRM company search (name/domain)
#[cfg(feature = "search")]
pub mod search_repo;
/// The CRM search service trait and implementation
#[cfg(feature = "search")]
pub mod search_service;

/// The CRM records an associated-items query matches against.
pub mod association;
/// Contact listing models shared by Soup and the CRM service.
pub mod contact_listing;
/// CRM CSV files: parsing companies and pipeline entries, and writing exports.
pub mod crm_csv;
/// CSV imports and exports of companies and pipelines, for agents.
pub mod crm_transfer;
/// What each of another CRM's import create requests made: its receipts.
pub mod import_requests;
/// Removing what one mailbox alone added, and the CRM Trash.
pub mod mailbox_removal;
/// Pipeline use cases addressed by record, field name and stage label.
pub mod pipeline_workflows;
/// CRM pipelines and their lifecycle.
pub mod pipelines;
/// Company and contact chip titles, read many at a time.
pub mod previews;
/// Companies, contacts and deal pipelines another CRM's import writes.
pub mod record_import;
/// Merging duplicate companies or contacts into the one that stays.
pub mod record_merge;

/// Telling a record's viewers that its own fields changed.
pub mod record_changes;
/// Owner-only record visibility, eligibility and staged authoring.
pub mod record_visibility;

/// Pipeline outcome and per-amount currency fields.
pub mod pipeline_commercial;

/// Explicit contact field edits.
pub mod contact_update;

/// Adding and removing a company's domains.
pub mod company_domains;
/// The text a Companies search matches, from what a person typed.
pub mod company_search;
/// A person's LinkedIn profile link, as it is stored.
pub(crate) mod contact_linkedin;
/// Contact telephone values and storage port.
pub mod contact_phones;
/// A person's role at their company, as it is stored.
pub(crate) mod contact_role;
