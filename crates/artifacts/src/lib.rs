#![deny(missing_docs)]
//! Artifacts: HTML pages an agent writes and publishes as Macro documents.
//! An artifact is a `Document` with file type `artifact` whose content is a
//! list of immutable versions; each version's files are served from an origin
//! of the artifact's own inside a frame Macro controls.
//!
//! See `docs/architecture/artifacts.md`.

pub mod domain;

#[cfg(feature = "inbound")]
pub mod inbound;

#[cfg(feature = "outbound")]
pub mod outbound;
