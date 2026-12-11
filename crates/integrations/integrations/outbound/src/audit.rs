//! Where every call through a connection is recorded: one structured event
//! per call (`connectors::audit`), searchable in the log pipeline.

use integrations_core::served::{AuditSink, ServedCall};

#[cfg(test)]
mod test;

/// The `tracing` target every audit event carries.
pub const AUDIT_TARGET: &str = "connectors::audit";

/// Records each call as one `info` event at [`AUDIT_TARGET`], in the call's
/// span, with its trace id. Opaque ids only: the record holds no email,
/// credential, body or server URL.
#[derive(Clone, Copy, Debug, Default)]
pub struct TracingAuditSink;

impl AuditSink for TracingAuditSink {
    fn record(&self, call: ServedCall) {
        let trace_id = macro_tower_layers::current_trace_id();
        tracing::info!(
            target: AUDIT_TARGET,
            at = %call.at.to_rfc3339(),
            owner = %call.owner,
            actor = call.actor.kind(),
            actor_id = call.actor.id(),
            integration = call.integration.as_ref().map(|app| app.as_str()),
            endpoint = %call.endpoint,
            source = call.by.source.as_str(),
            source_app = call.by.app.as_str(),
            connection = %call.by.connection,
            upstream_request_id = call.by.upstream_request_id.as_deref(),
            method = %call.method,
            path = %call.path,
            status = %call.status,
            duration_ms = u64::try_from(call.duration.as_millis()).unwrap_or(u64::MAX),
            trace_id = trace_id.as_deref(),
            "connector call served"
        );
    }
}

/// Keeps every recorded call, for tests to read back.
#[cfg(any(test, feature = "test-fakes"))]
#[derive(Clone, Debug, Default)]
pub struct RecordingAuditSink(std::sync::Arc<std::sync::Mutex<Vec<ServedCall>>>);

#[cfg(any(test, feature = "test-fakes"))]
impl RecordingAuditSink {
    /// Every call recorded so far, oldest first.
    pub fn calls(&self) -> Vec<ServedCall> {
        self.0.lock().map(|calls| calls.clone()).unwrap_or_default()
    }
}

#[cfg(any(test, feature = "test-fakes"))]
impl AuditSink for RecordingAuditSink {
    fn record(&self, call: ServedCall) {
        if let Ok(mut calls) = self.0.lock() {
            calls.push(call);
        }
    }
}
