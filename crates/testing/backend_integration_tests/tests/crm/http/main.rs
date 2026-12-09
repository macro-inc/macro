//! Cross-adapter CRM coverage through the real HTTP routes, authorization and storage.

mod company_aliases;
mod company_contacts;
#[path = "../../../../../databases/crm/tests/support/company_test_fixtures.rs"]
mod company_test_fixtures;
mod contact_aliases;
mod email_policy;
mod email_privacy;
#[cfg(feature = "ai_tools")]
mod member_access;
mod multi_inbox;
mod previews;
