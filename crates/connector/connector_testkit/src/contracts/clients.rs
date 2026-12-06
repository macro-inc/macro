//! The `ClientRegistry` contract.

use connector_core::ports::outbound::ClientRegistry;

/// Nothing current at first; `put_if_absent` makes the first client current
/// and returns the winner to a later caller; replaced clients stay readable
/// with `get`; issuers don't share clients; concurrent first puts agree.
pub async fn client_registry<R: ClientRegistry + ?Sized>(registry: &R) {
    let _ = registry;
    todo!("contracts::client_registry")
}
