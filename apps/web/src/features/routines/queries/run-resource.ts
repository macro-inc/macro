import type {
  CascadeRunRoutine,
  ExecutionResource,
  ExecutionResult,
  RunCascadeResponse,
} from '@service-scheduled-action/generated/schemas';
import { z } from 'zod';
import type { ChainRoutine, RunChain } from '../core/cascade';
import type {
  CausedBy,
  HistoryBlock,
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

const stepSchema = z.discriminatedUnion('kind', [
  z.object({
    path: z.string(),
    kind: z.literal('agent'),
    error: z.string().optional(),
  }),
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
          })
        )
        .optional(),
      calls_truncated: z.boolean().optional(),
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
      })),
      callsTruncated: step.calls_truncated ?? false,
      output: step.output,
      error: step.error,
    })),
]);
// An unreadable cause hides the "started by" line rather than the run.
const causedBySchema = z
  .object({ routine_id: z.string(), run_id: z.string() })
  .transform(
    (cause): CausedBy => ({
      routineId: cause.routine_id,
      runId: cause.run_id,
    })
  )
  .optional()
  .catch(undefined);
const blockedSchema = z.object({
  blocked: z
    .object({
      reason: z.enum([
        'cycle',
        'depth',
        'fan_out',
        'cascade_size',
        'automated_budget',
      ]),
      caused_by: causedBySchema,
      path: z.array(z.string()).optional(),
      via: z.enum(['event', 'run_now', 'once']).optional().catch(undefined),
      event: z.string().nullish(),
      entity_id: z.string().nullish(),
      limit: z.number().int().nullish(),
      count: z.number().int().optional(),
    })
    .transform(
      (blocked): HistoryBlock => ({
        reason: blocked.reason,
        ...(blocked.caused_by ? { causedBy: blocked.caused_by } : {}),
        path: blocked.path ?? [],
        ...(blocked.via ? { via: blocked.via } : {}),
        ...(blocked.event ? { event: blocked.event } : {}),
        ...(blocked.entity_id ? { entityId: blocked.entity_id } : {}),
        ...(typeof blocked.limit === 'number' ? { limit: blocked.limit } : {}),
        count: Math.max(1, blocked.count ?? 1),
      })
    ),
});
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
          caused_by: causedBySchema,
        }),
        z.object({
          kind: z.literal('event'),
          event: z.string(),
          entity_id: z.string().nullish(),
          caused_by: causedBySchema,
        }),
        z.object({
          kind: z.literal('manual'),
          by: z.string(),
          caused_by: causedBySchema,
        }),
      ]),
      // A malformed chain hides the chain, not the run.
      cascade: z
        .object({ id: z.string(), depth: z.number().int() })
        .optional()
        .catch(undefined),
    }),
  })
  .transform(({ run }): HistoryRun => {
    const { caused_by, ...start } = run.started_by;
    const causedBy = caused_by ? { causedBy: caused_by } : {};
    return {
      at: run.at,
      timezone: run.timezone,
      previousAt: run.previous_at,
      ...(run.code_acts_as ? { codeActsAs: run.code_acts_as } : {}),
      ...(run.cascade ? { cascade: run.cascade } : {}),
      start:
        start.kind === 'event'
          ? {
              kind: 'event',
              event: start.event,
              entityId: start.entity_id ?? undefined,
              ...causedBy,
            }
          : { ...start, ...causedBy },
    };
  });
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

/**
 * A trigger a cycle or limit kept from starting. A reason this client doesn't
 * know leaves the record a plain failure, whose error still says why.
 */
function blockedField(result: unknown): { blocked?: HistoryBlock } {
  const parsed = blockedSchema.safeParse(result);
  return parsed.success ? { blocked: parsed.data.blocked } : {};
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
    ...blockedField(record.result),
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

function toChainRoutine(routine: CascadeRunRoutine): ChainRoutine {
  return {
    ...(routine.routine_id ? { routineId: routine.routine_id } : {}),
    ...(routine.routine_name ? { name: routine.routine_name } : {}),
    ...(routine.others ? { others: true } : {}),
    ...(routine.deleted ? { deleted: true } : {}),
    ...(routine.run_id ? { runId: routine.run_id } : {}),
  };
}

/** A run's chain of routines, as the run page reads it. */
export function toRunChain(response: RunCascadeResponse): RunChain {
  return {
    cascadeId: response.cascade_id,
    root: toChainRoutine(response.root),
    runs: response.runs.map((run) => ({
      ...toChainRoutine(run),
      id: run.id,
      ...(run.parent_run_id ? { parentRunId: run.parent_run_id } : {}),
      ...(run.parent_routine_id
        ? { parentRoutineId: run.parent_routine_id }
        : {}),
      depth: run.depth,
      via: run.via,
      outcome: run.outcome,
      blockedCount: run.blocked_count,
      createdAt: run.created_at,
    })),
    hiddenRuns: response.hidden_runs ?? 0,
  };
}
