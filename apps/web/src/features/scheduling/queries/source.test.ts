import { queryClient } from '@queries/client';
import { schedulingClient } from '@service-email/scheduling';
import { err, ok } from 'neverthrow';
import { createRoot, createSignal } from 'solid-js';
import { beforeEach, expect, it, vi } from 'vitest';
import type { BookingAccount } from '../core/booking-account';
import type { SchedulingProfile, SchedulingScope } from '../core/types';
import { schedulingKeys } from './keys';
import { createSchedulingSource, usePersonalBookingProfile } from './source';

type Options = {
  queryKey: readonly unknown[];
  queryFn: () => Promise<unknown>;
  reconcile?: unknown;
  refetchInterval?: (query: { state: { data?: unknown } }) => number | false;
  enabled?: boolean;
};
const captured = vi.hoisted(() => ({
  reads: [] as (() => Options)[],
  results: [] as Record<string, unknown>[],
  accounts: (() => undefined) as () => unknown[] | undefined,
}));
const last = () => captured.reads[captured.reads.length - 1]!;

vi.mock('@queries/client', () => ({ queryClient: { setQueryData: vi.fn() } }));
vi.mock('@core/user', () => ({
  getDisplayNameParts: () => ({ firstName: 'Alex' }),
}));
vi.mock('./booking-accounts', () => ({
  useLoadedBookingAccounts: () => () => captured.accounts(),
}));
vi.mock('@tanstack/solid-query', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@tanstack/solid-query')>()),
  useQuery: (read: () => Options) => {
    captured.reads.push(read);
    return captured.results.shift() ?? { refetch: async () => {} };
  },
  useMutation: () => ({}),
}));
vi.mock('@service-email/scheduling', () => ({
  schedulingClient: {
    bookings: vi.fn(async () => ok({ bookings: [] })),
    cancel: vi.fn(async () =>
      ok({ booking: { status: 'failed', abandonedAt: '2026-10-01T00:00:00Z' } })
    ),
    save: vi.fn(async (profile: SchedulingProfile) =>
      ok({ profile: { ...profile, revision: 1 } })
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

beforeEach(() => {
  captured.reads = [];
  captured.results = [];
  vi.mocked(schedulingClient.settings).mockClear();
});

const UNSAVED: SchedulingProfile = {
  id: 'profile',
  name: 'Alex Morgan',
  description: '',
  revision: 0,
  schedules: [],
  eventTypes: [],
};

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
    createSchedulingSource(
      () => {
        if (retired) throw new Error('retired component read');
        return scope();
      },
      () => ({ from: '2026-10-01', to: '2026-10-08' }),
      () => false
    );
    return dispose;
  });
  const profileRead = captured.reads[0]!;
  const first = profileRead();
  setScope({
    id: 'second',
    name: 'Second',
    teamId: 'team-second',
    canEdit: true,
    canManageBookings: true,
  });
  const second = profileRead();
  dispose();
  retired = true;

  await first.queryFn();
  await second.queryFn();
  expect(first.queryKey).not.toEqual(second.queryKey);
  expect(schedulingClient.settings).toHaveBeenNthCalledWith(1, 'team-first');
  expect(schedulingClient.settings).toHaveBeenNthCalledWith(2, 'team-second');
});

it('makes the default booking link only once a calendar can take its bookings', async () => {
  const [accounts, setAccounts] = createSignal<BookingAccount[] | undefined>();
  captured.accounts = accounts;
  captured.results.push({ isSuccess: true, data: UNSAVED });
  const [personal, dispose] = createRoot((dispose) => [
    usePersonalBookingProfile(() => 'macro|alex@example.com'),
    dispose,
  ]);
  const setup = last();
  expect(personal.canTakeBookings()).toBeUndefined();
  expect(setup().enabled).toBe(false);
  setAccounts([]);
  expect(personal.canTakeBookings()).toBe(false);
  expect(setup().enabled).toBe(false);

  setAccounts([
    {
      emailLinkId: 'inbox',
      emailAddress: 'alex@example.com',
      primary: true,
      needsReconnect: false,
      videoMeetings: true,
    },
  ]);
  expect(personal.canTakeBookings()).toBe(true);
  expect(setup().enabled).toBe(true);
  vi.mocked(schedulingClient.settings).mockResolvedValueOnce(
    ok({ profile: UNSAVED })
  );
  await setup().queryFn();
  expect(schedulingClient.save).toHaveBeenCalledWith(
    expect.objectContaining({
      eventTypes: [
        expect.objectContaining({
          title: "Alex's Booking Link",
          enabled: true,
          hosts: ['macro|alex@example.com'],
        }),
      ],
    }),
    undefined
  );
  const [key, update] = vi.mocked(queryClient.setQueryData).mock.calls.at(-1)!;
  expect(key).toEqual(
    schedulingKeys.settings('macro|alex@example.com').queryKey
  );
  const publish = update as (
    cached: SchedulingProfile | undefined
  ) => SchedulingProfile;
  expect(publish(undefined)).toMatchObject({ revision: 1 });
  // A newer save that reached the cache first is kept.
  const newer = { ...UNSAVED, revision: 4 };
  expect(publish(newer)).toBe(newer);

  // A refused save leaves the query failed, so it runs again on the next
  // mount, focus or reconnect instead of caching a page without a link.
  vi.mocked(schedulingClient.settings).mockResolvedValueOnce(
    ok({ profile: UNSAVED })
  );
  vi.mocked(schedulingClient.save).mockResolvedValueOnce(
    err([{ code: 'HTTP_ERROR', message: 'status: 400' }])
  );
  await expect(setup().queryFn()).rejects.toBeTruthy();
  dispose();
});

it('never makes a second default link for a page already saved', () => {
  captured.accounts = () => [
    {
      emailLinkId: 'inbox',
      emailAddress: 'alex@example.com',
      primary: true,
      needsReconnect: false,
      videoMeetings: true,
    },
  ];
  captured.results.push({
    isSuccess: true,
    data: { ...UNSAVED, revision: 3 },
  });
  const dispose = createRoot((dispose) => {
    usePersonalBookingProfile(() => 'macro|alex@example.com');
    return dispose;
  });
  expect(last()().enabled).toBe(false);
  dispose();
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
  const first = last()();
  setScope({
    id: 'second',
    name: 'Second',
    teamId: 'team-second',
    canEdit: true,
    canManageBookings: true,
  });
  setRange({ from: '2026-10-08', to: '2026-10-15' });
  const second = last()();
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
  const options = last()();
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
  const options = last()();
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
    // The profile's query comes first, then the bookings'.
    captured.results.push({ refetch: async () => {} }, result);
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
    captured.results = [];
  }
});

it('offers connection after setup finds a stale account, then recovers after a retry', async () => {
  captured.accounts = () => [{ emailLinkId: 'old' }];
  const setupResult: Record<string, unknown> = {};
  captured.results.push({ isSuccess: true, data: UNSAVED }, setupResult);
  const [personal, dispose] = createRoot((dispose) => [
    usePersonalBookingProfile(() => 'host'),
    dispose,
  ]);
  const setup = last();
  vi.mocked(schedulingClient.settings).mockResolvedValueOnce(
    ok({ profile: UNSAVED })
  );
  vi.mocked(schedulingClient.save).mockResolvedValueOnce(
    err([
      {
        code: 'HTTP_ERROR',
        status: 400,
        arg: 'bookingCalendar',
        message: 'Connect a calendar',
      },
    ])
  );
  setupResult.error = await setup()
    .queryFn()
    .catch((error: unknown) => error);
  expect(personal.canTakeBookings()).toBe(false);
  expect(personal.calendarError()).toBe('Connect a calendar');
  expect(setup().enabled).toBe(true);
  setupResult.error = undefined;
  expect(personal.canTakeBookings()).toBe(true);
  expect(personal.calendarError()).toBeUndefined();
  dispose();
});
