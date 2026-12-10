/**
 * Pure transcript-driven detection of subagent activity for a session.
 *
 * Subagent UI and `/subagents` polling are strictly server-capability /
 * transcript driven: Flag-OFF sessions emit no Macro
 * `Delegate`/`StopRun`/`MessageRun` tool calls and no `subagent.finished`
 * notifications, so `hasActivity` stays `false` and the composer makes zero
 * `/subagents` HTTP requests. Never reads `part.text`, avoiding per-token
 * SolidJS store subscriptions and plain-text false positives.
 */

import type {
  FoldedMessage,
  SessionNotification,
} from '@service-agent-fold/generated/types';

const SUBAGENT_TRIGGER_TOOLS = new Set(['Delegate', 'StopRun', 'MessageRun']);

export type SubagentActivityState = {
  /** Whether this session has any Macro subagent delegation or completion activity. */
  hasActivity: boolean;
  /** Monotonic count of Macro subagent tool calls + completion events for refresh triggers. */
  triggerCount: number;
  /** Whether a Macro subagent tool call is currently pending or running. */
  hasActiveTool: boolean;
};

/** Inspect folded messages and session notifications for Macro subagent activity. */
export function detectSubagentActivity(
  messages: readonly FoldedMessage[],
  notifications: readonly SessionNotification[] = []
): SubagentActivityState {
  let triggerCount = 0;
  let hasActiveTool = false;

  for (const notification of notifications) {
    if (notification.kind === 'subagent.finished') {
      triggerCount += 1;
    }
  }

  for (const message of messages) {
    for (const part of message.parts) {
      if (part.kind !== 'tool_use' || part.detail.kind !== 'macro') {
        continue;
      }
      const name = part.name.kind === 'mcp' ? part.name.tool : part.name.name;
      if (SUBAGENT_TRIGGER_TOOLS.has(name)) {
        triggerCount += 1;
        if (part.status === 'pending' || part.status === 'running') {
          hasActiveTool = true;
        }
      }
    }
  }

  return {
    hasActivity: triggerCount > 0,
    triggerCount,
    hasActiveTool,
  };
}
