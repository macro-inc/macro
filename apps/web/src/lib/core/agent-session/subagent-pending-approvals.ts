/**
 * The held tool calls of a parent session's subagent runs, as
 * `GET /agent-sessions/{parentId}/subagents` reports them per run.
 *
 * A subagent runs in a hidden child session, so a call it makes that waits
 * on the person (a `macro-sdk` permission hold) would be seen by nobody. The
 * parent reads it here and answers it on the child session (the run's id).
 */

import type {
  SubagentPendingApproval,
  SubagentRunSnapshot,
} from '@service-agent-harness/client';

const NO_APPROVALS: readonly SubagentPendingApproval[] = [];

/** The calls a run waits on the person to answer; none once it has settled. */
export function runPendingApprovals(
  run: SubagentRunSnapshot
): readonly SubagentPendingApproval[] {
  if (run.status !== 'running') return NO_APPROVALS;
  return run.pendingApprovals ?? NO_APPROVALS;
}
