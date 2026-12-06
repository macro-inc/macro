//! The `Secrets` contract.

use connector_core::model::ProviderId;
use connector_core::ports::outbound::Secrets;

/// `known` was stored by the caller with a current client (and maybe retired
/// ones): it comes back, and its `Debug` shows no secret; `unknown` is `NotFound`.
pub async fn secrets<S: Secrets + ?Sized>(secrets: &S, known: &ProviderId, unknown: &ProviderId) {
    let _ = (secrets, known, unknown);
    todo!("contracts::secrets")
}
