import { schedulingClient } from '@service-email/scheduling';
import { ok } from 'neverthrow';
import { createRoot, createSignal } from 'solid-js';
import { expect, it, vi } from 'vitest';
import type { SchedulingScope } from '../core/types';
import {
  createSchedulingSource,
  useSchedulingProfileWithAutoSetupQuery,
} from './source';

type Options = {
  queryKey: readonly unknown[];
  queryFn: () => Promise<unknown>;
  reconcile?: unknown;
  refetchInterval?: (query: { state: { data?: unknown } }) => number | false;
};
const captured = vi.hoisted(() => ({
  read: undefined as (() => Options) | undefined,
  result: undefined as Record<string, unknown> | undefined,
}));

vi.mock('@queries/client', () => ({ queryClient: {} }));
vi.mock('@tanstack/solid-query', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@tanstack/solid-query')>()),
  useQuery: (read: () => Options) => {
    captured.read = read;
    const bookings = read().queryKey.includes('bookings');
    return { refetch: async () => {}, ...(bookings ? captured.result : {}) };
  },
  useMutation: () => ({}),
}));
vi.mock('@service-email/scheduling', () => ({
  schedulingClient: {
    bookings: vi.fn(async () => ok({ bookings: [] })),
    cancel: vi.fn(async () =>
      ok({ booking: { status: 'failed', abandonedAt: '2026-10-01T00:00:00Z' } })
    ),
    settings: vi.fn(async () =>
      ok({
        profile: {
          id: 'profile',
          name: '',
          description: '',
          revision: 1,
          schedules: [],
          eventTypes: [],
        },
      })
    ),
  },
}));

it('keeps cached scheduling requests independent of retired scope accessors', async () => {
  const [scope, setScope] = createSignal<SchedulingScope>({
    id: 'first',
    name: 'First',
    teamId: 'team-first',
    canEdit: true,
    canManageBookings: true,
  });
  let retired = false;
  const dispose = createRoot((dispose) => {
    useSchedulingProfileWithAutoSetupQuery(
      () => {
        if (retired) throw new Error('retired component read');
        return scope();
      },
      () => {
        if (retired) throw new Error('retired user read');
        return 'owner';
      }
    );
    return dispose;
  });
  const first = captured.read!();
  setScope({
    id: 'second',
    name: 'Second',
    teamId: 'team-second',
    canEdit: true,
    canManageBookings: true,
  });
  const second = captured.read!();
  dispose();
  retired = true;

  await first.queryFn();
  await second.queryFn();
  expect(first.queryKey).not.toEqual(second.queryKey);
  expect(schedulingClient.settings).toHaveBeenNthCalledWith(1, 'team-first');
  expect(schedulingClient.settings).toHaveBeenNthCalledWith(2, 'team-second');
});

it('keeps cached bookings tied to their original owner and date range', async () => {
  const [scope, setScope] = createSignal<SchedulingScope>({
    id: 'first',
    name: 'First',
    teamId: 'team-first',
    canEdit: true,
    canManageBookings: true,
  });
  const [range, setRange] = createSignal({
    from: '2026-10-01',
    to: '2026-10-08',
  });
  let retired = false;
  const dispose = createRoot((dispose) => {
    createSchedulingSource(
      () => {
        if (retired) throw new Error('retired scope read');
        return scope();
      },
      () => {
        if (retired) throw new Error('retired range read');
        return range();
      }
    );
    return dispose;
  });
  const first = captured.read!();
  setScope({
    id: 'second',
    name: 'Second',
    teamId: 'team-second',
    canEdit: true,
    canManageBookings: true,
  });
  setRange({ from: '2026-10-08', to: '2026-10-15' });
  const second = captured.read!();
  dispose();
  retired = true;

  await first.queryFn();
  await second.queryFn();
  expect(first.queryKey).not.toEqual(second.queryKey);
  expect(schedulingClient.bookings).toHaveBeenNthCalledWith(1, 'team-first', {
    from: '2026-10-01',
    to: '2026-10-08',
  });
  expect(schedulingClient.bookings).toHaveBeenNthCalledWith(2, 'team-second', {
    from: '2026-10-08',
    to: '2026-10-15',
  });
});

it('reports a cancellation the host’s calendar refused', async () => {
  const [source, dispose] = createRoot((dispose) => [
    createSchedulingSource(
      () => ({
        id: 'first',
        name: 'First',
        teamId: 'team-first',
        canEdit: true,
        canManageBookings: true,
      }),
      () => ({ from: '2026-10-01', to: '2026-10-08' })
    ),
    dispose,
  ]);
  await expect(source.cancel('meeting')).rejects.toThrow(
    'The cancellation didn’t reach your calendar. Check its connection and try again.'
  );
  expect(schedulingClient.cancel).toHaveBeenCalledWith('meeting');
  dispose();
});

const SCOPE: SchedulingScope = {
  id: 'scope',
  name: 'Scope',
  teamId: 'team',
  canEdit: true,
  canManageBookings: true,
};
const RANGE = { from: '2026-10-01', to: '2026-10-08' };

it('reads the bookings again while one is still processing', () => {
  const dispose = createRoot((dispose) => {
    createSchedulingSource(
      () => SCOPE,
      () => RANGE
    );
    return dispose;
  });
  const options = captured.read!();
  dispose();
  expect(options.reconcile).toBe('id');
  const interval = (statuses: string[]) =>
    options.refetchInterval!({
      state: { data: statuses.map((status) => ({ status })) },
    });
  expect(interval(['confirmed', 'processing'])).toBe(2000);
  expect(interval(['confirmed', 'cancelled', 'failed'])).toBe(false);
  expect(options.refetchInterval!({ state: {} })).toBe(false);
});

it('reads a booking stuck processing only once a minute after half a minute', () => {
  vi.useFakeTimers();
  const dispose = createRoot((dispose) => {
    createSchedulingSource(
      () => SCOPE,
      () => RANGE
    );
    return dispose;
  });
  const options = captured.read!();
  dispose();
  const query = { state: { data: [{ status: 'processing' }] } };
  try {
    expect(options.refetchInterval!(query)).toBe(2000);
    vi.advanceTimersByTime(29_000);
    expect(options.refetchInterval!(query)).toBe(2000);
    vi.advanceTimersByTime(2_000);
    expect(options.refetchInterval!(query)).toBe(60_000);
    query.state.data = [{ status: 'confirmed' }];
    expect(options.refetchInterval!(query)).toBe(false);
    query.state.data = [{ status: 'processing' }];
    expect(options.refetchInterval!(query)).toBe(2000);
  } finally {
    vi.useRealTimers();
  }
});

it('keeps the bookings on screen when a refresh fails', () => {
  const booking = { id: 'booking', status: 'confirmed' };
  const read = (result: Record<string, unknown>) => {
    captured.result = result;
    let shown: { bookings: unknown; error: unknown } | undefined;
    const dispose = createRoot((dispose) => {
      const source = createSchedulingSource(
        () => SCOPE,
        () => RANGE
      );
      shown = { bookings: source.bookings(), error: source.error() };
      return dispose;
    });
    dispose();
    return shown;
  };
  try {
    expect(
      read({
        isPending: false,
        isSuccess: false,
        isError: true,
        data: [booking],
      })
    ).toEqual({ bookings: [booking], error: undefined });
    expect(
      read({
        isPending: false,
        isSuccess: false,
        isError: true,
        data: undefined,
      })
    ).toEqual({
      bookings: [],
      error:
        'Bookings could not be loaded. Try a shorter date range or check your connection.',
    });
    expect(read({ isPending: true, isSuccess: false, isError: false })).toEqual(
      { bookings: [], error: undefined }
    );
  } finally {
    captured.result = undefined;
  }
});
