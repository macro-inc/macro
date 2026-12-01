import type {
  ExecutionResource,
  ExecutionResult,
} from '@service-scheduled-action/generated/schemas';
import { z } from 'zod';
import type {
  HistoryAgentStep,
  HistoryRecord,
  HistoryRun,
  HistorySkip,
  HistoryStep,
} from '../core/history';

const resourceSchema = z.object({
  type: z.enum(['chat', 'agent']),
  id: z.string().refine((id) => id.trim().length > 0),
});
const resultSchema = z.object({
  version: z.literal(1),
  resource: resourceSchema.nullish(),
  error: z.string().nullish(),
});

const conditionSchema = z.discriminatedUnion('status', [
  z.object({ status: z.literal('not_met'), probability: z.number() }),
  z.object({ status: z.literal('unavailable') }),
]);

// A malformed diagnostic or count drops that field, not the run's steps.
const callErrorSchema = z
  .object({
    status: z.number().int().optional(),
    code: z.string().optional(),
    message: z.string().optional(),
  })
  .optional()
  .catch(undefined);
const totalsSchema = z
  .object({
    reads: z.number().int().nonnegative(),
    writes: z.number().int().nonnegative(),
    failed: z.number().int().nonnegative(),
  })
  .optional()
  .catch(undefined);
const durationSchema = z.number().nonnegative().optional().catch(undefined);
const countSchema = z.number().int().nonnegative().optional().catch(undefined);
const itemSchema = z
  .object({
    kind: z.string(),
    title: z.string(),
    from: z.string().nullish(),
  })
  .optional()
  .catch(undefined);

const stepSchema = z.discriminatedUnion('kind', [
  z
    .object({
      path: z.string(),
      kind: z.literal('agent'),
      duration_ms: durationSchema,
      error: z.string().optional(),
      reply: z.string().optional().catch(undefined),
      tool_calls: countSchema,
      changes: countSchema,
    })
    .transform(
      (step): HistoryAgentStep => ({
        path: step.path,
        kind: step.kind,
        ...(step.duration_ms === undefined
          ? {}
          : { durationMs: step.duration_ms }),
        ...(step.error === undefined ? {} : { error: step.error }),
        ...(step.reply?.trim() ? { reply: step.reply } : {}),
        ...(step.tool_calls === undefined
          ? {}
          : { toolCalls: step.tool_calls }),
        ...(step.changes === undefined ? {} : { changes: step.changes }),
      })
    ),
  z
    .object({
      path: z.string(),
      kind: z.literal('code'),
      calls: z
        .array(
          z.object({
            operation: z.string(),
            label: z.string(),
            write: z.boolean().optional(),
            status: z.enum([
              'completed',
              'failed',
              'skipped',
              'refused',
              'unknown',
            ]),
            started_ms: z.number(),
            duration_ms: z.number().optional(),
            error: callErrorSchema,
          })
        )
        .optional(),
      calls_truncated: z.boolean().optional(),
      tally: totalsSchema,
      duration_ms: durationSchema,
      waited_ms: z.number().optional(),
      output: z.unknown().optional(),
      error: z.string().optional(),
    })
    .transform((step) => ({
      path: step.path,
      kind: step.kind,
      calls: (step.calls ?? []).map((call) => ({
        operation: call.operation,
        label: call.label,
        write: call.write ?? false,
        status: call.status,
        startedMs: call.started_ms,
        durationMs: call.duration_ms,
        ...(call.error ? { error: call.error } : {}),
      })),
      callsTruncated: step.calls_truncated ?? false,
      ...(step.tally ? { totals: step.tally } : {}),
      ...(step.duration_ms === undefined
        ? {}
        : { durationMs: step.duration_ms }),
      waitedMs: step.waited_ms,
      output: step.output,
      error: step.error,
    })),
]);
const runSchema = z
  .object({
    run: z.object({
      at: z.string(),
      timezone: z.string().optional(),
      previous_at: z.string().optional(),
      // An unknown identity hides the line rather than the whole run info.
      code_acts_as: z.enum(['agent', 'owner']).optional().catch(undefined),
      started_by: z.discriminatedUnion('kind', [
        z.object({
          kind: z.literal('schedule'),
          schedule: z.string(),
          timezone: z.string(),
        }),
        z.object({
          kind: z.literal('event'),
          event: z.string(),
          entity_id: z.string().nullish(),
          item: itemSchema,
        }),
        z.object({ kind: z.literal('manual'), by: z.string() }),
      ]),
    }),
  })
  .transform(
    ({ run }): HistoryRun => ({
      at: run.at,
      timezone: run.timezone,
      previousAt: run.previous_at,
      ...(run.code_acts_as ? { codeActsAs: run.code_acts_as } : {}),
      start:
        run.started_by.kind === 'event'
          ? {
              kind: 'event',
              event: run.started_by.event,
              entityId: run.started_by.entity_id ?? undefined,
              ...(run.started_by.item
                ? {
                    item: {
                      kind: run.started_by.item.kind,
                      title: run.started_by.item.title,
                      ...(run.started_by.item.from
                        ? { from: run.started_by.item.from }
                        : {}),
                    },
                  }
                : {}),
            }
          : run.started_by,
    })
  );
const stepsSchema = z.object({ steps: z.array(stepSchema) });
const errorSchema = z.object({ error: z.string() });
const stoppedSchema = z.object({ stopped: z.literal(true) });
const revisionSchema = z.object({ configuration_revision: z.number().int() });

/** What each step of a run did; unknown or older results have none. */
function getHistorySteps(record: {
  result: unknown;
}): HistoryStep[] | undefined {
  const parsed = stepsSchema.safeParse(record.result);
  return parsed.success && parsed.data.steps.length
    ? parsed.data.steps
    : undefined;
}

/** A run its trigger's condition skipped; old and unknown results are runs. */
export function getHistorySkip(record: {
  result: unknown;
}): HistorySkip | undefined {
  const result = record.result;
  if (typeof result !== 'object' || result === null || !('condition' in result))
    return undefined;
  const parsed = conditionSchema.safeParse(result.condition);
  if (!parsed.success) return undefined;
  return parsed.data.status === 'not_met'
    ? { reason: 'not_met', probability: parsed.data.probability }
    : { reason: 'unavailable' };
}

export function decodeExecutionResource(
  value: unknown
): ExecutionResource | undefined {
  const parsed = resourceSchema.safeParse(value);
  return parsed.success ? parsed.data : undefined;
}

export function decodeExecutionResult(
  value: unknown
): ExecutionResult | undefined {
  const parsed = resultSchema.safeParse(value);
  return parsed.success ? parsed.data : undefined;
}

/** A present typed field, even if invalid or null, must not become a chat. */
export function getExecutionResource(execution: {
  resource?: unknown;
  chat_id?: unknown;
}): ExecutionResource | undefined {
  if (execution.resource !== undefined) {
    return decodeExecutionResource(execution.resource);
  }
  return decodeExecutionResource({ type: 'chat', id: execution.chat_id });
}

/** Only null/string results predate the versioned envelope. */
export function getHistoryResource(record: {
  result: unknown;
  resource_id?: unknown;
}): ExecutionResource | undefined {
  if (record.result === null || typeof record.result === 'string') {
    return decodeExecutionResource({ type: 'chat', id: record.resource_id });
  }
  return decodeExecutionResult(record.result)?.resource ?? undefined;
}

export function resourcesMatch(
  left: ExecutionResource | undefined,
  right: ExecutionResource
): boolean {
  return left?.type === right.type && left.id === right.id;
}

export function toHistoryRecord(record: {
  id?: string | null;
  result: unknown;
  resource_id?: string | null;
  start_time?: string | null;
  end_time?: string | null;
  is_success?: boolean | null;
  created?: { id: string; name: string }[];
}): HistoryRecord {
  return {
    id: record.id,
    resource: getHistoryResource(record),
    startedAt: record.start_time,
    endedAt: record.end_time,
    success: record.is_success,
    skipped: getHistorySkip(record),
    steps: getHistorySteps(record),
    run: runSchema.safeParse(record.result).data,
    revision: revisionSchema.safeParse(record.result).data
      ?.configuration_revision,
    error: errorSchema.safeParse(record.result).data?.error,
    ...(stoppedSchema.safeParse(record.result).success
      ? { stopped: true }
      : {}),
    ...(record.created?.length ? { created: record.created } : {}),
  };
}
