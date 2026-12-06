//! Every boundary of the core.
//!
//! - `inbound`: what drives the core. Implemented by the core; called by the
//!   HTTP edge, the scheduler, and tests.
//! - `outbound`: what the core drives. Declared here, implemented by adapters
//!   (reqwest, Postgres, KMS…) in production and by the testkit in tests.
pub mod inbound;
pub mod outbound;
