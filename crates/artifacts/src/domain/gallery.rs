//! The team gallery: artifacts their owners list for their team to find and
//! remix.
//!
//! - Only the artifact's recorded owner, a person in the app, lists it.
//! - Listing shares the artifact with the owner's team at View when the team
//!   had no share of it, and records that it did. Unlisting removes that
//!   share, and only while it is still View: a share the owner set, or
//!   raised since, stays.
//! - The gallery lists a team's listed artifacts that the person asking can
//!   still open and that are not in the trash.

pub mod api;
pub mod models;
pub mod ports;
pub mod service;
