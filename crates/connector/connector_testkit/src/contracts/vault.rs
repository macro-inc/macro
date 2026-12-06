//! The `Vault` contract.

use connector_core::ports::outbound::Vault;

/// Every credential shape round-trips; the sealed bytes contain no secret in
/// the clear; a value sealed for one (user, connection) does not open for
/// another user or another connection; tampered bytes don't open.
pub async fn vault<V: Vault + ?Sized>(vault: &V) {
    let _ = vault;
    todo!("contracts::vault")
}
