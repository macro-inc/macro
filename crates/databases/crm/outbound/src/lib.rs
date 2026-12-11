#![deny(missing_docs)]
// A company merge's commit, spawned by its tests, folds each group's people
// merge and moves pipeline cells through the databases service: its future
// is deep.
#![cfg_attr(test, recursion_limit = "256")]
//! Part of `crm`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// Postgres store linking archived call records to CRM records
#[cfg(feature = "call_link")]
pub mod call_link;
/// Postgres implementation of the companies repository
pub mod companies_repo;
/// Remote rollout gate for selective contribution authoring.
pub mod email_policy;
/// Postgres implementation of the message store's CRM parent reader
#[cfg(feature = "lookup")]
pub mod lookup;
mod member_access;
/// Remote rollout gate for secondary and promoted shared-inbox opt-in.
pub mod multi_inbox;
/// Resolver stub for binaries that don't populate the CRM
pub mod no_op_resolver;
/// Global rollout gate for manual and imported contact phone writes.
pub mod phone_rollout;
/// Postgres implementation of the CRM search repository
#[cfg(feature = "search")]
pub mod search_repo;
/// Remote rollout gate for owner-managed thread-exclusion writes.
pub mod thread_exclusions;
/// Unfurl-backed implementation of the company metadata resolver
pub mod unfurl_resolver;

/// The CRM Trash's expiry.
#[cfg(feature = "trash_purge")]
pub mod crm_trash;

/// Locks on Macro database tables a CRM write changes.
#[cfg(any(feature = "merge", feature = "trash_purge"))]
mod database_locks;

/// Merges across every owner of rows that name the merged records.
#[cfg(feature = "merge")]
pub mod record_merge;

/// Primary-backed record visibility facts and remote rollout.
pub mod record_visibility;

/// Atomic pipeline storage over the databases domain writer.
pub mod pipelines;

/// `crm_import_requests`, the receipts of another CRM's import requests.
mod import_requests;

/// Bounded live rule discovery for readers and owner authoring.
pub mod email_rule_discovery;

#[cfg(test)]
extern crate self as crm_outbound;

#[cfg(test)]
#[path = "../../tests/support/company_test_fixtures.rs"]
mod company_test_fixtures;

#[cfg(test)]
mod test_receipts;

/// Static image storage and safe public-image imports for company logos.
#[cfg(feature = "logo_images")]
pub mod company_logo_images;
