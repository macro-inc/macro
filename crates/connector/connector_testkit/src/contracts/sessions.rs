//! The `SessionRepo` contract.

use connector_core::ports::outbound::SessionRepo;

/// `pending` finds only pending sessions; `finish` wins once and then is
/// `Invalid`; `outcome` is `NotFound` for another user; `set_state` round-trips;
/// `overdue` lists pending sessions past `now`, at most `limit`.
pub async fn session_repo<R: SessionRepo + ?Sized>(repo: &R) {
    let _ = repo;
    todo!("contracts::session_repo")
}
