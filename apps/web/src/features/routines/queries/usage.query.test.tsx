import { ThrownResultError } from '@core/util/result';
import { Telemetry } from '@macro-inc/observability';
import type {
  RoutineUsageSummary,
  UsageTotals,
} from '@service-scheduled-action/generated/schemas';
import { cleanup, render, waitFor } from '@solidjs/testing-library';
import { QueryClient, QueryClientProvider } from '@tanstack/solid-query';
import { err, ok } from 'neverthrow';
import { type Accessor, createSignal, type Setter } from 'solid-js';
import { createStore } from 'solid-js/store';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { UsageRead } from '../context/usage';
import { NO_USAGE, type UsageWindow } from '../core/usage';
import { createRoutinesUsage, createRoutineUsage } from './usage';

const PERIOD_START = '2026-11-15T00:00:00.000Z';

const mocks = vi.hoisted(() => ({
  getUsageSummary: vi.fn(),
  getRunUsage: vi.fn(),
  listRoutinesUsage: vi.fn(),
}));

/** The billing summary as a query reads it; tests set what it says. */
const [billing, setBilling] = createStore({
  isPending: false,
  isSuccess: true,
  data: {
    unlimited: false,
    included_cents: 2000,
    period_start: PERIOD_START,
  } as
    | { unlimited: boolean; included_cents: number; period_start: string }
    | undefined,
});

vi.mock('@queries/auth/ai-billing', () => ({
  useAiBillingSummaryQuery: () => billing,
}));
vi.mock('@service-scheduled-action/client', () => ({
  scheduledActionClient: mocks,
}));

function spent(counted: number): UsageTotals {
  return { ...NO_USAGE, calls: 1, countedCostMicros: counted };
}

function summary(counted: number): RoutineUsageSummary {
  return {
    from: '2026-11-01T00:00:00.000Z',
    to: '2026-12-01T00:00:00.000Z',
    total: spent(counted),
    routines: [],
    steps: [],
    models: [],
    days: [],
    runs: [],
    runsTruncated: false,
    shortened: false,
    partial: false,
  };
}

/** A promise and the function that settles it. */
function deferred<T>() {
  let resolve!: (value: T) => void;
  const promise = new Promise<T>((done) => {
    resolve = done;
  });
  return { promise, resolve };
}

let client: QueryClient;

beforeEach(() => {
  client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  setBilling({
    isPending: false,
    isSuccess: true,
    data: {
      unlimited: false,
      included_cents: 2000,
      period_start: PERIOD_START,
    },
  });
});

afterEach(() => {
  cleanup();
  client.clear();
  vi.resetAllMocks();
  vi.restoreAllMocks();
});

function readSummary(initial: UsageWindow): {
  read: Accessor<UsageRead<RoutineUsageSummary>>;
  setWindow: Setter<UsageWindow>;
} {
  const [window, setWindow] = createSignal<UsageWindow>(initial);
  let read!: Accessor<UsageRead<RoutineUsageSummary>>;
  render(() => (
    <QueryClientProvider client={client}>
      {(() => {
        read = createRoutineUsage(() => 'routine-1').summary(window);
        return null;
      })()}
    </QueryClientProvider>
  ));
  return { read, setWindow };
}

function totalOf(read: UsageRead<RoutineUsageSummary>) {
  return read.status === 'ready' ? read.value.total.countedCostMicros : null;
}

describe('a routine’s usage summary read', () => {
  it('reads as loading while a new window loads, never as the last one', async () => {
    const week = deferred<unknown>();
    mocks.getUsageSummary
      .mockResolvedValueOnce(ok(summary(1_280_000)))
      .mockReturnValueOnce(week.promise);
    const { read, setWindow } = readSummary('30d');
    await waitFor(() => expect(totalOf(read())).toBe(1_280_000));

    setWindow('7d');
    await waitFor(() => expect(read().status).toBe('pending'));
    week.resolve(ok(summary(200_000)));
    await waitFor(() => expect(totalOf(read())).toBe(200_000));
  });

  it('never shows All under This cycle when the plan has no billing period', async () => {
    setBilling('data', undefined);
    setBilling('isSuccess', false);
    mocks.getUsageSummary.mockResolvedValue(ok(summary(9_000_000)));
    const { read, setWindow } = readSummary('all');
    await waitFor(() => expect(totalOf(read())).toBe(9_000_000));

    setWindow('cycle');
    await waitFor(() => expect(read().status).toBe('unavailable'));
    expect(mocks.getUsageSummary).toHaveBeenCalledTimes(1);
  });

  it('keeps reading This cycle from a billing period whose refetch failed', async () => {
    setBilling('isSuccess', false);
    mocks.getUsageSummary.mockResolvedValue(ok(summary(400_000)));
    const { read } = readSummary('cycle');
    await waitFor(() => expect(totalOf(read())).toBe(400_000));
    expect(mocks.getUsageSummary).toHaveBeenCalledWith(
      expect.objectContaining({
        params: expect.objectContaining({ from: PERIOD_START }),
      })
    );
  });
});

function readRuns(runIds: string[]): Accessor<UsageRead<unknown>>[] {
  const reads: Accessor<UsageRead<unknown>>[] = [];
  render(() => (
    <QueryClientProvider client={client}>
      {(() => {
        const usage = createRoutineUsage(() => 'routine-1');
        for (const runId of runIds) reads.push(usage.run(() => runId));
        return null;
      })()}
    </QueryClientProvider>
  ));
  return reads;
}

function failureOf(id: string) {
  const query = client
    .getQueryCache()
    .findAll()
    .find((each) => JSON.stringify(each.queryKey).includes(id));
  return query?.state.error;
}

describe('a run’s usage read', () => {
  it('reads every run of a moment in one request', async () => {
    mocks.getRunUsage.mockImplementation(
      async ({ runIds }: { runIds: string[] }) =>
        ok(
          runIds.map((runId) => ({
            runId,
            total: spent(1),
            followUp: NO_USAGE,
            parts: [],
            partial: false,
          }))
        )
    );
    const reads = readRuns(['run-a', 'run-b']);
    await waitFor(() =>
      expect(reads.map((read) => read().status)).toEqual(['ready', 'ready'])
    );
    expect(mocks.getRunUsage).toHaveBeenCalledTimes(1);
  });

  it('requests a batch in the trace of the read that asked first', async () => {
    const traces: string[] = [];
    let current = 'none';
    vi.spyOn(Telemetry, 'captureContext').mockImplementation(() => {
      const name = `trace-${traces.length}`;
      traces.push(name);
      return {
        run: (work) => {
          const outer = current;
          current = name;
          try {
            return work();
          } finally {
            current = outer;
          }
        },
      };
    });
    const asked: string[] = [];
    mocks.getRunUsage.mockImplementation(
      async ({ runIds }: { runIds: string[] }) => {
        asked.push(current);
        return ok(
          runIds.map((runId) => ({
            runId,
            total: spent(1),
            followUp: NO_USAGE,
            parts: [],
            partial: false,
          }))
        );
      }
    );
    const reads = readRuns(['run-a', 'run-b']);
    await waitFor(() =>
      expect(reads.map((read) => read().status)).toEqual(['ready', 'ready'])
    );
    // Captured when run-a asked, not when the batch's timer fired.
    expect(asked).toEqual(['trace-0']);
  });

  it('settles every run when the answer is not a list', async () => {
    mocks.getRunUsage.mockResolvedValue(ok(undefined));
    const reads = readRuns(['run-a', 'run-b']);
    await waitFor(
      () =>
        expect(reads.map((read) => read().status)).toEqual([
          'unavailable',
          'unavailable',
        ]),
      // A failed read is tried once more.
      { timeout: 4000 }
    );
    expect(failureOf('run-a')).toBeInstanceOf(ThrownResultError);
  });

  it('keeps the service’s error codes on a failed read', async () => {
    mocks.getRunUsage.mockResolvedValue(
      err([{ code: 'FORBIDDEN', message: 'Not yours' }])
    );
    const [read] = readRuns(['run-a']);
    await waitFor(() => expect(read?.().status).toBe('unavailable'), {
      timeout: 4000,
    });
    const failure = failureOf('run-a');
    expect(failure).toBeInstanceOf(ThrownResultError);
    expect((failure as ThrownResultError).errors[0]?.code).toBe('FORBIDDEN');
  });

  it('settles every run when the request throws', async () => {
    mocks.getRunUsage.mockRejectedValue(new Error('offline'));
    const reads = readRuns(['run-a', 'run-b']);
    await waitFor(
      () =>
        expect(reads.map((read) => read().status)).toEqual([
          'unavailable',
          'unavailable',
        ]),
      // A failed read is tried once more.
      { timeout: 4000 }
    );
  });
});

describe('the routines list’s usage read', () => {
  const ids = Array.from(
    { length: 51 },
    (_, index) => `routine-${String(index).padStart(2, '0')}`
  );

  it('keeps showing a routine’s amount while a changed list reads again', async () => {
    const later = deferred<unknown>();
    mocks.listRoutinesUsage
      .mockResolvedValueOnce(
        ok({
          routines: [{ routineId: 'routine-a', ...spent(7), partial: false }],
        })
      )
      .mockReturnValueOnce(later.promise);
    const [listed, setListed] = createSignal(['routine-a']);
    let usage!: ReturnType<typeof createRoutinesUsage>;
    render(() => (
      <QueryClientProvider client={client}>
        {(() => {
          usage = createRoutinesUsage(listed);
          return null;
        })()}
      </QueryClientProvider>
    ));
    await waitFor(() =>
      expect(usage.routine('routine-a').status).toBe('ready')
    );

    setListed(['routine-a', 'routine-b']);
    expect(usage.routine('routine-a').status).toBe('ready');
    expect(usage.routine('routine-b').status).toBe('pending');
    later.resolve(
      ok({
        routines: [{ routineId: 'routine-b', ...spent(3), partial: false }],
      })
    );
    await waitFor(() =>
      expect(usage.routine('routine-b').status).toBe('ready')
    );
    // The new read says routine-a spent nothing now.
    expect(usage.routine('routine-a')).toEqual({
      status: 'ready',
      value: null,
    });
  });

  it('keeps one page’s amounts when the other page fails, and retries only it', async () => {
    mocks.listRoutinesUsage.mockImplementation(
      async ({ routineIds }: { routineIds: string[] }) =>
        routineIds.includes('routine-50')
          ? err([{ code: 'SERVER_ERROR', message: '500' }])
          : ok({
              routines: routineIds.map((routineId) => ({
                routineId,
                ...spent(7),
                partial: false,
              })),
            })
    );
    let usage!: ReturnType<typeof createRoutinesUsage>;
    render(() => (
      <QueryClientProvider client={client}>
        {(() => {
          usage = createRoutinesUsage(() => ids);
          return null;
        })()}
      </QueryClientProvider>
    ));
    await waitFor(
      () => expect(usage.routine('routine-50').status).toBe('unavailable'),
      // A failed read is tried once more.
      { timeout: 4000 }
    );
    const first = usage.routine('routine-00');
    expect(
      first.status === 'ready' ? first.value?.countedCostMicros : null
    ).toBe(7);
    const calls = mocks.listRoutinesUsage.mock.calls.map(
      ([args]) => (args as { routineIds: string[] }).routineIds.length
    );
    expect(calls.sort()).toEqual([1, 1, 50]);
  });
});
