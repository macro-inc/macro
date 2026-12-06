//! The `Ids` contract.

use connector_core::ports::outbound::Ids;

/// Connection and session IDs never repeat over many draws; session IDs and
/// tokens are URL-safe and carry at least the asked-for entropy.
pub fn ids<I: Ids + ?Sized>(ids: &I) {
    let _ = ids;
    todo!("contracts::ids")
}
