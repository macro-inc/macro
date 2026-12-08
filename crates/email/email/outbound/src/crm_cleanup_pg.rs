//! `crm_cleanup_jobs` and `crm_cleanup_candidates`: the statements behind the
//! core's `crm_cleanup` ports, which the CRM cleanup worker and the message
//! deletion paths run.

pub mod candidates;
pub mod job;
