//! Pure recorder composition for observation and agent-session attribution.

use crate::tracking::UsageTracking;
use crate::{UsageEvent, UsageRecorder};
use macro_uuid::Uuid;
use std::sync::Arc;

#[cfg(test)]
mod test;

/// Add per-attempt observation without changing the existing analytics/settlement
/// path. Observations never call `record` and cannot trigger collection.
pub fn with_tracking(
    analytics: Arc<dyn UsageRecorder>,
    tracking: Arc<dyn UsageTracking>,
) -> Arc<dyn UsageRecorder> {
    Arc::new(TrackingRecorder {
        analytics,
        tracking,
    })
}

struct TrackingRecorder {
    analytics: Arc<dyn UsageRecorder>,
    tracking: Arc<dyn UsageTracking>,
}

impl UsageRecorder for TrackingRecorder {
    fn record(&self, event: UsageEvent) {
        self.analytics.record(event);
    }

    fn tracking(&self) -> Option<Arc<dyn UsageTracking>> {
        Some(self.tracking.clone())
    }
}

/// Record every event as part of `agent_session_id` unless it already names a
/// session. A host wraps the recorder it hands a session's tools in this, so
/// what any tool records counts toward the session's spend.
pub fn for_agent_session(
    recorder: Arc<dyn UsageRecorder>,
    agent_session_id: Uuid,
) -> Arc<dyn UsageRecorder> {
    Arc::new(AgentSessionRecorder {
        recorder,
        agent_session_id,
    })
}

struct AgentSessionRecorder {
    recorder: Arc<dyn UsageRecorder>,
    agent_session_id: Uuid,
}

impl UsageRecorder for AgentSessionRecorder {
    fn record(&self, mut event: UsageEvent) {
        event.agent_session_id.get_or_insert(self.agent_session_id);
        self.recorder.record(event);
    }

    fn tracking(&self) -> Option<Arc<dyn UsageTracking>> {
        self.recorder.tracking()
    }
}
