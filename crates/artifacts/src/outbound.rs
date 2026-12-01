//! Adapters: Postgres versions, shared reads, consents and pins, S3 files,
//! the credential limit and the rollout flag.

pub mod credential_limiter;
pub mod flagged_rollout;
pub mod pg_runtime;
pub mod pg_shared_reads;
pub mod pg_versions;
pub mod s3_objects;
