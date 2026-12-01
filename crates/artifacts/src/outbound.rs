//! Adapters: Postgres versions and shared reads, S3 files and the rollout flag.

pub mod flagged_rollout;
pub mod pg_shared_reads;
pub mod pg_versions;
pub mod s3_objects;
