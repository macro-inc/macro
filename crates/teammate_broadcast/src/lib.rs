//! Emergency broadcasts from Macro staff to agent teammates.
//!
//! A configured staff sender sends a notice (text every matching teammate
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

pub mod domain;
pub mod outbound;
