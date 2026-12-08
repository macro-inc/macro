//! One durable, ordered log per agent teammate of the server-side events
//! that wake it. A producer emits a [`event::TeammateEvent`] with a
//! [`ports::TeammateEventWriter`] inside the transaction that changes
//! its own state; when the kind wakes, the same transaction asks for the
//! agent's computer to wake. The computer pulls the log by cursor and acks
//! what it handled.
#![deny(missing_docs)]

pub mod error;
pub mod event;
pub mod models;
pub mod plan;
pub mod policy;
pub mod ports;
pub mod service;
