//! The `RefreshLock` contract.

use std::sync::Arc;

use connector_core::ports::outbound::RefreshLock;

/// One holder per connection at a time across concurrent tasks; dropping the
/// guard lets the next in; different connections don't block each other.
pub async fn refresh_lock<L: RefreshLock + 'static>(lock: Arc<L>) {
    let _ = lock;
    todo!("contracts::refresh_lock")
}
