//! Live fan-out of `macro.agent_mail` hints to subscribers on this process,
//! keyed by agent. Hints carry message ids only and grant nothing: the
//! GraphQL subscription re-reads each id as its subscriber through
//! `team_agents`' oversight. No composition root; starts no tasks itself.
#![deny(missing_docs)]

pub mod domain;
#[cfg(feature = "kafka")]
pub mod outbound;
