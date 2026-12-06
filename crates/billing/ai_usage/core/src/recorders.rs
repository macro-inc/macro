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

/// What the request being handled acts for, as its credential proves.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RequestAttribution {
    /// The agent session whose code made the request.
    pub agent_session_id: Option<Uuid>,
    /// The routine run whose code step made the request.
    pub routine: Option<crate::RoutineUsage>,
}

/// Record every event as part of what `current` says the request being
/// handled acts for, where the event names none: the agent session and the
/// routine run its credential proves. A host wraps the recorder its request
/// handlers use in this, so what a session's or a routine step's code spends
/// counts toward it. `current` is read in the task that records, so work moved
/// to another task must carry the request's context with it.
pub fn for_requests(
    recorder: Arc<dyn UsageRecorder>,
    current: fn() -> RequestAttribution,
) -> Arc<dyn UsageRecorder> {
    Arc::new(RequestRecorder { recorder, current })
}

struct RequestRecorder {
    recorder: Arc<dyn UsageRecorder>,
    current: fn() -> RequestAttribution,
}

impl UsageRecorder for RequestRecorder {
    fn record(&self, mut event: UsageEvent) {
        let current = (self.current)();
        if event.agent_session_id.is_none() {
            event.agent_session_id = current.agent_session_id;
        }
        if event.routine.is_none() {
            event.routine = current.routine;
        }
        self.recorder.record(event);
    }

    fn tracking(&self) -> Option<Arc<dyn UsageTracking>> {
        self.recorder.tracking()
    }
}
