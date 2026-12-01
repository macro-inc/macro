//! The timer that fires when a task's due or start date arrives.
//!
//! Property events keep a table of the task dates still ahead
//! ([`domain::schedule`]); a sweep claims each one as it comes due, checks it
//! against the task as it stands, and hands it to the [`domain::ports::FiringHandler`]
//! the host composes ([`domain::sweep`]): today routines' "Task is due" and
//! "Task starts" triggers.
#![deny(missing_docs)]

pub mod domain;
pub mod inbound;
pub mod outbound;
