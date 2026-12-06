//! The `ConnectionRepo` contract.

use connector_core::ports::outbound::ConnectionRepo;

/// `get` and `list` see only the owner's rows (another user's is `NotFound`);
/// `upsert` keeps the `ConnectionId` of the row with the same (user, provider,
/// account) and makes a new row for a new account; `swap_sealed` succeeds only
/// at the current version and bumps it; `set_status`, `delete`; `expiring`
/// returns only active rows expiring before the bound, oldest first, at most
/// `limit`.
pub async fn connection_repo<R: ConnectionRepo + ?Sized>(repo: &R) {
    let _ = repo;
    todo!("contracts::connection_repo")
}
