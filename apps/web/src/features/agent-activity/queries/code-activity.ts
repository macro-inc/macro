import {
  codeExecutionId,
  isCallRecord,
} from '@app/features/block-agent/state/code-execution';
import { isCodeExecution } from '@app/features/block-agent/state/tool-groups';
import type { AgentActivityRow } from '@macro-inc/lexical-core';
import { agentCodeExecutionQueryOptions } from '@queries/agent-session/code-execution';
import type {
  ActivityRow,
  FoldedMessage,
} from '@service-agent-fold/generated/types';
import { useQueries } from '@tanstack/solid-query';
import { type Accessor, createMemo } from 'solid-js';
import { isUnnamedOutcome } from '../core/unnamed-outcomes';

/**
 * Share the session view's observed SDK activity while an inline run is open.
 * Without a `segment` there is no run to look into, and `rows` stand as given.
 * A program that failed or stopped without naming a step is left out.
 */
export function createCodeActivityRows(
  sessionId: Accessor<string>,
  reply: Accessor<FoldedMessage | undefined>,
  segment: Accessor<number | undefined>,
  rows: Accessor<readonly (ActivityRow | AgentActivityRow)[]>
) {
  const calls = createMemo(() => {
    const message = reply();
    const range = message?.segments.find((item) => item.index === segment());
    if (!message || !range) return [];
    return message.parts.slice(range.start, range.end).flatMap((part) => {
      if (
        !isCodeExecution(part) ||
        part.kind !== 'tool_use' ||
        part.status === 'pending'
      )
        return [];
      const executionId = codeExecutionId(part);
      return executionId ? [{ executionId, part, id: part.id }] : [];
    });
  });
  const queries = useQueries(() => ({
    queries: calls().map((call) =>
      agentCodeExecutionQueryOptions(sessionId(), call.executionId)
    ),
  }));
  return () => {
    const replacements = new Map<string, ActivityRow[]>();
    calls().forEach((call, index) => {
      const query = queries[index];
      const record = query && !query.isPending ? query.data : undefined;
      const activity =
        record && isCallRecord(call.part, record) ? record.activity : undefined;
      if (!activity?.length) return;
      replacements.set(
        call.id,
        activity.map((item) => ({
          id: `${call.id}:${item.id}`,
          label: item.label,
          detail: null,
          status:
            item.status === 'unknown' ||
            (item.status === 'running' && reply()?.stop !== null)
              ? 'interrupted'
              : // A request the permission gate refused never ran.
                item.status === 'refused'
                ? 'failed'
                : item.status,
        }))
      );
    });
    return rows().flatMap(
      (row) => replacements.get(row.id) ?? (isUnnamedOutcome(row) ? [] : [row])
    );
  };
}
