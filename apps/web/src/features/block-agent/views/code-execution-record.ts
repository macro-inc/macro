import {
  parseExecutionPermission,
  receiptPermission,
} from '@app/features/agent-permissions/queries/wire';
import { useAgentCodeExecutionQuery } from '@queries/agent-session/code-execution';
import { type Accessor, createMemo } from 'solid-js';
import type { ToolUsePart } from '../component/parts/shared';
import {
  codeExecutionInput,
  codeExecutionReceipt,
  isCallRecord,
  programEnded,
  programSteps,
} from '../state/code-execution';
import { isToolActive } from '../ui/types';

/**
 * A program call's saved record, and the steps it shows. Its tool group reads
 * the same record to count them and name them on its live line, and the cache
 * shares the one request.
 */
export function useCodeExecutionRecord(
  part: Accessor<ToolUsePart>,
  sessionId: Accessor<string>,
  inFlight: Accessor<boolean>
) {
  const receipt = createMemo(() => codeExecutionReceipt(part()));
  const requestedExecutionId = () => codeExecutionInput(part())?.executionId;
  const executionId = () => {
    const saved = receipt()?.executionId;
    if (saved) return saved;
    return part().status === 'pending' ? undefined : requestedExecutionId();
  };
  const query = useAgentCodeExecutionQuery(sessionId, executionId);
  const source = () => codeExecutionInput(part())?.source;
  /** The sdk program and its module, for a call that sent them. */
  const program = () => codeExecutionInput(part())?.program;
  // A rejected duplicate ID must not display the previous program's results.
  const record = () =>
    query.isSuccess && isCallRecord(part(), query.data.source)
      ? query.data
      : undefined;
  const error = () => {
    const detail = part().detail;
    return (
      record()?.error ??
      receipt()?.error ??
      ('error' in detail ? detail.error : undefined)
    );
  };
  // Why the program did or didn't run because of the agent's permissions:
  // the saved record's account, else the receipt's (the record may not have
  // loaded). Read loosely until the generated types carry `permission`.
  const permission = () => {
    const saved = record();
    const fromRecord =
      saved && 'permission' in saved
        ? parseExecutionPermission(saved.permission)
        : undefined;
    return fromRecord ?? receiptPermission(part());
  };
  const ended = () =>
    programEnded({
      error: error(),
      recordRunning: record()?.status === 'running',
      active: inFlight() && isToolActive(part().status),
    });
  const steps = () =>
    programSteps({
      operations: record()?.activity?.length ?? 0,
      calls: record()?.calls.length ?? 0,
      ended: ended(),
    });

  return {
    receipt,
    requestedExecutionId,
    executionId,
    query,
    source,
    program,
    permission,
    record,
    error,
    ended,
    steps,
  };
}
