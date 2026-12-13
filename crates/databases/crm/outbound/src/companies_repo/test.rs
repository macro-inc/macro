//! Test suite for [`super::CompaniesRepositoryImpl`], split by the
//! function under test. Shared seeding / assertion helpers live in
//! [`helpers`]; each sibling module covers one repo method (or one
//! closely-related cluster of methods, e.g. all CRM comment operations
//! in [`comments`]).

pub(crate) mod helpers;

mod activity_property_edges;
mod blocked_domains;
mod company_domains;
mod contact_emails;
mod contact_filing;
mod contact_phones;
mod contact_update;
mod create_company;
mod create_contact;
mod create_private;
mod create_team_contact;
mod default_stages;
mod domain_directory;
mod email_policy;
mod email_privacy;
mod get_company_by_domain;
mod get_company_for_team;
mod get_contact_by_email_for_team;
mod get_contact_detail_for_team;
mod get_contact_for_team;
mod has_depopulate_target;
mod import_team_deletion;
mod link_contact_pairs_with_sources;
mod list_companies_for_soup;
mod list_companies_for_soup_plan;
mod list_company_contacts_page;
mod list_contacts_for_company;
mod list_contacts_for_soup;
mod list_contacts_sharing_addresses;
mod mailbox_removal;
mod member_departure;
#[cfg(feature = "trash_purge")]
mod orphaned_pipeline_entries;
mod personal_emails;
mod populate_contact;
mod population_lifecycle;
mod population_locks;
mod population_scans;
mod record_deletion;
#[cfg(feature = "merge")]
mod record_merge;
mod resolve_association;
mod search_contacts_for_team;
mod selected_email_policy;
mod set_company_hidden;
mod set_company_name;
mod set_contact_hidden;
mod set_contact_linkedin;
mod set_contact_name;
mod set_email_sync;
mod team_crm_enabled;
mod team_settings;
#[cfg(feature = "trash_purge")]
mod trash_purge;
mod visibility_change;

pub(super) use super::ContactWriteGate;
