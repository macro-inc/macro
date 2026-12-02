//! Previews: a picture of an artifact's current page for its card on the
//! Artifacts page, rendered on the server in a headless browser and stored
//! once per version.
//!
//! The page is rendered as its owner, but the render host only lets it read
//! its own database and its shared reads, which everyone who can open the
//! artifact sees through it; anything it would read as a person is refused.
//! So the picture never shows a reader more than the page would.

pub mod api;
pub mod models;
pub mod ports;
pub mod service;
