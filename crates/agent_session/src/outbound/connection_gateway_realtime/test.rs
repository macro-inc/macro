use super::*;

#[test]
fn updated_event_marks_only_a_live_log_change() {
    let session = Uuid::nil();
    let refetch = serde_json::to_value(AgentSessionUpdatedEvent {
        agent_session_id: session,
        log_live: false,
    })
    .unwrap();
    // The shape deployed clients already read, which refetch the log.
    assert_eq!(
        refetch,
        serde_json::json!({ "agentSessionId": session.to_string() })
    );

    let live = serde_json::to_value(AgentSessionUpdatedEvent {
        agent_session_id: session,
        log_live: true,
    })
    .unwrap();
    assert_eq!(
        live,
        serde_json::json!({ "agentSessionId": session.to_string(), "logLive": true })
    );
}
