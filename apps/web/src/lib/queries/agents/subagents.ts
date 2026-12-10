import { agentHarnessServiceClient } from '@service-agent-harness/client';

/** Fetch live and persisted subagent runs for a parent session. */
export function listSubagentRuns(sessionId: string) {
  return agentHarnessServiceClient.listSubagentRuns(sessionId);
}

/** Stop a running background subagent belonging to `sessionId`. */
export function stopSubagentRun(sessionId: string, runId: string) {
  return agentHarnessServiceClient.stopSubagentRun(sessionId, runId);
}
