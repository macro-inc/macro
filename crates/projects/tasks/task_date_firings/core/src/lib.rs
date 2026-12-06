#![deny(missing_docs)]
//! The timer that fires when a task's due or start date arrives.
//!
//! Property events keep a table of the task dates still ahead
//! ([`schedule`]); a sweep claims each one as it comes due, checks it
//! against the task as it stands, and hands it to the [`ports::FiringHandler`]
//! the host composes ([`sweep`]): today routines' "Task is due" and
//! "Task starts" triggers.
//!
//! What a task date firing is, when it fires, and the services that keep and
//! sweep the schedule.

pub mod models;
pub mod ports;
pub mod schedule;
pub mod sweep;

#[cfg(any(test, feature = "test-utils"))]
#[doc(hidden)]
pub mod test_support;
