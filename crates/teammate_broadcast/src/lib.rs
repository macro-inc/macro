//! Emergency broadcasts to agent teammates.
//!
//! Each file added to the repository's `teammates/broadcasts/` on main is
//! sent by CI, once per file id, as a notice (text every matching teammate
//! must read now), a stop (no work, no model calls, no wake) or a resume.
//! Each matching teammate gets a delivery it pulls and acknowledges, so the
//! audit shows who has it. A stop is a standing rule: the newest stop or
//! resume that matches a teammate decides whether it is stopped, including
//! a teammate created or woken after it was sent.
//!
//! # Architecture
//!
//! - **domain**: models, the repository port, and the service
//! - **outbound**: PostgreSQL storage

#![deny(missing_docs)]

pub mod domain;
pub mod outbound;
