//! Adapters: Postgres versions, records, shared reads, consents and pins, S3
//! files, the credential limit, the rollout flag and the databases domain
//! service.

pub mod credential_limiter;
pub mod flagged_rollout;
pub mod pg_records;
pub mod pg_routine_grants;
pub mod pg_runtime;
pub mod pg_shared_reads;
pub mod pg_versions;
pub mod s3_objects;
pub mod service_databases;
