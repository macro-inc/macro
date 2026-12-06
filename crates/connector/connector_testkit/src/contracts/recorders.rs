//! The `Events` and `Audit` contract.

use connector_core::model::{AuditEntry, Event};
use connector_core::ports::outbound::{Audit, Events};

/// Published events arrive, in order, as `published` reads them back.
pub async fn events<E: Events + ?Sized>(events: &E, published: &(dyn Fn() -> Vec<Event> + Sync)) {
    let _ = (events, published);
    todo!("contracts::events")
}

/// Recorded entries arrive, in order, as `recorded` reads them back.
pub async fn audit<A: Audit + ?Sized>(audit: &A, recorded: &(dyn Fn() -> Vec<AuditEntry> + Sync)) {
    let _ = (audit, recorded);
    todo!("contracts::audit")
}
