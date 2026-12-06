/**
 * The Connection Gateway event type for a run of appended agent-session
 * frames - everything the harness flushed to the log at once.
 */
export const AGENT_SESSION_LOG_EVENT = 'agent_session_log';

/**
 * The Connection Gateway event type carrying a running session's live
 * one-line activity summary, or its clearing when the turn ends.
 */
export const AGENT_SESSION_ACTIVITY_EVENT = 'agent_session_activity';

/** The Connection Gateway event type for a persisted session-name change. */
export const AGENT_SESSION_RENAMED_EVENT = 'agent_session_renamed';

/**
 * The Connection Gateway event type carrying a session's whole action queue
 * after any change (enqueue, edit, remove, dispatch, turn-end drain).
 */
export const AGENT_SESSION_QUEUE_EVENT = 'agent_session_queue';

import type {
  AgentSessionLogEntryDto,
  QueuedActionDto,
} from '@service-agent-harness/generated/schemas';

/**
 * A run of persisted log entries, in log order, addressed by session for
 * realtime delivery. The web app reads only the session id, to mark a session
 * nobody has open as moving; an open session folds its rows from the GraphQL
 * log subscription.
 *
 * This mirrors `AgentSessionLogEvent` in
 * `crates/ai/sessions/agent_session/outbound/src/connection_gateway_realtime.rs`.
 */
export type AgentSessionLogEvent = {
  agentSessionId: string;
  entries: AgentSessionLogEntryDto[];
};

/** Mirrors `AgentSessionActivityEvent` in the backend realtime adapter. */
export type AgentSessionActivityEvent = {
  agentSessionId: string;
  text: string | null;
};

/** Mirrors `AgentSessionRenamedEvent` in the backend realtime adapter. */
export type AgentSessionRenamedEvent = {
  agentSessionId: string;
  name: string;
};

/**
 * A session's action queue after a change. Mirrors `AgentSessionQueueEvent`
 * in `crates/ai/sessions/agent_session/outbound/src/connection_gateway_realtime.rs`.
 *
 * Always the full queue, never a delta — `entries` are the exact rows
 * `GET /agent-sessions/{id}/queue` serves, oldest (next to dispatch) first —
 * so any one event is a complete, self-sufficient truth and the last one to
 * arrive wins unconditionally.
 */
export type AgentSessionQueueEvent = {
  agentSessionId: string;
  entries: QueuedActionDto[];
};

/**
 * A persisted session changed; consumers reload its current metadata.
 * `logLive` says the log rows behind the change reach viewers through the
 * live log subscription (a turn starting or ending), so a session that
 * follows it need not refetch the log. Absent, the change may have written
 * rows no live frame carried (recovery after a harness crash), and an open
 * session refetches it. Mirrors `AgentSessionUpdatedEvent` in
 * `crates/ai/sessions/agent_session/outbound/src/connection_gateway_realtime.rs`.
 */
export const AGENT_SESSION_UPDATED_EVENT = 'agent_session_updated';
export type AgentSessionUpdatedEvent = {
  agentSessionId: string;
  logLive?: boolean;
  deleted?: boolean;
};

/**
 * A session's captured changes moved: a capture started, landed, or failed.
 * Carries only the session id; consumers refetch the changes summary.
 * Mirrors `AGENT_SESSION_CHANGES` in
 * `crates/ai/sessions/agent_session/outbound/src/connection_gateway_realtime.rs`.
 */
export const AGENT_SESSION_CHANGES_EVENT = 'agent_session_changes';
export type AgentSessionChangesEvent = { agentSessionId: string };
