import type { MessagePart } from '@service-agent-fold/generated/types';
import { ExecutionReceipt } from '@service-cognition/generated/tools/schemas';

// Match UUIDs accepted by Rust, including reserved versions and variants.
export const isExecutionId = (value: string) =>
  /^[\da-f]{8}(?:-[\da-f]{4}){3}-[\da-f]{12}$/i.test(value);

/**
 * The program a call sent and, when the agent chose one, the requested
 * execution ID. A call that revised an earlier program sent only edits, so it
 * has no `source`. With agent permissions on, a call sends `sdk` (the
 * analyzed program, saved as the record's `source`) and maybe a `module`.
 */
export function codeExecutionInput(part: MessagePart) {
  const input =
    part.kind === 'tool_use' && 'input' in part.detail
      ? part.detail.input
      : undefined;
  if (!input || typeof input !== 'object') return;
  const sdk =
    'sdk' in input && typeof input.sdk === 'string' ? input.sdk : undefined;
  const module =
    sdk !== undefined && 'module' in input && typeof input.module === 'string'
      ? input.module
      : undefined;
  const source =
    'source' in input && typeof input.source === 'string' ? input.source : sdk;
  const revises =
    'revise' in input &&
    typeof input.revise === 'object' &&
    input.revise !== null;
  if (source === undefined && !revises) return;
  const requested =
    'execution_id' in input &&
    typeof input.execution_id === 'string' &&
    isExecutionId(input.execution_id)
      ? input.execution_id
      : undefined;
  return {
    executionId: requested,
    source,
    program: sdk === undefined ? undefined : { sdk, module },
  };
}

/**
 * Whether a saved record is this call's. A call that sent its program must
 * match it, so a rejected duplicate ID never shows another program's results.
 * A revising call sent only edits, so its record counts only under the ID the
 * server's receipt reported.
 */
export function isCallRecord(part: MessagePart, recordSource: string) {
  const input = codeExecutionInput(part);
  if (!input) return false;
  if (input.source !== undefined) return recordSource === input.source;
  return codeExecutionReceipt(part) !== undefined;
}

/** The tool's receipt, once the server has replied. */
export function codeExecutionReceipt(part: MessagePart) {
  const detail = part.kind === 'tool_use' ? part.detail : undefined;
  const raw =
    detail?.kind === 'other'
      ? (detail.result ?? detail.output)
      : detail?.kind === 'macro'
        ? detail.output
        : undefined;
  const parsed = ExecutionReceipt.safeParse(raw);
  return parsed.success && isExecutionId(parsed.data.executionId)
    ? parsed.data
    : undefined;
}

/**
 * The saved execution's ID: the receipt's, since the server assigns one when
 * the agent omits it or its ID was taken; else the one the agent requested.
 */
export function codeExecutionId(part: MessagePart) {
  return (
    codeExecutionReceipt(part)?.executionId ??
    codeExecutionInput(part)?.executionId
  );
}

/**
 * Whether a program ended badly. The error text is written for the agent,
 * which reads it and retries; the person only sees that the step failed.
 */
export function programEnded(options: {
  error: string | null | undefined;
  recordRunning: boolean;
  active: boolean;
}): boolean {
  return Boolean(options.error && (!options.recordRunning || !options.active));
}

/**
 * The steps a program shows: its observed operations and historical calls,
 * or one failed row when it ended without any.
 */
export function programSteps(options: {
  operations: number;
  calls: number;
  ended: boolean;
}): number {
  const steps = options.operations + options.calls;
  return steps === 0 && options.ended ? 1 : steps;
}
