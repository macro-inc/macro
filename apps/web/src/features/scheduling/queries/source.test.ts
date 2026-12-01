import { queryClient } from '@queries/client';
import { schedulingClient } from '@service-email/scheduling';
import { ok } from 'neverthrow';
import { createRoot, createSignal } from 'solid-js';
import { beforeEach, expect, it, vi } from 'vitest';
import type { BookingAccount } from '../core/booking-account';
import type { SchedulingProfile, SchedulingScope } from '../core/types';
import { schedulingKeys } from './keys';
import { createSchedulingSource, usePersonalBookingProfile } from './source';

type Options = {
  queryKey: readonly unknown[];
  queryFn: () => Promise<unknown>;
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
  name: 'My calendar',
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
  expect(queryClient.setQueryData).toHaveBeenCalledWith(
    schedulingKeys.settings('macro|alex@example.com').queryKey,
    expect.objectContaining({ revision: 1 })
  );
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
