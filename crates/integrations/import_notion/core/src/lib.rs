#![deny(missing_docs)]
//! Notion import models, read ports, inventory policy, and database-cell mapping.
//!
//! [`ports::NotionApi`] supplies the read operations used by the inventory.

pub mod inventory;
pub mod macro_cells;
pub mod model;
pub mod ports;
