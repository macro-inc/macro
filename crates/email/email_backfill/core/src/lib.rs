//! Email backfill jobs: their lifecycle leases, completion outcomes and the
//! store port that holds them. The SQL guards live in the outbound adapter; the
//! reading of a refused lease or completion lives here.
#![deny(missing_docs)]

pub mod lease;
pub mod store;

pub use lease::{
    BackfillCompletion, CompletionAttempt, InitLeaseAttempt, InitLeaseClaim, InitLeaseRenewal,
    InitRenewalAttempt, JobInitState,
};
pub use store::BackfillJobStore;
