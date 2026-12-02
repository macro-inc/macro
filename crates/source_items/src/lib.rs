#![deny(missing_docs)]
//! Backfill and audit for the `source_items` listing projection.
//!
//! Triggers installed by the `source_items` migration keep the table equal to what
//! `entity_access`, the item tables and `document_sub_type` say, for every writer. This crate
//! fills rows for items that predate the triggers, checks the table against its inputs, and
//! reports the state an operator checks between the rollout's steps.

pub mod audit;
pub mod backfill;
pub mod status;

#[cfg(test)]
mod test;
