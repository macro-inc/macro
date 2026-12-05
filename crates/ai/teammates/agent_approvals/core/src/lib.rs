#![deny(missing_docs)]
//! Agent approvals: an agent teammate asks the people in a channel to approve
//! one dangerous action (a payment, a deletion, accepting terms...), an
//! addressed person approves or declines on the request's card, and the agent
//! spends an approval once, right before acting. Hosted by
//! document_storage_service; the routes are `agent_approvals_inbound` and the
//! storage and publishing `agent_approvals_outbound`.

/// Models.
pub mod models;
/// Ports.
pub mod ports;
/// Use cases.
pub mod service;
