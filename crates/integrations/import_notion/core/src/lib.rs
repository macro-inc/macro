#![deny(missing_docs)]
//! Notion import models, read ports, inventory policy, and database-cell mapping.
//!
//! [`ports::NotionApi`] supplies the read operations used by the inventory.

/// Database placements and source resolution for import review.
pub mod databases;
pub mod inventory;
pub mod macro_cells;
pub mod model;
pub mod ports;
/// Notion saved-view models and translation.
pub mod views;
