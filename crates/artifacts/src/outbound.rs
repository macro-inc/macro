//! Adapters: Postgres versions, records and shared reads, S3 files, the
//! rollout flag and the databases domain service.

pub mod flagged_rollout;
pub mod pg_records;
pub mod pg_shared_reads;
pub mod pg_versions;
pub mod s3_objects;
pub mod service_databases;
