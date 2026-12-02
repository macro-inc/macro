#![deny(missing_docs)]
//! What an agent teammate did: its work log, for its DM's Activity tab.
//!
//! - The teammate writes a `note` when it finishes a piece of work, linked to
//!   its task and the entities it touched; each link must be one it can see.
//! - Code writes system rows: a person taking over or handing back its
//!   computer (the harness), a CAPTCHA it met and a site it signed in to (its
//!   runtime, never the model's tool), and a monthly spending limit reached
//!   (the spending cap, `budget_reached`).
//! - Readers on the teammate's team see its rows newest first; links they
//!   cannot see are left out.
//!
//! # Architecture
//!
//! - **domain**: models, ports and the service.
//! - **outbound**: Postgres (feature `outbound`).
//!
//! The routes live in `agent_harness_service` (`teammates`).

pub mod domain;

#[cfg(feature = "outbound")]
pub mod outbound;
