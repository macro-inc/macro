//! Shared reads: the one addition artifacts make to the permissions model.
//! An artifact's recorded owner shares the answer of a saved query with
//! everyone who can open the artifact, whether or not they can open the
//! database behind it.
//!
//! - A version declares a read by name and saved query; that shares nothing.
//!   The read waits until the owner approves it, and a changed declaration
//!   waits again while the approved query keeps serving.
//! - Approval runs the query with the owner's access, which needs Owner on
//!   its database, and stores the answer. Viewers, and public-link visitors,
//!   are only ever served that stored answer.
//! - A kept-up-to-date read is re-run as its approver on a schedule, on the
//!   owner's request and when its database changes; a frozen one never is.
//!   It stops when the approver loses access to the database or leaves the
//!   team they were on, and when the database is deleted.

pub mod api;
pub mod models;
pub mod ports;
pub mod service;
