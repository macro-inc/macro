//! `Events` and `Audit` that record what they're given.

use async_trait::async_trait;
use connector_core::model::{AuditEntry, Event};
use connector_core::ports::outbound::{Audit, Events};

/// `Events` that keeps every event, in order.
#[derive(Default)]
pub struct RecordingEvents {}

impl RecordingEvents {
    /// Nothing recorded.
    pub fn new() -> Self {
        Self::default()
    }

    /// Every event published so far.
    pub fn events(&self) -> Vec<Event> {
        todo!("RecordingEvents::events")
    }
}

#[async_trait]
impl Events for RecordingEvents {
    async fn publish(&self, _event: Event) {
        todo!("RecordingEvents::publish")
    }
}

/// `Audit` that keeps every entry, in order.
#[derive(Default)]
pub struct RecordingAudit {}

impl RecordingAudit {
    /// Nothing recorded.
    pub fn new() -> Self {
        Self::default()
    }

    /// Every entry recorded so far.
    pub fn entries(&self) -> Vec<AuditEntry> {
        todo!("RecordingAudit::entries")
    }
}

#[async_trait]
impl Audit for RecordingAudit {
    async fn record(&self, _entry: AuditEntry) {
        todo!("RecordingAudit::record")
    }
}
