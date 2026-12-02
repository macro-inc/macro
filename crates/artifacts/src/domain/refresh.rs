//! Refresh from a routine: a page asks a routine its owner approved to run
//! now, at most once per approved gap, so data the routine writes into the
//! artifact's own database is current when someone opens the page.
//!
//! - A version declares a refresh by name, routine and gap; that runs
//!   nothing. It waits until the artifact's recorded owner approves it, and a
//!   changed declaration waits again while the approved one keeps serving.
//! - Approval pins the routine's configuration revision. A newer revision
//!   (anyone with Edit on the routine can change it, and Macro can rewrite
//!   its code) stops refreshes until the owner approves again; the routine's
//!   own triggers carry on.
//! - A request passes the routine nothing. The run starts as the approver,
//!   only while the routine is enabled, and only once the gap has passed
//!   since the routine's latest run, whatever started it.
//! - It stops when the approver no longer owns the routine or the artifact,
//!   or leaves the team they were on at approval.

pub mod api;
pub mod models;
pub mod ports;
pub mod service;
