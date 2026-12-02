import { fireAndForget } from '@core/util/fireAndForget';
import { Telemetry, type TraceContext } from '@macro-inc/observability';
import { ThrownResultError, throwOnErr } from '@core/util/result';
import { useAiBillingSummaryQuery } from '@queries/auth/ai-billing';
import { scheduledActionClient } from '@service-scheduled-action/client';
import type {
  ListedRoutineUsage,
  RunUsage,
} from '@service-scheduled-action/generated/schemas';
import { AsyncBatcher } from '@tanstack/pacer';
import { queryOptions, useQuery } from '@tanstack/solid-query';
import { addDays, startOfDay } from 'date-fns';
import { type Accessor, createMemo, untrack } from 'solid-js';
import type { RoutinesUsage, RoutineUsage, UsageRead } from '../context/usage';
import { type UsageUnit, usageUnit, windowStart } from '../core/usage';
import { scheduledActionKeys } from './keys';

/** Most runs one per-run read covers (`MAX_RUNS_PER_READ`). */
const MAX_RUNS_PER_READ = 100;
/** Most routines one list read covers (`MAX_ROUTINES_PER_READ`). */
const MAX_ROUTINES_PER_READ = 50;
/** The routines list's window, inside the server's 31-day bound. */
const LIST_DAYS = 30;
/** Usage changes as runs finish; a minute old is fresh enough. */
const USAGE_STALE_TIME = 60_000;

type RunKey = { scheduleId: string; runId: string };
type PendingRun = {
  resolve: (usage: RunUsage) => void;
  reject: (error: Error) => void;
  /** The trace that asked, captured before the batch's timer drops it. */
  trace: TraceContext;
};

/** A read that answered without the run, typed as a service error (FE-37). */
function unavailable(message: string): ThrownResultError {
  return new ThrownResultError([
    { name: 'RunUsageUnavailable', code: 'RUN_USAGE_UNAVAILABLE', message },
  ]);
}

function runKey(key: RunKey) {
  return `${key.scheduleId}:${key.runId}`;
}

/**
 * Coalesces the per-run reads rows and headers make in the same moment into
 * one request per routine of at most 100 runs.
 */
class RunUsageLoader {
  private pending = new Map<string, PendingRun[]>();

  private batcher = new AsyncBatcher<RunKey>(
    async (keys) => await this.read(keys),
    { wait: 20, maxSize: MAX_RUNS_PER_READ, throwOnError: false }
  );

  load(key: RunKey): Promise<RunUsage> {
    const trace = Telemetry.captureContext();
    return new Promise((resolve, reject) => {
      const id = runKey(key);
      const waiting = this.pending.get(id);
      if (waiting) {
        waiting.push({ resolve, reject, trace });
        return;
      }
      this.pending.set(id, [{ resolve, reject, trace }]);
      fireAndForget(this.batcher.addItem(key), 'routine-run-usage');
    });
  }

  private async read(keys: RunKey[]) {
    const bySchedule = new Map<string, string[]>();
    for (const key of keys)
      bySchedule.set(key.scheduleId, [
        ...(bySchedule.get(key.scheduleId) ?? []),
        key.runId,
      ]);
    await Promise.all(
      [...bySchedule].map(([scheduleId, runIds]) =>
        this.readSchedule(scheduleId, runIds)
      )
    );
  }

  // Every reader of these runs settles, whatever the request does: the
  // batcher swallows a throw, which would leave their queries pending.
  private async readSchedule(scheduleId: string, runIds: string[]) {
    let usage = new Map<string, RunUsage>();
    let failure: ThrownResultError = unavailable('Run usage unavailable');
    // One request serves several readers; it joins the first one's trace.
    const [first] = runIds;
    const trace =
      (first && this.pending.get(runKey({ scheduleId, runId: first }))?.[0]
        ?.trace) ||
      Telemetry.captureContext();
    try {
      const result = await trace.run(() =>
        Telemetry.span('routine.run_usage.read', async (span) => {
          span.setAttr('routine.id', scheduleId);
          span.setAttr('run.count', runIds.length);
          const read = await scheduledActionClient.getRunUsage({
            scheduleId,
            runIds,
          });
          if (read.isErr()) span.error(new ThrownResultError(read.error));
          return read;
        })
      );
      if (result.isErr()) failure = new ThrownResultError(result.error);
      else if (!Array.isArray(result.value))
        failure = unavailable('Run usage response is not a list');
      else usage = new Map(result.value.map((run) => [run.runId, run]));
    } finally {
      for (const runId of runIds) {
        const run = usage.get(runId);
        for (const request of this.take({ scheduleId, runId })) {
          if (run) request.resolve(run);
          else request.reject(failure);
        }
      }
    }
  }

  private take(key: RunKey): PendingRun[] {
    const id = runKey(key);
    const requests = this.pending.get(id) ?? [];
    this.pending.delete(id);
    return requests;
  }
}

const runUsageLoader = new RunUsageLoader();

// Cached past unmount; closes over resolved ids only.
function runUsageQueryOptions(scheduleId: string, runId: string) {
  return queryOptions({
    queryKey: scheduledActionKeys.runUsage({ scheduleId, runId }).queryKey,
    enabled: Boolean(scheduleId && runId),
    queryFn: () => runUsageLoader.load({ scheduleId, runId }),
    staleTime: USAGE_STALE_TIME,
    retry: 1,
  });
}

// Cached past unmount; closes over resolved inputs only.
function usageSummaryQueryOptions(
  scheduleId: string,
  from: string | null | undefined,
  timeZone: string
) {
  return queryOptions({
    queryKey: scheduledActionKeys.usageSummary({
      scheduleId,
      // A cycle whose start is unknown never shares "All"'s cache.
      from: from === null ? 'cycle' : (from ?? 'all'),
      timeZone,
    }).queryKey,
    // `null` waits for the billing period "This cycle" starts at.
    enabled: Boolean(scheduleId) && from !== null,
    queryFn: async () =>
      throwOnErr(
        async () =>
          await scheduledActionClient.getUsageSummary({
            scheduleId,
            params: { from: from ?? undefined, timeZone },
          })
      ),
    // No placeholder: another window's totals under this one's name would
    // be wrong, so a new window reads as loading until it arrives.
    staleTime: USAGE_STALE_TIME,
    retry: 1,
  });
}

function chunks<T>(items: readonly T[], size: number): T[][] {
  const out: T[][] = [];
  for (let start = 0; start < items.length; start += size)
    out.push(items.slice(start, start + size));
  return out;
}

async function readRoutinesUsage(
  routineIds: readonly string[],
  since: string
): Promise<Record<string, ListedRoutineUsage>> {
  const page = await throwOnErr(
    async () =>
      await scheduledActionClient.listRoutinesUsage({
        routineIds: [...routineIds],
        since,
      })
  );
  return Object.fromEntries(
    page.routines.map((routine) => [routine.routineId, routine])
  );
}

// One read of at most 50 routines, cached past unmount; closes over plain
// ids only. Each is cached and retried on its own, so one failing leaves
// the others' amounts.
function routinesUsageQueryOptions(
  routineIds: readonly string[],
  since: string
) {
  return queryOptions({
    queryKey: scheduledActionKeys.routinesUsage({ routineIds, since }).queryKey,
    enabled: routineIds.length > 0,
    queryFn: () => readRoutinesUsage(routineIds, since),
    staleTime: USAGE_STALE_TIME,
    retry: 1,
  });
}

function viewerTimeZone() {
  return Intl.DateTimeFormat().resolvedOptions().timeZone;
}

type QueryState<T> = {
  isPending: boolean;
  isError: boolean;
  data: T | undefined;
};

/** A query as a usage read; cached data stays through refetch errors. */
function usageRead<T>(query: QueryState<T>): UsageRead<T> {
  if (query.isPending) return { status: 'pending' };
  if (query.data === undefined) return { status: 'unavailable' };
  return { status: 'ready', value: query.data };
}

/**
 * How usage reads on the viewer's plan. A plan that can't be read shows
 * tokens rather than nothing.
 */
function createUsagePlan() {
  const billing = useAiBillingSummaryQuery();
  const unit = (): UsageUnit | undefined => {
    if (billing.isPending) return undefined;
    const plan = billing.data;
    if (!plan) return { kind: 'tokens' };
    return usageUnit({
      unlimited: plan.unlimited,
      includedCents: plan.included_cents,
      periodStart: plan.period_start,
    });
  };
  // Cached data outlives a failed refetch (FE-48).
  const periodStart = () =>
    billing.isPending ? undefined : billing.data?.period_start || undefined;
  /** The plan was read, or failed to be, without a billing period. */
  const periodMissing = () => !billing.isPending && !periodStart();
  return { unit, periodStart, periodMissing };
}

/** The production `RoutineUsage`: the routine's usage reads and the plan. */
export function createRoutineUsage(routineId: Accessor<string>): RoutineUsage {
  const plan = createUsagePlan();
  return {
    unit: plan.unit,
    periodStart: plan.periodStart,
    summary(window) {
      // One query per window: an observer switched to a new key keeps
      // reporting the old key's data, so a new window would show the last
      // one's totals under its name.
      const read = createMemo(() => {
        const scheduleId = routineId();
        const from = windowStart(window(), new Date(), plan.periodStart());
        return untrack(() => {
          const query = useQuery(() =>
            usageSummaryQueryOptions(scheduleId, from, viewerTimeZone())
          );
          return () => usageRead(query);
        });
      });
      return () =>
        window() === 'cycle' && plan.periodMissing()
          ? { status: 'unavailable' }
          : read()();
    },
    run(runId) {
      const query = useQuery(() => runUsageQueryOptions(routineId(), runId()));
      return () => usageRead(query);
    },
  };
}

type ListPage = {
  ids: ReadonlySet<string>;
  read: () => UsageRead<Record<string, ListedRoutineUsage>>;
  /** What the last pages read for these routines, while this one loads. */
  previous: Record<string, ListedRoutineUsage>;
};

/** What a page read, or what it carries over while it loads. */
function pageAmounts(page: ListPage): Record<string, ListedRoutineUsage> {
  const read = page.read();
  return read.status === 'ready' ? read.value : page.previous;
}

/** The production `RoutinesUsage`: the last 30 days of each listed routine. */
export function createRoutinesUsage(
  routineIds: Accessor<readonly string[]>
): RoutinesUsage {
  const plan = createUsagePlan();
  // One query per page of 50, made afresh when the ids change: an observer
  // switched to a new key keeps reporting the old key's data.
  const pages = createMemo<ListPage[]>((last) => {
    const ids = [...routineIds()].sort((a, b) => a.localeCompare(b));
    // Midnight keeps the key, and the window, the same all day.
    const since = addDays(startOfDay(new Date()), 1 - LIST_DAYS).toISOString();
    return untrack(() => {
      // Amounts already shown stay while the new pages load.
      const previous = Object.assign({}, ...(last ?? []).map(pageAmounts));
      return chunks(ids, MAX_ROUTINES_PER_READ).map((page) => {
        const query = useQuery(() => routinesUsageQueryOptions(page, since));
        return {
          ids: new Set(page),
          read: () => usageRead(query),
          previous,
        };
      });
    });
  });
  return {
    unit: plan.unit,
    routine(id) {
      const page = pages().find((each) => each.ids.has(id));
      if (!page) return { status: 'ready', value: null };
      const read = page.read();
      if (read.status === 'ready')
        return { status: 'ready', value: read.value[id] ?? null };
      const shown = page.previous[id];
      return read.status === 'pending' && shown
        ? { status: 'ready', value: shown }
        : read;
    },
  };
}
