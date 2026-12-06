#![deny(missing_docs)]
//! Agent approvals: an agent teammate asks the people in a channel to approve
//! one dangerous action (a payment, a deletion, accepting terms...), an
//! addressed person approves or declines on the request's card, and the agent
//! spends an approval once, right before acting. Hosted by
//! document_storage_service.

pub mod domain;
pub mod inbound;
pub mod outbound;
