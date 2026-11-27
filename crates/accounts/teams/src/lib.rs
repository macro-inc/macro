#![deny(missing_docs)]
//! Facade over the split `teams` crates, kept so imports such as
//! `teams::domain::...` keep working. New code should depend on the layer it
//! needs:
//! - `teams_core`: the domain: models, ports and services. No I/O.
//! - `teams_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `teams_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain module contains the domain logic for teams
mod sdk_domain;

/// Domain contracts and the existing concrete SDK model bindings.
pub mod domain {
    pub use crate::sdk_domain::*;

    /// Team service functions and constructors with the existing SDK binding.
    #[cfg(feature = "ports")]
    pub mod team_service {
        pub use crate::sdk_service::TeamServiceImpl;
        pub use teams_core::team_service::*;
    }
}

#[doc(hidden)]
#[cfg(feature = "ports")]
pub mod sdk_service;

/// The inbound module contains the inbound adapters for teams
#[cfg(any(feature = "inbound", feature = "ai_tools"))]
pub use teams_inbound as inbound;

/// The outbound module contains the outbound logic for teams
#[cfg(feature = "outbound")]
pub use teams_outbound as outbound;

/// The exact SDK identifier binding used by the compatibility facade.
pub use stripe_sdk_types::StripeSdk;
