import type {
  RoutineUsageSummary,
  UsageTotals,
} from '@service-scheduled-action/generated/schemas';
import { cleanup, render, waitFor } from '@solidjs/testing-library';
import { QueryClient, QueryClientProvider } from '@tanstack/solid-query';
import { ok } from 'neverthrow';
import { type Accessor, createSignal, type Setter } from 'solid-js';
import { createStore } from 'solid-js/store';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { UsageRead } from '../context/usage';
import { NO_USAGE, type UsageWindow } from '../core/usage';
import { createRoutineUsage } from './usage';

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
  data: { unlimited: false, included_cents: 2000, period_start: PERIOD_START } as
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
